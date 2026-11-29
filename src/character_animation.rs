use std::{collections::HashMap, path::Path};

use glam::{Quat, Vec2, Vec3};

#[derive(Clone, Copy, Debug)]
pub struct LocalTransform {
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

impl LocalTransform {
    pub fn matrix(self) -> glam::Mat4 {
        glam::Mat4::from_scale_rotation_translation(self.scale, self.rotation, self.translation)
    }
}

#[derive(Clone, Debug, Default)]
struct JointTracks {
    translations: Vec<(f32, Vec3)>,
    rotations: Vec<(f32, Quat)>,
    scales: Vec<(f32, Vec3)>,
}

#[derive(Clone, Debug)]
pub struct AnimationClip {
    name: String,
    duration: f32,
    root_stride: f32,
    root_joint: usize,
    tracks: Vec<JointTracks>,
}

impl AnimationClip {
    pub fn load_idle(path: &Path, joint_names: &[String]) -> Result<Self, String> {
        Self::load_named(path, joint_names, "Idle")
    }

    pub fn load_walk(path: &Path, joint_names: &[String]) -> Result<Self, String> {
        Self::load_named(path, joint_names, "Walk")
    }

    pub fn load_run(path: &Path, joint_names: &[String]) -> Result<Self, String> {
        Self::load_named(path, joint_names, "Run")
    }

    fn load_named(
        path: &Path,
        joint_names: &[String],
        requested_name: &str,
    ) -> Result<Self, String> {
        let (document, buffers, _) =
            gltf::import(path).map_err(|error| format!("clips import failed: {error}"))?;
        let animation = document
            .animations()
            .find(|animation| animation.name() == Some(requested_name))
            .ok_or_else(|| format!("clips GLB contains no {requested_name} animation"))?;

        let joint_indices = joint_names
            .iter()
            .enumerate()
            .map(|(index, name)| (name.as_str(), index))
            .collect::<HashMap<_, _>>();
        let mut clip = Self {
            name: animation.name().unwrap_or(requested_name).to_owned(),
            duration: 0.0,
            root_stride: 0.0,
            root_joint: 0,
            tracks: vec![JointTracks::default(); joint_names.len()],
        };

        for channel in animation.channels() {
            let Some(joint_index) = channel
                .target()
                .node()
                .name()
                .and_then(|name| joint_indices.get(name).copied())
            else {
                continue;
            };

            let reader =
                channel.reader(|buffer| buffers.get(buffer.index()).map(|data| data.as_ref()));
            let Some(times) = reader
                .read_inputs()
                .map(|inputs| inputs.collect::<Vec<_>>())
            else {
                continue;
            };
            let Some(outputs) = reader.read_outputs() else {
                continue;
            };

            match outputs {
                gltf::animation::util::ReadOutputs::Translations(values) => {
                    for (time, value) in times.into_iter().zip(values) {
                        clip.duration = clip.duration.max(time);
                        clip.tracks[joint_index]
                            .translations
                            .push((time, Vec3::from(value)));
                    }
                }
                gltf::animation::util::ReadOutputs::Rotations(values) => {
                    for (time, value) in times.into_iter().zip(values.into_f32()) {
                        clip.duration = clip.duration.max(time);
                        clip.tracks[joint_index].rotations.push((
                            time,
                            Quat::from_xyzw(value[0], value[1], value[2], value[3]).normalize(),
                        ));
                    }
                }
                gltf::animation::util::ReadOutputs::Scales(values) => {
                    for (time, value) in times.into_iter().zip(values) {
                        clip.duration = clip.duration.max(time);
                        clip.tracks[joint_index]
                            .scales
                            .push((time, Vec3::from(value)));
                    }
                }
                gltf::animation::util::ReadOutputs::MorphTargetWeights(_) => {}
            }
        }

        if clip.duration <= 0.0 {
            return Err(format!("animation {} has no time range", clip.name));
        }
        let root_index = joint_names
            .iter()
            .position(|name| {
                let name = name.to_ascii_lowercase();
                name.contains("hips") || name == "root" || name.ends_with(":root")
            })
            .unwrap_or(0);
        clip.root_joint = root_index;
        if let Some(keys) = clip.tracks[root_index]
            .translations
            .first()
            .zip(clip.tracks[root_index].translations.last())
        {
            let first = keys.0.1;
            let last = keys.1.1;
            clip.root_stride = Vec2::new(last.x - first.x, last.z - first.z).length();
        }
        Ok(clip)
    }

    pub fn label(&self) -> &str {
        &self.name
    }

    pub fn sample(&self, joint_index: usize, bind: LocalTransform, time: f32) -> LocalTransform {
        let tracks = &self.tracks[joint_index];
        let mut translation = sample_vec3(&tracks.translations, bind.translation, time);
        if joint_index == self.root_joint {
            // Rapier owns world translation. Keep pelvis bounce, but do not
            // apply the clip's horizontal root motion a second time.
            translation.x = bind.translation.x;
            translation.z = bind.translation.z;
        }
        LocalTransform {
            translation,
            rotation: sample_quat(&tracks.rotations, bind.rotation, time),
            scale: sample_vec3(&tracks.scales, bind.scale, time),
        }
    }

    pub fn duration(&self) -> f32 {
        self.duration
    }

    pub fn root_stride(&self) -> f32 {
        self.root_stride
    }

    pub fn time_for_distance(&self, distance: f32, stride_length: f32) -> f32 {
        (distance / stride_length.max(0.001)).rem_euclid(1.0) * self.duration
    }
}

fn sample_vec3(keys: &[(f32, Vec3)], fallback: Vec3, time: f32) -> Vec3 {
    if keys.is_empty() {
        return fallback;
    }
    if keys.len() == 1 || time <= keys[0].0 {
        return keys[0].1;
    }
    for pair in keys.windows(2) {
        let (time_a, value_a) = pair[0];
        let (time_b, value_b) = pair[1];
        if time <= time_b {
            let amount = ((time - time_a) / (time_b - time_a).max(0.0001)).clamp(0.0, 1.0);
            return value_a.lerp(value_b, amount);
        }
    }
    keys.last().map(|(_, value)| *value).unwrap_or(fallback)
}

fn sample_quat(keys: &[(f32, Quat)], fallback: Quat, time: f32) -> Quat {
    if keys.is_empty() {
        return fallback;
    }
    if keys.len() == 1 || time <= keys[0].0 {
        return keys[0].1;
    }
    for pair in keys.windows(2) {
        let (time_a, value_a) = pair[0];
        let (time_b, value_b) = pair[1];
        if time <= time_b {
            let amount = ((time - time_a) / (time_b - time_a).max(0.0001)).clamp(0.0, 1.0);
            return value_a.slerp(value_b, amount).normalize();
        }
    }
    keys.last().map(|(_, value)| *value).unwrap_or(fallback)
}
