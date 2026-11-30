//! Engine-owned sky GPU adapter.

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use wgpu::util::DeviceExt;

use crate::{
    app::config::ClearPreset, engine::paint::render_frame::WorldRenderFrame,
    engine::render::depth::DEPTH_FORMAT,
};

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct SkyUniform {
    inverse_view_projection: [[f32; 4]; 4],
    camera_position: [f32; 4],
    top_color: [f32; 4],
    horizon_color: [f32; 4],
    sun: [f32; 4],
    haze: [f32; 4],
    haze_sun: [f32; 4],
    haze_params: [f32; 4],
}

pub struct SkyRenderer {
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    uniform_buffer: wgpu::Buffer,
    settings: SkyUniform,
}

impl SkyRenderer {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat, clear: ClearPreset) -> Self {
        let settings = SkyUniform::for_clear(clear);
        let uniform_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("stage-06-sky-settings"),
            contents: bytemuck::bytes_of(&settings),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("stage-06-sky-bind-group-layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("stage-06-sky-bind-group"),
            layout: &bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buffer.as_entire_binding(),
            }],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("stage-06-sky-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../../../shaders/sky.wgsl").into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("stage-06-sky-pipeline-layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("stage-06-sky-pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::Always,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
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
        });

        Self {
            pipeline,
            bind_group,
            uniform_buffer,
            settings,
        }
    }

    pub fn update_camera(
        &self,
        queue: &wgpu::Queue,
        inverse_view_projection: Mat4,
        camera_position: Vec3,
        world: WorldRenderFrame,
    ) {
        let mut settings = self.settings;
        settings.inverse_view_projection = inverse_view_projection.to_cols_array_2d();
        settings.camera_position = [camera_position.x, camera_position.y, camera_position.z, 1.0];
        settings.haze = world.haze;
        settings.haze_sun = world.haze_sun;
        settings.haze_params = world.haze_params;
        queue.write_buffer(&self.uniform_buffer, 0, bytemuck::bytes_of(&settings));
    }

    pub fn set_clear(&mut self, queue: &wgpu::Queue, clear: ClearPreset) {
        self.settings = SkyUniform::for_clear(clear);
        queue.write_buffer(&self.uniform_buffer, 0, bytemuck::bytes_of(&self.settings));
    }

    pub fn render<'a>(&'a self, render_pass: &mut wgpu::RenderPass<'a>) {
        render_pass.set_pipeline(&self.pipeline);
        render_pass.set_bind_group(0, &self.bind_group, &[]);
        render_pass.draw(0..3, 0..1);
    }
}

impl SkyUniform {
    fn for_clear(_clear: ClearPreset) -> Self {
        let top_color = [0.56, 0.68, 0.84, 1.0];
        let horizon_color = [0.60, 0.60, 0.67, 1.0];
        let sun_intensity = 0.90;
        let sun_direction = glam::Vec3::new(-0.44, 0.50, -0.75).normalize();

        Self {
            inverse_view_projection: Mat4::IDENTITY.to_cols_array_2d(),
            camera_position: [0.0, 0.0, 0.0, 1.0],
            top_color,
            horizon_color,
            sun: [
                sun_direction.x,
                sun_direction.y,
                sun_direction.z,
                sun_intensity,
            ],
            haze: [0.60, 0.60, 0.67, 0.0075],
            haze_sun: [1.0, 0.89, 0.62, 0.10],
            haze_params: [50.0, 0.0, 0.0, 1.0],
        }
    }
}
