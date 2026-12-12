//! Heading and easing helpers shared by the locomotion model.
//!
//! Headings follow the engine convention used by `forward_xz`: a yaw of `0`
//! faces +z, and a yaw of `π/2` faces +x.

use glam::Vec2;

/// Horizontal facing (x, z) for a heading yaw in radians.
pub fn forward_xz(heading_yaw: f32) -> Vec2 {
    Vec2::new(heading_yaw.sin(), heading_yaw.cos())
}

/// Wraps an angle to the interval (−π, π].
pub fn angle_wrap(angle: f32) -> f32 {
    angle.sin().atan2(angle.cos())
}

/// Turns `current` toward `target` by at most `rate · dt` radians.
pub fn turn_toward(current: f32, target: f32, rate: f32, dt: f32) -> f32 {
    let delta = angle_wrap(target - current);
    current + delta.clamp(-rate * dt, rate * dt)
}

/// Moves `current` toward `target` by at most `step`, never overshooting.
pub fn approach(current: f32, target: f32, step: f32) -> f32 {
    if current < target {
        (current + step).min(target)
    } else {
        (current - step).max(target)
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::{FRAC_PI_2, PI};

    use super::{angle_wrap, approach, forward_xz, turn_toward};

    #[test]
    fn zero_yaw_faces_positive_z_and_quarter_turn_faces_positive_x() {
        let forward = forward_xz(0.0);
        assert!(forward.x.abs() < 1e-6 && (forward.y - 1.0).abs() < 1e-6);

        let right = forward_xz(FRAC_PI_2);
        assert!((right.x - 1.0).abs() < 1e-6 && right.y.abs() < 1e-6);
    }

    #[test]
    fn angle_wrap_takes_the_short_way_round() {
        assert!(
            (angle_wrap(3.0 * PI) - PI).abs() < 1e-5 || (angle_wrap(3.0 * PI) + PI).abs() < 1e-5
        );
        assert!((angle_wrap(-PI * 1.5) - FRAC_PI_2).abs() < 1e-5);
    }

    #[test]
    fn turn_toward_is_rate_limited_and_takes_the_short_way() {
        let turned = turn_toward(0.0, PI * 0.9, 2.0, 0.1);
        assert!((turned - 0.2).abs() < 1e-6);

        // From just past +π toward just below −π the short way is a tiny step back.
        let across = turn_toward(PI - 0.01, -PI + 0.01, 10.0, 1.0);
        assert!(across > PI - 0.01);
    }

    #[test]
    fn approach_never_overshoots_its_target() {
        assert_eq!(approach(0.0, 5.0, 2.0), 2.0);
        assert_eq!(approach(4.5, 5.0, 2.0), 5.0);
        assert_eq!(approach(3.0, 0.0, 1.0), 2.0);
        assert_eq!(approach(0.5, 0.0, 1.0), 0.0);
    }
}
