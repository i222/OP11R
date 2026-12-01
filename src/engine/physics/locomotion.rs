//! Locomotion rules for the wanderer, ported from the reference controller.
//!
//! This module decides how fast he wants to go, how he turns, and how jumps,
//! gravity and landings change his velocity. It does not know about Rapier:
//! `PhysicsState` asks [`Locomotion::plan`] for a velocity, moves the capsule
//! with the kinematic character controller, and reports the outcome through
//! [`Locomotion::commit`].
//!
//! Constants come from `src/figure/player.js` (`TUNING`, `intent`, `update`,
//! `step`) and `src/figure/animator.js` (`SETUP.speeds`). The animation-facing
//! telemetry at the bottom of the module is plain data; it lets the character
//! animator reproduce the reference starts, stops and turns without depending
//! on Rapier.

use glam::{Vec2, Vec3};

use crate::engine::physics::movement::{angle_wrap, approach, forward_xz, turn_toward};

/// Walking speed in m/s (reference `SETUP.speeds.walk`).
pub const WALK_SPEED: f32 = 1.45;
/// Default running speed in m/s (reference `SETUP.speeds.run`).
pub const RUN_SPEED: f32 = 5.3;
/// Sprint speed while Shift is held, in m/s (reference `SETUP.speeds.sprint`).
pub const SPRINT_SPEED: f32 = 7.0;
/// Sideways jog while strafing, in m/s (reference `SETUP.speeds.strafeJog`).
pub const STRAFE_JOG_SPEED: f32 = 3.6;

/// Reference `TUNING.accel`, m/s².
const ACCEL_WALK: f32 = 6.0;
const ACCEL_RUN: f32 = 9.0;
const ACCEL_SPRINT: f32 = 7.0;
/// Reference `TUNING.decel`, m/s².
const DECEL: f32 = 12.0;
/// Reference `TUNING.turn`, rad/s.
const TURN_WALK: f32 = 9.0;
const TURN_RUN: f32 = 7.5;
const TURN_SPRINT: f32 = 5.2;
/// Turn rate while strafing (reference `turnToward(..., 12, dt)`), rad/s.
const STRAFE_TURN: f32 = 12.0;
/// Air turn rates, rad/s: free movement and strafing.
const AIR_TURN: f32 = 2.5;
const AIR_STRAFE_TURN: f32 = 8.0;
/// Reference `TUNING.airControl`, m/s².
const AIR_CONTROL: f32 = 2.5;
/// Reference `TUNING.jumpHeight`, m, and `TUNING.gravity` / `fallGravity`, m/s².
const JUMP_HEIGHT: f32 = 0.8;
const GRAVITY: f32 = 19.0;
const FALL_GRAVITY: f32 = 25.0;
const MAX_FALL_SPEED: f32 = 40.0;
/// Downward push while standing, so snap-to-ground keeps him on slopes and stairs.
const GROUND_PUSH: f32 = 0.1;
/// Seconds after take-off in which the controller may not report ground.
const TAKE_OFF_GUARD: f32 = 0.15;
/// Frames pushed into a wall before his speed follows what he really moves.
const WALL_FRAMES: u32 = 3;
/// Speed lost per second against a wall, m/s².
const WALL_SLOW: f32 = 20.0;

/// What the player asks for during one fixed step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Control {
    /// Camera-relative request: `x` is right (+1) to left (−1), `y` forward (+1) to back (−1).
    pub move_input: Vec2,
    /// Sprint gait: Shift is held, or the Q cycle is on sprint.
    pub sprint: bool,
    /// Walk gait: Alt is held, or the Q cycle is on walk.
    pub walk: bool,
    /// Strafe: F or the right mouse button is held.
    pub strafe: bool,
    /// Jump was pressed since the previous step.
    pub jump: bool,
}

/// Locomotion data consumed by the CPU character animator.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LocomotionSnapshot {
    pub strafe: bool,
    pub walk: bool,
    pub sprint: bool,
    pub intent_magnitude: f32,
    pub intent_yaw: Option<f32>,
    pub move_angle: f32,
    pub turn_rate: f32,
    pub forward_acceleration: f32,
    pub jump_started: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Gait {
    Walk,
    Run,
    Sprint,
}

impl Gait {
    /// Reference `update`: the gait follows the speed he wants, with a small margin.
    fn of_speed(speed: f32) -> Self {
        if speed > RUN_SPEED + 0.1 {
            Self::Sprint
        } else if speed > WALK_SPEED + 0.1 {
            Self::Run
        } else {
            Self::Walk
        }
    }

    fn acceleration(self) -> f32 {
        match self {
            Self::Walk => ACCEL_WALK,
            Self::Run => ACCEL_RUN,
            Self::Sprint => ACCEL_SPRINT,
        }
    }

    fn turn_rate(self) -> f32 {
        match self {
            Self::Walk => TURN_WALK,
            Self::Run => TURN_RUN,
            Self::Sprint => TURN_SPRINT,
        }
    }
}

/// What he wants this step, worked out from the stick and the camera.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Intent {
    /// Unit direction on the ground (x, z), or zero when standing still.
    dir: Vec2,
    /// Stick magnitude, 0..1.
    mag: f32,
    /// Speed he asks for, in m/s.
    speed: f32,
    /// Yaw of `dir`, in the same convention as headings.
    dir_yaw: f32,
}

impl Intent {
    /// Reference `Player.intent`. `look_yaw` is the camera's look direction,
    /// so forward is away from the camera and right is on the camera's right.
    fn from_control(control: Control, look_yaw: f32) -> Self {
        let input = control.move_input;
        let mag = input.length().min(1.0);
        let right = Vec2::new(-look_yaw.cos(), look_yaw.sin());
        let mut dir = forward_xz(look_yaw) * input.y + right * input.x;
        if dir.length_squared() > 1e-6 {
            dir = dir.normalize();
        }
        let speed = if mag < 0.05 {
            0.0
        } else if control.walk {
            WALK_SPEED * (mag * 1.4).min(1.0)
        } else if control.sprint && !control.strafe {
            SPRINT_SPEED
        } else {
            RUN_SPEED
        };
        Self {
            dir,
            mag,
            speed,
            dir_yaw: dir.x.atan2(dir.y),
        }
    }
}

/// Heading, speed, vertical motion and contact state of the wanderer.
#[derive(Clone, Copy, Debug)]
pub struct Locomotion {
    heading: f32,
    speed: f32,
    /// Direction used while strafing: the last direction he moved in.
    move_dir: Vec2,
    /// Velocity for the step being integrated (m/s).
    velocity: Vec3,
    grounded: bool,
    /// Whether the step being integrated runs in the air (jump or fall).
    airborne_step: bool,
    /// Simulated seconds since take-off.
    since_take_off: f32,
    blocked_frames: u32,
    strafe: bool,
    intent_magnitude: f32,
    intent_yaw: Option<f32>,
    move_angle: f32,
    turn_rate: f32,
    forward_acceleration: f32,
    jump_started: bool,
}

impl Locomotion {
    /// A resting wanderer facing `heading`.
    pub fn new(heading: f32) -> Self {
        Self {
            heading,
            speed: 0.0,
            move_dir: forward_xz(heading),
            velocity: Vec3::ZERO,
            grounded: true,
            airborne_step: false,
            since_take_off: f32::INFINITY,
            blocked_frames: 0,
            strafe: false,
            intent_magnitude: 0.0,
            intent_yaw: None,
            move_angle: 0.0,
            turn_rate: 0.0,
            forward_acceleration: 0.0,
            jump_started: false,
        }
    }

    pub fn heading(&self) -> f32 {
        self.heading
    }

    /// Horizontal speed he is moving at, in m/s.
    pub fn speed(&self) -> f32 {
        self.speed
    }

    pub fn grounded(&self) -> bool {
        self.grounded
    }

    pub fn animation_snapshot(&self) -> LocomotionSnapshot {
        LocomotionSnapshot {
            strafe: self.strafe,
            walk: false,
            sprint: false,
            intent_magnitude: self.intent_magnitude,
            intent_yaw: self.intent_yaw,
            move_angle: self.move_angle,
            turn_rate: self.turn_rate,
            forward_acceleration: self.forward_acceleration,
            jump_started: self.jump_started,
        }
    }

    /// Works out the velocity (m/s) for one fixed step, including jump and gravity.
    pub fn plan(&mut self, dt: f32, control: Control, look_yaw: f32) -> Vec3 {
        let want = Intent::from_control(control, look_yaw);
        let previous_heading = self.heading;
        let previous_speed = self.speed;
        self.strafe = control.strafe;
        self.intent_magnitude = want.mag;
        self.intent_yaw = (want.mag > 0.05).then_some(want.dir_yaw);
        self.jump_started = false;
        if self.grounded {
            if control.jump {
                self.jump_started = true;
                self.take_off(control.strafe);
            } else {
                let horizontal = self.drive_on_ground(dt, control.strafe, look_yaw, want);
                self.velocity.x = horizontal.x;
                self.velocity.z = horizontal.y;
                self.velocity.y = -GROUND_PUSH;
            }
        } else {
            let horizontal = self.drive_in_air(dt, control.strafe, look_yaw, want);
            self.velocity.x = horizontal.x;
            self.velocity.z = horizontal.y;
        }

        self.airborne_step = !self.grounded;
        if self.airborne_step {
            let gravity = if self.velocity.y < 0.0 {
                FALL_GRAVITY
            } else {
                GRAVITY
            };
            self.velocity.y -= gravity * dt;
        }
        self.velocity.y = self.velocity.y.max(-MAX_FALL_SPEED);
        self.move_angle = if want.mag > 0.05 {
            angle_wrap(want.dir_yaw - self.heading)
        } else {
            self.move_angle
        };
        self.turn_rate = angle_wrap(self.heading - previous_heading) / dt.max(0.0001);
        self.forward_acceleration = (self.speed - previous_speed) / dt.max(0.0001);
        self.velocity
    }

    /// Records what the controller did with the planned velocity.
    ///
    /// `moved` is the translation the controller applied this step and
    /// `grounded` is whether it reports ground under the capsule.
    pub fn commit(&mut self, dt: f32, moved: Vec3, grounded: bool) {
        // A head hit: he was rising but moved less than half of what he asked.
        if self.velocity.y > 0.0 && moved.y < self.velocity.y * dt * 0.5 {
            self.velocity.y = 0.0;
        }

        // The controller can still report ground just after take-off.
        let rising_guard =
            self.airborne_step && self.velocity.y > 0.0 && self.since_take_off < TAKE_OFF_GUARD;
        self.grounded = grounded && !rising_guard;
        self.since_take_off += dt;

        let was_airborne = self.airborne_step;
        if self.grounded && was_airborne {
            // Landing keeps the horizontal speed he had in the air.
            self.speed = Vec2::new(self.velocity.x, self.velocity.z).length();
            self.velocity.y = 0.0;
        }

        if !was_airborne && self.grounded {
            // Against a wall he slows to what he really moves, so he never runs on the spot.
            let real = moved.length() / dt;
            if real < self.speed * 0.6 - 0.2 {
                self.blocked_frames += 1;
            } else {
                self.blocked_frames = 0;
            }
            if self.blocked_frames > WALL_FRAMES {
                self.speed = real.max(self.speed - WALL_SLOW * dt);
            }
        } else {
            self.blocked_frames = 0;
        }
    }

    /// Respawn: he comes back at rest. The heading is kept, as in the reference.
    pub fn respawn(&mut self) {
        self.speed = 0.0;
        self.velocity = Vec3::ZERO;
        self.grounded = true;
        self.airborne_step = false;
        self.blocked_frames = 0;
        self.strafe = false;
        self.intent_magnitude = 0.0;
        self.intent_yaw = None;
        self.move_angle = 0.0;
        self.turn_rate = 0.0;
        self.forward_acceleration = 0.0;
        self.jump_started = false;
    }

    fn take_off(&mut self, strafe: bool) {
        let facing = if strafe {
            self.move_dir
        } else {
            forward_xz(self.heading)
        };
        let carry = facing * self.speed;
        let impulse = (2.0 * GRAVITY * JUMP_HEIGHT).sqrt();
        self.velocity = Vec3::new(carry.x, impulse, carry.y);
        self.grounded = false;
        self.since_take_off = 0.0;
    }

    fn drive_on_ground(&mut self, dt: f32, strafe: bool, look_yaw: f32, want: Intent) -> Vec2 {
        if strafe {
            self.drive_strafe(dt, look_yaw, want)
        } else {
            self.drive_free(dt, want)
        }
    }

    /// Reference free movement: he turns toward the wanted direction and
    /// accelerates along his facing.
    fn drive_free(&mut self, dt: f32, want: Intent) -> Vec2 {
        let gait = Gait::of_speed(want.speed);
        if want.mag > 0.05 {
            self.heading = turn_toward(self.heading, want.dir_yaw, gait.turn_rate(), dt);
        }
        // A near-reversal slows him, so the feet do not skate sideways.
        // Ordinary carving keeps the speed.
        let off = if want.mag > 0.05 {
            angle_wrap(want.dir_yaw - self.heading).abs()
        } else {
            0.0
        };
        let factor = if off < 1.0 {
            1.0
        } else {
            (1.45 - off / 2.2).clamp(0.4, 1.0)
        };
        let target = want.speed * factor;
        let rate = if target > self.speed {
            gait.acceleration()
        } else {
            DECEL
        };
        self.speed = approach(self.speed, target, rate * dt);
        self.move_dir = forward_xz(self.heading);
        self.move_dir * self.speed
    }

    /// Reference strafing: he faces the camera, and the speed is capped by the
    /// angle of his movement. Forward runs at up to 82% of run, sideways he jogs,
    /// and backwards he walks.
    fn drive_strafe(&mut self, dt: f32, look_yaw: f32, want: Intent) -> Vec2 {
        if want.mag > 0.05 || self.speed > 0.2 {
            self.heading = turn_toward(self.heading, look_yaw, STRAFE_TURN, dt);
        }
        // Angle of the wanted direction from his facing: 0 is ahead, + is his left.
        let angle = angle_wrap(want.dir_yaw - self.heading);
        let forward = angle.cos();
        let blend = forward * forward;
        let cap = if forward >= 0.0 {
            lerp(STRAFE_JOG_SPEED, RUN_SPEED * 0.82, blend)
        } else {
            lerp(STRAFE_JOG_SPEED, WALK_SPEED * 1.15, blend)
        };
        let target = want.speed.min(cap);
        let rate = if target > self.speed {
            ACCEL_RUN
        } else {
            DECEL
        };
        self.speed = approach(self.speed, target, rate * dt);
        if want.mag > 0.05 {
            self.move_dir = want.dir;
        }
        self.move_dir * self.speed
    }

    /// Reference air control: he keeps his momentum and the stick nudges it.
    fn drive_in_air(&mut self, dt: f32, strafe: bool, look_yaw: f32, want: Intent) -> Vec2 {
        let mut horizontal = Vec2::new(self.velocity.x, self.velocity.z);
        if want.mag > 0.05 {
            let wanted = want.dir * want.speed.max(1.5);
            horizontal = Vec2::new(
                approach(horizontal.x, wanted.x, AIR_CONTROL * dt),
                approach(horizontal.y, wanted.y, AIR_CONTROL * dt),
            );
            if !strafe {
                self.heading = turn_toward(self.heading, want.dir_yaw, AIR_TURN, dt);
            }
        }
        if strafe {
            self.heading = turn_toward(self.heading, look_yaw, AIR_STRAFE_TURN, dt);
        }
        horizontal
    }
}

fn lerp(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t
}

#[cfg(test)]
mod tests {
    use std::f32::consts::PI;

    use glam::{Vec2, Vec3};

    use super::{Control, Locomotion, RUN_SPEED, SPRINT_SPEED, WALK_SPEED};

    const DT: f32 = 1.0 / 60.0;

    fn forward() -> Control {
        Control {
            move_input: Vec2::new(0.0, 1.0),
            ..Control::default()
        }
    }

    /// One step on solid ground in which the controller moved exactly as asked.
    fn ground_step(locomotion: &mut Locomotion, control: Control, look_yaw: f32) {
        let planned = locomotion.plan(DT, control, look_yaw);
        locomotion.commit(DT, planned * DT, true);
    }

    #[test]
    fn default_pace_is_a_run_and_walking_is_slower() {
        let mut runner = Locomotion::new(PI);
        for _ in 0..90 {
            ground_step(&mut runner, forward(), PI);
        }
        assert!((runner.speed() - RUN_SPEED).abs() < 1e-4);

        let mut walker = Locomotion::new(PI);
        let walk = Control {
            walk: true,
            ..forward()
        };
        for _ in 0..90 {
            ground_step(&mut walker, walk, PI);
        }
        assert!((walker.speed() - WALK_SPEED).abs() < 1e-3);
    }

    #[test]
    fn shift_sprints_except_while_strafing() {
        let mut sprinter = Locomotion::new(PI);
        let sprint = Control {
            sprint: true,
            ..forward()
        };
        for _ in 0..240 {
            ground_step(&mut sprinter, sprint, PI);
        }
        assert!((sprinter.speed() - SPRINT_SPEED).abs() < 1e-3);

        // Strafing forward is capped at 82% of run, even with Shift held.
        let mut strafer = Locomotion::new(PI);
        let strafing = Control {
            sprint: true,
            strafe: true,
            ..forward()
        };
        for _ in 0..240 {
            ground_step(&mut strafer, strafing, PI);
        }
        assert!((strafer.speed() - RUN_SPEED * 0.82).abs() < 1e-3);
    }

    #[test]
    fn strafing_backwards_is_capped_to_a_walk() {
        let mut loco = Locomotion::new(PI);
        let backwards = Control {
            move_input: Vec2::new(0.0, -1.0),
            strafe: true,
            ..Control::default()
        };
        for _ in 0..240 {
            ground_step(&mut loco, backwards, PI);
        }
        assert!((loco.speed() - WALK_SPEED * 1.15).abs() < 1e-3);
    }

    #[test]
    fn running_turns_at_the_reference_rate() {
        let mut loco = Locomotion::new(0.0);
        // The camera looks 1 rad to the side of his facing: he turns toward forward.
        loco.plan(DT, forward(), 1.0);
        loco.commit(DT, Vec3::ZERO, true);
        assert!((loco.heading() - 7.5 * DT).abs() < 1e-5);
    }

    #[test]
    fn jump_apex_is_close_to_the_reference_height() {
        let mut loco = Locomotion::new(PI);
        let jump = Control {
            jump: true,
            ..Control::default()
        };
        let mut height = 0.0_f32;
        let mut peak = 0.0_f32;
        let mut planned = loco.plan(DT, jump, PI);
        let mut steps = 0;
        loop {
            height += planned.y * DT;
            peak = peak.max(height);
            let landed = height <= 0.0 && planned.y < 0.0;
            loco.commit(DT, Vec3::new(0.0, planned.y * DT, 0.0), landed);
            steps += 1;
            if landed || steps > 600 {
                break;
            }
            planned = loco.plan(DT, Control::default(), PI);
        }
        assert!(steps < 600, "jump never came back down");
        // Semi-implicit Euler at 60 Hz peaks near 0.75 m for the 0.8 m target,
        // the same integration the reference uses.
        assert!((peak - 0.8).abs() < 0.06, "apex {peak}");
        assert!(loco.grounded());
    }

    #[test]
    fn landing_keeps_the_horizontal_speed() {
        let mut loco = Locomotion::new(PI);
        for _ in 0..90 {
            ground_step(&mut loco, forward(), PI);
        }
        let jump = Control {
            jump: true,
            move_input: Vec2::new(0.0, 1.0),
            ..Control::default()
        };
        let mut height = 0.0_f32;
        let mut planned = loco.plan(DT, jump, PI);
        for _ in 0..600 {
            height += planned.y * DT;
            let landed = height <= 0.0 && planned.y < 0.0;
            loco.commit(DT, Vec3::new(0.0, planned.y * DT, 0.0), landed);
            if loco.grounded() {
                break;
            }
            planned = loco.plan(DT, forward(), PI);
        }
        assert!(loco.grounded());
        assert!(
            (loco.speed() - RUN_SPEED).abs() < 1e-3,
            "speed {}",
            loco.speed()
        );
    }

    #[test]
    fn a_wall_slows_him_to_the_speed_he_really_moves() {
        let mut loco = Locomotion::new(PI);
        for _ in 0..90 {
            ground_step(&mut loco, forward(), PI);
        }
        for _ in 0..30 {
            loco.plan(DT, forward(), PI);
            loco.commit(DT, Vec3::ZERO, true);
        }
        assert!(loco.speed() < RUN_SPEED - 1.0, "speed {}", loco.speed());
    }

    #[test]
    fn respawn_stops_him_but_keeps_his_heading() {
        let mut loco = Locomotion::new(PI);
        for _ in 0..90 {
            ground_step(&mut loco, forward(), PI);
        }
        loco.respawn();
        assert_eq!(loco.speed(), 0.0);
        assert!((loco.heading() - PI).abs() < 1e-6);
    }

    #[test]
    fn speed_accelerates_linearly_at_the_reference_rate() {
        let mut loco = Locomotion::new(PI);
        ground_step(&mut loco, forward(), PI);
        // Run acceleration is 9 m/s², so one step adds 0.15 m/s.
        assert!((loco.speed() - 9.0 * DT).abs() < 1e-4);
    }
}
