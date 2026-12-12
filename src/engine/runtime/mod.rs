//! Shared runtime policies independent of a concrete world definition.

#![allow(unused_imports)]

pub(crate) mod ground_ring;
pub(crate) mod representation_lod;
pub(crate) mod ring_lod;
pub(crate) mod world_runtime;

pub(crate) use ground_ring::{GroundRingLayer, RingCellGpu};
pub(crate) use representation_lod::{
    RepresentationBand, RepresentationLodFrame, RepresentationLodPolicy, RepresentationLodState,
    RepresentationObject, RepresentationWeights,
};
pub(crate) use ring_lod::{CellId, RingGridSpec, RingLayer, RingPolicy, RingSet};
pub(crate) use world_runtime::{WorldBuildStage, WorldRuntime};
