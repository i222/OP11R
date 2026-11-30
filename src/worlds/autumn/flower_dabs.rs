//! Autumn flower dabs content generator.

use glam::{Vec2, Vec3};

use crate::{
    engine::contracts::layout::WorldLayout,
    engine::contracts::surface::SurfaceRaster,
    engine::paint::{Dab, DabDynamics, DabLodProfile, DabSemantics},
    engine::world::config::scaled_budget,
    engine::world::seed::legacy_mix,
};

const FLOWER_DAB_TARGET: usize = 960;
const FLOWERS_PER_CLUSTER: usize = 4;
const TREE_GAP: f32 = 1.55;
const PATH_GAP: f32 = 0.68;

const FLOWER_PALETTE: [Vec3; 6] = [
    Vec3::new(0.94, 0.72, 0.16),
    Vec3::new(0.92, 0.32, 0.12),
    Vec3::new(0.78, 0.22, 0.20),
    Vec3::new(0.98, 0.84, 0.38),
    Vec3::new(0.70, 0.30, 0.12),
    Vec3::new(0.90, 0.48, 0.08),
];

pub fn generate(surface: &SurfaceRaster, world_layout: &WorldLayout) -> Vec<Dab> {
    let tree_bases: Vec<Vec2> = world_layout.tree_bases().collect();
    let target = scaled_budget(FLOWER_DAB_TARGET, surface.config().floor_density);
    let cluster_count = target.div_ceil(FLOWERS_PER_CLUSTER);
    let mut dabs = Vec::with_capacity(target);

    for cluster in 0..(cluster_count * 4) {
        if dabs.len() >= target {
            break;
        }

        let center = Vec2::new(
            sample(cluster, 0) * surface.content_extent() * 1.82 - surface.content_extent() * 0.91,
            sample(cluster, 1) * surface.content_extent() * 1.82 - surface.content_extent() * 0.91,
        );
        for flower in 0..FLOWERS_PER_CLUSTER {
            if dabs.len() >= target {
                break;
            }

            let index = cluster * FLOWERS_PER_CLUSTER + flower;
            let position = center
                + Vec2::new(
                    (sample(index, 2) - 0.5) * 0.72,
                    (sample(index, 3) - 0.5) * 0.62,
                );
            if excluded(surface, position.x, position.y, &tree_bases) {
                continue;
            }

            let xz = position;
            let normal = surface.normal_at(xz);
            let angle = sample(index, 4) * std::f32::consts::TAU;
            let planar = Vec3::new(angle.cos(), 0.0, angle.sin());
            let direction = (Vec3::Y * 0.72 + planar * 0.24).normalize();
            let color = FLOWER_PALETTE
                [(sample(index, 8) * FLOWER_PALETTE.len() as f32) as usize % FLOWER_PALETTE.len()];

            dabs.push(Dab {
                position: Vec3::new(position.x, surface.height_at(xz), position.y),
                direction,
                size: Vec2::new(
                    0.035 + sample(index, 5) * 0.045,
                    0.09 + sample(index, 6) * 0.11,
                ),
                color,
                secondary_color: (color * 1.06).min(Vec3::ONE),
                seed: sample(index, 7),
                brush_cell: sample(index, 9) * 8.0,
                normal,
                height: 0.024,
                semantics: DabSemantics::surface_laid()
                    .with_lod_profile(DabLodProfile::FloorStatic)
                    .with_screen_bounds(Vec2::new(2.0, 4.0), Vec2::new(60.0, 160.0)),
                dynamics: DabDynamics::stationary().with_glaze(1.0),
            });
        }
    }

    dabs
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

fn sample(index: usize, channel: u32) -> f32 {
    let state = (index as u32)
        .wrapping_mul(0x9E37_79B9)
        .wrapping_add(channel.wrapping_mul(0x68BC_21EB));
    legacy_mix(state)
}
