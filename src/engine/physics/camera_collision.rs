//! Engine-owned camera collision service.

use glam::{Vec2, Vec3};

use crate::{
    engine::camera::{Camera, MIN_CAMERA_DISTANCE},
    engine::contracts::{packets::ColliderPacket, surface::SurfaceRaster},
};

const CAMERA_GROUND_MARGIN: f32 = 0.35;
const CAMERA_COLLIDER_RADIUS: f32 = 0.28;
const CAMERA_COLLIDER_MARGIN: f32 = 0.20;
const MIN_CAMERA_PITCH: f32 = 0.08;
const MAX_CAMERA_PITCH: f32 = 1.35;
const COLLISION_PATH_START: f32 = 0.35;

pub fn keep_above_terrain(camera: &mut Camera, surface: &SurfaceRaster) {
    camera.pitch = camera.pitch.max(MIN_CAMERA_PITCH);

    let position = camera.position();
    if max_penetration(camera, position, surface) <= 0.0 {
        return;
    }

    // Find the lowest safe pitch instead of applying a new correction every
    // frame. This keeps follow mode from oscillating at the terrain boundary.
    let mut low = camera.pitch;
    let mut high = MAX_CAMERA_PITCH;
    camera.pitch = high;
    if max_penetration(camera, camera.position(), surface) > 0.0 {
        return;
    }

    for _ in 0..8 {
        let middle = (low + high) * 0.5;
        camera.pitch = middle;
        if max_penetration(camera, camera.position(), surface) > 0.0 {
            low = middle;
        } else {
            high = middle;
        }
    }
    camera.pitch = high;
}

fn max_penetration(camera: &Camera, position: glam::Vec3, surface: &SurfaceRaster) -> f32 {
    let mut penetration: f32 = 0.0;
    for sample_index in 0..=10 {
        let amount =
            COLLISION_PATH_START + (1.0 - COLLISION_PATH_START) * (sample_index as f32 / 10.0);
        let sample = camera.target.lerp(position, amount);
        let ground = surface.height_at(Vec2::new(sample.x, sample.z)) + CAMERA_GROUND_MARGIN;
        penetration = penetration.max(ground - sample.y);
    }
    penetration
}

/// Shortens the camera boom when a near world collider lies between the
/// camera target and the requested camera position.
///
/// Physics remains authoritative for player movement. This query only changes
/// the camera's presentation distance and restores the requested distance
/// smoothly when the obstruction disappears.
pub fn keep_behind_colliders(camera: &mut Camera, colliders: &[ColliderPacket], dt: f32) {
    camera.restore_unobstructed_distance(dt);
    let desired_distance = camera.desired_distance();
    if desired_distance <= MIN_CAMERA_DISTANCE {
        return;
    }

    let start = camera.target;
    let end = camera.position_at(desired_distance);
    let Some(hit) = colliders
        .iter()
        .filter_map(|collider| segment_collider_hit(start, end, *collider))
        .min_by(|left, right| left.total_cmp(right))
    else {
        return;
    };

    let safe_distance = (hit * desired_distance - CAMERA_COLLIDER_MARGIN).max(0.0);
    camera.apply_obstruction(safe_distance);
}

fn segment_collider_hit(start: Vec3, end: Vec3, collider: ColliderPacket) -> Option<f32> {
    let direction = end - start;
    let center = Vec2::new(collider.center.x, collider.center.z);
    let origin = Vec2::new(start.x, start.z) - center;
    let direction_xz = Vec2::new(direction.x, direction.z);
    let radius = collider.radius + CAMERA_COLLIDER_RADIUS + CAMERA_COLLIDER_MARGIN;
    let a = direction_xz.length_squared();
    if a <= 0.000_001 {
        return None;
    }

    let b = 2.0 * origin.dot(direction_xz);
    let c = origin.length_squared() - radius * radius;
    let discriminant = b * b - 4.0 * a * c;
    if discriminant < 0.0 {
        return None;
    }

    let root = discriminant.sqrt();
    let candidates = [(-b - root) / (2.0 * a), (-b + root) / (2.0 * a)];
    let vertical_min =
        collider.center.y - collider.half_height - collider.radius - CAMERA_COLLIDER_MARGIN;
    let vertical_max =
        collider.center.y + collider.half_height + collider.radius + CAMERA_COLLIDER_MARGIN;

    candidates
        .into_iter()
        .filter(|amount| (0.01..=1.0).contains(amount))
        .find(|amount| {
            let y = start.y + direction.y * amount;
            (vertical_min..=vertical_max).contains(&y)
        })
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::keep_behind_colliders;
    use crate::engine::{
        camera::Camera,
        contracts::{ColliderPacket, ObjectId},
    };

    #[test]
    fn obstruction_shortens_camera_and_restores_requested_distance() {
        let mut camera = Camera::default();
        let desired_position = camera.position();
        let direction = (desired_position - camera.target).normalize();
        let obstacle_center = camera.target + direction * 6.0;
        let collider = ColliderPacket {
            object_id: ObjectId(7),
            center: obstacle_center,
            half_height: 2.0,
            radius: 0.7,
        };

        keep_behind_colliders(&mut camera, &[collider], 1.0 / 60.0);
        assert!(camera.distance < camera.desired_distance());

        for _ in 0..120 {
            keep_behind_colliders(&mut camera, &[], 1.0 / 60.0);
        }
        assert!((camera.distance - camera.desired_distance()).abs() < 0.01);
    }

    #[test]
    fn vertical_separation_does_not_obstruct_camera() {
        let mut camera = Camera::default();
        let desired = camera.desired_distance();
        let collider = ColliderPacket {
            object_id: ObjectId(8),
            center: camera.target + Vec3::Y * 50.0,
            half_height: 1.0,
            radius: 0.7,
        };

        keep_behind_colliders(&mut camera, &[collider], 1.0 / 60.0);
        assert_eq!(camera.distance, desired);
    }
}
