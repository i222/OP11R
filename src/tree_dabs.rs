use glam::{Vec2, Vec3};

use crate::{
    dab::Dab,
    terrain::Terrain,
    tree::{BranchPath, LeafCluster, layouts},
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

pub fn generate(terrain: &Terrain) -> Vec<Dab> {
    let layouts = layouts(terrain);
    let mut dabs = Vec::with_capacity(4_050);

    for layout in layouts {
        for (branch_index, branch) in layout.branches.iter().enumerate() {
            append_bark_dabs(&mut dabs, branch, branch_index);
        }
        for cluster in layout.clusters {
            append_leaf_dabs(&mut dabs, &cluster);
        }
    }

    dabs
}

fn append_bark_dabs(dabs: &mut Vec<Dab>, branch: &BranchPath, branch_index: usize) {
    let count = if branch_index == 0 { 92 } else { 20 };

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
        });
    }
}

fn append_leaf_dabs(dabs: &mut Vec<Dab>, cluster: &LeafCluster) {
    let count = ((48.0 * cluster.foliage_density).round() as usize).clamp(42, 56);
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

        dabs.push(Dab {
            position: surface,
            direction,
            size: Vec2::new(
                0.16 + crown_hash(cluster.seed, index, 3) * 0.055,
                0.30 + crown_hash(cluster.seed, index, 4) * 0.20,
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
        });
    }

    for index in 0..4 {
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
