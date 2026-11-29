use glam::{Vec2, Vec3};

use crate::{
    dab::Dab, terrain::Terrain, tree, world_config::WORLD_CONFIG, world_slice::path_center_x,
};

const PER_TREE_DAB_TARGET: usize = 1_500;
const TREE_RING_MIN: f32 = 1.70;
const TREE_RING_MAX: f32 = 9.20;
const PATH_GAP: f32 = 0.72;

const TREE_FLOOR_PALETTE: [Vec3; 8] = [
    Vec3::new(0.20, 0.29, 0.075),
    Vec3::new(0.31, 0.34, 0.075),
    Vec3::new(0.44, 0.31, 0.055),
    Vec3::new(0.60, 0.26, 0.035),
    Vec3::new(0.74, 0.39, 0.050),
    Vec3::new(0.86, 0.56, 0.080),
    Vec3::new(0.34, 0.22, 0.040),
    Vec3::new(0.25, 0.38, 0.095),
];

pub fn generate(terrain: &Terrain) -> Vec<Dab> {
    let mut dabs = Vec::with_capacity(PER_TREE_DAB_TARGET * 3);

    for (tree_index, base) in tree::base_positions().enumerate() {
        let mut accepted = 0;
        for index in 0..(PER_TREE_DAB_TARGET * 3) {
            if accepted >= PER_TREE_DAB_TARGET {
                break;
            }

            let angle = sample(tree_index, index, 0) * std::f32::consts::TAU;
            let radius = TREE_RING_MIN
                + sample(tree_index, index, 1).powf(1.2) * (TREE_RING_MAX - TREE_RING_MIN);
            let position = base + Vec2::new(angle.cos(), angle.sin()) * radius;
            if excluded(position.x, position.y) {
                continue;
            }

            let normal = terrain.normal_at(position);
            let stroke_angle = sample(tree_index, index, 8) * std::f32::consts::TAU;
            let planar = Vec3::new(stroke_angle.cos(), 0.0, stroke_angle.sin());
            let tangent = planar - normal * planar.dot(normal);
            let direction = if tangent.length_squared() > 0.0001 {
                tangent.normalize()
            } else {
                Vec3::X
            };
            let size_band = index % 14;
            let (width, length) = if size_band < 2 {
                (
                    0.20 + sample(tree_index, index, 2) * 0.22,
                    0.52 + sample(tree_index, index, 3) * 0.48,
                )
            } else if size_band < 6 {
                (
                    0.11 + sample(tree_index, index, 2) * 0.15,
                    0.27 + sample(tree_index, index, 3) * 0.30,
                )
            } else {
                (
                    0.050 + sample(tree_index, index, 2) * 0.085,
                    0.13 + sample(tree_index, index, 3) * 0.22,
                )
            };
            let color = TREE_FLOOR_PALETTE[(sample(tree_index, index, 6)
                * TREE_FLOOR_PALETTE.len() as f32)
                as usize
                % TREE_FLOOR_PALETTE.len()];

            dabs.push(Dab {
                position: Vec3::new(position.x, terrain.height_at(position), position.y),
                direction,
                size: Vec2::new(width, length),
                color,
                secondary_color: (color * (0.94 + sample(tree_index, index, 4) * 0.18))
                    .min(Vec3::ONE),
                seed: sample(tree_index, index, 5),
                brush_cell: sample(tree_index, index, 9) * 8.0,
                normal,
                height: 0.020,
            });
            accepted += 1;
        }
    }

    dabs
}

fn excluded(x: f32, z: f32) -> bool {
    (x - path_center_x(z)).abs() < WORLD_CONFIG.path_width + PATH_GAP
}

fn sample(tree_index: usize, index: usize, channel: u32) -> f32 {
    let mut state = (tree_index as u32)
        .wrapping_mul(0xA511_E9B3)
        .wrapping_add((index as u32).wrapping_mul(0x9E37_79B9))
        .wrapping_add(channel.wrapping_mul(0x68BC_21EB));
    state ^= state >> 16;
    state = state.wrapping_mul(0x7FEB_352D);
    state ^= state >> 15;
    state = state.wrapping_mul(0x846C_A68B);
    state ^= state >> 16;
    state as f32 / u32::MAX as f32
}
