struct FinishSettings {
    inverse_view_projection: mat4x4<f32>,
    world_light_view_projection: mat4x4<f32>,
    figure_light_view_projection: mat4x4<f32>,
    camera_position: vec4<f32>,
    sun_direction: vec4<f32>,
    values: vec4<u32>,
    parameters: vec4<f32>,
};

@group(0) @binding(0)
var scene_color: texture_2d<f32>;

@group(0) @binding(1)
var scene_sampler: sampler;

@group(0) @binding(2)
var<uniform> settings: FinishSettings;

@group(0) @binding(3)
var scene_depth: texture_depth_2d;

@group(0) @binding(4)
var world_shadow_depth: texture_depth_2d;

@group(0) @binding(5)
var figure_shadow_depth: texture_depth_2d;

@group(0) @binding(6)
var noise_texture: texture_2d<f32>;

@group(0) @binding(7)
var noise_sampler: sampler;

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
    let scene = textureSample(scene_color, scene_sampler, input.uv);
    let size = vec2<f32>(textureDimensions(scene_color));
    let depth_size = vec2<i32>(textureDimensions(scene_depth));
    let depth_pixel = min(
        vec2<i32>(input.uv * size),
        depth_size - vec2<i32>(1),
    );
    let depth = textureLoad(scene_depth, depth_pixel, 0);
    let clip_position = vec4<f32>(
        input.uv * 2.0 - vec2<f32>(1.0),
        depth,
        1.0,
    );
    let world_h = settings.inverse_view_projection * clip_position;
    let world = world_h.xyz / max(world_h.w, 0.0001);

    if (settings.values.z == 1u) {
        let shadow_size = vec2<i32>(textureDimensions(world_shadow_depth));
        let shadow_pixel = min(
            vec2<i32>(input.uv * vec2<f32>(shadow_size)),
            shadow_size - vec2<i32>(1),
        );
        let shadow_depth = textureLoad(world_shadow_depth, shadow_pixel, 0);
        if (shadow_depth >= 0.9999) {
            return vec4<f32>(vec3<f32>(0.025), 1.0);
        }
        return vec4<f32>(vec3<f32>(1.0 - shadow_depth), 1.0);
    }

    if (settings.values.y == 1u) {
        if (depth >= 0.9999) {
            return vec4<f32>(vec3<f32>(0.025), 1.0);
        }
        let world_color = fract(
            world * vec3<f32>(0.025, 0.12, 0.025) + vec3<f32>(0.5),
        );
        let depth_signal = clamp((1.0 - depth) * 40.0, 0.0, 1.0);
        return vec4<f32>(
            mix(vec3<f32>(depth_signal, 1.0 - depth_signal, depth_signal), world_color, 0.55),
            1.0,
        );
    }

    if (settings.values.x == 0u) {
        return scene;
    }

    var color = scene.rgb;

    // Reference `src/oilpaint/finish.js`: integrate lit air along the view ray.
    if (settings.values.w == 1u) {
        var ray = world - settings.camera_position.xyz;
        let far = length(ray);
        ray /= max(far, 0.0001);
        let reach = min(far, 85.0);
        let jitter = fract(
            52.9829189
                * fract(dot(input.clip_position.xy, vec2<f32>(0.06711056, 0.00583715))),
        );
        let steps = max(u32(settings.parameters.w), 1u);
        var lit = 0.0;
        var weight = 0.0;
        for (var index = 0u; index < steps; index += 1u) {
            let t = (f32(index) + jitter) / f32(steps);
            let sample_weight = exp(-t * reach * 0.022);
            let sample_world = settings.camera_position.xyz + ray * (t * reach);
            lit += sun_at(sample_world) * sample_weight;
            weight += sample_weight;
        }
        lit /= max(weight, 0.001);
        let sun_direction = normalize(settings.sun_direction.xyz);
        let sunward = max(dot(ray, sun_direction), 0.0);
        let thickness = 1.0 - exp(-reach * 0.03);
        let streak_uv = vec2<f32>(
            dot(world.xz, vec2<f32>(sun_direction.z, -sun_direction.x)) * 0.11,
            world.y * 0.02,
        );
        let streak = 0.75 + 0.5 * textureSample(noise_texture, noise_sampler, streak_uv).g;
        let glow = vec3<f32>(1.0, 0.86, 0.56) * (0.16 + 0.95 * pow(sunward, 2.5));
        color += glow * (lit - 0.34) * thickness * streak * 0.8;
    }

    let pixel = input.uv * size;
    let weave = canvas_weave(pixel);
    let dx = canvas_weave(pixel + vec2<f32>(1.0, 0.0)) - weave;
    let dy = canvas_weave(pixel + vec2<f32>(0.0, 1.0)) - weave;
    color *= 1.0 + (0.6 * dx - 0.8 * dy) * 0.035 + weave * 0.012;

    let over = max(color - vec3<f32>(0.8), vec3<f32>(0.0));
    color = min(color, vec3<f32>(0.8)) + over / (vec3<f32>(1.0) + over * 5.0);
    color = mix(color, color * color * (vec3<f32>(3.0) - 2.0 * color), 0.22);
    return vec4<f32>(color, scene.a);
}

fn sun_at(world: vec3<f32>) -> f32 {
    let world_sun = world_shadow_visibility(world);
    let figure_sun = figure_shadow_visibility(world);
    return min(world_sun, figure_sun);
}

fn world_shadow_visibility(world: vec3<f32>) -> f32 {
    let noise_lit = smoothstep(
        0.56,
        0.62,
        textureSample(noise_texture, noise_sampler, world.xz / 29.0).r,
    );
    if (settings.parameters.z <= 0.5) {
        return noise_lit;
    }

    let light_h = settings.world_light_view_projection * vec4<f32>(world, 1.0);
    if (light_h.w <= 0.0) {
        return noise_lit;
    }
    let ndc = light_h.xyz / light_h.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    if (
        uv.x <= 0.0
            || uv.x >= 1.0
            || uv.y <= 0.0
            || uv.y >= 1.0
            || ndc.z < 0.0
            || ndc.z >= 1.0
    ) {
        return noise_lit;
    }

    let size = vec2<i32>(textureDimensions(world_shadow_depth));
    let pixel = clamp(
        vec2<i32>(uv * vec2<f32>(size)),
        vec2<i32>(0),
        size - vec2<i32>(1),
    );
    let stored_depth = textureLoad(world_shadow_depth, pixel, 0);
    return select(0.0, 1.0, ndc.z - settings.parameters.x <= stored_depth);
}

fn figure_shadow_visibility(world: vec3<f32>) -> f32 {
    if (settings.parameters.z <= 0.5) {
        return 1.0;
    }
    let light_h = settings.figure_light_view_projection * vec4<f32>(world, 1.0);
    if (light_h.w <= 0.0) {
        return 1.0;
    }
    let ndc = light_h.xyz / light_h.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    if (
        uv.x <= 0.0
            || uv.x >= 1.0
            || uv.y <= 0.0
            || uv.y >= 1.0
            || ndc.z < 0.0
            || ndc.z >= 1.0
    ) {
        return 1.0;
    }

    let e = 0.013;
    var visibility = figure_shadow_sample(ndc, uv) * 0.28;
    visibility += figure_shadow_sample(ndc, uv + vec2<f32>(e, e * 0.4)) * 0.18;
    visibility += figure_shadow_sample(ndc, uv + vec2<f32>(-e * 0.4, e)) * 0.18;
    visibility += figure_shadow_sample(ndc, uv + vec2<f32>(-e, -e * 0.4)) * 0.18;
    visibility += figure_shadow_sample(ndc, uv + vec2<f32>(e * 0.4, -e)) * 0.18;
    return visibility;
}

fn figure_shadow_sample(ndc: vec3<f32>, uv: vec2<f32>) -> f32 {
    if (
        uv.x <= 0.0
            || uv.x >= 1.0
            || uv.y <= 0.0
            || uv.y >= 1.0
            || ndc.z < 0.0
            || ndc.z >= 1.0
    ) {
        return 1.0;
    }

    let size = vec2<i32>(textureDimensions(figure_shadow_depth));
    let pixel = clamp(
        vec2<i32>(uv * vec2<f32>(size)),
        vec2<i32>(0),
        size - vec2<i32>(1),
    );
    let stored_depth = textureLoad(figure_shadow_depth, pixel, 0);
    return select(0.0, 1.0, ndc.z - settings.parameters.y <= stored_depth);
}

fn canvas_weave(pixel: vec2<f32>) -> f32 {
    let q = pixel / 7.0;
    let variation = 0.5 + 0.5 * sin(dot(pixel, vec2<f32>(0.017, 0.013)));
    let warp = sin(q.x * 3.14159);
    let weft = sin(q.y * 3.14159 + sin(q.x * 0.7) * 0.12);
    return warp * weft * (0.35 + 0.65 * variation);
}
