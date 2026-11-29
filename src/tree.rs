use glam::{Vec2, Vec3};

use crate::{grid::GridVertex, terrain::Terrain};

const BARK_COLORS: [[f32; 3]; 4] = [
    [0.28, 0.12, 0.045],
    [0.40, 0.18, 0.06],
    [0.52, 0.24, 0.08],
    [0.34, 0.14, 0.04],
];

const LEAF_COLORS: [[f32; 3]; 6] = [
    [0.30, 0.105, 0.025],
    [0.50, 0.18, 0.030],
    [0.72, 0.32, 0.040],
    [0.88, 0.52, 0.075],
    [0.40, 0.16, 0.025],
    [0.62, 0.255, 0.035],
];

pub struct BranchPath {
    pub points: Vec<Vec3>,
    pub radii: Vec<f32>,
}

#[derive(Clone, Copy)]
pub struct TreeInstance {
    pub ground: Vec2,
    pub scale: f32,
    pub lean: Vec2,
    pub seed: u32,
    pub palette_offset: usize,
    pub foliage_density: f32,
}

pub const TREE_INSTANCES: [TreeInstance; 3] = [
    TreeInstance {
        ground: Vec2::new(5.0, 2.0),
        scale: 1.0,
        lean: Vec2::new(0.26, 0.12),
        seed: 11,
        palette_offset: 0,
        foliage_density: 1.02,
    },
    TreeInstance {
        ground: Vec2::new(9.0, -10.0),
        scale: 0.82,
        lean: Vec2::new(-0.38, 0.10),
        seed: 37,
        palette_offset: 2,
        foliage_density: 0.94,
    },
    TreeInstance {
        ground: Vec2::new(-10.0, 14.0),
        scale: 1.16,
        lean: Vec2::new(0.16, -0.34),
        seed: 73,
        palette_offset: 4,
        foliage_density: 1.10,
    },
];

#[derive(Clone, Copy)]
pub struct LeafCluster {
    pub center: Vec3,
    pub radius: Vec3,
    pub palette_offset: usize,
    pub seed: u32,
    pub foliage_density: f32,
}

pub struct TreeLayout {
    pub branches: Vec<BranchPath>,
    pub clusters: Vec<LeafCluster>,
}

pub fn layouts(terrain: &Terrain) -> Vec<TreeLayout> {
    TREE_INSTANCES
        .iter()
        .copied()
        .map(|instance| layout_for(terrain, instance))
        .collect()
}

pub fn base_positions() -> impl Iterator<Item = Vec2> {
    TREE_INSTANCES.iter().map(|instance| instance.ground)
}

fn layout_for(terrain: &Terrain, instance: TreeInstance) -> TreeLayout {
    let ground_y = terrain.height_at(instance.ground) + 0.05;
    let origin = Vec3::new(instance.ground.x, ground_y, instance.ground.y);
    let mut trunk_points = Vec::with_capacity(9);
    let mut trunk_radii = Vec::with_capacity(9);
    for index in 0..9 {
        let u = index as f32 / 8.0;
        let bend = (u * 2.4 + 0.35).sin() * 0.24 * u;
        let local = Vec3::new(bend * 0.7, u * 5.8, bend) * instance.scale;
        let lean =
            Vec3::new(instance.lean.x * u * u, 0.0, instance.lean.y * u * u) * instance.scale;
        trunk_points.push(origin + local + lean);
        trunk_radii.push(0.58 * (1.0 - 0.68 * u) * instance.scale);
    }

    let mut branches = vec![BranchPath {
        points: trunk_points.clone(),
        radii: trunk_radii.clone(),
    }];
    let mut clusters = Vec::with_capacity(20);

    for index in 0..8 {
        let u = 0.33 + index as f32 * 0.07;
        let trunk_index = (u * 8.0).round().clamp(2.0, 7.0) as usize;
        let start = trunk_points[trunk_index];
        let angle = index as f32 * std::f32::consts::TAU / 8.0
            + 0.22 * (index as f32 * 1.73 + instance.seed as f32).sin();
        let length =
            (2.2 + 0.65 * variation(instance.seed.wrapping_add(index as u32))) * instance.scale;
        let end = start
            + Vec3::new(
                angle.cos() * length,
                (0.55 + 0.55 * variation(instance.seed.wrapping_add(index as u32 + 17)))
                    * instance.scale,
                angle.sin() * length,
            );
        let control = start.lerp(end, 0.46)
            + Vec3::new(
                angle.cos() * length * 0.16,
                -0.18,
                angle.sin() * length * 0.16,
            );
        let mut points = Vec::with_capacity(6);
        let mut radii = Vec::with_capacity(6);
        for step in 0..6 {
            let branch_u = step as f32 / 5.0;
            points.push(quadratic(start, control, end, branch_u));
            radii.push(0.25 * (1.0 - 0.78 * branch_u).max(0.1));
        }
        branches.push(BranchPath { points, radii });

        for (lobe_index, branch_u) in [0.68, 1.0].into_iter().enumerate() {
            let center = quadratic(start, control, end, branch_u)
                + Vec3::new(
                    (angle * 2.1 + lobe_index as f32).sin() * 0.25 * instance.scale,
                    0.15 * variation(
                        instance
                            .seed
                            .wrapping_add(index as u32 + lobe_index as u32 + 40),
                    ) * instance.scale,
                    (angle * 1.7 + lobe_index as f32).cos() * 0.25 * instance.scale,
                );
            let size = (0.78
                + 0.22
                    * variation(
                        instance
                            .seed
                            .wrapping_add(index as u32 + lobe_index as u32 + 70),
                    ))
                * instance.scale;
            clusters.push(LeafCluster {
                center,
                radius: Vec3::new(size * 1.15, size, size),
                palette_offset: (instance.palette_offset + index + lobe_index * 2)
                    % LEAF_COLORS.len(),
                seed: instance
                    .seed
                    .wrapping_add(index as u32 * 31 + lobe_index as u32),
                foliage_density: instance.foliage_density,
            });
        }
    }

    let crown = *trunk_points.last().expect("trunk has a crown point");
    for index in 0..4 {
        let angle =
            index as f32 * std::f32::consts::TAU / 4.0 + 0.35 + instance.seed as f32 * 0.003;
        let size = (0.86 + 0.16 * variation(instance.seed.wrapping_add(index as u32 + 100)))
            * instance.scale;
        clusters.push(LeafCluster {
            center: crown
                + Vec3::new(
                    angle.cos() * 0.75 * instance.scale,
                    (0.35 + index as f32 * 0.08) * instance.scale,
                    angle.sin() * 0.75 * instance.scale,
                ),
            radius: Vec3::new(size, size * 0.9, size * 0.92),
            palette_offset: (instance.palette_offset + index + 2) % LEAF_COLORS.len(),
            seed: instance.seed.wrapping_add(300 + index as u32),
            foliage_density: instance.foliage_density,
        });
    }

    TreeLayout { branches, clusters }
}

fn quadratic(start: Vec3, control: Vec3, end: Vec3, t: f32) -> Vec3 {
    let a = start.lerp(control, t);
    let b = control.lerp(end, t);
    a.lerp(b, t)
}

fn variation(seed: u32) -> f32 {
    let value = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    (value as f32 / u32::MAX as f32).fract()
}

pub fn vertices(terrain: &Terrain) -> Vec<GridVertex> {
    let layouts = layouts(terrain);
    let mut vertices = Vec::with_capacity(3_600);

    for layout in layouts {
        for branch in &layout.branches {
            push_tube(&mut vertices, &branch.points, &branch.radii, &BARK_COLORS);
        }
        for cluster in &layout.clusters {
            push_leaf_cluster(
                &mut vertices,
                cluster.center,
                cluster.radius,
                cluster.palette_offset,
            );
        }
    }

    vertices
}

fn push_tube(
    vertices: &mut Vec<GridVertex>,
    points: &[Vec3],
    radii: &[f32],
    colors: &[[f32; 3]; 4],
) {
    const SIDES: usize = 6;
    let mut rings = Vec::with_capacity(points.len());
    let mut reference = Vec3::new(1.0, 0.0, 0.3).normalize();

    for index in 0..points.len() {
        let tangent = if index == 0 {
            (points[1] - points[0]).normalize()
        } else if index + 1 == points.len() {
            (points[index] - points[index - 1]).normalize()
        } else {
            (points[index + 1] - points[index - 1]).normalize()
        };
        let mut normal = reference - tangent * reference.dot(tangent);
        if normal.length_squared() < 0.0001 {
            normal = tangent.cross(Vec3::Y);
        }
        normal = normal.normalize();
        reference = normal;
        let binormal = tangent.cross(normal).normalize();
        let mut ring = [Vec3::ZERO; SIDES];

        for (side, slot) in ring.iter_mut().enumerate() {
            let angle = side as f32 / SIDES as f32 * std::f32::consts::TAU;
            let direction = normal * angle.cos() + binormal * angle.sin();
            *slot = points[index] + direction * radii[index];
        }
        rings.push(ring);
    }

    for ring_index in 0..rings.len().saturating_sub(1) {
        for side in 0..SIDES {
            let next = (side + 1) % SIDES;
            push_quad(
                vertices,
                rings[ring_index][side],
                rings[ring_index][next],
                rings[ring_index + 1][next],
                rings[ring_index + 1][side],
                colors[side % colors.len()],
            );
        }
    }
}

fn push_leaf_cluster(
    vertices: &mut Vec<GridVertex>,
    center: Vec3,
    radius: Vec3,
    palette_offset: usize,
) {
    let top = center + Vec3::Y * radius.y;
    let bottom = center - Vec3::Y * radius.y * 0.78;
    let equator = [
        center + Vec3::X * radius.x,
        center + Vec3::Z * radius.z,
        center - Vec3::X * radius.x,
        center - Vec3::Z * radius.z,
    ];

    for index in 0..4 {
        let next = (index + 1) % 4;
        let color = LEAF_COLORS[(palette_offset + index) % LEAF_COLORS.len()];
        push_triangle(vertices, top, equator[index], equator[next], color);
        push_triangle(
            vertices,
            bottom,
            equator[next],
            equator[index],
            LEAF_COLORS[(palette_offset + index + 2) % LEAF_COLORS.len()],
        );
    }
}

fn push_quad(vertices: &mut Vec<GridVertex>, a: Vec3, b: Vec3, c: Vec3, d: Vec3, color: [f32; 3]) {
    vertices.extend_from_slice(&[
        GridVertex::new(a.to_array(), color),
        GridVertex::new(b.to_array(), color),
        GridVertex::new(c.to_array(), color),
        GridVertex::new(a.to_array(), color),
        GridVertex::new(c.to_array(), color),
        GridVertex::new(d.to_array(), color),
    ]);
}

fn push_triangle(vertices: &mut Vec<GridVertex>, a: Vec3, b: Vec3, c: Vec3, color: [f32; 3]) {
    vertices.extend_from_slice(&[
        GridVertex::new(a.to_array(), color),
        GridVertex::new(b.to_array(), color),
        GridVertex::new(c.to_array(), color),
    ]);
}
