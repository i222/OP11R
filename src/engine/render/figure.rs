//! Engine-owned GPU adapter for the painted wanderer: his body, hat and cloak triangles, and their cast shadow.
//!
//! `character::figure` rebuilds the triangles every frame in world metres, each vertex carrying its palette slots and
//! grain coordinates. One material bind group holds the palette table and the brush-grain sheet, which the shader
//! samples with mip-maps.

use wgpu::util::DeviceExt;

use crate::engine::{
    contracts::figure::{FigurePaletteUniform, FigureVertex},
    paint::grain::{GRAIN_SEED, GRAIN_SIZE, grain_sheet, halve},
    render::scene_multisample_state,
};

/// Vertices the buffer holds before its first growth.
const INITIAL_VERTEX_CAPACITY: usize = 4096;

pub struct FigureRenderer {
    color_pipeline: wgpu::RenderPipeline,
    shadow_pipeline: wgpu::RenderPipeline,
    material_bind_group: wgpu::BindGroup,
    _palette_buffer: wgpu::Buffer,
    _grain_texture: wgpu::Texture,
    vertex_buffer: wgpu::Buffer,
    vertex_capacity: usize,
    vertex_count: u32,
}

impl FigureRenderer {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        depth_format: wgpu::TextureFormat,
        sample_count: u32,
        camera_bind_group_layout: &wgpu::BindGroupLayout,
        shadow_bind_group_layout: &wgpu::BindGroupLayout,
        palettes: &FigurePaletteUniform,
    ) -> Self {
        let palette_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("stage-03-figure-palette-uniform"),
            contents: bytemuck::bytes_of(palettes),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let grain_texture = create_grain_texture(device, queue);
        let grain_view = grain_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let grain_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("stage-03-figure-grain-sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let material_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("stage-03-figure-material-layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let material_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("stage-03-figure-material-bind-group"),
            layout: &material_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: palette_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&grain_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&grain_sampler),
                },
            ],
        });

        let color_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("stage-03-figure-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../../../shaders/figure.wgsl").into()),
        });
        let color_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("stage-03-figure-pipeline-layout"),
            bind_group_layouts: &[
                camera_bind_group_layout,
                &material_layout,
                shadow_bind_group_layout,
            ],
            push_constant_ranges: &[],
        });
        let color_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("stage-03-figure-pipeline"),
            layout: Some(&color_layout),
            vertex: wgpu::VertexState {
                module: &color_shader,
                entry_point: Some("vs_main"),
                buffers: &[FigureVertex::layout()],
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
                module: &color_shader,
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

        // The cast shadow reads the same triangles through the shared depth-only shader, so the figure throws the
        // shadow it is painted with. The bias matches the world's shadow pipeline.
        let shadow_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("stage-18-figure-shadow-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../../../shaders/shadow.wgsl").into()),
        });
        let shadow_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("stage-18-figure-shadow-layout"),
            bind_group_layouts: &[camera_bind_group_layout],
            push_constant_ranges: &[],
        });
        let shadow_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("stage-18-figure-shadow-pipeline"),
            layout: Some(&shadow_layout),
            vertex: wgpu::VertexState {
                module: &shadow_shader,
                entry_point: Some("vs_main"),
                buffers: &[FigureVertex::layout()],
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
                module: &shadow_shader,
                entry_point: Some("fs_main"),
                targets: &[],
                compilation_options: Default::default(),
            }),
            multiview: None,
            cache: None,
        });

        Self {
            color_pipeline,
            shadow_pipeline,
            material_bind_group,
            _palette_buffer: palette_buffer,
            _grain_texture: grain_texture,
            vertex_buffer: create_vertex_buffer(device, INITIAL_VERTEX_CAPACITY),
            vertex_capacity: INITIAL_VERTEX_CAPACITY,
            vertex_count: 0,
        }
    }

    /// Uploads this frame's painted triangles, growing the buffer when they outgrow it.
    pub fn update(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        vertices: &[FigureVertex],
    ) {
        if vertices.len() > self.vertex_capacity {
            self.vertex_capacity = vertices.len().next_power_of_two();
            self.vertex_buffer = create_vertex_buffer(device, self.vertex_capacity);
        }
        self.vertex_count = vertices.len() as u32;
        if !vertices.is_empty() {
            queue.write_buffer(&self.vertex_buffer, 0, bytemuck::cast_slice(vertices));
        }
    }

    pub fn render<'a>(
        &'a self,
        render_pass: &mut wgpu::RenderPass<'a>,
        camera_bind_group: &'a wgpu::BindGroup,
        shadow_bind_group: &'a wgpu::BindGroup,
    ) {
        if self.vertex_count == 0 {
            return;
        }
        render_pass.set_pipeline(&self.color_pipeline);
        render_pass.set_bind_group(0, camera_bind_group, &[]);
        render_pass.set_bind_group(1, &self.material_bind_group, &[]);
        render_pass.set_bind_group(2, shadow_bind_group, &[]);
        render_pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
        render_pass.draw(0..self.vertex_count, 0..1);
    }

    pub fn render_shadow<'a>(
        &'a self,
        render_pass: &mut wgpu::RenderPass<'a>,
        shadow_camera_bind_group: &'a wgpu::BindGroup,
    ) {
        if self.vertex_count == 0 {
            return;
        }
        render_pass.set_pipeline(&self.shadow_pipeline);
        render_pass.set_bind_group(0, shadow_camera_bind_group, &[]);
        render_pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
        render_pass.draw(0..self.vertex_count, 0..1);
    }
}

fn create_vertex_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("stage-03-figure-vertices"),
        size: (capacity * std::mem::size_of::<FigureVertex>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// The brush-grain sheet with its whole mip chain, each level the average of the one above it.
fn create_grain_texture(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::Texture {
    let levels = GRAIN_SIZE.trailing_zeros() + 1;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("stage-03-figure-grain-texture"),
        size: wgpu::Extent3d {
            width: GRAIN_SIZE as u32,
            height: GRAIN_SIZE as u32,
            depth_or_array_layers: 1,
        },
        mip_level_count: levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let mut size = GRAIN_SIZE;
    let mut texels = grain_sheet(GRAIN_SIZE, GRAIN_SEED);
    for level in 0..levels {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: level,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &texels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some((size * 4) as u32),
                rows_per_image: Some(size as u32),
            },
            wgpu::Extent3d {
                width: size as u32,
                height: size as u32,
                depth_or_array_layers: 1,
            },
        );
        if size > 1 {
            texels = halve(size, &texels);
            size /= 2;
        }
    }
    texture
}

#[cfg(test)]
mod tests {
    use wgpu::naga::{
        front::wgsl,
        valid::{Capabilities, ValidationFlags, Validator},
    };

    /// The figure's shaders are parsed and validated with the same naga that wgpu uses, so a WGSL mistake fails
    /// `cargo test` rather than the first frame.
    #[test]
    fn render_shaders_parse_and_validate() {
        for (name, source) in [
            ("figure.wgsl", include_str!("../../../shaders/figure.wgsl")),
            ("finish.wgsl", include_str!("../../../shaders/finish.wgsl")),
            ("shadow.wgsl", include_str!("../../../shaders/shadow.wgsl")),
            (
                "shadow_proxy.wgsl",
                include_str!("../../../shaders/shadow_proxy.wgsl"),
            ),
            ("dab.wgsl", include_str!("../../../shaders/dab.wgsl")),
            (
                "terrain.wgsl",
                include_str!("../../../shaders/terrain.wgsl"),
            ),
            (
                "depth_resolve.wgsl",
                include_str!("../../../shaders/depth_resolve.wgsl"),
            ),
            ("sky.wgsl", include_str!("../../../shaders/sky.wgsl")),
        ] {
            let module =
                wgsl::parse_str(source).unwrap_or_else(|error| panic!("{name}: {error:?}"));
            Validator::new(ValidationFlags::all(), Capabilities::default())
                .validate(&module)
                .unwrap_or_else(|error| panic!("{name}: {error:?}"));
        }
    }

    #[test]
    fn figure_shader_uses_reference_sun_at_and_soft_self_shadow() {
        let shader = include_str!("../../../shaders/figure.wgsl");
        for expected in [
            "return min(world_sun_at(world), figure_sun_at(world));",
            "let lit = sun_at(input.world_position + normal * 0.08)",
            "const FIGURE_SHADOW_BIAS: f32 = 0.004;",
            "const FIGURE_SHADOW_FILTER_RADIUS: f32 = 0.013;",
            "palettes.bounce.rgb * max(-normal.y, 0.0) * (1.0 - lit)",
        ] {
            assert!(
                shader.contains(expected),
                "figure shader no longer follows the reference term: {expected}"
            );
        }
    }

    #[test]
    fn dab_shader_keeps_gust_pale_back_separate_from_view_dependent_backlight() {
        let shader = include_str!("../../../shaders/dab.wgsl");
        for expected in [
            "fn world_gust_at(xz: vec2<f32>) -> f32",
            "time * 4.0, q.y * 0.45), 95.0",
            "time * 6.5, q.y * 0.6) + vec2<f32>(8.51)",
            "smoothstep(0.36, 0.74, broad) * 0.8 + (fine - 0.5) * 0.6",
            "instance.gust_pale_back_threshold < gust * 0.3",
            "position + normal * 0.9, 1.0",
            "let pale_sun = shadow_visibility(input.gust_sun_position);",
            "let pale_back_strength = input.gust_pale_back * 0.4 * mix(0.5, 1.0, pale_sun);",
            "vec3<f32>(1.0, 0.92, 0.6), pale_back_strength",
            "dab_color = mix(dab_color, secondary_color, through);",
        ] {
            assert!(
                shader.contains(expected),
                "dab shader no longer follows the reference gust/backlight contract: {expected}"
            );
        }
    }

    #[test]
    fn dab_shader_matches_reference_sun_shading_for_falling_leaves_and_kicks() {
        let shader = include_str!("../../../shaders/dab.wgsl");
        for expected in [
            "@location(10) sun_shade_profile: f32",
            "@location(11) dynamic_sun_shade: vec2<f32>",
            "camera.world.time_dt_wind.x * (2.0 + 3.0 * instance.effects.z)",
            "camera.world.time_dt_wind.x * (5.0 + 6.0 * instance.effects.z)",
            "instance.dynamic.z * (30.0 / 6.28318530718)",
            "* instance.semantics.y;",
            "dynamic_sun_shade = vec2<f32>(1.0, 0.72 + 0.28 * turn_over);",
            "dynamic_sun_shade = vec2<f32>(2.0, 0.75 + 0.25 * turn_over);",
            "let sun = min(shadow, figure_shadow_visibility(input.figure_shadow_position));",
            "let leaf_shade = vec3<f32>(0.36, 0.3, 0.36);",
            "let kick_shade = vec3<f32>(0.42, 0.3, 0.34);",
            "dynamic_sun_shade = vec2<f32>(3.0, 1.0);",
            "let floor_tint = vec3<f32>(0.56, 0.49, 0.45);",
            "shaded_paint = mix(paint * floor_tint, paint, shadow);",
            "shaded_paint = mix(",
        ] {
            assert!(
                shader.contains(expected),
                "dab shader no longer follows the reference dynamic sun/shade contract: {expected}"
            );
        }
    }
}
