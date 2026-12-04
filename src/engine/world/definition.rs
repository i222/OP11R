use glam::{Vec2, Vec3};

use crate::{
    engine::contracts::{
        HazeSettings,
        quality::{QualityPreset, QualitySettings},
    },
    engine::world::config::{AUTUMN_WORLD_CONFIG, WORLD_CONFIG, WorldConfig},
    engine::world::seed::{GenerationContext, SeedDomain, WorldSeed},
};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum SceneId {
    Autumn,
    Aurora,
}

impl SceneId {
    pub const fn all() -> [Self; 2] {
        [Self::Autumn, Self::Aurora]
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Autumn => "autumn",
            Self::Aurora => "aurora",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorldBounds {
    /// Half-size of the terrain/render field.
    pub extent: f32,
    /// Half-size of the player/physics play area.
    pub physics_extent: f32,
    pub boundary_margin: f32,
}

impl WorldBounds {
    pub const fn from_config(config: WorldConfig) -> Self {
        Self {
            extent: config.terrain_extent,
            physics_extent: config.physics_extent.min(config.terrain_extent),
            boundary_margin: (config.terrain_extent - config.physics_extent).max(0.0),
        }
    }

    pub const fn playable_extent(self) -> f32 {
        self.physics_extent
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpawnPoint {
    pub x: f32,
    pub z: f32,
    pub heading_yaw: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorldDefinition {
    pub scene: SceneId,
    pub seed: WorldSeed,
    pub generation_version: u32,
    pub config: WorldConfig,
}

impl WorldDefinition {
    #[allow(dead_code)]
    pub const fn autumn_stage1() -> Self {
        Self {
            scene: SceneId::Autumn,
            seed: WorldSeed::new(42),
            generation_version: 1,
            config: WORLD_CONFIG,
        }
    }

    /// Stage 2 Autumn definition with the reference-sized render field.
    ///
    /// Stage 1 remains available as an explicit compatibility definition so
    /// tests, replay baselines and future comparisons do not silently change
    /// when the active application moves to the larger world.
    pub const fn autumn_stage2() -> Self {
        Self {
            scene: SceneId::Autumn,
            seed: WorldSeed::new(42),
            generation_version: 1,
            config: AUTUMN_WORLD_CONFIG,
        }
    }

    pub fn with_quality(self, quality: QualityPreset) -> Self {
        self.with_quality_settings(quality.settings())
    }

    pub fn with_quality_settings(mut self, settings: QualitySettings) -> Self {
        let settings = settings.normalized();
        self.config.terrain_cells = settings.terrain_cells;
        self.config.surface_resolution = settings.surface_resolution;
        self.config.content_extent = settings.content_extent;
        self.config.dab_density = settings.dab_density;
        self.config.floor_density = settings.floor_density;
        self.config.forest_density = settings.forest_density;
        self
    }

    /// Overrides this world's haze density without changing its other haze settings.
    pub fn with_haze_density(mut self, density: f32) -> Self {
        self.config.haze.density = density.max(0.0);
        self
    }

    pub const fn bounds(self) -> WorldBounds {
        WorldBounds::from_config(self.config)
    }

    pub fn spawn(self) -> SpawnPoint {
        let z = self.config.player_start_z;
        SpawnPoint {
            x: self
                .config
                .player_start_x
                .unwrap_or_else(|| self.path_center_x(z)),
            z,
            heading_yaw: self.config.player_start_heading,
        }
    }

    pub fn path_center_x(self, z: f32) -> f32 {
        self.config.path_center_x(z)
    }

    pub fn generation(self) -> GenerationContext {
        GenerationContext::new(self.seed, self.generation_version)
    }

    pub fn seed_probe(self) -> f32 {
        self.generation().sample(SeedDomain::Terrain, 0)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SurfaceClassification {
    /// Stage 1 path amount. Future scene definitions can add richer masks.
    pub path: f32,
    pub openness: f32,
    pub moss: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SurfaceSample {
    pub position: Vec3,
    pub normal: Vec3,
    pub classification: SurfaceClassification,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WorldFrame {
    pub dt: f32,
    pub time: f32,
    pub camera_position: Vec3,
    pub player_ground: Vec3,
}

impl WorldFrame {
    pub fn new(dt: f32, time: f32, camera_position: Vec3, player_ground: Vec3) -> Self {
        Self {
            dt,
            time,
            camera_position,
            player_ground,
        }
    }
}

#[cfg(test)]
mod tests {
    use glam::Vec2;

    use super::{SceneId, WorldDefinition};
    use crate::engine::contracts::{HazeSettings, quality::QualityPreset};

    #[test]
    fn stage1_definition_preserves_current_spawn_and_bounds() {
        let definition = WorldDefinition::autumn_stage1();
        let spawn = definition.spawn();

        assert_eq!(definition.scene, SceneId::Autumn);
        assert_eq!(definition.seed.value(), 42);
        assert_eq!(definition.bounds().extent, 48.0);
        assert_eq!(definition.bounds().playable_extent(), 47.2);
        let extent = definition.bounds().extent;
        assert!(spawn.x.abs() <= extent && spawn.z.abs() <= extent);
        assert_eq!(spawn.z, -24.0);
    }

    #[test]
    fn stage2_definition_expands_render_field_and_spawns_at_reference_start() {
        let definition = WorldDefinition::autumn_stage2();
        let spawn = definition.spawn();

        assert_eq!(definition.bounds().extent, 256.0);
        assert_eq!(definition.bounds().playable_extent(), 192.0);
        assert_eq!(definition.config.terrain_cells, 256);
        assert_eq!(definition.config.content_extent, 150.0);
        // Reference START (0, 78), facing −z toward the clearing (yaw π).
        assert_eq!(spawn.x, 0.0);
        assert_eq!(spawn.z, 78.0);
        assert!((spawn.heading_yaw - std::f32::consts::PI).abs() < 1e-6);
        let extent = definition.bounds().extent;
        assert!(spawn.x.abs() <= extent && spawn.z.abs() <= extent);
    }

    #[test]
    fn scene_labels_are_stable() {
        assert_eq!(SceneId::Autumn.label(), "autumn");
        assert_eq!(SceneId::Aurora.label(), "aurora");
        assert_eq!(SceneId::all().len(), 2);
    }

    #[test]
    fn quality_profile_reduces_stage2_generation_budgets() {
        let low = WorldDefinition::autumn_stage2().with_quality(QualityPreset::Low);
        let high = WorldDefinition::autumn_stage2().with_quality(QualityPreset::High);

        assert!(low.config.surface_resolution < high.config.surface_resolution);
        assert!(low.config.dab_density < high.config.dab_density);
        assert!(low.config.forest_density < high.config.forest_density);
    }

    #[test]
    fn haze_density_override_preserves_the_world_haze_profile() {
        let definition = WorldDefinition::autumn_stage2();
        let reference = definition.with_haze_density(HazeSettings::REFERENCE_DENSITY);

        assert_eq!(
            definition.config.haze.density,
            HazeSettings::DEFAULT_DENSITY
        );
        assert_eq!(
            reference.config.haze.density,
            HazeSettings::REFERENCE_DENSITY
        );
        assert_eq!(reference.config.haze.color, definition.config.haze.color);
        assert_eq!(
            reference.config.haze.start_distance,
            definition.config.haze.start_distance
        );
    }
}
