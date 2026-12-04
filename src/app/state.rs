//! Application runtime state and GPU-facing frame resources.
//!
//! This module owns the mutable state shared by the application shell and the
//! renderer. World generation remains outside this module and enters through
//! the CPU-owned `WorldRuntime` packets.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use glam::Vec3;

use super::{
    gpu_timing::{GpuFrameTiming, timestamp_query_features},
    timing::CpuPhaseTimings,
};
use crate::{
    app::{
        capture::AutoCapture,
        config::{ClearPreset, StartupConfig, WorldChoice},
        project,
        replay::InputReplay,
    },
    engine::{
        camera::{CameraFollow, FrameContext},
        character::{
            AssetReport, CharacterAdapter, cli_body_asset_override, cli_clips_asset_override,
            motion::AnimationInput,
        },
        paint::{BrushSheet, DabBatch, DynamicDabField, TERRAIN_DAB_COUNT, WorldRenderFrame},
        physics::PhysicsState,
        render::{
            DEPTH_FORMAT, DabRenderer, DepthResolveRenderer, FigureRenderer, FinishRenderer,
            FloorRingConfig, FloorRingPalette, SceneTarget, ShadowRenderer, SkyRenderer,
            TerrainRenderer, TerrainSurfaceData, WorldRenderer, msaa_x4_unavailable_reason,
            select_sample_count,
        },
        runtime::WorldRuntime,
        world::WorldFrame,
    },
    worlds,
};
use wgpu::util::DeviceExt;
use winit::{
    dpi::{PhysicalPosition, PhysicalSize},
    window::Window,
};

pub(crate) struct State {
    pub(super) surface: wgpu::Surface<'static>,
    pub(super) device: wgpu::Device,
    pub(super) queue: wgpu::Queue,
    pub(super) config: wgpu::SurfaceConfiguration,
    pub(super) size: PhysicalSize<u32>,
    pub(super) scale_factor: f64,
    pub(super) startup: StartupConfig,
    pub(super) frame_interval: Duration,
    pub(super) next_redraw_at: Instant,
    pub(super) clear: ClearPreset,
    pub(super) frame: FrameContext,
    pub(super) camera_buffer: wgpu::Buffer,
    pub(super) camera_bind_group: wgpu::BindGroup,
    pub(super) egui_context: egui::Context,
    pub(super) egui_state: egui_winit::State,
    pub(super) egui_renderer: egui_wgpu::Renderer,
    pub(super) clipboard: Option<arboard::Clipboard>,
    pub(super) copy_status: String,
    pub(super) displayed_fps: f32,
    pub(super) cpu_timings: CpuPhaseTimings,
    pub(super) gpu_timing: GpuFrameTiming,
    pub(super) displayed_cpu_budget_percent: f32,
    pub(super) displayed_runtime_debug: String,
    pub(super) last_fps_display_update: Instant,
    pub(super) adapter_name: String,
    pub(super) backend_name: String,
    pub(super) world_runtime: WorldRuntime,
    pub(super) world_sun: Vec3,
    pub(super) dab_batch: DabBatch,
    pub(super) dab_renderer: DabRenderer,
    pub(super) dynamic_dabs: DynamicDabField,
    pub(super) scene_target: SceneTarget,
    pub(super) depth_resolve_renderer: Option<DepthResolveRenderer>,
    pub(super) sample_count: u32,
    pub(super) msaa_fallback_reason: Option<&'static str>,
    pub(super) finish_renderer: FinishRenderer,
    pub(super) shadow_renderer: ShadowRenderer,
    pub(super) terrain_renderer: TerrainRenderer,
    pub(super) world_renderer: WorldRenderer,
    pub(super) figure_renderer: FigureRenderer,
    pub(super) sky_renderer: SkyRenderer,
    pub(super) physics: PhysicsState,
    pub(super) replay: InputReplay,
    pub(super) character: CharacterAdapter,
    pub(super) camera_follow: CameraFollow,
    pub(super) asset_report: AssetReport,
    pub(super) clips_report: AssetReport,
    pub(super) capture_supported: bool,
    pub(super) capture_status: String,
    pub(super) capture_feedback: Option<&'static str>,
    pub(super) capture_feedback_until: Option<Instant>,
    pub(super) auto_capture: AutoCapture,
    pub(super) brush_texture_ids: Vec<egui::TextureId>,
    /// Backquote toggles the debug keys. Movement keys always work.
    pub(super) debug_keys: bool,
    pub(super) show_brush_atlas: bool,
    pub(super) brush_channel: usize,
    pub(super) mouse_orbiting: bool,
    pub(super) last_cursor_position: Option<PhysicalPosition<f64>>,
}

impl State {
    pub(crate) fn redraw_is_due(&mut self, now: Instant) -> bool {
        if now < self.next_redraw_at {
            return false;
        }
        self.next_redraw_at = now + self.frame_interval;
        true
    }

    pub(crate) async fn new(
        window: Arc<Window>,
        startup: StartupConfig,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let quality = startup.quality_settings.normalized();
        // The active world supplies its definition and the sun its trees and the wanderer are lit by.
        let (world_definition, world_sun, shadow_config, carpet_ring_spec, growth_ring_spec) =
            match startup.world {
                WorldChoice::AutumnTest => (
                    worlds::autumn::AutumnWorldBuilder::definition()
                        .with_quality(startup.quality)
                        .with_quality_settings(quality)
                        .with_haze_density(startup.haze_density()),
                    worlds::autumn::AutumnWorldBuilder::sun(),
                    worlds::autumn::AutumnWorldBuilder::shadow_config(startup.quality),
                    worlds::autumn::AutumnWorldBuilder::carpet_ring_spec(),
                    worlds::autumn::AutumnWorldBuilder::growth_ring_spec(),
                ),
            };
        let mut last_build_report = None;
        let world_runtime = worlds::autumn::AutumnWorldBuilder::build_runtime(
            world_definition,
            |stage, fraction| {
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
            },
        );
        let asset_report = AssetReport::load_default(cli_body_asset_override());
        let clips_report = AssetReport::load_clips(cli_clips_asset_override());
        let mut character =
            CharacterAdapter::from_asset_reports(&asset_report, &clips_report, world_sun);
        let dynamic_dabs = DynamicDabField::new_with_counts(
            world_definition.generation(),
            quality.dynamic_leaf_count,
            quality.kick_particle_count,
        );
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::all(),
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
            .map_err(|error| format!("no suitable GPU adapter: {error:?}"))?;

        let adapter_info = adapter.get_info();
        let adapter_features = adapter.features();
        let adapter_limits = adapter.limits();
        let gpu_timing_features =
            timestamp_query_features(adapter_features).unwrap_or(wgpu::Features::empty());
        let gpu_timing_supported = !gpu_timing_features.is_empty();

        let device_descriptor = wgpu::DeviceDescriptor {
            label: Some("stage-01-device"),
            required_features: gpu_timing_features,
            required_limits: adapter_limits.clone(),
            memory_hints: wgpu::MemoryHints::Performance,
            ..Default::default()
        };

        let (device, queue) = adapter
            .request_device(&device_descriptor)
            .await
            .map_err(|error| format!("failed to create device: {error}"))?;
        let gpu_timing = GpuFrameTiming::new(&device, &queue, gpu_timing_supported);

        let capabilities = surface.get_capabilities(&adapter);
        let format = capabilities
            .formats
            .iter()
            .copied()
            .find(wgpu::TextureFormat::is_srgb)
            .or_else(|| capabilities.formats.first().copied())
            .ok_or("surface exposes no compatible texture formats")?;
        let msaa_unavailable_reason = msaa_x4_unavailable_reason(&adapter, format);
        let sample_count =
            select_sample_count(startup.msaa_enabled, msaa_unavailable_reason.is_none());
        let msaa_fallback_reason = if startup.msaa_enabled {
            msaa_unavailable_reason
        } else {
            None
        };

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
        let initial_render_frame = WorldRenderFrame::from_world(
            world_definition,
            WorldFrame::default(),
            surface_raster,
            world_sun,
        );
        let scene_target = SceneTarget::new(
            &device,
            size.width.max(1),
            size.height.max(1),
            format,
            sample_count,
        );
        let depth_resolve_renderer = scene_target
            .msaa_depth_view()
            .map(|view| DepthResolveRenderer::new(&device, view));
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
        character.update(build_animation_input(
            physics.snapshot(),
            physics.locomotion_snapshot(),
            1.0 / 60.0,
            Vec3::Z,
        ));
        // The view starts behind the wanderer, facing the way he faces.
        let mut camera_follow = CameraFollow::new();
        camera_follow.face(physics.snapshot().heading_yaw);
        let mut shadow_renderer = ShadowRenderer::new(
            &device,
            &camera_bind_group_layout,
            world_sun,
            physics.snapshot().position,
            shadow_config,
        );
        shadow_renderer.set_enabled(&queue, quality.shadows);
        let world_renderer = WorldRenderer::new(
            &device,
            format,
            DEPTH_FORMAT,
            sample_count,
            &camera_bind_group_layout,
            world_render_packet,
            &character,
        );
        let figure_renderer = FigureRenderer::new(
            &device,
            &queue,
            format,
            DEPTH_FORMAT,
            sample_count,
            &camera_bind_group_layout,
            shadow_renderer.receiver_bind_group_layout(),
            &crate::engine::character::figure::palette_uniform(world_sun),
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
            sample_count,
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
            sample_count,
            &camera_bind_group_layout,
            shadow_renderer.receiver_bind_group_layout(),
            shadow_renderer.receiver_bind_group(),
            &dab_batch,
            &brush_sheet,
            FloorRingConfig {
                surface: surface_raster,
                sun: world_sun,
                carpet_spec: carpet_ring_spec,
                growth_spec: growth_ring_spec,
                floor_density: world_definition.config.floor_density,
                palette: FloorRingPalette {
                    light: worlds::autumn::litter_palette::LIGHT,
                    middle: worlds::autumn::litter_palette::MIDDLE,
                    shade: worlds::autumn::litter_palette::SHADE,
                },
            },
        );
        let finish_renderer = FinishRenderer::new(
            &device,
            &queue,
            format,
            scene_target.color_view(),
            scene_target.depth_view(),
            &shadow_renderer,
            startup.quality.sun_shafts_enabled_by_default(),
        );
        let sky_strokes = worlds::autumn::sky_dabs::generate();
        let brush_bind_group_layout = dab_renderer.brush_bind_group_layout();
        let sky_renderer = SkyRenderer::new(
            &device,
            format,
            sample_count,
            startup.clear,
            initial_render_frame,
            &brush_bind_group_layout,
            &sky_strokes,
        );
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
            cpu_timings: CpuPhaseTimings::default(),
            gpu_timing,
            displayed_cpu_budget_percent: 0.0,
            displayed_runtime_debug: String::new(),
            last_fps_display_update: Instant::now(),
            adapter_name: adapter_info.name.clone(),
            backend_name: format!("{:?}", adapter_info.backend),
            world_runtime,
            world_sun,
            dab_batch,
            dab_renderer,
            dynamic_dabs,
            scene_target,
            depth_resolve_renderer,
            sample_count,
            msaa_fallback_reason,
            finish_renderer,
            shadow_renderer,
            terrain_renderer,
            world_renderer,
            figure_renderer,
            sky_renderer,
            physics,
            replay: InputReplay::new(),
            character,
            camera_follow,
            asset_report,
            clips_report,
            capture_supported,
            capture_status: String::new(),
            capture_feedback: None,
            capture_feedback_until: None,
            auto_capture: AutoCapture::after(startup.capture_after, Instant::now()),
            brush_texture_ids,
            debug_keys: false,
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
        println!("MSAA: {}", state.msaa_status());
        println!("Timestamp queries: {}", state.gpu_timing.is_supported());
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
            "Dabs: {} instances, selected={}, revision={}, draw_calls=12, sky_strokes={}",
            state.dab_batch.len(),
            state.dab_batch.selected(),
            state.dab_batch.revision(),
            state.sky_renderer.stroke_count()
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
            "Controls: WASD or arrows move (camera-relative), Shift sprint while held, Alt walk while held, Q cycles run/walk/sprint, Space jump, F or RMB strafe, LMB drag look, wheel zoom, K follow/free camera, P replay, Backquote debug keys, Escape close"
        );
        println!(
            "Debug keys (after Backquote): 1/2/3 clear, +/- zoom, U mutate Dab, B atlas, C copy debug, 4 raw/finish, 5 depth, 6 shadow map, L shadow, R/H/G/T channels"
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

    pub(crate) fn set_clear(&mut self, clear: ClearPreset) {
        self.clear = clear;
        self.sky_renderer.set_clear(&self.queue, clear);
    }

    pub(crate) fn set_scale_factor(&mut self, scale_factor: f64) {
        self.scale_factor = scale_factor;
        self.frame.set_pixel_ratio(scale_factor);
    }

    pub(crate) fn orbit_camera(&mut self, yaw_delta: f32, pitch_delta: f32) {
        self.camera_follow
            .orbit(&mut self.frame.camera, yaw_delta, pitch_delta);
    }

    /// Zooms in by `steps` wheel steps (negative zooms out).
    pub(crate) fn zoom_camera(&mut self, steps: f32) {
        self.camera_follow.zoom(&mut self.frame.camera, steps);
    }

    pub(crate) fn set_mouse_orbiting(&mut self, orbiting: bool) {
        self.mouse_orbiting = orbiting;
    }

    pub(crate) fn cursor_moved(
        &mut self,
        position: PhysicalPosition<f64>,
        allow_orbit: bool,
    ) -> bool {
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

    pub(crate) fn clear_cursor_position(&mut self) {
        self.last_cursor_position = None;
        self.mouse_orbiting = false;
    }

    pub(crate) fn mutate_selected_dab(&mut self) {
        self.dab_batch.mutate_selected();
        self.dab_renderer
            .upload_selected(&self.queue, &self.dab_batch);
    }

    pub(crate) fn resize(&mut self, size: PhysicalSize<u32>) {
        self.size = size;

        if size.width == 0 || size.height == 0 {
            return;
        }

        self.config.width = size.width;
        self.config.height = size.height;
        self.frame.resize(size.width, size.height);
        self.scene_target
            .resize(&self.device, size.width, size.height, self.config.format);
        if let (Some(renderer), Some(source_depth)) = (
            self.depth_resolve_renderer.as_mut(),
            self.scene_target.msaa_depth_view(),
        ) {
            renderer.resize_source(&self.device, source_depth);
        }
        self.finish_renderer.resize_scene(
            &self.device,
            self.scene_target.color_view(),
            self.scene_target.depth_view(),
            &self.shadow_renderer,
        );
        self.surface.configure(&self.device, &self.config);
    }

    pub(crate) fn msaa_status(&self) -> String {
        let requested_count = if self.startup.msaa_enabled { 4 } else { 1 };
        let mut status = format!("requested={requested_count}x actual={}x", self.sample_count);
        if self.sample_count > 1 {
            status.push_str(" (WGSL min-of-4 depth resolve)");
        }
        if let Some(reason) = self.msaa_fallback_reason {
            status.push_str(&format!(" (fallback: {reason})"));
        }
        status
    }

    pub(crate) fn window_title(&self) -> String {
        let position = self.frame.camera.position();
        format!(
            "{} — {} — {} — MSAA {}x — {}×{} — cam:{:.1},{:.1},{:.1} — clear:{}",
            project::DISPLAY_NAME,
            self.startup.quality_label(),
            self.startup.world.label(),
            self.sample_count,
            self.size.width,
            self.size.height,
            position.x,
            position.y,
            position.z,
            self.clear.name
        )
    }
}

pub(crate) fn build_animation_input(
    snapshot: crate::engine::physics::PlayerSnapshot,
    locomotion: crate::engine::physics::LocomotionSnapshot,
    dt: f32,
    camera_direction: Vec3,
) -> AnimationInput {
    AnimationInput {
        dt,
        speed: snapshot.speed,
        velocity: snapshot.velocity,
        heading_yaw: snapshot.heading_yaw,
        grounded: snapshot.grounded,
        sprinting: locomotion.sprint,
        walking: locomotion.walk,
        strafe: locomotion.strafe,
        intent_magnitude: locomotion.intent_magnitude,
        intent_yaw: locomotion.intent_yaw,
        move_angle: locomotion.move_angle,
        turn_rate: locomotion.turn_rate,
        forward_acceleration: locomotion.forward_acceleration,
        jump_pressed: locomotion.jump_started,
        camera_direction,
        ground_point: snapshot.ground_point,
        fixed_steps: snapshot.fixed_steps,
    }
}
