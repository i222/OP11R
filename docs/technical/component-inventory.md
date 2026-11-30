# Component inventory

Ниже перечислены текущие source components. Это карта native Rust runtime, а
не список модулей исходного browser-проекта.

## Application shell

- `src/main.rs` — `winit` event loop, `State`, update/render lifecycle;
- `src/app_config.rs` — clear presets и стартовые размеры;
- `src/project.rs` — display/runtime labels;
- `Cargo.toml` / `Cargo.lock` — package и dependency lock.

## World generation

- `world.rs` — scene identity, world definition, bounds, spawn, surface
  sample и frame contracts;
- `world_config.rs` — размеры и параметры Autumn slice, legacy Stage 1 path
  profile и reference-like Stage 2 spline profile;
- `world_seed.rs` — deterministic root seed, versioned
  `GenerationContext`, subsystem domains и seed probes;
- `world_noise.rs` — immutable reference-compatible Perlin adapter and
  compile-time permutation table for Stage 2 land maps;
- `world_slice.rs` — compatibility path helper for current Autumn slice;
- `surface_field.rs` — CPU `SurfaceField`, height/normal sampling, shared
  path-distance/classification adapter, chunked `SurfaceRasterBuilder` и
  `SurfaceRaster` height/RGBA maps;
- `ring_lod.rs` — generic `CellId`, camera-following `RingSet`, representative
  selection and growth/lod values;
- `representation_lod.rs` — reusable camera-distance representation policy,
  Near/Middle/Far weights, hysteresis, stable object anchors and runtime frame;
- `ground_ring.rs` — ring representatives adapted to compact `RingCellGpu`
  surface inputs; WGSL owns brush expansion;
- `world_layout.rs` — shared tree object registry с stable `ObjectId`,
  `TreeSource`, species/tier/render-layer/visibility/collider/shadow metadata
  и cached `TreeLayout` representations; Stage 2 build uses the seeded forest
  population while Stage 1 keeps the three authored compatibility objects;
- `world_packets.rs` — CPU-side `WorldRenderPacket` (surface/object metadata
  and static dab layers, including representation anchor/policy and
  object-owned geometry/dab ranges plus geometry/dab/shadow weight boundary) и
  `PhysicsPacket` (terrain/tree data), производные из общего layout;
- `world_runtime.rs` — CPU world build/update owner that connects definition,
  surface, layout, packets, representation LOD frame and ring state;
- `dynamic_dabs.rs` — deterministic camera-following falling leaves and
  sprint kick particle state, kept separate from static world layout;
- `render_frame.rs` — shared CPU/GPU frame contract for time, wind, sun,
  bounds and surface map metadata;
- `terrain.rs` — compatibility alias для `SurfaceField`;
- `terrain_mesh.rs` — heightfield mesh representation;
- `ground.rs` — ground representation;
- `tree.rs` — `TreeSpecies`/`TreeInstance` population, explicit hero/gate
  landmarks, deterministic tree layout и geometry derivation из
  `WorldLayout`-owned layouts;
- `dab_layout.rs` — shared dab placement;
- `path_dabs.rs`, `tree_dabs.rs`, `tree_floor_dabs.rs`,
  `foliage_dabs.rs`, `flower_dabs.rs`, `undergrowth_dabs.rs` — painterly
  content batches; their legacy hash helpers are being migrated to
  `world_seed` streams incrementally.

## GPU rendering

- `dab.rs` — CPU-side dab data, orientation/alive/growth/lift/motion,
  `DabDynamics` wind/glaze parameters and min/max screen-size semantics with
  layer-owned append accounting;
- `dab_renderer.rs` — static/dynamic/character dab pipelines, object-owned
  representation visibility upload and GPU-generated ring pipeline;
- `terrain_renderer.rs` — terrain pipeline;
- `ground_renderer.rs` — ground/grid pipeline;
- `world_renderer.rs` — batched world geometry, representation visibility
  updates and shadow casters;
- `sky_renderer.rs` — procedural sky;
- `shadow_renderer.rs` — tree and figure depth shadow targets and receiver
  bind groups;
- `scene_target.rs` / `depth.rs` — offscreen color/depth resources;
- `finish_renderer.rs` — raw/finish output and depth debug;
- `grid.rs` — debug geometry.

## Physics, input and camera

- `physics.rs` — Rapier world, player body, colliders and snapshots; tree
  colliders consume the shared `PhysicsPacket`;
- `movement.rs` — movement direction and heading;
- `camera.rs` — orbit camera;
- `camera_collision.rs` — terrain boundary guard and near-collider camera
  obstruction;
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
