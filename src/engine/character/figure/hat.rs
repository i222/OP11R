//! The hat: a low lathed crown and a wide brim, set on the Head bone and painted with 460 dabs.
//!
//! The reference attaches the hat to the Head bone as it stands in the bind pose, so the hat's place in the head's
//! space is fixed and it follows the head through every pose.

use std::f64::consts::TAU;

use glam::{Mat4, Vec2, Vec3};

use super::{BodyFrame, Card, NO_SPLIT, palette};
use crate::engine::{
    character::skin::CharacterSkin,
    contracts::figure::{FigureVertex, PALETTE_HAT},
    paint::Dab,
};

/// The crown and brim as (radius, height) from the crown's top outward, as the reference lathes them.
const PROFILE: [(f32, f32); 8] = [
    (0.0, 0.15),
    (0.05, 0.143),
    (0.095, 0.11),
    (0.118, 0.05),
    (0.125, 0.0),
    (0.21, -0.035),
    (0.3, -0.075),
    (0.37, -0.105),
];
const SEGMENTS: usize = 22;
/// Dabs on the hat: one in three over the crown, the rest over the brim.
const DABS: usize = 460;

#[derive(Clone, Copy, Debug)]
struct HatVertex {
    position: Vec3,
    normal: Vec3,
    uv: Vec2,
}

/// A dab on the hat, in the hat's own space.
#[derive(Clone, Debug)]
struct HatDab {
    position: Vec3,
    direction: Vec3,
    normal: Vec3,
    seed: f32,
}

#[derive(Clone, Debug)]
pub(super) struct Hat {
    head: usize,
    /// The hat in the Head bone's space, as it was attached in the bind pose.
    attached: Mat4,
    vertices: Vec<HatVertex>,
    /// The triangles, three vertex indices each.
    corners: Vec<usize>,
    dabs: Vec<HatDab>,
}

impl Hat {
    pub(super) fn new(skin: &CharacterSkin) -> Option<Self> {
        let head = skin.joint_index("Head")?;
        // `hat.position.set(0, 1.805, -0.012)` and `hat.rotation.x = -0.1`, in skin space.
        let placement =
            Mat4::from_translation(Vec3::new(0.0, 1.805, -0.012)) * Mat4::from_rotation_x(-0.1);
        // `Object3D.attach`: the hat keeps the transform it had against the bone in the bind pose.
        let attached = skin.bind_global(head).inverse() * placement;
        let (vertices, corners) = lathe();
        Some(Self {
            head,
            attached,
            vertices,
            corners,
            dabs: hat_dabs(),
        })
    }

    /// The hat's transform in world metres this frame.
    pub(super) fn world(&self, body: &BodyFrame) -> Mat4 {
        body.skin.world_matrix(body.input) * body.pose.global(self.head) * self.attached
    }

    pub(super) fn push_triangles(&self, hat: Mat4, out: &mut Vec<FigureVertex>) {
        for &index in &self.corners {
            let vertex = self.vertices[index];
            out.push(FigureVertex {
                position: hat.transform_point3(vertex.position).to_array(),
                normal: hat
                    .transform_vector3(vertex.normal)
                    .normalize_or_zero()
                    .to_array(),
                alpha: 1.0,
                // The reference paints the hat from its uv, at 0.6 of it.
                bind: [vertex.uv.x * 0.6, vertex.uv.y * 0.6, 0.0],
                palette: PALETTE_HAT,
                lower: PALETTE_HAT,
                split: NO_SPLIT,
                grain: 3.0,
            });
        }
    }

    pub(super) fn push_dabs(
        &self,
        hat: Mat4,
        scale: f32,
        camera: Vec3,
        sun: Vec3,
        out: &mut Vec<Dab>,
    ) {
        for dab in &self.dabs {
            let position = hat.transform_point3(dab.position);
            let normal = hat.transform_vector3(dab.normal).normalize_or_zero();
            let random = palette::hash4(dab.seed * 3.7 + 1.0);
            // C7: the crown faces the sky, so the plain curve put it in the
            // cream light tone; scaled down it reads as the reference's
            // mid-tan half-tone (measured crown mean 0.66, top 0.84).
            let lit = palette::lit(normal, sun) * 0.82;
            // The hat takes no bounce and no sky: only its own colour, broken stroke by stroke.
            let colour = palette::jitter(
                palette::paint3(&palette::HAT, lit, random.x),
                Vec3::new(random.y, random.z, random.w),
                0.4,
            );
            out.push(
                Card {
                    position,
                    direction: hat.transform_vector3(dab.direction),
                    size: Vec2::new(0.065, 0.15) * (0.8 + 0.5 * random.y) * scale,
                    colour,
                    secondary: colour * 1.25,
                    seed: dab.seed,
                    marks: 4.0,
                    eye: (camera - position).normalize_or_zero(),
                    lift: 0.4,
                    min_pixels: Vec2::new(3.0, 6.0),
                    max_pixels: Vec2::new(200.0, 400.0),
                }
                .into_dab(),
            );
        }
    }
}

/// Three.js's `LatheGeometry`: each profile point's normal is the segment's normal averaged with the one before it,
/// and the profile is turned round the axis `SEGMENTS` times.
fn lathe() -> (Vec<HatVertex>, Vec<usize>) {
    let points = PROFILE.len();
    let mut init = Vec::with_capacity(points);
    let mut previous = Vec3::ZERO;
    for j in 0..points {
        if j == 0 {
            let (dx, dy) = (PROFILE[1].0 - PROFILE[0].0, PROFILE[1].1 - PROFILE[0].1);
            previous = Vec3::new(dy, -dx, 0.0);
            init.push(previous.normalize_or_zero());
        } else if j == points - 1 {
            init.push(previous);
        } else {
            let (dx, dy) = (
                PROFILE[j + 1].0 - PROFILE[j].0,
                PROFILE[j + 1].1 - PROFILE[j].1,
            );
            let current = Vec3::new(dy, -dx, 0.0);
            init.push((current + previous).normalize_or_zero());
            previous = current;
        }
    }

    let mut vertices = Vec::with_capacity((SEGMENTS + 1) * points);
    for i in 0..=SEGMENTS {
        let phi = i as f32 / SEGMENTS as f32 * std::f32::consts::TAU;
        let (sin, cos) = phi.sin_cos();
        for (j, &(radius, height)) in PROFILE.iter().enumerate() {
            vertices.push(HatVertex {
                position: Vec3::new(radius * sin, height, radius * cos),
                normal: Vec3::new(init[j].x * sin, init[j].y, init[j].x * cos),
                uv: Vec2::new(i as f32 / SEGMENTS as f32, j as f32 / (points - 1) as f32),
            });
        }
    }

    let mut corners = Vec::with_capacity(SEGMENTS * (points - 1) * 6);
    for i in 0..SEGMENTS {
        for j in 0..points - 1 {
            let base = j + i * points;
            let (a, b, c, d) = (base, base + points, base + points + 1, base + 1);
            corners.extend_from_slice(&[a, b, d, c, d, b]);
        }
    }
    (vertices, corners)
}

/// The hat's 460 dabs, laid on a golden-angle spiral: one in three over the crown, the rest over the brim.
fn hat_dabs() -> Vec<HatDab> {
    (0..DABS)
        .map(|i| {
            let angle = (i as f64 * 2.399_963) % TAU;
            let brim = i % 3 != 0;
            let t = (i as f64 * 0.618) % 1.0;
            let radius = if brim {
                0.15 + 0.2 * t
            } else {
                0.03 + 0.085 * t
            };
            let (sin, cos) = (angle.sin(), angle.cos());
            let height = if brim {
                -(radius - 0.125) * 0.42
            } else {
                0.15 - radius * 0.6
            };
            let normal = if brim {
                Vec3::new((cos * 0.45) as f32, 1.0, (sin * 0.45) as f32)
            } else {
                Vec3::new((cos * 0.7) as f32, 0.7, (sin * 0.7) as f32)
            };
            HatDab {
                position: Vec3::new(
                    (cos * radius) as f32,
                    (height + 0.006) as f32,
                    (sin * radius) as f32,
                ),
                direction: Vec3::new(-sin as f32, 0.0, cos as f32),
                normal,
                seed: i as f32,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{DABS, PROFILE, SEGMENTS, hat_dabs, lathe};

    #[test]
    fn lathe_has_the_reference_counts() {
        let (vertices, corners) = lathe();
        assert_eq!(vertices.len(), (SEGMENTS + 1) * PROFILE.len());
        // Two triangles per profile segment per lathe segment, three corners each.
        assert_eq!(corners.len(), SEGMENTS * (PROFILE.len() - 1) * 6);
        assert!(corners.iter().all(|&index| index < vertices.len()));
    }

    #[test]
    fn hat_crown_reads_as_mid_tan_not_cream() {
        use super::super::palette;
        use glam::Vec3;
        let sun = Vec3::new(-0.44, 0.5, -0.75).normalize();
        // Mirrors push_dabs: the C7 scale on the plain curve.
        let lit = |normal: Vec3| palette::lit(normal, sun) * 0.82;
        let dabs = hat_dabs();
        let crown: Vec<f32> = dabs
            .iter()
            .enumerate()
            .filter(|(i, _)| i % 3 == 0)
            .map(|(_, d)| lit(d.normal.normalize_or_zero()))
            .collect();
        let mean = crown.iter().sum::<f32>() / crown.len() as f32;
        assert!(
            mean < 0.58,
            "crown mean lit should sit in the half-tone, got {mean:.2}"
        );
        let top = lit(Vec3::Y);
        assert!(
            top < 0.72 && top > 0.6,
            "zenith should stay half/light-edge (tan with sun stamps), got {top:.2}"
        );
    }

    #[test]
    fn hat_has_460_dabs_in_the_reference_layout() {
        let dabs = hat_dabs();
        assert_eq!(dabs.len(), DABS);
        // Dab 0 is over the crown at angle 0: radius 0.03, height 0.15 - 0.03 * 0.6, lifted by 0.006.
        assert!((dabs[0].position.x - 0.03).abs() < 1e-6);
        assert!((dabs[0].position.y - (0.15 - 0.03 * 0.6 + 0.006)).abs() < 1e-6);
    }
}
