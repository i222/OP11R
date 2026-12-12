use super::noise as world_noise;
pub(crate) use crate::engine::contracts::HazeSettings;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PathProfile {
    /// The exact Stage 1 compatibility path.
    LegacySinusoid,
    /// The Autumn path shape authored by the reference world.
    ReferenceSpline,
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
    /// Half-size used by the finite static content generators (foliage,
    /// flowers, undergrowth). Keeping this separate from the terrain field
    /// avoids making the expanded world visually sparse.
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
    /// Authored start x. `None` centres the start on the way at `player_start_z`.
    pub player_start_x: Option<f32>,
    /// Heading at spawn and after a respawn, in radians: 0 faces +z and π faces −z.
    pub player_start_heading: f32,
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

    /// Distance to the way, for the terrain and the path. The reference
    /// (`src/world/land.js`) measures it only near the start and the clearing
    /// and uses 99 m elsewhere; the same gate keeps these maps identical.
    pub fn way_distance(self, x: f32, z: f32) -> f32 {
        match self.path_profile {
            PathProfile::LegacySinusoid => (x - self.path_center_x(z)).abs(),
            PathProfile::ReferenceSpline => {
                self.terrain_way_distance(f64::from(x), f64::from(z)) as f32
            }
        }
    }

    /// `way_distance` in double precision. The reference's ground height is built from this value,
    /// so it keeps its precision until the height is stored.
    pub(crate) fn terrain_way_distance(self, x: f64, z: f64) -> f64 {
        match self.path_profile {
            PathProfile::LegacySinusoid => f64::from(self.way_distance(x as f32, z as f32)),
            PathProfile::ReferenceSpline => {
                if reference_land_is_near_the_way(x, z) {
                    reference_way_distance(x, z)
                } else {
                    f64::from(REFERENCE_FAR_WAY_DISTANCE)
                }
            }
        }
    }

    /// The distance to the way, measured everywhere in double precision. The
    /// forest and its colliders use this: the reference decides membership
    /// with `wayDist` at every planted point, not only near the way.
    pub fn forest_way_distance(self, x: f64, z: f64) -> f64 {
        match self.path_profile {
            PathProfile::LegacySinusoid => f64::from(self.way_distance(x as f32, z as f32)),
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
        match self.path_profile {
            PathProfile::LegacySinusoid => {
                let distance = ((x - self.clearing_x).powi(2) + (z - self.clearing_z).powi(2))
                    .sqrt()
                    + self.map_noise(x * 0.11, z * 0.11) * 3.5;
                let inner = self.clearing_radius * 0.72;
                let outer = self.clearing_radius * 1.22;
                let t = ((distance - inner) / (outer - inner)).clamp(0.0, 1.0);
                1.0 - t
            }
            PathProfile::ReferenceSpline => self.clearing_at(f64::from(x), f64::from(z)) as f32,
        }
    }

    /// `clearingAt` of the reference (`src/world/land.js`) in double
    /// precision: 1 inside the clearing, falling to 0 at its edge. Only the
    /// Autumn profile uses it.
    pub fn clearing_at(self, x: f64, z: f64) -> f64 {
        let radius = f64::from(self.clearing_radius);
        let distance = (x - f64::from(self.clearing_x)).hypot(z - f64::from(self.clearing_z))
            + world_noise::perlin_f64(x * 0.11, z * 0.11) * 3.5;
        1.0 - ((distance - radius * 0.72) / (radius * 0.5)).clamp(0.0, 1.0)
    }

    pub fn moss_amount(self, x: f32, z: f32) -> f32 {
        (0.5 + 0.6 * self.map_noise(x / 17.0 + 9.0, z / 17.0)
            + 0.3 * self.map_noise(x / 5.0, z / 5.0 + 4.0))
        .clamp(0.0, 1.0)
    }

    fn map_noise(self, x: f32, z: f32) -> f32 {
        match self.path_profile {
            PathProfile::LegacySinusoid => legacy_noise(x, z),
            PathProfile::ReferenceSpline => super::noise::perlin(x, z),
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

/// Metres that the reference reports beyond the near land (`src/world/land.js`).
const REFERENCE_FAR_WAY_DISTANCE: f32 = 99.0;

/// The reference measures the way only near the start and the clearing
/// (`near` in `src/world/land.js`).
fn reference_land_is_near_the_way(x: f64, z: f64) -> bool {
    x.abs() < 60.0 && z > -130.0 && z < 110.0
}

/// Samples per segment of the reference way (`waySamples` in `src/world/land.js`).
const REFERENCE_SAMPLES_PER_SEGMENT: usize = 24;
const REFERENCE_WAY_SAMPLE_COUNT: usize =
    (REFERENCE_WAY.len() - 1) * REFERENCE_SAMPLES_PER_SEGMENT + 1;

/// The reference way as the polyline that its distance is measured against,
/// computed at compile time with the same Catmull-Rom steps as `waySamples`.
const REFERENCE_WAY_SAMPLES: [[f64; 2]; REFERENCE_WAY_SAMPLE_COUNT] = reference_way_samples();

const fn reference_way_point(index: isize) -> [f64; 2] {
    let last = REFERENCE_WAY.len() as isize - 1;
    let clamped = (if index < 0 {
        0
    } else if index > last {
        last
    } else {
        index
    }) as usize;
    [
        REFERENCE_WAY[clamped].x as f64,
        REFERENCE_WAY[clamped].z as f64,
    ]
}

const fn reference_way_samples() -> [[f64; 2]; REFERENCE_WAY_SAMPLE_COUNT] {
    let mut samples = [[0.0; 2]; REFERENCE_WAY_SAMPLE_COUNT];
    let mut segment = 0_isize;
    while (segment as usize) + 1 < REFERENCE_WAY.len() {
        let p0 = reference_way_point(segment - 1);
        let p1 = reference_way_point(segment);
        let p2 = reference_way_point(segment + 1);
        let p3 = reference_way_point(segment + 2);
        let mut step = 0;
        while step < REFERENCE_SAMPLES_PER_SEGMENT {
            let t = step as f64 / REFERENCE_SAMPLES_PER_SEGMENT as f64;
            let index = segment as usize * REFERENCE_SAMPLES_PER_SEGMENT + step;
            samples[index] = [
                catmull_rom_f64(p0[0], p1[0], p2[0], p3[0], t),
                catmull_rom_f64(p0[1], p1[1], p2[1], p3[1], t),
            ];
            step += 1;
        }
        segment += 1;
    }
    let last = reference_way_point(REFERENCE_WAY.len() as isize - 1);
    samples[REFERENCE_WAY_SAMPLE_COUNT - 1] = last;
    samples
}

const fn catmull_rom_f64(a: f64, b: f64, c: f64, d: f64, t: f64) -> f64 {
    let t2 = t * t;
    let t3 = t2 * t;
    0.5 * (2.0 * b
        + (-a + c) * t
        + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2
        + (-a + 3.0 * b - 3.0 * c + d) * t3)
}

/// `wayDist` of the reference (`src/world/land.js`): the distance in metres
/// from `(x, z)` to the nearest segment of the sampled way.
pub(crate) fn reference_way_distance(x: f64, z: f64) -> f64 {
    let mut best = f64::INFINITY;
    for pair in REFERENCE_WAY_SAMPLES.windows(2) {
        let [ax, az] = pair[0];
        let [bx, bz] = pair[1];
        let dx = bx - ax;
        let dz = bz - az;
        let t = (((x - ax) * dx + (z - az) * dz) / (dx * dx + dz * dz)).clamp(0.0, 1.0);
        let distance = (x - ax - dx * t).hypot(z - az - dz * t);
        best = best.min(distance);
    }
    best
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
    haze: HazeSettings::DEFAULT,
    player_start_z: -24.0,
    player_start_x: None,
    player_start_heading: 0.0,
    clearing_x: 12.0,
    clearing_z: -34.0,
    clearing_radius: 12.0,
};

/// Stage 2 Autumn scale, matching the reference land map contract:
/// `EXTENT=256` and `LAND_RES=1025`.
///
/// The content extent (foliage, flowers, undergrowth) intentionally remains at
/// the Stage 1 scale until the Autumn floor and sky content is migrated. The
/// terrain, raster, camera and physics bounds already have the larger world
/// contract.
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
    haze: HazeSettings::DEFAULT,
    // Reference START (0, 78), facing the clearing along −z (`src/main.js`, yaw π).
    player_start_z: 78.0,
    player_start_x: Some(0.0),
    player_start_heading: std::f32::consts::PI,
    clearing_x: 11.0,
    clearing_z: -96.0,
    clearing_radius: 21.0,
};

#[cfg(test)]
mod tests {
    use super::{
        AUTUMN_WORLD_CONFIG, PathProfile, REFERENCE_WAY_SAMPLES, WORLD_CONFIG,
        reference_way_distance,
    };
    use crate::engine::world::golden::{CLEARING_AT, WAY_DISTANCE, grid_point};

    #[test]
    fn stage1_keeps_the_legacy_path_profile() {
        assert_eq!(WORLD_CONFIG.path_profile, PathProfile::LegacySinusoid);
        assert!((WORLD_CONFIG.path_center_x(0.0) + 2.0).abs() < 0.000_001);
    }

    #[test]
    fn reference_path_hits_authored_endpoints() {
        assert_eq!(
            AUTUMN_WORLD_CONFIG.path_profile,
            PathProfile::ReferenceSpline
        );
        assert!((AUTUMN_WORLD_CONFIG.path_center_x(96.0) - 2.0).abs() < 0.000_001);
        assert!((AUTUMN_WORLD_CONFIG.path_center_x(-90.0) - 10.0).abs() < 0.000_001);
    }

    #[test]
    fn reference_way_is_zero_on_its_own_samples() {
        let [x, z] = REFERENCE_WAY_SAMPLES[60];
        assert!(reference_way_distance(x, z) < 1e-12);
        assert!(AUTUMN_WORLD_CONFIG.way_distance(x as f32, z as f32) < 0.000_001);
        assert!(AUTUMN_WORLD_CONFIG.path_amount(x as f32, z as f32) > 0.2);
    }

    #[test]
    fn terrain_way_distance_is_gated_like_the_reference_land() {
        // Outside the near land the reference reports 99 m, not the true distance.
        assert!((AUTUMN_WORLD_CONFIG.way_distance(2.0, 110.0) - 99.0).abs() < 1e-6);
        // The forest measures the way everywhere: the nearest point is the start (2, 96).
        assert!((AUTUMN_WORLD_CONFIG.forest_way_distance(2.0, 110.0) - 14.0).abs() < 1e-9);
    }

    #[test]
    fn reference_path_distance_is_euclidean_to_the_way() {
        let [x, z] = REFERENCE_WAY_SAMPLES[60];
        let offset = reference_way_distance(x + 2.0, z);
        assert!(offset > 1.0 && offset <= 2.0 + 1e-9);
    }

    #[test]
    fn reference_way_distance_matches_land_js() {
        for (index, expected) in WAY_DISTANCE.iter().enumerate() {
            let (x, z) = grid_point(index);
            let actual = reference_way_distance(x, z);
            assert!(
                (actual - expected).abs() < 1e-9,
                "wayDist at ({x}, {z}) is {actual}, reference {expected}"
            );
        }
    }

    #[test]
    fn reference_clearing_matches_land_js() {
        for (index, expected) in CLEARING_AT.iter().enumerate() {
            let (x, z) = grid_point(index);
            let actual = AUTUMN_WORLD_CONFIG.clearing_at(x, z);
            assert!(
                (actual - expected).abs() < 1e-9,
                "clearingAt at ({x}, {z}) is {actual}, reference {expected}"
            );
        }
    }
}
