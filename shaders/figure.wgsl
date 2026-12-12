// The wanderer's painted body, hat and cloak: the reference's `paint()` shader from `src/figure/figure.js`.
//
// Each triangle picks the light, half-tone and shade of its palette slot (or of the lower slot below its split),
// mixes them by how lit its spot is, and adds the ground's warm bounce, the sky's cool light in shade and the brush
// grain. The shared world shade map and the wanderer's soft self-shadow feed the reference `sunAt` term. Back faces
// are darkened. The lantern term is zero in the Autumn scene and is not ported.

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

// Slot k's light, half-tone and shade are colours 3k, 3k + 1 and 3k + 2 of `colours`.
struct FigurePalettes {
    sun: vec4<f32>,
    bounce: vec4<f32>,
    colours: array<vec4<f32>, 24>,
};

@group(1) @binding(0)
var<uniform> palettes: FigurePalettes;

@group(1) @binding(1)
var grain_texture: texture_2d<f32>;

@group(1) @binding(2)
var grain_sampler: sampler;

struct ShadowData {
    world_light_view_projection: mat4x4<f32>,
    figure_light_view_projection: mat4x4<f32>,
    settings: vec4<u32>,
    parameters: vec4<f32>,
};

@group(2) @binding(0)
var shadow_map: texture_depth_2d;

@group(2) @binding(1)
var shadow_sampler: sampler;

@group(2) @binding(2)
var<uniform> shadow_data: ShadowData;

@group(2) @binding(3)
var figure_shadow_map: texture_depth_2d;

const FIGURE_SHADOW_BIAS: f32 = 0.004;
const FIGURE_SHADOW_FILTER_RADIUS: f32 = 0.013;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(3) bind: vec3<f32>,
    @location(4) palette: u32,
    @location(5) lower: u32,
    @location(6) split: f32,
    @location(7) grain: f32,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) bind: vec3<f32>,
    @location(3) @interpolate(flat) palette: u32,
    @location(4) @interpolate(flat) lower: u32,
    @location(5) @interpolate(flat) split: f32,
    @location(6) @interpolate(flat) grain: f32,
};

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    output.clip_position = camera.view_projection * vec4<f32>(input.position, 1.0);
    output.world_position = input.position;
    output.normal = input.normal;
    output.bind = input.bind;
    output.palette = input.palette;
    output.lower = input.lower;
    output.split = input.split;
    output.grain = input.grain;
    return output;
}

// The painter's three mixes: `lit` says how far into the light a spot is, and `r` moves the edges so that one zone
// breaks into the next stroke by stroke.
fn paint3(light: vec3<f32>, half_tone: vec3<f32>, shade: vec3<f32>, lit: f32, r: f32) -> vec3<f32> {
    let x = lit + (r - 0.5) * 0.2;
    let mixed = mix(shade, half_tone, smoothstep(0.24, 0.36, x));
    return mix(mixed, light, smoothstep(0.56, 0.7, x));
}

@fragment
fn fs_main(input: VertexOutput, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    // Both grain samples are taken before any branch, as the reference takes them: they read the sheet at the
    // bind-pose point, so the grain stays on the surface as the wanderer moves.
    let n = textureSample(grain_texture, grain_sampler, input.bind.xy * input.grain + input.bind.z * 1.7).r;
    let m = textureSample(grain_texture, grain_sampler, input.bind.yx * input.grain * 0.31 + vec2<f32>(0.4)).g;

    var normal = normalize(input.normal);
    if (!front) {
        normal = -normal;
    }
    let lit = sun_at(input.world_position + normal * 0.08)
        * clamp(dot(normal, normalize(palettes.sun.xyz)) * 0.85 + 0.42, 0.0, 1.0);

    let below_split = input.bind.y < input.split + (n - 0.5) * 0.05;
    let base = select(input.palette, input.lower, below_split) * 3u;
    var c = paint3(
        palettes.colours[base].rgb,
        palettes.colours[base + 1u].rgb,
        palettes.colours[base + 2u].rgb,
        lit,
        n,
    );

    // Light thrown up by the ground (warm, off the leaves) and cool light from the sky, both in the shade.
    c = c + palettes.bounce.rgb * max(-normal.y, 0.0) * (1.0 - lit);
    c = mix(c, c * vec3<f32>(0.86, 0.92, 1.18), (1.0 - lit) * max(normal.y, 0.0) * 0.6);
    c = c * (0.88 + 0.24 * m);
    if (!front) {
        c = c * 0.62;
    }
    return vec4<f32>(hazed(c, input.world_position), 1.0);
}

fn sun_at(world: vec3<f32>) -> f32 {
    return min(world_sun_at(world), figure_sun_at(world));
}

fn world_sun_at(world: vec3<f32>) -> f32 {
    if (shadow_data.settings.x == 0u) {
        return 1.0;
    }

    let light_h = shadow_data.world_light_view_projection * vec4<f32>(world, 1.0);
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

    let stored_depth = textureSample(shadow_map, shadow_sampler, uv);
    return select(0.0, 1.0, ndc.z - shadow_data.parameters.x <= stored_depth);
}

fn figure_sun_at(world: vec3<f32>) -> f32 {
    if (shadow_data.settings.x == 0u) {
        return 1.0;
    }

    let light_h = shadow_data.figure_light_view_projection * vec4<f32>(world, 1.0);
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

    let receiver_depth = ndc.z - FIGURE_SHADOW_BIAS;
    let e = FIGURE_SHADOW_FILTER_RADIUS;
    var visibility = figure_shadow_sample(receiver_depth, uv) * 0.28;
    visibility += figure_shadow_sample(receiver_depth, uv + vec2<f32>(e, e * 0.4)) * 0.18;
    visibility += figure_shadow_sample(receiver_depth, uv + vec2<f32>(-e * 0.4, e)) * 0.18;
    visibility += figure_shadow_sample(receiver_depth, uv + vec2<f32>(-e, -e * 0.4)) * 0.18;
    visibility += figure_shadow_sample(receiver_depth, uv + vec2<f32>(e * 0.4, -e)) * 0.18;
    return visibility;
}

fn figure_shadow_sample(receiver_depth: f32, uv: vec2<f32>) -> f32 {
    if (uv.x <= 0.0 || uv.x >= 1.0 || uv.y <= 0.0 || uv.y >= 1.0) {
        return 1.0;
    }
    let stored_depth = textureSample(figure_shadow_map, shadow_sampler, uv);
    return select(0.0, 1.0, receiver_depth <= stored_depth);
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
