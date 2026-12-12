//! The reference's planting of the wood (`plant()` in `src/world/forest.js`).
//!
//! A grid of cells decides where a tree may stand: the way and the clearing
//! keep it back, two noise fields make the stands of birch and maple, and
//! the rest is beech or, rarely, oak. Every draw comes from the reference's
//! planting stream in the reference's order.

use super::rng::ReferenceRng;
use super::tree::TreeSpecies;
use crate::engine::{
    contracts::WorldTier,
    world::{config::WorldConfig, noise},
};

/// Seed of the planting stream (`rng(4471)`).
const PLANT_SEED: u32 = 4_471;
/// Metres between grid cells (`G` in `plant()`).
const CELL: f64 = 7.2;
/// Grid cells run from `-GRID_HALF` to `GRID_HALF` on both axes.
const GRID_HALF: i32 = 40;
/// Beech families: `[0,0,0,0,0,1,1,1,1,2,3,3][floor(rand · 12)]`.
const BEECH_FAMILY: [u8; 12] = [0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 3, 3];
/// Room for the planted grid and the hero and the two beeches.
const PLANTED_CAPACITY: usize = 3_200;

/// One planted tree, before its limbs and leaves are grown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PlantedTree {
    pub(crate) x: f64,
    pub(crate) z: f64,
    /// Ground height under the trunk, from the reference's `heightAt`.
    pub(crate) y: f64,
    pub(crate) species: TreeSpecies,
    pub(crate) tier: WorldTier,
    pub(crate) radius: f64,
    pub(crate) height: f64,
    /// Colour family of the leaves, 0…3.
    pub(crate) family: u8,
    pub(crate) seed: f64,
    pub(crate) lean: [f64; 2],
    /// The old oak in the clearing.
    pub(crate) hero: bool,
}

/// The landmarks, planted last: the hero oak in the clearing and the two beeches
/// that frame the start of the way. Thinning never removes them.
pub(crate) const LANDMARK_TREES: usize = 3;

/// Keeps each planted tree with the chance `density`, decided by a stable
/// hash of its planting index, as the forest density setting asks. The
/// landmarks always stay. At full density nothing is removed, so the
/// reference counts hold. Lower presets thin the wood before it grows.
pub(crate) fn thin(trees: Vec<PlantedTree>, density: f32) -> Vec<PlantedTree> {
    if density >= 1.0 {
        return trees;
    }
    let forest_len = trees.len().saturating_sub(LANDMARK_TREES);
    trees
        .into_iter()
        .enumerate()
        .filter(|(index, _)| *index >= forest_len || unit(*index) < f64::from(density))
        .map(|(_, tree)| tree)
        .collect()
}

/// A stable value in `[0, 1)` for a planting index (SplitMix64 finaliser).
fn unit(index: usize) -> f64 {
    let mut z = (index as u64).wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 11) as f64 / (1_u64 << 53) as f64
}

/// Plants the wood in the reference's order: the grid first, then the hero
/// oak and the two beeches that frame the start of the way. `ground` is the
/// reference's `heightAt`.
pub(crate) fn plant(config: WorldConfig, ground: impl Fn(f64, f64) -> f64) -> Vec<PlantedTree> {
    let mut planter = Planter {
        rand: ReferenceRng::new(PLANT_SEED),
        trees: Vec::with_capacity(PLANTED_CAPACITY),
        ground,
    };

    for gz in -GRID_HALF..=GRID_HALF {
        for gx in -GRID_HALF..=GRID_HALF {
            let x = (f64::from(gx) + 0.15 + planter.rand.draw() * 0.7) * CELL;
            let z = (f64::from(gz) + 0.15 + planter.rand.draw() * 0.7) * CELL - 8.0;
            let corridor = (x.abs() - 10.0)
                .max(0.0)
                .hypot(((z + 8.0).abs() - 100.0).max(0.0));
            if corridor > 185.0 || planter.rand.draw() > 0.84 {
                continue;
            }
            let way = if corridor < 60.0 {
                config.forest_way_distance(x, z)
            } else {
                99.0
            };
            if way < 2.7 || config.clearing_at(x, z) > 0.25 {
                continue;
            }
            // Birch and maple come in stands; the rest is beech, or oak now and then.
            let stand = noise::perlin_f64(x / 46.0 + 5.0, z / 46.0 - 3.0);
            let other = noise::perlin_f64(x / 31.0 - 7.0, z / 31.0 + 2.0);
            let species = if stand > 0.42 {
                TreeSpecies::Birch
            } else if other > 0.5 {
                TreeSpecies::Maple
            } else if planter.rand.draw() < 0.04 {
                TreeSpecies::Oak
            } else {
                TreeSpecies::Beech
            };
            planter.add(x, z, species, tier_for_corridor(corridor), 1.0);
        }
    }

    // The old oak in the clearing, then two great beeches where the way begins.
    let hero_x = f64::from(config.clearing_x) + 3.0;
    let hero_z = f64::from(config.clearing_z) - 2.0;
    let hero_y = (planter.ground)(hero_x, hero_z);
    planter.trees.push(PlantedTree {
        x: hero_x,
        z: hero_z,
        y: hero_y,
        species: TreeSpecies::Oak,
        tier: WorldTier::Near,
        radius: 1.25,
        height: 23.0,
        family: 0,
        seed: 77.0,
        lean: [0.03, -0.02],
        hero: true,
    });
    let start_x = f64::from(config.player_start_x.unwrap_or(0.0));
    let start_z = f64::from(config.player_start_z);
    planter.add(
        start_x - 5.5,
        start_z - 13.0,
        TreeSpecies::Beech,
        WorldTier::Near,
        1.9,
    );
    planter.add(
        start_x + 6.2,
        start_z - 19.0,
        TreeSpecies::Beech,
        WorldTier::Near,
        1.6,
    );

    planter.trees
}

/// The tier of a tree by its distance from the way's corridor (`corridor < 40`, `< 92`).
fn tier_for_corridor(corridor: f64) -> WorldTier {
    if corridor < 40.0 {
        WorldTier::Near
    } else if corridor < 92.0 {
        WorldTier::Middle
    } else {
        WorldTier::Far
    }
}

struct Planter<G> {
    rand: ReferenceRng,
    trees: Vec<PlantedTree>,
    ground: G,
}

impl<G: Fn(f64, f64) -> f64> Planter<G> {
    /// `add()` in `src/world/forest.js`: the draws for size, family, seed and lean, in that order.
    fn add(&mut self, x: f64, z: f64, species: TreeSpecies, tier: WorldTier, scale: f64) {
        let radius = match species {
            TreeSpecies::Birch => 0.13 + self.rand.draw() * 0.08,
            TreeSpecies::Oak => 0.75 + self.rand.draw() * 0.3,
            _ => 0.26 + self.rand.draw() * self.rand.draw() * 0.42,
        } * scale;
        let height = match species {
            TreeSpecies::Birch => 15.0 + self.rand.draw() * 6.0,
            TreeSpecies::Oak => 19.0 + self.rand.draw() * 4.0,
            _ => 21.0 + self.rand.draw() * 8.0 + radius * 5.0,
        };
        let family: u8 = match species {
            TreeSpecies::Birch => 4,
            TreeSpecies::Maple => {
                if self.rand.draw() < 0.75 {
                    2
                } else {
                    1
                }
            }
            TreeSpecies::Oak => {
                if self.rand.draw() < 0.5 {
                    3
                } else {
                    0
                }
            }
            TreeSpecies::Beech => BEECH_FAMILY[(self.rand.draw() * 12.0).floor() as usize],
        };
        let seed = self.rand.draw() * 1000.0;
        let lean = [
            (self.rand.draw() - 0.5) * 0.09,
            (self.rand.draw() - 0.5) * 0.09,
        ];
        let y = (self.ground)(x, z);
        self.trees.push(PlantedTree {
            x,
            z,
            y,
            species,
            tier,
            radius,
            height,
            family,
            seed,
            lean,
            hero: false,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{LANDMARK_TREES, PlantedTree, plant, thin};
    use crate::engine::{contracts::WorldTier, world::AUTUMN_WORLD_CONFIG};
    use crate::worlds::autumn::{
        golden::{
            FIRST_TREES, GoldenTree, HERO_INDEX, LAST_TREES, SPECIES_COUNTS, TIER_COUNTS,
            TREE_COUNT,
        },
        reference_raster,
        tree::TreeSpecies,
    };

    fn planted() -> Vec<PlantedTree> {
        let raster = reference_raster();
        plant(AUTUMN_WORLD_CONFIG, |x, z| raster.clamped_height_at(x, z))
    }

    fn assert_matches(actual: &PlantedTree, expected: &GoldenTree, index: usize) {
        let close = |a: f64, b: f64| (a - b).abs() <= 1e-9 * b.abs().max(1.0);
        assert!(
            close(actual.x, expected.x),
            "tree {index} x {} vs {}",
            actual.x,
            expected.x
        );
        assert!(
            close(actual.z, expected.z),
            "tree {index} z {} vs {}",
            actual.z,
            expected.z
        );
        // The ground comes from the rasterised map (f32), so it can differ by a few micrometres.
        assert!(
            (actual.y - expected.y).abs() < 1e-3,
            "tree {index} y {} vs {}",
            actual.y,
            expected.y
        );
        assert_eq!(actual.species, expected.species, "tree {index} species");
        assert_eq!(actual.tier, expected.tier, "tree {index} tier");
        assert!(close(actual.radius, expected.radius), "tree {index} radius");
        assert!(close(actual.height, expected.height), "tree {index} height");
        assert_eq!(actual.family, expected.family, "tree {index} family");
        assert!(close(actual.seed, expected.seed), "tree {index} seed");
        assert!(
            close(actual.lean[0], expected.lean[0]),
            "tree {index} lean x"
        );
        assert!(
            close(actual.lean[1], expected.lean[1]),
            "tree {index} lean z"
        );
        assert_eq!(actual.hero, expected.hero, "tree {index} hero");
    }

    #[test]
    fn thinning_keeps_the_wood_at_full_density_and_the_landmarks_always() {
        let planted = planted();
        assert_eq!(thin(planted.clone(), 1.0), planted);

        let thinned = thin(planted.clone(), 0.5);
        let kept = thinned.len() as f64 / planted.len() as f64;
        assert!(
            (0.45..0.55).contains(&kept),
            "kept {kept} of the planted trees"
        );
        assert_eq!(
            &thinned[thinned.len() - LANDMARK_TREES..],
            &planted[planted.len() - LANDMARK_TREES..],
            "the landmarks are never thinned"
        );
    }

    #[test]
    fn planting_matches_the_reference_counts() {
        let trees = planted();
        assert_eq!(trees.len(), TREE_COUNT);
        assert!(trees[HERO_INDEX].hero && trees.iter().filter(|tree| tree.hero).count() == 1);

        let species = [
            TreeSpecies::Beech,
            TreeSpecies::Birch,
            TreeSpecies::Oak,
            TreeSpecies::Maple,
        ];
        for (tier, tier_kind) in [WorldTier::Near, WorldTier::Middle, WorldTier::Far]
            .into_iter()
            .enumerate()
        {
            let in_tier: Vec<&PlantedTree> =
                trees.iter().filter(|tree| tree.tier == tier_kind).collect();
            assert_eq!(in_tier.len(), TIER_COUNTS[tier], "tier {tier}");
            for (kind, expected) in species.iter().zip(SPECIES_COUNTS[tier]) {
                let count = in_tier.iter().filter(|tree| tree.species == *kind).count();
                assert_eq!(count, expected, "tier {tier} {kind:?}");
            }
        }
    }

    #[test]
    fn planting_matches_the_first_and_last_trees() {
        let trees = planted();
        for (index, expected) in FIRST_TREES.iter().enumerate() {
            assert_matches(&trees[index], expected, index);
        }
        let tail = trees.len() - LAST_TREES.len();
        for (offset, expected) in LAST_TREES.iter().enumerate() {
            assert_matches(&trees[tail + offset], expected, tail + offset);
        }
    }
}
