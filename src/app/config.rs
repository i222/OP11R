use std::env;

use crate::engine::contracts::{
    HazeSettings,
    quality::{QualityPreset, QualitySettings},
};

pub const INITIAL_WIDTH: u32 = 960;
pub const INITIAL_HEIGHT: u32 = 640;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WorldChoice {
    AutumnTest,
}

impl WorldChoice {
    pub const ALL: [Self; 1] = [Self::AutumnTest];

    pub const fn label(self) -> &'static str {
        match self {
            Self::AutumnTest => "autumn-test",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ResolutionPreset {
    Compact,
    Standard,
    Large,
}

impl ResolutionPreset {
    pub const ALL: [Self; 3] = [Self::Compact, Self::Standard, Self::Large];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Compact => "800x500",
            Self::Standard => "960x640",
            Self::Large => "1280x800",
        }
    }

    pub const fn size(self) -> (u32, u32) {
        match self {
            Self::Compact => (800, 500),
            Self::Standard => (INITIAL_WIDTH, INITIAL_HEIGHT),
            Self::Large => (1280, 800),
        }
    }

    fn from_value(value: &str) -> Option<Self> {
        match value {
            "compact" | "small" | "800x500" => Some(Self::Compact),
            "standard" | "960x640" => Some(Self::Standard),
            "large" | "1280x800" => Some(Self::Large),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct StartupConfig {
    pub clear: ClearPreset,
    pub world: WorldChoice,
    pub resolution: ResolutionPreset,
    pub quality: QualityPreset,
    pub quality_settings: QualitySettings,
    pub msaa_enabled: bool,
    pub reference_haze: bool,
    pub show_dialog: bool,
    /// `--capture-after <seconds>`: take one capture (PNG and runtime report) then quit.
    pub capture_after: Option<f32>,
}

impl StartupConfig {
    pub fn from_args() -> Self {
        let arguments: Vec<String> = env::args().skip(1).collect();
        let mut clear = ClearPreset::WARM;
        let mut world = WorldChoice::AutumnTest;
        let mut resolution = ResolutionPreset::Compact;
        let mut quality = QualityPreset::Low;
        let mut quality_settings = quality.settings();
        let mut msaa_enabled = quality.msaa_enabled_by_default();
        let mut setup = false;
        let mut no_setup = false;
        let mut explicit_selection = false;
        let mut capture_after: Option<f32> = None;

        let mut index = 0;
        while index < arguments.len() {
            match arguments[index].as_str() {
                "--clear" => {
                    if let Some(value) = arguments.get(index + 1) {
                        clear = ClearPreset::from_value(value);
                        index += 1;
                    }
                }
                "--world" => {
                    if let Some(value) = arguments.get(index + 1) {
                        if matches!(value.as_str(), "autumn" | "autumn-test" | "test") {
                            world = WorldChoice::AutumnTest;
                            explicit_selection = true;
                        }
                        index += 1;
                    }
                }
                "--resolution" => {
                    if let Some(value) = arguments.get(index + 1) {
                        if let Some(parsed) = ResolutionPreset::from_value(value) {
                            resolution = parsed;
                            explicit_selection = true;
                        }
                        index += 1;
                    }
                }
                "--quality" | "--preset" => {
                    if let Some(value) = arguments.get(index + 1) {
                        quality = match value.as_str() {
                            "balanced" | "medium" => QualityPreset::Balanced,
                            "high" => QualityPreset::High,
                            _ => QualityPreset::Low,
                        };
                        quality_settings = quality.settings();
                        msaa_enabled = quality.msaa_enabled_by_default();
                        explicit_selection = true;
                        index += 1;
                    }
                }
                "--setup" => setup = true,
                "--no-setup" => no_setup = true,
                "--terrain-cells" => {
                    if let Some(value) = arguments.get(index + 1) {
                        if let Ok(value) = value.parse() {
                            quality_settings.terrain_cells = value;
                            explicit_selection = true;
                        }
                        index += 1;
                    }
                }
                "--content-extent" => {
                    if let Some(value) = arguments.get(index + 1) {
                        if let Ok(value) = value.parse() {
                            quality_settings.content_extent = value;
                            explicit_selection = true;
                        }
                        index += 1;
                    }
                }
                "--dab-density" => {
                    if let Some(value) = arguments.get(index + 1) {
                        if let Ok(value) = value.parse() {
                            quality_settings.dab_density = value;
                            explicit_selection = true;
                        }
                        index += 1;
                    }
                }
                "--floor-density" => {
                    if let Some(value) = arguments.get(index + 1) {
                        if let Ok(value) = value.parse() {
                            quality_settings.floor_density = value;
                            explicit_selection = true;
                        }
                        index += 1;
                    }
                }
                "--forest-density" => {
                    if let Some(value) = arguments.get(index + 1) {
                        if let Ok(value) = value.parse() {
                            quality_settings.forest_density = value;
                            explicit_selection = true;
                        }
                        index += 1;
                    }
                }
                "--leaves" => {
                    if let Some(value) = arguments.get(index + 1) {
                        if let Ok(value) = value.parse() {
                            quality_settings.dynamic_leaf_count = value;
                            explicit_selection = true;
                        }
                        index += 1;
                    }
                }
                "--particles" => {
                    if let Some(value) = arguments.get(index + 1) {
                        if let Ok(value) = value.parse() {
                            quality_settings.kick_particle_count = value;
                            explicit_selection = true;
                        }
                        index += 1;
                    }
                }
                "--max-fps" => {
                    if let Some(value) = arguments.get(index + 1) {
                        if let Ok(value) = value.parse() {
                            quality_settings.max_fps = value;
                            explicit_selection = true;
                        }
                        index += 1;
                    }
                }
                "--frame-latency" => {
                    if let Some(value) = arguments.get(index + 1) {
                        if let Ok(value) = value.parse() {
                            quality_settings.max_frame_latency = value;
                            explicit_selection = true;
                        }
                        index += 1;
                    }
                }
                "--shadows" => {
                    if let Some(value) = arguments.get(index + 1) {
                        quality_settings.shadows = matches!(value.as_str(), "on" | "true" | "1");
                        explicit_selection = true;
                        index += 1;
                    }
                }
                "--capture-after" => {
                    if let Some(value) = arguments.get(index + 1) {
                        capture_after = value
                            .parse::<f32>()
                            .ok()
                            .filter(|seconds| seconds.is_finite() && *seconds >= 0.0);
                        index += 1;
                    }
                }
                _ => {}
            }
            index += 1;
        }

        Self {
            clear,
            world,
            resolution,
            quality,
            quality_settings: quality_settings.normalized(),
            msaa_enabled,
            reference_haze: false,
            show_dialog: setup || (!no_setup && !explicit_selection && capture_after.is_none()),
            capture_after,
        }
    }

    pub fn with_quality_settings(mut self, settings: QualitySettings) -> Self {
        self.quality_settings = settings.normalized();
        self
    }

    pub fn quality_label(self) -> &'static str {
        if self.quality_settings == self.quality.settings()
            && self.msaa_enabled == self.quality.msaa_enabled_by_default()
            && !self.reference_haze
        {
            self.quality.label()
        } else {
            "custom"
        }
    }

    pub const fn haze_density(self) -> f32 {
        if self.reference_haze {
            HazeSettings::REFERENCE_DENSITY
        } else {
            HazeSettings::DEFAULT_DENSITY
        }
    }

    pub fn summary(self) -> String {
        format!(
            "world={} resolution={} quality={} ({}) msaa_requested={}x dab_density={:.2} floor_density={:.2} forest_density={:.2} max_fps={} shadows={} sun_shafts={} haze_density={:.4} clear={}",
            self.world.label(),
            self.resolution.label(),
            self.quality_label(),
            self.quality.description(),
            if self.msaa_enabled { 4 } else { 1 },
            self.quality_settings.dab_density,
            self.quality_settings.floor_density,
            self.quality_settings.forest_density,
            self.quality_settings.max_fps,
            self.quality_settings.shadows,
            self.quality.sun_shafts_enabled_by_default(),
            self.haze_density(),
            self.clear.name
        )
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ClearPreset {
    pub name: &'static str,
    pub color: wgpu::Color,
}

impl ClearPreset {
    pub const WARM: Self = Self {
        name: "warm",
        color: wgpu::Color {
            r: 0.12,
            g: 0.055,
            b: 0.035,
            a: 1.0,
        },
    };

    pub const COOL: Self = Self {
        name: "cool",
        color: wgpu::Color {
            r: 0.035,
            g: 0.085,
            b: 0.14,
            a: 1.0,
        },
    };

    pub const DARK: Self = Self {
        name: "dark",
        color: wgpu::Color {
            r: 0.012,
            g: 0.012,
            b: 0.016,
            a: 1.0,
        },
    };

    fn from_value(value: &str) -> Self {
        match value {
            "cool" => Self::COOL,
            "dark" => Self::DARK,
            _ => Self::WARM,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ClearPreset, ResolutionPreset, StartupConfig, WorldChoice};
    use crate::engine::contracts::{HazeSettings, quality::QualityPreset};

    #[test]
    fn startup_summary_reports_the_selected_haze_density() {
        let default = StartupConfig {
            clear: ClearPreset::WARM,
            world: WorldChoice::AutumnTest,
            resolution: ResolutionPreset::Compact,
            quality: QualityPreset::Balanced,
            quality_settings: QualityPreset::Balanced.settings(),
            msaa_enabled: true,
            reference_haze: false,
            show_dialog: false,
            capture_after: None,
        };
        let reference = StartupConfig {
            reference_haze: true,
            ..default
        };

        assert_eq!(default.haze_density(), HazeSettings::DEFAULT_DENSITY);
        assert!(default.summary().contains("haze_density=0.0075"));
        assert_eq!(reference.haze_density(), HazeSettings::REFERENCE_DENSITY);
        assert_eq!(reference.quality_label(), "custom");
        assert!(reference.summary().contains("haze_density=0.0105"));
    }
}
