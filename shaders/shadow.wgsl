struct ShadowCamera {
    light_view_projection: mat4x4<f32>,
    settings: vec4<u32>,
};

@group(0) @binding(0)
var<uniform> shadow_camera: ShadowCamera;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(2) alpha: f32,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) alpha: f32,
};

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    output.clip_position =
        shadow_camera.light_view_projection * vec4<f32>(input.position, 1.0);
    output.alpha = input.alpha;
    return output;
}

@fragment
fn fs_main(input: VertexOutput) {
    if (input.alpha < 0.01) {
        discard;
    }
}
