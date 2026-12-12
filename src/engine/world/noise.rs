/// Deterministic Perlin noise adapter matching the reference world's
/// permutation, gradient and interpolation contract.
///
/// The table is generated at compile time so world generation has no mutable
/// global RNG and remains identical across build/update consumers.
pub fn perlin(x: f32, z: f32) -> f32 {
    perlin_f64(f64::from(x), f64::from(z)) as f32
}

/// The reference noise (`noise(x, y)` in `src/world/noise.js`) in double
/// precision. The steps follow the reference one by one, so the samples agree
/// with its golden values to the last bit. The forest's thresholds are decided
/// with these values, which is why the planting does not use the `f32` form.
pub fn perlin_f64(x: f64, z: f64) -> f64 {
    let floor_x = x.floor();
    let floor_z = z.floor();
    let local_x = x - floor_x;
    let local_z = z - floor_z;
    let grid_x = (floor_x as i32 & 255) as usize;
    let grid_z = (floor_z as i32 & 255) as usize;
    let u = fade(local_x);
    let v = fade(local_z);
    let a = PERMUTATION[grid_x] as usize + grid_z;
    let b = PERMUTATION[grid_x + 1] as usize + grid_z;
    let left = lerp(
        gradient(PERMUTATION[a], local_x, local_z),
        gradient(PERMUTATION[b], local_x - 1.0, local_z),
        u,
    );
    let right = lerp(
        gradient(PERMUTATION[a + 1], local_x, local_z - 1.0),
        gradient(PERMUTATION[b + 1], local_x - 1.0, local_z - 1.0),
        u,
    );
    lerp(left, right, v) * 1.4
}

pub fn smoothstep(edge0: f32, edge1: f32, value: f32) -> f32 {
    let t = ((value - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The reference's `sstep` (`src/world/land.js`) in double precision.
pub fn smoothstep_f64(edge0: f64, edge1: f64, value: f64) -> f64 {
    let t = ((value - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn fade(value: f64) -> f64 {
    value * value * value * (value * (value * 6.0 - 15.0) + 10.0)
}

fn gradient(hash: u8, x: f64, z: f64) -> f64 {
    let x = if hash & 1 != 0 { -x } else { x };
    let z = if hash & 2 != 0 { -z } else { z };
    x + z
}

fn lerp(left: f64, right: f64, amount: f64) -> f64 {
    left + (right - left) * amount
}

const fn permutation() -> [u8; 512] {
    let mut base = [0u8; 256];
    let mut index = 0;
    while index < base.len() {
        base[index] = index as u8;
        index += 1;
    }

    let mut state = 20_261_110u32;
    let mut index = 255usize;
    while index > 0 {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let swap = (state % (index as u32 + 1)) as usize;
        let current = base[index];
        base[index] = base[swap];
        base[swap] = current;
        index -= 1;
    }

    let mut table = [0u8; 512];
    let mut index = 0;
    while index < table.len() {
        table[index] = base[index & 255];
        index += 1;
    }
    table
}

const PERMUTATION: [u8; 512] = permutation();

#[cfg(test)]
mod tests {
    use super::{PERMUTATION, perlin, perlin_f64};
    use crate::engine::world::golden::{
        NOISE_SAMPLES, PERMUTATION as REFERENCE_PERMUTATION, grid_point,
    };

    #[test]
    fn reference_noise_is_repeatable_and_bounded() {
        let first = perlin(-12.75, 34.125);
        let second = perlin(-12.75, 34.125);

        assert_eq!(first, second);
        assert!((-1.4..=1.4).contains(&first));
    }

    #[test]
    fn reference_noise_changes_smoothly_inside_a_cell() {
        let first = perlin(3.25, -4.5);
        let nearby = perlin(3.26, -4.49);

        assert!((first - nearby).abs() < 0.1);
    }

    #[test]
    fn permutation_matches_the_reference_table() {
        assert_eq!(PERMUTATION, REFERENCE_PERMUTATION);
    }

    #[test]
    fn noise_matches_the_reference_samples() {
        for (index, expected) in NOISE_SAMPLES.iter().enumerate() {
            let (x, z) = grid_point(index);
            let actual = perlin_f64(x, z);
            assert!(
                (actual - expected).abs() < 1e-12,
                "noise at ({x}, {z}): {actual} != {expected}"
            );
        }
    }
}
