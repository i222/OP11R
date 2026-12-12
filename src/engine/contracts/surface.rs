//! Shared CPU surface field and raster contract.
//!
//! The field is evaluated and rasterized on the CPU. GPU terrain and physics
//! consume the resulting raster; neither adapter regenerates the surface.

use glam::{Vec2, Vec3};

use crate::{
    engine::world::config::{PathProfile, WORLD_CONFIG, WorldConfig},
    engine::world::noise as world_noise,
    engine::world::{SurfaceClassification, SurfaceSample},
};

pub const HEIGHT_SCALE: f32 = 3.0;
const MIN_RASTER_RESOLUTION: u32 = 2;
const RASTER_ROWS_PER_STEP: u32 = 16;

/// CPU-side surface contract shared by placement, mesh generation and physics.
///
/// This keeps the Stage 1 analytic adapter and the Stage 2 reference-like
/// Authored scene profiles behind one sampling boundary. Future scene definitions can
/// replace the analytic functions without changing consumers that only depend
/// on these sampling methods.
#[derive(Clone, Copy, Debug)]
pub struct SurfaceField {
    pub extent: f32,
    pub content_extent: f32,
    pub sample_step: f32,
    config: WorldConfig,
}

impl SurfaceField {
    pub const fn new() -> Self {
        Self::from_config(WORLD_CONFIG)
    }

    pub const fn from_config(config: WorldConfig) -> Self {
        Self {
            extent: config.terrain_extent,
            content_extent: config.content_extent.min(config.terrain_extent),
            sample_step: 0.05,
            config,
        }
    }

    #[allow(dead_code)]
    pub fn config(&self) -> WorldConfig {
        self.config
    }

    pub fn height_at(&self, position: Vec2) -> f32 {
        if position.x.abs() > self.extent || position.y.abs() > self.extent {
            return 0.0;
        }

        self.ground_height(f64::from(position.x), f64::from(position.y)) as f32
    }

    /// The ground height in double precision, before it is stored as `f32`. The reference computes
    /// its map in double precision and stores it once, in a `Float32Array`; this is the same single
    /// rounding.
    pub fn ground_height(&self, x: f64, z: f64) -> f64 {
        match self.config.path_profile {
            PathProfile::LegacySinusoid => f64::from(legacy_height(Vec2::new(x as f32, z as f32))),
            PathProfile::ReferenceSpline => self.reference_height(x, z),
        }
    }

    pub fn normal_at(&self, position: Vec2) -> Vec3 {
        let step = self.sample_step;
        let left = self.height_at(position - Vec2::X * step);
        let right = self.height_at(position + Vec2::X * step);
        let back = self.height_at(position - Vec2::Y * step);
        let front = self.height_at(position + Vec2::Y * step);
        Vec3::new(
            -(right - left) / (step * 2.0),
            1.0,
            -(front - back) / (step * 2.0),
        )
        .normalize()
    }

    pub fn classification_at(&self, position: Vec2) -> SurfaceClassification {
        let path = self.config.path_amount(position.x, position.y);
        let openness = self.config.clearing_amount(position.x, position.y);
        let moss = self.config.moss_amount(position.x, position.y) * (1.0 - openness * 0.35);

        SurfaceClassification {
            path,
            openness,
            moss,
        }
    }

    /// `rawHeight` of the reference (`src/world/land.js`), step for step.
    fn reference_height(&self, x: f64, z: f64) -> f64 {
        let way_distance = self.config.terrain_way_distance(x, z);
        let mut height = 2.8 * world_noise::perlin_f64(x / 74.0 + 3.1, z / 74.0 - 1.7)
            + 1.2 * world_noise::perlin_f64(x / 26.0, z / 26.0)
            + 0.3 * world_noise::perlin_f64(x / 8.3, z / 8.3);
        height += 5.5 * world_noise::smoothstep_f64(70.0, -110.0, z);
        height - 0.28 * (-(way_distance * way_distance) / 3.2).exp()
    }

    pub fn sample(&self, position: Vec2) -> SurfaceSample {
        SurfaceSample {
            position: Vec3::new(position.x, self.height_at(position), position.y),
            normal: self.normal_at(position),
            classification: self.classification_at(position),
        }
    }

    /// Builds a CPU raster that can be uploaded as a height texture and an
    /// RGBA classification texture. The selected analytic scene profile
    /// remains the source until a scene adopts streamed/raster-backed
    /// generation.
    #[allow(dead_code)]
    pub fn rasterize(&self, resolution: u32) -> SurfaceRaster {
        let mut builder = self.begin_rasterize(resolution);
        while !builder.is_complete() {
            builder.step(RASTER_ROWS_PER_STEP);
        }
        builder.finish()
    }

    pub fn rasterize_with_progress(
        &self,
        resolution: u32,
        mut progress: impl FnMut(f32),
    ) -> SurfaceRaster {
        let mut builder = self.begin_rasterize(resolution);
        progress(0.0);
        while !builder.is_complete() {
            progress(builder.step(RASTER_ROWS_PER_STEP));
        }
        builder.finish()
    }

    pub fn begin_rasterize(&self, resolution: u32) -> SurfaceRasterBuilder {
        SurfaceRasterBuilder::new(*self, resolution.max(MIN_RASTER_RESOLUTION))
    }
}

impl Default for SurfaceField {
    fn default() -> Self {
        Self::new()
    }
}

/// Incremental CPU builder for a shared surface raster.
///
/// The builder owns no GPU resources and can be advanced between application
/// lifecycle checkpoints. Its row order and sample source are identical to
/// `SurfaceField::rasterize`.
pub struct SurfaceRasterBuilder {
    field: SurfaceField,
    resolution: u32,
    next_row: u32,
    heights: Vec<f32>,
    normals: Vec<[f32; 3]>,
    classification_rgba: Vec<[u8; 4]>,
}

impl SurfaceRasterBuilder {
    fn new(field: SurfaceField, resolution: u32) -> Self {
        let texel_count = resolution as usize * resolution as usize;
        Self {
            field,
            resolution,
            next_row: 0,
            heights: Vec::with_capacity(texel_count),
            normals: Vec::with_capacity(texel_count),
            classification_rgba: Vec::with_capacity(texel_count),
        }
    }

    pub fn is_complete(&self) -> bool {
        self.next_row >= self.resolution
    }

    pub fn progress(&self) -> f32 {
        self.next_row as f32 / self.resolution as f32
    }

    pub fn step(&mut self, max_rows: u32) -> f32 {
        if self.is_complete() {
            return 1.0;
        }

        let end_row = self
            .next_row
            .saturating_add(max_rows.max(1))
            .min(self.resolution);
        let field = self.field;
        for row in self.next_row..end_row {
            let z = raster_coordinate(row, self.resolution, field.extent);
            let ground_z = raster_ground_coordinate(row, self.resolution, field.extent);
            for column in 0..self.resolution {
                let x = raster_coordinate(column, self.resolution, field.extent);
                let ground_x = raster_ground_coordinate(column, self.resolution, field.extent);
                let sample = field.sample(Vec2::new(x, z));
                self.heights
                    .push(field.ground_height(ground_x, ground_z) as f32);
                self.normals.push(sample.normal.to_array());
                self.classification_rgba
                    .push(encode_classification(sample.classification));
            }
        }
        self.next_row = end_row;
        self.progress()
    }

    pub fn finish(self) -> SurfaceRaster {
        assert!(
            self.is_complete(),
            "surface raster builder must be complete before finish"
        );
        SurfaceRaster {
            extent: self.field.extent,
            content_extent: self.field.content_extent,
            config: self.field.config,
            resolution: self.resolution,
            heights: self.heights,
            normals: self.normals,
            classification_rgba: self.classification_rgba,
        }
    }
}

/// CPU representation of the height and material maps used by a world.
///
/// The buffers are laid out row-major, with `resolution * resolution` texels.
/// `classification_rgba` uses path, openness/clearing, moss and an opaque
/// reserved channel. Future scenes can assign reserved channels to rock/water
/// without changing the upload boundary.
#[derive(Clone, Debug)]
pub struct SurfaceRaster {
    extent: f32,
    content_extent: f32,
    config: WorldConfig,
    resolution: u32,
    heights: Vec<f32>,
    normals: Vec<[f32; 3]>,
    classification_rgba: Vec<[u8; 4]>,
}

impl SurfaceRaster {
    pub fn extent(&self) -> f32 {
        self.extent
    }

    pub fn content_extent(&self) -> f32 {
        self.content_extent
    }

    pub fn config(&self) -> WorldConfig {
        self.config
    }

    pub fn path_center_x(&self, z: f32) -> f32 {
        self.config.path_center_x(z)
    }

    pub fn way_distance(&self, x: f32, z: f32) -> f32 {
        self.config.way_distance(x, z)
    }

    pub fn resolution(&self) -> u32 {
        self.resolution
    }

    pub fn heights(&self) -> &[f32] {
        &self.heights
    }

    #[allow(dead_code)]
    pub fn normals(&self) -> &[[f32; 3]] {
        &self.normals
    }

    pub fn classification_rgba(&self) -> &[[u8; 4]] {
        &self.classification_rgba
    }

    pub fn height_at(&self, position: Vec2) -> f32 {
        if !contains(self.extent, position) {
            return 0.0;
        }
        let (x, z) = self.coordinates(position);
        bilinear(&self.heights, self.resolution, x, z)
    }

    /// The reference's `heightAt` (`src/world/land.js`): the same bilinear
    /// read of the map, with the position clamped to the map's edges, so the
    /// wood beyond the map keeps the ground of its nearest edge.
    pub fn clamped_height_at(&self, x: f64, z: f64) -> f64 {
        let extent = f64::from(self.extent);
        let last = f64::from(self.resolution - 1);
        let fx = ((x + extent) / (2.0 * extent) * last).clamp(0.0, last - 0.001);
        let fz = ((z + extent) / (2.0 * extent) * last).clamp(0.0, last - 0.001);
        let (column, row) = (fx.floor() as usize, fz.floor() as usize);
        let (tx, tz) = (fx - column as f64, fz - row as f64);
        let side = self.resolution as usize;
        let at = |column: usize, row: usize| f64::from(self.heights[row * side + column]);
        let (a, b) = (at(column, row), at(column + 1, row));
        let (c, d) = (at(column, row + 1), at(column + 1, row + 1));
        (a + (b - a) * tx) * (1.0 - tz) + (c + (d - c) * tx) * tz
    }

    pub fn normal_at(&self, position: Vec2) -> Vec3 {
        if !contains(self.extent, position) {
            return Vec3::Y;
        }
        let (x, z) = self.coordinates(position);
        let normal = bilinear_vec3(&self.normals, self.resolution, x, z);
        if normal.length_squared() > 0.0001 {
            normal.normalize()
        } else {
            Vec3::Y
        }
    }

    pub fn classification_at(&self, position: Vec2) -> SurfaceClassification {
        if !contains(self.extent, position) {
            return SurfaceClassification::default();
        }
        let (x, z) = self.coordinates(position);
        let rgba = bilinear_rgba(&self.classification_rgba, self.resolution, x, z);
        SurfaceClassification {
            path: rgba[0],
            openness: rgba[1],
            moss: rgba[2],
        }
    }

    pub fn sample(&self, position: Vec2) -> SurfaceSample {
        SurfaceSample {
            position: Vec3::new(position.x, self.height_at(position), position.y),
            normal: self.normal_at(position),
            classification: self.classification_at(position),
        }
    }

    fn coordinates(&self, position: Vec2) -> (f32, f32) {
        (
            raster_index(position.x, self.extent, self.resolution),
            raster_index(position.y, self.extent, self.resolution),
        )
    }
}

fn raster_coordinate(index: u32, resolution: u32, extent: f32) -> f32 {
    -extent + index as f32 / (resolution - 1) as f32 * extent * 2.0
}

/// The same texel position in double precision, with the reference's order of operations
/// (`-EXTENT + (i / (N - 1)) * 2 * EXTENT` in `prepareLand`), so the heights match its map.
fn raster_ground_coordinate(index: u32, resolution: u32, extent: f32) -> f64 {
    let extent = f64::from(extent);
    -extent + (f64::from(index) / f64::from(resolution - 1)) * 2.0 * extent
}

fn raster_index(value: f32, extent: f32, resolution: u32) -> f32 {
    ((value + extent) / (extent * 2.0) * (resolution - 1) as f32)
        .clamp(0.0, (resolution - 1) as f32)
}

fn contains(extent: f32, position: Vec2) -> bool {
    position.x.abs() <= extent && position.y.abs() <= extent
}

fn bilinear(values: &[f32], resolution: u32, x: f32, z: f32) -> f32 {
    let (x0, x1, z0, z1, tx, tz) = bilinear_coordinates(resolution, x, z);
    let side = resolution as usize;
    let a = values[z0 * side + x0];
    let b = values[z0 * side + x1];
    let c = values[z1 * side + x0];
    let d = values[z1 * side + x1];
    (a + (b - a) * tx) * (1.0 - tz) + (c + (d - c) * tx) * tz
}

fn bilinear_rgba(values: &[[u8; 4]], resolution: u32, x: f32, z: f32) -> [f32; 4] {
    let (x0, x1, z0, z1, tx, tz) = bilinear_coordinates(resolution, x, z);
    let side = resolution as usize;
    let a = values[z0 * side + x0];
    let b = values[z0 * side + x1];
    let c = values[z1 * side + x0];
    let d = values[z1 * side + x1];
    std::array::from_fn(|channel| {
        let a = a[channel] as f32 / 255.0;
        let b = b[channel] as f32 / 255.0;
        let c = c[channel] as f32 / 255.0;
        let d = d[channel] as f32 / 255.0;
        (a + (b - a) * tx) * (1.0 - tz) + (c + (d - c) * tx) * tz
    })
}

fn bilinear_vec3(values: &[[f32; 3]], resolution: u32, x: f32, z: f32) -> Vec3 {
    let (x0, x1, z0, z1, tx, tz) = bilinear_coordinates(resolution, x, z);
    let side = resolution as usize;
    let a = values[z0 * side + x0];
    let b = values[z0 * side + x1];
    let c = values[z1 * side + x0];
    let d = values[z1 * side + x1];
    Vec3::from_array(std::array::from_fn(|channel| {
        let a = a[channel];
        let b = b[channel];
        let c = c[channel];
        let d = d[channel];
        (a + (b - a) * tx) * (1.0 - tz) + (c + (d - c) * tx) * tz
    }))
}

fn bilinear_coordinates(resolution: u32, x: f32, z: f32) -> (usize, usize, usize, usize, f32, f32) {
    let max = (resolution - 1) as usize;
    let x0 = (x.floor() as usize).min(max);
    let z0 = (z.floor() as usize).min(max);
    let x1 = (x0 + 1).min(max);
    let z1 = (z0 + 1).min(max);
    (x0, x1, z0, z1, x - x0 as f32, z - z0 as f32)
}

fn encode_classification(classification: SurfaceClassification) -> [u8; 4] {
    [
        encode_channel(classification.path),
        encode_channel(classification.openness),
        encode_channel(classification.moss),
        u8::MAX,
    ]
}

fn encode_channel(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * u8::MAX as f32).round() as u8
}

fn legacy_height(position: Vec2) -> f32 {
    let broad =
        (position.x * 0.11).sin() * 0.24 + (position.y * 0.09 + position.x * 0.035).cos() * 0.18;
    let detail = (position.x * 0.37 + position.y * 0.16).sin() * (position.y * 0.29).cos() * 0.055;
    let local_relief = localized_relief(position);
    // The broad field stays gentle while a few wide features make the
    // heightfield readable in the expanded world.
    (broad + detail) * HEIGHT_SCALE + local_relief
}

fn localized_relief(position: Vec2) -> f32 {
    gaussian(position, Vec2::new(-15.0, 9.0), Vec2::new(10.0, 12.0)) * 1.90
        - gaussian(position, Vec2::new(15.0, 13.0), Vec2::new(8.0, 9.0)) * 1.45
        + gaussian(position, Vec2::new(18.0, -19.0), Vec2::new(7.0, 8.0)) * 1.20
}

fn gaussian(position: Vec2, center: Vec2, radius: Vec2) -> f32 {
    let normalized = (position - center) / radius;
    (-normalized.length_squared() * 1.6).exp()
}

#[cfg(test)]
mod tests {
    use glam::Vec2;

    use super::SurfaceField;
    use crate::engine::world::config::AUTUMN_WORLD_CONFIG;

    #[test]
    fn sample_uses_one_height_and_normal_source() {
        let field = SurfaceField::new();
        let position = Vec2::new(-3.5, 7.25);
        let sample = field.sample(position);

        assert_eq!(sample.position.y, field.height_at(position));
        assert!((sample.normal.length() - 1.0).abs() < 0.0001);
    }

    #[test]
    fn sample_reports_stage1_path_amount() {
        let field = SurfaceField::new();
        let path_position = Vec2::new(-2.0, 0.0);
        let off_path_position = Vec2::new(20.0, 0.0);

        assert!(field.sample(path_position).classification.path > 0.9);
        assert_eq!(field.sample(off_path_position).classification.path, 0.0);
    }

    #[test]
    fn stage2_surface_uses_reference_path_distance() {
        let field = SurfaceField::from_config(AUTUMN_WORLD_CONFIG);
        let z = 32.0;
        let center = AUTUMN_WORLD_CONFIG.path_center_x(z);
        let path = field.sample(Vec2::new(center, z)).classification.path;
        let off_path = field.sample(Vec2::new(center + 3.0, z)).classification.path;

        assert!(path > 0.2);
        assert!(off_path < 0.01);
    }

    #[test]
    fn stage2_surface_uses_reference_height_and_clearing_profile() {
        let field = SurfaceField::from_config(AUTUMN_WORLD_CONFIG);
        let clearing = Vec2::new(
            AUTUMN_WORLD_CONFIG.clearing_x,
            AUTUMN_WORLD_CONFIG.clearing_z,
        );
        let north = field.height_at(Vec2::new(0.0, 70.0));
        let south = field.height_at(Vec2::new(0.0, -110.0));

        assert!(field.sample(clearing).classification.openness > 0.99);
        assert!(south > north + 4.0);
    }

    #[test]
    fn sample_reports_configured_clearing_and_moss_channels() {
        let field = SurfaceField::new();
        let clearing = Vec2::new(field.config().clearing_x, field.config().clearing_z);
        let clearing_sample = field.sample(clearing).classification;
        let forest_sample = field.sample(Vec2::new(-30.0, 30.0)).classification;

        assert!(clearing_sample.openness > 0.99);
        assert!(forest_sample.openness < 0.01);
        assert!((0.0..=1.0).contains(&clearing_sample.moss));
        assert!((0.0..=1.0).contains(&forest_sample.moss));
    }

    #[test]
    fn raster_keeps_height_and_classification_buffers_aligned() {
        let field = SurfaceField::new();
        let raster = field.rasterize(9);

        assert_eq!(raster.heights().len(), 81);
        assert_eq!(raster.normals().len(), 81);
        assert_eq!(raster.classification_rgba().len(), 81);
        assert_eq!(raster.resolution(), 9);
        assert_eq!(raster.extent(), field.extent);
        assert_eq!(raster.content_extent(), field.content_extent);
    }

    #[test]
    fn clamped_height_reads_the_map_and_holds_the_edge_beyond_it() {
        let raster = SurfaceField::new().rasterize(9);
        for point in [
            Vec2::new(-12.5, 7.0),
            Vec2::new(30.0, -44.0),
            Vec2::new(0.0, 0.0),
        ] {
            let inside = raster.clamped_height_at(f64::from(point.x), f64::from(point.y));
            assert!((inside - f64::from(raster.height_at(point))).abs() < 1e-5);
        }
        let edge = raster.clamped_height_at(f64::from(raster.extent()), 3.0);
        let beyond = raster.clamped_height_at(10_000.0, 3.0);
        assert!((edge - beyond).abs() < 1e-3, "{edge} vs {beyond}");
    }

    #[test]
    fn incremental_raster_matches_convenience_raster() {
        let field = SurfaceField::new();
        let direct = field.rasterize(9);
        let mut builder = field.begin_rasterize(9);
        let mut progress = vec![builder.progress()];

        while !builder.is_complete() {
            progress.push(builder.step(2));
        }
        let incremental = builder.finish();

        assert_eq!(incremental.heights(), direct.heights());
        assert_eq!(incremental.normals(), direct.normals());
        assert_eq!(
            incremental.classification_rgba(),
            direct.classification_rgba()
        );
        assert_eq!(progress.first(), Some(&0.0));
        assert_eq!(progress.last(), Some(&1.0));
    }

    #[test]
    fn raster_samples_match_the_analytic_source_at_grid_points() {
        let field = SurfaceField::new();
        let raster = field.rasterize(9);
        let position = Vec2::new(-12.0, 12.0);

        assert!((raster.height_at(position) - field.height_at(position)).abs() < 0.000_001);
        assert!(
            (raster.sample(position).classification.path
                - field.sample(position).classification.path)
                .abs()
                <= 1.0 / 255.0
        );
    }
}
