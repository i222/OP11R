use crate::{grid::GridVertex, terrain::Terrain, tree, world_config::WORLD_CONFIG};

pub const PLAYER_START_Z: f32 = WORLD_CONFIG.player_start_z;

pub struct WorldSlice {
    vertices: Vec<GridVertex>,
}

impl WorldSlice {
    pub fn new(terrain: &Terrain) -> Self {
        let mut slice = Self {
            vertices: Vec::with_capacity(500),
        };
        slice.vertices.extend(tree::vertices(terrain));
        slice
    }

    pub fn vertices(&self) -> &[GridVertex] {
        &self.vertices
    }
}

pub fn path_center_x(z: f32) -> f32 {
    -2.0 + (z * 0.16).sin() * 1.1
}
