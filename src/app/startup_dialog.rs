use std::sync::Arc;

use crate::{
    app::config::{ResolutionPreset, StartupConfig, WorldChoice},
    engine::contracts::quality::{QualityPreset, QualitySettings},
};
use winit::{dpi::PhysicalSize, event::WindowEvent, window::Window};

pub struct StartupDialog {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    size: PhysicalSize<u32>,
    egui_context: egui::Context,
    egui_state: egui_winit::State,
    egui_renderer: egui_wgpu::Renderer,
    draft: StartupDraft,
}

#[derive(Clone, Copy)]
struct StartupDraft {
    base: StartupConfig,
    world: WorldChoice,
    resolution: ResolutionPreset,
    quality: QualityPreset,
    settings: QualitySettings,
    msaa_enabled: bool,
    reference_haze: bool,
}

impl StartupDraft {
    fn new(base: StartupConfig) -> Self {
        Self {
            base,
            world: base.world,
            resolution: base.resolution,
            quality: base.quality,
            settings: base.quality_settings,
            msaa_enabled: base.msaa_enabled,
            reference_haze: base.reference_haze,
        }
    }

    fn apply_preset(&mut self, preset: QualityPreset) {
        self.quality = preset;
        self.settings = preset.settings();
        self.msaa_enabled = preset.msaa_enabled_by_default();
        self.reference_haze = false;
    }

    fn quality_label(self) -> &'static str {
        if self.settings == self.quality.settings()
            && self.msaa_enabled == self.quality.msaa_enabled_by_default()
            && !self.reference_haze
        {
            self.quality.label()
        } else {
            "custom"
        }
    }

    fn config(self) -> StartupConfig {
        let config = StartupConfig {
            clear: self.base.clear,
            world: self.world,
            resolution: self.resolution,
            quality: self.quality,
            quality_settings: self.quality.settings(),
            msaa_enabled: self.msaa_enabled,
            reference_haze: self.reference_haze,
            show_dialog: false,
            capture_after: None,
        };
        config.with_quality_settings(self.settings)
    }
}

impl StartupDialog {
    pub async fn new(
        window: Arc<Window>,
        startup: StartupConfig,
    ) -> Result<Self, Box<dyn std::error::Error>> {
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
            .map_err(|error| format!("no suitable GPU adapter for startup dialog: {error:?}"))?;
        let adapter_limits = adapter.limits();
        let device_descriptor = wgpu::DeviceDescriptor {
            label: Some("startup-dialog-device"),
            required_features: wgpu::Features::empty(),
            required_limits: adapter_limits,
            memory_hints: wgpu::MemoryHints::Performance,
            ..Default::default()
        };
        let (device, queue) = adapter
            .request_device(&device_descriptor)
            .await
            .map_err(|error| format!("failed to create startup dialog device: {error}"))?;

        let capabilities = surface.get_capabilities(&adapter);
        let format = capabilities
            .formats
            .iter()
            .copied()
            .find(wgpu::TextureFormat::is_srgb)
            .or_else(|| capabilities.formats.first().copied())
            .ok_or("startup dialog surface exposes no compatible texture formats")?;
        let present_mode = if capabilities
            .present_modes
            .contains(&wgpu::PresentMode::Fifo)
        {
            wgpu::PresentMode::Fifo
        } else {
            *capabilities
                .present_modes
                .first()
                .ok_or("startup dialog surface exposes no present modes")?
        };
        let alpha_mode = *capabilities
            .alpha_modes
            .first()
            .ok_or("startup dialog surface exposes no alpha modes")?;
        let size = window.inner_size();
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode,
            desired_maximum_frame_latency: 1,
            alpha_mode,
            view_formats: vec![],
        };
        surface.configure(&device, &config);

        let egui_context = egui::Context::default();
        let egui_state = egui_winit::State::new(
            egui_context.clone(),
            egui::ViewportId::ROOT,
            window.as_ref(),
            Some(window.scale_factor() as f32),
            None,
            None,
        );
        let egui_renderer =
            egui_wgpu::Renderer::new(&device, format, egui_wgpu::RendererOptions::default());

        Ok(Self {
            surface,
            device,
            queue,
            config,
            size,
            egui_context,
            egui_state,
            egui_renderer,
            draft: StartupDraft::new(startup),
        })
    }

    pub fn handle_window_event(&mut self, window: &Window, event: &WindowEvent) {
        let _ = self.egui_state.on_window_event(window, event);
    }

    pub fn resize(&mut self, size: PhysicalSize<u32>) {
        self.size = size;
        if size.width == 0 || size.height == 0 {
            return;
        }
        self.config.width = size.width;
        self.config.height = size.height;
        self.surface.configure(&self.device, &self.config);
    }

    pub fn render(
        &mut self,
        window: &Window,
    ) -> Result<Option<StartupConfig>, Box<dyn std::error::Error>> {
        let raw_input = self.egui_state.take_egui_input(window);
        let mut start_requested = false;
        let mut draft = self.draft;
        draft.settings = draft.settings.normalized();
        let full_output = self.egui_context.run(raw_input, |context| {
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::new()
                        .fill(egui::Color32::from_rgb(18, 24, 22))
                        .inner_margin(egui::Margin::same(20)),
                )
                .show(context, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(10.0);
                        ui.heading(
                            egui::RichText::new("Oil Paint World")
                                .color(egui::Color32::from_rgb(229, 239, 222)),
                        );
                        ui.label(
                            egui::RichText::new("Startup configuration")
                                .color(egui::Color32::from_rgb(168, 190, 169)),
                        );
                        ui.add_space(12.0);
                    });

                    egui::Frame::group(ui.style())
                        .fill(egui::Color32::from_rgba_unmultiplied(35, 48, 42, 220))
                        .show(ui, |ui| {
                            ui.set_max_width(600.0);
                            egui::ComboBox::from_label("World")
                                .selected_text(draft.world.label())
                                .show_ui(ui, |ui| {
                                    for world in WorldChoice::ALL {
                                        ui.selectable_value(&mut draft.world, world, world.label());
                                    }
                                });
                            egui::ComboBox::from_label("Window resolution")
                                .selected_text(draft.resolution.label())
                                .show_ui(ui, |ui| {
                                    for resolution in ResolutionPreset::ALL {
                                        ui.selectable_value(
                                            &mut draft.resolution,
                                            resolution,
                                            resolution.label(),
                                        );
                                    }
                                });

                            ui.separator();
                            ui.label(
                                egui::RichText::new("Quality preset")
                                    .color(egui::Color32::from_rgb(210, 235, 215))
                                    .strong(),
                            );
                            ui.horizontal_wrapped(|ui| {
                                for preset in QualityPreset::ALL {
                                    if ui
                                        .selectable_label(
                                            draft.quality == preset
                                                && draft.settings == preset.settings()
                                                && draft.msaa_enabled
                                                    == preset.msaa_enabled_by_default()
                                                && !draft.reference_haze,
                                            preset.label(),
                                        )
                                        .clicked()
                                    {
                                        draft.apply_preset(preset);
                                    }
                                }
                            });
                            ui.small(format!(
                                "{} · raster {} · {} FPS · shadows {} · sun shafts {} · MSAA request {}x · haze {}",
                                draft.quality_label(),
                                draft.settings.surface_resolution,
                                draft.settings.max_fps,
                                if draft.settings.shadows { "on" } else { "off" },
                                if draft.quality.sun_shafts_enabled_by_default() {
                                    "on"
                                } else {
                                    "off"
                                },
                                if draft.msaa_enabled { 4 } else { 1 },
                                if draft.reference_haze {
                                    "0.0105 reference"
                                } else {
                                    "0.0075 default"
                                }
                            ));

                            ui.collapsing("Individual performance parameters", |ui| {
                                ui.small(
                                    "Changing a value switches from a preset to a custom profile.",
                                );
                                ui.add(
                                    egui::Slider::new(&mut draft.settings.terrain_cells, 64..=256)
                                        .text("terrain cells"),
                                );
                                ui.add(
                                    egui::Slider::new(
                                        &mut draft.settings.content_extent,
                                        64.0..=150.0,
                                    )
                                    .text("content extent"),
                                );
                                ui.add(
                                    egui::Slider::new(&mut draft.settings.dab_density, 0.05..=1.0)
                                        .text("dab density"),
                                );
                                ui.add(
                                    egui::Slider::new(
                                        &mut draft.settings.floor_density,
                                        0.05..=1.0,
                                    )
                                    .text("floor density"),
                                );
                                ui.add(
                                    egui::Slider::new(
                                        &mut draft.settings.forest_density,
                                        0.05..=1.0,
                                    )
                                    .text("forest density"),
                                );
                                ui.add(
                                    egui::Slider::new(
                                        &mut draft.settings.dynamic_leaf_count,
                                        0..=2_400,
                                    )
                                    .text("falling leaves"),
                                );
                                ui.add(
                                    egui::Slider::new(
                                        &mut draft.settings.kick_particle_count,
                                        1..=260,
                                    )
                                    .text("kick particles"),
                                );
                                ui.add(
                                    egui::Slider::new(&mut draft.settings.max_fps, 15..=60)
                                        .text("max FPS"),
                                );
                                ui.add(
                                    egui::Slider::new(&mut draft.settings.max_frame_latency, 1..=3)
                                        .text("frame latency"),
                                );
                                ui.checkbox(&mut draft.settings.shadows, "static shadows");
                                ui.checkbox(&mut draft.msaa_enabled, "4× MSAA");
                                ui.checkbox(
                                    &mut draft.reference_haze,
                                    "reference haze density (0.0105)",
                                );
                                ui.small(
                                    "Haze defaults to 0.0075. Choosing a quality preset resets this option. Low defaults to 1× MSAA; Balanced/High default to 4×.",
                                );
                            });
                        });

                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        ui.label(format!(
                            "Selected: {} · {} · {} · MSAA request {}x · haze {}",
                            draft.world.label(),
                            draft.resolution.label(),
                            draft.quality_label(),
                            if draft.msaa_enabled { 4 } else { 1 },
                            if draft.reference_haze {
                                "0.0105 reference"
                            } else {
                                "0.0075 default"
                            }
                        ));
                        if ui
                            .button(
                                egui::RichText::new("Start world")
                                    .color(egui::Color32::from_rgb(224, 246, 224))
                                    .strong(),
                            )
                            .clicked()
                        {
                            start_requested = true;
                        }
                    });
                });
        });
        self.draft = draft;
        self.egui_state
            .handle_platform_output(window, full_output.platform_output);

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
                label: Some("startup-dialog-render-encoder"),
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
                return Ok(None);
            }
            Err(wgpu::SurfaceError::Timeout) => return Ok(None),
            Err(wgpu::SurfaceError::OutOfMemory) => {
                return Err("startup dialog surface ran out of memory".into());
            }
            Err(error) => return Err(format!("startup dialog surface error: {error}").into()),
        };
        let view = output
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        {
            let render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("startup-dialog-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.025,
                            g: 0.04,
                            b: 0.035,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            self.egui_renderer.render(
                &mut render_pass.forget_lifetime(),
                &paint_jobs,
                &screen_descriptor,
            );
        }
        for texture_id in &full_output.textures_delta.free {
            self.egui_renderer.free_texture(texture_id);
        }
        self.queue
            .submit(egui_command_buffers.into_iter().chain([encoder.finish()]));
        output.present();

        if start_requested {
            Ok(Some(self.draft.config()))
        } else {
            Ok(None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::StartupDraft;
    use crate::{
        app::config::{ClearPreset, ResolutionPreset, StartupConfig, WorldChoice},
        engine::contracts::quality::QualityPreset,
    };

    fn startup_config(quality: QualityPreset) -> StartupConfig {
        StartupConfig {
            clear: ClearPreset::WARM,
            world: WorldChoice::AutumnTest,
            resolution: ResolutionPreset::Compact,
            quality,
            quality_settings: quality.settings(),
            msaa_enabled: quality.msaa_enabled_by_default(),
            reference_haze: false,
            show_dialog: true,
            capture_after: None,
        }
    }

    #[test]
    fn selecting_a_quality_preset_resets_the_msaa_toggle() {
        let mut draft = StartupDraft::new(startup_config(QualityPreset::Low));
        assert!(!draft.msaa_enabled);

        draft.msaa_enabled = true;
        assert_eq!(draft.quality_label(), "custom");

        draft.apply_preset(QualityPreset::Balanced);
        assert!(draft.msaa_enabled);
        assert_eq!(draft.quality_label(), "balanced");

        draft.msaa_enabled = false;
        draft.apply_preset(QualityPreset::High);
        assert!(draft.msaa_enabled);

        draft.apply_preset(QualityPreset::Low);
        assert!(!draft.msaa_enabled);
        assert!(!draft.config().msaa_enabled);
    }

    #[test]
    fn startup_config_preserves_a_manual_msaa_override() {
        let mut draft = StartupDraft::new(startup_config(QualityPreset::Balanced));
        draft.msaa_enabled = false;

        let config = draft.config();
        assert!(!config.msaa_enabled);
        assert_eq!(config.quality_label(), "custom");
    }

    #[test]
    fn reference_haze_is_custom_and_quality_presets_reset_it() {
        let mut draft = StartupDraft::new(startup_config(QualityPreset::Balanced));
        draft.reference_haze = true;

        assert_eq!(draft.quality_label(), "custom");
        assert!(draft.config().reference_haze);
        assert_eq!(
            draft.config().haze_density(),
            crate::engine::contracts::HazeSettings::REFERENCE_DENSITY
        );

        draft.apply_preset(QualityPreset::High);
        assert!(!draft.reference_haze);
        assert_eq!(draft.quality_label(), "high");
        assert_eq!(
            draft.config().haze_density(),
            crate::engine::contracts::HazeSettings::DEFAULT_DENSITY
        );
    }
}
