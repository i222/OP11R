struct Camera {
    view_projection: mat4x4<f32>,
};

@group(0) @binding(0)
var<uniform> camera: Camera;

struct VertexInput {
    @location(0) unit_position: vec3<f32>,
    @location(1) center: vec3<f32>,
    @location(2) radii: vec3<f32>,
};

@vertex
fn vs_main(input: VertexInput) -> @builtin(position) vec4<f32> {
    let world_position = input.center + input.unit_position * input.radii;
    return camera.view_projection * vec4<f32>(world_position, 1.0);
}
