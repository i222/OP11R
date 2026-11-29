use bytemuck::{Pod, Zeroable};
use glam::{Vec2, Vec3};

use crate::terrain::{HEIGHT_SCALE, Terrain};

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct TerrainVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 3],
}

impl TerrainVertex {
    fn new(terrain: &Terrain, x: f32, z: f32) -> Self {
        let height = terrain.height_at(Vec2::new(x, z));
        let normal = terrain.normal_at(Vec2::new(x, z));
        let color = color_for_height(height);

        Self {
            position: [x, height, z],
            normal: normal.to_array(),
            color,
        }
    }

    pub fn layout<'a>() -> wgpu::VertexBufferLayout<'a> {
        const ATTRIBUTES: [wgpu::VertexAttribute; 3] =
            wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x3];

        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<TerrainVertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &ATTRIBUTES,
        }
    }
}

pub fn vertices(terrain: &Terrain) -> Vec<TerrainVertex> {
    let cells = crate::world_config::WORLD_CONFIG.terrain_cells;
    let mut vertices = Vec::with_capacity(cells * cells * 6);
    let step = terrain.extent * 2.0 / cells as f32;

    for z_index in 0..cells {
        let z0 = -terrain.extent + z_index as f32 * step;
        let z1 = z0 + step;

        for x_index in 0..cells {
            let x0 = -terrain.extent + x_index as f32 * step;
            let x1 = x0 + step;
            let south_west = TerrainVertex::new(terrain, x0, z0);
            let south_east = TerrainVertex::new(terrain, x1, z0);
            let north_east = TerrainVertex::new(terrain, x1, z1);
            let north_west = TerrainVertex::new(terrain, x0, z1);

            vertices.extend_from_slice(&[
                south_west, south_east, north_east, south_west, north_east, north_west,
            ]);
        }
    }

    vertices
}

fn color_for_height(height: f32) -> [f32; 3] {
    let normalized = (height / (HEIGHT_SCALE * 0.6)).clamp(-1.0, 1.0);
    let blend = normalized * 0.5 + 0.5;
    let low = Vec3::new(0.07, 0.10, 0.08);
    let high = Vec3::new(0.20, 0.18, 0.10);
    low.lerp(high, blend).to_array()
}
