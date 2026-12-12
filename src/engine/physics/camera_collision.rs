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
/// Reference Follow rates (`src/figure/camera.js`): the boom comes in fast when
/// something is in the way and eases back out slowly.
const POKE_IN_RATE: f32 = 18.0;
const EASE_OUT_RATE: f32 = 2.5;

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

/// Pulls the camera in when a near world collider lies between the camera
/// target and the wanted camera position, and eases it back out once the way
/// is clear.
///
/// Physics remains authoritative for player movement. This query only changes
/// the camera's presentation distance. The boom is damped from its current
/// value, so an obstruction never makes the camera jump.
pub fn keep_behind_colliders(camera: &mut Camera, colliders: &[ColliderPacket], dt: f32) {
    let desired_distance = camera.desired_distance();
    let obstruction = if desired_distance > MIN_CAMERA_DISTANCE {
        nearest_obstruction(camera, colliders)
    } else {
        None
    };
    match obstruction {
        Some(safe_distance) => camera.ease_distance(safe_distance, POKE_IN_RATE, dt),
        None => camera.ease_distance(desired_distance, EASE_OUT_RATE, dt),
    }
}

/// The longest boom that keeps the wanted position in the clear, or `None`
/// when no collider lies on the way.
fn nearest_obstruction(camera: &Camera, colliders: &[ColliderPacket]) -> Option<f32> {
    let desired_distance = camera.desired_distance();
    let start = camera.target;
    let end = camera.position_at(desired_distance);
    let hit = colliders
        .iter()
        .filter_map(|collider| segment_collider_hit(start, end, *collider))
        .min_by(|left, right| left.total_cmp(right))?;
    Some((hit * desired_distance - CAMERA_COLLIDER_MARGIN).max(0.0))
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

    /// A trunk-sized collider six metres out along the camera's boom.
    fn boom_obstacle(camera: &Camera) -> ColliderPacket {
        let direction = (camera.position() - camera.target).normalize();
        ColliderPacket {
            object_id: ObjectId(7),
            center: camera.target + direction * 6.0,
            half_height: 2.0,
            radius: 0.7,
        }
    }

    #[test]
    fn obstruction_pulls_camera_in_and_eases_it_back_out() {
        let mut camera = Camera::default();
        let collider = boom_obstacle(&camera);

        keep_behind_colliders(&mut camera, &[collider], 1.0 / 60.0);
        assert!(camera.distance < camera.desired_distance());

        // The way is clear: the boom eases out, it does not snap back.
        keep_behind_colliders(&mut camera, &[], 1.0 / 60.0);
        assert!(camera.desired_distance() - camera.distance > 0.5);

        // Four seconds at the reference ease-out rate are enough to return.
        for _ in 0..240 {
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
