// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 David Nunes-Childs
//! Flat colour, for the Blocks graphics level (`quality::Detail::flat`): every material drawn in its own colour and
//! texture, lit by nothing. The lit shading is most of what a weak GPU pays for each pixel, whatever lights there are
//! (measured on a Quest 2, `vr::headset`, which draws this way always).
//!
//! While the level asks for it, every lit material is made unlit, each frame for those made or changed since, and is
//! remembered; when the level stops asking, those are lit again. A material that glows more than it is coloured (a
//! flame, a lamp: dark, with its light in `emissive`, which an unlit material does not draw) is given its glow as its
//! colour meanwhile.
use bevy::{platform::collections::HashMap, prelude::*};

use crate::{player_model::bend::BentMaterial, titan::rig::TitanMaterial};

pub struct Plugin;

impl bevy::app::Plugin for Plugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Flattened>().add_systems(Update, follow.after(crate::quality::Decide));
    }
}

/// The materials made flat, and for those given their glow as their colour, the colour they had.
#[derive(Resource, Default)]
struct Flattened {
    on: bool,
    plain: HashMap<AssetId<StandardMaterial>, Option<Color>>,
    bent: HashMap<AssetId<BentMaterial>, Option<Color>>,
    titans: HashMap<AssetId<TitanMaterial>, Option<Color>>,
}

/// The colour a material that glows more than it is coloured has while flat: its glow, no brighter than white. None
/// for any other (and for one with a picture of its own colour).
fn glow(material: &StandardMaterial) -> Option<Color> {
    let (base, glow) = (material.base_color.to_linear(), material.emissive);
    let (lit, own) = (glow.red.max(glow.green).max(glow.blue), base.red.max(base.green).max(base.blue));
    (material.base_color_texture.is_none() && lit > own && lit > 0.).then(|| {
        let most = lit.max(1.);
        Color::LinearRgba(LinearRgba::new(glow.red / most, glow.green / most, glow.blue / most, base.alpha))
    })
}

/// Makes `material` flat, and says what colour it had if that was changed.
fn flatten(material: &mut StandardMaterial) -> Option<Color> {
    material.unlit = true;
    let glow = glow(material)?;
    Some(std::mem::replace(&mut material.base_color, glow))
}

fn light(material: &mut StandardMaterial, was: Option<Color>) {
    material.unlit = false;
    if let Some(was) = was {
        material.base_color = was;
    }
}

fn follow(
    detail: Option<Res<crate::quality::Detail>>,
    mut flattened: ResMut<Flattened>,
    mut plain: ResMut<Assets<StandardMaterial>>,
    mut bent: Option<ResMut<Assets<BentMaterial>>>,
    mut titans: Option<ResMut<Assets<TitanMaterial>>>,
) {
    let want = detail.is_some_and(|d| d.flat);
    if !want && !flattened.on {
        return;
    }
    let flattened = &mut *flattened;
    flattened.on = want;
    if want {
        let lit: Vec<_> = plain.iter().filter(|(_, m)| !m.unlit).map(|(id, _)| id).collect();
        for id in lit {
            if let Some(mut m) = plain.get_mut(id) {
                flattened.plain.insert(id, flatten(&mut m));
            }
        }
        if let Some(bent) = bent.as_mut() {
            let lit: Vec<_> = bent.iter().filter(|(_, m)| !m.base.unlit).map(|(id, _)| id).collect();
            for id in lit {
                if let Some(mut m) = bent.get_mut(id) {
                    flattened.bent.insert(id, flatten(&mut m.base));
                }
            }
        }
        if let Some(titans) = titans.as_mut() {
            let lit: Vec<_> = titans.iter().filter(|(_, m)| !m.base.unlit).map(|(id, _)| id).collect();
            for id in lit {
                if let Some(mut m) = titans.get_mut(id) {
                    flattened.titans.insert(id, flatten(&mut m.base));
                }
            }
        }
        return;
    }
    for (id, was) in flattened.plain.drain() {
        if let Some(mut m) = plain.get_mut(id) {
            light(&mut m, was);
        }
    }
    for (id, was) in flattened.bent.drain() {
        if let Some(mut m) = bent.as_mut().and_then(|bent| bent.get_mut(id)) {
            light(&mut m.base, was);
        }
    }
    for (id, was) in flattened.titans.drain() {
        if let Some(mut m) = titans.as_mut().and_then(|titans| titans.get_mut(id)) {
            light(&mut m.base, was);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quality::{Detail, Level};
    use crate::visuals::Quality;

    fn app(level: Level) -> App {
        let mut app = App::new();
        app.init_resource::<Assets<StandardMaterial>>().init_resource::<Flattened>().add_systems(Update, follow);
        app.world_mut().insert_resource(Detail::of(level, Quality::Full));
        app
    }
    fn add(app: &mut App, material: StandardMaterial) -> Handle<StandardMaterial> {
        app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(material)
    }
    fn get(app: &App, handle: &Handle<StandardMaterial>) -> StandardMaterial {
        app.world().resource::<Assets<StandardMaterial>>().get(handle).unwrap().clone()
    }

    #[test]
    fn only_the_blocks_level_is_flat() {
        for level in Level::ALL {
            assert_eq!(Detail::of(level, Quality::Full).flat, level == Level::Blocks);
        }
    }

    #[test]
    fn the_blocks_level_makes_every_material_flat_those_made_later_too_and_another_level_lights_them_again() {
        let mut app = app(Level::Blocks);
        let wall = add(&mut app, StandardMaterial { base_color: Color::srgb(0.5, 0.4, 0.3), ..default() });
        let sign = add(&mut app, StandardMaterial { unlit: true, ..default() });
        app.update();
        assert!(get(&app, &wall).unlit);
        let late = add(&mut app, StandardMaterial::default());
        app.update();
        assert!(get(&app, &late).unlit);
        app.world_mut().insert_resource(Detail::of(Level::Lowest, Quality::Full));
        app.update();
        assert!(!get(&app, &wall).unlit && !get(&app, &late).unlit);
        assert_eq!(get(&app, &wall).base_color, Color::srgb(0.5, 0.4, 0.3));
        assert!(get(&app, &sign).unlit, "a material that was unlit of its own stays so");
        // And made after the level was left: left alone.
        let after = add(&mut app, StandardMaterial::default());
        app.update();
        assert!(!get(&app, &after).unlit);
    }

    #[test]
    fn a_material_that_glows_more_than_it_is_coloured_is_drawn_in_its_glow_while_flat() {
        let mut app = app(Level::Blocks);
        let dark = Color::srgb(0.02, 0.02, 0.02);
        let flame = add(&mut app, StandardMaterial { base_color: dark, emissive: LinearRgba::rgb(0.5, 2., 4.), ..default() });
        let badge = add(&mut app, StandardMaterial { base_color: Color::srgb(0.9, 0.1, 0.1), emissive: LinearRgba::rgb(0.18, 0.02, 0.02), ..default() });
        app.update();
        let shown = get(&app, &flame).base_color.to_linear();
        assert!((shown.blue - 1.).abs() < 1e-5 && (shown.green - 0.5).abs() < 1e-5 && (shown.red - 0.125).abs() < 1e-5, "{shown:?}");
        assert_eq!(get(&app, &badge).base_color, Color::srgb(0.9, 0.1, 0.1), "coloured more than it glows: its own colour");
        app.world_mut().insert_resource(Detail::of(Level::High, Quality::Full));
        app.update();
        assert_eq!(get(&app, &flame).base_color, dark);
        assert!(!get(&app, &flame).unlit);
    }
}
