// Ground haze and sun shafts. The sunlight reaching every half metre of the forest is baked into a 3D
// texture, so a pixel needs a few smooth lookups: no shadow map reads, no noise, nothing to average over frames.
import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;
import bevy_render::view::View;

struct Haze {
    // rgb: sunlight at the ground
    sun: vec4<f32>,
    // xyz: toward the sun, w: scattering asymmetry
    toward: vec4<f32>,
    // rgb: light scattered in from the sky
    sky: vec4<f32>,
    // xyz: corner of the baked volume, w: density at the ground
    corner: vec4<f32>,
    // xyz: size of the baked volume, w: density falloff per metre of height
    size: vec4<f32>,
    // x: steps, y: farthest distance
    march: vec4<f32>,
    // x: how much of the sky is covered, y: lightning, zw: how far the clouds have moved
    clouds: vec4<f32>,
};
@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var<uniform> haze: Haze;
@if(HAZE_MSAA)
@group(0) @binding(2) var depth: texture_depth_multisampled_2d;
@else
@group(0) @binding(2) var depth: texture_depth_2d;
@group(0) @binding(3) var sunlit: texture_3d<f32>;
@group(0) @binding(4) var sunlit_sampler: sampler;

fn hash(p: vec2<f32>) -> f32 { let q = fract(p * vec2(0.1031, 0.1030)); let r = q + dot(q, q.yx + 33.33); return fract((r.x + r.y) * r.x); }
fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p); let f = p - i; let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), u.x), mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0)), u.x), u.y);
}
fn billows(p: vec2<f32>) -> f32 { return noise(p) * 0.5 + noise(p * 2.1 + 11.0) * 0.27 + noise(p * 4.3 + 23.0) * 0.14 + noise(p * 8.9 + 41.0) * 0.09; }
// Colour and thickness of the clouds that way.
fn cloud(dir: vec3<f32>) -> vec4<f32> {
    let high = max(dir.y, 0.0) + 0.09;
    let p = (view.world_position.xz + haze.clouds.zw) * 0.0011 + dir.xz / high * 1.25;
    let thick = billows(p);
    let cover = haze.clouds.x;
    let a = smoothstep(0.78 - cover * 0.75, 0.98 - cover * 0.62, thick) * smoothstep(-0.05, 0.12, dir.y + cover * 0.12);
    // Thinner toward the sun is brighter; thick ones are dark below.
    let edge = clamp((thick - billows(p + normalize(haze.toward.xz + vec2(0.001)) * 0.12)) * 3.5 + 0.5, 0.0, 1.0);
    let day = haze.sky.rgb * 0.42 + vec3(haze.sun.g) * 0.05 * (0.4 + edge);
    let grey = vec3(dot(day, vec3(0.2126, 0.7152, 0.0722))) * vec3(0.95, 0.98, 1.05);
    return vec4(mix(day, grey, 0.75) * mix(1.25, 0.62, thick * cover) + haze.sky.rgb * haze.clouds.y * 3.0 * (0.4 + thick), a);
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let near_plane = view.world_from_clip * vec4(in.uv.x * 2.0 - 1.0, 1.0 - in.uv.y * 2.0, 1.0, 1.0);
    let ray = near_plane.xyz / near_plane.w - view.world_position;
    // Distance along the ray for a depth value: they are inversely proportional.
    let near = length(ray);
@if(HAZE_MSAA) {
    // The mean over the samples keeps leaf edges as steady here as they are in the picture below.
    let samples = i32(textureNumSamples(depth));
    var sum = 0.0; var open = 0.0;
    for (var i = 0; i < samples; i += 1) {
        let d = textureLoad(depth, vec2<i32>(in.position.xy), i);
        sum += min(near / max(d, 1e-6), haze.march.y); open += select(0.0, 1.0, d <= 0.0);
    }
    let reach = sum / f32(samples); let sky = open / f32(samples);
}
@else
    let reach = min(near / max(textureLoad(depth, vec2<i32>(in.position.xy), 0), 1e-6), haze.march.y);
@if(!HAZE_MSAA)
    let sky = select(0.0, 1.0, textureLoad(depth, vec2<i32>(in.position.xy), 0) <= 0.0);
    let dir = normalize(ray);

    let g = haze.toward.w;
    let k = 1.0 + g * g - 2.0 * g * dot(dir, haze.toward.xyz);
    let phase = (1.0 - g * g) / (12.566371 * k * sqrt(k));

    let steps = i32(haze.march.x);
    var light = vec3(0.0);
    var clear = 1.0;
    var start = 0.0;
    for (var i = 0; i < steps; i += 1) {
        // Short steps near the eye, long ones far away.
        let f = f32(i + 1) / f32(steps);
        let end = reach * f * mix(f, 1.0, 0.35);
        let p = view.world_position + dir * (start + end) * 0.5;
        let density = haze.corner.w * exp(-max(p.y + 4.0, 0.0) * haze.size.w);
        let kept = exp(-density * (end - start));
        let sun = textureSampleLevel(sunlit, sunlit_sampler, (p - haze.corner.xyz) / haze.size.xyz, 0.0).rg;
        light += clear * (1.0 - kept) * (haze.sun.rgb * phase * sun.r + haze.sky.rgb * sun.g);
        clear *= kept;
        start = end;
    }
    if haze.clouds.x > 0.0 && sky > 0.0 {
        let c = cloud(dir);
        light += clear * sky * c.a * c.rgb;
        clear *= 1.0 - sky * c.a;
    }
    return vec4(light * view.exposure, clear);
}
