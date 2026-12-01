//! GPU vertex contract for the painted wanderer: body, hat and cloak triangles.
//!
//! The reference paints these with a three-tone shader on top of its dabs. Each vertex carries the palette slots it
//! may use, and the figure shader reads the colours from one uniform table indexed by those slots.

use bytemuck::{Pod, Zeroable};

/// Palette slots of the figure's uniform table, in the reference's `DAY` order.
pub(crate) const PALETTE_SHIRT: u32 = 0;
pub(crate) const PALETTE_TROUSERS: u32 = 1;
pub(crate) const PALETTE_SKIN: u32 = 2;
pub(crate) const PALETTE_BOOTS: u32 = 3;
pub(crate) const PALETTE_HAIR: u32 = 4;
pub(crate) const PALETTE_EYES: u32 = 5;
pub(crate) const PALETTE_HAT: u32 = 6;
pub(crate) const PALETTE_CLOAK: u32 = 7;
pub(crate) const PALETTE_COUNT: usize = 8;

/// One corner of a painted triangle, in world space.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct FigureVertex {
    pub position: [f32; 3],
    /// Unit normal, facing out of the surface.
    pub normal: [f32; 3],
    /// Always 1.0: the shadow shader reads location 2 and discards below 0.01.
    pub alpha: f32,
    /// Grain coordinates (the reference's `vBind`): the bind-pose point, or the hat's and cloak's uv times 0.6.
    pub bind: [f32; 3],
    /// Palette slot painted with.
    pub palette: u32,
    /// Palette slot used below `split` in bind-pose height. Equal to `palette` when nothing splits.
    pub lower: u32,
    /// Bind-pose height where the lower palette starts, with grain (the reference's `uSplit`).
    pub split: f32,
    /// Grain scale (the reference's `uGrain`).
    pub grain: f32,
}

impl FigureVertex {
    pub(crate) fn layout<'a>() -> wgpu::VertexBufferLayout<'a> {
        const ATTRIBUTES: [wgpu::VertexAttribute; 8] = wgpu::vertex_attr_array![
            0 => Float32x3,
            1 => Float32x3,
            2 => Float32,
            3 => Float32x3,
            4 => Uint32,
            5 => Uint32,
            6 => Float32,
            7 => Float32,
        ];
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &ATTRIBUTES,
        }
    }
}

/// The figure shader's uniform table: the sun the wanderer is lit by, the ground's bounce, and the three colours of
/// every palette slot. Slot `k`'s light, half-tone and shade are colours `3k`, `3k + 1` and `3k + 2`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct FigurePaletteUniform {
    /// Unit direction toward the sun, in `xyz`.
    pub sun: [f32; 4],
    /// Warm light the ground throws up into shade, in `xyz`.
    pub bounce: [f32; 4],
    pub colours: [[f32; 4]; PALETTE_COUNT * 3],
}

#[cfg(test)]
mod tests {
    use super::{FigurePaletteUniform, FigureVertex};

    #[test]
    fn gpu_structs_have_the_sizes_the_figure_shader_declares() {
        // figure.wgsl reads the eight vertex attributes at these offsets and a uniform of two vec4 and 24 vec4.
        assert_eq!(std::mem::size_of::<FigureVertex>(), 56);
        assert_eq!(FigureVertex::layout().array_stride, 56);
        assert_eq!(
            std::mem::size_of::<FigurePaletteUniform>(),
            16 + 16 + 24 * 16
        );
    }
}
