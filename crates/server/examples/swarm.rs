// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 David Nunes-Childs
//! Many players at once, over real sockets: each a WebSocket to a running server's `/ws` that joins as a client
//! without a page does, decodes every frame against the frames it has acknowledged (kitchen_sim::net, as the game
//! does), and sends a command a step: wandering, turning, jumping now and then, the trigger held in bursts. For
//! trying a round of far more than five people (README, "Many hotdogs").
//!
//!   hotdog-server --one-game --dev --port 8155 --stats 5 --map MAP.json
//!   cargo run --release --example swarm -- ws://127.0.0.1:8155/ws 256 30 "mode=ffa hotdogs=256"
//!
//! The arguments: the server's game socket, how many players, how many seconds, and the sandbox the first asks a --dev
//! server for (its words as the address's: `mode=ffa hotdogs=256`), which every one after it then joins. SWARM_WALK
//! and SWARM_FIRE in the environment say how much of the time a player walks and holds the trigger (0.85 and 0.35). Every five
//! seconds and at the end it says what the players saw: how many are in, frames a second each (the server's send rate
//! is what they should get), the longest wait between two frames, KB/s each, how far behind its newest command the
//! server's acknowledgement was (in commands: steps of lag there and back), frames that could not be decoded and whole
//! frames asked for. The server's own `--stats` says what the round cost it.
use futures_util::{SinkExt, StreamExt};
use kitchen_sim::net::{self, Batch, Command, State, button};
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};
use tokio_tungstenite::tungstenite::Message;

#[derive(Default)]
struct Seen {
    joined: AtomicU64,
    refused: AtomicU64,
    closed: AtomicU64,
    frames: AtomicU64,
    bytes: AtomicU64,
    broken: AtomicU64,
    whole: AtomicU64,
    /// The longest wait between two frames, in microseconds; the sum and count of how many commands behind the ack was.
    gap: AtomicU64,
    behind: AtomicU64,
    acks: AtomicU64,
    hotdogs: AtomicU64,
    sent: AtomicU64,
}

/// A number in 0..1 from a seed, the same every time.
fn chance(seed: u64) -> f32 {
    let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03;
    x ^= x >> 29;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 32;
    (x >> 40) as f32 / (1u64 << 24) as f32
}

async fn player(url: String, index: u64, sandbox: Option<serde_json::Value>, seen: Arc<Seen>, until: Instant) {
    let Ok((socket, _)) = tokio_tungstenite::connect_async(&url).await else {
        seen.refused.fetch_add(1, Relaxed);
        return;
    };
    let (mut out, mut inbox) = socket.split();
    let mut join = serde_json::json!({"type": "join", "version": net::PROTOCOL, "name": format!("Swarm {index}")});
    if let Some(sandbox) = sandbox {
        join["sandbox"] = sandbox;
    }
    if out.send(Message::Text(join.to_string().into())).await.is_err() {
        seen.refused.fetch_add(1, Relaxed);
        return;
    }
    // (How much of the time a player walks and holds the trigger: SWARM_WALK and SWARM_FIRE, 0 to 1.)
    let knob = |name: &str, usual: f32| std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(usual);
    let (walk, fire) = (knob("SWARM_WALK", 0.85), knob("SWARM_FIRE", 0.35));
    let started = Instant::now();
    let mut states: VecDeque<(u32, State)> = VecDeque::new();
    let (mut newest, mut resync, mut seq, mut last_frame, mut joined, mut hz) = (0u32, false, 0u32, None::<Instant>, false, net::TICK_HZ as f64);
    let mut recent: VecDeque<Command> = VecDeque::new();
    let mut step = tokio::time::interval(Duration::from_secs_f64(1. / hz));
    step.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            _ = tokio::time::sleep_until(until.into()) => break,
            _ = step.tick(), if joined => {
                // A command a step: a walk that changes heading every few seconds, a slow turn, bursts of the trigger.
                seq += 1;
                let t = started.elapsed().as_secs_f32();
                let leg = (t / 3.) as u64;
                let heading = chance(index * 7919 + leg) * std::f32::consts::TAU;
                let stick = glam::Vec2::new(heading.cos(), heading.sin()) * if chance(index * 31 + leg) < walk { 1. } else { 0. };
                let yaw = t * (0.4 + chance(index)) + index as f32;
                let mut buttons = 0;
                if chance(index * 131 + (t * 2.) as u64) < fire {
                    buttons |= button::FIRE;
                }
                if seq % 97 == (index % 97) as u32 {
                    buttons |= button::JUMP;
                }
                recent.push_back(Command::new(seq, stick, yaw, (t * 0.7).sin() * 0.3, buttons, 1 + (index % 4) as u8, None));
                while recent.len() > 3 {
                    recent.pop_front();
                }
                let batch = Batch { ack: newest, resync, time: started.elapsed().as_millis() as u32, commands: recent.iter().copied().collect() };
                if out.send(Message::Binary(batch.encode().into())).await.is_err() {
                    break;
                }
                seen.sent.fetch_add(1, Relaxed);
            }
            message = inbox.next() => {
                let Some(Ok(message)) = message else { break };
                match message {
                    Message::Text(text) => {
                        let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { continue };
                        match v["type"].as_str() {
                            Some("welcome") => {
                                joined = true;
                                hz = v["tick"].as_f64().unwrap_or(hz);
                                step = tokio::time::interval(Duration::from_secs_f64(1. / hz));
                                step.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                                seen.joined.fetch_add(1, Relaxed);
                            }
                            // (A new map: what was decoded of the old one is no base for the new.)
                            Some("map") => {
                                states.clear();
                                newest = 0;
                            }
                            Some("error") => {
                                if !joined {
                                    seen.refused.fetch_add(1, Relaxed);
                                    eprintln!("player {index} refused: {}", v["message"].as_str().unwrap_or(""));
                                    return;
                                }
                            }
                            _ => {}
                        }
                    }
                    Message::Binary(bytes) => {
                        seen.bytes.fetch_add(bytes.len() as u64, Relaxed);
                        let Ok((tick, base)) = net::peek_frame(&bytes) else {
                            seen.broken.fetch_add(1, Relaxed);
                            continue;
                        };
                        if tick <= newest {
                            continue;
                        }
                        let against = if base == 0 { None } else { states.iter().find(|(t, _)| *t == base).map(|(_, s)| s) };
                        if base != 0 && against.is_none() {
                            resync = true;
                            seen.broken.fetch_add(1, Relaxed);
                            continue;
                        }
                        match net::decode_frame(&bytes, against) {
                            Ok((header, state, _)) if state.checksum() == header.checksum => {
                                if base == 0 {
                                    resync = false;
                                    seen.whole.fetch_add(1, Relaxed);
                                }
                                if index == 0 {
                                    seen.hotdogs.store(net::Frame::from_state(&state, header.elapsed).players.len() as u64, Relaxed);
                                }
                                seen.behind.fetch_add(seq.saturating_sub(header.ack) as u64, Relaxed);
                                seen.acks.fetch_add(1, Relaxed);
                                states.push_back((tick, state));
                                while states.len() > 64 {
                                    states.pop_front();
                                }
                                newest = tick;
                                seen.frames.fetch_add(1, Relaxed);
                                let now = Instant::now();
                                if let Some(last) = last_frame {
                                    seen.gap.fetch_max((now - last).as_micros() as u64, Relaxed);
                                }
                                last_frame = Some(now);
                            }
                            _ => {
                                resync = true;
                                seen.broken.fetch_add(1, Relaxed);
                            }
                        }
                    }
                    Message::Close(_) => break,
                    _ => {}
                }
            }
        }
    }
    if Instant::now() < until {
        seen.closed.fetch_add(1, Relaxed);
    }
    let _ = out.close().await;
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(url), Some(count), Some(seconds)) = (args.first().cloned(), args.get(1).and_then(|n| n.parse::<u64>().ok()), args.get(2).and_then(|n| n.parse::<u64>().ok())) else {
        eprintln!("usage: swarm ws://HOST:PORT/ws PLAYERS SECONDS [\"mode=ffa hotdogs=256 ...\"]");
        std::process::exit(2);
    };
    let sandbox = args.get(3).map(|words| {
        let mut asked = serde_json::Map::new();
        asked.insert("sandbox".into(), "".into());
        for word in words.split_whitespace() {
            let (key, value) = word.split_once('=').unwrap_or((word, ""));
            asked.insert(key.into(), value.into());
        }
        serde_json::Value::Object(asked)
    });
    let seen = Arc::new(Seen::default());
    let until = Instant::now() + Duration::from_secs(seconds);
    let mut tasks = vec![];
    for index in 0..count {
        tasks.push(tokio::spawn(player(url.clone(), index, sandbox.clone().filter(|_| index == 0), seen.clone(), until)));
        // The first sets the sandbox up before anyone else arrives; the rest come in a few a moment.
        tokio::time::sleep(Duration::from_millis(if index == 0 { 700 } else { 8 })).await;
    }
    let say = |label: &str, seconds: f64, players: u64| {
        let take = |a: &AtomicU64| a.swap(0, Relaxed);
        let (frames, bytes, acks) = (take(&seen.frames), take(&seen.bytes), take(&seen.acks));
        let each = players.max(1) as f64;
        println!(
            "{label}: {} in ({} refused, {} dropped), {} hotdogs in the round; each got {:.1} frames/s, {:.1} KB/s ({:.0} bytes a frame), sent {:.1} commands/s; longest wait for a frame {:.0} ms; ack {:.1} commands behind; {} undecodable, {} whole",
            seen.joined.load(Relaxed),
            seen.refused.load(Relaxed),
            seen.closed.load(Relaxed),
            seen.hotdogs.load(Relaxed),
            frames as f64 / seconds / each,
            bytes as f64 / 1024. / seconds / each,
            bytes as f64 / frames.max(1) as f64,
            take(&seen.sent) as f64 / seconds / each,
            take(&seen.gap) as f64 / 1000.,
            take(&seen.behind) as f64 / acks.max(1) as f64,
            take(&seen.broken),
            take(&seen.whole),
        );
    };
    let mut last = Instant::now();
    while Instant::now() + Duration::from_secs(5) < until {
        tokio::time::sleep(Duration::from_secs(5)).await;
        let players = seen.joined.load(Relaxed) - seen.closed.load(Relaxed);
        say(&format!("{:3.0} s", (Instant::now() + Duration::from_secs(seconds) - until).as_secs_f64()), last.elapsed().as_secs_f64(), players);
        last = Instant::now();
    }
    for task in tasks {
        let _ = task.await;
    }
    say("end", last.elapsed().as_secs_f64(), seen.joined.load(Relaxed));
    if seen.refused.load(Relaxed) > 0 || seen.joined.load(Relaxed) < count {
        std::process::exit(1);
    }
}
