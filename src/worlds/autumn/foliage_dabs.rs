//! Autumn foliage dabs content generator.

use glam::{Vec2, Vec3};

use super::litter_palette;
use crate::{
    engine::contracts::layout::WorldLayout,
    engine::contracts::surface::SurfaceRaster,
    engine::paint::{Dab, DabDynamics, DabLodProfile, DabSemantics},
    engine::world::config::scaled_budget,
    engine::world::seed::legacy_mix,
};

const LEAF_DAB_TARGET: usize = 1_350;
const GRASS_DAB_TARGET: usize = 45_000;
const PATH_GAP: f32 = 0.65;
const TREE_GAP: f32 = 1.35;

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

pub fn generate(surface: &SurfaceRaster, world_layout: &WorldLayout, sun: Vec3) -> Vec<Dab> {
    let tree_bases: Vec<Vec2> = world_layout.tree_bases().collect();
    let leaf_target = scaled_budget(LEAF_DAB_TARGET, surface.config().floor_density);
    let grass_target = scaled_budget(GRASS_DAB_TARGET, surface.config().floor_density);
    let mut dabs = Vec::with_capacity(leaf_target + grass_target);
    append_ground_leaves(&mut dabs, surface, &tree_bases, leaf_target, sun);
    append_grass(&mut dabs, surface, &tree_bases, grass_target);
    dabs
}

fn append_ground_leaves(
    dabs: &mut Vec<Dab>,
    surface: &SurfaceRaster,
    tree_bases: &[Vec2],
    target: usize,
    sun: Vec3,
) {
    let mut accepted = 0;
    for index in 0..(target * 8) {
        if accepted >= target {
            break;
        }
        let x = hash(index, 0) * surface.content_extent() * 1.88 - surface.content_extent() * 0.94;
        let z = hash(index, 1) * surface.content_extent() * 1.88 - surface.content_extent() * 0.94;
        if excluded(surface, x, z, tree_bases) {
            continue;
        }

        let xz = Vec2::new(x, z);
        let normal = surface.normal_at(xz);
        let angle = hash(index, 2) * std::f32::consts::TAU;
        let radial = Vec3::new(angle.cos(), 0.22, angle.sin()).normalize();
        let direction = (radial - normal * radial.dot(normal)).normalize_or_zero();
        let direction = if direction.length_squared() > 0.0001 {
            direction
        } else {
            Vec3::X
        };
        // M4 ports the reference's direct-sun term; M5 will add its tree-shadow factor.
        let lit = (normal.dot(sun) * 2.4).clamp(0.0, 1.0);
        let kind = (hash(index, 8) * litter_palette::LIGHT.len() as f32) as usize;
        let other_kind = (hash(index, 14) * litter_palette::LIGHT.len() as f32) as usize;
        let r = [
            hash(index, 10),
            hash(index, 11),
            hash(index, 12),
            hash(index, 13),
        ];
        let q = [
            hash(index, 15),
            hash(index, 16),
            hash(index, 17),
            hash(index, 18),
        ];
        let color = litter_palette::jitter(
            litter_palette::paint3(kind, lit, r[0]),
            Vec3::new(r[3], r[2], r[1]),
            0.5,
        );
        let secondary_color = litter_palette::jitter(
            litter_palette::paint3(other_kind, lit, q[3]),
            Vec3::new(q[3], q[2], q[1]),
            0.5,
        );

        dabs.push(Dab {
            position: Vec3::new(x, surface.height_at(xz), z),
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
            secondary_color,
            seed: hash(index, 6),
            brush_cell: hash(index, 9) * 8.0,
            normal,
            height: 0.016,
            semantics: DabSemantics::surface_laid()
                .with_lod_profile(DabLodProfile::FloorStatic)
                .with_screen_bounds(Vec2::new(5.0, 9.0), Vec2::new(4_000.0, 4_000.0)),
            dynamics: DabDynamics::stationary().with_glaze(1.0),
        });
        accepted += 1;
    }
}

fn append_grass(dabs: &mut Vec<Dab>, surface: &SurfaceRaster, tree_bases: &[Vec2], target: usize) {
    let mut accepted = 0;
    for index in 0..(target * 8) {
        if accepted >= target {
            break;
        }
        let cluster = index / 5;
        let center_x = hash(cluster + 700, 0) * surface.content_extent() * 1.88
            - surface.content_extent() * 0.94;
        let center_z = hash(cluster + 700, 1) * surface.content_extent() * 1.88
            - surface.content_extent() * 0.94;
        let x = center_x + (hash(index + 700, 2) - 0.5) * 1.65;
        let z = center_z + (hash(index + 700, 3) - 0.5) * 1.45;
        if excluded(surface, x, z, tree_bases) {
            continue;
        }

        let xz = Vec2::new(x, z);
        let normal = surface.normal_at(xz);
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
            position: Vec3::new(x, surface.height_at(xz), z),
            direction,
            size: Vec2::new(width, height),
            color,
            secondary_color: (color * 1.08).min(Vec3::ONE),
            seed: hash(index + 700, 4),
            brush_cell: hash(index + 700, 9) * 8.0,
            normal,
            height: 0.014,
            semantics: DabSemantics::surface_laid()
                .with_lod_profile(DabLodProfile::FloorStatic)
                .with_screen_bounds(Vec2::new(2.5, 12.0), Vec2::new(60.0, 420.0)),
            dynamics: DabDynamics::wind(0.68, hash(index + 700, 12), 0.9).with_glaze(1.0),
        });
        accepted += 1;
    }
}

fn excluded(surface: &SurfaceRaster, x: f32, z: f32, tree_bases: &[Vec2]) -> bool {
    if surface.way_distance(x, z) < surface.config().path_width + PATH_GAP {
        return true;
    }
    let position = Vec2::new(x, z);
    tree_bases
        .iter()
        .any(|base| position.distance(*base) < TREE_GAP)
}

fn hash(index: usize, channel: u32) -> f32 {
    let state = (index as u32)
        .wrapping_mul(0x9E37_79B9)
        .wrapping_add(channel.wrapping_mul(0x68BC_21EB));
    legacy_mix(state)
}
