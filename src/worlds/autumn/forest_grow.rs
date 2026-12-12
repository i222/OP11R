//! The reference's growth of the planted wood (`createForest` in
//! `src/world/forest.js`).
//!
//! Each tree gets the shapes that carry the underpainting (trunk and limbs),
//! the dark strokes of its bark and limbs, and the lobes of leaves that hold
//! up its crown. The understorey of saplings and bushes follows. Every draw
//! comes from the reference's growing stream in the reference's order, and
//! the marks keep double precision until they are turned into dabs.

use std::{f64::consts::PI, ops::Range};

use glam::DVec3;

use super::{
    forest::PlantedTree,
    rng::ReferenceRng,
    tree::{BranchPath, TreeGeometryDetail, TreeLayout, TreeSpecies},
};
use crate::engine::{contracts::WorldTier, world::config::WorldConfig};

/// Seed of the growing stream (`rng(99173)`).
const GROW_SEED: u32 = 99_173;
/// Understorey plants attempted (`for (i < 620)` in `src/world/forest.js`).
const UNDERSTOREY_ATTEMPTS: usize = 620;
/// Leaves in each lobe of the understorey.
const UNDERSTOREY_LEAVES_PER_CLUSTER: usize = 12;

/// One bark mark: a trunk mark, a dark stroke on a limb, or the stem of an understorey plant.
#[derive(Clone, Copy, Debug)]
pub(crate) struct BarkMark {
    pub(crate) position: DVec3,
    /// Along the stroke, not normalised (as the reference stores it).
    pub(crate) direction: DVec3,
    pub(crate) normal: DVec3,
    /// Height of the mark above the ground under it.
    pub(crate) foot: f64,
    pub(crate) seed: f64,
    /// Width across the bark, and length along it.
    pub(crate) across: f64,
    pub(crate) along: f64,
    pub(crate) species: TreeSpecies,
    /// Understorey stem: rendered as a dark line, never mossy bark. (Not in
    /// the golden sums, which pin position, across and species kind.)
    pub(crate) stem: bool,
}

/// One leaf dab: a touch on a lobe of a crown, or the dark core laid first inside a lobe.
#[derive(Clone, Copy, Debug)]
pub(crate) struct LeafMark {
    pub(crate) position: DVec3,
    pub(crate) normal: DVec3,
    pub(crate) seed: f64,
    pub(crate) size: f64,
    pub(crate) family: u8,
    pub(crate) core: bool,
}

/// One reference crown lobe used as a broad static shadow caster.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ShadowLobe {
    pub(crate) center: DVec3,
    pub(crate) radius: f64,
}

/// Dab counts of one tree, or of the understorey.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct DabCounts {
    pub(crate) leaves: usize,
    pub(crate) bark: usize,
}

/// The grown wood: one layout per planted tree, and every mark in the reference's emission order.
pub(crate) struct GrownForest {
    /// Trunk and limbs of each planted tree, in planting order.
    pub(crate) trees: Vec<TreeLayout>,
    /// Every bark mark: each tree's marks in order, then the understorey stems.
    pub(crate) bark: Vec<BarkMark>,
    /// The bark marks of each tree, as ranges of `bark`.
    pub(crate) bark_ranges: Vec<Range<usize>>,
    /// Every leaf dab: each tree's leaves in order, then the understorey leaves.
    pub(crate) leaves: Vec<LeafMark>,
    /// Crown lobes used by the reference's static shade scene.
    pub(crate) shadow_lobes: Vec<ShadowLobe>,
    /// Each planted tree's own counts. The build takes ranges from `bark_ranges`; the counts
    /// are what the reference dump checks, so they are kept for the tests.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) tree_counts: Vec<DabCounts>,
    /// Understorey plants that were placed, and their dabs (checked by the tests).
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) understorey_plants: usize,
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) understorey: DabCounts,
}

#[derive(Default)]
struct Marks {
    bark: Vec<BarkMark>,
    leaves: Vec<LeafMark>,
    shadow_lobes: Vec<ShadowLobe>,
}

/// Grows every planted tree, then the understorey, in the reference's order.
/// `ground` is the reference's `heightAt`.
pub(crate) fn grow(
    config: WorldConfig,
    trees: &[PlantedTree],
    ground: impl Fn(f64, f64) -> f64,
) -> GrownForest {
    let mut rand = ReferenceRng::new(GROW_SEED);
    let mut marks = Marks::default();
    let mut layouts = Vec::with_capacity(trees.len());
    let mut bark_ranges = Vec::with_capacity(trees.len());
    let mut tree_counts = Vec::with_capacity(trees.len());

    for tree in trees {
        let (bark_start, leaves_start) = (marks.bark.len(), marks.leaves.len());
        layouts.push(grow_tree(&mut rand, &mut marks, tree));
        bark_ranges.push(bark_start..marks.bark.len());
        tree_counts.push(DabCounts {
            leaves: marks.leaves.len() - leaves_start,
            bark: marks.bark.len() - bark_start,
        });
    }

    let (bark_start, leaves_start) = (marks.bark.len(), marks.leaves.len());
    let understorey_plants = grow_understorey(&mut rand, &mut marks, config, &ground);
    let understorey = DabCounts {
        leaves: marks.leaves.len() - leaves_start,
        bark: marks.bark.len() - bark_start,
    };

    GrownForest {
        trees: layouts,
        bark: marks.bark,
        bark_ranges,
        leaves: marks.leaves,
        shadow_lobes: marks.shadow_lobes,
        tree_counts,
        understorey_plants,
        understorey,
    }
}

/// The trunk's centre and radius at a height above the ground (`trunkAt`).
fn trunk_at(points: &[DVec3], radii: &[f64], ground: f64, height: f64) -> (DVec3, f64) {
    let last = points.len() - 2;
    let mut i = 0;
    while i < last && points[i + 1].y - ground < height {
        i += 1;
    }
    let k = ((height - (points[i].y - ground)) / (points[i + 1].y - points[i].y)).clamp(0.0, 1.0);
    (
        points[i].lerp(points[i + 1], k),
        radii[i] + (radii[i + 1] - radii[i]) * k,
    )
}

/// A point on a quadratic Bézier curve, as the reference builds limbs.
fn bezier(p0: DVec3, p1: DVec3, p2: DVec3, u: f64) -> DVec3 {
    let w = 1.0 - u;
    p0 * (w * w) + p1 * (2.0 * w * u) + p2 * (u * u)
}

fn to_branch(points: &[DVec3], radii: &[f64]) -> BranchPath {
    BranchPath {
        points: points.iter().map(|point| point.as_vec3()).collect(),
        radii: radii.iter().map(|radius| *radius as f32).collect(),
    }
}

/// One tree: trunk rings, limbs with their strokes and lobes, the leaves of
/// every lobe, then the bark marks of the trunk.
fn grow_tree(rand: &mut ReferenceRng, marks: &mut Marks, tree: &PlantedTree) -> TreeLayout {
    let birch = tree.species == TreeSpecies::Birch;
    let full = tree.tier == WorldTier::Near;
    let some = tree.tier == WorldTier::Middle;
    let top = tree.height * if birch { 0.95 } else { 0.8 };

    // --- trunk ---
    let rings = if full {
        9
    } else if some {
        5
    } else {
        3
    };
    let mut points = Vec::with_capacity(rings);
    let mut radii = Vec::with_capacity(rings);
    for i in 0..rings {
        let u = i as f64 / (rings - 1) as f64;
        let y = u * u * 0.4 + u * 0.6;
        let bend = (u * 2.4 + tree.seed).sin() * 0.25 * if birch { 1.6 } else { 1.0 };
        points.push(DVec3::new(
            tree.x + tree.lean[0] * y * top + bend * tree.lean[1] * 8.0,
            tree.y - 0.3 + y * (top + 0.3),
            tree.z + tree.lean[1] * y * top - bend * tree.lean[0] * 8.0,
        ));
        radii.push(
            tree.radius
                * (1.0 - 0.6 * y)
                * (1.0 + 0.5 * (-(y * top) / (0.35 + tree.radius * 0.6)).exp()),
        );
    }

    // --- crown: limbs, and the lobes of leaves they hold up ---
    let crown = DVec3::new(
        tree.x + tree.lean[0] * top,
        tree.y + tree.height * if tree.hero { 0.66 } else { 0.8 },
        tree.z + tree.lean[1] * top,
    );
    let spread = if tree.hero {
        11.5
    } else if tree.species == TreeSpecies::Oak {
        7.5
    } else if birch {
        2.6 + rand.draw()
    } else {
        4.0 + rand.draw() * 1.8 + tree.radius * 2.0
    };

    let mut branches = vec![to_branch(&points, &radii)];
    let mut lobes: Vec<[f64; 4]> = Vec::new();
    if full {
        let limbs = if tree.hero {
            9
        } else if birch {
            4
        } else {
            5 + (rand.draw() * 3.0).floor() as usize
        };
        for i in 0..limbs {
            let fraction = i as f64 / limbs as f64;
            let angle = fraction * PI * 2.0 + rand.draw() * 1.2;
            let from = top
                * if tree.hero {
                    0.2 + 0.5 * fraction
                } else {
                    0.48 + 0.45 * fraction
                };
            let (p0, r0) = trunk_at(&points, &radii, tree.y, from);
            let tilt = if tree.hero {
                0.9 + rand.draw() * 0.5
            } else if birch {
                0.35
            } else {
                0.45 + rand.draw() * 0.45
            };
            let len = (spread / tilt.sin()) * (0.7 + rand.draw() * 0.4) * (1.0 - 0.35 * fraction);
            let out = DVec3::new(angle.cos(), 0.0, angle.sin());
            let p2 = p0 + out * (len * tilt.sin()) + DVec3::new(0.0, len * tilt.cos(), 0.0);
            let p1 = p0.lerp(p2, 0.45) + DVec3::new(0.0, -len * 0.1, 0.0) + out * (len * 0.12);

            let mut limb_points = Vec::with_capacity(6);
            let mut limb_radii = Vec::with_capacity(6);
            for k in 0..=5 {
                let u = k as f64 / 5.0;
                limb_points.push(bezier(p0, p1, p2, u));
                limb_radii
                    .push((r0 * if tree.hero { 0.62 } else { 0.5 } * (1.0 - 0.82 * u)).max(0.035));
            }
            branches.push(to_branch(&limb_points, &limb_radii));

            // dark strokes for the limb and the branches off it
            for _ in 0..(if tree.hero { 12 } else { 6 }) {
                let u = 0.15 + rand.draw() * 0.8;
                let seg = ((u * 5.0).floor() as usize).min(4);
                let mut direction = (limb_points[seg + 1] - limb_points[seg]).normalize();
                let mut at = limb_points[seg].lerp(limb_points[seg + 1], u * 5.0 - seg as f64);
                let twig = rand.draw() < 0.55;
                if twig {
                    let wobble =
                        DVec3::new(rand.draw() - 0.5, rand.draw() * 0.6, rand.draw() - 0.5) * 1.5;
                    direction = (direction + wobble).normalize();
                    at += direction * 0.8;
                }
                let seed = rand.draw() * 1000.0;
                let across = if twig { 0.09 } else { limb_radii[seg] * 2.4 };
                // long strokes along limbs and twigs (C8); `along` is
                // outside the golden sums, the draw count is unchanged
                let along = if twig { 2.3 + rand.draw() * 2.3 } else { 2.5 };
                marks.bark.push(BarkMark {
                    position: at,
                    direction,
                    normal: DVec3::new(-direction.z, 0.3, direction.x),
                    foot: at.y - tree.y,
                    seed,
                    across,
                    along,
                    species: tree.species,
                    stem: false,
                });
            }

            let lobe_u: &[f64] = if tree.hero {
                &[0.5, 0.68, 0.86, 1.02]
            } else {
                &[0.7, 1.0]
            };
            for &u in lobe_u {
                let centre = bezier(p0, p1, p2, u)
                    + DVec3::new(rand.draw() - 0.5, rand.draw() * 0.9, rand.draw() - 0.5) * 1.6;
                let radius =
                    (if tree.hero { 2.3 } else { 1.25 }) + rand.draw() * 1.0 + tree.radius * 0.6;
                lobes.push([centre.x, centre.y, centre.z, radius]);
            }
        }
        for _ in 0..(if tree.hero { 8 } else { 3 }) {
            let x = crown.x + (rand.draw() - 0.5) * spread * 0.9;
            let y = tree.y
                + tree.height * (if tree.hero { 0.92 } else { 0.96 })
                + (rand.draw() - 0.5) * 3.0;
            let z = crown.z + (rand.draw() - 0.5) * spread * 0.9;
            let radius = 1.5 + rand.draw() * if tree.hero { 1.6 } else { 0.9 };
            lobes.push([x, y, z, radius]);
        }
    } else {
        let count = if some { 7 } else { 4 };
        for _ in 0..count {
            let angle = rand.draw() * PI * 2.0;
            let distance = rand.draw().sqrt() * spread;
            let y = crown.y + (rand.draw() - 0.45) * tree.height * 0.3;
            let radius = (if some { 2.3 } else { 3.4 }) + rand.draw() * 1.2;
            lobes.push([
                crown.x + angle.cos() * distance,
                y,
                crown.z + angle.sin() * distance,
                radius,
            ]);
        }
    }

    marks
        .shadow_lobes
        .extend(lobes.iter().map(|lobe| ShadowLobe {
            center: DVec3::new(lobe[0], lobe[1], lobe[2]),
            radius: lobe[3],
        }));

    // --- leaves: every lobe is a cloud of touches, with a dark core laid first ---
    let per_lobe = if full {
        if tree.hero { 150 } else { 54 }
    } else if some {
        20
    } else {
        11
    };
    let touch = if full {
        if tree.hero { 0.2 } else { 0.27 }
    } else {
        0.4
    };
    for [lx, ly, lz, lr] in lobes {
        let centre = DVec3::new(lx, ly, lz);
        let away = (centre - crown).normalize();
        for _ in 0..per_lobe {
            let scatter =
                DVec3::new(rand.draw() - 0.5, rand.draw() - 0.5, rand.draw() - 0.5).normalize();
            let d = (scatter + away * 0.5 + DVec3::new(0.0, 0.15, 0.0)).normalize();
            let reach = lr * (0.72 + rand.draw() * 0.4);
            let position = centre + d * reach;
            let normal = (d * 0.6 + (position - crown).normalize() * 0.55).normalize();
            // a tree is mostly one colour, with a branch here and there that has turned ahead of the rest
            let family = if rand.draw() < 0.14 {
                (rand.draw() * 4.0).floor() as u8
            } else {
                tree.family
            };
            let seed = rand.draw() * 1000.0;
            let size = lr * touch * (1.0 + rand.draw() * 0.6);
            marks.leaves.push(LeafMark {
                position,
                normal,
                seed,
                size,
                family,
                core: false,
            });
        }
        for k in 0..2 {
            let x = lx + (rand.draw() - 0.5) * lr * 0.5;
            let y = ly - lr * 0.15 * k as f64;
            let z = lz + (rand.draw() - 0.5) * lr * 0.5;
            let seed = rand.draw() * 1000.0;
            marks.leaves.push(LeafMark {
                position: DVec3::new(x, y, z),
                normal: DVec3::new(0.0, -1.0, 0.0),
                seed,
                size: lr * 1.25,
                family: tree.family,
                core: true,
            });
        }
    }

    // --- bark: marks on the trunk itself ---
    let marks_count = if full {
        (110.0 + tree.radius * 150.0).round() as usize
    } else if some {
        36
    } else {
        0
    };
    let bark_top = top.min(if full { 14.0 } else { 18.0 });
    for _ in 0..marks_count {
        let y = rand.draw().powf(1.3) * bark_top;
        let angle = rand.draw() * PI * 2.0;
        let (centre, r) = trunk_at(&points, &radii, tree.y, y);
        let (nx, nz) = (angle.cos(), angle.sin());
        let across = 0.5_f64.min(r * if birch { 1.5 } else { 0.75 }) * if some { 1.5 } else { 1.0 };
        let seed = rand.draw() * 1000.0;
        let along = (if birch {
            0.5_f64.min(r * 2.3)
        } else {
            // C8: few-metre vertical strokes instead of short patches
            1.8 + rand.draw() * 2.6
        }) * if some { 1.6 } else { 1.0 };
        marks.bark.push(BarkMark {
            position: DVec3::new(centre.x + nx * r, centre.y, centre.z + nz * r),
            direction: DVec3::new(tree.lean[0], 1.0, tree.lean[1]),
            normal: DVec3::new(nx, 0.0, nz),
            foot: y,
            seed,
            across,
            along,
            species: tree.species,
            stem: false,
        });
    }

    let detail = if full {
        TreeGeometryDetail::Near
    } else if some {
        TreeGeometryDetail::Middle
    } else {
        TreeGeometryDetail::Far
    };
    TreeLayout {
        species: tree.species,
        geometry_detail: detail,
        branches,
        clusters: Vec::new(),
    }
}

/// Saplings and bushes that hold their leaves at eye height (`for (i < 620)` in `src/world/forest.js`).
/// Returns the number of plants that were placed.
fn grow_understorey(
    rand: &mut ReferenceRng,
    marks: &mut Marks,
    config: WorldConfig,
    ground: &impl Fn(f64, f64) -> f64,
) -> usize {
    let mut placed = 0;
    for _ in 0..UNDERSTOREY_ATTEMPTS {
        let x = (rand.draw() - 0.5) * 150.0;
        let z = -125.0 + rand.draw() * 235.0;
        let way = config.forest_way_distance(x, z);
        if !(2.3..=62.0).contains(&way) || config.clearing_at(x, z) > 0.6 {
            continue;
        }
        placed += 1;
        let y = ground(x, z);
        let tall = 1.1 + rand.draw() * rand.draw() * 3.4;
        let family = if rand.draw() < 0.4 {
            3
        } else if rand.draw() < 0.6 {
            0
        } else if rand.draw() < 0.5 {
            1
        } else {
            2
        };
        let clusters = 3 + (rand.draw() * 4.0).floor() as usize;
        for _ in 0..clusters {
            let lx = x + (rand.draw() - 0.5) * tall * 0.9;
            let ly = y + tall * (0.45 + rand.draw() * 0.6);
            let lz = z + (rand.draw() - 0.5) * tall * 0.9;
            let lr = 0.38 + rand.draw() * 0.5;
            let centre = DVec3::new(lx, ly, lz);
            for _ in 0..UNDERSTOREY_LEAVES_PER_CLUSTER {
                let d =
                    DVec3::new(rand.draw() - 0.5, rand.draw() - 0.3, rand.draw() - 0.5).normalize();
                let position = centre + d * lr;
                let seed = rand.draw() * 1000.0;
                let size = 0.22 + rand.draw() * 0.2;
                let leaf_family = if rand.draw() < 0.2 {
                    (rand.draw() * 4.0).floor() as u8
                } else {
                    family
                };
                marks.leaves.push(LeafMark {
                    position,
                    normal: d,
                    seed,
                    size,
                    family: leaf_family,
                    core: false,
                });
            }
            // its stem
            let base = DVec3::new(x, y, z);
            let dir = (centre - base).normalize();
            let seed = rand.draw() * 1000.0;
            marks.bark.push(BarkMark {
                position: DVec3::new(
                    x + dir.x * tall * 0.3,
                    y + tall * 0.3,
                    z + dir.z * tall * 0.3,
                ),
                direction: dir,
                normal: DVec3::new(dir.z, 0.0, -dir.x),
                foot: tall * 0.3,
                seed,
                across: 0.05,
                // Long enough to visibly connect the ground to the cluster;
                // `along` is not part of the golden sums.
                along: tall * 1.15,
                species: TreeSpecies::Maple,
                stem: true,
            });
        }
    }
    placed
}

/// The reference wood of the Autumn world: the planted trees and their growth, on the reference
/// ground. Test-only: the build plants and grows the same way.
#[cfg(test)]
pub(crate) fn reference_wood() -> (Vec<PlantedTree>, GrownForest) {
    let raster = crate::worlds::autumn::reference_raster();
    let ground = |x: f64, z: f64| raster.clamped_height_at(x, z);
    let config = crate::engine::world::AUTUMN_WORLD_CONFIG;
    let trees = super::forest::thin(super::forest::plant(config, ground), config.forest_density);
    let grown = grow(config, &trees, ground);
    (trees, grown)
}

#[cfg(test)]
mod tests {
    use super::{DabCounts, GrownForest, LeafMark, PlantedTree, reference_wood};
    use crate::engine::contracts::WorldTier;
    use crate::worlds::autumn::{
        golden::{
            BARK_ACROSS_SUM, BARK_KIND_COUNTS, BARK_PER_TIER, BARK_POSITION_SUMS, BARK_TOTAL,
            FIRST_LEAVES, FIRST_TREE_DABS, LAST_TREE_DABS, LEAF_CORE_COUNTS, LEAF_FAMILY_COUNTS,
            LEAF_POSITION_SUMS, LEAF_SIZE_SUM, LEAF_TOTAL, LEAVES_PER_TIER, UNDERSTOREY_BARK,
            UNDERSTOREY_LEAVES, UNDERSTOREY_SAPLINGS,
        },
        tree::TreeSpecies,
    };

    fn grown_wood() -> (Vec<PlantedTree>, GrownForest) {
        reference_wood()
    }

    fn tier_index(tier: WorldTier) -> usize {
        match tier {
            WorldTier::Near => 0,
            WorldTier::Middle => 1,
            WorldTier::Far => 2,
        }
    }

    #[test]
    fn dab_counts_match_the_reference_per_tier_and_in_total() {
        let (trees, grown) = grown_wood();
        let mut leaves = [0; 3];
        let mut bark = [0; 3];
        for (tree, counts) in trees.iter().zip(&grown.tree_counts) {
            leaves[tier_index(tree.tier)] += counts.leaves;
            bark[tier_index(tree.tier)] += counts.bark;
        }
        assert_eq!(leaves, LEAVES_PER_TIER);
        assert_eq!(bark, BARK_PER_TIER);
        assert_eq!(grown.understorey_plants, UNDERSTOREY_SAPLINGS);
        assert_eq!(grown.understorey.leaves, UNDERSTOREY_LEAVES);
        assert_eq!(grown.understorey.bark, UNDERSTOREY_BARK);
        assert_eq!(grown.leaves.len(), LEAF_TOTAL);
        assert_eq!(grown.bark.len(), BARK_TOTAL);
    }

    #[test]
    fn per_tree_counts_match_the_first_and_last_trees() {
        let (_, grown) = grown_wood();
        for (index, (leaves, bark)) in FIRST_TREE_DABS.iter().enumerate() {
            assert_eq!(
                grown.tree_counts[index],
                DabCounts {
                    leaves: *leaves,
                    bark: *bark
                },
                "tree {index}"
            );
        }
        let tail = grown.tree_counts.len() - LAST_TREE_DABS.len();
        for (offset, (leaves, bark)) in LAST_TREE_DABS.iter().enumerate() {
            assert_eq!(
                grown.tree_counts[tail + offset],
                DabCounts {
                    leaves: *leaves,
                    bark: *bark
                },
                "tree {}",
                tail + offset
            );
        }
    }

    #[test]
    fn shadow_lobes_keep_one_proxy_for_each_reference_crown_cluster() {
        let (trees, grown) = grown_wood();
        let expected_lobes = trees
            .iter()
            .zip(&grown.tree_counts)
            .map(|(tree, counts)| {
                let leaves_per_lobe = match (tree.tier, tree.hero) {
                    (WorldTier::Near, true) => 152,
                    (WorldTier::Near, false) => 56,
                    (WorldTier::Middle, _) => 22,
                    (WorldTier::Far, _) => 13,
                };
                assert_eq!(
                    counts.leaves % leaves_per_lobe,
                    0,
                    "tree at ({}, {}) must keep complete reference crown clusters",
                    tree.x,
                    tree.z
                );
                counts.leaves / leaves_per_lobe
            })
            .sum::<usize>();

        assert_eq!(grown.shadow_lobes.len(), expected_lobes);
        assert!(grown.shadow_lobes.iter().all(|lobe| {
            lobe.center
                .to_array()
                .iter()
                .all(|coordinate| coordinate.is_finite())
                && lobe.radius.is_finite()
                && lobe.radius > 0.0
        }));
    }

    #[test]
    fn leaf_and_bark_sums_match_the_reference_dump() {
        let (_, grown) = grown_wood();
        let mut position = [0.0_f64; 3];
        let mut size = 0.0;
        let mut families = [0_usize; 5];
        let mut cores = [0_usize; 2];
        for leaf in &grown.leaves {
            let p = leaf.position.to_array();
            for k in 0..3 {
                position[k] += p[k];
            }
            size += leaf.size;
            families[usize::from(leaf.family)] += 1;
            cores[usize::from(leaf.core)] += 1;
        }
        assert_close_sums(position, LEAF_POSITION_SUMS);
        assert_close_sum(size, LEAF_SIZE_SUM);
        assert_eq!(families, LEAF_FAMILY_COUNTS);
        assert_eq!(cores, LEAF_CORE_COUNTS);

        let mut bark_position = [0.0_f64; 3];
        let mut across = 0.0;
        let mut kinds = [0_usize; 4];
        for mark in &grown.bark {
            let p = mark.position.to_array();
            for k in 0..3 {
                bark_position[k] += p[k];
            }
            across += mark.across;
            kinds[match mark.species {
                TreeSpecies::Beech => 0,
                TreeSpecies::Birch => 1,
                TreeSpecies::Oak => 2,
                TreeSpecies::Maple => 3,
            }] += 1;
        }
        assert_close_sums(bark_position, BARK_POSITION_SUMS);
        assert_close_sum(across, BARK_ACROSS_SUM);
        assert_eq!(kinds, BARK_KIND_COUNTS);
    }

    #[test]
    fn first_leaves_match_the_reference_dump() {
        let (_, grown) = grown_wood();
        for (index, expected) in FIRST_LEAVES.iter().enumerate() {
            let leaf: &LeafMark = &grown.leaves[index];
            let actual = [
                leaf.position.x,
                leaf.position.y,
                leaf.position.z,
                leaf.normal.x,
                leaf.normal.y,
                leaf.normal.z,
                leaf.seed,
                leaf.size,
                f64::from(leaf.family),
                f64::from(u8::from(leaf.core)),
            ];
            const NAMES: [&str; 10] = [
                "x", "y", "z", "normal x", "normal y", "normal z", "seed", "size", "family", "core",
            ];
            for ((name, value), reference) in NAMES.iter().zip(actual).zip(expected) {
                assert!(
                    (value - reference).abs() <= 1e-9 * reference.abs().max(1.0),
                    "leaf {index} {name}: {value} vs {reference}"
                );
            }
        }
    }

    fn assert_close_sums(actual: [f64; 3], expected: [f64; 3]) {
        for (a, e) in actual.iter().zip(expected) {
            assert_close_sum(*a, e);
        }
    }

    fn assert_close_sum(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() <= 1e-9 * expected.abs().max(1.0),
            "{actual} vs {expected}"
        );
    }
    #[test]
    fn trunk_strokes_run_for_metres_not_patches() {
        let (_, grown) = grown_wood();
        let strokes: Vec<_> = grown
            .bark
            .iter()
            .filter(|mark| !mark.stem && mark.species != TreeSpecies::Birch)
            .collect();
        assert!(!strokes.is_empty());
        assert!(
            strokes.iter().all(|mark| mark.along >= 1.8),
            "every non-birch trunk/limb stroke should span at least 1.8 m"
        );
        let mean = strokes.iter().map(|mark| mark.along).sum::<f64>() / strokes.len() as f64;
        assert!(
            mean > 2.4,
            "mean stroke length should be metres, got {mean}"
        );
    }

    #[test]
    fn understorey_stems_are_flagged_and_long() {
        let (_, grown) = grown_wood();
        let stems: Vec<_> = grown.bark.iter().filter(|mark| mark.stem).collect();
        assert_eq!(stems.len(), UNDERSTOREY_BARK);
        assert!(
            stems.iter().all(|mark| mark.along >= 1.26),
            "every stem should reach from the ground into its cluster"
        );
    }
}
