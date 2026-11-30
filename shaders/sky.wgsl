struct SkySettings {
    inverse_view_projection: mat4x4<f32>,
    camera_position: vec4<f32>,
    top_color: vec4<f32>,
    horizon_color: vec4<f32>,
    sun: vec4<f32>,
    haze: vec4<f32>,
    haze_sun: vec4<f32>,
    haze_params: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> settings: SkySettings;

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

const POSITIONS: array<vec2<f32>, 3> = array<vec2<f32>, 3>(
    vec2<f32>(-1.0, -1.0),
    vec2<f32>(3.0, -1.0),
    vec2<f32>(-1.0, 3.0),
);

@vertex
fn vs_main(@builtin(vertex_index) vertex_index: u32) -> VertexOutput {
    let position = POSITIONS[vertex_index];
    var output: VertexOutput;
    output.clip_position = vec4<f32>(position, 0.0, 1.0);
    output.uv = vec2<f32>(position.x * 0.5 + 0.5, 0.5 - position.y * 0.5);
    return output;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let clip = vec4<f32>(input.uv * 2.0 - vec2<f32>(1.0), 1.0, 1.0);
    let world_h = settings.inverse_view_projection * clip;
    let world = world_h.xyz / max(world_h.w, 0.0001);
    let camera_clip = vec4<f32>(input.uv * 2.0 - vec2<f32>(1.0), 0.0, 1.0);
    let camera_h = settings.inverse_view_projection * camera_clip;
    let camera_point = camera_h.xyz / max(camera_h.w, 0.0001);
    let ray = normalize(world - camera_point);

    let sun_direction = normalize(settings.sun.xyz);
    let sun_dot = max(dot(ray, sun_direction), 0.0);
    let haze_air = mix(settings.haze.rgb, settings.haze_sun.rgb, sun_dot * sun_dot)
        + vec3<f32>(settings.haze_sun.w, settings.haze_sun.w * 0.8,
            settings.haze_sun.w * 0.2)
            * pow(sun_dot, 12.0);
    let air = mix(settings.horizon_color.rgb, haze_air, settings.haze_params.w);
    let low = mix(air, settings.horizon_color.rgb, smoothstep(0.0, 0.35, ray.y))
        + vec3<f32>(1.0, 0.89, 0.62) * pow(sun_dot, 18.0) * 0.12;
    let high = mix(
        settings.top_color.rgb,
        vec3<f32>(0.80, 0.84, 0.82),
        sun_dot * sun_dot,
    );
    var color = mix(low, high, smoothstep(0.0, 0.75, ray.y));
    color = mix(color, vec3<f32>(1.0, 0.95, 0.78), pow(sun_dot, 24.0) * 0.9 * settings.sun.w);

    // A cheap painted-distance underpainting keeps the lower sky from reading
    // as an empty cut behind the last tree row. It is deliberately bounded to
    // the haze-enabled Autumn contract; a future Night scene can disable it
    // together with aerial perspective.
    let horizon_direction = normalize(ray.xz + vec2<f32>(0.0001, 0.0002));
    let horizon_phase = dot(
        horizon_direction,
        vec2<f32>(17.0, 53.0),
    ) + dot(settings.camera_position.xz, vec2<f32>(0.013, 0.009));
    let broad_ridge = 0.5 + 0.5 * sin(horizon_phase * 3.1);
    let fine_ridge = fract(sin(horizon_phase * 17.7) * 43758.5453);
    let ridge_height = 0.035 + broad_ridge * 0.065 + fine_ridge * 0.028;
    let horizon_window = smoothstep(-0.28, 0.03, ray.y)
        * (1.0 - smoothstep(0.18, 0.42, ray.y));
    let forest_silhouette =
        (1.0 - smoothstep(ridge_height, ridge_height + 0.035, ray.y))
            * horizon_window
            * settings.haze_params.w;
    let forest_tint = mix(
        haze_air,
        vec3<f32>(0.22, 0.27, 0.19),
        0.34 + broad_ridge * 0.12,
    );
    color = mix(color, forest_tint, forest_silhouette * 0.62);
    let ground_band = smoothstep(-0.30, -0.02, ray.y)
        * (1.0 - smoothstep(-0.02, 0.10, ray.y))
        * settings.haze_params.w;
    color = mix(
        color,
        mix(haze_air, vec3<f32>(0.29, 0.30, 0.23), 0.24),
        ground_band * 0.24,
    );

    let stroke_direction = ray.x * 4.5 + ray.z * 2.0;
    let broad_stroke = 0.5 + 0.5 * sin(stroke_direction + sin(ray.y * 15.0) * 0.8);
    let broken_stroke = 0.5 + 0.5 * sin(ray.z * 8.0 + ray.x * 1.7);
    let stroke_mask = smoothstep(-0.02, 0.58, ray.y)
        * (1.0 - smoothstep(0.62, 0.96, ray.y));
    let stroke_mix = (broad_stroke * 0.68 + broken_stroke * 0.32) * stroke_mask;
    color = mix(color, color * (0.93 + stroke_mix * 0.12), stroke_mask * 0.34);

    let painterly_variation =
        sin(dot(ray.xz, vec2<f32>(19.0, 27.0)) + ray.y * 13.0) * 0.006;
    color += vec3<f32>(painterly_variation);
    return vec4<f32>(max(color, vec3<f32>(0.0)), 1.0);
}
