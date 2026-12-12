//! Engine-owned physics service.
//!
//! Static world colliders (terrain, boundary walls and tree cylinders) live in
//! one Rapier world. The wanderer is a kinematic capsule. The character
//! controller in `controller.rs` moves it, and the rules in `locomotion.rs`
//! decide what he asks for each fixed step.

use std::f32::consts::PI;

use glam::{Vec2, Vec3};
use rapier3d::{
    control::{EffectiveCharacterMovement, KinematicCharacterController},
    prelude::*,
};
use winit::keyboard::{KeyCode, PhysicalKey};

use crate::{
    engine::contracts::{
        packets::{ColliderPacket, PhysicsPacket},
        surface::SurfaceRaster,
    },
    engine::physics::{
        controller,
        locomotion::{Control, Locomotion, LocomotionSnapshot},
    },
    engine::world::{WorldDefinition, config::WorldConfig},
};

pub const PLAYER_HEIGHT: f32 = 1.8;
pub const PLAYER_RADIUS: f32 = 0.28;
pub const FIXED_DT: f32 = 1.0 / 60.0;

const PLAYER_HALF_HEIGHT: f32 = PLAYER_HEIGHT * 0.5;
/// Reference leash: beyond this way distance he is sent back to START (`src/main.js`).
const LEASH_WAY_DISTANCE: f32 = 78.0;
/// Reference respawn: feet this far below the terrain also send him back.
const RESPAWN_DEPTH: f32 = 6.0;

#[derive(Clone, Copy, Debug)]
pub struct PlayerSnapshot {
    pub position: Vec3,
    pub velocity: Vec3,
    /// Locomotion speed in m/s: the ramped gait speed, as the reference `player.speed`.
    pub speed: f32,
    pub heading_yaw: f32,
    pub ground_point: Vec3,
    pub ray_length: f32,
    pub grounded: bool,
    pub sprinting: bool,
    pub backward: bool,
    pub fixed_steps: u64,
}

impl PlayerSnapshot {
    fn from_position(position: Vec3, heading_yaw: f32) -> Self {
        Self {
            position,
            velocity: Vec3::ZERO,
            speed: 0.0,
            heading_yaw,
            ground_point: Vec3::new(position.x, position.y - PLAYER_HALF_HEIGHT, position.z),
            ray_length: PLAYER_HALF_HEIGHT + controller::SNAP_TO_GROUND,
            grounded: false,
            sprinting: false,
            backward: false,
            fixed_steps: 0,
        }
    }
}

/// The Q gait cycle: run is the default, then walk, then sprint.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum GaitMode {
    #[default]
    Run,
    Walk,
    Sprint,
}

impl GaitMode {
    fn next(self) -> Self {
        match self {
            Self::Run => Self::Walk,
            Self::Walk => Self::Sprint,
            Self::Sprint => Self::Run,
        }
    }

    /// The walk and sprint requests for one step. Holding Alt walks and holding Shift
    /// sprints, and either hold overrides the cycle while it is down. Walk still beats
    /// sprint when both are held, as the controller has always done.
    fn flags(self, walk_held: bool, sprint_held: bool) -> (bool, bool) {
        let walk = walk_held || (!sprint_held && self == Self::Walk);
        let sprint = sprint_held || (!walk_held && self == Self::Sprint);
        (walk, sprint)
    }
}

/// Held keys and toggles that feed the player controls.
#[derive(Clone, Copy, Debug, Default)]
struct Keys {
    forward: bool,
    back: bool,
    left: bool,
    right: bool,
    sprint: bool,
    walk_held: bool,
    gait: GaitMode,
    gait_held: bool,
    strafe_key: bool,
    strafe_mouse: bool,
    jump_held: bool,
    jump_pressed: bool,
}

pub struct PhysicsState {
    world: PhysicsWorld,
    config: WorldConfig,
    terrain: SurfaceRaster,
    player_body: RigidBodyHandle,
    player_collider: ColliderHandle,
    controller: KinematicCharacterController,
    locomotion: Locomotion,
    keys: Keys,
    /// Camera-relative request: `x` right, `y` forward.
    move_input: Vec2,
    /// Direction the camera looks, in the heading convention (camera yaw + π).
    look_yaw: f32,
    spawn_position: Vec3,
    spawn_heading: f32,
    accumulator: f32,
    velocity: Vec3,
    snapshot: PlayerSnapshot,
    tree_collisions: Vec<ColliderPacket>,
}

impl PhysicsState {
    pub fn new(definition: WorldDefinition, physics_packet: &PhysicsPacket) -> Self {
        let surface = physics_packet.terrain().surface();
        let config = definition.config;
        let mut world = PhysicsWorld::new();
        world.integration_parameters.dt = FIXED_DT;

        let terrain_body = world.bodies.insert(RigidBodyBuilder::fixed().build());
        let terrain_collider =
            ColliderBuilder::trimesh(terrain_vertices(surface, config), terrain_indices(config))
                .expect("terrain collider mesh must be valid")
                .friction(0.9)
                .build();
        world
            .colliders
            .insert_with_parent(terrain_collider, terrain_body, &mut world.bodies);
        add_boundary_colliders(&mut world, config);

        let tree_collisions = physics_packet.tree_colliders().to_vec();
        let tree_body = world.bodies.insert(RigidBodyBuilder::fixed().build());
        for collision in &tree_collisions {
            let tree_collider = ColliderBuilder::cylinder(collision.half_height, collision.radius)
                .translation(to_vector(collision.center))
                .friction(0.9)
                .restitution(0.0)
                .build();
            world
                .colliders
                .insert_with_parent(tree_collider, tree_body, &mut world.bodies);
        }

        let spawn = definition.spawn();
        let spawn_position = Vec3::new(
            spawn.x,
            surface.height_at(Vec2::new(spawn.x, spawn.z))
                + PLAYER_HALF_HEIGHT
                + controller::OFFSET,
            spawn.z,
        );
        let player_body = world.bodies.insert(
            RigidBodyBuilder::kinematic_position_based()
                .translation(to_vector(spawn_position))
                .build(),
        );
        let player_collider = world.colliders.insert_with_parent(
            ColliderBuilder::capsule_y(PLAYER_HALF_HEIGHT - PLAYER_RADIUS, PLAYER_RADIUS)
                .friction(0.0)
                .restitution(0.0)
                .build(),
            player_body,
            &mut world.bodies,
        );
        // Builds the broad phase, so the first controller move sees the terrain.
        world.step();

        let mut state = Self {
            world,
            config,
            terrain: surface.clone(),
            player_body,
            player_collider,
            controller: controller::character_controller(),
            locomotion: Locomotion::new(spawn.heading_yaw),
            keys: Keys::default(),
            move_input: Vec2::ZERO,
            look_yaw: spawn.heading_yaw,
            spawn_position,
            spawn_heading: spawn.heading_yaw,
            accumulator: 0.0,
            velocity: Vec3::ZERO,
            snapshot: PlayerSnapshot::from_position(spawn_position, spawn.heading_yaw),
            tree_collisions,
        };
        state.update_snapshot();
        state
    }

    /// Routes a key press or release. Returns `false` for keys that belong to
    /// the rest of the application.
    ///
    /// WASD and the arrows move camera-relative, Shift sprints and Alt walks while
    /// held, Q cycles run, walk and sprint, F strafes, and Space jumps.
    pub fn set_key(&mut self, key: PhysicalKey, pressed: bool) -> bool {
        let PhysicalKey::Code(code) = key else {
            return false;
        };
        let moves = match code {
            KeyCode::KeyW | KeyCode::ArrowUp => {
                self.keys.forward = pressed;
                true
            }
            KeyCode::KeyS | KeyCode::ArrowDown => {
                self.keys.back = pressed;
                true
            }
            KeyCode::KeyA | KeyCode::ArrowLeft => {
                self.keys.left = pressed;
                true
            }
            KeyCode::KeyD | KeyCode::ArrowRight => {
                self.keys.right = pressed;
                true
            }
            KeyCode::ShiftLeft | KeyCode::ShiftRight => {
                self.keys.sprint = pressed;
                false
            }
            KeyCode::AltLeft | KeyCode::AltRight => {
                self.keys.walk_held = pressed;
                false
            }
            KeyCode::KeyQ => {
                // Step the cycle on the press, not on key repeat while it is held.
                if pressed && !self.keys.gait_held {
                    self.keys.gait = self.keys.gait.next();
                }
                self.keys.gait_held = pressed;
                false
            }
            KeyCode::KeyF => {
                self.keys.strafe_key = pressed;
                false
            }
            KeyCode::Space => {
                // Jump on the press, not while the key is held.
                if pressed && !self.keys.jump_held {
                    self.keys.jump_pressed = true;
                }
                self.keys.jump_held = pressed;
                false
            }
            _ => return false,
        };
        if moves {
            self.update_move_input();
        }
        true
    }

    /// Right mouse button held: strafe. The reference requires pointer lock for
    /// this, which the window does not have yet.
    pub fn set_mouse_strafe(&mut self, held: bool) {
        self.keys.strafe_mouse = held;
    }

    /// Tells the controller where the camera looks. Movement is relative to
    /// this direction, so the camera yaw is the single source of truth.
    pub fn set_camera_yaw(&mut self, camera_yaw: f32) {
        self.look_yaw = camera_yaw + PI;
    }

    pub fn set_move_input(&mut self, input: Vec2) {
        self.move_input = Vec2::new(input.x.clamp(-1.0, 1.0), input.y.clamp(-1.0, 1.0));
        self.keys.forward = false;
        self.keys.back = false;
        self.keys.left = false;
        self.keys.right = false;
    }

    /// Replay start: back at START facing the spawn heading, at rest.
    pub fn reset_player(&mut self) {
        self.locomotion = Locomotion::new(self.spawn_heading);
        self.set_move_input(Vec2::ZERO);
        self.accumulator = 0.0;
        self.velocity = Vec3::ZERO;
        self.teleport(self.spawn_position);
        self.snapshot = PlayerSnapshot::from_position(self.spawn_position, self.spawn_heading);
        self.update_snapshot();
    }

    pub fn step(&mut self, dt: f32) {
        self.accumulator = (self.accumulator + dt.min(0.1)).min(0.25);
        while self.accumulator >= FIXED_DT {
            self.step_fixed();
            self.accumulator -= FIXED_DT;
        }
    }

    pub fn snapshot(&self) -> PlayerSnapshot {
        self.snapshot
    }

    /// Plain locomotion telemetry for the character animator.  This keeps the
    /// animation boundary independent from the Rapier world and its handles.
    pub fn locomotion_snapshot(&self) -> LocomotionSnapshot {
        let mut telemetry = self.locomotion.animation_snapshot();
        let (walk, sprint) = self.gait_flags();
        telemetry.walk = walk;
        telemetry.sprint = sprint;
        telemetry
    }

    pub fn collider_count(&self) -> usize {
        self.world.colliders.len()
    }

    pub fn camera_colliders(&self) -> &[ColliderPacket] {
        &self.tree_collisions
    }

    fn update_move_input(&mut self) {
        self.move_input = Vec2::new(
            self.keys.right as i8 as f32 - self.keys.left as i8 as f32,
            self.keys.forward as i8 as f32 - self.keys.back as i8 as f32,
        );
    }

    /// Walk and sprint requests for this step, from the held keys and the gait cycle.
    fn gait_flags(&self) -> (bool, bool) {
        self.keys.gait.flags(self.keys.walk_held, self.keys.sprint)
    }

    fn control(&mut self) -> Control {
        let (walk, sprint) = self.gait_flags();
        Control {
            move_input: self.move_input,
            sprint,
            walk,
            strafe: self.keys.strafe_key || self.keys.strafe_mouse,
            jump: std::mem::take(&mut self.keys.jump_pressed),
        }
    }

    fn step_fixed(&mut self) {
        let control = self.control();
        let planned = self.locomotion.plan(FIXED_DT, control, self.look_yaw);
        let movement = self.move_character(planned * FIXED_DT);
        let moved = to_vec3(movement.translation);
        self.locomotion.commit(FIXED_DT, moved, movement.grounded);
        self.velocity = moved / FIXED_DT;
        self.move_body_by(movement.translation);

        self.world.step();
        self.snapshot.fixed_steps += 1;
        if needs_respawn(self.position(), self.ground_height(), self.config) {
            self.respawn();
        }
        self.update_snapshot();
    }

    /// Asks the character controller how far the capsule can go this step.
    fn move_character(&self, desired: Vec3) -> EffectiveCharacterMovement {
        let body = self
            .world
            .bodies
            .get(self.player_body)
            .expect("player body is registered");
        let pose = *body.position();
        let shape = self
            .world
            .colliders
            .get(self.player_collider)
            .expect("player collider is registered")
            .shape();
        let queries = self.world.broad_phase.as_query_pipeline(
            self.world.narrow_phase.query_dispatcher(),
            &self.world.bodies,
            &self.world.colliders,
            QueryFilter::default().exclude_collider(self.player_collider),
        );
        self.controller
            .move_shape(FIXED_DT, &queries, shape, &pose, to_vector(desired), |_| {})
    }

    fn move_body_by(&mut self, translation: Vector) {
        if let Some(body) = self.world.bodies.get_mut(self.player_body) {
            let current = body.translation();
            body.set_next_kinematic_translation(current + translation);
        }
    }

    fn respawn(&mut self) {
        self.teleport(self.spawn_position);
        self.locomotion.respawn();
        self.velocity = Vec3::ZERO;
        self.update_snapshot();
    }

    fn teleport(&mut self, position: Vec3) {
        if let Some(body) = self.world.bodies.get_mut(self.player_body) {
            body.set_translation(to_vector(position), true);
            body.set_next_kinematic_translation(to_vector(position));
        }
    }

    fn position(&self) -> Vec3 {
        self.world
            .bodies
            .get(self.player_body)
            .map(|body| to_vec3(body.translation()))
            .unwrap_or(Vec3::ZERO)
    }

    fn ground_height(&self) -> f32 {
        let position = self.position();
        self.terrain.height_at(Vec2::new(position.x, position.z))
    }

    fn update_snapshot(&mut self) {
        let Some(body) = self.world.bodies.get(self.player_body) else {
            return;
        };
        let translation = body.translation();
        let query = self.world.broad_phase.as_query_pipeline(
            self.world.narrow_phase.query_dispatcher(),
            &self.world.bodies,
            &self.world.colliders,
            QueryFilter::default().exclude_collider(self.player_collider),
        );
        let ray = Ray::new(translation, Vector::new(0.0, -1.0, 0.0));
        let max_ray_length = PLAYER_HALF_HEIGHT + controller::SNAP_TO_GROUND;
        let hit = query.cast_ray(&ray, max_ray_length, true);
        let ray_length = hit.map(|(_, toi)| toi).unwrap_or(max_ray_length);
        let ground_y = translation.y - ray_length;
        let horizontal_speed = Vec2::new(self.velocity.x, self.velocity.z).length();

        self.snapshot.position = to_vec3(translation);
        self.snapshot.velocity = self.velocity;
        self.snapshot.speed = self.locomotion.speed();
        self.snapshot.heading_yaw = self.locomotion.heading();
        self.snapshot.ground_point = Vec3::new(translation.x, ground_y, translation.z);
        self.snapshot.ray_length = ray_length;
        self.snapshot.grounded = self.locomotion.grounded();
        self.snapshot.sprinting = self.keys.sprint;
        self.snapshot.backward = self.move_input.y < -0.05 && horizontal_speed > 0.05;
    }
}

/// Reference leash and respawn (`src/main.js`, `tick`): far from the way, or
/// well below the ground, he starts again at START.
fn needs_respawn(position: Vec3, ground_height: f32, config: WorldConfig) -> bool {
    let feet = position.y - PLAYER_HALF_HEIGHT;
    config.way_distance(position.x, position.z) > LEASH_WAY_DISTANCE
        || feet < ground_height - RESPAWN_DEPTH
}

fn to_vector(value: Vec3) -> Vector {
    Vector::new(value.x, value.y, value.z)
}

fn to_vec3(value: Vector) -> Vec3 {
    Vec3::new(value.x, value.y, value.z)
}

fn terrain_vertices(surface: &SurfaceRaster, config: WorldConfig) -> Vec<Vector> {
    let cells = config.terrain_cells;
    let side = cells + 1;
    let step = surface.extent() * 2.0 / cells as f32;
    let mut vertices = Vec::with_capacity(side * side);

    for z_index in 0..=cells {
        let z = -surface.extent() + z_index as f32 * step;
        for x_index in 0..=cells {
            let x = -surface.extent() + x_index as f32 * step;
            vertices.push(Vector::new(x, surface.height_at(Vec2::new(x, z)), z));
        }
    }

    vertices
}

fn add_boundary_colliders(world: &mut PhysicsWorld, config: WorldConfig) {
    // Keep the player inside the authored/playable area while the terrain
    // render field continues farther out for camera coverage.
    let edge = config.physics_extent;
    let thickness = 0.35;
    let half_height = 8.0;
    let boundary_body = world.bodies.insert(RigidBodyBuilder::fixed().build());

    let walls = [
        (
            Vec3::new(-edge, 0.0, 0.0),
            Vec3::new(thickness, half_height, edge + thickness),
        ),
        (
            Vec3::new(edge, 0.0, 0.0),
            Vec3::new(thickness, half_height, edge + thickness),
        ),
        (
            Vec3::new(0.0, 0.0, -edge),
            Vec3::new(edge + thickness, half_height, thickness),
        ),
        (
            Vec3::new(0.0, 0.0, edge),
            Vec3::new(edge + thickness, half_height, thickness),
        ),
    ];

    for (translation, half_extents) in walls {
        let collider = ColliderBuilder::cuboid(half_extents.x, half_extents.y, half_extents.z)
            .translation(to_vector(translation))
            .friction(0.9)
            .restitution(0.0)
            .build();
        world
            .colliders
            .insert_with_parent(collider, boundary_body, &mut world.bodies);
    }
}

fn terrain_indices(config: WorldConfig) -> Vec<[u32; 3]> {
    let cells = config.terrain_cells;
    let side = cells + 1;
    let mut indices = Vec::with_capacity(cells * cells * 2);

    for z_index in 0..cells {
        for x_index in 0..cells {
            let southwest = (z_index * side + x_index) as u32;
            let southeast = southwest + 1;
            let northwest = southwest + side as u32;
            let northeast = northwest + 1;
            indices.push([southwest, southeast, northeast]);
            indices.push([southwest, northeast, northwest]);
        }
    }

    indices
}

#[cfg(test)]
mod tests {
    use std::f32::consts::PI;

    use glam::{Vec2, Vec3};
    use winit::keyboard::{KeyCode, PhysicalKey};

    use super::{FIXED_DT, PLAYER_HALF_HEIGHT, PLAYER_RADIUS, PhysicsState, needs_respawn};
    use crate::engine::{
        contracts::{ColliderPacket, ObjectId, PhysicsPacket, SurfaceField},
        world::{WorldDefinition, config::AUTUMN_WORLD_CONFIG},
    };

    const TREE_RADIUS: f32 = 0.5;
    const TREE_HALF_HEIGHT: f32 = 5.0;

    /// A stage 1 world with one cylinder tree at the origin.
    fn tree_world() -> (PhysicsState, crate::engine::contracts::SurfaceRaster) {
        let definition = WorldDefinition::autumn_stage1();
        let surface_field = SurfaceField::from_config(definition.config);
        let surface = surface_field.rasterize(definition.config.surface_resolution);
        let ground = surface.height_at(Vec2::ZERO);
        let physics_packet = PhysicsPacket::from_parts(
            surface.clone(),
            vec![ColliderPacket {
                object_id: ObjectId(0),
                center: Vec3::new(0.0, ground + 4.5, 0.0),
                half_height: TREE_HALF_HEIGHT,
                radius: TREE_RADIUS,
            }],
        );
        let physics = PhysicsState::new(definition, &physics_packet);
        (physics, surface)
    }

    /// Places the wanderer on the ground at `(x, z)`, at rest.
    fn place(
        physics: &mut PhysicsState,
        surface: &crate::engine::contracts::SurfaceRaster,
        x: f32,
        z: f32,
    ) {
        let y = surface.height_at(Vec2::new(x, z)) + PLAYER_HALF_HEIGHT + 0.02;
        physics.teleport(Vec3::new(x, y, z));
        physics.update_snapshot();
    }

    fn horizontal_distance(position: Vec3, from: Vec2) -> f32 {
        Vec2::new(position.x, position.z).distance(from)
    }

    #[test]
    fn q_cycles_run_walk_and_sprint_and_holds_override() {
        let (mut physics, _) = tree_world();
        // (walk, sprint) as the controller and the animator see them.
        let gait = |physics: &PhysicsState| {
            let telemetry = physics.locomotion_snapshot();
            (telemetry.walk, telemetry.sprint)
        };
        let press = |physics: &mut PhysicsState, code: KeyCode, pressed: bool| {
            physics.set_key(PhysicalKey::Code(code), pressed);
        };
        assert_eq!(gait(&physics), (false, false), "run is the default");
        press(&mut physics, KeyCode::KeyQ, true);
        assert_eq!(gait(&physics), (true, false), "Q goes to walk");
        press(&mut physics, KeyCode::KeyQ, true);
        assert_eq!(gait(&physics), (true, false), "key repeat does not cycle");
        press(&mut physics, KeyCode::KeyQ, false);
        assert_eq!(gait(&physics), (true, false), "releasing Q does not cycle");
        press(&mut physics, KeyCode::ShiftLeft, true);
        assert_eq!(
            gait(&physics),
            (false, true),
            "held Shift sprints over walk"
        );
        press(&mut physics, KeyCode::ShiftLeft, false);
        assert_eq!(gait(&physics), (true, false), "walk resumes after Shift");
        press(&mut physics, KeyCode::KeyQ, true);
        assert_eq!(
            gait(&physics),
            (false, true),
            "the next press goes to sprint"
        );
        press(&mut physics, KeyCode::KeyQ, false);
        press(&mut physics, KeyCode::AltLeft, true);
        assert_eq!(gait(&physics), (true, false), "held Alt walks over sprint");
        press(&mut physics, KeyCode::AltLeft, false);
        assert_eq!(gait(&physics), (false, true), "sprint resumes after Alt");
        press(&mut physics, KeyCode::KeyQ, true);
        assert_eq!(gait(&physics), (false, false), "the cycle returns to run");
    }

    #[test]
    fn player_stays_outside_tree_collider_while_moving_forward() {
        let (mut physics, surface) = tree_world();
        place(&mut physics, &surface, 0.0, -3.0);
        // Camera looks along +z, so forward is +z.
        physics.set_camera_yaw(-PI);
        physics.set_move_input(Vec2::new(0.0, 1.0));

        let minimum_distance = TREE_RADIUS + PLAYER_RADIUS + 0.02;
        for _ in 0..240 {
            physics.step(FIXED_DT);
            let position = physics.snapshot().position;
            let distance = horizontal_distance(position, Vec2::ZERO);
            assert!(
                distance >= minimum_distance - 0.001,
                "player entered tree collider: distance={distance:.4}"
            );
        }
    }

    #[test]
    fn sustained_push_into_a_trunk_never_penetrates_it() {
        let (mut physics, surface) = tree_world();
        place(&mut physics, &surface, 0.0, -2.0);
        physics.set_camera_yaw(-PI);
        physics.set_move_input(Vec2::new(0.0, 1.0));

        let minimum_distance = TREE_RADIUS + PLAYER_RADIUS;
        for _ in 0..600 {
            physics.step(FIXED_DT);
            let distance = horizontal_distance(physics.snapshot().position, Vec2::ZERO);
            assert!(
                distance >= minimum_distance - 0.02,
                "penetrated: {distance:.4}"
            );
        }
    }

    #[test]
    fn walking_into_a_trunk_at_an_angle_slides_past_it() {
        let (mut physics, surface) = tree_world();
        place(&mut physics, &surface, 0.6, -3.0);
        physics.set_camera_yaw(-PI);
        physics.set_move_input(Vec2::new(0.0, 1.0));

        for _ in 0..360 {
            physics.step(FIXED_DT);
        }
        let position = physics.snapshot().position;
        assert!(
            position.z > 1.0,
            "did not slide past the trunk: {position:?}"
        );
    }

    #[test]
    fn camera_relative_forward_moves_away_from_the_camera() {
        let (mut physics, surface) = tree_world();
        place(&mut physics, &surface, -6.0, 6.0);
        // The camera looks along +x, so forward is +x.
        physics.set_camera_yaw(-PI / 2.0);
        physics.set_key(PhysicalKey::Code(KeyCode::KeyW), true);

        for _ in 0..60 {
            physics.step(FIXED_DT);
        }
        // He turns toward the camera's forward during the first step, so the
        // first second covers less ground than a straight run would.
        let position = physics.snapshot().position;
        assert!(
            position.x > -6.0 + 2.0,
            "did not move forward: {position:?}"
        );
        assert!(
            (position.z - 6.0).abs() < 1.0,
            "drifted sideways: {position:?}"
        );
    }

    #[test]
    fn leash_and_fall_rules_send_him_back_only_when_lost() {
        let config = AUTUMN_WORLD_CONFIG;
        let standing = Vec3::new(0.0, 10.0 + PLAYER_HALF_HEIGHT, 78.0);
        assert!(!needs_respawn(standing, 10.0, config));

        let far_from_the_way = Vec3::new(120.0, 10.0 + PLAYER_HALF_HEIGHT, 0.0);
        assert!(needs_respawn(far_from_the_way, 10.0, config));

        let fallen = Vec3::new(0.0, 3.0 + PLAYER_HALF_HEIGHT, 0.0);
        assert!(
            needs_respawn(fallen, 10.0, config),
            "six metres below the ground"
        );

        let just_above = Vec3::new(0.0, 4.5 + PLAYER_HALF_HEIGHT, 0.0);
        assert!(!needs_respawn(just_above, 10.0, config));
    }

    #[test]
    fn respawn_returns_to_start_and_keeps_the_heading() {
        let (mut physics, surface) = tree_world();
        place(&mut physics, &surface, -6.0, 6.0);
        physics.set_camera_yaw(0.8);
        physics.set_key(PhysicalKey::Code(KeyCode::KeyW), true);
        for _ in 0..120 {
            physics.step(FIXED_DT);
        }
        let turned = physics.snapshot().heading_yaw;
        assert!((turned - 0.0).abs() > 0.05, "heading did not change");

        physics.respawn();
        let snapshot = physics.snapshot();
        assert!(
            (snapshot.heading_yaw - turned).abs() < 1e-6,
            "respawn reset the yaw"
        );
        assert_eq!(snapshot.speed, 0.0);
    }

    #[test]
    fn reset_player_faces_the_spawn_heading() {
        let (mut physics, _) = tree_world();
        physics.set_camera_yaw(1.2);
        physics.set_key(PhysicalKey::Code(KeyCode::KeyW), true);
        for _ in 0..30 {
            physics.step(FIXED_DT);
        }
        physics.reset_player();
        assert!((physics.snapshot().heading_yaw - 0.0).abs() < 1e-6);
    }
}
