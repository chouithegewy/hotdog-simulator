# Hotdog Simulator

A first-person kitchen survival game with five detailed hotdog players. Survive one zombie alley-cat wave together. When the wave is cleared, the food emergency begins: **the only food left is the other hotdogs**. Friendly fire turns on, everyone's HP drains from hunger, and eating a rival restores health. The last hotdog standing wins.

Copyright (C) 2026 David Nunes-Childs. Original project work is licensed under **GPL-3.0-only**, a copyleft license. See [LICENSE](LICENSE), [COPYRIGHT](COPYRIGHT), and [asset notices](THIRD_PARTY_NOTICES.md).

## Five-player demo

```sh
cargo build --release --target x86_64-unknown-linux-gnu --target-dir target-native
./target-native/x86_64-unknown-linux-gnu/release/hotdog-simulator --demo
```

All five hotdogs are active AI players in the demo. The camera shows their detailed bodies and identity colors. They clear exactly six zombies, an alert announces the food shortage and free for all, and an opening betrayal demonstrates friendly fire. Five HP bars stay at the top of the screen. Hunger steadily lowers HP; hotdogs hunt, bite, and consume fallen rivals to recover health. The demo declares one winner and replays after eight seconds. Enter also restarts a finished round.

For interactive play, use `--skip-intro`: you control one hotdog alongside four bots. Two yellow-edged ramps lead from the counter to the raised turret deck. Walk up either ramp; jumping is not required.

## Controls

Click the game to capture the mouse. WASD moves; Space jumps; Esc releases the mouse. E collects weapons or eats a nearby fallen hotdog. F bites a nearby hotdog during free for all. Left mouse fires; the knife also bites during free for all. Keys 1–5 select knife, pulse pistol, sniper, flamethrower, and bazooka. Right mouse toggles the sniper scope.

Teammates cannot damage each other during the zombie wave. Free for all enables player damage. Bites restore a portion of the damage as HP; a fallen body can be consumed once. Dead players stop moving and fighting. Round replay resets health, food, enemies, weapons, and player bodies.

## Detailed original player models

The live game shares high-resolution curved casing, sculpted split buns, raised mustard, smooth facial details, rounded limbs, and animated walking across five player colors. Original 2048 × 2048 albedo, normal, and roughness maps supply the food materials.

The original animated glTF model is included at [assets/models/hotdog-player.glb](assets/models/hotdog-player.glb), with its editable procedural source in [tools/build_hotdog_player.py](tools/build_hotdog_player.py). Rebuild the model with `python3 tools/build_hotdog_player.py`. Rebuild its 2K food maps with `/usr/bin/python3 tools/build_food_materials.py --size 2048` (Pillow required). See [model notes](assets/models/README.md).

## Browser

Install the Rust `wasm32-unknown-unknown` target and wasm-bindgen CLI version matching Cargo.lock, then:

```sh
cargo build --release --target wasm32-unknown-unknown --target-dir target-map-release
wasm-bindgen --target web --out-name hotdog_simulator --out-dir pkg target-map-release/wasm32-unknown-unknown/release/hotdog-simulator.wasm
python3 -m http.server 8000
```

Open <http://localhost:8000/?demo> for the automatic five-player demo or <http://localhost:8000/?play> to play. WebGL 2 is required. Native play needs a graphical session and Bevy's Linux libraries (X11/Wayland, ALSA, and udev). CPU renderers disable shadow maps. The scope is generated in memory and has no external UI image dependency.

## Multiplayer

```sh
node tools/network/server.mjs
```

Connect at <http://localhost:8000/?mp>, or run:

```sh
./target-native/x86_64-unknown-linux-gnu/release/hotdog-simulator --skip-intro --connect 127.0.0.1:9002
```

The server maintains five active hotdogs. Joining humans take over bot slots; bots take over disconnected players. The server owns the wave, HP, starvation, eating, ammunition, friendly fire, and winner. Browsers use WebSockets on 9001; native clients use TCP on 9002. For LAN play, run the server with `--host 0.0.0.0` and connect using the host's LAN address. A browser can set `?mp&server=ws://HOST:9001`. HTTPS hosting needs a `wss://` endpoint. Server `--demo` enables automatic play for connected spectators.

## Checks

```sh
cargo test --manifest-path crates/kitchen-sim/Cargo.toml
node tools/network/simulation.test.mjs
node tools/network/transport.test.mjs
```

With the HTTP server running, verify the rendered demo using:

```sh
HOTDOG_CHECK_SCREENSHOTS=0 node tools/check_feast.mjs 'http://127.0.0.1:8000/?demo&check=feast'
```

The Chrome check watches all five actors, the complete zombie wave, food emergency, friendly fire, hunger, eating, the winner, and round replay. Remove `HOTDOG_CHECK_SCREENSHOTS=0` to capture a rendered preview. Chrome defaults to `/opt/google/chrome/chrome`; set `CHROME_PATH` otherwise. Logs and sampled player states are written to `/tmp/hotdog-feast-check`, or `HOTDOG_CHECK_OUTPUT`.

## Optional legacy breakfast scene

The supplied legacy human model files are included with their separate copyright and licensing notes and can enable the original breakfast cinematic. Native startup detects `assets/maya.glb`; the browser uses `?intro`. Those scanned humans are not required by the game or demo and are outside the GPL grant; their inclusion does not grant additional redistribution rights. See [character provenance](assets/CHARACTER_CREDITS.md) and [third-party restrictions](THIRD_PARTY_NOTICES.md). Raw photographs, build caches, credentials, browser output, and compiled binaries are excluded from Git.
