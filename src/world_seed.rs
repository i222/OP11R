/// Stable root seed for all procedural world generation.
///
/// This is deliberately independent from a mutable RNG. A subsystem can
/// derive a value from its domain and item index, so adding an object to one
/// layer does not reshuffle unrelated layers.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct WorldSeed(u64);

impl WorldSeed {
    pub const STAGE1: Self = Self(42);

    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    pub const fn value(self) -> u64 {
        self.0
    }

    /// Reduces a 64-bit world seed to the legacy 32-bit generator input.
    pub const fn as_u32(self) -> u32 {
        (self.0 ^ (self.0 >> 32)) as u32
    }

    pub fn derive(self, domain: SeedDomain) -> Self {
        Self(split_mix_64(self.0 ^ domain.salt()))
    }

    pub fn stream(self, domain: SeedDomain) -> SeedStream {
        SeedStream {
            derived: self.derive(domain),
        }
    }

    /// Returns a deterministic value in the half-open interval `[0, 1)`.
    pub fn sample(self, domain: SeedDomain, index: u64) -> f32 {
        self.stream(domain).sample(index)
    }
}

impl Default for WorldSeed {
    fn default() -> Self {
        Self::STAGE1
    }
}

/// Immutable seed context for one world generation.
///
/// Generation version `1` deliberately preserves the Stage 1 stream values.
/// Future versions derive a separate namespace, so changing a generator
/// version cannot silently reshuffle an older saved/replayed world.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct GenerationContext {
    seed: WorldSeed,
    generation_version: u32,
}

impl GenerationContext {
    pub const fn new(seed: WorldSeed, generation_version: u32) -> Self {
        Self {
            seed,
            generation_version,
        }
    }

    pub const fn seed(self) -> WorldSeed {
        self.seed
    }

    pub const fn generation_version(self) -> u32 {
        self.generation_version
    }

    pub fn derive(self, domain: SeedDomain) -> WorldSeed {
        if self.generation_version <= 1 {
            self.seed.derive(domain)
        } else {
            WorldSeed(split_mix_64(
                self.seed.0 ^ domain.salt() ^ generation_salt(self.generation_version),
            ))
        }
    }

    pub fn stream(self, domain: SeedDomain) -> SeedStream {
        if self.generation_version <= 1 {
            self.seed.stream(domain)
        } else {
            SeedStream {
                derived: self.derive(domain),
            }
        }
    }

    pub fn sample(self, domain: SeedDomain, index: u64) -> f32 {
        if self.generation_version <= 1 {
            self.seed.sample(domain, index)
        } else {
            self.stream(domain).sample(index)
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct SeedStream {
    derived: WorldSeed,
}

impl SeedStream {
    /// Samples a stable value without sharing mutable state with other layers.
    pub fn sample(self, index: u64) -> f32 {
        let value = split_mix_64(
            self.derived
                .0
                .wrapping_add(index.wrapping_mul(0x9E37_79B9_7F4A_7C15)),
        );
        (value as f64 / (u64::MAX as f64 + 1.0)) as f32
    }

    /// Compatibility value for legacy 32-bit placement helpers.
    pub const fn legacy_u32(self) -> u32 {
        self.derived.as_u32()
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[repr(u64)]
pub enum SeedDomain {
    Terrain = 0x0054_4552_5241_494E,
    Forest = 0x0000_464F_5245_5354,
    Floor = 0x0000_0046_4C4F_4F52,
    Effects = 0x0045_4646_4543_5453,
    Physics = 0x0050_4859_5349_4353,
}

impl SeedDomain {
    pub const fn all() -> [Self; 5] {
        [
            Self::Terrain,
            Self::Forest,
            Self::Floor,
            Self::Effects,
            Self::Physics,
        ]
    }

    const fn salt(self) -> u64 {
        self as u64
    }
}

fn split_mix_64(mut state: u64) -> u64 {
    state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut value = state;
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

fn generation_salt(generation_version: u32) -> u64 {
    u64::from(generation_version.saturating_sub(1)).wrapping_mul(0xD6E8_FEB8_6659_FD93)
}

/// Preserves the Stage 1 32-bit placement mix while generators migrate to
/// `WorldSeed` domains. Keeping it here prevents each content layer from
/// carrying a subtly different copy of the same mixer.
pub(crate) fn legacy_mix(mut state: u32) -> f32 {
    state ^= state >> 16;
    state = state.wrapping_mul(0x7FEB_352D);
    state ^= state >> 15;
    state = state.wrapping_mul(0x846C_A68B);
    state ^= state >> 16;
    state as f32 / u32::MAX as f32
}

#[cfg(test)]
mod tests {
    use super::{GenerationContext, SeedDomain, WorldSeed};

    #[test]
    fn same_seed_and_domain_are_repeatable() {
        let seed = WorldSeed::STAGE1;

        assert_eq!(
            seed.derive(SeedDomain::Terrain),
            seed.derive(SeedDomain::Terrain)
        );
        assert_eq!(
            seed.sample(SeedDomain::Forest, 17),
            seed.sample(SeedDomain::Forest, 17)
        );
        assert_eq!(
            seed.stream(SeedDomain::Forest).sample(17),
            seed.sample(SeedDomain::Forest, 17)
        );
    }

    #[test]
    fn domains_and_indices_are_independent() {
        let seed = WorldSeed::STAGE1;

        assert_ne!(
            seed.derive(SeedDomain::Terrain),
            seed.derive(SeedDomain::Forest)
        );
        assert_ne!(
            seed.sample(SeedDomain::Floor, 3),
            seed.sample(SeedDomain::Floor, 4)
        );
    }

    #[test]
    fn samples_are_in_the_expected_range() {
        let seed = WorldSeed::new(2026);

        for index in [0, 1, 2, 10, u64::MAX] {
            let value = seed.sample(SeedDomain::Effects, index);
            assert!((0.0..1.0).contains(&value));
        }
    }

    #[test]
    fn stage1_generation_context_preserves_legacy_streams() {
        let seed = WorldSeed::STAGE1;
        let context = GenerationContext::new(seed, 1);

        assert_eq!(
            context.stream(SeedDomain::Terrain),
            seed.stream(SeedDomain::Terrain)
        );
        assert_eq!(
            context.sample(SeedDomain::Forest, 17),
            seed.sample(SeedDomain::Forest, 17)
        );
    }

    #[test]
    fn generation_version_namespaces_streams() {
        let seed = WorldSeed::STAGE1;
        let version_one = GenerationContext::new(seed, 1);
        let version_two = GenerationContext::new(seed, 2);

        assert_ne!(
            version_one.derive(SeedDomain::Terrain),
            version_two.derive(SeedDomain::Terrain)
        );
    }
}
