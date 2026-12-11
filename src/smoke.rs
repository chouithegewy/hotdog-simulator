// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 David Nunes-Childs
//! The smoke the bug spray leaves (kitchen_sim::feast `Smoke`: where each puff of the can ends, a cloud that swells
//! with every further puff and hangs for a while), as the game draws it: for each cloud a clump of soft grey lobes, its
//! size the cloud's, that swells into place, turns slowly and thins away as the cloud's time runs out. It is drawn
//! thick enough to hide whoever stands in or behind it, as the simulation has it (`Feast::smoked`: bots lose them, and
//! tags.rs hides their names). Single player reads the clouds from its own round; online the server says them beside
//! its frames (`hear`: `{type:'smoke',clouds}`).
use bevy::{light::NotShadowCaster, platform::collections::HashMap, prelude::*};
use kitchen_sim::feast::{SMOKE_LIFE, Smoke};

pub struct Plugin;

impl bevy::app::Plugin for Plugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Clouds>().add_systems(Update, draw);
    }
}

/// The server's word on the smoke: every cloud there is now.
pub fn hear(feast: &mut kitchen_sim::feast::Feast, message: &serde_json::Value) {
    if let Ok(clouds) = serde_json::from_value::<Vec<Smoke>>(message["clouds"].clone()) {
        feast.smokes = clouds;
    }
}

/// Seconds a cloud takes to swell to a new size, and the last seconds of its time, over which it thins away.
const SWELL: f32 = 6.;
const THIN: f32 = 3.;
/// Where a cloud's lobes sit, in radii from its middle, and how big each is, in radii.
const LOBES: [([f32; 3], f32); 7] = [
    ([0., 0., 0.], 0.86),
    ([0.42, 0.12, 0.1], 0.6),
    ([-0.38, 0.2, 0.22], 0.62),
    ([0.08, 0.3, -0.44], 0.58),
    ([-0.14, -0.2, -0.3], 0.6),
    ([0.2, -0.16, 0.4], 0.56),
    ([-0.05, 0.46, 0.05], 0.5),
];

/// The clouds drawn, by id, with the size each is shown at, and what they are all made of.
#[derive(Resource, Default)]
struct Clouds {
    by: HashMap<u32, (Entity, f32)>,
    made: Option<(Handle<Mesh>, Handle<StandardMaterial>)>,
}

/// The size a cloud is drawn at: towards its radius, a little a frame, and down to nothing over its last THIN seconds.
fn size(shown: f32, cloud: &Smoke, now: f32, dt: f32) -> f32 {
    let left = (SMOKE_LIFE - (now - cloud.born)).clamp(0., THIN) / THIN;
    let want = cloud.r * (0.35 + 0.65 * left);
    shown + (want - shown) * (1. - (-dt * SWELL).exp())
}

fn draw(
    mut commands: Commands,
    time: Res<Time>,
    game: Option<Res<crate::arena::Game>>,
    mut clouds: ResMut<Clouds>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut places: Query<&mut Transform>,
) {
    let (smokes, now): (&[Smoke], f32) = game.as_deref().map_or((&[], 0.), |g| (&g.feast.smokes, g.feast.elapsed));
    let clouds = &mut *clouds;
    clouds.by.retain(|id, (entity, _)| {
        let kept = smokes.iter().any(|c| c.id == *id);
        if !kept {
            commands.entity(*entity).despawn();
        }
        kept
    });
    if smokes.is_empty() {
        return;
    }
    let (mesh, material) = clouds
        .made
        .get_or_insert_with(|| {
            let smoke = StandardMaterial {
                base_color: Color::srgba(0.74, 0.77, 0.74, 0.78),
                alpha_mode: AlphaMode::Blend,
                perceptual_roughness: 1.,
                reflectance: 0.,
                // (Seen from inside too.)
                double_sided: true,
                cull_mode: None,
                ..default()
            };
            (meshes.add(Sphere::new(1.).mesh().ico(3).unwrap()), materials.add(smoke))
        })
        .clone();
    let dt = time.delta_secs().min(0.1);
    for cloud in smokes {
        let (entity, shown) = clouds.by.entry(cloud.id).or_insert_with(|| {
            let root = commands
                .spawn((Name::new("Smoke"), Transform::from_translation(Vec3::from_array(cloud.p)).with_scale(Vec3::splat(0.001)), Visibility::default()))
                .with_children(|root| {
                    for (at, r) in LOBES {
                        root.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(material.clone()), NotShadowCaster, Transform::from_translation(Vec3::from_array(at)).with_scale(Vec3::splat(r))));
                    }
                })
                .id();
            (root, 0.)
        });
        *shown = size(*shown, cloud, now, dt);
        if let Ok(mut place) = places.get_mut(*entity) {
            place.translation = Vec3::from_array(cloud.p);
            place.scale = Vec3::splat(shown.max(0.001));
            place.rotation = Quat::from_rotation_y(now * 0.25 + cloud.id as f32);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cloud_swells_towards_its_size_and_thins_away_at_the_end_of_its_time() {
        let cloud = Smoke { id: 1, p: [0.; 3], r: 0.2, born: 10. };
        let mut shown = 0.;
        for _ in 0..120 {
            shown = size(shown, &cloud, 11., 1. / 60.);
        }
        assert!((shown - 0.2).abs() < 0.001, "{shown}");
        assert!(size(0.2, &cloud, 10. + SMOKE_LIFE - 0.1, 1.) < 0.09);
    }

    #[test]
    fn the_servers_word_replaces_the_clouds_and_nonsense_is_passed_over() {
        let mut g = kitchen_sim::feast::Feast::new(false);
        hear(&mut g, &serde_json::json!({"type": "smoke", "clouds": [{"id": 3, "p": [0.1, 1., 2.9], "r": 0.12, "born": 4.5}]}));
        assert_eq!(g.smokes, vec![Smoke { id: 3, p: [0.1, 1., 2.9], r: 0.12, born: 4.5 }]);
        hear(&mut g, &serde_json::json!({"type": "smoke", "clouds": "thick"}));
        assert_eq!(g.smokes.len(), 1);
        hear(&mut g, &serde_json::json!({"type": "smoke", "clouds": []}));
        assert!(g.smokes.is_empty());
    }
}
