use crate::world_noise;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PathProfile {
    /// The exact Stage 1 compatibility path.
    LegacySinusoid,
    /// The Autumn path shape authored by the reference world.
    ReferenceSpline,
}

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
    pub const AUTUMN: Self = Self {
        enabled: true,
        color: [0.60, 0.60, 0.67],
        sun_color: [1.0, 0.89, 0.62],
        glow: 0.10,
        density: 0.0075,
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorldConfig {
    /// Half-size of the terrain/render field. This is deliberately larger
    /// than the authored Stage 1 content area.
    pub terrain_extent: f32,
    /// Number of cells used by the terrain mesh and Rapier terrain collider.
    pub terrain_cells: usize,
    /// Exact square resolution of the shared CPU/GPU surface raster.
    pub surface_resolution: u32,
    /// Half-size used by finite static content generators. Keeping this
    /// separate from the terrain field avoids making the expanded world
    /// visually sparse while population is still being migrated.
    pub content_extent: f32,
    /// Multiplier for static painterly dab budgets.
    pub dab_density: f32,
    /// Multiplier for finite floor/undergrowth dab budgets. This is
    /// independent from tree/path detail because near-camera ring layers can
    /// progressively replace the static floor coverage.
    pub floor_density: f32,
    /// Multiplier for generated forest population density.
    pub forest_density: f32,
    /// Half-size of the player/physics play area. The terrain continues
    /// beyond this value so the camera never reveals a hard world edge.
    pub physics_extent: f32,
    pub path_start_z: f32,
    pub path_end_z: f32,
    pub path_width: f32,
    pub path_profile: PathProfile,
    /// Scene-owned aerial perspective. Renderers consume the same contract
    /// for terrain, geometry, dabs and sky; scenes such as Night can disable
    /// it without branching inside those renderers.
    pub haze: HazeSettings,
    pub player_start_z: f32,
    pub clearing_x: f32,
    pub clearing_z: f32,
    pub clearing_radius: f32,
}

/// Convert a full-quality deterministic budget into a quality-specific
/// budget. Keeping this policy in one place prevents individual generators
/// from applying different rounding or allocating the full vector first.
pub fn scaled_budget(base: usize, density: f32) -> usize {
    ((base as f32 * density.clamp(0.05, 1.0)).round() as usize).max(1)
}

impl WorldConfig {
    /// Returns the path center used by this scene definition.
    pub fn path_center_x(self, z: f32) -> f32 {
        match self.path_profile {
            PathProfile::LegacySinusoid => -2.0 + (z * 0.16).sin() * 1.1,
            PathProfile::ReferenceSpline => reference_path_center_x(z),
        }
    }

    pub fn way_distance(self, x: f32, z: f32) -> f32 {
        match self.path_profile {
            PathProfile::LegacySinusoid => (x - self.path_center_x(z)).abs(),
            PathProfile::ReferenceSpline => reference_way_distance(x, z),
        }
    }

    /// Distance from a point to the broad forest corridor used by the
    /// reference Autumn population. This is intentionally separate from
    /// `way_distance`: the former selects forest density/LOD, while the
    /// latter excludes trees from the walkable path itself.
    pub fn forest_corridor_distance(self, x: f32, z: f32) -> f32 {
        if self.path_profile == PathProfile::LegacySinusoid {
            return (x * x + (z + 8.0).powi(2)).sqrt();
        }

        let outside_x = (x.abs() - 10.0).max(0.0);
        let outside_z = ((z + 8.0).abs() - 100.0).max(0.0);
        outside_x.hypot(outside_z)
    }

    pub fn path_amount(self, x: f32, z: f32) -> f32 {
        let distance = self.way_distance(x, z);
        match self.path_profile {
            PathProfile::LegacySinusoid => {
                (1.0 - distance / (self.path_width * 1.5)).clamp(0.0, 1.0)
            }
            PathProfile::ReferenceSpline => {
                let ragged = self.map_noise(x * 0.9, z * 0.9) * 0.35
                    + self.map_noise(x * 0.23, z * 0.23) * 0.5;
                1.0 - smoothstep(0.75, 1.9, distance + ragged)
            }
        }
    }

    pub fn clearing_amount(self, x: f32, z: f32) -> f32 {
        let distance = ((x - self.clearing_x).powi(2) + (z - self.clearing_z).powi(2)).sqrt()
            + self.map_noise(x * 0.11, z * 0.11) * 3.5;
        let inner = self.clearing_radius * 0.72;
        let outer = self.clearing_radius * 1.22;
        let t = ((distance - inner) / (outer - inner)).clamp(0.0, 1.0);
        1.0 - t
    }

    pub fn moss_amount(self, x: f32, z: f32) -> f32 {
        (0.5 + 0.6 * self.map_noise(x / 17.0 + 9.0, z / 17.0)
            + 0.3 * self.map_noise(x / 5.0, z / 5.0 + 4.0))
        .clamp(0.0, 1.0)
    }

    fn map_noise(self, x: f32, z: f32) -> f32 {
        match self.path_profile {
            PathProfile::LegacySinusoid => legacy_noise(x, z),
            PathProfile::ReferenceSpline => world_noise::perlin(x, z),
        }
    }
}

fn legacy_noise(x: f32, z: f32) -> f32 {
    let x0 = x.floor();
    let z0 = z.floor();
    let tx = x - x0;
    let tz = z - z0;
    let u = fade(tx);
    let v = fade(tz);
    let x0 = x0 as i32;
    let z0 = z0 as i32;
    let a = gradient(x0, z0, tx, tz);
    let b = gradient(x0 + 1, z0, tx - 1.0, tz);
    let c = gradient(x0, z0 + 1, tx, tz - 1.0);
    let d = gradient(x0 + 1, z0 + 1, tx - 1.0, tz - 1.0);
    let ab = a + (b - a) * u;
    let cd = c + (d - c) * u;
    (ab + (cd - ab) * v) * 1.4
}

fn fade(value: f32) -> f32 {
    value * value * value * (value * (value * 6.0 - 15.0) + 10.0)
}

fn gradient(x: i32, z: i32, dx: f32, dz: f32) -> f32 {
    let mut hash = (x as u32).wrapping_mul(0x045D_9F3B);
    hash ^= (z as u32).wrapping_mul(0x27D4_EB2D);
    hash ^= hash >> 16;
    match hash & 3 {
        0 => dx + dz,
        1 => -dx + dz,
        2 => dx - dz,
        _ => -dx - dz,
    }
}

#[derive(Clone, Copy)]
struct PathPoint {
    x: f32,
    z: f32,
}

const REFERENCE_WAY: [PathPoint; 9] = [
    PathPoint { x: 2.0, z: 96.0 },
    PathPoint { x: 0.0, z: 80.0 },
    PathPoint { x: -7.0, z: 56.0 },
    PathPoint { x: 3.0, z: 32.0 },
    PathPoint { x: 10.0, z: 6.0 },
    PathPoint { x: 3.0, z: -20.0 },
    PathPoint { x: -5.0, z: -44.0 },
    PathPoint { x: 4.0, z: -68.0 },
    PathPoint { x: 10.0, z: -90.0 },
];

fn reference_path_center_x(z: f32) -> f32 {
    let z = z.clamp(REFERENCE_WAY[REFERENCE_WAY.len() - 1].z, REFERENCE_WAY[0].z);
    for index in 0..REFERENCE_WAY.len() - 1 {
        let p1 = REFERENCE_WAY[index];
        let p2 = REFERENCE_WAY[index + 1];
        if z <= p1.z && z >= p2.z {
            let p0 = if index == 0 {
                p1
            } else {
                REFERENCE_WAY[index - 1]
            };
            let p3 = if index + 2 >= REFERENCE_WAY.len() {
                p2
            } else {
                REFERENCE_WAY[index + 2]
            };
            let t = (z - p1.z) / (p2.z - p1.z);
            return catmull_rom(p0.x, p1.x, p2.x, p3.x, t);
        }
    }
    REFERENCE_WAY[0].x
}

fn reference_way_distance(x: f32, z: f32) -> f32 {
    // The reference samples a Catmull-Rom path densely and measures distance
    // to those samples. The local tangent approximation keeps the same
    // surface contract without scanning hundreds of spline samples for every
    // one-million-texel raster build.
    let first = REFERENCE_WAY[0];
    let last = REFERENCE_WAY[REFERENCE_WAY.len() - 1];
    if z > first.z {
        return ((x - first.x).powi(2) + (z - first.z).powi(2)).sqrt();
    }
    if z < last.z {
        return ((x - last.x).powi(2) + (z - last.z).powi(2)).sqrt();
    }
    let center = reference_path_center_x(z);
    let sample = 0.25;
    let tangent_x = (reference_path_center_x(z + sample) - reference_path_center_x(z - sample))
        / (sample * 2.0);
    (x - center).abs() / (1.0 + tangent_x * tangent_x).sqrt()
}

fn catmull_rom(a: f32, b: f32, c: f32, d: f32, t: f32) -> f32 {
    0.5 * (2.0 * b
        + (-a + c) * t
        + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t
        + (-a + 3.0 * b - 3.0 * c + d) * t * t * t)
}

fn smoothstep(edge0: f32, edge1: f32, value: f32) -> f32 {
    let t = ((value - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub const WORLD_CONFIG: WorldConfig = WorldConfig {
    terrain_extent: 48.0,
    terrain_cells: 72,
    surface_resolution: 289,
    content_extent: 48.0,
    dab_density: 1.0,
    floor_density: 1.0,
    forest_density: 1.0,
    physics_extent: 47.2,
    path_start_z: -47.0,
    path_end_z: 47.0,
    path_width: 2.4,
    path_profile: PathProfile::LegacySinusoid,
    haze: HazeSettings::AUTUMN,
    player_start_z: -24.0,
    clearing_x: 12.0,
    clearing_z: -34.0,
    clearing_radius: 12.0,
};

/// Stage 2 Autumn scale, matching the reference land map contract:
/// `EXTENT=256` and `LAND_RES=1025`.
///
/// The authored content extent intentionally remains at the Stage 1 scale
/// until the Autumn population/content slice is migrated. The terrain,
/// raster, camera and physics bounds already have the larger world contract.
pub const AUTUMN_WORLD_CONFIG: WorldConfig = WorldConfig {
    terrain_extent: 256.0,
    terrain_cells: 256,
    surface_resolution: 1025,
    content_extent: 150.0,
    dab_density: 1.0,
    floor_density: 1.0,
    forest_density: 1.0,
    physics_extent: 192.0,
    path_start_z: -90.0,
    path_end_z: 96.0,
    path_width: 2.4,
    path_profile: PathProfile::ReferenceSpline,
    haze: HazeSettings::AUTUMN,
    player_start_z: -24.0,
    clearing_x: 11.0,
    clearing_z: -96.0,
    clearing_radius: 21.0,
};

#[cfg(test)]
mod tests {
    use super::{AUTUMN_WORLD_CONFIG, PathProfile, WORLD_CONFIG};

    #[test]
    fn stage1_keeps_the_legacy_path_profile() {
        assert_eq!(WORLD_CONFIG.path_profile, PathProfile::LegacySinusoid);
        assert!((WORLD_CONFIG.path_center_x(0.0) + 2.0).abs() < 0.000_001);
    }

    #[test]
    fn reference_path_hits_authored_endpoints_and_has_zero_center_distance() {
        assert_eq!(
            AUTUMN_WORLD_CONFIG.path_profile,
            PathProfile::ReferenceSpline
        );
        assert!((AUTUMN_WORLD_CONFIG.path_center_x(96.0) - 2.0).abs() < 0.000_001);
        assert!((AUTUMN_WORLD_CONFIG.path_center_x(-90.0) - 10.0).abs() < 0.000_001);
        let center = AUTUMN_WORLD_CONFIG.path_center_x(32.0);
        assert!(AUTUMN_WORLD_CONFIG.way_distance(center, 32.0) < 0.000_001);
        assert!(AUTUMN_WORLD_CONFIG.path_amount(center, 32.0) > 0.2);
        assert!(AUTUMN_WORLD_CONFIG.way_distance(2.0, 110.0) > 10.0);
    }

    #[test]
    fn reference_path_distance_is_euclidean_to_the_way() {
        let config = AUTUMN_WORLD_CONFIG;
        let center = config.path_center_x(32.0);

        assert!(config.way_distance(center + 2.0, 32.0) > 1.0);
        assert!(config.way_distance(center, 32.0) < config.way_distance(center + 2.0, 32.0));
    }
}
