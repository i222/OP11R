use glam::{Vec2, Vec3};

use crate::world_config::WORLD_CONFIG;

pub const HEIGHT_SCALE: f32 = 3.0;

#[derive(Clone, Copy, Debug)]
pub struct Terrain {
    pub extent: f32,
    pub sample_step: f32,
}

impl Terrain {
    pub const fn new() -> Self {
        Self {
            extent: WORLD_CONFIG.terrain_extent,
            sample_step: 0.05,
        }
    }

    pub fn height_at(&self, position: Vec2) -> f32 {
        if position.x.abs() > self.extent || position.y.abs() > self.extent {
            return 0.0;
        }

        let broad = (position.x * 0.11).sin() * 0.24
            + (position.y * 0.09 + position.x * 0.035).cos() * 0.18;
        let detail =
            (position.x * 0.37 + position.y * 0.16).sin() * (position.y * 0.29).cos() * 0.055;
        let local_relief = localized_relief(position);
        // The broad field stays gentle while a few wide features make the
        // heightfield readable in the expanded world.
        (broad + detail) * HEIGHT_SCALE + local_relief
    }

    pub fn normal_at(&self, position: Vec2) -> Vec3 {
        let step = self.sample_step;
        let left = self.height_at(position - Vec2::X * step);
        let right = self.height_at(position + Vec2::X * step);
        let back = self.height_at(position - Vec2::Y * step);
        let front = self.height_at(position + Vec2::Y * step);
        Vec3::new(
            -(right - left) / (step * 2.0),
            1.0,
            -(front - back) / (step * 2.0),
        )
        .normalize()
    }
}

fn localized_relief(position: Vec2) -> f32 {
    gaussian(position, Vec2::new(-15.0, 9.0), Vec2::new(10.0, 12.0)) * 1.90
        - gaussian(position, Vec2::new(15.0, 13.0), Vec2::new(8.0, 9.0)) * 1.45
        + gaussian(position, Vec2::new(18.0, -19.0), Vec2::new(7.0, 8.0)) * 1.20
}

fn gaussian(position: Vec2, center: Vec2, radius: Vec2) -> f32 {
    let normalized = (position - center) / radius;
    (-normalized.length_squared() * 1.6).exp()
}

impl Default for Terrain {
    fn default() -> Self {
        Self::new()
    }
}
