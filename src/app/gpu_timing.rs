//! Non-blocking GPU frame timing with a CPU-only fallback on unsupported adapters.

use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};

const QUERY_COUNT: u32 = 2;
const QUERY_BYTES: wgpu::BufferAddress =
    wgpu::QUERY_SIZE as wgpu::BufferAddress * QUERY_COUNT as wgpu::BufferAddress;

pub(super) fn timestamp_query_features(adapter_features: wgpu::Features) -> Option<wgpu::Features> {
    let required =
        wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS;
    adapter_features.contains(required).then_some(required)
}

pub(super) struct GpuFrameTiming {
    supported: bool,
    timestamp_period_ns: f32,
    query_set: Option<wgpu::QuerySet>,
    resolve_buffer: Option<wgpu::Buffer>,
    readback_buffer: Option<wgpu::Buffer>,
    completion_sender: Sender<Result<(), wgpu::BufferAsyncError>>,
    completion_receiver: Receiver<Result<(), wgpu::BufferAsyncError>>,
    mapping_pending: bool,
    last_gpu_ms: Option<f32>,
}

impl GpuFrameTiming {
    pub(super) fn new(device: &wgpu::Device, queue: &wgpu::Queue, supported: bool) -> Self {
        let timestamp_period_ns = queue.get_timestamp_period();
        let supported = supported && timestamp_period_ns.is_finite() && timestamp_period_ns > 0.0;
        let (completion_sender, completion_receiver) = mpsc::channel();

        let (query_set, resolve_buffer, readback_buffer) = if supported {
            let query_set = device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("runtime-gpu-frame-timestamps"),
                ty: wgpu::QueryType::Timestamp,
                count: QUERY_COUNT,
            });
            let resolve_buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("runtime-gpu-frame-query-resolve"),
                size: QUERY_BYTES,
                usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            });
            let readback_buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("runtime-gpu-frame-query-readback"),
                size: QUERY_BYTES,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            (Some(query_set), Some(resolve_buffer), Some(readback_buffer))
        } else {
            (None, None, None)
        };

        Self {
            supported,
            timestamp_period_ns,
            query_set,
            resolve_buffer,
            readback_buffer,
            completion_sender,
            completion_receiver,
            mapping_pending: false,
            last_gpu_ms: None,
        }
    }

    pub(super) fn is_supported(&self) -> bool {
        self.supported
    }

    pub(super) fn display_label(&self, frame_budget_ms: f32) -> String {
        match self.last_gpu_ms {
            Some(milliseconds) => match frame_budget_percent(milliseconds, frame_budget_ms) {
                Some(percent) => format!("{milliseconds:.1} ms ({percent:.0}%)"),
                None => format!("{milliseconds:.1} ms"),
            },
            None if self.supported => "sampling".to_owned(),
            None => "n/a".to_owned(),
        }
    }

    pub(super) fn diagnostics_fields(&self, frame_budget_ms: f32) -> String {
        let status = if self.supported {
            "supported"
        } else {
            "unavailable"
        };
        let milliseconds = self
            .last_gpu_ms
            .map_or_else(|| "n/a".to_owned(), |value| format!("{value:.3}"));
        let percent = self.last_gpu_ms.and_then(|value| {
            frame_budget_percent(value, frame_budget_ms).map(|value| format!("{value:.1}"))
        });
        format!(
            "gpu_timestamp_queries={status} gpu_ms={milliseconds} gpu_budget_percent={}",
            percent.unwrap_or_else(|| "n/a".to_owned())
        )
    }

    /// Polls prior readbacks without blocking and makes the last complete sample available.
    pub(super) fn poll(&mut self, device: &wgpu::Device) {
        if !self.supported {
            return;
        }
        let _ = device.poll(wgpu::PollType::Poll);
        if !self.mapping_pending {
            return;
        }

        let result = match self.completion_receiver.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                self.supported = false;
                self.last_gpu_ms = None;
                return;
            }
        };
        self.mapping_pending = false;

        match result {
            Ok(()) => {
                let Some(readback_buffer) = self.readback_buffer.as_ref() else {
                    self.supported = false;
                    self.last_gpu_ms = None;
                    return;
                };
                let mapped = readback_buffer.slice(..QUERY_BYTES).get_mapped_range();
                let timestamps = bytemuck::pod_read_unaligned::<[u64; 2]>(&mapped);
                drop(mapped);
                readback_buffer.unmap();
                self.last_gpu_ms =
                    timestamp_delta_ms(timestamps[0], timestamps[1], self.timestamp_period_ns);
                if self.last_gpu_ms.is_none() {
                    self.supported = false;
                }
            }
            Err(_) => {
                self.supported = false;
                self.last_gpu_ms = None;
            }
        }
    }

    /// Writes the first query after surface acquisition and before the render passes.
    pub(super) fn write_start(&self, encoder: &mut wgpu::CommandEncoder) -> bool {
        if !self.supported || self.mapping_pending {
            return false;
        }
        let Some(query_set) = self.query_set.as_ref() else {
            return false;
        };
        encoder.write_timestamp(query_set, 0);
        true
    }

    pub(super) fn write_end(&self, encoder: &mut wgpu::CommandEncoder, sample: bool) {
        if !sample {
            return;
        }
        if let Some(query_set) = self.query_set.as_ref() {
            encoder.write_timestamp(query_set, 1);
        }
    }

    /// Resolves and copies query results after the end timestamp, outside the measured interval.
    pub(super) fn resolve(&self, encoder: &mut wgpu::CommandEncoder, sample: bool) {
        if !sample {
            return;
        }
        let (Some(query_set), Some(resolve_buffer), Some(readback_buffer)) = (
            self.query_set.as_ref(),
            self.resolve_buffer.as_ref(),
            self.readback_buffer.as_ref(),
        ) else {
            return;
        };
        encoder.resolve_query_set(query_set, 0..QUERY_COUNT, resolve_buffer, 0);
        encoder.copy_buffer_to_buffer(resolve_buffer, 0, readback_buffer, 0, QUERY_BYTES);
    }

    /// Starts an asynchronous readback only after the resolve/copy submission has been queued.
    pub(super) fn map_after_submit(&mut self, sample: bool) {
        if !sample {
            return;
        }
        let Some(readback_buffer) = self.readback_buffer.as_ref() else {
            self.supported = false;
            return;
        };
        let completion_sender = self.completion_sender.clone();
        readback_buffer
            .slice(..QUERY_BYTES)
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = completion_sender.send(result);
            });
        self.mapping_pending = true;
    }
}

fn timestamp_delta_ms(start: u64, end: u64, timestamp_period_ns: f32) -> Option<f32> {
    if !timestamp_period_ns.is_finite() || timestamp_period_ns <= 0.0 {
        return None;
    }
    let elapsed_ns = end.wrapping_sub(start) as f64 * f64::from(timestamp_period_ns);
    let elapsed_ms = (elapsed_ns / 1_000_000.0) as f32;
    elapsed_ms.is_finite().then_some(elapsed_ms)
}

fn frame_budget_percent(frame_ms: f32, frame_budget_ms: f32) -> Option<f32> {
    if !frame_ms.is_finite()
        || frame_ms < 0.0
        || !frame_budget_ms.is_finite()
        || frame_budget_ms <= 0.0
    {
        return None;
    }
    let percent = frame_ms / frame_budget_ms * 100.0;
    percent.is_finite().then_some(percent)
}

#[cfg(test)]
mod tests {
    use super::{frame_budget_percent, timestamp_delta_ms, timestamp_query_features};

    #[test]
    fn timestamp_queries_require_encoder_writes_and_query_sets() {
        let required =
            wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS;

        assert_eq!(timestamp_query_features(wgpu::Features::empty()), None);
        assert_eq!(
            timestamp_query_features(wgpu::Features::TIMESTAMP_QUERY),
            None
        );
        assert_eq!(
            timestamp_query_features(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS),
            None
        );
        assert_eq!(timestamp_query_features(required), Some(required));
    }

    #[test]
    fn timestamp_delta_converts_ticks_to_milliseconds() {
        let milliseconds = timestamp_delta_ms(1_000, 1_100, 1_000.0).unwrap();
        assert!((milliseconds - 0.1).abs() < 0.0001);
    }

    #[test]
    fn timestamp_delta_handles_counter_wrap_and_rejects_bad_periods() {
        let wrapped = timestamp_delta_ms(u64::MAX - 4, 5, 1_000.0).unwrap();
        assert!((wrapped - 0.01).abs() < 0.0001);
        assert_eq!(timestamp_delta_ms(0, 1, 0.0), None);
        assert_eq!(timestamp_delta_ms(0, 1, f32::NAN), None);
    }

    #[test]
    fn gpu_time_percentage_uses_the_selected_frame_budget() {
        assert_eq!(frame_budget_percent(8.0, 20.0), Some(40.0));
        assert_eq!(frame_budget_percent(8.0, 0.0), None);
        assert_eq!(frame_budget_percent(f32::INFINITY, 20.0), None);
    }
}
