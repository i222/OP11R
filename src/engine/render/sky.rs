//! Engine-owned sky GPU adapter.

use bytemuck::{Pod, Zeroable};
use glam::Mat4;
use wgpu::util::DeviceExt;

use crate::{
    app::config::ClearPreset,
    engine::render::depth::DEPTH_FORMAT,
    engine::render::scene_multisample_state,
    engine::{camera::CameraUniform, paint::render_frame::WorldRenderFrame},
};

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct SkyUniform {
    inverse_view_projection: [[f32; 4]; 4],
    view_projection: [[f32; 4]; 4],
    camera_position: [f32; 4],
    camera_right: [f32; 4],
    camera_up: [f32; 4],
    viewport: [f32; 4],
    projection: [f32; 4],
    top_color: [f32; 4],
    horizon_color: [f32; 4],
    sun: [f32; 4],
    haze: [f32; 4],
    haze_sun: [f32; 4],
    haze_params: [f32; 4],
}

pub struct SkyRenderer {
    background_pipeline: wgpu::RenderPipeline,
    stroke_pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    uniform_buffer: wgpu::Buffer,
    settings: SkyUniform,
    stroke_buffer: wgpu::Buffer,
    stroke_count: u32,
}

const SKY_STROKE_ATTRIBUTES: [wgpu::VertexAttribute; 1] = wgpu::vertex_attr_array![0 => Float32x4];

impl SkyRenderer {
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        sample_count: u32,
        clear: ClearPreset,
        world: WorldRenderFrame,
        brush_bind_group_layout: &wgpu::BindGroupLayout,
        strokes: &[[f32; 4]],
    ) -> Self {
        let settings = SkyUniform::for_clear(clear, world);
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
        let background_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("stage-06-sky-background-pipeline-layout"),
                bind_group_layouts: &[&bind_group_layout],
                push_constant_ranges: &[],
            });
        let background_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("stage-06-sky-background-pipeline"),
            layout: Some(&background_pipeline_layout),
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
            depth_stencil: Some(sky_depth_state()),
            multisample: scene_multisample_state(sample_count),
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
        let stroke_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("stage-06-sky-stroke-pipeline-layout"),
                bind_group_layouts: &[&bind_group_layout, brush_bind_group_layout],
                push_constant_ranges: &[],
            });
        let stroke_vertex_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<[f32; 4]>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &SKY_STROKE_ATTRIBUTES,
        };
        let stroke_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("stage-06-sky-stroke-pipeline"),
            layout: Some(&stroke_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_stroke"),
                buffers: &[stroke_vertex_layout],
                compilation_options: Default::default(),
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: Some(sky_depth_state()),
            multisample: scene_multisample_state(sample_count),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_stroke"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            multiview: None,
            cache: None,
        });
        let empty_stroke = [[0.0_f32; 4]];
        let stroke_data = if strokes.is_empty() {
            bytemuck::cast_slice(&empty_stroke)
        } else {
            bytemuck::cast_slice(strokes)
        };
        let stroke_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("stage-06-sky-strokes"),
            contents: stroke_data,
            usage: wgpu::BufferUsages::VERTEX,
        });

        Self {
            background_pipeline,
            stroke_pipeline,
            bind_group,
            uniform_buffer,
            settings,
            stroke_buffer,
            stroke_count: strokes.len().min(u32::MAX as usize) as u32,
        }
    }

    pub fn update_camera(
        &self,
        queue: &wgpu::Queue,
        inverse_view_projection: Mat4,
        camera: &CameraUniform,
        pixel_scale: f32,
        world: WorldRenderFrame,
    ) {
        let mut settings = self.settings;
        settings.inverse_view_projection = inverse_view_projection.to_cols_array_2d();
        settings.view_projection = camera.view_projection;
        settings.camera_position = camera.camera_position;
        settings.camera_right = camera.camera_right;
        settings.camera_up = camera.camera_up;
        settings.viewport = camera.viewport;
        settings.projection[0] = pixel_scale;
        settings.set_world(world);
        queue.write_buffer(&self.uniform_buffer, 0, bytemuck::bytes_of(&settings));
    }

    pub fn set_clear(&mut self, queue: &wgpu::Queue, clear: ClearPreset) {
        self.settings.set_clear(clear);
        queue.write_buffer(&self.uniform_buffer, 0, bytemuck::bytes_of(&self.settings));
    }

    pub fn render<'a>(
        &'a self,
        render_pass: &mut wgpu::RenderPass<'a>,
        brush_bind_group: &'a wgpu::BindGroup,
    ) {
        render_pass.set_pipeline(&self.background_pipeline);
        render_pass.set_bind_group(0, &self.bind_group, &[]);
        render_pass.draw(0..3, 0..1);
        if self.stroke_count == 0 {
            return;
        }

        render_pass.set_pipeline(&self.stroke_pipeline);
        render_pass.set_bind_group(0, &self.bind_group, &[]);
        render_pass.set_bind_group(1, brush_bind_group, &[]);
        render_pass.set_vertex_buffer(0, self.stroke_buffer.slice(..));
        render_pass.draw(0..6, 0..self.stroke_count);
    }

    pub fn stroke_count(&self) -> u32 {
        self.stroke_count
    }
}

fn sky_depth_state() -> wgpu::DepthStencilState {
    wgpu::DepthStencilState {
        format: DEPTH_FORMAT,
        depth_write_enabled: false,
        depth_compare: wgpu::CompareFunction::Always,
        stencil: wgpu::StencilState::default(),
        bias: wgpu::DepthBiasState::default(),
    }
}

impl SkyUniform {
    fn for_clear(_clear: ClearPreset, world: WorldRenderFrame) -> Self {
        let top_color = [0.56, 0.68, 0.84, 1.0];
        let horizon_color = [0.60, 0.60, 0.67, 1.0];
        let sun_intensity = 0.90;

        Self {
            inverse_view_projection: Mat4::IDENTITY.to_cols_array_2d(),
            view_projection: Mat4::IDENTITY.to_cols_array_2d(),
            camera_position: [0.0, 0.0, 0.0, 1.0],
            camera_right: [1.0, 0.0, 0.0, 0.0],
            camera_up: [0.0, 1.0, 0.0, 0.0],
            viewport: [1.0, 1.0, 0.0, 0.0],
            projection: [0.001, 0.0, 0.0, 0.0],
            top_color,
            horizon_color,
            sun: [
                world.sun_direction[0],
                world.sun_direction[1],
                world.sun_direction[2],
                sun_intensity,
            ],
            haze: world.haze,
            haze_sun: world.haze_sun,
            haze_params: world.haze_params,
        }
    }

    fn set_world(&mut self, world: WorldRenderFrame) {
        self.sun[..3].copy_from_slice(&world.sun_direction);
        self.haze = world.haze;
        self.haze_sun = world.haze_sun;
        self.haze_params = world.haze_params;
    }

    fn set_clear(&mut self, _clear: ClearPreset) {
        self.top_color = [0.56, 0.68, 0.84, 1.0];
        self.horizon_color = [0.60, 0.60, 0.67, 1.0];
    }
}

#[cfg(test)]
mod tests {
    use super::SkyUniform;
    use crate::{app::config::ClearPreset, engine::paint::WorldRenderFrame};

    #[test]
    fn sky_uses_the_world_sun_and_keeps_its_existing_glow_strength() {
        let world = WorldRenderFrame {
            sun_direction: [1.0, 0.0, 0.0],
            ..WorldRenderFrame::default()
        };
        let settings = SkyUniform::for_clear(ClearPreset::WARM, world);

        assert_eq!(settings.sun, [1.0, 0.0, 0.0, 0.90]);
    }
}
