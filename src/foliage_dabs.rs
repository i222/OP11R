use glam::{Vec2, Vec3};

use crate::{
    dab::Dab, terrain::Terrain, tree, world_config::WORLD_CONFIG, world_slice::path_center_x,
};

const LEAF_DAB_TARGET: usize = 1_350;
const GRASS_DAB_TARGET: usize = 45_000;
const PATH_GAP: f32 = 0.65;
const TREE_GAP: f32 = 1.35;

const GROUND_LEAF_PALETTE: [Vec3; 6] = [
    Vec3::new(0.30, 0.20, 0.045),
    Vec3::new(0.46, 0.22, 0.035),
    Vec3::new(0.64, 0.30, 0.035),
    Vec3::new(0.78, 0.43, 0.055),
    Vec3::new(0.88, 0.58, 0.090),
    Vec3::new(0.34, 0.29, 0.075),
];

const GRASS_PALETTE: [Vec3; 8] = [
    Vec3::new(0.16, 0.30, 0.09),
    Vec3::new(0.22, 0.39, 0.11),
    Vec3::new(0.30, 0.45, 0.13),
    Vec3::new(0.38, 0.42, 0.12),
    Vec3::new(0.48, 0.40, 0.10),
    Vec3::new(0.24, 0.33, 0.08),
    Vec3::new(0.42, 0.32, 0.08),
    Vec3::new(0.19, 0.25, 0.07),
];

pub fn generate(terrain: &Terrain) -> Vec<Dab> {
    let tree_bases = tree_bases();
    let mut dabs = Vec::with_capacity(LEAF_DAB_TARGET + GRASS_DAB_TARGET);
    append_ground_leaves(&mut dabs, terrain, &tree_bases);
    append_grass(&mut dabs, terrain, &tree_bases);
    dabs
}

fn append_ground_leaves(dabs: &mut Vec<Dab>, terrain: &Terrain, tree_bases: &[Vec2]) {
    let mut accepted = 0;
    for index in 0..(LEAF_DAB_TARGET * 8) {
        if accepted >= LEAF_DAB_TARGET {
            break;
        }
        let x = hash(index, 0) * terrain.extent * 1.88 - terrain.extent * 0.94;
        let z = hash(index, 1) * terrain.extent * 1.88 - terrain.extent * 0.94;
        if excluded(x, z, tree_bases) {
            continue;
        }

        let xz = Vec2::new(x, z);
        let normal = terrain.normal_at(xz);
        let angle = hash(index, 2) * std::f32::consts::TAU;
        let radial = Vec3::new(angle.cos(), 0.22, angle.sin()).normalize();
        let direction = (radial - normal * radial.dot(normal)).normalize_or_zero();
        let direction = if direction.length_squared() > 0.0001 {
            direction
        } else {
            Vec3::X
        };
        let color = GROUND_LEAF_PALETTE[(hash(index, 8) * GROUND_LEAF_PALETTE.len() as f32)
            as usize
            % GROUND_LEAF_PALETTE.len()];

        dabs.push(Dab {
            position: Vec3::new(x, terrain.height_at(xz), z),
            direction,
            size: Vec2::new(
                if accepted % 9 == 0 {
                    0.22 + hash(index, 3) * 0.16
                } else {
                    0.075 + hash(index, 3) * 0.12
                },
                if accepted % 9 == 0 {
                    0.42 + hash(index, 4) * 0.36
                } else {
                    0.16 + hash(index, 4) * 0.24
                },
            ),
            color,
            secondary_color: (color * (0.86 + hash(index, 5) * 0.20)).min(Vec3::ONE),
            seed: hash(index, 6),
            brush_cell: hash(index, 9) * 8.0,
            normal,
            height: 0.016,
        });
        accepted += 1;
    }
}

fn append_grass(dabs: &mut Vec<Dab>, terrain: &Terrain, tree_bases: &[Vec2]) {
    let mut accepted = 0;
    for index in 0..(GRASS_DAB_TARGET * 8) {
        if accepted >= GRASS_DAB_TARGET {
            break;
        }
        let cluster = index / 5;
        let center_x = hash(cluster + 700, 0) * terrain.extent * 1.88 - terrain.extent * 0.94;
        let center_z = hash(cluster + 700, 1) * terrain.extent * 1.88 - terrain.extent * 0.94;
        let x = center_x + (hash(index + 700, 2) - 0.5) * 1.65;
        let z = center_z + (hash(index + 700, 3) - 0.5) * 1.45;
        if excluded(x, z, tree_bases) {
            continue;
        }

        let xz = Vec2::new(x, z);
        let normal = terrain.normal_at(xz);
        let angle = hash(index + 700, 4) * std::f32::consts::TAU;
        let planar = Vec3::new(angle.cos(), 0.0, angle.sin());
        let level = index % 12;
        let (height, lean, width) = if level < 4 {
            (
                0.24 + hash(index + 700, 5) * 0.14,
                0.20 + hash(index + 700, 6) * 0.10,
                0.035 + hash(index + 700, 7) * 0.035,
            )
        } else if level < 9 {
            (
                0.45 + hash(index + 700, 5) * 0.27,
                0.16 + hash(index + 700, 6) * 0.10,
                0.045 + hash(index + 700, 7) * 0.045,
            )
        } else {
            (
                0.78 + hash(index + 700, 5) * 0.40,
                0.10 + hash(index + 700, 6) * 0.10,
                0.055 + hash(index + 700, 7) * 0.055,
            )
        };
        let direction = (Vec3::Y * (0.82 + height * 0.16) + planar * lean).normalize();
        let color = GRASS_PALETTE
            [(hash(index + 700, 8) * GRASS_PALETTE.len() as f32) as usize % GRASS_PALETTE.len()];
        dabs.push(Dab {
            position: Vec3::new(x, terrain.height_at(xz), z),
            direction,
            size: Vec2::new(width, height),
            color,
            secondary_color: (color * 1.08).min(Vec3::ONE),
            seed: hash(index + 700, 4),
            brush_cell: hash(index + 700, 9) * 8.0,
            normal,
            height: 0.014,
        });
        accepted += 1;
    }
}

fn tree_bases() -> Vec<Vec2> {
    tree::base_positions().collect()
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
