# Component inventory

Ниже перечислены текущие source components. Это карта native Rust runtime, а
не список модулей исходного browser-проекта.

## Application shell

- `src/main.rs` — `winit` event loop, `State`, update/render lifecycle;
- `src/app_config.rs` — clear presets и стартовые размеры;
- `src/project.rs` — display/runtime labels;
- `Cargo.toml` / `Cargo.lock` — package и dependency lock.

## World generation

- `world_config.rs` — размеры и параметры Autumn slice;
- `world_slice.rs` — composition, spawn и path;
- `terrain.rs` / `terrain_mesh.rs` — heightfield, mesh и sampling;
- `ground.rs` — ground representation;
- `tree.rs` — deterministic tree layout;
- `dab_layout.rs` — shared dab placement;
- `path_dabs.rs`, `tree_dabs.rs`, `tree_floor_dabs.rs`,
  `foliage_dabs.rs`, `flower_dabs.rs`, `undergrowth_dabs.rs` — painterly
  content batches.

## GPU rendering

- `dab.rs` — CPU-side dab data;
- `dab_renderer.rs` — instanced dab pipeline;
- `terrain_renderer.rs` — terrain pipeline;
- `ground_renderer.rs` — ground/grid pipeline;
- `world_renderer.rs` — world geometry and shadow casters;
- `sky_renderer.rs` — procedural sky;
- `shadow_renderer.rs` — depth shadow target and bind groups;
- `scene_target.rs` / `depth.rs` — offscreen color/depth resources;
- `finish_renderer.rs` — raw/finish output and depth debug;
- `grid.rs` — debug geometry.

## Physics, input and camera

- `physics.rs` — Rapier world, player body, colliders and snapshots;
- `movement.rs` — movement direction and heading;
- `camera.rs` — orbit camera;
- `camera_collision.rs` — terrain boundary guard;
- `camera_follow.rs` — free/follow mode;
- `replay.rs` — deterministic scripted route;
- `paint_input.rs` / `stroke_history.rs` — input/stroke state used by the
  technical dab path.

## Character and assets

- `asset_probe.rs` — GLB discovery, LFS-pointer detection and report;
- `character_skin.rs` — CPU skinning and joint matrices;
- `character_animation.rs` — Idle/Walk/Run clip sampling;
- `character.rs` — GLB/static/placeholder adapter and pinned dab.

## Diagnostics and output

- `controls_ui.rs` / `debug_icons.rs` — egui runtime panel;
- `capture.rs` — GPU readback, timestamped PNG output, and runtime report.

## Shaders

`shaders/` содержит WGSL для:

- `dab.wgsl`;
- `terrain.wgsl`;
- `grid.wgsl`;
- `sky.wgsl`;
- `shadow.wgsl`;
- `finish.wgsl`.
