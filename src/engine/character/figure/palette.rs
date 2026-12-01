//! The wanderer's palettes and the painter's maths, as the reference's `figure.js` and `common.js` write them.
//!
//! A palette is three mixed colours: light, half-tone and shade. They are paint, not light: they are picked as they
//! should look on the canvas and are never tone-mapped.

use glam::{DVec4, Vec3, Vec4, vec3};

use crate::engine::{contracts::figure::PALETTE_COUNT, world::smoothstep};

/// Light, half-tone and shade.
pub(crate) type Palette = [Vec3; 3];

/// The reference's `DAY` palettes, in the slot order of the figure's uniform table.
pub(crate) const TABLE: [Palette; PALETTE_COUNT] =
    [SHIRT, TROUSERS, SKIN, BOOTS, HAIR, EYES, HAT, CLOAK];

pub(crate) const SHIRT: Palette = [
    vec3(0.97, 0.88, 0.68),
    vec3(0.64, 0.54, 0.45),
    vec3(0.29, 0.25, 0.32),
];
pub(crate) const TROUSERS: Palette = [
    vec3(0.6, 0.42, 0.27),
    vec3(0.36, 0.25, 0.2),
    vec3(0.18, 0.13, 0.18),
];
pub(crate) const SKIN: Palette = [
    vec3(1.0, 0.78, 0.58),
    vec3(0.76, 0.51, 0.39),
    vec3(0.4, 0.26, 0.28),
];
pub(crate) const BOOTS: Palette = [
    vec3(0.48, 0.3, 0.18),
    vec3(0.25, 0.16, 0.13),
    vec3(0.12, 0.08, 0.12),
];
pub(crate) const HAIR: Palette = [
    vec3(0.42, 0.28, 0.18),
    vec3(0.2, 0.14, 0.12),
    vec3(0.09, 0.07, 0.09),
];
pub(crate) const EYES: Palette = [
    vec3(0.2, 0.15, 0.14),
    vec3(0.12, 0.09, 0.1),
    vec3(0.06, 0.05, 0.07),
];
pub(crate) const HAT: Palette = [
    vec3(1.0, 0.88, 0.52),
    vec3(0.8, 0.62, 0.32),
    vec3(0.45, 0.34, 0.27),
];
pub(crate) const CLOAK: Palette = [
    vec3(0.24, 0.5, 0.74),
    vec3(0.11, 0.27, 0.52),
    vec3(0.07, 0.11, 0.3),
];

/// Warm light the leaves on the ground throw up into a figure's shade (the reference's `uBounce`).
pub(crate) const BOUNCE: Vec3 = vec3(0.1, 0.045, 0.0);

/// The low autumn sun the reference lights the wanderer with: `normalize(-0.44, 0.5, -0.75)`.
pub(crate) fn sun() -> Vec3 {
    vec3(-0.44, 0.5, -0.75).normalize()
}

/// How lit a spot with unit normal `normal` is, with no cast shadow (the reference's `clamp(dot * 0.85 + 0.42)`).
pub(crate) fn lit(normal: Vec3, sun: Vec3) -> f32 {
    (normal.dot(sun) * 0.85 + 0.42).clamp(0.0, 1.0)
}

/// Warm light from the ground, added to what faces down and is in shade.
pub(crate) fn bounced(colour: Vec3, normal: Vec3, lit: f32) -> Vec3 {
    colour + BOUNCE * (-normal.y).max(0.0) * (1.0 - lit)
}

/// Cool sky light, mixed into what faces up and is in shade.
pub(crate) fn sky_in_shade(colour: Vec3, normal: Vec3, lit: f32) -> Vec3 {
    colour.lerp(
        colour * Vec3::new(0.86, 0.92, 1.18),
        (1.0 - lit) * normal.y.max(0.0) * 0.6,
    )
}

/// The reference's `hash4(float)`: four unrelated values in [0, 1) for one number.
///
/// It is evaluated in double precision, as the values it is tested against were: the products it takes the fraction
/// of reach the thousands, where single precision keeps only the first few digits of that fraction.
pub(crate) fn hash4(n: f32) -> Vec4 {
    let n = f64::from(n);
    let fract = |x: f64| x - x.floor();
    let q = DVec4::new(
        fract(n * 0.1031),
        fract(n * 0.1030),
        fract(n * 0.0973),
        fract(n * 0.1099),
    );
    // q += dot(q, q.wzxy + 33.33): the dot product is taken before any component changes.
    let dot = q.dot(DVec4::new(q.w, q.z, q.x, q.y) + DVec4::splat(33.33));
    let q = q + DVec4::splat(dot);
    // fract((q.xxyz + q.yzzw) * q.zywx)
    let a = DVec4::new(q.x, q.x, q.y, q.z) + DVec4::new(q.y, q.z, q.z, q.w);
    let b = DVec4::new(q.z, q.y, q.w, q.x);
    let v = a * b;
    let out = |x: f64| (x - x.floor()) as f32;
    Vec4::new(out(v.x), out(v.y), out(v.z), out(v.w))
}

/// The painter's three mixes: `lit` says how far into the light a spot is; `r` moves the edges so one zone breaks
/// into the next stroke by stroke.
pub(crate) fn paint3(palette: &Palette, lit: f32, r: f32) -> Vec3 {
    let x = lit + (r - 0.5) * 0.2;
    let [light, half, shade] = *palette;
    let mixed = shade.lerp(half, smoothstep(0.24, 0.36, x));
    mixed.lerp(light, smoothstep(0.56, 0.7, x))
}

/// Broken colour: every stroke is mixed a little differently on the palette (value, hue, strength).
pub(crate) fn jitter(colour: Vec3, r: Vec3, amount: f32) -> Vec3 {
    let angle = (r.y - 0.5) * 0.9 * amount;
    let k = Vec3::splat(0.57735);
    let (sin, cos) = angle.sin_cos();
    let turned = colour * cos + k.cross(colour) * sin + k * k.dot(colour) * (1.0 - cos);
    let grey = turned.dot(vec3(0.3, 0.59, 0.11));
    let saturated = Vec3::splat(grey).lerp(turned, 1.0 + (r.z - 0.5) * 0.7 * amount);
    (saturated * (1.0 + (r.x - 0.5) * 0.5 * amount)).max(Vec3::ZERO)
}

/// Which painted part a mesh is, by its node and material names, in the order `figure.js` tests them.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PaintGroup {
    /// Casual suit: shirt above the trousers' split, trousers below.
    Suit,
    Skin,
    Shoes,
    Hair,
    Eyes,
    /// Eyebrows and lashes: the reference hides them, so they are neither drawn nor painted.
    Hidden,
}

impl PaintGroup {
    pub(crate) fn of_mesh(node: &str, material: &str) -> Self {
        let name = format!("{node} {material}");
        if name.contains("eyebrow") || name.contains("eyelash") {
            Self::Hidden
        } else if name.contains("casualsuit") {
            Self::Suit
        } else if name.contains("shoes") {
            Self::Shoes
        } else if name.contains("short01") {
            Self::Hair
        } else if name.contains("high-poly") {
            Self::Eyes
        } else {
            Self::Skin
        }
    }
}

#[cfg(test)]
mod tests {
    use glam::vec3;

    use super::{EYES, PaintGroup, SKIN, TABLE, hash4, jitter, paint3};
    use crate::engine::contracts::figure::{
        PALETTE_BOOTS, PALETTE_CLOAK, PALETTE_EYES, PALETTE_HAIR, PALETTE_HAT, PALETTE_SHIRT,
        PALETTE_SKIN, PALETTE_TROUSERS,
    };

    #[test]
    fn hash4_matches_values_evaluated_from_the_reference_formula() {
        // Evaluated in double precision with the reference's GLSL, in Node.
        let expected = [
            (0.5, [0.560_743, 0.580_550, 0.628_146, 0.604_874]),
            (3.0, [0.802_264, 0.520_798, 0.247_433, 0.403_202]),
            (17.25, [0.891_236, 0.464_167, 0.864_188, 0.448_295]),
            (1234.5, [0.295_456, 0.806_924, 0.313_493, 0.242_996]),
        ];
        for (n, values) in expected {
            let got = hash4(n).to_array();
            for (g, e) in got.iter().zip(values) {
                assert!((g - e).abs() < 1e-4, "hash4({n}) gave {got:?}");
            }
        }
    }

    #[test]
    fn paint3_picks_shade_in_shadow_and_light_in_the_sun() {
        assert!((paint3(&EYES, 0.0, 0.5) - EYES[2]).length() < 1e-6);
        assert!((paint3(&EYES, 1.0, 0.5) - EYES[0]).length() < 1e-6);
        let middle = paint3(&SKIN, 0.3, 0.5);
        assert!(middle.x <= SKIN[0].x && middle.x >= SKIN[2].x);
    }

    #[test]
    fn jitter_without_amount_leaves_the_colour_alone() {
        let colour = vec3(0.4, 0.3, 0.2);
        assert!((jitter(colour, vec3(0.2, 0.7, 0.9), 0.0) - colour).length() < 1e-6);
    }

    #[test]
    fn palette_table_follows_the_slot_constants() {
        assert_eq!(TABLE[PALETTE_SHIRT as usize], super::SHIRT);
        assert_eq!(TABLE[PALETTE_TROUSERS as usize], super::TROUSERS);
        assert_eq!(TABLE[PALETTE_SKIN as usize], super::SKIN);
        assert_eq!(TABLE[PALETTE_BOOTS as usize], super::BOOTS);
        assert_eq!(TABLE[PALETTE_HAIR as usize], super::HAIR);
        assert_eq!(TABLE[PALETTE_EYES as usize], super::EYES);
        assert_eq!(TABLE[PALETTE_HAT as usize], super::HAT);
        assert_eq!(TABLE[PALETTE_CLOAK as usize], super::CLOAK);
    }

    #[test]
    fn mesh_names_pick_the_reference_groups() {
        assert_eq!(
            PaintGroup::of_mesh("starter-man.eyebrow001", "starter-man.eyebrow001"),
            PaintGroup::Hidden
        );
        assert_eq!(
            PaintGroup::of_mesh("starter-man.eyelashes01", "starter-man.eyelashes01"),
            PaintGroup::Hidden
        );
        assert_eq!(
            PaintGroup::of_mesh(
                "starter-man.male_casualsuit06",
                "starter-man.male_casualsuit06"
            ),
            PaintGroup::Suit
        );
        assert_eq!(
            PaintGroup::of_mesh("starter-man.male_generic", "starter-man.body"),
            PaintGroup::Skin
        );
        assert_eq!(
            PaintGroup::of_mesh("starter-man.shoes05", "starter-man.shoes05"),
            PaintGroup::Shoes
        );
        assert_eq!(
            PaintGroup::of_mesh("starter-man.short01", "starter-man.short01"),
            PaintGroup::Hair
        );
        assert_eq!(
            PaintGroup::of_mesh("starter-man.high-poly", "starter-man.high-poly"),
            PaintGroup::Eyes
        );
    }
}
