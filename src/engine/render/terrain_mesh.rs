use bytemuck::{Pod, Zeroable};
use glam::{Vec2, Vec3};

use crate::{engine::contracts::surface::HEIGHT_SCALE, engine::contracts::surface::SurfaceRaster};

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct TerrainVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 3],
    pub surface_uv: [f32; 2],
}

impl TerrainVertex {
    fn new(surface: &SurfaceRaster, x: f32, z: f32) -> Self {
        let position = Vec2::new(x, z);
        let height = surface.height_at(position);
        let normal = surface.normal_at(position);
        let color = color_for_height(height);
        let surface_uv = [
            x / (surface.extent() * 2.0) + 0.5,
            z / (surface.extent() * 2.0) + 0.5,
        ];

        Self {
            position: [x, height, z],
            normal: normal.to_array(),
            color,
            surface_uv,
        }
    }

    pub fn layout<'a>() -> wgpu::VertexBufferLayout<'a> {
        const ATTRIBUTES: [wgpu::VertexAttribute; 4] = wgpu::vertex_attr_array![
            0 => Float32x3,
            1 => Float32x3,
            2 => Float32x3,
            3 => Float32x2
        ];

        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<TerrainVertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &ATTRIBUTES,
        }
    }
}

pub fn vertices(surface: &SurfaceRaster, cells: usize) -> Vec<TerrainVertex> {
    assert!(cells > 0, "terrain mesh requires at least one cell");
    let cells_usize = cells;
    let mut vertices = Vec::with_capacity(cells_usize * cells_usize * 6);
    let step = surface.extent() * 2.0 / cells as f32;

    for z_index in 0..cells {
        let z0 = -surface.extent() + z_index as f32 * step;
        let z1 = z0 + step;

        for x_index in 0..cells {
            let x0 = -surface.extent() + x_index as f32 * step;
            let x1 = x0 + step;
            let south_west = TerrainVertex::new(surface, x0, z0);
            let south_east = TerrainVertex::new(surface, x1, z0);
            let north_east = TerrainVertex::new(surface, x1, z1);
            let north_west = TerrainVertex::new(surface, x0, z1);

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
