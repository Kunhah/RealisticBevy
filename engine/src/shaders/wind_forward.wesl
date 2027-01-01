import bevy_pbr::render::{
    mesh_functions,
    forward_io::{Vertex, VertexOutput, decompress_vertex},
    mesh_view_bindings::globals,
    view_transformations::position_world_to_clip,
};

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

@vertex
fn vertex(in: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let v = decompress_vertex(in, in.instance_index);
    let m = mesh_functions::get_world_from_local(in.instance_index);
    var p = mesh_functions::mesh_position_local_to_world(m, vec4(v.position, 1.0));
    p = vec4(p.xyz + wind_offset(p.xyz, v.position.y, m[3].xyz, globals.time), 1.0);
    out.world_position = p;
    out.position = position_world_to_clip(p.xyz);
@if(VERTEX_NORMALS)
    out.world_normal = mesh_functions::mesh_normal_local_to_world(v.normal, in.instance_index);
@if(VERTEX_UVS_A)
    out.uv = v.uv;
@if(VERTEX_TANGENTS)
    out.world_tangent = mesh_functions::mesh_tangent_local_to_world(m, v.tangent, in.instance_index);
@if(VERTEX_COLORS)
    // Squared: the baked shade inside crowns stands in for screen-space shadows between leaves.
    out.color = vec4(v.color.rgb * v.color.rgb, 1.0);
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = in.instance_index;
@if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(in.instance_index, m[3]);
    return out;
}
