use glam::Vec2;

use crate::{camera::Camera, terrain::Terrain};

const CAMERA_GROUND_MARGIN: f32 = 0.35;
const MIN_CAMERA_PITCH: f32 = 0.08;
const MAX_CAMERA_PITCH: f32 = 1.35;
const COLLISION_PATH_START: f32 = 0.35;

pub fn keep_above_terrain(camera: &mut Camera, terrain: &Terrain) {
    camera.pitch = camera.pitch.max(MIN_CAMERA_PITCH);

    let position = camera.position();
    if max_penetration(camera, position, terrain) <= 0.0 {
        return;
    }

    // Find the lowest safe pitch instead of applying a new correction every
    // frame. This keeps follow mode from oscillating at the terrain boundary.
    let mut low = camera.pitch;
    let mut high = MAX_CAMERA_PITCH;
    camera.pitch = high;
    if max_penetration(camera, camera.position(), terrain) > 0.0 {
        return;
    }

    for _ in 0..8 {
        let middle = (low + high) * 0.5;
        camera.pitch = middle;
        if max_penetration(camera, camera.position(), terrain) > 0.0 {
            low = middle;
        } else {
            high = middle;
        }
    }
    camera.pitch = high;
}

fn max_penetration(camera: &Camera, position: glam::Vec3, terrain: &Terrain) -> f32 {
    let mut penetration: f32 = 0.0;
    for sample_index in 0..=10 {
        let amount =
            COLLISION_PATH_START + (1.0 - COLLISION_PATH_START) * (sample_index as f32 / 10.0);
        let sample = camera.target.lerp(position, amount);
        let ground = terrain.height_at(Vec2::new(sample.x, sample.z)) + CAMERA_GROUND_MARGIN;
        penetration = penetration.max(ground - sample.y);
    }
    penetration
}
