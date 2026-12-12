//! Engine-owned render frame and frame material contract.

use bytemuck::{Pod, Zeroable};
use glam::Vec3;

use crate::{
    engine::contracts::{HazeSettings, SurfaceRaster},
    engine::world::{WorldDefinition, WorldFrame, WorldWind},
};

/// CPU-side values shared by all world render passes.
///
/// The current world adapter keeps wind and sun deterministic and stable.
/// Future scenes can provide different values without changing camera or
/// renderer bind-group ownership.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorldRenderFrame {
    pub time: f32,
    pub dt: f32,
    pub wind: [f32; 2],
    pub sun_direction: [f32; 3],
    pub sun_intensity: f32,
    pub haze: [f32; 4],
    pub haze_sun: [f32; 4],
    pub focus: [f32; 4],
    pub haze_params: [f32; 4],
    pub bounds_extent: f32,
    pub playable_extent: f32,
    pub surface_extent: f32,
    pub surface_resolution: f32,
}

impl WorldRenderFrame {
    /// Builds the shared render contract from one world snapshot and its
    /// unit direction toward the light source.
    pub fn from_world(
        definition: WorldDefinition,
        world_frame: WorldFrame,
        surface: &SurfaceRaster,
        sun_direction: Vec3,
    ) -> Self {
        let bounds = definition.bounds();
        let haze_settings = definition.config.haze.effective();
        let time = world_frame.time;
        let sun_direction = sun_direction.normalize_or_zero();
        Self {
            time,
            dt: world_frame.dt,
            // Share the CPU wind field's stable reference direction with GPU passes.
            wind: WorldWind::DIRECTION.to_array(),
            sun_direction: sun_direction.to_array(),
            sun_intensity: 1.0,
            haze: [
                haze_settings.color[0],
                haze_settings.color[1],
                haze_settings.color[2],
                haze_settings.density,
            ],
            haze_sun: [
                haze_settings.sun_color[0],
                haze_settings.sun_color[1],
                haze_settings.sun_color[2],
                haze_settings.glow,
            ],
            focus: [
                world_frame.player_ground.x,
                world_frame.player_ground.y,
                world_frame.player_ground.z,
                1.0,
            ],
            haze_params: [
                haze_settings.start_distance,
                0.0,
                0.0,
                haze_settings.enabled as u8 as f32,
            ],
            bounds_extent: bounds.extent,
            playable_extent: bounds.playable_extent(),
            surface_extent: surface.extent(),
            surface_resolution: surface.resolution() as f32,
        }
    }

    pub fn uniform(self) -> WorldRenderUniform {
        WorldRenderUniform {
            time_dt_wind: [self.time, self.dt, self.wind[0], self.wind[1]],
            sun: [
                self.sun_direction[0],
                self.sun_direction[1],
                self.sun_direction[2],
                self.sun_intensity,
            ],
            haze: self.haze,
            haze_sun: self.haze_sun,
            focus: self.focus,
            haze_params: self.haze_params,
            bounds: [
                self.bounds_extent,
                self.playable_extent,
                self.surface_extent,
                self.surface_resolution,
            ],
        }
    }

    /// CPU mirror of the distance term used by the world shaders. Keeping the
    /// function here makes diagnostics and future visibility policies use the
    /// same painted-air contract instead of inventing another cutoff.
    pub fn mist_between(self, camera_position: Vec3, world_position: Vec3) -> f32 {
        let view_delta = world_position - camera_position;
        let distance = view_delta.length();
        let direction = view_delta / distance.max(0.0001);
        let sun_direction = Vec3::from_array(self.sun_direction).normalize_or_zero();
        let sunward = direction.dot(sun_direction).max(0.0);
        let up = ((0.5 * (world_position.y + camera_position.y) - self.focus[1] - 2.0) / 22.0)
            .clamp(0.0, 1.0);
        let distance_after_haze_start = (distance - self.haze_params[0]).max(0.0);
        1.0 - (-distance_after_haze_start
            * self.haze[3]
            * self.haze_params[3]
            * (1.2 + (0.4 - 1.2) * up)
            * (1.0 + 0.7 * sunward * sunward))
            .exp()
    }
}

impl Default for WorldRenderFrame {
    fn default() -> Self {
        Self {
            time: 0.0,
            dt: 0.0,
            wind: WorldWind::DIRECTION.to_array(),
            // A neutral sun fallback for standalone frames. Runtime frames
            // receive the active world's sun through `from_world`.
            sun_direction: Vec3::Y.to_array(),
            sun_intensity: 1.0,
            haze: [
                HazeSettings::DEFAULT.color[0],
                HazeSettings::DEFAULT.color[1],
                HazeSettings::DEFAULT.color[2],
                HazeSettings::DEFAULT.density,
            ],
            haze_sun: [
                HazeSettings::DEFAULT.sun_color[0],
                HazeSettings::DEFAULT.sun_color[1],
                HazeSettings::DEFAULT.sun_color[2],
                HazeSettings::DEFAULT.glow,
            ],
            focus: [0.0, 0.0, 0.0, 1.0],
            haze_params: [
                HazeSettings::DEFAULT.start_distance,
                0.0,
                0.0,
                HazeSettings::DEFAULT.enabled as u8 as f32,
            ],
            bounds_extent: 48.0,
            playable_extent: 47.2,
            surface_extent: 48.0,
            surface_resolution: 289.0,
        }
    }
}

/// Stable GPU layout for `WorldRenderFrame`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct WorldRenderUniform {
    pub time_dt_wind: [f32; 4],
    pub sun: [f32; 4],
    pub bounds: [f32; 4],
    pub haze: [f32; 4],
    pub haze_sun: [f32; 4],
    pub focus: [f32; 4],
    pub haze_params: [f32; 4],
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::WorldRenderFrame;
    use crate::engine::{
        contracts::{HazeSettings, SurfaceField},
        world::{WorldDefinition, WorldFrame, WorldWind},
    };

    #[test]
    fn frame_uniform_is_deterministic_for_one_world_snapshot() {
        let surface = SurfaceField::new().rasterize(17);
        let world_frame = WorldFrame::new(1.0 / 60.0, 2.5, Vec3::new(1.0, 2.0, 3.0), Vec3::ZERO);
        let sun = Vec3::new(-0.44, 0.5, -0.75).normalize();
        let first = WorldRenderFrame::from_world(
            WorldDefinition::autumn_stage1(),
            world_frame,
            &surface,
            sun,
        );
        let second = WorldRenderFrame::from_world(
            WorldDefinition::autumn_stage1(),
            world_frame,
            &surface,
            sun,
        );

        assert_eq!(first, second);
        assert_eq!(first.wind, WorldWind::DIRECTION.to_array());
        assert_eq!(first.uniform().bounds[2], surface.extent());
        assert_eq!(first.uniform().bounds[3], 17.0);
        let frame_sun = Vec3::from_array(first.sun_direction);
        let uniform_sun = Vec3::new(
            first.uniform().sun[0],
            first.uniform().sun[1],
            first.uniform().sun[2],
        );
        assert!(frame_sun.distance(sun) < 1e-6);
        assert!(uniform_sun.distance(frame_sun) < 1e-6);
        assert_eq!(first.uniform().sun[3], 1.0);
    }

    #[test]
    fn default_frame_uses_the_shared_wind_direction() {
        assert_eq!(
            WorldRenderFrame::default().wind,
            WorldWind::DIRECTION.to_array()
        );
    }

    #[test]
    fn haze_matches_reference_opacity_at_100_and_300m_for_both_density_choices() {
        let camera = Vec3::new(0.0, 2.0, 0.0);
        let surface = SurfaceField::new().rasterize(17);
        let world_frame = WorldFrame::default();
        let default_definition = WorldDefinition::autumn_stage2();
        let default_frame =
            WorldRenderFrame::from_world(default_definition, world_frame, &surface, Vec3::Y);
        let reference_definition =
            default_definition.with_haze_density(HazeSettings::REFERENCE_DENSITY);
        let reference_frame =
            WorldRenderFrame::from_world(reference_definition, world_frame, &surface, Vec3::Y);

        assert_eq!(default_frame.haze[3], HazeSettings::DEFAULT_DENSITY);
        assert_eq!(reference_frame.haze[3], HazeSettings::REFERENCE_DENSITY);

        for (frame, expected) in [
            (default_frame, [(100.0, 0.3624866), (300.0, 0.8946071)]),
            (reference_frame, [(100.0, 0.4675424), (300.0, 0.9571515)]),
        ] {
            for (distance, expected_opacity) in expected {
                let opacity = frame.mist_between(camera, Vec3::new(0.0, 0.0, distance));
                assert!(
                    (opacity - expected_opacity).abs() < 1e-6,
                    "haze at {distance}m was {opacity}, expected {expected_opacity}"
                );
            }
        }
    }

    #[test]
    fn scene_can_disable_haze_without_changing_renderer_contract() {
        let mut definition = WorldDefinition::autumn_stage2();
        definition.config.haze = HazeSettings::NONE;
        let surface = SurfaceField::from_config(definition.config).rasterize(17);
        let frame =
            WorldRenderFrame::from_world(definition, WorldFrame::default(), &surface, Vec3::Y);

        assert_eq!(frame.haze_params[3], 0.0);
        assert_eq!(
            frame.mist_between(Vec3::ZERO, Vec3::new(0.0, 0.0, 300.0)),
            0.0
        );
    }
}
