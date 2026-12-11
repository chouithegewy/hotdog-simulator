// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 David Nunes-Childs
//! The vehicles there are to ride (kitchen_sim::vehicles: a toy tank, a 4x4 and an airplane, `vehicles` among the
//! rules), as the game draws them and as their driver sees: each a small model put together of plain shapes, shown
//! eased towards where the round has it (single player's own, or the server's last word, which comes beside the
//! frames: network.rs), the tank's turret turned to where its driver looks and the airplane's propeller spinning
//! with its speed. Whoever drives one sees it from behind and above, looking where the mouse looks; a line at the
//! foot of the screen says which key gets on the one in reach, and off.
//!
//! The driving itself is arena.rs's (`vehicle_input`) and the simulation's.
use crate::arena::Game;
use bevy::{platform::collections::HashMap, prelude::*};
use kitchen_sim::vehicles::{PLANE, REACH, SPECS, TANK, TRUCK, Vehicle};

pub struct Plugin;

impl bevy::app::Plugin for Plugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Shown>().add_systems(Update, (draw, hint)).add_systems(
            PostUpdate,
            chase.before(bevy::transform::TransformSystems::Propagate).after(crate::lobby::update),
        );
    }
}

/// The vehicle this player could get on now: the nearest nobody drives within reach of its rim.
pub fn boardable(g: &Game) -> Option<&Vehicle> {
    let at = g.position;
    g.feast
        .vehicles
        .iter()
        .filter(|v| v.driver == 0)
        .map(|v| (v, Vec3::from_array(v.p).distance(at) - v.spec().radius))
        .filter(|(_, gap)| *gap < REACH + kitchen_sim::feast::HOTDOG_RADIUS as f32)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(v, _)| v)
}

/// A check's switch, single player only: `HOTDOG_DRIVE=tank|4x4|airplane` puts this player on that vehicle two seconds
/// into the round and drives it (the stick it is given: ahead, a little to the right; the trigger held; looking a
/// little up), where nobody can press a key. None without it.
pub fn check(g: &mut Game) -> Option<(Vec2, bool)> {
    static ASKED: std::sync::OnceLock<Option<u8>> = std::sync::OnceLock::new();
    let kind = (*ASKED.get_or_init(|| std::env::var("HOTDOG_DRIVE").ok().and_then(|name| kitchen_sim::vehicles::NAMES.iter().position(|n| *n == name)).map(|k| k as u8)))?;
    if g.network || g.elapsed < 2. {
        return None;
    }
    let me = g.me();
    if g.feast.riding(me).is_none() {
        let at = g.feast.vehicles.iter().find(|v| v.kind == kind && v.driver == 0).map(|v| v.p)?;
        g.feast.player_mut(me)?.p = at;
        g.feast.board(me);
    }
    let v = &g.feast.vehicles[g.feast.riding(me)?];
    (g.yaw, g.pitch) = (v.yaw + 0.5, if kind == PLANE { 0.3 } else { 0.05 });
    Some((Vec2::new(0.3, -1.), true))
}

/// A vehicle's model, and what of it moves by itself.
struct Model {
    root: Entity,
    turret: Option<Entity>,
    propeller: Option<Entity>,
    kind: u8,
    /// Where it is shown, and how it is turned: eased towards the round's.
    p: Vec3,
    turn: Quat,
    spin: f32,
}
#[derive(Resource, Default)]
struct Shown {
    by: HashMap<u32, Model>,
    hint: Option<Entity>,
}

fn turned(v: &Vehicle) -> Quat {
    Quat::from_rotation_y(v.yaw) * Quat::from_rotation_x(v.pitch) * Quat::from_rotation_z(-v.roll)
}

/// Puts a model together: `parts` are (shape, colour, where, turned how), under a root.
fn build(commands: &mut Commands, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, v: &Vehicle) -> Model {
    let mut paint = |rgb: [f32; 3], rough: f32| materials.add(StandardMaterial { base_color: Color::srgb(rgb[0], rgb[1], rgb[2]), perceptual_roughness: rough, ..default() });
    let root = commands.spawn((Name::new(format!("Vehicle: {}", kitchen_sim::vehicles::NAMES[v.kind as usize])), Transform::from_translation(Vec3::from_array(v.p)).with_rotation(turned(v)), Visibility::default())).id();
    let mut part = |commands: &mut Commands, parent: Entity, mesh: Mesh, material: &Handle<StandardMaterial>, at: Vec3, turn: Quat| {
        let child = commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(material.clone()), Transform::from_translation(at).with_rotation(turn))).id();
        commands.entity(parent).add_child(child);
        child
    };
    let across = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
    let along = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
    let (dark, steel) = (paint([0.07, 0.07, 0.07], 0.9), paint([0.55, 0.57, 0.58], 0.35));
    let (mut turret, mut propeller) = (None, None);
    match v.kind {
        TANK => {
            let olive = paint([0.29, 0.36, 0.2], 0.7);
            part(commands, root, Cuboid::new(0.11, 0.036, 0.165).into(), &olive, Vec3::new(0., 0.04, 0.), Quat::IDENTITY);
            for side in [-1., 1.] {
                part(commands, root, Cuboid::new(0.03, 0.036, 0.175).into(), &dark, Vec3::new(side * 0.066, 0.018, 0.), Quat::IDENTITY);
                for z in [-0.065, -0.022, 0.022, 0.065] {
                    part(commands, root, Cylinder::new(0.017, 0.034).into(), &steel, Vec3::new(side * 0.066, 0.018, z), across);
                }
            }
            // The turret turns about its own middle, with its barrel.
            let pivot = commands.spawn((Transform::from_xyz(0., 0.058, 0.01), Visibility::default())).id();
            commands.entity(root).add_child(pivot);
            part(commands, pivot, Cylinder::new(0.042, 0.03).into(), &olive, Vec3::new(0., 0.015, 0.), Quat::IDENTITY);
            part(commands, pivot, Cylinder::new(0.009, 0.12).into(), &dark, Vec3::new(0., 0.02, -0.09), along);
            turret = Some(pivot);
        }
        TRUCK => {
            let (red, glass) = (paint([0.78, 0.13, 0.1], 0.4), paint([0.16, 0.22, 0.27], 0.15));
            part(commands, root, Cuboid::new(0.095, 0.03, 0.15).into(), &red, Vec3::new(0., 0.045, 0.), Quat::IDENTITY);
            part(commands, root, Cuboid::new(0.085, 0.03, 0.055).into(), &glass, Vec3::new(0., 0.072, -0.012), Quat::IDENTITY);
            part(commands, root, Cuboid::new(0.1, 0.012, 0.012).into(), &steel, Vec3::new(0., 0.036, -0.08), Quat::IDENTITY);
            for (x, z) in [(-1., -1.), (1., -1.), (-1., 1.), (1., 1.)] {
                part(commands, root, Cylinder::new(0.027, 0.024).into(), &dark, Vec3::new(x * 0.058, 0.027, z * 0.05), across);
            }
        }
        _ => {
            let (yellow, blue) = (paint([0.93, 0.74, 0.12], 0.45), paint([0.14, 0.3, 0.6], 0.45));
            part(commands, root, Capsule3d::new(0.02, 0.13).into(), &yellow, Vec3::new(0., 0.045, 0.), along);
            part(commands, root, Cuboid::new(0.26, 0.006, 0.05).into(), &blue, Vec3::new(0., 0.056, -0.015), Quat::IDENTITY);
            part(commands, root, Cuboid::new(0.09, 0.005, 0.03).into(), &blue, Vec3::new(0., 0.05, 0.085), Quat::IDENTITY);
            part(commands, root, Cuboid::new(0.005, 0.04, 0.03).into(), &yellow, Vec3::new(0., 0.068, 0.085), Quat::IDENTITY);
            for x in [-0.03, 0.03] {
                part(commands, root, Cylinder::new(0.012, 0.008).into(), &dark, Vec3::new(x, 0.012, -0.02), across);
            }
            let hub = commands.spawn((Transform::from_xyz(0., 0.045, -0.088), Visibility::default())).id();
            commands.entity(root).add_child(hub);
            part(commands, hub, Cuboid::new(0.075, 0.009, 0.004).into(), &dark, Vec3::ZERO, Quat::IDENTITY);
            propeller = Some(hub);
        }
    }
    Model { root, turret, propeller, kind: v.kind, p: Vec3::from_array(v.p), turn: turned(v), spin: 0. }
}

fn draw(
    mut commands: Commands,
    time: Res<Time>,
    game: Option<Res<Game>>,
    mut shown: ResMut<Shown>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut places: Query<&mut Transform>,
) {
    let list: &[Vehicle] = game.as_deref().map_or(&[], |g| &g.feast.vehicles);
    shown.by.retain(|id, model| {
        let kept = list.iter().any(|v| v.id == *id && v.kind == model.kind);
        if !kept {
            commands.entity(model.root).despawn();
        }
        kept
    });
    let dt = time.delta_secs().min(0.1);
    let ease = 1. - (-dt * 18.).exp();
    for v in list {
        let model = shown.by.entry(v.id).or_insert_with(|| build(&mut commands, &mut meshes, &mut materials, v));
        let to = Vec3::from_array(v.p);
        // (Parked anew somewhere else: there at once, not slid across the map.)
        model.p = if model.p.distance(to) > 0.5 { to } else { model.p.lerp(to, ease) };
        model.turn = model.turn.slerp(turned(v), ease);
        model.spin += v.speed.abs() * 40. * dt;
        if let Ok(mut place) = places.get_mut(model.root) {
            (place.translation, place.rotation) = (model.p, model.turn);
        }
        if let Some(mut place) = model.turret.and_then(|turret| places.get_mut(turret).ok()) {
            // (In the hull's frame: where its driver looks, less the way the hull heads.)
            let want = Quat::from_rotation_y(v.aim[0] - v.yaw) * Quat::from_rotation_x(v.aim[1].clamp(-0.25, 0.6));
            place.rotation = place.rotation.slerp(if v.driver == 0 { Quat::IDENTITY } else { want }, ease);
        }
        if let Some(mut place) = model.propeller.and_then(|hub| places.get_mut(hub).ok()) {
            place.rotation = Quat::from_rotation_z(model.spin);
        }
    }
}

/// Whoever drives a vehicle sees it from behind and above, looking where the mouse looks.
fn chase(game: Option<Res<Game>>, shown: Res<Shown>, mut cameras: Query<&mut Transform, With<crate::maya::HotdogCamera>>) {
    let Some(g) = game.filter(|g| !g.demo) else { return };
    let Some(v) = g.feast.riding(g.me()).map(|i| &g.feast.vehicles[i]) else { return };
    let at = shown.by.get(&v.id).map_or(Vec3::from_array(v.p), |model| model.p);
    let look = kitchen_sim::feast::sightline(g.yaw, g.pitch.clamp(-1.2, 0.5));
    let back = if v.kind == PLANE { 0.5 } else { 0.42 };
    let mut eye = at + Vec3::Y * 0.11 - look * back;
    eye.y = eye.y.max(g.feast.level.ground_at(eye.x, eye.z) + 0.03).max(at.y + 0.04);
    for mut camera in &mut cameras {
        *camera = Transform::from_translation(eye).looking_to(look, Vec3::Y);
    }
}

#[derive(Component)]
struct Hint;

/// The line at the foot of the screen: the key that gets on the vehicle in reach, or off the one ridden.
fn hint(mut commands: Commands, game: Option<Res<Game>>, bindings: Option<Res<crate::controls::Bindings>>, mut shown: ResMut<Shown>, mut texts: Query<(&mut Text, &mut Visibility), With<Hint>>) {
    let words = game.as_deref().filter(|g| !g.demo && g.playing()).and_then(|g| {
        let key = bindings.as_deref().and_then(|b| b.get(crate::controls::Action::Use).into_iter().flatten().next()).map_or("E", |input| input.label());
        match g.feast.riding(g.me()).map(|i| &g.feast.vehicles[i]) {
            Some(v) => Some(format!("{key}   GET OFF THE {}{}", kitchen_sim::vehicles::NAMES[v.kind as usize].to_uppercase(), if v.kind == TANK { "      TRIGGER   CANNON" } else if v.kind == TRUCK { "" } else { "      LOOK UP TO CLIMB" })),
            None => boardable(g).map(|v| format!("{key}   DRIVE THE {}", kitchen_sim::vehicles::NAMES[v.kind as usize].to_uppercase())),
        }
    });
    if words.is_none() && shown.hint.is_none() {
        return;
    }
    let entity = *shown.hint.get_or_insert_with(|| {
        commands
            .spawn((
                Hint,
                Text::new(""),
                TextFont { font_size: FontSize::Px(16.), ..default() },
                TextColor(Color::srgb(0.96, 0.95, 0.87)),
                Node { position_type: PositionType::Absolute, left: Val::Percent(50.), bottom: Val::Px(96.), margin: UiRect::left(Val::Px(-130.)), padding: UiRect::axes(Val::Px(12.), Val::Px(7.)), border_radius: BorderRadius::all(Val::Px(8.)), ..default() },
                BackgroundColor(Color::srgba(0.05, 0.105, 0.105, 0.82)),
                GlobalZIndex(4),
                Visibility::Hidden,
            ))
            .id()
    });
    if let Ok((mut text, mut visibility)) = texts.get_mut(entity) {
        *visibility = if words.is_some() { Visibility::Visible } else { Visibility::Hidden };
        if let Some(words) = words.filter(|words| text.0 != *words) {
            text.0 = words;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_heads_the_way_its_vehicle_does_and_the_seats_are_on_top_of_the_models() {
        let v = Vehicle { yaw: 0.7, ..Default::default() };
        assert!((turned(&v) * Vec3::NEG_Z).distance(v.ahead()) < 1e-5);
        // (The models above are built to the simulation's sizes: a rider's feet on the hull, the deck or the fuselage.)
        assert!(SPECS[TANK as usize].seat[1] > 0.058 && SPECS[TRUCK as usize].seat[1] >= 0.06 && SPECS[PLANE as usize].seat[1] >= 0.045);
    }
}
