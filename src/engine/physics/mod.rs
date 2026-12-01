//! Physics and camera-obstruction adapters.

#![allow(unused_imports)]

pub(crate) mod camera_collision;
pub(crate) mod controller;
pub(crate) mod locomotion;
pub(crate) mod movement;
pub(crate) mod rapier;

pub(crate) use camera_collision::*;
pub(crate) use locomotion::LocomotionSnapshot;
pub(crate) use rapier::{FIXED_DT, PLAYER_HEIGHT, PLAYER_RADIUS, PhysicsState, PlayerSnapshot};
