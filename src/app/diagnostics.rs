//! Runtime diagnostics and clipboard export.
//!
//! Diagnostics read CPU/runtime contracts and the latest GPU timing sample from
//! [`State`]; they do not participate in world generation or GPU resource creation.

use crate::{
    app::{project, state::State},
    engine::world::SceneId,
    engine::world::seed::SeedDomain,
    engine::{
        contracts::{RenderLayer, WorldObjectKind, WorldTier},
        paint::{BrushChannel, DabLayerKind, DabOrientation, WorldRenderFrame},
        runtime::RingLayer,
    },
};

pub(crate) fn runtime_debug_text(state: &State) -> String {
    let camera = &state.frame.camera;
    let world_frame = state.world_runtime.frame();
    let position = world_frame.camera_position;
    let player_ground = world_frame.player_ground;
    let surface = state
        .world_runtime
        .surface_raster()
        .sample(glam::Vec2::new(player_ground.x, player_ground.z));
    let surface_map = surface;
    let world_definition = state.world_runtime.definition();
    let bounds = world_definition.bounds();
    let spawn = world_definition.spawn();
    let generation = world_definition.generation();
    let supported_scene_count = SceneId::all().len();
    let seed_domain_count = SeedDomain::all().len();
    let ring_layer_count = RingLayer::ALL.len();
    let dab_orientation_count = DabOrientation::ALL.len();
    let render_packet = state.world_runtime.render_packet();
    let physics_packet = state.world_runtime.physics_packet();
    let render_visible_count = render_packet
        .objects()
        .iter()
        .filter(|object| object.visibility.contains(0.0))
        .count();
    let shadow_object_count = render_packet
        .objects()
        .iter()
        .filter(|object| object.casts_shadow)
        .count();
    let shadow_layer_count = render_packet
        .objects()
        .iter()
        .filter(|object| object.render_layers.contains(RenderLayer::Shadow))
        .count();
    let shadow_proxy_count = render_packet.shadow_proxies().len();
    let tree_object_count = render_packet
        .objects()
        .iter()
        .filter(|object| object.kind == WorldObjectKind::Tree)
        .count();
    let near_object_count = render_packet
        .objects()
        .iter()
        .filter(|object| object.tier == WorldTier::Near)
        .count();
    let middle_object_count = render_packet
        .objects()
        .iter()
        .filter(|object| object.tier == WorldTier::Middle)
        .count();
    let far_object_count = render_packet
        .objects()
        .iter()
        .filter(|object| object.tier == WorldTier::Far)
        .count();
    let render_layer_count = RenderLayer::ALL.len();
    let world_tier_count = WorldTier::ALL.len();
    let static_floor_count = render_packet
        .dab_layers()
        .iter()
        .filter(|layer| {
            matches!(
                layer.kind(),
                DabLayerKind::TreeFloor
                    | DabLayerKind::Foliage
                    | DabLayerKind::Undergrowth
                    | DabLayerKind::Flowers
            )
        })
        .map(|layer| layer.dabs().len())
        .sum::<usize>();
    let (ring_carpet_count, ring_undergrowth_count) = state.world_runtime.ring_layer_counts();
    let representation_lod = state.world_runtime.representation_lod();
    let lod_counts = representation_lod.band_counts();
    let lod_camera = representation_lod.camera_position();
    let lod_policy = representation_lod.policy();
    let render_frame = WorldRenderFrame::from_world(
        world_definition,
        state.world_runtime.frame(),
        state.world_runtime.surface_raster(),
        state.world_sun,
    );
    let haze_100 = render_frame.mist_between(position, position + glam::Vec3::new(0.0, 0.0, 100.0));
    let haze_300 = render_frame.mist_between(position, position + glam::Vec3::new(0.0, 0.0, 300.0));
    let world_shadow_size = state.shadow_renderer.world_shadow_dimensions();
    let figure_shadow_size = state.shadow_renderer.figure_shadow_dimensions();
    let shadow_depth_mib = state.shadow_renderer.depth_memory_bytes() as f32 / (1024.0 * 1024.0);
    let character_pose = state
        .character
        .pose()
        .map(|pose| {
            let feet = pose.feet_world();
            format!(
                "feet=({:.2},{:.2},{:.2})/({:.2},{:.2},{:.2}) signature={}",
                feet[0].x,
                feet[0].y,
                feet[0].z,
                feet[1].x,
                feet[1].y,
                feet[1].z,
                pose.signature().len()
            )
        })
        .unwrap_or_else(|| "unavailable".to_owned());

    let runtime_text = format!(
        "stage={}\nstartup_world={} startup_resolution={} quality={} max_fps={} shadows={} sun_shafts={} haze_density={:.4} shadow_map={}x{} figure_shadow_map={}x{} shadow_depth_mib={:.2} msaa={} dab_density={:.2} floor_density={:.2} forest_density={:.2}\nworld={} seed={} seed_probe={:.5} generation={} scenes={} seed_domains={} ring_layers={} dab_orientations={} render_layers={} world_tiers={} near_tier_level={} world_time={:.3} bounds={:.1} playable_bounds={:.1} objects={} render_objects={} render_tree_objects={} render_near_objects={} render_middle_objects={} render_far_objects={} render_visible={} shadow_objects={} shadow_layers={} shadow_proxies={} spawn=({:.2},{:.2}) surface_y={:.3} surface_path={:.2} surface_sample_step={:.3} surface_map_y={:.3} surface_map_path={:.2} surface_map_extent={:.1} surface_map_content_extent={:.1} surface_map_resolution={} surface_map_height_texels={} surface_map_classification_texels={} render_surface_extent={:.1} render_surface_content_extent={:.1} render_surface_resolution={} render_surface_texels={} physics_surface_extent={:.1} physics_surface_resolution={} physics_surface_texels={} ring_origin=({},{}) ring_cells={} static_floor={} ring_carpet={} ring_undergrowth={} ring_revision={} lod_revision={} lod_visible={} lod_near={} lod_middle={} lod_far={} lod_packets={} lod_camera=({:.1},{:.1},{:.1}) lod_far_start={:.1} lod_cull_end={:.1} haze_100={:.3} haze_300={:.3} ring_levels={} ring_level0_origin=({},{})\nbackend={}\ngpu={}\nformat={:?}\nviewport={}x{}\ndpr={:.2}\nframe={} fps={:.1} dt_ms={:.3} sim_s={:.3}\ncamera_pos=({:.3},{:.3},{:.3}) target=({:.3},{:.3},{:.3}) yaw={:.3} pitch={:.3} distance={:.3} aspect={:.3}\nclear={}\ngrid=off dabs={} selected={} dab_revision={} dynamic_dabs={} dynamic_leaves={} kick_particles={} ring_dabs={} character_dabs={} dab_layers={:?} draw_calls=9 finish={} shadow={} brush_atlas={} player_pos=({:.2},{:.2},{:.2}) player_vel=({:.2},{:.2},{:.2}) heading_yaw={:.3} grounded={} sprinting={} backward={} ray_m={:.2} physics_steps={} colliders={} replay={} replay_step={} camera_mode={} body_source={} body_status={} body_bytes={} body_nodes={} body_meshes={} body_skins={} body_clips={} body_primitives={} body_skinned_nodes={} body_attributes={} clips_source={} clips_status={} clips_bytes={} clips_nodes={} clips_clips={} clips_clip_names={} character_source={} character_motion={} character_mode={} character_root_motion={} character_pose={} character_samples={} pinned_dab={} character_fallback={}",
        project::RUNTIME_STAGE,
        state.startup.world.label(),
        state.startup.resolution.label(),
        state.startup.quality_label(),
        state.startup.quality_settings.max_fps,
        state.startup.quality_settings.shadows,
        state.finish_renderer.sun_shafts_enabled(),
        state.startup.haze_density(),
        world_shadow_size[0],
        world_shadow_size[1],
        figure_shadow_size[0],
        figure_shadow_size[1],
        shadow_depth_mib,
        state.msaa_status(),
        state.startup.quality_settings.dab_density,
        state.startup.quality_settings.floor_density,
        state.startup.quality_settings.forest_density,
        world_definition.scene.label(),
        generation.seed().value(),
        world_definition.seed_probe(),
        generation.generation_version(),
        supported_scene_count,
        seed_domain_count,
        ring_layer_count,
        dab_orientation_count,
        render_layer_count,
        world_tier_count,
        WorldTier::Near.level(),
        world_frame.time,
        bounds.extent,
        bounds.playable_extent(),
        state.world_runtime.layout().objects().len(),
        render_packet.objects().len(),
        tree_object_count,
        near_object_count,
        middle_object_count,
        far_object_count,
        render_visible_count,
        shadow_object_count,
        shadow_layer_count,
        shadow_proxy_count,
        spawn.x,
        spawn.z,
        surface.position.y,
        surface.classification.path,
        state.world_runtime.surface_field().sample_step,
        surface_map.position.y,
        surface_map.classification.path,
        state.world_runtime.surface_raster().extent(),
        state.world_runtime.surface_raster().content_extent(),
        state.world_runtime.surface_raster().resolution(),
        state.world_runtime.surface_raster().heights().len(),
        state
            .world_runtime
            .surface_raster()
            .classification_rgba()
            .len(),
        render_packet.surface().extent(),
        render_packet.surface().content_extent(),
        render_packet.surface().resolution(),
        render_packet.surface().classification_rgba().len(),
        physics_packet.terrain().extent(),
        physics_packet.terrain().resolution(),
        physics_packet.terrain().heights().len(),
        state.world_runtime.ring_set().origin_cell()[0],
        state.world_runtime.ring_set().origin_cell()[1],
        state.world_runtime.ring_set().cells().len(),
        static_floor_count,
        ring_carpet_count,
        ring_undergrowth_count,
        state.world_runtime.ground_ring_revision(),
        representation_lod.revision(),
        representation_lod.visible_count(),
        lod_counts[0],
        lod_counts[1],
        lod_counts[2],
        state.world_runtime.representation_packets().len(),
        lod_camera.x,
        lod_camera.y,
        lod_camera.z,
        lod_policy.far_start,
        lod_policy.cull_end,
        haze_100,
        haze_300,
        state.world_runtime.ring_set().policy().levels,
        state.world_runtime.ring_set().level_origin_cell(0)[0],
        state.world_runtime.ring_set().level_origin_cell(0)[1],
        state.backend_name,
        state.adapter_name,
        state.config.format,
        state.frame.viewport_width,
        state.frame.viewport_height,
        state.frame.pixel_ratio,
        state.frame.frame_index,
        state.frame.fps,
        state.frame.dt * 1000.0,
        state.frame.simulation_time,
        position.x,
        position.y,
        position.z,
        camera.target.x,
        camera.target.y,
        camera.target.z,
        camera.yaw,
        camera.pitch,
        camera.distance,
        state.frame.aspect(),
        state.clear.name,
        state.dab_renderer.instance_count(),
        state.dab_batch.selected(),
        state.dab_batch.revision(),
        state.dab_renderer.dynamic_instance_count(),
        state.dynamic_dabs.falling_leaf_count(),
        state.dynamic_dabs.active_particle_count(),
        state.dab_renderer.procedural_growth_instance_count(),
        state.dab_renderer.character_instance_count(),
        state.dab_batch.layer_counts(),
        state.finish_renderer.mode_label(),
        state.shadow_renderer.mode_label(),
        BrushChannel::ALL[state.brush_channel].label(),
        state.physics.snapshot().position.x,
        state.physics.snapshot().position.y,
        state.physics.snapshot().position.z,
        state.physics.snapshot().velocity.x,
        state.physics.snapshot().velocity.y,
        state.physics.snapshot().velocity.z,
        state.physics.snapshot().heading_yaw,
        state.physics.snapshot().grounded,
        state.physics.snapshot().sprinting,
        state.physics.snapshot().backward,
        state.physics.snapshot().ray_length,
        state.physics.snapshot().fixed_steps,
        state.physics.collider_count(),
        state.replay.status_label(),
        state.replay.step(),
        state.camera_follow.mode_label(),
        state.asset_report.source_kind,
        state.asset_report.status,
        state.asset_report.bytes,
        state.asset_report.nodes,
        state.asset_report.meshes,
        state.asset_report.skins,
        state.asset_report.animations,
        state.asset_report.primitives,
        state.asset_report.skinned_nodes,
        state.asset_report.attributes,
        state.clips_report.source_kind,
        state.clips_report.status,
        state.clips_report.bytes,
        state.clips_report.nodes,
        state.clips_report.animations,
        state.clips_report.clip_names,
        state.character.source_label(),
        state.character.animation_state(),
        state.character.animation_frame().mode.label(),
        state.character.root_motion_label(),
        character_pose,
        state.character.animation_frame().samples.len(),
        state.character.marker_label(),
        state.character.fallback_reason(),
    );
    let runtime_text = runtime_text
        .replace("draw_calls=9", "draw_calls=12")
        .replace("ring_carpet=", "ring_carpet_cpu=")
        .replace("ring_undergrowth=", "ring_undergrowth_cpu=")
        .replace("ring_dabs=", "procedural_growth_slots=");
    format!(
        "{runtime_text}\nprocedural_carpet_slots={} floor_density={:.2} sky_strokes={}\n{}\n{}",
        state.dab_renderer.procedural_carpet_instance_count(),
        state.startup.quality_settings.floor_density,
        state.sky_renderer.stroke_count(),
        state.cpu_timings.diagnostics_fields(),
        state
            .gpu_timing
            .diagnostics_fields(state.frame_interval.as_secs_f32() * 1000.0),
    )
}

pub(crate) fn copy_runtime_debug(state: &mut State) {
    let text = runtime_debug_text(state);
    state.copy_status = match state.clipboard.as_mut() {
        Some(clipboard) => match clipboard.set_text(text) {
            Ok(()) => "Copied runtime debug to clipboard".to_owned(),
            Err(error) => format!("Clipboard error: {error}"),
        },
        None => "Clipboard unavailable".to_owned(),
    };
}
