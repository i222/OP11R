use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use app_config::{ClearPreset, StartupConfig, WorldChoice};
use asset_probe::AssetReport;
use brush::{BrushChannel, BrushSheet};
use camera::FrameContext;
use camera_follow::CameraFollow;
use capture::SurfaceCapture;
use character::CharacterAdapter;
use dab::{DabBatch, DabLayerKind, DabOrientation, TERRAIN_DAB_COUNT};
use dab_renderer::DabRenderer;
use depth::DEPTH_FORMAT;
use dynamic_dabs::DynamicDabField;
use finish_renderer::FinishRenderer;
use physics::PhysicsState;
use render_frame::WorldRenderFrame;
use replay::InputReplay;
use ring_lod::RingLayer;
use scene_target::SceneTarget;
use shadow_renderer::ShadowRenderer;
use sky_renderer::SkyRenderer;
use startup_dialog::StartupDialog;
use terrain_renderer::{TerrainRenderer, TerrainSurfaceData};
use wgpu::util::DeviceExt;
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalSize, PhysicalPosition, PhysicalSize},
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{Window, WindowId},
};
use world::{SceneId, WorldDefinition, WorldFrame};
use world_layout::{RenderLayer, WorldObjectKind, WorldTier};
use world_renderer::WorldRenderer;
use world_runtime::WorldRuntime;
use world_seed::SeedDomain;

mod app_config;
mod asset_probe;
mod brush;
mod camera;
mod camera_collision;
mod camera_follow;
mod capture;
mod character;
mod character_animation;
mod character_skin;
mod controls_ui;
mod dab;
mod dab_layout;
mod dab_renderer;
mod debug_icons;
mod depth;
mod dynamic_dabs;
mod finish_renderer;
mod flower_dabs;
mod foliage_dabs;
mod grid;
mod ground_ring;
mod movement;
mod path_dabs;
mod physics;
mod project;
mod quality;
mod render_frame;
mod replay;
mod representation_lod;
mod ring_lod;
mod scene_target;
mod shadow_renderer;
mod sky_renderer;
mod startup_dialog;
mod surface_field;
mod terrain;
mod terrain_mesh;
mod terrain_renderer;
mod tree;
mod tree_dabs;
mod tree_floor_dabs;
mod undergrowth_dabs;
mod world;
mod world_config;
mod world_layout;
mod world_noise;
mod world_packets;
mod world_renderer;
mod world_runtime;
mod world_seed;
#[allow(dead_code)]
mod world_slice;

struct App {
    startup: StartupConfig,
    window: Option<Arc<Window>>,
    state: Option<State>,
    startup_dialog: Option<StartupDialog>,
}

impl App {
    fn new(startup: StartupConfig) -> Self {
        Self {
            startup,
            window: None,
            state: None,
            startup_dialog: None,
        }
    }

    fn initialize_state(&mut self, event_loop: &ActiveEventLoop) {
        let Some(window) = self.window.as_ref().cloned() else {
            return;
        };
        self.startup.show_dialog = false;
        let (width, height) = self.startup.resolution.size();
        let _ = window.request_inner_size(LogicalSize::new(width, height));
        let state = match pollster::block_on(State::new(window.clone(), self.startup)) {
            Ok(state) => state,
            Err(error) => {
                eprintln!("{} initialization failed: {error}", project::DISPLAY_NAME);
                event_loop.exit();
                return;
            }
        };
        println!("Selected: {}", self.startup.summary());
        window.set_title(&state.window_title());
        window.request_redraw();
        self.state = Some(state);
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }

        let (initial_width, initial_height) = self.startup.resolution.size();
        let window_attributes = Window::default_attributes()
            .with_title(project::WINDOW_TITLE)
            .with_inner_size(LogicalSize::new(initial_width, initial_height))
            .with_resizable(true);

        let window = Arc::new(
            event_loop
                .create_window(window_attributes)
                .expect("failed to create native window"),
        );

        self.window = Some(window.clone());
        if self.startup.show_dialog {
            let dialog = match pollster::block_on(StartupDialog::new(window.clone(), self.startup))
            {
                Ok(dialog) => dialog,
                Err(error) => {
                    eprintln!(
                        "{} startup dialog initialization failed: {error}",
                        project::DISPLAY_NAME
                    );
                    event_loop.exit();
                    return;
                }
            };
            window.set_title(&format!("{} — Setup", project::WINDOW_TITLE));
            window.request_redraw();
            self.startup_dialog = Some(dialog);
        } else {
            self.initialize_state(event_loop);
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        let Some(window) = self.window.as_ref() else {
            return;
        };

        if window.id() != window_id {
            return;
        }

        if self.startup_dialog.is_some() {
            if matches!(event, WindowEvent::CloseRequested) {
                event_loop.exit();
                return;
            }
            if let Some(dialog) = self.startup_dialog.as_mut() {
                dialog.handle_window_event(window, &event);
                match event {
                    WindowEvent::Resized(size) => dialog.resize(size),
                    WindowEvent::RedrawRequested => match dialog.render(window) {
                        Ok(Some(startup)) => {
                            self.startup = startup;
                            self.startup_dialog = None;
                            self.initialize_state(event_loop);
                        }
                        Ok(None) => {}
                        Err(error) => {
                            eprintln!("{} startup dialog failed: {error}", project::DISPLAY_NAME);
                            event_loop.exit();
                        }
                    },
                    _ => {}
                }
            }
            return;
        }

        let Some(state) = self.state.as_mut() else {
            return;
        };

        let egui_response = state.egui_state.on_window_event(window, &event);

        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                state.resize(size);
                window.set_title(&state.window_title());
                window.request_redraw();
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                state.set_scale_factor(scale_factor);
                window.set_title(&state.window_title());
                window.request_redraw();
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let pressed = event.state == ElementState::Pressed;
                if state.physics.set_key(event.physical_key, pressed) {
                    window.request_redraw();
                    return;
                }
                if !pressed {
                    return;
                }
                match event.physical_key {
                    PhysicalKey::Code(KeyCode::Escape) => event_loop.exit(),
                    PhysicalKey::Code(KeyCode::Digit1) => {
                        state.set_clear(ClearPreset::WARM);
                        window.set_title(&state.window_title());
                        window.request_redraw();
                    }
                    PhysicalKey::Code(KeyCode::Digit2) => {
                        state.set_clear(ClearPreset::COOL);
                        window.set_title(&state.window_title());
                        window.request_redraw();
                    }
                    PhysicalKey::Code(KeyCode::Digit3) => {
                        state.set_clear(ClearPreset::DARK);
                        window.set_title(&state.window_title());
                        window.request_redraw();
                    }
                    PhysicalKey::Code(KeyCode::ArrowLeft) => {
                        state.orbit_camera(-0.12, 0.0);
                        window.set_title(&state.window_title());
                        window.request_redraw();
                    }
                    PhysicalKey::Code(KeyCode::ArrowRight) => {
                        state.orbit_camera(0.12, 0.0);
                        window.set_title(&state.window_title());
                        window.request_redraw();
                    }
                    PhysicalKey::Code(KeyCode::ArrowUp) => {
                        state.orbit_camera(0.0, 0.08);
                        window.set_title(&state.window_title());
                        window.request_redraw();
                    }
                    PhysicalKey::Code(KeyCode::ArrowDown) => {
                        state.orbit_camera(0.0, -0.08);
                        window.set_title(&state.window_title());
                        window.request_redraw();
                    }
                    PhysicalKey::Code(KeyCode::Equal) => {
                        state.zoom_camera(0.16);
                        window.set_title(&state.window_title());
                        window.request_redraw();
                    }
                    PhysicalKey::Code(KeyCode::Minus) => {
                        state.zoom_camera(-0.16);
                        window.set_title(&state.window_title());
                        window.request_redraw();
                    }
                    PhysicalKey::Code(KeyCode::KeyC) => {
                        state.copy_runtime_debug();
                        window.set_title(&state.window_title());
                        window.request_redraw();
                    }
                    PhysicalKey::Code(KeyCode::KeyP) => {
                        state.replay.start(&mut state.physics);
                        window.request_redraw();
                    }
                    PhysicalKey::Code(KeyCode::KeyK) => {
                        state.camera_follow.toggle(
                            &mut state.frame.camera,
                            state.physics.snapshot().heading_yaw,
                            state.physics.snapshot().ground_point,
                        );
                        window.request_redraw();
                    }
                    PhysicalKey::Code(KeyCode::KeyU) => {
                        state.mutate_selected_dab();
                        window.set_title(&state.window_title());
                        window.request_redraw();
                    }
                    PhysicalKey::Code(KeyCode::KeyB) => {
                        state.show_brush_atlas = !state.show_brush_atlas;
                        window.request_redraw();
                    }
                    PhysicalKey::Code(KeyCode::KeyF) => {
                        state.finish_renderer.toggle(&state.queue);
                        window.request_redraw();
                    }
                    PhysicalKey::Code(KeyCode::KeyD) => {
                        state.finish_renderer.toggle_depth_debug(&state.queue);
                        window.request_redraw();
                    }
                    PhysicalKey::Code(KeyCode::KeyL) => {
                        state.shadow_renderer.toggle(&state.queue);
                        window.request_redraw();
                    }
                    PhysicalKey::Code(KeyCode::KeyR) => {
                        state.brush_channel = 0;
                        window.request_redraw();
                    }
                    PhysicalKey::Code(KeyCode::KeyH) => {
                        state.brush_channel = 1;
                        window.request_redraw();
                    }
                    PhysicalKey::Code(KeyCode::KeyG) => {
                        state.brush_channel = 2;
                        window.request_redraw();
                    }
                    PhysicalKey::Code(KeyCode::KeyS) => {
                        state.brush_channel = 3;
                        window.request_redraw();
                    }
                    _ => {}
                }
            }
            WindowEvent::MouseInput {
                state: button_state,
                button: MouseButton::Left,
                ..
            } => {
                if !egui_response.consumed || button_state == ElementState::Released {
                    state.set_mouse_orbiting(button_state == ElementState::Pressed);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let moved = state.cursor_moved(position, !egui_response.consumed);
                if moved {
                    window.set_title(&state.window_title());
                    window.request_redraw();
                }
            }
            WindowEvent::CursorLeft { .. } => {
                state.clear_cursor_position();
            }
            WindowEvent::MouseWheel { delta, .. } if !egui_response.consumed => {
                let zoom = match delta {
                    MouseScrollDelta::LineDelta(_, lines) => lines * 0.12,
                    MouseScrollDelta::PixelDelta(delta) => delta.y as f32 * 0.004,
                };
                state.zoom_camera(zoom);
                window.set_title(&state.window_title());
                window.request_redraw();
            }
            WindowEvent::RedrawRequested if !state.render(window) => event_loop.exit(),
            WindowEvent::RedrawRequested => {}
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.startup_dialog.is_some() {
            if let Some(window) = self.window.as_ref() {
                window.request_redraw();
            }
            event_loop.set_control_flow(ControlFlow::WaitUntil(
                Instant::now() + Duration::from_millis(100),
            ));
            return;
        }
        if let (Some(window), Some(state)) = (self.window.as_ref(), self.state.as_mut()) {
            let now = Instant::now();
            if state.redraw_is_due(now) {
                window.request_redraw();
            } else {
                event_loop.set_control_flow(ControlFlow::WaitUntil(state.next_redraw_at));
            }
        }
    }
}

struct State {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    size: PhysicalSize<u32>,
    scale_factor: f64,
    startup: StartupConfig,
    frame_interval: Duration,
    next_redraw_at: Instant,
    clear: ClearPreset,
    frame: FrameContext,
    camera_buffer: wgpu::Buffer,
    camera_bind_group: wgpu::BindGroup,
    egui_context: egui::Context,
    egui_state: egui_winit::State,
    egui_renderer: egui_wgpu::Renderer,
    clipboard: Option<arboard::Clipboard>,
    copy_status: String,
    displayed_fps: f32,
    displayed_cpu_frame_ms: f32,
    displayed_cpu_budget_percent: f32,
    displayed_runtime_debug: String,
    last_fps_display_update: Instant,
    adapter_name: String,
    backend_name: String,
    gpu_timing_supported: bool,
    world_runtime: WorldRuntime,
    dab_batch: DabBatch,
    dab_renderer: DabRenderer,
    dynamic_dabs: DynamicDabField,
    scene_target: SceneTarget,
    finish_renderer: FinishRenderer,
    shadow_renderer: ShadowRenderer,
    terrain_renderer: TerrainRenderer,
    world_renderer: WorldRenderer,
    sky_renderer: SkyRenderer,
    physics: PhysicsState,
    replay: InputReplay,
    character: CharacterAdapter,
    camera_follow: CameraFollow,
    asset_report: AssetReport,
    clips_report: AssetReport,
    capture_supported: bool,
    capture_status: String,
    capture_feedback: Option<&'static str>,
    capture_feedback_until: Option<Instant>,
    brush_texture_ids: Vec<egui::TextureId>,
    show_brush_atlas: bool,
    brush_channel: usize,
    mouse_orbiting: bool,
    last_cursor_position: Option<PhysicalPosition<f64>>,
}

impl State {
    fn redraw_is_due(&mut self, now: Instant) -> bool {
        if now < self.next_redraw_at {
            return false;
        }
        self.next_redraw_at = now + self.frame_interval;
        true
    }

    async fn new(
        window: Arc<Window>,
        startup: StartupConfig,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let quality = startup.quality_settings.normalized();
        let world_definition = match startup.world {
            WorldChoice::AutumnTest => WorldDefinition::autumn_stage2()
                .with_quality(startup.quality)
                .with_quality_settings(quality),
        };
        let mut last_build_report = None;
        let world_runtime =
            WorldRuntime::build_with_progress(world_definition, |stage, fraction| {
                let percent = (fraction.clamp(0.0, 1.0) * 100.0).round() as u8;
                let bucket = if percent >= 100 {
                    100
                } else if percent >= 75 {
                    75
                } else if percent >= 50 {
                    50
                } else if percent >= 25 {
                    25
                } else {
                    0
                };
                if last_build_report != Some((stage, bucket)) {
                    eprintln!("World build [{}]: {bucket}%", stage.label());
                    last_build_report = Some((stage, bucket));
                }
            });
        let asset_report = AssetReport::load_default(asset_probe::cli_body_asset_override());
        let clips_report = AssetReport::load_clips(asset_probe::cli_clips_asset_override());
        let character = CharacterAdapter::from_asset_reports(&asset_report, &clips_report);
        let dynamic_dabs = DynamicDabField::new_with_counts(
            world_definition.generation(),
            quality.dynamic_leaf_count,
            quality.kick_particle_count,
        );
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::METAL,
            ..Default::default()
        });

        let surface = instance.create_surface(window.clone())?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
            })
            .await
            .map_err(|error| format!("no suitable Metal adapter: {error:?}"))?;

        let adapter_info = adapter.get_info();
        let adapter_features = adapter.features();
        let adapter_limits = adapter.limits();

        let device_descriptor = wgpu::DeviceDescriptor {
            label: Some("stage-01-device"),
            required_features: wgpu::Features::empty(),
            required_limits: adapter_limits.clone(),
            memory_hints: wgpu::MemoryHints::Performance,
            ..Default::default()
        };

        let (device, queue) = adapter
            .request_device(&device_descriptor)
            .await
            .map_err(|error| format!("failed to create device: {error}"))?;

        let capabilities = surface.get_capabilities(&adapter);
        let format = capabilities
            .formats
            .iter()
            .copied()
            .find(wgpu::TextureFormat::is_srgb)
            .or_else(|| capabilities.formats.first().copied())
            .ok_or("surface exposes no compatible texture formats")?;

        let present_mode = if capabilities
            .present_modes
            .contains(&wgpu::PresentMode::Fifo)
        {
            wgpu::PresentMode::Fifo
        } else {
            *capabilities
                .present_modes
                .first()
                .ok_or("surface exposes no present modes")?
        };

        let alpha_mode = *capabilities
            .alpha_modes
            .first()
            .ok_or("surface exposes no alpha modes")?;
        let capture_supported = capabilities.usages.contains(wgpu::TextureUsages::COPY_SRC);
        let surface_usage = if capture_supported {
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC
        } else {
            wgpu::TextureUsages::RENDER_ATTACHMENT
        };

        let size = window.inner_size();
        let frame = FrameContext::new(size.width.max(1), size.height.max(1), window.scale_factor());
        let surface_raster = world_runtime.surface_raster();
        let initial_render_frame =
            WorldRenderFrame::from_world(world_definition, WorldFrame::default(), surface_raster);
        let scene_target = SceneTarget::new(&device, size.width.max(1), size.height.max(1), format);
        let camera_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("stage-01-camera-uniform"),
            contents: bytemuck::bytes_of(&frame.camera_uniform(initial_render_frame)),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let camera_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("stage-01-camera-bind-group-layout"),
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
        let camera_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("stage-01-camera-bind-group"),
            layout: &camera_bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: camera_buffer.as_entire_binding(),
            }],
        });

        let world_render_packet = world_runtime.render_packet();
        let physics_packet = world_runtime.physics_packet();
        let mut dab_batch = DabBatch::new(
            world_definition.generation(),
            TERRAIN_DAB_COUNT,
            world_definition.config,
        );
        dab_batch.apply_terrain(surface_raster);
        for layer in world_render_packet.dab_layers() {
            dab_batch.append_layer(layer.kind(), layer.dabs().iter().copied());
        }
        let physics = PhysicsState::new(world_definition, physics_packet);
        let mut shadow_renderer = ShadowRenderer::new(&device, &camera_bind_group_layout);
        shadow_renderer.set_enabled(&queue, quality.shadows);
        let world_renderer = WorldRenderer::new(
            &device,
            format,
            DEPTH_FORMAT,
            &camera_bind_group_layout,
            world_render_packet,
            character.clone(),
            physics.snapshot(),
        );
        let terrain_surface_data = TerrainSurfaceData::upload(
            &device,
            &queue,
            surface_raster,
            world_definition.config.terrain_cells,
        );
        let terrain_renderer = TerrainRenderer::new(
            &device,
            format,
            DEPTH_FORMAT,
            &camera_bind_group_layout,
            shadow_renderer.receiver_bind_group_layout(),
            shadow_renderer.receiver_bind_group(),
            terrain_surface_data,
        );
        let brush_sheet = BrushSheet::generate();
        let dab_renderer = DabRenderer::new(
            &device,
            &queue,
            format,
            DEPTH_FORMAT,
            &camera_bind_group_layout,
            shadow_renderer.receiver_bind_group_layout(),
            shadow_renderer.receiver_bind_group(),
            &dab_batch,
            &brush_sheet,
        );
        let finish_renderer = FinishRenderer::new(
            &device,
            format,
            scene_target.color_view(),
            scene_target.depth_view(),
        );
        let sky_renderer = SkyRenderer::new(&device, format, startup.clear);
        let egui_context = egui::Context::default();
        let egui_state = egui_winit::State::new(
            egui_context.clone(),
            egui::ViewportId::ROOT,
            window.as_ref(),
            Some(window.scale_factor() as f32),
            None,
            None,
        );
        let mut egui_renderer =
            egui_wgpu::Renderer::new(&device, format, egui_wgpu::RendererOptions::default());
        let brush_texture_ids = dab_renderer
            .brush_debug_views()
            .iter()
            .map(|view| {
                egui_renderer.register_native_texture(&device, view, wgpu::FilterMode::Linear)
            })
            .collect();

        let state = Self {
            surface,
            device,
            queue,
            config: wgpu::SurfaceConfiguration {
                usage: surface_usage,
                format,
                width: size.width.max(1),
                height: size.height.max(1),
                present_mode,
                desired_maximum_frame_latency: quality.max_frame_latency,
                alpha_mode,
                view_formats: vec![],
            },
            size,
            scale_factor: window.scale_factor(),
            startup,
            frame_interval: Duration::from_secs_f32(1.0 / quality.max_fps as f32),
            next_redraw_at: Instant::now(),
            clear: startup.clear,
            frame,
            camera_buffer,
            camera_bind_group,
            egui_context,
            egui_state,
            egui_renderer,
            clipboard: arboard::Clipboard::new().ok(),
            copy_status: String::new(),
            displayed_fps: 0.0,
            displayed_cpu_frame_ms: 0.0,
            displayed_cpu_budget_percent: 0.0,
            displayed_runtime_debug: String::new(),
            last_fps_display_update: Instant::now(),
            adapter_name: adapter_info.name.clone(),
            backend_name: format!("{:?}", adapter_info.backend),
            gpu_timing_supported: adapter_features.contains(wgpu::Features::TIMESTAMP_QUERY),
            world_runtime,
            dab_batch,
            dab_renderer,
            dynamic_dabs,
            scene_target,
            finish_renderer,
            shadow_renderer,
            terrain_renderer,
            world_renderer,
            sky_renderer,
            physics,
            replay: InputReplay::new(),
            character,
            camera_follow: CameraFollow::new(),
            asset_report,
            clips_report,
            capture_supported,
            capture_status: String::new(),
            capture_feedback: None,
            capture_feedback_until: None,
            brush_texture_ids,
            show_brush_atlas: false,
            brush_channel: 0,
            mouse_orbiting: false,
            last_cursor_position: None,
        };

        state.surface.configure(&state.device, &state.config);

        println!(
            "{} — {} and character/physics bridge",
            project::DISPLAY_NAME,
            project::SCENE_LABEL
        );
        println!("OS: {}", std::env::consts::OS);
        println!("Adapter: {}", adapter_info.name);
        println!("Backend: {:?}", adapter_info.backend);
        println!("Device type: {:?}", adapter_info.device_type);
        println!(
            "Vendor/device: {}/{}",
            adapter_info.vendor, adapter_info.device
        );
        println!("Surface format: {:?}", state.config.format);
        println!("Present mode: {:?}", state.config.present_mode);
        println!("Alpha mode: {:?}", state.config.alpha_mode);
        println!("Surface capture: {}", state.capture_supported);
        println!(
            "Surface size: {}x{}",
            state.config.width, state.config.height
        );
        println!("Scale factor: {:.2}", state.scale_factor);
        println!("MSAA: 1x; multisampling is not enabled in the current renderer");
        println!(
            "Timestamp queries: {}",
            adapter_features.contains(wgpu::Features::TIMESTAMP_QUERY)
        );
        println!(
            "Limits: max_texture_dimension_2d={}, max_bind_groups={}",
            adapter_limits.max_texture_dimension_2d, adapter_limits.max_bind_groups
        );
        println!(
            "Camera: position={:?}, target={:?}, aspect={:.3}",
            state.frame.camera.position(),
            state.frame.camera.target,
            state.frame.aspect()
        );
        println!(
            "Dabs: {} instances, selected={}, revision={}, draw_calls=9",
            state.dab_batch.len(),
            state.dab_batch.selected(),
            state.dab_batch.revision()
        );
        println!(
            "Inverse view-projection determinant: {:.6}",
            state
                .frame
                .camera
                .inverse_view_projection(state.frame.aspect())
                .determinant()
        );
        println!(
            "Controls: LMB drag orbit, W/S move, A/D turn, P replay, K follow camera, arrows orbit, +/- zoom, U mutate Dab, B atlas, F raw/finish, D depth debug, L shadow, R/H/G/S channels, 1/2/3 clear, Escape close"
        );
        println!(
            "Body asset report: {} (use --body-asset <path> for an override)",
            state.asset_report.compact()
        );
        println!(
            "Clips asset report: {} (use --clips-asset <path> or --asset <path>)",
            state.clips_report.compact()
        );
        println!(
            "Character bridge: source={} fallback={}",
            state.character.source_label(),
            state.character.fallback_reason()
        );
        println!("Character motion: {}", state.character.motion_summary());
        println!("Character marker: {}", state.character.marker_label());

        Ok(state)
    }

    fn set_clear(&mut self, clear: ClearPreset) {
        self.clear = clear;
        self.sky_renderer.set_clear(&self.queue, clear);
    }

    fn set_scale_factor(&mut self, scale_factor: f64) {
        self.scale_factor = scale_factor;
        self.frame.set_pixel_ratio(scale_factor);
    }

    fn orbit_camera(&mut self, yaw_delta: f32, pitch_delta: f32) {
        self.camera_follow
            .orbit(&mut self.frame.camera, yaw_delta, pitch_delta);
    }

    fn zoom_camera(&mut self, amount: f32) {
        self.frame.camera.zoom(amount);
    }

    fn set_mouse_orbiting(&mut self, orbiting: bool) {
        self.mouse_orbiting = orbiting;
    }

    fn cursor_moved(&mut self, position: PhysicalPosition<f64>, allow_orbit: bool) -> bool {
        let delta = self
            .last_cursor_position
            .map(|previous| (position.x - previous.x, position.y - previous.y));
        self.last_cursor_position = Some(position);

        if !allow_orbit || !self.mouse_orbiting {
            return false;
        }

        let Some(delta) = delta else {
            return false;
        };

        self.orbit_camera(delta.0 as f32 * 0.008, -delta.1 as f32 * 0.008);
        true
    }

    fn clear_cursor_position(&mut self) {
        self.last_cursor_position = None;
        self.mouse_orbiting = false;
    }

    fn mutate_selected_dab(&mut self) {
        self.dab_batch.mutate_selected();
        self.dab_renderer
            .upload_selected(&self.queue, &self.dab_batch);
    }

    fn resize(&mut self, size: PhysicalSize<u32>) {
        self.size = size;

        if size.width == 0 || size.height == 0 {
            return;
        }

        self.config.width = size.width;
        self.config.height = size.height;
        self.frame.resize(size.width, size.height);
        self.scene_target
            .resize(&self.device, size.width, size.height, self.config.format);
        self.finish_renderer.resize_scene(
            &self.device,
            self.scene_target.color_view(),
            self.scene_target.depth_view(),
        );
        self.surface.configure(&self.device, &self.config);
    }

    fn window_title(&self) -> String {
        let position = self.frame.camera.position();
        format!(
            "{} — {} — {} — {}×{} — cam:{:.1},{:.1},{:.1} — clear:{}",
            project::DISPLAY_NAME,
            self.startup.quality_label(),
            self.startup.world.label(),
            self.size.width,
            self.size.height,
            position.x,
            position.y,
            position.z,
            self.clear.name
        )
    }

    fn runtime_debug_text(&self) -> String {
        let camera = &self.frame.camera;
        let world_frame = self.world_runtime.frame();
        let position = world_frame.camera_position;
        let player_ground = world_frame.player_ground;
        let surface = self
            .world_runtime
            .surface_raster()
            .sample(glam::Vec2::new(player_ground.x, player_ground.z));
        let surface_map = surface;
        let world_definition = self.world_runtime.definition();
        let bounds = world_definition.bounds();
        let spawn = world_definition.spawn();
        let generation = world_definition.generation();
        let supported_scene_count = SceneId::all().len();
        let seed_domain_count = SeedDomain::all().len();
        let ring_layer_count = RingLayer::ALL.len();
        let dab_orientation_count = DabOrientation::ALL.len();
        let render_packet = self.world_runtime.render_packet();
        let physics_packet = self.world_runtime.physics_packet();
        let render_visible_count = render_packet
            .objects()
            .iter()
            .filter(|object| object.visibility.contains(0.0))
            .count();
        let shadow_object_count = render_packet
            .objects()
            .iter()
            .filter(|object| object.casts_shadow)
            .count();
        let shadow_layer_count = render_packet
            .objects()
            .iter()
            .filter(|object| object.render_layers.contains(RenderLayer::Shadow))
            .count();
        let tree_object_count = render_packet
            .objects()
            .iter()
            .filter(|object| object.kind == WorldObjectKind::Tree)
            .count();
        let near_object_count = render_packet
            .objects()
            .iter()
            .filter(|object| object.tier == WorldTier::Near)
            .count();
        let middle_object_count = render_packet
            .objects()
            .iter()
            .filter(|object| object.tier == WorldTier::Middle)
            .count();
        let far_object_count = render_packet
            .objects()
            .iter()
            .filter(|object| object.tier == WorldTier::Far)
            .count();
        let render_layer_count = RenderLayer::ALL.len();
        let world_tier_count = WorldTier::ALL.len();
        let static_floor_count = render_packet
            .dab_layers()
            .iter()
            .filter(|layer| {
                matches!(
                    layer.kind(),
                    DabLayerKind::TreeFloor
                        | DabLayerKind::Foliage
                        | DabLayerKind::Undergrowth
                        | DabLayerKind::Flowers
                )
            })
            .map(|layer| layer.dabs().len())
            .sum::<usize>();
        let (ring_carpet_count, ring_undergrowth_count) = self.world_runtime.ring_layer_counts();
        let representation_lod = self.world_runtime.representation_lod();
        let lod_counts = representation_lod.band_counts();
        let lod_camera = representation_lod.camera_position();
        let lod_policy = representation_lod.policy();
        let render_frame = WorldRenderFrame::from_world(
            world_definition,
            self.world_runtime.frame(),
            self.world_runtime.surface_raster(),
        );
        let haze_100 =
            render_frame.mist_between(position, position + glam::Vec3::new(0.0, 0.0, 100.0));
        let haze_300 =
            render_frame.mist_between(position, position + glam::Vec3::new(0.0, 0.0, 300.0));

        format!(
            "stage={}\nstartup_world={} startup_resolution={} quality={} max_fps={} shadows={} dab_density={:.2} floor_density={:.2} forest_density={:.2}\nworld={} seed={} seed_probe={:.5} generation={} scenes={} seed_domains={} ring_layers={} dab_orientations={} render_layers={} world_tiers={} near_tier_level={} world_time={:.3} bounds={:.1} playable_bounds={:.1} objects={} render_objects={} render_tree_objects={} render_near_objects={} render_middle_objects={} render_far_objects={} render_visible={} shadow_objects={} shadow_layers={} spawn=({:.2},{:.2}) surface_y={:.3} surface_path={:.2} surface_sample_step={:.3} surface_map_y={:.3} surface_map_path={:.2} surface_map_extent={:.1} surface_map_content_extent={:.1} surface_map_resolution={} surface_map_height_texels={} surface_map_classification_texels={} render_surface_extent={:.1} render_surface_content_extent={:.1} render_surface_resolution={} render_surface_texels={} physics_surface_extent={:.1} physics_surface_resolution={} physics_surface_texels={} ring_origin=({},{}) ring_cells={} static_floor={} ring_carpet={} ring_undergrowth={} ring_revision={} lod_revision={} lod_visible={} lod_near={} lod_middle={} lod_far={} lod_packets={} lod_camera=({:.1},{:.1},{:.1}) lod_far_start={:.1} lod_cull_end={:.1} haze_100={:.3} haze_300={:.3} ring_levels={} ring_level0_origin=({},{})\nbackend={}\ngpu={}\nformat={:?}\nviewport={}x{}\ndpr={:.2}\nframe={} fps={:.1} dt_ms={:.3} sim_s={:.3}\ncamera_pos=({:.3},{:.3},{:.3}) target=({:.3},{:.3},{:.3}) yaw={:.3} pitch={:.3} distance={:.3} aspect={:.3}\nclear={}\ngrid=off dabs={} selected={} dab_revision={} dynamic_dabs={} dynamic_leaves={} kick_particles={} ring_dabs={} character_dabs={} dab_layers={:?} draw_calls=9 finish={} shadow={} brush_atlas={} player_pos=({:.2},{:.2},{:.2}) player_vel=({:.2},{:.2},{:.2}) heading_yaw={:.3} grounded={} sprinting={} backward={} ray_m={:.2} physics_steps={} colliders={} replay={} replay_step={} camera_mode={} body_source={} body_status={} body_bytes={} body_nodes={} body_meshes={} body_skins={} body_clips={} body_primitives={} body_skinned_nodes={} body_attributes={} clips_source={} clips_status={} clips_bytes={} clips_nodes={} clips_clips={} clips_clip_names={} character_source={} character_motion={} pinned_dab={} character_fallback={}",
            project::RUNTIME_STAGE,
            self.startup.world.label(),
            self.startup.resolution.label(),
            self.startup.quality_label(),
            self.startup.quality_settings.max_fps,
            self.startup.quality_settings.shadows,
            self.startup.quality_settings.dab_density,
            self.startup.quality_settings.floor_density,
            self.startup.quality_settings.forest_density,
            world_definition.scene.label(),
            generation.seed().value(),
            world_definition.seed_probe(),
            generation.generation_version(),
            supported_scene_count,
            seed_domain_count,
            ring_layer_count,
            dab_orientation_count,
            render_layer_count,
            world_tier_count,
            WorldTier::Near.level(),
            world_frame.time,
            bounds.extent,
            bounds.playable_extent(),
            self.world_runtime.layout().objects().len(),
            render_packet.objects().len(),
            tree_object_count,
            near_object_count,
            middle_object_count,
            far_object_count,
            render_visible_count,
            shadow_object_count,
            shadow_layer_count,
            spawn.x,
            spawn.z,
            surface.position.y,
            surface.classification.path,
            self.world_runtime.surface_field().sample_step,
            surface_map.position.y,
            surface_map.classification.path,
            self.world_runtime.surface_raster().extent(),
            self.world_runtime.surface_raster().content_extent(),
            self.world_runtime.surface_raster().resolution(),
            self.world_runtime.surface_raster().heights().len(),
            self.world_runtime
                .surface_raster()
                .classification_rgba()
                .len(),
            render_packet.surface().extent(),
            render_packet.surface().content_extent(),
            render_packet.surface().resolution(),
            render_packet.surface().classification_rgba().len(),
            physics_packet.terrain().extent(),
            physics_packet.terrain().resolution(),
            physics_packet.terrain().heights().len(),
            self.world_runtime.ring_set().origin_cell()[0],
            self.world_runtime.ring_set().origin_cell()[1],
            self.world_runtime.ring_set().cells().len(),
            static_floor_count,
            ring_carpet_count,
            ring_undergrowth_count,
            self.world_runtime.ground_ring_revision(),
            representation_lod.revision(),
            representation_lod.visible_count(),
            lod_counts[0],
            lod_counts[1],
            lod_counts[2],
            self.world_runtime.representation_packets().len(),
            lod_camera.x,
            lod_camera.y,
            lod_camera.z,
            lod_policy.far_start,
            lod_policy.cull_end,
            haze_100,
            haze_300,
            self.world_runtime.ring_set().policy().levels,
            self.world_runtime.ring_set().level_origin_cell(0)[0],
            self.world_runtime.ring_set().level_origin_cell(0)[1],
            self.backend_name,
            self.adapter_name,
            self.config.format,
            self.frame.viewport_width,
            self.frame.viewport_height,
            self.frame.pixel_ratio,
            self.frame.frame_index,
            self.frame.fps,
            self.frame.dt * 1000.0,
            self.frame.simulation_time,
            position.x,
            position.y,
            position.z,
            camera.target.x,
            camera.target.y,
            camera.target.z,
            camera.yaw,
            camera.pitch,
            camera.distance,
            self.frame.aspect(),
            self.clear.name,
            self.dab_renderer.instance_count(),
            self.dab_batch.selected(),
            self.dab_batch.revision(),
            self.dab_renderer.dynamic_instance_count(),
            self.dynamic_dabs.falling_leaf_count(),
            self.dynamic_dabs.active_particle_count(),
            self.dab_renderer.ring_instance_count(),
            self.dab_renderer.character_instance_count(),
            self.dab_batch.layer_counts(),
            self.finish_renderer.mode_label(),
            self.shadow_renderer.mode_label(),
            BrushChannel::ALL[self.brush_channel].label(),
            self.physics.snapshot().position.x,
            self.physics.snapshot().position.y,
            self.physics.snapshot().position.z,
            self.physics.snapshot().velocity.x,
            self.physics.snapshot().velocity.y,
            self.physics.snapshot().velocity.z,
            self.physics.snapshot().heading_yaw,
            self.physics.snapshot().grounded,
            self.physics.snapshot().sprinting,
            self.physics.snapshot().backward,
            self.physics.snapshot().ray_length,
            self.physics.snapshot().fixed_steps,
            self.physics.collider_count(),
            self.replay.status_label(),
            self.replay.step(),
            self.camera_follow.mode_label(),
            self.asset_report.source_kind,
            self.asset_report.status,
            self.asset_report.bytes,
            self.asset_report.nodes,
            self.asset_report.meshes,
            self.asset_report.skins,
            self.asset_report.animations,
            self.asset_report.primitives,
            self.asset_report.skinned_nodes,
            self.asset_report.attributes,
            self.clips_report.source_kind,
            self.clips_report.status,
            self.clips_report.bytes,
            self.clips_report.nodes,
            self.clips_report.animations,
            self.clips_report.clip_names,
            self.character.source_label(),
            self.character.animation_state(self.physics.snapshot()),
            self.character.marker_label(),
            self.character.fallback_reason(),
        )
    }

    fn copy_runtime_debug(&mut self) {
        let text = self.runtime_debug_text();
        self.copy_status = match self.clipboard.as_mut() {
            Some(clipboard) => match clipboard.set_text(text) {
                Ok(()) => "Copied runtime debug to clipboard".to_owned(),
                Err(error) => format!("Clipboard error: {error}"),
            },
            None => "Clipboard unavailable".to_owned(),
        };
    }

    fn render(&mut self, window: &Window) -> bool {
        if self.size.width == 0 || self.size.height == 0 {
            return true;
        }

        let cpu_frame_start = Instant::now();
        self.frame.tick(Instant::now());
        self.replay.update(self.frame.dt, &mut self.physics);
        self.physics.step(self.frame.dt);
        self.camera_follow.update(
            &mut self.frame.camera,
            self.physics.snapshot().ground_point,
            self.physics.snapshot().heading_yaw,
        );
        camera_collision::keep_above_terrain(
            &mut self.frame.camera,
            self.world_runtime.surface_raster(),
        );
        camera_collision::keep_behind_colliders(
            &mut self.frame.camera,
            self.physics.camera_colliders(),
            self.frame.dt,
        );
        let camera_position = self.frame.camera.position();
        self.world_runtime.update(WorldFrame::new(
            self.frame.dt,
            self.frame.simulation_time,
            camera_position,
            self.physics.snapshot().ground_point,
        ));
        let representation_revision = self.world_runtime.representation_lod().revision();
        self.world_renderer.update_representation_lod(
            &self.queue,
            self.world_runtime.render_packet().tree_geometry_ranges(),
            self.world_runtime.representation_packets(),
            representation_revision,
        );
        self.dab_renderer.update_representation_lod(
            &self.queue,
            self.dab_batch.layer_range(DabLayerKind::Tree),
            self.world_runtime.render_packet().tree_dab_ranges(),
            self.world_runtime.representation_packets(),
            representation_revision,
        );
        let dynamic_dabs = self.dynamic_dabs.update(
            self.frame.dt,
            self.frame.simulation_time,
            camera_position,
            self.physics.snapshot(),
            self.world_runtime.surface_raster(),
        );
        self.dab_renderer
            .update_dynamic(&self.device, &self.queue, dynamic_dabs);
        self.world_renderer
            .update_debug(&self.queue, self.physics.snapshot());
        let pinned_dab = self.world_renderer.pinned_dab(self.physics.snapshot());
        let ring_cells = self.world_runtime.ground_ring_cells();
        self.dab_renderer.update_ring(
            &self.device,
            &self.queue,
            ring_cells,
            self.world_runtime.ground_ring_revision(),
        );
        self.dab_renderer.update_character(&self.queue, pinned_dab);
        if self.displayed_runtime_debug.is_empty()
            || self.last_fps_display_update.elapsed() >= Duration::from_millis(250)
        {
            self.displayed_fps = self.frame.fps;
            self.displayed_runtime_debug = self.runtime_debug_text();
            self.last_fps_display_update = Instant::now();
        }
        let render_frame = WorldRenderFrame::from_world(
            self.world_runtime.definition(),
            self.world_runtime.frame(),
            self.world_runtime.surface_raster(),
        );
        let camera_uniform = self.frame.camera_uniform(render_frame);
        self.queue
            .write_buffer(&self.camera_buffer, 0, bytemuck::bytes_of(&camera_uniform));
        self.sky_renderer.update_camera(
            &self.queue,
            self.frame
                .camera
                .inverse_view_projection(self.frame.aspect()),
            self.frame.camera.position(),
            render_frame,
        );
        self.finish_renderer.update_camera(
            &self.queue,
            self.frame
                .camera
                .inverse_view_projection(self.frame.aspect()),
        );

        let raw_input = self.egui_state.take_egui_input(window);
        let runtime_debug = self.displayed_runtime_debug.clone();
        let copy_status = self.copy_status.clone();
        let capture_status = self.capture_status.clone();
        let now = Instant::now();
        let screenshot_feedback_visible = match self.capture_feedback_until {
            Some(deadline) if deadline > now => true,
            Some(_) => {
                self.capture_feedback = None;
                self.capture_feedback_until = None;
                false
            }
            None => false,
        };
        let copy_requested = std::cell::Cell::new(false);
        let screenshot_requested = std::cell::Cell::new(false);
        let full_output = self.egui_context.run(raw_input, |context| {
            if screenshot_feedback_visible {
                egui::Area::new(egui::Id::new("oil-paint-screenshot-feedback"))
                    .order(egui::Order::Foreground)
                    .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 12.0))
                    .show(context, |ui| {
                        egui::Frame::new()
                            .fill(egui::Color32::from_rgba_unmultiplied(24, 44, 30, 235))
                            .stroke(egui::Stroke::new(
                                1.0_f32,
                                egui::Color32::from_rgb(135, 215, 155),
                            ))
                            .corner_radius(4.0)
                            .inner_margin(egui::Margin::symmetric(8, 4))
                            .show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new(
                                        self.capture_feedback.unwrap_or("Screenshot saved"),
                                    )
                                    .color(egui::Color32::WHITE)
                                    .strong(),
                                );
                            });
                    });
            }

            egui::Window::new(project::RUNTIME_DEBUG_ID)
                .id(egui::Id::new(project::RUNTIME_DEBUG_ID))
                .default_pos(egui::pos2(12.0, 12.0))
                .title_bar(false)
                .resizable(false)
                .show(context, |ui| {
                    let debug_header =
                        egui::collapsing_header::CollapsingState::load_with_default_open(
                            context,
                            egui::Id::new("oil-paint-world-runtime-debug-body"),
                            false,
                        );
                    debug_header
                        .show_header(ui, |ui| {
                            ui.label(
                                egui::RichText::new(format!(
                                    "FPS: {:.1} · CPU: {:.1} ms ({:.0}%) · GPU: {}",
                                    self.displayed_fps,
                                    self.displayed_cpu_frame_ms,
                                    self.displayed_cpu_budget_percent,
                                    if self.gpu_timing_supported {
                                        "not sampled"
                                    } else {
                                        "n/a"
                                    }
                                ))
                                .color(egui::Color32::from_rgb(210, 235, 215))
                                .strong(),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if debug_icons::screenshot_button(ui).clicked() {
                                        screenshot_requested.set(true);
                                    }
                                    if debug_icons::clipboard_button(ui).clicked() {
                                        copy_requested.set(true);
                                    }
                                },
                            );
                        })
                        .body(|ui| {
                            ui.small(format!(
                                "{} · {}",
                                project::DISPLAY_NAME,
                                project::SCENE_LABEL
                            ));
                            ui.small(format!(
                                "Character: {} · {}",
                                self.character.source_label(),
                                self.character.fallback_reason()
                            ));
                            ui.small(format!(
                                "Locomotion: {}",
                                self.character.animation_state(self.physics.snapshot())
                            ));
                            ui.small(format!(
                                "Pinned dab: {} · follows current pose",
                                self.character.marker_label()
                            ));
                            ui.small(format!(
                                "Replay: {} · step {}",
                                self.replay.status_label(),
                                self.replay.step()
                            ));
                            ui.small(format!(
                                "Camera: {} · K: free/follow",
                                self.camera_follow.mode_label()
                            ));
                            ui.small(format!(
                                "Body: {} · {}",
                                self.asset_report.source_kind, self.asset_report.status
                            ));
                            ui.small(format!(
                                "Body schema: primitives={} skinned_nodes={} attributes={}",
                                self.asset_report.primitives,
                                self.asset_report.skinned_nodes,
                                self.asset_report.attributes
                            ));
                            ui.small(format!(
                                "Clips: {} · {} · {} clips",
                                self.clips_report.source_kind,
                                self.clips_report.status,
                                self.clips_report.animations
                            ));
                            ui.small(
                                "Launch with --body-asset <body.glb> and --clips-asset <clips.glb>",
                            );
                            if self.show_brush_atlas {
                                let channel = BrushChannel::ALL[self.brush_channel];
                                ui.label(format!("Brush atlas · {}", channel.label()));
                                ui.image(egui::load::SizedTexture::new(
                                    self.brush_texture_ids[self.brush_channel],
                                    egui::vec2(256.0, 256.0),
                                ));
                            }
                            if !copy_status.is_empty() {
                                ui.small(copy_status.as_str());
                            }
                            if !capture_status.is_empty() {
                                ui.small(capture_status.as_str());
                            }
                            ui.separator();
                            ui.small(runtime_debug.as_str());
                        });
                });

            egui::Window::new(project::RUNTIME_CONTROLS_ID)
                .id(egui::Id::new(project::RUNTIME_CONTROLS_ID))
                .default_pos(egui::pos2(12.0, 58.0))
                .title_bar(false)
                .default_width(180.0)
                .min_width(180.0)
                .resizable(false)
                .show(context, |ui| {
                    ui.set_min_width(180.0);
                    ui.style_mut()
                        .text_styles
                        .insert(egui::TextStyle::Small, egui::FontId::proportional(12.0));
                    let controls_header =
                        egui::collapsing_header::CollapsingState::load_with_default_open(
                            context,
                            egui::Id::new("oil-paint-world-runtime-controls-body"),
                            false,
                        );
                    controls_header
                        .show_header(ui, |ui| {
                            ui.label(
                                egui::RichText::new("Controls")
                                    .color(egui::Color32::from_rgb(210, 235, 215))
                                    .strong(),
                            );
                        })
                        .body(|ui| {
                            ui.small(format!(
                                "Locomotion: {} · Shift run",
                                self.character.animation_state(self.physics.snapshot())
                            ));
                            controls_ui::shortcut_line(
                                ui,
                                &[("W", true), ("/", false), ("S", true)],
                                "move along facing ·",
                            );
                            controls_ui::shortcut_line(
                                ui,
                                &[("A", true), ("/", false), ("D", true)],
                                "turn ·",
                            );
                            controls_ui::shortcut_line(ui, &[("S", true)], "backs up");
                            controls_ui::shortcut_line(ui, &[("LMB drag", true)], "orbit ·");
                            controls_ui::shortcut_line(ui, &[("wheel", true)], "zoom");
                            controls_ui::shortcut_line(
                                ui,
                                &[("P", true)],
                                "restart scripted route ·",
                            );
                            controls_ui::shortcut_line(ui, &[("K", true)], "free/follow camera");
                            controls_ui::shortcut_line(ui, &[("U", true)], "mutate selected dab ·");
                            controls_ui::shortcut_line(ui, &[("C", true)], "copy runtime debug");
                            controls_ui::shortcut_line(ui, &[("F", true)], "raw/finish ·");
                            controls_ui::shortcut_line(ui, &[("D", true)], "depth debug ·");
                            controls_ui::shortcut_line(ui, &[("L", true)], "shadow ·");
                            controls_ui::shortcut_line(ui, &[("B", true)], "brush atlas");
                            controls_ui::shortcut_line(
                                ui,
                                &[
                                    ("R", true),
                                    ("/", false),
                                    ("H", true),
                                    ("/", false),
                                    ("G", true),
                                    ("/", false),
                                    ("S", true),
                                ],
                                "RGB/height/coverage/streak",
                            );
                        });
                });
        });
        self.egui_state
            .handle_platform_output(window, full_output.platform_output);
        if copy_requested.get() {
            self.copy_runtime_debug();
        }
        let capture_requested = screenshot_requested.get();

        let paint_jobs = self
            .egui_context
            .tessellate(full_output.shapes, full_output.pixels_per_point);
        let screen_descriptor = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [self.config.width, self.config.height],
            pixels_per_point: window.scale_factor() as f32,
        };
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("stage-05-render-encoder"),
            });
        for (texture_id, image_delta) in &full_output.textures_delta.set {
            self.egui_renderer
                .update_texture(&self.device, &self.queue, *texture_id, image_delta);
        }
        let egui_command_buffers = self.egui_renderer.update_buffers(
            &self.device,
            &self.queue,
            &mut encoder,
            &paint_jobs,
            &screen_descriptor,
        );

        let output = match self.surface.get_current_texture() {
            Ok(output) => output,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                self.surface.configure(&self.device, &self.config);
                return true;
            }
            Err(wgpu::SurfaceError::Timeout) => {
                eprintln!("surface acquisition timed out");
                return true;
            }
            Err(wgpu::SurfaceError::OutOfMemory) => {
                eprintln!("surface acquisition failed: out of memory");
                return false;
            }
            Err(error) => {
                eprintln!("surface acquisition failed: {error}");
                return true;
            }
        };

        let view = output
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let capture = if capture_requested && self.capture_supported {
            Some(SurfaceCapture::new(
                &self.device,
                self.config.width,
                self.config.height,
            ))
        } else {
            if capture_requested {
                self.capture_status = "Surface capture is unavailable on this adapter".to_owned();
            }
            None
        };

        if self.shadow_renderer.is_enabled() {
            {
                let mut _shadow_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("stage-10-shadow-pass"),
                    color_attachments: &[],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: self.shadow_renderer.shadow_view(),
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(1.0),
                            store: wgpu::StoreOp::Store,
                        }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                self.world_renderer.render_shadow(
                    &mut _shadow_pass,
                    self.shadow_renderer.shadow_camera_bind_group(),
                );
            }

            {
                let mut _figure_shadow_pass =
                    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("stage-18-figure-shadow-pass"),
                        color_attachments: &[],
                        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                            view: self.shadow_renderer.figure_shadow_view(),
                            depth_ops: Some(wgpu::Operations {
                                load: wgpu::LoadOp::Clear(1.0),
                                store: wgpu::StoreOp::Store,
                            }),
                            stencil_ops: None,
                        }),
                        timestamp_writes: None,
                        occlusion_query_set: None,
                    });
                self.world_renderer.render_character_shadow(
                    &mut _figure_shadow_pass,
                    self.shadow_renderer.shadow_camera_bind_group(),
                );
            }
        }

        {
            let mut _render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("stage-10-scene-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: self.scene_target.color_view(),
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(self.clear.color),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: self.scene_target.depth_view(),
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            self.sky_renderer.render(&mut _render_pass);
            self.terrain_renderer
                .render(&mut _render_pass, &self.camera_bind_group);
            self.world_renderer
                .render(&mut _render_pass, &self.camera_bind_group);
            self.dab_renderer
                .render(&mut _render_pass, &self.camera_bind_group);
        }

        {
            let mut _finish_render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("stage-10-finish-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(self.clear.color),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            self.finish_renderer.render(&mut _finish_render_pass);
        }

        {
            let mut _ui_render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("stage-10-ui-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            self.egui_renderer.render(
                &mut _ui_render_pass.forget_lifetime(),
                &paint_jobs,
                &screen_descriptor,
            );
        }
        if let Some(capture) = capture.as_ref() {
            capture.encode(&mut encoder, &output.texture);
        }

        for texture_id in &full_output.textures_delta.free {
            self.egui_renderer.free_texture(texture_id);
        }

        self.queue
            .submit(egui_command_buffers.into_iter().chain([encoder.finish()]));
        if let Some(capture) = capture {
            self.capture_status = match capture.save(&self.device, self.config.format) {
                Ok(path) => {
                    self.capture_feedback = Some("Screenshot saved");
                    self.capture_feedback_until = Some(Instant::now() + Duration::from_secs(2));
                    match capture::save_runtime_report(&path, &self.displayed_runtime_debug) {
                        Ok(runtime_path) => format!(
                            "Saved screenshot: {} · runtime: {}",
                            path.display(),
                            runtime_path.display()
                        ),
                        Err(error) => format!(
                            "Saved screenshot: {} · runtime error: {error}",
                            path.display()
                        ),
                    }
                }
                Err(error) => {
                    self.capture_feedback = Some("Screenshot failed");
                    self.capture_feedback_until = Some(Instant::now() + Duration::from_secs(2));
                    format!("Screenshot error: {error}")
                }
            };
        }
        output.present();
        let cpu_frame_ms = cpu_frame_start.elapsed().as_secs_f32() * 1000.0;
        let cpu_budget_ms = self.frame_interval.as_secs_f32() * 1000.0;
        self.displayed_cpu_frame_ms = cpu_frame_ms;
        self.displayed_cpu_budget_percent = if cpu_budget_ms > 0.0 {
            cpu_frame_ms / cpu_budget_ms * 100.0
        } else {
            0.0
        };
        true
    }
}

fn main() {
    let event_loop = EventLoop::new().expect("failed to create event loop");
    let startup = StartupConfig::from_args();
    println!("Startup: {}", startup.summary());
    let mut app = App::new(startup);

    event_loop
        .run_app(&mut app)
        .expect("native event loop failed");
}
