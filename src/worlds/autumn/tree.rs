//! Autumn tree content generator.

use glam::{Vec2, Vec3};

use crate::{
    engine::contracts::grid::GridVertex, engine::contracts::surface::SurfaceRaster,
    engine::world::config::PathProfile, engine::world::noise, engine::world::seed::SeedStream,
};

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

/// Builds the authored Stage 1 trees plus the deterministic reference Autumn
/// population. Authored compatibility objects remain first for legacy
/// consumers, while each generated instance carries an ID derived from its
/// stable grid cell (or an explicit landmark namespace).
pub fn population(surface: &SurfaceRaster, forest_stream: SeedStream) -> Vec<TreeInstance> {
    let mut trees = TREE_INSTANCES.to_vec();
    let config = surface.config();
    if config.path_profile != PathProfile::ReferenceSpline {
        return trees;
    }

    const GRID_STEP: f32 = 7.2;
    let mut cell = 0_u64;
    for gz in -40..=40 {
        for gx in -40..=40 {
            let sample_index = cell * 8;
            if forest_stream.sample(sample_index + 7) > config.forest_density {
                cell += 1;
                continue;
            }
            let x = (gx as f32 + 0.15 + forest_stream.sample(sample_index) * 0.70) * GRID_STEP;
            let z = (gz as f32 + 0.15 + forest_stream.sample(sample_index + 1) * 0.70) * GRID_STEP
                - 8.0;
            cell += 1;

            if x.abs() > surface.extent() - 4.0 || z.abs() > surface.extent() - 4.0 {
                continue;
            }

            let corridor = config.forest_corridor_distance(x, z);
            if corridor > 185.0 || forest_stream.sample(sample_index + 2) > 0.84 {
                continue;
            }

            let way_distance = if corridor < 60.0 {
                surface.way_distance(x, z)
            } else {
                99.0
            };
            let classification = surface.classification_at(Vec2::new(x, z));
            if way_distance < 2.7 || classification.openness > 0.25 {
                continue;
            }

            // Keep species in broad deterministic stands, as in the reference,
            // while reserving a small fraction of cells for old oaks.
            let stand = noise::perlin(x / 46.0 + 5.0, z / 46.0 - 3.0);
            let other = noise::perlin(x / 31.0 - 7.0, z / 31.0 + 2.0);
            let species = if stand > 0.42 {
                TreeSpecies::Birch
            } else if other > 0.5 {
                TreeSpecies::Maple
            } else if forest_stream.sample(sample_index + 3) < 0.04 {
                TreeSpecies::Oak
            } else {
                TreeSpecies::Beech
            };
            let tier_detail = if corridor < 40.0 {
                0
            } else if corridor < 92.0 {
                1
            } else {
                2
            };
            let seed = forest_stream
                .legacy_u32()
                .wrapping_add((cell as u32).wrapping_mul(0x9E37_79B9));
            trees.push(populated_instance(
                PopulationPlacement {
                    id: 3 + (cell as u32),
                    source: TreeSource::ForestPopulation,
                    ground: Vec2::new(x, z),
                    tier_detail,
                    seed,
                    size_sample: forest_stream.sample(sample_index + 4),
                    lean_sample: forest_stream.sample(sample_index + 5),
                },
                species,
            ));
        }
    }

    // These landmarks are explicit rather than left to the stochastic grid:
    // their identity and placement must survive changes to forest density.
    let hero = Vec2::new(config.clearing_x + 3.0, config.clearing_z - 2.0);
    trees.push(TreeInstance {
        id: u32::MAX - 3,
        source: TreeSource::Landmark,
        ground: hero,
        scale: 1.0,
        lean: Vec2::new(0.03, -0.02),
        seed: 77,
        palette_offset: 0,
        foliage_density: 1.0,
        species: TreeSpecies::Oak,
        hero: true,
        height_factor: 4.0,
        trunk_radius: 1.65,
        branch_count: 9,
        crown_count: 8,
        branch_scale: 2.0,
        crown_scale: 2.4,
        geometry_detail: TreeGeometryDetail::Near,
    });

    let start_x = config.path_center_x(78.0);
    for (index, (x_offset, z_offset, height_factor)) in [(-5.5, -13.0, 3.5), (6.2, -19.0, 3.1)]
        .into_iter()
        .enumerate()
    {
        trees.push(TreeInstance {
            id: u32::MAX - 1 - index as u32,
            source: TreeSource::Landmark,
            ground: Vec2::new(start_x + x_offset, 78.0 + z_offset),
            scale: 1.0,
            lean: if index == 0 {
                Vec2::new(0.03, -0.02)
            } else {
                Vec2::new(-0.02, 0.03)
            },
            seed: 700 + index as u32,
            palette_offset: index,
            foliage_density: 1.0,
            species: TreeSpecies::Beech,
            hero: false,
            height_factor,
            trunk_radius: 1.15,
            branch_count: 6,
            crown_count: 4,
            branch_scale: 1.35,
            crown_scale: 1.35,
            geometry_detail: TreeGeometryDetail::Near,
        });
    }

    trees
}

struct PopulationPlacement {
    id: u32,
    source: TreeSource,
    ground: Vec2,
    tier_detail: u8,
    seed: u32,
    size_sample: f32,
    lean_sample: f32,
}

fn populated_instance(placement: PopulationPlacement, species: TreeSpecies) -> TreeInstance {
    let PopulationPlacement {
        id,
        source,
        ground,
        tier_detail,
        seed,
        size_sample,
        lean_sample,
    } = placement;
    let (height_factor, trunk_radius, branch_scale, crown_scale, palette_offset) = match species {
        TreeSpecies::Birch => (
            2.6 + size_sample * 1.0,
            0.24 + size_sample * 0.14,
            0.85,
            0.95,
            4,
        ),
        TreeSpecies::Oak => (
            3.3 + size_sample * 0.7,
            1.30 + size_sample * 0.50,
            2.2,
            1.65,
            if size_sample < 0.5 { 0 } else { 3 },
        ),
        TreeSpecies::Maple => (
            3.6 + size_sample * 0.9,
            0.70 + size_sample * 0.45,
            1.55,
            1.35,
            if size_sample < 0.75 { 2 } else { 1 },
        ),
        TreeSpecies::Beech => (
            3.6 + size_sample * 1.2,
            0.55 + size_sample * 0.55,
            1.45,
            1.25,
            if size_sample < 0.82 { 0 } else { 1 },
        ),
    };
    let (branch_count, crown_count) = match tier_detail {
        0 => match species {
            TreeSpecies::Birch => (4, 3),
            TreeSpecies::Oak => (7, 5),
            _ => (6, 5),
        },
        1 => (3, 3),
        _ => (2, 2),
    };

    TreeInstance {
        id,
        source,
        ground,
        scale: 1.0,
        lean: Vec2::new((lean_sample - 0.5) * 0.18, (size_sample - 0.5) * 0.18),
        seed,
        palette_offset,
        foliage_density: if tier_detail == 2 { 0.85 } else { 1.0 },
        species,
        hero: false,
        height_factor,
        trunk_radius,
        branch_count,
        crown_count,
        branch_scale,
        crown_scale,
        geometry_detail: match tier_detail {
            0 => TreeGeometryDetail::Near,
            1 => TreeGeometryDetail::Middle,
            _ => TreeGeometryDetail::Far,
        },
    }
}

pub fn layout_for(surface: &SurfaceRaster, instance: TreeInstance) -> TreeLayout {
    // Reference trunks enter the terrain slightly below the sampled surface.
    // Keep the Stage 1 authored offset for compatibility, but bury generated
    // Stage 2 trunks so terrain interpolation cannot make them look airborne.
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
            push_tube(
                &mut vertices,
                &branch.points,
                &branch.radii,
                &BARK_COLORS,
                sides,
            );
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
    use super::{
        TREE_INSTANCES, TreeGeometryDetail, TreeSpecies, layouts_for, population,
        vertices_from_layouts_with_ranges,
    };
    use crate::{
        engine::contracts::surface::SurfaceField, engine::world::WorldDefinition,
        engine::world::seed::SeedDomain,
    };

    #[test]
    fn stage1_population_preserves_authored_instances() {
        let surface = SurfaceField::new().rasterize(289);
        let population = population(
            &surface,
            WorldDefinition::autumn_stage1()
                .generation()
                .stream(SeedDomain::Forest),
        );

        assert_eq!(&population[..], &TREE_INSTANCES[..]);
    }

    #[test]
    fn stage2_population_is_seeded_and_contains_reference_landmarks() {
        let definition = WorldDefinition::autumn_stage2();
        let surface = SurfaceField::from_config(definition.config).rasterize(257);
        let stream = definition.generation().stream(SeedDomain::Forest);
        let first = population(&surface, stream);
        let second = population(&surface, stream);

        assert_eq!(first, second);
        assert!(
            first.len() > 100,
            "reference-sized forest should not be sparse"
        );
        assert!(first.iter().any(|tree| tree.hero));
        assert!(
            first
                .iter()
                .filter(|tree| tree.species == TreeSpecies::Oak)
                .count()
                >= 2
        );
        assert!(first.iter().any(|tree| tree.species == TreeSpecies::Birch));
        assert!(first.iter().any(|tree| tree.species == TreeSpecies::Maple));
    }

    #[test]
    fn stage2_geometry_details_keep_far_trunk_and_leaf_blobs() {
        let definition = WorldDefinition::autumn_stage2();
        let surface = SurfaceField::from_config(definition.config).rasterize(257);
        let instances = population(&surface, definition.generation().stream(SeedDomain::Forest));
        let layouts = layouts_for(&surface, &instances);

        let middle_index = instances
            .iter()
            .position(|tree| tree.geometry_detail == TreeGeometryDetail::Middle)
            .expect("stage2 population has middle-detail trees");
        let far_index = instances
            .iter()
            .position(|tree| tree.geometry_detail == TreeGeometryDetail::Far)
            .expect("stage2 population has far-detail trees");

        assert_eq!(layouts[middle_index].branches.len(), 1);
        assert_eq!(layouts[middle_index].branches[0].points.len(), 5);
        assert_eq!(layouts[middle_index].clusters.len(), 7);
        assert_eq!(layouts[far_index].branches.len(), 1);
        assert_eq!(layouts[far_index].branches[0].points.len(), 3);
        assert_eq!(layouts[far_index].clusters.len(), 4);
        assert!(
            layouts[middle_index]
                .clusters
                .iter()
                .all(|cluster| cluster.radius.x >= 2.3)
        );
        assert!(
            layouts[far_index]
                .clusters
                .iter()
                .all(|cluster| cluster.radius.x >= 3.4)
        );
        let far_base = layouts[far_index].branches[0].points[0];
        assert!((far_base.x - instances[far_index].ground.x).abs() < 0.000_001);
        assert!((far_base.z - instances[far_index].ground.y).abs() < 0.000_001);
        assert!(
            (far_base.y - (surface.height_at(instances[far_index].ground) - 0.30)).abs()
                < 0.000_001,
            "Stage 2 Far trunk must be buried into the same surface used by terrain"
        );

        let (_, far_ranges) = vertices_from_layouts_with_ranges(&layouts[far_index..far_index + 1]);
        assert_eq!(
            far_ranges[0].count,
            (3 - 1) * 5 * 6,
            "Stage 2 Far mesh must keep only the low-poly trunk; foliage is dab-owned"
        );
    }

    #[test]
    fn tree_geometry_carries_face_normals_for_bark_underpainting() {
        let definition = WorldDefinition::autumn_stage2();
        let surface = SurfaceField::from_config(definition.config).rasterize(257);
        let instances = population(&surface, definition.generation().stream(SeedDomain::Forest));
        let layouts = layouts_for(&surface, &instances);
        let vertices = vertices_from_layouts_with_ranges(&layouts).0;

        assert!(
            vertices
                .iter()
                .any(|vertex| (vertex.normal[0].abs() + vertex.normal[2].abs()) > 0.01)
        );
    }
}
