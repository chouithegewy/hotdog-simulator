// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 David Nunes-Childs
//! The fridge everybody online arrives in (crates/server hub.rs; a game played by `Rules::hall`), as the game lights
//! it. Its door is shut: nothing of the kitchen's light reaches inside (visuals.rs puts the sun and the kitchen's lamps
//! out and leaves a little of the theme's fill, `AMBIENT`, while `shut` says so), and what lights it is its own lamp, on
//! under the shelf overhead: one point light over the middle of the map, with a bulb to see, there while the hall is
//! played and gone with it. Everything else the theme owns (the sun's rays, corona and beam, its glints and motes, its
//! haze) is the kitchen's light too, and is put away meanwhile (`shutter`).
use bevy::{camera::visibility::RenderLayers, light::NotShadowCaster, prelude::*};

pub struct Plugin;

impl bevy::app::Plugin for Plugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (lamp, shutter));
    }
}

/// How much of the theme's fill light is left in the shut fridge.
pub const AMBIENT: f32 = 0.12;
/// How high the lamp hangs over the map's floor, and how bright it is.
const HEIGHT: f32 = 0.5;
const INTENSITY: f32 = 900.;

/// The fridge's lamp (and its bulb, a child of it).
#[derive(Component)]
pub struct Lamp;

/// Whether the game being played is the shut fridge.
pub fn shut(game: Option<&crate::arena::Game>) -> bool {
    game.is_some_and(|g| g.feast.rules.hall)
}

fn lamp(
    mut commands: Commands,
    game: Option<Res<crate::arena::Game>>,
    mut lamps: Query<(Entity, &mut Transform), With<Lamp>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Some(game) = game.as_deref().filter(|g| shut(Some(g))) else {
        for (entity, _) in &lamps {
            commands.entity(entity).despawn();
        }
        return;
    };
    let [x0, z0, x1, z1] = game.feast.level.map.bounds;
    let at = Vec3::new((x0 + x1) as f32 / 2., kitchen_sim::map::FLOOR as f32 + HEIGHT, (z0 + z1) as f32 / 2.);
    if let Some((_, mut place)) = lamps.iter_mut().next() {
        if place.translation != at {
            place.translation = at;
        }
        return;
    }
    let glow = materials.add(StandardMaterial { base_color: Color::WHITE, emissive: LinearRgba::rgb(30., 32., 36.), unlit: true, ..default() });
    commands
        .spawn((
            Name::new("The fridge's lamp"),
            Lamp,
            PointLight { intensity: INTENSITY, range: 4., radius: 0.02, color: Color::srgb(0.93, 0.97, 1.), shadow_maps_enabled: true, shadow_depth_bias: 0.004, shadow_normal_bias: 0.6, ..default() },
            // (It lights what the player holds too: the first-person view is drawn on a layer of its own.)
            RenderLayers::from_layers(&[0, crate::viewmodel::VIEW_LAYER]),
            Transform::from_translation(at),
            Visibility::default(),
        ))
        .with_children(|lamp| {
            lamp.spawn((Mesh3d(meshes.add(Cuboid::new(0.12, 0.02, 0.05))), MeshMaterial3d(glow), NotShadowCaster, Transform::from_xyz(0., 0.045, 0.)));
        });
}

/// Something of the theme's that is put away while the fridge is shut, to be shown again after.
#[derive(Component)]
struct PutAway;

/// While the fridge is shut, everything the theme owns is hidden: all of it is the kitchen's light (what the theme
/// builds anew meanwhile too). When it is no longer, what was put away is shown again.
fn shutter(
    mut commands: Commands,
    game: Option<Res<crate::arena::Game>>,
    mut owned: Query<(Entity, Option<&mut Visibility>, Has<PutAway>), With<crate::visuals::ThemeOwned>>,
) {
    let shut = shut(game.as_deref());
    for (entity, visibility, away) in &mut owned {
        match (shut, away, visibility) {
            (true, false, Some(mut v)) if *v != Visibility::Hidden => {
                *v = Visibility::Hidden;
                commands.entity(entity).try_insert(PutAway);
            }
            (true, false, None) => {
                commands.entity(entity).try_insert((Visibility::Hidden, PutAway));
            }
            (false, true, Some(mut v)) => {
                *v = Visibility::Inherited;
                commands.entity(entity).try_remove::<PutAway>();
            }
            _ => {}
        }
    }
}
