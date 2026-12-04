// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 David Nunes-Childs
use std::f32::consts::{FRAC_PI_2, PI};

use bevy::{
    camera::Exposure,
    core_pipeline::tonemapping::Tonemapping,
    light::{NotShadowCaster, PointLightShadowMap},
    prelude::*,
};

use crate::{box_mesh, hotdog::HotdogAssets, human, mat, maya};

// Distances are metres. The camera belongs to a 17 cm frank, not to the human.
pub(crate) const PACK_FLOOR: f32 = 0.9525;
pub(crate) const PACK_Z: f32 = -0.36;
const FRANK_SCALE: f32 = 0.075;

#[derive(Component)]
pub(super) struct Door;

#[derive(Component)]
pub(super) struct FridgeLamp(f32);

#[derive(Resource)]
pub struct FridgeScene {
    started: Option<f64>,
    bulb: Handle<StandardMaterial>,
    announced: bool,
}

impl FridgeScene {
    pub fn elapsed(&self, now: f64) -> Option<f32> {
        self.started.map(|start| (now - start) as f32)
    }

    pub fn restart(&mut self, now: f64) {
        self.started = Some(now);
        self.announced = false;
    }
}

fn child_box(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    parent: Entity,
    material: &Handle<StandardMaterial>,
    size: Vec3,
    at: Vec3,
) {
    let child = box_mesh(commands, meshes, material.clone(), size, at);
    commands.entity(parent).add_child(child);
}

fn cylinder(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    material: &Handle<StandardMaterial>,
    radius: f32,
    height: f32,
    at: Vec3,
) -> Entity {
    commands
        .spawn((
            Mesh3d(meshes.add(Cylinder::new(radius, height))),
            MeshMaterial3d(material.clone()),
            Transform::from_translation(at),
        ))
        .id()
}

pub fn build(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    server: Res<AssetServer>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
    actors: bool,
) {
    let liner = mat(&mut materials, Color::srgb(0.77, 0.81, 0.79), 0.38);
    let shell = mat(&mut materials, Color::srgb(0.57, 0.61, 0.60), 0.31);
    let gasket = mat(&mut materials, Color::srgb(0.12, 0.15, 0.14), 0.88);
    let steel = materials.add(StandardMaterial {
        base_color: Color::srgb(0.55, 0.61, 0.63),
        metallic: 0.82,
        perceptual_roughness: 0.27,
        ..default()
    });
    let shelf = materials.add(StandardMaterial {
        base_color: Color::srgba(0.64, 0.78, 0.76, 0.30),
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.22,
        cull_mode: None,
        ..default()
    });
    let red = mat(&mut materials, Color::srgb(0.53, 0.018, 0.035), 0.37);
    let tray = mat(&mut materials, Color::srgb(0.78, 0.63, 0.45), 0.64);
    let green = mat(&mut materials, Color::srgb(0.16, 0.23, 0.045), 0.53);
    let lid = mat(&mut materials, Color::srgb(0.11, 0.23, 0.075), 0.34);
    let cream = mat(&mut materials, Color::srgb(0.87, 0.85, 0.72), 0.67);
    let blue = mat(&mut materials, Color::srgb(0.035, 0.16, 0.28), 0.51);

    // An enclosed cabinet keeps room light out while the door is shut.
    for (size, at) in [
        (Vec3::new(0.82, 1.70, 0.055), Vec3::new(0.0, 1.02, -0.69)),
        (Vec3::new(0.045, 1.70, 0.72), Vec3::new(-0.39, 1.02, -0.335)),
        (Vec3::new(0.045, 1.70, 0.72), Vec3::new(0.39, 1.02, -0.335)),
        (Vec3::new(0.82, 0.045, 0.72), Vec3::new(0.0, 1.85, -0.335)),
        (Vec3::new(0.82, 0.06, 0.72), Vec3::new(0.0, 0.20, -0.335)),
    ] {
        box_mesh(&mut commands, &mut meshes, liner.clone(), size, at);
    }
    // Shelf edges and mounting grooves provide a readable sense of scale.
    for y in [0.56, 0.94, 1.28, 1.60] {
        let glass = box_mesh(
            &mut commands,
            &mut meshes,
            shelf.clone(),
            Vec3::new(0.73, 0.007, 0.61),
            Vec3::new(0.0, y, -0.335),
        );
        commands.entity(glass).insert(NotShadowCaster);
        box_mesh(
            &mut commands,
            &mut meshes,
            liner.clone(),
            Vec3::new(0.73, 0.013, 0.022),
            Vec3::new(0.0, y, -0.029),
        );
        for x in [-0.365, 0.365] {
            box_mesh(
                &mut commands,
                &mut meshes,
                gasket.clone(),
                Vec3::new(0.004, 0.007, 0.57),
                Vec3::new(x, y - 0.015, -0.34),
            );
        }
    }
    box_mesh(
        &mut commands,
        &mut meshes,
        liner.clone(),
        Vec3::new(0.72, 0.19, 0.57),
        Vec3::new(0.0, 0.34, -0.33),
    );
    for x in [-0.15, 0.15] {
        box_mesh(
            &mut commands,
            &mut meshes,
            shell.clone(),
            Vec3::new(0.14, 0.018, 0.025),
            Vec3::new(x, 0.38, -0.034),
        );
    }

    let door = commands
        .spawn((
            Name::new("Refrigerator door hinge"),
            Door,
            Transform::from_xyz(-0.405, 0.0, 0.035),
        ))
        .id();
    child_box(
        &mut commands,
        &mut meshes,
        door,
        &shell,
        Vec3::new(0.82, 1.72, 0.075),
        Vec3::new(0.405, 1.025, 0.02),
    );
    child_box(
        &mut commands,
        &mut meshes,
        door,
        &liner,
        Vec3::new(0.73, 1.60, 0.021),
        Vec3::new(0.405, 1.025, -0.026),
    );
    for x in [0.025, 0.785] {
        child_box(
            &mut commands,
            &mut meshes,
            door,
            &gasket,
            Vec3::new(0.016, 1.64, 0.012),
            Vec3::new(x, 1.025, -0.046),
        );
    }
    for y in [0.21, 1.84] {
        child_box(
            &mut commands,
            &mut meshes,
            door,
            &gasket,
            Vec3::new(0.76, 0.016, 0.012),
            Vec3::new(0.405, y, -0.046),
        );
    }
    for y in [0.56, 1.13, 1.62] {
        child_box(
            &mut commands,
            &mut meshes,
            door,
            &liner,
            Vec3::new(0.62, 0.018, 0.105),
            Vec3::new(0.405, y, -0.075),
        );
        child_box(
            &mut commands,
            &mut meshes,
            door,
            &liner,
            Vec3::new(0.62, 0.075, 0.014),
            Vec3::new(0.405, y + 0.035, -0.125),
        );
    }
    child_box(
        &mut commands,
        &mut meshes,
        door,
        &steel,
        Vec3::new(0.025, 0.42, 0.03),
        Vec3::new(0.735, 1.10, 0.10),
    );

    // Six bare franks sit together in a sealed tray; the third is the player.
    let food = HotdogAssets::new(&mut meshes, &mut materials, &server);
    let package = commands
        .spawn((
            Name::new("Six-frank package carried by Maya"),
            maya::Part::Package,
            Transform::from_xyz(0.0, PACK_FLOOR, PACK_Z),
            Visibility::default(),
        ))
        .id();
    let player = commands
        .spawn((
            Name::new("Player hotdog and fixed eyes"),
            Transform::from_xyz(-0.017, 0.0, 0.0),
            Visibility::default(),
        ))
        .id();
    commands.entity(package).add_child(player);
    let tray_base = box_mesh(
        &mut commands,
        &mut meshes,
        tray,
        Vec3::new(0.228, 0.009, 0.218),
        Vec3::new(0.0, -0.0045, 0.0),
    );
    commands.entity(package).add_child(tray_base);
    for x in [-0.113, 0.113] {
        let edge = box_mesh(
            &mut commands,
            &mut meshes,
            red.clone(),
            Vec3::new(0.009, 0.013, 0.227),
            Vec3::new(x, 0.001, 0.0),
        );
        commands.entity(package).add_child(edge);
    }
    for z in [-0.112, 0.112] {
        let edge = box_mesh(
            &mut commands,
            &mut meshes,
            red.clone(),
            Vec3::new(0.23, 0.008, 0.012),
            Vec3::new(0.0, 0.0, z),
        );
        commands.entity(package).add_child(edge);
    }
    for (index, x) in [-0.085, -0.051, -0.017, 0.017, 0.051, 0.085]
        .into_iter()
        .enumerate()
    {
        let position = if index == 2 {
            Vec3::new(0.0, -0.22 * FRANK_SCALE, 0.0)
        } else {
            Vec3::new(x, -0.22 * FRANK_SCALE, 0.0)
        };
        let frank = food.spawn_frank(
            &mut commands,
            Transform::from_translation(position)
                .with_rotation(Quat::from_rotation_y(FRAC_PI_2))
                .with_scale(Vec3::splat(FRANK_SCALE)),
            index == 2,
        );
        if index == 2 {
            commands.entity(player).add_child(frank);
        } else {
            commands.entity(package).add_child(frank);
        }
    }
    let film = materials.add(StandardMaterial {
        base_color: Color::srgba(0.89, 0.94, 0.98, 0.035),
        perceptual_roughness: 0.13,
        reflectance: 0.65,
        alpha_mode: AlphaMode::Blend,
        cull_mode: None,
        ..default()
    });
    let film_entity = box_mesh(
        &mut commands,
        &mut meshes,
        film,
        Vec3::new(0.226, 0.0003, 0.220),
        Vec3::new(0.0, 0.038, 0.0),
    );
    commands
        .entity(film_entity)
        .insert((NotShadowCaster, crate::arena::PackageFilm));
    commands.entity(package).add_child(film_entity);
    let label = materials.add(StandardMaterial {
        base_color_texture: Some(server.load("materials/package_label.png")),
        perceptual_roughness: 0.65,
        ..default()
    });
    let label_entity = commands
        .spawn((
            Name::new("Red and white beef-franks package label"),
            Mesh3d(meshes.add(Plane3d::default().mesh().size(0.224, 0.032))),
            MeshMaterial3d(label),
            Transform::from_xyz(0.0, 0.005, 0.097).with_rotation(Quat::from_rotation_y(PI)),
        ))
        .id();
    commands
        .entity(label_entity)
        .insert(crate::arena::PackageLabel);
    commands.entity(package).add_child(label_entity);

    // Pickles and a milk carton are beside the pack, not giant arena props.
    let glass_material = materials.add(StandardMaterial {
        base_color: Color::srgba(0.51, 0.65, 0.34, 0.16),
        perceptual_roughness: 0.16,
        alpha_mode: AlphaMode::Blend,
        cull_mode: None,
        ..default()
    });
    let jar = cylinder(
        &mut commands,
        &mut meshes,
        &glass_material,
        0.052,
        0.17,
        Vec3::new(-0.237, 1.032, -0.31),
    );
    commands.entity(jar).insert(NotShadowCaster);
    cylinder(
        &mut commands,
        &mut meshes,
        &lid,
        0.054,
        0.018,
        Vec3::new(-0.237, 1.125, -0.31),
    );
    for (x, z, tilt) in [
        (-0.260, -0.327, 0.14),
        (-0.216, -0.327, -0.20),
        (-0.238, -0.286, 0.08),
    ] {
        commands.spawn((
            Mesh3d(meshes.add(Capsule3d::new(0.012, 0.105))),
            MeshMaterial3d(green.clone()),
            Transform::from_xyz(x, 1.024, z).with_rotation(Quat::from_rotation_z(tilt)),
        ));
    }
    box_mesh(
        &mut commands,
        &mut meshes,
        cream.clone(),
        Vec3::new(0.085, 0.22, 0.085),
        Vec3::new(0.235, 1.057, -0.415),
    );
    box_mesh(
        &mut commands,
        &mut meshes,
        blue.clone(),
        Vec3::new(0.087, 0.065, 0.087),
        Vec3::new(0.235, 1.075, -0.415),
    );
    cylinder(
        &mut commands,
        &mut meshes,
        &blue,
        0.014,
        0.013,
        Vec3::new(0.235, 1.174, -0.415),
    );
    cylinder(
        &mut commands,
        &mut meshes,
        &cream,
        0.040,
        0.11,
        Vec3::new(-0.20, 1.339, -0.42),
    );
    cylinder(
        &mut commands,
        &mut meshes,
        &red,
        0.043,
        0.012,
        Vec3::new(-0.20, 1.40, -0.42),
    );

    // Fixed first person: camera and body share a parent and never move separately.
    commands.entity(player).with_children(|parent| {
        parent.spawn((
            Camera3d::default(),
            maya::HotdogCamera,
            Projection::Perspective(PerspectiveProjection {
                fov: 82_f32.to_radians(),
                near: 0.001,
                far: 20.0,
                ..default()
            }),
            Exposure { ev100: 5.5 },
            Tonemapping::TonyMcMapface,
            Transform::from_xyz(0.0, 0.0325, 0.0).looking_at(Vec3::new(0.0, 0.205, 1.35), Vec3::Y),
        ));
    });

    build_room(&mut commands, &mut meshes, &mut materials);
    if actors {
        maya::build(
            &mut commands,
            &mut meshes,
            &mut materials,
            &server,
            &mut graphs,
        );
    } else {
        commands.spawn((
            PointLight {
                intensity: 210.,
                range: 5.,
                radius: 0.2,
                color: Color::srgb(1., 0.88, 0.74),
                ..default()
            },
            Transform::from_xyz(0.2, 1.9, 2.95),
        ));
    }

    // The visible lamp and its light switch on together when the seal breaks.
    let bulb = materials.add(StandardMaterial {
        base_color: Color::srgb(0.72, 0.82, 0.88),
        perceptual_roughness: 0.4,
        ..default()
    });
    box_mesh(
        &mut commands,
        &mut meshes,
        bulb.clone(),
        Vec3::new(0.012, 0.10, 0.16),
        Vec3::new(0.363, 1.194, -0.19),
    );
    for (intensity, at, shadows) in [
        (145.0, Vec3::new(0.32, 1.19, -0.17), true),
        (8.0, Vec3::new(-0.24, 1.15, -0.47), false),
    ] {
        commands.spawn((
            FridgeLamp(intensity),
            PointLight {
                intensity: 0.0,
                range: 1.5,
                radius: 0.025,
                color: Color::srgb(0.77, 0.87, 1.0),
                shadow_maps_enabled: shadows,
                shadow_depth_bias: 0.002,
                shadow_normal_bias: 0.02,
                ..default()
            },
            Transform::from_translation(at),
        ));
    }
    commands.insert_resource(PointLightShadowMap { size: 1024 });
    commands.insert_resource(GlobalAmbientLight {
        color: Color::srgb(0.77, 0.85, 1.0),
        brightness: 0.025,
        ..default()
    });
    commands.insert_resource(FridgeScene {
        started: None,
        bulb,
        announced: false,
    });
    info!("Pack faces ready: five smiling sleepers and one self-aware terrified hotdog");
    info!("Fridge POV ready: eyes fixed to a packaged 17 cm hotdog; indoor exposure");
}

fn build_room(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    let wall = mat(materials, Color::srgb(0.54, 0.52, 0.44), 0.94);
    let wood = mat(materials, Color::srgb(0.24, 0.13, 0.070), 0.64);
    let stone = mat(materials, Color::srgb(0.35, 0.38, 0.36), 0.38);
    let tile = mat(materials, Color::srgb(0.40, 0.37, 0.30), 0.78);
    let black = mat(materials, Color::srgb(0.025, 0.030, 0.027), 0.3);
    for (size, at) in [
        (Vec3::new(5.0, 0.08, 5.5), Vec3::new(0.0, -0.04, 1.7)),
        (Vec3::new(5.0, 0.1, 5.5), Vec3::new(0.0, 2.6, 1.7)),
        (Vec3::new(5.0, 2.6, 0.08), Vec3::new(0.0, 1.3, 3.7)),
        (Vec3::new(0.08, 2.6, 5.5), Vec3::new(-2.5, 1.3, 1.7)),
        (Vec3::new(0.08, 2.6, 5.5), Vec3::new(2.5, 1.3, 1.7)),
    ] {
        box_mesh(commands, meshes, wall.clone(), size, at);
    }
    for x in [-1.8, -1.2, -0.6, 0.0, 0.6, 1.2, 1.8] {
        box_mesh(
            commands,
            meshes,
            tile.clone(),
            Vec3::new(0.005, 0.001, 4.7),
            Vec3::new(x, 0.002, 1.6),
        );
    }
    box_mesh(
        commands,
        meshes,
        wood.clone(),
        Vec3::new(3.6, 0.84, 0.60),
        Vec3::new(0.0, 0.42, 3.32),
    );
    box_mesh(
        commands,
        meshes,
        stone.clone(),
        Vec3::new(3.65, 0.045, 0.65),
        Vec3::new(0.0, 0.88, 3.30),
    );
    for x in [-1.45, -0.72, 0.0, 0.72, 1.45] {
        box_mesh(
            commands,
            meshes,
            wood.clone(),
            Vec3::new(0.68, 0.70, 0.31),
            Vec3::new(x, 1.95, 3.5),
        );
        box_mesh(
            commands,
            meshes,
            black.clone(),
            Vec3::new(0.20, 0.014, 0.022),
            Vec3::new(x, 1.68, 3.33),
        );
    }
    // Microwave body, glass door, and side controls sit on the far counter.
    box_mesh(
        commands,
        meshes,
        stone,
        Vec3::new(0.48, 0.28, 0.32),
        Vec3::new(-1.2, 1.045, 3.25),
    );
    box_mesh(
        commands,
        meshes,
        black.clone(),
        Vec3::new(0.35, 0.21, 0.012),
        Vec3::new(-1.23, 1.05, 3.082),
    );
    for y in [1.08, 1.02, 0.96] {
        box_mesh(
            commands,
            meshes,
            black.clone(),
            Vec3::new(0.028, 0.012, 0.014),
            Vec3::new(-1.002, y, 3.08),
        );
    }
    commands.spawn((
        SpotLight {
            intensity: 2200.0,
            range: 6.0,
            radius: 0.12,
            color: Color::srgb(1.0, 0.79, 0.57),
            inner_angle: 0.55,
            outer_angle: 1.25,
            shadow_maps_enabled: true,
            shadow_depth_bias: 0.005,
            shadow_normal_bias: 0.05,
            ..default()
        },
        Transform::from_xyz(0.6, 2.42, 0.65).looking_at(Vec3::new(0.0, 0.65, 1.1), Vec3::Y),
    ));
}

pub fn open_door(
    time: Res<Time<Real>>,
    game: Option<Res<crate::arena::Game>>,
    scene: Option<ResMut<FridgeScene>>,
    bones: Query<(), With<human::PoseBone>>,
    maya_ready: Query<(), With<maya::ModelReady>>,
    mut doors: Query<&mut Transform, With<Door>>,
    mut lamps: Query<(&FridgeLamp, &mut PointLight)>,
    mut ambient: ResMut<GlobalAmbientLight>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Some(mut scene) = scene else {
        return;
    };
    let combat = game.is_some_and(|g| g.playing());
    if !combat && (bones.is_empty() || maya_ready.is_empty()) {
        return;
    }
    let started = *scene.started.get_or_insert(time.elapsed_secs_f64());
    let elapsed = if combat {
        100.0
    } else {
        (time.elapsed_secs_f64() - started) as f32
    };
    let t = ((elapsed - 1.8) / 3.8).clamp(0.0, 1.0);
    let opening = t * t * (3.0 - 2.0 * t);
    for mut door in &mut doors {
        door.rotation = Quat::from_rotation_y(-opening * 108_f32.to_radians());
    }
    let light = ((elapsed - 2.05) / 0.18).clamp(0.0, 1.0);
    for (lamp, mut point) in &mut lamps {
        point.intensity = lamp.0 * light;
    }
    ambient.brightness = 0.025 + light * 14.0;
    if let Some(mut bulb) = materials.get_mut(&scene.bulb) {
        bulb.emissive = LinearRgba::new(35.0 * light, 45.0 * light, 60.0 * light, 1.0);
    }
    if opening >= 1.0 && !scene.announced {
        scene.announced = true;
        info!("Fridge door open: Maya is ready to collect the hotdog package");
    }
}
