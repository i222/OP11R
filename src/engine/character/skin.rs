use std::{collections::HashMap, path::Path};

use glam::{Mat4, Vec3};

use crate::{
    engine::character::animation::{AnimationClip, LocalTransform},
    engine::contracts::grid::GridVertex,
    engine::physics::{FIXED_DT, PLAYER_HEIGHT, PlayerSnapshot},
};

#[derive(Clone, Debug)]
struct SkinVertex {
    position: Vec3,
    joints: [usize; 4],
    weights: [f32; 4],
    color: [f32; 3],
    mesh_transform: Mat4,
}

#[derive(Clone, Debug)]
struct Joint {
    name: String,
    parent: Option<usize>,
    bind_local: LocalTransform,
    inverse_bind: Mat4,
}

#[derive(Clone, Debug)]
pub struct CharacterSkin {
    vertices: Vec<SkinVertex>,
    joints: Vec<Joint>,
    idle_animation: AnimationClip,
    walk_animation: AnimationClip,
    run_animation: AnimationClip,
    origin: Vec3,
    scale: f32,
    walk_stride_length: f32,
    run_stride_length: f32,
    marker_joint: usize,
    marker_label: String,
}

impl CharacterSkin {
    pub fn load(body_path: &Path, clips_path: &Path) -> Result<Self, String> {
        let (document, buffers, _) =
            gltf::import(body_path).map_err(|error| format!("body import failed: {error}"))?;
        let skin = document
            .skins()
            .next()
            .ok_or_else(|| "body GLB contains no skin".to_owned())?;
        let joint_nodes = skin.joints().collect::<Vec<_>>();
        let joint_indices = joint_nodes
            .iter()
            .enumerate()
            .map(|(index, node)| (node.index(), index))
            .collect::<HashMap<_, _>>();
        let parent_nodes = node_parents(&document);

        let inverse_binds = skin
            .reader(|buffer| buffers.get(buffer.index()).map(|data| data.as_ref()))
            .read_inverse_bind_matrices()
            .map(|matrices| {
                matrices
                    .map(|matrix| Mat4::from_cols_array_2d(&matrix))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();

        let joints = joint_nodes
            .iter()
            .enumerate()
            .map(|(index, node)| {
                let (translation, rotation, scale) = node.transform().decomposed();
                let parent = parent_nodes[node.index()]
                    .and_then(|node_index| joint_indices.get(&node_index).copied());
                Joint {
                    name: node
                        .name()
                        .map(str::to_owned)
                        .unwrap_or_else(|| format!("joint-{index}")),
                    parent,
                    bind_local: LocalTransform {
                        translation: Vec3::from(translation),
                        rotation: glam::Quat::from_xyzw(
                            rotation[0],
                            rotation[1],
                            rotation[2],
                            rotation[3],
                        )
                        .normalize(),
                        scale: Vec3::from(scale),
                    },
                    inverse_bind: inverse_binds.get(index).copied().unwrap_or(Mat4::IDENTITY),
                }
            })
            .collect::<Vec<_>>();
        let joint_names = joints
            .iter()
            .map(|joint| joint.name.clone())
            .collect::<Vec<_>>();
        let marker_joint = marker_joint_index(&joint_names);
        let marker_label = joint_names
            .get(marker_joint)
            .cloned()
            .unwrap_or_else(|| "joint-0".to_owned());
        let idle_animation = AnimationClip::load_idle(clips_path, &joint_names)?;
        let walk_animation = AnimationClip::load_walk(clips_path, &joint_names)?;
        let run_animation = AnimationClip::load_run(clips_path, &joint_names)?;
        let vertices = load_vertices(&document, &buffers)?;
        if vertices.is_empty() {
            return Err("body GLB contains no renderable skinned vertices".to_owned());
        }

        let mut character = Self {
            vertices,
            joints,
            idle_animation,
            walk_animation,
            run_animation,
            origin: Vec3::ZERO,
            scale: 1.0,
            walk_stride_length: 1.0,
            run_stride_length: 1.0,
            marker_joint,
            marker_label,
        };
        character.normalize_bind_pose();
        Ok(character)
    }

    pub fn animation_label(&self) -> String {
        format!(
            "{} + {}",
            self.walk_animation.label(),
            self.run_animation.label()
        )
    }

    pub fn marker_label(&self) -> &str {
        &self.marker_label
    }

    pub fn motion_summary(&self) -> String {
        format!(
            "walk={:.3}s/{:.3}m run={:.3}s/{:.3}m",
            self.walk_animation.duration(),
            self.walk_stride_length,
            self.run_animation.duration(),
            self.run_stride_length
        )
    }

    pub fn mesh_vertices(
        &self,
        snapshot: PlayerSnapshot,
        animation_distance: f32,
        running: bool,
    ) -> Vec<GridVertex> {
        let joint_matrices = if running {
            self.sample_joint_matrices(
                &self.run_animation,
                self.run_stride_length,
                animation_distance,
            )
        } else if horizontal_speed(snapshot) > 0.05 {
            self.sample_joint_matrices(
                &self.walk_animation,
                self.walk_stride_length,
                animation_distance,
            )
        } else {
            self.sample_joint_matrices_at_time(&self.idle_animation, self.idle_time(snapshot))
        };
        let yaw = snapshot.heading_yaw;
        let rotation = Mat4::from_rotation_y(yaw);
        let origin = Vec3::new(
            snapshot.position.x,
            snapshot.position.y - PLAYER_HEIGHT * 0.5,
            snapshot.position.z,
        );

        self.vertices
            .iter()
            .map(|vertex| {
                let skinned = self.skin_position(vertex, &joint_matrices);
                let local = (skinned - self.origin) * self.scale;
                let position = origin + rotation.transform_point3(local);
                GridVertex::new(position.to_array(), vertex.color)
            })
            .collect()
    }

    pub fn marker_position(
        &self,
        snapshot: PlayerSnapshot,
        animation_distance: f32,
        running: bool,
    ) -> Vec3 {
        let walking = horizontal_speed(snapshot) > 0.05;
        let globals = if running {
            self.sample_pose_globals(
                &self.run_animation,
                self.run_stride_length,
                animation_distance,
            )
        } else if walking {
            self.sample_pose_globals(
                &self.walk_animation,
                self.walk_stride_length,
                animation_distance,
            )
        } else {
            self.sample_pose_globals_at_time(&self.idle_animation, self.idle_time(snapshot))
        };
        let local =
            (globals[self.marker_joint].transform_point3(Vec3::ZERO) - self.origin) * self.scale;
        let yaw = snapshot.heading_yaw;
        let origin = Vec3::new(
            snapshot.position.x,
            snapshot.position.y - PLAYER_HEIGHT * 0.5,
            snapshot.position.z,
        );
        origin + Mat4::from_rotation_y(yaw).transform_point3(local)
    }

    fn normalize_bind_pose(&mut self) {
        let joint_matrices = self.bind_joint_matrices();
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = Vec3::splat(f32::NEG_INFINITY);
        for vertex in &self.vertices {
            let position = self.skin_position(vertex, &joint_matrices);
            min = min.min(position);
            max = max.max(position);
        }
        self.origin = Vec3::new((min.x + max.x) * 0.5, min.y, (min.z + max.z) * 0.5);
        self.scale = PLAYER_HEIGHT / (max.y - min.y).max(0.001);
        self.walk_stride_length = calibrated_stride(self.walk_animation.root_stride() * self.scale);
        self.run_stride_length = calibrated_stride(self.run_animation.root_stride() * self.scale);
    }

    fn idle_time(&self, snapshot: PlayerSnapshot) -> f32 {
        (snapshot.fixed_steps as f32 * FIXED_DT).rem_euclid(self.idle_animation.duration())
    }

    fn bind_joint_matrices(&self) -> Vec<Mat4> {
        let locals = self
            .joints
            .iter()
            .map(|joint| joint.bind_local.matrix())
            .collect::<Vec<_>>();
        self.global_joint_matrices(&locals)
    }

    fn sample_joint_matrices(
        &self,
        animation: &AnimationClip,
        stride_length: f32,
        animation_distance: f32,
    ) -> Vec<Mat4> {
        let time = animation.time_for_distance(animation_distance, stride_length);
        self.sample_joint_matrices_at_time(animation, time)
    }

    fn sample_joint_matrices_at_time(&self, animation: &AnimationClip, time: f32) -> Vec<Mat4> {
        let locals = self
            .joints
            .iter()
            .enumerate()
            .map(|(index, joint)| animation.sample(index, joint.bind_local, time).matrix())
            .collect::<Vec<_>>();
        self.global_joint_matrices(&locals)
    }

    fn sample_pose_globals(
        &self,
        animation: &AnimationClip,
        stride_length: f32,
        animation_distance: f32,
    ) -> Vec<Mat4> {
        let time = animation.time_for_distance(animation_distance, stride_length);
        self.sample_pose_globals_at_time(animation, time)
    }

    fn sample_pose_globals_at_time(&self, animation: &AnimationClip, time: f32) -> Vec<Mat4> {
        let locals = self
            .joints
            .iter()
            .enumerate()
            .map(|(index, joint)| animation.sample(index, joint.bind_local, time).matrix())
            .collect::<Vec<_>>();
        self.global_pose_matrices(&locals)
    }

    fn global_joint_matrices(&self, locals: &[Mat4]) -> Vec<Mat4> {
        self.global_pose_matrices(locals)
            .into_iter()
            .enumerate()
            .map(|(index, global)| global * self.joints[index].inverse_bind)
            .collect()
    }

    fn global_pose_matrices(&self, locals: &[Mat4]) -> Vec<Mat4> {
        let mut globals = vec![Mat4::IDENTITY; self.joints.len()];
        let mut states = vec![0_u8; self.joints.len()];
        for index in 0..self.joints.len() {
            self.visit_joint(index, locals, &mut globals, &mut states);
        }
        globals
    }

    fn visit_joint(&self, index: usize, locals: &[Mat4], globals: &mut [Mat4], states: &mut [u8]) {
        if states[index] == 2 {
            return;
        }
        if states[index] == 1 {
            globals[index] = locals[index];
            states[index] = 2;
            return;
        }
        states[index] = 1;
        globals[index] = if let Some(parent) = self.joints[index].parent {
            self.visit_joint(parent, locals, globals, states);
            globals[parent] * locals[index]
        } else {
            locals[index]
        };
        states[index] = 2;
    }

    fn skin_position(&self, vertex: &SkinVertex, joint_matrices: &[Mat4]) -> Vec3 {
        let mut position = Vec3::ZERO;
        let mut total_weight = 0.0;
        for slot in 0..4 {
            let weight = vertex.weights[slot];
            let Some(matrix) = joint_matrices.get(vertex.joints[slot]) else {
                continue;
            };
            if weight <= 0.0 {
                continue;
            }
            position += matrix.transform_point3(vertex.position) * weight;
            total_weight += weight;
        }
        if total_weight > 0.001 {
            position /= total_weight;
        } else {
            position = vertex.position;
        }
        vertex.mesh_transform.transform_point3(position)
    }
}

fn horizontal_speed(snapshot: PlayerSnapshot) -> f32 {
    Vec3::new(snapshot.velocity.x, 0.0, snapshot.velocity.z).length()
}

fn calibrated_stride(measured_stride: f32) -> f32 {
    if (PLAYER_HEIGHT * 0.25..=PLAYER_HEIGHT * 2.0).contains(&measured_stride) {
        measured_stride
    } else {
        PLAYER_HEIGHT * 0.72
    }
}

fn marker_joint_index(names: &[String]) -> usize {
    names
        .iter()
        .position(|name| {
            let name = name.to_ascii_lowercase();
            name.contains("lefthand")
                || name.contains("left_hand")
                || name.contains("leftwrist")
                || name.contains("left_wrist")
        })
        .or_else(|| {
            names.iter().position(|name| {
                let name = name.to_ascii_lowercase();
                name.contains("hand") || name.contains("wrist")
            })
        })
        .unwrap_or(0)
}

fn load_vertices(
    document: &gltf::Document,
    buffers: &[gltf::buffer::Data],
) -> Result<Vec<SkinVertex>, String> {
    let mut vertices = Vec::new();
    for (mesh_index, node) in document
        .nodes()
        .filter(|node| node.mesh().is_some())
        .enumerate()
    {
        let mesh = node.mesh().expect("filtered node has a mesh");
        let mesh_transform = Mat4::from_cols_array_2d(&node.transform().matrix());
        for (primitive_index, primitive) in mesh.primitives().enumerate() {
            let reader =
                primitive.reader(|buffer| buffers.get(buffer.index()).map(|data| data.as_ref()));
            let positions = reader
                .read_positions()
                .ok_or_else(|| format!("mesh {mesh_index} has no positions"))?
                .map(Vec3::from)
                .collect::<Vec<_>>();
            let joint_values = reader
                .read_joints(0)
                .map(|values| values.into_u16().collect::<Vec<_>>())
                .unwrap_or_else(|| vec![[0; 4]; positions.len()]);
            let weights = reader
                .read_weights(0)
                .map(|values| values.into_f32().collect::<Vec<_>>())
                .unwrap_or_else(|| vec![[1.0, 0.0, 0.0, 0.0]; positions.len()]);
            let indices = reader
                .read_indices()
                .map(|indices| indices.into_u32().collect::<Vec<_>>())
                .unwrap_or_else(|| (0..positions.len() as u32).collect());
            let color = material_color(primitive.material().name(), mesh_index, primitive_index);

            for index in indices {
                let index = index as usize;
                let position = positions
                    .get(index)
                    .copied()
                    .ok_or_else(|| format!("mesh {mesh_index} has an invalid index"))?;
                vertices.push(SkinVertex {
                    position,
                    joints: joint_values
                        .get(index)
                        .copied()
                        .unwrap_or([0; 4])
                        .map(usize::from),
                    weights: weights.get(index).copied().unwrap_or([1.0, 0.0, 0.0, 0.0]),
                    color,
                    mesh_transform,
                });
            }
        }
    }
    Ok(vertices)
}

fn node_parents(document: &gltf::Document) -> Vec<Option<usize>> {
    let mut parents = vec![None; document.nodes().count()];
    for node in document.nodes() {
        for child in node.children() {
            parents[child.index()] = Some(node.index());
        }
    }
    parents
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
