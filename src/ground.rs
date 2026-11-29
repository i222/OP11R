use glam::{Vec2, Vec3};

use crate::{grid::GridVertex, terrain::Terrain};

const LEVEL_COUNT: usize = 4;
const CELLS_RADIUS: f32 = 4.0;
const RING_COLORS: [[f32; 3]; LEVEL_COUNT] = [
    [0.30, 0.95, 0.45],
    [0.35, 0.80, 1.00],
    [1.00, 0.78, 0.25],
    [1.00, 0.35, 0.30],
];

pub struct GroundRings {
    vertices: Vec<GridVertex>,
    origin_cell: [i32; 2],
}

impl GroundRings {
    pub fn new(terrain: &Terrain, camera_position: Vec3) -> Self {
        let mut rings = Self {
            vertices: Vec::with_capacity(LEVEL_COUNT * 8),
            origin_cell: [i32::MIN, i32::MIN],
        };
        rings.rebuild(terrain, camera_position);
        rings
    }

    pub fn update(&mut self, terrain: &Terrain, camera_position: Vec3) -> bool {
        let origin_cell = [
            camera_position.x.floor() as i32,
            camera_position.z.floor() as i32,
        ];
        if origin_cell == self.origin_cell {
            return false;
        }

        self.rebuild(terrain, camera_position);
        true
    }

    pub fn vertices(&self) -> &[GridVertex] {
        &self.vertices
    }

    pub fn origin_cell(&self) -> [i32; 2] {
        self.origin_cell
    }

    fn rebuild(&mut self, terrain: &Terrain, camera_position: Vec3) {
        self.origin_cell = [
            camera_position.x.floor() as i32,
            camera_position.z.floor() as i32,
        ];
        self.vertices.clear();

        for level in 0..LEVEL_COUNT {
            let cell_size = 2.0_f32.powi(level as i32);
            let center_x = (camera_position.x / cell_size).floor() * cell_size + cell_size * 0.5;
            let center_z = (camera_position.z / cell_size).floor() * cell_size + cell_size * 0.5;
            let extent = cell_size * CELLS_RADIUS;
            let min_x = center_x - extent;
            let max_x = center_x + extent;
            let min_z = center_z - extent;
            let max_z = center_z + extent;
            let color = RING_COLORS[level];

            self.push_segment(terrain, [min_x, min_z], [max_x, min_z], color);
            self.push_segment(terrain, [max_x, min_z], [max_x, max_z], color);
            self.push_segment(terrain, [max_x, max_z], [min_x, max_z], color);
            self.push_segment(terrain, [min_x, max_z], [min_x, min_z], color);
        }
    }

    fn push_segment(&mut self, terrain: &Terrain, start: [f32; 2], end: [f32; 2], color: [f32; 3]) {
        let start_y = terrain.height_at(Vec2::new(start[0], start[1])) + 0.025;
        let end_y = terrain.height_at(Vec2::new(end[0], end[1])) + 0.025;
        self.vertices
            .push(GridVertex::new([start[0], start_y, start[1]], color));
        self.vertices
            .push(GridVertex::new([end[0], end_y, end[1]], color));
    }
}
