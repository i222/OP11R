use crate::engine::render::depth::DepthTarget;

pub(crate) const SCENE_MSAA_SAMPLE_COUNT: u32 = 4;

pub struct SceneTarget {
    _color_texture: wgpu::Texture,
    color_view: wgpu::TextureView,
    depth: DepthTarget,
    _msaa_color_texture: Option<wgpu::Texture>,
    msaa_color_view: Option<wgpu::TextureView>,
    msaa_depth: Option<DepthTarget>,
    width: u32,
    height: u32,
    sample_count: u32,
}

impl SceneTarget {
    pub fn new(
        device: &wgpu::Device,
        width: u32,
        height: u32,
        color_format: wgpu::TextureFormat,
        sample_count: u32,
    ) -> Self {
        assert!(
            sample_count == 1 || sample_count == SCENE_MSAA_SAMPLE_COUNT,
            "scene sample count must be 1 or 4"
        );
        let width = width.max(1);
        let height = height.max(1);
        let color_texture = create_color_texture(
            device,
            "stage-06-scene-color",
            width,
            height,
            color_format,
            1,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let color_view = color_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let msaa_color_texture = (sample_count > 1).then(|| {
            create_color_texture(
                device,
                "stage-06-scene-msaa-color",
                width,
                height,
                color_format,
                sample_count,
                wgpu::TextureUsages::RENDER_ATTACHMENT,
            )
        });
        let msaa_color_view = msaa_color_texture
            .as_ref()
            .map(|texture| texture.create_view(&wgpu::TextureViewDescriptor::default()));
        let msaa_depth = (sample_count > 1)
            .then(|| DepthTarget::new_with_sample_count(device, width, height, sample_count));

        Self {
            _color_texture: color_texture,
            color_view,
            depth: DepthTarget::new(device, width, height),
            _msaa_color_texture: msaa_color_texture,
            msaa_color_view,
            msaa_depth,
            width,
            height,
            sample_count,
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

        *self = Self::new(device, width, height, color_format, self.sample_count);
    }

    /// The attachment used by the scene render pass.
    pub fn scene_color_view(&self) -> &wgpu::TextureView {
        self.msaa_color_view.as_ref().unwrap_or(&self.color_view)
    }

    /// The single-sample color target, present only when MSAA is active.
    pub fn color_resolve_target(&self) -> Option<&wgpu::TextureView> {
        self.msaa_color_view.as_ref().map(|_| &self.color_view)
    }

    /// The attachment used for scene depth testing.
    pub fn scene_depth_view(&self) -> &wgpu::TextureView {
        self.msaa_depth
            .as_ref()
            .map_or_else(|| self.depth.view(), DepthTarget::view)
    }

    pub fn msaa_depth_view(&self) -> Option<&wgpu::TextureView> {
        self.msaa_depth.as_ref().map(DepthTarget::view)
    }

    /// Resolved color consumed by the finish pass.
    pub fn color_view(&self) -> &wgpu::TextureView {
        &self.color_view
    }

    /// Resolved single-sample depth consumed by the finish pass.
    pub fn depth_view(&self) -> &wgpu::TextureView {
        self.depth.view()
    }
}

pub(crate) fn msaa_x4_unavailable_reason(
    adapter: &wgpu::Adapter,
    color_format: wgpu::TextureFormat,
) -> Option<&'static str> {
    let color_features = adapter.get_texture_format_features(color_format);
    let depth_features = adapter.get_texture_format_features(crate::engine::render::DEPTH_FORMAT);

    if !color_features
        .allowed_usages
        .contains(wgpu::TextureUsages::RENDER_ATTACHMENT)
    {
        return Some("scene color format does not support render attachments");
    }
    if !color_features
        .allowed_usages
        .contains(wgpu::TextureUsages::TEXTURE_BINDING)
    {
        return Some("scene color format does not support texture sampling");
    }
    if !color_features
        .flags
        .contains(wgpu::TextureFormatFeatureFlags::MULTISAMPLE_X4)
    {
        return Some("scene color format does not support 4× MSAA");
    }
    if !color_features
        .flags
        .contains(wgpu::TextureFormatFeatureFlags::MULTISAMPLE_RESOLVE)
    {
        return Some("scene color format does not support 4× color resolve");
    }
    if !depth_features
        .allowed_usages
        .contains(wgpu::TextureUsages::RENDER_ATTACHMENT)
    {
        return Some("scene depth format does not support render attachments");
    }
    if !depth_features
        .allowed_usages
        .contains(wgpu::TextureUsages::TEXTURE_BINDING)
    {
        return Some("scene depth format cannot be sampled for shader resolve");
    }
    if !depth_features
        .flags
        .contains(wgpu::TextureFormatFeatureFlags::MULTISAMPLE_X4)
    {
        return Some("scene depth format does not support 4× MSAA");
    }

    None
}

pub(crate) const fn select_sample_count(requested: bool, supported: bool) -> u32 {
    if requested && supported {
        SCENE_MSAA_SAMPLE_COUNT
    } else {
        1
    }
}

fn create_color_texture(
    device: &wgpu::Device,
    label: &'static str,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
    sample_count: u32,
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}

#[cfg(test)]
mod tests {
    use super::{SCENE_MSAA_SAMPLE_COUNT, select_sample_count};

    #[test]
    fn disabled_msaa_uses_single_sample_even_when_supported() {
        assert_eq!(select_sample_count(false, true), 1);
    }

    #[test]
    fn supported_msaa_request_uses_four_samples() {
        assert_eq!(select_sample_count(true, true), SCENE_MSAA_SAMPLE_COUNT);
    }

    #[test]
    fn unsupported_msaa_request_falls_back_to_single_sample() {
        assert_eq!(select_sample_count(true, false), 1);
    }
}
