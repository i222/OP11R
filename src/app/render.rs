//! GPU frame composition and presentation.
//!
//! The render module preserves the established pass order: shadow maps,
//! scene, finish, UI, optional capture, and presentation. Simulation work is
//! delegated to `update`, while egui composition is delegated to `ui`.

use std::time::{Duration, Instant};

use crate::app::{
    capture::{self, SurfaceCapture},
    state::State,
    timing::elapsed_ms_since,
    ui, update,
};
use winit::window::Window;

pub(crate) fn render(state: &mut State, window: &Window) -> bool {
    if state.size.width == 0 || state.size.height == 0 {
        return true;
    }

    state.gpu_timing.poll(&state.device);
    let cpu_frame_start = Instant::now();
    let cpu_update_start = Instant::now();
    update::update(state);
    state.cpu_timings.update_ms = elapsed_ms_since(cpu_update_start);
    state.cpu_timings.capture_ms = 0.0;

    let cpu_ui_start = Instant::now();
    let ui = ui::draw(state, window);
    let full_output = ui.full_output;
    let auto_capture_due = state.auto_capture.is_due(Instant::now());
    let capture_requested = ui.capture_requested || auto_capture_due;

    let paint_jobs = state
        .egui_context
        .tessellate(full_output.shapes, full_output.pixels_per_point);
    let screen_descriptor = egui_wgpu::ScreenDescriptor {
        size_in_pixels: [state.config.width, state.config.height],
        pixels_per_point: window.scale_factor() as f32,
    };
    let mut encoder = state
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("stage-05-render-encoder"),
        });
    for (texture_id, image_delta) in &full_output.textures_delta.set {
        state
            .egui_renderer
            .update_texture(&state.device, &state.queue, *texture_id, image_delta);
    }
    let egui_command_buffers = state.egui_renderer.update_buffers(
        &state.device,
        &state.queue,
        &mut encoder,
        &paint_jobs,
        &screen_descriptor,
    );
    state.cpu_timings.ui_ms = elapsed_ms_since(cpu_ui_start);

    let cpu_render_submit_start = Instant::now();
    let output = match state.surface.get_current_texture() {
        Ok(output) => output,
        Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
            state.surface.configure(&state.device, &state.config);
            record_incomplete_frame(state, cpu_frame_start, cpu_render_submit_start);
            return true;
        }
        Err(wgpu::SurfaceError::Timeout) => {
            eprintln!("surface acquisition timed out");
            record_incomplete_frame(state, cpu_frame_start, cpu_render_submit_start);
            return true;
        }
        Err(wgpu::SurfaceError::OutOfMemory) => {
            eprintln!("surface acquisition failed: out of memory");
            record_incomplete_frame(state, cpu_frame_start, cpu_render_submit_start);
            return false;
        }
        Err(error) => {
            eprintln!("surface acquisition failed: {error}");
            record_incomplete_frame(state, cpu_frame_start, cpu_render_submit_start);
            return true;
        }
    };

    let view = output
        .texture
        .create_view(&wgpu::TextureViewDescriptor::default());
    let capture = if capture_requested && state.capture_supported {
        Some(SurfaceCapture::new(
            &state.device,
            state.config.width,
            state.config.height,
        ))
    } else {
        if capture_requested {
            state.capture_status = "Surface capture is unavailable on this adapter".to_owned();
        }
        None
    };
    let gpu_timing_sample = state.gpu_timing.write_start(&mut encoder);

    if state.shadow_renderer.is_enabled() {
        if state.shadow_renderer.world_shadow_needs_render() {
            {
                let mut _shadow_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("stage-10-shadow-pass"),
                    color_attachments: &[],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: state.shadow_renderer.shadow_view(),
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(1.0),
                            store: wgpu::StoreOp::Store,
                        }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                state.world_renderer.render_shadow(
                    &mut _shadow_pass,
                    state.shadow_renderer.shadow_camera_bind_group(),
                );
            }
            state.shadow_renderer.mark_world_shadow_rendered();
        }

        {
            let mut _figure_shadow_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("stage-18-figure-shadow-pass"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: state.shadow_renderer.figure_shadow_view(),
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            state.world_renderer.render_character_shadow(
                &mut _figure_shadow_pass,
                state.shadow_renderer.figure_shadow_camera_bind_group(),
            );
            state.figure_renderer.render_shadow(
                &mut _figure_shadow_pass,
                state.shadow_renderer.figure_shadow_camera_bind_group(),
            );
        }
    }

    {
        let mut _render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("stage-10-scene-pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: state.scene_target.scene_color_view(),
                depth_slice: None,
                resolve_target: state.scene_target.color_resolve_target(),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(state.clear.color),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: state.scene_target.scene_depth_view(),
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        state
            .sky_renderer
            .render(&mut _render_pass, state.dab_renderer.brush_bind_group());
        state
            .terrain_renderer
            .render(&mut _render_pass, &state.camera_bind_group);
        state
            .world_renderer
            .render(&mut _render_pass, &state.camera_bind_group);
        state.figure_renderer.render(
            &mut _render_pass,
            &state.camera_bind_group,
            state.shadow_renderer.receiver_bind_group(),
        );
        state
            .dab_renderer
            .render(&mut _render_pass, &state.camera_bind_group);
    }

    if let Some(depth_resolve_renderer) = state.depth_resolve_renderer.as_ref() {
        let mut _depth_resolve_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("stage-10-scene-depth-resolve-pass"),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: state.scene_target.depth_view(),
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        depth_resolve_renderer.render(&mut _depth_resolve_pass);
    }

    {
        let mut _finish_render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("stage-10-finish-pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(state.clear.color),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        state.finish_renderer.render(&mut _finish_render_pass);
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
        state.egui_renderer.render(
            &mut _ui_render_pass.forget_lifetime(),
            &paint_jobs,
            &screen_descriptor,
        );
    }
    state.gpu_timing.write_end(&mut encoder, gpu_timing_sample);
    if let Some(capture) = capture.as_ref() {
        capture.encode(&mut encoder, &output.texture);
    }
    state.gpu_timing.resolve(&mut encoder, gpu_timing_sample);

    for texture_id in &full_output.textures_delta.free {
        state.egui_renderer.free_texture(texture_id);
    }

    state
        .queue
        .submit(egui_command_buffers.into_iter().chain([encoder.finish()]));
    state.cpu_timings.render_submit_ms = elapsed_ms_since(cpu_render_submit_start);
    state.gpu_timing.map_after_submit(gpu_timing_sample);
    let mut capture_path = None;
    if let Some(capture) = capture {
        let cpu_capture_start = Instant::now();
        state.capture_status = match capture.save(&state.device, state.config.format) {
            Ok(path) => {
                state.capture_feedback = Some("Screenshot saved");
                state.capture_feedback_until = Some(Instant::now() + Duration::from_secs(2));
                capture_path = Some(path.clone());
                format!("Saved screenshot: {}", path.display())
            }
            Err(error) => {
                state.capture_feedback = Some("Screenshot failed");
                state.capture_feedback_until = Some(Instant::now() + Duration::from_secs(2));
                format!("Screenshot error: {error}")
            }
        };
        state.cpu_timings.capture_ms = elapsed_ms_since(cpu_capture_start);
    }
    if capture_path.is_some() {
        state.gpu_timing.poll(&state.device);
    }
    if auto_capture_due {
        state.auto_capture.complete();
    }
    output.present();
    state.frame.record_presented_frame(Instant::now());
    record_cpu_frame_total(state, cpu_frame_start);
    if let Some(path) = capture_path {
        state.displayed_runtime_debug = super::diagnostics::runtime_debug_text(state);
        state.capture_status =
            match capture::save_runtime_report(&path, &state.displayed_runtime_debug) {
                Ok(runtime_path) => format!(
                    "Saved screenshot: {} · runtime: {}",
                    path.display(),
                    runtime_path.display()
                ),
                Err(error) => format!(
                    "Saved screenshot: {} · runtime error: {error}",
                    path.display()
                ),
            };
    }
    if state.auto_capture.take_quit() {
        println!("{}", state.capture_status);
        return false;
    }
    true
}

fn record_incomplete_frame(state: &mut State, frame_start: Instant, render_submit_start: Instant) {
    state.cpu_timings.render_submit_ms = elapsed_ms_since(render_submit_start);
    record_cpu_frame_total(state, frame_start);
}

fn record_cpu_frame_total(state: &mut State, frame_start: Instant) {
    state.cpu_timings.frame_ms = elapsed_ms_since(frame_start);
    let cpu_budget_ms = state.frame_interval.as_secs_f32() * 1000.0;
    state.displayed_cpu_budget_percent = if cpu_budget_ms > 0.0 {
        state.cpu_timings.frame_ms / cpu_budget_ms * 100.0
    } else {
        0.0
    };
}
