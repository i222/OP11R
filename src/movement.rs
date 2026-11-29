use glam::Vec2;

pub fn forward_xz(heading_yaw: f32) -> Vec2 {
    Vec2::new(heading_yaw.sin(), heading_yaw.cos())
}

pub fn turn_heading(heading_yaw: f32, turn_input: f32, dt: f32) -> f32 {
    heading_yaw + turn_input.clamp(-1.0, 1.0) * 2.8 * dt
}
