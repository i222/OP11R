//! Engine-owned dab and frame material contract.

use bytemuck::{Pod, Zeroable};
use glam::{Vec2, Vec3};

use crate::{
    engine::contracts::surface::SurfaceRaster,
    engine::paint::dab_layout,
    engine::world::config::WorldConfig,
    engine::world::seed::{GenerationContext, SeedDomain},
};

pub const TERRAIN_DAB_COUNT: usize = 0;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DabOrientation {
    SurfaceLaid,
    CameraFacing,
}

impl DabOrientation {
    pub const ALL: [Self; 2] = [Self::SurfaceLaid, Self::CameraFacing];
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DabLodProfile {
    Static,
    Foliage,
    FoliageCore,
    /// Finite floor coverage that yields the camera-near area to the
    /// camera-driven carpet/undergrowth ring.
    FloorStatic,
}

impl DabLodProfile {
    pub const fn code(self) -> f32 {
        match self {
            Self::Static => 0.0,
            Self::Foliage => 1.0,
            Self::FoliageCore => 2.0,
            Self::FloorStatic => 3.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum DabSunShadeProfile {
    #[default]
    None,
    FallingLeaf,
    KickParticle,
    /// Floor litter and growth: warm shade floor instead of the cool crush.
    Floor,
}

impl DabSunShadeProfile {
    pub const fn code(self) -> f32 {
        match self {
            Self::None => 0.0,
            Self::FallingLeaf => 1.0,
            Self::KickParticle => 2.0,
            Self::Floor => 3.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DabSemantics {
    pub orientation: DabOrientation,
    pub lod_profile: DabLodProfile,
    pub alive: f32,
    pub growth: f32,
    pub lift: f32,
    pub spin: f32,
    pub turnabout: f32,
    pub base: f32,
    pub screen_min_pixels: Vec2,
    pub screen_max_pixels: Vec2,
}

impl DabSemantics {
    pub const fn surface_laid() -> Self {
        Self {
            orientation: DabOrientation::SurfaceLaid,
            lod_profile: DabLodProfile::Static,
            alive: 1.0,
            growth: 1.0,
            lift: 1.0,
            spin: 0.0,
            turnabout: 0.0,
            base: 0.0,
            screen_min_pixels: Vec2::new(1.5, 1.5),
            screen_max_pixels: Vec2::new(4_000.0, 4_000.0),
        }
    }

    pub const fn camera_facing() -> Self {
        Self {
            orientation: DabOrientation::CameraFacing,
            lod_profile: DabLodProfile::Static,
            alive: 1.0,
            growth: 1.0,
            lift: 1.0,
            spin: 0.0,
            turnabout: 0.0,
            base: 0.0,
            screen_min_pixels: Vec2::new(1.5, 1.5),
            screen_max_pixels: Vec2::new(4_000.0, 4_000.0),
        }
    }

    pub const fn with_screen_bounds(mut self, min: Vec2, max: Vec2) -> Self {
        self.screen_min_pixels = min;
        self.screen_max_pixels = max;
        self
    }

    pub const fn with_lod_profile(mut self, profile: DabLodProfile) -> Self {
        self.lod_profile = profile;
        self
    }

    pub const fn orientation_code(self) -> f32 {
        match self.orientation {
            DabOrientation::SurfaceLaid => 0.0,
            DabOrientation::CameraFacing => 1.0,
        }
    }
}

/// Optional frame-driven behavior for one dab.
///
/// Static placement remains the default. The values are deliberately small
/// data-only parameters so the renderer can animate foliage without
/// regenerating world layout or moving CPU-owned static dabs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DabDynamics {
    /// Strength of the shared world wind response.
    pub wind: f32,
    /// Whether the dab receives the separate character-shadow glaze.
    pub glaze: f32,
    /// Stable per-dab phase used by procedural motion.
    pub phase: f32,
    /// Scene-defined amplitude multiplier for procedural motion.
    pub amplitude: f32,
    /// Reference hash threshold (`q.x`) for gust-driven foliage pale-back; negative disables it.
    pub gust_pale_back_threshold: f32,
    /// Reference sun/shade color treatment for falling leaves, kick particles and floor litter.
    pub sun_shade_profile: DabSunShadeProfile,
}

impl Default for DabDynamics {
    fn default() -> Self {
        Self::stationary()
    }
}

impl DabDynamics {
    pub const fn stationary() -> Self {
        Self {
            wind: 0.0,
            glaze: 0.0,
            phase: 0.0,
            amplitude: 0.0,
            gust_pale_back_threshold: -1.0,
            sun_shade_profile: DabSunShadeProfile::None,
        }
    }

    pub const fn wind(weight: f32, phase: f32, amplitude: f32) -> Self {
        Self {
            wind: weight,
            glaze: 0.0,
            phase,
            amplitude,
            gust_pale_back_threshold: -1.0,
            sun_shade_profile: DabSunShadeProfile::None,
        }
    }

    pub const fn with_gust_pale_back_threshold(mut self, threshold: f32) -> Self {
        self.gust_pale_back_threshold = threshold;
        self
    }

    pub const fn with_phase(mut self, phase: f32) -> Self {
        self.phase = phase;
        self
    }

    pub const fn with_sun_shade_profile(mut self, profile: DabSunShadeProfile) -> Self {
        self.sun_shade_profile = profile;
        self
    }

    pub const fn with_glaze(mut self, glaze: f32) -> Self {
        self.glaze = glaze;
        self
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Dab {
    pub position: Vec3,
    pub direction: Vec3,
    pub size: Vec2,
    pub color: Vec3,
    pub secondary_color: Vec3,
    pub seed: f32,
    pub brush_cell: f32,
    pub normal: Vec3,
    pub height: f32,
    pub semantics: DabSemantics,
    pub dynamics: DabDynamics,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct DabGpu {
    pub position_size: [f32; 4],
    pub direction_size: [f32; 4],
    pub color_cell: [f32; 4],
    pub normal_height: [f32; 4],
    pub secondary_color: [f32; 4],
    pub semantics: [f32; 4],
    pub effects: [f32; 4],
    pub screen_limits: [f32; 4],
    pub dynamic: [f32; 4],
    pub gust_pale_back_threshold: f32,
    pub sun_shade_profile: f32,
}

impl DabGpu {
    pub fn from_dab(dab: Dab) -> Self {
        Self {
            position_size: [dab.position.x, dab.position.y, dab.position.z, dab.size.x],
            direction_size: [
                dab.direction.x,
                dab.direction.y,
                dab.direction.z,
                dab.size.y,
            ],
            color_cell: [
                dab.color.x,
                dab.color.y,
                dab.color.z,
                quantize_brush_cell(dab.brush_cell),
            ],
            normal_height: [dab.normal.x, dab.normal.y, dab.normal.z, dab.height],
            secondary_color: [
                dab.secondary_color.x,
                dab.secondary_color.y,
                dab.secondary_color.z,
                dab.semantics.base,
            ],
            semantics: [
                dab.semantics.orientation_code(),
                dab.semantics.alive,
                dab.semantics.growth,
                dab.semantics.lift,
            ],
            effects: [
                dab.semantics.spin,
                dab.semantics.turnabout,
                dab.seed,
                dab.semantics.lod_profile.code(),
            ],
            screen_limits: [
                dab.semantics.screen_min_pixels.x,
                dab.semantics.screen_max_pixels.x,
                dab.semantics.screen_min_pixels.y,
                dab.semantics.screen_max_pixels.y,
            ],
            dynamic: [
                dab.dynamics.wind,
                dab.dynamics.glaze,
                dab.dynamics.phase,
                dab.dynamics.amplitude,
            ],
            gust_pale_back_threshold: dab.dynamics.gust_pale_back_threshold,
            sun_shade_profile: dab.dynamics.sun_shade_profile.code(),
        }
    }

    pub fn layout<'a>() -> wgpu::VertexBufferLayout<'a> {
        const ATTRIBUTES: [wgpu::VertexAttribute; 11] = wgpu::vertex_attr_array![
            0 => Float32x4,
            1 => Float32x4,
            2 => Float32x4,
            3 => Float32x4,
            4 => Float32x4,
            5 => Float32x4,
            6 => Float32x4,
            7 => Float32x4,
            8 => Float32x4,
            9 => Float32,
            10 => Float32
        ];

        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<DabGpu>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &ATTRIBUTES,
        }
    }
}

pub fn quantize_brush_cell(cell: f32) -> f32 {
    cell.clamp(0.0, 7.0).floor()
}

pub struct DabBatch {
    dabs: Vec<Dab>,
    selected: usize,
    revision: u64,
    layer_counts: [usize; DabLayerKind::ALL.len()],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DabLayerKind {
    Terrain,
    Tree,
    TreeFloor,
    Path,
    Foliage,
    Undergrowth,
    Flowers,
    Compatibility,
}

impl DabLayerKind {
    pub const ALL: [Self; 8] = [
        Self::Terrain,
        Self::Tree,
        Self::TreeFloor,
        Self::Path,
        Self::Foliage,
        Self::Undergrowth,
        Self::Flowers,
        Self::Compatibility,
    ];

    const fn index(self) -> usize {
        match self {
            Self::Terrain => 0,
            Self::Tree => 1,
            Self::TreeFloor => 2,
            Self::Path => 3,
            Self::Foliage => 4,
            Self::Undergrowth => 5,
            Self::Flowers => 6,
            Self::Compatibility => 7,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct DabAppendReport {
    pub layer: Option<DabLayerKind>,
    pub requested: usize,
    pub appended: usize,
    pub dropped: usize,
}

impl DabBatch {
    pub fn new(generation: GenerationContext, count: usize, config: WorldConfig) -> Self {
        let mut dabs = Vec::with_capacity(count);
        let terrain_seed = generation.stream(SeedDomain::Terrain).legacy_u32();

        for index in 0..count {
            let sample = dab_layout::sample(terrain_seed, index as u32, config);
            if !dab_layout::keep_terrain_sample(terrain_seed, index as u32, sample.position) {
                continue;
            }
            let palette = match (sample.variation_c * 8.0) as usize {
                0 => Vec3::new(0.24, 0.34, 0.12),
                1 => Vec3::new(0.34, 0.42, 0.15),
                2 => Vec3::new(0.28, 0.39, 0.13),
                3 => Vec3::new(0.42, 0.45, 0.16),
                4 => Vec3::new(0.22, 0.29, 0.10),
                5 => Vec3::new(0.48, 0.38, 0.10),
                6 => Vec3::new(0.31, 0.33, 0.11),
                _ => Vec3::new(0.38, 0.28, 0.08),
            };
            let size_band = (sample.variation_a * 12.0) as usize;
            let (width, length) = if size_band < 2 {
                (
                    0.22 + sample.variation_b * 0.18,
                    0.56 + sample.variation_c * 0.42,
                )
            } else if size_band < 6 {
                (
                    0.11 + sample.variation_b * 0.14,
                    0.28 + sample.variation_c * 0.28,
                )
            } else {
                (
                    0.055 + sample.variation_b * 0.08,
                    0.14 + sample.variation_c * 0.20,
                )
            };

            dabs.push(Dab {
                position: sample.position,
                direction: sample.direction,
                size: Vec2::new(width, length),
                color: palette * (0.78 + sample.variation_c * 0.22),
                secondary_color: (palette * 1.04).min(Vec3::ONE),
                seed: sample.variation_a,
                brush_cell: (index % 8) as f32,
                normal: Vec3::Y,
                height: 0.0,
                semantics: DabSemantics::surface_laid(),
                dynamics: DabDynamics::stationary(),
            });
        }

        let mut layer_counts = [0; DabLayerKind::ALL.len()];
        layer_counts[DabLayerKind::Terrain.index()] = dabs.len();

        Self {
            dabs,
            selected: 0,
            revision: 0,
            layer_counts,
        }
    }

    pub fn len(&self) -> usize {
        self.dabs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.dabs.is_empty()
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn gpu_instances(&self) -> Vec<DabGpu> {
        self.dabs.iter().copied().map(DabGpu::from_dab).collect()
    }

    pub fn layer_range(&self, layer: DabLayerKind) -> std::ops::Range<usize> {
        let mut start = 0;
        for current in DabLayerKind::ALL {
            let end = start + self.layer_counts[current.index()];
            if current == layer {
                return start..end;
            }
            start = end;
        }
        unreachable!("all dab layers are covered by DabLayerKind::ALL")
    }

    pub fn append_layer(
        &mut self,
        layer: DabLayerKind,
        dabs: impl IntoIterator<Item = Dab>,
    ) -> DabAppendReport {
        let incoming: Vec<Dab> = dabs.into_iter().collect();
        let requested = incoming.len();
        self.dabs.extend(incoming);
        self.layer_counts[layer.index()] += requested;
        self.revision += 1;
        DabAppendReport {
            layer: Some(layer),
            requested,
            appended: requested,
            dropped: 0,
        }
    }

    pub fn layer_counts(&self) -> &[usize; DabLayerKind::ALL.len()] {
        &self.layer_counts
    }

    pub fn selected_gpu(&self) -> DabGpu {
        DabGpu::from_dab(self.dabs[self.selected])
    }

    pub fn apply_terrain(&mut self, surface: &SurfaceRaster) {
        for dab in &mut self.dabs {
            let xz = Vec2::new(dab.position.x, dab.position.z);
            let normal = surface.normal_at(xz);
            let tangent = dab.direction - normal * dab.direction.dot(normal);
            dab.position.y = surface.height_at(xz);
            dab.direction = if tangent.length_squared() > 0.0001 {
                tangent.normalize()
            } else {
                Vec3::X
            };
            dab.normal = normal;
            dab.height = 0.025;
        }
    }

    pub fn mutate_selected(&mut self) {
        if self.is_empty() {
            return;
        }

        let dab = &mut self.dabs[self.selected];
        dab.position.x += 0.25;
        dab.position.z += 0.12;
        dab.direction = Vec3::new(-dab.direction.z, 0.0, dab.direction.x).normalize();
        dab.color = if dab.color.y > 0.7 {
            Vec3::new(0.95, 0.22, 0.78)
        } else {
            Vec3::new(0.95, 0.92, 0.18)
        };
        dab.secondary_color = (dab.color * 1.04).min(Vec3::ONE);
        dab.seed += 0.25;
        self.revision += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Dab, DabAppendReport, DabBatch, DabDynamics, DabGpu, DabLodProfile, DabSemantics,
        DabSunShadeProfile, quantize_brush_cell,
    };
    use crate::engine::world::WorldDefinition;

    fn test_dab() -> Dab {
        Dab {
            position: glam::Vec3::ZERO,
            direction: glam::Vec3::Z,
            size: glam::Vec2::ONE,
            color: glam::Vec3::ONE,
            secondary_color: glam::Vec3::ONE,
            seed: 0.0,
            brush_cell: 0.0,
            normal: glam::Vec3::Y,
            height: 0.0,
            semantics: DabSemantics::surface_laid(),
            dynamics: DabDynamics::stationary(),
        }
    }

    #[test]
    fn static_append_has_no_hidden_global_truncation() {
        let definition = WorldDefinition::autumn_stage1();
        let mut batch = DabBatch::new(definition.generation(), 0, definition.config);
        let input = vec![test_dab(); 200_001];

        let report = batch.append_layer(super::DabLayerKind::Compatibility, input);

        assert_eq!(
            report,
            DabAppendReport {
                layer: Some(super::DabLayerKind::Compatibility),
                requested: 200_001,
                appended: 200_001,
                dropped: 0,
            }
        );
        assert_eq!(batch.len(), 200_001);
    }

    #[test]
    fn surface_semantics_are_present_in_gpu_instance_data() {
        let gpu = DabGpu::from_dab(test_dab());

        assert_eq!(gpu.semantics, [0.0, 1.0, 1.0, 1.0]);
        assert_eq!(gpu.effects, [0.0, 0.0, 0.0, 0.0]);
        assert_eq!(gpu.screen_limits, [1.5, 4_000.0, 1.5, 4_000.0]);
        assert_eq!(gpu.dynamic, [0.0, 0.0, 0.0, 0.0]);
        assert_eq!(gpu.gust_pale_back_threshold, -1.0);
        assert_eq!(gpu.sun_shade_profile, 0.0);
    }

    #[test]
    fn brush_cells_are_quantized_to_the_atlas_range() {
        assert_eq!(quantize_brush_cell(-1.0), 0.0);
        assert_eq!(quantize_brush_cell(2.99), 2.0);
        assert_eq!(quantize_brush_cell(7.99), 7.0);
        assert_eq!(quantize_brush_cell(12.0), 7.0);

        let mut dab = test_dab();
        dab.brush_cell = 5.75;
        assert_eq!(DabGpu::from_dab(dab).color_cell[3], 5.0);
    }

    #[test]
    fn camera_facing_semantics_preserve_motion_and_screen_bounds() {
        let mut dab = test_dab();
        dab.semantics = DabSemantics::camera_facing()
            .with_screen_bounds(glam::Vec2::new(4.0, 8.0), glam::Vec2::new(120.0, 240.0))
            .with_lod_profile(DabLodProfile::Foliage);
        dab.semantics.spin = 0.35;
        dab.semantics.turnabout = 1.0;
        dab.semantics.base = 1.0;
        dab.dynamics = DabDynamics::wind(0.8, 1.25, 0.6).with_glaze(1.0);

        let gpu = DabGpu::from_dab(dab);

        assert_eq!(gpu.semantics[0], 1.0);
        assert_eq!(gpu.effects[0], 0.35);
        assert_eq!(gpu.effects[1], 1.0);
        assert_eq!(gpu.effects[3], 1.0);
        assert_eq!(gpu.screen_limits, [4.0, 120.0, 8.0, 240.0]);
        assert_eq!(gpu.secondary_color[3], 1.0);
        assert_eq!(gpu.dynamic, [0.8, 1.0, 1.25, 0.6]);
    }

    #[test]
    fn foliage_gust_pale_back_threshold_reaches_the_instance_buffer() {
        let mut dab = test_dab();
        dab.semantics = DabSemantics::camera_facing().with_lod_profile(DabLodProfile::Foliage);
        dab.dynamics = DabDynamics::wind(0.9, 0.4, 1.0).with_gust_pale_back_threshold(0.37);

        let gpu = DabGpu::from_dab(dab);
        let layout = DabGpu::layout();

        assert_eq!(gpu.effects[3], 1.0);
        assert_eq!(gpu.gust_pale_back_threshold, 0.37);
        assert_eq!(layout.array_stride, std::mem::size_of::<DabGpu>() as u64);
        assert_eq!(layout.attributes[9].offset, 144);
        assert_eq!(layout.attributes[9].format, wgpu::VertexFormat::Float32);
        assert_eq!(layout.attributes[10].offset, 148);
        assert_eq!(layout.attributes[10].format, wgpu::VertexFormat::Float32);
    }

    #[test]
    fn floor_sun_shade_profile_reaches_the_instance_buffer() {
        let mut dab = test_dab();
        dab.dynamics = DabDynamics::stationary().with_sun_shade_profile(DabSunShadeProfile::Floor);

        let gpu = DabGpu::from_dab(dab);

        assert_eq!(gpu.sun_shade_profile, 3.0);
    }

    #[test]
    fn dynamic_dab_sun_shade_profile_reaches_the_instance_buffer() {
        let mut dab = test_dab();
        dab.dynamics = DabDynamics::stationary()
            .with_phase(0.73)
            .with_sun_shade_profile(DabSunShadeProfile::KickParticle);

        let gpu = DabGpu::from_dab(dab);

        assert_eq!(gpu.dynamic[2], 0.73);
        assert_eq!(gpu.sun_shade_profile, 2.0);
    }

    #[test]
    fn foliage_core_uses_a_distinct_lod_profile() {
        let mut dab = test_dab();
        dab.semantics = DabSemantics::camera_facing().with_lod_profile(DabLodProfile::FoliageCore);

        assert_eq!(DabGpu::from_dab(dab).effects[3], 2.0);
    }

    #[test]
    fn static_floor_uses_a_ring_replacement_lod_profile() {
        let mut dab = test_dab();
        dab.semantics = DabSemantics::surface_laid().with_lod_profile(DabLodProfile::FloorStatic);

        assert_eq!(DabGpu::from_dab(dab).effects[3], 3.0);
    }
}
