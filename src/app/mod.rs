//! Native application shell: window lifecycle, input routing, and frame scheduling.
//!
//! The shell delegates mutable GPU/world state to [`state::State`] and keeps
//! world construction outside the event-loop orchestration.

pub(crate) mod capture;
pub(crate) mod config;
pub(crate) mod controls;
pub(crate) mod debug_icons;
pub(crate) mod diagnostics;
mod gpu_timing;
pub(crate) mod input;
pub(crate) mod project;
pub(crate) mod render;
pub(crate) mod replay;
pub(crate) mod startup_dialog;
pub(crate) mod state;
mod timing;
pub(crate) mod ui;
pub(crate) mod update;

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use crate::app::{config::StartupConfig, startup_dialog::StartupDialog};

use self::state::State;
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    window::{Window, WindowId},
};

pub(crate) struct App {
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
        println!(
            "Selected: {} · MSAA {}",
            self.startup.summary(),
            state.msaa_status()
        );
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

        if input::handle_window_event(state, window, event_loop, &event, egui_response.consumed) {
            return;
        }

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
            WindowEvent::RedrawRequested if !render::render(state, window) => event_loop.exit(),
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

pub(crate) fn run(startup: StartupConfig) {
    let event_loop = EventLoop::new().expect("failed to create event loop");
    let mut app = App::new(startup);

    event_loop
        .run_app(&mut app)
        .expect("native event loop failed");
}
