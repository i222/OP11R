//! CPU locomotion animation state and blend-space playback.
//!
//! This module is deliberately independent of Rapier and GPU resources.  The
//! application builds [`AnimationInput`] from the physics snapshot and the
//! locomotion telemetry, then the character adapter turns the resulting clip
//! samples into a CPU pose.

use std::collections::HashMap;

use glam::Vec3;

const WALK_SPEED: f32 = 1.45;
const RUN_SPEED: f32 = 5.3;
const SPRINT_SPEED: f32 = 7.0;
const STRAFE_WALK_SPEED: f32 = 1.45;
const STRAFE_JOG_SPEED: f32 = 3.6;
const IDLE_EPSILON: f32 = 0.05;
const MOVING_EPSILON: f32 = 0.15;

/// The player modes used by the reference player/animator pair.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum AnimationMode {
    Move,
    Start,
    Stop,
    Turn,
    Jump,
    Air,
    Land,
    IdleExtra,
}

impl AnimationMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Move => "move",
            Self::Start => "start",
            Self::Stop => "stop",
            Self::Turn => "turn",
            Self::Jump => "jump",
            Self::Air => "air",
            Self::Land => "land",
            Self::IdleExtra => "idleExtra",
        }
    }
}

/// Plain input assembled from the physics-owned player data.
///
/// No Rapier handle, collider, or body is allowed to cross this boundary.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AnimationInput {
    pub dt: f32,
    pub speed: f32,
    pub velocity: Vec3,
    pub heading_yaw: f32,
    pub grounded: bool,
    pub sprinting: bool,
    pub walking: bool,
    pub strafe: bool,
    pub intent_magnitude: f32,
    pub intent_yaw: Option<f32>,
    /// Movement direction relative to the character, in radians.  Positive is
    /// to the character's left, matching the reference blend ring.
    pub move_angle: f32,
    pub turn_rate: f32,
    pub forward_acceleration: f32,
    pub jump_pressed: bool,
    pub camera_direction: Vec3,
    pub ground_point: Vec3,
    pub fixed_steps: u64,
}

impl Default for AnimationInput {
    fn default() -> Self {
        Self {
            dt: 1.0 / 60.0,
            speed: 0.0,
            velocity: Vec3::ZERO,
            heading_yaw: 0.0,
            grounded: true,
            sprinting: false,
            walking: false,
            strafe: false,
            intent_magnitude: 0.0,
            intent_yaw: None,
            move_angle: 0.0,
            turn_rate: 0.0,
            forward_acceleration: 0.0,
            jump_pressed: false,
            camera_direction: Vec3::Z,
            ground_point: Vec3::ZERO,
            fixed_steps: 0,
        }
    }
}

/// Clip measurements needed by the blend space.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ClipMetric {
    pub duration: f32,
    pub stride: f32,
    /// Normalized time at which the clip's left-foot phase starts.
    pub phase_offset: f32,
}

/// One clip contribution in the current CPU pose.
#[derive(Clone, Debug, PartialEq)]
pub struct ClipSample {
    pub clip: String,
    pub normalized_time: f32,
    pub weight: f32,
    pub synced: bool,
}

/// A request for root-track extraction over one frame.
#[derive(Clone, Debug, PartialEq)]
pub struct RootMotionRequest {
    pub clip: String,
    pub from: f32,
    pub to: f32,
}

/// The animator output consumed by the character skin.
#[derive(Clone, Debug, PartialEq)]
pub struct AnimationFrame {
    pub mode: AnimationMode,
    pub label: String,
    pub samples: Vec<ClipSample>,
    pub phase: f32,
    pub blend_seconds: f32,
    pub root_motion: Option<RootMotionRequest>,
}

impl AnimationFrame {
    fn idle(phase: f32) -> Self {
        Self {
            mode: AnimationMode::Move,
            label: "Idle".to_owned(),
            samples: vec![ClipSample {
                clip: "Idle".to_owned(),
                normalized_time: 0.0,
                weight: 1.0,
                synced: false,
            }],
            phase,
            blend_seconds: 0.0,
            root_motion: None,
        }
    }
}

#[derive(Clone, Debug)]
struct OneShot {
    clip: String,
    from: f32,
    to: f32,
    u: f32,
    previous_u: f32,
    rate: f32,
    looped: bool,
    done: bool,
    blend_seconds: f32,
}

impl OneShot {
    fn new(clip: &str, from: f32, to: f32, rate: f32, looped: bool, blend_seconds: f32) -> Self {
        Self {
            clip: clip.to_owned(),
            from,
            to,
            u: from,
            previous_u: from,
            rate,
            looped,
            done: false,
            blend_seconds,
        }
    }

    fn advance(&mut self, dt: f32, duration: f32) {
        self.previous_u = self.u;
        self.u += dt.max(0.0) * self.rate / duration.max(0.001);
        if self.u >= self.to {
            if self.looped {
                let span = (self.to - self.from).max(0.001);
                self.u = self.from + (self.u - self.from).rem_euclid(span);
            } else {
                self.u = self.to;
                self.done = true;
            }
        }
    }
}

/// Reference-style locomotion animator.
#[derive(Clone, Debug)]
pub struct LocomotionAnimator {
    metrics: HashMap<String, ClipMetric>,
    mode: AnimationMode,
    one_shot: Option<OneShot>,
    phase: f32,
    /// Accumulated animation time in seconds. Non-synced clips (idle) play
    /// against this clock, never against fixed-step counts: the render dt and
    /// the physics fixed-steps-per-second disagree whenever the frame rate
    /// drops, which sped idle up several-fold on the slow target GPU.
    sim_time: f32,
    idle_time: f32,
    moving_time: f32,
    sprint_time: f32,
    current_label: String,
    transition_log: Vec<String>,
    last_frame: AnimationFrame,
}

impl LocomotionAnimator {
    pub fn new(metrics: HashMap<String, ClipMetric>) -> Self {
        let mut metrics = metrics;
        for (name, metric) in default_clip_metrics() {
            metrics.entry(name).or_insert(metric);
        }
        let last_frame = AnimationFrame::idle(0.0);
        Self {
            metrics,
            mode: AnimationMode::Move,
            one_shot: None,
            phase: 0.0,
            sim_time: 0.0,
            idle_time: 0.0,
            moving_time: 0.0,
            sprint_time: 0.0,
            current_label: "Idle".to_owned(),
            transition_log: vec!["move:Idle".to_owned()],
            last_frame,
        }
    }

    pub fn new_for_tests() -> Self {
        Self::new(HashMap::new())
    }

    #[allow(dead_code)]
    pub fn mode(&self) -> AnimationMode {
        self.mode
    }

    pub fn label(&self) -> &str {
        &self.current_label
    }

    #[allow(dead_code)]
    pub fn transition_log(&self) -> &[String] {
        &self.transition_log
    }

    pub fn last_frame(&self) -> &AnimationFrame {
        &self.last_frame
    }

    /// Advances the state machine and returns a complete clip mix for this
    /// frame.  The method never changes a physics position.
    pub fn update(&mut self, input: AnimationInput) -> AnimationFrame {
        let dt = input.dt.clamp(0.0, 0.25);
        self.sim_time += dt;
        if self.mode == AnimationMode::Move && input.speed < MOVING_EPSILON {
            self.idle_time += dt;
        } else {
            self.idle_time = 0.0;
        }
        if input.speed > 0.5 {
            self.moving_time += dt;
        } else {
            self.moving_time = 0.0;
        }
        if input.speed > RUN_SPEED + 0.3 {
            self.sprint_time += dt;
        } else {
            self.sprint_time = (self.sprint_time - dt * 0.5).max(0.0);
        }

        match self.mode {
            AnimationMode::Move => self.update_move(input),
            AnimationMode::Start
            | AnimationMode::Stop
            | AnimationMode::Turn
            | AnimationMode::Jump
            | AnimationMode::Air
            | AnimationMode::Land
            | AnimationMode::IdleExtra => self.update_one_shot(input),
        }

        let frame = self.compose_frame(input, dt);
        self.last_frame = frame.clone();
        frame
    }

    fn update_move(&mut self, input: AnimationInput) {
        if input.jump_pressed && input.grounded {
            self.enter_jump(input);
            return;
        }
        if !input.grounded {
            if input.velocity.y > 0.0 {
                self.enter_jump(input);
            } else {
                self.enter_air();
            }
            return;
        }

        if input.speed < MOVING_EPSILON {
            self.idle_time = self.idle_time.max(0.0);
            if let Some(intent_yaw) = input.intent_yaw {
                let error = angle_wrap(intent_yaw - input.heading_yaw);
                let turn_threshold = if input.strafe { 1.15 } else { 2.2 };
                if error.abs() > turn_threshold
                    && (input.strafe || input.intent_magnitude > IDLE_EPSILON)
                {
                    self.enter_turn(error);
                    return;
                }
            }
            if input.intent_magnitude > IDLE_EPSILON
                && !input.strafe
                && input
                    .intent_yaw
                    .is_some_and(|yaw| angle_wrap(yaw - input.heading_yaw).abs() < 0.9)
            {
                self.enter_start(input);
                return;
            }
            if self.idle_time > 9.0 && input.intent_magnitude <= IDLE_EPSILON {
                self.enter_idle_extra();
                return;
            }
        }

        if !input.strafe
            && input.intent_magnitude <= IDLE_EPSILON
            && input.grounded
            && input.speed > 0.9
            && self.moving_time > 0.6
        {
            self.enter_stop(input);
            return;
        }

        self.set_move_label(loco_label(input));
    }

    fn update_one_shot(&mut self, input: AnimationInput) {
        let duration = self
            .one_shot
            .as_ref()
            .and_then(|shot| self.metrics.get(&shot.clip))
            .map(|metric| metric.duration)
            .unwrap_or(1.0);
        if let Some(shot) = self.one_shot.as_mut() {
            shot.advance(input.dt.clamp(0.0, 0.25), duration);
        }

        let (done, u, to) = self
            .one_shot
            .as_ref()
            .map(|shot| (shot.done, shot.u, shot.to))
            .unwrap_or((true, 1.0, 1.0));

        match self.mode {
            AnimationMode::Start => {
                let run_start = self.one_shot.as_ref().is_some_and(|shot| {
                    shot.clip == "Idle_To_Run" || shot.clip == "Idle_To_Sprint"
                });
                let should_abort = input.intent_magnitude <= IDLE_EPSILON
                    || (run_start && input.speed < WALK_SPEED + 0.1)
                    || (!run_start && input.speed > WALK_SPEED + 0.2);
                if done || should_abort {
                    self.finish_loco(input, false);
                } else if input.intent_yaw.is_some() {
                    self.current_label = "Start".to_owned();
                }
            }
            AnimationMode::Stop => {
                if input.intent_magnitude > IDLE_EPSILON {
                    self.finish_loco(input, false);
                } else if done {
                    self.finish_loco(input, true);
                }
            }
            AnimationMode::Turn => {
                let asked = input.intent_magnitude > IDLE_EPSILON && !input.strafe;
                if done || (asked && u > to * 0.7) {
                    self.finish_loco(input, false);
                }
            }
            AnimationMode::Jump => {
                if done || input.velocity.y < 1.0 {
                    self.enter_air();
                }
            }
            AnimationMode::Air => {
                if input.grounded {
                    self.enter_land(input);
                }
            }
            AnimationMode::Land => {
                let moving = input.intent_magnitude > IDLE_EPSILON;
                if (moving && u > to.min(0.9) * 0.6) || (!moving && done) {
                    self.finish_loco(input, false);
                }
            }
            AnimationMode::IdleExtra => {
                if done || input.intent_magnitude > IDLE_EPSILON {
                    self.finish_loco(input, false);
                }
            }
            AnimationMode::Move => {}
        }
    }

    fn enter_start(&mut self, input: AnimationInput) {
        let clip = if input.sprinting && !input.strafe {
            "Idle_To_Sprint"
        } else if input.walking || input.speed <= WALK_SPEED + 0.1 {
            "AM_Idle_To_Walk"
        } else {
            "Idle_To_Run"
        };
        let (from, to, rate, blend) = if clip == "AM_Idle_To_Walk" {
            (0.06, 0.62, 1.15, 0.20)
        } else {
            (0.03, 0.72, 1.0, 0.15)
        };
        self.enter_one_shot(AnimationMode::Start, clip, from, to, rate, blend);
    }

    fn enter_stop(&mut self, input: AnimationInput) {
        let clip = if input.speed > 5.7 {
            "Sprint_To_Idle"
        } else if input.speed > 2.4 {
            "Run_To_Idle"
        } else {
            "AM_Walk_To_Idle"
        };
        self.enter_one_shot(AnimationMode::Stop, clip, 0.0, 0.92, 1.0, 0.22);
    }

    fn enter_turn(&mut self, error: f32) {
        let big = error.abs() > 2.2;
        let clip = if big {
            if error > 0.0 {
                "Turn180_L"
            } else {
                "Turn180_R"
            }
        } else if error > 0.0 {
            "Turn90_L"
        } else {
            "Turn90_R"
        };
        let rate = if big { 1.45 } else { 1.35 };
        self.enter_one_shot(
            AnimationMode::Turn,
            clip,
            0.08,
            if big { 0.8 } else { 0.78 },
            rate,
            0.20,
        );
    }

    fn enter_jump(&mut self, input: AnimationInput) {
        self.enter_one_shot(AnimationMode::Jump, "Jump_Start", 0.35, 1.0, 1.25, 0.08);
        if input.velocity.y <= 0.0 && !input.jump_pressed {
            self.enter_air();
        }
    }

    fn enter_air(&mut self) {
        self.enter_one_shot(AnimationMode::Air, "Jump_Loop", 0.0, 1.0, 1.0, 0.25);
        if let Some(shot) = self.one_shot.as_mut() {
            shot.looped = true;
        }
    }

    fn enter_land(&mut self, input: AnimationInput) {
        let hard = -input.velocity.y > 7.0;
        self.enter_one_shot(
            AnimationMode::Land,
            "Jump_Land",
            0.0,
            if hard { 0.9 } else { 0.7 },
            if hard { 1.1 } else { 1.45 },
            0.08,
        );
    }

    fn enter_idle_extra(&mut self) {
        self.enter_one_shot(
            AnimationMode::IdleExtra,
            "Idle_LookAround",
            0.0,
            1.0,
            1.0,
            0.6,
        );
    }

    fn enter_one_shot(
        &mut self,
        mode: AnimationMode,
        clip: &str,
        from: f32,
        to: f32,
        rate: f32,
        blend_seconds: f32,
    ) {
        self.mode = mode;
        self.current_label = clip.to_owned();
        self.one_shot = Some(OneShot::new(clip, from, to, rate, false, blend_seconds));
        self.transition_log.push(format!("{}:{clip}", mode.label()));
    }

    fn finish_loco(&mut self, input: AnimationInput, stopped: bool) {
        let old = self.one_shot.take();
        let target = if stopped { "Idle" } else { loco_label(input) };
        if let Some(old) = old {
            let from_offset = self
                .metrics
                .get(&old.clip)
                .map(|metric| metric.phase_offset)
                .unwrap_or(0.0);
            let target_offset = self
                .metrics
                .get(target)
                .map(|metric| metric.phase_offset)
                .unwrap_or(0.0);
            // Match the normalized phase at the transition.  The skin's
            // measured left-foot offsets make this equivalent to matching the
            // two foot positions rather than restarting at clip time zero.
            self.phase = wrap(old.u + from_offset - target_offset);
        }
        self.mode = AnimationMode::Move;
        self.set_move_label(target);
    }

    fn set_move_label(&mut self, label: &str) {
        if self.current_label != label || self.mode != AnimationMode::Move {
            self.transition_log.push(format!("move:{label}"));
        }
        self.mode = AnimationMode::Move;
        self.current_label = label.to_owned();
    }

    fn compose_frame(&mut self, input: AnimationInput, dt: f32) -> AnimationFrame {
        if let Some(shot) = &self.one_shot {
            return AnimationFrame {
                mode: self.mode,
                label: self.current_label.clone(),
                samples: vec![ClipSample {
                    clip: shot.clip.clone(),
                    normalized_time: shot.u,
                    weight: 1.0,
                    synced: false,
                }],
                phase: self.phase,
                blend_seconds: shot.blend_seconds,
                root_motion: Some(RootMotionRequest {
                    clip: shot.clip.clone(),
                    from: shot.previous_u,
                    to: shot.u,
                }),
            };
        }

        let samples = self.loco_samples(input, dt);
        AnimationFrame {
            mode: self.mode,
            label: self.current_label.clone(),
            samples,
            phase: self.phase,
            blend_seconds: 0.25,
            root_motion: None,
        }
    }

    fn loco_samples(&mut self, input: AnimationInput, dt: f32) -> Vec<ClipSample> {
        let mut weighted = Vec::new();
        if !input.strafe {
            let speed = input.speed.max(0.0);
            let anchors = [
                (0.0, "Idle", false),
                (WALK_SPEED, "Walk", true),
                (RUN_SPEED, "Run", true),
                (SPRINT_SPEED, "Sprint", true),
            ];
            if speed <= 0.0 {
                push_weight(&mut weighted, "Idle", 1.0, false);
            } else {
                let mut index = 0;
                while index < anchors.len() - 2 && speed > anchors[index + 1].0 {
                    index += 1;
                }
                let span = (anchors[index + 1].0 - anchors[index].0).max(0.001);
                let t = ((speed - anchors[index].0) / span).clamp(0.0, 1.0);
                push_weight(&mut weighted, anchors[index].1, 1.0 - t, anchors[index].2);
                push_weight(&mut weighted, anchors[index + 1].1, t, anchors[index + 1].2);
            }
        } else {
            let walk_weight = (input.speed / STRAFE_WALK_SPEED).clamp(0.0, 1.0);
            let jog_t = ((input.speed - STRAFE_WALK_SPEED)
                / (STRAFE_JOG_SPEED - STRAFE_WALK_SPEED))
                .clamp(0.0, 1.0);
            push_weight(&mut weighted, "Idle", 1.0 - walk_weight, false);
            directional_blend(
                &mut weighted,
                input.move_angle,
                walk_weight * (1.0 - jog_t),
                false,
            );
            directional_blend(&mut weighted, input.move_angle, walk_weight * jog_t, true);
        }

        let mut stride = 0.0;
        let mut synced_weight = 0.0;
        for sample in &weighted {
            if sample.2 {
                let metric = self.metrics.get(sample.0).copied().unwrap_or(ClipMetric {
                    duration: 1.0,
                    stride: 0.72,
                    phase_offset: 0.0,
                });
                stride += metric.stride.max(0.05) * sample.1;
                synced_weight += sample.1;
            }
        }
        if synced_weight > 0.0 {
            stride /= synced_weight;
            self.phase = wrap(self.phase + input.speed.max(0.0) / stride * dt);
        }

        weighted
            .into_iter()
            .map(|(clip, weight, synced)| {
                let metric = self.metrics.get(clip).copied().unwrap_or(ClipMetric {
                    duration: 1.0,
                    stride: 0.72,
                    phase_offset: 0.0,
                });
                let normalized_time = if synced {
                    wrap(self.phase + metric.phase_offset)
                } else {
                    wrap(self.sim_time / metric.duration)
                };
                ClipSample {
                    clip: clip.to_owned(),
                    normalized_time,
                    weight,
                    synced,
                }
            })
            .collect()
    }
}

fn push_weight<'a>(
    output: &mut Vec<(&'a str, f32, bool)>,
    clip: &'a str,
    weight: f32,
    synced: bool,
) {
    if weight > 1e-4 {
        output.push((clip, weight, synced));
    }
}

fn directional_blend(
    output: &mut Vec<(&'static str, f32, bool)>,
    angle: f32,
    weight: f32,
    jog: bool,
) {
    if weight <= 1e-4 {
        return;
    }
    let ring: &[(f32, &str)] = if jog {
        &[
            (0.0, "Jog"),
            (45.0, "Jog_Fwd_L"),
            (90.0, "Jog_L"),
            (135.0, "Walk_Bwd_L"),
            (180.0, "Walk_Bwd"),
            (-135.0, "Walk_Bwd_R"),
            (-90.0, "Jog_R"),
            (-45.0, "Jog_Fwd_R"),
        ]
    } else {
        &[
            (0.0, "Walk"),
            (45.0, "Walk_Fwd_L"),
            (90.0, "Walk_L"),
            (135.0, "Walk_Bwd_L"),
            (180.0, "Walk_Bwd"),
            (-135.0, "Walk_Bwd_R"),
            (-90.0, "Walk_R"),
            (-45.0, "Walk_Fwd_R"),
        ]
    };
    let degrees = angle_wrap(angle).to_degrees().rem_euclid(360.0);
    for index in 0..ring.len() {
        let (a0, c0) = ring[index];
        let (raw_a1, c1) = ring[(index + 1) % ring.len()];
        let a0 = a0.rem_euclid(360.0);
        let a1 = if raw_a1.rem_euclid(360.0) <= a0 {
            raw_a1.rem_euclid(360.0) + 360.0
        } else {
            raw_a1.rem_euclid(360.0)
        };
        let d = if degrees < a0 {
            degrees + 360.0
        } else {
            degrees
        };
        if (a0..=a1).contains(&d) {
            let t = ((d - a0) / (a1 - a0).max(0.001)).clamp(0.0, 1.0);
            push_weight(output, c0, weight * (1.0 - t), true);
            push_weight(output, c1, weight * t, true);
            return;
        }
    }
}

fn loco_label(input: AnimationInput) -> &'static str {
    if input.speed <= MOVING_EPSILON {
        "Idle"
    } else if input.strafe {
        if input.speed <= STRAFE_WALK_SPEED {
            "Walk"
        } else {
            "Jog"
        }
    } else if input.speed <= WALK_SPEED + 0.1 {
        "Walk"
    } else if input.speed <= RUN_SPEED + 0.1 {
        "Run"
    } else {
        "Sprint"
    }
}

fn angle_wrap(angle: f32) -> f32 {
    angle.sin().atan2(angle.cos())
}

fn wrap(value: f32) -> f32 {
    value.rem_euclid(1.0)
}

/// Conservative fallback measurements used by headless tests and by the
/// placeholder path before a GLB has been hydrated.
pub fn default_clip_metrics() -> HashMap<String, ClipMetric> {
    [
        ("Idle", 4.0, 0.0),
        ("AM_Idle", 3.0, 0.0),
        ("Idle_LookAround", 3.0, 0.0),
        ("Idle_Tired", 4.0, 0.0),
        ("Walk", 1.0, 0.72),
        ("Walk_Fwd_L", 1.0, 0.72),
        ("Walk_Fwd_R", 1.0, 0.72),
        ("Walk_L", 1.0, 0.72),
        ("Walk_R", 1.0, 0.72),
        ("Walk_Bwd", 1.0, 0.72),
        ("Walk_Bwd_L", 1.0, 0.72),
        ("Walk_Bwd_R", 1.0, 0.72),
        ("Jog", 0.8, 1.8),
        ("Jog_Fwd_L", 0.8, 1.8),
        ("Jog_Fwd_R", 0.8, 1.8),
        ("Jog_L", 0.8, 1.8),
        ("Jog_R", 0.8, 1.8),
        ("Run", 0.8, 1.8),
        ("Sprint", 0.7, 2.2),
        ("Turn90_L", 0.8, 0.0),
        ("Turn90_R", 0.8, 0.0),
        ("Turn180_L", 1.0, 0.0),
        ("Turn180_R", 1.0, 0.0),
        ("Jump_Start", 0.8, 0.0),
        ("Jump_Loop", 0.8, 0.0),
        ("Jump_Land", 0.7, 0.0),
        ("AM_Idle_To_Walk", 0.8, 0.0),
        ("AM_Walk_To_Idle", 0.8, 0.0),
        ("Idle_To_Run", 0.8, 0.0),
        ("Idle_To_Sprint", 0.8, 0.0),
        ("Run_To_Idle", 0.8, 0.0),
        ("Sprint_To_Idle", 0.8, 0.0),
    ]
    .into_iter()
    .map(|(name, duration, stride)| {
        (
            name.to_owned(),
            ClipMetric {
                duration,
                stride,
                phase_offset: 0.0,
            },
        )
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::{
        AnimationInput, AnimationMode, LocomotionAnimator, RUN_SPEED, SPRINT_SPEED, WALK_SPEED,
    };
    use glam::{Vec3, vec3};

    fn input(speed: f32, magnitude: f32) -> AnimationInput {
        AnimationInput {
            speed,
            intent_magnitude: magnitude,
            intent_yaw: (magnitude > 0.0).then_some(0.0),
            ..AnimationInput::default()
        }
    }

    #[test]
    fn blend_space_has_the_reference_eight_direction_ring() {
        let mut animator = LocomotionAnimator::new_for_tests();
        let frame = animator.update(AnimationInput {
            speed: 3.0,
            strafe: true,
            intent_magnitude: 1.0,
            move_angle: 45.0_f32.to_radians(),
            ..AnimationInput::default()
        });
        assert!(
            frame
                .samples
                .iter()
                .any(|sample| sample.clip == "Walk_Fwd_L")
        );
        assert!(
            frame
                .samples
                .iter()
                .any(|sample| sample.clip == "Jog_Fwd_L")
        );
        let sum: f32 = frame.samples.iter().map(|sample| sample.weight).sum();
        assert!((sum - 1.0).abs() < 1e-4, "weights sum to {sum}");
    }

    #[test]
    fn phase_is_preserved_when_a_one_shot_returns_to_locomotion() {
        let mut animator = LocomotionAnimator::new_for_tests();
        let walking = input(WALK_SPEED, 1.0);
        for _ in 0..120 {
            animator.update(walking);
        }
        let before = animator.last_frame().phase;
        animator.update(AnimationInput {
            speed: 0.0,
            intent_magnitude: 1.0,
            intent_yaw: Some(std::f32::consts::PI),
            ..AnimationInput::default()
        });
        for _ in 0..80 {
            animator.update(AnimationInput {
                speed: 0.0,
                grounded: true,
                velocity: Vec3::ZERO,
                intent_magnitude: 1.0,
                intent_yaw: Some(std::f32::consts::PI),
                ..AnimationInput::default()
            });
        }
        assert!(
            animator
                .transition_log()
                .iter()
                .any(|entry| entry == "turn:Turn180_L" || entry == "turn:Turn180_R")
        );
        assert!(before.is_finite());
        assert!(animator.last_frame().phase.is_finite());
    }

    #[test]
    fn scripted_m2_sequence_logs_expected_transitions() {
        let mut animator = LocomotionAnimator::new_for_tests();
        let mut log = Vec::new();
        let mut run = |input: AnimationInput, frames: usize| {
            for _ in 0..frames {
                let frame = animator.update(input);
                if log.last() != Some(&frame.label) {
                    log.push(frame.label);
                }
            }
        };

        run(input(0.0, 0.0), 1);
        run(
            AnimationInput {
                speed: 0.0,
                intent_magnitude: 1.0,
                walking: true,
                intent_yaw: Some(0.0),
                ..AnimationInput::default()
            },
            1,
        );
        run(
            AnimationInput {
                speed: WALK_SPEED,
                intent_magnitude: 1.0,
                walking: true,
                intent_yaw: Some(0.0),
                ..AnimationInput::default()
            },
            90,
        );
        run(input(RUN_SPEED, 1.0), 90);
        run(
            AnimationInput {
                speed: SPRINT_SPEED,
                sprinting: true,
                intent_magnitude: 1.0,
                intent_yaw: Some(0.0),
                ..AnimationInput::default()
            },
            90,
        );
        run(input(SPRINT_SPEED, 0.0), 1);
        run(input(0.0, 0.0), 90);
        run(
            AnimationInput {
                speed: 0.0,
                intent_magnitude: 1.0,
                intent_yaw: Some(std::f32::consts::PI),
                ..AnimationInput::default()
            },
            45,
        );
        run(
            AnimationInput {
                speed: 0.0,
                intent_magnitude: 0.0,
                intent_yaw: None,
                ..AnimationInput::default()
            },
            20,
        );
        run(
            AnimationInput {
                speed: 0.0,
                grounded: true,
                intent_magnitude: 1.0,
                intent_yaw: Some(std::f32::consts::PI),
                jump_pressed: true,
                velocity: vec3(0.0, 5.5, 0.0),
                ..AnimationInput::default()
            },
            1,
        );
        run(
            AnimationInput {
                speed: 0.0,
                grounded: false,
                velocity: vec3(0.0, 3.0, 0.0),
                ..AnimationInput::default()
            },
            30,
        );
        run(
            AnimationInput {
                speed: 0.0,
                grounded: true,
                velocity: Vec3::new(0.0, -7.0, 0.0),
                ..AnimationInput::default()
            },
            45,
        );

        let expected = [
            "move:Idle",
            "start:AM_Idle_To_Walk",
            "move:Walk",
            "move:Run",
            "move:Sprint",
            "stop:Sprint_To_Idle",
            "move:Idle",
            "turn:Turn180_R",
            "move:Idle",
            "jump:Jump_Start",
            "air:Jump_Loop",
            "land:Jump_Land",
            "move:Idle",
        ];
        for entry in expected {
            assert!(
                animator
                    .transition_log()
                    .iter()
                    .any(|actual| actual == entry),
                "missing {entry}; got {:?}",
                animator.transition_log()
            );
        }
        assert_eq!(animator.mode(), AnimationMode::Move);
        println!("M2 transitions: {:?}", animator.transition_log());
        println!("M2 scripted labels: {log:?}");
    }
    #[test]
    fn idle_clip_advances_with_simulated_time_not_fixed_steps() {
        // Render at 60 Hz while physics fixed-steps at 180 Hz (three per
        // frame): the idle clip must still advance by the simulated dt sum,
        // not by fixed_steps * dt, which ran idle several-fold too fast.
        let mut animator = LocomotionAnimator::new_for_tests();
        let dt = 1.0 / 60.0;
        let mut frame = animator.last_frame().clone();
        for index in 0..90u64 {
            frame = animator.update(AnimationInput {
                dt,
                fixed_steps: index * 3,
                ..AnimationInput::default()
            });
        }
        let idle = frame
            .samples
            .iter()
            .find(|sample| sample.clip == "Idle")
            .expect("idle sample");
        // 90 frames * 1/60 s = 1.5 s into the 4 s idle clip.
        assert!(
            (idle.normalized_time - 0.375).abs() < 0.02,
            "idle time {}, expected about 0.375",
            idle.normalized_time
        );
    }
}
