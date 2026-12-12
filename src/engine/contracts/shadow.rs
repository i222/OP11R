use glam::{Vec2, Vec3};

/// Per-world orthographic light-camera settings, kept outside GPU resource code.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ShadowCameraConfig {
    pub half_extent: Vec2,
    pub light_distance: f32,
    pub near: f32,
    pub far: f32,
}

/// World-owned shadow-map sizes and projections consumed by the renderer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ShadowConfig {
    pub world_map_size: [u32; 2],
    pub world_center: Vec3,
    pub world_camera: ShadowCameraConfig,
    pub figure_map_size: [u32; 2],
    pub figure_camera: ShadowCameraConfig,
    pub depth_bias: f32,
    pub figure_filter_radius_texels: f32,
}
