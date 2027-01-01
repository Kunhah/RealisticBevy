// Cuts leaves out of their cards, for the depth prepass and the shadow maps.
//
// With multisampling, each sample of a pixel is tested separately, so edges come out smooth. Bevy's own
// version keeps or drops whole pixels, which makes small leaves blink as the camera moves.
//
// Between two levels of detail, small blocks of the plant switch one by one instead of all at once. The
// blocks are fixed in space: both models agree on them, and nothing crawls over the screen.
import bevy_pbr::{
    prepass::io::{VertexOutput, FragmentOutput},
    render::{pbr_bindings, mesh_view_bindings::view, pbr_prepass_functions::calculate_motion_vector},
};

// The same block as in `leaf.wesl`.
struct LeafLight { sun: vec4<f32>, corner: vec4<f32>, size: vec4<f32>, tuning: vec4<f32> };
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var<uniform> leaf: LeafLight;

// Metres. Shadow maps blur their finer blocks into an even change.
const BLOCK: f32 = 0.12;
const SHADOW_BLOCK: f32 = 0.03;

// `level` comes from `fade_level` in the vertex shaders.
fn hidden_by_range(p: vec3<f32>, level: i32) -> bool {
    if level == 0 { return false; }
    let is_shadow = view.clip_from_view[3].w == 1.0;
    let cell = vec3<u32>(vec3<i32>(floor(p / select(BLOCK, SHADOW_BLOCK, is_shadow))) + 65536);
    var h = (cell.x * 0x8da6b343u) ^ (cell.y * 0xd8163841u) ^ (cell.z * 0xcb1ab31fu);
    h = (h ^ (h >> 13u)) * 0x5bd1e995u;
    let order = i32((h >> 16u) & 1023u);
    // Exactly the blocks one model gives up are the ones the other takes over.
    return (level > 0 && order >= 1024 - level) || (level < 0 && order < -level);
}

// A distant tree blends the pictures from the two nearest directions: here `uv.x` also carries the share of
// the second one. The atlas holds 8 by 2 pictures, as in `material.rs`.
@if(LEAF_CARD)
struct CardUv { a: vec2<f32>, b: vec2<f32>, share: f32 };
@if(LEAF_CARD)
fn card_uv(uv: vec2<f32>) -> CardUv {
    let n = floor(uv.x / 2.0);
    let a = vec2(uv.x - 2.0 * n, uv.y);
    let cell = clamp(floor(a * vec2(8.0, 2.0)), vec2(0.0), vec2(7.0, 1.0));
    let next = (cell.x + cell.y * 8.0 + 1.0) % 16.0;
    let step = vec2(next % 8.0, floor(next / 8.0)) - cell;
    return CardUv(a, a + step / vec2(8.0, 2.0), n / 64.0);
}

fn read_alpha(uv: vec2<f32>) -> f32 {
    return textureSampleBias(pbr_bindings::base_color_texture, pbr_bindings::base_color_sampler, uv, view.mip_bias).a;
}

@if(LEAF_SOLID)
fn alpha_margin(in: VertexOutput) -> f32 { return 1.0; }

// Torn fabric. The same as in `body.wesl`.
@if(LEAF_TORN) {
@group(constants::MATERIAL_BIND_GROUP) @binding(111) var torn_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(112) var torn_sampler: sampler;
fn grain(p: vec2<f32>) -> f32 {
    let i = floor(p); let f = p - i; let u = f * f * (3.0 - 2.0 * f);
    let h = fract(sin(vec4(dot(i, vec2(127.1, 311.7)), dot(i + vec2(1.0, 0.0), vec2(127.1, 311.7)), dot(i + vec2(0.0, 1.0), vec2(127.1, 311.7)), dot(i + 1.0, vec2(127.1, 311.7)))) * 43758.5453);
    return mix(mix(h.x, h.y, u.x), mix(h.z, h.w, u.x), u.y) - 0.5;
}
// Below 0 the fabric is gone. The edge is uneven, with loose ends of yarn.
fn alpha_margin(in: VertexOutput) -> f32 {
    let hole = textureSampleLevel(torn_map, torn_sampler, in.uv, 0.0).r;
    if hole <= 0.0 { return 1.0; }
    return 0.5 - hole + 0.15 * grain(in.uv * vec2(70.0, 190.0)) + 0.13 * grain(in.uv * vec2(420.0, 260.0));
}
}

@if(!LEAF_SOLID && !LEAF_TORN)
fn alpha_margin(in: VertexOutput) -> f32 {
@if(LEAF_CARD)
    let c = card_uv(in.uv);
@if(LEAF_CARD)
    var a = mix(read_alpha(c.a), read_alpha(c.b), c.share);
@else
    var a = read_alpha(in.uv);
    // Leaves right in front of the eye thin out instead of filling the screen.
    let near = leaf.tuning.x;
    if near > 0.0 && view.clip_from_view[3].w != 1.0 {
        a -= 1.0 - smoothstep(0.28 * near, near, distance(in.world_position.xyz, view.world_position));
    }
    return a * pbr_bindings::material.base_color.a - pbr_bindings::material.alpha_cutoff;
}

@if(LEAF_2X || LEAF_4X) {
@fragment
fn fragment(in: VertexOutput) -> @builtin(sample_mask) u32 {
    var mask = 0u;
    // One read and its slope tell all samples apart. Reading once per sample doubles the cost and gains little.
    let a = alpha_margin(in);
@if(LEAF_2X) {
    let slope = 0.25 * (dpdx(a) + dpdy(a));
    if a + slope >= 0.0 { mask |= 1u; }
    if a - slope >= 0.0 { mask |= 2u; }
}
@if(LEAF_4X) {
    let dx = dpdx(a);
    let dy = dpdy(a);
    // Offsets are the standard sample positions.
    let inside = a + dx * vec4(-0.125, 0.375, -0.375, 0.125) + dy * vec4(-0.375, -0.125, 0.125, 0.375) >= vec4(0.0);
    mask = dot(select(vec4(0u), vec4(1u, 2u, 4u, 8u), inside), vec4(1u));
}
@if(VISIBILITY_RANGE_DITHER) {
    if hidden_by_range(in.world_position.xyz, in.visibility_range_dither) { discard; }
}
    if mask == 0u { discard; }
    return mask;
}
}
@elif(PREPASS_FRAGMENT) {
@fragment
fn fragment(in: VertexOutput) -> FragmentOutput {
    var out: FragmentOutput;
    let a = alpha_margin(in);
@if(NORMAL_PREPASS)
    out.normal = vec4(normalize(in.world_normal) * 0.5 + 0.5, 1.0);
@if(MOTION_VECTOR_PREPASS)
    out.motion_vector = calculate_motion_vector(in.world_position, in.previous_world_position);
@if(UNCLIPPED_DEPTH_ORTHO_EMULATION)
    out.frag_depth = in.unclipped_depth;
@if(VISIBILITY_RANGE_DITHER) {
    if hidden_by_range(in.world_position.xyz, in.visibility_range_dither) { discard; }
}
    if a < 0.0 { discard; }
    return out;
}
}
@else {
@fragment
fn fragment(in: VertexOutput) {
    let a = alpha_margin(in);
@if(VISIBILITY_RANGE_DITHER) {
    if hidden_by_range(in.world_position.xyz, in.visibility_range_dither) { discard; }
}
    if a < 0.0 { discard; }
}
}
