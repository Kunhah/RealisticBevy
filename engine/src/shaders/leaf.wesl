// Lighting made for leaves: sunlight on either side, one shadow lookup and the baked bounce light.
// The general material also computes reflections, clustered lights and a second shadow lookup, none of
// which show on foliage.
import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
    pbr_types,
    pbr_bindings,
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings as view_bindings,
    mesh_view_bindings::view,
    shadows::{get_cascade_index, world_to_directional_light_local},
    shadow_sampling::sample_shadow_map_hardware,
};

struct LeafLight {
    // rgb: share of sunlight left after the atmosphere, w: share of light passing through a leaf
    sun: vec4<f32>,
    // xyz: corner and size of the baked light volume, corner.w: strength of the bounce light
    corner: vec4<f32>,
    size: vec4<f32>,
    // x: distance in metres below which leaves thin out
    tuning: vec4<f32>,
};
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var<uniform> leaf: LeafLight;

// The coarse bake sees crowns as solid fog; real ones let some extra light in between the branches.
const AMBIENT: f32 = 1.35;
// Metres.
const CROWN: f32 = 1.5;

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

@if(LEAF_SIMPLE || LEAF_PAINTED) {
fn read_color(uv: vec2<f32>) -> vec4<f32> {
    return textureSampleBias(pbr_bindings::base_color_texture, pbr_bindings::base_color_sampler, uv, view.mip_bias);
}
fn read_normal(uv: vec2<f32>) -> vec3<f32> {
    return textureSampleBias(pbr_bindings::normal_map_texture, pbr_bindings::normal_map_sampler, uv, view.mip_bias).xyz;
}

fn sun_shadow(p: vec3<f32>, n: vec3<f32>, view_z: f32) -> f32 {
    let light = &view_bindings::lights.directional_lights[0];
    let c = get_cascade_index(0u, view_z);
    if c >= (*light).num_cascades { return 1.0; }
    let q = p + n * (*light).shadow_normal_bias * (*light).cascades[c].texel_size
        + (*light).direction_to_light * (*light).shadow_depth_bias;
    let l = world_to_directional_light_local(0u, c, vec4(q, 1.0));
    if l.w == 0.0 { return 1.0; }
    return sample_shadow_map_hardware(l.xy, l.z, i32((*light).depth_texture_base_index + c));
}

// Same ambient cube layout and weighting as Bevy's irradiance volumes, for the one volume in this scene.
@if(LEAF_SIMPLE)
// Rooms have volumes of their own. That of the whole scene has a wide edge, by which it is known.
fn world_volume() -> i32 {
    var found = 0;
    for (var i = 0; i < view_bindings::light_probes.irradiance_volume_count; i += 1) {
        if (view_bindings::light_probes.irradiance_volumes[i].falloff.x > 100.0) { found = view_bindings::light_probes.irradiance_volumes[i].cubemap_index; }
    }
    return max(found, 0);
}
fn bounce(p: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    @if(MULTIPLE_LIGHT_PROBES_IN_ARRAY)
    let volume = view_bindings::irradiance_volumes[world_volume()];
    @else
    let volume = view_bindings::irradiance_volume;
    let atlas = vec3<f32>(textureDimensions(volume));
    let cells = atlas / vec3(1.0, 2.0, 3.0);
    let uvw = clamp((p - leaf.corner.xyz) / leaf.size.xyz * cells, vec3(0.5), cells - 0.5) / atlas;
    let low = select(vec3(0.0), vec3(0.5), n < vec3(0.0));
    let s = view_bindings::irradiance_volume_sampler;
    let w = n * n;
    return textureSampleLevel(volume, s, uvw + vec3(0.0, low.x, 0.0), 0.0).rgb * w.x
        + textureSampleLevel(volume, s, uvw + vec3(0.0, low.y, 1.0 / 3.0), 0.0).rgb * w.y
        + textureSampleLevel(volume, s, uvw + vec3(0.0, low.z, 2.0 / 3.0), 0.0).rgb * w.z;
}
}

@if(LEAF_PAINTED) {
// Three tones, see `Paint` in `toon.rs`.
struct Paint { light: vec4<f32>, mid: vec4<f32>, shade: vec4<f32> };
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var<uniform> paint: Paint;

fn dabs(p: vec3<f32>) -> f32 {
    let i = floor(p); let f = p - i; let u = f * f * (3.0 - 2.0 * f);
    let a = vec4(0.0, 1.0, 0.0, 1.0) + i.x; let b = vec4(0.0, 0.0, 1.0, 1.0) + i.y;
    let low = fract(sin(a * 127.1 + b * 311.7 + i.z * 74.7) * 43758.5453);
    let high = fract(sin(a * 127.1 + b * 311.7 + (i.z + 1.0) * 74.7) * 43758.5453);
    let c = mix(low, high, u.z);
    return mix(mix(c.x, c.y, u.x), mix(c.z, c.w, u.x), u.y);
}

// The same as in `toon.wesl`.
fn air(color: vec3<f32>, p: vec3<f32>, l: vec3<f32>) -> vec3<f32> {
    let ray = p - view.world_position;
    let toward = pow(saturate(dot(normalize(ray), l) * 0.5 + 0.5), 4.0);
    let far = 1.0 - exp(-max(length(ray) - 6.0, 0.0) / 75.0);
    return mix(color, mix(vec3(0.36, 0.63, 0.80), vec3(0.62, 0.88, 0.80), toward), far * 0.85);
}

fn painted(texel: vec3<f32>, normal: vec3<f32>, p: vec3<f32>, open: f32, view_z: f32) -> vec3<f32> {
    let light = &view_bindings::lights.directional_lights[0];
    let l = (*light).direction_to_light;
    let n = normalize(mix(normal, vec3(0.0, 1.0, 0.0), paint.mid.w));
    let facing = dot(n, l);
@if(LEAF_CARD)
    let shadow = sun_shadow(p + l * CROWN, n * sign(facing), view_z);
@else
    let shadow = sun_shadow(p, n * sign(facing), view_z);
    // Leaves gather into clumps of one tone instead of each catching light on its own.
    let clump = dabs(p * 1.6) * 0.6 + dabs(p * 4.3 + 7.0) * 0.4 - 0.5;
    let bright = dot(texel, vec3(0.3, 0.6, 0.1));
    let sunny = smoothstep(0.35, 0.65, shadow);
    let level = (facing * 0.5 + 0.5) * mix(0.55, 1.0, sunny) * mix(0.72, 1.0, open) + clump * 0.34 + (sqrt(bright) - 0.42) * 0.30;
    var color = mix(paint.shade.rgb, paint.mid.rgb, smoothstep(0.36, 0.44, level));
    color = mix(color, paint.light.rgb, smoothstep(0.60, 0.68, level) * mix(0.25, 1.0, sunny));
    // Petals and stone keep some of their own colour.
    color = mix(color, texel * (0.75 + 1.5 * smoothstep(0.3, 0.7, level)), paint.light.w);
    // Seen against the sun, leaves light up.
    let against = pow(saturate(dot(normalize(p - view.world_position), l)), 3.0);
    color += paint.light.rgb * vec3(1.0, 0.9, 0.4) * against * paint.shade.w * mix(0.25, 1.0, sunny) * smoothstep(0.3, 0.7, level);
    return air(color, p, l);
}
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var out: FragmentOutput;
@if(LEAF_PAINTED) {
@if(LEAF_CARD)
    let c = card_uv(in.uv);
@if(LEAF_CARD)
    let read = mix(read_color(c.a), read_color(c.b), c.share);
@else
    let read = read_color(in.uv);
@if(LEAF_DISCARD)
    if read.a * pbr_bindings::material.base_color.a < pbr_bindings::material.alpha_cutoff { discard; }
@if(VERTEX_COLORS)
    let open = in.color.r;
@else
    let open = 1.0;
    let p = in.world_position.xyz;
    let view_z = dot(vec4(view.view_from_world[0].z, view.view_from_world[1].z, view.view_from_world[2].z, view.view_from_world[3].z), in.world_position);
    out.color = vec4(painted(read.rgb, normalize(in.world_normal), p, open, view_z), 1.0);
}
@elif(LEAF_SIMPLE) {
@if(LEAF_CARD)
    let c = card_uv(in.uv);
@if(LEAF_CARD)
    let read = mix(read_color(c.a), read_color(c.b), c.share);
@else
    let read = read_color(in.uv);
    var color = read * pbr_bindings::material.base_color;
@if(VERTEX_COLORS)
    color = vec4(color.rgb * in.color.rgb, color.a);
    // With a prepass, the depth test already removed everything outside the leaf.
@if(LEAF_DISCARD)
    if color.a < pbr_bindings::material.alpha_cutoff { discard; }

    var n = normalize(in.world_normal);
@if(LEAF_DETAIL) {
@if(VERTEX_TANGENTS) {
@if(LEAF_CARD)
    let t = mix(read_normal(c.a), read_normal(c.b), c.share) * 2.0 - 1.0;
@else
    let t = read_normal(in.uv) * 2.0 - 1.0;
    let side = in.world_tangent.xyz;
    let up = in.world_tangent.w * cross(in.world_normal, side);
    n = normalize(t.x * side + t.y * up + t.z * in.world_normal);
}
}
    let p = in.world_position.xyz;
    let light = &view_bindings::lights.directional_lights[0];
    let facing = dot(n, (*light).direction_to_light);
    let through = leaf.sun.w;
    let lit = max(facing, 0.0) * (1.0 - through) + max(-facing, 0.0) * through;
    let view_z = dot(vec4(view.view_from_world[0].z, view.view_from_world[1].z, view.view_from_world[2].z, view.view_from_world[3].z), in.world_position);
    let toward_sun = normalize(in.world_normal) * sign(facing);
@if(LEAF_CARD)
    // Flat trees stand in the middle of their own shadow. Look it up in front of the crown instead.
    let shadow = sun_shadow(p + (*light).direction_to_light * CROWN, toward_sun, view_z);
@else
    let shadow = sun_shadow(p, toward_sun, view_z);
    let sun = (*light).color.rgb * leaf.sun.rgb * (lit * shadow / 3.14159265);
    out.color = vec4(color.rgb * (sun + bounce(p, n) * AMBIENT * leaf.corner.w) * view.exposure, 1.0);
}
@else {
    var one = in;
@if(LEAF_CARD)
    one.uv = card_uv(in.uv).a;
    var pbr = pbr_input_from_standard_material(one, is_front);
    pbr.material.base_color = alpha_discard(pbr.material.flags, pbr.material.alpha_cutoff, pbr.material.base_color);
    out.color = main_pass_post_lighting_processing(pbr, apply_pbr_lighting(pbr));
}
    return out;
}
