// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 David Nunes-Childs
//! Many hotdogs: what a Free For All of 64, 128 and 256 bots costs the simulation and the frames (see "Many hotdogs"
//! in the README). Not a check: it prints a table, and is run by hand, in release:
//!
//!   STRESS_MAPS=DIR cargo test --release -p kitchen-sim -- --ignored many_hotdogs --nocapture
//!
//! DIR holds the maps of `tools/big-maps.mjs` (counter-siege-2x4.json and so on). Each case plays STRESS_SECONDS (30)
//! of an all-bot round at the server's 60 steps a second, and every second step makes the frame the server would
//! (`replay::snapshot`, `Frame::state`) and encodes it once against the state two frames back, as for a client that
//! acknowledges every frame (`net::encode_frame`).
use std::time::Instant;

use crate::feast::Feast;
use crate::map::Map;
use crate::net;
use crate::rules::Rules;

fn ms(mut v: Vec<f64>) -> (f64, f64, f64) {
    v.sort_by(f64::total_cmp);
    let mean = v.iter().sum::<f64>() / v.len().max(1) as f64;
    (mean, v[(v.len() - 1) * 99 / 100], v[v.len() - 1])
}

fn case(title: &str, map: Map, hotdogs: usize, seconds: f64) {
    let (x0, z0, x1, z1) = (map.bounds[0], map.bounds[1], map.bounds[2], map.bounds[3]);
    crate::prof::take();
    let built = Instant::now();
    let mut feast = Feast::with_map(map, true);
    feast.set_rules(Rules::parse(&format!("mode=ffa ammo=inf hotdogs={hotdogs}")));
    let built = built.elapsed().as_secs_f64();
    assert_eq!(feast.players.len(), hotdogs);
    let (mut steps, mut states, mut encodes, mut sizes) = (vec![], vec![], vec![], vec![]);
    let mut whole = 0;
    let mut history: Vec<net::State> = vec![];
    let (mut kills, mut rounds_most) = (0u32, 0usize);
    let mut alive_before = feast.players.iter().filter(|p| p.alive).count();
    for step in 0..(seconds * 60.) as u32 {
        let t = Instant::now();
        feast.tick(1. / 60.);
        steps.push(t.elapsed().as_secs_f64() * 1e3);
        let alive = feast.players.iter().filter(|p| p.alive).count();
        kills += alive_before.saturating_sub(alive) as u32;
        alive_before = alive;
        rounds_most = rounds_most.max(feast.projectiles.len());
        if step % 2 == 1 {
            let t = Instant::now();
            let frame = crate::replay::snapshot(&feast, None, |_| "red".into());
            let state = frame.state();
            states.push(t.elapsed().as_secs_f64() * 1e3);
            let header = net::Header { tick: step, base: 0, ack: 0, checksum: state.checksum(), elapsed: feast.elapsed, mine: None };
            let events = net::Events::default();
            if history.is_empty() {
                whole = net::encode_frame(&header, None, &state, &events).len();
            }
            let base = history.len().checked_sub(2).map(|i| &history[i]);
            let t = Instant::now();
            let bytes = net::encode_frame(&header, base, &state, &events);
            encodes.push(t.elapsed().as_secs_f64() * 1e3);
            if base.is_some() {
                sizes.push(bytes.len() as f64);
            }
            history.push(state);
            if history.len() > 4 {
                history.remove(0);
            }
        }
    }
    let total: f64 = steps.iter().sum();
    let spans = crate::prof::take();
    if std::env::var("STRESS_SPANS").is_ok() {
        for (name, ms, calls) in spans {
            println!("    {name}: {:.0}% of the steps' time, {calls} calls, {:.3} ms a call", 100. * ms / total, ms / calls.max(1) as f64);
        }
    }
    let (step, step99, step_most) = ms(steps);
    let (state, ..) = ms(states);
    let (encode, ..) = ms(encodes);
    let (size, size99, _) = ms(sizes);
    // A second of the server: 60 steps, 30 states, and 30 frames encoded for each of `hotdogs` clients.
    let core = (60. * step + 30. * state + 30. * encode * hotdogs as f64) / 10.;
    println!(
        "| {title} | {:.0} m² | {hotdogs} | {step:.2} | {step99:.2} | {step_most:.1} | {state:.2} | {encode:.3} | {:.1} | {:.1} | {:.1} | {core:.0}% | {kills} | {rounds_most} | {built:.1} |",
        (x1 - x0) * (z1 - z0),
        size * 30. / 1000.,
        size99 / 1000.,
        whole as f64 / 1000.,
    );
}

#[test]
#[ignore = "a measurement, run by hand in release"]
fn many_hotdogs() {
    let dir = std::env::var("STRESS_MAPS").unwrap_or_default();
    let seconds = std::env::var("STRESS_SECONDS").ok().and_then(|s| s.parse().ok()).unwrap_or(30.);
    let load = |name: &str| -> Map {
        if name.is_empty() {
            return Map::bundled();
        }
        let text = std::fs::read_to_string(format!("{dir}/{name}.json")).unwrap_or_else(|e| panic!("{dir}/{name}.json: {e}"));
        Map::parse(&text).unwrap_or_else(|e| panic!("{name}: {e}"))
    };
    println!("| Map | Area | Hotdogs | Step ms (mean) | Step ms (99th) | Step ms (worst) | State ms | Encode ms a client | KB/s a client | Frame KB (99th) | Whole frame KB | One core, all clients | Deaths | Most rounds in the air | Setting out s |");
    println!("| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |");
    let only = std::env::var("STRESS_ONLY").unwrap_or_default();
    for (map, hotdogs) in [("", 5), ("", 16), ("", 32), ("", 64), ("counter-siege-2x4", 32), ("counter-siege-2x4", 64), ("counter-siege-2x4", 128), ("counter-siege-3x8", 64), ("counter-siege-3x8", 128), ("counter-siege-3x8", 256), ("counter-siege-4x11", 128), ("counter-siege-4x11", 256)] {
        let title = if map.is_empty() { "counter-siege" } else { map };
        if !only.is_empty() && !format!("{title}:{hotdogs}").contains(&only) {
            continue;
        }
        if !map.is_empty() && dir.is_empty() {
            continue;
        }
        case(title, load(map), hotdogs, seconds);
    }
}
