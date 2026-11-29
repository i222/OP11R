#[derive(Clone, Copy, Debug)]
pub struct WorldConfig {
    pub terrain_extent: f32,
    pub terrain_cells: usize,
    pub path_start_z: f32,
    pub path_end_z: f32,
    pub path_width: f32,
    pub player_start_z: f32,
    pub boundary_margin: f32,
}

pub const WORLD_CONFIG: WorldConfig = WorldConfig {
    terrain_extent: 48.0,
    terrain_cells: 72,
    path_start_z: -47.0,
    path_end_z: 47.0,
    path_width: 2.4,
    player_start_z: -24.0,
    boundary_margin: 0.8,
};
