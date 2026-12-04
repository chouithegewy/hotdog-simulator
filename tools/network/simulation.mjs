// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 David Nunes-Childs
// Authoritative 30 Hz kitchen simulation. No rendering or third-party dependencies.
export const FLOOR=.9025, EYE=.135;
const obstacles=[[-1.46,3.10,-.96,3.43],[1.29,3.17,1.66,3.43],[-.45,2.70,-.23,2.92],[.34,2.45,.58,2.64]];
const distance=(a,b)=>Math.hypot(...a.map((x,i)=>x-b[i]));
const add=(a,b,s=1)=>a.map((v,i)=>v+b[i]*s);
const dot=(a,b)=>a.reduce((s,v,i)=>s+v*b[i],0);
export function sphere(o,d,p,r){const v=add(o,p,-1),b=dot(v,d),c=dot(v,v)-r*r,h=b*b-c;if(h<0)return Infinity;const t=-b-Math.sqrt(h);return t>=0?t:(-b+Math.sqrt(h)>=0?0:Infinity)}
export function box(o,d,min,max){let near=0,far=Infinity;for(let i=0;i<3;i++){if(Math.abs(d[i])<1e-8){if(o[i]<min[i]||o[i]>max[i])return Infinity}else{const a=(min[i]-o[i])/d[i],b=(max[i]-o[i])/d[i];near=Math.max(near,Math.min(a,b));far=Math.min(far,Math.max(a,b));if(near>far)return Infinity}}return near}
export function clear(x,z,r=.035){return x>=-1.8&&x<1.8&&z>=2.27&&z<3.63&&!obstacles.some(o=>x>=o[0]-r&&x<=o[2]+r&&z>=o[1]-r&&z<=o[3]+r)}
const cell=.04,width=90,height=34;
const point=id=>[-1.8+(id%width+.5)*cell,2.27+(Math.floor(id/width)+.5)*cell];
const index=(x,z)=>Math.max(0,Math.min(height-1,Math.floor((z-2.27)/cell)))*width+Math.max(0,Math.min(width-1,Math.floor((x+1.8)/cell)));
const line=(a,b)=>{const n=Math.ceil(Math.hypot(b[0]-a[0],b[1]-a[1])/.014);for(let i=0;i<=n;i++){const t=n?i/n:0;if(!clear(a[0]+(b[0]-a[0])*t,a[1]+(b[1]-a[1])*t))return false}return true};
const costs=new Float64Array(width*height),parents=new Int32Array(width*height);
export function path(start,goal){
 if(!clear(...start)||!clear(...goal))return [];if(line(start,goal))return [goal];
 costs.fill(Infinity);parents.fill(-1);const first=index(...start),last=index(...goal);costs[first]=0;
 const heap=[];const push=v=>{heap.push(v);let i=heap.length-1;while(i>0){const p=(i-1)>>1;if(heap[p][0]<=v[0])break;heap[i]=heap[p];i=p}heap[i]=v};
 const pop=()=>{const v=heap[0],tail=heap.pop();if(heap.length){let i=0;while(i*2+1<heap.length){let c=i*2+1;if(c+1<heap.length&&heap[c+1][0]<heap[c][0])c++;if(tail[0]<=heap[c][0])break;heap[i]=heap[c];i=c}heap[i]=tail}return v};
 push([0,first,0]);while(heap.length){const [,id,cost]=pop();if(cost>costs[id])continue;if(id===last){const route=[goal];let at=last;while(at!==first){route.push(point(at));at=parents[at]}route.reverse();let previous=start;for(let i=0;i<route.length;i++){let j=i;while(j+1<route.length&&line(previous,route[j+1]))j++;route.splice(i,j-i);previous=route[i]}return route}
 const x=id%width,z=Math.floor(id/width);for(const [dx,dz] of [[1,0],[-1,0],[0,1],[0,-1],[1,1],[1,-1],[-1,1],[-1,-1]]){const nx=x+dx,nz=z+dz;if(nx<0||nz<0||nx>=width||nz>=height)continue;const next=nz*width+nx;if(!clear(...point(next)))continue;if(dx&&dz&&(!clear(...point(z*width+nx))||!clear(...point(nz*width+x))))continue;const c=cost+(dx&&dz?Math.SQRT2:1);if(c<costs[next]){costs[next]=c;parents[next]=id;const p=point(next);push([c+Math.hypot(p[0]-goal[0],p[1]-goal[1])/cell,next,c])}}
 }return [];
}
export const NAMES=['BUNNER','FRANKIE','MUSTARD','REDDOG','SESAME'];
export function ground(x,z){if(x>=1.25&&x<=1.76&&z>=3.16&&z<=3.61)return FLOOR+.28;if(x>=.55&&x<=1.25&&z>=3.45&&z<=3.61)return FLOOR+(x-.55)/.70*.28;if(x>=1.55&&x<=1.75&&z>=2.46&&z<=3.16)return FLOOR+(z-2.46)/.70*.28;return FLOOR}
export function canStep(a,b){const h=ground(b[0],b[2]);return h<=a[1]+.045&&b[0]>=-1.8&&b[0]<1.8&&b[2]>=2.27&&b[2]<3.63&&obstacles.every(o=>Math.max(h,b[1])>=FLOOR+.255||b[0]<o[0]-.03||b[0]>o[2]+.03||b[2]<o[1]-.03||b[2]>o[3]+.03)}
export class Simulation {
 constructor({demo=false}={}){this.players=new Map;this.nextPlayer=1;this.round=1;this.demo=demo;this.reset()}
 reset(){this.elapsed=0;this.stage='Warmup';this.warmup=this.demo?3:12;this.famineAt=0;this.waveSpawned=0;this.waveKills=0;this.enemies=[];this.spawnIn=0;this.shots=[];this.nextShot=1;this.friendlyFireEvents=0;this.demoShot=false;this.winner=null;this.overAt=0;this.alert='ONE WAVE. FIVE HOTDOGS. STAY TOGETHER.';this.pickups=[[-.70,2.45,2,6],[.06,3.40,3,90],[1.60,2.38,4,4],[-1.65,2.40,1,12],[-.06,2.38,1,12],[1.10,2.55,2,4]].map(([x,z,weapon,ammo],id)=>({id,p:[x,FLOOR+.04,z],weapon,ammo,ready:0}));for(const p of this.players.values())this.resetPlayer(p)}
 resetPlayer(p){const starts=[[.83,3.23],[.30,3.08],[-.05,2.52],[.94,2.48],[-.65,3.55]],at=starts[(p.id-1)%5];Object.assign(p,{name:NAMES[(p.id-1)%5],p:[at[0],FLOOR,at[1]],yaw:.9,hp:100,alive:true,consumed:false,infected:false,score:0,kills:0,meals:0,ammo:[-1,p.bot?60:3,0,0,0],owned:[true,true,false,false,false],cooldown:0,biteCooldown:0,lastMove:this.elapsed,weapon:1,direction:[0,0,-1]})}
 join(){let p=[...this.players.values()].find(p=>!p.connected);if(!p){if(this.players.size>=5)return null;p={id:this.nextPlayer++,bot:this.demo,connected:true};this.resetPlayer(p);this.players.set(p.id,p)}else{p.connected=true;p.bot=this.demo;this.resetPlayer(p);}
  while(this.players.size<5){const bot={id:this.nextPlayer++,bot:true,connected:false};this.resetPlayer(bot);this.players.set(bot.id,bot)}return p}
 leave(id){const p=this.players.get(id);if(p){p.connected=false;p.bot=true}if(![...this.players.values()].some(p=>p.connected)){this.players.clear();this.nextPlayer=1;this.round++;this.reset()}}
 input(p,input){if(input.type!=='input'||!p.alive||this.stage==='RoundOver')return;
  if(!p.bot&&Array.isArray(input.p)&&input.p.length===3&&input.p.every(Number.isFinite)){const budget=Math.max(1/30,Math.min(.15,this.elapsed-p.lastMove)),h=ground(input.p[0],input.p[2]);if(distance(p.p,input.p)<=.74*budget+.035&&canStep(p.p,input.p)&&input.p[1]>=h-.001&&input.p[1]<=h+.14)p.p=input.p.slice();p.lastMove=this.elapsed;}
  if(Number.isFinite(input.yaw))p.yaw=input.yaw;if(Number.isInteger(input.weapon)&&p.owned[input.weapon])p.weapon=input.weapon;
  if(Array.isArray(input.direction)&&input.direction.length===3&&input.direction.every(Number.isFinite)){const l=Math.hypot(...input.direction);if(l>.1)p.direction=input.direction.map(x=>x/l)}
  if(Number.isInteger(input.pickup))this.pickup(p,input.pickup);if(input.eat)this.eat(p);if(input.fire)this.fire(p);
 }
 pickup(p,id){const item=this.pickups[id];if(!item||!p.alive||item.ready>this.elapsed||distance(item.p,add(p.p,[0,.04,0]))>=.17)return false;p.owned[item.weapon]=true;p.ammo[item.weapon]+=item.ammo;p.weapon=item.weapon;item.ready=this.elapsed+18;return true}
 cover(o,d){return Math.min(12,...obstacles.map(b=>box(o,d,[b[0],FLOOR,b[1]],[b[2],FLOOR+.25,b[3]])))}
 hurt(p,amount){if(p.alive){p.hp=Math.max(0,p.hp-amount);p.alive=p.hp>0}}
 eat(p){if(this.stage!=='FreeForAll'||!p.alive||p.biteCooldown>0)return false;const t=[...this.players.values()].filter(t=>t!==p&&!t.consumed&&distance(t.p,p.p)<.17).sort((a,b)=>a.hp-b.hp)[0];if(!t)return false;let meal;if(t.alive){meal=Math.min(t.hp,24)*.8;this.hurt(t,24)}else{t.consumed=true;meal=38}p.hp=Math.min(100,p.hp+meal);p.biteCooldown=.8;p.meals++;p.weapon=0;p.score+=25;this.friendlyFireEvents++;return true}
 shot(owner,a,b){this.shots.push({id:this.nextShot++,owner,a:a.slice(),b:b.slice(),time:this.elapsed})}
 fire(p){if(!p.alive||p.cooldown>0||this.stage==='RoundOver')return false;const w=p.weapon;if(w>4||!p.owned[w]||(w!==0&&p.ammo[w]<=0))return false;if(w===0&&this.stage==='FreeForAll')return this.eat(p);
  p.cooldown=[.48,.35,1.05,.1,1.2][w];if(w!==0)p.ammo[w]--;const o=add(p.p,[0,EYE,0]),d=p.direction;
  let nearest=Math.min([.21,12,12,.65,12][w],this.cover(o,d)),target=null,opponent=null;
  for(const e of this.enemies){const t=sphere(o,d,add(e.p,[0,.075,0]),.065);if(t<nearest){nearest=t;target=e}}
  if(this.stage==='FreeForAll')for(const other of this.players.values())if(other!==p&&other.alive){const t=sphere(o,d,add(other.p,[0,.105,0]),.055);if(t<nearest){nearest=t;opponent=other;target=null}}
  if(w!==0)this.shot(p.id,o,add(o,d,nearest));
  if(target){target.hp-=[30,35,100,12,100][w];if(target.hp<=0){this.enemies=this.enemies.filter(e=>e!==target);this.waveKills++;p.kills++;p.score+=100}}
  if(opponent){this.hurt(opponent,[24,18,55,4,70][w]);this.friendlyFireEvents++}return true;
 }
 beginFamine(){this.stage='FreeForAll';this.famineAt=this.elapsed;this.alert='FOOD EMERGENCY: ONLY HOTDOGS REMAIN. FREE FOR ALL. EAT TO SURVIVE.'}
 advance(p,target,dt){let goal=target,old=p.p.slice();if(target[1]>FLOOR+.12&&old[1]<FLOOR+.24){goal=old[0]>1.48?[1.65,FLOOR,2.48]:[.58,FLOOR,3.53];if(distance(old,goal)<.10||old[1]>FLOOR+.01)goal=old[0]>1.48?[1.65,FLOOR+.28,3.3]:[1.4,FLOOR+.28,3.53]}
  const route=path([old[0],old[2]],[goal[0],goal[2]]),next=route[0]??[goal[0],goal[2]],dx=next[0]-old[0],dz=next[1]-old[2],length=Math.hypot(dx,dz)||1,x=dx/length*dt*.34,z=dz/length*dt*.34;
  for(const q of [[old[0]+x,old[1],old[2]+z],[old[0]+x,old[1],old[2]],[old[0],old[1],old[2]+z]])if(canStep(old,q)){p.p=[q[0],ground(q[0],q[2]),q[2]];break}p.yaw=Math.atan2(-dx,-dz);
 }
 tick(dt=1/30){if(!this.players.size)return;let left=Math.min(10,Math.max(0,dt));while(left>.00001){const step=Math.min(1/30,left);this.step(step);left-=step}}
 step(dt){this.elapsed+=dt;this.shots=this.shots.filter(s=>this.elapsed-s.time<.4);for(const p of this.players.values()){p.cooldown=Math.max(0,p.cooldown-dt);p.biteCooldown=Math.max(0,p.biteCooldown-dt)}
  if(this.stage==='RoundOver'){if(this.elapsed-this.overAt>8){this.round++;this.reset()}return}
  if(this.stage==='Warmup'&&this.elapsed>=this.warmup){this.stage='Wave';this.alert='ZOMBIE WAVE 1 / 1. COOPERATE WHILE YOU CAN.'}
  if(this.stage==='Wave'){this.spawnIn-=dt;if(this.spawnIn<=0&&this.waveSpawned<6){this.waveSpawned++;this.spawnIn=1.2;this.enemies.push({id:this.waveSpawned,p:[-1.23+(this.waveSpawned%3)*.035,FLOOR,3.02],yaw:0,hp:70,born:this.elapsed})}
   for(const e of this.enemies){const target=[...this.players.values()].filter(p=>p.alive).sort((a,b)=>distance(a.p,e.p)-distance(b.p,e.p))[0];if(!target)continue;if(distance(e.p,target.p)<.09)this.hurt(target,dt*14);const route=path([e.p[0],e.p[2]],[target.p[0],target.p[2]]);if(route.length){const dx=route[0][0]-e.p[0],dz=route[0][1]-e.p[2],length=Math.hypot(dx,dz)||1;e.p[0]+=dx/length*dt*.10;e.p[2]+=dz/length*dt*.10;e.yaw=Math.atan2(-dx,-dz)}}
   if(this.waveSpawned===6&&!this.enemies.length)this.beginFamine();
  }
  if(this.stage==='FreeForAll'){for(const p of this.players.values())this.hurt(p,dt*2.2);if(this.demo&&!this.demoShot&&this.elapsed-this.famineAt>3){const a=this.players.get(2),b=this.players.get(3);if(a&&b){this.shot(a.id,add(a.p,[0,.105,0]),add(b.p,[0,.105,0]));this.hurt(b,18);this.friendlyFireEvents++}this.demoShot=true}}
  if((this.stage==='Wave'||this.stage==='FreeForAll')&&Math.floor(this.elapsed*5)!==Math.floor((this.elapsed-dt)*5)){const o=[1.47,1.20,3.10],aim=[0,FLOOR+.08-o[1],2.40-o[2]],l=Math.hypot(...aim),d=aim.map(v=>v/l),range=Math.min(1.4,this.cover(o,d));this.shot(0,o,add(o,d,range));for(const p of this.players.values())if(p.alive&&sphere(o,d,add(p.p,[0,.08,0]),.04)<range)this.hurt(p,4)}
  for(const p of [...this.players.values()].filter(p=>p.bot&&p.alive)){
   if(this.stage==='Wave'){const target=this.enemies.slice().sort((a,b)=>distance(a.p,p.p)-distance(b.p,p.p))[0];if(target){const delta=add(add(target.p,[0,.075,0]),add(p.p,[0,EYE,0]),-1),l=Math.hypot(...delta)||1;p.direction=delta.map(v=>v/l);p.yaw=Math.atan2(-p.direction[0],-p.direction[2]);p.weapon=1;if(this.cover(add(p.p,[0,EYE,0]),p.direction)+.02>=distance(target.p,p.p))this.fire(p);else this.advance(p,target.p,dt)}}
   else if(this.stage==='FreeForAll'&&this.elapsed-this.famineAt>4){const target=[...this.players.values()].filter(t=>t!==p&&!t.consumed&&(t.alive||p.hp<80)).sort((a,b)=>distance(a.p,p.p)-distance(b.p,p.p))[0];if(target){if(distance(target.p,p.p)<.15)this.eat(p);else this.advance(p,target.p,dt)}}
   else if(this.stage==='Warmup'){const angle=this.elapsed*.7+p.id;this.advance(p,[p.p[0]+Math.cos(angle)*.12,FLOOR,p.p[2]+Math.sin(angle)*.12],dt)}
  }
  if(this.stage==='FreeForAll'){const living=[...this.players.values()].filter(p=>p.alive);if(living.length<=1){this.stage='RoundOver';this.overAt=this.elapsed;this.winner=living[0]?.id??null;this.alert=living.length?`${living[0].name} IS THE LAST HOTDOG STANDING`:'NO SURVIVORS. THE KITCHEN GOES QUIET.'}}
 }
 snapshot(){return {type:'snapshot',round:this.round,elapsed:this.elapsed,stage:this.stage,warmup:this.warmup,famine_at:this.famineAt,alert:this.alert,winner:this.winner,wave_spawned:this.waveSpawned,wave_kills:this.waveKills,friendly_fire_events:this.friendlyFireEvents,players:[...this.players.values()].map(({lastMove,cooldown,biteCooldown,direction,connected,...p})=>p),enemies:this.enemies,pickups:this.pickups,shots:this.shots}}
}
