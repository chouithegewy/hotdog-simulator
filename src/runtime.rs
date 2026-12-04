// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 David Nunes-Childs
use bevy::prelude::*;

#[derive(Resource, Default, Clone)]
pub struct Options {
    pub skip_intro: bool,
    pub profile: bool,
    pub profile_path: String,
    pub connect: String,
    pub uncapped: bool,
    pub demo: bool,
}
impl Options {
    pub fn read() -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let args: Vec<String> = std::env::args().collect();
            let value = |key: &str| {
                args.iter()
                    .position(|s| s == key)
                    .and_then(|i| args.get(i + 1))
                    .cloned()
                    .unwrap_or_default()
            };
            let demo = args.iter().any(|s| s == "--demo");
            Self {
                skip_intro: demo
                    || args.iter().any(|s| s == "--skip-intro")
                    || !std::path::Path::new("assets/maya.glb").exists(),
                profile: args.iter().any(|s| s == "--profile"),
                profile_path: value("--profile"),
                connect: value("--connect"),
                uncapped: args.iter().any(|s| s == "--uncapped"),
                demo,
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let raw = browser_options();
            let v: serde_json::Value = serde_json::from_str(&raw).unwrap_or_default();
            Self {
                skip_intro: v["skip"].as_bool().unwrap_or(false),
                demo: v["demo"].as_bool().unwrap_or(false),
                profile: v["profile"].as_bool().unwrap_or(false),
                uncapped: v["uncapped"].as_bool().unwrap_or(false),
                connect: v["connect"].as_str().unwrap_or("").into(),
                ..default()
            }
        }
    }
}
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(inline_js = "
export function browser_options(){const q=new URLSearchParams(location.search);const intro=q.has('intro');return JSON.stringify({skip:!intro||q.has('play')||q.has('mp')||q.has('demo'),demo:q.has('demo'),profile:q.has('profile'),uncapped:q.has('uncapped'),connect:q.get('server')||(q.has('mp')?`${location.protocol==='https:'?'wss':'ws'}://${location.hostname}:9001`:'')});}
")]
extern "C" {
    fn browser_options() -> String;
}

pub fn asset_directory() -> String {
    #[cfg(not(target_arch = "wasm32"))]
    if let Ok(exe) = std::env::current_exe() {
        let local = exe.parent().unwrap().join("assets");
        if local.is_dir() {
            return local.to_string_lossy().into();
        }
    }
    "assets".into()
}

pub fn software_lighting(
    adapter: Option<Res<bevy::render::renderer::RenderAdapterInfo>>,
    mut software: Local<Option<bool>>,
    mut points: Query<&mut PointLight>,
    mut spots: Query<&mut SpotLight>,
    mut directionals: Query<&mut DirectionalLight>,
) {
    let Some(adapter) = adapter else {
        return;
    };
    let software = *software.get_or_insert_with(|| {
        let cpu = format!("{:?}", adapter.device_type) == "Cpu";
        if cpu {
            info!("Software renderer: disabling shadow maps to keep the game responsive");
        }
        cpu
    });
    if !software {
        return;
    }
    for mut light in &mut points {
        if light.shadow_maps_enabled {
            light.shadow_maps_enabled = false;
        }
    }
    for mut light in &mut spots {
        if light.shadow_maps_enabled {
            light.shadow_maps_enabled = false;
        }
    }
    for mut light in &mut directionals {
        if light.shadow_maps_enabled {
            light.shadow_maps_enabled = false;
        }
    }
}
