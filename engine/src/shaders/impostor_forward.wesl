import bevy_pbr::render::{
    mesh_functions,
    forward_io::{Vertex, VertexOutput, decompress_vertex},
    mesh_view_bindings::view,
    view_transformations::position_world_to_clip,
};

struct Impostor {
    // x: number of views around the tree, y: columns in the atlas, z: rows, w: lean of shadow casters
    atlas: vec4<f32>,
};
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> impostor: Impostor;

struct Card { position: vec4<f32>, uv: vec2<f32>, normal: vec3<f32>, tangent: vec4<f32> };

// Turn the quad toward the camera and pick the picture taken from the closest direction.
fn card(m: mat4x4<f32>, p: vec3<f32>, uv: vec2<f32>) -> Card {
    let origin = m[3].xyz;
    let scale = length(m[0].xyz);
    var flat_dir = view.world_position.xz - origin.xz;
    // Shadow maps are drawn from the sun's side: face the light instead, and sit a little behind
    // the trunk so the tree does not shade its own quad.
    let is_shadow = view.clip_from_view[3].w == 1.0;
    if is_shadow { flat_dir = view.world_from_view[2].xz; }
    let to = normalize(vec3(flat_dir.x, 0.0, flat_dir.y) + vec3(0.0, 0.0, 1e-5));
    let right = vec3(to.z, 0.0, -to.x);
    let views = impostor.atlas.x;
    let angle = atan2(dot(m[0].xyz, to), dot(m[2].xyz, to)) / 6.2831853;
    // The two nearest pictures are blended, so that walking past does not flip from one to the next.
    let place = angle * views + views;
    let frame = i32(floor(place)) % i32(views);
    let share = smoothstep(0.2, 0.8, fract(place));
    let cols = i32(impostor.atlas.y);
    var c: Card;
    let back = select(0.0, abs(p.x) * impostor.atlas.w, is_shadow);
    c.position = vec4(origin - to * back * scale + (right * p.x + normalize(m[1].xyz) * p.y) * scale, 1.0);
    c.uv = (vec2(f32(frame % cols), f32(frame / cols)) + uv) / impostor.atlas.yz;
    // Carries the share of the second picture as well, see `impostor_uv` in the fragment shaders.
    c.uv.x += 2.0 * round(share * 64.0);
    c.normal = to;
    c.tangent = vec4(right, 1.0);
    return c;
}

@vertex
fn vertex(in: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let v = decompress_vertex(in, in.instance_index);
    let m = mesh_functions::get_world_from_local(in.instance_index);
    let c = card(m, v.position, v.uv);
    out.world_position = c.position;
    out.position = position_world_to_clip(c.position.xyz);
@if(VERTEX_NORMALS)
    out.world_normal = c.normal;
@if(VERTEX_UVS_A)
    out.uv = c.uv;
@if(VERTEX_TANGENTS)
    out.world_tangent = c.tangent;
@if(VERTEX_COLORS)
    out.color = v.color;
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = in.instance_index;
@if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(in.instance_index, m[3]);
    return out;
}
