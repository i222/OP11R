//! CPU-side timings for the last completed application frame.

use std::time::Instant;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct CpuPhaseTimings {
    pub(super) update_ms: f32,
    pub(super) ui_ms: f32,
    /// CPU elapsed time through surface acquisition, command encoding, and queue submit.
    pub(super) render_submit_ms: f32,
    /// Screenshot readback and PNG writing; zero when no capture is being saved.
    pub(super) capture_ms: f32,
    pub(super) frame_ms: f32,
}

impl CpuPhaseTimings {
    pub(super) fn diagnostics_fields(self) -> String {
        format!(
            "cpu_update_ms={:.2} cpu_ui_ms={:.2} cpu_render_submit_ms={:.2} cpu_capture_ms={:.2} cpu_frame_ms={:.2}",
            self.update_ms, self.ui_ms, self.render_submit_ms, self.capture_ms, self.frame_ms
        )
    }
}

pub(super) fn elapsed_ms_since(start: Instant) -> f32 {
    start.elapsed().as_secs_f32() * 1000.0
}

#[cfg(test)]
mod tests {
    use super::CpuPhaseTimings;

    #[test]
    fn diagnostics_fields_name_each_cpu_phase_and_the_total() {
        let timings = CpuPhaseTimings {
            update_ms: 1.25,
            ui_ms: 2.5,
            render_submit_ms: 3.75,
            capture_ms: 4.0,
            frame_ms: 5.5,
        };

        assert_eq!(
            timings.diagnostics_fields(),
            "cpu_update_ms=1.25 cpu_ui_ms=2.50 cpu_render_submit_ms=3.75 cpu_capture_ms=4.00 cpu_frame_ms=5.50"
        );
    }
}
