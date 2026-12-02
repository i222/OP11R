//! Pins: dabs fixed to points of the wanderer's clothes, skin, boots and hair, carried with his body.
//!
//! As the reference's `pinDabs` does, the pins are drawn once from the bind pose with its own random stream (an LCG
//! seeded with 9151), weighted by the area of the faces they fall on so they spread evenly. Each frame a pin is put
//! through the same joints as the skin under it, and its stroke and surface are carried with it: a trouser pin runs
//! down the leg, a sleeve pin runs along the sleeve.

use std::ops::Range;

use glam::{DVec3, Vec2, Vec3};

use super::{
    BodyFrame, Card,
    palette::{self, Palette},
};
use crate::engine::{
    character::skin::{CharacterSkin, SkinVertex},
    paint::Dab,
};

/// The seed of the reference's random stream for the pins.
const SEED: u32 = 9151;
const UP: Vec3 = Vec3::Y;
const OUT: Vec3 = Vec3::X;
const FORWARD: Vec3 = Vec3::Z;

/// The reference's random stream: a 32-bit linear congruential generator read as a number in [0, 1).
struct Lcg(u32);

impl Lcg {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        f64::from(self.0) / 4_294_967_296.0
    }
}

/// The body parts the pins are drawn on, with the counts and paint the reference gives each.
#[derive(Clone, Copy, Debug)]
enum Part {
    Suit,
    Skin,
    Shoes,
    Hair,
}

#[derive(Clone, Debug)]
struct Style {
    palette: Palette,
    /// Across and along the stroke, in body metres.
    size: Vec2,
    direction: Vec3,
}

impl Part {
    /// The fragment of a mesh's node name that picks the part, as the reference's `partOf` tests it.
    fn fragment(self) -> &'static str {
        match self {
            Self::Suit => "casualsuit",
            Self::Skin => "generic",
            Self::Shoes => "shoes",
            Self::Hair => "short01",
        }
    }

    fn count(self) -> usize {
        match self {
            Self::Suit => 520,
            Self::Skin => 230,
            Self::Shoes => 70,
            Self::Hair => 50,
        }
    }

    /// The reference's `accept`: skin is painted only where it shows, the head and neck and the arms past the sleeves.
    fn accepts(self, point: Vec3) -> bool {
        match self {
            Self::Skin => point.y > 1.52 || point.x.abs() > 0.37,
            _ => true,
        }
    }

    /// The reference's `style`, in the bind pose.
    fn style(self, point: Vec3, normal: Vec3) -> Style {
        match self {
            // He was made standing with his arms straight out: a sleeve runs sideways, everything else runs down.
            Self::Suit => Style {
                palette: if point.y < 0.98 {
                    palette::TROUSERS
                } else {
                    palette::SHIRT
                },
                size: Vec2::new(0.055, 0.12),
                direction: if point.x.abs() > 0.2 && point.y > 1.3 {
                    OUT
                } else {
                    UP
                },
            },
            Self::Skin if point.x.abs() > 0.37 => Style {
                palette: palette::SKIN,
                size: if point.x.abs() > 0.78 {
                    Vec2::new(0.022, 0.04)
                } else {
                    Vec2::new(0.034, 0.08)
                },
                direction: OUT,
            },
            Self::Skin => Style {
                palette: palette::SKIN,
                size: Vec2::new(0.028, 0.05),
                direction: UP.cross(normal) + Vec3::new(0.0, 0.3, 0.0),
            },
            Self::Shoes => Style {
                palette: palette::BOOTS,
                size: Vec2::new(0.045, 0.085),
                direction: FORWARD,
            },
            Self::Hair => Style {
                palette: palette::HAIR,
                size: Vec2::new(0.035, 0.07),
                direction: UP,
            },
        }
    }
}

/// One pin: a corner of the body in the bind pose, and how its dab is painted.
#[derive(Clone, Debug)]
struct Pin {
    corner: usize,
    point: Vec3,
    normal: Vec3,
    /// Unit direction of the stroke, in the bind pose.
    direction: Vec3,
    palette: Palette,
    size: Vec2,
    seed: f32,
}

#[derive(Clone, Debug)]
pub(super) struct PinSet {
    pins: Vec<Pin>,
}

impl PinSet {
    /// Draws the pins over the body's parts from the bind pose, in the reference's order: suit, skin, shoes, hair.
    pub(super) fn new(skin: &CharacterSkin) -> Option<Self> {
        let mut random = Lcg(SEED);
        let mut pins = Vec::new();
        for part in [Part::Suit, Part::Skin, Part::Shoes, Part::Hair] {
            let span = skin.mesh_span(part.fragment())?;
            scatter(skin.corners(), span, part, &mut random, &mut pins);
        }
        Some(Self { pins })
    }

    /// Lays one dab per pin, where the body is this frame, lit by the world's `sun`. Pins on the far
    /// side of him are left out.
    pub(super) fn push_dabs(
        &self,
        body: &BodyFrame,
        scale: f32,
        camera: Vec3,
        sun: Vec3,
        out: &mut Vec<Dab>,
    ) {
        for pin in &self.pins {
            let a = body.corner_point(pin.corner, pin.point);
            // The reference skins the offset points with the same bones: the normal and the stroke come along.
            let b = body.corner_point(pin.corner, pin.point + pin.normal * 0.03);
            let c = body.corner_point(pin.corner, pin.point + pin.direction * 0.03);
            let normal = (b - a).normalize_or_zero();
            let to_eye = (camera - a).normalize_or_zero();
            if normal.dot(to_eye) < -0.05 {
                continue;
            }
            let random = palette::hash4(pin.seed);
            let lit = palette::lit(normal, sun);
            let colour = palette::paint3(&pin.palette, lit, random.x);
            let colour = palette::bounced(colour, normal, lit);
            let colour = palette::sky_in_shade(colour, normal, lit);
            let colour = palette::jitter(colour, Vec3::new(random.y, random.z, random.w), 0.45);
            let secondary =
                palette::jitter(colour * 1.22, Vec3::new(random.w, random.x, random.y), 0.5);
            out.push(
                Card {
                    position: a,
                    direction: c - a,
                    size: pin.size * (0.8 + 0.45 * random.y) * scale,
                    colour,
                    secondary,
                    seed: pin.seed,
                    marks: 6.0,
                    eye: to_eye,
                    lift: 0.3,
                    min_pixels: Vec2::new(2.5, 4.0),
                    max_pixels: Vec2::new(200.0, 400.0),
                }
                .into_dab(),
            );
        }
    }
}

/// Draws `part.count()` pins over the faces of one part, as `pinDabs` does.
fn scatter(
    corners: &[SkinVertex],
    span: Range<usize>,
    part: Part,
    random: &mut Lcg,
    pins: &mut Vec<Pin>,
) {
    let triangles = span.len() / 3;
    if triangles == 0 {
        return;
    }
    let corner = |triangle: usize, k: usize| span.start + triangle * 3 + k;

    // Larger faces are chosen more often, so the pins spread evenly. The running totals are kept as f32, as the
    // reference keeps them in a Float32Array, and the total is kept in double precision.
    let mut sums = Vec::with_capacity(triangles);
    let mut total = 0.0f64;
    for triangle in 0..triangles {
        let [a, b, c] = [0, 1, 2].map(|k| to_f64(corners[corner(triangle, k)].position));
        total += (b - a).cross(c - a).length();
        sums.push(total as f32);
    }

    let count = part.count();
    let mut made = 0;
    let mut tries = 0;
    while made < count && tries < count * 40 {
        tries += 1;
        let want = random.next() * total;
        let (mut low, mut high) = (0, triangles - 1);
        while low < high {
            let mid = (low + high) / 2;
            if f64::from(sums[mid]) < want {
                low = mid + 1;
            } else {
                high = mid;
            }
        }
        let index = corner(low, (random.next() * 3.0) as usize);
        let vertex = &corners[index];
        if !part.accepts(vertex.position) {
            continue;
        }
        let style = part.style(vertex.position, vertex.normal);
        pins.push(Pin {
            corner: index,
            point: vertex.position,
            normal: vertex.normal,
            direction: style.direction.normalize_or_zero(),
            palette: style.palette,
            size: style.size,
            seed: (random.next() * 1000.0) as f32,
        });
        made += 1;
    }
}

fn to_f64(v: Vec3) -> DVec3 {
    DVec3::new(f64::from(v.x), f64::from(v.y), f64::from(v.z))
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::{Lcg, Part, SEED, scatter};
    use crate::engine::character::figure::palette::PaintGroup;
    use crate::engine::character::skin::SkinVertex;

    /// A flat square of `2 × 2` metres at height `y`, as two triangles of six corners.
    fn square(y: f32) -> Vec<SkinVertex> {
        let corners = [
            Vec3::new(-1.0, y, -1.0),
            Vec3::new(1.0, y, -1.0),
            Vec3::new(1.0, y, 1.0),
            Vec3::new(-1.0, y, -1.0),
            Vec3::new(1.0, y, 1.0),
            Vec3::new(-1.0, y, 1.0),
        ];
        corners
            .into_iter()
            .map(|position| SkinVertex {
                position,
                normal: Vec3::Y,
                joints: [0; 4],
                weights: [1.0, 0.0, 0.0, 0.0],
                color: [1.0; 3],
                mesh_transform: glam::Mat4::IDENTITY,
                mesh: 0,
                paint: PaintGroup::Suit,
            })
            .collect()
    }

    #[test]
    fn the_stream_is_the_reference_lcg() {
        // From a zero state the first number is the increment over 2^32.
        let first = Lcg(0).next();
        assert!((first - 1_013_904_223.0 / 4_294_967_296.0).abs() < 1e-12);
        // From the pins' seed, one step of the same recurrence.
        let from_seed = Lcg(SEED).next();
        let expected = (9151u64 * 1_664_525 + 1_013_904_223) % (1 << 32);
        assert!((from_seed - expected as f64 / 4_294_967_296.0).abs() < 1e-12);
    }

    #[test]
    fn a_part_gets_its_count_of_pins_inside_its_corners() {
        let corners = square(1.0);
        let mut random = Lcg(SEED);
        let mut pins = Vec::new();
        scatter(&corners, 0..6, Part::Suit, &mut random, &mut pins);
        assert_eq!(pins.len(), Part::Suit.count());
        assert!(pins.iter().all(|pin| (0..6).contains(&pin.corner)));
        assert!(pins.iter().all(|pin| pin.direction.is_finite()));
    }

    #[test]
    fn the_same_seed_gives_the_same_pins() {
        let corners = square(1.0);
        let draw = || {
            let mut random = Lcg(SEED);
            let mut pins = Vec::new();
            scatter(&corners, 0..6, Part::Hair, &mut random, &mut pins);
            pins.iter()
                .map(|pin| (pin.corner, pin.seed))
                .collect::<Vec<_>>()
        };
        assert_eq!(draw(), draw());
    }
}
