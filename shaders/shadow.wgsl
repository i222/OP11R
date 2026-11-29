struct ShadowCamera {
    light_view_projection: mat4x4<f32>,
    settings: vec4<u32>,
};

@group(0) @binding(0)
var<uniform> shadow_camera: ShadowCamera;

struct VertexInput {
    @location(0) position: vec3<f32>,
};

@vertex
fn vs_main(input: VertexInput) -> @builtin(position) vec4<f32> {
    return shadow_camera.light_view_projection * vec4<f32>(input.position, 1.0);
}
