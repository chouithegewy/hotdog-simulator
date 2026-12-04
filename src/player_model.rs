// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 David Nunes-Childs
//! Original, shared high-resolution food geometry; no scanned character assets.
use crate::hotdog::{food_material, surface};
use bevy::prelude::*;
use std::f32::consts::{PI, TAU};

#[derive(Resource, Clone)]
pub struct PlayerModels {
    skin: Handle<Mesh>,
    bun: Handle<Mesh>,
    mustard: Handle<Mesh>,
    eye: Handle<Mesh>,
    limb: Handle<Mesh>,
    badge: Handle<Mesh>,
    pub skin_material: Handle<StandardMaterial>,
    bread: Handle<StandardMaterial>,
    sauce: Handle<StandardMaterial>,
    white: Handle<StandardMaterial>,
    dark: Handle<StandardMaterial>,
    colors: Vec<Handle<StandardMaterial>>,
}
#[derive(Component)]
pub struct PlayerBody;
#[derive(Component)]
pub struct PlayerLimb {
    side: f32,
    leg: bool,
}
impl PlayerModels {
    pub fn new(
        meshes: &mut Assets<Mesh>,
        mats: &mut Assets<StandardMaterial>,
        server: &AssetServer,
        detailed: bool,
    ) -> Self {
        let level = |high, low| if detailed { high } else { low };
        let skin = meshes.add(surface(
            level(128, 64),
            level(64, 32),
            false,
            |u, v| {
                let y = 0.023 + u * 0.155;
                let t = (u * 2. - 1.).abs();
                let cap = (1. - ((t - 0.76) / 0.24).max(0.).powi(2))
                    .max(0.0001)
                    .sqrt();
                let angle = v * TAU;
                let radius = 0.023 * cap * (1. + 0.025 * (angle * 11. + u * 37.).sin() * t.powi(8));
                Vec3::new(
                    0.002 * (u * PI).sin() + radius * angle.cos(),
                    y,
                    0.002 * (u * TAU).sin() + radius * angle.sin(),
                )
            },
            |u, _| {
                let toast = (u * 2. - 1.).abs().powi(10);
                [1. - toast * 0.12, 1. - toast * 0.16, 1. - toast * 0.18, 1.]
            },
        ));
        let bun = meshes.add(surface(
            level(80, 40),
            level(40, 20),
            false,
            |u, v| {
                let cap = (u * PI).sin().max(0.0001).sqrt();
                let angle = v * TAU;
                Vec3::new(
                    0.017 * cap * angle.cos(),
                    0.031 + u * 0.132,
                    0.026 * cap * angle.sin() + 0.012,
                )
            },
            |_, v| {
                let toast = (v * TAU).sin().max(0.);
                [1., 1. - toast * 0.12, 1. - toast * 0.22, 1.]
            },
        ));
        let mustard = meshes.add(surface(
            level(96, 64),
            level(12, 8),
            false,
            |u, v| {
                Vec3::new(
                    (u * 8. * PI).sin() * 0.010 + (v * TAU).cos() * 0.002,
                    0.047 + u * 0.102,
                    -0.024 + (v * TAU).sin() * 0.002,
                )
            },
            |_, _| [1.; 4],
        ));
        let colors = kitchen_sim::feast::COLORS
            .iter()
            .map(|c| {
                mats.add(StandardMaterial {
                    base_color: Color::srgb(c[0], c[1], c[2]),
                    emissive: LinearRgba::rgb(c[0] * 0.2, c[1] * 0.2, c[2] * 0.2),
                    perceptual_roughness: 0.4,
                    ..default()
                })
            })
            .collect();
        Self {
            skin,
            bun,
            mustard,
            eye: meshes.add(Sphere::new(1.).mesh().uv(level(24, 16), level(16, 12))),
            limb: meshes.add(
                Capsule3d::new(0.004, 0.024)
                    .mesh()
                    .longitudes(level(16, 12))
                    .latitudes(level(10, 8)),
            ),
            badge: meshes.add(
                Torus::new(0.026, 0.028)
                    .mesh()
                    .major_resolution(level(64, 32) as usize)
                    .minor_resolution(level(12, 8) as usize),
            ),
            skin_material: food_material(server, mats, "sausage", 0.48),
            bread: food_material(server, mats, "crust", 0.85),
            sauce: mats.add(StandardMaterial {
                base_color: Color::srgb(0.97, 0.67, 0.04),
                perceptual_roughness: 0.3,
                ..default()
            }),
            white: mats.add(Color::srgb(0.97, 0.94, 0.84)),
            dark: mats.add(Color::srgb(0.025, 0.012, 0.009)),
            colors,
        }
    }
    pub fn spawn(&self, world: &mut World, p: Vec3, id: u32) -> Entity {
        let color = &self.colors[(id as usize - 1) % 5];
        let root = world
            .spawn((
                PlayerBody,
                Name::new(format!("HD hotdog {} | original PBR character", id)),
                Transform::from_translation(p),
                Visibility::default(),
            ))
            .id();
        let mut part = |mesh: &Handle<Mesh>, material: &Handle<StandardMaterial>, tr: Transform| {
            let e = world
                .spawn((Mesh3d(mesh.clone()), MeshMaterial3d(material.clone()), tr))
                .id();
            world.entity_mut(root).add_child(e);
            e
        };
        part(&self.skin, &self.skin_material, Transform::default());
        for side in [-1., 1.] {
            part(
                &self.bun,
                &self.bread,
                Transform::from_xyz(side * 0.023, 0., 0.),
            );
        }
        part(&self.mustard, &self.sauce, Transform::default());
        for side in [-1., 1.] {
            part(
                &self.eye,
                &self.white,
                Transform::from_xyz(side * 0.009, 0.153, -0.022)
                    .with_scale(Vec3::new(0.007, 0.009, 0.0035)),
            );
            part(
                &self.eye,
                &self.dark,
                Transform::from_xyz(side * 0.009, 0.153, -0.0255)
                    .with_scale(Vec3::new(0.0035, 0.005, 0.002)),
            );
            part(
                &self.eye,
                &self.white,
                Transform::from_xyz(side * 0.009 - 0.001, 0.155, -0.027)
                    .with_scale(Vec3::splat(0.0015)),
            );
        }
        part(
            &self.eye,
            &self.dark,
            Transform::from_xyz(0., 0.135, -0.025).with_scale(Vec3::new(0.006, 0.003, 0.002)),
        );
        part(
            &self.badge,
            color,
            Transform::from_xyz(0., 0.072, 0.).with_scale(Vec3::new(1.6, 0.5, 1.)),
        );
        drop(part);
        for side in [-1., 1.] {
            for leg in [false, true] {
                let tr = Transform::from_xyz(
                    side * if leg { 0.014 } else { 0.052 },
                    if leg { 0.015 } else { 0.08 },
                    0.,
                )
                .with_rotation(Quat::from_rotation_z(if leg {
                    0.
                } else {
                    side * 0.35
                }));
                let e = world
                    .spawn((
                        PlayerLimb { side, leg },
                        Mesh3d(self.limb.clone()),
                        MeshMaterial3d(if leg {
                            color.clone()
                        } else {
                            self.skin_material.clone()
                        }),
                        tr,
                    ))
                    .id();
                world.entity_mut(root).add_child(e);
            }
        }
        root
    }
}
pub fn animate(world: &mut World, root: Entity, time: f32, moving: bool, alive: bool) {
    let children: Vec<Entity> = world
        .get::<Children>(root)
        .map(|c| c.iter().collect())
        .unwrap_or_default();
    for e in children {
        let Some(limb) = world.get::<PlayerLimb>(e) else {
            continue;
        };
        let (side, leg) = (limb.side, limb.leg);
        if let Some(mut tr) = world.get_mut::<Transform>(e) {
            tr.rotation = if alive {
                Quat::from_rotation_z(if leg { 0. } else { side * 0.35 })
                    * Quat::from_rotation_x(if moving {
                        (time * 15. + side * PI * 0.5).sin() * 0.45
                    } else {
                        (time * 2.).sin() * 0.06
                    })
            } else {
                Quat::from_rotation_z(side * 0.9)
            };
        }
    }
}
