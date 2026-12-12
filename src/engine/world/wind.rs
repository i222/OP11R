//! Deterministic Autumn wind and gusts shared by CPU world effects.

use glam::{Vec2, Vec3};

use super::noise::perlin;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorldWind {
    time: f32,
}

impl WorldWind {
    /// Reference wind direction: east and slightly south.
    pub const DIRECTION: Vec2 = Vec2::new(0.8, 0.6);

    pub const fn new(time: f32) -> Self {
        Self { time }
    }

    /// Reference `gustAt` field at a world-space horizontal position.
    pub fn gust_at(self, position: Vec2) -> f32 {
        let along = position.dot(Self::DIRECTION);
        let across = position.dot(Vec2::new(-Self::DIRECTION.y, Self::DIRECTION.x));
        (0.5 + 0.8 * perlin((along - self.time * 4.0) / 40.0, across / 90.0)
            + 0.3 * perlin((along - self.time * 6.5) / 11.0, across / 17.0))
        .clamp(0.0, 1.0)
    }

    /// Reference CPU `air` field in metres per second.
    pub fn air_at(self, position: Vec3) -> Vec3 {
        let gust = self.gust_at(Vec2::new(position.x, position.z));
        let speed = 0.4 + 3.2 * gust * gust;
        Vec3::new(
            Self::DIRECTION.x * speed,
            0.25 * (self.time * 2.3 + position.x).sin() * gust,
            Self::DIRECTION.y * speed,
        )
    }
}

#[cfg(test)]
mod tests {
    use glam::{Vec2, Vec3};

    use super::WorldWind;

    #[test]
    fn reference_wind_at_the_origin_has_the_expected_calm_air() {
        let wind = WorldWind::new(0.0);

        assert_eq!(wind.gust_at(Vec2::ZERO), 0.5);
        assert!(wind.air_at(Vec3::ZERO).distance(Vec3::new(0.96, 0.0, 0.72)) < 1e-6);
    }

    #[test]
    fn gust_and_air_stay_finite_and_inside_the_reference_speed_range() {
        for (x, z, time) in [(0.0, 0.0, 0.0), (30.0, -12.0, 4.5), (-200.0, 90.0, 61.0)] {
            let wind = WorldWind::new(time);
            let gust = wind.gust_at(Vec2::new(x, z));
            let air = wind.air_at(Vec3::new(x, 1.0, z));
            let downwind_speed = air.x * WorldWind::DIRECTION.x + air.z * WorldWind::DIRECTION.y;

            assert!((0.0..=1.0).contains(&gust));
            assert!(air.is_finite());
            assert!((0.4..=3.6).contains(&downwind_speed));
        }
    }
}
