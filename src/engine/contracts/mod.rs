//! Generic CPU-side contracts used by world builders and engine runtime.

#![allow(unused_imports)]

pub(crate) mod figure;
pub(crate) mod grid;
pub(crate) mod haze;
pub(crate) mod layout;
pub(crate) mod packets;
pub(crate) mod quality;
pub(crate) mod shadow;
pub(crate) mod surface;

pub(crate) use crate::{
    engine::world::{
        SceneId, SurfaceClassification, SurfaceSample, WorldBounds, WorldDefinition, WorldFrame,
    },
    engine::world_source::{WorldBuildOutput, WorldBuildStage, WorldSource},
};
pub(crate) use grid::GridVertex;
pub(crate) use haze::HazeSettings;
pub(crate) use quality::{QualityPreset, QualitySettings};
pub(crate) use shadow::{ShadowCameraConfig, ShadowConfig};
pub(crate) use surface::{SurfaceField, SurfaceRaster};

pub(crate) use layout::{
    ColliderKind, ObjectId, RenderLayer, RenderLayerMask, VisibilityRange, WorldLayout,
    WorldObject, WorldObjectKind, WorldTier,
};
pub(crate) use packets::{
    ColliderPacket, DabLayerPacket, DabRange, GeometryRange, PhysicsPacket, RenderObjectPacket,
    RepresentationRenderPacket, ShadowProxyInstance, SurfaceRenderPacket, WorldGeometryPacket,
    WorldRenderPacket,
};
