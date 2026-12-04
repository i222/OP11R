//! Per-frame simulation and CPU/GPU upload preparation.
//!
//! This stage owns the order-sensitive update sequence before render passes:
//! input replay, Rapier step, camera constraints, world runtime update, LOD
//! packets, dynamic dabs, diagnostics, and camera uniforms.

use std::time::{Duration, Instant};

use crate::{
    app::state::State,
    engine::world::WorldFrame,
    engine::{
        paint::{DabLayerKind, WorldRenderFrame},
        physics::camera_collision,
    },
};

pub(crate) fn update(state: &mut State) -> Instant {
    let cpu_frame_start = Instant::now();
    state.frame.tick(Instant::now());
    state.replay.update(state.frame.dt, &mut state.physics);
    // The camera decides what "forward" means; the wanderer then moves relative to it.
    state.physics.set_camera_yaw(state.frame.camera.yaw);
    state.physics.step(state.frame.dt);
    state.camera_follow.update(
        &mut state.frame.camera,
        state.frame.dt,
        state.physics.snapshot().ground_point,
    );
    camera_collision::keep_above_terrain(
        &mut state.frame.camera,
        state.world_runtime.surface_raster(),
    );
    camera_collision::keep_behind_colliders(
        &mut state.frame.camera,
        state.physics.camera_colliders(),
        state.frame.dt,
    );
    let camera_direction =
        (state.frame.camera.target - state.frame.camera.position()).normalize_or_zero();
    let player = state.physics.snapshot();
    state
        .shadow_renderer
        .update_figure_focus(&state.queue, player.position);
    state.character.update(super::state::build_animation_input(
        player,
        state.physics.locomotion_snapshot(),
        state.frame.dt,
        camera_direction,
    ));
    let camera_position = state.frame.camera.position();
    state.world_runtime.update(WorldFrame::new(
        state.frame.dt,
        state.frame.simulation_time,
        camera_position,
        state.physics.snapshot().ground_point,
    ));
    let surface = state.world_runtime.surface_raster();
    state
        .character
        .paint(camera_position, &|xz| surface.height_at(xz));
    state.figure_renderer.update(
        &state.device,
        &state.queue,
        state.character.painted_vertices(),
    );
    let representation_revision = state.world_runtime.representation_lod().revision();
    state.world_renderer.update_representation_lod(
        &state.queue,
        state.world_runtime.render_packet().geometry_ranges(),
        state.world_runtime.representation_packets(),
        representation_revision,
    );
    state.dab_renderer.update_representation_lod(
        &state.queue,
        state.dab_batch.layer_range(DabLayerKind::Tree),
        state.world_runtime.render_packet().dab_ranges(),
        state.world_runtime.representation_packets(),
        representation_revision,
    );
    let dynamic_dabs = state.dynamic_dabs.update(
        state.frame.dt,
        state.frame.simulation_time,
        camera_position,
        state.physics.snapshot(),
        state.world_runtime.surface_raster(),
    );
    state
        .dab_renderer
        .update_dynamic(&state.device, &state.queue, dynamic_dabs);
    state
        .world_renderer
        .update_debug(&state.queue, &state.character);
    state
        .dab_renderer
        .update_character(&state.queue, state.character.character_dabs());
    if state.displayed_runtime_debug.is_empty()
        || state.last_fps_display_update.elapsed() >= Duration::from_millis(250)
    {
        state.displayed_fps = state.frame.fps;
        state.displayed_runtime_debug = super::diagnostics::runtime_debug_text(state);
        state.last_fps_display_update = Instant::now();
    }
    let render_frame = WorldRenderFrame::from_world(
        state.world_runtime.definition(),
        state.world_runtime.frame(),
        state.world_runtime.surface_raster(),
        state.world_sun,
    );
    let camera_uniform = state.frame.camera_uniform(render_frame);
    state
        .queue
        .write_buffer(&state.camera_buffer, 0, bytemuck::bytes_of(&camera_uniform));
    let inverse_view_projection = state
        .frame
        .camera
        .inverse_view_projection(state.frame.aspect());
    let pixel_scale =
        2.0 * (state.frame.camera.fov_y_radians * 0.5).tan() / camera_uniform.viewport[1].max(1.0);
    state.sky_renderer.update_camera(
        &state.queue,
        inverse_view_projection,
        &camera_uniform,
        pixel_scale,
        render_frame,
    );
    state.finish_renderer.update_camera(
        &state.queue,
        inverse_view_projection,
        camera_position,
        &state.shadow_renderer,
    );
    cpu_frame_start
}
