//! The wanderer's paint, as the reference paints him (`src/figure/figure.js`).
//!
//! Every frame the body is skinned from the animator's pose and painted. The body is triangles shaded in three flat
//! mixes with brushy edges, and dabs ride on it: pins on his clothes, skin, boots and hair, a hat's worth of dabs on
//! the hat, and one dab for each square of the cloak. Each dab's point is a bind-pose point carried through the same
//! joints as the skin under it, so the paint stays on him as he moves.
//!
//! The deviations from the reference are listed in `docs/technical/character-paint.md`.

mod cloak;
mod hat;
mod palette;
mod pins;

pub(crate) use palette::PaintGroup;

use glam::{Vec2, Vec3, Vec4};

use crate::engine::{
    character::{
        motion::AnimationInput,
        skin::{CharacterPose, CharacterSkin},
    },
    contracts::figure::{
        FigurePaletteUniform, FigureVertex, PALETTE_BOOTS, PALETTE_COUNT, PALETTE_EYES,
        PALETTE_HAIR, PALETTE_SHIRT, PALETTE_SKIN, PALETTE_TROUSERS,
    },
    paint::{Dab, DabDynamics, DabSemantics},
};
use palette::hash4;

/// The uniform table the figure shader reads: the world's `sun` he is lit by, the ground's bounce, and his palettes in slot order.
pub(crate) fn palette_uniform(sun: Vec3) -> FigurePaletteUniform {
    let mut colours = [[0.0; 4]; PALETTE_COUNT * 3];
    for (slot, palette) in palette::TABLE.iter().enumerate() {
        for (tone, colour) in palette.iter().enumerate() {
            colours[slot * 3 + tone] = colour.extend(1.0).to_array();
        }
    }
    FigurePaletteUniform {
        sun: sun.extend(0.0).to_array(),
        bounce: palette::BOUNCE.extend(0.0).to_array(),
        colours,
    }
}

/// The painted figure for one frame: triangles for the figure pass, and dabs for the dab pass.
#[derive(Clone, Debug, Default)]
pub(crate) struct PaintedFigure {
    pub(crate) vertices: Vec<FigureVertex>,
    pub(crate) dabs: Vec<Dab>,
}

/// The body this frame: its skin, the pose skinned from it, and the input that places it in the world.
pub(crate) struct BodyFrame<'a> {
    skin: &'a CharacterSkin,
    pose: &'a CharacterPose,
    input: AnimationInput,
}

impl BodyFrame<'_> {
    /// A joint's origin, in world metres.
    fn joint(&self, joint: usize) -> Vec3 {
        self.skin
            .world_point(self.pose.global(joint).w_axis.truncate(), self.input)
    }

    /// Bind-pose point `point` of corner `index`, in world metres, in this pose.
    fn corner_point(&self, index: usize, point: Vec3) -> Vec3 {
        self.skin
            .world_point(self.skin.skin_point(index, point, self.pose), self.input)
    }
}

/// The painter's state that outlives a frame: the pins, the hat's attachment, the cloak and the clock.
#[derive(Clone, Debug)]
pub(crate) struct FigurePaint {
    /// The reference's clock: it moves on by the frame's time, at most 1/20 s a frame, as its `tick` does.
    time: f32,
    /// Body metres to world metres. The reference's figure is this much taller than the player.
    scale: f32,
    /// The unit direction towards the world's sun, which lights every dab he gets.
    sun: Vec3,
    pins: pins::PinSet,
    hat: hat::Hat,
    cloak: cloak::Cloak,
}

impl FigurePaint {
    /// Builds the paint for a body lit by `sun`, or `None` when the body lacks a joint or a mesh
    /// the paint needs.
    pub(crate) fn new(skin: &CharacterSkin, sun: Vec3) -> Option<Self> {
        let scale = skin.scale();
        Some(Self {
            time: 0.0,
            scale,
            sun,
            pins: pins::PinSet::new(skin)?,
            hat: hat::Hat::new(skin)?,
            cloak: cloak::Cloak::new(skin, scale)?,
        })
    }

    /// Paints the figure in `pose` as seen from `camera`, writing the frame into `out`.
    pub(crate) fn update(
        &mut self,
        skin: &CharacterSkin,
        pose: &CharacterPose,
        input: AnimationInput,
        camera: Vec3,
        ground: &dyn Fn(Vec2) -> f32,
        out: &mut PaintedFigure,
    ) {
        let dt = input.dt.clamp(0.0, 1.0 / 20.0);
        self.time += dt;
        let body = BodyFrame { skin, pose, input };
        let hat = self.hat.world(&body);
        self.cloak.update(dt, &body, hat, self.time, ground);

        out.vertices.clear();
        out.dabs.clear();
        push_body_triangles(&body, &mut out.vertices);
        self.hat.push_triangles(hat, &mut out.vertices);
        self.cloak.push_triangles(&mut out.vertices);

        // The reference adds its meshes in this order, so the dabs of later meshes land on top.
        self.hat
            .push_dabs(hat, self.scale, camera, self.sun, &mut out.dabs);
        self.cloak
            .push_dabs(self.scale, camera, self.sun, &mut out.dabs);
        self.pins
            .push_dabs(&body, self.scale, camera, self.sun, &mut out.dabs);
    }
}

fn push_body_triangles(body: &BodyFrame, out: &mut Vec<FigureVertex>) {
    for (index, corner) in body.skin.corners().iter().enumerate() {
        let Some((palette, lower, split, grain)) = body_paint(corner.paint) else {
            continue;
        };
        let normal = body
            .skin
            .world_vector(
                body.skin.skin_normal(index, corner.normal, body.pose),
                body.input,
            )
            .normalize_or_zero();
        out.push(FigureVertex {
            position: body.corner_point(index, corner.position).to_array(),
            normal: normal.to_array(),
            alpha: 1.0,
            bind: corner.position.to_array(),
            palette,
            lower,
            split,
            grain,
        });
    }
}

/// The palettes, split and grain a body part is painted with: (upper palette, lower palette, split, grain scale).
fn body_paint(group: PaintGroup) -> Option<(u32, u32, f32, f32)> {
    match group {
        // The shirt is painted above the trousers' split, 0.98 m up the bind pose.
        PaintGroup::Suit => Some((PALETTE_SHIRT, PALETTE_TROUSERS, 0.98, 2.6)),
        PaintGroup::Skin => Some((PALETTE_SKIN, PALETTE_SKIN, NO_SPLIT, 2.2)),
        PaintGroup::Shoes => Some((PALETTE_BOOTS, PALETTE_BOOTS, NO_SPLIT, 2.2)),
        PaintGroup::Hair => Some((PALETTE_HAIR, PALETTE_HAIR, NO_SPLIT, 2.2)),
        PaintGroup::Eyes => Some((PALETTE_EYES, PALETTE_EYES, NO_SPLIT, 2.2)),
        PaintGroup::Hidden => None,
    }
}

/// A split below every height the body has: nothing is painted with the lower palette.
const NO_SPLIT: f32 = -10.0;

/// The random numbers the reference's dab shader draws for a dab with this seed: its brush mark, its turn and its
/// lift. They are not the ones the dab's own paint is drawn from.
fn shader_random(seed: f32) -> Vec4 {
    hash4(seed * 1.37 + 5.1)
}

/// One dab laid on a surface that faces the eye: the reference's camera-facing card.
struct Card {
    position: Vec3,
    /// The way the stroke runs. The shader turns the card to lie along it, as seen from the eye.
    direction: Vec3,
    /// Across and along the stroke, in metres.
    size: Vec2,
    colour: Vec3,
    secondary: Vec3,
    seed: f32,
    /// How many brush marks to choose from, starting at the first.
    marks: f32,
    /// Unit vector from the card to the eye. The card faces it, and it is the way the card stands off.
    eye: Vec3,
    /// How far the card stands off its surface toward the eye, in its own sizes (the reference's `lift`).
    lift: f32,
    /// The reference's screen limits. The shader ignores the minimum for dabs laid on surfaces.
    min_pixels: Vec2,
    max_pixels: Vec2,
}

impl Card {
    fn into_dab(self) -> Dab {
        let random = shader_random(self.seed);
        let half = self.size.max_element() * 0.5;
        let mut semantics =
            DabSemantics::surface_laid().with_screen_bounds(self.min_pixels, self.max_pixels);
        semantics.turnabout = 1.0;
        Dab {
            position: self.position,
            direction: self.direction,
            size: self.size,
            color: self.colour,
            secondary_color: self.secondary,
            seed: self.seed,
            brush_cell: (random.z * self.marks * 0.999).floor(),
            normal: self.eye,
            height: self.lift * half * (0.6 + 0.8 * random.y),
            semantics,
            dynamics: DabDynamics::stationary().with_glaze(1.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use glam::{Vec2, Vec3};

    use super::{Card, PaintGroup, body_paint};

    #[test]
    fn body_parts_pick_their_palettes_and_grain() {
        let (upper, lower, split, grain) = body_paint(PaintGroup::Suit).unwrap();
        assert_eq!((upper, lower), (0, 1));
        assert!((split - 0.98).abs() < 1e-6);
        assert!((grain - 2.6).abs() < 1e-6);
        assert!(body_paint(PaintGroup::Hidden).is_none());
    }

    #[test]
    fn cards_stand_off_toward_the_eye_by_half_their_long_side() {
        let dab = Card {
            position: Vec3::ZERO,
            direction: Vec3::X,
            size: Vec2::new(0.1, 0.2),
            colour: Vec3::splat(0.5),
            secondary: Vec3::splat(0.6),
            seed: 3.0,
            marks: 4.0,
            eye: Vec3::Z,
            lift: 0.4,
            min_pixels: Vec2::new(3.0, 6.0),
            max_pixels: Vec2::new(200.0, 400.0),
        }
        .into_dab();
        assert_eq!(dab.normal, Vec3::Z);
        // Half the long side times the lift, scaled by the shader's 0.6..1.4 factor.
        assert!(dab.height > 0.0 && dab.height <= 0.4 * 0.1 * 1.4 + 1e-6);
        assert!((0.0..4.0).contains(&dab.brush_cell));
        assert!(dab.semantics.turnabout > 0.5);
    }
}

/// Tests that need the hydrated starter-man body and walk.
#[cfg(test)]
mod body_tests {
    use std::path::Path;

    use glam::{Vec3, vec3};

    use super::{
        BodyFrame, FigurePaint, PaintedFigure, palette, palette_uniform, push_body_triangles,
    };
    use crate::engine::{
        character::{
            figure::pins::PinSet,
            motion::{AnimationInput, LocomotionAnimator},
            skin::{CharacterPose, CharacterSkin, FootLockState},
        },
        contracts::figure::{PALETTE_CLOAK, PALETTE_COUNT, PALETTE_HAT},
    };

    /// Where the eye stands in these tests: in front of the wanderer, a little above his head.
    const EYE: Vec3 = vec3(0.0, 1.5, -6.0);
    /// The sun these tests light the figure with: the reference's low sun as a unit direction.
    fn test_sun() -> Vec3 {
        vec3(-0.44, 0.5, -0.75).normalize()
    }

    fn load_skin() -> CharacterSkin {
        CharacterSkin::load(
            Path::new("assets/figure/starter-man.glb"),
            Path::new("assets/figure/starter-man-clips.glb"),
        )
        .expect("hydrated starter-man assets are required for the paint tests")
    }

    /// The pose and input after `frames` frames of walking straight ahead at the walk speed.
    fn walking(skin: &CharacterSkin, frames: usize) -> (CharacterPose, AnimationInput) {
        let dt = 1.0 / 60.0;
        let mut animator = LocomotionAnimator::new(skin.motion_metrics());
        let mut locks = FootLockState::default();
        let mut last = None;
        for frame in 0..=frames {
            let input = AnimationInput {
                dt,
                speed: if frame == 0 { 0.0 } else { 1.45 },
                velocity: if frame == 0 {
                    Vec3::ZERO
                } else {
                    vec3(0.0, 0.0, 1.45)
                },
                walking: true,
                intent_magnitude: 1.0,
                intent_yaw: Some(0.0),
                ground_point: vec3(0.0, 0.0, frame as f32 * 1.45 * dt),
                ..AnimationInput::default()
            };
            let animation = animator.update(input);
            last = Some((skin.evaluate_pose(input, &animation, &mut locks), input));
        }
        last.expect("at least one frame is walked")
    }

    #[test]
    fn the_paint_finds_every_joint_and_mesh_it_needs() {
        // A missing joint or mesh makes the paint quietly give up, so every name it looks up is checked here.
        let skin = load_skin();
        for joint in [
            "pelvis",
            "spine_02",
            "spine_03",
            "neck_01",
            "Head",
            "upperarm_l",
            "upperarm_r",
            "lowerarm_l",
            "lowerarm_r",
            "hand_l",
            "hand_r",
            "thigh_l",
            "thigh_r",
            "calf_l",
            "calf_r",
            "foot_l",
            "foot_r",
        ] {
            assert!(
                skin.joint_index(joint).is_some(),
                "the body has no joint named {joint}"
            );
        }
        for fragment in ["casualsuit", "generic", "shoes", "short01"] {
            assert!(
                skin.mesh_span(fragment).is_some(),
                "the body has no mesh for {fragment}"
            );
        }
        assert!(FigurePaint::new(&skin, test_sun()).is_some());
    }

    #[test]
    fn one_frame_paints_every_part_of_the_wanderer() {
        let skin = load_skin();
        let mut paint = FigurePaint::new(&skin, test_sun()).expect("the paint was checked above");
        let (pose, input) = walking(&skin, 10);
        let mut out = PaintedFigure::default();
        paint.update(&skin, &pose, input, EYE, &|_| 0.0, &mut out);

        assert!(!out.vertices.is_empty());
        assert_eq!(out.vertices.len() % 3, 0, "triangles come in threes");
        assert!(out.vertices.iter().all(|v| v.alpha == 1.0
            && v.position.iter().all(|c| c.is_finite())
            && v.normal.iter().all(|c| c.is_finite())));
        assert!(out.vertices.iter().all(|v| (v.palette as usize) < PALETTE_COUNT
            && (v.lower as usize) < PALETTE_COUNT));
        for palette in [PALETTE_HAT, PALETTE_CLOAK] {
            assert!(
                out.vertices.iter().any(|v| v.palette == palette),
                "no triangles painted in palette {palette}"
            );
        }
        // The hat has 460 dabs and the cloth 234 squares, before the pins.
        assert!(
            out.dabs.len() > 500,
            "expected the hat, cloak and pins to lay several hundred dabs, got {}",
            out.dabs.len()
        );
        assert!(
            out.dabs
                .iter()
                .all(|dab| (dab.dynamics.glaze - 1.0).abs() < f32::EPSILON),
            "the wanderer's dabs must receive the figure shadow glaze"
        );
    }

    #[test]
    fn pins_stay_on_the_painted_body_as_he_walks() {
        let skin = load_skin();
        let pins = PinSet::new(&skin).expect("the body has the meshes the pins are drawn on");
        let (pose, input) = walking(&skin, 40);
        let body = BodyFrame {
            skin: &skin,
            pose: &pose,
            input,
        };
        let mut painted = Vec::new();
        push_body_triangles(&body, &mut painted);
        let mut dabs = Vec::new();
        pins.push_dabs(&body, skin.scale(), EYE, test_sun(), &mut dabs);
        assert!(dabs.len() > 100, "only {} pins faced the eye", dabs.len());

        // Every fifth pin, to keep the search cheap. Each must sit on the painted body, within 2 cm of a corner;
        // a pin left at its bind-pose place would be far off by mid-stride.
        let worst = dabs
            .iter()
            .step_by(5)
            .map(|dab| {
                painted
                    .iter()
                    .map(|vertex| Vec3::from(vertex.position).distance(dab.position))
                    .fold(f32::INFINITY, f32::min)
            })
            .fold(0.0, f32::max);
        assert!(worst < 0.02, "a pin is {worst:.3} m off the painted body");
    }

    #[test]
    fn palette_uniform_lays_each_slot_out_as_the_shader_reads_it() {
        // figure.wgsl indexes the table as colours[3 * slot + tone].
        let sun = test_sun();
        let uniform = palette_uniform(sun);
        for (slot, palette) in palette::TABLE.iter().enumerate() {
            for (tone, colour) in palette.iter().enumerate() {
                let stored = uniform.colours[slot * 3 + tone];
                assert_eq!(
                    &stored[..3],
                    &colour.to_array()[..],
                    "slot {slot}, tone {tone}"
                );
            }
        }
        assert_eq!(uniform.sun, sun.extend(0.0).to_array());
        assert!((Vec3::from_slice(&uniform.sun[..3]).length() - 1.0).abs() < 1e-6);
    }
}
