//! Engine-owned shadow GPU adapter.

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use wgpu::util::DeviceExt;

use crate::{
    engine::contracts::{ShadowCameraConfig, ShadowConfig},
    engine::render::depth::DEPTH_FORMAT,
};

const RECEIVER_SETTINGS_OFFSET: u64 = 128;
const RECEIVER_FIGURE_MATRIX_OFFSET: u64 = 64;
const DEPTH_BYTES_PER_PIXEL: u64 = 4;

#[derive(Default)]
struct WorldShadowCache {
    rendered: bool,
}

impl WorldShadowCache {
    fn should_render(&self, enabled: bool) -> bool {
        enabled && !self.rendered
    }

    fn mark_rendered(&mut self) {
        self.rendered = true;
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct ShadowCameraUniform {
    light_view_projection: [[f32; 4]; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct ShadowReceiverUniform {
    world_light_view_projection: [[f32; 4]; 4],
    figure_light_view_projection: [[f32; 4]; 4],
    settings: [u32; 4],
    parameters: [f32; 4],
}

pub struct ShadowRenderer {
    _shadow_texture: wgpu::Texture,
    _figure_shadow_texture: wgpu::Texture,
    shadow_view: wgpu::TextureView,
    figure_shadow_view: wgpu::TextureView,
    _world_camera_buffer: wgpu::Buffer,
    figure_camera_buffer: wgpu::Buffer,
    receiver_buffer: wgpu::Buffer,
    shadow_camera_bind_group: wgpu::BindGroup,
    figure_shadow_camera_bind_group: wgpu::BindGroup,
    receiver_bind_group_layout: wgpu::BindGroupLayout,
    receiver_bind_group: wgpu::BindGroup,
    shadow_config: ShadowConfig,
    sun_direction: Vec3,
    world_light_view_projection: Mat4,
    figure_light_view_projection: Mat4,
    figure_focus: Vec3,
    world_shadow_cache: WorldShadowCache,
    enabled: bool,
}

impl ShadowRenderer {
    pub fn new(
        device: &wgpu::Device,
        camera_bind_group_layout: &wgpu::BindGroupLayout,
        sun_direction: Vec3,
        figure_focus: Vec3,
        shadow_config: ShadowConfig,
    ) -> Self {
        let sun_direction = sun_direction.normalize();
        let world_light_view_projection = world_light_view_projection(sun_direction, shadow_config);
        let figure_light_view_projection =
            figure_light_view_projection(sun_direction, figure_focus, shadow_config.figure_camera);
        let shadow_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("stage-07-shadow-depth"),
            size: wgpu::Extent3d {
                width: shadow_config.world_map_size[0],
                height: shadow_config.world_map_size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let shadow_view = shadow_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let figure_shadow_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("stage-18-figure-shadow-depth"),
            size: wgpu::Extent3d {
                width: shadow_config.figure_map_size[0],
                height: shadow_config.figure_map_size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let figure_shadow_view =
            figure_shadow_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let shadow_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("stage-07-shadow-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let world_camera_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("stage-07-world-shadow-camera"),
            contents: bytemuck::bytes_of(&ShadowCameraUniform {
                light_view_projection: world_light_view_projection.to_cols_array_2d(),
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let figure_camera_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("stage-18-figure-shadow-camera"),
            contents: bytemuck::bytes_of(&ShadowCameraUniform {
                light_view_projection: figure_light_view_projection.to_cols_array_2d(),
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let receiver_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("stage-07-shadow-receiver-uniform"),
            contents: bytemuck::bytes_of(&ShadowReceiverUniform {
                world_light_view_projection: world_light_view_projection.to_cols_array_2d(),
                figure_light_view_projection: figure_light_view_projection.to_cols_array_2d(),
                settings: [1, 0, 0, 0],
                parameters: [
                    shadow_config.depth_bias,
                    shadow_config.figure_filter_radius_texels,
                    0.0,
                    0.0,
                ],
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let shadow_camera_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("stage-07-shadow-camera-bind-group"),
            layout: camera_bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: world_camera_buffer.as_entire_binding(),
            }],
        });
        let figure_shadow_camera_bind_group =
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("stage-18-figure-shadow-camera-bind-group"),
                layout: camera_bind_group_layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: figure_camera_buffer.as_entire_binding(),
                }],
            });
        let receiver_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("stage-07-shadow-receiver-layout"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Depth,
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::NonFiltering),
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 2,
                        visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 3,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Depth,
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                ],
            });
        let receiver_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("stage-07-shadow-receiver-bind-group"),
            layout: &receiver_bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&shadow_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&shadow_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: receiver_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&figure_shadow_view),
                },
            ],
        });
        Self {
            _shadow_texture: shadow_texture,
            _figure_shadow_texture: figure_shadow_texture,
            shadow_view,
            figure_shadow_view,
            _world_camera_buffer: world_camera_buffer,
            figure_camera_buffer,
            receiver_buffer,
            shadow_camera_bind_group,
            figure_shadow_camera_bind_group,
            receiver_bind_group_layout,
            receiver_bind_group,
            shadow_config,
            sun_direction,
            world_light_view_projection,
            figure_light_view_projection,
            figure_focus,
            world_shadow_cache: WorldShadowCache::default(),
            enabled: true,
        }
    }

    pub fn receiver_bind_group_layout(&self) -> &wgpu::BindGroupLayout {
        &self.receiver_bind_group_layout
    }

    pub fn receiver_bind_group(&self) -> &wgpu::BindGroup {
        &self.receiver_bind_group
    }

    pub fn shadow_view(&self) -> &wgpu::TextureView {
        &self.shadow_view
    }

    pub fn figure_shadow_view(&self) -> &wgpu::TextureView {
        &self.figure_shadow_view
    }

    pub fn sun_direction(&self) -> Vec3 {
        self.sun_direction
    }

    pub fn world_light_view_projection(&self) -> Mat4 {
        self.world_light_view_projection
    }

    pub fn figure_light_view_projection(&self) -> Mat4 {
        self.figure_light_view_projection
    }

    pub fn depth_bias(&self) -> f32 {
        self.shadow_config.depth_bias
    }

    pub fn shadow_camera_bind_group(&self) -> &wgpu::BindGroup {
        &self.shadow_camera_bind_group
    }

    pub fn figure_shadow_camera_bind_group(&self) -> &wgpu::BindGroup {
        &self.figure_shadow_camera_bind_group
    }

    pub fn update_figure_focus(&mut self, queue: &wgpu::Queue, focus: Vec3) {
        if !self.enabled || self.figure_focus == focus {
            return;
        }

        let figure_light_view_projection = figure_light_view_projection(
            self.sun_direction,
            focus,
            self.shadow_config.figure_camera,
        );
        let light_view_projection = figure_light_view_projection.to_cols_array_2d();
        let camera_uniform = ShadowCameraUniform {
            light_view_projection,
        };
        queue.write_buffer(
            &self.figure_camera_buffer,
            0,
            bytemuck::bytes_of(&camera_uniform),
        );
        queue.write_buffer(
            &self.receiver_buffer,
            RECEIVER_FIGURE_MATRIX_OFFSET,
            bytemuck::bytes_of(&light_view_projection),
        );
        self.figure_light_view_projection = figure_light_view_projection;
        self.figure_focus = focus;
    }

    pub fn world_shadow_dimensions(&self) -> [u32; 2] {
        self.shadow_config.world_map_size
    }

    pub fn figure_shadow_dimensions(&self) -> [u32; 2] {
        self.shadow_config.figure_map_size
    }

    pub fn depth_memory_bytes(&self) -> u64 {
        let world_pixels = u64::from(self.shadow_config.world_map_size[0])
            * u64::from(self.shadow_config.world_map_size[1]);
        let figure_pixels = u64::from(self.shadow_config.figure_map_size[0])
            * u64::from(self.shadow_config.figure_map_size[1]);
        (world_pixels + figure_pixels) * DEPTH_BYTES_PER_PIXEL
    }

    pub fn toggle(&mut self, queue: &wgpu::Queue) {
        self.set_enabled(queue, !self.enabled);
    }

    pub fn set_enabled(&mut self, queue: &wgpu::Queue, enabled: bool) {
        self.enabled = enabled;
        queue.write_buffer(
            &self.receiver_buffer,
            RECEIVER_SETTINGS_OFFSET,
            bytemuck::bytes_of(&[self.enabled as u32, 0, 0, 0]),
        );
    }

    pub fn mode_label(&self) -> &'static str {
        if self.enabled { "on" } else { "off" }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// The world geometry and crown proxies are static for the lifetime of a
    /// built world; only the figure shadow target needs a per-frame redraw.
    pub fn world_shadow_needs_render(&self) -> bool {
        self.world_shadow_cache.should_render(self.enabled)
    }

    pub fn mark_world_shadow_rendered(&mut self) {
        self.world_shadow_cache.mark_rendered();
    }
}

fn world_light_view_projection(sun_direction: Vec3, config: ShadowConfig) -> Mat4 {
    light_view_projection(sun_direction, config.world_center, config.world_camera)
}

fn figure_light_view_projection(
    sun_direction: Vec3,
    focus: Vec3,
    camera: ShadowCameraConfig,
) -> Mat4 {
    light_view_projection(sun_direction, focus, camera)
}

fn light_view_projection(sun_direction: Vec3, focus: Vec3, camera: ShadowCameraConfig) -> Mat4 {
    let sun_direction = sun_direction.normalize();
    let up = if sun_direction.dot(Vec3::Y).abs() > 0.99 {
        Vec3::Z
    } else {
        Vec3::Y
    };
    let light_position = focus + sun_direction * camera.light_distance;
    Mat4::orthographic_rh(
        -camera.half_extent.x,
        camera.half_extent.x,
        -camera.half_extent.y,
        camera.half_extent.y,
        camera.near,
        camera.far,
    ) * Mat4::look_at_rh(light_position, focus, up)
}

#[cfg(test)]
mod tests {
    use super::{
        ShadowCameraUniform, ShadowReceiverUniform, WorldShadowCache, figure_light_view_projection,
        world_light_view_projection,
    };
    use crate::engine::contracts::{ShadowCameraConfig, ShadowConfig};
    use glam::{Vec2, Vec3};

    fn test_shadow_config() -> ShadowConfig {
        ShadowConfig {
            world_map_size: [4096, 2560],
            world_center: Vec3::new(0.0, 11.0, -8.0),
            world_camera: ShadowCameraConfig {
                half_extent: Vec2::new(165.0, 104.0),
                light_distance: 400.0,
                near: 10.0,
                far: 800.0,
            },
            figure_map_size: [256, 256],
            figure_camera: ShadowCameraConfig {
                half_extent: Vec2::splat(3.2),
                light_distance: 30.0,
                near: 1.0,
                far: 60.0,
            },
            depth_bias: 0.0009,
            figure_filter_radius_texels: 1.5,
        }
    }

    #[test]
    fn world_shadow_camera_uses_the_world_light_direction_and_focus() {
        let sun_direction = Vec3::new(-0.44, 0.5, -0.75).normalize();
        let config = test_shadow_config();
        let light_view_projection = world_light_view_projection(sun_direction, config);
        let center = config.world_center;
        let center_clip = light_view_projection.project_point3(center);
        let toward_sun = light_view_projection.project_point3(center + sun_direction * 10.0);

        assert!(center_clip.x.abs() < 1e-5);
        assert!(center_clip.y.abs() < 1e-5);
        assert!((center_clip.x - toward_sun.x).abs() < 1e-5);
        assert!((center_clip.y - toward_sun.y).abs() < 1e-5);
        assert!(
            toward_sun.z < center_clip.z,
            "points toward the sun must be nearer the shadow camera"
        );
    }

    #[test]
    fn figure_shadow_camera_tracks_its_focus() {
        let focus = Vec3::new(13.0, 4.5, -27.0);
        let clip = figure_light_view_projection(Vec3::Y, focus, test_shadow_config().figure_camera)
            .project_point3(focus);

        assert!(clip.x.abs() < 1e-5);
        assert!(clip.y.abs() < 1e-5);
    }

    #[test]
    fn receiver_uniform_matches_the_shader_layout() {
        assert_eq!(std::mem::size_of::<ShadowCameraUniform>(), 64);
        assert_eq!(std::mem::size_of::<ShadowReceiverUniform>(), 160);
    }

    #[test]
    fn static_world_shadow_map_is_rendered_once_and_remains_cached_when_toggled() {
        let mut cache = WorldShadowCache::default();
        assert!(!cache.should_render(false));
        assert!(cache.should_render(true));

        cache.mark_rendered();
        assert!(!cache.should_render(true));
        assert!(!cache.should_render(false));
        assert!(!cache.should_render(true));
    }
}
