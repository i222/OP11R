//! Engine-owned shadow GPU adapter.

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use wgpu::util::DeviceExt;

use crate::engine::render::depth::DEPTH_FORMAT;

const SHADOW_SIZE: u32 = 1024;
const LIGHT_CAMERA_DISTANCE: f32 = 40.0;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct ShadowUniform {
    light_view_projection: [[f32; 4]; 4],
    settings: [u32; 4],
}

pub struct ShadowRenderer {
    _shadow_texture: wgpu::Texture,
    _figure_shadow_texture: wgpu::Texture,
    shadow_view: wgpu::TextureView,
    figure_shadow_view: wgpu::TextureView,
    light_buffer: wgpu::Buffer,
    shadow_camera_bind_group: wgpu::BindGroup,
    receiver_bind_group_layout: wgpu::BindGroupLayout,
    receiver_bind_group: wgpu::BindGroup,
    enabled: bool,
}

impl ShadowRenderer {
    pub fn new(
        device: &wgpu::Device,
        camera_bind_group_layout: &wgpu::BindGroupLayout,
        sun_direction: Vec3,
    ) -> Self {
        let light_view_projection = light_view_projection(sun_direction);
        let shadow_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("stage-07-shadow-depth"),
            size: wgpu::Extent3d {
                width: SHADOW_SIZE,
                height: SHADOW_SIZE,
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
                width: SHADOW_SIZE,
                height: SHADOW_SIZE,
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
        let light_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("stage-07-light-uniform"),
            contents: bytemuck::bytes_of(&ShadowUniform {
                light_view_projection: light_view_projection.to_cols_array_2d(),
                settings: [1, 0, 0, 0],
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let shadow_camera_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("stage-07-shadow-camera-bind-group"),
            layout: camera_bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: light_buffer.as_entire_binding(),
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
                    resource: light_buffer.as_entire_binding(),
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
            light_buffer,
            shadow_camera_bind_group,
            receiver_bind_group_layout,
            receiver_bind_group,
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

    pub fn shadow_camera_bind_group(&self) -> &wgpu::BindGroup {
        &self.shadow_camera_bind_group
    }

    pub fn toggle(&mut self, queue: &wgpu::Queue) {
        self.set_enabled(queue, !self.enabled);
    }

    pub fn set_enabled(&mut self, queue: &wgpu::Queue, enabled: bool) {
        self.enabled = enabled;
        queue.write_buffer(
            &self.light_buffer,
            64,
            bytemuck::bytes_of(&[self.enabled as u32, 0, 0, 0]),
        );
    }

    pub fn mode_label(&self) -> &'static str {
        if self.enabled { "on" } else { "off" }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }
}

fn light_view_projection(sun_direction: Vec3) -> Mat4 {
    let light_position = sun_direction.normalize() * LIGHT_CAMERA_DISTANCE;
    Mat4::orthographic_rh(-28.0, 28.0, -28.0, 28.0, 0.1, 80.0)
        * Mat4::look_at_rh(light_position, Vec3::ZERO, Vec3::Y)
}

#[cfg(test)]
mod tests {
    use super::light_view_projection;
    use glam::Vec3;

    #[test]
    fn shadow_camera_looks_from_the_world_sun() {
        let sun_direction = Vec3::new(-0.44, 0.5, -0.75).normalize();
        let light_view_projection = light_view_projection(sun_direction);
        let origin = light_view_projection.project_point3(Vec3::ZERO);
        let toward_sun = light_view_projection.project_point3(sun_direction * 10.0);

        assert!((origin.x - toward_sun.x).abs() < 1e-5);
        assert!((origin.y - toward_sun.y).abs() < 1e-5);
        assert!(
            toward_sun.z < origin.z,
            "points toward the sun must be nearer the shadow camera"
        );
    }
}
