@group(0) @binding(0)
var msaa_depth: texture_depth_multisampled_2d;

const FULLSCREEN_POSITIONS: array<vec2<f32>, 3> = array<vec2<f32>, 3>(
    vec2<f32>(-1.0, -1.0),
    vec2<f32>(3.0, -1.0),
    vec2<f32>(-1.0, 3.0),
);

@vertex
fn vs_main(@builtin(vertex_index) vertex_index: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(FULLSCREEN_POSITIONS[vertex_index], 0.0, 1.0);
}

@fragment
fn fs_depth_resolve(@builtin(position) position: vec4<f32>) -> @builtin(frag_depth) f32 {
    let pixel = vec2<i32>(position.xy);
    var nearest_depth = 1.0;
    for (var sample_index: i32 = 0; sample_index < 4; sample_index = sample_index + 1) {
        nearest_depth = min(nearest_depth, textureLoad(msaa_depth, pixel, sample_index));
    }
    return nearest_depth;
}
