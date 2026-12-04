//! Instanced ellipsoid proxies for broad static world-shadow casters.

use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use wgpu::util::DeviceExt;

use crate::engine::{contracts::ShadowProxyInstance, render::depth::DEPTH_FORMAT};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ShadowProxyVertex {
    unit_position: [f32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ShadowProxyGpuInstance {
    center: [f32; 3],
    radii: [f32; 3],
}

pub struct ShadowProxyRenderer {
    pipeline: wgpu::RenderPipeline,
    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    instance_buffer: wgpu::Buffer,
    index_count: u32,
    instance_count: u32,
}

impl ShadowProxyRenderer {
    pub fn new(
        device: &wgpu::Device,
        camera_bind_group_layout: &wgpu::BindGroupLayout,
        proxies: &[ShadowProxyInstance],
    ) -> Self {
        let (vertices, indices) = icosphere_subdivided_once();
        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("stage-25-shadow-proxy-icosphere-vertices"),
            contents: bytemuck::cast_slice(&vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("stage-25-shadow-proxy-icosphere-indices"),
            contents: bytemuck::cast_slice(&indices),
            usage: wgpu::BufferUsages::INDEX,
        });

        let gpu_instances: Vec<_> = proxies
            .iter()
            .map(|proxy| ShadowProxyGpuInstance {
                center: proxy.center.to_array(),
                radii: proxy.radii.to_array(),
            })
            .collect();
        let instance_count = gpu_instances.len() as u32;
        let empty_instance = [ShadowProxyGpuInstance::zeroed()];
        let instance_data = if gpu_instances.is_empty() {
            &empty_instance[..]
        } else {
            &gpu_instances
        };
        let instance_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("stage-25-shadow-proxy-instances"),
            contents: bytemuck::cast_slice(instance_data),
            usage: wgpu::BufferUsages::VERTEX,
        });

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("stage-25-shadow-proxy-shader"),
            source: wgpu::ShaderSource::Wgsl(
                include_str!("../../../shaders/shadow_proxy.wgsl").into(),
            ),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("stage-25-shadow-proxy-pipeline-layout"),
            bind_group_layouts: &[camera_bind_group_layout],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("stage-25-shadow-proxy-depth-pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[vertex_layout(), instance_layout()],
                compilation_options: Default::default(),
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState {
                    constant: 2,
                    slope_scale: 2.0,
                    clamp: 0.0,
                },
            }),
            multisample: wgpu::MultisampleState::default(),
            fragment: None,
            multiview: None,
            cache: None,
        });

        Self {
            pipeline,
            vertex_buffer,
            index_buffer,
            instance_buffer,
            index_count: indices.len() as u32,
            instance_count,
        }
    }

    pub fn render<'a>(
        &'a self,
        render_pass: &mut wgpu::RenderPass<'a>,
        camera_bind_group: &'a wgpu::BindGroup,
    ) {
        if self.instance_count == 0 {
            return;
        }
        render_pass.set_pipeline(&self.pipeline);
        render_pass.set_bind_group(0, camera_bind_group, &[]);
        render_pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
        render_pass.set_vertex_buffer(1, self.instance_buffer.slice(..));
        render_pass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint16);
        render_pass.draw_indexed(0..self.index_count, 0, 0..self.instance_count);
    }
}

fn vertex_layout() -> wgpu::VertexBufferLayout<'static> {
    const ATTRIBUTES: [wgpu::VertexAttribute; 1] = wgpu::vertex_attr_array![0 => Float32x3];

    wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<ShadowProxyVertex>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &ATTRIBUTES,
    }
}

fn instance_layout() -> wgpu::VertexBufferLayout<'static> {
    const ATTRIBUTES: [wgpu::VertexAttribute; 2] =
        wgpu::vertex_attr_array![1 => Float32x3, 2 => Float32x3];

    wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<ShadowProxyGpuInstance>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &ATTRIBUTES,
    }
}

fn icosphere_subdivided_once() -> (Vec<ShadowProxyVertex>, Vec<u16>) {
    const PHI: f32 = 1.618_034;
    const FACES: [[u16; 3]; 20] = [
        [0, 11, 5],
        [0, 5, 1],
        [0, 1, 7],
        [0, 7, 10],
        [0, 10, 11],
        [1, 5, 9],
        [5, 11, 4],
        [11, 10, 2],
        [10, 7, 6],
        [7, 1, 8],
        [3, 9, 4],
        [3, 4, 2],
        [3, 2, 6],
        [3, 6, 8],
        [3, 8, 9],
        [4, 9, 5],
        [2, 4, 11],
        [6, 2, 10],
        [8, 6, 7],
        [9, 8, 1],
    ];

    let mut vertices = vec![
        Vec3::new(-1.0, PHI, 0.0),
        Vec3::new(1.0, PHI, 0.0),
        Vec3::new(-1.0, -PHI, 0.0),
        Vec3::new(1.0, -PHI, 0.0),
        Vec3::new(0.0, -1.0, PHI),
        Vec3::new(0.0, 1.0, PHI),
        Vec3::new(0.0, -1.0, -PHI),
        Vec3::new(0.0, 1.0, -PHI),
        Vec3::new(PHI, 0.0, -1.0),
        Vec3::new(PHI, 0.0, 1.0),
        Vec3::new(-PHI, 0.0, -1.0),
        Vec3::new(-PHI, 0.0, 1.0),
    ];
    for vertex in &mut vertices {
        *vertex = vertex.normalize();
    }

    let mut midpoint_cache = HashMap::with_capacity(30);
    let mut indices = Vec::with_capacity(240);
    for [a, b, c] in FACES {
        let ab = midpoint_index(&mut vertices, &mut midpoint_cache, a, b);
        let bc = midpoint_index(&mut vertices, &mut midpoint_cache, b, c);
        let ca = midpoint_index(&mut vertices, &mut midpoint_cache, c, a);
        indices.extend_from_slice(&[a, ab, ca, b, bc, ab, c, ca, bc, ab, bc, ca]);
    }

    (
        vertices
            .into_iter()
            .map(|position| ShadowProxyVertex {
                unit_position: position.to_array(),
            })
            .collect(),
        indices,
    )
}

fn midpoint_index(
    vertices: &mut Vec<Vec3>,
    cache: &mut HashMap<(u16, u16), u16>,
    a: u16,
    b: u16,
) -> u16 {
    let key = (a.min(b), a.max(b));
    if let Some(index) = cache.get(&key) {
        return *index;
    }

    let midpoint = (vertices[usize::from(a)] + vertices[usize::from(b)]).normalize();
    let index = vertices.len() as u16;
    vertices.push(midpoint);
    cache.insert(key, index);
    index
}

#[cfg(test)]
mod tests {
    use super::{ShadowProxyGpuInstance, icosphere_subdivided_once};

    #[test]
    fn shadow_proxy_mesh_matches_the_reference_detail_one_icosphere() {
        let (vertices, indices) = icosphere_subdivided_once();
        assert_eq!(vertices.len(), 42);
        assert_eq!(indices.len(), 240);
        assert!(
            indices
                .iter()
                .all(|index| usize::from(*index) < vertices.len()),
            "all icosphere indices must address a generated vertex",
        );
        assert!(vertices.iter().all(|vertex| {
            let length = vertex
                .unit_position
                .iter()
                .map(|component| component * component)
                .sum::<f32>()
                .sqrt();
            (length - 1.0).abs() < 1e-5
        }));
        assert_eq!(std::mem::size_of::<ShadowProxyGpuInstance>(), 24);
    }
}
