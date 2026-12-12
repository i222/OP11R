//! Autumn tree content generator.

use glam::{Vec2, Vec3};

use crate::engine::contracts::{grid::GridVertex, surface::SurfaceRaster};

const BARK_COLORS: [[f32; 3]; 4] = [
    [0.28, 0.12, 0.045],
    [0.40, 0.18, 0.06],
    [0.52, 0.24, 0.08],
    [0.34, 0.14, 0.04],
];

/// Birch trunks are paper-pale (see `tmp/original-screens/birches.PNG`): the
/// brown palette above made every species read as beech. The black scars are
/// bark dabs; this is only the mesh colour underneath them.
const BIRCH_BARK_COLORS: [[f32; 3]; 4] = [
    [0.86, 0.84, 0.78],
    [0.76, 0.74, 0.69],
    [0.68, 0.66, 0.63],
    [0.81, 0.79, 0.73],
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

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TreeSpecies {
    Beech,
    Birch,
    Oak,
    Maple,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TreeSource {
    Stage1Authored,
    ForestPopulation,
    Landmark,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TreeGeometryDetail {
    Legacy,
    Near,
    Middle,
    Far,
}

impl TreeGeometryDetail {
    pub const fn trunk_rings(self) -> usize {
        match self {
            Self::Legacy | Self::Near => 9,
            Self::Middle => 5,
            Self::Far => 3,
        }
    }

    pub const fn trunk_sides(self) -> usize {
        match self {
            Self::Legacy => 6,
            Self::Near => 9,
            Self::Middle => 7,
            Self::Far => 5,
        }
    }

    pub const fn branch_sides(self) -> usize {
        match self {
            Self::Legacy | Self::Near => 6,
            Self::Middle | Self::Far => 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TreeInstance {
    pub id: u32,
    pub source: TreeSource,
    pub ground: Vec2,
    pub scale: f32,
    pub lean: Vec2,
    pub seed: u32,
    pub palette_offset: usize,
    pub foliage_density: f32,
    pub species: TreeSpecies,
    pub hero: bool,
    pub height_factor: f32,
    pub trunk_radius: f32,
    pub branch_count: usize,
    pub crown_count: usize,
    pub branch_scale: f32,
    pub crown_scale: f32,
    pub geometry_detail: TreeGeometryDetail,
}

pub const TREE_INSTANCES: [TreeInstance; 3] = [
    TreeInstance {
        id: 0,
        source: TreeSource::Stage1Authored,
        ground: Vec2::new(5.0, 2.0),
        scale: 1.0,
        lean: Vec2::new(0.26, 0.12),
        seed: 11,
        palette_offset: 0,
        foliage_density: 1.02,
        species: TreeSpecies::Beech,
        hero: false,
        height_factor: 1.0,
        trunk_radius: 1.0,
        branch_count: 8,
        crown_count: 4,
        branch_scale: 1.0,
        crown_scale: 1.0,
        geometry_detail: TreeGeometryDetail::Legacy,
    },
    TreeInstance {
        id: 1,
        source: TreeSource::Stage1Authored,
        ground: Vec2::new(9.0, -10.0),
        scale: 0.82,
        lean: Vec2::new(-0.38, 0.10),
        seed: 37,
        palette_offset: 2,
        foliage_density: 0.94,
        species: TreeSpecies::Maple,
        hero: false,
        height_factor: 1.0,
        trunk_radius: 1.0,
        branch_count: 8,
        crown_count: 4,
        branch_scale: 1.0,
        crown_scale: 1.0,
        geometry_detail: TreeGeometryDetail::Legacy,
    },
    TreeInstance {
        id: 2,
        source: TreeSource::Stage1Authored,
        ground: Vec2::new(-10.0, 14.0),
        scale: 1.16,
        lean: Vec2::new(0.16, -0.34),
        seed: 73,
        palette_offset: 4,
        foliage_density: 1.10,
        species: TreeSpecies::Birch,
        hero: false,
        height_factor: 1.0,
        trunk_radius: 1.0,
        branch_count: 8,
        crown_count: 4,
        branch_scale: 1.0,
        crown_scale: 1.0,
        geometry_detail: TreeGeometryDetail::Legacy,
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
    pub species: TreeSpecies,
    pub geometry_detail: TreeGeometryDetail,
    pub branches: Vec<BranchPath>,
    pub clusters: Vec<LeafCluster>,
}

pub(crate) type TreeGeometryRange = crate::engine::contracts::GeometryRange;

pub fn layouts_for(surface: &SurfaceRaster, instances: &[TreeInstance]) -> Vec<TreeLayout> {
    instances
        .iter()
        .copied()
        .map(|instance| layout_for(surface, instance))
        .collect()
}

/// The authored Stage 1 trees, placed as they are by the `LegacySinusoid` profile. The Autumn
/// reference wood is planted by `forest.rs` and grown by `forest_grow.rs` instead.
pub fn authored_trees() -> Vec<TreeInstance> {
    TREE_INSTANCES.to_vec()
}

pub fn layout_for(surface: &SurfaceRaster, instance: TreeInstance) -> TreeLayout {
    // Keep the Stage 1 authored offset for the authored trees. Any other instance is buried a
    // little below the sampled surface, so terrain interpolation cannot make its trunk look airborne.
    let ground_offset = if instance.geometry_detail == TreeGeometryDetail::Legacy {
        0.05
    } else {
        -0.30
    };
    let ground_y = surface.height_at(instance.ground) + ground_offset;
    let origin = Vec3::new(instance.ground.x, ground_y, instance.ground.y);
    let ring_count = instance.geometry_detail.trunk_rings();
    let mut trunk_points = Vec::with_capacity(ring_count);
    let mut trunk_radii = Vec::with_capacity(ring_count);
    for index in 0..ring_count {
        let u = index as f32 / (ring_count - 1) as f32;
        let bend = (u * 2.4 + 0.35).sin() * 0.24 * u;
        let local = Vec3::new(bend * 0.7, u * 5.8 * instance.height_factor, bend) * instance.scale;
        let lean =
            Vec3::new(instance.lean.x * u * u, 0.0, instance.lean.y * u * u) * instance.scale;
        trunk_points.push(origin + local + lean);
        trunk_radii.push(0.58 * instance.trunk_radius * (1.0 - 0.68 * u) * instance.scale);
    }

    let mut branches = vec![BranchPath {
        points: trunk_points.clone(),
        radii: trunk_radii.clone(),
    }];
    let branch_count = if instance.geometry_detail.branch_sides() == 0 {
        0
    } else {
        instance.branch_count
    };
    let crown_count = match instance.geometry_detail {
        TreeGeometryDetail::Middle => 7,
        TreeGeometryDetail::Far => 4,
        _ => instance.crown_count,
    };
    let mut clusters = Vec::with_capacity(branch_count * 2 + crown_count);

    let legacy_layout =
        instance.height_factor == 1.0 && instance.branch_count == 8 && instance.crown_count == 4;
    for index in 0..branch_count {
        let fraction = if branch_count <= 1 {
            0.0
        } else {
            index as f32 / (branch_count - 1) as f32
        };
        let u = if legacy_layout {
            0.33 + index as f32 * 0.07
        } else if instance.hero {
            0.20 + fraction * 0.50
        } else {
            0.48 + fraction * 0.45
        };
        let trunk_index = (u * (ring_count - 1) as f32)
            .round()
            .clamp(2.0, (ring_count - 2) as f32) as usize;
        let start = trunk_points[trunk_index];
        let angle = index as f32 * std::f32::consts::TAU / branch_count.max(1) as f32
            + 0.22 * (index as f32 * 1.73 + instance.seed as f32).sin();
        let length = (2.2 * instance.branch_scale
            + 0.65 * variation(instance.seed.wrapping_add(index as u32)))
            * instance.scale;
        let end = start
            + Vec3::new(
                angle.cos() * length,
                (0.55 + 0.55 * variation(instance.seed.wrapping_add(index as u32 + 17)))
                    * instance.scale
                    * instance.branch_scale,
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
                * instance.crown_scale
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
    for index in 0..crown_count {
        let angle = index as f32 * std::f32::consts::TAU / crown_count.max(1) as f32
            + 0.35
            + instance.seed as f32 * 0.003;
        let size = match instance.geometry_detail {
            // The reference deliberately makes the distant blobs larger as
            // it removes touches. Otherwise a Far tree becomes a bare pole
            // before its remaining crown marks can read as a silhouette.
            TreeGeometryDetail::Middle => {
                2.3 + variation(instance.seed.wrapping_add(index as u32 + 100)) * 1.2
            }
            TreeGeometryDetail::Far => {
                3.4 + variation(instance.seed.wrapping_add(index as u32 + 100)) * 1.2
            }
            _ => {
                (0.86 + 0.16 * variation(instance.seed.wrapping_add(index as u32 + 100)))
                    * instance.crown_scale
                    * instance.scale
            }
        };
        let crown_spread = match instance.geometry_detail {
            TreeGeometryDetail::Middle => 1.25,
            TreeGeometryDetail::Far => 1.80,
            _ => 0.75 * instance.crown_scale,
        } * instance.scale;
        let crown_lift = match instance.geometry_detail {
            TreeGeometryDetail::Middle | TreeGeometryDetail::Far => 1.0,
            _ => instance.crown_scale,
        } * instance.scale;
        clusters.push(LeafCluster {
            center: crown
                + Vec3::new(
                    angle.cos() * crown_spread,
                    (0.35 + index as f32 * 0.08) * crown_lift,
                    angle.sin() * crown_spread,
                ),
            radius: Vec3::new(size, size * 0.9, size * 0.92),
            palette_offset: (instance.palette_offset + index + 2) % LEAF_COLORS.len(),
            seed: instance.seed.wrapping_add(300 + index as u32),
            foliage_density: instance.foliage_density,
        });
    }

    TreeLayout {
        // The authored Stage 1 trees carry the brown bark palette.
        species: TreeSpecies::Beech,
        geometry_detail: instance.geometry_detail,
        branches,
        clusters,
    }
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

#[allow(dead_code)]
pub fn vertices_from_layouts(layouts: &[TreeLayout]) -> Vec<GridVertex> {
    vertices_from_layouts_with_ranges(layouts).0
}

pub fn vertices_from_layouts_with_ranges(
    layouts: &[TreeLayout],
) -> (Vec<GridVertex>, Vec<TreeGeometryRange>) {
    let mut vertices = Vec::with_capacity(3_600);
    let mut ranges = Vec::with_capacity(layouts.len());

    for layout in layouts {
        let start = vertices.len();
        for (branch_index, branch) in layout.branches.iter().enumerate() {
            let sides = if branch_index == 0 {
                layout.geometry_detail.trunk_sides()
            } else {
                layout.geometry_detail.branch_sides().max(3)
            };
            let colors = if layout.species == TreeSpecies::Birch {
                &BIRCH_BARK_COLORS
            } else {
                &BARK_COLORS
            };
            push_tube(&mut vertices, &branch.points, &branch.radii, colors, sides);
        }
        // Reference forest renders leaf masses as dabs. Keep the authored
        // Stage 1 mesh unchanged, but do not let Stage 2's large polygonal
        // crown lobes hide the object-owned foliage/core representation.
        if layout.geometry_detail == TreeGeometryDetail::Legacy {
            for cluster in &layout.clusters {
                push_leaf_cluster(
                    &mut vertices,
                    cluster.center,
                    cluster.radius,
                    cluster.palette_offset,
                );
            }
        }
        ranges.push(TreeGeometryRange {
            start,
            count: vertices.len() - start,
        });
    }

    (vertices, ranges)
}

fn push_tube(
    vertices: &mut Vec<GridVertex>,
    points: &[Vec3],
    radii: &[f32],
    colors: &[[f32; 3]; 4],
    sides: usize,
) {
    let sides = sides.max(3);
    let mut rings: Vec<Vec<Vec3>> = Vec::with_capacity(points.len());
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
        let mut ring = Vec::with_capacity(sides);

        for side in 0..sides {
            let angle = side as f32 / sides as f32 * std::f32::consts::TAU;
            let direction = normal * angle.cos() + binormal * angle.sin();
            ring.push(points[index] + direction * radii[index]);
        }
        rings.push(ring);
    }

    for ring_index in 0..rings.len().saturating_sub(1) {
        for side in 0..sides {
            let next = (side + 1) % sides;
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
    let normal = (b - a).cross(c - a).normalize_or_zero();
    let normal = if normal.length_squared() > 0.0001 {
        normal.to_array()
    } else {
        [0.0, 1.0, 0.0]
    };
    vertices.extend_from_slice(&[
        GridVertex::new(a.to_array(), color).with_normal(normal),
        GridVertex::new(b.to_array(), color).with_normal(normal),
        GridVertex::new(c.to_array(), color).with_normal(normal),
        GridVertex::new(a.to_array(), color).with_normal(normal),
        GridVertex::new(c.to_array(), color).with_normal(normal),
        GridVertex::new(d.to_array(), color).with_normal(normal),
    ]);
}

fn push_triangle(vertices: &mut Vec<GridVertex>, a: Vec3, b: Vec3, c: Vec3, color: [f32; 3]) {
    let normal = (b - a).cross(c - a).normalize_or_zero();
    let normal = if normal.length_squared() > 0.0001 {
        normal.to_array()
    } else {
        [0.0, 1.0, 0.0]
    };
    vertices.extend_from_slice(&[
        GridVertex::new(a.to_array(), color).with_normal(normal),
        GridVertex::new(b.to_array(), color).with_normal(normal),
        GridVertex::new(c.to_array(), color).with_normal(normal),
    ]);
}

#[cfg(test)]
mod tests {
    use super::{TREE_INSTANCES, authored_trees};

    #[test]
    fn authored_trees_are_the_stage1_instances() {
        assert_eq!(&authored_trees()[..], &TREE_INSTANCES[..]);
    }
}
