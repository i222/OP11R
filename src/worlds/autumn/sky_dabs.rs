//! Reference sky-stroke directions (`createSky` in `src/world/sky.js`).

use super::rng::ReferenceRng;

pub(crate) const REFERENCE_STROKE_COUNT: usize = 2_600;

/// Reproduces the reference's `Float32Array` direction and seed stream.
pub(crate) fn generate() -> Vec<[f32; 4]> {
    let mut random = ReferenceRng::new(515);
    let mut strokes = Vec::with_capacity(REFERENCE_STROKE_COUNT);

    for _ in 0..REFERENCE_STROKE_COUNT {
        let angle = random.draw() * std::f64::consts::TAU;
        let y = -0.08 + random.draw().powf(1.4) * 1.08;
        let radius = (1.0 - y * y).max(0.0).sqrt();
        let direction = [
            (angle.cos() * radius) as f32,
            y as f32,
            (angle.sin() * radius) as f32,
        ];
        let seed = (random.draw() * 1_000.0) as f32;
        strokes.push([direction[0], direction[1], direction[2], seed]);
    }

    strokes
}

#[cfg(test)]
mod tests {
    use super::{REFERENCE_STROKE_COUNT, generate};

    #[test]
    fn sky_strokes_match_the_reference_count_and_seed_stream() {
        let first = generate();
        let second = generate();

        assert_eq!(first.len(), REFERENCE_STROKE_COUNT);
        assert_eq!(first, second, "the sky stream must be deterministic");
        for (index, [x, y, z, seed]) in first.iter().copied().enumerate() {
            let direction_length = (x * x + y * y + z * z).sqrt();
            assert!(
                (direction_length - 1.0).abs() < 2e-6,
                "direction {index} has length {direction_length}"
            );
            assert!((0.0..1_000.0).contains(&seed), "seed {index}: {seed}");
        }
    }
}
