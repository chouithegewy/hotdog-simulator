// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 David Nunes-Childs
//! A hotdog built of blocks, for the Blocks graphics level (`quality::Detail::blocks`): the same parts in the same
//! places as the round one (the sausage, a half bun each side, the mustard down the front, the eyes, the limbs, the
//! ring, the face), each a box or a few, with flat sides. A whole hotdog is a few hundred triangles where the lean set
//! is thousands. The meshes stand in for the round ones in place (`PlayerModels::refine`), so everything hung on a
//! hotdog (its rig, its weapons, Kung Fu's hands and feet, the nod that bends it) works as it did.
use super::{Bodies, BROW, CHEEK, EYE, GAPE, MOUTH};
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

/// One box: its corners, its colour (the mesh's, which the material's multiplies), and how many layers it is cut into
/// up its height. The nod bends a mesh at its vertices (bend.rs): a tall box of one layer would not bend at all.
#[derive(Clone, Copy)]
pub(super) struct Block {
    min: Vec3,
    max: Vec3,
    tint: [f32; 4],
    layers: u32,
}

const PLAIN: [f32; 4] = [1.; 4];

fn block(min: [f32; 3], max: [f32; 3]) -> Block {
    Block { min: min.into(), max: max.into(), tint: PLAIN, layers: 1 }
}

impl Block {
    fn tint(self, tint: [f32; 4]) -> Self {
        Block { tint, ..self }
    }
    fn layers(self, layers: u32) -> Self {
        Block { layers, ..self }
    }
}

/// How much of a texture a metre of a block's side takes: a hotdog's sides show about one tile of it.
const TILE: f32 = 8.;

/// The mesh of some boxes: every side its own four corners, with its own flat normal.
pub(super) fn build(blocks: &[Block]) -> Mesh {
    let (mut positions, mut normals, mut uvs, mut colors, mut indices) = (vec![], vec![], vec![], vec![], vec![]);
    let mut side = |corners: [Vec3; 4], normal: Vec3, tint: [f32; 4]| {
        let first = positions.len() as u32;
        let (across, up) = ((corners[1] - corners[0]).length() * TILE, (corners[3] - corners[0]).length() * TILE);
        for (corner, uv) in corners.into_iter().zip([[0., up], [across, up], [across, 0.], [0., 0.]]) {
            positions.push(corner.to_array());
            normals.push(normal.to_array());
            uvs.push(uv);
            // (Nothing lights a block hotdog, `quality::Detail::flat`: each side has its shade in its colour.)
            let shade = crate::bake::shade_of(normal);
            colors.push([tint[0] * shade, tint[1] * shade, tint[2] * shade, tint[3]]);
        }
        indices.extend([first, first + 1, first + 2, first, first + 2, first + 3]);
    };
    for b in blocks {
        let (x0, z0, x1, z1) = (b.min.x, b.min.z, b.max.x, b.max.z);
        let layers = b.layers.max(1);
        let at = |i: u32| b.min.y + (b.max.y - b.min.y) * i as f32 / layers as f32;
        for i in 0..layers {
            let (y0, y1) = (at(i), at(i + 1));
            let v = Vec3::new;
            side([v(x1, y0, z1), v(x1, y0, z0), v(x1, y1, z0), v(x1, y1, z1)], Vec3::X, b.tint);
            side([v(x0, y0, z0), v(x0, y0, z1), v(x0, y1, z1), v(x0, y1, z0)], Vec3::NEG_X, b.tint);
            side([v(x0, y0, z1), v(x1, y0, z1), v(x1, y1, z1), v(x0, y1, z1)], Vec3::Z, b.tint);
            side([v(x1, y0, z0), v(x0, y0, z0), v(x0, y1, z0), v(x1, y1, z0)], Vec3::NEG_Z, b.tint);
        }
        let (y0, y1) = (b.min.y, b.max.y);
        let v = Vec3::new;
        side([v(x0, y1, z0), v(x0, y1, z1), v(x1, y1, z1), v(x1, y1, z0)], Vec3::Y, b.tint);
        side([v(x0, y0, z0), v(x1, y0, z0), v(x1, y0, z1), v(x0, y0, z1)], Vec3::NEG_Y, b.tint);
    }
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_indices(Indices::U32(indices));
    // (The food's materials have normal maps: they want tangents, as the round meshes have.)
    mesh.generate_tangents().expect("a block's sides have corners and UVs");
    mesh
}

/// Half the side of the sausage, a square post; the round one is 23 mm in radius.
pub(super) const SAUSAGE: f32 = 0.022;
/// The front of the face, and how proud of it the face's lines stand.
const FACE: f32 = -SAUSAGE;
const PROUD: f32 = 0.0012;

/// A patch on the face: from `x0` to `x1` across and `y0` to `y1` up, `proud` of the sausage's front.
fn patch(x0: f32, x1: f32, y0: f32, y1: f32, proud: f32) -> Block {
    block([x0.min(x1), y0, FACE - proud], [x0.max(x1), y1, FACE + 0.0005])
}

/// The block set (see the module's documentation), each mesh where its round one is.
pub(super) fn bodies() -> Bodies {
    // The sausage: a square post with toasted ends, in layers so that it nods.
    let toast = [0.88, 0.84, 0.82, 1.];
    let skin = build(&[
        block([-SAUSAGE, 0.023, -SAUSAGE], [SAUSAGE, 0.039, SAUSAGE]).tint(toast),
        block([-SAUSAGE, 0.039, -SAUSAGE], [SAUSAGE, 0.162, SAUSAGE]).layers(5),
        block([-SAUSAGE, 0.162, -SAUSAGE], [SAUSAGE, 0.178, SAUSAGE]).tint(toast),
    ]);
    // A half bun: a slab against the sausage's side (it is hung 23 mm to either side of the middle), a little to the
    // back as the round one is.
    let bun = build(&[block([-0.015, 0.031, -0.012], [0.015, 0.163, 0.036]).layers(4)]);
    // The mustard: a zigzag of eight squares down the front, under the chin.
    let mustard = build(
        &(0..8)
            .map(|i| {
                let (x, y) = (if i % 2 == 0 { -0.006 } else { 0.006 }, 0.047 + 0.0095 * i as f32);
                block([x - 0.006, y, FACE - 0.004], [x + 0.006, y + 0.0095, FACE + 0.0005])
            })
            .collect::<Vec<_>>(),
    );
    // An eye's white, its pupil and its glint are one mesh, scaled (a ball of radius 1 when round): a cube.
    let eye = build(&[block([-1.; 3], [1.; 3])]);
    // A limb's bone: 8 mm thick and 18 long about its middle, as the capsule is.
    let limb = build(&[block([-0.004, -0.009, -0.004], [0.004, 0.009, 0.004])]);
    // The ring round the waist: a belt of four planks round the sausage and both buns. (It is drawn 1.6 times as wide
    // and half as high as it is made, as the round one is.)
    let (x, z0, z1, wall, y) = (0.0258, -0.029, 0.039, 0.002, 0.007);
    let badge = build(&[
        block([-x - wall, -y, z0 - wall], [x + wall, y, z0]),
        block([-x - wall, -y, z1], [x + wall, y, z1 + wall]),
        block([-x - wall, -y, z0], [-x, y, z1]),
        block([x, -y, z0], [x + wall, y, z1]),
    ]);
    // The smile: a bar, with a square turned up at each end.
    let smile = build(&[
        patch(-0.0075, 0.0075, MOUTH - 0.001, MOUTH + 0.001, PROUD),
        patch(-0.0100, -0.0075, MOUTH + 0.001, MOUTH + 0.003, PROUD),
        patch(0.0075, 0.0100, MOUTH + 0.001, MOUTH + 0.003, PROUD),
    ]);
    // The inside of the mouth, made about the smile's middle and opened downwards (`speak` stretches it): dark, with
    // the tongue a pink square at the bottom. Its colours are the mesh's (linear).
    let gape = build(&[
        patch(-0.006, 0.006, -GAPE.0, 0.0006, PROUD * 0.5).tint([0.032, 0.004, 0.003, 1.]),
        patch(-0.003, 0.003, -GAPE.0, -GAPE.0 * 0.55, PROUD * 0.75).tint([0.78, 0.16, 0.19, 1.]),
    ]);
    let brows = [-1., 1.].map(|side: f32| build(&[patch(side * EYE.0 - 0.005, side * EYE.0 + 0.005, BROW.0 - 0.001, BROW.0 + 0.001, PROUD)]));
    let cheeks = [-1., 1.].map(|side: f32| build(&[patch(side * CHEEK.0 - 0.0035, side * CHEEK.0 + 0.0035, CHEEK.1 - 0.0025, CHEEK.1 + 0.0025, PROUD * 0.5)]));
    Bodies { skin, bun, mustard, eye, limb, badge, smile, gape, brows, cheeks }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::VertexAttributeValues;

    fn triangles(mesh: &Mesh) -> usize {
        mesh.indices().map_or(0, |i| i.len() / 3)
    }
    fn positions(mesh: &Mesh) -> Vec<Vec3> {
        match mesh.attribute(Mesh::ATTRIBUTE_POSITION) {
            Some(VertexAttributeValues::Float32x3(p)) => p.iter().map(|p| Vec3::from_array(*p)).collect(),
            _ => vec![],
        }
    }
    fn normals(mesh: &Mesh) -> Vec<Vec3> {
        match mesh.attribute(Mesh::ATTRIBUTE_NORMAL) {
            Some(VertexAttributeValues::Float32x3(n)) => n.iter().map(|n| Vec3::from_array(*n)).collect(),
            _ => vec![],
        }
    }
    fn all(bodies: &Bodies) -> Vec<&Mesh> {
        let mut out = vec![&bodies.skin, &bodies.bun, &bodies.mustard, &bodies.eye, &bodies.limb, &bodies.badge, &bodies.smile, &bodies.gape];
        out.extend(bodies.brows.iter().chain(bodies.cheeks.iter()));
        out
    }
    /// The triangles of one hotdog as it is spawned: two buns, six eye parts, eight bones.
    fn hotdog(bodies: &Bodies) -> usize {
        triangles(&bodies.skin)
            + 2 * triangles(&bodies.bun)
            + triangles(&bodies.mustard)
            + 6 * triangles(&bodies.eye)
            + 8 * triangles(&bodies.limb)
            + triangles(&bodies.badge)
            + triangles(&bodies.smile)
            + triangles(&bodies.gape)
            + bodies.brows.iter().chain(bodies.cheeks.iter()).map(triangles).sum::<usize>()
    }

    #[test]
    fn a_box_has_six_flat_sides_that_face_outwards() {
        let mesh = build(&[block([-1., -2., -3.], [1., 2., 3.])]);
        assert_eq!(triangles(&mesh), 12);
        let (p, n) = (positions(&mesh), normals(&mesh));
        let indices: Vec<usize> = mesh.indices().unwrap().iter().collect();
        for t in indices.chunks(3) {
            let faces = (p[t[1]] - p[t[0]]).cross(p[t[2]] - p[t[0]]).normalize();
            assert!(faces.dot(n[t[0]]) > 0.99, "wound to face along its normal: {faces} {}", n[t[0]]);
            let middle = (p[t[0]] + p[t[1]] + p[t[2]]) / 3.;
            assert!(middle.dot(n[t[0]]) > 0., "and outwards");
        }
        assert!(mesh.attribute(Mesh::ATTRIBUTE_TANGENT).is_some() && mesh.attribute(Mesh::ATTRIBUTE_COLOR).is_some() && mesh.attribute(Mesh::ATTRIBUTE_UV_0).is_some());
    }

    #[test]
    fn layers_cut_a_box_up_its_height_so_that_it_can_bend() {
        let mesh = build(&[block([0.; 3], [1., 4., 1.]).layers(4)]);
        assert_eq!(triangles(&mesh), (4 * 4 + 2) * 2);
        let mut heights: Vec<i32> = positions(&mesh).iter().map(|p| p.y.round() as i32).collect();
        heights.sort();
        heights.dedup();
        assert_eq!(heights, [0, 1, 2, 3, 4]);
    }

    #[test]
    fn a_block_hotdog_is_a_few_hundred_triangles_a_small_part_of_the_lean_one() {
        let (blocks, lean) = (hotdog(&bodies()), hotdog(&super::super::bodies(super::super::Make::Lean)));
        assert!(blocks <= 600, "{blocks}");
        assert!(blocks * 10 <= lean, "{blocks} of {lean}");
    }

    #[test]
    fn the_blocks_stand_where_the_round_parts_do() {
        let (blocks, lean) = (bodies(), super::super::bodies(super::super::Make::Lean));
        let bounds = |mesh: &Mesh| {
            let p = positions(mesh);
            (p.iter().copied().reduce(Vec3::min).unwrap(), p.iter().copied().reduce(Vec3::max).unwrap())
        };
        for (i, (block, round)) in all(&blocks).into_iter().zip(all(&lean)).enumerate() {
            let ((a0, a1), (b0, b1)) = (bounds(block), bounds(round));
            let (middle, other) = ((a0 + a1) / 2., (b0 + b1) / 2.);
            // The ring is made larger, to go round the square buns; everything else is where it was, to a few millimetres.
            let slack = if i == 5 { 0.008 } else { 0.004 };
            assert!((middle - other).abs().max_element() <= slack, "part {i}: {middle} against {other}");
            assert!(((a1 - a0) - (b1 - b0)).abs().max_element() <= 0.025, "part {i}: {} against {}", a1 - a0, b1 - b0);
        }
        // The face is on the front of the sausage, proud of it.
        for part in [&blocks.smile, &blocks.brows[0], &blocks.cheeks[1]] {
            assert!(bounds(part).0.z < -SAUSAGE);
        }
    }
}
