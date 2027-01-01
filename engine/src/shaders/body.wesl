// Skin, eyes, hair and clothes. Everything is computed from the surface itself, without blurring the picture or
// gathering over frames, so it stays as sharp and steady as the rest.
import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    pbr_bindings,
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings as view_bindings,
    mesh_view_bindings::view,
    shadows::{get_cascade_index, world_to_directional_light_local},
    shadow_sampling::sample_shadow_map_hardware,
};

// The same block as in `leaf.wesl`.
struct LeafLight { sun: vec4<f32>, corner: vec4<f32>, size: vec4<f32>, tuning: vec4<f32> };
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var<uniform> leaf: LeafLight;

@if(BODY_STOCKING) {
struct Knit { thread: vec4<f32>, weave: vec4<f32> };
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var<uniform> knit: Knit;

// Light absorbed on a straight way through the fabric. Yarn is only spread out by stretching, never lost.
fn absorbed(uv: vec2<f32>, stretch: vec2<f32>) -> f32 {
    let double = max(1.0 - smoothstep(knit.weave.z - 0.002, knit.weave.z, uv.y), smoothstep(knit.weave.w - 0.004, knit.weave.w + 0.004, uv.y));
    let phase = uv * knit.weave.xy;
    // Stitches fade to their average before they get as small as pixels, or they would shimmer.
    let seen = 1.0 - smoothstep(vec2(0.15), vec2(0.45), fwidth(phase));
    let loops = cos(2.0 * PI * phase);
    let pattern = 1.0 + 0.55 * loops.x * seen.x + 0.30 * loops.y * seen.y;
    let whole = knit.thread.w * (1.0 + 1.6 * double) * pattern / max(stretch.x * stretch.y, 0.3);
@if(BODY_TORN)
    return frayed(uv, whole);
@else
    return whole;
}
}

@if(BODY_TORN) {
@group(constants::MATERIAL_BIND_GROUP) @binding(111) var torn_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(112) var torn_sampler: sampler;
fn grain(p: vec2<f32>) -> f32 {
    let i = floor(p); let f = p - i; let u = f * f * (3.0 - 2.0 * f);
    let h = fract(sin(vec4(dot(i, vec2(127.1, 311.7)), dot(i + vec2(1.0, 0.0), vec2(127.1, 311.7)), dot(i + vec2(0.0, 1.0), vec2(127.1, 311.7)), dot(i + 1.0, vec2(127.1, 311.7)))) * 43758.5453);
    return mix(mix(h.x, h.y, u.x), mix(h.z, h.w, u.x), u.y) - 0.5;
}
// Light absorbed around holes and runs.
fn frayed(uv: vec2<f32>, whole: f32) -> f32 {
    // Where stitches have run, only loose threads across are left, like the rungs of a ladder.
    let run = smoothstep(0.40, 0.60, textureSampleLevel(torn_map, torn_sampler, uv, 0.0).g + 0.20 * grain(uv * vec2(90.0, 260.0)));
    let rung = uv.y * knit.weave.y * 0.4 + 0.7 * grain(uv * vec2(130.0, 90.0));
    let clear = 1.0 - smoothstep(0.25, 0.6, fwidth(rung));
    let ladder = knit.thread.w * mix(0.22, 1.5 * smoothstep(0.62, 0.95, cos(2.0 * PI * rung)), clear);
    // Freed of its tension, the edge of a hole rolls up.
    let rim = smoothstep(0.30, 0.0, torn_margin(uv)) * 1.6;
    return mix(whole, ladder, run) * (1.0 + rim) + 0.4 * rim * knit.thread.w;
}
// Below 0 the fabric is gone. The same as in `leaf_prepass.wesl`, which cuts the holes.
fn torn_margin(uv: vec2<f32>) -> f32 {
    let hole = textureSampleLevel(torn_map, torn_sampler, uv, 0.0).r;
    if hole <= 0.0 { return 1.0; }
    return 0.5 - hole + 0.15 * grain(uv * vec2(70.0, 190.0)) + 0.13 * grain(uv * vec2(420.0, 260.0));
}
}

@if(BODY_PORES) {
@group(constants::MATERIAL_BIND_GROUP) @binding(108) var pore_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(109) var pore_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(110) var<uniform> pore_scale: vec4<f32>;
}

const PI: f32 = 3.14159265;

@if(BODY_TRACED) {
struct Solid { low: vec4<f32>, size: vec4<f32>, origin: vec4<f32> };
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var field_map: texture_3d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var field_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var wet_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(106) var wet_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(107) var<uniform> solid: Solid;

// As in `water.wesl`.
fn field(p: vec3<f32>) -> f32 {
    var q = p - solid.origin.xyz;
    q.x = abs(q.x);
    let g = (q - solid.low.xyz) / solid.low.w;
    let inside = clamp(g, vec3(0.0), solid.size.xyz - 1.0);
    let d = textureSampleLevel(field_map, field_sampler, (inside + 0.5) / solid.size.xyz, 0.0).r * solid.size.w;
    return d + length(g - inside) * solid.low.w;
}

// How much sun gets past. Light that entered the skin next to a shadow comes out inside it, red the furthest, so the
// edge of a shadow is widest and softest in red.
fn traced_sun(p: vec3<f32>, l: vec3<f32>) -> vec3<f32> {
    var t = 0.003; var open = vec3(1.0);
    for (var i = 0; i < 24 && t < 0.45; i += 1) {
        let d = field(p + l * t);
        // The spread below the skin, on top of the size of the sun.
        open = min(open, 0.5 + 0.5 * d / (vec3(0.0025, 0.0013, 0.0009) + t * 0.022));
        if open.x <= 0.0 { break; }
        t += clamp(abs(d), 0.003, 0.03);
    }
    open = saturate(open);
    return open * open * (3.0 - 2.0 * open);
}

// How open the surroundings are, from the width of the free space above the surface.
fn traced_open(p: vec3<f32>, n: vec3<f32>) -> f32 {
    var hidden = 0.0;
    for (var h = 0.006; h < 0.11; h *= 1.9) { hidden += max(h - field(p + n * h), 0.0) / h * 0.24; }
    // The floor hides some of the sky too, but brightens it with its own light: count it half.
    return saturate(1.0 - hidden);
}

// Light from behind: it fades with the length of its way through the body.
fn traced_through(p: vec3<f32>, n: vec3<f32>, l: vec3<f32>) -> vec3<f32> {
    var way = 0.0;
    for (var i = 0; i < 9; i += 1) {
        let d = field(p - n * 0.0015 + l * (0.002 + 0.004 * f32(i)));
        way += 0.004 * saturate(0.5 - d / 0.004);
    }
    // Along the edge of the shade the way through is short, but there `below_skin` already counts this light.
    return exp(-way / vec3(0.0060, 0.0024, 0.0015)) * saturate(-0.1 - 1.1 * dot(n, l));
}

fn traced_mirror(p: vec3<f32>, r: vec3<f32>, rough: f32) -> f32 {
    var open = 1.0; var t = 0.004;
    for (var i = 0; i < 14 && t < 0.35; i += 1) {
        let d = field(p + r * t);
        open = min(open, d / (t * (0.05 + rough * 0.7)));
        if open <= 0.0 { return 0.0; }
        t += clamp(d, 0.004, 0.04);
    }
    return open;
}

// Round edges hand more light into the shade than flat parts do. 1 / radius, in metres.
fn bend(p: vec3<f32>) -> f32 {
    let e = 0.006;
    let sum = field(p + vec3(e, 0.0, 0.0)) + field(p - vec3(e, 0.0, 0.0)) + field(p + vec3(0.0, e, 0.0)) + field(p - vec3(0.0, e, 0.0))
        + field(p + vec3(0.0, 0.0, e)) + field(p - vec3(0.0, 0.0, e)) - 6.0 * field(p);
    return clamp(sum / (e * e) * 0.5, 4.0, 45.0);
}

// Sunlight on skin for each colour: how far light travels below the surface, compared with how round that surface is.
fn below_skin(nl: vec3<f32>, curve: f32) -> vec3<f32> {
    let w = clamp(curve * vec3(0.0040, 0.0018, 0.0011), vec3(0.02), vec3(0.6));
    let near = nl + w;
    return select(select(near * near / (4.0 * w), nl, nl > w), vec3(0.0), nl < -w);
}

struct Damp { much: f32, n: vec3<f32> };
// Wet skin carries a film and beads of water. `at` is a place on the limb in metres.
fn damp(uv: vec2<f32>, n: vec3<f32>) -> Damp {
    var out: Damp;
    out.n = n;
    let wet = textureSample(wet_map, wet_sampler, uv).r;
    out.much = smoothstep(0.03, 0.45, wet);
    // A whole number of columns, so they meet again behind the limb.
    let columns = 55.0;
    let at = vec2(uv.x * columns, uv.y * 131.0);
    let cell = floor(at);
    let id = vec2(cell.x - columns * floor(cell.x / columns), cell.y);
    let h = fract(sin(vec3(dot(id, vec2(127.1, 311.7)), dot(id, vec2(269.5, 183.3)), dot(id, vec2(419.2, 371.9)))) * 43758.5453);
    let d = (at - cell - 0.5 - (h.xy - 0.5) * 0.5) * vec2(1.0, 0.82);
    let r = 0.24 * h.z * smoothstep(0.02 + 0.3 * h.x, 0.3 + 0.4 * h.x, wet) + 0.0001;
    // Below the size of a pixel, beads would only sparkle.
    let seen = 1.0 - smoothstep(0.05, 0.13, max(fwidth(at.x), fwidth(at.y)));
    if length(d) < r && r > 0.05 {
        let side = normalize(cross(vec3(0.0, 1.0, 0.0), n) + vec3(1e-4, 0.0, 0.0));
        let down = cross(side, n);
        out.n = normalize(n + (side * d.x + down * d.y) / r * 0.9 * seen);
        out.much = mix(out.much, 1.0, seen);
    }
    return out;
}
}

@if(BODY_LIT) {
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

// As in `leaf.wesl`.
fn world_volume() -> i32 {
    var found = 0;
    for (var i = 0; i < view_bindings::light_probes.irradiance_volume_count; i += 1) {
        if (view_bindings::light_probes.irradiance_volumes[i].falloff.x > 100.0) { found = view_bindings::light_probes.irradiance_volumes[i].cubemap_index; }
    }
    return max(found, 0);
}
fn bounce(p: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    @if(MULTIPLE_LIGHT_PROBES_IN_ARRAY) {
        // Inside of a room its own light counts.
        for (var i = 0; i < view_bindings::light_probes.irradiance_volume_count; i += 1) {
            let probe = view_bindings::light_probes.irradiance_volumes[i];
            if (probe.falloff.x > 100.0 || probe.cubemap_index < 0) { continue; }
            let q = vec4(p, 1.0) * probe.light_from_world_transposed;
            if (any(abs(q) > vec3(0.5))) { continue; }
            let atlas = vec3<f32>(textureDimensions(view_bindings::irradiance_volumes[probe.cubemap_index]));
            let cells = atlas / vec3(1.0, 2.0, 3.0);
            let uvw = clamp((q + 0.5) * cells, vec3(0.5), cells - 0.5) / atlas;
            let low = select(vec3(0.0), vec3(0.5), n < vec3(0.0));
            let s = view_bindings::irradiance_volume_sampler;
            let w = n * n;
            return probe.intensity * (textureSampleLevel(view_bindings::irradiance_volumes[probe.cubemap_index], s, uvw + vec3(0.0, low.x, 0.0), 0.0).rgb * w.x
                + textureSampleLevel(view_bindings::irradiance_volumes[probe.cubemap_index], s, uvw + vec3(0.0, low.y, 1.0 / 3.0), 0.0).rgb * w.y
                + textureSampleLevel(view_bindings::irradiance_volumes[probe.cubemap_index], s, uvw + vec3(0.0, low.z, 2.0 / 3.0), 0.0).rgb * w.z);
        }
    }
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
    return leaf.corner.w * (textureSampleLevel(volume, s, uvw + vec3(0.0, low.x, 0.0), 0.0).rgb * w.x
        + textureSampleLevel(volume, s, uvw + vec3(0.0, low.y, 1.0 / 3.0), 0.0).rgb * w.y
        + textureSampleLevel(volume, s, uvw + vec3(0.0, low.z, 2.0 / 3.0), 0.0).rgb * w.z);
}
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var out: FragmentOutput;
    var one = in;
    // Red: open to the light. Green: light shines through. Blue: dirt, or on skin the hair above.
    var baked = vec3(1.0, 0.0, 0.0);
@if(VERTEX_COLORS) {
    baked = in.color.rgb;
    one.color = vec4(1.0);
}
    var open = baked.x;
    var pbr = pbr_input_from_standard_material(one, is_front);
@if(BODY_TRACED) {
    open *= traced_open(in.world_position.xyz, normalize(in.world_normal));
@if(BODY_PORES) {
    let place = in.uv * pore_scale.xy;
    let fine = textureSample(pore_map, pore_sampler, place).rgb;
    let across = normalize(in.world_tangent.xyz);
    pbr.N = normalize(pbr.N + across * (fine.r * 2.0 - 1.0) + cross(normalize(in.world_normal), across) * in.world_tangent.w * (fine.g * 2.0 - 1.0));
    pbr.material.base_color = vec4(pbr.material.base_color.rgb * exp(-fine.b * vec3(0.7, 0.95, 1.05)), pbr.material.base_color.a);
}
    let film = damp(in.uv_b, normalize(in.world_normal));
    // Water fills the fine lines of the skin and lies over them.
    pbr.N = normalize(mix(pbr.N, film.n, film.much * 0.85));
    pbr.material.perceptual_roughness = mix(pbr.material.perceptual_roughness, 0.13, film.much);
    pbr.material.base_color = vec4(pbr.material.base_color.rgb * mix(1.0, 0.86, film.much), pbr.material.base_color.a);
    pbr.specular_occlusion *= traced_mirror(in.world_position.xyz + normalize(in.world_normal) * 0.003, reflect(-pbr.V, pbr.N), pbr.material.perceptual_roughness);
}
@if(BODY_DISCARD && BODY_TORN)
    if torn_margin(in.uv) < 0.0 { discard; }
@if(BODY_DISCARD && !BODY_TORN)
    if pbr.material.base_color.a < pbr.material.alpha_cutoff { discard; }
    let alpha = pbr.material.base_color.a;
    pbr.material.base_color.a = 1.0;
    // Mirror images need a wider view of the sky than soft light does.
    pbr.specular_occlusion *= open * open;
    pbr.diffuse_occlusion *= open;

@if(BODY_STOCKING) {
@if(BODY_TRACED)
    // Water between the fibres makes them clearer.
    let sheer = absorbed(in.uv, baked.yz) * mix(1.0, 0.8, film.much);
@else
    let sheer = absorbed(in.uv, baked.yz);
    // At a slant, light has to pass more yarn: this is what darkens the outline of a leg.
    let to_eye = exp(-sheer / max(dot(normalize(in.world_normal), pbr.V), 0.08));
    let skin_color = pbr.material.base_color.rgb;
    pbr.material.base_color = vec4(mix(knit.thread.rgb, skin_color, to_eye), 1.0);
}

@if(BODY_LIT) {
    let p = in.world_position.xyz;
    let view_z = dot(vec4(view.view_from_world[0].z, view.view_from_world[1].z, view.view_from_world[2].z, view.view_from_world[3].z), in.world_position);
    let light = &view_bindings::lights.directional_lights[0];
    let l = (*light).direction_to_light;
    let sunlight = (*light).color.rgb * leaf.sun.rgb / PI;
    let smooth_n = normalize(in.world_normal);
    var color = pbr.material.base_color.rgb;

@if(BODY_SKIN) {
    // Roots darken the scalp.
    color *= mix(vec3(1.0), vec3(0.20, 0.17, 0.15), baked.z);
    pbr.specular_occlusion *= 1.0 - baked.z;
    // Only the reflection comes from the general material.
    pbr.material.base_color = vec4(0.0, 0.0, 0.0, 1.0);
    let shine = apply_pbr_lighting(pbr).rgb;
    // Red light travels furthest below the surface: it sees the least detail and reaches furthest around an edge.
    let facing = vec3(dot(mix(pbr.N, smooth_n, 0.75), l), dot(mix(pbr.N, smooth_n, 0.35), l), dot(mix(pbr.N, smooth_n, 0.15), l));
    let wrap = vec3(0.42, 0.30, 0.26);
    let soft = saturate((facing + wrap) / (1.0 + wrap));
@if(BODY_TRACED) {
    let direct = below_skin(facing, bend(p)) * traced_sun(p + smooth_n * 0.004, l);
    let through = traced_through(p, smooth_n, l) * vec3(1.0, 0.45, 0.3) * 0.8;
    // Light passes back and forth between nearby skin and turns warmer each time.
    let hollow = pow(vec3(open), vec3(0.85, 1.0, 1.06));
    out.color = vec4(color * (sunlight * (direct + through) + bounce(p, normalize(mix(pbr.N, smooth_n, 0.4))) * hollow) * view.exposure + shine, 1.0);
    // Hairs too fine to see brighten the outline a little. Water lays them flat.
    let down = pow(1.0 - saturate(dot(smooth_n, pbr.V)), 4.0) * 0.10 * (1.0 - film.much);
    out.color += vec4(vec3(1.0, 0.92, 0.84) * down * (sunlight * saturate(dot(smooth_n, l) + 0.2) * traced_sun(p + smooth_n * 0.004, l).g + bounce(p, smooth_n) * open) * view.exposure, 0.0);
}
@else {
    let shadow = sun_shadow(p + l * 0.012, smooth_n * sign(dot(smooth_n, l)), view_z);
    // Never quite dark: hard shadows are unkind to a face.
    let spread = pow(vec3(mix(0.30, 1.0, shadow)), vec3(0.82, 0.97, 1.0));
    let glow = baked.y * saturate(0.35 - 0.65 * dot(smooth_n, l)) * vec3(1.0, 0.22, 0.10) * 1.3;
    // Light bounces between nearby skin and turns warmer.
    let hollow = max(pow(vec3(open), vec3(0.85, 1.0, 1.05)), vec3(0.22, 0.10, 0.09));
    let around = bounce(p, normalize(mix(pbr.N, smooth_n, 0.4))) * hollow;
    // A soft edge of light sets the face off from what is behind it.
    let edge = pow(1.0 - saturate(dot(smooth_n, pbr.V)), 3.0) * open * 0.7 * bounce(p, vec3(0.0, 1.0, 0.0));
    out.color = vec4(color * (sunlight * (soft * soft * spread + glow * shadow) + around * 1.25 + edge) * view.exposure + shine, 1.0);
}
}

@if(BODY_HAIR) {
    // Every lock has a tone of its own.
    color *= 0.78 + 0.44 * baked.y;
    let along = normalize(cross(smooth_n, in.world_tangent.xyz) * in.world_tangent.w);
    let v = pbr.V;
    let shadow = sun_shadow(p + l * 0.006, smooth_n * sign(dot(smooth_n, l)), view_z);
    let tl = dot(along, l);
    let tv = dot(along, v);
    let across = sqrt(max(1.0 - tl * tl, 0.0));
    let body = across * saturate((dot(smooth_n, l) + 0.35) / 1.35);
    // Two highlights: one off the surface, and a coloured one that went through the strand. Each strand shifts them.
    let shift = (color.g / max(pbr_bindings::material.base_color.g, 1e-3) - 0.25) * 0.35;
    let sines = across * sqrt(max(1.0 - tv * tv, 0.0));
    let first = pow(saturate(sines - (tl + shift - 0.10) * tv), 60.0);
    let second = pow(saturate(sines - (tl + shift + 0.16) * tv), 14.0);
    // Against the sun, hair lights up from behind.
    let rim = pow(saturate(dot(-v, l)), 6.0) * across;
    let tint = sqrt(color);
    let sun = color * body * 1.3 + (0.018 * first + tint * (0.035 * second + 0.10 * rim)) * saturate(dot(smooth_n, l) + 0.6);
    out.color = vec4((sun * sunlight * shadow * open + color * bounce(p, smooth_n) * open) * view.exposure, 1.0);
}

@if(BODY_EYE) {
    pbr.material.base_color = vec4(color * mix(vec3(0.75, 0.55, 0.5), vec3(1.0), open), 1.0);
    // The clear cornea is smooth whatever lies behind it. Lids and lashes hide most of the sky from it.
    pbr.diffuse_occlusion *= open;
    pbr.specular_occlusion *= 0.6;
    out.color = apply_pbr_lighting(pbr);
    // The sparkle that makes eyes look alive: a small window of light, always up and to the side as seen by the camera.
    let window = normalize(pbr.V + 0.42 * view.world_from_view[1].xyz - 0.30 * view.world_from_view[0].xyz);
    let sparkle = smoothstep(0.970, 0.982, dot(reflect(-pbr.V, smooth_n), window));
    out.color += vec4(sparkle * 3.0 * bounce(p, vec3(0.0, 1.0, 0.0)) * view.exposure, 0.0);
}

@if(BODY_STOCKING) {
    // Only the reflection comes from the general material.
    pbr.material.base_color = vec4(0.0, 0.0, 0.0, 1.0);
    let shine = apply_pbr_lighting(pbr).rgb;
    let nl = dot(smooth_n, l);
@if(BODY_TRACED)
    let shadow = traced_sun(p + smooth_n * 0.004, l);
@else
    let shadow = vec3(sun_shadow(p + l * 0.004, smooth_n * sign(nl), view_z));
    let around = bounce(p, smooth_n) * open;
    // Skin, lit through the fabric and seen through it again.
@if(BODY_TRACED)
    let direct = below_skin(vec3(nl), bend(p)) * shadow;
@else {
    let wrap = vec3(0.42, 0.30, 0.26);
    let soft = saturate((vec3(nl) + wrap) / (1.0 + wrap));
}
@if(!BODY_TRACED)
    let direct = soft * soft * pow(mix(vec3(0.15), vec3(1.0), shadow), vec3(0.82, 0.97, 1.0));
    let below = skin_color * (sunlight * direct * exp(-sheer / max(nl, 0.2)) + around * 1.25 * exp(-1.6 * sheer)) * to_eye;
    // Yarn runs around the leg, so its highlight is a streak down the leg.
    let yarn = normalize(in.world_tangent.xyz);
    let h = normalize(l + pbr.V);
    let th = dot(yarn, h);
    let streak = pow(max(1.0 - th * th, 0.0), 48.0) * saturate(nl) * shadow;
    let thread = knit.thread.rgb * (sunlight * saturate(nl) * shadow + around) + (0.05 + 0.25 * knit.thread.rgb) * streak * sunlight;
    out.color = vec4((below + thread * (1.0 - to_eye)) * view.exposure + shine, 1.0);
}

@if(BODY_CLOTH) {
    let mottled = saturate(baked.z * (0.55 + 1.6 * color.g) * 1.2);
    pbr.material.base_color = vec4(mix(color, vec3(0.115, 0.080, 0.045), mottled * 0.5), 1.0);
    out.color = apply_pbr_lighting(pbr);
    // Loose fibres catch light along the outline.
    let edge = pow(1.0 - saturate(dot(pbr.N, pbr.V)), 4.0);
    out.color += vec4((color + 0.02) * edge * 0.6 * open * bounce(p, smooth_n) * view.exposure, 0.0);
}
}
@else {
    out.color = apply_pbr_lighting(pbr);
}
@if(BODY_BLEND)
    out.color.a = alpha;
@else
    out.color.a = 1.0;
    out.color = main_pass_post_lighting_processing(pbr, out.color);
    return out;
}
