//! Autumn tree floor dabs content generator.

use glam::{Vec2, Vec3};

use super::litter_palette;
use crate::{
    engine::contracts::layout::{WorldLayout, WorldTier},
    engine::contracts::surface::SurfaceRaster,
    engine::paint::{Dab, DabDynamics, DabLodProfile, DabSemantics},
    engine::world::config::scaled_budget,
    engine::world::seed::legacy_mix,
};

const PER_TREE_DAB_TARGET: usize = 1_500;
const TREE_RING_MIN: f32 = 1.70;
const TREE_RING_MAX: f32 = 9.20;
const PATH_GAP: f32 = 0.72;

pub fn generate(surface: &SurfaceRaster, world_layout: &WorldLayout, sun: Vec3) -> Vec<Dab> {
    let mut dabs = Vec::with_capacity(scaled_budget(
        PER_TREE_DAB_TARGET * 3,
        surface.config().dab_density,
    ));

    for (object, base) in world_layout.objects().iter().zip(world_layout.tree_bases()) {
        let tree_index = object.id.0 as usize;
        let target = scaled_budget(
            per_tree_target(object.content_class, object.tier),
            surface.config().floor_density,
        );
        let mut accepted = 0;
        for index in 0..(target * 3) {
            if accepted >= target {
                break;
            }

            let angle = sample(tree_index, index, 0) * std::f32::consts::TAU;
            let radius = TREE_RING_MIN
                + sample(tree_index, index, 1).powf(1.2) * (TREE_RING_MAX - TREE_RING_MIN);
            let position = base + Vec2::new(angle.cos(), angle.sin()) * radius;
            if excluded(surface, position.x, position.y) {
                continue;
            }

            let normal = surface.normal_at(position);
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
            // M4 ports the reference's direct-sun term; M5 will add its tree-shadow factor.
            let lit = (normal.dot(sun) * 2.4).clamp(0.0, 1.0);
            let kind = (sample(tree_index, index, 6) * litter_palette::LIGHT.len() as f32) as usize;
            let other_kind =
                (sample(tree_index, index, 7) * litter_palette::LIGHT.len() as f32) as usize;
            let r = [
                sample(tree_index, index, 10),
                sample(tree_index, index, 11),
                sample(tree_index, index, 12),
                sample(tree_index, index, 13),
            ];
            let q = [
                sample(tree_index, index, 14),
                sample(tree_index, index, 15),
                sample(tree_index, index, 16),
                sample(tree_index, index, 17),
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
                position: Vec3::new(position.x, surface.height_at(position), position.y),
                direction,
                size: Vec2::new(width, length),
                color,
                secondary_color,
                seed: sample(tree_index, index, 5),
                brush_cell: sample(tree_index, index, 9) * 8.0,
                normal,
                height: 0.020,
                semantics: DabSemantics::surface_laid()
                    .with_lod_profile(DabLodProfile::FloorStatic)
                    .with_screen_bounds(Vec2::new(5.0, 9.0), Vec2::new(4_000.0, 4_000.0)),
                dynamics: DabDynamics::stationary().with_glaze(1.0),
            });
            accepted += 1;
        }
    }

    dabs
}

fn per_tree_target(content_class: u32, tier: WorldTier) -> usize {
    match content_class {
        0 => PER_TREE_DAB_TARGET,
        2 => 450,
        1 => match tier {
            WorldTier::Near => 260,
            WorldTier::Middle => 80,
            WorldTier::Far => 24,
        },
        _ => PER_TREE_DAB_TARGET,
    }
}

fn excluded(surface: &SurfaceRaster, x: f32, z: f32) -> bool {
    surface.way_distance(x, z) < surface.config().path_width + PATH_GAP
}

fn sample(tree_index: usize, index: usize, channel: u32) -> f32 {
    let state = (tree_index as u32)
        .wrapping_mul(0xA511_E9B3)
        .wrapping_add((index as u32).wrapping_mul(0x9E37_79B9))
        .wrapping_add(channel.wrapping_mul(0x68BC_21EB));
    legacy_mix(state)
}
