//! Reference-sized tiling RGBA noise sheet used by the procedural floor ring.

const SIZE: usize = 256;
const OCTAVES: [(usize, f32); 4] = [(8, 1.0), (16, 0.5), (32, 0.25), (64, 0.125)];

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct NoiseMip {
    pub size: u32,
    pub rgba: Vec<u8>,
}

pub(crate) fn noise_sheet_mips() -> Vec<NoiseMip> {
    let mut mips = vec![NoiseMip {
        size: SIZE as u32,
        rgba: generate_noise_sheet(),
    }];

    while mips.last().expect("noise sheet has a base mip").size > 1 {
        let previous = mips.last().expect("noise sheet has a base mip");
        mips.push(downsample(previous));
    }

    mips
}

fn generate_noise_sheet() -> Vec<u8> {
    let mut seed = 7_u32;
    let mut data = vec![0_u8; SIZE * SIZE * 4];

    for channel in 0..4 {
        let mut field = vec![0.0_f32; SIZE * SIZE];

        for (cells, amplitude) in OCTAVES {
            let mut lattice = vec![0.0_f32; cells * cells];
            for value in &mut lattice {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                *value = seed as f32 / 4_294_967_296.0;
            }

            for y in 0..SIZE {
                let fy = y as f64 / SIZE as f64 * cells as f64;
                let y0 = fy.floor() as usize;
                let ty = smoothstep(fy - y0 as f64);
                for x in 0..SIZE {
                    let fx = x as f64 / SIZE as f64 * cells as f64;
                    let x0 = fx.floor() as usize;
                    let tx = smoothstep(fx - x0 as f64);
                    let x1 = (x0 + 1) % cells;
                    let y1 = (y0 + 1) % cells;
                    let a = f64::from(lattice[x0 + y0 * cells]);
                    let b = f64::from(lattice[x1 + y0 * cells]);
                    let c = f64::from(lattice[x0 + y1 * cells]);
                    let d = f64::from(lattice[x1 + y1 * cells]);
                    let value = a + (b - a) * tx + (c - a) * ty + (a - b - c + d) * tx * ty;
                    let index = x + y * SIZE;
                    field[index] = (f64::from(field[index]) + f64::from(amplitude) * value) as f32;
                }
            }
        }

        let (minimum, maximum) = field.iter().copied().fold(
            (f32::INFINITY, f32::NEG_INFINITY),
            |(minimum, maximum), value| (minimum.min(value), maximum.max(value)),
        );
        let minimum = f64::from(minimum);
        let span = (f64::from(maximum) - minimum).max(f64::from(f32::EPSILON));
        for (pixel, value) in field.into_iter().enumerate() {
            let normalized = ((f64::from(value) - minimum) / span * 255.0).round() as u8;
            data[pixel * 4 + channel] = normalized;
        }
    }

    data
}

fn downsample(source: &NoiseMip) -> NoiseMip {
    let size = source.size as usize;
    let next_size = (size / 2).max(1);
    let mut rgba = vec![0_u8; next_size * next_size * 4];

    for y in 0..next_size {
        for x in 0..next_size {
            let source_x = x * 2;
            let source_y = y * 2;
            for channel in 0..4 {
                let sum = source.rgba[(source_x + source_y * size) * 4 + channel] as u16
                    + source.rgba[(source_x + 1 + source_y * size) * 4 + channel] as u16
                    + source.rgba[(source_x + (source_y + 1) * size) * 4 + channel] as u16
                    + source.rgba[(source_x + 1 + (source_y + 1) * size) * 4 + channel] as u16;
                rgba[(x + y * next_size) * 4 + channel] = ((sum + 2) / 4) as u8;
            }
        }
    }

    NoiseMip {
        size: next_size as u32,
        rgba,
    }
}

fn smoothstep(value: f64) -> f64 {
    let value = value.clamp(0.0, 1.0);
    value * value * (3.0 - 2.0 * value)
}

#[cfg(test)]
mod tests {
    use super::noise_sheet_mips;

    #[test]
    fn reference_noise_sheet_is_seeded_tiled_rgba_with_a_complete_mip_chain() {
        let first = noise_sheet_mips();
        let second = noise_sheet_mips();
        assert_eq!(first, second);
        assert_eq!(
            first.iter().map(|mip| mip.size).collect::<Vec<_>>(),
            [256, 128, 64, 32, 16, 8, 4, 2, 1]
        );
        assert!(
            first[0]
                .rgba
                .chunks_exact(4)
                .any(|pixel| pixel[0] != pixel[1])
        );
        assert_eq!(first[0].rgba.len(), 256 * 256 * 4);
    }
}
