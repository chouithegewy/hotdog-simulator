// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 David Nunes-Childs
#import bevy_pbr::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
}

struct FaceTone {
    correction: vec4<f32>,
    parameters: vec4<f32>,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(100)
var<uniform> face: FaceTone;
@group(#{MATERIAL_BIND_GROUP}) @binding(101)
var portrait: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(102)
var portrait_sampler: sampler;

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front);
    let source = pbr.material.base_color;
    // Correct the photograph's baked exposure in albedo space, before the
    // same PBR lighting that shades the neck and the rest of the head.
    let photo = textureSample(portrait, portrait_sampler, in.uv_b);
    let calibrated = pow(max(photo.rgb, vec3<f32>(0.00001)), vec3<f32>(face.correction.w))
        * face.correction.xyz;
    let lip_patch = face.parameters.y > 0.5;
    let mask = select(in.color.a, 1.0, lip_patch) * face.parameters.x;
    let albedo = mix(source.rgb, clamp(calibrated, vec3<f32>(0.0), vec3<f32>(0.95)), mask);
    let opacity = select(1.0, source.a, lip_patch);
    pbr.material.base_color = vec4<f32>(albedo, opacity);
    pbr.material.base_color = alpha_discard(pbr.material, pbr.material.base_color);
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr);
    out.color = main_pass_post_lighting_processing(pbr, out.color);
    return out;
}
