//! Kinematic character controller settings for the wanderer.
//!
//! The values come from the reference controller in `src/figure/player.js`.
//! Rapier resolves steps, slopes, ground snap and sliding. The locomotion model
//! only asks for a desired translation each step.

use rapier3d::{
    control::{CharacterAutostep, CharacterLength, KinematicCharacterController},
    prelude::Vector,
};

/// Gap kept between the capsule and any surface (reference `createCharacterController(0.02)`).
pub const OFFSET: f32 = 0.02;
/// Highest step taken without a jump (reference `enableAutostep(0.3, …)`).
pub const STEP_HEIGHT: f32 = 0.3;
/// Narrowest ledge that counts as a step (reference `enableAutostep(…, 0.12, …)`).
pub const STEP_MIN_WIDTH: f32 = 0.12;
/// Ground snap on downhill slopes and stairs (reference `enableSnapToGround(0.45)`).
pub const SNAP_TO_GROUND: f32 = 0.45;
/// Steepest slope he can climb, in degrees (reference `maxSlopeDeg`).
pub const MAX_SLOPE_CLIMB_DEG: f32 = 46.0;
/// Slopes steeper than this slide back down, in degrees (reference `maxSlopeDeg + 6`).
pub const MIN_SLOPE_SLIDE_DEG: f32 = 52.0;

/// Builds the controller used for every player move.
pub fn character_controller() -> KinematicCharacterController {
    KinematicCharacterController {
        up: Vector::Y,
        offset: CharacterLength::Absolute(OFFSET),
        slide: true,
        autostep: Some(CharacterAutostep {
            max_height: CharacterLength::Absolute(STEP_HEIGHT),
            min_width: CharacterLength::Absolute(STEP_MIN_WIDTH),
            include_dynamic_bodies: false,
        }),
        max_slope_climb_angle: MAX_SLOPE_CLIMB_DEG.to_radians(),
        min_slope_slide_angle: MIN_SLOPE_SLIDE_DEG.to_radians(),
        snap_to_ground: Some(CharacterLength::Absolute(SNAP_TO_GROUND)),
        ..KinematicCharacterController::default()
    }
}

#[cfg(test)]
mod tests {
    use rapier3d::{
        control::CharacterLength,
        prelude::{
            ColliderBuilder, PhysicsWorld, Pose, QueryFilter, RigidBodyBuilder, SharedShape, Vector,
        },
    };

    use super::{
        MAX_SLOPE_CLIMB_DEG, MIN_SLOPE_SLIDE_DEG, OFFSET, STEP_HEIGHT, character_controller,
    };

    const DT: f32 = 1.0 / 60.0;
    /// Half of the cylindrical part of the 1.8 m capsule.
    const HALF_HEIGHT: f32 = 0.62;
    const RADIUS: f32 = 0.28;

    /// Walks a standing capsule into a block `step_height` tall and returns
    /// where it ends up after three seconds of pushing.
    fn walk_into_step(step_height: f32) -> Vector {
        let mut world = PhysicsWorld::new();
        let ground = world.bodies.insert(RigidBodyBuilder::fixed().build());
        world.colliders.insert_with_parent(
            ColliderBuilder::cuboid(10.0, 0.5, 2.0)
                .translation(Vector::new(0.0, -0.5, 0.0))
                .build(),
            ground,
            &mut world.bodies,
        );
        // Long enough that he is still standing on the block when the push ends.
        let block = world.bodies.insert(RigidBodyBuilder::fixed().build());
        world.colliders.insert_with_parent(
            ColliderBuilder::cuboid(3.0, step_height * 0.5, 2.0)
                .translation(Vector::new(4.0, step_height * 0.5, 0.0))
                .build(),
            block,
            &mut world.bodies,
        );
        world.step();

        let controller = character_controller();
        let shape = SharedShape::capsule_y(HALF_HEIGHT, RADIUS);
        let mut position = Vector::new(-0.5, HALF_HEIGHT + RADIUS + OFFSET, 0.0);
        for _ in 0..180 {
            let queries = world.broad_phase.as_query_pipeline(
                world.narrow_phase.query_dispatcher(),
                &world.bodies,
                &world.colliders,
                QueryFilter::default(),
            );
            let movement = controller.move_shape(
                DT,
                &queries,
                &*shape,
                &Pose::from_translation(position),
                Vector::new(1.5 * DT, -0.1 * DT, 0.0),
                |_| {},
            );
            position += movement.translation;
        }
        position
    }

    #[test]
    fn a_step_under_the_limit_is_climbed() {
        let step = STEP_HEIGHT - 0.05;
        let end = walk_into_step(step);
        assert!(end.x > 1.5, "still stuck at the step: {end:?}");
        assert!(end.y > step + 0.9, "did not rise onto the step: {end:?}");
    }

    #[test]
    fn a_step_over_the_limit_stops_him() {
        let end = walk_into_step(0.5);
        assert!(end.x < 1.0, "walked through a 0.5 m block: {end:?}");
        assert!(end.y < 0.95, "climbed a 0.5 m block: {end:?}");
    }

    #[test]
    fn controller_uses_the_reference_limits() {
        let controller = character_controller();
        assert!(controller.slide, "sliding along walls must stay on");
        assert!((controller.max_slope_climb_angle.to_degrees() - MAX_SLOPE_CLIMB_DEG).abs() < 1e-3);
        assert!((controller.min_slope_slide_angle.to_degrees() - MIN_SLOPE_SLIDE_DEG).abs() < 1e-3);
        assert!(matches!(
            controller.offset,
            CharacterLength::Absolute(offset) if (offset - OFFSET).abs() < 1e-6
        ));
        let autostep = controller.autostep.expect("autostep is enabled");
        assert!(matches!(
            autostep.max_height,
            CharacterLength::Absolute(height) if (height - STEP_HEIGHT).abs() < 1e-6
        ));
    }
}
