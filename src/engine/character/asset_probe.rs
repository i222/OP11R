use std::{
    env, fs,
    path::{Path, PathBuf},
};

const BODY_ASSET_FILE: &str = "starter-man.glb";
const CLIPS_ASSET_FILE: &str = "starter-man-clips.glb";

#[derive(Clone, Debug)]
pub struct AssetReport {
    pub source_kind: String,
    pub status: String,
    pub source_path: String,
    pub bytes: usize,
    pub expected_bytes: Option<usize>,
    pub nodes: usize,
    pub meshes: usize,
    pub materials: usize,
    pub skins: usize,
    pub animations: usize,
    pub animation_channels: usize,
    pub primitives: usize,
    pub skinned_nodes: usize,
    pub attributes: String,
    pub clip_names: String,
}

impl AssetReport {
    pub fn load_default(asset_override: Option<PathBuf>) -> Self {
        Self::load_named(asset_override, BODY_ASSET_FILE)
    }

    pub fn load_clips(asset_override: Option<PathBuf>) -> Self {
        Self::load_named(asset_override, CLIPS_ASSET_FILE)
    }

    fn load_named(asset_override: Option<PathBuf>, asset_file: &str) -> Self {
        let source_kind = if asset_override.is_some() {
            "override"
        } else {
            "fallback"
        };
        let candidates = asset_override.map_or_else(
            || {
                vec![
                    PathBuf::from("assets/figure").join(asset_file),
                    PathBuf::from("public/figure").join(asset_file),
                ]
            },
            |path| vec![path],
        );
        let Some(path) = candidates.iter().find(|candidate| candidate.is_file()) else {
            let missing_path = candidates
                .first()
                .map(|candidate| candidate.display().to_string())
                .unwrap_or_else(|| "-".to_owned());
            return Self::missing(source_kind, missing_path);
        };

        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) => return Self::read_error(path, error, source_kind),
        };
        if let Some(expected_bytes) = parse_lfs_pointer(&bytes) {
            return Self {
                source_kind: source_kind.to_owned(),
                status: "lfs-pointer".to_owned(),
                source_path: path.display().to_string(),
                bytes: bytes.len(),
                expected_bytes: Some(expected_bytes),
                nodes: 0,
                meshes: 0,
                materials: 0,
                skins: 0,
                animations: 0,
                animation_channels: 0,
                primitives: 0,
                skinned_nodes: 0,
                attributes: "-".to_owned(),
                clip_names: "-".to_owned(),
            };
        }

        match gltf::Gltf::from_slice(&bytes) {
            Ok(asset) => {
                let document = asset.document;
                let animations = document.animations().collect::<Vec<_>>();
                let primitives = document
                    .meshes()
                    .map(|mesh| mesh.primitives().count())
                    .sum();
                let skinned_nodes = document
                    .nodes()
                    .filter(|node| node.skin().is_some())
                    .count();
                let mut attributes = document
                    .meshes()
                    .flat_map(|mesh| {
                        mesh.primitives().flat_map(|primitive| {
                            primitive
                                .attributes()
                                .map(|(semantic, _)| format!("{semantic:?}"))
                        })
                    })
                    .collect::<Vec<_>>();
                attributes.sort();
                attributes.dedup();
                let clip_names = animations
                    .iter()
                    .enumerate()
                    .map(|(index, animation)| {
                        animation
                            .name()
                            .map(str::to_owned)
                            .unwrap_or_else(|| format!("clip-{index}"))
                    })
                    .collect::<Vec<_>>()
                    .join("|");
                Self {
                    source_kind: source_kind.to_owned(),
                    status: "loaded".to_owned(),
                    source_path: path.display().to_string(),
                    bytes: bytes.len(),
                    expected_bytes: None,
                    nodes: document.nodes().count(),
                    meshes: document.meshes().count(),
                    materials: document.materials().count(),
                    skins: document.skins().count(),
                    animations: animations.len(),
                    animation_channels: animations
                        .iter()
                        .map(|animation| animation.channels().count())
                        .sum(),
                    primitives,
                    skinned_nodes,
                    attributes: if attributes.is_empty() {
                        "-".to_owned()
                    } else {
                        attributes.join("|")
                    },
                    clip_names: if clip_names.is_empty() {
                        "-".to_owned()
                    } else {
                        clip_names
                    },
                }
            }
            Err(error) => Self {
                source_kind: source_kind.to_owned(),
                status: format!("parse-error:{error}"),
                source_path: path.display().to_string(),
                bytes: bytes.len(),
                expected_bytes: None,
                nodes: 0,
                meshes: 0,
                materials: 0,
                skins: 0,
                animations: 0,
                animation_channels: 0,
                primitives: 0,
                skinned_nodes: 0,
                attributes: "-".to_owned(),
                clip_names: "-".to_owned(),
            },
        }
    }

    pub fn compact(&self) -> String {
        format!(
            "source={} status={} bytes={} expected={} nodes={} meshes={} materials={} skins={} clips={} channels={} primitives={} skinned_nodes={} attributes={} clip_names={} path={}",
            self.source_kind,
            self.status,
            self.bytes,
            self.expected_bytes
                .map(|bytes| bytes.to_string())
                .unwrap_or_else(|| "-".to_owned()),
            self.nodes,
            self.meshes,
            self.materials,
            self.skins,
            self.animations,
            self.animation_channels,
            self.primitives,
            self.skinned_nodes,
            self.attributes,
            self.clip_names,
            self.source_path
        )
    }

    fn missing(source_kind: &str, source_path: String) -> Self {
        Self {
            source_kind: source_kind.to_owned(),
            status: "missing".to_owned(),
            source_path,
            bytes: 0,
            expected_bytes: None,
            nodes: 0,
            meshes: 0,
            materials: 0,
            skins: 0,
            animations: 0,
            animation_channels: 0,
            primitives: 0,
            skinned_nodes: 0,
            attributes: "-".to_owned(),
            clip_names: "-".to_owned(),
        }
    }

    fn read_error(path: &Path, error: std::io::Error, source_kind: &str) -> Self {
        Self {
            source_kind: source_kind.to_owned(),
            status: format!("read-error:{error}"),
            source_path: path.display().to_string(),
            bytes: 0,
            expected_bytes: None,
            nodes: 0,
            meshes: 0,
            materials: 0,
            skins: 0,
            animations: 0,
            animation_channels: 0,
            primitives: 0,
            skinned_nodes: 0,
            attributes: "-".to_owned(),
            clip_names: "-".to_owned(),
        }
    }
}

pub fn cli_asset_override() -> Option<PathBuf> {
    let mut arguments = env::args().skip(1);
    while let Some(argument) = arguments.next() {
        if let Some(path) = argument.strip_prefix("--asset=") {
            return Some(PathBuf::from(path));
        }
        if argument == "--asset" {
            return arguments.next().map(PathBuf::from);
        }
    }
    None
}

pub fn cli_body_asset_override() -> Option<PathBuf> {
    cli_named_override("--body-asset")
}

pub fn cli_clips_asset_override() -> Option<PathBuf> {
    cli_named_override("--clips-asset").or_else(cli_asset_override)
}

fn cli_named_override(name: &str) -> Option<PathBuf> {
    let mut arguments = env::args().skip(1);
    while let Some(argument) = arguments.next() {
        if let Some(path) = argument.strip_prefix(&format!("{name}=")) {
            return Some(PathBuf::from(path));
        }
        if argument == name {
            return arguments.next().map(PathBuf::from);
        }
    }
    None
}

fn parse_lfs_pointer(bytes: &[u8]) -> Option<usize> {
    let text = std::str::from_utf8(bytes).ok()?;
    if !text.starts_with("version https://git-lfs.github.com/spec/v1") {
        return None;
    }

    text.lines()
        .find_map(|line| line.strip_prefix("size "))
        .and_then(|size| size.parse().ok())
}
