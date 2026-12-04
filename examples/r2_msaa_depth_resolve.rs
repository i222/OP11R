use std::{error::Error, fs, path::PathBuf, sync::mpsc};

const SCENE_WIDTH: u32 = 256;
const SCENE_HEIGHT: u32 = 256;
const OUTPUT_WIDTH: u32 = SCENE_WIDTH * 2;
const SAMPLE_COUNT: u32 = 4;
const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

fn main() -> Result<(), Box<dyn Error>> {
    pollster::block_on(run())
}

async fn run() -> Result<(), Box<dyn Error>> {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: wgpu::Backends::METAL,
        ..Default::default()
    });
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
        })
        .await
        .map_err(|error| format!("no Metal adapter found: {error:?}"))?;

    let adapter_info = adapter.get_info();
    println!(
        "R2 adapter: {} ({:?}, {:?}), driver {}",
        adapter_info.name, adapter_info.backend, adapter_info.device_type, adapter_info.driver
    );
    if adapter_info.backend != wgpu::Backend::Metal {
        return Err(format!("expected Metal, got {:?}", adapter_info.backend).into());
    }

    let color_usages =
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
    let depth_usages =
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
    let color_features = adapter.get_texture_format_features(COLOR_FORMAT);
    let depth_features = adapter.get_texture_format_features(DEPTH_FORMAT);
    require_format_support(
        "MSAA color",
        &color_features,
        color_usages,
        wgpu::TextureFormatFeatureFlags::MULTISAMPLE_X4
            | wgpu::TextureFormatFeatureFlags::MULTISAMPLE_RESOLVE,
    )?;
    require_format_support(
        "sampleable MSAA depth",
        &depth_features,
        depth_usages,
        wgpu::TextureFormatFeatureFlags::MULTISAMPLE_X4,
    )?;
    println!("R2 color format features: {color_features:?}");
    println!("R2 depth format features: {depth_features:?}");

    let (device, queue) = adapter
        .request_device(&wgpu::DeviceDescriptor {
            label: Some("r2-msaa-depth-resolve-device"),
            required_features: wgpu::Features::empty(),
            required_limits: adapter.limits(),
            memory_hints: wgpu::MemoryHints::Performance,
            ..Default::default()
        })
        .await?;

    device.push_error_scope(wgpu::ErrorFilter::Validation);

    let msaa_color = create_texture(
        &device,
        "r2-msaa-color",
        SCENE_WIDTH,
        SCENE_HEIGHT,
        COLOR_FORMAT,
        SAMPLE_COUNT,
        wgpu::TextureUsages::RENDER_ATTACHMENT,
    );
    let msaa_color_view = msaa_color.create_view(&Default::default());
    let resolved_color = create_texture(
        &device,
        "r2-resolved-color",
        SCENE_WIDTH,
        SCENE_HEIGHT,
        COLOR_FORMAT,
        1,
        color_usages,
    );
    let resolved_color_view = resolved_color.create_view(&Default::default());
    let msaa_depth = create_texture(
        &device,
        "r2-msaa-depth",
        SCENE_WIDTH,
        SCENE_HEIGHT,
        DEPTH_FORMAT,
        SAMPLE_COUNT,
        depth_usages,
    );
    let msaa_depth_view = msaa_depth.create_view(&Default::default());
    let resolved_depth = create_texture(
        &device,
        "r2-resolved-depth",
        SCENE_WIDTH,
        SCENE_HEIGHT,
        DEPTH_FORMAT,
        1,
        depth_usages,
    );
    let resolved_depth_view = resolved_depth.create_view(&Default::default());
    let debug_output = create_texture(
        &device,
        "r2-debug-output",
        OUTPUT_WIDTH,
        SCENE_HEIGHT,
        COLOR_FORMAT,
        1,
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
    );
    let debug_output_view = debug_output.create_view(&Default::default());

    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("r2-msaa-depth-resolve-shader"),
        source: wgpu::ShaderSource::Wgsl(
            include_str!("../shaders/r2_msaa_depth_resolve.wgsl").into(),
        ),
    });

    let scene_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("r2-msaa-scene-pipeline"),
        layout: None,
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_scene"),
            buffers: &[],
            compilation_options: Default::default(),
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: true,
            depth_compare: wgpu::CompareFunction::LessEqual,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: SAMPLE_COUNT,
            ..Default::default()
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_scene"),
            targets: &[Some(wgpu::ColorTargetState {
                format: COLOR_FORMAT,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        multiview: None,
        cache: None,
    });

    let resolve_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("r2-depth-resolve-bind-group-layout"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Depth,
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: true,
            },
            count: None,
        }],
    });
    let resolve_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("r2-depth-resolve-bind-group"),
        layout: &resolve_layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::TextureView(&msaa_depth_view),
        }],
    });
    let resolve_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("r2-depth-resolve-pipeline-layout"),
        bind_group_layouts: &[&resolve_layout],
        push_constant_ranges: &[],
    });
    let resolve_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("r2-depth-resolve-pipeline"),
        layout: Some(&resolve_pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_fullscreen"),
            buffers: &[],
            compilation_options: Default::default(),
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: true,
            depth_compare: wgpu::CompareFunction::Always,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_resolve_depth"),
            targets: &[],
            compilation_options: Default::default(),
        }),
        multiview: None,
        cache: None,
    });

    let debug_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("r2-debug-bind-group-layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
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
        ],
    });
    let debug_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("r2-debug-bind-group"),
        layout: &debug_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(&resolved_color_view),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(&resolved_depth_view),
            },
        ],
    });
    let debug_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("r2-debug-pipeline-layout"),
        bind_group_layouts: &[&debug_layout],
        push_constant_ranges: &[],
    });
    let debug_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("r2-debug-pipeline"),
        layout: Some(&debug_pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_fullscreen"),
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
            entry_point: Some("fs_debug"),
            targets: &[Some(wgpu::ColorTargetState {
                format: COLOR_FORMAT,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        multiview: None,
        cache: None,
    });

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("r2-msaa-depth-resolve-encoder"),
    });
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("r2-msaa-scene-pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &msaa_color_view,
                depth_slice: None,
                resolve_target: Some(&resolved_color_view),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &msaa_depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_pipeline(&scene_pipeline);
        pass.draw(0..9, 0..1);
    }

    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("r2-depth-resolve-pass"),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &resolved_depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_pipeline(&resolve_pipeline);
        pass.set_bind_group(0, &resolve_bind_group, &[]);
        pass.draw(0..3, 0..1);
    }

    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("r2-depth-resolve-visualization-pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &debug_output_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_pipeline(&debug_pipeline);
        pass.set_bind_group(0, &debug_bind_group, &[]);
        pass.draw(0..3, 0..1);
    }

    let unpadded_bytes_per_row = OUTPUT_WIDTH * 4;
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("r2-depth-resolve-readback"),
        size: u64::from(unpadded_bytes_per_row) * u64::from(SCENE_HEIGHT),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &debug_output,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(unpadded_bytes_per_row),
                rows_per_image: Some(SCENE_HEIGHT),
            },
        },
        wgpu::Extent3d {
            width: OUTPUT_WIDTH,
            height: SCENE_HEIGHT,
            depth_or_array_layers: 1,
        },
    );
    queue.submit([encoder.finish()]);
    device.poll(wgpu::PollType::wait_indefinitely())?;

    if let Some(error) = device.pop_error_scope().await {
        return Err(format!("R2 wgpu validation failed: {error}").into());
    }

    let pixels = read_texture(&device, &readback)?;
    validate_result(&pixels)?;

    let output_path = PathBuf::from("artifacts/parity/r2-depth-resolve.png");
    if let Some(parent) = output_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let image = image::RgbaImage::from_raw(OUTPUT_WIDTH, SCENE_HEIGHT, pixels)
        .ok_or("could not create R2 output image")?;
    image.save(&output_path)?;

    println!("R2 passed: 4× color resolve and shader depth-min resolve validated.");
    println!("Left: resolved MSAA color; right: resolved depth (near=orange, far=blue).");
    println!("Partial-coverage edge pixels: {}", edge_pixel_count(&image));
    println!("Saved {}", output_path.display());
    Ok(())
}

fn require_format_support(
    label: &str,
    features: &wgpu::TextureFormatFeatures,
    required_usages: wgpu::TextureUsages,
    required_flags: wgpu::TextureFormatFeatureFlags,
) -> Result<(), Box<dyn Error>> {
    if !features.allowed_usages.contains(required_usages) {
        return Err(format!(
            "{label} format does not support required usages {required_usages:?}; got {:?}",
            features.allowed_usages
        )
        .into());
    }
    if !features.flags.contains(required_flags) {
        return Err(format!(
            "{label} format lacks required flags {required_flags:?}; got {:?}",
            features.flags
        )
        .into());
    }
    Ok(())
}

fn create_texture(
    device: &wgpu::Device,
    label: &'static str,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
    sample_count: u32,
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}

fn read_texture(device: &wgpu::Device, buffer: &wgpu::Buffer) -> Result<Vec<u8>, Box<dyn Error>> {
    let slice = buffer.slice(..);
    let (sender, receiver) = mpsc::sync_channel(1);
    slice.map_async(wgpu::MapMode::Read, move |result| {
        let _ = sender.send(result);
    });
    device.poll(wgpu::PollType::wait_indefinitely())?;
    receiver
        .recv()
        .map_err(|error| format!("R2 readback callback failed: {error}"))??;
    let pixels = slice.get_mapped_range().to_vec();
    buffer.unmap();
    Ok(pixels)
}

fn validate_result(pixels: &[u8]) -> Result<(), Box<dyn Error>> {
    let pixel = |x: u32, y: u32| -> [u8; 4] {
        let offset = ((y * OUTPUT_WIDTH + x) * 4) as usize;
        pixels[offset..offset + 4]
            .try_into()
            .expect("four color channels")
    };

    let scene_center = pixel(SCENE_WIDTH / 2, SCENE_HEIGHT / 2);
    if scene_center[0] < 200 || scene_center[2] > 80 {
        return Err(
            format!("scene center is not the foreground triangle: {scene_center:?}").into(),
        );
    }

    let background_depth = pixel(SCENE_WIDTH + 8, 8);
    if background_depth[2] < 150 || background_depth[0] > 80 {
        return Err(
            format!("background depth did not resolve as far: {background_depth:?}").into(),
        );
    }

    let foreground_depth = pixel(SCENE_WIDTH + SCENE_WIDTH / 2, SCENE_HEIGHT / 2);
    if foreground_depth[0] < 200 || foreground_depth[2] > 80 {
        return Err(
            format!("foreground depth did not resolve as near: {foreground_depth:?}").into(),
        );
    }

    let mut partial_coverage = 0;
    let mut incorrect_edge_depth = 0;
    for y in 2..SCENE_HEIGHT - 2 {
        for x in 2..SCENE_WIDTH - 2 {
            let color = pixel(x, y);
            let is_partial_edge = (20..240).contains(&color[0]) && (15..180).contains(&color[2]);
            if is_partial_edge {
                partial_coverage += 1;
                let depth_color = pixel(SCENE_WIDTH + x, y);
                if depth_color[0] < 200 || depth_color[2] > 80 {
                    incorrect_edge_depth += 1;
                }
            }
        }
    }

    if partial_coverage == 0 {
        return Err("MSAA color resolve produced no partial-coverage edge pixels".into());
    }
    if incorrect_edge_depth > 0 {
        return Err(format!(
            "minimum depth resolve lost foreground at {incorrect_edge_depth} partial-coverage pixels"
        )
        .into());
    }

    println!(
        "R2 pixel checks: background depth={background_depth:?}, \
         foreground depth={foreground_depth:?}, partial edges={partial_coverage}, \
         edge-depth misses={incorrect_edge_depth}"
    );
    Ok(())
}

fn edge_pixel_count(image: &image::RgbaImage) -> usize {
    image
        .enumerate_pixels()
        .filter(|(x, y, color)| {
            *x < SCENE_WIDTH
                && (2..SCENE_WIDTH - 2).contains(x)
                && (2..SCENE_HEIGHT - 2).contains(y)
                && (20..240).contains(&color[0])
                && (15..180).contains(&color[2])
        })
        .count()
}
