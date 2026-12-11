// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 David Nunes-Childs
//! The smoke the bug spray leaves (kitchen_sim::feast `Smoke`: where each puff of the can ends, a cloud that swells
//! with every further puff and hangs for a while), as the game draws it: for each cloud a drift of wisps, flat sheets
//! of a ragged, streaky haze (`haze`: made here, no file) that always face the eye, each turning and wandering at its
//! own pace, with thinner strands that rise off the top and vanish. The cloud swells into place and thins away as its
//! time runs out. Many sheets lie over one another in its middle, so it hides whoever stands in or behind it, as the
//! simulation has it (`Feast::smoked`: bots lose them, and tags.rs hides their names), while its edge is ragged and
//! see-through. Single player reads the clouds from its own round; online the server says them beside its frames
//! (`hear`: `{type:'smoke',clouds}`).
use bevy::{
    asset::RenderAssetUsages,
    image::{ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    light::NotShadowCaster,
    platform::collections::HashMap,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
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
/// A cloud's wisps: those of its body, and the strands that rise off it. The haze comes in a few kinds.
const BODY: u32 = 11;
const STRANDS: u32 = 6;
const KINDS: u32 = 3;
/// How see-through a sheet of the body is at its thickest, and a strand.
const THICK: [f32; 2] = [0.62, 0.34];

/// One sheet of haze in a cloud. Lengths are in the cloud's radii.
#[derive(Component)]
struct Wisp {
    /// Where it sits, and half its width and height.
    at: Vec3,
    size: Vec2,
    /// Its turn about the line of sight, in radians a second, and where in its wandering it began.
    spin: f32,
    phase: f32,
    /// For a strand: how fast it climbs, in trips a second. A body's sheet has none.
    rise: f32,
}

/// A number in 0..1 out of a whole number, the same every time.
fn chance(n: u32) -> f32 {
    let mut x = n.wrapping_mul(0x9E37_79B9) ^ 0x85EB_CA6B;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    x = x.wrapping_mul(0x297A_2D39);
    x ^= x >> 15;
    (x >> 8) as f32 / (1 << 24) as f32
}

/// The wisp `k` of the cloud `id`: the body's sheets fill the cloud, bigger towards the middle; the strands stand over it.
fn wisp(id: u32, k: u32) -> Wisp {
    let c = |n: u32| chance(id.wrapping_mul(131).wrapping_add(k * 17 + n));
    let spin = (0.12 + 0.3 * c(5)) * if c(6) < 0.5 { -1. } else { 1. };
    let phase = c(7) * std::f32::consts::TAU;
    if k < BODY {
        let (turn, up, out) = (c(0) * std::f32::consts::TAU, c(1) * 2. - 1., 0.62 * c(2).sqrt());
        let flat = (1. - up * up).sqrt();
        let half = 0.92 - 0.45 * out + 0.2 * c(3);
        Wisp { at: Vec3::new(turn.cos() * flat, up * 0.8, turn.sin() * flat) * out, size: Vec2::new(half * (0.8 + 0.5 * c(4)), half), spin, phase, rise: 0. }
    } else {
        let turn = c(0) * std::f32::consts::TAU;
        let out = 0.45 * c(2);
        Wisp { at: Vec3::new(turn.cos() * out, 0.35, turn.sin() * out), size: Vec2::new(0.26 + 0.14 * c(3), 0.5 + 0.25 * c(4)), spin: spin * 0.4, phase, rise: 0.09 + 0.07 * c(1) }
    }
}

/// Where a wisp is at `t` seconds, and how big: a body's sheet wanders and breathes about its place; a strand climbs
/// from the top of the cloud, swaying, growing out of nothing and back to nothing, again and again.
fn drifted(w: &Wisp, t: f32) -> (Vec3, Vec2) {
    let p = w.phase;
    if w.rise == 0. {
        let wander = Vec3::new((t * 0.5 + p).sin(), (t * 0.37 + p * 2.).sin(), (t * 0.43 + p * 3.).cos()) * 0.13;
        (w.at + wander, w.size * (1. + 0.14 * (t * 0.6 + p).sin()))
    } else {
        let climb = (t * w.rise + p).fract();
        let sway = Vec3::new((t * 0.9 + p + climb * 4.).sin(), 0., (t * 0.7 + p * 2. + climb * 3.).cos()) * (0.08 + 0.2 * climb);
        (w.at + Vec3::Y * climb * 1.25 + sway, w.size * (climb * std::f32::consts::PI).sin() * Vec2::new(1. - 0.4 * climb, 1.))
    }
}

/// A sheet of haze, `side` pixels square: white, and see-through by a billow of noise pulled about by more noise and
/// combed into streaks, that dies away towards the edge. `seed` picks which.
fn haze(side: u32, seed: u32) -> Image {
    let corner = |x: i32, y: i32, o: u32| chance((x as u32).wrapping_mul(7919) ^ (y as u32).wrapping_mul(104_729) ^ seed.wrapping_mul(1_000_003).wrapping_add(o * 977));
    let noise = |p: Vec2, o: u32| {
        let (cell, f) = (p.floor(), p - p.floor());
        let (x, y) = (cell.x as i32, cell.y as i32);
        let s = f * f * (Vec2::splat(3.) - 2. * f);
        let (a, b) = (corner(x, y, o) + (corner(x + 1, y, o) - corner(x, y, o)) * s.x, corner(x, y + 1, o) + (corner(x + 1, y + 1, o) - corner(x, y + 1, o)) * s.x);
        a + (b - a) * s.y
    };
    // (Four octaves; about 0..1.)
    let billow = |p: Vec2, o: u32| (0..4).map(|i| noise(p * (1 << i) as f32 + Vec2::splat(i as f32 * 19.7), o + i) / (1 << i) as f32).sum::<f32>() / 1.875;
    let mut data = Vec::with_capacity((side * side * 4) as usize);
    for y in 0..side {
        for x in 0..side {
            let p = (Vec2::new(x as f32, y as f32) + 0.5) / side as f32 * 2. - 1.;
            let pulled = p + (Vec2::new(billow(p * 1.4 + 9., 10), billow(p * 1.4 + 31., 20)) - 0.5) * 1.1;
            let body = billow(pulled * 1.9 + 50., 30);
            let streaks = 1. - (2. * billow(pulled * Vec2::new(1.3, 3.4) + 80., 40) - 1.).abs();
            let edge = (1. - p.length_squared()).clamp(0., 1.);
            let thick = edge * edge.sqrt() * (0.12 + 0.5 * body + 0.5 * streaks * streaks);
            let alpha = ((thick - 0.16) / 0.42).clamp(0., 1.);
            data.extend([255, 255, 255, (alpha * alpha * (3. - 2. * alpha) * 255.) as u8]);
        }
    }
    let mut image = Image::new(Extent3d { width: side, height: side, depth_or_array_layers: 1 }, TextureDimension::D2, data, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::default());
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor { mag_filter: ImageFilterMode::Linear, min_filter: ImageFilterMode::Linear, ..default() });
    image
}

/// The clouds drawn, by id, with the size each is shown at, and what they are all made of: the sheet, and its haze of
/// each kind, thick (the body's) and thin (a strand's).
#[derive(Resource, Default)]
struct Clouds {
    by: HashMap<u32, (Entity, f32)>,
    made: Option<(Handle<Mesh>, Vec<[Handle<StandardMaterial>; 2]>)>,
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
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    eyes: Query<&GlobalTransform, With<crate::maya::HotdogCamera>>,
    mut places: Query<&mut Transform, Without<Wisp>>,
    mut wisps: Query<(&Wisp, &mut Transform)>,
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
    let (mesh, hazes) = clouds.made.get_or_insert_with(|| {
        let hazes = (0..KINDS)
            .map(|kind| {
                let image = images.add(haze(128, kind));
                THICK.map(|alpha| {
                    materials.add(StandardMaterial {
                        base_color: Color::srgba(0.8, 0.83, 0.8, alpha),
                        base_color_texture: Some(image.clone()),
                        alpha_mode: AlphaMode::Blend,
                        perceptual_roughness: 1.,
                        reflectance: 0.,
                        // (A sheet has no thickness: light from behind it lights it as much as light from in front.)
                        double_sided: true,
                        cull_mode: None,
                        ..default()
                    })
                })
            })
            .collect();
        (meshes.add(Rectangle::new(2., 2.)), hazes)
    });
    let dt = time.delta_secs().min(0.1);
    for cloud in smokes {
        let (entity, shown) = clouds.by.entry(cloud.id).or_insert_with(|| {
            let root = commands
                .spawn((Name::new("Smoke"), Transform::from_translation(Vec3::from_array(cloud.p)).with_scale(Vec3::splat(0.001)), Visibility::default()))
                .with_children(|root| {
                    for k in 0..BODY + STRANDS {
                        let haze = &hazes[((cloud.id + k) % KINDS) as usize][(k >= BODY) as usize];
                        root.spawn((wisp(cloud.id, k), Mesh3d(mesh.clone()), MeshMaterial3d(haze.clone()), NotShadowCaster, Transform::from_scale(Vec3::ZERO)));
                    }
                })
                .id();
            (root, 0.)
        });
        *shown = size(*shown, cloud, now, dt);
        if let Ok(mut place) = places.get_mut(*entity) {
            place.translation = Vec3::from_array(cloud.p);
            place.scale = Vec3::splat(shown.max(0.001));
        }
    }
    // Every sheet faces the eye, turned about the line of sight, wherever its wandering has it now.
    let facing = eyes.iter().next().map_or(Quat::IDENTITY, |eye| eye.rotation());
    let t = time.elapsed_secs();
    for (wisp, mut place) in &mut wisps {
        let (at, size) = drifted(wisp, t);
        *place = Transform { translation: at, rotation: facing * Quat::from_rotation_z(wisp.phase + t * wisp.spin), scale: size.extend(1.) };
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
    fn a_clouds_body_fills_it_and_its_strands_rise_out_of_nothing_and_back() {
        for id in 0..40 {
            for k in 0..BODY + STRANDS {
                let w = wisp(id, k);
                for step in 0..200 {
                    let (at, size) = drifted(&w, step as f32 * 0.37);
                    assert!(size.x >= 0. && size.y >= 0. && size.max_element() < 1.7, "{id} {k} {size}");
                    if k < BODY {
                        assert!(at.length() < 0.9, "{id} {k} {at}");
                    } else {
                        assert!((0.3..1.7).contains(&at.y), "{id} {k} {at}");
                    }
                }
            }
            // A strand is nothing as it sets out.
            let w = wisp(id, BODY);
            let start = (1. - w.phase.fract()) / w.rise;
            assert!(drifted(&w, start + 0.001).1.max_element() < 0.01);
        }
    }

    #[test]
    fn the_haze_is_ragged_see_through_at_its_edge_and_thick_somewhere_within() {
        for kind in 0..KINDS {
            let image = haze(64, kind);
            let data = image.data.as_ref().unwrap();
            let alpha = |x: usize, y: usize| data[(y * 64 + x) * 4 + 3];
            assert!((0..64).all(|i| alpha(i, 0) == 0 && alpha(i, 63) == 0 && alpha(0, i) == 0 && alpha(63, i) == 0));
            let all: Vec<u8> = (0..64 * 64).map(|i| data[i * 4 + 3]).collect();
            assert!(all.iter().any(|a| *a > 230), "{kind}");
            let clear = all.iter().filter(|a| **a < 20).count() as f32 / all.len() as f32;
            assert!((0.3..0.75).contains(&clear), "{kind} {clear}");
        }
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
