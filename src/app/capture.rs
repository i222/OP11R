use std::{
    fs,
    path::{Path, PathBuf},
    sync::mpsc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub struct SurfaceCapture {
    buffer: wgpu::Buffer,
    width: u32,
    height: u32,
    unpadded_bytes_per_row: u32,
    padded_bytes_per_row: u32,
}

impl SurfaceCapture {
    pub fn new(device: &wgpu::Device, width: u32, height: u32) -> Self {
        let unpadded_bytes_per_row = width * 4;
        let padded_bytes_per_row = align_to_copy_row(unpadded_bytes_per_row);
        let buffer_size = padded_bytes_per_row as u64 * height as u64;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("runtime-screenshot-readback"),
            size: buffer_size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        Self {
            buffer,
            width,
            height,
            unpadded_bytes_per_row,
            padded_bytes_per_row,
        }
    }

    pub fn encode(&self, encoder: &mut wgpu::CommandEncoder, texture: &wgpu::Texture) {
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &self.buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(self.padded_bytes_per_row),
                    rows_per_image: Some(self.height),
                },
            },
            wgpu::Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
        );
    }

    pub fn save(
        self,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
    ) -> Result<PathBuf, String> {
        let slice = self.buffer.slice(..);
        let (sender, receiver) = mpsc::sync_channel(1);
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });

        device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|error| format!("screenshot GPU poll failed: {error}"))?;
        receiver
            .recv()
            .map_err(|error| format!("screenshot map callback failed: {error}"))?
            .map_err(|error| format!("screenshot buffer map failed: {error}"))?;

        let mapped = slice.get_mapped_range();
        let mut rgba = vec![0_u8; (self.width * self.height * 4) as usize];
        for row in 0..self.height as usize {
            let source_start = row * self.padded_bytes_per_row as usize;
            let source_end = source_start + self.unpadded_bytes_per_row as usize;
            let source = &mapped[source_start..source_end];
            let target_start = row * self.unpadded_bytes_per_row as usize;

            if is_bgra(format) {
                for (pixel_index, pixel) in source.as_chunks::<4>().0.iter().enumerate() {
                    let target = target_start + pixel_index * 4;
                    rgba[target] = pixel[2];
                    rgba[target + 1] = pixel[1];
                    rgba[target + 2] = pixel[0];
                    rgba[target + 3] = pixel[3];
                }
            } else {
                rgba[target_start..target_start + source.len()].copy_from_slice(source);
            }
        }
        drop(mapped);
        self.buffer.unmap();

        let directory = artifact_directory();
        fs::create_dir_all(&directory)
            .map_err(|error| format!("cannot create artifact directory: {error}"))?;
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|error| format!("system clock error: {error}"))?
            .as_millis();
        let path = directory.join(format!("screenshot-{timestamp}.png"));

        image::save_buffer(
            &path,
            &rgba,
            self.width,
            self.height,
            image::ColorType::Rgba8,
        )
        .map_err(|error| format!("cannot save screenshot {}: {error}", path.display()))?;

        Ok(path)
    }
}

/// The capture scheduled by `--capture-after`. It is taken the same way as the screenshot button, once,
/// and the app then quits, so a baseline run needs no key presses. The request stays pending on frames
/// that do not reach the capture, and the quit is announced once.
#[derive(Clone, Copy, Debug)]
pub struct AutoCapture {
    deadline: Option<Instant>,
    quit_pending: bool,
}

impl AutoCapture {
    pub fn after(seconds: Option<f32>, now: Instant) -> Self {
        let deadline = seconds
            .filter(|value| value.is_finite() && *value >= 0.0)
            .map(|value| now + Duration::from_secs_f32(value));
        Self {
            deadline,
            quit_pending: false,
        }
    }

    /// True on and after the deadline, until the capture has been taken.
    pub fn is_due(&self, now: Instant) -> bool {
        matches!(self.deadline, Some(deadline) if now >= deadline)
    }

    /// Called once the scheduled capture has been taken or could not be taken.
    pub fn complete(&mut self) {
        self.deadline = None;
        self.quit_pending = true;
    }

    /// True once, on the frame after `complete`, when the app should quit.
    pub fn take_quit(&mut self) -> bool {
        std::mem::take(&mut self.quit_pending)
    }
}

pub fn save_runtime_report(screenshot_path: &Path, runtime_debug: &str) -> Result<PathBuf, String> {
    let runtime_path = screenshot_path.with_extension("runtime.txt");
    fs::write(&runtime_path, runtime_debug).map_err(|error| {
        format!(
            "cannot write runtime report {}: {error}",
            runtime_path.display()
        )
    })?;
    Ok(runtime_path)
}

fn artifact_directory() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts")
}

fn align_to_copy_row(bytes_per_row: u32) -> u32 {
    let alignment = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    bytes_per_row.div_ceil(alignment) * alignment
}

fn is_bgra(format: wgpu::TextureFormat) -> bool {
    matches!(
        format,
        wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb
    )
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::AutoCapture;

    #[test]
    fn auto_capture_is_due_from_its_deadline_until_completed_and_quits_once() {
        let start = Instant::now();
        let mut capture = AutoCapture::after(Some(2.0), start);

        assert!(!capture.is_due(start + Duration::from_millis(1999)));
        assert!(capture.is_due(start + Duration::from_secs(2)));
        assert!(capture.is_due(start + Duration::from_secs(3)));
        assert!(!capture.take_quit());
        capture.complete();
        assert!(!capture.is_due(start + Duration::from_secs(5)));
        assert!(capture.take_quit());
        assert!(!capture.take_quit());
    }

    #[test]
    fn auto_capture_stays_off_without_a_valid_time() {
        let start = Instant::now();
        for seconds in [None, Some(f32::NAN), Some(-1.0)] {
            let mut capture = AutoCapture::after(seconds, start);
            assert!(!capture.is_due(start + Duration::from_secs(60)));
            assert!(!capture.take_quit());
        }
    }
}
