//! Shared world definitions, configuration, deterministic noise, and seeds.
//!
//! The active Autumn profile is still represented by these contracts, but the
//! runtime consumes the resulting definition and frame data without importing
//! Autumn content generation.

#![allow(unused_imports)]

pub(crate) mod config;
pub(crate) mod definition;
pub(crate) mod noise;
pub(crate) mod seed;
pub(crate) mod wind;

#[cfg(test)]
mod golden;

pub(crate) use config::{
    AUTUMN_WORLD_CONFIG, PathProfile, WORLD_CONFIG, WorldConfig, scaled_budget,
};
pub(crate) use definition::{
    SceneId, SpawnPoint, SurfaceClassification, SurfaceSample, WorldBounds, WorldDefinition,
    WorldFrame,
};
pub(crate) use noise::{perlin, smoothstep};
pub(crate) use seed::{GenerationContext, SeedDomain, SeedStream, WorldSeed, legacy_mix};
pub(crate) use wind::WorldWind;
