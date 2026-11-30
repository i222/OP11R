//! Engine-owned world GPU adapter.

use glam::Vec3;

use crate::{
    engine::character::CharacterAdapter,
    engine::contracts::grid::GridVertex,
    engine::{
        contracts::packets::{GeometryRange, RepresentationRenderPacket, WorldRenderPacket},
        paint::Dab,
        physics::PlayerSnapshot,
    },
};
use wgpu::util::DeviceExt;

pub struct WorldRenderer {
    color_pipeline: wgpu::RenderPipeline,
    shadow_pipeline: wgpu::RenderPipeline,
    vertex_buffer: wgpu::Buffer,
    vertex_count: u32,
    tree_vertices: Vec<GridVertex>,
    representation_revision: u64,
    debug_vertex_buffer: wgpu::Buffer,
    debug_vertex_count: u32,
    character: CharacterAdapter,
    animation_distance: f32,
    previous_player_position: Option<Vec3>,
}

impl WorldRenderer {
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        depth_format: wgpu::TextureFormat,
        camera_bind_group_layout: &wgpu::BindGroupLayout,
        render_packet: &WorldRenderPacket,
        character: CharacterAdapter,
        player: PlayerSnapshot,
    ) -> Self {
        let vertices = render_packet.geometry_vertices();
        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("stage-10-world-slice-vertices"),
            contents: bytemuck::cast_slice(vertices),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        let debug_vertices = character.debug_vertices(player, 0.0);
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

        Self {
            color_pipeline,
            shadow_pipeline,
            vertex_buffer,
            vertex_count: vertices.len() as u32,
            tree_vertices: vertices.to_vec(),
            representation_revision: 0,
            debug_vertex_buffer,
            debug_vertex_count: debug_vertices.len() as u32,
            character,
            animation_distance: 0.0,
            previous_player_position: Some(player.position),
        }
    }

    pub fn update_debug(&mut self, queue: &wgpu::Queue, player: PlayerSnapshot) {
        self.advance_animation_distance(player);
        let vertices = self
            .character
            .debug_vertices(player, self.animation_distance);
        queue.write_buffer(
            &self.debug_vertex_buffer,
            0,
            bytemuck::cast_slice(&vertices),
        );
    }

    pub fn pinned_dab(&self, player: PlayerSnapshot) -> Option<Dab> {
        self.character.pinned_dab(player, self.animation_distance)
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

    fn advance_animation_distance(&mut self, player: PlayerSnapshot) {
        let Some(previous_position) = self.previous_player_position.replace(player.position) else {
            return;
        };
        let delta = player.position - previous_position;
        if delta.length_squared() > 1.0 {
            self.animation_distance = 0.0;
            return;
        }
        self.animation_distance += Vec3::new(delta.x, 0.0, delta.z).length();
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
        render_pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
        render_pass.draw(0..self.vertex_count, 0..1);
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

fn create_color_pipeline(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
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
        multisample: wgpu::MultisampleState::default(),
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
