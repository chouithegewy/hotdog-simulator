// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 David Nunes-Childs
//! The server owns damage, ammunition, infection and scoring. Both targets use the same JSON protocol.
use bevy::prelude::*;
use std::collections::HashMap;
#[derive(Resource, Default)]
pub struct Network {
    started: bool,
    last_send: f64,
    last_shot: u64,
    round: u64,
    remotes: HashMap<u32, (Entity, bool)>,
    pub status: String,
    #[cfg(not(target_arch = "wasm32"))]
    outgoing: Option<std::sync::mpsc::Sender<String>>,
    #[cfg(not(target_arch = "wasm32"))]
    incoming: Option<std::sync::Mutex<std::sync::mpsc::Receiver<String>>>,
}
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(inline_js = "
let socket=null,queue=[];
export function net_start(url){try{socket=new WebSocket(url);socket.onopen=()=>socket.send(JSON.stringify({type:'join',version:1}));socket.onmessage=e=>{if(queue.length<120)queue.push(e.data)};socket.onerror=()=>queue.push(JSON.stringify({type:'error',message:'Could not connect to multiplayer server'}));socket.onclose=()=>queue.push(JSON.stringify({type:'error',message:'Multiplayer disconnected'}));}catch(e){queue.push(JSON.stringify({type:'error',message:String(e)}))}}
export function net_send(s){if(socket&&socket.readyState===1)socket.send(s)}
export function net_read(){return JSON.stringify(queue.splice(0))}
")]
extern "C" {
    fn net_start(url: &str);
    fn net_send(s: &str);
    fn net_read() -> String;
}
impl Network {
    fn start(&mut self, address: &str) {
        self.started = true;
        self.status = "Connecting…".into();
        #[cfg(target_arch = "wasm32")]
        net_start(address);
        #[cfg(not(target_arch = "wasm32"))]
        {
            let (tx, rx) = std::sync::mpsc::channel::<String>();
            let (messages, received) = std::sync::mpsc::channel();
            let address = address.to_owned();
            self.outgoing = Some(tx);
            self.incoming = Some(std::sync::Mutex::new(received));
            std::thread::spawn(move || {
                use std::{
                    io::{Read, Write},
                    net::TcpStream,
                    time::Duration,
                };
                let result = (|| -> std::io::Result<()> {
                    let mut socket = TcpStream::connect(&address)?;
                    socket.set_nodelay(true)?;
                    socket.set_read_timeout(Some(Duration::from_millis(2)))?;
                    socket.write_all(b"{\"type\":\"join\",\"version\":1}\n")?;
                    let mut buffer = String::new();
                    let mut bytes = [0u8; 65536];
                    loop {
                        while let Ok(s) = rx.try_recv() {
                            socket.write_all(s.as_bytes())?;
                            socket.write_all(b"\n")?;
                        }
                        match socket.read(&mut bytes) {
                            Ok(0) => break,
                            Ok(n) => {
                                buffer.push_str(&String::from_utf8_lossy(&bytes[..n]));
                                if buffer.len() > 1_000_000 {
                                    break;
                                }
                                while let Some(i) = buffer.find('\n') {
                                    let s = buffer.drain(..=i).collect::<String>();
                                    if messages.send(s).is_err() {
                                        return Ok(());
                                    }
                                }
                            }
                            Err(e)
                                if matches!(
                                    e.kind(),
                                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                                ) => {}
                            Err(e) => return Err(e),
                        }
                        std::thread::sleep(Duration::from_millis(1));
                    }
                    Ok(())
                })();
                let message = match result {
                    Ok(()) => "Disconnected".into(),
                    Err(e) => format!("Connection failed: {e}"),
                };
                let _ = messages
                    .send(serde_json::json!({"type":"error","message":message}).to_string());
            });
        }
    }
    fn send(&self, s: &str) {
        #[cfg(target_arch = "wasm32")]
        net_send(s);
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(tx) = &self.outgoing {
            let _ = tx.send(s.into());
        }
    }
    fn read(&self) -> Vec<String> {
        #[cfg(target_arch = "wasm32")]
        {
            serde_json::from_str(&net_read()).unwrap_or_default()
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.incoming
                .as_ref()
                .map(|rx| rx.lock().unwrap().try_iter().take(120).collect())
                .unwrap_or_default()
        }
    }
}
pub fn tick(world: &mut World) {
    let options = world.resource::<crate::runtime::Options>().clone();
    if options.connect.is_empty() {
        return;
    }
    let now = world.resource::<Time<Real>>().elapsed_secs_f64();
    world.resource_scope(|world,mut net:Mut<Network>|{
        if !net.started{net.start(&options.connect);}
        for raw in net.read(){let Ok(v)=serde_json::from_str::<serde_json::Value>(&raw)else{continue;};
            match v["type"].as_str().unwrap_or(""){
                "welcome"=>{let mut g=world.resource_mut::<crate::arena::Game>();g.network=true;g.network_id=v["id"].as_u64().unwrap_or(0) as u32;net.status="Connected".into();info!("Multiplayer connected as hotdog {}",g.network_id);},
                "error"=>{net.status=v["message"].as_str().unwrap_or("Disconnected").into();warn!("{}",net.status);},
                "snapshot"=>{
                    crate::arena::apply_snapshot(world,&v);
                    let id=world.resource::<crate::arena::Game>().network_id;
                    let round=v["round"].as_u64().unwrap_or(0);
                    if round!=net.round{net.round=round;net.last_shot=0;for (_, (entity,_)) in net.remotes.drain(){world.entity_mut(entity).despawn();}}
                    if let Some(shots)=v["shots"].as_array(){for shot in shots{
                        let shot_id=shot["id"].as_u64().unwrap_or(0);if shot_id<=net.last_shot{continue;}net.last_shot=shot_id;
                        if shot["owner"].as_u64()==Some(id as u64){continue;}
                        let point=|key:&str|->Option<Vec3>{let p=shot[key].as_array()?;if p.len()!=3{return None;}Some(Vec3::new(p[0].as_f64()? as f32,p[1].as_f64()? as f32,p[2].as_f64()? as f32))};
                        if let (Some(a),Some(b))=(point("a"),point("b")){crate::arena::remote_shot(world,a,b);}
                    }}
                    if let Some(players)=v["players"].as_array(){
                        let present:Vec<u32>=players.iter().filter_map(|p|p["id"].as_u64().map(|id|id as u32)).collect();
                        let gone:Vec<u32>=net.remotes.keys().filter(|id|!present.contains(id)).copied().collect();for id in gone{if let Some((entity,_))=net.remotes.remove(&id){world.entity_mut(entity).despawn();}}
                        for p in players{
                            let other=p["id"].as_u64().unwrap_or(0) as u32;if other==id&&!options.demo{continue;}
                            let Some(coords)=p["p"].as_array()else{continue;};if coords.len()!=3{continue;}
                            let point=Vec3::new(coords[0].as_f64().unwrap_or(0.) as f32,coords[1].as_f64().unwrap_or(0.) as f32,coords[2].as_f64().unwrap_or(0.) as f32);
                            let infected=p["infected"].as_bool().unwrap_or(false);
                            if net.remotes.get(&other).is_some_and(|entry|entry.1!=infected){let (entity,_)=net.remotes.remove(&other).unwrap();world.entity_mut(entity).despawn();}
                            let entry=net.remotes.entry(other).or_insert_with(||(crate::arena::remote_hotdog(world,point,infected,other),infected));
                            let alive=p["alive"].as_bool().unwrap_or(true);
                            if let Some(mut tr)=world.get_mut::<Transform>(entry.0){tr.translation=tr.translation.lerp(point+if alive{Vec3::ZERO}else{Vec3::Y*0.025},0.7);tr.rotation=Quat::from_rotation_y(p["yaw"].as_f64().unwrap_or(0.) as f32)*if alive{Quat::IDENTITY}else{Quat::from_rotation_z(1.57)};}
                            world.entity_mut(entry.0).insert(if p["consumed"].as_bool().unwrap_or(false){Visibility::Hidden}else{Visibility::Visible});
                            crate::player_model::animate(world,entry.0,now as f32,true,alive);
                        }
                    }
                },_=>{}
            }
        }
        // Events are sent immediately; pose packets are limited to 30 Hz.
        let g=world.resource::<crate::arena::Game>();
        if g.network&&(now-net.last_send>1./30.||g.pending_shot||g.pending_bite||g.pending_pickup.is_some()){
            net.last_send=now;
            net.send(&serde_json::json!({"type":"input","p":g.position.to_array(),"yaw":g.yaw,"direction":g.direction.to_array(),"weapon":g.weapon as usize,"fire":g.pending_shot,"eat":g.pending_bite,"pickup":g.pending_pickup}).to_string());
        }
    });
}
