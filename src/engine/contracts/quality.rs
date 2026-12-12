/// Runtime quality presets intentionally control world generation budgets as
/// well as the presentation resolution. Lowering only the window size would
/// leave the expensive dab overdraw unchanged on older GPUs.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum QualityPreset {
    #[default]
    Low,
    Balanced,
    High,
}

impl QualityPreset {
    pub const ALL: [Self; 3] = [Self::Low, Self::Balanced, Self::High];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Balanced => "balanced",
            Self::High => "high",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::Low => "513 raster, reduced forest/dabs, 30 FPS, shadows off, default MSAA 1x",
            Self::Balanced => "769 raster, medium forest/dabs, 45 FPS, default MSAA 4x",
            Self::High => "1025 raster, full forest/dabs, 60 FPS, default MSAA 4x",
        }
    }

    pub const fn msaa_enabled_by_default(self) -> bool {
        !matches!(self, Self::Low)
    }

    pub const fn sun_shafts_enabled_by_default(self) -> bool {
        !matches!(self, Self::Low)
    }

    pub const fn settings(self) -> QualitySettings {
        match self {
            Self::Low => QualitySettings {
                terrain_cells: 128,
                surface_resolution: 513,
                content_extent: 120.0,
                dab_density: 0.22,
                floor_density: 0.22,
                forest_density: 0.35,
                dynamic_leaf_count: 900,
                kick_particle_count: 260,
                shadows: false,
                max_fps: 30,
                max_frame_latency: 1,
            },
            Self::Balanced => QualitySettings {
                terrain_cells: 192,
                surface_resolution: 769,
                content_extent: 135.0,
                dab_density: 0.52,
                floor_density: 0.40,
                forest_density: 0.68,
                dynamic_leaf_count: 2_400,
                kick_particle_count: 260,
                shadows: true,
                max_fps: 45,
                max_frame_latency: 1,
            },
            Self::High => QualitySettings {
                terrain_cells: 256,
                surface_resolution: 1025,
                content_extent: 150.0,
                dab_density: 1.0,
                floor_density: 0.72,
                forest_density: 1.0,
                dynamic_leaf_count: 2_400,
                kick_particle_count: 260,
                shadows: true,
                max_fps: 60,
                max_frame_latency: 2,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct QualitySettings {
    pub terrain_cells: usize,
    pub surface_resolution: u32,
    pub content_extent: f32,
    pub dab_density: f32,
    pub floor_density: f32,
    pub forest_density: f32,
    pub dynamic_leaf_count: usize,
    pub kick_particle_count: usize,
    pub shadows: bool,
    pub max_fps: u32,
    pub max_frame_latency: u32,
}

impl QualitySettings {
    /// Keep manually edited settings inside the budgets supported by the
    /// current world/runtime contracts. Surface resolution is derived from
    /// terrain cells so the mesh and raster cannot drift apart.
    pub fn normalized(mut self) -> Self {
        self.terrain_cells = self.terrain_cells.clamp(64, 256);
        self.surface_resolution = self.terrain_cells as u32 * 4 + 1;
        self.content_extent = self.content_extent.clamp(64.0, 150.0);
        self.dab_density = self.dab_density.clamp(0.05, 1.0);
        self.floor_density = self.floor_density.clamp(0.05, 1.0);
        self.forest_density = self.forest_density.clamp(0.05, 1.0);
        self.dynamic_leaf_count = self.dynamic_leaf_count.min(2_400);
        self.kick_particle_count = self.kick_particle_count.clamp(1, 260);
        self.max_fps = self.max_fps.clamp(15, 60);
        self.max_frame_latency = self.max_frame_latency.clamp(1, 3);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::{QualityPreset, QualitySettings};

    #[test]
    fn low_quality_reduces_world_and_frame_budgets() {
        let low = QualityPreset::Low.settings();
        let high = QualityPreset::High.settings();

        assert!(low.surface_resolution < high.surface_resolution);
        assert!(low.dab_density < high.dab_density);
        assert!(low.floor_density < high.floor_density);
        assert!(low.forest_density < high.forest_density);
        assert!(low.dynamic_leaf_count < high.dynamic_leaf_count);
        assert!(!low.shadows);
    }

    #[test]
    fn dynamic_dab_budgets_match_the_reference_defaults() {
        let low = QualityPreset::Low.settings();
        let balanced = QualityPreset::Balanced.settings();
        let high = QualityPreset::High.settings();

        assert_eq!(low.dynamic_leaf_count, 900);
        assert_eq!(balanced.dynamic_leaf_count, 2_400);
        assert_eq!(high.dynamic_leaf_count, 2_400);
        assert_eq!(low.kick_particle_count, 260);
        assert_eq!(balanced.kick_particle_count, 260);
        assert_eq!(high.kick_particle_count, 260);

        let normalized = QualitySettings {
            dynamic_leaf_count: 3_000,
            kick_particle_count: 500,
            ..high
        }
        .normalized();
        assert_eq!(normalized.dynamic_leaf_count, 2_400);
        assert_eq!(normalized.kick_particle_count, 260);
    }

    #[test]
    fn presets_have_valid_surface_resolution_shape() {
        for quality in QualityPreset::ALL {
            let settings: QualitySettings = quality.settings();
            assert_eq!(
                settings.surface_resolution,
                settings.terrain_cells as u32 * 4 + 1
            );
            assert!(settings.max_fps > 0);
        }
    }

    #[test]
    fn msaa_defaults_to_low_off_and_balanced_high_on() {
        assert!(!QualityPreset::Low.msaa_enabled_by_default());
        assert!(QualityPreset::Balanced.msaa_enabled_by_default());
        assert!(QualityPreset::High.msaa_enabled_by_default());
    }

    #[test]
    fn sun_shafts_are_disabled_only_for_the_low_preset() {
        assert!(!QualityPreset::Low.sun_shafts_enabled_by_default());
        assert!(QualityPreset::Balanced.sun_shafts_enabled_by_default());
        assert!(QualityPreset::High.sun_shafts_enabled_by_default());
    }
}
