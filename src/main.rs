use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use app_config::{ClearPreset, INITIAL_HEIGHT, INITIAL_WIDTH};
use asset_probe::AssetReport;
use brush::{BrushChannel, BrushSheet};
use camera::FrameContext;
use camera_follow::CameraFollow;
use capture::SurfaceCapture;
use character::CharacterAdapter;
use dab::{DabBatch, TERRAIN_DAB_COUNT};
use dab_renderer::DabRenderer;
use depth::DEPTH_FORMAT;
use finish_renderer::FinishRenderer;
use physics::PhysicsState;
use replay::InputReplay;
use scene_target::SceneTarget;
use shadow_renderer::ShadowRenderer;
use sky_renderer::SkyRenderer;
use terrain::Terrain;
use terrain_renderer::TerrainRenderer;
use wgpu::util::DeviceExt;
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalSize, PhysicalPosition, PhysicalSize},
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{Window, WindowId},
};
use world_renderer::WorldRenderer;
use world_slice::WorldSlice;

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
mod finish_renderer;
mod flower_dabs;
mod foliage_dabs;
mod grid;
mod movement;
mod path_dabs;
mod physics;
mod project;
mod replay;
mod scene_target;
mod shadow_renderer;
mod sky_renderer;
mod terrain;
mod terrain_mesh;
mod terrain_renderer;
mod tree;
mod tree_dabs;
mod tree_floor_dabs;
mod undergrowth_dabs;
mod world_config;
mod world_renderer;
mod world_slice;

struct App {
    initial_clear: ClearPreset,
    window: Option<Arc<Window>>,
    state: Option<State>,
}

impl App {
    fn new(initial_clear: ClearPreset) -> Self {
        Self {
            initial_clear,
            window: None,
            state: None,
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }

        event_loop.set_control_flow(ControlFlow::Poll);

        let window_attributes = Window::default_attributes()
            .with_title(project::WINDOW_TITLE)
            .with_inner_size(LogicalSize::new(INITIAL_WIDTH, INITIAL_HEIGHT))
            .with_resizable(true);

        let window = Arc::new(
            event_loop
                .create_window(window_attributes)
                .expect("failed to create native window"),
        );

        let state = match pollster::block_on(State::new(window.clone(), self.initial_clear)) {
            Ok(state) => state,
            Err(error) => {
                eprintln!("{} initialization failed: {error}", project::DISPLAY_NAME);
                event_loop.exit();
                return;
            }
        };

        window.set_title(&state.window_title());
        window.request_redraw();
        self.window = Some(window);
        self.state = Some(state);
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

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(window) = self.window.as_ref() {
            window.request_redraw();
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
    displayed_runtime_debug: String,
    last_fps_display_update: Instant,
    adapter_name: String,
    backend_name: String,
    dab_batch: DabBatch,
    dab_renderer: DabRenderer,
    scene_target: SceneTarget,
    finish_renderer: FinishRenderer,
    shadow_renderer: ShadowRenderer,
    terrain: Terrain,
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
    async fn new(
        window: Arc<Window>,
        clear: ClearPreset,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let asset_report = AssetReport::load_default(asset_probe::cli_body_asset_override());
        let clips_report = AssetReport::load_clips(asset_probe::cli_clips_asset_override());
        let character = CharacterAdapter::from_asset_reports(&asset_report, &clips_report);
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
        let scene_target = SceneTarget::new(&device, size.width.max(1), size.height.max(1), format);
        let camera_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("stage-01-camera-uniform"),
            contents: bytemuck::bytes_of(&frame.camera_uniform()),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let camera_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("stage-01-camera-bind-group-layout"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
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

        let terrain = Terrain::new();
        let mut dab_batch = DabBatch::new(42, TERRAIN_DAB_COUNT);
        dab_batch.apply_terrain(&terrain);
        dab_batch.extend_static(tree_dabs::generate(&terrain));
        dab_batch.extend_static(tree_floor_dabs::generate(&terrain));
        dab_batch.extend_static(path_dabs::generate(&terrain));
        dab_batch.extend_static(foliage_dabs::generate(&terrain));
        dab_batch.extend_static(undergrowth_dabs::generate(&terrain));
        dab_batch.extend_static(flower_dabs::generate(&terrain));
        let physics = PhysicsState::new(&terrain);
        let shadow_renderer = ShadowRenderer::new(&device, &camera_bind_group_layout);
        let world_slice = WorldSlice::new(&terrain);
        let world_renderer = WorldRenderer::new(
            &device,
            format,
            DEPTH_FORMAT,
            &camera_bind_group_layout,
            &world_slice,
            character.clone(),
            physics.snapshot(),
        );
        let terrain_renderer = TerrainRenderer::new(
            &device,
            format,
            DEPTH_FORMAT,
            &camera_bind_group_layout,
            shadow_renderer.receiver_bind_group_layout(),
            shadow_renderer.receiver_bind_group(),
            &terrain,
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
        let sky_renderer = SkyRenderer::new(&device, format, clear);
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
                desired_maximum_frame_latency: 2,
                alpha_mode,
                view_formats: vec![],
            },
            size,
            scale_factor: window.scale_factor(),
            clear,
            frame,
            camera_buffer,
            camera_bind_group,
            egui_context,
            egui_state,
            egui_renderer,
            clipboard: arboard::Clipboard::new().ok(),
            copy_status: String::new(),
            displayed_fps: 0.0,
            displayed_runtime_debug: String::new(),
            last_fps_display_update: Instant::now(),
            adapter_name: adapter_info.name.clone(),
            backend_name: format!("{:?}", adapter_info.backend),
            dab_batch,
            dab_renderer,
            scene_target,
            finish_renderer,
            shadow_renderer,
            terrain,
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
            "{} — {} — {}×{} — cam:{:.1},{:.1},{:.1} — clear:{}",
            project::DISPLAY_NAME,
            project::SCENE_LABEL,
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
        let position = camera.position();

        format!(
            "stage={}\nbackend={}\ngpu={}\nformat={:?}\nviewport={}x{}\ndpr={:.2}\nframe={} fps={:.1} dt_ms={:.3} sim_s={:.3}\ncamera_pos=({:.3},{:.3},{:.3}) target=({:.3},{:.3},{:.3}) yaw={:.3} pitch={:.3} distance={:.3} aspect={:.3}\nclear={}\ngrid=off dabs={} selected={} dab_revision={} draw_calls=9 finish={} shadow={} brush_atlas={} player_pos=({:.2},{:.2},{:.2}) player_vel=({:.2},{:.2},{:.2}) heading_yaw={:.3} grounded={} sprinting={} backward={} ray_m={:.2} physics_steps={} colliders={} replay={} replay_step={} camera_mode={} body_source={} body_status={} body_bytes={} body_nodes={} body_meshes={} body_skins={} body_clips={} body_primitives={} body_skinned_nodes={} body_attributes={} clips_source={} clips_status={} clips_bytes={} clips_nodes={} clips_clips={} clips_clip_names={} character_source={} character_motion={} pinned_dab={} character_fallback={}",
            project::RUNTIME_STAGE,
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

        self.frame.tick(Instant::now());
        self.replay.update(self.frame.dt, &mut self.physics);
        self.physics.step(self.frame.dt);
        self.camera_follow.update(
            &mut self.frame.camera,
            self.physics.snapshot().ground_point,
            self.physics.snapshot().heading_yaw,
        );
        camera_collision::keep_above_terrain(&mut self.frame.camera, &self.terrain);
        self.world_renderer
            .update_debug(&self.queue, self.physics.snapshot());
        let pinned_dab = self.world_renderer.pinned_dab(self.physics.snapshot());
        self.dab_renderer
            .update_pinned(&self.queue, pinned_dab.as_ref());
        if self.displayed_runtime_debug.is_empty()
            || self.last_fps_display_update.elapsed() >= Duration::from_millis(250)
        {
            self.displayed_fps = self.frame.fps;
            self.displayed_runtime_debug = self.runtime_debug_text();
            self.last_fps_display_update = Instant::now();
        }
        let camera_uniform = self.frame.camera_uniform();
        self.queue
            .write_buffer(&self.camera_buffer, 0, bytemuck::bytes_of(&camera_uniform));
        self.sky_renderer.update_camera(
            &self.queue,
            self.frame
                .camera
                .inverse_view_projection(self.frame.aspect()),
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
                                egui::RichText::new(format!("FPS: {:.1}", self.displayed_fps))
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
        true
    }
}

fn main() {
    let event_loop = EventLoop::new().expect("failed to create event loop");
    let mut app = App::new(ClearPreset::from_args());

    event_loop
        .run_app(&mut app)
        .expect("native event loop failed");
}
