use glam::{Vec2, Vec3};

use crate::{
    dab::Dab, terrain::Terrain, tree, world_config::WORLD_CONFIG, world_slice::path_center_x,
};

const UNDERGROWTH_DAB_TARGET: usize = 18_000;
const PATH_GAP: f32 = 0.85;
const TREE_GAP: f32 = 1.55;

const UNDERGROWTH_PALETTE: [Vec3; 6] = [
    Vec3::new(0.16, 0.24, 0.075),
    Vec3::new(0.22, 0.36, 0.09),
    Vec3::new(0.32, 0.42, 0.10),
    Vec3::new(0.46, 0.38, 0.085),
    Vec3::new(0.58, 0.30, 0.055),
    Vec3::new(0.34, 0.24, 0.045),
];

pub fn generate(terrain: &Terrain) -> Vec<Dab> {
    let tree_bases: Vec<Vec2> = tree::base_positions().collect();
    let mut dabs = Vec::with_capacity(UNDERGROWTH_DAB_TARGET);
    let clump_count = UNDERGROWTH_DAB_TARGET / 5;

    for clump in 0..(clump_count * 2) {
        let center = Vec2::new(
            sample(clump, 0) * terrain.extent * 1.82 - terrain.extent * 0.91,
            sample(clump, 1) * terrain.extent * 1.82 - terrain.extent * 0.91,
        );
        for blade in 0..5 {
            if dabs.len() >= UNDERGROWTH_DAB_TARGET {
                return dabs;
            }

            let index = clump * 5 + blade;
            let position = center
                + Vec2::new(
                    (sample(index, 2) - 0.5) * 1.05,
                    (sample(index, 3) - 0.5) * 0.90,
                );
            if excluded(position.x, position.y, &tree_bases) {
                continue;
            }

            let normal = terrain.normal_at(position);
            let angle = sample(index, 4) * std::f32::consts::TAU;
            let planar = Vec3::new(angle.cos(), 0.0, angle.sin());
            let tangent = (planar - normal * planar.dot(normal)).normalize_or_zero();
            let tangent = if tangent.length_squared() > 0.0001 {
                tangent
            } else {
                Vec3::X
            };
            let level = index % 10;
            let (height, lean, width) = if level < 3 {
                (
                    0.32 + sample(index, 5) * 0.18,
                    0.24 + sample(index, 6) * 0.10,
                    0.045 + sample(index, 7) * 0.035,
                )
            } else if level < 8 {
                (
                    0.54 + sample(index, 5) * 0.28,
                    0.18 + sample(index, 6) * 0.10,
                    0.055 + sample(index, 7) * 0.045,
                )
            } else {
                (
                    0.88 + sample(index, 5) * 0.42,
                    0.12 + sample(index, 6) * 0.10,
                    0.065 + sample(index, 7) * 0.055,
                )
            };
            let direction = (Vec3::Y * (0.84 + height * 0.12) + tangent * lean).normalize();
            let color = UNDERGROWTH_PALETTE[(sample(index, 10) * UNDERGROWTH_PALETTE.len() as f32)
                as usize
                % UNDERGROWTH_PALETTE.len()];

            dabs.push(Dab {
                position: Vec3::new(position.x, terrain.height_at(position), position.y),
                direction,
                size: Vec2::new(width, height),
                color,
                secondary_color: (color * (1.04 + sample(index, 8) * 0.14)).min(Vec3::ONE),
                seed: sample(index, 9),
                brush_cell: sample(index, 11) * 8.0,
                normal,
                height: 0.020,
            });
        }
    }

    dabs
}

fn excluded(x: f32, z: f32, tree_bases: &[Vec2]) -> bool {
    if (x - path_center_x(z)).abs() < WORLD_CONFIG.path_width + PATH_GAP {
        return true;
    }
    let position = Vec2::new(x, z);
    tree_bases
        .iter()
        .any(|base| position.distance(*base) < TREE_GAP)
}

fn sample(index: usize, channel: u32) -> f32 {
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
