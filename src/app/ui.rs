//! egui diagnostics and controls composition.
//!
//! UI state is sampled before the native scene passes. Button actions are
//! returned to the frame compositor, which performs GPU upload and capture.

use std::time::Instant;

use crate::{
    app::{controls, debug_icons, diagnostics, project, state::State},
    engine::paint::BrushChannel,
};
use winit::window::Window;

pub(crate) struct UiFrame {
    pub(crate) full_output: egui::FullOutput,
    pub(crate) capture_requested: bool,
}

pub(crate) fn draw(state: &mut State, window: &Window) -> UiFrame {
    let raw_input = state.egui_state.take_egui_input(window);
    let runtime_debug = state.displayed_runtime_debug.clone();
    let copy_status = state.copy_status.clone();
    let capture_status = state.capture_status.clone();
    let now = Instant::now();
    let screenshot_feedback_visible = match state.capture_feedback_until {
        Some(deadline) if deadline > now => true,
        Some(_) => {
            state.capture_feedback = None;
            state.capture_feedback_until = None;
            false
        }
        None => false,
    };
    let copy_requested = std::cell::Cell::new(false);
    let screenshot_requested = std::cell::Cell::new(false);
    let mut full_output = state.egui_context.run(raw_input, |context| {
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
                                    state.capture_feedback.unwrap_or("Screenshot saved"),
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
                let debug_header = egui::collapsing_header::CollapsingState::load_with_default_open(
                    context,
                    egui::Id::new("oil-paint-world-runtime-debug-body"),
                    false,
                );
                debug_header
                    .show_header(ui, |ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "FPS (1s): {:.1} · CPU: {:.1} ms ({:.0}%) · GPU: {}",
                                state.displayed_fps,
                                state.cpu_timings.frame_ms,
                                state.displayed_cpu_budget_percent,
                                if state.gpu_timing_supported {
                                    "not sampled"
                                } else {
                                    "n/a"
                                }
                            ))
                            .color(egui::Color32::from_rgb(210, 235, 215))
                            .strong(),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if debug_icons::screenshot_button(ui).clicked() {
                                screenshot_requested.set(true);
                            }
                            if debug_icons::clipboard_button(ui).clicked() {
                                copy_requested.set(true);
                            }
                        });
                    })
                    .body(|ui| {
                        ui.small(format!(
                            "{} · {}",
                            project::DISPLAY_NAME,
                            project::SCENE_LABEL
                        ));
                        ui.small(format!(
                            "CPU phases (ms): update {:.1} · UI {:.1} · render/submit {:.1} · capture {:.1}",
                            state.cpu_timings.update_ms,
                            state.cpu_timings.ui_ms,
                            state.cpu_timings.render_submit_ms,
                            state.cpu_timings.capture_ms,
                        ));
                        ui.small(format!(
                            "Character: {} · {}",
                            state.character.source_label(),
                            state.character.fallback_reason()
                        ));
                        ui.small(format!("Locomotion: {}", state.character.animation_state()));
                        ui.small(format!(
                            "Pinned dab: {} · follows current pose",
                            state.character.marker_label()
                        ));
                        ui.small(format!(
                            "Replay: {} · step {}",
                            state.replay.status_label(),
                            state.replay.step()
                        ));
                        ui.small(format!(
                            "Camera: {} · K: free/follow",
                            state.camera_follow.mode_label()
                        ));
                        ui.small(format!(
                            "Body: {} · {}",
                            state.asset_report.source_kind, state.asset_report.status
                        ));
                        ui.small(format!(
                            "Body schema: primitives={} skinned_nodes={} attributes={}",
                            state.asset_report.primitives,
                            state.asset_report.skinned_nodes,
                            state.asset_report.attributes
                        ));
                        ui.small(format!(
                            "Clips: {} · {} · {} clips",
                            state.clips_report.source_kind,
                            state.clips_report.status,
                            state.clips_report.animations
                        ));
                        ui.small(
                            "Launch with --body-asset <body.glb> and --clips-asset <clips.glb>",
                        );
                        if state.show_brush_atlas {
                            let channel = BrushChannel::ALL[state.brush_channel];
                            ui.label(format!("Brush atlas · {}", channel.label()));
                            ui.image(egui::load::SizedTexture::new(
                                state.brush_texture_ids[state.brush_channel],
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
                        ui.small(format!("Locomotion: {}", state.character.animation_state()));
                        controls::shortcut_line(
                            ui,
                            &[
                                ("W", true),
                                ("/", false),
                                ("A", true),
                                ("/", false),
                                ("S", true),
                                ("/", false),
                                ("D", true),
                            ],
                            "move, camera-relative ·",
                        );
                        controls::shortcut_line(ui, &[("Shift", true)], "sprint while held ·");
                        controls::shortcut_line(ui, &[("Alt", true)], "walk while held ·");
                        controls::shortcut_line(ui, &[("Q", true)], "cycle run / walk / sprint ·");
                        controls::shortcut_line(ui, &[("Space", true)], "jump ·");
                        controls::shortcut_line(
                            ui,
                            &[("F", true), ("/", false), ("RMB", true)],
                            "strafe ·",
                        );
                        controls::shortcut_line(ui, &[("LMB drag", true)], "look ·");
                        controls::shortcut_line(ui, &[("wheel", true)], "zoom ·");
                        controls::shortcut_line(ui, &[("K", true)], "free/follow camera ·");
                        controls::shortcut_line(ui, &[("P", true)], "scripted replay ·");
                        controls::shortcut_line(ui, &[("`", true)], "debug keys");
                        if state.debug_keys {
                            controls::shortcut_line(
                                ui,
                                &[
                                    ("1", true),
                                    ("/", false),
                                    ("2", true),
                                    ("/", false),
                                    ("3", true),
                                ],
                                "clear preset ·",
                            );
                            controls::shortcut_line(
                                ui,
                                &[("+", true), ("/", false), ("-", true)],
                                "zoom ·",
                            );
                            controls::shortcut_line(ui, &[("U", true)], "mutate selected dab ·");
                            controls::shortcut_line(ui, &[("C", true)], "copy runtime debug");
                            controls::shortcut_line(ui, &[("4", true)], "raw/finish ·");
                            controls::shortcut_line(ui, &[("5", true)], "depth debug ·");
                            controls::shortcut_line(ui, &[("L", true)], "shadow ·");
                            controls::shortcut_line(ui, &[("B", true)], "brush atlas");
                            controls::shortcut_line(
                                ui,
                                &[
                                    ("R", true),
                                    ("/", false),
                                    ("H", true),
                                    ("/", false),
                                    ("G", true),
                                    ("/", false),
                                    ("T", true),
                                ],
                                "RGB/height/coverage/streak",
                            );
                        }
                    });
            });
    });
    let platform_output = std::mem::take(&mut full_output.platform_output);
    state
        .egui_state
        .handle_platform_output(window, platform_output);
    if copy_requested.get() {
        diagnostics::copy_runtime_debug(state);
    }
    let capture_requested = screenshot_requested.get();
    UiFrame {
        full_output,
        capture_requested,
    }
}
