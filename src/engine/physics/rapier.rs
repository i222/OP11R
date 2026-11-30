//! Engine-owned physics service.

use glam::{Vec2, Vec3};
use rapier3d::prelude::*;
use winit::keyboard::{KeyCode, PhysicalKey};

use crate::{
    engine::contracts::{
        packets::{ColliderPacket, PhysicsPacket},
        surface::SurfaceRaster,
    },
    engine::physics::movement,
    engine::world::config::WorldConfig,
    engine::world::{WorldBounds, WorldDefinition},
};

pub const PLAYER_HEIGHT: f32 = 1.8;
pub const PLAYER_RADIUS: f32 = 0.28;
// Calibrated to the hydrated Walk clip: 1.353 m stride / 1.333 s cycle.
pub const PLAYER_SPEED: f32 = 1.0;
// Calibrated to the hydrated Run clip: 3.571 m stride / 0.667 s cycle.
pub const SPRINT_SPEED: f32 = 5.35;
pub const FIXED_DT: f32 = 1.0 / 60.0;

const PLAYER_HALF_HEIGHT: f32 = PLAYER_HEIGHT * 0.5;
const SNAP_TO_GROUND: f32 = 0.45;

#[derive(Clone, Copy, Debug)]
pub struct PlayerSnapshot {
    pub position: Vec3,
    pub velocity: Vec3,
    pub heading_yaw: f32,
    pub ground_point: Vec3,
    pub ray_length: f32,
    pub grounded: bool,
    pub sprinting: bool,
    pub backward: bool,
    pub fixed_steps: u64,
}

impl PlayerSnapshot {
    fn from_position(position: Vec3) -> Self {
        Self {
            position,
            velocity: Vec3::ZERO,
            heading_yaw: 0.0,
            ground_point: Vec3::new(position.x, position.y - PLAYER_HALF_HEIGHT, position.z),
            ray_length: PLAYER_HALF_HEIGHT + SNAP_TO_GROUND,
            grounded: false,
            sprinting: false,
            backward: false,
            fixed_steps: 0,
        }
    }
}

pub struct PhysicsState {
    world: PhysicsWorld,
    config: WorldConfig,
    player_body: RigidBodyHandle,
    player_collider: ColliderHandle,
    move_input: Vec2,
    left: bool,
    right: bool,
    forward: bool,
    backward: bool,
    sprinting: bool,
    initial_position: Vec3,
    heading_yaw: f32,
    accumulator: f32,
    snapshot: PlayerSnapshot,
    tree_collisions: Vec<ColliderPacket>,
}

impl PhysicsState {
    pub fn new(definition: WorldDefinition, physics_packet: &PhysicsPacket) -> Self {
        let surface = physics_packet.terrain().surface();
        let config = definition.config;
        let mut world = PhysicsWorld::new();
        world.integration_parameters.dt = FIXED_DT;
        world.integration_parameters.max_ccd_substeps = 2;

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
            let tree_collider = ColliderBuilder::capsule_y(collision.half_height, collision.radius)
                .translation(Vector::new(
                    collision.center.x,
                    collision.center.y,
                    collision.center.z,
                ))
                .friction(0.9)
                .restitution(0.0)
                .build();
            world
                .colliders
                .insert_with_parent(tree_collider, tree_body, &mut world.bodies);
        }

        let spawn = definition.spawn();
        let start_x = spawn.x;
        let start_y = surface.height_at(Vec2::new(start_x, spawn.z)) + PLAYER_HALF_HEIGHT;
        let player_body = world.bodies.insert(
            RigidBodyBuilder::dynamic()
                .translation(Vector::new(start_x, start_y, spawn.z))
                .lock_rotations()
                .ccd_enabled(true)
                .linear_damping(6.0)
                .build(),
        );
        let player_collider = world.colliders.insert_with_parent(
            ColliderBuilder::capsule_y(PLAYER_HALF_HEIGHT - PLAYER_RADIUS, PLAYER_RADIUS)
                .friction(0.8)
                .restitution(0.0)
                .build(),
            player_body,
            &mut world.bodies,
        );

        let position = Vec3::new(start_x, start_y, spawn.z);
        let mut state = Self {
            world,
            config,
            player_body,
            player_collider,
            move_input: Vec2::ZERO,
            left: false,
            right: false,
            forward: false,
            backward: false,
            sprinting: false,
            initial_position: position,
            heading_yaw: 0.0,
            accumulator: 0.0,
            snapshot: PlayerSnapshot::from_position(position),
            tree_collisions,
        };
        state.update_snapshot();
        state
    }

    pub fn set_key(&mut self, key: PhysicalKey, pressed: bool) -> bool {
        if matches!(
            key,
            PhysicalKey::Code(KeyCode::ShiftLeft | KeyCode::ShiftRight)
        ) {
            self.sprinting = pressed;
            return true;
        }
        match key {
            PhysicalKey::Code(KeyCode::KeyA) => self.right = pressed,
            PhysicalKey::Code(KeyCode::KeyD) => self.left = pressed,
            PhysicalKey::Code(KeyCode::KeyW) => self.forward = pressed,
            PhysicalKey::Code(KeyCode::KeyS) => self.backward = pressed,
            _ => return false,
        }

        self.move_input = Vec2::new(
            self.right as i8 as f32 - self.left as i8 as f32,
            self.forward as i8 as f32 - self.backward as i8 as f32,
        );
        true
    }

    pub fn set_move_input(&mut self, input: Vec2) {
        self.move_input = Vec2::new(input.x.clamp(-1.0, 1.0), input.y.clamp(-1.0, 1.0));
        self.left = false;
        self.right = false;
        self.forward = false;
        self.backward = false;
    }

    pub fn reset_player(&mut self) {
        let position = self.initial_position;
        if let Some(body) = self.world.bodies.get_mut(self.player_body) {
            body.set_translation(Vector::new(position.x, position.y, position.z), true);
            body.set_linvel(Vector::ZERO, true);
        }
        self.set_move_input(Vec2::ZERO);
        self.heading_yaw = 0.0;
        self.accumulator = 0.0;
        self.snapshot = PlayerSnapshot::from_position(position);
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

    pub fn collider_count(&self) -> usize {
        self.world.colliders.len()
    }

    pub fn camera_colliders(&self) -> &[ColliderPacket] {
        &self.tree_collisions
    }

    fn step_fixed(&mut self) {
        let avoidance_turn = self.obstacle_avoidance_turn();
        self.heading_yaw = movement::turn_heading(
            self.heading_yaw,
            self.move_input.x + avoidance_turn,
            FIXED_DT,
        );
        let world_direction = movement::forward_xz(self.heading_yaw) * self.move_input.y;
        if let Some(body) = self.world.bodies.get_mut(self.player_body) {
            let velocity = body.linvel();
            body.set_linvel(
                Vector::new(
                    world_direction.x
                        * if self.sprinting {
                            SPRINT_SPEED
                        } else {
                            PLAYER_SPEED
                        },
                    velocity.y,
                    world_direction.y
                        * if self.sprinting {
                            SPRINT_SPEED
                        } else {
                            PLAYER_SPEED
                        },
                ),
                true,
            );
        }

        self.world.step();
        self.resolve_tree_penetration();
        self.snapshot.fixed_steps += 1;
        self.update_snapshot();
    }

    fn obstacle_avoidance_turn(&self) -> f32 {
        if self.move_input.y <= 0.05 {
            return 0.0;
        }

        let position = Vec2::new(self.snapshot.position.x, self.snapshot.position.z);
        let forward = movement::forward_xz(self.heading_yaw).normalize_or_zero();
        if forward.length_squared() < 0.0001 {
            return 0.0;
        }
        let right = Vec2::new(forward.y, -forward.x);
        let lookahead = if self.sprinting { 6.0 } else { 3.8 };
        let mut nearest = None;

        for collision in &self.tree_collisions {
            let center = Vec2::new(collision.center.x, collision.center.z);
            let offset = center - position;
            let along = offset.dot(forward);
            let lateral = offset.dot(right);
            let corridor = collision.radius + PLAYER_RADIUS + 0.55;
            if along < -0.35 || along > lookahead || lateral.abs() > corridor {
                continue;
            }

            if nearest
                .as_ref()
                .map(|(distance, _): &(f32, f32)| along < *distance)
                .unwrap_or(true)
            {
                nearest = Some((along, lateral));
            }
        }

        let Some((_, lateral)) = nearest else {
            return 0.0;
        };

        let preferred_side = if lateral > 0.05 { -1.0 } else { 1.0 };
        let sides = [preferred_side, -preferred_side];
        for side in sides {
            let obstacle = self
                .tree_collisions
                .iter()
                .filter_map(|collision| {
                    let center = Vec2::new(collision.center.x, collision.center.z);
                    let offset = center - position;
                    let along = offset.dot(forward);
                    let side_lateral = offset.dot(right);
                    let corridor = collision.radius + PLAYER_RADIUS + 0.55;
                    (along >= -0.35 && along <= lookahead && side_lateral.abs() <= corridor)
                        .then_some((along, collision))
                })
                .min_by(|left, right| left.0.total_cmp(&right.0))
                .map(|(_, collision)| collision);

            let Some(obstacle) = obstacle else {
                continue;
            };
            let clearance = obstacle.radius + PLAYER_RADIUS + 0.38;
            let bypass_point = Vec2::new(obstacle.center.x, obstacle.center.z)
                + right * side * clearance
                + forward * 0.35;
            if self.bypass_point_is_clear(bypass_point) {
                return side;
            }
        }

        0.0
    }

    fn bypass_point_is_clear(&self, point: Vec2) -> bool {
        let bounds = WorldBounds::from_config(self.config);
        let edge = bounds.playable_extent() - PLAYER_RADIUS - 0.10;
        if !bounds.contains(point) || point.x.abs() > edge || point.y.abs() > edge {
            return false;
        }

        self.tree_collisions.iter().all(|collision| {
            let center = Vec2::new(collision.center.x, collision.center.z);
            point.distance(center) >= collision.radius + PLAYER_RADIUS + 0.22
        })
    }

    fn resolve_tree_penetration(&mut self) {
        let tree_collisions = self.tree_collisions.clone();
        for collision in tree_collisions {
            self.resolve_tree_collision(collision);
        }
    }

    fn resolve_tree_collision(&mut self, collision: ColliderPacket) {
        let Some(body) = self.world.bodies.get_mut(self.player_body) else {
            return;
        };
        let position = body.translation();
        let player_bottom = position.y - PLAYER_HALF_HEIGHT;
        let player_top = position.y + PLAYER_HALF_HEIGHT;
        let tree_bottom = collision.center.y - collision.half_height - collision.radius;
        let tree_top = collision.center.y + collision.half_height + collision.radius;
        if player_top <= tree_bottom || player_bottom >= tree_top {
            return;
        }

        let horizontal = Vec2::new(
            position.x - collision.center.x,
            position.z - collision.center.z,
        );
        let distance = horizontal.length();
        let minimum_distance = collision.radius + PLAYER_RADIUS + 0.02;
        if distance >= minimum_distance {
            return;
        }

        let normal = if distance > 0.0001 {
            horizontal / distance
        } else {
            let desired = -movement::forward_xz(self.heading_yaw) * self.move_input.y;
            if desired.length_squared() > 0.0001 {
                desired.normalize()
            } else {
                Vec2::X
            }
        };
        let corrected = normal * minimum_distance;
        body.set_translation(
            Vector::new(
                collision.center.x + corrected.x,
                position.y,
                collision.center.z + corrected.y,
            ),
            true,
        );

        let velocity = body.linvel();
        let inward_speed = velocity.x * normal.x + velocity.z * normal.y;
        if inward_speed < 0.0 {
            body.set_linvel(
                Vector::new(
                    velocity.x - normal.x * inward_speed,
                    velocity.y,
                    velocity.z - normal.y * inward_speed,
                ),
                true,
            );
        }
    }

    fn update_snapshot(&mut self) {
        let Some(body) = self.world.bodies.get(self.player_body) else {
            return;
        };
        let translation = body.translation();
        let velocity = body.linvel();
        let position = Vec3::new(translation.x, translation.y, translation.z);

        let query = self.world.broad_phase.as_query_pipeline(
            self.world.narrow_phase.query_dispatcher(),
            &self.world.bodies,
            &self.world.colliders,
            QueryFilter::default().exclude_collider(self.player_collider),
        );
        let ray = Ray::new(
            Vector::new(translation.x, translation.y, translation.z),
            Vector::new(0.0, -1.0, 0.0),
        );
        let max_ray_length = PLAYER_HALF_HEIGHT + SNAP_TO_GROUND;
        let hit = query.cast_ray(&ray, max_ray_length, true);
        let ray_length = hit.map(|(_, toi)| toi).unwrap_or(max_ray_length);
        let ground_y = translation.y - ray_length;

        self.snapshot.position = position;
        self.snapshot.velocity = Vec3::new(velocity.x, velocity.y, velocity.z);
        self.snapshot.heading_yaw = self.heading_yaw;
        self.snapshot.ground_point = Vec3::new(translation.x, ground_y, translation.z);
        self.snapshot.ray_length = ray_length;
        self.snapshot.grounded = hit.is_some() && ray_length <= PLAYER_HALF_HEIGHT + 0.08;
        self.snapshot.sprinting = self.sprinting;
        self.snapshot.backward = self.move_input.y < -0.05
            && Vec2::new(velocity.x, velocity.z).length_squared() > 0.0025;
    }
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
            .translation(Vector::new(translation.x, translation.y, translation.z))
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
    use glam::{Vec2, Vec3};

    use super::{FIXED_DT, PLAYER_HALF_HEIGHT, PLAYER_RADIUS, PhysicsState};
    use crate::engine::{
        contracts::{ColliderPacket, ObjectId, PhysicsPacket, SurfaceField},
        world::WorldDefinition,
    };

    #[test]
    fn player_stays_outside_tree_collider_while_moving_forward() {
        let definition = WorldDefinition::autumn_stage1();
        let surface_field = SurfaceField::from_config(definition.config);
        let surface = surface_field.rasterize(definition.config.surface_resolution);
        let tree_ground = Vec2::ZERO;
        let tree_height = surface.height_at(tree_ground);
        let tree_radius = 0.5;
        let tree_half_height = 2.0;
        let tree_center = Vec3::new(tree_ground.x, tree_height + tree_half_height, tree_ground.y);
        let physics_packet = PhysicsPacket::from_parts(
            surface.clone(),
            vec![ColliderPacket {
                object_id: ObjectId(0),
                center: tree_center,
                half_height: tree_half_height,
                radius: tree_radius,
            }],
        );
        let mut physics = PhysicsState::new(definition, &physics_packet);
        let player_ground = Vec2::new(0.0, -3.0);
        let player_height = surface.height_at(player_ground) + PLAYER_HALF_HEIGHT;
        if let Some(body) = physics.world.bodies.get_mut(physics.player_body) {
            body.set_translation(
                rapier3d::prelude::Vector::new(player_ground.x, player_height, player_ground.y),
                true,
            );
        }
        physics.update_snapshot();
        physics.set_move_input(Vec2::new(0.0, 1.0));

        let minimum_distance = tree_radius + PLAYER_RADIUS + 0.02;
        for _ in 0..240 {
            physics.step(FIXED_DT);
            let position = physics.snapshot().position;
            let distance = Vec2::new(position.x, position.z).distance(tree_ground);
            assert!(
                distance >= minimum_distance - 0.001,
                "player entered tree collider: distance={distance:.4}"
            );
        }
    }
}
