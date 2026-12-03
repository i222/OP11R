struct SkySettings {
    inverse_view_projection: mat4x4<f32>,
    view_projection: mat4x4<f32>,
    camera_position: vec4<f32>,
    camera_right: vec4<f32>,
    camera_up: vec4<f32>,
    viewport: vec4<f32>,
    projection: vec4<f32>,
    top_color: vec4<f32>,
    horizon_color: vec4<f32>,
    sun: vec4<f32>,
    haze: vec4<f32>,
    haze_sun: vec4<f32>,
    haze_params: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> settings: SkySettings;

@group(1) @binding(0)
var brush_texture: texture_2d<f32>;

@group(1) @binding(1)
var brush_sampler: sampler;

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

struct SkyStrokeOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) color: vec3<f32>,
    @location(1) secondary_color: vec3<f32>,
    @location(2) brush_uv: vec2<f32>,
    @location(3) brush_axis: vec4<f32>,
};

const POSITIONS: array<vec2<f32>, 3> = array<vec2<f32>, 3>(
    vec2<f32>(-1.0, -1.0),
    vec2<f32>(3.0, -1.0),
    vec2<f32>(-1.0, 3.0),
);

const SKY_STROKE_CORNERS: array<vec2<f32>, 6> = array<vec2<f32>, 6>(
    vec2<f32>(-1.0, -1.0),
    vec2<f32>(1.0, -1.0),
    vec2<f32>(1.0, 1.0),
    vec2<f32>(-1.0, -1.0),
    vec2<f32>(1.0, 1.0),
    vec2<f32>(-1.0, 1.0),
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

fn sky_hash4(value: f32) -> vec4<f32> {
    var q = fract(
        vec4<f32>(value) * vec4<f32>(0.1031, 0.1030, 0.0973, 0.1099),
    );
    q += vec4<f32>(dot(q, q.wzxy + vec4<f32>(33.33)));
    return fract((q.xxyz + q.yzzw) * q.zywx);
}

fn sky_air_colour(direction: vec3<f32>) -> vec3<f32> {
    let sunward = max(dot(direction, normalize(settings.sun.xyz)), 0.0);
    let air = mix(settings.haze.rgb, settings.haze_sun.rgb, sunward * sunward);
    return air
        + vec3<f32>(
            settings.haze_sun.w,
            settings.haze_sun.w * 0.8,
            settings.haze_sun.w * 0.2,
        ) * pow(sunward, 12.0);
}

fn sky_colour(direction: vec3<f32>) -> vec3<f32> {
    let sunward = max(dot(direction, normalize(settings.sun.xyz)), 0.0);
    let low = sky_air_colour(direction);
    let high = mix(
        settings.top_color.rgb,
        vec3<f32>(0.80, 0.84, 0.82),
        sunward * sunward,
    );
    let colour = mix(low, high, smoothstep(0.0, 0.75, direction.y));
    return mix(
        colour,
        vec3<f32>(1.0, 0.95, 0.78),
        pow(sunward, 24.0) * 0.9,
    );
}

fn sky_jitter(colour: vec3<f32>, random: vec3<f32>, amount: f32) -> vec3<f32> {
    let angle = (random.y - 0.5) * 0.9 * amount;
    let axis = vec3<f32>(0.57735);
    let cosine = cos(angle);
    let sine = sin(angle);
    var result = colour * cosine
        + cross(axis, colour) * sine
        + axis * dot(axis, colour) * (1.0 - cosine);
    let grey = dot(result, vec3<f32>(0.3, 0.59, 0.11));
    result = mix(
        vec3<f32>(grey),
        result,
        1.0 + (random.z - 0.5) * 0.7 * amount,
    );
    return max(
        result * (1.0 + (random.x - 0.5) * 0.5 * amount),
        vec3<f32>(0.0),
    );
}

@vertex
fn vs_stroke(
    @builtin(vertex_index) vertex_index: u32,
    @location(0) direction_seed: vec4<f32>,
) -> SkyStrokeOutput {
    let corner = SKY_STROKE_CORNERS[vertex_index];
    let seed = direction_seed.w;
    let random = sky_hash4(seed);
    let view_direction = normalize(direction_seed.xyz);
    let level = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), view_direction));
    let ring = normalize(
        cross(normalize(settings.sun.xyz), view_direction) + vec3<f32>(0.0001),
    );
    let direction = normalize(
        mix(level, ring, 0.45) + vec3<f32>(0.0, (random.x - 0.5) * 0.5, 0.0),
    );

    let projected_direction = vec2<f32>(
        dot(direction, settings.camera_right.xyz),
        dot(direction, settings.camera_up.xyz),
    );
    let flatness = length(projected_direction);
    let random_angle = random.x * 6.28318530718;
    let random_direction = vec2<f32>(cos(random_angle), sin(random_angle));
    let screen_direction = normalize(
        mix(
            random_direction,
            projected_direction / max(flatness, 0.0001),
            smoothstep(0.08, 0.4, flatness),
        ),
    );
    let across = vec2<f32>(screen_direction.y, -screen_direction.x);
    let across_world =
        settings.camera_right.xyz * across.x + settings.camera_up.xyz * across.y;
    let along_world = settings.camera_right.xyz * screen_direction.x
        + settings.camera_up.xyz * screen_direction.y;

    let stroke_size = vec2<f32>(46.0 + 40.0 * random.y, 150.0 + 130.0 * random.z);
    let pixel_extent = 800.0 * settings.projection.x;
    let half_size = clamp(
        stroke_size,
        vec2<f32>(10.0, 20.0) * pixel_extent,
        vec2<f32>(900.0, 1800.0) * pixel_extent,
    ) * 0.5;
    let world_position = settings.camera_position.xyz + view_direction * 800.0;
    let position = world_position
        + across_world * (corner.x * half_size.x)
        + along_world * (corner.y * half_size.y);

    let brush_random = sky_hash4(seed * 1.37 + 5.1);
    let cell = floor(brush_random.z * 8.0 * 0.999);
    let cell_y = floor(cell / 4.0);
    let cell_x = cell - cell_y * 4.0;
    let flip = select(1.0, -1.0, brush_random.w > 0.5);
    let brush_corner = vec2<f32>(corner.x * flip, corner.y) * 0.5 + vec2<f32>(0.5);
    let brush_uv =
        (vec2<f32>(cell_x, cell_y) + brush_corner * 0.96 + vec2<f32>(0.02))
            / vec2<f32>(4.0, 2.0);

    var output: SkyStrokeOutput;
    output.clip_position = settings.view_projection * vec4<f32>(position, 1.0);
    output.color = sky_jitter(sky_colour(view_direction), random.yzw, 0.22);
    output.secondary_color =
        sky_jitter(sky_colour(view_direction) * 1.05, random.wxy, 0.3);
    output.brush_uv = brush_uv;
    output.brush_axis = vec4<f32>(across, screen_direction);
    return output;
}

@fragment
fn fs_stroke(input: SkyStrokeOutput) -> @location(0) vec4<f32> {
    let brush = textureSample(brush_texture, brush_sampler, input.brush_uv);
    if (brush.g < 0.3) {
        discard;
    }

    let texel = vec2<f32>(1.5 / 512.0, 1.5 / 512.0);
    let height_dx =
        textureSample(brush_texture, brush_sampler, input.brush_uv + vec2<f32>(texel.x, 0.0)).r
            - textureSample(brush_texture, brush_sampler, input.brush_uv - vec2<f32>(texel.x, 0.0))
                .r;
    let height_dy =
        textureSample(brush_texture, brush_sampler, input.brush_uv + vec2<f32>(0.0, texel.y)).r
            - textureSample(brush_texture, brush_sampler, input.brush_uv - vec2<f32>(0.0, texel.y))
                .r;
    let gradient = input.brush_axis.xy * height_dx + input.brush_axis.zw * height_dy;
    let rake = 0.5 * gradient.x - 0.7 * gradient.y;
    var paint = mix(input.color, input.secondary_color, smoothstep(0.52, 0.78, brush.b));
    paint *= mix(0.95, 1.04, brush.r);
    paint *= 1.0 + rake * 1.25;
    paint += vec3<f32>(1.0, 0.97, 0.9) * pow(max(rake, 0.0), 2.0) * 1.2;
    return vec4<f32>(paint, smoothstep(0.3, 0.62, brush.g));
}
