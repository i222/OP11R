use std::{f32::consts::TAU, path::Path};

use glam::{Mat4, Vec3};

use crate::{
    engine::character::asset_probe::AssetReport,
    engine::character::skin::CharacterSkin,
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
}

impl CharacterAdapter {
    pub fn from_asset_reports(body: &AssetReport, clips: &AssetReport) -> Self {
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
        Self {
            source,
            fallback_reason,
            mesh_vertices,
            skinned_mesh,
        }
    }

    pub fn source_label(&self) -> &str {
        self.source
    }

    pub fn fallback_reason(&self) -> &str {
        &self.fallback_reason
    }

    pub fn motion_summary(&self) -> String {
        self.skinned_mesh
            .as_ref()
            .map(CharacterSkin::motion_summary)
            .unwrap_or_else(|| "unavailable".to_owned())
    }

    pub fn marker_label(&self) -> &str {
        self.skinned_mesh
            .as_ref()
            .map(CharacterSkin::marker_label)
            .unwrap_or("-")
    }

    pub fn pinned_dab(&self, snapshot: PlayerSnapshot, animation_distance: f32) -> Option<Dab> {
        let skinned_mesh = self.skinned_mesh.as_ref()?;
        let running = snapshot.sprinting && horizontal_speed(snapshot) > 0.05;
        let position = skinned_mesh.marker_position(snapshot, animation_distance, running);
        let forward = movement::forward_xz(snapshot.heading_yaw);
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

    pub fn animation_state(&self, snapshot: PlayerSnapshot) -> &'static str {
        if self.skinned_mesh.is_none() {
            return self.source;
        }
        if horizontal_speed(snapshot) > 0.05 {
            if snapshot.backward {
                if snapshot.sprinting {
                    "backward-fallback-run"
                } else {
                    "backward-fallback-walk"
                }
            } else if snapshot.sprinting {
                "run"
            } else {
                "walk"
            }
        } else {
            "idle"
        }
    }

    pub fn debug_vertices(
        &self,
        snapshot: PlayerSnapshot,
        animation_distance: f32,
    ) -> Vec<GridVertex> {
        if let Some(skinned_mesh) = &self.skinned_mesh {
            let running = snapshot.sprinting && horizontal_speed(snapshot) > 0.05;
            let mut vertices = skinned_mesh.mesh_vertices(snapshot, animation_distance, running);
            push_player_ring(&mut vertices, snapshot);
            return vertices;
        }
        if let Some(mesh_vertices) = &self.mesh_vertices {
            return static_mesh_vertices(mesh_vertices, snapshot);
        }
        placeholder_vertices(snapshot)
    }
}

fn horizontal_speed(snapshot: PlayerSnapshot) -> f32 {
    Vec3::new(snapshot.velocity.x, 0.0, snapshot.velocity.z).length()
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
