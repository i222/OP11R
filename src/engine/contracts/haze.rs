//! Generic aerial-perspective parameters shared by world render adapters.
//!
//! A world source chooses the values in its `WorldConfig`; render code only
//! consumes this contract and does not branch on a scene name.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HazeSettings {
    pub enabled: bool,
    pub color: [f32; 3],
    pub sun_color: [f32; 3],
    pub glow: f32,
    pub density: f32,
    pub start_distance: f32,
}

impl HazeSettings {
    /// The accepted thinner haze density used by default (decision D5).
    pub const DEFAULT_DENSITY: f32 = 0.0075;
    /// Density from the reference Oil Paint scene, available as a startup option.
    pub const REFERENCE_DENSITY: f32 = 0.0105;

    /// Stable reference profile used by the current painted-world adapter.
    pub const DEFAULT: Self = Self {
        enabled: true,
        color: [0.60, 0.60, 0.67],
        sun_color: [1.0, 0.89, 0.62],
        glow: 0.10,
        density: Self::DEFAULT_DENSITY,
        start_distance: 50.0,
    };

    pub const NONE: Self = Self {
        enabled: false,
        color: [0.0, 0.0, 0.0],
        sun_color: [0.0, 0.0, 0.0],
        glow: 0.0,
        density: 0.0,
        start_distance: 0.0,
    };

    pub const fn effective(self) -> Self {
        if self.enabled { self } else { Self::NONE }
    }
}
