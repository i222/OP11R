use crate::{
    brush::{BrushChannel, BrushSheet},
    dab::{Dab, DabBatch, DabGpu, MAX_DABS},
};
use wgpu::util::DeviceExt;

pub struct DabRenderer {
    pipeline: wgpu::RenderPipeline,
    instance_buffer: wgpu::Buffer,
    pinned_instance_buffer: wgpu::Buffer,
    instance_count: u32,
    pinned_visible: bool,
    _brush_texture: wgpu::Texture,
    _brush_view: wgpu::TextureView,
    _brush_debug_textures: Vec<wgpu::Texture>,
    brush_debug_views: Vec<wgpu::TextureView>,
    brush_bind_group: wgpu::BindGroup,
    shadow_bind_group: wgpu::BindGroup,
}

impl DabRenderer {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        depth_format: wgpu::TextureFormat,
        camera_bind_group_layout: &wgpu::BindGroupLayout,
        shadow_bind_group_layout: &wgpu::BindGroupLayout,
        shadow_bind_group: &wgpu::BindGroup,
        batch: &DabBatch,
        brush_sheet: &BrushSheet,
    ) -> Self {
        let brush_texture = create_texture(device, brush_sheet, "stage-03-brush-sheet");
        write_texture(
            queue,
            &brush_texture,
            brush_sheet.rgba(),
            brush_sheet.width(),
            brush_sheet.height(),
        );
        let brush_view = brush_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let (brush_debug_textures, brush_debug_views) =
            create_debug_textures(device, queue, brush_sheet);
        let brush_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("stage-03-brush-bind-group-layout"),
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
        let brush_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("stage-03-brush-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let brush_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("stage-03-brush-bind-group"),
            layout: &brush_bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&brush_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&brush_sampler),
                },
            ],
        });

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("stage-03-dab-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/dab.wgsl").into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("stage-03-dab-pipeline-layout"),
            bind_group_layouts: &[
                camera_bind_group_layout,
                &brush_bind_group_layout,
                shadow_bind_group_layout,
            ],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("stage-03-dab-pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[DabGpu::layout()],
                compilation_options: Default::default(),
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth_format,
                // Dabs are alpha-blended. They test against the terrain but
                // must not hide later transparent dabs by writing depth.
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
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

        let gpu_instances = batch.gpu_instances();
        let instance_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("stage-17-dab-instances"),
            size: (MAX_DABS * std::mem::size_of::<DabGpu>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&instance_buffer, 0, bytemuck::cast_slice(&gpu_instances));
        let pinned_instance_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("stage-10-pinned-dab-instance"),
            contents: bytemuck::bytes_of(&DabGpu::from_dab(Dab {
                position: glam::Vec3::ZERO,
                direction: glam::Vec3::Z,
                size: glam::Vec2::splat(0.01),
                color: glam::Vec3::ONE,
                secondary_color: glam::Vec3::ONE,
                seed: 0.0,
                brush_cell: 0.0,
                normal: glam::Vec3::Y,
                height: 0.0,
            })),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });

        Self {
            pipeline,
            instance_buffer,
            pinned_instance_buffer,
            instance_count: gpu_instances.len() as u32,
            pinned_visible: false,
            _brush_texture: brush_texture,
            _brush_view: brush_view,
            _brush_debug_textures: brush_debug_textures,
            brush_debug_views,
            brush_bind_group,
            shadow_bind_group: shadow_bind_group.clone(),
        }
    }

    pub fn upload_selected(&self, queue: &wgpu::Queue, batch: &DabBatch) {
        let selected = batch.selected() as u64;
        let stride = std::mem::size_of::<DabGpu>() as u64;
        let gpu_instance = batch.selected_gpu();
        queue.write_buffer(
            &self.instance_buffer,
            selected * stride,
            bytemuck::bytes_of(&gpu_instance),
        );
    }

    pub fn update_pinned(&mut self, queue: &wgpu::Queue, dab: Option<&Dab>) {
        self.pinned_visible = dab.is_some();
        if let Some(dab) = dab {
            let gpu_instance = DabGpu::from_dab(*dab);
            queue.write_buffer(
                &self.pinned_instance_buffer,
                0,
                bytemuck::bytes_of(&gpu_instance),
            );
        }
    }

    pub fn render<'a>(
        &'a self,
        render_pass: &mut wgpu::RenderPass<'a>,
        camera_bind_group: &'a wgpu::BindGroup,
    ) {
        render_pass.set_pipeline(&self.pipeline);
        render_pass.set_bind_group(0, camera_bind_group, &[]);
        render_pass.set_bind_group(1, &self.brush_bind_group, &[]);
        render_pass.set_bind_group(2, &self.shadow_bind_group, &[]);
        render_pass.set_vertex_buffer(0, self.instance_buffer.slice(..));
        render_pass.draw(0..6, 0..self.instance_count);
        if self.pinned_visible {
            render_pass.set_vertex_buffer(0, self.pinned_instance_buffer.slice(..));
            render_pass.draw(0..6, 0..1);
        }
    }

    pub fn instance_count(&self) -> u32 {
        self.instance_count
    }

    pub fn brush_debug_views(&self) -> &[wgpu::TextureView] {
        &self.brush_debug_views
    }
}

fn create_texture(device: &wgpu::Device, sheet: &BrushSheet, label: &str) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: sheet.width() as u32,
            height: sheet.height() as u32,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

fn write_texture(
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    data: &[u8],
    width: usize,
    height: usize,
) {
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        data,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some((width * 4) as u32),
            rows_per_image: Some(height as u32),
        },
        wgpu::Extent3d {
            width: width as u32,
            height: height as u32,
            depth_or_array_layers: 1,
        },
    );
}

fn create_debug_textures(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    sheet: &BrushSheet,
) -> (Vec<wgpu::Texture>, Vec<wgpu::TextureView>) {
    let mut textures = Vec::with_capacity(BrushChannel::ALL.len());
    let mut views = Vec::with_capacity(BrushChannel::ALL.len());

    for channel in BrushChannel::ALL {
        let texture = create_texture(device, sheet, "stage-03-brush-debug");
        let data = sheet.debug_rgba(channel);
        write_texture(queue, &texture, &data, sheet.width(), sheet.height());
        views.push(texture.create_view(&wgpu::TextureViewDescriptor::default()));
        textures.push(texture);
    }

    (textures, views)
}
