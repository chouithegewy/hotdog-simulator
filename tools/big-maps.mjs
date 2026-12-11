// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 David Nunes-Childs
// Bigger maps out of a map: the map laid out again and again, side by side, as one counter. For trying many hotdogs
// on a large map (see "Many hotdogs" in the README). No dependencies; Node 22+.
//
//   node tools/big-maps.mjs assets/maps/counter-siege.json OUT_DIR 2x4 3x8 4x11
//
// Each COLSxROWS writes OUT_DIR/<name>-<COLS>x<ROWS>.json: COLS copies along x and ROWS along z, every place and
// rectangle of the map moved by its copy's offset, the bounds grown to hold them all.
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { basename, join } from 'node:path';

const LIMITS = { starts: 16, spawns: 64, pickups: 256, sinks: 16, zones: 16 };

/** `map` laid out `cols` by `rows` times. Every `p` ([x, z], or [x, y, z]) and `rect` ([x0, z0, x1, z1]) moves. */
export function tiled(map, cols, rows) {
  const [x0, z0, x1, z1] = map.bounds, w = x1 - x0, d = z1 - z0;
  const round = v => Math.round(v * 1e4) / 1e4;
  const moved = (value, dx, dz) => {
    if (Array.isArray(value)) return value.map(v => moved(v, dx, dz));
    if (!value || typeof value !== 'object') return value;
    const out = {};
    for (const [key, v] of Object.entries(value)) {
      if (key === 'p' && Array.isArray(v) && v.length === 2) out[key] = [round(v[0] + dx), round(v[1] + dz)];
      else if (key === 'p' && Array.isArray(v) && v.length === 3) out[key] = [round(v[0] + dx), v[1], round(v[2] + dz)];
      else if (key === 'rect' && Array.isArray(v) && v.length === 4) out[key] = [round(v[0] + dx), round(v[1] + dz), round(v[2] + dx), round(v[3] + dz)];
      else out[key] = moved(v, dx, dz);
    }
    return out;
  };
  const out = { ...map, name: `${map.name} ${cols}x${rows}`, bounds: [x0, z0, round(x0 + w * cols), round(z0 + d * rows)] };
  for (const [key, list] of Object.entries(map)) {
    if (!Array.isArray(list) || key === 'bounds') continue;
    out[key] = [];
    for (let row = 0; row < rows; row++) for (let col = 0; col < cols; col++) out[key].push(...moved(list, w * col, d * row));
    // The map format's limits (crates/kitchen-sim/src/map.rs): a list too long keeps entries spread evenly over it.
    const limit = LIMITS[key], all = out[key];
    if (limit && all.length > limit) out[key] = Array.from({ length: limit }, (_, i) => all[Math.floor(i * all.length / limit)]);
  }
  return out;
}

if (import.meta.url === `file://${process.argv[1]}`) {
  const [source, dir, ...sizes] = process.argv.slice(2);
  if (!source || !dir || !sizes.length) { console.error('usage: big-maps.mjs MAP.json OUT_DIR COLSxROWS ...'); process.exit(2); }
  const map = JSON.parse(await readFile(source, 'utf8'));
  await mkdir(dir, { recursive: true });
  for (const size of sizes) {
    const [cols, rows] = size.split('x').map(Number);
    const file = join(dir, `${basename(source, '.json')}-${cols}x${rows}.json`);
    const big = tiled(map, cols, rows);
    await writeFile(file, JSON.stringify(big) + '\n');
    const [x0, z0, x1, z1] = big.bounds;
    console.log(`${file}: ${(x1 - x0).toFixed(1)} m by ${(z1 - z0).toFixed(1)} m, ${((x1 - x0) * (z1 - z0)).toFixed(0)} m2`);
  }
}
