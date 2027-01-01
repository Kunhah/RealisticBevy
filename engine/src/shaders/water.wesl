// Water. A ray per pixel looks for the surface in a grid of particle density, bends there, and shows the picture behind it.
// What the surface mirrors is traced: legs through their distance field, then the tray, then the sky.
import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_view_bindings as view_bindings,
    mesh_view_bindings::view,
};
@if(DEPTH_PREPASS)
import bevy_pbr::prepass::utils::prepass_depth;

struct Water { low: vec4<f32>, size: vec4<f32>, sun: vec4<f32>, color: vec4<f32> };
struct Solid { low: vec4<f32>, size: vec4<f32>, origin: vec4<f32> };
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var water_map: texture_3d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var water_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var field_map: texture_3d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var field_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var<uniform> water: Water;
@group(constants::MATERIAL_BIND_GROUP) @binding(5) var<uniform> solid: Solid;

const PI: f32 = 3.14159265;

fn dense(p: vec3<f32>) -> vec2<f32> {
    return textureSampleLevel(water_map, water_sampler, (p - water.low.xyz) / (water.low.w * water.size.xyz), 0.0).rg;
}

// Distance to the legs. One is stored, the other is its mirror image.
fn field(p: vec3<f32>) -> f32 {
    var q = p - solid.origin.xyz;
    q.x = abs(q.x);
    let g = (q - solid.low.xyz) / solid.low.w;
    let inside = clamp(g, vec3(0.0), solid.size.xyz - 1.0);
    let d = textureSampleLevel(field_map, field_sampler, (inside + 0.5) / solid.size.xyz, 0.0).r * solid.size.w;
    return d + length(g - inside) * solid.low.w;
}

// Water next to skin is a film, thinner than the particles that carry it.
fn amount(p: vec3<f32>) -> f32 {
    let above = p.y - water.size.w;
    let film = (1.0 - smoothstep(0.001, 0.011, field(p))) * smoothstep(0.02, 0.05, above);
    return dense(p).x - 0.25 - 0.17 * film;
}

fn sky(d: vec3<f32>) -> vec3<f32> {
@if(ENVIRONMENT_MAP) {
    let probes = &view_bindings::light_probes;
    if (*probes).view_cubemap_index < 0 { return vec3(0.0); }
    let q = vec3(d.x, d.y, -d.z);
    @if(MULTIPLE_LIGHT_PROBES_IN_ARRAY)
    return textureSampleLevel(view_bindings::specular_environment_maps[(*probes).view_cubemap_index], view_bindings::environment_map_sampler, q, 0.0).rgb * (*probes).intensity_for_view;
    @else
    return textureSampleLevel(view_bindings::specular_environment_map, view_bindings::environment_map_sampler, q, 0.0).rgb * (*probes).intensity_for_view;
}
@else
    return vec3(0.0);
}

fn lit(p: vec3<f32>, l: vec3<f32>) -> f32 {
    var t = 0.006; var open = 1.0;
    for (var i = 0; i < 20 && t < 0.5; i += 1) {
        let d = field(p + l * t);
        open = min(open, 24.0 * d / t);
        if open <= 0.0 { return 0.0; }
        t += clamp(d, 0.004, 0.03);
    }
    return open;
}

// Light that arrives along a ray.
fn mirrored(from_: vec3<f32>, d: vec3<f32>, l: vec3<f32>, sunlight: vec3<f32>) -> vec3<f32> {
    let around = sky(vec3(0.0, 1.0, 0.0));
    var t = 0.004;
    for (var i = 0; i < 40 && t < 0.9; i += 1) {
        let p = from_ + d * t;
        let near = field(p);
        if near < 0.0008 {
            let e = 0.004;
            let n = normalize(vec3(field(p + vec3(e, 0.0, 0.0)) - near, field(p + vec3(0.0, e, 0.0)) - near, field(p + vec3(0.0, 0.0, e)) - near) + 1e-6);
            return water.color.rgb * (sunlight * saturate(dot(n, l)) * lit(p + n * 0.004, l) + around * (0.35 + 0.35 * n.y));
        }
        if p.y < water.size.w { return 0.6 * (sunlight * l.y * lit(p, l) + around * 0.6); }
        t += clamp(near, 0.0015, 0.03);
    }
    if d.y < 0.0 { return 0.25 * around; }
    return sky(d);
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let eye = view.world_position;
    let ray = normalize(in.world_position.xyz - eye);
    let high = water.low.xyz + water.low.w * water.size.xyz;
    let a = (water.low.xyz - eye) / ray;
    let b = (high - eye) / ray;
    var t = max(max(max(min(a.x, b.x), min(a.y, b.y)), min(a.z, b.z)), 0.0);
    var end = min(min(max(a.x, b.x), max(a.y, b.y)), max(a.z, b.z));
@if(DEPTH_PREPASS) {
    let screen = in.position.xy - view.viewport.xy;
    let ndc = vec2(screen.x / view.viewport.z * 2.0 - 1.0, 1.0 - screen.y / view.viewport.w * 2.0);
    let depth = prepass_depth(in.position, 0u);
    if depth > 0.0 { let seen = view.world_from_clip * vec4(ndc, depth, 1.0); end = min(end, distance(seen.xyz / seen.w, eye)); }
}
    let cell = water.low.w;
    // Find the surface.
    var found = false;
    var step_ = cell;
    for (var i = 0; i < 160 && t < end; i += 1) {
        let p = eye + ray * t;
        let d = dense(p);
        let empty = d.y * 255.0 / 63.0;
        if empty < 0.5 && d.x > 0.2 && amount(p) > 0.0 { found = true; break; }
        step_ = cell * max(0.8, (empty - 1.0) * water.color.w);
        t += step_;
    }
    if !found { discard; }
    var low = t - step_;
    for (var i = 0; i < 5; i += 1) { let mid = (low + t) * 0.5; if amount(eye + ray * mid) > 0.0 { t = mid; } else { low = mid; } }
    if t > end { discard; }
    let p = eye + ray * t;
    let e = cell * 1.1;
    var n = -vec3(
        amount(p + vec3(e, 0.0, 0.0)) - amount(p - vec3(e, 0.0, 0.0)),
        amount(p + vec3(0.0, e, 0.0)) - amount(p - vec3(0.0, e, 0.0)),
        amount(p + vec3(0.0, 0.0, e)) - amount(p - vec3(0.0, 0.0, e)));
    n = normalize(n + vec3(0.0, 1e-5, 0.0));
    if dot(n, ray) > -0.02 { n = normalize(n - ray * (dot(n, ray) + 0.02)); }

    // Follow the bent ray to where it leaves the water or meets something.
    let bent = refract(ray, n, 1.0 / 1.333);
    var thick = 0.001;
    for (var i = 0; i < 24; i += 1) {
        let q = p + bent * (thick + cell * 0.7);
        if q.y < water.size.w || field(q) < 0.0 || dense(q).x < 0.25 { break; }
        thick += cell * 0.7;
    }
    var behind = vec3(0.0);
@if(VIEW_TRANSMISSION_TEXTURE) {
    let full = vec2<f32>(textureDimensions(view_bindings::view_transmission_texture));
    let own = in.position.xy / full;
    let clip = view.clip_from_world * vec4(p + bent * thick, 1.0);
    var at = (clip.xy / clip.w * vec2(0.5, -0.5) + 0.5) * view.viewport.zw + view.viewport.xy;
    at = clamp(at, view.viewport.xy + 1.0, view.viewport.xy + view.viewport.zw - 2.0);
@if(DEPTH_PREPASS) {
    // Do not pick up things that stand before the water.
    let here = view.clip_from_world * vec4(p, 1.0);
    if prepass_depth(vec4(at, 0.0, 0.0), 0u) > here.z / here.w { at = in.position.xy; }
}
    behind = textureSampleLevel(view_bindings::view_transmission_texture, view_bindings::view_transmission_sampler, at / full, 0.0).rgb;
}
    // Clear water takes away red first.
    behind *= exp(-thick * vec3(5.0, 1.6, 1.1));

    let light = &view_bindings::lights.directional_lights[0];
    let l = (*light).direction_to_light;
    let sunlight = (*light).color.rgb * water.sun.rgb / PI;
    let facing = saturate(-dot(n, ray));
    let fresnel = 0.02 + 0.98 * pow(1.0 - facing, 5.0);
    let bounce = reflect(ray, n);
    let mirror = mirrored(p + n * 0.003, bounce, l, sunlight);
    // The sun itself, spread a little by ripples too small for the grid.
    let h = normalize(l - ray);
    let nh = saturate(dot(n, h));
    let rough = 0.012;
    let k = nh * nh * (rough - 1.0) + 1.0;
    let glint = min(rough / (4.0 * k * k), 40.0) * saturate(dot(n, l)) * lit(p + n * 0.003, l);
    let color = behind * (1.0 - fresnel) + (mirror * fresnel + sunlight * glint * (0.02 + 0.98 * pow(1.0 - saturate(dot(h, l)), 5.0))) * view.exposure;
    return vec4(color, 1.0);
}
