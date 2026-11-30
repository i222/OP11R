//! Reusable orbit/follow camera services.

#![allow(unused_imports)]

pub(crate) mod camera_follow;
pub(crate) mod orbit;

pub(crate) use camera_follow::CameraFollow;
pub(crate) use orbit::{Camera, CameraUniform, FrameContext, MIN_CAMERA_DISTANCE};
