// Blends the samples of each pixel. The usual average works on raw light, where one sunlit leaf outweighs
// every darker sample and small bright leaves blink. Bright samples count less here, which comes close to
// averaging what the screen will show.
import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

@group(0) @binding(0) var samples: texture_multisampled_2d<f32>;
@group(0) @binding(1) var depth: texture_depth_multisampled_2d;

// 0 is the usual average. 5 gave the least flicker and error in `tools/motion.py`.
const BALANCE: f32 = 5.0;

// Bevy draws the sky for a whole pixel by the depth of its first sample. Where that one is on a hill, the samples that
// see the sky stay black, a dark line along every ridge. They take the sky of a pixel beside this one instead.
fn sky_beside(p: vec2<i32>) -> vec4<f32> {
    let last = vec2<i32>(textureDimensions(samples)) - 1;
    var steps = array(vec2(0, -1), vec2(-1, 0), vec2(1, 0), vec2(0, 1), vec2(0, -2), vec2(-1, -1), vec2(1, -1));
    for (var k = 0; k < 7; k += 1) {
        let q = clamp(p + steps[k], vec2(0), last);
        if textureLoad(depth, q, 0) == 0.0 { return vec4(textureLoad(samples, q, 0).rgb, 1.0); }
    }
    return vec4(0.0);
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let p = vec2<i32>(in.position.xy);
    let count = i32(textureNumSamples(samples));
    let on_land = textureLoad(depth, p, 0) > 0.0;
    var sum = vec4(0.0);
    var total = 0.0;
    for (var i = 0; i < count; i += 1) {
        var c = textureLoad(samples, p, i);
        if on_land && textureLoad(depth, p, i) == 0.0 {
            let sky = sky_beside(p);
            // Tiny gaps between leaves have no sky beside them.
            if sky.a == 0.0 { continue; }
            c = sky;
        }
        let weight = 1.0 / (1.0 + BALANCE * max(dot(c.rgb, vec3(0.2126, 0.7152, 0.0722)), 0.0));
        sum += c * weight;
        total += weight;
    }
    return sum / total;
}
