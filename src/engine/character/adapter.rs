use std::{
    f32::consts::{PI, TAU},
    path::Path,
};

use glam::{Mat4, Vec2, Vec3};

use crate::{
    engine::character::asset_probe::AssetReport,
    engine::character::{
        figure::{FigurePaint, PaintedFigure},
        motion::{AnimationFrame, AnimationInput, LocomotionAnimator},
        skin::{CharacterPose, CharacterSkin, FootLockState},
    },
    engine::contracts::figure::FigureVertex,
    engine::contracts::grid::GridVertex,
    engine::paint::{Dab, DabDynamics, DabSemantics},
    engine::physics::movement,
    engine::physics::{PLAYER_HEIGHT, PLAYER_RADIUS, PlayerSnapshot},
};

const DEBUG_RING_SEGMENTS: usize = 12;

#[derive(Clone, Debug)]
pub struct CharacterAdapter {
    source: &'static str,
    fallback_reason: String,
    mesh_vertices: Option<Vec<GridVertex>>,
    skinned_mesh: Option<CharacterSkin>,
    /// The painter, when the body has what the paint needs. While it is set, the body is drawn by the figure pass.
    figure_paint: Option<FigurePaint>,
    /// This frame's painted triangles and dabs.
    painted: PaintedFigure,
    /// This frame's dabs for the dab pass: the painted ones, then the pinned marker.
    dabs: Vec<Dab>,
    animator: LocomotionAnimator,
    input: AnimationInput,
    frame: AnimationFrame,
    pose: Option<CharacterPose>,
    foot_locks: FootLockState,
    visual_root_offset: Vec3,
    visual_heading_offset: f32,
    previous_root_clip: Option<String>,
    previous_heading_yaw: Option<f32>,
    previous_frame_label: String,
    blend_snapshot: Option<CharacterPose>,
    blend_elapsed: f32,
}

impl CharacterAdapter {
    /// Builds the character from the body and clip assets. `sun` is the world's sun the figure is
    /// lit by: the unit direction towards it.
    pub fn from_asset_reports(body: &AssetReport, clips: &AssetReport, sun: Vec3) -> Self {
        let (skinned_mesh, skin_error) = if body.status == "loaded" && clips.status == "loaded" {
            match CharacterSkin::load(Path::new(&body.source_path), Path::new(&clips.source_path)) {
                Ok(mesh) => (Some(mesh), None),
                Err(error) => (None, Some(error)),
            }
        } else {
            (None, None)
        };
        let mesh_vertices = if skinned_mesh.is_none() && body.status == "loaded" {
            load_static_mesh(Path::new(&body.source_path)).ok()
        } else {
            None
        };
        let (source, fallback_reason) = if let Some(mesh) = &skinned_mesh {
            (
                "glb-walk",
                format!(
                    "{} clip CPU skinning; physics owns world position",
                    mesh.animation_label()
                ),
            )
        } else if mesh_vertices.is_some() {
            (
                "glb-static",
                skin_error.unwrap_or_else(|| "T-pose mesh loaded; Walk is unavailable".to_owned()),
            )
        } else if body.status == "loaded" {
            (
                "placeholder",
                skin_error.unwrap_or_else(|| {
                    "GLB metadata is ready; mesh loader could not build vertices".to_owned()
                }),
            )
        } else {
            (
                "placeholder",
                format!("GLB is not hydrated ({})", body.status),
            )
        };
        let animator = skinned_mesh
            .as_ref()
            .map(|mesh| LocomotionAnimator::new(mesh.motion_metrics()))
            .unwrap_or_else(LocomotionAnimator::new_for_tests);
        let frame = animator.last_frame().clone();
        let figure_paint = skinned_mesh
            .as_ref()
            .and_then(|skin| FigurePaint::new(skin, sun));
        Self {
            source,
            fallback_reason,
            mesh_vertices,
            skinned_mesh,
            figure_paint,
            painted: PaintedFigure::default(),
            dabs: Vec::new(),
            animator,
            input: AnimationInput::default(),
            frame,
            pose: None,
            foot_locks: FootLockState::default(),
            visual_root_offset: Vec3::ZERO,
            visual_heading_offset: 0.0,
            previous_root_clip: None,
            previous_heading_yaw: None,
            previous_frame_label: String::new(),
            blend_snapshot: None,
            blend_elapsed: 0.0,
        }
    }

    pub fn source_label(&self) -> &str {
        self.source
    }

    pub fn fallback_reason(&self) -> &str {
        &self.fallback_reason
    }

    pub fn motion_summary(&self) -> String {
        let summary = self
            .skinned_mesh
            .as_ref()
            .map(CharacterSkin::motion_summary)
            .unwrap_or_else(|| "unavailable".to_owned());
        format!("{summary} state={}", self.animator.label())
    }

    pub fn marker_label(&self) -> &str {
        self.skinned_mesh
            .as_ref()
            .map(CharacterSkin::marker_label)
            .unwrap_or("-")
    }

    pub fn update(&mut self, input: AnimationInput) {
        self.input = input;
        self.frame = self.animator.update(input);
        let previous_pose = self.pose.take();
        self.pose = self.skinned_mesh.as_ref().map(|skin| {
            let pose = skin.evaluate_pose(input, &self.frame, &mut self.foot_locks);
            // Physics owns the world position and heading, so only the
            // *residual* of clip root motion accumulates: the part of the
            // clip travel the physics step did not already cover. Accumulating
            // the full clip travel double-counted it and then slid the
            // wanderer metres backwards as the offset decayed to zero.
            let heading_delta = match self.previous_heading_yaw {
                Some(previous) => (input.heading_yaw - previous + PI).rem_euclid(TAU) - PI,
                None => 0.0,
            };
            self.previous_heading_yaw = Some(input.heading_yaw);
            if let Some(request) = &self.frame.root_motion {
                if self.previous_root_clip.as_deref() != Some(request.clip.as_str()) {
                    self.visual_root_offset = Vec3::ZERO;
                }
                self.previous_root_clip = Some(request.clip.clone());
                let clip_step = glam::Mat4::from_rotation_y(input.heading_yaw)
                    .transform_vector3(pose.root_motion);
                self.visual_root_offset += clip_step - input.velocity * input.dt;
                self.visual_heading_offset += pose.root_yaw - heading_delta;
            } else {
                self.previous_root_clip = None;
                self.visual_root_offset = self
                    .visual_root_offset
                    .lerp(Vec3::ZERO, (input.dt * 8.0).clamp(0.0, 1.0));
                self.visual_heading_offset *= 1.0 - (input.dt * 8.0).clamp(0.0, 1.0);
            }
            // Crossfade from a snapshot taken at the transition. A new label
            // arriving mid-blend does not restart the ramp: locomotion labels
            // can flip every frame when the speed hovers on a band boundary,
            // and restarting would re-anchor the pose to itself and freeze it.
            if self.previous_frame_label != self.frame.label {
                self.previous_frame_label = self.frame.label.clone();
                if self.blend_snapshot.is_none() {
                    self.blend_snapshot = previous_pose.clone();
                    self.blend_elapsed = 0.0;
                }
            }
            self.blend_elapsed += input.dt.max(0.0);
            let amount = match (&self.blend_snapshot, self.frame.blend_seconds) {
                (Some(_), seconds) if seconds > 0.0 => {
                    (self.blend_elapsed / seconds).clamp(0.0, 1.0)
                }
                _ => 1.0,
            };
            if amount >= 1.0 {
                self.blend_snapshot = None;
            }
            self.blend_snapshot
                .as_ref()
                .map(|snapshot| pose.blend_from(snapshot, amount))
                .unwrap_or(pose)
        });
    }

    /// Paints the wanderer for this frame, as seen from `camera`, standing on the ground `ground` gives the height of.
    /// The triangles and dabs are then read with `painted_vertices` and `character_dabs`.
    pub fn paint(&mut self, camera: Vec3, ground: &dyn Fn(Vec2) -> f32) {
        let input = self.visual_input();
        self.painted.vertices.clear();
        self.painted.dabs.clear();
        if let (Some(paint), Some(skin), Some(pose)) = (
            self.figure_paint.as_mut(),
            self.skinned_mesh.as_ref(),
            self.pose.as_ref(),
        ) {
            paint.update(skin, pose, input, camera, ground, &mut self.painted);
        }
        let marker = self.pinned_dab();
        self.dabs.clear();
        self.dabs.extend_from_slice(&self.painted.dabs);
        self.dabs.extend(marker);
    }

    /// This frame's painted triangles for the figure pass and its cast shadow.
    pub fn painted_vertices(&self) -> &[FigureVertex] {
        &self.painted.vertices
    }

    /// This frame's dabs for the dab pass: the painted ones, then the pinned marker.
    pub fn character_dabs(&self) -> &[Dab] {
        &self.dabs
    }

    pub fn pinned_dab(&self) -> Option<Dab> {
        let skinned_mesh = self.skinned_mesh.as_ref()?;
        let pose = self.pose.as_ref()?;
        let position = skinned_mesh.marker_position_for_pose(pose, self.visual_input());
        let forward = movement::forward_xz(self.input.heading_yaw);
        let direction = Vec3::new(forward.x, 0.0, forward.y);
        Some(Dab {
            position,
            direction: if direction.length_squared() > 0.001 {
                direction
            } else {
                Vec3::Z
            },
            size: glam::Vec2::new(0.09, 0.22),
            color: Vec3::new(0.98, 0.72, 0.08),
            secondary_color: Vec3::new(0.95, 0.20, 0.04),
            seed: 17.0,
            brush_cell: 3.0,
            normal: Vec3::Y,
            height: 0.018,
            semantics: DabSemantics::surface_laid()
                .with_screen_bounds(glam::Vec2::new(3.0, 6.0), glam::Vec2::new(120.0, 300.0)),
            dynamics: DabDynamics::stationary(),
        })
    }

    pub fn animation_state(&self) -> &str {
        if self.skinned_mesh.is_none() {
            return self.source;
        }
        self.animator.label()
    }

    /// The debug geometry for the world pass: the raw body in its pose and the ground ring. Once the figure is painted
    /// the body is drawn by the figure pass instead, so only the ring is left here.
    pub fn debug_vertices(&self) -> Vec<GridVertex> {
        let snapshot = self.snapshot();
        if let (Some(skinned_mesh), Some(pose)) = (&self.skinned_mesh, &self.pose) {
            let mut vertices = if self.figure_paint.is_some() {
                Vec::with_capacity(DEBUG_RING_SEGMENTS * 6)
            } else {
                skinned_mesh.mesh_vertices_for_pose(pose, self.visual_input())
            };
            push_player_ring(&mut vertices, snapshot);
            return vertices;
        }
        if let Some(mesh_vertices) = &self.mesh_vertices {
            return static_mesh_vertices(mesh_vertices, snapshot);
        }
        placeholder_vertices(snapshot)
    }

    pub fn animation_frame(&self) -> &AnimationFrame {
        &self.frame
    }

    pub fn pose(&self) -> Option<&CharacterPose> {
        self.pose.as_ref()
    }

    pub fn root_motion_label(&self) -> String {
        self.pose
            .as_ref()
            .map(|pose| {
                format!(
                    "delta=({:.3},{:.3},{:.3}) yaw={:.3} visual=({:.3},{:.3},{:.3})",
                    pose.root_motion.x,
                    pose.root_motion.y,
                    pose.root_motion.z,
                    pose.root_yaw,
                    self.visual_root_offset.x,
                    self.visual_root_offset.y,
                    self.visual_root_offset.z
                )
            })
            .unwrap_or_else(|| "unavailable".to_owned())
    }

    fn visual_input(&self) -> AnimationInput {
        let mut input = self.input;
        input.ground_point += self.visual_root_offset;
        input.heading_yaw += self.visual_heading_offset;
        input
    }

    fn snapshot(&self) -> PlayerSnapshot {
        PlayerSnapshot {
            position: self.input.ground_point + Vec3::Y * (PLAYER_HEIGHT * 0.5),
            velocity: self.input.velocity,
            speed: self.input.speed,
            heading_yaw: self.input.heading_yaw,
            ground_point: self.input.ground_point,
            ray_length: PLAYER_HEIGHT * 0.5,
            grounded: self.input.grounded,
            sprinting: self.input.sprinting,
            backward: self
                .input
                .intent_yaw
                .is_some_and(|yaw| (yaw - self.input.heading_yaw).cos() < 0.0),
            fixed_steps: self.input.fixed_steps,
        }
    }
}

fn load_static_mesh(path: &Path) -> Result<Vec<GridVertex>, String> {
    let (document, buffers, _) =
        gltf::import(path).map_err(|error| format!("GLB import failed: {error}"))?;
    let mut raw_vertices = Vec::new();

    for (mesh_index, node) in document
        .nodes()
        .filter(|node| node.mesh().is_some())
        .enumerate()
    {
        let mesh = node.mesh().expect("filtered node has a mesh");
        let node_transform = Mat4::from_cols_array_2d(&node.transform().matrix());
        for (primitive_index, primitive) in mesh.primitives().enumerate() {
            let reader =
                primitive.reader(|buffer| buffers.get(buffer.index()).map(|data| data.as_ref()));
            let positions = reader
                .read_positions()
                .ok_or_else(|| format!("mesh {mesh_index} has no positions"))?
                .map(Vec3::from)
                .collect::<Vec<_>>();
            let indices = reader
                .read_indices()
                .map(|indices| indices.into_u32().collect::<Vec<_>>())
                .unwrap_or_else(|| (0..positions.len() as u32).collect());
            let color = material_color(primitive.material().name(), mesh_index, primitive_index);

            for index in indices {
                let position = positions
                    .get(index as usize)
                    .ok_or_else(|| format!("mesh {mesh_index} has an invalid index"))?;
                raw_vertices.push((node_transform.transform_point3(*position), color));
            }
        }
    }

    if raw_vertices.is_empty() {
        return Err("GLB contains no renderable mesh vertices".to_owned());
    }

    let mut min = Vec3::splat(f32::INFINITY);
    let mut max = Vec3::splat(f32::NEG_INFINITY);
    for (position, _) in &raw_vertices {
        min = min.min(*position);
        max = max.max(*position);
    }
    let scale = PLAYER_HEIGHT / (max.y - min.y).max(0.001);
    let origin = Vec3::new((min.x + max.x) * 0.5, min.y, (min.z + max.z) * 0.5);

    Ok(raw_vertices
        .into_iter()
        .map(|(position, color)| GridVertex::new(((position - origin) * scale).to_array(), color))
        .collect())
}

fn material_color(name: Option<&str>, mesh_index: usize, primitive_index: usize) -> [f32; 3] {
    let name = name.unwrap_or_default().to_ascii_lowercase();
    if name.contains("shoe") || name.contains("boot") {
        return [0.30, 0.14, 0.07];
    }
    if name.contains("casual") || name.contains("cloak") || name.contains("shirt") {
        return [0.10, 0.28, 0.62];
    }
    if name.contains("hat") {
        return [0.78, 0.48, 0.18];
    }
    if name.contains("hair") {
        return [0.20, 0.10, 0.055];
    }
    if name.contains("skin") || name.contains("body") {
        return [0.82, 0.52, 0.34];
    }

    [
        [0.10, 0.28, 0.62],
        [0.78, 0.48, 0.18],
        [0.82, 0.52, 0.34],
        [0.30, 0.14, 0.07],
    ][(mesh_index + primitive_index) % 4]
}

fn static_mesh_vertices(mesh_vertices: &[GridVertex], snapshot: PlayerSnapshot) -> Vec<GridVertex> {
    let yaw = snapshot.heading_yaw;
    let rotation = Mat4::from_rotation_y(yaw);
    let origin = Vec3::new(
        snapshot.position.x,
        snapshot.position.y - PLAYER_HEIGHT * 0.5,
        snapshot.position.z,
    );
    let mut vertices = Vec::with_capacity(mesh_vertices.len() + DEBUG_RING_SEGMENTS * 6);
    for vertex in mesh_vertices {
        let position = origin + rotation.transform_point3(Vec3::from_array(vertex.position));
        vertices.push(GridVertex::new(position.to_array(), vertex.color));
    }
    push_ring(
        &mut vertices,
        Vec3::new(
            snapshot.ground_point.x,
            snapshot.ground_point.y + 0.018,
            snapshot.ground_point.z,
        ),
        0.42,
        0.035,
        if snapshot.grounded {
            [0.22, 0.92, 0.35]
        } else {
            [0.95, 0.24, 0.10]
        },
    );
    vertices
}

fn push_player_ring(vertices: &mut Vec<GridVertex>, snapshot: PlayerSnapshot) {
    push_ring(
        vertices,
        Vec3::new(
            snapshot.ground_point.x,
            snapshot.ground_point.y + 0.018,
            snapshot.ground_point.z,
        ),
        0.42,
        0.035,
        if snapshot.grounded {
            [0.22, 0.92, 0.35]
        } else {
            [0.95, 0.24, 0.10]
        },
    );
}

fn placeholder_vertices(snapshot: PlayerSnapshot) -> Vec<GridVertex> {
    let mut vertices = Vec::with_capacity(456);
    push_capsule(
        &mut vertices,
        snapshot.position,
        PLAYER_RADIUS,
        PLAYER_HEIGHT * 0.5 - PLAYER_RADIUS,
        [0.22, 0.72, 0.86],
    );

    let foot_y = snapshot.position.y - PLAYER_HEIGHT * 0.5;
    let ground_y = snapshot.ground_point.y + 0.018;
    let ray_length = (foot_y - ground_y).max(0.02);
    let debug_color = if snapshot.grounded {
        [0.22, 0.92, 0.35]
    } else {
        [0.95, 0.24, 0.10]
    };
    push_box_centered(
        &mut vertices,
        Vec3::new(
            snapshot.position.x,
            ground_y + ray_length * 0.5,
            snapshot.position.z,
        ),
        Vec3::new(0.025, ray_length * 0.5, 0.025),
        debug_color,
    );
    push_ring(
        &mut vertices,
        Vec3::new(snapshot.ground_point.x, ground_y, snapshot.ground_point.z),
        0.42,
        0.035,
        debug_color,
    );
    vertices
}

fn push_capsule(
    vertices: &mut Vec<GridVertex>,
    center: Vec3,
    radius: f32,
    half_segment: f32,
    color: [f32; 3],
) {
    let diagonal_radius = PLAYER_RADIUS * 0.707;
    let rings = [
        (-half_segment - PLAYER_RADIUS, 0.0),
        (-half_segment - diagonal_radius, diagonal_radius),
        (-half_segment, radius),
        (half_segment, radius),
        (half_segment + diagonal_radius, diagonal_radius),
        (half_segment + PLAYER_RADIUS, 0.0),
    ];
    for pair in rings.windows(2) {
        let (y0, radius0) = pair[0];
        let (y1, radius1) = pair[1];
        for segment in 0..DEBUG_RING_SEGMENTS {
            let a0 = segment as f32 / DEBUG_RING_SEGMENTS as f32 * TAU;
            let a1 = (segment + 1) as f32 / DEBUG_RING_SEGMENTS as f32 * TAU;
            let p0 = capsule_point(center, y0, radius0, a0);
            let p1 = capsule_point(center, y0, radius0, a1);
            let p2 = capsule_point(center, y1, radius1, a1);
            let p3 = capsule_point(center, y1, radius1, a0);
            push_quad(vertices, p0, p1, p2, p3, color);
        }
    }
}

fn capsule_point(center: Vec3, y: f32, radius: f32, angle: f32) -> [f32; 3] {
    [
        center.x + radius * angle.cos(),
        center.y + y,
        center.z + radius * angle.sin(),
    ]
}

fn push_ring(
    vertices: &mut Vec<GridVertex>,
    center: Vec3,
    radius: f32,
    width: f32,
    color: [f32; 3],
) {
    for segment in 0..DEBUG_RING_SEGMENTS {
        let a0 = segment as f32 / DEBUG_RING_SEGMENTS as f32 * TAU;
        let a1 = (segment + 1) as f32 / DEBUG_RING_SEGMENTS as f32 * TAU;
        let outer0 = [
            center.x + radius * a0.cos(),
            center.y,
            center.z + radius * a0.sin(),
        ];
        let outer1 = [
            center.x + radius * a1.cos(),
            center.y,
            center.z + radius * a1.sin(),
        ];
        let inner1 = [
            center.x + (radius - width) * a1.cos(),
            center.y,
            center.z + (radius - width) * a1.sin(),
        ];
        let inner0 = [
            center.x + (radius - width) * a0.cos(),
            center.y,
            center.z + (radius - width) * a0.sin(),
        ];
        push_quad(vertices, outer0, outer1, inner1, inner0, color);
    }
}

fn push_box_centered(
    vertices: &mut Vec<GridVertex>,
    center: Vec3,
    half_size: Vec3,
    color: [f32; 3],
) {
    let min = [
        center.x - half_size.x,
        center.y - half_size.y,
        center.z - half_size.z,
    ];
    let max = [
        center.x + half_size.x,
        center.y + half_size.y,
        center.z + half_size.z,
    ];
    push_quad(
        vertices,
        [min[0], min[1], min[2]],
        [max[0], min[1], min[2]],
        [max[0], max[1], min[2]],
        [min[0], max[1], min[2]],
        color,
    );
    push_quad(
        vertices,
        [max[0], min[1], max[2]],
        [min[0], min[1], max[2]],
        [min[0], max[1], max[2]],
        [max[0], max[1], max[2]],
        color,
    );
    push_quad(
        vertices,
        [min[0], min[1], max[2]],
        [min[0], min[1], min[2]],
        [min[0], max[1], min[2]],
        [min[0], max[1], max[2]],
        color,
    );
    push_quad(
        vertices,
        [max[0], min[1], min[2]],
        [max[0], min[1], max[2]],
        [max[0], max[1], max[2]],
        [max[0], max[1], min[2]],
        color,
    );
}

fn push_quad(
    vertices: &mut Vec<GridVertex>,
    a: [f32; 3],
    b: [f32; 3],
    c: [f32; 3],
    d: [f32; 3],
    color: [f32; 3],
) {
    vertices.extend_from_slice(&[
        GridVertex::new(a, color),
        GridVertex::new(b, color),
        GridVertex::new(c, color),
        GridVertex::new(a, color),
        GridVertex::new(c, color),
        GridVertex::new(d, color),
    ]);
}

#[cfg(test)]
mod tests {
    use glam::vec3;

    use super::CharacterAdapter;
    use crate::engine::character::{asset_probe::AssetReport, motion::AnimationInput};

    #[test]
    fn root_motion_residual_does_not_slide_the_wanderer_backwards() {
        let body = AssetReport::load_default(None);
        let clips = AssetReport::load_clips(None);
        let sun = vec3(-0.44, 0.5, -0.75).normalize();
        let mut adapter = CharacterAdapter::from_asset_reports(&body, &clips, sun);
        let dt = 1.0 / 60.0;
        let mut ground_z = 0.0_f32;
        let mut max_offset = 0.0_f32;
        // Walk forward, release, stop, then stand: the visual root offset
        // must stay a small residual, never the metres of clip travel that
        // used to slide him backwards as it decayed to zero.
        for frame in 0..360 {
            let speed = if frame < 30 {
                0.0
            } else if frame < 120 {
                1.45
            } else if frame < 180 {
                1.45 * (1.0 - (frame - 120) as f32 / 60.0)
            } else {
                0.0
            };
            let moving = speed > 0.0;
            let input = AnimationInput {
                dt,
                speed,
                velocity: vec3(0.0, 0.0, speed),
                walking: moving,
                intent_magnitude: if (30..120).contains(&frame) { 1.0 } else { 0.0 },
                intent_yaw: (30..120).contains(&frame).then_some(0.0),
                ground_point: vec3(0.0, 0.0, ground_z),
                ..AnimationInput::default()
            };
            ground_z += speed * dt;
            adapter.update(input);
            max_offset = max_offset.max(adapter.visual_root_offset.length());
        }
        assert!(
            max_offset < 0.75,
            "visual root offset reached {max_offset:.3} m"
        );
        assert!(
            adapter.visual_root_offset.length() < 0.05,
            "visual root offset settled at {:.3} m",
            adapter.visual_root_offset.length()
        );
    }
}
