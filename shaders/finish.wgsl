struct FinishSettings {
    inverse_view_projection: mat4x4<f32>,
    values: vec4<u32>,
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

    let pixel = input.uv * size;
    let weave = canvas_weave(pixel);
    let dx = canvas_weave(pixel + vec2<f32>(1.0, 0.0)) - weave;
    let dy = canvas_weave(pixel + vec2<f32>(0.0, 1.0)) - weave;
    var color = scene.rgb;
    color *= 1.0 + (0.6 * dx - 0.8 * dy) * 0.035 + weave * 0.012;

    let over = max(color - vec3<f32>(0.8), vec3<f32>(0.0));
    color = min(color, vec3<f32>(0.8)) + over / (vec3<f32>(1.0) + over * 5.0);
    color = mix(color, color * color * (vec3<f32>(3.0) - 2.0 * color), 0.22);
    return vec4<f32>(color, scene.a);
}

fn canvas_weave(pixel: vec2<f32>) -> f32 {
    let q = pixel / 7.0;
    let variation = 0.5 + 0.5 * sin(dot(pixel, vec2<f32>(0.017, 0.013)));
    let warp = sin(q.x * 3.14159);
    let weft = sin(q.y * 3.14159 + sin(q.x * 0.7) * 0.12);
    return warp * weft * (0.35 + 0.65 * variation);
}
