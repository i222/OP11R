//! Camera-distance representation policy shared by render adapters.
//!
//! The policy selects continuous near/middle/far weights and an intentional
//! far cull without knowing which world content produced an object.

use glam::Vec3;

use crate::engine::contracts::HazeSettings;

/// Render representation selected for a stable world object.
///
/// The enum belongs to the engine contract. A world decides what geometry,
/// dabs and shadow inputs each band contains; the engine only selects and
/// blends bands from camera distance.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum RepresentationBand {
    Near,
    Middle,
    Far,
}

impl RepresentationBand {
    pub const ALL: [Self; 3] = [Self::Near, Self::Middle, Self::Far];

    pub const fn index(self) -> usize {
        match self {
            Self::Near => 0,
            Self::Middle => 1,
            Self::Far => 2,
        }
    }
}

/// Camera-distance policy shared by object render adapters.
///
/// `near_end` and `far_start` are the centers of the Near→Middle and
/// Middle→Far transitions. The transition width is deliberately continuous;
/// hysteresis only stabilizes the dominant band reported to discrete
/// adapters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RepresentationLodPolicy {
    pub near_end: f32,
    pub far_start: f32,
    pub transition_width: f32,
    pub cull_start: f32,
    pub cull_end: f32,
    pub hysteresis: f32,
}

impl Default for RepresentationLodPolicy {
    fn default() -> Self {
        Self::new(52.0, 110.0, 18.0, 480.0, 560.0, 3.0)
    }
}

impl RepresentationLodPolicy {
    /// Builds the intentional far cull from the scene's aerial perspective.
    ///
    /// The cull starts before the 98% mist point and completes at it. This
    /// keeps the object fade continuous while avoiding a second, unrelated
    /// distance policy for the far forest.
    pub fn from_haze(haze: HazeSettings) -> Self {
        let haze = haze.effective();
        if !haze.enabled || haze.density <= 0.0 {
            return Self::new(52.0, 110.0, 18.0, 10_000.0, 10_001.0, 3.0);
        }

        let mist_98_distance =
            haze.start_distance + -0.02_f32.ln() / (haze.density * 1.2).max(0.0001);
        let cull_end = mist_98_distance.max(110.0);
        let cull_start = (cull_end * 0.86).max(110.0);
        Self::new(52.0, 110.0, 18.0, cull_start, cull_end, 3.0)
    }

    pub const fn new(
        near_end: f32,
        far_start: f32,
        transition_width: f32,
        cull_start: f32,
        cull_end: f32,
        hysteresis: f32,
    ) -> Self {
        Self {
            near_end,
            far_start,
            transition_width,
            cull_start,
            cull_end,
            hysteresis,
        }
    }

    pub fn normalized(self) -> Self {
        let near_end = self.near_end.max(0.0);
        let far_start = self.far_start.max(near_end);
        let transition_width = self.transition_width.max(0.001);
        let cull_start = self.cull_start.max(far_start);
        let cull_end = self.cull_end.max(cull_start + 0.001);
        Self {
            near_end,
            far_start,
            transition_width,
            cull_start,
            cull_end,
            hysteresis: self.hysteresis.max(0.0),
        }
    }

    /// Returns continuous weights for all three representations.
    ///
    /// The representation weights sum to one before the intentional far
    /// cull visibility is applied. This lets an adapter cross-fade or use the
    /// weights as coverage while keeping the object anchored in world space.
    pub fn weights(self, distance: f32) -> RepresentationWeights {
        let policy = self.normalized();
        let distance = distance.max(0.0);
        let near_fade = smoothstep(
            policy.near_end - policy.transition_width,
            policy.near_end + policy.transition_width,
            distance,
        );
        let far_fade = smoothstep(
            policy.far_start - policy.transition_width,
            policy.far_start + policy.transition_width,
            distance,
        );
        let raw_near = 1.0 - near_fade;
        let raw_far = far_fade;
        let raw_middle = (1.0 - raw_near - raw_far).max(0.0);
        let total = (raw_near + raw_middle + raw_far).max(0.001);
        let visibility = 1.0 - smoothstep(policy.cull_start, policy.cull_end, distance);
        RepresentationWeights {
            near: raw_near / total,
            middle: raw_middle / total,
            far: raw_far / total,
            visibility,
        }
    }

    /// Returns a stable discrete band for adapters that cannot blend two
    /// representations in one draw.
    pub fn band_for_distance(
        self,
        distance: f32,
        previous: Option<RepresentationBand>,
    ) -> RepresentationBand {
        let policy = self.normalized();
        let distance = distance.max(0.0);
        if previous.is_none() {
            return policy.weights(distance).dominant_band();
        }
        let near_limit = policy.near_end;
        let far_limit = policy.far_start;
        let hysteresis = policy.hysteresis;

        match previous {
            Some(RepresentationBand::Near) if distance <= near_limit + hysteresis => {
                RepresentationBand::Near
            }
            Some(RepresentationBand::Middle)
                if distance >= near_limit - hysteresis && distance <= far_limit + hysteresis =>
            {
                RepresentationBand::Middle
            }
            Some(RepresentationBand::Far) if distance >= far_limit - hysteresis => {
                RepresentationBand::Far
            }
            _ if distance < near_limit => RepresentationBand::Near,
            _ if distance < far_limit => RepresentationBand::Middle,
            _ => RepresentationBand::Far,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RepresentationWeights {
    pub near: f32,
    pub middle: f32,
    pub far: f32,
    pub visibility: f32,
}

impl RepresentationWeights {
    pub const fn band(self, band: RepresentationBand) -> f32 {
        match band {
            RepresentationBand::Near => self.near,
            RepresentationBand::Middle => self.middle,
            RepresentationBand::Far => self.far,
        }
    }

    pub fn dominant_band(self) -> RepresentationBand {
        if self.near >= self.middle && self.near >= self.far {
            RepresentationBand::Near
        } else if self.middle >= self.far {
            RepresentationBand::Middle
        } else {
            RepresentationBand::Far
        }
    }

    pub fn total(self) -> f32 {
        self.near + self.middle + self.far
    }
}

/// Minimal engine input for one object representation state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RepresentationObject {
    pub id: u32,
    pub anchor: Vec3,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RepresentationLodState {
    pub object_id: u32,
    pub distance: f32,
    pub band: RepresentationBand,
    pub weights: RepresentationWeights,
}

impl RepresentationLodState {
    pub fn visible(self) -> bool {
        self.weights.total() > 0.001
            && self.weights.visibility > 0.001
            && self.weights.band(self.band) > 0.001
    }
}

/// Camera-driven states for a stable object registry.
///
/// The input order is the world registry order. When the registry is stable,
/// updates mutate states in place and do not rebuild topology or allocate.
#[derive(Clone, Debug)]
pub struct RepresentationLodFrame {
    policy: RepresentationLodPolicy,
    camera_position: Vec3,
    states: Vec<RepresentationLodState>,
    revision: u64,
}

impl RepresentationLodFrame {
    pub fn new(
        policy: RepresentationLodPolicy,
        camera_position: Vec3,
        objects: &[RepresentationObject],
    ) -> Self {
        let policy = policy.normalized();
        let states = objects
            .iter()
            .map(|object| state_for(policy, camera_position, *object, None))
            .collect();
        Self {
            policy,
            camera_position,
            states,
            revision: 1,
        }
    }

    pub fn update(&mut self, camera_position: Vec3, objects: &[RepresentationObject]) -> bool {
        let registry_changed = self.states.len() != objects.len()
            || self
                .states
                .iter()
                .zip(objects)
                .any(|(state, object)| state.object_id != object.id);
        if registry_changed {
            self.states = objects
                .iter()
                .map(|object| state_for(self.policy, camera_position, *object, None))
                .collect();
            self.camera_position = camera_position;
            self.revision = self.revision.wrapping_add(1);
            return true;
        }

        let mut changed = self.camera_position != camera_position;
        for (state, object) in self.states.iter_mut().zip(objects) {
            let next = state_for(self.policy, camera_position, *object, Some(state.band));
            changed |= *state != next;
            *state = next;
        }
        self.camera_position = camera_position;
        if changed {
            self.revision = self.revision.wrapping_add(1);
        }
        changed
    }

    pub fn policy(&self) -> RepresentationLodPolicy {
        self.policy
    }

    pub fn camera_position(&self) -> Vec3 {
        self.camera_position
    }

    pub fn states(&self) -> &[RepresentationLodState] {
        &self.states
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn band_counts(&self) -> [usize; 3] {
        let mut counts = [0; RepresentationBand::ALL.len()];
        for state in &self.states {
            counts[state.band.index()] += 1;
        }
        counts
    }

    pub fn visible_count(&self) -> usize {
        self.states.iter().filter(|state| state.visible()).count()
    }
}

fn state_for(
    policy: RepresentationLodPolicy,
    camera_position: Vec3,
    object: RepresentationObject,
    previous: Option<RepresentationBand>,
) -> RepresentationLodState {
    let delta = object.anchor - camera_position;
    let distance = delta.x.hypot(delta.z);
    let weights = policy.weights(distance);
    RepresentationLodState {
        object_id: object.id,
        distance,
        band: policy.band_for_distance(distance, previous),
        weights,
    }
}

fn smoothstep(edge0: f32, edge1: f32, value: f32) -> f32 {
    let t = ((value - edge0) / (edge1 - edge0).max(0.001)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::{
        RepresentationBand, RepresentationLodFrame, RepresentationLodPolicy, RepresentationObject,
    };
    use crate::engine::contracts::HazeSettings;

    #[test]
    fn weights_are_continuous_and_cover_one_representation() {
        let policy = RepresentationLodPolicy::new(50.0, 100.0, 10.0, 180.0, 220.0, 3.0);
        let near = policy.weights(0.0);
        let transition = policy.weights(55.0);
        let far = policy.weights(120.0);

        assert!((near.near - 1.0).abs() < 0.001);
        assert!((near.total() - 1.0).abs() < 0.001);
        assert!(transition.near > 0.0);
        assert!(transition.middle > 0.0);
        assert!(transition.total() <= 1.001);
        assert!(far.far > far.middle);
        assert!((far.total() - 1.0).abs() < 0.001);
        assert!(policy.weights(230.0).visibility < 0.001);
        let default_policy = RepresentationLodPolicy::default();
        assert!(default_policy.weights(230.0).visibility > 0.99);
        assert!(default_policy.weights(570.0).visibility < 0.001);
    }

    #[test]
    fn hysteresis_prevents_band_chatter_at_a_threshold() {
        let policy = RepresentationLodPolicy::new(50.0, 100.0, 10.0, 180.0, 220.0, 5.0);

        assert_eq!(
            policy.band_for_distance(54.0, Some(RepresentationBand::Near)),
            RepresentationBand::Near
        );
        assert_eq!(
            policy.band_for_distance(56.0, Some(RepresentationBand::Near)),
            RepresentationBand::Middle
        );
        assert_eq!(
            policy.band_for_distance(96.0, Some(RepresentationBand::Far)),
            RepresentationBand::Far
        );
        assert_eq!(
            policy.band_for_distance(94.0, Some(RepresentationBand::Far)),
            RepresentationBand::Middle
        );
    }

    #[test]
    fn frame_preserves_registry_identity_and_updates_in_place() {
        let objects = [
            RepresentationObject {
                id: 7,
                anchor: Vec3::new(0.0, 0.0, 0.0),
            },
            RepresentationObject {
                id: 8,
                anchor: Vec3::new(120.0, 0.0, 0.0),
            },
        ];
        let mut frame = RepresentationLodFrame::new(
            RepresentationLodPolicy::default(),
            Vec3::new(0.0, 2.0, 0.0),
            &objects,
        );
        let revision = frame.revision();

        assert_eq!(frame.states()[0].object_id, 7);
        assert_eq!(frame.states()[1].object_id, 8);
        assert_eq!(frame.band_counts().iter().sum::<usize>(), 2);
        assert!(frame.update(Vec3::new(1.0, 2.0, 0.0), &objects));
        assert!(frame.revision() > revision);
        assert_eq!(frame.states()[0].object_id, 7);
    }

    #[test]
    fn haze_owns_the_intentional_far_cull() {
        let policy = RepresentationLodPolicy::from_haze(HazeSettings::DEFAULT);

        assert!((480.0..560.0).contains(&policy.cull_end));
        assert!(policy.cull_start < policy.cull_end);
        assert_eq!(
            RepresentationLodPolicy::from_haze(HazeSettings::NONE).cull_end,
            10_001.0
        );
    }

    #[test]
    fn haze_derived_visibility_fades_monotonically() {
        let policy = RepresentationLodPolicy::from_haze(HazeSettings::DEFAULT);
        let mut previous = 1.0;

        for distance in (0..=600).step_by(5) {
            let visibility = policy.weights(distance as f32).visibility;
            assert!(visibility <= previous + 0.0001);
            previous = visibility;
        }
    }
}
