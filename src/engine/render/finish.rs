//! Engine-owned finish GPU adapter.

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use wgpu::util::DeviceExt;

use super::{noise_sheet::noise_sheet_mips, shadow::ShadowRenderer};

const SUN_SHAFT_STEPS: u32 = 22;
const FIGURE_SHAFT_DEPTH_BIAS: f32 = 0.004;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct FinishUniform {
    inverse_view_projection: [[f32; 4]; 4],
    world_light_view_projection: [[f32; 4]; 4],
    figure_light_view_projection: [[f32; 4]; 4],
    camera_position: [f32; 4],
    sun_direction: [f32; 4],
    values: [u32; 4],
    parameters: [f32; 4],
}

struct FinishBindings<'a> {
    scene_view: &'a wgpu::TextureView,
    depth_view: &'a wgpu::TextureView,
    world_shadow_view: &'a wgpu::TextureView,
    figure_shadow_view: &'a wgpu::TextureView,
    noise_view: &'a wgpu::TextureView,
    sampler: &'a wgpu::Sampler,
    noise_sampler: &'a wgpu::Sampler,
    uniform_buffer: &'a wgpu::Buffer,
}

pub struct FinishRenderer {
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    sampler: wgpu::Sampler,
    _noise_texture: wgpu::Texture,
    noise_view: wgpu::TextureView,
    noise_sampler: wgpu::Sampler,
    uniform_buffer: wgpu::Buffer,
    enabled: bool,
    depth_debug: bool,
    shadow_debug: bool,
    sun_shafts_enabled: bool,
    inverse_view_projection: [[f32; 4]; 4],
    camera_position: Vec3,
    world_light_view_projection: Mat4,
    figure_light_view_projection: Mat4,
    sun_direction: Vec3,
    world_depth_bias: f32,
    shadows_enabled: bool,
}

impl FinishRenderer {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        scene_view: &wgpu::TextureView,
        depth_view: &wgpu::TextureView,
        shadow_renderer: &ShadowRenderer,
        sun_shafts_enabled: bool,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("stage-06-finish-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../../../shaders/finish.wgsl").into()),
        });
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("stage-06-finish-bind-group-layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 6,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 7,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("stage-06-finish-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let noise_mips = noise_sheet_mips();
        let noise_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("stage-06-finish-noise-sheet"),
            size: wgpu::Extent3d {
                width: noise_mips[0].size,
                height: noise_mips[0].size,
                depth_or_array_layers: 1,
            },
            mip_level_count: noise_mips.len() as u32,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        for (mip_level, mip) in noise_mips.iter().enumerate() {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &noise_texture,
                    mip_level: mip_level as u32,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &mip.rgba,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(mip.size * 4),
                    rows_per_image: Some(mip.size),
                },
                wgpu::Extent3d {
                    width: mip.size,
                    height: mip.size,
                    depth_or_array_layers: 1,
                },
            );
        }
        let noise_view = noise_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let noise_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("stage-06-finish-noise-sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let world_light_view_projection = shadow_renderer.world_light_view_projection();
        let figure_light_view_projection = shadow_renderer.figure_light_view_projection();
        let sun_direction = shadow_renderer.sun_direction();
        let world_depth_bias = shadow_renderer.depth_bias();
        let shadows_enabled = shadow_renderer.is_enabled();
        let uniform_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("stage-06-finish-settings"),
            contents: bytemuck::bytes_of(&FinishUniform {
                inverse_view_projection: Mat4::IDENTITY.to_cols_array_2d(),
                world_light_view_projection: world_light_view_projection.to_cols_array_2d(),
                figure_light_view_projection: figure_light_view_projection.to_cols_array_2d(),
                camera_position: [0.0, 0.0, 0.0, 1.0],
                sun_direction: [sun_direction.x, sun_direction.y, sun_direction.z, 0.0],
                values: [0, 0, 0, sun_shafts_enabled as u32],
                parameters: [
                    world_depth_bias,
                    FIGURE_SHAFT_DEPTH_BIAS,
                    shadows_enabled as u8 as f32,
                    SUN_SHAFT_STEPS as f32,
                ],
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let bind_group = create_bind_group(
            device,
            &bind_group_layout,
            FinishBindings {
                scene_view,
                depth_view,
                world_shadow_view: shadow_renderer.shadow_view(),
                figure_shadow_view: shadow_renderer.figure_shadow_view(),
                noise_view: &noise_view,
                sampler: &sampler,
                noise_sampler: &noise_sampler,
                uniform_buffer: &uniform_buffer,
            },
        );
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("stage-06-finish-pipeline-layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("stage-06-finish-pipeline"),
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
            depth_stencil: None,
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
            sampler,
            _noise_texture: noise_texture,
            noise_view,
            noise_sampler,
            uniform_buffer,
            enabled: false,
            depth_debug: false,
            shadow_debug: false,
            sun_shafts_enabled,
            inverse_view_projection: Mat4::IDENTITY.to_cols_array_2d(),
            camera_position: Vec3::ZERO,
            world_light_view_projection,
            figure_light_view_projection,
            sun_direction,
            world_depth_bias,
            shadows_enabled,
        }
    }

    pub fn resize_scene(
        &mut self,
        device: &wgpu::Device,
        scene_view: &wgpu::TextureView,
        depth_view: &wgpu::TextureView,
        shadow_renderer: &ShadowRenderer,
    ) {
        let layout = self.pipeline.get_bind_group_layout(0);
        self.bind_group = create_bind_group(
            device,
            &layout,
            FinishBindings {
                scene_view,
                depth_view,
                world_shadow_view: shadow_renderer.shadow_view(),
                figure_shadow_view: shadow_renderer.figure_shadow_view(),
                noise_view: &self.noise_view,
                sampler: &self.sampler,
                noise_sampler: &self.noise_sampler,
                uniform_buffer: &self.uniform_buffer,
            },
        );
    }

    pub fn toggle(&mut self, queue: &wgpu::Queue) {
        self.set_enabled(queue, !self.enabled);
    }

    pub fn toggle_depth_debug(&mut self, queue: &wgpu::Queue) {
        self.depth_debug = !self.depth_debug;
        if self.depth_debug {
            self.shadow_debug = false;
        }
        self.write_uniform(queue);
    }

    pub fn toggle_shadow_debug(&mut self, queue: &wgpu::Queue) {
        self.shadow_debug = !self.shadow_debug;
        if self.shadow_debug {
            self.depth_debug = false;
        }
        self.write_uniform(queue);
    }

    pub fn update_camera(
        &mut self,
        queue: &wgpu::Queue,
        inverse_view_projection: Mat4,
        camera_position: Vec3,
        shadow_renderer: &ShadowRenderer,
    ) {
        self.inverse_view_projection = inverse_view_projection.to_cols_array_2d();
        self.camera_position = camera_position;
        self.world_light_view_projection = shadow_renderer.world_light_view_projection();
        self.figure_light_view_projection = shadow_renderer.figure_light_view_projection();
        self.sun_direction = shadow_renderer.sun_direction();
        self.world_depth_bias = shadow_renderer.depth_bias();
        self.shadows_enabled = shadow_renderer.is_enabled();
        self.write_uniform(queue);
    }

    pub fn sun_shafts_enabled(&self) -> bool {
        self.sun_shafts_enabled
    }

    pub fn mode_label(&self) -> &'static str {
        if self.shadow_debug {
            "shadow-map"
        } else if self.depth_debug {
            "depth"
        } else if self.enabled {
            "finished"
        } else {
            "raw"
        }
    }

    pub fn render<'a>(&'a self, render_pass: &mut wgpu::RenderPass<'a>) {
        render_pass.set_pipeline(&self.pipeline);
        render_pass.set_bind_group(0, &self.bind_group, &[]);
        render_pass.draw(0..3, 0..1);
    }

    fn set_enabled(&mut self, queue: &wgpu::Queue, enabled: bool) {
        self.enabled = enabled;
        self.write_uniform(queue);
    }

    fn write_uniform(&self, queue: &wgpu::Queue) {
        queue.write_buffer(
            &self.uniform_buffer,
            0,
            bytemuck::bytes_of(&FinishUniform {
                inverse_view_projection: self.inverse_view_projection,
                world_light_view_projection: self.world_light_view_projection.to_cols_array_2d(),
                figure_light_view_projection: self.figure_light_view_projection.to_cols_array_2d(),
                camera_position: [
                    self.camera_position.x,
                    self.camera_position.y,
                    self.camera_position.z,
                    1.0,
                ],
                sun_direction: [
                    self.sun_direction.x,
                    self.sun_direction.y,
                    self.sun_direction.z,
                    0.0,
                ],
                values: [
                    self.enabled as u32,
                    self.depth_debug as u32,
                    self.shadow_debug as u32,
                    self.sun_shafts_enabled as u32,
                ],
                parameters: [
                    self.world_depth_bias,
                    FIGURE_SHAFT_DEPTH_BIAS,
                    self.shadows_enabled as u8 as f32,
                    SUN_SHAFT_STEPS as f32,
                ],
            }),
        );
    }
}

fn create_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    bindings: FinishBindings<'_>,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("stage-06-finish-bind-group"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(bindings.scene_view),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(bindings.depth_view),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::TextureView(bindings.world_shadow_view),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: wgpu::BindingResource::TextureView(bindings.figure_shadow_view),
            },
            wgpu::BindGroupEntry {
                binding: 6,
                resource: wgpu::BindingResource::TextureView(bindings.noise_view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(bindings.sampler),
            },
            wgpu::BindGroupEntry {
                binding: 7,
                resource: wgpu::BindingResource::Sampler(bindings.noise_sampler),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: bindings.uniform_buffer.as_entire_binding(),
            },
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::{FinishUniform, SUN_SHAFT_STEPS};

    #[test]
    fn finish_uniform_matches_the_wgsl_layout() {
        assert_eq!(std::mem::size_of::<FinishUniform>(), 256);
    }

    #[test]
    fn sun_shafts_use_the_reference_step_count() {
        assert_eq!(SUN_SHAFT_STEPS, 22);
    }
}
