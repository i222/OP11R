//! The brush-noise sheet the reference paints grain with (`noiseSheet` in `oilpaint/common.js`).
//!
//! Four unrelated smooth noises share one tiling texture, one per channel. A painted surface reads it at its bind
//! coordinates, so the grain stays on the surface as the figure moves.

/// Edge length of the sheet, in texels.
pub(crate) const GRAIN_SIZE: usize = 256;
/// The reference's seed for the sheet.
pub(crate) const GRAIN_SEED: u32 = 7;

/// Value-noise octaves as (lattice cells, amplitude), from coarse to fine.
const OCTAVES: [(usize, f64); 4] = [(8, 1.0), (16, 0.5), (32, 0.25), (64, 0.125)];

/// The sheet as RGBA8 texels, row-major, `size * size * 4` bytes long.
///
/// The arithmetic mirrors the reference's: lattices and accumulated fields are stored as 32-bit floats, and each
/// channel is stretched to the full byte range.
pub(crate) fn grain_sheet(size: usize, seed: u32) -> Vec<u8> {
    let mut state = seed;
    let mut next = move || {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        f64::from(state) / 4_294_967_296.0
    };
    let mut data = vec![0u8; size * size * 4];
    for channel in 0..4 {
        let mut field = vec![0.0f32; size * size];
        for (cells, amplitude) in OCTAVES {
            let lattice: Vec<f32> = (0..cells * cells).map(|_| next() as f32).collect();
            for y in 0..size {
                for x in 0..size {
                    let fx = (x as f64 / size as f64) * cells as f64;
                    let fy = (y as f64 / size as f64) * cells as f64;
                    let x0 = fx.floor();
                    let y0 = fy.floor();
                    let mut tx = fx - x0;
                    let mut ty = fy - y0;
                    tx = tx * tx * (3.0 - 2.0 * tx);
                    ty = ty * ty * (3.0 - 2.0 * ty);
                    let (x0, y0) = (x0 as usize, y0 as usize);
                    let at = |column: usize, row: usize| {
                        f64::from(lattice[(column % cells) + (row % cells) * cells])
                    };
                    let a = at(x0, y0);
                    let b = at(x0 + 1, y0);
                    let c = at(x0, y0 + 1);
                    let d = at(x0 + 1, y0 + 1);
                    let index = x + y * size;
                    field[index] = (f64::from(field[index])
                        + amplitude * (a + (b - a) * tx + (c - a) * ty + (a - b - c + d) * tx * ty))
                        as f32;
                }
            }
        }
        let mut low = f64::INFINITY;
        let mut high = f64::NEG_INFINITY;
        for &value in &field {
            low = low.min(f64::from(value));
            high = high.max(f64::from(value));
        }
        for (index, &value) in field.iter().enumerate() {
            let stretched = (f64::from(value) - low) / (high - low);
            data[index * 4 + channel] = (stretched * 255.0).round() as u8;
        }
    }
    data
}

/// Halves an RGBA8 sheet by averaging each 2×2 block, for the texture's mip chain.
pub(crate) fn halve(size: usize, texels: &[u8]) -> Vec<u8> {
    let half = size / 2;
    let mut out = vec![0u8; half * half * 4];
    for y in 0..half {
        for x in 0..half {
            for channel in 0..4 {
                let sample = |dx: usize, dy: usize| {
                    u32::from(texels[((2 * x + dx) + (2 * y + dy) * size) * 4 + channel])
                };
                let sum = sample(0, 0) + sample(1, 0) + sample(0, 1) + sample(1, 1);
                out[(x + y * half) * 4 + channel] = ((sum + 2) / 4) as u8;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{GRAIN_SEED, GRAIN_SIZE, grain_sheet, halve};

    fn texel(sheet: &[u8], x: usize, y: usize) -> [u8; 4] {
        let at = (x + y * GRAIN_SIZE) * 4;
        [sheet[at], sheet[at + 1], sheet[at + 2], sheet[at + 3]]
    }

    #[test]
    fn sheet_matches_texels_evaluated_from_the_reference_code() {
        // Evaluated with the reference's noiseSheet(256, 7), in Node.
        let sheet = grain_sheet(GRAIN_SIZE, GRAIN_SEED);
        assert_eq!(texel(&sheet, 0, 0), [107, 157, 186, 44]);
        assert_eq!(texel(&sheet, 1, 0), [107, 157, 186, 45]);
        assert_eq!(texel(&sheet, 17, 93), [126, 122, 165, 121]);
        assert_eq!(texel(&sheet, 255, 255), [105, 160, 188, 47]);
        assert_eq!(texel(&sheet, 128, 3), [80, 55, 74, 172]);
        let red_total: u64 = sheet.chunks_exact(4).map(|t| u64::from(t[0])).sum();
        assert_eq!(red_total, 8_984_444);
    }

    #[test]
    fn each_channel_is_stretched_to_the_full_byte_range() {
        let sheet = grain_sheet(GRAIN_SIZE, GRAIN_SEED);
        assert_eq!(sheet.len(), GRAIN_SIZE * GRAIN_SIZE * 4);
        for channel in 0..4 {
            let values = sheet.chunks_exact(4).map(|t| t[channel]);
            assert_eq!(values.clone().min(), Some(0), "channel {channel}");
            assert_eq!(values.max(), Some(255), "channel {channel}");
        }
    }

    #[test]
    fn halving_averages_each_two_by_two_block_and_rounds_to_nearest() {
        // Four texels: red 0, 2, 0, 0 (sum 2 -> 1), green 4, 6, 0, 0 (sum 10 -> 3), blue 8, 10, 0, 0 (18 -> 5),
        // alpha 12, 14, 0, 0 (26 -> 7).
        let texels = [0u8, 4, 8, 12, 2, 6, 10, 14, 0, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(halve(2, &texels), vec![1, 3, 5, 7]);
    }
}
