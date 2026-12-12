//! Autumn tree dabs content generator.

use glam::{Vec2, Vec3};

use super::tree::{BranchPath, LeafCluster};
use crate::{
    engine::contracts::layout::{WorldObject, WorldTier},
    engine::paint::{Dab, DabDynamics, DabLodProfile, DabSemantics},
    engine::world::config::scaled_budget,
};

const BARK_PALETTE: [Vec3; 4] = [
    Vec3::new(0.25, 0.10, 0.035),
    Vec3::new(0.40, 0.16, 0.045),
    Vec3::new(0.56, 0.24, 0.06),
    Vec3::new(0.32, 0.12, 0.03),
];

const LEAF_PALETTE: [Vec3; 6] = [
    Vec3::new(0.30, 0.105, 0.025),
    Vec3::new(0.50, 0.18, 0.030),
    Vec3::new(0.72, 0.32, 0.040),
    Vec3::new(0.88, 0.52, 0.075),
    Vec3::new(0.40, 0.16, 0.025),
    Vec3::new(0.62, 0.255, 0.035),
];

const fn bark_semantics() -> DabSemantics {
    DabSemantics::camera_facing().with_screen_bounds(Vec2::new(3.0, 10.0), Vec2::new(120.0, 500.0))
}

const fn leaf_semantics(profile: DabLodProfile) -> DabSemantics {
    DabSemantics::camera_facing()
        .with_screen_bounds(Vec2::new(5.0, 8.0), Vec2::new(64.0, 100.0))
        .with_lod_profile(profile)
}

pub(crate) type TreeDabRange = crate::engine::contracts::DabRange;

#[allow(dead_code)]
pub fn generate(
    objects: &[WorldObject],
    layouts: &[super::tree::TreeLayout],
    density: f32,
) -> Vec<Dab> {
    generate_with_ranges(objects, layouts, density).0
}

pub fn generate_with_ranges(
    objects: &[WorldObject],
    layouts: &[super::tree::TreeLayout],
    density: f32,
) -> (Vec<Dab>, Vec<TreeDabRange>) {
    debug_assert_eq!(objects.len(), layouts.len());
    let mut dabs = Vec::with_capacity(scaled_budget(4_050, density));
    let mut ranges = Vec::with_capacity(objects.len());

    for (object, layout) in objects.iter().zip(layouts) {
        let start = dabs.len();
        for (branch_index, branch) in layout.branches.iter().enumerate() {
            append_bark_dabs(&mut dabs, branch, branch_index, object.tier, density);
        }
        for cluster in &layout.clusters {
            append_leaf_dabs(&mut dabs, cluster, object.tier, density);
        }
        ranges.push(TreeDabRange {
            object_id: object.id,
            start,
            count: dabs.len() - start,
        });
    }

    (dabs, ranges)
}

fn append_bark_dabs(
    dabs: &mut Vec<Dab>,
    branch: &BranchPath,
    branch_index: usize,
    tier: WorldTier,
    density: f32,
) {
    let base_count = match tier {
        WorldTier::Near => {
            if branch_index == 0 {
                92
            } else {
                20
            }
        }
        WorldTier::Middle => {
            if branch_index == 0 {
                36
            } else {
                6
            }
        }
        WorldTier::Far => 0,
    };
    let count = if base_count == 0 {
        0
    } else {
        scaled_budget(base_count, density)
    };

    for index in 0..count {
        let t = (index as f32 + 0.5) / count as f32;
        let (center, radius, tangent) = sample_path(branch, t);
        let angle = index as f32 * 2.399_963 + branch_index as f32 * 0.91;
        let radial = Vec3::new(angle.cos(), 0.18 * (angle * 1.7).sin(), angle.sin()).normalize();
        let normal = radial;
        let direction = tangent - normal * tangent.dot(normal);
        let direction = if direction.length_squared() > 0.0001 {
            direction.normalize()
        } else {
            Vec3::X
        };

        dabs.push(Dab {
            position: center + normal * radius,
            direction,
            size: Vec2::new(
                0.075 + (index % 3) as f32 * 0.018,
                0.30 + (index % 4) as f32 * 0.055,
            ),
            color: BARK_PALETTE[(index + branch_index) % BARK_PALETTE.len()],
            secondary_color: (BARK_PALETTE[(index + branch_index + 1) % BARK_PALETTE.len()] * 1.10)
                .min(Vec3::ONE),
            seed: (index as f32 * 0.37 + branch_index as f32 * 1.13).fract(),
            brush_cell: ((index + branch_index * 2) % 8) as f32,
            normal,
            height: 0.035,
            semantics: bark_semantics(),
            dynamics: DabDynamics::stationary(),
        });
    }
}

fn append_leaf_dabs(dabs: &mut Vec<Dab>, cluster: &LeafCluster, tier: WorldTier, density: f32) {
    let base_count = match tier {
        WorldTier::Near => (48.0 * cluster.foliage_density).round() as usize,
        WorldTier::Middle => (20.0 * cluster.foliage_density).round() as usize,
        WorldTier::Far => (11.0 * cluster.foliage_density).round() as usize,
    };
    let count = scaled_budget(base_count, density);
    for index in 0..count {
        let angle = index as f32 * 2.399_963
            + cluster.palette_offset as f32 * 0.61
            + (crown_hash(cluster.seed, index, 0) - 0.5) * 0.42;
        let vertical =
            -0.55 + (index % 7) as f32 * 0.18 + (crown_hash(cluster.seed, index, 1) - 0.5) * 0.22;
        let radial = Vec3::new(angle.cos(), vertical, angle.sin()).normalize();
        let normal = Vec3::new(
            radial.x / cluster.radius.x,
            radial.y / cluster.radius.y,
            radial.z / cluster.radius.z,
        )
        .normalize();
        let surface_scale = 0.93 + crown_hash(cluster.seed, index, 2) * 0.12;
        let surface = cluster.center
            + Vec3::new(
                radial.x * cluster.radius.x * surface_scale,
                radial.y * cluster.radius.y * surface_scale,
                radial.z * cluster.radius.z * surface_scale,
            )
            + normal * 0.035;
        let stroke_angle = crown_hash(cluster.seed, index, 11) * std::f32::consts::TAU;
        let reference = if normal.y.abs() < 0.92 {
            Vec3::Y
        } else {
            Vec3::X
        };
        let tangent = normal.cross(reference).normalize_or_zero();
        let bitangent = normal.cross(tangent).normalize_or_zero();
        let direction =
            (tangent * stroke_angle.cos() + bitangent * stroke_angle.sin()).normalize_or_zero();
        let direction = if direction.length_squared() > 0.0001 {
            direction
        } else {
            Vec3::X
        };
        let touch = match tier {
            WorldTier::Near => 0.27,
            WorldTier::Middle | WorldTier::Far => 0.40,
        };
        let touch_scale = 1.0 + crown_hash(cluster.seed, index, 14) * 0.60;

        dabs.push(Dab {
            position: surface,
            direction,
            size: Vec2::new(
                cluster.radius.x
                    * touch
                    * (0.62 + crown_hash(cluster.seed, index, 3) * 0.24)
                    * touch_scale,
                cluster.radius.y
                    * touch
                    * (0.82 + crown_hash(cluster.seed, index, 4) * 0.28)
                    * touch_scale,
            ),
            color: LEAF_PALETTE[(cluster.palette_offset
                + crown_hash(cluster.seed, index, 10) as usize)
                % LEAF_PALETTE.len()],
            secondary_color: (LEAF_PALETTE
                [(cluster.palette_offset + index + 1) % LEAF_PALETTE.len()]
                * 1.12)
                .min(Vec3::ONE),
            seed: crown_hash(cluster.seed, index, 5),
            brush_cell: ((index + cluster.palette_offset + cluster.seed as usize) % 8) as f32,
            normal,
            height: 0.028,
            semantics: leaf_semantics(DabLodProfile::Foliage),
            dynamics: DabDynamics::wind(0.9, crown_hash(cluster.seed, index, 12), 1.0)
                .with_gust_pale_back_threshold(crown_hash(cluster.seed, index, 15)),
        });
    }

    let core_count = scaled_budget(
        match tier {
            WorldTier::Near => 4,
            WorldTier::Middle => 2,
            WorldTier::Far => 1,
        },
        density,
    );
    for index in 0..core_count {
        let offset = Vec3::new(
            (crown_hash(cluster.seed, index, 6) - 0.5) * cluster.radius.x * 0.42,
            -cluster.radius.y * (0.10 + crown_hash(cluster.seed, index, 7) * 0.20),
            (crown_hash(cluster.seed, index, 8) - 0.5) * cluster.radius.z * 0.42,
        );
        let color = LEAF_PALETTE[(cluster.palette_offset + 4 + index) % LEAF_PALETTE.len()];
        dabs.push(Dab {
            position: cluster.center + offset,
            direction: Vec3::Y,
            size: Vec2::new(cluster.radius.x * 0.72, cluster.radius.y * 0.88),
            color,
            secondary_color: (color * 0.82).min(Vec3::ONE),
            seed: crown_hash(cluster.seed, index, 9),
            brush_cell: ((cluster.palette_offset + index + 4 + cluster.seed as usize) % 8) as f32,
            normal: Vec3::Y,
            height: 0.020,
            semantics: leaf_semantics(DabLodProfile::FoliageCore),
            dynamics: DabDynamics::wind(0.45, crown_hash(cluster.seed, index, 13), 0.8),
        });
    }
}

fn crown_hash(seed: u32, index: usize, channel: u32) -> f32 {
    let value = seed
        .wrapping_add((index as u32).wrapping_mul(0x9E37_79B9))
        .wrapping_add(channel.wrapping_mul(0x68BC_21EB));
    let mixed = value ^ (value >> 16);
    mixed as f32 / u32::MAX as f32
}

fn sample_path(branch: &BranchPath, t: f32) -> (Vec3, f32, Vec3) {
    let segments = branch.points.len().saturating_sub(1);
    let scaled = t.clamp(0.0, 1.0) * segments as f32;
    let index = (scaled.floor() as usize).min(segments.saturating_sub(1));
    let local = scaled - index as f32;
    let next = index + 1;
    let center = branch.points[index].lerp(branch.points[next], local);
    let radius = branch.radii[index] + (branch.radii[next] - branch.radii[index]) * local;
    let tangent = (branch.points[next] - branch.points[index]).normalize();
    (center, radius, tangent)
}

#[cfg(test)]
mod tests {
    use super::{append_leaf_dabs, crown_hash};
    use crate::{
        engine::{contracts::layout::WorldTier, paint::DabLodProfile},
        worlds::autumn::tree::LeafCluster,
    };
    use glam::Vec3;

    #[test]
    fn authored_canopy_dabs_store_stable_thresholds_and_disable_them_for_cores() {
        let cluster = LeafCluster {
            center: Vec3::new(1.0, 5.0, -2.0),
            radius: Vec3::new(2.0, 3.0, 2.0),
            palette_offset: 1,
            seed: 37,
            foliage_density: 1.0,
        };
        let mut dabs = Vec::new();

        append_leaf_dabs(&mut dabs, &cluster, WorldTier::Near, 1.0);

        assert_eq!(dabs.len(), 52);
        for (index, dab) in dabs[..48].iter().enumerate() {
            assert_eq!(dab.semantics.lod_profile, DabLodProfile::Foliage);
            assert_eq!(
                dab.dynamics.gust_pale_back_threshold,
                crown_hash(cluster.seed, index, 15)
            );
        }
        assert!(dabs[48..].iter().all(|dab| dab.semantics.lod_profile
            == DabLodProfile::FoliageCore
            && dab.dynamics.gust_pale_back_threshold < 0.0));
    }
}
