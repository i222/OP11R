//! Engine-owned camera follow service.

use std::f32::consts::PI;

use glam::Vec3;

use super::orbit::Camera;

#[derive(Clone, Copy)]
struct CameraPose {
    target: Vec3,
    yaw: f32,
    pitch: f32,
    distance: f32,
    desired_distance: f32,
}

impl CameraPose {
    fn capture(camera: &Camera) -> Self {
        Self {
            target: camera.target,
            yaw: camera.yaw,
            pitch: camera.pitch,
            distance: camera.distance,
            desired_distance: camera.desired_distance(),
        }
    }

    fn restore(self, camera: &mut Camera) {
        camera.target = self.target;
        camera.yaw = self.yaw;
        camera.pitch = self.pitch;
        camera.distance = self.distance;
        camera.set_distance(self.desired_distance);
        camera.distance = self.distance;
    }
}

pub struct CameraFollow {
    enabled: bool,
    target_height: f32,
    follow_distance: f32,
    follow_pitch: f32,
    relative_yaw: f32,
    free_pose: Option<CameraPose>,
}

impl CameraFollow {
    pub fn new() -> Self {
        Self {
            enabled: true,
            target_height: 1.35,
            follow_distance: 5.8,
            follow_pitch: 0.30,
            relative_yaw: 0.0,
            free_pose: None,
        }
    }

    pub fn toggle(&mut self, camera: &mut Camera, heading_yaw: f32, player_ground_point: Vec3) {
        self.enabled = !self.enabled;
        if self.enabled {
            self.free_pose = Some(CameraPose::capture(camera));
            self.relative_yaw = 0.0;
            camera.target = self.follow_target(player_ground_point);
            camera.yaw = heading_yaw + PI;
            camera.pitch = self.follow_pitch;
            camera.set_distance(self.follow_distance);
        } else if let Some(free_pose) = self.free_pose.take() {
            free_pose.restore(camera);
        }
    }

    pub fn orbit(&mut self, camera: &mut Camera, yaw_delta: f32, pitch_delta: f32) {
        if self.enabled {
            self.relative_yaw = (self.relative_yaw + yaw_delta + PI).rem_euclid(PI * 2.0) - PI;
        }
        camera.orbit(yaw_delta, pitch_delta);
    }

    pub fn update(&self, camera: &mut Camera, player_ground_point: Vec3, heading_yaw: f32) {
        if !self.enabled {
            return;
        }

        camera.target = self.follow_target(player_ground_point);
        camera.yaw = heading_yaw + PI + self.relative_yaw;
    }

    fn follow_target(&self, player_ground_point: Vec3) -> Vec3 {
        player_ground_point + Vec3::Y * self.target_height
    }

    pub fn mode_label(&self) -> &'static str {
        if self.enabled { "follow" } else { "free" }
    }
}

impl Default for CameraFollow {
    fn default() -> Self {
        Self::new()
    }
}
