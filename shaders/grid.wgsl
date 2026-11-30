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

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) color: vec3<f32>,
    @location(2) alpha: f32,
    @location(3) normal: vec3<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) color: vec3<f32>,
    @location(1) alpha: f32,
    @location(2) world_position: vec3<f32>,
    @location(3) normal: vec3<f32>,
};

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    output.clip_position = camera.view_projection * vec4<f32>(input.position, 1.0);
    output.color = input.color;
    output.alpha = input.alpha;
    output.world_position = input.position;
    output.normal = normalize(input.normal);
    return output;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    if (input.alpha < 0.01) {
        discard;
    }
    let normal = normalize(input.normal);
    let default_mesh_normal = step(0.999, normal.y);
    let sun_direction = normalize(camera.world.sun.xyz);
    let lit = clamp(dot(normal, sun_direction) * 1.15 + 0.22, 0.0, 1.0);
    let grain = 0.5
        + 0.5
            * sin(
                input.world_position.y * 1.73
                    + input.world_position.x * 0.61
                    + input.world_position.z * 0.37,
            );
    var bark = input.color * (0.70 + grain * 0.28) * (0.72 + lit * 0.42);
    let foot = exp(-max(input.world_position.y - camera.world.focus.y, 0.0) * 0.18);
    bark += vec3<f32>(0.045, 0.018, 0.002) * (1.0 - lit) * foot;
    let painted_color = mix(bark, input.color, default_mesh_normal);
    return vec4<f32>(hazed(painted_color, input.world_position), input.alpha);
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
