//! Engine-owned third-person camera.
//!
//! Follow mode is the reference camera (`src/figure/camera.js`). A pivot above
//! the wanderer damps toward him, the eye sits behind him and a little to his
//! right, and the view looks ahead of him. The camera keeps its own yaw: only
//! the mouse turns it, so turning the wanderer never spins the view.
//!
//! Free mode (K) leaves the camera where it is and hands orbit and zoom to the
//! mouse and wheel. Switching back to follow turns the view behind him again.

use glam::Vec3;

use super::orbit::Camera;

/// Reference `Follow` constants (`src/figure/camera.js`).
const WANT_DISTANCE: f32 = 6.4;
const MIN_WANT_DISTANCE: f32 = 2.8;
const MAX_WANT_DISTANCE: f32 = 13.0;
/// Follow-mode distance change per wheel step, in metres (reference `zoom * 0.5`).
const WHEEL_STEP: f32 = 0.5;
/// Free-mode zoom per wheel step, in the orbit camera's log-distance units.
const FREE_ZOOM_STEP: f32 = 0.12;
const SIDE_OFFSET: f32 = 0.95;
const LIFT: f32 = 0.85;
const LOOK_AHEAD: f32 = 6.0;
const PIVOT_HEIGHT: f32 = 1.35;
const PIVOT_RATE_XZ: f32 = 10.0;
const PIVOT_RATE_Y: f32 = 5.0;
const DISTANCE_RATE_IN: f32 = 18.0;
const DISTANCE_RATE_OUT: f32 = 2.5;
const START_PITCH: f32 = 0.05;
const MIN_PITCH: f32 = -0.75;
const MAX_PITCH: f32 = 1.2;

pub struct CameraFollow {
    enabled: bool,
    /// Yaw of the look direction, in the heading convention: the view looks
    /// along `(sin yaw, cos yaw)`. The orbit camera's yaw is this plus π.
    yaw: f32,
    /// Positive looks down on the wanderer.
    pitch: f32,
    /// Wanted distance behind the pivot, changed by zoom.
    want: f32,
    /// Damped distance behind the side-offset point.
    distance: f32,
    /// Damped pivot above the wanderer. `None` snaps to the wanderer on the next update.
    pivot: Option<Vec3>,
}

impl CameraFollow {
    pub fn new() -> Self {
        Self {
            enabled: true,
            yaw: 0.0,
            pitch: START_PITCH,
            want: WANT_DISTANCE,
            distance: WANT_DISTANCE,
            pivot: None,
        }
    }

    /// Looks along the wanderer's facing and snaps the pivot to him. Used at
    /// start-up and when follow is switched back on, so the view starts behind him.
    pub fn face(&mut self, heading_yaw: f32) {
        self.yaw = heading_yaw;
        self.pivot = None;
    }

    /// Switches between follow and free. Switching to follow faces the wanderer's heading.
    pub fn toggle(&mut self, heading_yaw: f32) {
        self.enabled = !self.enabled;
        if self.enabled {
            self.face(heading_yaw);
        }
    }

    /// Mouse drag, with `yaw_delta` positive for a drag to the right and
    /// `pitch_delta` positive for a drag up. In follow mode the view looks the
    /// way the mouse moves, as the reference pointer look does (`src/figure/input.js`),
    /// and the wanderer never turns. Free mode keeps the orbit convention.
    pub fn orbit(&mut self, camera: &mut Camera, yaw_delta: f32, pitch_delta: f32) {
        if self.enabled {
            self.yaw -= yaw_delta;
            self.pitch = (self.pitch - pitch_delta).clamp(MIN_PITCH, MAX_PITCH);
        } else {
            camera.orbit(yaw_delta, pitch_delta);
        }
    }

    /// Zooms in by `steps` wheel steps (negative zooms out). Follow mode changes
    /// the wanted distance; free mode keeps the orbit camera's zoom.
    pub fn zoom(&mut self, camera: &mut Camera, steps: f32) {
        if self.enabled {
            self.want =
                (self.want - steps * WHEEL_STEP).clamp(MIN_WANT_DISTANCE, MAX_WANT_DISTANCE);
        } else {
            camera.zoom(steps * FREE_ZOOM_STEP);
        }
    }

    /// Places the camera for this frame. Follow mode uses the damped pivot and
    /// the reference eye and look-at points. Trees and the terrain are handled
    /// after this step by the camera collision service.
    pub fn update(&mut self, camera: &mut Camera, dt: f32, player_ground_point: Vec3) {
        if !self.enabled {
            return;
        }

        let goal = player_ground_point + Vec3::Y * PIVOT_HEIGHT;
        let pivot = self.pivot.get_or_insert(goal);
        pivot.x = damp(pivot.x, goal.x, PIVOT_RATE_XZ, dt);
        pivot.z = damp(pivot.z, goal.z, PIVOT_RATE_XZ, dt);
        pivot.y = damp(pivot.y, goal.y, PIVOT_RATE_Y, dt);
        let pivot = *pivot;

        let (sin_yaw, cos_yaw) = self.yaw.sin_cos();
        let (sin_pitch, cos_pitch) = self.pitch.sin_cos();
        // Direction from the look point back toward the eye.
        let back = Vec3::new(-sin_yaw * cos_pitch, sin_pitch, -cos_yaw * cos_pitch);
        let right = Vec3::new(-cos_yaw, 0.0, sin_yaw);
        let scale = (self.want / WANT_DISTANCE).min(1.0);
        let from = pivot + right * (SIDE_OFFSET * scale);

        let rate = if self.want < self.distance {
            DISTANCE_RATE_IN
        } else {
            DISTANCE_RATE_OUT
        };
        self.distance = damp(self.distance, self.want, rate, dt);

        let eye = from + back * self.distance;
        let look_at = from - back * LOOK_AHEAD + Vec3::Y * (LIFT * scale);
        // Carry over the share of the boom that the collision pass took last
        // frame, so an obstruction eases out over several frames.
        let carried = (camera.distance / camera.desired_distance().max(1e-4)).clamp(0.0, 1.0);
        camera.look_from(eye, look_at);
        camera.distance = camera.desired_distance() * carried;
    }

    pub fn mode_label(&self) -> &'static str {
        if self.enabled { "follow" } else { "free" }
    }
}

/// Exponential damping toward `target`: the reference `damp(a, b, rate, dt)`.
fn damp(current: f32, target: f32, rate: f32, dt: f32) -> f32 {
    target + (current - target) * (-rate * dt).exp()
}

impl Default for CameraFollow {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::PI;

    use glam::Vec3;

    use super::CameraFollow;
    use crate::engine::camera::Camera;

    const DT: f32 = 1.0 / 60.0;

    #[test]
    fn camera_looks_where_it_was_faced_with_the_eye_behind() {
        let mut follow = CameraFollow::new();
        let mut camera = Camera::default();
        follow.face(PI);
        follow.update(&mut camera, DT, Vec3::ZERO);

        // Facing −z means the eye sits on the +z side, and the orbit yaw is π more than the heading.
        assert!(camera.position().z > camera.target.z + 1.0);
        assert!(camera.yaw.abs() < 0.05, "yaw {}", camera.yaw);
    }

    #[test]
    fn drag_right_turns_the_view_right_and_drag_down_looks_down() {
        let mut follow = CameraFollow::new();
        let mut camera = Camera::default();
        let (yaw, pitch) = (follow.yaw, follow.pitch);

        // A drag to the right with the mouse moving down: pitch_delta is negative.
        follow.orbit(&mut camera, 0.1, -0.1);

        assert!(follow.yaw < yaw, "right drag should turn right");
        assert!(follow.pitch > pitch, "downward drag should look down");
    }

    #[test]
    fn obstructed_boom_is_carried_into_the_next_frame() {
        let mut follow = CameraFollow::new();
        let mut camera = Camera::default();
        follow.update(&mut camera, DT, Vec3::ZERO);
        // As if the collision pass had pulled the boom in to half its length.
        camera.distance = camera.desired_distance() * 0.5;

        follow.update(&mut camera, DT, Vec3::ZERO);
        assert!((camera.distance - camera.desired_distance() * 0.5).abs() < 1e-3);
    }
}
