//! Engine-owned terrain GPU adapter.

use crate::{
    engine::contracts::surface::SurfaceRaster,
    engine::render::scene_multisample_state,
    engine::render::terrain_mesh::{self, TerrainVertex},
};
use wgpu::util::DeviceExt;

pub struct TerrainSurfaceData<'a> {
    surface: &'a SurfaceRaster,
    mesh_cells: usize,
    classification_texture: wgpu::Texture,
    classification_view: wgpu::TextureView,
    classification_sampler: wgpu::Sampler,
}

impl<'a> TerrainSurfaceData<'a> {
    pub fn upload(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        surface: &'a SurfaceRaster,
        mesh_cells: usize,
    ) -> Self {
        let classification_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("stage-12-surface-classification"),
            size: wgpu::Extent3d {
                width: surface.resolution(),
                height: surface.resolution(),
                depth_or_array_layers: 1,
            },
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
                bytes_per_row: Some(surface.resolution() * 4),
                rows_per_image: Some(surface.resolution()),
            },
            wgpu::Extent3d {
                width: surface.resolution(),
                height: surface.resolution(),
                depth_or_array_layers: 1,
            },
        );
        let classification_view =
            classification_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let classification_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("stage-12-surface-classification-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });

        Self {
            surface,
            mesh_cells,
            classification_texture,
            classification_view,
            classification_sampler,
        }
    }
}

pub struct TerrainRenderer {
    pipeline: wgpu::RenderPipeline,
    vertex_buffer: wgpu::Buffer,
    vertex_count: u32,
    shadow_bind_group: wgpu::BindGroup,
    classification_bind_group: wgpu::BindGroup,
    _classification_texture: wgpu::Texture,
    _classification_view: wgpu::TextureView,
    _classification_sampler: wgpu::Sampler,
}

impl TerrainRenderer {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        depth_format: wgpu::TextureFormat,
        sample_count: u32,
        camera_bind_group_layout: &wgpu::BindGroupLayout,
        shadow_bind_group_layout: &wgpu::BindGroupLayout,
        shadow_bind_group: &wgpu::BindGroup,
        surface_data: TerrainSurfaceData<'_>,
    ) -> Self {
        let TerrainSurfaceData {
            surface,
            mesh_cells,
            classification_texture,
            classification_view,
            classification_sampler,
        } = surface_data;
        let vertices = terrain_mesh::vertices(surface, mesh_cells);
        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("stage-05-terrain-vertices"),
            contents: bytemuck::cast_slice(&vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let classification_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("stage-12-surface-classification-layout"),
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
                ],
            });
        let classification_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("stage-12-surface-classification-bind-group"),
            layout: &classification_bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&classification_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&classification_sampler),
                },
            ],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("stage-05-terrain-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../../../shaders/terrain.wgsl").into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("stage-05-terrain-pipeline-layout"),
            bind_group_layouts: &[
                camera_bind_group_layout,
                shadow_bind_group_layout,
                &classification_bind_group_layout,
            ],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("stage-05-terrain-pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[TerrainVertex::layout()],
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
            vertex_buffer,
            vertex_count: vertices.len() as u32,
            shadow_bind_group: shadow_bind_group.clone(),
            classification_bind_group,
            _classification_texture: classification_texture,
            _classification_view: classification_view,
            _classification_sampler: classification_sampler,
        }
    }

    pub fn render<'a>(
        &'a self,
        render_pass: &mut wgpu::RenderPass<'a>,
        camera_bind_group: &'a wgpu::BindGroup,
    ) {
        render_pass.set_pipeline(&self.pipeline);
        render_pass.set_bind_group(0, camera_bind_group, &[]);
        render_pass.set_bind_group(1, &self.shadow_bind_group, &[]);
        render_pass.set_bind_group(2, &self.classification_bind_group, &[]);
        render_pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
        render_pass.draw(0..self.vertex_count, 0..1);
    }
}
