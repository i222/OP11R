use crate::engine::render::depth::DepthTarget;

pub struct SceneTarget {
    _color_texture: wgpu::Texture,
    color_view: wgpu::TextureView,
    depth: DepthTarget,
    width: u32,
    height: u32,
}

impl SceneTarget {
    pub fn new(
        device: &wgpu::Device,
        width: u32,
        height: u32,
        color_format: wgpu::TextureFormat,
    ) -> Self {
        let width = width.max(1);
        let height = height.max(1);
        let color_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("stage-06-scene-color"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: color_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let color_view = color_texture.create_view(&wgpu::TextureViewDescriptor::default());

        Self {
            _color_texture: color_texture,
            color_view,
            depth: DepthTarget::new(device, width, height),
            width,
            height,
        }
    }

    pub fn resize(
        &mut self,
        device: &wgpu::Device,
        width: u32,
        height: u32,
        color_format: wgpu::TextureFormat,
    ) {
        let width = width.max(1);
        let height = height.max(1);
        if self.width == width && self.height == height {
            return;
        }

        *self = Self::new(device, width, height, color_format);
    }

    pub fn color_view(&self) -> &wgpu::TextureView {
        &self.color_view
    }

    pub fn depth_view(&self) -> &wgpu::TextureView {
        self.depth.view()
    }
}
