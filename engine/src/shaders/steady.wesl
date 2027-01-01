// Shares a little light between neighbouring pixels, so that a leaf smaller than a pixel fades from one to
// the next instead of blinking. The strength matches the sharpness of an ideally sampled picture.
import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var bilinear: sampler;
// x: share each direct neighbour contributes
@group(0) @binding(2) var<uniform> strength: vec4<f32>;

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    // Four reads just off the centre add up to a smooth 3x3 filter.
    let o = 2.0 * strength.x / vec2<f32>(textureDimensions(picture));
    return 0.25 * (textureSampleLevel(picture, bilinear, in.uv + vec2(o.x, o.y), 0.0)
        + textureSampleLevel(picture, bilinear, in.uv + vec2(-o.x, o.y), 0.0)
        + textureSampleLevel(picture, bilinear, in.uv + vec2(o.x, -o.y), 0.0)
        + textureSampleLevel(picture, bilinear, in.uv - vec2(o.x, o.y), 0.0));
}
