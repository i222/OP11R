struct SceneVertex {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) color: vec4<f32>,
};

const SCENE_POSITIONS: array<vec2<f32>, 9> = array<vec2<f32>, 9>(
    vec2<f32>(-1.0, -1.0),
    vec2<f32>(1.0, -1.0),
    vec2<f32>(1.0, 1.0),
    vec2<f32>(-1.0, -1.0),
    vec2<f32>(1.0, 1.0),
    vec2<f32>(-1.0, 1.0),
    vec2<f32>(-0.75, -0.65),
    vec2<f32>(0.82, -0.45),
    vec2<f32>(0.13, 0.83),
);

const FULLSCREEN_POSITIONS: array<vec2<f32>, 3> = array<vec2<f32>, 3>(
    vec2<f32>(-1.0, -1.0),
    vec2<f32>(3.0, -1.0),
    vec2<f32>(-1.0, 3.0),
);

@vertex
fn vs_scene(@builtin(vertex_index) vertex_index: u32) -> SceneVertex {
    let is_foreground = vertex_index >= 6u;
    var output: SceneVertex;
    output.clip_position = vec4<f32>(
        SCENE_POSITIONS[vertex_index],
        select(0.7, 0.25, is_foreground),
        1.0,
    );
    output.color = vec4<f32>(
        select(
            vec3<f32>(0.02, 0.15, 0.75),
            vec3<f32>(1.0, 0.25, 0.04),
            is_foreground,
        ),
        1.0,
    );
    return output;
}

@fragment
fn fs_scene(input: SceneVertex) -> @location(0) vec4<f32> {
    return input.color;
}

@vertex
fn vs_fullscreen(@builtin(vertex_index) vertex_index: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(FULLSCREEN_POSITIONS[vertex_index], 0.0, 1.0);
}

@group(0) @binding(0)
var msaa_depth: texture_depth_multisampled_2d;

@fragment
fn fs_resolve_depth(@builtin(position) position: vec4<f32>) -> @builtin(frag_depth) f32 {
    let pixel = vec2<i32>(position.xy);
    var nearest_depth = 1.0;
    for (var sample_index: i32 = 0; sample_index < 4; sample_index = sample_index + 1) {
        nearest_depth = min(nearest_depth, textureLoad(msaa_depth, pixel, sample_index));
    }
    return nearest_depth;
}

@group(0) @binding(2)
var resolved_color: texture_2d<f32>;

@group(0) @binding(3)
var resolved_depth: texture_depth_2d;

@fragment
fn fs_debug(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let pixel = vec2<i32>(position.xy);
    if (pixel.x < 256) {
        return textureLoad(resolved_color, pixel, 0);
    }

    let depth_pixel = vec2<i32>(pixel.x - 256, pixel.y);
    let depth = textureLoad(resolved_depth, depth_pixel, 0);
    let near_color = vec3<f32>(1.0, 0.16, 0.02);
    let far_color = vec3<f32>(0.02, 0.15, 0.75);
    return vec4<f32>(select(far_color, near_color, depth < 0.5), 1.0);
}
