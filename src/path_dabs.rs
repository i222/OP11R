use glam::{Vec2, Vec3};

use crate::{dab::Dab, terrain::Terrain, world_config::WORLD_CONFIG, world_slice::path_center_x};

const PATH_DAB_COUNT: usize = 4_200;

const PATH_PALETTE: [Vec3; 4] = [
    Vec3::new(0.24, 0.105, 0.045),
    Vec3::new(0.34, 0.15, 0.065),
    Vec3::new(0.46, 0.22, 0.08),
    Vec3::new(0.58, 0.31, 0.11),
];

pub fn generate(terrain: &Terrain) -> Vec<Dab> {
    let mut dabs = Vec::with_capacity(PATH_DAB_COUNT);

    for index in 0..PATH_DAB_COUNT {
        let t = (index as f32 + 0.5) / PATH_DAB_COUNT as f32;
        let z = WORLD_CONFIG.path_start_z
            + (WORLD_CONFIG.path_end_z - WORLD_CONFIG.path_start_z) * t
            + (hash(index, 0) - 0.5) * 0.55;
        let lateral = (hash(index, 1) * 2.0 - 1.0) * WORLD_CONFIG.path_width * 0.86;
        let x = path_center_x(z) + lateral;
        let xz = Vec2::new(x, z);
        let normal = terrain.normal_at(xz);
        let tangent = path_tangent(terrain, z);
        let direction = (tangent - normal * tangent.dot(normal)).normalize_or_zero();
        let direction = if direction.length_squared() > 0.0001 {
            direction
        } else {
            Vec3::Z
        };
        let color = PATH_PALETTE
            [(hash(index, 6) * PATH_PALETTE.len() as f32) as usize % PATH_PALETTE.len()];

        dabs.push(Dab {
            position: Vec3::new(x, terrain.height_at(xz), z),
            direction,
            size: Vec2::new(0.16 + hash(index, 2) * 0.14, 0.58 + hash(index, 3) * 0.60),
            color,
            secondary_color: (color * (1.04 + hash(index, 4) * 0.12)).min(Vec3::ONE),
            seed: hash(index, 5),
            brush_cell: hash(index, 7) * 8.0,
            normal,
            height: 0.024,
        });
    }

    dabs
}

fn path_tangent(terrain: &Terrain, z: f32) -> Vec3 {
    let sample = 0.2;
    let before = Vec2::new(path_center_x(z - sample), z - sample);
    let after = Vec2::new(path_center_x(z + sample), z + sample);
    let before_y = terrain.height_at(before);
    let after_y = terrain.height_at(after);
    Vec3::new(after.x - before.x, after_y - before_y, after.y - before.y).normalize()
}

fn hash(index: usize, channel: u32) -> f32 {
    let mut state = (index as u32)
        .wrapping_mul(0x9E37_79B9)
        .wrapping_add(channel.wrapping_mul(0x68BC_21EB));
    state ^= state >> 16;
    state = state.wrapping_mul(0x7FEB_352D);
    state ^= state >> 15;
    state = state.wrapping_mul(0x846C_A68B);
    state ^= state >> 16;
    state as f32 / u32::MAX as f32
}
