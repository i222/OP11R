use std::f32::consts::TAU;

use glam::{Vec2, Vec3};

use crate::{
    engine::contracts::surface::SurfaceRaster,
    engine::paint::{Dab, DabDynamics, DabSemantics, DabSunShadeProfile},
    engine::physics::PlayerSnapshot,
    engine::physics::movement,
    engine::world::{
        WorldWind,
        seed::{GenerationContext, SeedDomain},
        smoothstep,
    },
};

#[allow(dead_code)]
const FALLING_LEAF_COUNT: usize = 2_400;
#[allow(dead_code)]
const KICK_PARTICLE_COUNT: usize = 260;
const LEAF_BOX_XZ: f32 = 64.0;
const LEAF_BOX_Y: f32 = 26.0;
/// Keeps leaf drift at 0.35 m/s when reference air speed is 1.2 m/s.
const LEAF_WIND_DRIFT_SCALE: f32 = 0.35 / 1.2;

const LEAF_PALETTE: [Vec3; 4] = [
    Vec3::new(0.95, 0.68, 0.16),
    Vec3::new(0.94, 0.42, 0.08),
    Vec3::new(0.78, 0.18, 0.07),
    Vec3::new(0.62, 0.27, 0.06),
];

#[derive(Clone, Copy, Debug)]
struct FallingLeaf {
    offset: Vec3,
    speed: f32,
    drift: Vec2,
    phase: f32,
    seed: f32,
    size: f32,
    color: Vec3,
}

#[derive(Clone, Copy, Debug, Default)]
struct KickParticle {
    position: Vec3,
    velocity: Vec3,
    life: f32,
    phase: f32,
    size: f32,
    color: Vec3,
    seed: f32,
}

/// Frame-driven dab effects that are independent from the static world
/// layout. Falling leaves follow a camera-sized air box; kick particles are
/// short-lived CPU particles emitted from sprinting feet.
pub struct DynamicDabField {
    leaves: Vec<FallingLeaf>,
    particles: Vec<KickParticle>,
    dabs: Vec<Dab>,
    effect_generation: GenerationContext,
    owed_kicks: f32,
    next_particle: usize,
    spawn_serial: u64,
}

impl DynamicDabField {
    #[allow(dead_code)]
    pub fn new(generation: GenerationContext) -> Self {
        Self::new_with_counts(generation, FALLING_LEAF_COUNT, KICK_PARTICLE_COUNT)
    }

    pub fn new_with_counts(
        generation: GenerationContext,
        leaf_count: usize,
        particle_count: usize,
    ) -> Self {
        let stream = generation.stream(SeedDomain::Effects);
        let leaves = (0..leaf_count)
            .map(|index| {
                let base = index as u64 * 10;
                FallingLeaf {
                    offset: Vec3::new(
                        stream.sample(base) * LEAF_BOX_XZ,
                        stream.sample(base + 1) * LEAF_BOX_Y,
                        stream.sample(base + 2) * LEAF_BOX_XZ,
                    ),
                    speed: 0.9 + stream.sample(base + 3) * 1.3,
                    drift: Vec2::new(
                        -0.35 + stream.sample(base + 4) * 0.7,
                        -0.35 + stream.sample(base + 5) * 0.7,
                    ),
                    phase: stream.sample(base + 6) * TAU,
                    seed: stream.sample(base + 7),
                    size: 0.7 + stream.sample(base + 8) * 0.7,
                    color: LEAF_PALETTE[(stream.sample(base + 9) * LEAF_PALETTE.len() as f32)
                        as usize
                        % LEAF_PALETTE.len()],
                }
            })
            .collect();

        Self {
            leaves,
            particles: vec![KickParticle::default(); particle_count.max(1)],
            dabs: Vec::with_capacity(leaf_count + particle_count),
            effect_generation: generation,
            owed_kicks: 0.0,
            next_particle: 0,
            spawn_serial: 0,
        }
    }

    pub fn update(
        &mut self,
        dt: f32,
        time: f32,
        camera_position: Vec3,
        player: PlayerSnapshot,
        surface: &SurfaceRaster,
    ) -> &[Dab] {
        self.dabs.clear();
        self.update_falling_leaves(time, camera_position, player.ground_point.y, surface);
        self.update_kick_particles(dt, player, surface);
        self.append_kick_dabs(time);
        &self.dabs
    }

    pub fn falling_leaf_count(&self) -> usize {
        self.leaves.len()
    }

    pub fn active_particle_count(&self) -> usize {
        self.particles
            .iter()
            .filter(|particle| particle.life > 0.0)
            .count()
    }

    fn update_falling_leaves(
        &mut self,
        time: f32,
        camera_position: Vec3,
        ground_y: f32,
        surface: &SurfaceRaster,
    ) {
        let base_y = ground_y + 0.6;
        let wind = WorldWind::new(time);
        for leaf in &self.leaves {
            let local = leaf_local_position(leaf, time);
            let local_x = local.x;
            let local_z = local.z;
            let local_y = local.y;
            let mut position = Vec3::new(
                camera_position.x + local_x,
                base_y + local_y,
                camera_position.z + local_z,
            );
            let gust = wind.gust_at(Vec2::new(position.x, position.z));
            let air = wind.air_at(position);
            // Fold the downwind drift into the air-box wrap so leaves stay
            // around the camera instead of travelling away with uptime.
            position.x = camera_position.x
                + wrap(
                    local_x + air.x * time * LEAF_WIND_DRIFT_SCALE + LEAF_BOX_XZ * 0.5,
                    LEAF_BOX_XZ,
                )
                - LEAF_BOX_XZ * 0.5;
            position.z = camera_position.z
                + wrap(
                    local_z + air.z * time * LEAF_WIND_DRIFT_SCALE + LEAF_BOX_XZ * 0.5,
                    LEAF_BOX_XZ,
                )
                - LEAF_BOX_XZ * 0.5;
            let ground = surface.height_at(Vec2::new(position.x, position.z)) + 0.04;
            let gust_threshold = leaf.phase / TAU * 0.75;
            let gust_alive = smoothstep(gust_threshold - 0.08, gust_threshold + 0.05, gust + 0.2);
            let alive = ((position.y - ground) / 0.65).clamp(0.0, 1.0) * gust_alive;
            if alive <= 0.001 {
                continue;
            }

            let turn = (time * (2.0 + leaf.seed * 3.0) + leaf.phase * (30.0 / TAU)).sin();
            let mut semantics = DabSemantics::camera_facing()
                .with_screen_bounds(Vec2::new(2.5, 3.5), Vec2::new(24.0, 36.0));
            semantics.alive = alive;
            self.dabs.push(Dab {
                position,
                direction: Vec3::new(
                    (time * 1.3 + leaf.phase).sin(),
                    turn,
                    (time * 1.7 + leaf.phase * 0.7).cos(),
                )
                .normalize_or_zero(),
                size: Vec2::new(0.085, 0.13) * leaf.size * (0.55 + 0.45 * turn.abs()),
                color: leaf.color,
                secondary_color: (leaf.color * 1.12).min(Vec3::ONE),
                seed: leaf.seed,
                brush_cell: (leaf.seed * 8.0).floor(),
                normal: Vec3::Y,
                height: 0.0,
                semantics,
                dynamics: DabDynamics::wind(0.10, leaf.phase, 0.5)
                    .with_sun_shade_profile(DabSunShadeProfile::FallingLeaf),
            });
        }
    }

    fn update_kick_particles(&mut self, dt: f32, player: PlayerSnapshot, surface: &SurfaceRaster) {
        let speed = Vec3::new(player.velocity.x, 0.0, player.velocity.z).length();
        if player.grounded && speed > 2.4 {
            self.owed_kicks += dt * speed * 5.5;
        }
        while self.owed_kicks >= 1.0 {
            self.owed_kicks -= 1.0;
            self.spawn_particle(player, speed);
        }

        for particle in &mut self.particles {
            if particle.life <= 0.0 {
                continue;
            }
            let drag = (-2.2 * dt).exp();
            particle.velocity.x *= drag;
            particle.velocity.z *= drag;
            particle.velocity.y = (particle.velocity.y - 6.5 * dt).max(-1.3);
            particle.velocity.x += (particle.phase + particle.position.y * 9.0).sin() * dt * 2.0;
            particle.position += particle.velocity * dt;

            let ground =
                surface.height_at(Vec2::new(particle.position.x, particle.position.z)) + 0.04;
            if particle.position.y <= ground {
                particle.position.y = ground;
                particle.velocity.x = 0.0;
                particle.velocity.z = 0.0;
                particle.life -= dt * 1.6;
            } else {
                particle.life -= dt * 0.35;
            }
        }
    }

    fn spawn_particle(&mut self, player: PlayerSnapshot, speed: f32) {
        let stream = self.effect_generation.stream(SeedDomain::Effects);
        let base = 10_000_u64 + self.spawn_serial * 7;
        self.spawn_serial = self.spawn_serial.wrapping_add(1);
        let side = stream.sample(base) * 2.0 - 1.0;
        let back = -0.4 + stream.sample(base + 1) * 1.6;
        let up = 1.0 + stream.sample(base + 2) * 2.4;
        let forward = movement::forward_xz(player.heading_yaw);
        let lateral = Vec2::new(-forward.y, forward.x);
        let feet = player.ground_point;
        let position = Vec3::new(
            feet.x - forward.x * 0.25 - forward.y * side * 0.28,
            feet.y + 0.05,
            feet.z - forward.y * 0.25 + forward.x * side * 0.28,
        );
        let velocity_xz = forward * (speed * 0.45 - back) + lateral * side * 1.7;
        self.particles[self.next_particle] = KickParticle {
            position,
            velocity: Vec3::new(velocity_xz.x, up, velocity_xz.y),
            life: 1.0,
            phase: stream.sample(base + 3) * TAU,
            size: 0.7 + stream.sample(base + 4) * 0.6,
            color: LEAF_PALETTE[(stream.sample(base + 5) * LEAF_PALETTE.len() as f32) as usize
                % LEAF_PALETTE.len()],
            seed: stream.sample(base + 6),
        };
        self.next_particle = (self.next_particle + 1) % self.particles.len();
    }

    fn append_kick_dabs(&mut self, time: f32) {
        for particle in &self.particles {
            if particle.life <= 0.0 {
                continue;
            }
            let turn = (time * (5.0 + 6.0 * particle.seed) + particle.phase * (30.0 / TAU)).sin()
                * particle.life;
            let mut semantics = DabSemantics::camera_facing()
                .with_screen_bounds(Vec2::new(2.5, 3.5), Vec2::new(30.0, 44.0));
            semantics.alive = particle.life.clamp(0.0, 1.0);
            semantics.turnabout = 1.0;
            self.dabs.push(Dab {
                position: particle.position,
                direction: Vec3::new(
                    (time * 4.0 * particle.size + particle.phase).sin(),
                    0.4 + turn,
                    (time * 3.0 * particle.size + particle.seed * 9.0).cos(),
                )
                .normalize_or_zero(),
                size: Vec2::new(0.09, 0.14) * particle.size * (0.6 + 0.4 * turn.abs()),
                color: particle.color,
                secondary_color: (particle.color * 1.12).min(Vec3::ONE),
                seed: particle.seed,
                brush_cell: (particle.seed * 8.0).floor(),
                normal: Vec3::Y,
                height: 0.0,
                semantics,
                dynamics: DabDynamics::stationary()
                    .with_phase(particle.phase)
                    .with_sun_shade_profile(DabSunShadeProfile::KickParticle),
            });
        }
    }
}

/// A leaf's position inside the camera air box (centred x/z, height above
/// the box base), as a pure function of time. Leaves glide rather than rain:
/// the sink rate oscillates between half and 1.5x its mean while the leaf
/// surges sideways along its drift, and two incommensurate sway frequencies
/// keep the path curved instead of a straight line down.
fn leaf_local_position(leaf: &FallingLeaf, time: f32) -> Vec3 {
    let glide_w = 1.7 + leaf.seed * 1.3;
    let glide_phase = leaf.phase * 3.0;
    let glide = glide_phase + time * glide_w;
    // Warped fall time: d/dt is 1 - 0.5*cos(glide), so the sink eases off
    // while the leaf surges, then settles again. Mean speed is unchanged.
    let fall_time = time - (0.5 / glide_w) * glide.sin();
    let surge = glide.sin();
    let drift_len = leaf.drift.length().max(0.001);
    let sway_phase = leaf.phase + time * (0.9 + leaf.seed * 0.7);
    let local_x = wrap(
        leaf.offset.x
            + leaf.drift.x * time
            + sway_phase.sin() * 1.15
            + leaf.drift.x / drift_len * surge * 0.8,
        LEAF_BOX_XZ,
    ) - LEAF_BOX_XZ * 0.5;
    let local_z = wrap(
        leaf.offset.z
            + leaf.drift.y * time
            + (sway_phase * 1.31 + 1.7).cos() * 0.95
            + leaf.drift.y / drift_len * surge * 0.8,
        LEAF_BOX_XZ,
    ) - LEAF_BOX_XZ * 0.5;
    let local_y = wrap(leaf.offset.y - leaf.speed * fall_time, LEAF_BOX_Y);
    Vec3::new(local_x, local_y, local_z)
}

fn wrap(value: f32, extent: f32) -> f32 {
    value.rem_euclid(extent)
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::{DynamicDabField, LEAF_BOX_XZ, LEAF_BOX_Y};
    use crate::{
        engine::contracts::surface::SurfaceField,
        engine::paint::DabSunShadeProfile,
        engine::physics::PlayerSnapshot,
        engine::world::{WorldDefinition, WorldFrame},
    };

    fn player(sprinting: bool) -> PlayerSnapshot {
        PlayerSnapshot {
            position: Vec3::new(0.0, 1.0, -2.0),
            velocity: Vec3::new(0.0, 0.0, 5.0),
            speed: 5.0,
            heading_yaw: 0.0,
            ground_point: Vec3::new(0.0, 0.0, -2.0),
            ray_length: 1.0,
            grounded: true,
            sprinting,
            backward: false,
            fixed_steps: 1,
        }
    }

    #[test]
    fn falling_leaf_population_is_repeatable_for_one_frame() {
        let definition = WorldDefinition::autumn_stage1();
        let surface = SurfaceField::new().rasterize(33);
        let frame = WorldFrame::new(1.0 / 60.0, 2.0, Vec3::new(2.0, 4.0, -3.0), Vec3::ZERO);
        let mut first = DynamicDabField::new(definition.generation());
        let mut second = DynamicDabField::new(definition.generation());
        assert_eq!(first.falling_leaf_count(), 2_400);
        assert_eq!(first.particles.len(), 260);
        let first_dabs = first.update(
            frame.dt,
            frame.time,
            frame.camera_position,
            player(false),
            &surface,
        );
        let second_dabs = second.update(
            frame.dt,
            frame.time,
            frame.camera_position,
            player(false),
            &surface,
        );

        assert_eq!(first_dabs.len(), second_dabs.len());
        assert_eq!(
            first_dabs
                .iter()
                .map(|dab| dab.position)
                .collect::<Vec<_>>(),
            second_dabs
                .iter()
                .map(|dab| dab.position)
                .collect::<Vec<_>>()
        );
        assert!(
            first_dabs
                .iter()
                .all(|dab| dab.dynamics.sun_shade_profile == DabSunShadeProfile::FallingLeaf)
        );
    }

    #[test]
    fn falling_leaves_stay_in_the_camera_air_box_after_long_uptime() {
        let definition = WorldDefinition::autumn_stage1();
        let surface = SurfaceField::new().rasterize(33);
        let mut effects = DynamicDabField::new(definition.generation());
        let camera = Vec3::new(3.0, 5.0, -4.0);
        let dabs = effects.update(1.0 / 60.0, 3_600.0, camera, player(false), &surface);
        let leaves: Vec<_> = dabs
            .iter()
            .filter(|dab| dab.dynamics.sun_shade_profile == DabSunShadeProfile::FallingLeaf)
            .collect();

        assert!(!leaves.is_empty());
        for dab in leaves {
            assert!(
                (dab.position.x - camera.x).abs() <= LEAF_BOX_XZ * 0.5,
                "leaf escaped the air box in x: {}",
                dab.position.x
            );
            assert!(
                (dab.position.z - camera.z).abs() <= LEAF_BOX_XZ * 0.5,
                "leaf escaped the air box in z: {}",
                dab.position.z
            );
            assert!(
                (0.6..=0.6 + LEAF_BOX_Y).contains(&dab.position.y),
                "leaf escaped the air box in y: {}",
                dab.position.y
            );
        }
    }

    #[test]
    fn footfalls_above_reference_speed_emit_kick_particles_without_sprinting() {
        let definition = WorldDefinition::autumn_stage1();
        let surface = SurfaceField::new().rasterize(33);
        let mut effects = DynamicDabField::new(definition.generation());
        let (dabs_len, has_kick_shading) = {
            let dabs = effects.update(0.2, 0.2, Vec3::new(0.0, 4.0, -2.0), player(false), &surface);
            (
                dabs.len(),
                dabs.iter()
                    .any(|dab| dab.dynamics.sun_shade_profile == DabSunShadeProfile::KickParticle),
            )
        };

        assert!(effects.active_particle_count() > 0);
        assert!(dabs_len > effects.falling_leaf_count() / 2);
        assert!(has_kick_shading);
    }
    #[test]
    fn falling_leaves_glide_with_varying_sink_and_curved_paths() {
        use super::{FallingLeaf, LEAF_BOX_XZ, LEAF_BOX_Y, leaf_local_position};

        let leaf = FallingLeaf {
            offset: Vec3::new(32.0, 20.0, 32.0),
            speed: 1.5,
            drift: glam::Vec2::new(0.2, -0.1),
            phase: 1.0,
            seed: 0.4,
            size: 1.0,
            color: Vec3::ZERO,
        };
        let dt = 0.05;
        let mut previous = leaf_local_position(&leaf, 0.0);
        let mut unwrapped_y = previous.y;
        let mut speeds: Vec<f32> = Vec::new();
        let mut max_lateral_deviation = 0.0_f32;
        for step in 1..=160 {
            let time = step as f32 * dt;
            let pos = leaf_local_position(&leaf, time);
            let mut dy = pos.y - previous.y;
            if dy > LEAF_BOX_Y * 0.5 {
                dy -= LEAF_BOX_Y;
            } else if dy < -LEAF_BOX_Y * 0.5 {
                dy += LEAF_BOX_Y;
            }
            unwrapped_y += dy;
            speeds.push(-dy / dt);
            previous = pos;
            // Straight-line reference path (drift only), same wrap, centred.
            let straight_x = super::wrap(
                leaf.offset.x + leaf.drift.x * time + LEAF_BOX_XZ * 0.5,
                LEAF_BOX_XZ,
            ) - LEAF_BOX_XZ * 0.5;
            let straight_z = super::wrap(
                leaf.offset.z + leaf.drift.y * time + LEAF_BOX_XZ * 0.5,
                LEAF_BOX_XZ,
            ) - LEAF_BOX_XZ * 0.5;
            max_lateral_deviation =
                max_lateral_deviation.max((pos.x - straight_x).hypot(pos.z - straight_z));
        }
        let fastest = speeds.iter().cloned().fold(f32::MIN, f32::max);
        let slowest = speeds.iter().cloned().fold(f32::MAX, f32::min);
        assert!(
            fastest / slowest > 2.0,
            "sink speed ratio {fastest:.2}/{slowest:.2} reads as straight rain"
        );
        assert!(
            max_lateral_deviation > 0.8,
            "leaf path stayed straight: max deviation {max_lateral_deviation:.2} m"
        );
        let total_time = 160.0 * dt;
        let mean_speed = (20.0 - unwrapped_y) / total_time;
        assert!(
            (mean_speed - leaf.speed).abs() < leaf.speed * 0.15,
            "mean sink {mean_speed:.2} m/s left the reference range"
        );
    }
}
