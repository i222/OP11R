//! The reference's seeded random stream (`rng` in `src/world/noise.js`).
//!
//! The wood is planted and grown by drawing from this stream in the
//! reference's own order, so every tree and mark lands where the reference
//! puts it. The state is exact 32-bit arithmetic, which keeps Node and Rust
//! on the same numbers.

/// Linear congruential generator: `s = (s · 1664525 + 1013904223) mod 2³²`,
/// and each draw is `s / 2³²` in `[0, 1)`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ReferenceRng {
    state: u32,
}

impl ReferenceRng {
    pub(crate) const fn new(seed: u32) -> Self {
        Self { state: seed }
    }

    /// The next draw. The state advances before the value is read, as in the reference.
    pub(crate) fn draw(&mut self) -> f64 {
        self.state = self
            .state
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        f64::from(self.state) / 4_294_967_296.0
    }
}

#[cfg(test)]
mod tests {
    use super::ReferenceRng;
    use crate::worlds::autumn::golden::PLANT_DRAWS;

    #[test]
    fn stream_matches_the_reference_draws() {
        let mut rng = ReferenceRng::new(4_471);
        for (index, expected) in PLANT_DRAWS.iter().enumerate() {
            assert_eq!(rng.draw(), *expected, "draw {index}");
        }
    }
}
