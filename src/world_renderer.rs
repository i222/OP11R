use glam::Vec3;

use crate::{
    character::CharacterAdapter, dab::Dab, grid::GridVertex, physics::PlayerSnapshot,
    world_slice::WorldSlice,
};
use wgpu::util::DeviceExt;

pub struct WorldRenderer {
    color_pipeline: wgpu::RenderPipeline,
    shadow_pipeline: wgpu::RenderPipeline,
    vertex_buffer: wgpu::Buffer,
    vertex_count: u32,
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
        slice: &WorldSlice,
        character: CharacterAdapter,
        player: PlayerSnapshot,
    ) -> Self {
        let vertices = slice.vertices();
        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("stage-10-world-slice-vertices"),
            contents: bytemuck::cast_slice(vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let debug_vertices = character.debug_vertices(player, 0.0);
        let debug_vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("stage-10-physics-debug-vertices"),
            contents: bytemuck::cast_slice(&debug_vertices),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        let color_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("stage-10-world-color-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/grid.wgsl").into()),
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
            source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/shadow.wgsl").into()),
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
                blend: Some(wgpu::BlendState::REPLACE),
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
        fragment: None,
        multiview: None,
        cache: None,
    })
}
