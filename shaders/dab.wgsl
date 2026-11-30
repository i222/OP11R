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
    camera_right: vec4<f32>,
    camera_up: vec4<f32>,
    viewport: vec4<f32>,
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

@group(2) @binding(3)
var figure_shadow_map: texture_depth_2d;

struct InstanceInput {
    @location(0) position_size: vec4<f32>,
    @location(1) direction_size: vec4<f32>,
    @location(2) color_cell: vec4<f32>,
    @location(3) normal_height: vec4<f32>,
    @location(4) secondary_color: vec4<f32>,
    @location(5) semantics: vec4<f32>,
    @location(6) effects: vec4<f32>,
    @location(7) screen_limits: vec4<f32>,
    @location(8) dynamic: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) color: vec3<f32>,
    @location(1) brush_uv: vec2<f32>,
    @location(2) secondary_color: vec3<f32>,
    @location(3) shadow_position: vec4<f32>,
    @location(4) alive: f32,
    @location(5) figure_shadow_position: vec4<f32>,
    @location(6) glaze: f32,
    @location(7) brush_axis: vec4<f32>,
    @location(8) world_position: vec3<f32>,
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

const MIN_SURFACE_HALF_WIDTH_PX: f32 = 1.5;
const MAX_SURFACE_WIDTH_GROWTH: f32 = 0.35;
// The foliage profile mirrors the generic representation policy's smooth
// transition: distant leaves become fewer and slightly larger, never swap
// as a whole object.
const FOLIAGE_LOD_NEAR: f32 = 35.0;
const FOLIAGE_LOD_FAR: f32 = 130.0;
const FOLIAGE_LOD_MIN_KEEP: f32 = 0.30;
const FOLIAGE_LOD_FADE_WIDTH: f32 = 0.12;
// Finite floor coverage remains the distant compatibility layer. The
// camera-following carpet/undergrowth ring owns this near interval, so the
// two representations cross-fade instead of stacking a second full carpet.
const FLOOR_RING_REPLACE_NEAR: f32 = 4.0;
const FLOOR_RING_REPLACE_FAR: f32 = 14.0;

fn projected_pixels(origin: vec3<f32>, axis: vec3<f32>, half_extent: f32) -> f32 {
    if (dot(axis, axis) <= 0.000001 || half_extent <= 0.000001) {
        return 0.0;
    }
    let origin_clip = camera.view_projection * vec4<f32>(origin, 1.0);
    let endpoint_clip =
        camera.view_projection * vec4<f32>(origin + normalize(axis) * half_extent, 1.0);
    // A screen-space correction is not meaningful when the segment crosses
    // the near plane. Returning zero keeps the original world size instead
    // of producing an enormous clipped triangle during camera zoom/orbit.
    if (origin_clip.w <= 0.001 || endpoint_clip.w <= 0.001) {
        return 0.0;
    }
    let origin_ndc = origin_clip.xy / origin_clip.w;
    let endpoint_ndc = endpoint_clip.xy / endpoint_clip.w;
    if (
        abs(origin_ndc.x) > 1024.0
            || abs(origin_ndc.y) > 1024.0
            || abs(endpoint_ndc.x) > 1024.0
            || abs(endpoint_ndc.y) > 1024.0
    ) {
        return 0.0;
    }
    return length((endpoint_ndc - origin_ndc) * camera.viewport.xy * 0.5);
}

fn clamp_screen_half(
    origin: vec3<f32>,
    axis: vec3<f32>,
    half_extent: f32,
    min_pixels: f32,
    max_pixels: f32,
) -> f32 {
    let pixels_per_world = projected_pixels(origin, normalize(axis), 1.0);
    if (pixels_per_world <= 0.0001) {
        return half_extent;
    }

    let minimum = max(min_pixels, 0.0) / pixels_per_world;
    if (max_pixels <= 0.0) {
        return max(half_extent, minimum);
    }

    // Some legacy surface layers intentionally use a very large max bound.
    // Cap the effective correction to a fraction of the viewport so a dab
    // can never become a full-screen triangle because of a near-plane
    // projection singularity.
    let viewport_cap = max(min(max(camera.viewport.x, camera.viewport.y) * 0.05, 96.0), min_pixels);
    let maximum = min(max(max_pixels, min_pixels), viewport_cap) / pixels_per_world;
    return clamp(half_extent, minimum, maximum);
}

@vertex
fn vs_main(
    @builtin(vertex_index) vertex_index: u32,
    instance: InstanceInput,
) -> VertexOutput {
    let corner = CORNERS[vertex_index];
    var normal = instance.normal_height.xyz;
    if (dot(normal, normal) <= 0.000001) {
        normal = vec3<f32>(0.0, 1.0, 0.0);
    } else {
        normal = normalize(normal);
    }
    var direction = instance.direction_size.xyz;
    if (dot(direction, direction) <= 0.000001) {
        direction = vec3<f32>(0.0, 0.0, 1.0);
    } else {
        direction = normalize(direction);
    }
    var width_axis = cross(direction, normal);
    if (dot(width_axis, width_axis) <= 0.000001) {
        width_axis = camera.camera_right.xyz;
    } else {
        width_axis = normalize(width_axis);
    }
    var length_axis = direction;
    if (instance.semantics.x > 0.5) {
        width_axis = camera.camera_right.xyz;
        length_axis = camera.camera_up.xyz;
    }

    let spin = instance.effects.x;
    let spin_cos = cos(spin);
    let spin_sin = sin(spin);
    let spun_width_axis = width_axis * spin_cos + length_axis * spin_sin;
    let spun_length_axis = length_axis * spin_cos - width_axis * spin_sin;
    width_axis = normalize(spun_width_axis);
    length_axis = normalize(spun_length_axis);

    let cell_y = floor(instance.color_cell.w / 4.0);
    let cell_x = instance.color_cell.w - cell_y * 4.0;
    let growth = clamp(instance.semantics.z, 0.0, 1.0);
    var lod_alive = 1.0;
    var lod_size_scale = 1.0;
    // FoliageCore is the dark lobe inside a crown. Reference keeps this
    // anchor alive while ordinary leaf touches are distance-thinned.
    if (instance.effects.w > 0.5 && instance.effects.w < 1.5) {
        let camera_distance = distance(
            instance.position_size.xyz,
            camera.camera_position.xyz,
        );
        let keep = mix(
            1.0,
            FOLIAGE_LOD_MIN_KEEP,
            smoothstep(FOLIAGE_LOD_NEAR, FOLIAGE_LOD_FAR, camera_distance),
        );
        let dab_chance = fract(
            sin(instance.effects.z * 12.9898 + 78.233) * 43758.5453,
        );
        lod_alive = smoothstep(
            0.0,
            1.0,
            (keep - dab_chance) / FOLIAGE_LOD_FADE_WIDTH,
        );
        lod_size_scale = 1.0 / sqrt(max(keep, FOLIAGE_LOD_MIN_KEEP));
    } else if (instance.effects.w > 2.5) {
        // Static floor dabs are still generated for distant world coverage,
        // but the near camera region belongs to the ring representatives.
        let camera_distance = distance(
            instance.position_size.xyz,
            camera.camera_position.xyz,
        );
        lod_alive = smoothstep(
            FLOOR_RING_REPLACE_NEAR,
            FLOOR_RING_REPLACE_FAR,
            camera_distance,
        );
    }
    let alive = clamp(instance.semantics.y * lod_alive, 0.0, 1.0);
    let lift = instance.semantics.w;
    var width_half = instance.position_size.w * growth * lod_size_scale;
    let length_half = instance.direction_size.w * growth * lod_size_scale;
    var adjusted_length_half = length_half;
    var world_position = instance.position_size.xyz;
    let wind_weight = max(instance.dynamic.x, 0.0);
    if (wind_weight > 0.0001) {
        var wind_axis = vec3<f32>(
            camera.world.time_dt_wind.z,
            0.0,
            camera.world.time_dt_wind.w,
        );
        if (dot(wind_axis, wind_axis) < 0.0001) {
            wind_axis = vec3<f32>(1.0, 0.0, 0.0);
        } else {
            wind_axis = normalize(wind_axis);
        }
        let phase = instance.dynamic.z + instance.effects.z * 6.28318530718;
        let speed = 1.0 + fract(abs(instance.effects.z) * 1.73) * 1.8;
        let gust = 0.55 + 0.45 * sin(
            camera.world.time_dt_wind.x * 0.47
                + dot(world_position.xz, wind_axis.xz) * 0.08
                + phase * 0.31,
        );
        let height_factor = clamp(world_position.y * 0.065, 0.15, 1.0);
        let sway = sin(camera.world.time_dt_wind.x * speed + phase) * 0.10
            * wind_weight
            * max(instance.dynamic.w, 0.1)
            * gust
            * height_factor;
        world_position += wind_axis * sway;
        world_position.y += sin(camera.world.time_dt_wind.x * (speed * 1.27) + phase * 1.7)
            * 0.035
            * wind_weight
            * height_factor;
    }
    var anchor =
        world_position + instance.normal_height.xyz * instance.normal_height.w * lift;
    var min_width_pixels = instance.screen_limits.x;
    let max_width_pixels = instance.screen_limits.y;
    var min_length_pixels = instance.screen_limits.z;
    let max_length_pixels = instance.screen_limits.w;

    // Surface-laid underpainting is world-sized. Enforcing a minimum pixel
    // size on it makes distant quads grow in world space and creates large
    // triangles that pop in/out when the camera zooms. Camera-facing foliage
    // keeps the explicit minimum-size contract.
    if (instance.semantics.x <= 0.5) {
        min_width_pixels = 0.0;
        min_length_pixels = 0.0;
    }

    // Surface-laid dabs need a stable fallback axis when the ground is seen
    // edge-on. Both axes then obey the same explicit min/max screen contract
    // as camera-facing dabs.
    if (instance.semantics.x <= 0.5 && width_half > 0.0001) {
        let current_pixels = projected_pixels(anchor, width_axis, width_half);
        if (current_pixels < min_width_pixels) {
            var fallback_axis =
                camera.camera_right.xyz - normal * dot(camera.camera_right.xyz, normal);
            if (dot(fallback_axis, fallback_axis) < 0.0001) {
                fallback_axis =
                    camera.camera_up.xyz - normal * dot(camera.camera_up.xyz, normal);
            }
            if (dot(fallback_axis, fallback_axis) >= 0.0001) {
                fallback_axis = normalize(fallback_axis);
                width_axis = fallback_axis;
            }
        }
    }

    width_half = clamp_screen_half(
        anchor,
        width_axis,
        width_half,
        min_width_pixels,
        max_width_pixels,
    );
    adjusted_length_half = clamp_screen_half(
        anchor,
        length_axis,
        adjusted_length_half,
        min_length_pixels,
        max_length_pixels,
    );

    // A base-pinned dab grows away from its anchor instead of straddling it.
    // Existing Stage 1 dabs use base=0, so their world placement is unchanged.
    if (instance.secondary_color.w > 0.5) {
        anchor += length_axis * adjusted_length_half;
    }

    let position = anchor
        + width_axis * corner.x * width_half
        + length_axis * corner.y * adjusted_length_half;

    var output: VertexOutput;
    output.clip_position = camera.view_projection * vec4<f32>(position, 1.0);
    output.color = instance.color_cell.rgb;
    var flip = 1.0;
    if (instance.effects.y > 0.5 && fract(instance.effects.z * 7.13) > 0.5) {
        flip = -1.0;
    }
    var end = 1.0;
    if (instance.effects.y > 0.5 && fract(instance.effects.z * 13.71 + 0.37) > 0.5) {
        end = -1.0;
    }
    let brush_corner = vec2<f32>(corner.x * flip, corner.y * end);
    let brush_local_uv = brush_corner * 0.5 + vec2<f32>(0.5);
    output.brush_uv =
        (vec2<f32>(cell_x, cell_y) + brush_local_uv * 0.96 + vec2<f32>(0.02)) / vec2<f32>(4.0, 2.0);
    output.secondary_color = instance.secondary_color.rgb;
    output.brush_axis = vec4<f32>(
        dot(width_axis, camera.camera_right.xyz),
        dot(width_axis, camera.camera_up.xyz),
        dot(length_axis, camera.camera_right.xyz),
        dot(length_axis, camera.camera_up.xyz),
    );
    output.shadow_position = shadow_data.light_view_projection * vec4<f32>(position, 1.0);
    output.alive = alive;
    output.figure_shadow_position = shadow_data.light_view_projection * vec4<f32>(position, 1.0);
    output.glaze = instance.dynamic.y;
    output.world_position = position;
    return output;
}

struct RingInstanceInput {
    @location(0) anchor_growth: vec4<f32>,
    @location(1) normal_height: vec4<f32>,
    @location(2) representative: vec4<f32>,
    @location(3) classification_lod: vec4<f32>,
};

fn ring_hash(identity: vec4<f32>, channel: f32) -> f32 {
    let value = dot(
        identity.xyz + vec3<f32>(channel * 0.17, channel * 0.31, channel * 0.53),
        vec3<f32>(12.9898, 78.233, 37.719),
    );
    return fract(sin(value) * 43758.5453);
}

fn ring_palette(index: f32) -> vec3<f32> {
    if (index < 1.0) {
        return vec3<f32>(0.72, 0.42, 0.10);
    }
    if (index < 2.0) {
        return vec3<f32>(0.86, 0.52, 0.12);
    }
    if (index < 3.0) {
        return vec3<f32>(0.58, 0.24, 0.08);
    }
    if (index < 4.0) {
        return vec3<f32>(0.42, 0.30, 0.12);
    }
    if (index < 5.0) {
        return vec3<f32>(0.30, 0.38, 0.12);
    }
    return vec3<f32>(0.68, 0.58, 0.22);
}

@vertex
fn ring_vs_main(
    @builtin(vertex_index) vertex_index: u32,
    instance: RingInstanceInput,
) -> VertexOutput {
    let corner = CORNERS[vertex_index];
    let normal = normalize(instance.normal_height.xyz);
    let identity = instance.representative;
    let angle = ring_hash(identity, 3.0) * 6.28318530718;
    let planar = vec3<f32>(cos(angle), 0.0, sin(angle));
    var direction = planar - normal * dot(planar, normal);
    if (dot(direction, direction) < 0.0001) {
        direction = vec3<f32>(1.0, 0.0, 0.0);
    } else {
        direction = normalize(direction);
    }
    var width_axis = normalize(cross(direction, normal));
    let length_axis = direction;
    let growth = clamp(instance.anchor_growth.w, 0.0, 1.0);
    let lod = clamp(instance.classification_lod.w, 1.0, 4.0);
    let layer_scale = select(1.0, 0.72, identity.w > 0.5);
    let width_half =
        0.14 * layer_scale * (1.05 + ring_hash(identity, 4.0) * 0.50) * lod * growth;
    var adjusted_width_half = width_half;
    let anchor = instance.anchor_growth.xyz + normal * instance.normal_height.w;

    if (adjusted_width_half > 0.0001) {
        let current_pixels = projected_pixels(anchor, width_axis, adjusted_width_half);
        if (current_pixels < MIN_SURFACE_HALF_WIDTH_PX) {
            var fallback_axis =
                camera.camera_right.xyz - normal * dot(camera.camera_right.xyz, normal);
            if (dot(fallback_axis, fallback_axis) < 0.0001) {
                fallback_axis =
                    camera.camera_up.xyz - normal * dot(camera.camera_up.xyz, normal);
            }
            if (dot(fallback_axis, fallback_axis) >= 0.0001) {
                fallback_axis = normalize(fallback_axis);
                let pixels_per_world = projected_pixels(anchor, fallback_axis, 1.0);
                if (pixels_per_world > 0.0001) {
                    width_axis = fallback_axis;
                    adjusted_width_half = min(
                        max(adjusted_width_half, MIN_SURFACE_HALF_WIDTH_PX / pixels_per_world),
                        adjusted_width_half + MAX_SURFACE_WIDTH_GROWTH,
                    );
                }
            }
        }
    }

    let length_half =
        0.14 * layer_scale * (1.70 + ring_hash(identity, 5.0) * 0.90) * lod * growth;
    let position = anchor
        + width_axis * corner.x * adjusted_width_half
        + length_axis * corner.y * length_half;
    let local_uv = corner * 0.5 + vec2<f32>(0.5);
    let brush_cell = floor(clamp(ring_hash(identity, 8.0) * 8.0, 0.0, 7.0));
    let cell_y = floor(brush_cell / 4.0);
    let cell_x = brush_cell - cell_y * 4.0;

    var color = ring_palette(floor(ring_hash(identity, 2.0) * 6.0));
    if (identity.w > 0.5) {
        color = mix(color, vec3<f32>(0.18, 0.32, 0.08), 0.58);
    }
    let classification = instance.classification_lod;
    if (classification.x > 0.55) {
        color = mix(color, vec3<f32>(0.48, 0.22, 0.07), classification.x * 0.45);
    } else if (classification.y > 0.45) {
        color = mix(color, vec3<f32>(0.82, 0.64, 0.20), classification.y * 0.32);
    } else {
        color = mix(color, vec3<f32>(0.22, 0.34, 0.10), classification.z * 0.28);
    }

    var output: VertexOutput;
    output.clip_position = camera.view_projection * vec4<f32>(position, 1.0);
    output.color = color;
    output.brush_uv =
        (vec2<f32>(cell_x, cell_y) + local_uv * 0.96 + vec2<f32>(0.02)) / vec2<f32>(4.0, 2.0);
    output.secondary_color =
        min(color * (1.02 + ring_hash(identity, 6.0) * 0.12), vec3<f32>(1.0));
    output.brush_axis = vec4<f32>(
        dot(width_axis, camera.camera_right.xyz),
        dot(width_axis, camera.camera_up.xyz),
        dot(length_axis, camera.camera_right.xyz),
        dot(length_axis, camera.camera_up.xyz),
    );
    output.shadow_position = shadow_data.light_view_projection * vec4<f32>(position, 1.0);
    output.alive = growth;
    output.figure_shadow_position = shadow_data.light_view_projection * vec4<f32>(position, 1.0);
    output.glaze = 0.0;
    output.world_position = position;
    return output;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let brush = textureSample(brush_texture, brush_sampler, input.brush_uv);
    if (brush.g < 0.30) {
        discard;
    }
    let coverage = smoothstep(0.30, 0.62, brush.g) * input.alive;
    let texel = vec2<f32>(1.0 / 512.0, 1.0 / 512.0);
    let height_dx =
        textureSample(brush_texture, brush_sampler, input.brush_uv + vec2<f32>(texel.x, 0.0)).r
            - textureSample(
                brush_texture,
                brush_sampler,
                input.brush_uv - vec2<f32>(texel.x, 0.0),
            )
            .r;
    let height_dy =
        textureSample(brush_texture, brush_sampler, input.brush_uv + vec2<f32>(0.0, texel.y)).r
            - textureSample(
                brush_texture,
                brush_sampler,
                input.brush_uv - vec2<f32>(0.0, texel.y),
            )
            .r;
    let across_height =
        dot(input.brush_axis.xy, vec2<f32>(height_dx, height_dy));
    let along_height =
        dot(input.brush_axis.zw, vec2<f32>(height_dx, height_dy));
    let rake = 0.5 * across_height - 0.7 * along_height;
    var paint = mix(input.color, input.secondary_color, smoothstep(0.52, 0.78, brush.b))
        * (0.78 + brush.b * 0.22);
    paint *= 0.90 + brush.r * 0.20;
    paint *= 1.0 + rake * 0.90;
    paint += vec3<f32>(1.0, 0.97, 0.90) * pow(max(rake, 0.0), 2.0) * 0.32;
    let shadow = shadow_visibility(input.shadow_position);
    let shadow_amount = (1.0 - shadow) * (0.78 + brush.b * 0.22);
    let cool_shadow = paint * vec3<f32>(0.38, 0.48, 0.70);
    let shaded_paint = mix(paint, cool_shadow, shadow_amount);
    var glazed_paint = shaded_paint;
    if (input.glaze > 0.5) {
        let figure_shadow = figure_shadow_visibility(input.figure_shadow_position);
        let glaze_amount = (1.0 - figure_shadow) * 0.72;
        glazed_paint = mix(
            glazed_paint,
            glazed_paint * vec3<f32>(0.50, 0.38, 0.46) + vec3<f32>(0.03, 0.02, 0.06),
            glaze_amount,
        );
    }
    let view_delta = input.world_position - camera.camera_position.xyz;
    let fogged_paint = mix(
        glazed_paint,
        air_colour(normalize(view_delta)),
        mist_between(input.world_position),
    );
    return vec4<f32>(fogged_paint, coverage);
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

fn figure_shadow_visibility(light_position: vec4<f32>) -> f32 {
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
    if (figure_shadow_sample_is_occluded(ndc, uv)) {
        shadow_hits += 1.0;
    }
    if (figure_shadow_sample_is_occluded(ndc, uv + vec2<f32>(expansion.x, 0.0))) {
        shadow_hits += 1.0;
    }
    if (figure_shadow_sample_is_occluded(ndc, uv - vec2<f32>(expansion.x, 0.0))) {
        shadow_hits += 1.0;
    }
    if (figure_shadow_sample_is_occluded(ndc, uv + vec2<f32>(0.0, expansion.y))) {
        shadow_hits += 1.0;
    }
    if (figure_shadow_sample_is_occluded(ndc, uv - vec2<f32>(0.0, expansion.y))) {
        shadow_hits += 1.0;
    }
    return 1.0 - (shadow_hits / 5.0) * 0.62;
}

fn figure_shadow_sample_is_occluded(ndc: vec3<f32>, uv: vec2<f32>) -> bool {
    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0) {
        return false;
    }
    let stored_depth = textureSample(figure_shadow_map, shadow_sampler, uv);
    return ndc.z - 0.003 > stored_depth;
}
