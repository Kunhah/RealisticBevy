import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    forward_io::{VertexOutput, FragmentOutput},
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var a_diff: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var ground_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var a_nor: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var a_arm: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var b_diff: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var b_nor: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(106) var b_arm: texture_2d<f32>;

struct Layer { color: vec3<f32>, slope: vec2<f32>, arm: vec3<f32> };

fn rot(p: vec2<f32>, a: f32) -> vec2<f32> {
    return vec2(cos(a) * p.x - sin(a) * p.y, sin(a) * p.x + cos(a) * p.y);
}

fn layer(d: texture_2d<f32>, n: texture_2d<f32>, m: texture_2d<f32>, p: vec2<f32>, angle: f32) -> Layer {
    let uv = rot(p, angle);
    var l: Layer;
    l.color = textureSample(d, ground_sampler, uv).rgb;
    let t = textureSample(n, ground_sampler, uv).xy * 2.0 - 1.0;
    // OpenGL normal: +Y points against V. Rotate the slope back to world axes.
    l.slope = rot(vec2(t.x, -t.y), -angle);
    l.arm = textureSample(m, ground_sampler, uv).rgb;
    return l;
}

fn blend(a: Layer, b: Layer, w: f32) -> Layer {
    // Height-style blend: brighter detail of either layer pokes through first.
    let la = dot(a.color, vec3(0.4)); let lb = dot(b.color, vec3(0.4));
    let k = smoothstep(0.3, 0.7, w + (lb - la) * 0.6);
    var o: Layer;
    o.color = mix(a.color, b.color, k); o.slope = mix(a.slope, b.slope, k); o.arm = mix(a.arm, b.arm, k);
    return o;
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front);
    let p = in.world_position.xz;

    // Two rotated scales per layer, mixed by low frequency noise, hide the tiling.
    let n1 = textureSampleLevel(b_arm, ground_sampler, p * 0.021, 4.0).g;
    let n2 = textureSampleLevel(a_diff, ground_sampler, rot(p, 0.9) * 0.013, 5.0).g;
    let mixer = clamp((n1 + n2 - 0.9) * 3.0 + 0.5, 0.0, 1.0);
    let needles = blend(layer(a_diff, a_nor, a_arm, p * 0.40, 0.0), layer(a_diff, a_nor, a_arm, p * 0.27, 2.1), mixer);
    let moss = blend(layer(b_diff, b_nor, b_arm, p * 0.38, 0.6), layer(b_diff, b_nor, b_arm, p * 0.24, 3.9), 1.0 - mixer);

@if(VERTEX_UVS_B)
    let cover = in.uv_b;
@else
    let cover = vec2(0.5, 1.0);
    let g = blend(needles, moss, cover.x);

    let grey = vec3(dot(g.color, vec3(0.3, 0.6, 0.1)));
    let color = mix(grey, g.color, 0.72) * mix(vec3(0.52, 0.49, 0.45), vec3(0.44, 0.52, 0.36), cover.x) * mix(0.75, 1.1, n2 * 1.4);
    pbr.material.base_color = vec4(color * cover.y, 1.0);
    pbr.material.perceptual_roughness = clamp(g.arm.g, 0.35, 1.0);
    pbr.material.metallic = 0.0;
    pbr.diffuse_occlusion = min(pbr.diffuse_occlusion, vec3(g.arm.r));
@if(VERTEX_COLORS)
    pbr.diffuse_occlusion *= in.color.r;
    pbr.N = normalize(pbr.world_normal + vec3(g.slope.x, 0.0, g.slope.y) * 1.7);

    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr, apply_pbr_lighting(pbr));
    return out;
}
