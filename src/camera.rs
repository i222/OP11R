use std::time::Instant;

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};

#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub target: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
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
            fov_y_radians: 45.0_f32.to_radians(),
            near: 0.1,
            far: 100.0,
        }
    }

    pub fn position(&self) -> Vec3 {
        let horizontal = self.pitch.cos();
        self.target
            + Vec3::new(
                self.yaw.sin() * horizontal,
                self.pitch.sin(),
                self.yaw.cos() * horizontal,
            ) * self.distance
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

    pub fn zoom(&mut self, amount: f32) {
        self.distance = (self.distance * (-amount).exp()).clamp(2.5, 60.0);
    }

    pub fn uniform(&self, aspect: f32) -> CameraUniform {
        CameraUniform {
            view_projection: self.view_projection(aspect).to_cols_array_2d(),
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
}

pub struct FrameContext {
    pub frame_index: u64,
    pub dt: f32,
    pub fps: f32,
    pub simulation_time: f32,
    pub viewport_width: u32,
    pub viewport_height: u32,
    pub pixel_ratio: f64,
    pub camera: Camera,
    last_instant: Instant,
}

impl FrameContext {
    pub fn new(width: u32, height: u32, pixel_ratio: f64) -> Self {
        Self {
            frame_index: 0,
            dt: 0.0,
            fps: 0.0,
            simulation_time: 0.0,
            viewport_width: width,
            viewport_height: height,
            pixel_ratio,
            camera: Camera::default(),
            last_instant: Instant::now(),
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
        let instantaneous_fps = if self.dt > 0.000_1 {
            self.dt.recip()
        } else {
            0.0
        };
        if self.frame_index == 0 {
            self.fps = instantaneous_fps;
        } else if instantaneous_fps > 0.0 {
            self.fps = self.fps * 0.9 + instantaneous_fps * 0.1;
        }
        self.simulation_time += self.dt;
        self.frame_index += 1;
        self.last_instant = now;
    }

    pub fn aspect(&self) -> f32 {
        if self.viewport_height == 0 {
            1.0
        } else {
            self.viewport_width as f32 / self.viewport_height as f32
        }
    }

    pub fn camera_uniform(&self) -> CameraUniform {
        self.camera.uniform(self.aspect())
    }
}
