// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 David Nunes-Childs
import test from 'node:test';
import assert from 'node:assert/strict';
import net from 'node:net';
import { spawn } from 'node:child_process';

const waitFor=async(predicate,message)=>{
 const deadline=Date.now()+6000;
 while(Date.now()<deadline){const result=predicate();if(result)return result;await new Promise(resolve=>setTimeout(resolve,20));}
 throw new Error(message);
};

test('native TCP and browser WebSocket share a live authoritative round',{timeout:20000},async t=>{
 const server=spawn(process.execPath,[new URL('./server.mjs',import.meta.url).pathname,'--ws-port','0','--tcp-port','0'],{stdio:['ignore','pipe','pipe']});
 let output='';server.stdout.on('data',chunk=>{output+=chunk;});server.stderr.on('data',chunk=>{output+=chunk;});
 t.after(()=>{server.kill();});
 await waitFor(()=>{if(server.exitCode!==null)throw new Error('Server failed to start: '+output);return /Native multiplayer: .*:\d+/.test(output)&&/Browser multiplayer: .*:\d+/.test(output);},'Server did not open its sockets');
 const tcpPort=Number(output.match(/Native multiplayer: .*:(\d+)/)[1]);
 const wsPort=Number(output.match(/Browser multiplayer: .*:(\d+)/)[1]);
 const nativeMessages=[],browserMessages=[];
 const native=net.createConnection({host:'127.0.0.1',port:tcpPort});t.after(()=>native.destroy());
 let buffered='';native.on('data',data=>{buffered+=data;let end;while((end=buffered.indexOf('\n'))>=0){nativeMessages.push(JSON.parse(buffered.slice(0,end)));buffered=buffered.slice(end+1);}});
 native.on('error',error=>{output+=error.message;});
 await new Promise((resolve,reject)=>{native.once('connect',resolve);native.once('error',reject);});
 native.write(JSON.stringify({type:'join',version:1})+'\n');
 const browser=new WebSocket(`ws://127.0.0.1:${wsPort}`);t.after(()=>browser.close());
 browser.onmessage=event=>browserMessages.push(JSON.parse(event.data));
 await new Promise((resolve,reject)=>{browser.onopen=resolve;browser.onerror=reject;});
 browser.send(JSON.stringify({type:'join',version:1}));
 const nativeWelcome=await waitFor(()=>nativeMessages.find(m=>m.type==='welcome'),'Native client did not join');
 const browserWelcome=await waitFor(()=>browserMessages.find(m=>m.type==='welcome'),'Browser client did not join');
 assert.notEqual(nativeWelcome.id,browserWelcome.id);
 await waitFor(()=>nativeMessages.some(m=>m.players?.length===5)&&browserMessages.some(m=>m.players?.length===5),'Players were not replicated across transports');
 native.write(JSON.stringify({type:'input',weapon:1,direction:[0,0,-1],fire:true})+'\n');
 const replicated=await waitFor(()=>browserMessages.find(m=>m.type==='snapshot'&&m.players.some(p=>p.id===nativeWelcome.id&&p.ammo[1]===2)),'Native shot was not replicated to browser');
 assert.ok(replicated.shots.some(shot=>shot.owner===nativeWelcome.id));
 browser.send(JSON.stringify({type:'input',weapon:1,direction:[0,0,-1],fire:true}));
 await waitFor(()=>nativeMessages.some(m=>m.type==='snapshot'&&m.players.some(p=>p.id===browserWelcome.id&&p.ammo[1]===2)),'Browser shot was not replicated to native client');
 browser.close();
 await waitFor(()=>nativeMessages.some(m=>m.type==='snapshot'&&m.players.length===5&&m.players.some(p=>p.id===browserWelcome.id&&p.bot)),'Disconnected player was not replaced by an active bot');
});
