//! Shared painterly dab data, brush atlas generation, and frame material data.

#![allow(unused_imports)]

pub(crate) mod brush;
pub(crate) mod dab;
pub(crate) mod dab_layout;
pub(crate) mod dynamic_dabs;
pub(crate) mod grain;
pub(crate) mod render_frame;

pub(crate) use brush::{BrushChannel, BrushSheet};
pub(crate) use dab::{
    Dab, DabBatch, DabDynamics, DabGpu, DabLayerKind, DabLodProfile, DabOrientation, DabSemantics,
    DabSunShadeProfile, TERRAIN_DAB_COUNT,
};
pub(crate) use dynamic_dabs::DynamicDabField;
pub(crate) use render_frame::WorldRenderFrame;
