use std::env;

pub const INITIAL_WIDTH: u32 = 960;
pub const INITIAL_HEIGHT: u32 = 640;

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

    pub fn from_args() -> Self {
        let mut args = env::args().skip(1);

        while let Some(argument) = args.next() {
            if argument == "--clear" {
                return match args.next().as_deref() {
                    Some("cool") => Self::COOL,
                    Some("dark") => Self::DARK,
                    _ => Self::WARM,
                };
            }
        }

        Self::WARM
    }
}
