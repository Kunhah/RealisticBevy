import bevy_pbr::{
    prepass::io::{Vertex, VertexOutput, decompress_vertex},
    render::{mesh_functions, mesh_bindings::mesh, mesh_view_bindings::{view, visibility_ranges}, view_transformations::position_world_to_clip},
};
import bevy_render::globals::Globals;

// The prepass and shadow view layout keeps globals at binding 1.
@group(0) @binding(1) var<uniform> globals: Globals;

struct Wind {
    // x: sway (m), y: flutter (m), z: reference height (m), w: flutter speed
    params: vec4<f32>,
};
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> wind: Wind;

// Trunk-like sway that grows with height, plus a small per-leaf flutter.
fn wind_offset(world: vec3<f32>, local_y: f32, origin: vec3<f32>, t: f32) -> vec3<f32> {
    let dir = normalize(vec2(0.8, -0.6));
    let h = clamp(local_y / wind.params.z, 0.0, 1.2);
    let travel = dot(origin.xz, dir) * 0.18 - t * 0.7;
    let gust = 0.55 + 0.45 * sin(travel) * sin(travel * 0.37 + 1.3);
    let phase = fract(sin(dot(origin.xz, vec2(12.9898, 78.233))) * 43758.5453) * 6.283;
    let sway = wind.params.x * h * h * gust * (0.6 + 0.4 * sin(t * 1.4 + phase));
    let k = world * vec3(3.1, 2.3, 3.7);
    let f = t * wind.params.w;
    let flutter = wind.params.y * h * gust * vec3(sin(f + k.x + k.y), 0.5 * sin(f * 1.3 + k.z), cos(f * 0.9 + k.z + k.y));
    return vec3(dir.x * sway, -0.15 * sway * h, dir.y * sway) + flutter;
}

// Where this object is in its change between detail levels: -FADE_STEPS..0 while it appears, 0 when it is
// fully there, 0..FADE_STEPS while it goes. Bevy's own version has only 16 steps, each a visible jump.
const FADE_STEPS: f32 = 1024.0;
fn fade_level(instance: u32, origin: vec3<f32>) -> i32 {
    let range = visibility_ranges[mesh[instance].flags & 0xffffu];
    let d = distance(view.lod_view_world_position.xyz, origin);
    if d < range.y { return -i32(FADE_STEPS * clamp((range.y - d) / max(range.y - range.x, 1e-4), 0.0, 1.0)); }
    if d < range.z { return 0; }
    return i32(FADE_STEPS * clamp((d - range.z) / max(range.w - range.z, 1e-4), 0.0, 1.0));
}

@vertex
fn vertex(in: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let v = decompress_vertex(in, in.instance_index);
    let m = mesh_functions::get_world_from_local(in.instance_index);
    let rest = mesh_functions::mesh_position_local_to_world(m, vec4(v.position, 1.0));
    let p = vec4(rest.xyz + wind_offset(rest.xyz, v.position.y, m[3].xyz, globals.time), 1.0);
    out.world_position = p;
    out.position = position_world_to_clip(p.xyz);
@if(UNCLIPPED_DEPTH_ORTHO_EMULATION) {
    out.unclipped_depth = out.position.z;
    out.position.z = min(out.position.z, 1.0);
}
@if(VERTEX_UVS_A)
    out.uv = v.uv;
@if(NORMAL_PREPASS_OR_DEFERRED_PREPASS) {
@if(VERTEX_NORMALS)
    out.world_normal = mesh_functions::mesh_normal_local_to_world(v.normal, in.instance_index);
@if(VERTEX_TANGENTS)
    out.world_tangent = mesh_functions::mesh_tangent_local_to_world(m, v.tangent, in.instance_index);
}
@if(VERTEX_COLORS)
    out.color = v.color;
@if(MOTION_VECTOR_PREPASS) {
    // Same displacement one frame earlier, so TAA can follow moving leaves.
    let pm = mesh_functions::get_previous_world_from_local(in.instance_index);
    let prev = mesh_functions::mesh_position_local_to_world(pm, vec4(v.position, 1.0));
    out.previous_world_position = vec4(prev.xyz
        + wind_offset(prev.xyz, v.position.y, pm[3].xyz, globals.time - globals.delta_time), 1.0);
}
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = in.instance_index;
@if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = fade_level(in.instance_index, m[3].xyz);
    return out;
}
