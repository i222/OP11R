struct WorldRenderFrame {
    time_dt_wind: vec4<f32>,
    sun: vec4<f32>,
    bounds: vec4<f32>,
    haze: vec4<f32>,
    haze_sun: vec4<f32>,
    focus: vec4<f32>,
    haze_params: vec4<f32>,
};

struct Camera {
    view_projection: mat4x4<f32>,
    world: WorldRenderFrame,
    camera_position: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> camera: Camera;

struct ShadowData {
    world_light_view_projection: mat4x4<f32>,
    figure_light_view_projection: mat4x4<f32>,
    settings: vec4<u32>,
    parameters: vec4<f32>,
};

@group(1) @binding(0)
var shadow_map: texture_depth_2d;

@group(1) @binding(1)
var shadow_sampler: sampler;

@group(1) @binding(2)
var<uniform> shadow_data: ShadowData;

@group(2) @binding(0)
var surface_classification: texture_2d<f32>;

@group(2) @binding(1)
var surface_classification_sampler: sampler;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    @location(3) surface_uv: vec2<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) color: vec3<f32>,
    @location(2) shadow_position: vec4<f32>,
    @location(3) surface_uv: vec2<f32>,
    @location(4) world_position: vec3<f32>,
};

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    output.clip_position = camera.view_projection * vec4<f32>(input.position, 1.0);
    output.normal = input.normal;
    output.color = input.color;
    output.shadow_position =
        shadow_data.world_light_view_projection * vec4<f32>(input.position, 1.0);
    output.surface_uv = input.surface_uv;
    output.world_position = input.position;
    return output;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let normal = normalize(input.normal);
    let light_direction = normalize(camera.world.sun.xyz);
    let diffuse = max(dot(normal, light_direction), 0.0) * camera.world.sun.w;
    let fill = 0.18 + normal.y * 0.14;
    let shadow = shadow_visibility(input.shadow_position);
    let classification = textureSample(
        surface_classification,
        surface_classification_sampler,
        input.surface_uv,
    );
    let map_valid = select(1.0, classification.a, classification.a < 0.5);
    let shaded = input.color * (fill + diffuse * 0.72) * shadow * map_valid;
    return vec4<f32>(hazed(shaded, input.world_position), 1.0);
}

fn air_colour(direction: vec3<f32>) -> vec3<f32> {
    let sun_direction = normalize(camera.world.sun.xyz);
    let sunward = max(dot(direction, sun_direction), 0.0);
    let air = mix(camera.world.haze.rgb, camera.world.haze_sun.rgb, sunward * sunward);
    return air
        + vec3<f32>(camera.world.haze_sun.w, camera.world.haze_sun.w * 0.8,
            camera.world.haze_sun.w * 0.2)
            * pow(sunward, 12.0);
}

fn mist_between(world_position: vec3<f32>) -> f32 {
    let view_delta = world_position - camera.camera_position.xyz;
    let view_distance = length(view_delta);
    let direction = view_delta / max(view_distance, 0.0001);
    let sunward = max(dot(direction, normalize(camera.world.sun.xyz)), 0.0);
    let up = clamp(
        (0.5 * (world_position.y + camera.camera_position.y) - camera.world.focus.y - 2.0) / 22.0,
        0.0,
        1.0,
    );
    let distance_after_haze_start = max(view_distance - camera.world.haze_params.x, 0.0);
    return 1.0
        - exp(
            -distance_after_haze_start
                * camera.world.haze.w
                * camera.world.haze_params.w
                * mix(1.2, 0.4, up)
                * (1.0 + 0.7 * sunward * sunward),
        );
}

fn hazed(color: vec3<f32>, world_position: vec3<f32>) -> vec3<f32> {
    let view_delta = world_position - camera.camera_position.xyz;
    return mix(
        color,
        air_colour(normalize(view_delta)),
        mist_between(world_position),
    );
}

fn shadow_visibility(light_position: vec4<f32>) -> f32 {
    if (shadow_data.settings.x == 0u || light_position.w <= 0.0) {
        return 1.0;
    }

    let ndc = light_position.xyz / light_position.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0 || ndc.z < 0.0 || ndc.z > 1.0) {
        return 1.0;
    }

    let stored_depth = textureSample(shadow_map, shadow_sampler, uv);
    return select(0.38, 1.0, ndc.z - shadow_data.parameters.x <= stored_depth);
}
