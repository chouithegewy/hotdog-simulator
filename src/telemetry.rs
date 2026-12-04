// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 David Nunes-Childs
//! Engine frame times and main-camera submitted geometry, measured identically on both targets.
use bevy::{camera::visibility::VisibleEntities, prelude::*, render::renderer::RenderAdapterInfo};
use serde::Serialize;
use std::{any::TypeId, collections::HashMap};

#[derive(Resource, Default)]
pub struct Telemetry {
    samples: HashMap<String, Vec<f64>>,
    meshes: HashMap<AssetId<Mesh>, usize>,
    pub triangles: usize,
    pub instances: usize,
    pub fps: f64,
    tick: f64,
    pub done: bool,
}
#[derive(Serialize)]
struct Phase {
    frames: usize,
    fps: f64,
    median_ms: f64,
    p95_ms: f64,
    p99_ms: f64,
}
fn percentile(v: &[f64], p: f64) -> f64 {
    v[((v.len() - 1) as f64 * p).round() as usize]
}
impl Telemetry {
    fn report(&self, adapter: String, elapsed: f64) -> String {
        let mut phases = std::collections::BTreeMap::new();
        for (name, values) in &self.samples {
            if values.is_empty() {
                continue;
            }
            let mut sorted = values.clone();
            sorted.sort_by(f64::total_cmp);
            phases.insert(
                name,
                Phase {
                    frames: sorted.len(),
                    fps: 1000. * sorted.len() as f64 / sorted.iter().sum::<f64>(),
                    median_ms: percentile(&sorted, 0.5),
                    p95_ms: percentile(&sorted, 0.95),
                    p99_ms: percentile(&sorted, 0.99),
                },
            );
        }
        serde_json::to_string_pretty(&serde_json::json!({"adapter":adapter,"elapsed_seconds":elapsed,"triangles_last_frame":self.triangles,"mesh_instances_last_frame":self.instances,"geometry_definition":"main-camera visible mesh triangles, before batching; excludes shadow redraws","frame_budget_ms":8.3333,"phases":phases})).unwrap()
    }
}

pub fn sample(
    time: Res<Time<Real>>,
    options: Res<crate::runtime::Options>,
    game: Option<Res<crate::arena::Game>>,
    shift: Option<Res<crate::maya::BreakfastShift>>,
    assets: Res<Assets<Mesh>>,
    cameras: Query<(&Camera, &VisibleEntities)>,
    mesh_query: Query<&Mesh3d>,
    mut windows: Query<&mut Window>,
    adapter: Option<Res<RenderAdapterInfo>>,
    mut metrics: ResMut<Telemetry>,
    mut exit: MessageWriter<AppExit>,
) {
    let now = time.elapsed_secs_f64();
    let dt = time.delta_secs_f64() * 1000.;
    let phase = game
        .as_ref()
        .filter(|g| g.active())
        .map(|g| g.phase_name())
        .unwrap_or_else(|| shift.as_ref().map(|s| s.phase_name()).unwrap_or("Loading"));
    if options.profile && dt > 0. && now > 3. {
        metrics.samples.entry(phase.into()).or_default().push(dt);
    }
    if now - metrics.tick < 0.5 {
        return;
    }
    metrics.tick = now;
    metrics.fps = if dt > 0. { 1000. / dt } else { 0. };
    let mut triangles = 0;
    let mut instances = 0;
    for (camera, visible) in &cameras {
        if !camera.is_active {
            continue;
        }
        for &e in visible.get(TypeId::of::<Mesh3d>()) {
            let Ok(mesh) = mesh_query.get(e) else {
                continue;
            };
            let count = if let Some(n) = metrics.meshes.get(&mesh.0.id()) {
                *n
            } else {
                let Some(asset) = assets.get(&mesh.0) else {
                    continue;
                };
                let count = if asset.primitive_topology()
                    == bevy::render::render_resource::PrimitiveTopology::TriangleList
                {
                    asset
                        .indices()
                        .map(|i| i.len())
                        .unwrap_or_else(|| asset.count_vertices())
                        / 3
                } else {
                    0
                };
                metrics.meshes.insert(mesh.0.id(), count);
                count
            };
            triangles += count;
            instances += 1;
        }
    }
    metrics.triangles = triangles;
    metrics.instances = instances;
    let label = format!(
        "HOTDOG · {:.0} FPS · {:.2} ms · {} triangles · {} meshes",
        metrics.fps, dt, triangles, instances
    );
    for mut window in &mut windows {
        window.title = label.clone();
    }
    let state=game.as_ref().map(|g|serde_json::json!({"phase":g.phase_name(),"elapsed":g.elapsed,"position":g.position.to_array(),"yaw":g.yaw,"infected":g.infected,"weapon":g.weapon as usize,"ammo":g.ammo,"scoped":g.scoped,"score":g.score,"kills":g.kills,"players":g.online_count,"network":g.network,"demo":g.demo,"roster":g.roster,"alert":g.alert,"wave_spawned":g.feast.wave_spawned,"wave_kills":g.feast.wave_kills,"friendly_fire":g.feast.friendly_fire_events,"winner":g.feast.winner})).unwrap_or_default();
    publish_metrics(&label, &state.to_string());
    if options.profile && now > 80. && !metrics.done {
        metrics.done = true;
        let adapter = adapter
            .map(|a| format!("{} / {:?} / {:?}", a.name, a.backend, a.device_type))
            .unwrap_or_default();
        let report = metrics.report(adapter, now);
        #[cfg(not(target_arch = "wasm32"))]
        {
            let path = if options.profile_path.is_empty() {
                "reports/native-profile.json"
            } else {
                &options.profile_path
            };
            match std::fs::write(path, &report) {
                Ok(_) => info!("Profile saved: {path}"),
                Err(e) => error!("Profile write failed: {e}"),
            }
            exit.write(AppExit::Success);
        }
        #[cfg(target_arch = "wasm32")]
        {
            publish_profile(&report);
            let _ = &mut exit;
        }
    }
}
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(inline_js = "
export function publish_metrics(label,state){window.hotdogMetrics=label;if(new URLSearchParams(location.search).has('check'))window.hotdogState=JSON.parse(state);const el=document.getElementById('fps');if(el)el.textContent=label.replace('HOTDOG · ','');}
export function publish_profile(report){window.hotdogProfile=JSON.parse(report);console.info('HOTDOG_PROFILE_READY');}
")]
extern "C" {
    fn publish_metrics(label: &str, state: &str);
    fn publish_profile(report: &str);
}
#[cfg(not(target_arch = "wasm32"))]
fn publish_metrics(_: &str, _: &str) {}
