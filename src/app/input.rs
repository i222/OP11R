//! Application input routing.
//!
//! This module translates native window events into changes to the shared
//! application state. Movement keys go to physics first, as in the reference.
//! Debug keys are routed only while the Backquote debug layer is on, so the
//! original letters (A, D, F, S, W) always move the wanderer. K (follow/free
//! camera) and P (scripted replay) are main keys, as in Stage 2.

use crate::{
    app::config::ClearPreset,
    app::{diagnostics, state::State},
};
use winit::{
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::ActiveEventLoop,
    keyboard::{KeyCode, PhysicalKey},
    window::Window,
};

/// Handles input events that mutate the running application.
///
/// Returns `true` when the event was consumed by this router. Window
/// lifecycle events and redraw requests remain in the application shell.
pub(crate) fn handle_window_event(
    state: &mut State,
    window: &Window,
    event_loop: &ActiveEventLoop,
    event: &WindowEvent,
    egui_consumed: bool,
) -> bool {
    match event {
        WindowEvent::KeyboardInput { event, .. } => {
            let pressed = event.state == ElementState::Pressed;
            if state.physics.set_key(event.physical_key, pressed) {
                window.request_redraw();
                return true;
            }
            if !pressed {
                return true;
            }

            match event.physical_key {
                PhysicalKey::Code(KeyCode::Escape) => event_loop.exit(),
                PhysicalKey::Code(KeyCode::Backquote) => {
                    state.debug_keys = !state.debug_keys;
                    redraw_with_title(state, window);
                }
                PhysicalKey::Code(KeyCode::KeyK) => {
                    state
                        .camera_follow
                        .toggle(state.physics.snapshot().heading_yaw);
                    window.request_redraw();
                }
                PhysicalKey::Code(KeyCode::KeyP) => {
                    state.replay.start(&mut state.physics);
                    window.request_redraw();
                }
                _ if !state.debug_keys => {}
                PhysicalKey::Code(KeyCode::Digit1) => {
                    state.set_clear(ClearPreset::WARM);
                    redraw_with_title(state, window);
                }
                PhysicalKey::Code(KeyCode::Digit2) => {
                    state.set_clear(ClearPreset::COOL);
                    redraw_with_title(state, window);
                }
                PhysicalKey::Code(KeyCode::Digit3) => {
                    state.set_clear(ClearPreset::DARK);
                    redraw_with_title(state, window);
                }
                PhysicalKey::Code(KeyCode::Equal) => {
                    state.zoom_camera(1.0);
                    redraw_with_title(state, window);
                }
                PhysicalKey::Code(KeyCode::Minus) => {
                    state.zoom_camera(-1.0);
                    redraw_with_title(state, window);
                }
                PhysicalKey::Code(KeyCode::KeyC) => {
                    diagnostics::copy_runtime_debug(state);
                    redraw_with_title(state, window);
                }
                PhysicalKey::Code(KeyCode::KeyU) => {
                    state.mutate_selected_dab();
                    redraw_with_title(state, window);
                }
                PhysicalKey::Code(KeyCode::KeyB) => {
                    state.show_brush_atlas = !state.show_brush_atlas;
                    window.request_redraw();
                }
                PhysicalKey::Code(KeyCode::Digit4) => {
                    state.finish_renderer.toggle(&state.queue);
                    window.request_redraw();
                }
                PhysicalKey::Code(KeyCode::Digit5) => {
                    state.finish_renderer.toggle_depth_debug(&state.queue);
                    window.request_redraw();
                }
                PhysicalKey::Code(KeyCode::Digit6) => {
                    state.finish_renderer.toggle_shadow_debug(&state.queue);
                    redraw_with_title(state, window);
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
                PhysicalKey::Code(KeyCode::KeyT) => {
                    state.brush_channel = 3;
                    window.request_redraw();
                }
                _ => {}
            }
            true
        }
        WindowEvent::MouseInput {
            state: button_state,
            button: MouseButton::Left,
            ..
        } => {
            if !egui_consumed || *button_state == ElementState::Released {
                state.set_mouse_orbiting(*button_state == ElementState::Pressed);
            }
            true
        }
        WindowEvent::MouseInput {
            state: button_state,
            button: MouseButton::Right,
            ..
        } => {
            if !egui_consumed || *button_state == ElementState::Released {
                state
                    .physics
                    .set_mouse_strafe(*button_state == ElementState::Pressed);
            }
            true
        }
        WindowEvent::CursorMoved { position, .. } => {
            let moved = state.cursor_moved(*position, !egui_consumed);
            if moved {
                redraw_with_title(state, window);
            }
            true
        }
        WindowEvent::CursorLeft { .. } => {
            state.clear_cursor_position();
            true
        }
        WindowEvent::MouseWheel { delta, .. } if !egui_consumed => {
            // Scrolling up zooms in, in wheel steps.
            let steps = match delta {
                MouseScrollDelta::LineDelta(_, lines) => *lines,
                MouseScrollDelta::PixelDelta(delta) => delta.y as f32 / 30.0,
            };
            state.zoom_camera(steps);
            redraw_with_title(state, window);
            true
        }
        _ => false,
    }
}

fn redraw_with_title(state: &State, window: &Window) {
    window.set_title(&state.window_title());
    window.request_redraw();
}
