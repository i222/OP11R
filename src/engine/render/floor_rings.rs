//! GPU-generated carpet rings: stable dab identity, surface placement and
//! quality culling are evaluated per instance without a camera-driven CPU
//! dab array.

use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use wgpu::util::DeviceExt;

use crate::engine::{contracts::surface::SurfaceRaster, runtime::RingGridSpec};

use super::noise_sheet::noise_sheet_mips;
use super::scene_multisample_state;

#[derive(Clone, Copy, Debug)]
pub(crate) struct FloorRingPalette {
    pub light: [Vec3; 6],
    pub middle: [Vec3; 6],
    pub shade: [Vec3; 6],
}

pub(crate) struct FloorRingConfig<'a> {
    pub surface: &'a SurfaceRaster,
    pub sun: Vec3,
    pub carpet_spec: RingGridSpec,
    pub growth_spec: RingGridSpec,
    pub floor_density: f32,
    pub palette: FloorRingPalette,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct FloorRingUniform {
    /// extent, resolution, finest cell size, floor-density threshold
    surface: [f32; 4],
    /// scene-owned material sun direction
    sun: [f32; 4],
    /// grid side, dabs per cell, level count, reference near distance
    topology: [f32; 4],
    /// reference min-pixels x/y and max-pixels x/y
    screen: [f32; 4],
    /// brush-cell start/count, independent-dab flag, reserved
    brush: [f32; 4],
    litter_light: [[f32; 4]; 6],
    litter_middle: [[f32; 4]; 6],
    litter_shade: [[f32; 4]; 6],
}

impl FloorRingUniform {
    fn new(config: &FloorRingConfig<'_>, spec: RingGridSpec, seed_salt: f32) -> Self {
        Self {
            surface: [
                config.surface.extent(),
                config.surface.resolution() as f32,
                spec.finest_cell_size,
                config.floor_density.clamp(0.05, 1.0),
            ],
            sun: [config.sun.x, config.sun.y, config.sun.z, 1.0],
            topology: [
                spec.cells_per_side as f32,
                spec.dabs_per_cell as f32,
                f32::from(spec.levels),
                spec.near_distance(),
            ],
            screen: [
                spec.min_pixels.x,
                spec.min_pixels.y,
                spec.max_pixels.x,
                spec.max_pixels.y,
            ],
            brush: [
                spec.brush_cells[0],
                spec.brush_cells[1],
                if spec.independent_dabs { 1.0 } else { 0.0 },
                seed_salt,
            ],
            litter_light: palette_uniform(config.palette.light),
            litter_middle: palette_uniform(config.palette.middle),
            litter_shade: palette_uniform(config.palette.shade),
        }
    }
}

fn palette_uniform(colors: [Vec3; 6]) -> [[f32; 4]; 6] {
    colors.map(|color| [color.x, color.y, color.z, 0.0])
}

pub(crate) struct FloorRingRenderer {
    pipeline: wgpu::RenderPipeline,
    growth_pipeline: wgpu::RenderPipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    bind_group: wgpu::BindGroup,
    growth_bind_group: wgpu::BindGroup,
    index_buffer: wgpu::Buffer,
    _settings_buffer: wgpu::Buffer,
    _growth_settings_buffer: wgpu::Buffer,
    _height_texture: wgpu::Texture,
    _height_view: wgpu::TextureView,
    _classification_texture: wgpu::Texture,
    _classification_view: wgpu::TextureView,
    _noise_texture: wgpu::Texture,
    _noise_view: wgpu::TextureView,
    _noise_sampler: wgpu::Sampler,
    instance_count: u32,
    growth_instance_count: u32,
}

impl FloorRingRenderer {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        depth_format: wgpu::TextureFormat,
        sample_count: u32,
        camera_bind_group_layout: &wgpu::BindGroupLayout,
        brush_bind_group_layout: &wgpu::BindGroupLayout,
        shadow_bind_group_layout: &wgpu::BindGroupLayout,
        shader: &wgpu::ShaderModule,
        config: FloorRingConfig<'_>,
    ) -> Self {
        let surface = config.surface;
        let resolution = surface.resolution();
        let extent = wgpu::Extent3d {
            width: resolution,
            height: resolution,
            depth_or_array_layers: 1,
        };

        let height_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("stage-19-floor-height-map"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &height_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            bytemuck::cast_slice(surface.heights()),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(resolution * std::mem::size_of::<f32>() as u32),
                rows_per_image: Some(resolution),
            },
            extent,
        );
        let height_view = height_texture.create_view(&wgpu::TextureViewDescriptor::default());

        let classification_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("stage-19-floor-classification-map"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &classification_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            bytemuck::cast_slice(surface.classification_rgba()),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(resolution * 4),
                rows_per_image: Some(resolution),
            },
            extent,
        );
        let classification_view =
            classification_texture.create_view(&wgpu::TextureViewDescriptor::default());

        let noise_mips = noise_sheet_mips();
        let noise_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("stage-19-floor-noise-sheet"),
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
            label: Some("stage-19-floor-noise-sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let settings = FloorRingUniform::new(&config, config.carpet_spec, 0.0);
        let settings_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("stage-19-floor-ring-settings"),
            contents: bytemuck::bytes_of(&settings),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let growth_settings = FloorRingUniform::new(&config, config.growth_spec, 40.0);
        let growth_settings_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("stage-20-floor-growth-settings"),
            contents: bytemuck::bytes_of(&growth_settings),
            usage: wgpu::BufferUsages::UNIFORM,
        });

        let floor_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("stage-19-floor-ring-bind-group-layout"),
                entries: &[
                    texture_layout_entry(0, wgpu::TextureSampleType::Float { filterable: false }),
                    texture_layout_entry(1, wgpu::TextureSampleType::Float { filterable: true }),
                    texture_layout_entry(2, wgpu::TextureSampleType::Float { filterable: true }),
                    wgpu::BindGroupLayoutEntry {
                        binding: 3,
                        visibility: wgpu::ShaderStages::VERTEX,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 4,
                        visibility: wgpu::ShaderStages::VERTEX,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                        count: None,
                    },
                ],
            });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("stage-19-floor-ring-bind-group"),
            layout: &floor_bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&height_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&classification_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&noise_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&noise_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: settings_buffer.as_entire_binding(),
                },
            ],
        });
        let growth_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("stage-20-floor-growth-bind-group"),
            layout: &floor_bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&height_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&classification_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&noise_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&noise_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: growth_settings_buffer.as_entire_binding(),
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("stage-19-floor-ring-pipeline-layout"),
            bind_group_layouts: &[
                camera_bind_group_layout,
                brush_bind_group_layout,
                shadow_bind_group_layout,
                &floor_bind_group_layout,
            ],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("stage-19-procedural-carpet-ring-pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("floor_ring_vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth_format,
                depth_write_enabled: false,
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
        });
        let growth_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("stage-20-procedural-growth-ring-pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("floor_growth_vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth_format,
                depth_write_enabled: false,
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
        });
        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("stage-19-floor-ring-quad-indices"),
            contents: bytemuck::cast_slice(&[0_u16, 1, 2, 0, 2, 3]),
            usage: wgpu::BufferUsages::INDEX,
        });

        let instance_count = config
            .carpet_spec
            .total_instance_slots()
            .min(u64::from(u32::MAX)) as u32;
        let growth_instance_count = config
            .growth_spec
            .total_instance_slots()
            .min(u64::from(u32::MAX)) as u32;
        Self {
            pipeline,
            growth_pipeline,
            bind_group_layout: floor_bind_group_layout,
            bind_group,
            growth_bind_group,
            index_buffer,
            _settings_buffer: settings_buffer,
            _growth_settings_buffer: growth_settings_buffer,
            _height_texture: height_texture,
            _height_view: height_view,
            _classification_texture: classification_texture,
            _classification_view: classification_view,
            _noise_texture: noise_texture,
            _noise_view: noise_view,
            _noise_sampler: noise_sampler,
            instance_count,
            growth_instance_count,
        }
    }

    pub(crate) fn render<'a>(&'a self, render_pass: &mut wgpu::RenderPass<'a>) {
        if self.instance_count == 0 && self.growth_instance_count == 0 {
            return;
        }
        render_pass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint16);
        if self.instance_count > 0 {
            render_pass.set_pipeline(&self.pipeline);
            render_pass.set_bind_group(3, &self.bind_group, &[]);
            render_pass.draw_indexed(0..6, 0, 0..self.instance_count);
        }
        if self.growth_instance_count > 0 {
            render_pass.set_pipeline(&self.growth_pipeline);
            render_pass.set_bind_group(3, &self.growth_bind_group, &[]);
            render_pass.draw_indexed(0..6, 0, 0..self.growth_instance_count);
        }
    }

    pub(crate) fn instance_count(&self) -> u32 {
        self.instance_count
    }

    pub(crate) fn growth_instance_count(&self) -> u32 {
        self.growth_instance_count
    }

    pub(crate) fn bind_group_layout(&self) -> &wgpu::BindGroupLayout {
        &self.bind_group_layout
    }

    pub(crate) fn bind_group(&self) -> &wgpu::BindGroup {
        &self.bind_group
    }
}

fn texture_layout_entry(
    binding: u32,
    sample_type: wgpu::TextureSampleType,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::VERTEX,
        ty: wgpu::BindingType::Texture {
            sample_type,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}
