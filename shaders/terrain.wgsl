struct Camera {
    view_projection: mat4x4<f32>,
};

@group(0) @binding(0)
var<uniform> camera: Camera;

struct ShadowData {
    light_view_projection: mat4x4<f32>,
    settings: vec4<u32>,
};

@group(1) @binding(0)
var shadow_map: texture_depth_2d;

@group(1) @binding(1)
var shadow_sampler: sampler;

@group(1) @binding(2)
var<uniform> shadow_data: ShadowData;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) color: vec3<f32>,
    @location(2) shadow_position: vec4<f32>,
};

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    output.clip_position = camera.view_projection * vec4<f32>(input.position, 1.0);
    output.normal = input.normal;
    output.color = input.color;
    output.shadow_position = shadow_data.light_view_projection * vec4<f32>(input.position, 1.0);
    return output;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let normal = normalize(input.normal);
    let light_direction = normalize(vec3<f32>(-0.35, 0.82, 0.42));
    let diffuse = max(dot(normal, light_direction), 0.0);
    let fill = 0.18 + normal.y * 0.14;
    let shadow = shadow_visibility(input.shadow_position);
    let shaded = input.color * (fill + diffuse * 0.72) * shadow;
    return vec4<f32>(shaded, 1.0);
}

fn shadow_visibility(light_position: vec4<f32>) -> f32 {
    if (shadow_data.settings.x == 0u || light_position.w <= 0.0) {
        return 1.0;
    }

    let ndc = light_position.xyz / light_position.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0) {
        return 1.0;
    }

    let stored_depth = textureSample(shadow_map, shadow_sampler, uv);
    return select(0.38, 1.0, ndc.z - 0.003 <= stored_depth);
}
