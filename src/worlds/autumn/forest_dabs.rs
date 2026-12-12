//! Dabs for the reference's wood (`createForest` in `src/world/forest.js`).
//!
//! Bark, limb strokes and understorey stems go to the tree layer, with one
//! range per tree; leaves go to the foliage layer. Colours follow the
//! reference's three-tone painter (`paint3`) and its broken colour (`jitter`),
//! lit by the reference's low sun. Foliage carries a fully backlit palette
//! endpoint for the renderer to blend toward as the view turns toward the sun.

use glam::{Vec2, Vec3};

use super::{
    forest_grow::{BarkMark, GrownForest, LeafMark},
    tree::TreeSpecies,
    tree_dabs::TreeDabRange,
};
use crate::engine::{
    contracts::ObjectId,
    paint::{Dab, DabDynamics, DabLodProfile, DabSemantics},
};

/// Bark tones by species (beech, birch, oak, maple): the light, middle and shade of `paint3`.
const BARK_LIGHT: [Vec3; 4] = [
    Vec3::new(0.88, 0.6, 0.33),
    Vec3::new(1.0, 0.94, 0.74),
    Vec3::new(0.84, 0.6, 0.34),
    Vec3::new(0.86, 0.62, 0.4),
];
const BARK_MIDDLE: [Vec3; 4] = [
    Vec3::new(0.37, 0.3, 0.31),
    Vec3::new(0.76, 0.71, 0.68),
    Vec3::new(0.3, 0.22, 0.2),
    Vec3::new(0.33, 0.25, 0.25),
];
const BARK_SHADE: [Vec3; 4] = [
    Vec3::new(0.15, 0.12, 0.19),
    Vec3::new(0.4, 0.4, 0.53),
    Vec3::new(0.12, 0.09, 0.14),
    Vec3::new(0.14, 0.1, 0.16),
];

/// Leaf tones by family (0…4): the light, middle and shade of `paint3`.
const LEAF_LIGHT: [Vec3; 5] = [
    Vec3::new(1.0, 0.8, 0.2),
    Vec3::new(1.0, 0.57, 0.12),
    Vec3::new(0.94, 0.26, 0.09),
    Vec3::new(0.86, 0.82, 0.24),
    Vec3::new(1.0, 0.9, 0.36),
];
const LEAF_MIDDLE: [Vec3; 5] = [
    Vec3::new(0.76, 0.49, 0.11),
    Vec3::new(0.72, 0.33, 0.09),
    Vec3::new(0.61, 0.15, 0.08),
    Vec3::new(0.52, 0.52, 0.14),
    Vec3::new(0.82, 0.62, 0.17),
];
const LEAF_SHADE: [Vec3; 5] = [
    Vec3::new(0.46, 0.25, 0.1),
    Vec3::new(0.42, 0.17, 0.09),
    Vec3::new(0.34, 0.09, 0.11),
    Vec3::new(0.24, 0.29, 0.13),
    Vec3::new(0.5, 0.33, 0.13),
];

/// Salts that keep each mark's four values apart (`hash4` of the reference).
const SALT_BARK: u64 = 1;
const SALT_LEAF: u64 = 2;
const SALT_THINNING: u64 = 3;

/// The wood's dabs, ready for the Autumn layers.
pub(crate) struct WoodDabs {
    /// Bark, limb strokes and understorey stems: the tree layer.
    pub(crate) bark: Vec<Dab>,
    /// Each tree's bark dabs as a range of `bark`, for representation fades.
    pub(crate) bark_ranges: Vec<TreeDabRange>,
    /// Every leaf dab: the foliage layer.
    pub(crate) leaves: Vec<Dab>,
}

/// Turns the grown marks into dabs. `object_ids` names each planted tree, in planting
/// order. At a density below one, marks are thinned by a stable hash of their index. `sun` is
/// the unit direction towards the world's sun, which lights the bark and the leaves.
pub(crate) fn generate(
    grown: &GrownForest,
    object_ids: &[ObjectId],
    density: f32,
    sun: Vec3,
) -> WoodDabs {
    let mut bark = Vec::with_capacity(grown.bark.len());
    let mut bark_ranges = Vec::with_capacity(object_ids.len());
    for (object_id, range) in object_ids.iter().zip(&grown.bark_ranges) {
        let start = bark.len();
        for index in range.clone() {
            if keeps(index, SALT_THINNING + SALT_BARK, density) {
                bark.push(bark_dab(&grown.bark[index], sun));
            }
        }
        bark_ranges.push(TreeDabRange {
            object_id: *object_id,
            start,
            count: bark.len() - start,
        });
    }
    // The understorey's stems follow the last tree's marks.
    let understorey_start = grown.bark_ranges.last().map_or(0, |range| range.end);
    for index in understorey_start..grown.bark.len() {
        if keeps(index, SALT_THINNING + SALT_BARK, density) {
            bark.push(bark_dab(&grown.bark[index], sun));
        }
    }

    let leaves = grown
        .leaves
        .iter()
        .enumerate()
        .filter(|(index, _)| keeps(*index, SALT_THINNING + SALT_LEAF, density))
        .map(|(_, leaf)| leaf_dab(leaf, sun))
        .collect();

    WoodDabs {
        bark,
        bark_ranges,
        leaves,
    }
}

fn bark_dab(mark: &BarkMark, sun: Vec3) -> Dab {
    let kind = species_index(mark.species);
    let birch = mark.species == TreeSpecies::Birch;
    let normal = mark.normal.as_vec3().normalize_or_zero();
    let r = hash4(mark.seed, SALT_BARK);
    let foot = mark.foot as f32;

    // a trunk is lit as a round thing by a low sun (C8: one warm lit stripe,
    // the rest near-black violet-brown, as in the reference foreground trunk)
    let lit = (normal.dot(sun) * 1.7 + 0.08).clamp(0.0, 1.0);
    let mut colour = paint3(
        BARK_LIGHT[kind],
        BARK_MIDDLE[kind],
        BARK_SHADE[kind],
        lit,
        r[0],
    );
    if mark.stem {
        // Stems read as dark lines against the lit carpet, not as bark:
        // pull toward the shade tone and skip the moss/lichen brightening below.
        colour = colour.lerp(BARK_SHADE[kind] * 0.8, 0.55);
    }
    colour += Vec3::new(0.1, 0.045, 0.0) * (1.0 - lit) * (-foot * 0.45).exp();

    let mut direction = mark.direction.as_vec3().normalize_or_zero();
    if birch {
        // a birch is banded across; here and there one of its black scars
        direction = direction.cross(normal).normalize_or_zero();
        if r[1] < 0.16 {
            colour = Vec3::new(0.13, 0.11, 0.15);
        }
    } else if !mark.stem
        && foot < 2.2
        && r[2] < 0.3 * (1.0 - foot / 2.2) + 0.1 * (-normal.dot(sun)).max(0.0)
    {
        // moss on the cold side, low down
        colour = colour.lerp(Vec3::new(0.34, 0.4, 0.14) * 1.4, 0.8);
    }
    // lichen, and the cold light of the sky on the shaded side
    if mark.stem {
        // Stems stay dark (see above).
    } else if r[3] < 0.1 {
        let luma = colour.dot(Vec3::splat(0.6));
        colour = colour.lerp(Vec3::new(0.56, 0.58, 0.4) * (0.45 + 0.6 * luma), 0.7);
    } else if r[3] > 0.9 && normal.dot(sun) < 0.0 {
        colour = colour.lerp(Vec3::new(0.3, 0.33, 0.48), 0.6);
    }
    let colour = jitter(colour, Vec3::new(r[1], r[2], r[3]), 0.7);
    let secondary = jitter(
        colour * 1.2 + Vec3::new(0.02, 0.02, 0.05),
        Vec3::new(r[3], r[0], r[1]),
        0.6,
    );

    // C8: strokes overlap wider than their marks (the golden across-sum
    // pins the marks, not the dabs); stems stay thin dark lines.
    let across = mark.across as f32 * if mark.stem { 1.0 } else { 1.3 };

    Dab {
        position: mark.position.as_vec3(),
        direction,
        size: Vec2::new(across, mark.along as f32),
        color: colour,
        secondary_color: secondary,
        seed: (mark.seed / 1000.0) as f32,
        brush_cell: (r[2] * 4.0 * 0.999).floor(),
        normal,
        height: 0.035,
        semantics: bark_semantics(),
        dynamics: DabDynamics::stationary(),
    }
}

fn leaf_dab(mark: &LeafMark, sun: Vec3) -> Dab {
    let family = usize::from(mark.family).min(LEAF_LIGHT.len() - 1);
    let normal = mark.normal.as_vec3().normalize_or_zero();
    let r = hash4(mark.seed, SALT_LEAF);
    let q = hash4(mark.seed + 271.3, SALT_LEAF);

    let (colour, secondary) = if mark.core {
        // the dark of the inside of a lobe, laid first
        let core = (LEAF_SHADE[family] * 0.55).lerp(Vec3::new(0.1, 0.08, 0.15), 0.42);
        let colour = jitter(core, Vec3::new(r[1], r[2], r[3]), 0.3);
        let secondary = jitter(colour * 1.16, Vec3::new(q[2], q[0], q[1]), 0.7);
        (colour, secondary)
    } else {
        let direct = (0.55 + 0.45 * normal.dot(sun)).clamp(0.0, 1.0);
        let vertical = 0.6 + 0.4 * band(-0.7, 0.1, normal.y);
        let backlit = (direct + 0.6).clamp(0.0, 1.0);
        let paint_leaf = |light: f32| {
            let light = light * vertical;
            paint3(
                LEAF_LIGHT[family],
                LEAF_MIDDLE[family],
                LEAF_SHADE[family],
                light,
                r[0],
            )
            .lerp(
                Vec3::new(0.2, 0.16, 0.25),
                (1.0 - band(0.1, 0.4, light)) * 0.14,
            )
        };
        (
            jitter(paint_leaf(direct), Vec3::new(r[1], r[2], r[3]), 0.55),
            jitter(paint_leaf(backlit), Vec3::new(r[1], r[2], r[3]), 0.55),
        )
    };

    // Crown volume fill (stage-3 correction C3): the growth stream places
    // touches on a shell at 0.72-1.12 lobe radii and the golden dump pins
    // those marks exactly, so the fill happens here at conversion. Core
    // dabs grow into dark interior masses; plain touches grow slightly and
    // pull inward (below), closing sky holes without new dabs.
    let size = mark.size as f32 * if mark.core { 1.55 } else { 1.1 };
    // Elongated leaf touches (about 2.6:1), as in the reference canopy
    // (`tmp/original-screens/forest-top.PNG`); cores stay round dark masses.
    let ratio = if mark.core { 1.2 } else { 2.15 + 0.9 * q[2] };
    let round = normal.cross(Vec3::Y);
    let round = if round.length_squared() > 1e-4 {
        round.normalize()
    } else {
        Vec3::Y
    };
    let direction = if mark.core {
        round
    } else {
        // A leaf hangs from its twig: its long axis points outward and down,
        // scattered by the seed hash (no extra growth draws, so the golden
        // stream is untouched). Projected into the leaf plane so the dab
        // shader keeps its orthonormal axes contract.
        let tangent = if round.length_squared() > 1e-4 && round != Vec3::Y {
            round
        } else {
            Vec3::X
        };
        let bitangent = normal.cross(tangent).normalize_or_zero();
        let hanging = normal * 0.45 - Vec3::Y * 0.8
            + tangent * (q[0] - 0.5) * 0.9
            + bitangent * (q[1] - 0.5) * 0.9;
        let projected = hanging - normal * hanging.dot(normal);
        if projected.length_squared() > 1e-4 {
            projected.normalize()
        } else {
            round
        }
    };
    let (profile, dynamics) = if mark.core {
        (
            DabLodProfile::FoliageCore,
            DabDynamics::wind(0.45, r[3], 0.8),
        )
    } else {
        (
            DabLodProfile::Foliage,
            DabDynamics::wind(0.9, r[3], 1.0).with_gust_pale_back_threshold(q[0]),
        )
    };

    let position = if mark.core {
        mark.position.as_vec3()
    } else {
        // Leaf normals point outward from lobe and crown, so stepping
        // against the normal distributes the shell through the volume
        // (roughly 0.15-0.45 lobe radii, varying per leaf via the seed hash).
        mark.position.as_vec3() - normal * (mark.size as f32 * (0.55 + 0.75 * q[3]))
    };

    Dab {
        position,
        direction,
        size: Vec2::new(size, size * ratio),
        color: colour,
        secondary_color: secondary,
        seed: (mark.seed / 1000.0) as f32,
        brush_cell: 4.0 + (r[2] * 2.0 * 0.999).floor(),
        normal,
        height: 0.028,
        semantics: leaf_semantics(profile),
        dynamics,
    }
}

const fn bark_semantics() -> DabSemantics {
    DabSemantics::camera_facing().with_screen_bounds(Vec2::new(3.0, 10.0), Vec2::new(120.0, 500.0))
}

const fn leaf_semantics(profile: DabLodProfile) -> DabSemantics {
    DabSemantics::camera_facing()
        .with_screen_bounds(Vec2::new(5.0, 8.0), Vec2::new(64.0, 100.0))
        .with_lod_profile(profile)
}

fn species_index(species: TreeSpecies) -> usize {
    match species {
        TreeSpecies::Beech => 0,
        TreeSpecies::Birch => 1,
        TreeSpecies::Oak => 2,
        TreeSpecies::Maple => 3,
    }
}

/// `paint3` of the reference: three tones blended by how lit the spot is, with the edges moved per dab.
fn paint3(light: Vec3, middle: Vec3, shade: Vec3, lit: f32, edge: f32) -> Vec3 {
    let x = lit + (edge - 0.5) * 0.2;
    let colour = shade.lerp(middle, band(0.24, 0.36, x));
    colour.lerp(light, band(0.56, 0.7, x))
}

/// `smoothstep(a, b, x)` as the shaders compute it.
fn band(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// `jitter` of the reference: a turn of hue, and a change of saturation and value, per dab.
/// `r` carries the value, the hue and the saturation in its x, y and z.
fn jitter(colour: Vec3, r: Vec3, amount: f32) -> Vec3 {
    let angle = (r.y - 0.5) * 0.9 * amount;
    let axis = Vec3::splat(0.57735);
    let (sin, cos) = angle.sin_cos();
    let turned = colour * cos + axis.cross(colour) * sin + axis * axis.dot(colour) * (1.0 - cos);
    let grey = turned.dot(Vec3::new(0.3, 0.59, 0.11));
    let saturated = Vec3::splat(grey).lerp(turned, 1.0 + (r.z - 0.5) * 0.7 * amount);
    (saturated * (1.0 + (r.x - 0.5) * 0.5 * amount)).max(Vec3::ZERO)
}

/// Four stable values in `[0, 1)` for one mark, as the reference's `hash4(seed)`.
fn hash4(seed: f64, salt: u64) -> [f32; 4] {
    [
        unit(seed, salt),
        unit(seed, salt + 16),
        unit(seed, salt + 32),
        unit(seed, salt + 48),
    ]
}

/// A stable value in `[0, 1)` from a number and a salt (a 64-bit mixer, 24 bits kept).
fn unit(value: f64, salt: u64) -> f32 {
    let mut h = value.to_bits() ^ salt.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    h ^= h >> 33;
    h = h.wrapping_mul(0xff51_afd7_ed55_8ccd);
    h ^= h >> 33;
    h = h.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    h ^= h >> 33;
    (h >> 40) as f32 / 16_777_216.0
}

/// Whether a mark survives the density. Full density keeps every mark.
fn keeps(index: usize, salt: u64, density: f32) -> bool {
    density >= 1.0 || unit(index as f64, salt) < density
}

#[cfg(test)]
mod tests {
    use super::{SALT_LEAF, bark_dab, generate, hash4, leaf_dab};
    use crate::{
        engine::{contracts::ObjectId, paint::DabLodProfile},
        worlds::autumn::{
            AutumnWorldBuilder,
            forest_grow::{BarkMark, LeafMark, reference_wood},
            golden::{BARK_TOTAL, LEAF_TOTAL},
            tree::TreeSpecies,
        },
    };
    use glam::DVec3;

    #[test]
    fn full_density_keeps_the_reference_dab_counts_and_ranges() {
        let (trees, grown) = reference_wood();
        let ids: Vec<ObjectId> = (0..trees.len())
            .map(|index| ObjectId(index as u32))
            .collect();
        let dabs = generate(&grown, &ids, 1.0, AutumnWorldBuilder::sun());

        assert_eq!(dabs.bark.len(), BARK_TOTAL);
        assert_eq!(dabs.leaves.len(), LEAF_TOTAL);
        assert_eq!(dabs.bark_ranges.len(), trees.len());
        let mut expected_start = 0;
        for (range, counts) in dabs.bark_ranges.iter().zip(&grown.tree_counts) {
            assert_eq!(range.start, expected_start);
            assert_eq!(range.count, counts.bark);
            expected_start += range.count;
        }
        assert_eq!(
            dabs.bark.len() - expected_start,
            grown.understorey.bark,
            "understorey stems follow the trees"
        );
    }

    #[test]
    fn leaves_use_the_reference_semantics() {
        let (_, grown) = reference_wood();
        let dabs = generate(&grown, &[], 1.0, AutumnWorldBuilder::sun());
        let cores = dabs
            .leaves
            .iter()
            .filter(|dab| dab.semantics.lod_profile == DabLodProfile::FoliageCore)
            .count();
        let touches = dabs
            .leaves
            .iter()
            .filter(|dab| dab.semantics.lod_profile == DabLodProfile::Foliage)
            .count();
        assert_eq!(cores + touches, dabs.leaves.len());
        assert!(
            dabs.leaves
                .iter()
                .all(|dab| (4.0..6.0).contains(&dab.brush_cell))
        );
        assert!(
            dabs.leaves
                .iter()
                .all(|dab| dab.normal.is_finite() && dab.size.min_element() > 0.0)
        );
    }

    #[test]
    fn foliage_dabs_store_the_reference_full_backlight_endpoint() {
        let sun = AutumnWorldBuilder::sun();
        let mark = LeafMark {
            position: DVec3::new(0.0, 5.0, 0.0),
            normal: -sun.as_dvec3(),
            seed: 0.123,
            size: 1.0,
            family: 0,
            core: false,
        };

        let dab = leaf_dab(&mark, sun);
        assert_eq!(dab.semantics.lod_profile, DabLodProfile::Foliage);
        assert_eq!(
            dab.dynamics.gust_pale_back_threshold,
            hash4(mark.seed + 271.3, SALT_LEAF)[0]
        );
        assert!(
            dab.secondary_color.length_squared() > dab.color.length_squared(),
            "the backlit endpoint should brighten this leaf facing away from the reference sun"
        );
    }

    #[test]
    fn foliage_core_dabs_do_not_receive_gust_pale_back_thresholds() {
        let sun = AutumnWorldBuilder::sun();
        let mark = LeafMark {
            position: DVec3::new(0.0, 5.0, 0.0),
            normal: -sun.as_dvec3(),
            seed: 0.123,
            size: 1.0,
            family: 0,
            core: true,
        };

        let dab = leaf_dab(&mark, sun);

        assert_eq!(dab.semantics.lod_profile, DabLodProfile::FoliageCore);
        assert_eq!(dab.dynamics.gust_pale_back_threshold, -1.0);
    }
    #[test]
    fn foliage_leaves_hang_with_elongated_ratio() {
        let sun = AutumnWorldBuilder::sun();
        let mut down_sum = 0.0_f32;
        let mut ratio_sum = 0.0_f32;
        let mut count = 0;
        for index in 0..256 {
            // Deterministic phyllotaxis normals over the sphere.
            let azimuth = index as f32 * 2.399963;
            let y = 1.0 - (index as f32 + 0.5) / 256.0 * 2.0;
            let ring = (1.0 - y * y).max(0.0).sqrt();
            let normal = glam::Vec3::new(azimuth.cos() * ring, y, azimuth.sin() * ring);
            let mark = LeafMark {
                position: glam::DVec3::new(0.0, 5.0, 0.0),
                normal: normal.as_dvec3(),
                seed: (index as f64 * 0.618_033_988_75).fract(),
                size: 0.5,
                family: (index % 5) as u8,
                core: false,
            };
            let dab = leaf_dab(&mark, sun);
            assert!(
                dab.direction.dot(normal).abs() < 1e-3,
                "leaf axis must lie in the leaf plane"
            );
            down_sum += dab.direction.y;
            ratio_sum += dab.size.y / dab.size.x;
            count += 1;
        }
        let mean_down = down_sum / count as f32;
        let mean_ratio = ratio_sum / count as f32;
        assert!(
            mean_down < -0.3,
            "leaf axes should hang downward on average, got mean y {mean_down:.3}"
        );
        assert!(
            (2.3..=2.9).contains(&mean_ratio),
            "leaf ratio should average about 2.6, got {mean_ratio:.3}"
        );
    }
    #[test]
    fn crown_leaves_fill_the_volume_and_cores_read_as_dark_mass() {
        let sun = AutumnWorldBuilder::sun();
        let mut pulls = Vec::new();
        for index in 0..64 {
            let azimuth = index as f32 * 2.399963;
            let y = 1.0 - (index as f32 + 0.5) / 64.0 * 2.0;
            let ring = (1.0 - y * y).max(0.0).sqrt();
            let normal = glam::Vec3::new(azimuth.cos() * ring, y, azimuth.sin() * ring);
            let mark = LeafMark {
                position: glam::DVec3::new(0.0, 5.0, 0.0),
                normal: normal.as_dvec3(),
                seed: (index as f64 * 0.618_033_988_75).fract(),
                size: 0.5,
                family: (index % 5) as u8,
                core: false,
            };
            let dab = leaf_dab(&mark, sun);
            let offset = dab.position - mark.position.as_vec3();
            // every touch steps inward against its outward normal
            assert!(
                offset.dot(-normal) > 0.2,
                "leaf {index} should pull inside its shell, offset {offset}"
            );
            pulls.push(offset.length());
        }
        let min_pull = pulls.iter().cloned().fold(f32::INFINITY, f32::min);
        let max_pull = pulls.iter().cloned().fold(0.0_f32, f32::max);
        assert!(
            max_pull > min_pull * 1.4,
            "pull should vary per leaf: min {min_pull}, max {max_pull}"
        );

        let core_mark = LeafMark {
            position: glam::DVec3::new(0.0, 5.0, 0.0),
            normal: glam::Vec3::new(0.0, -1.0, 0.0).as_dvec3(),
            seed: 0.37,
            size: 1.0,
            family: 0,
            core: true,
        };
        let core_dab = leaf_dab(&core_mark, sun);
        assert!(
            core_dab.size.x > 1.4,
            "core dab should be enlarged past its mark size, got {}",
            core_dab.size.x
        );
        assert_eq!(core_dab.position, core_mark.position.as_vec3());
    }

    #[test]
    fn bark_dabs_are_wide_strokes_with_strong_side_contrast() {
        let sun = AutumnWorldBuilder::sun();
        let plain = BarkMark {
            position: glam::DVec3::new(0.0, 1.0, 0.0),
            direction: glam::DVec3::new(0.2, 1.0, 0.1),
            normal: sun.as_dvec3(),
            foot: 3.0,
            seed: 0.42,
            across: 0.2,
            along: 3.0,
            species: TreeSpecies::Maple,
            stem: false,
        };
        let dab = bark_dab(&plain, sun);
        assert!(
            (dab.size.x - 0.26).abs() < 1e-6,
            "trunk stroke should render wider than its mark, got {}",
            dab.size.x
        );
        let stem_dab = bark_dab(
            &BarkMark {
                stem: true,
                ..plain
            },
            sun,
        );
        assert!(
            (stem_dab.size.x - 0.2).abs() < 1e-6,
            "stem lines should keep their mark width, got {}",
            stem_dab.size.x
        );

        // sun-facing side vs shadow side across seeds: strong contrast
        let luminance = |normal: glam::Vec3, seed: f64| {
            let mark = BarkMark {
                normal: normal.as_dvec3(),
                seed,
                ..plain
            };
            bark_dab(&mark, sun).color.dot(glam::Vec3::splat(0.3333))
        };
        let mut lit_sum = 0.0;
        let mut shade_sum = 0.0;
        for index in 0..16 {
            let seed = index as f64 * 0.37 + 0.11;
            lit_sum += luminance(sun, seed);
            shade_sum += luminance(-sun, seed);
        }
        assert!(
            lit_sum > shade_sum * 1.8,
            "lit stripe should dominate the shade side: {lit_sum} vs {shade_sum}"
        );
    }

    #[test]
    fn understorey_stem_dabs_are_dark_lines_not_mossy_bark() {
        let sun = AutumnWorldBuilder::sun();
        let plain = BarkMark {
            position: glam::DVec3::new(0.0, 1.0, 0.0),
            direction: glam::DVec3::new(0.2, 1.0, 0.1),
            normal: glam::DVec3::new(1.0, 0.0, 0.0),
            foot: 0.5,
            seed: 0.42,
            across: 0.05,
            along: 2.0,
            species: TreeSpecies::Maple,
            stem: false,
        };
        let stem_mark = BarkMark {
            stem: true,
            ..plain
        };
        let plain_dab = bark_dab(&plain, sun);
        let stem_dab = bark_dab(&stem_mark, sun);
        let luminance = |colour: glam::Vec3| colour.x + colour.y + colour.z;
        assert!(
            luminance(stem_dab.color) < luminance(plain_dab.color),
            "stem dab should be darker than the same mark as bark: {:?} vs {:?}",
            stem_dab.color,
            plain_dab.color
        );
    }
}
