// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 David Nunes-Childs
//! Countertop survival. Simulation uses simple colliders; rendering never participates in hit tests.
use crate::{box_mesh, mat};
use bevy::{
    asset::RenderAssetUsages,
    input::mouse::AccumulatedMouseMotion,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    window::{CursorGrabMode, CursorOptions},
};
use kitchen_sim::feast::{self, Feast, Player, Stage};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
const FLOOR: f32 = 0.9025;
const SPEED: f32 = 0.67;
const EYE: f32 = 0.135;
const WARMUP: f32 = 30.;
pub const SPAWN: Vec3 = Vec3::new(0.83, FLOOR, 3.23);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[repr(usize)]
pub enum Weapon {
    Knife = 0,
    Pistol = 1,
    Sniper = 2,
    Flame = 3,
    Bazooka = 4,
}
impl Weapon {
    pub fn name(self) -> &'static str {
        match self {
            Self::Knife => "KNIFE",
            Self::Pistol => "PULSE PISTOL",
            Self::Sniper => "SCOPED SNIPER",
            Self::Flame => "FLAMETHROWER",
            Self::Bazooka => "BAZOOKA",
        }
    }
    fn delay(self) -> f32 {
        match self {
            Self::Knife => 0.48,
            Self::Pistol => 0.25,
            Self::Sniper => 1.05,
            Self::Flame => 0.1,
            Self::Bazooka => 1.2,
        }
    }
    fn range(self) -> f32 {
        match self {
            Self::Knife => 0.21,
            Self::Flame => 0.65,
            _ => 12.,
        }
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Phase {
    Dormant,
    Knife,
    Peeling,
    Warmup,
    Siege,
    Famine,
    Over,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct EnemyState {
    pub id: u32,
    pub p: [f32; 3],
    pub yaw: f32,
    pub hp: f32,
    pub born: f32,
}
struct Enemy {
    state: EnemyState,
    entity: Entity,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct PickupState {
    pub id: usize,
    pub p: [f32; 3],
    pub weapon: usize,
    pub ammo: i32,
    pub ready: f32,
}
struct Pickup {
    state: PickupState,
    entity: Entity,
}
struct Effect {
    entity: Entity,
    left: f32,
    velocity: Vec3,
    rocket: bool,
}
#[derive(Component)]
pub struct BattleProp;
#[derive(Component)]
struct Hud(u8);
#[derive(Component)]
struct ScopeMask;
#[derive(Component)]
pub struct PackageFilm;
#[derive(Component)]
pub struct PackageLabel;
#[derive(Component)]
pub struct CutsceneKnife;
#[derive(Component)]
struct MicrowaveDigit(usize, usize);
#[derive(Component)]
struct Smoke(usize);
#[derive(Component)]
struct MicrowaveGlow;
#[derive(Resource, Clone)]
struct Visuals {
    sphere: Handle<Mesh>,
    capsule: Handle<Mesh>,
    cube: Handle<Mesh>,
    red: Handle<StandardMaterial>,
    green: Handle<StandardMaterial>,
    orange: Handle<StandardMaterial>,
    fur: Handle<StandardMaterial>,
    dark: Handle<StandardMaterial>,
    white: Handle<StandardMaterial>,
    steel: Handle<StandardMaterial>,
    pew: Handle<AudioSource>,
    boom: Handle<AudioSource>,
    bite: Handle<AudioSource>,
    ding: Handle<AudioSource>,
}
#[derive(Resource)]
pub struct Game {
    phase: Phase,
    pub elapsed: f32,
    phase_time: f32,
    pub position: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    vertical: f32,
    pub infected: bool,
    pub score: u32,
    pub kills: u32,
    pub weapon: Weapon,
    pub ammo: [i32; 5],
    pub owned: [bool; 5],
    cooldown: f32,
    pub scoped: bool,
    hit: f32,
    message: String,
    message_time: f32,
    enemies: Vec<Enemy>,
    pickups: Vec<Pickup>,
    effects: Vec<Effect>,
    camera: Option<Entity>,
    knife: Option<Entity>,
    started: bool,
    pub network: bool,
    pub network_id: u32,
    pub online_count: usize,
    network_round: u32,
    pub pending_shot: bool,
    pub pending_pickup: Option<usize>,
    pub pending_bite: bool,
    pub direction: Vec3,
    pub bite_time: f32,
    frame: u32,
    viewmodels: Vec<(Weapon, Entity)>,
    pub feast: Feast,
    pub roster: Vec<Player>,
    actors: HashMap<u32, Entity>,
    last_feast_shot: u32,
    pub demo: bool,
    pub alert: String,
}
impl Game {
    pub fn active(&self) -> bool {
        self.phase != Phase::Dormant
    }
    pub fn playing(&self) -> bool {
        matches!(
            self.phase,
            Phase::Warmup | Phase::Siege | Phase::Famine | Phase::Over
        )
    }
    pub fn phase_name(&self) -> &'static str {
        match self.phase {
            Phase::Dormant => "Cinematic",
            Phase::Knife => "Knife",
            Phase::Peeling => "Peeling",
            Phase::Warmup => "Warmup",
            Phase::Siege => "Siege",
            Phase::Famine => "FreeForAll",
            Phase::Over => "RoundOver",
        }
    }
    pub fn fear(&self) -> f32 {
        match self.phase {
            Phase::Knife => 0.2 + self.phase_time / 20.,
            Phase::Peeling => 0.45 + (self.phase_time / 7.5) * 0.55,
            _ => 0.2,
        }
    }
    pub fn cutscene_time(&self) -> Option<f32> {
        match self.phase {
            Phase::Knife => Some(self.phase_time),
            Phase::Peeling => Some(4.5 + self.phase_time),
            _ => None,
        }
    }
    pub fn begin(&mut self) {
        self.feast = Feast::new(self.demo);
        self.roster = self.feast.players.clone();
        self.online_count = 5;
        self.last_feast_shot = 0;
        self.alert = self.feast.alert.clone();
        self.phase = Phase::Warmup;
        self.phase_time = 0.;
        self.elapsed = 0.;
        self.position = SPAWN;
        self.yaw = 0.9;
        self.pitch = 0.;
        self.started = false;
        self.vertical = 0.;
        self.infected = false;
        self.score = 0;
        self.kills = 0;
        self.weapon = Weapon::Pistol;
        self.ammo = [-1, 3, 0, 0, 0];
        self.owned = [true, true, false, false, false];
        self.cooldown = 0.;
        self.scoped = false;
        self.hit = 0.;
        self.bite_time = 0.;
        for pickup in &mut self.pickups {
            pickup.state.ready = 0.;
        }
    }
    fn notify(&mut self, s: impl Into<String>) {
        self.message = s.into();
        self.message_time = 2.5;
    }

    pub fn set_network_state(
        &mut self,
        elapsed: f32,
        infected: bool,
        score: u32,
        kills: u32,
        ammo: [i32; 5],
        owned: [bool; 5],
    ) {
        self.network = true;
        self.elapsed = elapsed;
        self.infected = infected;
        self.score = score;
        self.kills = kills;
        self.ammo = ammo;
        self.owned = owned;
        self.phase = if elapsed >= 210. {
            Phase::Over
        } else if elapsed >= WARMUP {
            Phase::Siege
        } else {
            Phase::Warmup
        };
    }
}

fn child(
    commands: &mut Commands,
    parent: Entity,
    mesh: &Handle<Mesh>,
    material: &Handle<StandardMaterial>,
    at: Vec3,
    scale: Vec3,
) -> Entity {
    let e = commands
        .spawn((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            Transform::from_translation(at).with_scale(scale),
        ))
        .id();
    commands.entity(parent).add_child(e);
    e
}
fn panel_text(
    commands: &mut Commands,
    kind: u8,
    text: &str,
    left: Val,
    top: Val,
    bottom: Val,
    size: f32,
) {
    commands.spawn((
        Hud(kind),
        Text::new(text),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(Color::srgb(0.78, 0.94, 0.89)),
        Node {
            position_type: PositionType::Absolute,
            left,
            top,
            bottom,
            ..default()
        },
        Visibility::Hidden,
    ));
}
pub fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    server: Res<AssetServer>,
    options: Res<crate::runtime::Options>,
    adapter: Option<Res<bevy::render::renderer::RenderAdapterInfo>>,
) {
    let steel = mats.add(StandardMaterial {
        base_color: Color::srgb(0.42, 0.53, 0.56),
        metallic: 0.8,
        perceptual_roughness: 0.24,
        ..default()
    });
    let dark = mat(&mut mats, Color::srgb(0.018, 0.028, 0.026), 0.42);
    let red = mats.add(StandardMaterial {
        base_color: Color::srgb(1., 0.015, 0.03),
        emissive: LinearRgba::rgb(8., 0.02, 0.03),
        unlit: true,
        ..default()
    });
    let green = mats.add(StandardMaterial {
        base_color: Color::srgb(0.12, 0.8, 0.14),
        emissive: LinearRgba::rgb(0.03, 0.2, 0.01),
        ..default()
    });
    let orange = mats.add(StandardMaterial {
        base_color: Color::srgb(1., 0.3, 0.015),
        emissive: LinearRgba::rgb(4., 0.7, 0.01),
        unlit: true,
        ..default()
    });
    let white = mat(&mut mats, Color::srgb(0.94, 0.91, 0.75), 0.5);
    let fur = mat(&mut mats, Color::srgb(0.18, 0.22, 0.16), 0.88);
    let visuals = Visuals {
        sphere: meshes.add(Sphere::new(1.).mesh().uv(12, 8)),
        capsule: meshes.add(Capsule3d::new(1., 1.).mesh().longitudes(12).latitudes(6)),
        cube: meshes.add(Cuboid::default()),
        red,
        green,
        orange,
        fur,
        dark: dark.clone(),
        white,
        steel: steel.clone(),
        pew: server.load("audio/pew.wav"),
        boom: server.load("audio/boom.wav"),
        bite: server.load("audio/bite.wav"),
        ding: server.load("audio/ding.wav"),
    };
    // Continuous counter extension gives hotdogs room to strafe around kitchen cover.
    let stone = mat(&mut mats, Color::srgb(0.35, 0.38, 0.36), 0.42);
    box_mesh(
        &mut commands,
        &mut meshes,
        stone,
        Vec3::new(3.65, 0.045, 1.40),
        Vec3::new(0., 0.88, 2.95),
    );
    for (at, size) in [
        (Vec3::new(-0.34, 0.965, 2.81), Vec3::new(0.22, 0.125, 0.22)),
        (Vec3::new(0.46, 0.96, 2.55), Vec3::new(0.24, 0.115, 0.19)),
    ] {
        box_mesh(&mut commands, &mut meshes, steel.clone(), size, at);
    }
    // Toaster, slots, fixed hitscan turret and a small red tracking optic.
    box_mesh(
        &mut commands,
        &mut meshes,
        steel.clone(),
        Vec3::new(0.35, 0.24, 0.24),
        Vec3::new(1.47, 1.025, 3.30),
    );
    for x in [1.40, 1.53] {
        box_mesh(
            &mut commands,
            &mut meshes,
            dark.clone(),
            Vec3::new(0.065, 0.008, 0.16),
            Vec3::new(x, 1.149, 3.30),
        );
    }
    let turret = commands
        .spawn((
            Name::new("Toaster turret — fixed pulse hitscan"),
            Transform::from_xyz(1.47, 1.20, 3.22),
        ))
        .id();
    child(
        &mut commands,
        turret,
        &visuals.sphere,
        &steel,
        Vec3::ZERO,
        Vec3::new(0.065, 0.035, 0.045),
    );
    child(
        &mut commands,
        turret,
        &visuals.cube,
        &steel,
        Vec3::new(0., 0., -0.065),
        Vec3::new(0.023, 0.024, 0.10),
    );
    child(
        &mut commands,
        turret,
        &visuals.sphere,
        &visuals.red,
        Vec3::new(0., 0.015, -0.12),
        Vec3::splat(0.007),
    );
    // Digital microwave clock: actual lit geometry, visible from the hotdog's view.
    let digitmat = mats.add(StandardMaterial {
        base_color: Color::srgb(0.35, 1., 0.53),
        emissive: LinearRgba::rgb(0.3, 4., 0.7),
        unlit: true,
        ..default()
    });
    for digit in 0..4 {
        for segment in 0..7 {
            let (x, y, sx, sy) = match segment {
                0 => (0., 0.012, 0.009, 0.002),
                1 => (0.005, 0.006, 0.002, 0.010),
                2 => (0.005, -0.006, 0.002, 0.010),
                3 => (0., -0.012, 0.009, 0.002),
                4 => (-0.005, -0.006, 0.002, 0.010),
                5 => (-0.005, 0.006, 0.002, 0.010),
                _ => (0., 0., 0.009, 0.002),
            };
            let e = box_mesh(
                &mut commands,
                &mut meshes,
                digitmat.clone(),
                Vec3::new(sx, sy, 0.001),
                Vec3::new(-1.05 + digit as f32 * 0.014 + x, 1.145 + y, 3.073),
            );
            commands.entity(e).insert(MicrowaveDigit(digit, segment));
        }
    }
    let glow = mats.add(StandardMaterial {
        base_color: Color::srgba(0.5, 0.04, 0.005, 0.3),
        emissive: LinearRgba::rgb(2., 0.09, 0.002),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    let e = box_mesh(
        &mut commands,
        &mut meshes,
        glow,
        Vec3::new(0.31, 0.16, 0.001),
        Vec3::new(-1.23, 1.05, 3.074),
    );
    commands
        .entity(e)
        .insert((MicrowaveGlow, Visibility::Hidden));
    // Flickering silhouettes behind the door suggest the threat before it emerges.
    for i in 0..3 {
        let e = commands
            .spawn((
                Mesh3d(visuals.sphere.clone()),
                MeshMaterial3d(dark.clone()),
                Transform::from_xyz(-1.30 + i as f32 * 0.075, 1.04, 3.069)
                    .with_scale(Vec3::new(0.026, 0.055, 0.001)),
                MicrowaveGlow,
                Visibility::Hidden,
            ))
            .id();
        let _ = e;
    }
    let smoke = mats.add(StandardMaterial {
        base_color: Color::srgba(0.11, 0.14, 0.12, 0.14),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    for i in 0..10 {
        commands.spawn((
            Smoke(i),
            Mesh3d(visuals.sphere.clone()),
            MeshMaterial3d(smoke.clone()),
            Transform::default(),
            Visibility::Hidden,
            bevy::light::NotShadowCaster,
        ));
    }
    // Knife exists before Maya reaches for it; it is later used to split the film.
    let knife = commands
        .spawn((
            CutsceneKnife,
            Name::new("Chef knife"),
            Transform::from_xyz(0.52, FLOOR + 0.022, 3.04),
            Visibility::Hidden,
        ))
        .id();
    child(
        &mut commands,
        knife,
        &visuals.cube,
        &steel,
        Vec3::new(0., 0., -0.055),
        Vec3::new(0.004, 0.035, 0.16),
    );
    child(
        &mut commands,
        knife,
        &visuals.cube,
        &dark,
        Vec3::new(0., 0., 0.065),
        Vec3::new(0.012, 0.023, 0.08),
    );
    for z in [0.04, 0.085] {
        child(
            &mut commands,
            knife,
            &visuals.sphere,
            &steel,
            Vec3::new(0.007, 0., z),
            Vec3::splat(0.003),
        );
    }
    let locations = [
        (-0.70, 2.45, Weapon::Sniper, 6),
        (0.06, 3.40, Weapon::Flame, 90),
        (1.60, 2.38, Weapon::Bazooka, 4),
        (-1.65, 2.40, Weapon::Pistol, 12),
        (-0.06, 2.38, Weapon::Pistol, 12),
        (1.10, 2.55, Weapon::Sniper, 4),
    ];
    let mut pickups = vec![];
    for (id, (x, z, weapon, ammo)) in locations.into_iter().enumerate() {
        let root = commands
            .spawn((
                BattleProp,
                Name::new(weapon.name()),
                Transform::from_xyz(x, FLOOR + 0.055, z),
                Visibility::Hidden,
            ))
            .id();
        child(
            &mut commands,
            root,
            &visuals.cube,
            &visuals.steel,
            Vec3::ZERO,
            Vec3::new(
                0.018,
                0.022,
                if weapon == Weapon::Sniper {
                    0.15
                } else {
                    0.085
                },
            ),
        );
        child(
            &mut commands,
            root,
            &visuals.sphere,
            &visuals.green,
            Vec3::new(0., 0.035, 0.),
            Vec3::splat(0.009),
        );
        if weapon == Weapon::Sniper {
            child(
                &mut commands,
                root,
                &visuals.cube,
                &dark,
                Vec3::new(0., 0.022, -0.01),
                Vec3::new(0.014, 0.015, 0.045),
            );
        }
        pickups.push(Pickup {
            state: PickupState {
                id,
                p: [x, FLOOR + 0.04, z],
                weapon: weapon as usize,
                ammo,
                ready: 0.,
            },
            entity: root,
        });
    }
    panel_text(
        &mut commands,
        0,
        "",
        Val::Px(25.),
        Val::Px(94.),
        Val::Auto,
        14.,
    );
    panel_text(
        &mut commands,
        1,
        "",
        Val::Px(25.),
        Val::Auto,
        Val::Px(28.),
        17.,
    );
    panel_text(
        &mut commands,
        2,
        "",
        Val::Percent(39.),
        Val::Percent(66.),
        Val::Auto,
        18.,
    );
    panel_text(
        &mut commands,
        3,
        "+",
        Val::Percent(49.6),
        Val::Percent(48.),
        Val::Auto,
        23.,
    );
    panel_text(
        &mut commands,
        4,
        "",
        Val::Percent(52.),
        Val::Px(94.),
        Val::Auto,
        14.,
    );
    // Build the scope in memory so both builds are independent of an external UI image.
    let scope = images.add(scope_image());
    commands
        .spawn((
            ScopeMask,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.),
                top: Val::Px(0.),
                width: Val::Percent(100.),
                height: Val::Percent(100.),
                justify_content: JustifyContent::Center,
                overflow: Overflow::clip(),
                ..default()
            },
            ZIndex(-1),
            Visibility::Hidden,
        ))
        .with_children(|parent| {
            parent.spawn((
                Node {
                    height: Val::Percent(100.),
                    flex_grow: 1.,
                    ..default()
                },
                BackgroundColor(Color::BLACK),
            ));
            parent.spawn((
                ImageNode::new(scope),
                Node {
                    height: Val::Percent(100.),
                    aspect_ratio: Some(1.),
                    flex_shrink: 0.,
                    ..default()
                },
            ));
            parent.spawn((
                Node {
                    height: Val::Percent(100.),
                    flex_grow: 1.,
                    ..default()
                },
                BackgroundColor(Color::BLACK),
            ));
        });
    let models = crate::player_model::PlayerModels::new(
        &mut meshes,
        &mut mats,
        &server,
        adapter.is_none_or(|a| format!("{:?}", a.device_type) != "Cpu"),
    );
    commands.insert_resource(models);
    build_ramps(&mut commands, &mut meshes, &mut mats);
    build_survival_hud(&mut commands);
    commands.insert_resource(visuals);
    commands.insert_resource(Game {
        phase: Phase::Dormant,
        elapsed: 0.,
        phase_time: 0.,
        position: SPAWN,
        yaw: 0.9,
        pitch: 0.,
        vertical: 0.,
        infected: false,
        score: 0,
        kills: 0,
        weapon: Weapon::Pistol,
        ammo: [-1, 3, 0, 0, 0],
        owned: [true, true, false, false, false],
        cooldown: 0.,
        scoped: false,
        hit: 0.,
        message: String::new(),
        message_time: 0.,
        enemies: vec![],
        pickups,
        effects: vec![],
        camera: None,
        knife: Some(knife),
        started: false,
        network: false,
        network_id: 0,
        online_count: 1,
        network_round: 0,
        pending_shot: false,
        pending_pickup: None,
        pending_bite: false,
        direction: Vec3::NEG_Z,
        bite_time: 0.,
        frame: 0,
        viewmodels: vec![],
        feast: Feast::new(options.demo),
        roster: Feast::new(options.demo).players,
        actors: HashMap::new(),
        last_feast_shot: 0,
        demo: options.demo,
        alert: String::new(),
    });
}

fn scope_image() -> Image {
    const SIZE: u32 = 512;
    let mut pixels = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let dx = (x as f32 + 0.5) / SIZE as f32 * 2. - 1.;
            let dy = (y as f32 + 0.5) / SIZE as f32 * 2. - 1.;
            let radius = dx.hypot(dy);
            let reticle =
                (dx.abs() < 0.003 && dy.abs() > 0.035) || (dy.abs() < 0.003 && dx.abs() > 0.035);
            let color = if radius >= 0.94 {
                [0, 0, 0, 255]
            } else if radius >= 0.925 || reticle {
                [100, 160, 140, 230]
            } else {
                [0, 0, 0, 0]
            };
            pixels.extend_from_slice(&color);
        }
    }
    Image::new(
        Extent3d {
            width: SIZE,
            height: SIZE,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}

fn piece(
    world: &mut World,
    parent: Entity,
    mesh: &Handle<Mesh>,
    material: &Handle<StandardMaterial>,
    at: Vec3,
    scale: Vec3,
) -> Entity {
    let id = world
        .spawn((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            Transform::from_translation(at).with_scale(scale),
        ))
        .id();
    world.entity_mut(parent).add_child(id);
    id
}
fn cat(world: &mut World, v: &Visuals, p: Vec3, id: u32) -> Entity {
    let root = world
        .spawn((
            Name::new(format!("Zombie alley cat {id}")),
            Transform::from_translation(p),
            Visibility::default(),
        ))
        .id();
    piece(
        world,
        root,
        &v.sphere,
        &v.fur,
        Vec3::new(0., 0.055, 0.015),
        Vec3::new(0.033, 0.037, 0.067),
    );
    piece(
        world,
        root,
        &v.sphere,
        &v.fur,
        Vec3::new(0., 0.09, -0.043),
        Vec3::new(0.032, 0.029, 0.027),
    );
    for x in [-0.02, 0.02] {
        piece(
            world,
            root,
            &v.cube,
            &v.fur,
            Vec3::new(x, 0.121, -0.04),
            Vec3::new(0.019, 0.031, 0.016),
        );
        piece(
            world,
            root,
            &v.sphere,
            &v.green,
            Vec3::new(x * 0.65, 0.096, -0.066),
            Vec3::new(0.007, 0.005, 0.003),
        );
        for z in [-0.03, 0.05] {
            piece(
                world,
                root,
                &v.cube,
                &v.fur,
                Vec3::new(x, 0.022, z),
                Vec3::new(0.013, 0.044, 0.015),
            );
        }
        piece(
            world,
            root,
            &v.cube,
            &v.white,
            Vec3::new(x * 0.6, 0.074, -0.067),
            Vec3::new(0.004, 0.013, 0.004),
        );
    }
    piece(
        world,
        root,
        &v.capsule,
        &v.fur,
        Vec3::new(0., 0.07, 0.10),
        Vec3::new(0.006, 0.04, 0.006),
    );
    root
}
pub fn remote_hotdog(world: &mut World, p: Vec3, _infected: bool, id: u32) -> Entity {
    let models = world
        .resource::<crate::player_model::PlayerModels>()
        .clone();
    models.spawn(world, p, id)
}
fn audio(world: &mut World, sound: Handle<AudioSource>) {
    world.spawn((AudioPlayer::new(sound), PlaybackSettings::DESPAWN));
}
fn trail(world: &mut World, game: &mut Game, v: &Visuals, a: Vec3, b: Vec3) {
    let delta = b - a;
    let length = delta.length();
    if length < 0.001 {
        return;
    }
    let id = world
        .spawn((
            Mesh3d(v.cube.clone()),
            MeshMaterial3d(v.red.clone()),
            Transform::from_translation((a + b) * 0.5)
                .with_scale(Vec3::new(0.0012, 0.0012, length))
                .looking_to(delta, Vec3::Y),
            bevy::light::NotShadowCaster,
        ))
        .id();
    game.effects.push(Effect {
        entity: id,
        left: 0.065,
        velocity: Vec3::ZERO,
        rocket: false,
    });
}
fn wall_distance(origin: Vec3, dir: Vec3) -> f32 {
    feast::cover(origin, dir)
}
fn shoot(world: &mut World, g: &mut Game, v: &Visuals, origin: Vec3, dir: Vec3) {
    if g.cooldown > 0. || g.phase == Phase::Over {
        return;
    }
    if !g.network && !g.feast.fire(1, dir, g.weapon as usize) {
        return;
    }
    g.cooldown = g.weapon.delay();
    g.pending_shot = true;
    if g.weapon == Weapon::Knife {
        audio(world, v.bite.clone());
        return;
    }
    audio(world, v.pew.clone());
    let range = g.weapon.range().min(wall_distance(origin, dir));
    trail(
        world,
        g,
        v,
        origin + dir * 0.025,
        origin + dir * range.min(3.),
    );
}
fn phase(world: &mut World, g: &mut Game, next: Phase) {
    g.phase = next;
    g.phase_time = 0.;
    crate::maya::publish_stage(match next {
        Phase::Knife => 7,
        Phase::Peeling => 8,
        Phase::Warmup => 9,
        Phase::Siege => 10,
        Phase::Famine => 13,
        Phase::Over => 12,
        _ => 0,
    });
    info!("Kitchen combat: {:?}", next);
    let _ = world;
}

pub fn tick(world: &mut World) {
    let frame_dt = world.resource::<Time<Real>>().delta_secs();
    let dt = frame_dt.min(0.05);
    let now = world.resource::<Time<Real>>().elapsed_secs();
    let keys = world.resource::<ButtonInput<KeyCode>>().clone();
    let mouse = world.resource::<ButtonInput<MouseButton>>().clone();
    let motion = world.resource::<AccumulatedMouseMotion>().delta;
    let options = world.resource::<crate::runtime::Options>().clone();
    let complete = world
        .get_resource::<crate::maya::BreakfastShift>()
        .is_some_and(|s| s.finished());
    let v = world.resource::<Visuals>().clone();
    world.resource_scope(|world, gmut: Mut<Game>| {
        let mut g = gmut;
        g.frame += 1;
        g.pending_shot = false;
        g.pending_pickup = None;
        g.pending_bite = false;
        if g.camera.is_none() {
            g.camera = world
                .query_filtered::<Entity, With<crate::maya::HotdogCamera>>()
                .iter(world)
                .next();
        }
        if g.phase == Phase::Dormant {
            if options.skip_intro || (options.profile && now > 18.) {
                g.begin();
                phase(world, &mut g, Phase::Warmup);
            } else if complete {
                phase(world, &mut g, Phase::Knife);
            } else {
                return;
            }
        }
        // Bound movement steps without stretching clocks when a frame takes longer.
        g.phase_time += frame_dt;
        g.cooldown = (g.cooldown - frame_dt).max(0.);
        g.hit = (g.hit - frame_dt).max(0.);
        g.message_time = (g.message_time - frame_dt).max(0.);
        if g.phase == Phase::Knife && g.phase_time > 4.5 {
            phase(world, &mut g, Phase::Peeling);
        }
        if g.phase == Phase::Peeling && g.phase_time > 7.5 {
            g.begin();
            phase(world, &mut g, Phase::Warmup);
        }
        if let Some(t) = g.cutscene_time() {
            if let Some(id) = g.knife {
                if let Some(mut vis) = world.get_mut::<Visibility>(id) {
                    *vis = Visibility::Visible;
                }
                let a = Vec3::new(0.52, FLOOR + 0.022, 3.04);
                let hand = if t < 2.0 {
                    a
                } else if t < 4.5 {
                    a.lerp(Vec3::new(0.79, 1.09, 3.10), smooth((t - 2.) / 2.5))
                } else {
                    Vec3::new(0.75 + (smooth((t - 4.5) / 5.) * 0.18), 1.005, 3.14)
                };
                if let Some(mut tr) = world.get_mut::<Transform>(id) {
                    tr.translation = hand;
                    tr.rotation = Quat::from_rotation_z(-0.5)
                        * Quat::from_rotation_x(if t > 4.5 { -0.6 } else { -0.2 });
                }
            }
            let peeling = smooth((t - 6.2) / 5.8);
            let films: Vec<Entity> = world
                .query_filtered::<Entity, With<PackageFilm>>()
                .iter(world)
                .collect();
            for e in films {
                if let Some(mut tr) = world.get_mut::<Transform>(e) {
                    tr.rotation = Quat::from_rotation_x(-peeling * 2.2);
                    tr.translation.y = 0.038 + peeling * 0.09;
                    tr.scale.z = 1. - peeling * 0.7;
                }
            }
            if let Some(cam) = g.camera {
                world.entity_mut(cam).remove::<ChildOf>();
                let pos = if t < 4.5 {
                    Vec3::new(0.91, 1.15, 2.87)
                } else {
                    Vec3::new(0.81, 1.12, 3.08)
                };
                let target = if t < 4.5 {
                    Vec3::new(0.57, 0.97, 3.04)
                } else {
                    Vec3::new(0.83, 0.96, 3.23)
                };
                *world.get_mut::<Transform>(cam).unwrap() =
                    Transform::from_translation(pos).looking_at(target, Vec3::Y);
                if let Projection::Perspective(ref mut p) =
                    *world.get_mut::<Projection>(cam).unwrap()
                {
                    p.fov = 60_f32.to_radians();
                }
            }
            update_hud(world, &g);
            return;
        }
        if !g.started {
            g.started = true;
            if let Some(cam) = g.camera {
                world.entity_mut(cam).remove::<ChildOf>();
            }
            // The human actors leave the combat area; no skinning/cloth draw cost during combat.
            let humans: Vec<Entity> = world
                .query_filtered::<Entity, With<crate::human::Human>>()
                .iter(world)
                .collect();
            for e in humans {
                world.entity_mut(e).insert(Visibility::Hidden);
            }
            if let Some(id) = g.knife {
                world.entity_mut(id).insert(Visibility::Hidden);
            }
            let films: Vec<Entity> = world
                .query_filtered::<Entity, Or<(With<PackageFilm>, With<PackageLabel>)>>()
                .iter(world)
                .collect();
            for e in films {
                world.entity_mut(e).insert(Visibility::Hidden);
            }
            if !options.demo && g.viewmodels.is_empty() {
                if let Some(cam) = g.camera {
                    g.viewmodels = build_viewmodels(world, &v, cam);
                }
            }
            crate::maya::publish_stage(if g.infected {
                11
            } else if g.elapsed >= WARMUP {
                10
            } else {
                9
            });
            g.notify("ONE ZOMBIE WAVE | collect weapons and ammo | E to pick up");
        }
        if g.phase == Phase::Over
            && !g.network
            && (keys.just_pressed(KeyCode::Enter) || (options.demo && g.phase_time > 8.))
        {
            clear_round(world, &mut g);
            g.begin();
            phase(world, &mut g, Phase::Warmup);
        }
        if g.phase == Phase::Over {
            for mut cursor in world.query::<&mut CursorOptions>().iter_mut(world) {
                cursor.grab_mode = CursorGrabMode::None;
                cursor.visible = true;
            }
            g.scoped = false;
            update_hud(world, &g);
            return;
        }
        let mut captured = false;
        for (mut cursor, window) in world
            .query::<(&mut CursorOptions, &Window)>()
            .iter_mut(world)
        {
            if keys.just_pressed(KeyCode::Escape) {
                cursor.grab_mode = CursorGrabMode::None;
                cursor.visible = true;
            } else if mouse.just_pressed(MouseButton::Left) && window.focused {
                cursor.grab_mode = CursorGrabMode::Locked;
                cursor.visible = false;
            }
            captured = cursor.grab_mode == CursorGrabMode::Locked;
        }
        if captured || options.profile {
            let sensitivity = if g.scoped { 0.00065 } else { 0.0022 };
            g.yaw -= motion.x * sensitivity;
            g.pitch = (g.pitch - motion.y * sensitivity).clamp(-1.48, 1.48);
        }
        if options.profile {
            g.yaw += dt * 0.18;
            g.pitch = (now * 0.33).sin() * 0.10;
        }
        let rotation = Quat::from_rotation_y(g.yaw) * Quat::from_rotation_x(g.pitch);
        let dir = rotation * Vec3::NEG_Z;
        g.direction = dir;
        let mut movement = Vec2::ZERO;
        for (key, delta) in [
            (KeyCode::KeyW, Vec2::new(0., -1.)),
            (KeyCode::KeyS, Vec2::Y),
            (KeyCode::KeyA, Vec2::NEG_X),
            (KeyCode::KeyD, Vec2::X),
        ] {
            if keys.pressed(key) {
                movement += delta;
            }
        }
        let alive = g
            .roster
            .iter()
            .find(|p| p.id == if g.network { g.network_id } else { 1 })
            .is_none_or(|p| p.alive);
        if options.demo || !alive {
            movement = Vec2::ZERO;
        }
        let speed = SPEED;
        let velocity = Quat::from_rotation_y(g.yaw)
            * Vec3::new(
                movement.normalize_or_zero().x,
                0.,
                movement.normalize_or_zero().y,
            )
            * speed;
        let old = g.position;
        let candidate = old + velocity * dt;
        let navpos = Vec2::new(old.x, old.z);
        let nextx = Vec2::new(candidate.x, old.z);
        if feast::can_step(old, Vec3::new(nextx.x, old.y, nextx.y)) {
            g.position.x = candidate.x;
        }
        let nextz = Vec2::new(g.position.x, candidate.z);
        if feast::can_step(old, Vec3::new(nextz.x, old.y, nextz.y)) {
            g.position.z = candidate.z;
        }
        let _ = navpos;
        let ground = feast::ground(g.position.x, g.position.z);
        if keys.just_pressed(KeyCode::Space) && g.position.y <= ground + 0.001 {
            g.vertical = 0.8;
        }
        g.vertical -= 2.8 * dt;
        let vertical = g.vertical;
        g.position.y = (g.position.y + vertical * dt).max(ground);
        if g.position.y <= ground {
            g.vertical = 0.;
        }
        if !g.network && !options.demo {
            let pos = g.position;
            let yaw = g.yaw;
            g.feast.move_player(1, pos, yaw);
        }
        for (key, weapon) in [
            (KeyCode::Digit1, Weapon::Knife),
            (KeyCode::Digit2, Weapon::Pistol),
            (KeyCode::Digit3, Weapon::Sniper),
            (KeyCode::Digit4, Weapon::Flame),
            (KeyCode::Digit5, Weapon::Bazooka),
        ] {
            if keys.just_pressed(key) && g.owned[weapon as usize] {
                g.weapon = weapon;
                g.scoped = false;
            }
        }
        if mouse.just_pressed(MouseButton::Right) && g.weapon == Weapon::Sniper {
            g.scoped = !g.scoped;
        }
        let pos = g.position;
        let elapsed = g.elapsed;
        for i in 0..g.pickups.len() {
            let p = Vec3::from_array(g.pickups[i].state.p);
            let available = g.pickups[i].state.ready <= elapsed;
            if let Some(mut vis) = world.get_mut::<Visibility>(g.pickups[i].entity) {
                *vis = if available {
                    Visibility::Visible
                } else {
                    Visibility::Hidden
                };
            }
            if let Some(mut tr) = world.get_mut::<Transform>(g.pickups[i].entity) {
                tr.rotation = Quat::from_rotation_y(now * 0.7);
                tr.translation.y = FLOOR + 0.05 + (now * 2. + i as f32).sin() * 0.008;
            }
            if available && p.distance(pos + Vec3::Y * 0.04) < 0.15 && !g.infected {
                let w = match g.pickups[i].state.weapon {
                    2 => Weapon::Sniper,
                    3 => Weapon::Flame,
                    4 => Weapon::Bazooka,
                    _ => Weapon::Pistol,
                };
                if keys.just_pressed(KeyCode::KeyE) {
                    g.pending_pickup = Some(i);
                    if !g.network && g.feast.pickup(1, i) {
                        g.weapon = w;
                    }
                    let amount = g.pickups[i].state.ammo;
                    g.notify(format!("{} +{} AMMO", w.name(), amount));
                } else if g.message_time <= 0. {
                    g.message = format!("E | {} / AMMO", w.name());
                    g.message_time = 0.08;
                }
            }
        }
        if !options.demo
            && (keys.just_pressed(KeyCode::KeyF)
                || (keys.just_pressed(KeyCode::KeyE) && g.phase == Phase::Famine))
        {
            g.pending_bite = true;
            if !g.network && g.feast.eat(1) {
                audio(world, v.bite.clone());
            }
        }
        let origin = g.position + Vec3::Y * EYE;
        if alive
            && !options.demo
            && ((captured && mouse.pressed(MouseButton::Left))
                || (options.profile && g.elapsed > 31.))
        {
            shoot(world, &mut g, &v, origin, dir);
        }
        if let Some(cam) = g.camera {
            let tr = Transform::from_translation(origin).with_rotation(rotation);
            *world.get_mut::<Transform>(cam).unwrap() = tr;
            if let Projection::Perspective(ref mut p) = *world.get_mut::<Projection>(cam).unwrap() {
                p.fov = if g.scoped {
                    18_f32.to_radians()
                } else {
                    85_f32.to_radians()
                };
                p.near = 0.004;
            }
        }
        for &(weapon, entity) in &g.viewmodels {
            if let Some(mut vis) = world.get_mut::<Visibility>(entity) {
                *vis = if alive && !options.demo && (!g.infected && weapon == g.weapon && !g.scoped)
                    || (g.infected && weapon == Weapon::Knife)
                {
                    Visibility::Visible
                } else {
                    Visibility::Hidden
                };
            }
            if let Some(mut tr) = world.get_mut::<Transform>(entity) {
                let recoil = (g.cooldown / g.weapon.delay()).powi(4) * 0.012;
                tr.translation = Vec3::new(0.045, -0.047, -0.105 + recoil);
                tr.rotation = Quat::from_rotation_x(recoil * 8.);
            }
        }
        if g.infected {
            if let Some((_, e)) = g.viewmodels.iter().find(|(w, _)| *w == Weapon::Knife) {
                let children: Vec<Entity> = world
                    .get::<Children>(*e)
                    .map(|c| c.iter().collect())
                    .unwrap_or_default();
                for id in children {
                    world.entity_mut(id).insert(MeshMaterial3d(v.green.clone()));
                }
            }
        }
        let mut i = 0;
        while i < g.effects.len() {
            let e = &mut g.effects[i];
            e.left -= frame_dt;
            if e.rocket {
                let velocity = e.velocity;
                let mut point = None;
                if let Some(mut tr) = world.get_mut::<Transform>(e.entity) {
                    tr.translation += velocity * dt;
                    point = Some(tr.translation);
                }
                if let Some(p) = point {
                    if wall_distance(p, velocity.normalize()) < 0.015
                        || p.y < FLOOR
                        || g.enemies
                            .iter()
                            .any(|enemy| Vec3::from_array(enemy.state.p).distance(p) < 0.09)
                    {
                        g.effects[i].left = 0.;
                        audio(world, v.boom.clone());
                    }
                }
            }
            if g.effects[i].left <= 0. {
                let effect = g.effects.swap_remove(i);
                world.entity_mut(effect.entity).despawn();
            } else {
                i += 1;
            }
        }
        if !g.network {
            g.feast.tick(frame_dt);
            sync_local(world, &mut g, &v);
        }
        update_players(world, &mut g, now);
        if options.demo || !alive {
            if let Some(cam) = g.camera {
                let angle = now * 0.18;
                let eye = Vec3::new(angle.sin() * 0.95, 1.43, 1.95 + angle.cos() * 0.12);
                *world.get_mut::<Transform>(cam).unwrap() = Transform::from_translation(eye)
                    .looking_at(Vec3::new(0.1, 1.025, 3.02), Vec3::Y);
                if let Projection::Perspective(ref mut p) =
                    *world.get_mut::<Projection>(cam).unwrap()
                {
                    p.fov = 58_f32.to_radians();
                }
            }
        }
        microwave(world, &g, now);
        update_hud(world, &g);
    });
}
fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
fn microwave(world: &mut World, g: &Game, now: f32) {
    const DIGITS: [u8; 10] = [
        0b0111111, 0b0000110, 0b1011011, 0b1001111, 0b1100110, 0b1101101, 0b1111101, 0b0000111,
        0b1111111, 0b1101111,
    ];
    let remaining = (g.feast.warmup - g.elapsed).ceil().max(0.) as usize;
    let digits = [0, remaining / 60, remaining % 60 / 10, remaining % 10];
    for (digit, mut vis) in world
        .query::<(&MicrowaveDigit, &mut Visibility)>()
        .iter_mut(world)
    {
        *vis = if DIGITS[digits[digit.0].min(9)] & (1 << digit.1) != 0 {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
    for mut vis in world
        .query_filtered::<&mut Visibility, With<MicrowaveGlow>>()
        .iter_mut(world)
    {
        *vis = if (now * 17.).sin() > -0.3 {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
    for (smoke, mut tr, mut vis) in world
        .query::<(&Smoke, &mut Transform, &mut Visibility)>()
        .iter_mut(world)
    {
        *vis = Visibility::Visible;
        let t = (now * 0.28 + smoke.0 as f32 * 0.1) % 1.;
        tr.translation = Vec3::new(
            -1.23 + (t * 8. + smoke.0 as f32).sin() * 0.045,
            1.18 + t * 0.38,
            3.14 - t * 0.035,
        );
        tr.scale = Vec3::splat(0.015 + t * 0.07);
    }
}
fn update_hud(world: &mut World, g: &Game) {
    for (kind, mut text, mut vis, mut color) in world
        .query::<(&Hud, &mut Text, &mut Visibility, &mut TextColor)>()
        .iter_mut(world)
    {
        *vis = if g.active() {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        let content = match kind.0 {
            0 => format!(
                "{} | {} PTS | {} Z KILLS",
                if g.phase == Phase::Famine {
                    "FREE FOR ALL"
                } else {
                    "COUNTER SIEGE"
                },
                g.score,
                g.kills
            ),
            1 => {
                if g.demo {
                    "AUTOPLAY | FIVE ACTIVE HOTDOGS\nONE ZOMBIE WAVE -> FREE FOR ALL\nYELLOW RAMPS LEAD TO THE TURRET DECK".into()
                } else if g.playing() {
                    format!(
                        "{}  {}\nWASD move | SPACE jump | E pickup/eat | F bite | 1-5 weapons\nLMB fire | RMB sniper scope | ESC release mouse",
                        if g.infected {
                            "ZOMBIE BITE"
                        } else {
                            g.weapon.name()
                        },
                        if g.infected || g.weapon == Weapon::Knife {
                            "INF".into()
                        } else {
                            format!("{} AMMO", g.ammo[g.weapon as usize])
                        }
                    )
                } else {
                    "".into()
                }
            }
            2 => {
                if g.phase == Phase::Knife {
                    "She reaches for the knife.".into()
                } else if g.phase == Phase::Peeling {
                    "That sound. The seal is opening.".into()
                } else if g.phase == Phase::Over {
                    format!("{} | ENTER for a new round", g.alert)
                } else if g.message_time > 0. {
                    g.message.clone()
                } else {
                    "".into()
                }
            }
            3 => {
                if g.playing() {
                    if g.hit > 0. {
                        "x"
                    } else if g.scoped {
                        "+"
                    } else {
                        "+"
                    }
                    .into()
                } else {
                    "".into()
                }
            }
            4 => {
                if g.playing() {
                    format!(
                        "{} | {} HOTDOGS",
                        match g.phase {
                            Phase::Warmup => format!(
                                "WAVE IN {:02}",
                                (g.feast.warmup - g.elapsed).ceil().max(0.) as u32
                            ),
                            Phase::Siege => format!("WAVE 1 / 1 | {} LEFT", g.enemies.len()),
                            Phase::Famine => "HP DROPPING | EAT TO SURVIVE".into(),
                            _ => "ROUND OVER".into(),
                        },
                        g.roster.iter().filter(|p| p.alive).count()
                    )
                } else {
                    "".into()
                }
            }
            _ => String::new(),
        };
        if text.0 != content {
            text.0 = content;
        }
        color.0 = if g.infected {
            Color::srgb(0.3, 1., 0.2)
        } else if kind.0 == 3 && g.hit > 0. {
            Color::srgb(1., 0.16, 0.12)
        } else {
            Color::srgb(0.78, 0.94, 0.89)
        };
    }
    update_survival_hud(world, g);
    for mut vis in world
        .query_filtered::<&mut Visibility, With<ScopeMask>>()
        .iter_mut(world)
    {
        *vis = if g.scoped && g.playing() {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
}

// Server snapshots are the only source of online damage, infection, points and ammunition.
fn clear_round(world: &mut World, g: &mut Game) {
    for enemy in g.enemies.drain(..) {
        world.entity_mut(enemy.entity).despawn();
    }
    for effect in g.effects.drain(..) {
        world.entity_mut(effect.entity).despawn();
    }
    for (_, entity) in g.viewmodels.drain(..) {
        world.entity_mut(entity).despawn();
    }
    for (_, entity) in g.actors.drain() {
        world.entity_mut(entity).despawn();
    }
    g.scoped = false;
    g.vertical = 0.;
    g.cooldown = 0.;
    g.started = false;
}

pub fn apply_snapshot(world: &mut World, snapshot: &serde_json::Value) {
    world.resource_scope(|world, mut g: Mut<Game>| {
        let Some(players) = snapshot["players"].as_array() else {
            return;
        };
        g.online_count = players.len();
        g.roster = serde_json::from_value(snapshot["players"].clone()).unwrap_or_default();
        g.alert = snapshot["alert"].as_str().unwrap_or("").into();
        g.feast.wave_spawned = snapshot["wave_spawned"].as_u64().unwrap_or(0) as u32;
        g.feast.wave_kills = snapshot["wave_kills"].as_u64().unwrap_or(0) as u32;
        g.feast.friendly_fire_events =
            snapshot["friendly_fire_events"].as_u64().unwrap_or(0) as u32;
        g.feast.famine_at = snapshot["famine_at"].as_f64().unwrap_or(0.) as f32;
        g.feast.warmup = snapshot["warmup"].as_f64().unwrap_or(12.) as f32;
        g.feast.winner = snapshot["winner"].as_u64().map(|id| id as u32);
        let Some(me) = players
            .iter()
            .find(|p| p["id"].as_u64() == Some(g.network_id as u64))
        else {
            return;
        };
        let round = snapshot["round"].as_u64().unwrap_or(0) as u32;
        if round != g.network_round {
            clear_round(world, &mut g);
            g.network_round = round;
            g.weapon = Weapon::Pistol;
        }
        let array_i = |key: &str| std::array::from_fn(|i| me[key][i].as_i64().unwrap_or(0) as i32);
        let ammo = array_i("ammo");
        let owned = std::array::from_fn(|i| me["owned"][i].as_bool().unwrap_or(false));
        let elapsed = snapshot["elapsed"].as_f64().unwrap_or(0.) as f32;
        let was = g.infected;
        let previous_phase = g.phase;
        g.set_network_state(
            elapsed,
            me["infected"].as_bool().unwrap_or(false),
            me["score"].as_u64().unwrap_or(0) as u32,
            me["kills"].as_u64().unwrap_or(0) as u32,
            ammo,
            owned,
        );
        g.phase = match snapshot["stage"].as_str().unwrap_or("") {
            "FreeForAll" => Phase::Famine,
            "RoundOver" => Phase::Over,
            "Wave" => Phase::Siege,
            "Warmup" => Phase::Warmup,
            _ => g.phase,
        };
        if g.phase != previous_phase {
            crate::maya::publish_stage(if g.phase == Phase::Famine {
                13
            } else if g.phase == Phase::Siege {
                10
            } else if g.phase == Phase::Over {
                12
            } else {
                9
            });
        }
        if g.infected && !was {
            g.scoped = false;
            g.notify("INFECTED | one bite | everyone sees you GREEN");
            crate::maya::publish_stage(11);
        }
        if let Some(p) = me["p"].as_array() {
            if p.len() == 3 {
                let server = Vec3::new(
                    p[0].as_f64().unwrap_or(0.) as f32,
                    p[1].as_f64().unwrap_or(0.) as f32,
                    p[2].as_f64().unwrap_or(0.) as f32,
                );
                if server.distance(g.position) > 0.25 {
                    g.position = server;
                }
            }
        }
        let v = world.resource::<Visuals>().clone();
        if let Ok(enemies) = serde_json::from_value::<Vec<EnemyState>>(snapshot["enemies"].clone())
        {
            let ids: Vec<u32> = enemies.iter().map(|e| e.id).collect();
            let mut i = 0;
            while i < g.enemies.len() {
                if !ids.contains(&g.enemies[i].state.id) {
                    let e = g.enemies.swap_remove(i);
                    world.entity_mut(e.entity).despawn();
                } else {
                    i += 1;
                }
            }
            for state in enemies {
                if let Some(e) = g.enemies.iter_mut().find(|e| e.state.id == state.id) {
                    e.state = state;
                } else {
                    let entity = cat(world, &v, Vec3::from_array(state.p), state.id);
                    g.enemies.push(Enemy { state, entity });
                }
            }
            for e in &g.enemies {
                if let Some(mut tr) = world.get_mut::<Transform>(e.entity) {
                    tr.translation = tr.translation.lerp(Vec3::from_array(e.state.p), 0.7);
                    tr.rotation = Quat::from_rotation_y(e.state.yaw);
                    let ooze = smooth((elapsed - e.state.born) / 1.6);
                    tr.scale = Vec3::new(1.3 - ooze * 0.3, 0.08 + ooze * 0.92, 1.3 - ooze * 0.3);
                }
            }
        }
        if let Ok(pickups) = serde_json::from_value::<Vec<PickupState>>(snapshot["pickups"].clone())
        {
            for p in pickups {
                if let Some(existing) = g.pickups.get_mut(p.id) {
                    existing.state = p;
                }
            }
        }
    });
}

fn build_viewmodels(world: &mut World, v: &Visuals, camera: Entity) -> Vec<(Weapon, Entity)> {
    let mut result = vec![];
    for weapon in [
        Weapon::Knife,
        Weapon::Pistol,
        Weapon::Sniper,
        Weapon::Flame,
        Weapon::Bazooka,
    ] {
        let root = world
            .spawn((
                Name::new(format!("{} first person model", weapon.name())),
                Transform::from_xyz(0.045, -0.047, -0.105),
                Visibility::Hidden,
            ))
            .id();
        world.entity_mut(camera).add_child(root);
        let skin = world
            .resource::<crate::player_model::PlayerModels>()
            .skin_material
            .clone();
        piece(
            world,
            root,
            &v.capsule,
            &skin,
            Vec3::new(0., -0.012, 0.025),
            Vec3::new(0.008, 0.016, 0.008),
        );
        if weapon == Weapon::Knife {
            piece(
                world,
                root,
                &v.cube,
                &v.dark,
                Vec3::ZERO,
                Vec3::new(0.009, 0.025, 0.009),
            );
            piece(
                world,
                root,
                &v.cube,
                &v.steel,
                Vec3::new(0., 0.026, 0.),
                Vec3::new(0.002, 0.043, 0.013),
            );
        } else {
            let long = if weapon == Weapon::Sniper {
                0.11
            } else {
                0.055
            };
            piece(
                world,
                root,
                &v.cube,
                &v.dark,
                Vec3::new(0., 0., -0.01),
                Vec3::new(0.021, 0.020, long),
            );
            piece(
                world,
                root,
                &v.cube,
                &v.steel,
                Vec3::new(0., 0.012, -long * 0.45),
                Vec3::new(0.014, 0.009, long * 0.75),
            );
            piece(
                world,
                root,
                &v.cube,
                &v.green,
                Vec3::new(0.011, 0., 0.),
                Vec3::new(0.001, 0.004, 0.023),
            );
            if weapon == Weapon::Sniper {
                piece(
                    world,
                    root,
                    &v.cube,
                    &v.steel,
                    Vec3::new(0., 0.023, -0.02),
                    Vec3::new(0.014, 0.014, 0.045),
                );
                piece(
                    world,
                    root,
                    &v.sphere,
                    &v.red,
                    Vec3::new(0., 0.023, -0.044),
                    Vec3::splat(0.005),
                );
            }
            if weapon == Weapon::Bazooka {
                piece(
                    world,
                    root,
                    &v.capsule,
                    &v.steel,
                    Vec3::new(0., 0.002, -0.025),
                    Vec3::new(0.026, 0.034, 0.026),
                );
            }
            if weapon == Weapon::Flame {
                piece(
                    world,
                    root,
                    &v.sphere,
                    &v.orange,
                    Vec3::new(0., 0.005, -0.043),
                    Vec3::splat(0.009),
                );
            }
        }
        result.push((weapon, root));
    }
    result
}
pub fn remote_shot(world: &mut World, a: Vec3, b: Vec3) {
    let visuals = world.resource::<Visuals>().clone();
    world.resource_scope(|world, mut g: Mut<Game>| {
        trail(world, &mut g, &visuals, a, b);
        audio(world, visuals.pew.clone());
    });
}

fn sync_local(world: &mut World, g: &mut Game, v: &Visuals) {
    let next = match g.feast.stage {
        Stage::Warmup => Phase::Warmup,
        Stage::Wave => Phase::Siege,
        Stage::FreeForAll => Phase::Famine,
        Stage::RoundOver => Phase::Over,
    };
    if next != g.phase {
        phase(world, g, next);
        audio(world, v.ding.clone());
    }
    g.elapsed = g.feast.elapsed;
    g.alert = g.feast.alert.clone();
    g.roster = g.feast.players.clone();
    g.online_count = g.roster.len();
    if let Some(p) = g.feast.player(1) {
        g.score = p.score;
        g.kills = p.kills;
        g.ammo = p.ammo;
        g.owned = p.owned;
        if g.demo {
            g.position = Vec3::from_array(p.p);
        }
    }
    let states = g.feast.enemies.clone();
    let ids: Vec<u32> = states.iter().map(|e| e.id).collect();
    let mut index = 0;
    while index < g.enemies.len() {
        if !ids.contains(&g.enemies[index].state.id) {
            let e = g.enemies.swap_remove(index);
            world.entity_mut(e.entity).despawn();
        } else {
            index += 1;
        }
    }
    for e in states {
        let state = EnemyState {
            id: e.id,
            p: e.p,
            yaw: e.yaw,
            hp: e.hp,
            born: e.born,
        };
        if let Some(old) = g.enemies.iter_mut().find(|old| old.state.id == state.id) {
            old.state = state;
        } else {
            let entity = cat(world, v, Vec3::from_array(state.p), state.id);
            g.enemies.push(Enemy { state, entity });
        }
    }
    for e in &g.enemies {
        if let Some(mut tr) = world.get_mut::<Transform>(e.entity) {
            tr.translation = Vec3::from_array(e.state.p);
            tr.rotation = Quat::from_rotation_y(e.state.yaw);
        }
    }
    for item in &g.feast.pickups {
        if let Some(p) = g.pickups.get_mut(item.id) {
            p.state.ready = item.ready;
        }
    }
    let shots = g.feast.shots.clone();
    for shot in shots {
        if shot.id > g.last_feast_shot {
            g.last_feast_shot = shot.id;
            if shot.owner != 1 || g.demo {
                trail(
                    world,
                    g,
                    v,
                    Vec3::from_array(shot.a),
                    Vec3::from_array(shot.b),
                );
                audio(world, v.pew.clone());
            }
        }
    }
}
fn update_players(world: &mut World, g: &mut Game, time: f32) {
    if g.network {
        return;
    }
    let models = world
        .resource::<crate::player_model::PlayerModels>()
        .clone();
    let spectator = g.demo || g.roster.first().is_some_and(|p| !p.alive);
    for player in &g.roster {
        let e = *g
            .actors
            .entry(player.id)
            .or_insert_with(|| models.spawn(world, Vec3::from_array(player.p), player.id));
        let p = Vec3::from_array(player.p);
        let mut moving = false;
        if let Some(mut tr) = world.get_mut::<Transform>(e) {
            moving = Vec2::new(tr.translation.x, tr.translation.z).distance(Vec2::new(p.x, p.z))
                > 0.0005;
            tr.translation = p + if player.alive {
                Vec3::Y * (time * 4. + player.id as f32).sin() * 0.001
            } else {
                Vec3::Y * 0.025
            };
            tr.rotation = Quat::from_rotation_y(player.yaw)
                * if player.alive {
                    Quat::IDENTITY
                } else {
                    Quat::from_rotation_z(1.57)
                };
        }
        world
            .entity_mut(e)
            .insert(if !player.consumed && (player.id != 1 || spectator) {
                Visibility::Visible
            } else {
                Visibility::Hidden
            });
        crate::player_model::animate(world, e, time, moving, player.alive);
    }
}

#[derive(Component)]
struct RosterHud;
#[derive(Component)]
struct HealthFill(u32);
#[derive(Component)]
struct HealthLabel(u32);
#[derive(Component)]
struct FoodAlert;
#[derive(Component)]
struct FoodAlertText;
fn build_survival_hud(commands: &mut Commands) {
    commands
        .spawn((
            RosterHud,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(22.),
                right: Val::Px(22.),
                top: Val::Px(18.),
                height: Val::Px(62.),
                column_gap: Val::Px(8.),
                ..default()
            },
            Visibility::Hidden,
        ))
        .with_children(|row| {
            for i in 0..5 {
                let c = feast::COLORS[i];
                row.spawn((
                    Node {
                        flex_grow: 1.,
                        flex_basis: Val::Px(0.),
                        flex_direction: FlexDirection::Column,
                        padding: UiRect::all(Val::Px(8.)),
                        row_gap: Val::Px(7.),
                        border_radius: BorderRadius::all(Val::Px(5.)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.025, 0.045, 0.05, 0.92)),
                ))
                .with_children(|card| {
                    card.spawn((
                        HealthLabel(i as u32 + 1),
                        Text::new(format!("{} 100 HP", feast::NAMES[i])),
                        TextFont {
                            font_size: FontSize::Px(12.),
                            ..default()
                        },
                        TextColor(Color::srgb(c[0], c[1], c[2])),
                    ));
                    card.spawn((
                        Node {
                            width: Val::Percent(100.),
                            height: Val::Px(9.),
                            ..default()
                        },
                        BackgroundColor(Color::srgb(0.13, 0.13, 0.14)),
                    ))
                    .with_children(|bar| {
                        bar.spawn((
                            HealthFill(i as u32 + 1),
                            Node {
                                width: Val::Percent(100.),
                                height: Val::Percent(100.),
                                ..default()
                            },
                            BackgroundColor(Color::srgb(c[0], c[1], c[2])),
                        ));
                    });
                });
            }
        });
    commands
        .spawn((
            FoodAlert,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(12.),
                width: Val::Percent(76.),
                top: Val::Px(132.),
                padding: UiRect::all(Val::Px(14.)),
                justify_content: JustifyContent::Center,
                border_radius: BorderRadius::all(Val::Px(6.)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.15, 0.065, 0.025, 0.94)),
            Visibility::Hidden,
        ))
        .with_children(|panel| {
            panel.spawn((
                FoodAlertText,
                Text::new(""),
                TextFont {
                    font_size: FontSize::Px(17.),
                    ..default()
                },
                TextColor(Color::srgb(1., 0.74, 0.32)),
            ));
        });
}
fn update_survival_hud(world: &mut World, g: &Game) {
    for mut vis in world
        .query_filtered::<&mut Visibility, With<RosterHud>>()
        .iter_mut(world)
    {
        *vis = if g.playing() {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
    for (id, mut node, mut color) in world
        .query::<(&HealthFill, &mut Node, &mut BackgroundColor)>()
        .iter_mut(world)
    {
        if let Some(p) = g.roster.iter().find(|p| p.id == id.0) {
            node.width = Val::Percent(p.hp.clamp(0., 100.));
            if p.hp < 25. {
                color.0 = Color::srgb(1., 0.15, 0.12);
            } else {
                let c = feast::COLORS[(id.0 as usize - 1) % 5];
                color.0 = Color::srgb(c[0], c[1], c[2]);
            }
        }
    }
    for (id, mut text) in world.query::<(&HealthLabel, &mut Text)>().iter_mut(world) {
        if let Some(p) = g.roster.iter().find(|p| p.id == id.0) {
            text.0 = if p.consumed {
                format!("{} EATEN", p.name)
            } else if !p.alive {
                format!("{} FOOD", p.name)
            } else {
                format!("{} {:03} HP", p.name, p.hp.ceil() as u32)
            };
        }
    }
    for mut vis in world
        .query_filtered::<&mut Visibility, With<FoodAlert>>()
        .iter_mut(world)
    {
        *vis = if matches!(g.phase, Phase::Famine | Phase::Over) {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
    for mut text in world
        .query_filtered::<&mut Text, With<FoodAlertText>>()
        .iter_mut(world)
    {
        text.0 = if g.phase == Phase::Famine {
            if g.demo && g.elapsed - g.feast.famine_at > 3. && g.elapsed - g.feast.famine_at < 7. {
                "FRIENDLY FIRE! FRANKIE SHOT MUSTARD!\nONLY FOOD LEFT: HOTDOGS | FREE FOR ALL\nHP IS DROPPING. EAT EACH OTHER TO SURVIVE.".into()
            } else {
                "ONLY FOOD LEFT: HOTDOGS\nFREE FOR ALL | FRIENDLY FIRE ENABLED\nHP IS DROPPING. F / KNIFE TO BITE. E TO EAT.".into()
            }
        } else {
            g.alert.clone()
        };
    }
}
fn build_ramps(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    mats: &mut Assets<StandardMaterial>,
) {
    let metal = mat(mats, Color::srgb(0.30, 0.39, 0.40), 0.6);
    let yellow = mat(mats, Color::srgb(0.98, 0.71, 0.12), 0.55);
    box_mesh(
        commands,
        meshes,
        metal.clone(),
        Vec3::new(0.51, 0.025, 0.45),
        Vec3::new(1.505, feast::DECK - 0.0125, 3.385),
    );
    for (start, end, width) in [
        (
            Vec3::new(0.55, FLOOR, 3.53),
            Vec3::new(1.25, feast::DECK, 3.53),
            0.16,
        ),
        (
            Vec3::new(1.65, FLOOR, 2.46),
            Vec3::new(1.65, feast::DECK, 3.16),
            0.20,
        ),
    ] {
        let delta = end - start;
        let length = delta.length();
        let root = commands
            .spawn((
                Name::new("Walkable ramp to turret deck"),
                Transform::from_translation((start + end) * 0.5 - Vec3::Y * 0.009)
                    .looking_to(delta, Vec3::Y),
            ))
            .id();
        let slab = commands
            .spawn((
                Mesh3d(meshes.add(Cuboid::new(width, 0.018, length))),
                MeshMaterial3d(metal.clone()),
                Transform::default(),
            ))
            .id();
        commands.entity(root).add_child(slab);
        for side in [-1., 1.] {
            let rail = commands
                .spawn((
                    Mesh3d(meshes.add(Cuboid::new(0.009, 0.018, length))),
                    MeshMaterial3d(yellow.clone()),
                    Transform::from_xyz(side * (width / 2. - 0.005), 0.015, 0.),
                ))
                .id();
            commands.entity(root).add_child(rail);
        }
        for i in 0..6 {
            let stripe = commands
                .spawn((
                    Mesh3d(meshes.add(Cuboid::new(width * 0.65, 0.002, 0.013))),
                    MeshMaterial3d(yellow.clone()),
                    Transform::from_xyz(0., 0.011, (i as f32 / 5. - 0.5) * length * 0.85),
                ))
                .id();
            commands.entity(root).add_child(stripe);
        }
    }
}
