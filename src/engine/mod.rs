//! Reusable engine contracts and runtime services.
//!
//! World modules may produce CPU-owned packets consumed through this boundary,
//! but engine code must not depend on a concrete scene implementation.

pub(crate) mod camera;
pub(crate) mod character;
pub(crate) mod contracts;
pub(crate) mod paint;
pub(crate) mod physics;
pub(crate) mod render;
pub(crate) mod runtime;
pub(crate) mod world;
pub(crate) mod world_source;
