//! Engine-owned dabs GPU adapter.

use crate::{
    engine::runtime::ground_ring::RingCellGpu,
    engine::{
        contracts::packets::{DabRange, RepresentationRenderPacket},
        paint::{BrushChannel, BrushSheet, Dab, DabBatch, DabGpu},
    },
};

/// Most dabs the wanderer may put down in one frame: his pins, hat and cloak together. Any past this are dropped and
/// counted in the upload report.
const CHARACTER_DAB_CAPACITY: usize = 2048;

pub struct DabRenderer {
    pipeline: wgpu::RenderPipeline,
    ring_pipeline: wgpu::RenderPipeline,
    instance_buffer: wgpu::Buffer,
    dynamic_instance_buffer: wgpu::Buffer,
    ring_instance_buffer: wgpu::Buffer,
    character_instance_buffer: wgpu::Buffer,
    character_gpu: Vec<DabGpu>,
    instance_count: u32,
    dynamic_instance_count: u32,
    ring_instance_count: u32,
    character_instance_count: u32,
    base_instances: Vec<DabGpu>,
    render_instances: Vec<DabGpu>,
    representation_revision: u64,
    dynamic_capacity: usize,
    ring_capacity: usize,
    ring_revision: u64,
    _brush_texture: wgpu::Texture,
    _brush_view: wgpu::TextureView,
    _brush_debug_textures: Vec<wgpu::Texture>,
    brush_debug_views: Vec<wgpu::TextureView>,
    brush_bind_group: wgpu::BindGroup,
    shadow_bind_group: wgpu::BindGroup,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct DynamicUploadReport {
    pub requested: usize,
    pub uploaded: usize,
    pub dropped: usize,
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
            source: wgpu::ShaderSource::Wgsl(include_str!("../../../shaders/dab.wgsl").into()),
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
        let ring_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("stage-17-ring-dab-pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("ring_vs_main"),
                buffers: &[RingCellGpu::layout()],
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
            size: (gpu_instances.len().max(1) * std::mem::size_of::<DabGpu>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        if !gpu_instances.is_empty() {
            queue.write_buffer(&instance_buffer, 0, bytemuck::cast_slice(&gpu_instances));
        }
        let ring_instance_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("stage-17-ring-dab-instances"),
            size: std::mem::size_of::<RingCellGpu>() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let character_instance_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("stage-10-character-dab-instances"),
            size: (CHARACTER_DAB_CAPACITY * std::mem::size_of::<DabGpu>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let dynamic_instance_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("stage-18-dynamic-dab-instances"),
            size: std::mem::size_of::<DabGpu>() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        Self {
            pipeline,
            ring_pipeline,
            instance_buffer,
            dynamic_instance_buffer,
            ring_instance_buffer,
            character_instance_buffer,
            character_gpu: Vec::with_capacity(CHARACTER_DAB_CAPACITY),
            instance_count: gpu_instances.len() as u32,
            dynamic_instance_count: 0,
            ring_instance_count: 0,
            character_instance_count: 0,
            base_instances: gpu_instances.clone(),
            render_instances: gpu_instances,
            representation_revision: 0,
            dynamic_capacity: 1,
            ring_capacity: 1,
            ring_revision: u64::MAX,
            _brush_texture: brush_texture,
            _brush_view: brush_view,
            _brush_debug_textures: brush_debug_textures,
            brush_debug_views,
            brush_bind_group,
            shadow_bind_group: shadow_bind_group.clone(),
        }
    }

    pub fn upload_selected(&mut self, queue: &wgpu::Queue, batch: &DabBatch) {
        let selected = batch.selected() as u64;
        let stride = std::mem::size_of::<DabGpu>() as u64;
        let gpu_instance = batch.selected_gpu();
        if let Some(instance) = self.base_instances.get_mut(selected as usize) {
            *instance = gpu_instance;
        }
        if let Some(instance) = self.render_instances.get_mut(selected as usize) {
            *instance = gpu_instance;
        }
        queue.write_buffer(
            &self.instance_buffer,
            selected * stride,
            bytemuck::bytes_of(&gpu_instance),
        );
    }

    /// Applies the packet visibility weight to tree dabs without rebuilding
    /// their world placement. Foliage dabs still perform their finer
    /// distance-based keep/fade in the shader.
    pub fn update_representation_lod(
        &mut self,
        queue: &wgpu::Queue,
        tree_layer_range: std::ops::Range<usize>,
        ranges: &[DabRange],
        packets: &[RepresentationRenderPacket],
        revision: u64,
    ) {
        if self.representation_revision == revision {
            return;
        }
        debug_assert_eq!(ranges.len(), packets.len());
        let mut changed = false;
        for (range, packet) in ranges.iter().zip(packets) {
            let visibility = packet.dab_weights.visibility.clamp(0.0, 1.0);
            let start = tree_layer_range.start.saturating_add(range.start);
            let start = start.min(self.render_instances.len());
            let end = start
                .saturating_add(range.count)
                .min(self.render_instances.len());
            for index in start..end {
                let mut instance = self.base_instances[index];
                instance.semantics[1] *= visibility;
                instance.dynamic[3] *= visibility;
                if self.render_instances[index].semantics[1] != instance.semantics[1]
                    || self.render_instances[index].dynamic[3] != instance.dynamic[3]
                {
                    self.render_instances[index] = instance;
                    changed = true;
                }
            }
        }
        if changed {
            queue.write_buffer(
                &self.instance_buffer,
                0,
                bytemuck::cast_slice(&self.render_instances),
            );
        }
        self.representation_revision = revision;
    }

    pub fn update_dynamic(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        dabs: &[Dab],
    ) -> DynamicUploadReport {
        if dabs.len() > self.dynamic_capacity {
            self.dynamic_capacity = dabs.len().next_power_of_two();
            self.dynamic_instance_buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("stage-18-dynamic-dab-instances"),
                size: (self.dynamic_capacity * std::mem::size_of::<DabGpu>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }

        self.dynamic_instance_count = dabs.len() as u32;
        if !dabs.is_empty() {
            let gpu_instances: Vec<_> = dabs.iter().copied().map(DabGpu::from_dab).collect();
            queue.write_buffer(
                &self.dynamic_instance_buffer,
                0,
                bytemuck::cast_slice(&gpu_instances),
            );
        }
        DynamicUploadReport {
            requested: dabs.len(),
            uploaded: dabs.len(),
            dropped: 0,
        }
    }

    pub fn update_ring(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        cells: &[RingCellGpu],
        revision: u64,
    ) -> DynamicUploadReport {
        if revision == self.ring_revision {
            return DynamicUploadReport {
                requested: cells.len(),
                uploaded: 0,
                dropped: 0,
            };
        }
        self.ring_revision = revision;
        if cells.len() > self.ring_capacity {
            self.ring_capacity = cells.len().next_power_of_two();
            self.ring_instance_buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("stage-17-ring-dab-instances"),
                size: (self.ring_capacity * std::mem::size_of::<RingCellGpu>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }

        self.ring_instance_count = cells.len() as u32;
        if !cells.is_empty() {
            queue.write_buffer(&self.ring_instance_buffer, 0, bytemuck::cast_slice(cells));
        }

        DynamicUploadReport {
            requested: cells.len(),
            uploaded: cells.len(),
            dropped: 0,
        }
    }

    /// Uploads the wanderer's dabs for this frame, in the order they are laid. Past `CHARACTER_DAB_CAPACITY` the rest
    /// are dropped and reported.
    pub fn update_character(&mut self, queue: &wgpu::Queue, dabs: &[Dab]) -> DynamicUploadReport {
        let requested = dabs.len();
        let uploaded = requested.min(CHARACTER_DAB_CAPACITY);
        self.character_instance_count = uploaded as u32;
        if uploaded > 0 {
            self.character_gpu.clear();
            self.character_gpu
                .extend(dabs[..uploaded].iter().map(|dab| DabGpu::from_dab(*dab)));
            queue.write_buffer(
                &self.character_instance_buffer,
                0,
                bytemuck::cast_slice(&self.character_gpu),
            );
        }
        DynamicUploadReport {
            requested,
            uploaded,
            dropped: requested - uploaded,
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
        if self.dynamic_instance_count > 0 {
            render_pass.set_vertex_buffer(0, self.dynamic_instance_buffer.slice(..));
            render_pass.draw(0..6, 0..self.dynamic_instance_count);
        }
        if self.ring_instance_count > 0 {
            render_pass.set_pipeline(&self.ring_pipeline);
            render_pass.set_vertex_buffer(0, self.ring_instance_buffer.slice(..));
            render_pass.draw(0..6, 0..self.ring_instance_count);
        }
        if self.character_instance_count > 0 {
            render_pass.set_pipeline(&self.pipeline);
            render_pass.set_vertex_buffer(0, self.character_instance_buffer.slice(..));
            render_pass.draw(0..6, 0..self.character_instance_count);
        }
    }

    pub fn instance_count(&self) -> u32 {
        self.instance_count
    }

    pub fn dynamic_instance_count(&self) -> u32 {
        self.dynamic_dab_instance_count() + self.ring_instance_count + self.character_instance_count
    }

    pub fn dynamic_dab_instance_count(&self) -> u32 {
        self.dynamic_instance_count
    }

    pub fn ring_instance_count(&self) -> u32 {
        self.ring_instance_count
    }

    pub fn character_instance_count(&self) -> u32 {
        self.character_instance_count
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
