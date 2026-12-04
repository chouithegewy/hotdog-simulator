// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 David Nunes-Childs
//! Kinematic hand contacts: capsule broad phase, swept contacts and two-bone arm projection.
use bevy::prelude::*;
use kitchen_sim::{Capsule, Contacts, sweep};
#[derive(Clone)]
struct Hand {
    upper: Entity,
    lower: Entity,
    wrist: Entity,
    middle: Entity,
    fingers: Vec<[Entity; 3]>,
}
#[derive(Resource, Default)]
pub struct HandContacts {
    hands: Vec<Hand>,
    contacts: Contacts,
    shapes: Vec<Capsule>,
    shape_hands: Vec<usize>,
    previous: Vec<Capsule>,
    pub maximum_penetration: f32,
    pub candidates: usize,
    pub solve_us: f64,
    reported: bool,
}
fn matrix(world: &World, e: Entity) -> Mat4 {
    let local = world
        .get::<Transform>(e)
        .map(|t| t.to_matrix())
        .unwrap_or(Mat4::IDENTITY);
    if let Some(parent) = world.get::<ChildOf>(e) {
        matrix(world, parent.parent()) * local
    } else {
        local
    }
}
fn at(world: &World, e: Entity) -> Vec3 {
    matrix(world, e).transform_point3(Vec3::ZERO)
}
fn rotation(world: &World, e: Entity) -> Quat {
    matrix(world, e).to_scale_rotation_translation().1
}
fn set_rotation(world: &mut World, e: Entity, q: Quat) {
    let parent = world
        .get::<ChildOf>(e)
        .map(|p| rotation(world, p.parent()))
        .unwrap_or(Quat::IDENTITY);
    if let Some(mut t) = world.get_mut::<Transform>(e) {
        t.rotation = (parent.inverse() * q).normalize();
    }
}
/// Keeps arm segment lengths, elbow pole and wrist orientation while moving the contact point.
fn arm(world: &mut World, h: &Hand, target: Vec3) {
    let a = at(world, h.upper);
    let elbow = at(world, h.lower);
    let wrist = at(world, h.wrist);
    let wrist_q = rotation(world, h.wrist);
    let l1 = a.distance(elbow);
    let l2 = elbow.distance(wrist);
    if l1 < 0.01 || l2 < 0.01 {
        return;
    }
    let delta = target - a;
    let distance = delta.length().clamp(0.01, l1 + l2 - 0.0001);
    let n = delta.normalize_or(Vec3::Y);
    let along = (l1 * l1 - l2 * l2 + distance * distance) / (2. * distance);
    let pole = (elbow - a) - n * (elbow - a).dot(n);
    let out = pole.normalize_or(Vec3::X);
    let next = a + n * along + out * (l1 * l1 - along * along).max(0.).sqrt();
    let upper_q = Quat::from_rotation_arc((elbow - a).normalize(), (next - a).normalize())
        * rotation(world, h.upper);
    set_rotation(world, h.upper, upper_q);
    let lower = at(world, h.lower);
    let old = at(world, h.wrist);
    let actual = a + n * distance;
    set_rotation(
        world,
        h.lower,
        Quat::from_rotation_arc((old - lower).normalize(), (actual - lower).normalize())
            * rotation(world, h.lower),
    );
    set_rotation(world, h.wrist, wrist_q);
}
fn collect(world: &World, state: &mut HandContacts) {
    state.shapes.clear();
    state.shape_hands.clear();
    for (i, h) in state.hands.iter().enumerate() {
        let wrist = at(world, h.wrist);
        let middle = at(world, h.middle);
        let direction = (middle - wrist).normalize_or(Vec3::X);
        let scale = if i < 2 { 1. } else { 1.08 };
        state.shapes.push(Capsule {
            a: wrist + direction * 0.020,
            b: middle - direction * 0.010,
            radius: 0.018 * scale,
            owner: (i / 2) as u32,
            layer: 1,
        });
        state.shape_hands.push(i);
        for chain in &h.fingers {
            let p = [
                at(world, chain[0]),
                at(world, chain[1]),
                at(world, chain[2]),
            ];
            for s in 0..3 {
                let a = p[s];
                let b = if s < 2 {
                    p[s + 1]
                } else {
                    p[2] + (p[2] - p[1]) * 0.65
                };
                state.shapes.push(Capsule {
                    a,
                    b,
                    radius: if s == 0 { 0.007 } else { 0.0055 } * scale,
                    owner: (i / 2) as u32,
                    layer: 1,
                });
                state.shape_hands.push(i);
            }
        }
    }
}
pub fn solve(world: &mut World) {
    if world
        .get_resource::<crate::arena::Game>()
        .is_some_and(|g| g.playing())
    {
        return;
    }
    world.resource_scope(|world, mut state: Mut<HandContacts>| {
        if state.hands.is_empty() {
            let names: std::collections::HashMap<String, Entity> = world
                .query::<(Entity, &Name)>()
                .iter(world)
                .map(|(e, n)| (n.to_string(), e))
                .collect();
            for role in 0..2 {
                for side in ["r", "l"] {
                    let title = if side == "r" { "Right" } else { "Left" };
                    let name = |maya: &str, male: &str| {
                        if role == 0 {
                            format!("{maya}_{side}")
                        } else {
                            format!("rig:{title}{male}")
                        }
                    };
                    let Some(&upper) = names.get(&name("upperarm", "Arm")) else {
                        return;
                    };
                    let Some(&lower) = names.get(&name("lowerarm", "ForeArm")) else {
                        return;
                    };
                    let Some(&wrist) = names.get(&name("hand", "Hand")) else {
                        return;
                    };
                    let finger = |digit: &str, segment: usize| {
                        if role == 0 {
                            format!("{}_{segment:02}_{side}", digit.to_lowercase())
                        } else {
                            format!("rig:{title}Hand{digit}{segment}")
                        }
                    };
                    let Some(&middle) = names.get(&finger("Middle", 1)) else {
                        return;
                    };
                    let fingers = ["Index", "Middle", "Ring", "Pinky", "Thumb"]
                        .iter()
                        .filter_map(|digit| {
                            Some([
                                *names.get(&finger(digit, 1))?,
                                *names.get(&finger(digit, 2))?,
                                *names.get(&finger(digit, 3))?,
                            ])
                        })
                        .collect();
                    state.hands.push(Hand {
                        upper,
                        lower,
                        wrist,
                        middle,
                        fingers,
                    });
                }
            }
            info!(
                "Hand collision ready: four palms, 60 finger capsules, sweep-and-prune broad phase"
            );
        }
        // The knife sequence uses the same arm solver and contact shapes.
        let time = world
            .get_resource::<crate::arena::Game>()
            .and_then(|g| g.cutscene_time());
        if let Some(t) = time {
            let target = if t < 2. {
                Vec3::new(0.52, 0.96, 3.04)
            } else if t < 4.5 {
                Vec3::new(0.52, 0.96, 3.04)
                    .lerp(Vec3::new(0.79, 1.09, 3.10), ((t - 2.) / 2.5).clamp(0., 1.))
            } else {
                Vec3::new(0.75 + ((t - 4.5) / 5.).clamp(0., 1.) * 0.18, 1.005, 3.14)
            };
            let h = state.hands[0].clone();
            let current = at(world, h.wrist);
            let blend = (t / 2.).clamp(0., 1.);
            arm(world, &h, current.lerp(target, blend));
        }
        #[cfg(not(target_arch = "wasm32"))]
        let started = std::time::Instant::now();
        collect(world, &mut state);
        // Continuous broad bounds are cheap at this population; current overlaps use SAP below.
        if state.previous.len() == state.shapes.len() {
            for i in 0..state.shapes.len() {
                for j in i + 1..state.shapes.len() {
                    if state.shapes[i].owner == state.shapes[j].owner {
                        continue;
                    }
                    let a = state.shapes[i];
                    let b = state.shapes[j];
                    if let Some(t) = sweep(a, state.previous[i], b, state.previous[j]) {
                        if t > 0.001 && t < 0.999 {
                            let hi = state.shape_hands[i];
                            let hj = state.shape_hands[j];
                            let h = state.hands[hi].clone();
                            let k = state.hands[hj].clone();
                            let da = (a.a - state.previous[i].a) * (1. - t) * 0.5;
                            let db = (b.a - state.previous[j].a) * (1. - t) * 0.5;
                            arm(world, &h, at(world, h.wrist) - da);
                            arm(world, &k, at(world, k.wrist) - db);
                        }
                    }
                }
            }
        }
        for _ in 0..8 {
            collect(world, &mut state);
            let state = &mut *state;
            state.contacts.detect(&state.shapes);
            if state.contacts.hits.is_empty() {
                break;
            }
            let mut correction = [Vec3::ZERO; 4];
            for hit in &state.contacts.hits {
                let a = state.shape_hands[hit.a];
                let b = state.shape_hands[hit.b];
                let shift = hit.normal * (hit.depth + 0.0003) * 0.52;
                if shift.length_squared() > correction[a].length_squared() {
                    correction[a] = shift;
                }
                if shift.length_squared() > correction[b].length_squared() {
                    correction[b] = -shift;
                }
            }
            for (i, shift) in correction.into_iter().enumerate() {
                if shift.length_squared() > 1e-10 {
                    let h = &state.hands[i];
                    arm(world, h, at(world, h.wrist) + shift.clamp_length_max(0.025));
                }
            }
        }
        collect(world, &mut state);
        let state = &mut *state;
        state.contacts.detect(&state.shapes);
        state.maximum_penetration = state
            .contacts
            .hits
            .iter()
            .map(|c| c.depth)
            .fold(0., f32::max);
        state.candidates = state.contacts.candidates;
        state.previous.clone_from(&state.shapes);
        #[cfg(not(target_arch = "wasm32"))]
        {
            state.solve_us = started.elapsed().as_secs_f64() * 1e6;
        }
        if !state.reported
            && world
                .get_resource::<crate::maya::BreakfastShift>()
                .is_some_and(|s| s.phase_name() == "Waiting")
        {
            state.reported = true;
            info!(
                "Hand contacts: residual {:.3} mm, {} candidates, {:.1} µs",
                state.maximum_penetration * 1000.,
                state.candidates,
                state.solve_us
            );
        }
    });
}
