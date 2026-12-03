//! Engine-owned camera service.

use std::time::{Duration, Instant};

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};

use crate::engine::paint::render_frame::{WorldRenderFrame, WorldRenderUniform};

/// Orbit distance remains bounded for the current third-person presentation;
/// it is independent from the projection far plane used to keep the authored
/// Stage 2 world visible through the horizon.
pub const MAX_CAMERA_DISTANCE: f32 = 24.0;
pub const MIN_CAMERA_DISTANCE: f32 = 2.5;
pub const CAMERA_NEAR_PLANE: f32 = 0.2;
pub const CAMERA_FAR_PLANE: f32 = 1200.0;

const FPS_SAMPLE_WINDOW: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub target: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    desired_distance: f32,
    pub fov_y_radians: f32,
    pub near: f32,
    pub far: f32,
}

impl Camera {
    pub fn new() -> Self {
        Self {
            target: Vec3::ZERO,
            yaw: 0.75,
            pitch: 0.52,
            distance: 12.0,
            desired_distance: 12.0,
            fov_y_radians: 45.0_f32.to_radians(),
            near: CAMERA_NEAR_PLANE,
            far: CAMERA_FAR_PLANE,
        }
    }

    pub fn position(&self) -> Vec3 {
        self.position_at(self.distance)
    }

    pub fn position_at(&self, distance: f32) -> Vec3 {
        let horizontal = self.pitch.cos();
        self.target
            + Vec3::new(
                self.yaw.sin() * horizontal,
                self.pitch.sin(),
                self.yaw.cos() * horizontal,
            ) * distance
    }

    pub fn view_matrix(&self) -> Mat4 {
        Mat4::look_at_rh(self.position(), self.target, Vec3::Y)
    }

    pub fn projection_matrix(&self, aspect: f32) -> Mat4 {
        Mat4::perspective_rh(self.fov_y_radians, aspect.max(0.001), self.near, self.far)
    }

    pub fn view_projection(&self, aspect: f32) -> Mat4 {
        self.projection_matrix(aspect) * self.view_matrix()
    }

    pub fn inverse_view_projection(&self, aspect: f32) -> Mat4 {
        self.view_projection(aspect).inverse()
    }

    pub fn orbit(&mut self, yaw_delta: f32, pitch_delta: f32) {
        self.yaw += yaw_delta;
        self.pitch = (self.pitch + pitch_delta).clamp(-1.35, 1.35);
    }

    /// Places the eye at `eye` and aims it at `look_at`. The orbit parameters
    /// are derived from the two points, so `position()` returns `eye` exactly.
    pub fn look_from(&mut self, eye: Vec3, look_at: Vec3) {
        let offset = eye - look_at;
        let distance = offset.length().max(1e-4);
        let direction = offset / distance;
        self.target = look_at;
        self.yaw = direction.x.atan2(direction.z);
        self.pitch = direction.y.clamp(-1.0, 1.0).asin();
        self.distance = distance;
        self.desired_distance = distance;
    }

    pub fn zoom(&mut self, amount: f32) {
        self.desired_distance = (self.desired_distance * (-amount).exp())
            .clamp(MIN_CAMERA_DISTANCE, MAX_CAMERA_DISTANCE);
        self.distance = self.desired_distance;
    }

    pub fn desired_distance(&self) -> f32 {
        self.desired_distance
    }

    /// Eases the boom toward `distance` at `rate` per second. The target stays
    /// inside the camera limits and never goes beyond the wanted distance.
    pub fn ease_distance(&mut self, distance: f32, rate: f32, dt: f32) {
        let target = distance.clamp(MIN_CAMERA_DISTANCE, self.desired_distance);
        let amount = 1.0 - (-rate * dt.clamp(0.0, 0.25)).exp();
        self.distance += (target - self.distance) * amount;
    }

    pub fn uniform(
        &self,
        aspect: f32,
        viewport_width: u32,
        viewport_height: u32,
        render_frame: WorldRenderFrame,
    ) -> CameraUniform {
        let position = self.position();
        let forward = (self.target - position).normalize_or_zero();
        let right = forward.cross(Vec3::Y).normalize_or_zero();
        let up = right.cross(forward).normalize_or_zero();
        CameraUniform {
            view_projection: self.view_projection(aspect).to_cols_array_2d(),
            world: render_frame.uniform(),
            camera_position: [position.x, position.y, position.z, 1.0],
            camera_right: [right.x, right.y, right.z, 0.0],
            camera_up: [up.x, up.y, up.z, 0.0],
            viewport: [
                viewport_width.max(1) as f32,
                viewport_height.max(1) as f32,
                0.0,
                0.0,
            ],
        }
    }
}

impl Default for Camera {
    fn default() -> Self {
        Self::new()
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct CameraUniform {
    pub view_projection: [[f32; 4]; 4],
    pub world: WorldRenderUniform,
    pub camera_position: [f32; 4],
    pub camera_right: [f32; 4],
    pub camera_up: [f32; 4],
    pub viewport: [f32; 4],
}

pub struct FrameContext {
    pub frame_index: u64,
    pub dt: f32,
    /// Rendered frames per second over the latest wall-clock sample window.
    pub fps: f32,
    pub simulation_time: f32,
    pub viewport_width: u32,
    pub viewport_height: u32,
    pub pixel_ratio: f64,
    pub camera: Camera,
    last_instant: Instant,
    fps_window_start: Option<Instant>,
    fps_window_frames: u32,
}

impl FrameContext {
    pub fn new(width: u32, height: u32, pixel_ratio: f64) -> Self {
        let now = Instant::now();
        Self {
            frame_index: 0,
            dt: 0.0,
            fps: 0.0,
            simulation_time: 0.0,
            viewport_width: width,
            viewport_height: height,
            pixel_ratio,
            camera: Camera::default(),
            last_instant: now,
            fps_window_start: None,
            fps_window_frames: 0,
        }
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.viewport_width = width;
        self.viewport_height = height;
    }

    pub fn set_pixel_ratio(&mut self, pixel_ratio: f64) {
        self.pixel_ratio = pixel_ratio;
    }

    pub fn tick(&mut self, now: Instant) {
        let raw_dt = now.duration_since(self.last_instant).as_secs_f32();
        self.dt = raw_dt.clamp(0.0, 1.0 / 15.0);
        self.simulation_time += self.dt;
        self.frame_index += 1;
        self.last_instant = now;
    }

    pub fn record_presented_frame(&mut self, now: Instant) {
        self.update_fps(now);
    }

    fn update_fps(&mut self, now: Instant) {
        let Some(window_start) = self.fps_window_start else {
            self.fps_window_start = Some(now);
            self.fps_window_frames = 1;
            return;
        };

        self.fps_window_frames = self.fps_window_frames.saturating_add(1);
        let elapsed = now.duration_since(window_start);
        if elapsed >= FPS_SAMPLE_WINDOW {
            self.fps = self.fps_window_frames as f32 / elapsed.as_secs_f32();
            self.fps_window_start = Some(now);
            self.fps_window_frames = 0;
        }
    }

    pub fn aspect(&self) -> f32 {
        if self.viewport_height == 0 {
            1.0
        } else {
            self.viewport_width as f32 / self.viewport_height as f32
        }
    }

    pub fn camera_uniform(&self, render_frame: WorldRenderFrame) -> CameraUniform {
        self.camera.uniform(
            self.aspect(),
            self.viewport_width,
            self.viewport_height,
            render_frame,
        )
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{
        CAMERA_FAR_PLANE, CAMERA_NEAR_PLANE, Camera, FrameContext, MAX_CAMERA_DISTANCE,
        MIN_CAMERA_DISTANCE,
    };

    #[test]
    fn default_projection_covers_stage2_horizon_range() {
        let camera = Camera::default();

        assert_eq!(camera.near, CAMERA_NEAR_PLANE);
        assert_eq!(camera.far, CAMERA_FAR_PLANE);
        assert!(camera.far >= 4.0 * 256.0);
    }

    #[test]
    fn zoom_stays_inside_current_world_camera_limits() {
        let mut camera = Camera::default();

        camera.zoom(-100.0);
        assert_eq!(camera.distance, MAX_CAMERA_DISTANCE);
        assert_eq!(camera.desired_distance(), MAX_CAMERA_DISTANCE);

        camera.zoom(100.0);
        assert_eq!(camera.distance, MIN_CAMERA_DISTANCE);
        assert_eq!(camera.desired_distance(), MIN_CAMERA_DISTANCE);
    }

    #[test]
    fn fps_includes_wall_clock_stalls_while_simulation_dt_stays_capped() {
        let start = Instant::now();
        let mut frame = FrameContext::new(800, 500, 1.0);
        frame.last_instant = start;

        let first_frame = start + Duration::from_millis(16);
        frame.tick(first_frame);
        assert_eq!(frame.fps, 0.0);
        frame.record_presented_frame(first_frame);

        let pause_end = start + Duration::from_millis(2016);
        frame.tick(pause_end);
        frame.record_presented_frame(pause_end);

        assert!((frame.dt - 1.0 / 15.0).abs() < 0.0001);
        assert!((frame.fps - 1.0).abs() < 0.01);

        for frame_number in 1..=10 {
            let frame_time = pause_end + Duration::from_millis(16 * frame_number);
            frame.tick(frame_time);
            frame.record_presented_frame(frame_time);
        }
        assert!((frame.fps - 1.0).abs() < 0.01);

        let next_frame = pause_end + Duration::from_secs(5);
        frame.tick(next_frame);
        frame.record_presented_frame(next_frame);
        assert!((frame.fps - 2.2).abs() < 0.05);
    }
}
