//! Engine-owned painterly brush atlas generation.

pub const BRUSH_COLS: usize = 4;
pub const BRUSH_ROWS: usize = 2;
pub const CELL_WIDTH: usize = 128;
pub const CELL_HEIGHT: usize = 256;
pub const BRUSH_WIDTH: usize = BRUSH_COLS * CELL_WIDTH;
pub const BRUSH_HEIGHT: usize = BRUSH_ROWS * CELL_HEIGHT;

#[derive(Clone, Copy, Debug)]
pub enum BrushChannel {
    Color,
    Height,
    Coverage,
    Streak,
}

impl BrushChannel {
    pub const ALL: [Self; 4] = [Self::Color, Self::Height, Self::Coverage, Self::Streak];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Color => "RGB",
            Self::Height => "height",
            Self::Coverage => "coverage",
            Self::Streak => "streak",
        }
    }

    const fn component(self) -> usize {
        match self {
            Self::Color => 0,
            Self::Height => 0,
            Self::Coverage => 1,
            Self::Streak => 2,
        }
    }
}

pub struct BrushSheet {
    data: Vec<u8>,
}

impl BrushSheet {
    pub fn generate() -> Self {
        let mut data = vec![0_u8; BRUSH_WIDTH * BRUSH_HEIGHT * 4];
        let kinds = [0_u32, 0, 0, 2, 1, 1, 0, 2];

        for (cell, kind) in kinds.iter().copied().enumerate() {
            let cell_x = cell % BRUSH_COLS;
            let cell_y = cell / BRUSH_COLS;

            for y in 0..CELL_HEIGHT {
                for x in 0..CELL_WIDTH {
                    let u = ((x as f32 + 0.5) / CELL_WIDTH as f32) * 2.0 - 1.0;
                    let v = (y as f32 + 0.5) / CELL_HEIGHT as f32;
                    let margin = 0.9;
                    let (height, coverage, streak) =
                        if u.abs() > margin || !(0.04..=0.96).contains(&v) {
                            (0.0, 0.0, 0.5)
                        } else {
                            mark(u / margin, (v - 0.04) / 0.92, cell as f32 * 7.0 + 1.0, kind)
                        };
                    let offset =
                        ((cell_x * CELL_WIDTH + x) + (cell_y * CELL_HEIGHT + y) * BRUSH_WIDTH) * 4;
                    data[offset] = (height.clamp(0.0, 1.0) * 255.0).round() as u8;
                    data[offset + 1] = (coverage.clamp(0.0, 1.0) * 255.0).round() as u8;
                    data[offset + 2] = (streak.clamp(0.0, 1.0) * 255.0).round() as u8;
                    data[offset + 3] = 255;
                }
            }
        }

        Self { data }
    }

    pub const fn width(&self) -> usize {
        BRUSH_WIDTH
    }

    pub const fn height(&self) -> usize {
        BRUSH_HEIGHT
    }

    pub fn rgba(&self) -> &[u8] {
        &self.data
    }

    pub fn debug_rgba(&self, channel: BrushChannel) -> Vec<u8> {
        let component = channel.component();
        let mut output = vec![0_u8; self.data.len()];

        let (data_chunks, _) = self.data.as_chunks::<4>();
        let (output_chunks, _) = output.as_chunks_mut::<4>();
        for (source, target) in data_chunks.iter().zip(output_chunks.iter_mut()) {
            let value = if matches!(channel, BrushChannel::Color) {
                source
            } else {
                let scalar = source[component];
                &[scalar, scalar, scalar, 255]
            };
            target.copy_from_slice(value);
        }

        output
    }
}

fn mark(u: f32, v: f32, seed: f32, kind: u32) -> (f32, f32, f32) {
    let bend = if kind == 2 {
        if (seed % 2.0) != 0.0 { 0.34 } else { -0.34 }
    } else {
        (hash(seed * 3.1) - 0.5) * 0.12
    };
    let ub = u - bend * (4.0 * (v - 0.5).powi(2) - 0.5);
    let wob = (n1(v * 5.0, seed + 3.0) - 0.5) * 0.1;
    let a = (ub + wob).abs();

    if kind == 1 {
        let radius = (ub / 0.66).hypot((v - 0.5) / 0.44);
        let edge = 1.0 + (n1((v - 0.5).atan2(ub) * 2.2 + 9.0, seed) - 0.5) * 0.34;
        let inside = 1.0 - smooth_step(edge - 0.16, edge, radius);
        let bristle = n1(ub * 11.0, seed + 11.0);
        let dry = smooth_step(0.55, 1.0, radius) * 0.9;
        let alpha = inside * if bristle > dry * 0.8 { 1.0 } else { 0.25 };
        let ridge = n1(ub * 13.0 + n1(v * 3.0, seed) * 1.5, seed + 31.0);
        let height = alpha
            * (0.4
                + 0.22 * ridge * n1(ub * 9.0, seed + 5.0)
                + 0.3 * smooth_step(0.45, 0.95, radius)
                + 0.12 * n2(ub * 4.0, v * 6.0, seed));
        return (height, alpha, n2(ub * 3.2, v * 1.3, seed + 20.0));
    }

    let half = 0.6
        * (0.8 + 0.2 * (std::f32::consts::PI * (v * 1.15).min(1.0)).sin())
        * (1.0 + (n1(v * 7.0, seed + 1.0) - 0.5) * 0.1);
    let start = 0.05 + 0.05 * n1(ub * 5.0, seed + 2.0);
    let end = 0.95 - 0.3 * n1(ub * 4.5 + 2.0, seed + 4.0) - 0.06 * n1(ub * 19.0, seed + 6.0);
    let side = 1.0 - smooth_step(half - 0.07, half, a);
    let head = smooth_step(start, start + 0.035, v);
    let tail = 1.0 - smooth_step(end - 0.02, end + 0.015, v);
    let dryness = smooth_step(end - 0.2, end, v);
    let bristle = n1(ub * 13.0, seed + 8.0) * 0.7 + n1(ub * 31.0, seed + 9.0) * 0.3;
    let gap = if 1.0 - smooth_step(dryness * 0.55 - 0.08, dryness * 0.55, bristle) < 0.5 {
        1.0
    } else {
        0.0
    };
    let alpha = side * head * tail * gap;
    let furrow = n1(ub * 12.0 + n1(v * 2.5, seed + 12.0) * 1.2, seed + 33.0) * 0.7
        + n1(ub * 29.0, seed + 34.0) * 0.3;
    let load = 1.0 - 0.55 * smooth_step(0.1, 0.9, v);
    let squeezed = smooth_step(half - 0.3, half - 0.06, a);
    let height = alpha
        * (0.3
            + 0.22 * furrow * (0.5 + 0.5 * n1(ub * 11.0, seed + 13.0))
            + 0.3 * squeezed
            + 0.25 * load * (1.0 - smooth_step(start, start + 0.25, v))
            + 0.1 * n2(ub * 3.0, v * 7.0, seed + 14.0));

    (height.min(1.0), alpha, n2(ub * 3.4, v * 1.1, seed + 20.0))
}

fn hash(value: f32) -> f32 {
    let sine = (value * 127.1 + 311.7).sin() * 43_758.547;
    sine - sine.floor()
}

fn smooth(value: f32) -> f32 {
    value * value * (3.0 - 2.0 * value)
}

fn smooth_step(start: f32, end: f32, value: f32) -> f32 {
    smooth(((value - start) / (end - start)).clamp(0.0, 1.0))
}

fn n1(value: f32, seed: f32) -> f32 {
    let integer = value.floor();
    let fraction = smooth(value - integer);
    hash(integer + seed * 57.3) * (1.0 - fraction) + hash(integer + 1.0 + seed * 57.3) * fraction
}

fn n2(x: f32, y: f32, seed: f32) -> f32 {
    let integer_x = x.floor();
    let integer_y = y.floor();
    let fraction_x = smooth(x - integer_x);
    let fraction_y = smooth(y - integer_y);
    let lattice = |a: f32, b: f32| hash(a * 1.31 + b * 91.7 + seed * 13.9);
    let lower = lattice(integer_x, integer_y) * (1.0 - fraction_x)
        + lattice(integer_x + 1.0, integer_y) * fraction_x;
    let upper = lattice(integer_x, integer_y + 1.0) * (1.0 - fraction_x)
        + lattice(integer_x + 1.0, integer_y + 1.0) * fraction_x;
    lower * (1.0 - fraction_y) + upper * fraction_y
}
