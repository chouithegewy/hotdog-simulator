// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 David Nunes-Childs
// The Fridge (assets/hall/the-fridge.json): the inside of a fridge at a hotdog's size, where everyone online meets, walks about and
// starts or joins a game (the server's hall: crates/server/src/hub.rs). It is a map like any other, played by `Rules::hall`, and is
// kept out of assets/maps so that no lobby's leader is offered it. White walls all round and a shelf's underside overhead; the floor is
// the bottom shelf, and the back half of it is a glass shelf one step up, reached by a wedge of cheese and a stick of butter. Cartons,
// jars and bottles stand about, and a few tins and a plate lie loose to be knocked around.
// It is laid out here and checked with the game's own map library (map.mjs: `analyze` must find nothing wrong) before anything is written.
//
//   node tools/the-fridge.mjs            checks it and says what it holds
//   node tools/the-fridge.mjs --write    and writes it, in canonical form
import {mkdirSync,writeFileSync} from 'node:fs';
import {normalize,stringify,compile,analyze} from './network/map.mjs';

const ROOT=new URL('..',import.meta.url).pathname;
const r4=v=>Math.round(v*1e4)/1e4;
export const BOUNDS=[-.9,2.35,.9,3.55];
const [X0,Z0,X1,Z1]=BOUNDS;
// The walls' thickness and height, the glass shelf's height and where its front edge is.
export const WALL=[.03,.56],SHELF=.2,EDGE=3.02;
/** A yaw facing from p towards q (yaw 0 looks along -z, a quarter turn left along -x). */
const toward=(p,q)=>r4(Math.atan2(-(q[0]-p[0]),-(q[1]-p[1])));

export function layout(){
  const m={format:'hotdog-map',version:2,name:'The Fridge',theme:'kitchen',mode:'siege',bounds:BOUNDS,nav:{cell:.04,clearance:.035},
    starts:[],spawns:[],pickups:[],blocks:[],decks:[],ramps:[],props:[],zones:[]};
  const block=(rect,height,style,facing)=>m.blocks.push({rect:rect.map(r4),height:r4(height),style,...(facing?{facing}:{})});
  const box=(rect,base,height,style)=>m.props.push({kind:'box',rect:rect.map(r4),base:r4(base),height:r4(height),style});
  const deck=(rect,height,style)=>m.decks.push({rect:rect.map(r4),height:r4(height),style});
  const loose=(kind,p,yaw=0)=>m.props.push({kind,p:p.map(r4),base:0,yaw});
  const [t,h]=WALL;

  // ----- The fridge's walls, and the underside of the shelf above for a ceiling.
  block([X0,Z0,X1,Z0+t],h,'white');block([X0,Z1-t,X1,Z1],h,'white');
  block([X0,Z0+t,X0+t,Z1-t],h,'white');block([X1-t,Z0+t,X1,Z1-t],h,'white');
  box(BOUNDS,h,.02,'white');

  // ----- The glass shelf over the back half, one step up; a wedge of cheese in the middle and a stick of butter at the left lead up to it.
  deck([X0+t,EDGE,X1-t,Z1-t],SHELF,'steel');
  m.ramps.push({rect:[-.16,EDGE-.34,.16,EDGE].map(r4),base:0,height:SHELF,rise:'+z',style:'yellow'});
  m.ramps.push({rect:[X0+t+.04,EDGE-.3,X0+t+.2,EDGE].map(r4),base:0,height:SHELF,rise:'+z',style:'yellow'});

  // ----- On the bottom shelf: a carton of milk and one of juice, a jar of pickles, a lid to stand on, a bottle of mustard and one of ketchup.
  block([-.74,2.5,-.6,2.64],.34,'white');
  block([.58,2.48,.72,2.62],.3,'red');
  block([.3,2.52,.43,2.65],.16,'jar','-z');
  deck([-.36,2.52,-.14,2.74],.045,'green');
  block([.62,2.84,.69,2.91],.22,'yellow');
  block([.5,2.86,.57,2.93],.22,'red');
  // ----- On the glass shelf: jars and a canister along the back wall, and a bowl of fruit.
  block([-.7,3.36,-.57,3.49],.16,'jar','-z');
  block([-.5,3.38,-.39,3.49],.14,'canister','-z');
  block([.34,3.28,.6,3.5],.1,'fruit-bowl','-z');
  block([.68,3.36,.8,3.48],.16,'jar','-z');
  // ----- Loose: tins and a plate to knock about.
  loose('tin',[-.42,2.9]);loose('tin',[-.5,2.96]);loose('tin',[.2,2.78]);loose('plate',[.05,2.56]);loose('cup',[-.05,3.3]);

  // ----- Who arrives where: sixteen places on the bottom shelf, facing the middle.
  const middle=[0,2.9];
  for(const p of [[-.62,2.44],[-.42,2.44],[-.2,2.44],[0,2.46],[.2,2.44],[.48,2.44],[.78,2.72],[.78,2.44],[-.82,2.44],[-.82,2.74],[-.5,2.78],[.4,2.78],[-.1,2.8],[.12,2.62],[-.52,2.6],[.5,2.7]])m.starts.push({p,yaw:toward(p,middle)});
  // A cat spawn point (every map has one): behind the fruit bowl.
  m.spawns.push({p:[.2,3.44]});
  // ----- Pickups, for a Free For All played here: boxes of ammunition below, the power weapons up on the glass shelf.
  const pickup=(p,weapon)=>m.pickups.push({p:p.map(r4),weapon});
  pickup([-.25,2.63],0);pickup([.75,3.1],0);pickup([-.75,3.12],2);pickup([0,3.44],4);pickup([.15,3.2],5);pickup([-.25,3.2],3);
  return m;
}

/** The map in canonical form, checked: `analyze` must find nothing at all to say. */
export function build(){
  const map=normalize(layout()),{issues,stats}=analyze(compile(map));
  if(issues.length)throw new Error(`The Fridge has problems:\n${issues.map(i=>`  ${i.severity} ${i.code}: ${i.message}`).join('\n')}`);
  return {map,stats,text:stringify(map)};
}

if(import.meta.url===`file://${process.argv[1]}`){
  const {map,stats,text}=build();
  console.log(`${map.name}: ${(X1-X0).toFixed(1)} x ${(Z1-Z0).toFixed(1)} m, ${map.starts.length} starts, ${map.pickups.length} pickups, ${map.blocks.length} blocks, `+
    `${map.decks.length} decks, ${map.ramps.length} ramps, ${map.props.length} props; ${stats.reachable} of ${stats.standable} standable cells reachable`);
  if(process.argv.includes('--write')){mkdirSync(`${ROOT}assets/hall`,{recursive:true});writeFileSync(`${ROOT}assets/hall/the-fridge.json`,text);console.log('wrote assets/hall/the-fridge.json')}
}
