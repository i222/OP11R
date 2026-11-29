struct SkySettings {
    inverse_view_projection: mat4x4<f32>,
    top_color: vec4<f32>,
    horizon_color: vec4<f32>,
    sun: vec4<f32>,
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
    let low = mix(
        settings.horizon_color.rgb,
        vec3<f32>(1.0, 0.89, 0.62),
        sun_dot * sun_dot,
    ) + vec3<f32>(0.10, 0.08, 0.02) * pow(sun_dot, 12.0);
    let high = mix(
        settings.top_color.rgb,
        vec3<f32>(0.80, 0.84, 0.82),
        sun_dot * sun_dot,
    );
    var color = mix(low, high, smoothstep(0.0, 0.75, ray.y));
    color = mix(color, vec3<f32>(1.0, 0.95, 0.78), pow(sun_dot, 24.0) * 0.9 * settings.sun.w);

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
