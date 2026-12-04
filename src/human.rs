// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 David Nunes-Childs
use bevy::{
    camera::visibility::NoFrustumCulling,
    light::NotShadowCaster,
    mesh::morph::MorphWeights,
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
    world_serialization::WorldInstanceReady,
};

include!("face_calibration.rs");

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub struct FaceTone {
    #[uniform(100)]
    correction: Vec4,
    #[uniform(100)]
    parameters: Vec4,
    #[texture(101)]
    #[sampler(102)]
    portrait: Handle<Image>,
}

impl MaterialExtension for FaceTone {
    fn fragment_shader() -> ShaderRef {
        "shaders/face_skin.wgsl".into()
    }
}

pub type FaceMaterial = ExtendedMaterial<StandardMaterial, FaceTone>;

#[derive(Component)]
pub(super) struct NeedsFaceTone {
    lip_patch: bool,
}

pub fn finish_face_material(
    mut commands: Commands,
    bases: Res<Assets<StandardMaterial>>,
    mut materials: ResMut<Assets<FaceMaterial>>,
    server: Res<AssetServer>,
    faces: Query<(Entity, &MeshMaterial3d<StandardMaterial>, &NeedsFaceTone)>,
) {
    for (entity, original, kind) in &faces {
        let Some(base) = bases.get(&original.0) else {
            continue;
        };
        let mut base = base.clone();
        base.emissive = LinearRgba::BLACK;
        base.emissive_texture = None;
        base.alpha_mode = if kind.lip_patch {
            AlphaMode::Blend
        } else {
            AlphaMode::Opaque
        };
        base.perceptual_roughness = 0.55;
        let material = materials.add(ExtendedMaterial {
            base,
            extension: FaceTone {
                correction: Vec4::from_array(FACE_CORRECTION),
                parameters: Vec4::new(0.65, if kind.lip_patch { 1.0 } else { 0.0 }, 0.0, 0.0),
                portrait: server.load("reconstructed/face.png"),
            },
        });
        commands
            .entity(entity)
            .remove::<(MeshMaterial3d<StandardMaterial>, NeedsFaceTone)>()
            .insert(MeshMaterial3d(material));
        if kind.lip_patch {
            commands.entity(entity).insert(NotShadowCaster);
        }
        info!("Face skin material ready: fitted border and calibrated albedo");
    }
}

#[derive(Component)]
pub struct Human;

#[derive(Component)]
pub struct BakedPortrait;

#[derive(Component)]
pub(super) struct PoseBone {
    rest: Quat,
    kind: Joint,
}

#[derive(Clone, Copy)]
enum Joint {
    Spine(f32),
    Head,
    UpperArm(f32),
    Forearm(f32),
    Wrist(f32),
    Finger(f32, f32),
}

#[derive(Component)]
pub(super) struct Jaw;

pub fn spawn(commands: &mut Commands, server: &AssetServer) {
    spawn_at(
        commands,
        server,
        Transform::from_xyz(2.2, 0.02, -4.4).with_scale(Vec3::splat(3.3)),
    );
}

pub fn spawn_at(commands: &mut Commands, server: &AssetServer, transform: Transform) {
    commands
        .spawn((
            Human,
            Name::new("Kitchen host"),
            WorldAssetRoot(
                server.load(GltfAssetLabel::Scene(0).from_asset("giant_expressive.glb")),
            ),
            transform,
        ))
        .observe(prepare);
}

pub(crate) fn prepare(
    ready: On<WorldInstanceReady>,
    mut commands: Commands,
    humans: Query<Has<BakedPortrait>, With<Human>>,
    children: Query<&Children>,
    nodes: Query<(&Name, &Transform)>,
    morphs: Query<(), With<MorphWeights>>,
    meshes: Query<(), With<Mesh3d>>,
) {
    let Ok(baked_portrait) = humans.get(ready.entity) else {
        return;
    };
    let mut joint_count = 0;
    let mut jaw_count = 0;
    for entity in children.iter_descendants(ready.entity) {
        if meshes.get(entity).is_ok() {
            // The arms and lower jaw move outside their original bind-pose bounds.
            commands.entity(entity).insert(NoFrustumCulling);
        }
        if morphs.get(entity).is_ok() {
            commands.entity(entity).insert(Jaw);
            jaw_count += 1;
        }
        let Ok((name, transform)) = nodes.get(entity) else {
            continue;
        };
        let name = name.as_str();
        if !baked_portrait && (name == "VideoFace" || name == "renderpeople_nathan_Surface") {
            for primitive in children.iter_descendants(entity) {
                if meshes.get(primitive).is_ok() {
                    commands.entity(primitive).insert(NeedsFaceTone {
                        lip_patch: name == "VideoFace",
                    });
                }
            }
        }
        let side = if name.contains("Left") { -1.0 } else { 1.0 };
        let kind = match name {
            "rig:Spine" => Some(Joint::Spine(0.50)),
            "rig:Spine1" => Some(Joint::Spine(0.30)),
            "rig:Spine2" => Some(Joint::Spine(0.20)),
            "rig:Head" => Some(Joint::Head),
            "rig:LeftArm" | "rig:RightArm" => Some(Joint::UpperArm(side)),
            "rig:LeftForeArm" | "rig:RightForeArm" => Some(Joint::Forearm(side)),
            "rig:LeftHand" | "rig:RightHand" => Some(Joint::Wrist(side)),
            _ if name.contains("Hand") && !name.contains("Twist") => {
                let amount = if name.ends_with('2') { 0.37 } else { 0.23 };
                Some(Joint::Finger(side, amount))
            }
            _ => None,
        };
        if let Some(kind) = kind {
            commands.entity(entity).insert(PoseBone {
                rest: transform.rotation,
                kind,
            });
            joint_count += 1;
        }
    }
    info!("Counter host ready: {joint_count} animated joints, {jaw_count} jaw blend shapes");
}

pub fn animate(
    time: Res<Time>,
    game: Option<Res<crate::arena::Game>>,
    mut bones: Query<(&PoseBone, &mut Transform)>,
    mut jaws: Query<&mut MorphWeights, With<Jaw>>,
    mut opening: Local<f32>,
) {
    if game.is_some_and(|g| g.playing()) {
        return;
    }
    let t = time.elapsed_secs();
    // A slow weight shift drives the torso, then shoulder, elbow and wrist.
    // The forearms retain at least 49 degrees of flexion throughout the cycle.
    let gesture = (t * 0.75).sin() * 0.5 + 0.5;
    for (bone, mut transform) in &mut bones {
        let movement = match bone.kind {
            Joint::Spine(weight) => Quat::from_euler(
                EulerRot::XYZ,
                (0.28 + 0.13 * gesture + (t * 1.7).sin() * 0.012) * weight,
                (t * 0.43).sin() * 0.06 * weight,
                0.0,
            ),
            Joint::Head => Quat::from_euler(
                EulerRot::XYZ,
                0.08 + (t * 0.82).sin() * 0.035,
                (t * 0.51).sin() * 0.09,
                (t * 0.37).sin() * 0.018,
            ),
            Joint::UpperArm(side) => {
                Quat::from_rotation_z(side * (1.22 - 0.10 * gesture))
                    * Quat::from_rotation_y(side * 0.08)
            }
            Joint::Forearm(side) => Quat::from_rotation_y(side * (0.86 + 0.65 * gesture)),
            Joint::Wrist(side) => Quat::from_euler(
                EulerRot::XYZ,
                side * 0.07,
                side * (t * 0.75 + 0.4).sin() * 0.08,
                side * 0.10,
            ),
            Joint::Finger(side, curl) => Quat::from_rotation_z(side * (curl + gesture * 0.13)),
        };
        transform.rotation = bone.rest * movement;
    }
    // Short phrases separated by pauses; this is idle expression, not audio lip sync.
    let phrase = t % 8.0;
    let envelope = if phrase < 5.3 {
        (phrase * 2.0).min(1.0) * ((5.3 - phrase) * 2.0).min(1.0)
    } else {
        0.0
    };
    let target = (t * 7.3).sin().max(0.0).powf(0.8) * envelope * (0.55 + (t * 2.2).sin() * 0.15);
    *opening += (target - *opening) * (1.0 - (-time.delta_secs() * 18.0).exp());
    for mut weights in &mut jaws {
        if let Some(weight) = weights.weights_mut().first_mut() {
            *weight = *opening;
        }
    }
}
