struct Camera {
    view_projection: mat4x4<f32>,
};

@group(0) @binding(0)
var<uniform> camera: Camera;

struct ShadowData {
    light_view_projection: mat4x4<f32>,
    settings: vec4<u32>,
};

@group(2) @binding(0)
var shadow_map: texture_depth_2d;

@group(2) @binding(1)
var shadow_sampler: sampler;

@group(2) @binding(2)
var<uniform> shadow_data: ShadowData;

struct InstanceInput {
    @location(0) position_size: vec4<f32>,
    @location(1) direction_size: vec4<f32>,
    @location(2) color_cell: vec4<f32>,
    @location(3) normal_height: vec4<f32>,
    @location(4) secondary_color: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) color: vec3<f32>,
    @location(1) brush_uv: vec2<f32>,
    @location(2) secondary_color: vec3<f32>,
    @location(3) shadow_position: vec4<f32>,
};

@group(1) @binding(0)
var brush_texture: texture_2d<f32>;

@group(1) @binding(1)
var brush_sampler: sampler;

const CORNERS: array<vec2<f32>, 6> = array<vec2<f32>, 6>(
    vec2<f32>(-1.0, -1.0),
    vec2<f32>(1.0, -1.0),
    vec2<f32>(1.0, 1.0),
    vec2<f32>(-1.0, -1.0),
    vec2<f32>(1.0, 1.0),
    vec2<f32>(-1.0, 1.0),
);

@vertex
fn vs_main(
    @builtin(vertex_index) vertex_index: u32,
    instance: InstanceInput,
) -> VertexOutput {
    let corner = CORNERS[vertex_index];
    let normal = normalize(instance.normal_height.xyz);
    let direction = normalize(instance.direction_size.xyz);
    let side = normalize(cross(direction, normal));
    let local_uv = corner * 0.5 + vec2<f32>(0.5);
    let cell_y = floor(instance.color_cell.w / 4.0);
    let cell_x = instance.color_cell.w - cell_y * 4.0;
    let position = instance.position_size.xyz
        + side * corner.x * instance.position_size.w
        + direction * corner.y * instance.direction_size.w
        + instance.normal_height.xyz * instance.normal_height.w;

    var output: VertexOutput;
    output.clip_position = camera.view_projection * vec4<f32>(position, 1.0);
    output.color = instance.color_cell.rgb;
    output.brush_uv = (vec2<f32>(cell_x, cell_y) + local_uv * 0.96 + vec2<f32>(0.02)) / vec2<f32>(4.0, 2.0);
    output.secondary_color = instance.secondary_color.rgb;
    output.shadow_position = shadow_data.light_view_projection * vec4<f32>(position, 1.0);
    return output;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let brush = textureSample(brush_texture, brush_sampler, input.brush_uv);
    if (brush.g < 0.04) {
        discard;
    }
    let paint = mix(input.color, input.secondary_color, brush.b) * (0.78 + brush.b * 0.22);
    let shadow = shadow_visibility(input.shadow_position);
    let shadow_amount = (1.0 - shadow) * (0.78 + brush.b * 0.22);
    let cool_shadow = paint * vec3<f32>(0.38, 0.48, 0.70);
    let shaded_paint = mix(paint, cool_shadow, shadow_amount);
    return vec4<f32>(shaded_paint, brush.g * 0.96);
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

    let expansion = vec2<f32>(0.028, 0.028);
    var shadow_hits = 0.0;
    if (shadow_sample_is_occluded(ndc, uv)) {
        shadow_hits += 1.0;
    }
    if (shadow_sample_is_occluded(ndc, uv + vec2<f32>(expansion.x, 0.0))) {
        shadow_hits += 1.0;
    }
    if (shadow_sample_is_occluded(ndc, uv - vec2<f32>(expansion.x, 0.0))) {
        shadow_hits += 1.0;
    }
    if (shadow_sample_is_occluded(ndc, uv + vec2<f32>(0.0, expansion.y))) {
        shadow_hits += 1.0;
    }
    if (shadow_sample_is_occluded(ndc, uv - vec2<f32>(0.0, expansion.y))) {
        shadow_hits += 1.0;
    }
    return 1.0 - (shadow_hits / 5.0) * 0.62;
}

fn shadow_sample_is_occluded(ndc: vec3<f32>, uv: vec2<f32>) -> bool {
    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0) {
        return false;
    }
    let stored_depth = textureSample(shadow_map, shadow_sampler, uv);
    return ndc.z - 0.003 > stored_depth;
}
