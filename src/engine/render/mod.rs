//! GPU renderer adapters consuming engine-owned CPU packets.

#![allow(unused_imports)]

pub(crate) mod dabs;
pub(crate) mod depth;
pub(crate) mod depth_resolve;
pub(crate) mod figure;
pub(crate) mod finish;
pub(crate) mod floor_rings;
pub(crate) mod noise_sheet;
pub(crate) mod scene_target;
pub(crate) mod shadow;
pub(crate) mod shadow_proxy;
pub(crate) mod sky;
pub(crate) mod terrain;
pub(crate) mod terrain_mesh;
pub(crate) mod world;

pub(crate) use dabs::DabRenderer;
pub(crate) use depth_resolve::DepthResolveRenderer;
pub(crate) use figure::FigureRenderer;
pub(crate) use finish::FinishRenderer;
pub(crate) use floor_rings::{FloorRingConfig, FloorRingPalette};
pub(crate) use shadow::ShadowRenderer;
pub(crate) use sky::SkyRenderer;
pub(crate) use terrain::{TerrainRenderer, TerrainSurfaceData};
pub(crate) use world::WorldRenderer;

pub(crate) use depth::DEPTH_FORMAT;
pub(crate) use scene_target::{SceneTarget, msaa_x4_unavailable_reason, select_sample_count};

pub(crate) fn scene_multisample_state(sample_count: u32) -> wgpu::MultisampleState {
    wgpu::MultisampleState {
        count: sample_count,
        ..Default::default()
    }
}
