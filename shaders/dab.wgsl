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
    @location(9) gust_pale_back_threshold: f32,
    @location(10) sun_shade_profile: f32,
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
    @location(9) gust_pale_back: f32,
    @location(10) gust_sun_position: vec4<f32>,
    @location(11) dynamic_sun_shade: vec2<f32>,
};

@group(1) @binding(0)
var brush_texture: texture_2d<f32>;

@group(1) @binding(1)
var brush_sampler: sampler;

struct FloorRingSettings {
    surface: vec4<f32>,
    sun: vec4<f32>,
    topology: vec4<f32>,
    screen: vec4<f32>,
    brush: vec4<f32>,
    litter_light: array<vec4<f32>, 6>,
    litter_middle: array<vec4<f32>, 6>,
    litter_shade: array<vec4<f32>, 6>,
};

@group(3) @binding(0)
var floor_height_map: texture_2d<f32>;

@group(3) @binding(1)
var floor_classification_map: texture_2d<f32>;

@group(3) @binding(2)
var floor_noise_sheet: texture_2d<f32>;

@group(3) @binding(3)
var floor_noise_sampler: sampler;

@group(3) @binding(4)
var<uniform> floor_settings: FloorRingSettings;

const CORNERS: array<vec2<f32>, 6> = array<vec2<f32>, 6>(
    vec2<f32>(-1.0, -1.0),
    vec2<f32>(1.0, -1.0),
    vec2<f32>(1.0, 1.0),
    vec2<f32>(-1.0, -1.0),
    vec2<f32>(1.0, 1.0),
    vec2<f32>(-1.0, 1.0),
);

const FLOOR_CORNERS: array<vec2<f32>, 4> = array<vec2<f32>, 4>(
    vec2<f32>(-1.0, -1.0),
    vec2<f32>(1.0, -1.0),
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
    let is_foliage = instance.effects.w > 0.5 && instance.effects.w < 1.5;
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
    var dab_color = instance.color_cell.rgb;
    var secondary_color = instance.secondary_color.rgb;
    if (
        instance.effects.w > 0.5
            && instance.effects.w < 1.5
            && alive > 0.001
    ) {
        let view_delta = camera.camera_position.xyz - anchor;
        let view_direction = view_delta / max(length(view_delta), 0.0001);
        let sunward = max(dot(view_direction, camera.world.sun.xyz), 0.0);
        let through = sunward * sunward;
        dab_color = mix(dab_color, secondary_color, through);
        secondary_color = dab_color * 1.16;
    }
    output.color = dab_color;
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
    output.secondary_color = secondary_color;
    output.brush_axis = vec4<f32>(
        dot(width_axis, camera.camera_right.xyz),
        dot(width_axis, camera.camera_up.xyz),
        dot(length_axis, camera.camera_right.xyz),
        dot(length_axis, camera.camera_up.xyz),
    );
    output.shadow_position = shadow_data.world_light_view_projection * vec4<f32>(position, 1.0);
    output.alive = alive;
    output.figure_shadow_position =
        shadow_data.figure_light_view_projection * vec4<f32>(position, 1.0);
    output.glaze = instance.dynamic.y;
    output.world_position = position;
    var gust_pale_back = 0.0;
    var gust_sun_position = vec4<f32>(0.0);
    if (is_foliage && instance.gust_pale_back_threshold >= 0.0) {
        let gust = world_gust_at(instance.position_size.xz);
        if (instance.gust_pale_back_threshold < gust * 0.3) {
            gust_pale_back = 1.0;
            gust_sun_position = shadow_data.world_light_view_projection
                * vec4<f32>(position + normal * 0.9, 1.0);
        }
    }
    output.gust_pale_back = gust_pale_back;
    output.gust_sun_position = gust_sun_position;
    var dynamic_sun_shade = vec2<f32>(0.0);
    if (instance.sun_shade_profile > 0.5 && instance.sun_shade_profile < 1.5) {
        let turn_over = sin(
            camera.world.time_dt_wind.x * (2.0 + 3.0 * instance.effects.z)
                + instance.dynamic.z * (30.0 / 6.28318530718),
        );
        dynamic_sun_shade = vec2<f32>(1.0, 0.72 + 0.28 * turn_over);
    } else if (instance.sun_shade_profile > 2.5) {
        dynamic_sun_shade = vec2<f32>(3.0, 1.0);
    } else if (instance.sun_shade_profile > 1.5) {
        let turn_over = sin(
            camera.world.time_dt_wind.x * (5.0 + 6.0 * instance.effects.z)
                + instance.dynamic.z * (30.0 / 6.28318530718),
        ) * instance.semantics.y;
        dynamic_sun_shade = vec2<f32>(2.0, 0.75 + 0.25 * turn_over);
    }
    output.dynamic_sun_shade = dynamic_sun_shade;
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
    output.shadow_position = shadow_data.world_light_view_projection * vec4<f32>(position, 1.0);
    output.alive = growth;
    output.figure_shadow_position =
        shadow_data.figure_light_view_projection * vec4<f32>(position, 1.0);
    output.glaze = 0.0;
    output.gust_pale_back = 0.0;
    output.gust_sun_position = vec4<f32>(0.0);
    output.dynamic_sun_shade = vec2<f32>(3.0, 1.0);
    output.world_position = position;
    return output;
}

fn floor_hash4(position: vec2<f32>, salt: f32) -> vec4<f32> {
    var q = fract(
        vec4<f32>(position.xyxy) * vec4<f32>(0.1031, 0.1030, 0.0973, 0.1099)
            + vec4<f32>(salt * 0.0713),
    );
    q += vec4<f32>(dot(q, q.wzxy + vec4<f32>(33.33)));
    return fract((q.xxyz + q.yzzw) * q.zywx);
}

fn floor_hash4_scalar(value: f32) -> vec4<f32> {
    var q = fract(
        vec4<f32>(value) * vec4<f32>(0.1031, 0.1030, 0.0973, 0.1099),
    );
    q += vec4<f32>(dot(q, q.wzxy + vec4<f32>(33.33)));
    return fract((q.xxyz + q.yzzw) * q.zywx);
}

struct FloorRingCell {
    cell: vec2<f32>,
    sub: f32,
    level: f32,
    alive: f32,
};

fn floor_ring_cell(instance_index: u32) -> FloorRingCell {
    let grid_side = u32(floor_settings.topology.x);
    let dabs_per_cell = u32(floor_settings.topology.y);
    let levels = u32(floor_settings.topology.z);
    let cells_per_level = grid_side * grid_side;
    let instances_per_level = cells_per_level * dabs_per_cell;
    let level = instance_index / instances_per_level;
    let instance_in_level = instance_index % instances_per_level;
    let sub = instance_in_level / cells_per_level;
    let grid_index = instance_in_level % cells_per_level;
    let grid_x = grid_index % grid_side;
    let grid_z = grid_index / grid_side;
    let cell_size = floor_settings.surface.z * exp2(f32(level));
    let origin = floor(camera.camera_position.xz / cell_size);
    var cell = origin
        + vec2<f32>(f32(grid_x), f32(grid_z))
        - vec2<f32>(f32(grid_side) * 0.5);
    let salt = floor_settings.brush.w
        + select(0.0, f32(sub) * 17.0, floor_settings.brush.z > 0.5);
    let top = f32(levels - 1u);

    if (f32(level) < top - 0.5) {
        let parent = floor(cell * 0.5);
        let pick = parent * 2.0
            + step(
                vec2<f32>(0.5),
                floor_hash4(parent, salt + (f32(level) + 1.0) * 3.3).xy,
            );
        if (all(pick == cell)) {
            return FloorRingCell(cell, f32(sub), f32(level), 0.0);
        }
    }

    var descent = f32(level);
    loop {
        if (descent <= 0.5) {
            break;
        }
        cell = cell * 2.0
            + step(
                vec2<f32>(0.5),
                floor_hash4(cell, salt + descent * 3.3).xy,
            );
        descent -= 1.0;
    }
    return FloorRingCell(cell, f32(sub), f32(level), 1.0);
}

fn floor_surface_coordinate(xz: vec2<f32>) -> vec2<f32> {
    let extent = floor_settings.surface.x;
    let last = floor_settings.surface.y - 1.0;
    return clamp(
        (xz + vec2<f32>(extent)) / (2.0 * extent) * last,
        vec2<f32>(0.0),
        vec2<f32>(last),
    );
}

fn floor_height_at(xz: vec2<f32>) -> f32 {
    let coordinate = floor_surface_coordinate(xz);
    let lower = vec2<i32>(floor(coordinate));
    let upper = min(
        lower + vec2<i32>(1),
        vec2<i32>(i32(floor_settings.surface.y) - 1),
    );
    let blend = fract(coordinate);
    let a = textureLoad(floor_height_map, lower, 0).x;
    let b = textureLoad(floor_height_map, vec2<i32>(upper.x, lower.y), 0).x;
    let c = textureLoad(floor_height_map, vec2<i32>(lower.x, upper.y), 0).x;
    let d = textureLoad(floor_height_map, upper, 0).x;
    return mix(mix(a, b, blend.x), mix(c, d, blend.x), blend.y);
}

fn floor_classification_at(xz: vec2<f32>) -> vec4<f32> {
    let coordinate = floor_surface_coordinate(xz);
    let lower = vec2<i32>(floor(coordinate));
    let upper = min(
        lower + vec2<i32>(1),
        vec2<i32>(i32(floor_settings.surface.y) - 1),
    );
    let blend = fract(coordinate);
    let a = textureLoad(floor_classification_map, lower, 0);
    let b = textureLoad(floor_classification_map, vec2<i32>(upper.x, lower.y), 0);
    let c = textureLoad(floor_classification_map, vec2<i32>(lower.x, upper.y), 0);
    let d = textureLoad(floor_classification_map, upper, 0);
    return mix(mix(a, b, blend.x), mix(c, d, blend.x), blend.y);
}

fn floor_normal_at(xz: vec2<f32>) -> vec3<f32> {
    let e = 0.75;
    let hx = floor_height_at(xz + vec2<f32>(e, 0.0))
        - floor_height_at(xz - vec2<f32>(e, 0.0));
    let hz = floor_height_at(xz + vec2<f32>(0.0, e))
        - floor_height_at(xz - vec2<f32>(0.0, e));
    return normalize(vec3<f32>(-hx, 2.0 * e, -hz));
}

fn floor_noise_at(xz: vec2<f32>, scale: f32) -> vec4<f32> {
    let camera_distance = distance(
        camera.camera_position.xyz,
        vec3<f32>(xz.x, 0.0, xz.y),
    );
    let footprint = camera_distance * 1.1547 * 256.0
        / max(camera.viewport.y * scale, 1.0);
    let mip = clamp(log2(max(footprint, 1.0)), 0.0, 8.0);
    return textureSampleLevel(
        floor_noise_sheet,
        floor_noise_sampler,
        xz / scale,
        mip,
    );
}

fn floor_litter_kind(random: f32, drift: f32, moss: f32, way: f32) -> u32 {
    if (random < way * 0.62) {
        return 5u;
    }
    if (fract(random * 7.31) < moss * 0.1) {
        return 4u;
    }
    if (drift < 0.42) {
        return 0u;
    }
    if (drift < 0.7) {
        return 1u;
    }
    if (drift < 0.84) {
        return 2u;
    }
    return 3u;
}

fn floor_paint3(kind: u32, lit: f32, edge: f32) -> vec3<f32> {
    let x = lit + (edge - 0.5) * 0.2;
    let shade = floor_settings.litter_shade[kind].rgb;
    let middle = floor_settings.litter_middle[kind].rgb;
    let light = floor_settings.litter_light[kind].rgb;
    let colour = mix(shade, middle, smoothstep(0.24, 0.36, x));
    return mix(colour, light, smoothstep(0.56, 0.7, x));
}

fn floor_jitter(colour: vec3<f32>, random: vec3<f32>, amount: f32) -> vec3<f32> {
    let angle = (random.y - 0.5) * 0.9 * amount;
    let axis = vec3<f32>(0.57735);
    let turned = colour * cos(angle)
        + cross(axis, colour) * sin(angle)
        + axis * dot(axis, colour) * (1.0 - cos(angle));
    let grey = dot(turned, vec3<f32>(0.3, 0.59, 0.11));
    let saturated = mix(
        vec3<f32>(grey),
        turned,
        1.0 + (random.z - 0.5) * 0.7 * amount,
    );
    return max(saturated * (1.0 + (random.x - 0.5) * 0.5 * amount), vec3<f32>(0.0));
}

fn floor_ring_growth(level: f32, distance_to_camera: f32, cell_size: f32) -> vec2<f32> {
    let top = floor_settings.topology.z - 1.0;
    let lod = max(distance_to_camera / max(floor_settings.topology.w, 0.001), 1.0);
    if (level > top - 0.5) {
        let ring_radius = floor_settings.topology.x * 0.5 * cell_size;
        return vec2<f32>(
            1.0 - smoothstep(0.86, 1.0, distance_to_camera / ring_radius),
            lod,
        );
    }
    return vec2<f32>(
        smoothstep(0.0, 1.0, level + 1.0 - log2(lod)),
        lod,
    );
}

fn floor_hidden_vertex() -> VertexOutput {
    var output: VertexOutput;
    output.clip_position = vec4<f32>(2.0, 2.0, 2.0, 1.0);
    output.color = vec3<f32>(0.0);
    output.brush_uv = vec2<f32>(0.0);
    output.secondary_color = vec3<f32>(0.0);
    output.shadow_position = vec4<f32>(0.0);
    output.alive = 0.0;
    output.figure_shadow_position = vec4<f32>(0.0);
    output.glaze = 0.0;
    output.brush_axis = vec4<f32>(0.0);
    output.world_position = vec3<f32>(0.0);
    output.gust_pale_back = 0.0;
    output.gust_sun_position = vec4<f32>(0.0);
    output.dynamic_sun_shade = vec2<f32>(0.0);
    return output;
}

@vertex
fn floor_ring_vs_main(
    @builtin(vertex_index) vertex_index: u32,
    @builtin(instance_index) instance_index: u32,
) -> VertexOutput {
    let ring_cell = floor_ring_cell(instance_index);
    if (ring_cell.alive < 0.5) {
        return floor_hidden_vertex();
    }

    let cell = ring_cell.cell;
    let sub = ring_cell.sub;
    let random = floor_hash4(cell, sub * 3.0 + 1.0);
    let detail = floor_hash4(cell + vec2<f32>(31.7), sub + 11.0);
    let cell0 = floor_settings.surface.z;
    let xz = (cell + random.xy) * cell0;
    let ring = floor_ring_growth(
        ring_cell.level,
        distance(xz, camera.camera_position.xz),
        cell0 * exp2(ring_cell.level),
    );
    let alive = ring.x;
    let lod = ring.y;
    if (alive <= 0.004) {
        return floor_hidden_vertex();
    }
    let quality_random = floor_hash4(cell + vec2<f32>(61.7), sub + 29.0).x;
    if (quality_random >= floor_settings.surface.w) {
        return floor_hidden_vertex();
    }

    let height = floor_height_at(xz);
    let normal = floor_normal_at(xz);
    let position = vec3<f32>(xz.x, height, xz.y);
    let classification = floor_classification_at(xz);
    let lit = clamp(dot(normal, floor_settings.sun.xyz) * 2.4, 0.0, 1.0);
    let litter_noise = floor_noise_at(xz, 13.0).r * 1.9
        + floor_noise_at(xz, 3.7).g * 0.5;
    let kind = floor_litter_kind(
        detail.x,
        fract(litter_noise + (detail.z - 0.5) * 0.3),
        classification.b,
        classification.r,
    );
    var first_colour = floor_paint3(kind, lit, detail.y);
    let other_kind = floor_litter_kind(
        detail.z,
        fract(litter_noise + 0.2 + (detail.w - 0.5) * 0.5),
        classification.b,
        classification.r * 0.5,
    );
    let second_colour = floor_jitter(
        floor_paint3(other_kind, lit, detail.w),
        detail.wzy,
        0.5,
    );
    let clearing_colour = mix(
        vec3<f32>(0.2),
        vec3<f32>(0.62, 0.52, 0.2),
        smoothstep(0.24, 0.36, lit + (detail.y - 0.5) * 0.2),
    );
    let gold_grass = mix(
        clearing_colour,
        vec3<f32>(0.95, 0.8, 0.36),
        smoothstep(0.56, 0.7, lit + (detail.y - 0.5) * 0.2),
    );
    first_colour = mix(first_colour, gold_grass, step(random.z, classification.g * 0.8));
    if (lit < 0.2 && detail.w > 0.93) {
        first_colour = mix(
            vec3<f32>(0.34, 0.36, 0.52),
            vec3<f32>(0.2, 0.17, 0.26),
            detail.z,
        );
    }
    first_colour = floor_jitter(first_colour, random.wzy, 0.5);

    let angle = (floor_noise_at(xz, 6.3).a * 1.2 + detail.y * 0.8) * 6.28318530718;
    let planar = vec3<f32>(cos(angle), 0.0, sin(angle));
    var direction = planar - normal * dot(planar, normal);
    if (dot(direction, direction) <= 0.0001) {
        direction = vec3<f32>(1.0, 0.0, 0.0);
    } else {
        direction = normalize(direction);
    }
    var width_axis = cross(normal, direction);
    if (dot(width_axis, width_axis) <= 0.0001) {
        width_axis = camera.camera_right.xyz;
    } else {
        width_axis = normalize(width_axis);
    }

    let dab_height = (0.03 + 0.07 * detail.z) * pow(lod, 0.35);
    let anchor = position + normal * dab_height;
    let width_half = cell0 * (1.05 + 0.5 * random.z) * lod * alive * 0.5;
    let length_half = cell0 * (1.7 + 0.9 * random.w) * lod * alive * 0.5;
    var adjusted_width_half = width_half;
    var adjusted_width_axis = width_axis;
    let minimum_half_pixels = floor_settings.screen.x * 0.5 * alive;
    if (adjusted_width_half > 0.0001) {
        let current_pixels = projected_pixels(anchor, adjusted_width_axis, adjusted_width_half);
        if (current_pixels < minimum_half_pixels) {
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
                    adjusted_width_axis = fallback_axis;
                    adjusted_width_half = min(
                        max(adjusted_width_half, minimum_half_pixels / pixels_per_world),
                        adjusted_width_half + 0.35 * alive,
                    );
                }
            }
        }
    }

    let corner = FLOOR_CORNERS[vertex_index];
    let world_position = anchor
        + adjusted_width_axis * corner.x * adjusted_width_half
        + direction * corner.y * length_half;
    let seed = dot(cell, vec2<f32>(1.0, 57.0)) + sub * 0.37;
    let brush_random = floor_hash4_scalar(seed * 1.37 + 5.1);
    let brush_cell = floor_settings.brush.x
        + floor(brush_random.z * floor_settings.brush.y * 0.999);
    let cell_y = floor(brush_cell / 4.0);
    let cell_x = brush_cell - cell_y * 4.0;
    let flip = select(1.0, -1.0, brush_random.w > 0.5);
    let end = select(1.0, -1.0, fract(brush_random.x * 7.13) > 0.5);
    let brush_corner = vec2<f32>(corner.x * flip, corner.y * end);
    let brush_local_uv = brush_corner * 0.5 + vec2<f32>(0.5);
    let world_shadow_position =
        shadow_data.world_light_view_projection * vec4<f32>(world_position, 1.0);
    let figure_shadow_position =
        shadow_data.figure_light_view_projection * vec4<f32>(world_position, 1.0);

    var output: VertexOutput;
    output.clip_position = camera.view_projection * vec4<f32>(world_position, 1.0);
    output.color = first_colour;
    output.brush_uv =
        (vec2<f32>(cell_x, cell_y) + brush_local_uv * 0.96 + vec2<f32>(0.02))
            / vec2<f32>(4.0, 2.0);
    output.secondary_color = second_colour;
    output.shadow_position = world_shadow_position;
    output.alive = alive;
    output.figure_shadow_position = figure_shadow_position;
    output.glaze = 1.0;
    output.brush_axis = vec4<f32>(
        dot(adjusted_width_axis, camera.camera_right.xyz),
        dot(adjusted_width_axis, camera.camera_up.xyz),
        dot(direction, camera.camera_right.xyz),
        dot(direction, camera.camera_up.xyz),
    );
    output.world_position = world_position;
    output.gust_pale_back = 0.0;
    output.gust_sun_position = vec4<f32>(0.0);
    output.dynamic_sun_shade = vec2<f32>(3.0, 1.0);
    return output;
}

fn floor_growth_paint3(
    light: vec3<f32>,
    middle: vec3<f32>,
    shade: vec3<f32>,
    lit: f32,
    edge: f32,
) -> vec3<f32> {
    let x = lit + (edge - 0.5) * 0.2;
    let colour = mix(shade, middle, smoothstep(0.24, 0.36, x));
    return mix(colour, light, smoothstep(0.56, 0.7, x));
}

fn world_gust_at(xz: vec2<f32>) -> f32 {
    let wind = camera.world.time_dt_wind.zw;
    let q = vec2<f32>(dot(xz, wind), dot(xz, vec2<f32>(-wind.y, wind.x)));
    let time = camera.world.time_dt_wind.x;
    let broad = floor_noise_at(vec2<f32>(q.x - time * 4.0, q.y * 0.45), 95.0).r;
    let fine = floor_noise_at(
        vec2<f32>(q.x - time * 6.5, q.y * 0.6) + vec2<f32>(8.51),
        23.0,
    ).g;
    return clamp(
        smoothstep(0.36, 0.74, broad) * 0.8 + (fine - 0.5) * 0.6,
        0.0,
        1.0,
    ) * length(wind);
}

fn floor_growth_clamp_half(
    origin: vec3<f32>,
    axis: vec3<f32>,
    half_extent: f32,
    min_pixels: f32,
    max_pixels: f32,
) -> f32 {
    let pixels_per_world = projected_pixels(origin, axis, 1.0);
    if (pixels_per_world <= 0.0001) {
        return half_extent;
    }
    let minimum = max(min_pixels, 0.0) / pixels_per_world;
    let maximum = max(max_pixels, min_pixels) / pixels_per_world;
    return clamp(half_extent, minimum, maximum);
}

@vertex
fn floor_growth_vs_main(
    @builtin(vertex_index) vertex_index: u32,
    @builtin(instance_index) instance_index: u32,
) -> VertexOutput {
    let ring_cell = floor_ring_cell(instance_index);
    if (ring_cell.alive < 0.5) {
        return floor_hidden_vertex();
    }

    let cell = ring_cell.cell;
    let sub = ring_cell.sub;
    let random = floor_hash4(cell, 40.0);
    let detail = floor_hash4(cell + vec2<f32>(17.3), 51.0);
    let frond = floor_hash4(cell + vec2<f32>(sub * 7.7 + 3.1), sub * 13.0 + 3.0);
    let cell_size = floor_settings.surface.z;
    let foot = (cell + random.xy) * cell_size;
    let ring = floor_ring_growth(
        ring_cell.level,
        distance(foot, camera.camera_position.xz),
        cell_size * exp2(ring_cell.level),
    );
    let alive = ring.x;
    let lod = ring.y;
    if (alive <= 0.004) {
        return floor_hidden_vertex();
    }
    let quality_random = floor_hash4(cell + vec2<f32>(61.7), sub + 29.0).x;
    if (quality_random >= floor_settings.surface.w) {
        return floor_hidden_vertex();
    }

    let classification = floor_classification_at(foot);
    let drift = smoothstep(0.46, 0.7, floor_noise_at(foot, 37.0).a);
    let chance = max(0.05 + 0.8 * drift, classification.g) * (1.0 - classification.r);
    if (detail.x > chance) {
        return floor_hidden_vertex();
    }

    let grass = select(0.0, 1.0, detail.z <= max(classification.g * 1.1, 0.22));
    let kind = fract(
        detail.y * 3.7 + floor(floor_noise_at(foot, 14.0).r * 3.0) * 0.33,
    );
    let size_growth = min(pow(lod, 0.6), 2.2);
    let angle = (sub + frond.x) / 6.0 * 6.28318530718
        + random.z * 6.28318530718;
    let fan = vec2<f32>(cos(angle), sin(angle));
    let xz = foot;
    let height = floor_height_at(xz);
    let normal = floor_normal_at(xz);
    let position = vec3<f32>(xz.x, height, xz.y);
    let lit = clamp(dot(normal, floor_settings.sun.xyz) * 2.4, 0.0, 1.0);

    var colour: vec3<f32>;
    if (grass > 0.5) {
        colour = floor_growth_paint3(
            vec3<f32>(1.0, 0.88, 0.46),
            vec3<f32>(0.76, 0.6, 0.24),
            vec3<f32>(0.3, 0.27, 0.2),
            lit,
            frond.w,
        );
    } else if (kind < 0.45) {
        colour = floor_growth_paint3(
            vec3<f32>(0.98, 0.58, 0.16),
            vec3<f32>(0.68, 0.36, 0.13),
            vec3<f32>(0.34, 0.18, 0.16),
            lit,
            frond.w,
        );
    } else if (kind < 0.75) {
        colour = floor_growth_paint3(
            vec3<f32>(1.0, 0.82, 0.26),
            vec3<f32>(0.72, 0.54, 0.15),
            vec3<f32>(0.34, 0.26, 0.16),
            lit,
            frond.w,
        );
    } else {
        colour = floor_growth_paint3(
            vec3<f32>(0.66, 0.74, 0.25),
            vec3<f32>(0.34, 0.45, 0.16),
            vec3<f32>(0.13, 0.23, 0.17),
            lit,
            frond.w,
        );
    }
    colour = floor_jitter(colour, frond.zwx, 0.55);

    let gust = world_gust_at(xz);
    let time = camera.world.time_dt_wind.x;
    let wind = camera.world.time_dt_wind.zw;
    let sway = sin(time * (1.6 + frond.z) + frond.w * 40.0) * (0.04 + 0.1 * gust);
    // Grass keeps its cell fan readable: stronger fan lean, gentler wind pull.
    let lean = fan * mix(0.9 + 1.3 * frond.y, 0.35 + 0.55 * frond.y, grass)
        + wind * (0.08 + 0.6 * gust + sway) * mix(1.0, 0.55, grass);
    let direction = normalize(vec3<f32>(lean.x, 1.0, lean.y));
    let dab_width = mix(0.17, 0.04, grass) * (0.8 + 0.5 * frond.x);
    let dab_height = mix(0.45, 0.85, frond.z)
        * mix(1.0, 1.3, classification.g)
        * mix(0.72, 1.0, grass);
    let base = position - vec3<f32>(0.0, 0.02, 0.0);
    let seed = dot(cell, vec2<f32>(1.0, 57.0)) + sub * 0.37 + 0.5;
    let brush_random = floor_hash4_scalar(seed * 1.37 + 5.1);

    let projected_direction = vec2<f32>(
        dot(direction, camera.camera_right.xyz),
        dot(direction, camera.camera_up.xyz),
    );
    let flatness = length(projected_direction);
    let fallback_angle = brush_random.x * 6.28318530718;
    let fallback = vec2<f32>(cos(fallback_angle), sin(fallback_angle));
    let along = normalize(mix(
        fallback,
        projected_direction / max(flatness, 0.0001),
        smoothstep(0.08, 0.4, flatness),
    ));
    let across = vec2<f32>(along.y, -along.x);
    let width_axis =
        camera.camera_right.xyz * across.x + camera.camera_up.xyz * across.y;
    let length_axis =
        camera.camera_right.xyz * along.x + camera.camera_up.xyz * along.y;
    let min_alive = alive * 0.5;
    var width_half = floor_growth_clamp_half(
        base,
        width_axis,
        dab_width * size_growth * alive * 0.5,
        floor_settings.screen.x * min_alive,
        floor_settings.screen.z * min_alive,
    );
    var length_half = floor_growth_clamp_half(
        base,
        length_axis,
        dab_height * size_growth * alive * 0.5,
        floor_settings.screen.y * min_alive,
        floor_settings.screen.w * min_alive,
    );
    let eye_delta = camera.camera_position.xyz - base;
    let eye_distance = length(eye_delta);
    if (eye_distance <= 0.1) {
        return floor_hidden_vertex();
    }
    let lift = 0.25 * max(width_half, length_half) * (0.6 + 0.8 * brush_random.y);
    let anchor = base
        + eye_delta / eye_distance * min(lift, eye_distance * 0.3)
        + length_axis * length_half;
    let corner = FLOOR_CORNERS[vertex_index];
    let world_position = anchor
        + width_axis * corner.x * width_half
        + length_axis * corner.y * length_half;

    var brush_cell: f32;
    if (grass > 0.5) {
        brush_cell = floor(frond.y * 2.99);
    } else {
        brush_cell = select(7.0, 3.0, frond.x > 0.5);
    }
    let cell_y = floor(brush_cell / 4.0);
    let cell_x = brush_cell - cell_y * 4.0;
    let flip = select(1.0, -1.0, brush_random.w > 0.5);
    let end = 1.0;
    let brush_corner = vec2<f32>(corner.x * flip, corner.y * end);
    let brush_local_uv = brush_corner * 0.5 + vec2<f32>(0.5);
    let world_shadow_position =
        shadow_data.world_light_view_projection * vec4<f32>(world_position, 1.0);
    let figure_shadow_position =
        shadow_data.figure_light_view_projection * vec4<f32>(world_position, 1.0);

    var output: VertexOutput;
    output.clip_position = camera.view_projection * vec4<f32>(world_position, 1.0);
    output.color = colour;
    output.brush_uv =
        (vec2<f32>(cell_x, cell_y) + brush_local_uv * 0.96 + vec2<f32>(0.02))
            / vec2<f32>(4.0, 2.0);
    output.secondary_color = floor_jitter(colour * 1.2, frond.xzy, 0.8);
    output.shadow_position = world_shadow_position;
    output.alive = alive;
    output.figure_shadow_position = figure_shadow_position;
    output.glaze = 0.0;
    output.brush_axis = vec4<f32>(
        dot(width_axis, camera.camera_right.xyz),
        dot(width_axis, camera.camera_up.xyz),
        dot(length_axis, camera.camera_right.xyz),
        dot(length_axis, camera.camera_up.xyz),
    );
    output.world_position = world_position;
    output.gust_pale_back = 0.0;
    output.gust_sun_position = vec4<f32>(0.0);
    output.dynamic_sun_shade = vec2<f32>(3.0, 1.0);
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
    let pale_sun = shadow_visibility(input.gust_sun_position);
    let pale_back_strength = input.gust_pale_back * 0.4 * mix(0.5, 1.0, pale_sun);
    paint = mix(paint, vec3<f32>(1.0, 0.92, 0.6), pale_back_strength);
    var shaded_paint: vec3<f32>;
    if (input.dynamic_sun_shade.x > 2.5) {
        // Floor litter keeps a warm shade floor so strokes stay legible in
        // shadow instead of crushing to cool near-black (ground.PNG).
        let floor_tint = vec3<f32>(0.56, 0.49, 0.45);
        shaded_paint = mix(paint * floor_tint, paint, shadow);
    } else if (input.dynamic_sun_shade.x > 0.5) {
        let sun = min(shadow, figure_shadow_visibility(input.figure_shadow_position));
        let leaf_shade = vec3<f32>(0.36, 0.3, 0.36);
        let kick_shade = vec3<f32>(0.42, 0.3, 0.34);
        let shade_tint = select(leaf_shade, kick_shade, input.dynamic_sun_shade.x > 1.5);
        shaded_paint = mix(
            paint * shade_tint,
            paint,
            sun * input.dynamic_sun_shade.y,
        );
    } else {
        let shadow_amount = (1.0 - shadow) * (0.78 + brush.b * 0.22);
        let cool_shadow = paint * vec3<f32>(0.38, 0.48, 0.70);
        shaded_paint = mix(paint, cool_shadow, shadow_amount);
    }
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
    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0 || ndc.z < 0.0 || ndc.z > 1.0) {
        return 1.0;
    }

    let stored_depth = textureSample(shadow_map, shadow_sampler, uv);
    return select(0.38, 1.0, ndc.z - shadow_data.parameters.x <= stored_depth);
}

fn figure_shadow_visibility(light_position: vec4<f32>) -> f32 {
    if (shadow_data.settings.x == 0u || light_position.w <= 0.0) {
        return 1.0;
    }
    let ndc = light_position.xyz / light_position.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0 || ndc.z < 0.0 || ndc.z > 1.0) {
        return 1.0;
    }

    let expansion = vec2<f32>(shadow_data.parameters.y)
        / vec2<f32>(textureDimensions(figure_shadow_map));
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
    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0 || ndc.z < 0.0 || ndc.z > 1.0) {
        return false;
    }
    let stored_depth = textureSample(figure_shadow_map, shadow_sampler, uv);
    return ndc.z - shadow_data.parameters.x > stored_depth;
}
