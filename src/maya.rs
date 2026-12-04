// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 David Nunes-Childs
//! Maya's breakfast shift: a small, player-triggered scene with a real handoff.
use bevy::{
    camera::visibility::NoFrustumCulling, prelude::*, world_serialization::WorldInstanceReady,
};

use crate::{box_mesh, fridge::FridgeScene, human, mat};

mod motion {
    include!("maya_motion.rs");
}
#[derive(Component)]
pub(crate) struct HotdogCamera;

#[derive(Component)]
pub(crate) enum Part {
    Package,
}

#[derive(Component)]
struct MayaModel {
    graph: Handle<AnimationGraph>,
    index: AnimationNodeIndex,
}

#[derive(Component)]
pub(crate) struct ModelReady;

#[derive(Component)]
pub(crate) struct MayaPlayer(AnimationNodeIndex);

fn prepare_model(
    ready: On<WorldInstanceReady>,
    mut commands: Commands,
    models: Query<&MayaModel>,
    children: Query<&Children>,
    meshes: Query<(), With<Mesh3d>>,
    mut players: Query<&mut AnimationPlayer>,
) {
    let Ok(model) = models.get(ready.entity) else {
        return;
    };
    let mut found_player = false;
    for entity in children.iter_descendants(ready.entity) {
        if meshes.contains(entity) {
            commands.entity(entity).insert(NoFrustumCulling);
        }
        if let Ok(mut player) = players.get_mut(entity) {
            player.play(model.index).pause();
            commands.entity(entity).insert((
                AnimationGraphHandle(model.graph.clone()),
                MayaPlayer(model.index),
            ));
            found_player = true;
        }
    }
    if found_player {
        commands.entity(ready.entity).insert(ModelReady);
        info!(
            "Maya HD model ready: scanned character, 4K PBR maps, skinned apron, baked tray animation"
        );
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stage {
    Opening,
    Greeting,
    Waiting,
    Reaching,
    Carrying,
    SettingDown,
    Complete,
}

impl Stage {
    fn id(self) -> u32 {
        match self {
            Self::Opening => 0,
            Self::Greeting => 6,
            Self::Waiting => 1,
            Self::Reaching => 2,
            Self::Carrying => 3,
            Self::SettingDown => 4,
            Self::Complete => 5,
        }
    }
}

#[derive(Resource)]
pub(crate) struct BreakfastShift {
    stage: Stage,
    entered: f64,
    now: f32,
    door_time: f32,
}

impl BreakfastShift {
    pub(crate) fn finished(&self) -> bool {
        self.stage == Stage::Complete
    }
    pub(crate) fn phase_name(&self) -> &'static str {
        match self.stage {
            Stage::Opening => "Opening",
            Stage::Greeting => "Greeting",
            Stage::Waiting => "Waiting",
            Stage::Reaching => "Reaching",
            Stage::Carrying => "Carrying",
            Stage::SettingDown => "SettingDown",
            Stage::Complete => "Complete",
        }
    }
    fn set_stage(&mut self, stage: Stage, now: f64) {
        self.stage = stage;
        self.entered = now;
        self.now = 0.0;
        publish_stage(stage.id());
        info!("Maya breakfast shift: {stage:?}");
    }

    fn clip_time(&self) -> f32 {
        match self.stage {
            Stage::Opening => self.door_time.clamp(0.0, motion::GREETING_START),
            Stage::Greeting => motion::GREETING_START + self.now.min(motion::GREETING_DURATION),
            Stage::Waiting => motion::IDLE_START + self.now % motion::IDLE_DURATION,
            Stage::Reaching => motion::REACH_START + self.now.min(motion::REACH_DURATION),
            Stage::Carrying => motion::CARRY_START + self.now.min(motion::CARRY_DURATION),
            Stage::SettingDown => motion::SET_START + self.now.min(motion::SET_DURATION),
            Stage::Complete => motion::COMPLETE_START + self.now % motion::IDLE_DURATION,
        }
    }
    fn pose(&self) -> [f32; 8] {
        sample(motion::POSES, self.clip_time())
    }
}
fn sample<const N: usize>(table: &[[f32; N]], time: f32) -> [f32; N] {
    let index = (time * motion::FPS).clamp(0.0, (table.len() - 1) as f32);
    let a = index.floor() as usize;
    let b = (a + 1).min(table.len() - 1);
    let t = index - a as f32;
    std::array::from_fn(|i| table[a][i] + (table[b][i] - table[a][i]) * t)
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(inline_js = "
export function publish_stage(stage) {
  window.dispatchEvent(new CustomEvent('hotdog:stage', { detail: stage }));
}
export function take_action() {
  const action = window.hotdogAction || 0;
  window.hotdogAction = 0;
  return action;
}
")]
extern "C" {
    pub(crate) fn publish_stage(stage: u32);
    fn take_action() -> u32;
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn publish_stage(_: u32) {}
#[cfg(not(target_arch = "wasm32"))]
fn take_action() -> u32 {
    0
}

struct Shapes {
    sphere: Handle<Mesh>,
}

#[derive(Component)]
pub(crate) struct TaskLamp(f32);

impl Shapes {
    fn add(
        &self,
        commands: &mut Commands,
        parent: Entity,
        mesh: &Handle<Mesh>,
        material: &Handle<StandardMaterial>,
        at: Vec3,
        scale: Vec3,
    ) -> Entity {
        let entity = commands
            .spawn((
                Mesh3d(mesh.clone()),
                MeshMaterial3d(material.clone()),
                Transform::from_translation(at).with_scale(scale),
            ))
            .id();
        commands.entity(parent).add_child(entity);
        entity
    }

    fn oval(
        &self,
        commands: &mut Commands,
        parent: Entity,
        material: &Handle<StandardMaterial>,
        at: Vec3,
        scale: Vec3,
    ) -> Entity {
        self.add(commands, parent, &self.sphere, material, at, scale)
    }
}

pub(crate) fn build(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    server: &AssetServer,
    graphs: &mut Assets<AnimationGraph>,
) {
    let shapes = Shapes {
        sphere: meshes.add(Sphere::new(1.0).mesh().uv(24, 16)),
    };
    let white = mat(materials, Color::srgb(0.93, 0.91, 0.82), 0.48);
    let (graph, index) =
        AnimationGraph::from_clip(server.load(GltfAssetLabel::Animation(0).from_asset("maya.glb")));
    commands
        .spawn((
            Name::new("Maya — detailed breakfast chef"),
            human::Human,
            human::BakedPortrait,
            MayaModel {
                graph: graphs.add(graph),
                index,
            },
            WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset("maya.glb"))),
            Transform::default(),
            Visibility::default(),
        ))
        .observe(prepare_model)
        .observe(human::prepare);

    // The cutting board rests on the existing back counter, not in the aisle.
    let wood = mat(materials, Color::srgb(0.34, 0.19, 0.095), 0.85);
    box_mesh(
        commands,
        meshes,
        wood,
        Vec3::new(0.49, 0.027, 0.37),
        Vec3::new(0.85, 0.916, 3.25),
    );
    let plate = commands
        .spawn((
            Transform::from_xyz(1.17, 0.9115, 3.25),
            Visibility::default(),
        ))
        .id();
    shapes.oval(
        commands,
        plate,
        &white,
        Vec3::ZERO,
        Vec3::new(0.115, 0.009, 0.14),
    );
    let bread = mat(materials, Color::srgb(0.78, 0.47, 0.17), 0.85);
    for x in [-0.024, 0.024] {
        shapes.oval(
            commands,
            plate,
            &bread,
            Vec3::new(x, 0.023, 0.0),
            Vec3::new(0.023, 0.024, 0.09),
        );
    }
    // A soft task light makes her face readable from inside the refrigerator.
    commands.spawn((
        TaskLamp(100.0),
        PointLight {
            intensity: 0.0,
            range: 4.0,
            radius: 0.15,
            color: Color::srgb(1.0, 0.85, 0.69),
            ..default()
        },
        Transform::from_xyz(0.3, 1.9, 0.22),
    ));
    commands.spawn((
        TaskLamp(170.0),
        PointLight {
            intensity: 0.0,
            range: 3.0,
            radius: 0.15,
            color: Color::srgb(1.0, 0.85, 0.69),
            ..default()
        },
        Transform::from_xyz(0.7, 2.0, 3.35),
    ));
    commands.insert_resource(BreakfastShift {
        stage: Stage::Opening,
        entered: 0.0,
        now: 0.0,
        door_time: 0.0,
    });
    publish_stage(Stage::Opening.id());
}

pub(crate) fn advance(
    time: Res<Time<Real>>,
    keys: Res<ButtonInput<KeyCode>>,
    game: Option<Res<crate::arena::Game>>,
    scene: Option<ResMut<FridgeScene>>,
    shift: Option<ResMut<BreakfastShift>>,
) {
    if game.is_some_and(|g| g.active()) {
        return;
    }
    let (Some(mut scene), Some(mut shift)) = (scene, shift) else {
        return;
    };
    let now = time.elapsed_secs_f64();
    let Some(door_time) = scene.elapsed(now) else {
        return;
    };
    shift.door_time = door_time;
    shift.now = (now - shift.entered) as f32;
    let action = take_action();
    if keys.just_pressed(KeyCode::KeyR) || action == 2 {
        scene.restart(now);
        shift.door_time = 0.0;
        shift.set_stage(Stage::Opening, now);
        return;
    }
    let next = match shift.stage {
        Stage::Opening if door_time >= motion::GREETING_START => Some(Stage::Greeting),
        Stage::Greeting if shift.now >= motion::GREETING_DURATION => Some(Stage::Waiting),
        Stage::Waiting if keys.just_pressed(KeyCode::Space) || action == 1 => Some(Stage::Reaching),
        Stage::Reaching if shift.now >= motion::REACH_DURATION => Some(Stage::Carrying),
        Stage::Carrying if shift.now >= motion::CARRY_DURATION => Some(Stage::SettingDown),
        Stage::SettingDown if shift.now >= motion::SET_DURATION => Some(Stage::Complete),
        _ => None,
    };
    if let Some(next) = next {
        shift.set_stage(next, now);
    }
}

pub(crate) fn animate(
    shift: Option<Res<BreakfastShift>>,
    game: Option<Res<crate::arena::Game>>,
    mut parts: Query<(&Part, &mut Transform)>,
    mut lamps: Query<(&TaskLamp, &mut PointLight)>,
    mut players: Query<(&MayaPlayer, &mut AnimationPlayer)>,
) {
    if game.as_ref().is_some_and(|g| g.playing()) {
        for (lamp, mut light) in &mut lamps {
            light.intensity = lamp.0;
        }
        for (_, mut player) in &mut players {
            player.stop_all();
        }
        return;
    }
    let Some(shift) = shift else {
        return;
    };
    for (lamp, mut light) in &mut lamps {
        light.intensity = lamp.0 * smooth((shift.door_time - 2.05) / 0.18);
    }
    let clip_time = game
        .and_then(|g| g.cutscene_time())
        .map(|t| motion::KNIFE_START + t)
        .unwrap_or_else(|| shift.clip_time());
    for (animation, mut player) in &mut players {
        player.play(animation.0).seek_to(clip_time).pause();
    }
    for (part, mut transform) in &mut parts {
        let _ = part;
        let pose = shift.pose();
        transform.translation = Vec3::new(pose[0], pose[1], pose[2]);
        transform.rotation = Quat::from_rotation_y(pose[7]);
    }
}

pub(crate) fn animate_camera(
    shift: Option<Res<BreakfastShift>>,
    game: Option<Res<crate::arena::Game>>,
    mut cameras: Query<(&mut Transform, &mut Projection), With<HotdogCamera>>,
) {
    if game.is_some_and(|g| g.active()) {
        return;
    }
    let Some(shift) = shift else {
        return;
    };
    let p = sample(motion::CAMERAS, shift.clip_time());
    for (mut transform, mut projection) in &mut cameras {
        *transform =
            Transform::from_xyz(p[0], p[1], p[2]).looking_at(Vec3::new(p[3], p[4], p[5]), Vec3::Y);
        if let Projection::Perspective(ref mut lens) = *projection {
            lens.fov = p[6].to_radians();
        }
    }
}
