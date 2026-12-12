use std::{collections::HashMap, path::Path};

use glam::{Mat4, Quat, Vec3, Vec3Swizzles};

use crate::{
    engine::character::animation::{AnimationClip, LocalTransform},
    engine::character::figure::PaintGroup,
    engine::character::motion::{AnimationFrame, AnimationInput, ClipMetric},
    engine::contracts::grid::GridVertex,
    engine::physics::PLAYER_HEIGHT,
};

/// One corner of the body's triangle soup, with what skinning and painting need.
#[derive(Clone, Debug)]
pub(crate) struct SkinVertex {
    pub(crate) position: Vec3,
    pub(crate) normal: Vec3,
    pub(crate) joints: [usize; 4],
    pub(crate) weights: [f32; 4],
    pub(crate) color: [f32; 3],
    pub(crate) mesh_transform: Mat4,
    /// Index of the mesh (node) this corner belongs to, into `CharacterSkin::mesh_names`.
    pub(crate) mesh: usize,
    /// How the figure paints this corner.
    pub(crate) paint: PaintGroup,
}

#[derive(Clone, Debug)]
struct Joint {
    name: String,
    parent: Option<usize>,
    bind_local: LocalTransform,
    inverse_bind: Mat4,
}

/// Persistent pose state across frames: planted-foot locks and the damped arm push.
#[derive(Clone, Debug, Default)]
pub struct FootLockState {
    pub left: Option<Vec3>,
    pub right: Option<Vec3>,
    previous_local: [Option<Vec3>; 2],
    /// Horizontal pull of each planted foot toward its lock, eased out after lift-off.
    pull: [Vec3; 2],
    /// Damped arm-clearance push for the left and right upper arms, in radians.
    arm_push: [f32; 2],
}

/// A fully evaluated CPU pose, including post-processing and IK.
#[derive(Clone, Debug)]
pub struct CharacterPose {
    joint_matrices: Vec<Mat4>,
    globals: Vec<Mat4>,
    feet_world: [Vec3; 2],
    planted: [bool; 2],
    signature: Vec<f32>,
    pub root_motion: Vec3,
    pub root_yaw: f32,
}

impl CharacterPose {
    pub fn feet_world(&self) -> [Vec3; 2] {
        self.feet_world
    }

    /// The joint's global transform in skin space (before the inverse bind matrix).
    pub(crate) fn global(&self, joint: usize) -> Mat4 {
        self.globals[joint]
    }

    #[allow(dead_code)]
    pub fn planted(&self) -> [bool; 2] {
        self.planted
    }

    pub fn signature(&self) -> &[f32] {
        &self.signature
    }

    #[allow(dead_code)]
    pub fn max_delta_from(&self, previous: &Self) -> f32 {
        self.globals
            .iter()
            .zip(&previous.globals)
            .map(|(current, old)| {
                let current_rotation = current.to_scale_rotation_translation().1;
                let old_rotation = old.to_scale_rotation_translation().1;
                let rotation = 2.0
                    * current_rotation
                        .dot(old_rotation)
                        .abs()
                        .clamp(-1.0, 1.0)
                        .acos();
                let translation = (current.transform_point3(Vec3::ZERO)
                    - old.transform_point3(Vec3::ZERO))
                .length();
                rotation.max(translation)
            })
            .fold(0.0, f32::max)
    }

    pub fn blend_from(&self, previous: &Self, amount: f32) -> Self {
        let amount = amount.clamp(0.0, 1.0);
        let blend_matrices = |current: &[Mat4], old: &[Mat4]| {
            current
                .iter()
                .zip(old)
                .map(|(current, old)| {
                    let (old_scale, old_rotation, old_translation) =
                        old.to_scale_rotation_translation();
                    let (current_scale, current_rotation, current_translation) =
                        current.to_scale_rotation_translation();
                    Mat4::from_scale_rotation_translation(
                        old_scale.lerp(current_scale, amount),
                        old_rotation.slerp(current_rotation, amount).normalize(),
                        old_translation.lerp(current_translation, amount),
                    )
                })
                .collect::<Vec<_>>()
        };
        Self {
            joint_matrices: blend_matrices(&self.joint_matrices, &previous.joint_matrices),
            globals: blend_matrices(&self.globals, &previous.globals),
            feet_world: [
                previous.feet_world[0].lerp(self.feet_world[0], amount),
                previous.feet_world[1].lerp(self.feet_world[1], amount),
            ],
            planted: self.planted,
            signature: self.signature.clone(),
            root_motion: self.root_motion,
            root_yaw: self.root_yaw,
        }
    }
}

#[derive(Clone, Debug)]
pub struct CharacterSkin {
    vertices: Vec<SkinVertex>,
    /// Node names of the body's meshes, indexed by `SkinVertex::mesh`.
    mesh_names: Vec<String>,
    joints: Vec<Joint>,
    clips: HashMap<String, AnimationClip>,
    metrics: HashMap<String, ClipMetric>,
    origin: Vec3,
    scale: f32,
    marker_joint: usize,
    marker_label: String,
    left_foot_joint: usize,
    right_foot_joint: usize,
    left_ball_joint: usize,
    right_ball_joint: usize,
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
        let clips = AnimationClip::load_all(clips_path, &joint_names)?;
        for required in ["Idle", "Walk", "Run"] {
            if !clips.contains_key(required) {
                return Err(format!("clips GLB contains no {required} animation"));
            }
        }
        let (vertices, mesh_names) = load_vertices(&document, &buffers)?;
        if vertices.is_empty() {
            return Err("body GLB contains no renderable skinned vertices".to_owned());
        }
        let mut character = Self {
            vertices,
            mesh_names,
            joints,
            clips,
            metrics: HashMap::new(),
            origin: Vec3::ZERO,
            scale: 1.0,
            marker_joint,
            marker_label,
            left_foot_joint: joint_index(&joint_names, &["foot_l", "leftfoot", "left_foot"]),
            right_foot_joint: joint_index(&joint_names, &["foot_r", "rightfoot", "right_foot"]),
            left_ball_joint: joint_index(&joint_names, &["ball_l", "leftball", "left_ball"]),
            right_ball_joint: joint_index(&joint_names, &["ball_r", "rightball", "right_ball"]),
        };
        character.normalize_bind_pose();
        character.metrics = character.measure_clip_metrics();
        Ok(character)
    }

    pub fn animation_label(&self) -> String {
        format!(
            "{} clips; loops Walk/Run/Sprint and 8-way strafe",
            self.clips.len()
        )
    }

    pub fn marker_label(&self) -> &str {
        &self.marker_label
    }

    pub fn motion_summary(&self) -> String {
        let walk = self.metrics.get("Walk").copied().unwrap_or_default();
        let run = self.metrics.get("Run").copied().unwrap_or_default();
        let sprint = self.metrics.get("Sprint").copied().unwrap_or_default();
        format!(
            "clips={} walk={:.3}s/{:.3}m run={:.3}s/{:.3}m sprint={:.3}s/{:.3}m",
            self.clips.len(),
            walk.duration,
            walk.stride,
            run.duration,
            run.stride,
            sprint.duration,
            sprint.stride
        )
    }

    pub fn motion_metrics(&self) -> HashMap<String, ClipMetric> {
        self.metrics.clone()
    }

    /// The body's corners, three to a triangle. Index `i` is the corner the figure paints as vertex `i`.
    pub(crate) fn corners(&self) -> &[SkinVertex] {
        &self.vertices
    }

    /// Corner range of the first mesh whose node name contains `fragment`, as the reference's `partOf`.
    pub(crate) fn mesh_span(&self, fragment: &str) -> Option<std::ops::Range<usize>> {
        let mesh = self
            .mesh_names
            .iter()
            .position(|name| name.contains(fragment))?;
        let first = self
            .vertices
            .iter()
            .position(|vertex| vertex.mesh == mesh)?;
        let last = self
            .vertices
            .iter()
            .rposition(|vertex| vertex.mesh == mesh)?;
        Some(first..last + 1)
    }

    pub(crate) fn joint_index(&self, name: &str) -> Option<usize> {
        self.joints.iter().position(|joint| joint.name == name)
    }

    /// The global transform of a joint in the bind pose, in skin space.
    pub(crate) fn bind_global(&self, joint: usize) -> Mat4 {
        let locals = self
            .joints
            .iter()
            .map(|joint| joint.bind_local.matrix())
            .collect::<Vec<_>>();
        self.global_pose_matrices(&locals)[joint]
    }

    /// Where a point of corner `index` is in `pose`, in skin space (after its mesh transform).
    pub(crate) fn skin_point(&self, index: usize, point: Vec3, pose: &CharacterPose) -> Vec3 {
        skin_at(&self.vertices[index], point, &pose.joint_matrices)
    }

    /// The unit normal of corner `index` in `pose`, in skin space.
    pub(crate) fn skin_normal(&self, index: usize, normal: Vec3, pose: &CharacterPose) -> Vec3 {
        let vertex = &self.vertices[index];
        let mut sum = Vec3::ZERO;
        let mut total_weight = 0.0;
        for slot in 0..4 {
            let weight = vertex.weights[slot];
            let Some(matrix) = pose.joint_matrices.get(vertex.joints[slot]) else {
                continue;
            };
            if weight <= 0.0 {
                continue;
            }
            sum += matrix.transform_vector3(normal) * weight;
            total_weight += weight;
        }
        let skinned = if total_weight > 0.001 {
            sum / total_weight
        } else {
            normal
        };
        vertex
            .mesh_transform
            .transform_vector3(skinned)
            .normalize_or_zero()
    }

    /// Skin space to world: the wanderer stands on `ground_point` and faces his heading.
    pub(crate) fn world_point(&self, point: Vec3, input: AnimationInput) -> Vec3 {
        input.ground_point
            + Mat4::from_rotation_y(input.heading_yaw)
                .transform_point3((point - self.origin) * self.scale)
    }

    /// A difference of skin-space points, in world metres: turned to the heading and scaled like the body.
    pub(crate) fn world_vector(&self, vector: Vec3, input: AnimationInput) -> Vec3 {
        Mat4::from_rotation_y(input.heading_yaw).transform_vector3(vector * self.scale)
    }

    /// Body units to world metres.
    pub(crate) fn scale(&self) -> f32 {
        self.scale
    }

    /// `world_point` as a single matrix, for things set on the body (the hat).
    pub(crate) fn world_matrix(&self, input: AnimationInput) -> Mat4 {
        Mat4::from_translation(input.ground_point)
            * Mat4::from_rotation_y(input.heading_yaw)
            * Mat4::from_scale(Vec3::splat(self.scale))
            * Mat4::from_translation(-self.origin)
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
    }

    fn measure_clip_metrics(&self) -> HashMap<String, ClipMetric> {
        let mut metrics = HashMap::new();
        for (name, clip) in &self.clips {
            let duration = clip.duration();
            let sample_count = (duration * 60.0).round().max(2.0) as usize + 1;
            let step_time = duration / (sample_count - 1) as f32;
            let mut left_contact = Vec::with_capacity(sample_count);
            // Distance the feet travel through the body while in contact, and the
            // time they spend in contact. Their ratio is the body speed the feet imply.
            let mut stance_distance = 0.0_f32;
            let mut stance_time = 0.0_f32;
            let mut previous: Option<[Vec3; 2]> = None;
            for index in 0..sample_count {
                let u = index as f32 / (sample_count - 1) as f32;
                let globals = self.sample_pose_globals_at_time(clip, u * duration);
                let position = |joint: usize| {
                    globals
                        .get(joint)
                        .map(|matrix| matrix.transform_point3(Vec3::ZERO))
                        .unwrap_or(Vec3::ZERO)
                };
                let mut ankles = [Vec3::ZERO; 2];
                let mut contact = [false; 2];
                for (side, (foot, ball)) in [
                    (self.left_foot_joint, self.left_ball_joint),
                    (self.right_foot_joint, self.right_ball_joint),
                ]
                .into_iter()
                .enumerate()
                {
                    ankles[side] = (position(foot) - self.origin) * self.scale;
                    let ball_local = (position(ball) - self.origin) * self.scale;
                    contact[side] = ankles[side].y < 0.125 && ball_local.y < 0.055;
                }
                left_contact.push(contact[0]);
                if let Some(previous) = previous {
                    for side in 0..2 {
                        if contact[side] {
                            stance_distance += (ankles[side] - previous[side]).xz().length();
                            stance_time += step_time;
                        }
                    }
                }
                previous = Some(ankles);
            }
            // A looping locomotion clip advances its phase by the distance its feet
            // travel per loop, so the feet stay planted at any speed. Root travel is
            // the fallback for clips without a measurable stance.
            let foot_stride = stance_distance / stance_time.max(1e-4) * duration;
            let stride = if is_looping_locomotion(name)
                && (MIN_LOOP_STRIDE..=MAX_LOOP_STRIDE).contains(&foot_stride)
            {
                foot_stride
            } else {
                calibrated_stride(clip.root_stride() * self.scale)
            };
            let phase_offset = if is_looping_locomotion(name) {
                contact_phase(&left_contact)
            } else {
                0.0
            };
            metrics.insert(
                name.clone(),
                ClipMetric {
                    duration: clip.duration(),
                    stride,
                    phase_offset,
                },
            );
        }
        metrics
    }

    fn bind_joint_matrices(&self) -> Vec<Mat4> {
        let locals = self
            .joints
            .iter()
            .map(|joint| joint.bind_local.matrix())
            .collect::<Vec<_>>();
        self.global_joint_matrices(&locals)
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

    /// Samples the animator's clip mix and applies the reference posture
    /// corrections, relaxed hands, arm clearance, and two-bone foot IK.
    pub fn evaluate_pose(
        &self,
        input: AnimationInput,
        frame: &AnimationFrame,
        locks: &mut FootLockState,
    ) -> CharacterPose {
        let mut locals = self
            .joints
            .iter()
            .map(|joint| joint.bind_local)
            .collect::<Vec<_>>();
        let mut total_weight = vec![0.0_f32; self.joints.len()];
        for sample in &frame.samples {
            let Some(clip) = self.clips.get(&sample.clip) else {
                continue;
            };
            let time = sample.normalized_time * clip.duration();
            for (index, joint) in self.joints.iter().enumerate() {
                let transform = clip.sample(index, joint.bind_local, time);
                let weight = sample.weight.max(0.0);
                if weight <= 1e-5 {
                    continue;
                }
                let previous = total_weight[index];
                let amount = if previous <= 1e-5 {
                    1.0
                } else {
                    weight / (previous + weight)
                };
                if previous <= 1e-5 {
                    locals[index] = transform;
                } else {
                    locals[index].translation = locals[index]
                        .translation
                        .lerp(transform.translation, amount);
                    locals[index].rotation = locals[index]
                        .rotation
                        .slerp(transform.rotation, amount)
                        .normalize();
                    locals[index].scale = locals[index].scale.lerp(transform.scale, amount);
                }
                total_weight[index] += weight;
            }
        }

        let mut globals = self.global_pose_matrices(
            &locals
                .iter()
                .map(|transform| transform.matrix())
                .collect::<Vec<_>>(),
        );
        let on_ground = input.grounded
            && !matches!(
                frame.mode,
                crate::engine::character::motion::AnimationMode::Jump
                    | crate::engine::character::motion::AnimationMode::Air
            );
        let ground_weight = if on_ground { 1.0 } else { 0.3 };

        self.apply_upright_trunk(&mut locals, &mut globals, input, ground_weight);
        self.apply_look_toward(&mut locals, &mut globals, input);
        self.apply_arm_clearance(&mut locals, &mut globals, input.dt, locks);
        self.apply_relaxed_hands(&mut locals, &mut globals, input.speed);
        self.apply_lean(&mut locals, &mut globals, input);
        self.apply_feet(&mut locals, &mut globals, input, locks, ground_weight);

        let joint_matrices = globals
            .iter()
            .enumerate()
            .map(|(index, global)| *global * self.joints[index].inverse_bind)
            .collect::<Vec<_>>();
        let feet_world = [
            self.world_position(globals[self.left_foot_joint], input),
            self.world_position(globals[self.right_foot_joint], input),
        ];
        let signature = pose_signature(&globals, self.scale);
        let (root_motion, root_yaw) = frame
            .root_motion
            .as_ref()
            .and_then(|request| {
                self.clips.get(&request.clip).map(|clip| {
                    clip.root_motion(request.from * clip.duration(), request.to * clip.duration())
                })
            })
            .unwrap_or((Vec3::ZERO, 0.0));

        CharacterPose {
            joint_matrices,
            globals,
            feet_world,
            planted: [locks.left.is_some(), locks.right.is_some()],
            signature,
            root_motion,
            root_yaw,
        }
    }

    pub fn mesh_vertices_for_pose(
        &self,
        pose: &CharacterPose,
        input: AnimationInput,
    ) -> Vec<GridVertex> {
        let rotation = Mat4::from_rotation_y(input.heading_yaw);
        let origin = input.ground_point;
        self.vertices
            .iter()
            .map(|vertex| {
                let skinned = self.skin_position(vertex, &pose.joint_matrices);
                let local = (skinned - self.origin) * self.scale;
                let position = origin + rotation.transform_point3(local);
                GridVertex::new(position.to_array(), vertex.color)
            })
            .collect()
    }

    pub fn marker_position_for_pose(&self, pose: &CharacterPose, input: AnimationInput) -> Vec3 {
        let local = (pose.globals[self.marker_joint].transform_point3(Vec3::ZERO) - self.origin)
            * self.scale;
        input.ground_point + Mat4::from_rotation_y(input.heading_yaw).transform_point3(local)
    }

    fn world_position(&self, matrix: Mat4, input: AnimationInput) -> Vec3 {
        let local = (matrix.transform_point3(Vec3::ZERO) - self.origin) * self.scale;
        input.ground_point + Mat4::from_rotation_y(input.heading_yaw).transform_point3(local)
    }

    fn apply_upright_trunk(
        &self,
        locals: &mut [LocalTransform],
        globals: &mut Vec<Mat4>,
        input: AnimationInput,
        weight: f32,
    ) {
        let Some(pelvis) = self.joint_by_name(&["pelvis", "hips"]) else {
            return;
        };
        let Some(neck) = self.joint_by_name(&["neck_01", "neck"]) else {
            return;
        };
        let trunk = globals[neck].transform_point3(Vec3::ZERO)
            - globals[pelvis].transform_point3(Vec3::ZERO);
        let lean = trunk.z.atan2(trunk.y.max(0.001));
        let target = if input.speed <= 1.45 {
            4.0_f32.to_radians()
        } else if input.speed <= 5.3 {
            (4.0 + (input.speed - 1.45) / (5.3 - 1.45) * 7.0).to_radians()
        } else {
            (11.0 + (input.speed - 5.3).clamp(0.0, 1.7) / 1.7 * 3.0).to_radians()
        };
        let extra = (lean - target).clamp(0.0, 22.0_f32.to_radians()) * weight;
        let right = Vec3::new(-1.0, 0.0, 0.0);
        for name in ["spine_01", "spine_02", "spine_03"] {
            if let Some(index) = self.joint_by_name(&[name]) {
                self.rotate_joint_world(index, right, extra * 0.45, locals, globals);
            }
        }
        if let Some(index) = self.joint_by_name(&["neck_01", "neck"]) {
            self.rotate_joint_world(index, right, -extra * 0.45, locals, globals);
        }
    }

    fn apply_look_toward(
        &self,
        locals: &mut [LocalTransform],
        globals: &mut Vec<Mat4>,
        input: AnimationInput,
    ) {
        let direction = input.camera_direction.normalize_or_zero();
        if direction.length_squared() < 1e-5 {
            return;
        }
        let local_direction =
            Mat4::from_rotation_y(-input.heading_yaw).transform_vector3(direction);
        let yaw = local_direction.x.atan2(local_direction.z).clamp(-1.0, 1.0);
        let pitch = (local_direction.y.clamp(-1.0, 1.0).asin() * 0.5 + 0.08).clamp(-0.2, 0.3);
        let behind = local_direction.x.atan2(local_direction.z).abs() > 1.9;
        let yaw = if behind { 0.0 } else { yaw };
        let pitch = if behind { 0.0 } else { pitch };
        let right = Vec3::new(-1.0, 0.0, 0.0);
        for (name, amount) in [("spine_03", 0.2), ("neck_01", 0.35), ("head", 0.45)] {
            if let Some(index) = self.joint_by_name(&[name, "Head"]) {
                self.rotate_joint_world(index, Vec3::Y, yaw * amount, locals, globals);
                self.rotate_joint_world(index, right, pitch * amount, locals, globals);
            }
        }
    }

    /// Keeps the elbows clear of the sides, as the reference `armClearance` does: an
    /// elbow stays at least 86% of the rest shoulder half-width from the centre line,
    /// lifting the upper arm out to do it. The push engages at once and eases out,
    /// so an arm that swings past the limit does not pop.
    fn apply_arm_clearance(
        &self,
        locals: &mut [LocalTransform],
        globals: &mut Vec<Mat4>,
        dt: f32,
        locks: &mut FootLockState,
    ) {
        let Some(spine) = self.joint_by_name(&["spine_03", "spine"]) else {
            return;
        };
        let Some(left_upper) = self.joint_by_name(&["upperarm_l"]) else {
            return;
        };
        let rest_locals = self
            .joints
            .iter()
            .map(|joint| joint.bind_local.matrix())
            .collect::<Vec<_>>();
        let rest = self.global_pose_matrices(&rest_locals);
        let rest_half_width = (rest[left_upper].transform_point3(Vec3::ZERO).x
            - rest[spine].transform_point3(Vec3::ZERO).x)
            .abs();
        let minimum = 0.86 * rest_half_width;
        let middle = globals[spine].transform_point3(Vec3::ZERO).x;
        let forward = Vec3::Z;
        for (side, sign) in [("l", 1.0_f32), ("r", -1.0_f32)] {
            let Some(upper) = self.joint_by_name(&[&format!("upperarm_{side}")]) else {
                continue;
            };
            let Some(lower) = self.joint_by_name(&[&format!("lowerarm_{side}")]) else {
                continue;
            };
            let shoulder = globals[upper].transform_point3(Vec3::ZERO);
            let elbow = globals[lower].transform_point3(Vec3::ZERO);
            let length = shoulder.distance(elbow).max(0.1);
            let outward = (elbow.x - middle) * sign;
            let needed = ((minimum - outward) / length)
                .clamp(0.0, 0.9)
                .asin()
                .clamp(0.0, 0.6);
            let slot = usize::from(sign < 0.0);
            let previous = locks.arm_push[slot];
            let push = if needed > previous {
                needed
            } else {
                damp(previous, needed, 6.0, dt)
            };
            locks.arm_push[slot] = push;
            if push > 1e-4 {
                self.rotate_joint_world(upper, forward, push * sign, locals, globals);
            }
        }
    }

    /// Relaxed hands, as the reference `relaxHands` does: each finger's local rotation
    /// is a blend from the flat T-pose hand to the idle fist. It loosens while standing
    /// and walking and firms up as he runs. The blend replaces the clip's finger pose,
    /// so the claw-like hands of turn and jump clips do not show.
    fn apply_relaxed_hands(
        &self,
        locals: &mut [LocalTransform],
        globals: &mut Vec<Mat4>,
        speed: f32,
    ) {
        let (Some(flat_clip), Some(fist_clip)) = (self.clips.get("TPose"), self.clips.get("Idle"))
        else {
            return;
        };
        let t = ((speed - 2.0) / 4.0).clamp(0.0, 1.0);
        let k = 0.42 + (0.72 - 0.42) * t;
        let mut changed = false;
        for (index, joint) in self.joints.iter().enumerate() {
            let Some(is_thumb) = finger_is_thumb(&joint.name) else {
                continue;
            };
            let flat = flat_clip.sample(index, joint.bind_local, 0.0).rotation;
            let fist = fist_clip.sample(index, joint.bind_local, 0.0).rotation;
            let amount = if is_thumb { k * 0.8 } else { k };
            locals[index].rotation = flat.slerp(fist, amount).normalize();
            changed = true;
        }
        if changed {
            *globals = self.global_pose_matrices(
                &locals
                    .iter()
                    .map(|transform| transform.matrix())
                    .collect::<Vec<_>>(),
            );
        }
    }

    fn apply_lean(
        &self,
        locals: &mut [LocalTransform],
        globals: &mut Vec<Mat4>,
        input: AnimationInput,
    ) {
        let roll = (-input.turn_rate * input.speed * 0.035).clamp(-0.22, 0.22);
        let pitch = (input.forward_acceleration * 0.012).clamp(-0.08, 0.1);
        for name in ["spine_01", "spine_02", "spine_03"] {
            if let Some(index) = self.joint_by_name(&[name]) {
                self.rotate_joint_world(index, Vec3::Z, roll * 0.33, locals, globals);
                self.rotate_joint_world(
                    index,
                    Vec3::new(-1.0, 0.0, 0.0),
                    -pitch * 0.33,
                    locals,
                    globals,
                );
            }
        }
    }

    fn apply_feet(
        &self,
        locals: &mut [LocalTransform],
        globals: &mut Vec<Mat4>,
        input: AnimationInput,
        locks: &mut FootLockState,
        weight: f32,
    ) {
        let inverse_yaw = Mat4::from_rotation_y(-input.heading_yaw);
        for (side, foot, ball) in [
            (0, self.left_foot_joint, self.left_ball_joint),
            (1, self.right_foot_joint, self.right_ball_joint),
        ] {
            let leg = if side == 0 { "l" } else { "r" };
            let ankle = self.world_position(globals[foot], input);
            let ankle_local =
                (globals[foot].transform_point3(Vec3::ZERO) - self.origin) * self.scale;
            let ball_local =
                (globals[ball].transform_point3(Vec3::ZERO) - self.origin) * self.scale;
            // A planted foot slides backward through the body by the body's own step,
            // so the slip is measured after adding that step back. The raw body-space
            // step alone would reject every gait faster than walking.
            let body_step =
                inverse_yaw.transform_vector3(Vec3::new(input.velocity.x, 0.0, input.velocity.z))
                    * input.dt;
            let slip = locks.previous_local[side].map_or(0.0, |previous| {
                (ankle_local - previous + body_step).xz().length()
            });
            let planted =
                weight > 0.5 && ankle_local.y < 0.125 && ball_local.y < 0.055 && slip < 0.035;
            locks.previous_local[side] = Some(ankle_local);
            let lock = if side == 0 {
                &mut locks.left
            } else {
                &mut locks.right
            };
            let pull = &mut locks.pull[side];
            if planted {
                // The lock holds the ankle where the foot landed, at its own height, so a
                // flat foot stays flat. Drift is caught up slowly, as the reference does.
                let mut pinned = *lock.get_or_insert(ankle);
                let horizontal = Vec3::new(pinned.x - ankle.x, 0.0, pinned.z - ankle.z).length();
                if horizontal > 0.2 {
                    pinned = pinned.lerp(ankle, (12.0 * input.dt).min(1.0));
                    *lock = Some(pinned);
                }
                *pull = pinned - ankle;
            } else {
                // A released foot eases its pull out instead of snapping back to the clip.
                *lock = None;
                *pull *= (-16.0 * input.dt).exp();
            }
            let mut delta = inverse_yaw.transform_vector3(*pull);
            // A foot is never pushed below the floor.
            delta.y = delta.y.max(-ankle_local.y);
            self.leg_ik(
                leg,
                delta.clamp_length_max(0.45) / self.scale.max(0.001),
                locals,
                globals,
            );
        }
        // The pelvis stays at the clip's height. The reference lowers it before the
        // leg solves so both planted feet can reach a slope. That correction is not
        // ported, so planted feet do not adapt to uneven ground.
    }

    fn leg_ik(
        &self,
        side: &str,
        delta: Vec3,
        locals: &mut [LocalTransform],
        globals: &mut Vec<Mat4>,
    ) {
        let Some(hip) = self.joint_by_name(&[&format!("thigh_{side}")]) else {
            return;
        };
        let Some(knee) = self.joint_by_name(&[&format!("calf_{side}")]) else {
            return;
        };
        let Some(foot) = self.joint_by_name(&[&format!("foot_{side}")]) else {
            return;
        };
        let hip_position = globals[hip].transform_point3(Vec3::ZERO);
        let knee_position = globals[knee].transform_point3(Vec3::ZERO);
        let foot_position = globals[foot].transform_point3(Vec3::ZERO);
        let target = foot_position + delta;
        let l1 = hip_position.distance(knee_position).max(0.001);
        let l2 = knee_position.distance(foot_position).max(0.001);
        let to_target = target - hip_position;
        let distance = to_target
            .length()
            .clamp((l1 - l2).abs() + 0.001, l1 + l2 - 0.001);
        let axis = to_target.normalize_or_zero();
        if axis.length_squared() < 1e-5 {
            return;
        }
        let mut pole = knee_position - hip_position;
        pole -= axis * pole.dot(axis);
        if pole.length_squared() < 1e-6 {
            pole = Vec3::Z - axis * Vec3::Z.dot(axis);
        }
        pole = pole.normalize_or_zero();
        let cos_a =
            ((l1 * l1 + distance * distance - l2 * l2) / (2.0 * l1 * distance)).clamp(-1.0, 1.0);
        let new_knee = hip_position
            + axis * (l1 * cos_a)
            + pole * (l1 * (1.0 - cos_a * cos_a).max(0.0).sqrt());
        self.rotate_joint_from_to(
            hip,
            knee_position - hip_position,
            new_knee - hip_position,
            locals,
            globals,
        );
        let new_knee_position = globals[knee].transform_point3(Vec3::ZERO);
        let current_foot_position = globals[foot].transform_point3(Vec3::ZERO);
        self.rotate_joint_from_to(
            knee,
            current_foot_position - new_knee_position,
            target - new_knee_position,
            locals,
            globals,
        );
        // Numerical two-bone solves are sensitive to the imported joint
        // scales. Correct the residual at the ankle in its parent space so a
        // locked foot does not accumulate centimetres of drift.
        let solved = globals[foot].transform_point3(Vec3::ZERO);
        let correction = target - solved;
        if correction.length_squared() > 1e-8 {
            let parent_matrix = self.joints[foot]
                .parent
                .and_then(|parent| globals.get(parent))
                .copied()
                .unwrap_or(Mat4::IDENTITY);
            locals[foot].translation += parent_matrix.inverse().transform_vector3(correction);
            *globals = self.global_pose_matrices(
                &locals
                    .iter()
                    .map(|transform| transform.matrix())
                    .collect::<Vec<_>>(),
            );
        }
    }

    fn joint_by_name(&self, needles: &[&str]) -> Option<usize> {
        self.joints.iter().position(|joint| {
            let name = joint.name.to_ascii_lowercase();
            needles
                .iter()
                .any(|needle| name.contains(&needle.to_ascii_lowercase()))
        })
    }

    fn rotate_joint_world(
        &self,
        index: usize,
        axis: Vec3,
        angle: f32,
        locals: &mut [LocalTransform],
        globals: &mut Vec<Mat4>,
    ) {
        if angle.abs() < 1e-5 {
            return;
        }
        let rotation = Quat::from_axis_angle(axis.normalize_or_zero(), angle);
        let current = globals[index].to_scale_rotation_translation().1;
        self.set_world_rotation(index, rotation * current, locals, globals);
    }

    fn rotate_joint_from_to(
        &self,
        index: usize,
        from: Vec3,
        to: Vec3,
        locals: &mut [LocalTransform],
        globals: &mut Vec<Mat4>,
    ) {
        let from = from.normalize_or_zero();
        let to = to.normalize_or_zero();
        if from.length_squared() < 1e-5 || to.length_squared() < 1e-5 {
            return;
        }
        let rotation = Quat::from_rotation_arc(from, to);
        let current = globals[index].to_scale_rotation_translation().1;
        self.set_world_rotation(index, rotation * current, locals, globals);
    }

    fn set_world_rotation(
        &self,
        index: usize,
        world_rotation: Quat,
        locals: &mut [LocalTransform],
        globals: &mut Vec<Mat4>,
    ) {
        let parent_rotation = self.joints[index]
            .parent
            .and_then(|parent| globals.get(parent))
            .map(|matrix| matrix.to_scale_rotation_translation().1)
            .unwrap_or(Quat::IDENTITY);
        locals[index].rotation = (parent_rotation.inverse() * world_rotation).normalize();
        *globals = self.global_pose_matrices(
            &locals
                .iter()
                .map(|transform| transform.matrix())
                .collect::<Vec<_>>(),
        );
    }

    fn skin_position(&self, vertex: &SkinVertex, joint_matrices: &[Mat4]) -> Vec3 {
        skin_at(vertex, vertex.position, joint_matrices)
    }
}

/// Skins `point`, a bind-pose point of `vertex`, with the vertex's joints and weights, then applies its mesh transform.
fn skin_at(vertex: &SkinVertex, point: Vec3, joint_matrices: &[Mat4]) -> Vec3 {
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
        position += matrix.transform_point3(point) * weight;
        total_weight += weight;
    }
    if total_weight > 0.001 {
        position /= total_weight;
    } else {
        position = point;
    }
    vertex.mesh_transform.transform_point3(position)
}

/// Plausible root travel for one loop, in metres. The starter clips travel about
/// 4.1 m (Sprint) and 5.2 m (Jog) per loop, so the bound must cover a sprint stride.
/// A value outside it is treated as an unmeasured clip and uses a height-based stride.
const MIN_LOOP_STRIDE: f32 = 0.3;
const MAX_LOOP_STRIDE: f32 = 8.0;

fn calibrated_stride(measured_stride: f32) -> f32 {
    if (MIN_LOOP_STRIDE..=MAX_LOOP_STRIDE).contains(&measured_stride) {
        measured_stride
    } else {
        PLAYER_HEIGHT * 0.72
    }
}

fn pose_signature(globals: &[Mat4], scale: f32) -> Vec<f32> {
    let mut signature = Vec::with_capacity(globals.len() * 7);
    for matrix in globals {
        let (_, rotation, translation) = matrix.to_scale_rotation_translation();
        let translation = translation * scale;
        signature.extend_from_slice(&[
            translation.x,
            translation.y,
            translation.z,
            rotation.x,
            rotation.y,
            rotation.z,
            rotation.w,
        ]);
    }
    signature
}

fn is_looping_locomotion(name: &str) -> bool {
    matches!(
        name,
        "Walk"
            | "Walk_Fwd_L"
            | "Walk_Fwd_R"
            | "Walk_L"
            | "Walk_R"
            | "Walk_Bwd"
            | "Walk_Bwd_L"
            | "Walk_Bwd_R"
            | "Jog"
            | "Jog_Fwd_L"
            | "Jog_Fwd_R"
            | "Jog_L"
            | "Jog_R"
            | "Run"
            | "Sprint"
    )
}

/// Exponential damping toward `target`, as the reference `damp(a, b, rate, dt)`.
fn damp(current: f32, target: f32, rate: f32, dt: f32) -> f32 {
    target + (current - target) * (-rate * dt).exp()
}

/// Whether `name` is a finger joint the reference relaxes: an `index`, `middle`,
/// `ring`, `pinky` or `thumb` joint numbered 01 to 03 on the left or right.
/// Returns `Some(true)` for a thumb.
fn finger_is_thumb(name: &str) -> Option<bool> {
    let lower = name.to_ascii_lowercase();
    let parts = lower.split('_').collect::<Vec<_>>();
    let [finger, joint, side] = parts.as_slice() else {
        return None;
    };
    let thumb = match *finger {
        "thumb" => true,
        "index" | "middle" | "ring" | "pinky" => false,
        _ => return None,
    };
    (matches!(*joint, "01" | "02" | "03") && matches!(*side, "l" | "r")).then_some(thumb)
}

/// Normalized loop time at which the left foot's longest run of ground contact
/// begins. That heel strike is phase 0, as in the reference animator.
fn contact_phase(contact: &[bool]) -> f32 {
    // The last sample repeats the first for a loop, so it is left out.
    let count = contact.len().saturating_sub(1);
    let mut best = (0_usize, 0_usize);
    for start in 0..count {
        if !contact[start] || contact[(start + count - 1) % count] {
            continue;
        }
        let length = (0..count)
            .take_while(|offset| contact[(start + offset) % count])
            .count();
        if length > best.1 {
            best = (start, length);
        }
    }
    best.0 as f32 / count.max(1) as f32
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

fn joint_index(names: &[String], needles: &[&str]) -> usize {
    names
        .iter()
        .position(|name| {
            let name = name.to_ascii_lowercase();
            needles.iter().any(|needle| name.contains(needle))
        })
        .unwrap_or(0)
}

/// Loads the body's triangle soup and the node names of its meshes, which the figure matches as the reference does.
fn load_vertices(
    document: &gltf::Document,
    buffers: &[gltf::buffer::Data],
) -> Result<(Vec<SkinVertex>, Vec<String>), String> {
    let mut vertices = Vec::new();
    let mut mesh_names = Vec::new();
    for (mesh_index, node) in document
        .nodes()
        .filter(|node| node.mesh().is_some())
        .enumerate()
    {
        let mesh = node.mesh().expect("filtered node has a mesh");
        let mesh_transform = Mat4::from_cols_array_2d(&node.transform().matrix());
        let node_name = node.name().unwrap_or_default().to_owned();
        mesh_names.push(node_name.clone());
        for (primitive_index, primitive) in mesh.primitives().enumerate() {
            let reader =
                primitive.reader(|buffer| buffers.get(buffer.index()).map(|data| data.as_ref()));
            let positions = reader
                .read_positions()
                .ok_or_else(|| format!("mesh {mesh_index} has no positions"))?
                .map(Vec3::from)
                .collect::<Vec<_>>();
            let normals = reader
                .read_normals()
                .map(|values| values.map(Vec3::from).collect::<Vec<_>>())
                .unwrap_or_default();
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
            let material_name = primitive.material().name().unwrap_or_default();
            let color = material_color(primitive.material().name(), mesh_index, primitive_index);
            let paint = PaintGroup::of_mesh(&node_name, material_name);

            for index in indices {
                let index = index as usize;
                let position = positions
                    .get(index)
                    .copied()
                    .ok_or_else(|| format!("mesh {mesh_index} has an invalid index"))?;
                vertices.push(SkinVertex {
                    position,
                    normal: normals.get(index).copied().unwrap_or(Vec3::Y),
                    joints: joint_values
                        .get(index)
                        .copied()
                        .unwrap_or([0; 4])
                        .map(usize::from),
                    weights: weights.get(index).copied().unwrap_or([1.0, 0.0, 0.0, 0.0]),
                    color,
                    mesh_transform,
                    mesh: mesh_index,
                    paint,
                });
            }
        }
    }
    Ok((vertices, mesh_names))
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

#[cfg(test)]
mod tests {
    use std::path::Path;

    use glam::{Vec3, vec3};

    use super::{CharacterSkin, FootLockState};
    use crate::engine::character::{
        adapter::CharacterAdapter,
        asset_probe::AssetReport,
        motion::{AnimationInput, LocomotionAnimator},
    };

    fn load_skin() -> CharacterSkin {
        CharacterSkin::load(
            Path::new("assets/figure/starter-man.glb"),
            Path::new("assets/figure/starter-man-clips.glb"),
        )
        .expect("hydrated starter-man assets are required for M2 CPU pose tests")
    }

    fn walk_input(frame: usize) -> AnimationInput {
        let dt = 1.0 / 60.0;
        AnimationInput {
            dt,
            speed: if frame == 0 { 0.0 } else { 1.45 },
            velocity: if frame == 0 {
                Vec3::ZERO
            } else {
                vec3(0.0, 0.0, 1.45)
            },
            walking: true,
            intent_magnitude: 1.0,
            intent_yaw: Some(0.0),
            ground_point: vec3(0.0, 0.0, frame as f32 * 1.45 * dt),
            ..AnimationInput::default()
        }
    }

    #[test]
    fn hydrated_clip_library_measures_all_locomotion_inputs() {
        let skin = load_skin();
        let metrics = skin.motion_metrics();
        assert!(
            metrics.len() >= 30,
            "expected the 33-clip library, got {}",
            metrics.len()
        );
        for name in [
            "Walk",
            "Run",
            "Sprint",
            "Turn180_L",
            "Jump_Start",
            "Jump_Land",
        ] {
            let metric = metrics
                .get(name)
                .unwrap_or_else(|| panic!("missing {name}"));
            assert!(metric.duration > 0.0, "{name} has no duration");
            assert!(metric.phase_offset.is_finite());
        }
        println!(
            "M2 clip metrics: clips={} walk={:?} run={:?} sprint={:?}",
            metrics.len(),
            metrics["Walk"],
            metrics["Run"],
            metrics["Sprint"]
        );
    }

    #[test]
    fn planted_foot_slide_stays_below_two_centimetres() {
        let skin = load_skin();
        let mut animator = LocomotionAnimator::new(skin.motion_metrics());
        let mut locks = FootLockState::default();
        let mut stance_start = [None, None];
        let mut max_slide = 0.0_f32;
        let mut stance_frames = 0;

        for frame_index in 0..240 {
            let input = walk_input(frame_index);
            let frame = animator.update(input);
            let pose = skin.evaluate_pose(input, &frame, &mut locks);
            let feet = pose.feet_world();
            let planted = pose.planted();
            for side in 0..2 {
                if planted[side] {
                    stance_frames += 1;
                    if stance_start[side].is_none() {
                        stance_start[side] = Some(feet[side]);
                    }
                    if let Some(start) = stance_start[side] {
                        let slide = feet[side].distance(start);
                        max_slide = max_slide.max(slide);
                    }
                } else {
                    stance_start[side] = None;
                }
            }
        }

        println!(
            "M2 planted-foot slide: {:.3} cm over {} planted samples",
            max_slide * 100.0,
            stance_frames
        );
        assert!(stance_frames > 10, "no measurable planted stance");
        assert!(
            max_slide <= 0.02,
            "planted foot moved {:.3} cm",
            max_slide * 100.0
        );
    }

    #[test]
    fn finger_joints_are_recognised_for_relaxed_hands() {
        let skin = load_skin();
        // Without these clips the relaxed-hand pass returns early and the clip's own
        // finger poses (the claw-like hands of turns and jumps) would show.
        assert!(
            skin.clips.contains_key("TPose") && skin.clips.contains_key("Idle"),
            "relaxed hands blend the TPose and Idle clips"
        );
        let fingers = skin
            .joints
            .iter()
            .filter(|joint| super::finger_is_thumb(&joint.name).is_some())
            .count();
        // Five fingers with three joints each (01 to 03), on both hands.
        assert_eq!(fingers, 30, "expected 30 finger joints, found {fingers}");
    }

    #[test]
    fn locomotion_playback_rate_matches_the_clip_at_run_and_sprint() {
        let metrics = load_skin().motion_metrics();
        for (name, speed) in [("Run", 5.3_f32), ("Sprint", 7.0)] {
            let metric = &metrics[name];
            // The playback multiplier is the speed the clip would need to cover its
            // measured stride in its own loop time. 1.0 means the cadence matches.
            let rate = speed * metric.duration / metric.stride;
            assert!(
                (0.6..=1.6).contains(&rate),
                "{name} at {speed} m/s plays at {rate:.2}x its natural rate"
            );
        }
    }

    #[test]
    fn planted_foot_slide_holds_at_run_and_sprint_speeds() {
        let dt = 1.0 / 60.0;
        for (speed, sprinting) in [(5.3_f32, false), (7.0, true)] {
            let skin = load_skin();
            let mut animator = LocomotionAnimator::new(skin.motion_metrics());
            let mut locks = FootLockState::default();
            let mut stance_start = [None, None];
            let mut max_slide = 0.0_f32;
            let mut stance_frames = 0;
            for frame_index in 0..240 {
                let input = AnimationInput {
                    dt,
                    speed: if frame_index == 0 { 0.0 } else { speed },
                    velocity: if frame_index == 0 {
                        Vec3::ZERO
                    } else {
                        vec3(0.0, 0.0, speed)
                    },
                    walking: false,
                    sprinting,
                    intent_magnitude: 1.0,
                    intent_yaw: Some(0.0),
                    ground_point: vec3(0.0, 0.0, frame_index as f32 * speed * dt),
                    ..AnimationInput::default()
                };
                let frame = animator.update(input);
                let pose = skin.evaluate_pose(input, &frame, &mut locks);
                let feet = pose.feet_world();
                let planted = pose.planted();
                for side in 0..2 {
                    if planted[side] {
                        stance_frames += 1;
                        if stance_start[side].is_none() {
                            stance_start[side] = Some(feet[side]);
                        }
                        if let Some(start) = stance_start[side] {
                            max_slide = max_slide.max(feet[side].distance(start));
                        }
                    } else {
                        stance_start[side] = None;
                    }
                }
            }
            assert!(stance_frames > 10, "no planted stance at {speed} m/s");
            assert!(
                max_slide <= 0.02,
                "planted foot slid {:.2} cm at {speed} m/s",
                max_slide * 100.0
            );
        }
    }

    #[test]
    fn scripted_pose_has_no_single_frame_pop() {
        let body = AssetReport::load_default(None);
        let clips = AssetReport::load_clips(None);
        let sun = vec3(-0.44, 0.5, -0.75).normalize();
        let mut adapter = CharacterAdapter::from_asset_reports(&body, &clips, sun);
        assert_eq!(adapter.source_label(), "glb-walk");
        let mut previous: Option<super::CharacterPose> = None;
        let mut maximum = 0.0_f32;
        let mut maximum_frame = 0;
        let mut maximum_label = String::new();
        let dt = 1.0 / 60.0;
        let mut ground_z = 0.0_f32;
        for frame_index in 0..360 {
            // Walk, run, ease to a stop, then stand. The ground point integrates the
            // speed as the physics body does, so planted feet stay where they were.
            let speed = match frame_index {
                0..120 => 1.45,
                120..180 => 5.3,
                180..210 => 5.3 * (1.0 - (frame_index - 180) as f32 / 30.0),
                _ => 0.0,
            };
            let moving = frame_index < 180;
            let input = AnimationInput {
                dt,
                speed,
                velocity: vec3(0.0, 0.0, speed),
                walking: frame_index < 120,
                intent_magnitude: if moving { 1.0 } else { 0.0 },
                intent_yaw: moving.then_some(0.0),
                ground_point: vec3(0.0, 0.0, ground_z),
                ..AnimationInput::default()
            };
            ground_z += speed * dt;
            adapter.update(input);
            if let (Some(old), Some(current)) = (previous.as_ref(), adapter.pose()) {
                let delta = current.max_delta_from(old);
                if delta > maximum {
                    maximum = delta;
                    maximum_frame = frame_index;
                    maximum_label = adapter.animation_state().to_owned();
                }
            }
            previous = adapter.pose().cloned();
        }
        println!(
            "M2 maximum per-frame pose change: {maximum:.4} at frame {maximum_frame} ({maximum_label})"
        );
        // A fast swing at 5.3 m/s moves a foot about 0.44 in one frame. A foot that
        // pops at a plant or lift-off moves about 0.56 or more, so 0.5 separates them.
        assert!(
            maximum < 0.5,
            "pose changed by {maximum:.4} at frame {maximum_frame} ({maximum_label})"
        );
    }

    #[test]
    fn loco_label_boundary_oscillation_does_not_freeze_the_pose() {
        let body = AssetReport::load_default(None);
        let clips = AssetReport::load_clips(None);
        let sun = vec3(-0.44, 0.5, -0.75).normalize();
        let skin_ref = load_skin();
        let pelvis = skin_ref
            .joints
            .iter()
            .position(|joint| joint.name.to_ascii_lowercase().contains("pelvis"))
            .expect("pelvis joint");
        let mut adapter = CharacterAdapter::from_asset_reports(&body, &clips, sun);
        let mut ground_z = 0.0_f32;
        let mut previous: Option<super::CharacterPose> = None;
        let mut label_changes = 0usize;
        let mut previous_label = String::new();
        let mut pelvis_steps: Vec<f32> = Vec::new();
        for frame in 0..360 {
            let dt = 1.0 / 60.0;
            // Alternate across the Walk/Run label boundary (5.4 = RUN_SPEED + 0.1)
            // every frame: the label flips constantly, the pose must not freeze.
            let speed = if frame % 2 == 0 { 5.3 } else { 5.5 };
            let input = AnimationInput {
                dt,
                speed,
                velocity: vec3(0.0, 0.0, speed),
                walking: false,
                intent_magnitude: 1.0,
                intent_yaw: Some(0.0),
                ground_point: vec3(0.0, 0.0, ground_z),
                ..AnimationInput::default()
            };
            ground_z += speed * dt;
            adapter.update(input);
            if adapter.animation_state() != previous_label {
                label_changes += 1;
                previous_label = adapter.animation_state().to_owned();
            }
            let sampled = if frame > 60 { adapter.pose() } else { None };
            if let (Some(old), Some(current)) = (&previous, sampled) {
                pelvis_steps.push(
                    (current.globals[pelvis].transform_point3(Vec3::ZERO)
                        - old.globals[pelvis].transform_point3(Vec3::ZERO))
                    .length(),
                );
            }
            previous = adapter.pose().cloned();
        }
        assert!(
            label_changes > 100,
            "scenario must flip labels: {label_changes}"
        );
        pelvis_steps.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let median = pelvis_steps[pelvis_steps.len() / 2];
        assert!(
            median > 0.002,
            "pelvis froze under label oscillation: median step {median:.4} m"
        );
    }

    #[test]
    fn idle_extra_entry_has_no_hand_pop() {
        let body = AssetReport::load_default(None);
        let clips = AssetReport::load_clips(None);
        let sun = vec3(-0.44, 0.5, -0.75).normalize();
        let skin_ref = load_skin();
        let wrist = skin_ref
            .joints
            .iter()
            .position(|joint| joint.name.to_ascii_lowercase().contains("hand_r"))
            .expect("right hand joint");
        let mut adapter = CharacterAdapter::from_asset_reports(&body, &clips, sun);
        let mut previous: Option<super::CharacterPose> = None;
        let mut worst = 0.0_f32;
        let mut worst_frame = 0usize;
        for frame in 0..640 {
            let input = AnimationInput {
                dt: 1.0 / 60.0,
                ..AnimationInput::default()
            };
            adapter.update(input);
            if let (Some(old), Some(current)) = (&previous, adapter.pose()) {
                // Idle_LookAround starts at 9 s (frame 540); the entry blend
                // runs for the following second.
                if (535..=600).contains(&frame) {
                    let delta = (current.globals[wrist].transform_point3(Vec3::ZERO)
                        - old.globals[wrist].transform_point3(Vec3::ZERO))
                    .length();
                    if delta > worst {
                        worst = delta;
                        worst_frame = frame;
                    }
                }
            }
            previous = adapter.pose().cloned();
        }
        assert!(
            worst < 0.02,
            "hand popped by {worst:.4} m at frame {worst_frame} entering Idle_LookAround"
        );
    }
}
