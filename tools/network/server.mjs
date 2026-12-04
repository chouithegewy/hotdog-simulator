#!/usr/bin/env node
// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 David Nunes-Childs
import http from 'node:http';import net from 'node:net';import crypto from 'node:crypto';
import {Simulation} from './simulation.mjs';
const args=process.argv.slice(2),arg=(key,fallback)=>args.includes(key)?args[args.indexOf(key)+1]:fallback;
const host=arg('--host','127.0.0.1'),wsPort=Number(arg('--ws-port','9001')),tcpPort=Number(arg('--tcp-port','9002'));
const simulation=new Simulation({demo:args.includes("--demo")}),peers=new Set;
function frame(text){const payload=Buffer.from(text);return payload.length<126?Buffer.concat([Buffer.from([0x81,payload.length]),payload]):Buffer.concat([Buffer.from([0x81,126,payload.length>>8,payload.length&255]),payload])}
function attach(socket,websocket){
 const peer={socket,websocket,player:null,buffer:Buffer.alloc(0),window:Date.now(),count:0};peers.add(peer);socket.setNoDelay(true);
 const send=obj=>{if(socket.writableLength>1048576){socket.destroy();return}const text=JSON.stringify(obj);socket.write(websocket?frame(text):text+'\n')};peer.send=send;
 const receive=text=>{if(Date.now()-peer.window>1000){peer.window=Date.now();peer.count=0}if(++peer.count>180){socket.destroy();return}let message;try{message=JSON.parse(text)}catch{socket.destroy();return}
  if(!peer.player){if(message.type!=='join'||message.version!==1){send({type:'error',message:'Protocol version 1 required'});socket.end();return}peer.player=simulation.join();if(!peer.player){send({type:'error',message:'Kitchen full (5 hotdogs)'});socket.end();return}send({type:'welcome',id:peer.player.id,version:1});send(simulation.snapshot())}
  else simulation.input(peer.player,message);
 };
 socket.on('data',data=>{peer.buffer=Buffer.concat([peer.buffer,data]);if(peer.buffer.length>32768){socket.destroy();return}
  if(!websocket){let end;while((end=peer.buffer.indexOf(10))>=0){const text=peer.buffer.subarray(0,end).toString();peer.buffer=peer.buffer.subarray(end+1);receive(text)}}
  else while(peer.buffer.length>=2){const b=peer.buffer,opcode=b[0]&15,masked=!!(b[1]&128);let length=b[1]&127,offset=2;if(length===126){if(b.length<4)return;length=b.readUInt16BE(2);offset=4}if(length===127||length>16384||!masked||!(b[0]&128)){socket.destroy();return}if(b.length<offset+4+length)return;const mask=b.subarray(offset,offset+4);offset+=4;const payload=Buffer.from(b.subarray(offset,offset+length));for(let i=0;i<length;i++)payload[i]^=mask[i%4];peer.buffer=b.subarray(offset+length);if(opcode===8){socket.end();return}if(opcode===9){socket.write(Buffer.concat([Buffer.from([0x8a,payload.length]),payload]));continue}if(opcode===1)receive(payload.toString());else if(opcode!==10){socket.destroy();return}}
 });
 socket.on('close',()=>{peers.delete(peer);if(peer.player)simulation.leave(peer.player.id)});socket.on('error',()=>socket.destroy());
 setTimeout(()=>{if(!peer.player)socket.destroy()},5000).unref();
}
const server=http.createServer((req,res)=>{res.writeHead(200,{'content-type':'application/json'});res.end(JSON.stringify({game:'hotdog-simulator',players:simulation.players.size,capacity:5,protocol:1}))});
server.on('upgrade',(req,socket,head)=>{const key=req.headers['sec-websocket-key'];if(req.headers.upgrade?.toLowerCase()!=='websocket'||typeof key!=='string'||req.headers['sec-websocket-version']!=='13'){socket.end('HTTP/1.1 400 Bad Request\r\n\r\n');return}const accept=crypto.createHash('sha1').update(key+'258EAFA5-E914-47DA-95CA-C5AB0DC85B11').digest('base64');socket.write(`HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${accept}\r\n\r\n`);attach(socket,true);if(head.length)socket.emit('data',head)});
server.listen(wsPort,host,()=>console.log(`Browser multiplayer: ws://${host}:${server.address().port}`));
const tcpServer=net.createServer(socket=>attach(socket,false));
tcpServer.listen(tcpPort,host,()=>console.log(`Native multiplayer: ${host}:${tcpServer.address().port}`));
setInterval(()=>{simulation.tick(1/30);const state=simulation.snapshot();for(const peer of peers)if(peer.player)peer.send(state)},1000/30);
