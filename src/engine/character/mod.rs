//! Character asset inspection, skinning, and render adaptation.

pub(crate) mod adapter;
pub(crate) mod animation;
pub(crate) mod asset_probe;
pub(crate) mod figure;
pub(crate) mod motion;
pub(crate) mod skin;

pub(crate) use adapter::CharacterAdapter;
pub(crate) use asset_probe::{AssetReport, cli_body_asset_override, cli_clips_asset_override};
