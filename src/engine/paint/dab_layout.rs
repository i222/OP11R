use std::f32::consts::TAU;

use glam::Vec3;

use crate::{engine::world::config::WorldConfig, engine::world::seed::legacy_mix};

pub struct LayoutSample {
    pub position: Vec3,
    pub direction: Vec3,
    pub variation_a: f32,
    pub variation_b: f32,
    pub variation_c: f32,
}

pub fn sample(seed: u32, index: u32, config: WorldConfig) -> LayoutSample {
    let random_a = hash_to_unit(seed, index * 4);
    let random_b = hash_to_unit(seed, index * 4 + 1);
    let random_c = hash_to_unit(seed, index * 4 + 2);
    let random_d = hash_to_unit(seed, index * 4 + 3);
    let extent = config.content_extent * 0.94;
    let mut x = (random_a * 2.0 - 1.0) * extent;
    let z = (random_b * 2.0 - 1.0) * extent;

    let path_distance = config.way_distance(x, z);
    let path_clearance = config.path_width + 0.85;
    if path_distance < path_clearance {
        let path_side = if x < config.path_center_x(z) {
            -path_clearance
        } else {
            path_clearance
        };
        x = (x + path_side).clamp(-extent, extent);
    }

    let angle = random_c * TAU + (random_d - 0.5) * 0.35;
    LayoutSample {
        position: Vec3::new(x, 0.06 + random_d * 0.04, z),
        direction: Vec3::new(angle.cos(), 0.0, angle.sin()),
        variation_a: random_a,
        variation_b: random_b,
        variation_c: random_c,
    }
}

pub fn keep_terrain_sample(seed: u32, index: u32, position: Vec3) -> bool {
    let density = terrain_density(position);
    let roll = hash_to_unit(
        seed ^ 0xC0FF_EE11,
        index.wrapping_mul(5).wrapping_add(0x51ED_270B),
    );
    roll < density
}

fn terrain_density(position: Vec3) -> f32 {
    let broad = 0.5
        + 0.5
            * (position.x * 0.075 + position.z * 0.028).sin()
            * (position.z * 0.062 - position.x * 0.021).cos();
    let patch = 0.5
        + 0.5
            * (position.x * 0.145 - position.z * 0.092 + 0.7).cos()
            * (position.z * 0.118 + position.x * 0.037).sin();
    let micro = 0.5 + 0.5 * (position.x * 0.23 + position.z * 0.19).sin();
    (0.36 + broad * 0.30 + patch * 0.24 + micro * 0.18).clamp(0.20, 0.96)
}

fn hash_to_unit(seed: u32, value: u32) -> f32 {
    let state = seed
        .wrapping_add(value.wrapping_mul(0x9E37_79B9))
        .wrapping_add(0x68BC_21EB);
    legacy_mix(state)
}
