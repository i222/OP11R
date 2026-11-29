use bytemuck::{Pod, Zeroable};
use glam::{Vec2, Vec3};

use crate::{dab_layout, terrain::Terrain};

pub const MAX_DABS: usize = 200_000;
pub const TERRAIN_DAB_COUNT: usize = 0;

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
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct DabGpu {
    pub position_size: [f32; 4],
    pub direction_size: [f32; 4],
    pub color_cell: [f32; 4],
    pub normal_height: [f32; 4],
    pub secondary_color: [f32; 4],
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
            color_cell: [dab.color.x, dab.color.y, dab.color.z, dab.brush_cell],
            normal_height: [dab.normal.x, dab.normal.y, dab.normal.z, dab.height],
            secondary_color: [
                dab.secondary_color.x,
                dab.secondary_color.y,
                dab.secondary_color.z,
                0.0,
            ],
        }
    }

    pub fn layout<'a>() -> wgpu::VertexBufferLayout<'a> {
        const ATTRIBUTES: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![
            0 => Float32x4,
            1 => Float32x4,
            2 => Float32x4,
            3 => Float32x4,
            4 => Float32x4
        ];

        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<DabGpu>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &ATTRIBUTES,
        }
    }
}

pub struct DabBatch {
    dabs: Vec<Dab>,
    selected: usize,
    revision: u64,
}

impl DabBatch {
    pub fn new(seed: u32, count: usize) -> Self {
        let mut dabs = Vec::with_capacity(count);

        for index in 0..count {
            let sample = dab_layout::sample(seed, index as u32);
            if !dab_layout::keep_terrain_sample(seed, index as u32, sample.position) {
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
            });
        }

        Self {
            dabs,
            selected: 0,
            revision: 0,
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

    pub fn extend_static(&mut self, dabs: impl IntoIterator<Item = Dab>) {
        let available = MAX_DABS.saturating_sub(self.dabs.len());
        self.dabs.extend(dabs.into_iter().take(available));
        self.revision += 1;
    }

    pub fn selected_gpu(&self) -> DabGpu {
        DabGpu::from_dab(self.dabs[self.selected])
    }

    pub fn apply_terrain(&mut self, terrain: &Terrain) {
        for dab in &mut self.dabs {
            let xz = Vec2::new(dab.position.x, dab.position.z);
            let normal = terrain.normal_at(xz);
            let tangent = dab.direction - normal * dab.direction.dot(normal);
            dab.position.y = terrain.height_at(xz);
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
