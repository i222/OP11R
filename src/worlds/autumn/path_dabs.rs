//! Autumn path dabs content generator.

use glam::{Vec2, Vec3};

use crate::{
    engine::contracts::surface::SurfaceRaster,
    engine::paint::{Dab, DabDynamics, DabSemantics},
    engine::world::config::scaled_budget,
    engine::world::seed::legacy_mix,
};

const PATH_DAB_COUNT: usize = 4_200;

const PATH_PALETTE: [Vec3; 4] = [
    Vec3::new(0.24, 0.105, 0.045),
    Vec3::new(0.34, 0.15, 0.065),
    Vec3::new(0.46, 0.22, 0.08),
    Vec3::new(0.58, 0.31, 0.11),
];

pub fn generate(surface: &SurfaceRaster) -> Vec<Dab> {
    let config = surface.config();
    let target = scaled_budget(PATH_DAB_COUNT, config.dab_density);
    let mut dabs = Vec::with_capacity(target);

    for index in 0..target {
        let t = (index as f32 + 0.5) / target as f32;
        let z = config.path_start_z
            + (config.path_end_z - config.path_start_z) * t
            + (hash(index, 0) - 0.5) * 0.55;
        let lateral = (hash(index, 1) * 2.0 - 1.0) * config.path_width * 0.86;
        let x = surface.path_center_x(z) + lateral;
        let xz = Vec2::new(x, z);
        let normal = surface.normal_at(xz);
        let tangent = path_tangent(surface, z);
        let direction = (tangent - normal * tangent.dot(normal)).normalize_or_zero();
        let direction = if direction.length_squared() > 0.0001 {
            direction
        } else {
            Vec3::Z
        };
        let color = PATH_PALETTE
            [(hash(index, 6) * PATH_PALETTE.len() as f32) as usize % PATH_PALETTE.len()];

        dabs.push(Dab {
            position: Vec3::new(x, surface.height_at(xz), z),
            direction,
            size: Vec2::new(0.16 + hash(index, 2) * 0.14, 0.58 + hash(index, 3) * 0.60),
            color,
            secondary_color: (color * (1.04 + hash(index, 4) * 0.12)).min(Vec3::ONE),
            seed: hash(index, 5),
            brush_cell: hash(index, 7) * 8.0,
            normal,
            height: 0.024,
            semantics: DabSemantics::surface_laid()
                .with_screen_bounds(Vec2::new(5.0, 9.0), Vec2::new(4_000.0, 4_000.0)),
            dynamics: DabDynamics::stationary().with_glaze(1.0),
        });
    }

    dabs
}

fn path_tangent(surface: &SurfaceRaster, z: f32) -> Vec3 {
    let sample = 0.2;
    let before = Vec2::new(surface.path_center_x(z - sample), z - sample);
    let after = Vec2::new(surface.path_center_x(z + sample), z + sample);
    let before_y = surface.height_at(before);
    let after_y = surface.height_at(after);
    Vec3::new(after.x - before.x, after_y - before_y, after.y - before.y).normalize()
}

fn hash(index: usize, channel: u32) -> f32 {
    let state = (index as u32)
        .wrapping_mul(0x9E37_79B9)
        .wrapping_add(channel.wrapping_mul(0x68BC_21EB));
    legacy_mix(state)
}
