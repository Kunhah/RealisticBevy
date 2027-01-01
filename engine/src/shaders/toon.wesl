// The anime look: every surface has a lit and a shaded colour with a drawn edge between them, see `toon.rs`.
// Colours leave this shader as they should appear on screen: there is no exposure and no tone curve.
import bevy_pbr::render::{
    mesh_functions, skinning,
    forward_io::{Vertex, VertexOutput, FragmentOutput, decompress_vertex},
    mesh_view_bindings as view_bindings,
    mesh_view_bindings::{view, globals},
    view_transformations::position_world_to_clip,
    shadows::{get_cascade_index, world_to_directional_light_local},
    shadow_sampling::sample_shadow_map_hardware,
};

struct Tones { color: vec4<f32>, shade: vec4<f32>, extra: vec4<f32> };
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> tones: Tones;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var picture: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var picture_sampler: sampler;

@vertex
fn vertex(in: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let v = decompress_vertex(in, in.instance_index);
@if(SKINNED)
    let m = skinning::skin_model(v.joint_indices, v.joint_weights, in.instance_index);
@else
    let m = mesh_functions::get_world_from_local(in.instance_index);
@if(SKINNED)
    out.world_normal = skinning::skin_normals(m, v.normal);
@else
    out.world_normal = mesh_functions::mesh_normal_local_to_world(v.normal, in.instance_index);
    out.world_position = mesh_functions::mesh_position_local_to_world(m, vec4(v.position, 1.0));
@if(TOON_LINE) {
    // About one and a half pixels wide up close, never wider than a pen would draw it.
    let away = distance(out.world_position.xyz, view.world_position);
    var width = min(away * 0.0012 + 0.0002, tones.extra.x);
@if(VERTEX_COLORS)
    width *= v.color.b;
    out.world_position += vec4(normalize(out.world_normal) * width, 0.0);
}
    out.position = position_world_to_clip(out.world_position.xyz);
@if(VERTEX_UVS_A)
    out.uv = v.uv;
@if(VERTEX_UVS_B)
    out.uv_b = v.uv_b;
@if(VERTEX_COLORS)
    out.color = v.color;
@if(VERTEX_TANGENTS)
    out.world_tangent = mesh_functions::mesh_tangent_local_to_world(m, v.tangent, in.instance_index);
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = in.instance_index;
@if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(in.instance_index, m[3]);
    return out;
}

fn hash(p: vec2<f32>) -> vec2<f32> {
    return fract(sin(vec2(dot(p, vec2(127.1, 311.7)), dot(p, vec2(269.5, 183.3)))) * 43758.5453);
}
fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p); let f = p - i; let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i).x, hash(i + vec2(1.0, 0.0)).x, u.x), mix(hash(i + vec2(0.0, 1.0)).x, hash(i + 1.0).x, u.x), u.y);
}
// A drawn edge: as sharp as the pixels allow.
fn edge(at: f32, x: f32) -> f32 {
    let w = max(fwidth(x), 1e-4);
    return smoothstep(at - w, at + w, x);
}

fn sun_shadow(p: vec3<f32>, n: vec3<f32>) -> f32 {
    let view_z = dot(vec4(view.view_from_world[0].z, view.view_from_world[1].z, view.view_from_world[2].z, view.view_from_world[3].z), vec4(p, 1.0));
    let light = &view_bindings::lights.directional_lights[0];
    let c = get_cascade_index(0u, view_z);
    if c >= (*light).num_cascades { return 1.0; }
    let q = p + n * (*light).shadow_normal_bias * (*light).cascades[c].texel_size + (*light).direction_to_light * (*light).shadow_depth_bias;
    let l = world_to_directional_light_local(0u, c, vec4(q, 1.0));
    if l.w == 0.0 { return 1.0; }
    return sample_shadow_map_hardware(l.xy, l.z, i32((*light).depth_texture_base_index + c));
}

// Distance turns everything toward the colour of the sky. The same as in `leaf.wesl`.
fn air(color: vec3<f32>, p: vec3<f32>, l: vec3<f32>) -> vec3<f32> {
    let ray = p - view.world_position;
    let toward = pow(saturate(dot(normalize(ray), l) * 0.5 + 0.5), 4.0);
    let far = 1.0 - exp(-max(length(ray) - 6.0, 0.0) / 75.0);
    return mix(color, mix(vec3(0.36, 0.63, 0.80), vec3(0.62, 0.88, 0.80), toward), far * 0.85);
}

@if(TOON_SKY) {
// Rounded heaps: distance to scattered points, in several sizes.
fn heaps(p: vec2<f32>) -> f32 {
    var sum = 0.0; var size = 1.0; var share = 0.52; var q = p;
    for (var o = 0; o < 4; o += 1) {
        let i = floor(q); var near = 1.0;
        for (var y = -1; y <= 1; y += 1) { for (var x = -1; x <= 1; x += 1) {
            let c = vec2(f32(x), f32(y)); let d = c + 0.15 + 0.7 * hash(i + c) - (q - i);
            near = min(near, dot(d, d));
        } }
        sum += share * (1.0 - near); share *= 0.5; q = q * 2.13 + 7.3;
    }
    return sum;
}
struct Cloud { cover: f32, tone: f32 };
// A bank of cumulus: flat below, piled up above. `p` is direction around and height, in radians.
fn bank(p: vec2<f32>, base: f32, tall: f32, wide: f32, seed: f32, l: vec2<f32>) -> Cloud {
    let around = p.x / wide + seed;
    let pile = smoothstep(0.38, 0.86, 0.65 * noise(vec2(around, seed)) + 0.35 * noise(vec2(around * 2.7, seed + 5.0)));
    let up = (p.y - base) / tall;
    let q = vec2(p.x, p.y * 1.15) / (tall * 0.36) + seed * 3.1;
    let h = heaps(q);
    let body = pile * 1.25 - up + (h - 0.62) * 0.95;
    var out: Cloud;
    out.cover = smoothstep(0.0, 0.05, body) * smoothstep(-0.05, 0.05, up + (h - 0.6) * 0.25);
    // Lit where the heap falls off toward the sun.
    let slope = h - heaps(q + l * 0.20);
    out.tone = saturate(0.42 + slope * 2.1 + up * 0.34 - body * 0.14);
    return out;
}

fn sky(dir: vec3<f32>, l: vec3<f32>) -> vec3<f32> {
    let height = asin(clamp(dir.y, -1.0, 1.0));
    var color = mix(tones.shade.rgb, tones.color.rgb, smoothstep(-0.02, 0.80, height));
    color = mix(color, tones.color.rgb * 0.55, smoothstep(0.55, 1.5, height));
    let sun_angle = saturate(dot(dir, l));
    color = mix(color, vec3(1.0, 0.95, 0.80), 0.55 * pow(sun_angle, 10.0));
    if height > -0.05 {
        let forward = normalize(l.xz);
        let around = atan2(dir.x * forward.y - dir.z * forward.x, dot(dir.xz, forward));
        let p = vec2(around + globals.time * 0.0004, height);
        // Which way the sun lies on the picture of the sky.
        let to_sun = normalize(vec2(-around, asin(l.y) - height + 0.35));
        // Thin streaks high up.
        let streak = noise(vec2(p.x * 3.0 + p.y * 4.0, p.y * 22.0 - p.x * 5.0)) * noise(p * vec2(2.2, 5.0) + 4.0);
        color = mix(color, vec3(0.97, 0.98, 1.0), smoothstep(0.30, 0.62, streak) * 0.5 * smoothstep(0.35, 0.6, height));
        for (var i = 0; i < 2; i += 1) {
            var c: Cloud;
            if i == 0 { c = bank(p, 0.10, 0.34, 0.55, 3.7, to_sun); } else { c = bank(p, 0.02, 0.20, 0.34, 11.2, to_sun); }
            // Three tones with soft steps, as laid down with a wide brush.
            var paint = mix(vec3(0.50, 0.63, 0.85), vec3(0.76, 0.86, 0.97), smoothstep(0.26, 0.36, c.tone));
            paint = mix(paint, vec3(1.0, 0.99, 0.96), smoothstep(0.47, 0.57, c.tone));
            paint = mix(paint, tones.shade.rgb, 0.45 * (1.0 - smoothstep(0.0, 0.25, height)));
            color = mix(color, paint, c.cover);
        }
    }
    let disc = smoothstep(0.9990, 0.9994, sun_angle);
    return color + vec3(1.0, 0.92, 0.72) * (0.35 * pow(sun_angle, 90.0) + 0.6 * pow(sun_angle, 900.0) + 3.0 * disc);
}
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var out: FragmentOutput;
    let p = in.world_position.xyz;
    let l = view_bindings::lights.directional_lights[0].direction_to_light;
@if(TOON_SKY)
    out.color = vec4(sky(normalize(p - view.world_position), l), 1.0);
@if(TOON_LINE)
    out.color = vec4(air(tones.color.rgb, p, l), 1.0);

@if(TOON_GROUND) {
    let n = normalize(in.world_normal);
    let away = distance(p, view.world_position);
    let trail = in.color.g; let open = in.color.r;
    // Dabs of paint, stretched across the view as brush strokes on a flat ground are.
    let broad = noise(p.xz * 0.55) * 0.6 + noise(p.xz * 1.7 + 9.0) * 0.4;
    let dab = noise(p.xz * vec2(5.0, 9.0)) * 0.6 + noise(p.xz * vec2(13.0, 21.0)) * 0.4;
    let fine = mix(dab, 0.5, smoothstep(8.0, 30.0, away));
    let shadow = sun_shadow(p, n);
    let lit = smoothstep(0.35, 0.60, shadow + (fine - 0.5) * 0.25) * smoothstep(0.42, 0.62, open + (fine - 0.5) * 0.2);
    // Grass, and a trail of bare earth with a ragged edge.
    let tone = broad * 0.65 + fine * 0.35;
    var grass = mix(tones.shade.rgb, tones.color.rgb, smoothstep(0.30, 0.50, tone));
    grass = mix(grass, tones.color.rgb * vec3(1.30, 1.16, 1.05), smoothstep(0.55, 0.66, tone));
    var earth = mix(vec3(0.50, 0.34, 0.19), vec3(0.68, 0.49, 0.29), smoothstep(0.32, 0.52, tone));
    earth = mix(earth, vec3(0.80, 0.62, 0.40), smoothstep(0.57, 0.66, tone));
    let color = mix(grass, earth, smoothstep(0.42, 0.58, trail + (fine - 0.5) * 0.55));
    // Shade is cool and never black.
    out.color = vec4(air(color * mix(vec3(0.27, 0.42, 0.55), vec3(1.06, 1.02, 0.92), lit), p, l), 1.0);
}

@if(TOON_SKIN || TOON_FACE || TOON_HAIR || TOON_CLOTH) {
    var n = normalize(in.world_normal);
@if(TOON_CLOTH)
    if !is_front { n = -n; }
    let v = normalize(view.world_position - p);
    // Characters are lit so that they read well: the sun moves round to the viewer's side, as an animator would place it.
    let toward = view.world_from_view[2].xyz;
    let key = normalize(l + toward * max(0.62 - dot(l, toward), 0.0));
    let facing = dot(n, key) * 0.5 + 0.5;
    // Trees put the whole person in shade or in light, as in a drawing. Twigs and the body itself throw no blotches.
    let stand = mesh_functions::get_world_from_local(in.instance_index)[3].xyz + l * 0.45;
    var shadow = 0.0;
    for (var h = 0.5; h < 1.8; h += 0.4) { shadow += 0.25 * sun_shadow(stand + vec3(0.0, h, 0.0), l); }
    shadow = smoothstep(0.15, 0.60, shadow);
    var color = tones.color.rgb;
    var lit = 1.0;
    let open = in.color.r;
@if(TOON_FACE) {
    // Blink now and then, sometimes twice, and look aside once in a while.
    let t = globals.time % 11.0;
    let since = min(min(abs(t - 2.3), abs(t - 6.1)), min(abs(t - 6.45), abs(t - 9.6)));
    var frame = vec2(0.0, 1.0);
    if since < 0.045 { frame = vec2(0.0, 0.0); } else if since < 0.095 { frame = vec2(1.0, 1.0); } else if t > 6.6 && t < 8.9 { frame = vec2(1.0, 0.0); }
    let at = clamp(in.uv, vec2(0.004), vec2(0.996));
    let drawn = textureSampleGrad(picture, picture_sampler, (frame + vec2(at.x, at.y)) * 0.5, dpdx(at) * 0.5, dpdy(at) * 0.5);
    color *= drawn.rgb;
    lit = edge(0.36, facing) * edge(0.60, drawn.a);
}
@if(TOON_SKIN)
    lit = edge(0.47, facing) * edge(0.24, open);
@if(TOON_CLOTH)
    lit = edge(0.47, facing) * edge(0.40, open);
@if(TOON_HAIR)
    lit = edge(0.45, facing + (in.color.g - 0.5) * 0.10);
    lit *= mix(0.0, 1.0, shadow);
    color *= mix(tones.shade.rgb, vec3(1.0), lit);
@if(TOON_HAIR) {
    // Every lock is a touch different, and lighter toward its tip.
    color *= 0.93 + 0.12 * in.color.g + 0.10 * smoothstep(0.3, 1.0, in.uv.y);
    // The ring of light around the head, broken up by the locks.
    let ring = dot(n, normalize(v + vec3(0.0, 0.95, 0.0)));
    let shine = edge(0.952 + 0.022 * in.color.g, ring) * (1.0 - edge(0.80, in.uv.y));
    color = mix(color, color * 1.35 + vec3(0.16, 0.10, 0.06), shine * mix(0.35, 1.0, lit));
}
    // In the shade of trees everything takes on their cool light.
    color *= mix(vec3(0.72, 0.82, 0.92), vec3(1.0), shadow);
    // Against the sun, a bright rim.
    let rim = edge(0.66, 1.0 - saturate(dot(n, v))) * smoothstep(0.05, 0.25, dot(n, l)) * shadow;
@if(TOON_SKIN)
    color += color * 0.12 * rim;
@if(TOON_HAIR || TOON_CLOTH)
    color += (color * 0.9 + 0.10) * rim * vec3(1.0, 0.90, 0.70);
    out.color = vec4(air(color, p, l), 1.0);
}
    return out;
}
