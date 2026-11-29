use glam::{Vec2, Vec3, Vec4};
use winit::dpi::PhysicalPosition;

use crate::{camera::FrameContext, dab::DabBatch, terrain::Terrain};

const DAB_SPACING: f32 = 0.18;

#[derive(Clone, Copy, Debug)]
enum InputMode {
    Orbit,
    Paint,
}

pub struct PaintInput {
    mode: InputMode,
    mouse_down: bool,
    last_world_position: Option<Vec3>,
    current_stroke_start: Option<usize>,
    painted_dabs: u32,
}

impl PaintInput {
    pub fn new() -> Self {
        Self {
            mode: InputMode::Orbit,
            mouse_down: false,
            last_world_position: None,
            current_stroke_start: None,
            painted_dabs: 0,
        }
    }

    pub fn toggle_mode(&mut self) {
        self.mode = match self.mode {
            InputMode::Orbit => InputMode::Paint,
            InputMode::Paint => InputMode::Orbit,
        };
        self.mouse_down = false;
        self.last_world_position = None;
        self.current_stroke_start = None;
    }

    pub fn is_paint_mode(&self) -> bool {
        matches!(self.mode, InputMode::Paint)
    }

    pub fn mode_label(&self) -> &'static str {
        match self.mode {
            InputMode::Orbit => "orbit",
            InputMode::Paint => "paint",
        }
    }

    pub fn set_mouse_down(&mut self, mouse_down: bool) {
        self.mouse_down = mouse_down;
        if !mouse_down {
            self.last_world_position = None;
        }
    }

    pub fn begin_stroke(&mut self, dab_count: usize) {
        self.current_stroke_start = Some(dab_count);
        self.last_world_position = None;
    }

    pub fn finish_stroke(&mut self, dab_count: usize) -> Option<(usize, usize)> {
        self.last_world_position = None;
        self.current_stroke_start
            .take()
            .and_then(|start| (dab_count > start).then_some((start, dab_count)))
    }

    pub fn mouse_down(&self) -> bool {
        self.mouse_down
    }

    pub fn painted_dabs(&self) -> u32 {
        self.painted_dabs
    }

    pub fn paint_at(
        &mut self,
        cursor: PhysicalPosition<f64>,
        frame: &FrameContext,
        terrain: &Terrain,
        batch: &mut DabBatch,
    ) -> Option<(usize, usize)> {
        if !self.is_paint_mode() || !self.mouse_down {
            return None;
        }

        let world_position = cursor_to_terrain(cursor, frame, terrain)?;
        let start = batch.len();
        if let Some(previous) = self.last_world_position {
            let delta = world_position - previous;
            let distance = delta.length();
            let steps = (distance / DAB_SPACING).ceil().min(48.0) as usize;
            for step in 1..=steps {
                let t = step as f32 / steps.max(1) as f32;
                self.append_dab(previous.lerp(world_position, t), delta, terrain, batch);
            }
        } else {
            self.append_dab(world_position, Vec3::X, terrain, batch);
        }
        self.last_world_position = Some(world_position);

        (batch.len() > start).then_some((start, batch.len()))
    }

    fn append_dab(
        &mut self,
        position: Vec3,
        direction: Vec3,
        terrain: &Terrain,
        batch: &mut DabBatch,
    ) {
        let xz = Vec2::new(position.x, position.z);
        let normal = terrain.normal_at(xz);
        let terrain_position = Vec3::new(position.x, terrain.height_at(xz), position.z);
        let color = Vec3::new(0.94, 0.28 + (self.painted_dabs % 4) as f32 * 0.08, 0.08);
        let brush_cell = (self.painted_dabs % 8) as f32;
        let seed = self.painted_dabs as f32 * 0.37;
        if batch.append(
            terrain_position,
            direction,
            normal,
            Vec2::new(0.13, 0.32),
            color,
            seed,
            brush_cell,
        ) {
            self.painted_dabs += 1;
        }
    }
}

impl Default for PaintInput {
    fn default() -> Self {
        Self::new()
    }
}

fn cursor_to_terrain(
    cursor: PhysicalPosition<f64>,
    frame: &FrameContext,
    terrain: &Terrain,
) -> Option<Vec3> {
    let width = frame.viewport_width.max(1) as f32;
    let height = frame.viewport_height.max(1) as f32;
    let ndc = Vec2::new(
        cursor.x as f32 / width * 2.0 - 1.0,
        1.0 - cursor.y as f32 / height * 2.0,
    );
    let inverse = frame.camera.inverse_view_projection(frame.aspect());
    let near = inverse * Vec4::new(ndc.x, ndc.y, 0.0, 1.0);
    let far = inverse * Vec4::new(ndc.x, ndc.y, 1.0, 1.0);
    let origin = near.truncate() / near.w;
    let far_point = far.truncate() / far.w;
    let direction = (far_point - origin).normalize();
    if direction.y.abs() < 0.0001 {
        return None;
    }

    let distance = -origin.y / direction.y;
    if distance < 0.0 {
        return None;
    }
    let point = origin + direction * distance;
    if point.x.abs() > terrain.extent || point.z.abs() > terrain.extent {
        return None;
    }
    Some(point)
}
