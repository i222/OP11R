//! Reference palette and colour mixing for fallen leaves on the Autumn ground.

use glam::Vec3;

pub(crate) const LIGHT: [Vec3; 6] = [
    Vec3::new(0.97, 0.71, 0.20),
    Vec3::new(0.94, 0.50, 0.13),
    Vec3::new(0.80, 0.25, 0.11),
    Vec3::new(0.64, 0.45, 0.28),
    Vec3::new(0.56, 0.62, 0.20),
    Vec3::new(0.74, 0.58, 0.42),
];

pub(crate) const MIDDLE: [Vec3; 6] = [
    Vec3::new(0.74, 0.47, 0.15),
    Vec3::new(0.70, 0.33, 0.11),
    Vec3::new(0.58, 0.18, 0.11),
    Vec3::new(0.45, 0.30, 0.21),
    Vec3::new(0.34, 0.42, 0.15),
    Vec3::new(0.50, 0.38, 0.30),
];

pub(crate) const SHADE: [Vec3; 6] = [
    Vec3::new(0.43, 0.25, 0.20),
    Vec3::new(0.40, 0.19, 0.18),
    Vec3::new(0.33, 0.12, 0.17),
    Vec3::new(0.25, 0.18, 0.22),
    Vec3::new(0.16, 0.25, 0.20),
    Vec3::new(0.27, 0.22, 0.27),
];

/// The reference `paint3`: blend shade, middle and light tones by illumination.
pub(crate) fn paint3(kind: usize, lit: f32, edge: f32) -> Vec3 {
    let kind = kind.min(LIGHT.len() - 1);
    let x = lit + (edge - 0.5) * 0.2;
    let colour = SHADE[kind].lerp(MIDDLE[kind], smoothstep(0.24, 0.36, x));
    colour.lerp(LIGHT[kind], smoothstep(0.56, 0.7, x))
}

/// The reference per-dab hue, saturation and value variation.
pub(crate) fn jitter(colour: Vec3, random: Vec3, amount: f32) -> Vec3 {
    let angle = (random.y - 0.5) * 0.9 * amount;
    let axis = Vec3::splat(0.57735);
    let (sin, cos) = angle.sin_cos();
    let turned = colour * cos + axis.cross(colour) * sin + axis * axis.dot(colour) * (1.0 - cos);
    let grey = turned.dot(Vec3::new(0.3, 0.59, 0.11));
    let saturated = Vec3::splat(grey).lerp(turned, 1.0 + (random.z - 0.5) * 0.7 * amount);
    (saturated * (1.0 + (random.x - 0.5) * 0.5 * amount)).max(Vec3::ZERO)
}

fn smoothstep(edge0: f32, edge1: f32, value: f32) -> f32 {
    let t = ((value - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::{LIGHT, MIDDLE, SHADE, jitter, paint3};

    // Guards the copied constants against accidental edits. The values were
    // checked by hand against `LIT_L`, `LIT_M` and `LIT_S` in the reference's
    // `src/world/floor.js`; this test does not read the reference itself.
    #[test]
    fn litter_palette_constants_are_unchanged() {
        assert_eq!(
            LIGHT,
            [
                Vec3::new(0.97, 0.71, 0.20),
                Vec3::new(0.94, 0.50, 0.13),
                Vec3::new(0.80, 0.25, 0.11),
                Vec3::new(0.64, 0.45, 0.28),
                Vec3::new(0.56, 0.62, 0.20),
                Vec3::new(0.74, 0.58, 0.42),
            ]
        );
        assert_eq!(
            MIDDLE,
            [
                Vec3::new(0.74, 0.47, 0.15),
                Vec3::new(0.70, 0.33, 0.11),
                Vec3::new(0.58, 0.18, 0.11),
                Vec3::new(0.45, 0.30, 0.21),
                Vec3::new(0.34, 0.42, 0.15),
                Vec3::new(0.50, 0.38, 0.30),
            ]
        );
        assert_eq!(
            SHADE,
            [
                Vec3::new(0.43, 0.25, 0.20),
                Vec3::new(0.40, 0.19, 0.18),
                Vec3::new(0.33, 0.12, 0.17),
                Vec3::new(0.25, 0.18, 0.22),
                Vec3::new(0.16, 0.25, 0.20),
                Vec3::new(0.27, 0.22, 0.27),
            ]
        );
    }

    #[test]
    fn paint3_reaches_reference_shade_and_light_endpoints() {
        for kind in 0..LIGHT.len() {
            assert_eq!(paint3(kind, 0.0, 0.5), SHADE[kind]);
            assert_eq!(paint3(kind, 1.0, 0.5), LIGHT[kind]);
        }
    }

    #[test]
    fn zero_amount_jitter_leaves_colour_unchanged() {
        let colour = Vec3::new(0.25, 0.5, 0.75);
        assert_eq!(jitter(colour, Vec3::new(0.1, 0.6, 0.9), 0.0), colour);
    }
}
