# Component inventory

This is the current native Rust module map. It describes the implementation in
this repository, not the reference project's browser source.

## Application shell

- `src/main.rs` — startup parsing and `app::run` entrypoint;
- `src/app/mod.rs` — `winit` lifecycle and event-loop scheduling;
- `src/app/config.rs` — CLI/startup selection, clear, world, resolution, quality, and MSAA request;
- `src/app/state.rs` — mutable GPU/runtime state and initialization;
- `src/app/input.rs` — keyboard, mouse, and egui-aware input routing;
- `src/app/update.rs` — physics, camera, world runtime, LOD, and uploads;
- `src/app/render.rs` — shadow, scene, optional depth resolve, finish, UI, capture, and presentation;
- `src/app/ui.rs` — egui diagnostics and controls panels;
- `src/app/diagnostics.rs` — runtime text and clipboard export.
- `src/app/capture.rs`, `controls.rs`, `debug_icons.rs`, `project.rs`,
  `replay.rs`, and `startup_dialog.rs` — application-facing helpers.

## Engine contracts and runtime

- `src/engine/contracts/haze.rs` — generic aerial-perspective parameters;
- `src/engine/contracts/grid.rs` — shared CPU/GPU-compatible geometry vertices;
- `src/engine/contracts/quality.rs` — world and presentation budget presets;
- `src/engine/contracts/surface.rs` — CPU surface sampling and rasterization;
- `src/engine/contracts/layout.rs` — stable object IDs, anchors, tiers,
  visibility, render layers, and collider authority;
- `src/engine/contracts/packets.rs` — CPU render/physics packets and stable
  geometry/dab ranges;
- `src/engine/contracts/figure.rs` — the wanderer's vertex and palette uniform
  layouts, shared with `shaders/figure.wgsl`;
- `src/engine/world/` — world definitions/configuration, deterministic noise,
  and seed domains;
- `src/engine/world_source.rs` — `WorldSource`, `WorldBuildOutput`, and build stages;
- `src/engine/runtime/world_runtime.rs` — generic frame state, LOD, and rings;
- `src/engine/runtime/ring_lod.rs` and `ground_ring.rs` — camera-driven floor
  representatives and GPU ring inputs;
- `src/engine/runtime/representation_lod.rs` — near/middle/far weights and
  hysteresis;
- `src/engine/character/` — GLB probing, all-clip CPU playback, the reference
  locomotion state machine, phase-matched blends, root-track extraction,
  posture/foot IK, skinning, and the placeholder character bridge;
- `src/engine/character/figure/` — the painted wanderer: body triangles, hat,
  cloth, pins, card dabs, and the `DAY` palettes (see
  [character paint](character-paint.md));
- `src/engine/camera/` — orbit and follow camera services;
- `src/engine/physics/` — Rapier adapter, the kinematic character controller,
  locomotion rules, trunk colliders, and camera obstruction;
- `src/engine/paint/` — brush atlas, dab data, dynamic dab effects, and shared
  render frame;
- `src/engine/render/` — sample-count-aware scene targets, the WGSL depth
  resolver, terrain mesh, and terrain, world, crown-shadow proxy, dab, sky,
  shadow, figure, and finish GPU adapters.

## Autumn world content

`src/worlds/autumn/` contains the builder and the Autumn content:

- the reference wood, ported from `src/world/forest.js` in the reference's
  draw order: `rng.rs` (the LCG), `forest.rs` (planting), `forest_grow.rs`
  (trunks, limbs, leaves, bark marks, understorey), and `forest_dabs.rs` (the
  bark and leaf dabs with their per-tree ranges);
- the authored Stage 1/2 trees, `tree.rs` and the legacy cluster dabs in
  `tree_dabs.rs`, used by the `LegacySinusoid` profile (`tree_dabs.rs` also
  defines the `TreeDabRange` that both profiles use);
- path, tree-floor, foliage, flower, and undergrowth generators;
- `golden.rs`, the reference golden values, compiled only for tests.

This code owns scene-specific content and returns CPU data only.

There are no source modules outside `app/`, `engine/`, `worlds/`, and the
`main.rs` entrypoint. This avoids keeping legacy root aliases alive after the
Stage 2.5 module migration.

## Shaders

`shaders/` contains the WGSL passes for dabs, terrain, grid, sky, shadows,
crown-shadow proxies, the painted wanderer (`figure.wgsl`), scene-depth resolve,
and finish. Shader source is included at compile time from renderer modules.
