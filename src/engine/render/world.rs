//! Engine-owned world GPU adapter.

use crate::{
    engine::character::CharacterAdapter,
    engine::contracts::grid::GridVertex,
    engine::contracts::packets::{GeometryRange, RepresentationRenderPacket, WorldRenderPacket},
    engine::render::{scene_multisample_state, shadow_proxy::ShadowProxyRenderer},
};
use wgpu::util::DeviceExt;

pub struct WorldRenderer {
    color_pipeline: wgpu::RenderPipeline,
    shadow_pipeline: wgpu::RenderPipeline,
    shadow_proxy_renderer: ShadowProxyRenderer,
    vertex_buffer: wgpu::Buffer,
    shadow_vertex_buffer: wgpu::Buffer,
    vertex_count: u32,
    tree_vertices: Vec<GridVertex>,
    representation_revision: u64,
    debug_vertex_buffer: wgpu::Buffer,
    debug_vertex_count: u32,
}

impl WorldRenderer {
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        depth_format: wgpu::TextureFormat,
        sample_count: u32,
        camera_bind_group_layout: &wgpu::BindGroupLayout,
        render_packet: &WorldRenderPacket,
        character: &CharacterAdapter,
    ) -> Self {
        let vertices = render_packet.geometry_vertices();
        let shadow_vertices = static_shadow_vertices(vertices);
        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("stage-10-world-slice-vertices"),
            contents: bytemuck::cast_slice(vertices),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        let shadow_vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("stage-10-world-static-shadow-vertices"),
            contents: bytemuck::cast_slice(&shadow_vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let debug_vertices = character.debug_vertices();
        let debug_vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("stage-10-physics-debug-vertices"),
            contents: bytemuck::cast_slice(&debug_vertices),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        let color_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("stage-10-world-color-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../../../shaders/grid.wgsl").into()),
        });
        let color_pipeline = create_color_pipeline(
            device,
            format,
            depth_format,
            sample_count,
            camera_bind_group_layout,
            &color_shader,
        );
        let shadow_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("stage-10-world-shadow-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../../../shaders/shadow.wgsl").into()),
        });
        let shadow_pipeline = create_shadow_pipeline(
            device,
            depth_format,
            camera_bind_group_layout,
            &shadow_shader,
        );
        let shadow_proxy_renderer = ShadowProxyRenderer::new(
            device,
            camera_bind_group_layout,
            render_packet.shadow_proxies(),
        );

        Self {
            color_pipeline,
            shadow_pipeline,
            shadow_proxy_renderer,
            vertex_buffer,
            shadow_vertex_buffer,
            vertex_count: vertices.len() as u32,
            tree_vertices: vertices.to_vec(),
            representation_revision: 0,
            debug_vertex_buffer,
            debug_vertex_count: debug_vertices.len() as u32,
        }
    }

    pub fn update_debug(&mut self, queue: &wgpu::Queue, character: &CharacterAdapter) {
        let vertices = character.debug_vertices();
        queue.write_buffer(
            &self.debug_vertex_buffer,
            0,
            bytemuck::cast_slice(&vertices),
        );
    }

    /// Applies the shared representation fade to the tree geometry buffer.
    ///
    /// Geometry currently has one authored mesh per registry object, so the
    /// continuous packet value is used as its alpha/visibility weight. The
    /// draw remains one batched call; it does not introduce one draw call per
    /// tree on the older-GPU path.
    pub fn update_representation_lod(
        &mut self,
        queue: &wgpu::Queue,
        ranges: &[GeometryRange],
        packets: &[RepresentationRenderPacket],
        revision: u64,
    ) {
        if self.representation_revision == revision {
            return;
        }
        debug_assert_eq!(ranges.len(), packets.len());
        let mut changed = false;
        for (range, packet) in ranges.iter().zip(packets) {
            let alpha = packet.geometry_weights.visibility.clamp(0.0, 1.0);
            let start = range.start.min(self.tree_vertices.len());
            let end = range
                .start
                .saturating_add(range.count)
                .min(self.tree_vertices.len());
            debug_assert_eq!(
                start, range.start,
                "tree geometry range starts out of bounds"
            );
            debug_assert!(end >= start, "tree geometry range ends before its start");
            for vertex in &mut self.tree_vertices[start..end] {
                if (vertex.alpha - alpha).abs() > f32::EPSILON {
                    vertex.alpha = alpha;
                    changed = true;
                }
            }
        }
        if changed {
            queue.write_buffer(
                &self.vertex_buffer,
                0,
                bytemuck::cast_slice(&self.tree_vertices),
            );
        }
        self.representation_revision = revision;
    }

    pub fn render<'a>(
        &'a self,
        render_pass: &mut wgpu::RenderPass<'a>,
        camera_bind_group: &'a wgpu::BindGroup,
    ) {
        render_pass.set_pipeline(&self.color_pipeline);
        render_pass.set_bind_group(0, camera_bind_group, &[]);
        render_pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
        render_pass.draw(0..self.vertex_count, 0..1);
        render_pass.set_vertex_buffer(0, self.debug_vertex_buffer.slice(..));
        render_pass.draw(0..self.debug_vertex_count, 0..1);
    }

    pub fn render_shadow<'a>(
        &'a self,
        render_pass: &mut wgpu::RenderPass<'a>,
        shadow_camera_bind_group: &'a wgpu::BindGroup,
    ) {
        render_pass.set_pipeline(&self.shadow_pipeline);
        render_pass.set_bind_group(0, shadow_camera_bind_group, &[]);
        render_pass.set_vertex_buffer(0, self.shadow_vertex_buffer.slice(..));
        render_pass.draw(0..self.vertex_count, 0..1);
        self.shadow_proxy_renderer
            .render(render_pass, shadow_camera_bind_group);
    }

    pub fn render_character_shadow<'a>(
        &'a self,
        render_pass: &mut wgpu::RenderPass<'a>,
        shadow_camera_bind_group: &'a wgpu::BindGroup,
    ) {
        render_pass.set_pipeline(&self.shadow_pipeline);
        render_pass.set_bind_group(0, shadow_camera_bind_group, &[]);
        render_pass.set_vertex_buffer(0, self.debug_vertex_buffer.slice(..));
        render_pass.draw(0..self.debug_vertex_count, 0..1);
    }
}

fn static_shadow_vertices(vertices: &[GridVertex]) -> Vec<GridVertex> {
    vertices
        .iter()
        .copied()
        .map(|mut vertex| {
            vertex.alpha = 1.0;
            vertex
        })
        .collect()
}

fn create_color_pipeline(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    sample_count: u32,
    camera_bind_group_layout: &wgpu::BindGroupLayout,
    shader: &wgpu::ShaderModule,
) -> wgpu::RenderPipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("stage-10-world-color-layout"),
        bind_group_layouts: &[camera_bind_group_layout],
        push_constant_ranges: &[],
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("stage-10-world-color-pipeline"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            buffers: &[GridVertex::layout()],
            compilation_options: Default::default(),
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: depth_format,
            depth_write_enabled: true,
            depth_compare: wgpu::CompareFunction::LessEqual,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: scene_multisample_state(sample_count),
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_main"),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        multiview: None,
        cache: None,
    })
}

fn create_shadow_pipeline(
    device: &wgpu::Device,
    depth_format: wgpu::TextureFormat,
    camera_bind_group_layout: &wgpu::BindGroupLayout,
    shader: &wgpu::ShaderModule,
) -> wgpu::RenderPipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("stage-10-world-shadow-layout"),
        bind_group_layouts: &[camera_bind_group_layout],
        push_constant_ranges: &[],
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("stage-10-world-shadow-pipeline"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            buffers: &[GridVertex::layout()],
            compilation_options: Default::default(),
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: depth_format,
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
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_main"),
            targets: &[],
            compilation_options: Default::default(),
        }),
        multiview: None,
        cache: None,
    })
}

#[cfg(test)]
mod tests {
    use super::static_shadow_vertices;
    use crate::engine::contracts::grid::GridVertex;

    #[test]
    fn static_shadow_geometry_does_not_follow_camera_representation_fades() {
        let faded = GridVertex {
            alpha: 0.25,
            ..GridVertex::new([1.0, 2.0, 3.0], [0.2, 0.3, 0.4]).with_normal([0.0, 0.0, 1.0])
        };
        let shadow = static_shadow_vertices(&[faded]);

        assert_eq!(shadow.len(), 1);
        assert_eq!(shadow[0].position, faded.position);
        assert_eq!(shadow[0].color, faded.color);
        assert_eq!(shadow[0].normal, faded.normal);
        assert_eq!(shadow[0].alpha, 1.0);
    }
}
