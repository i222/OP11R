# Roadmap

This document is the high-level project map. Detailed implementation plans are
created before each substantial stage and describe their own acceptance gates.

## Stage 1 — native foundation

Completed baseline: native `winit`/`wgpu` shell with platform-selected GPU
backends, terrain, physics, camera, character bridge, painterly dabs,
controls, replay, diagnostics, and PNG capture. Stage 1 remains a regression
reference rather than a visual compatibility restriction.

## Stage 2 — world framework and Autumn slice

The current runtime uses deterministic world definitions, seeded generation,
shared surface/raster data, object layout, render/physics packets, camera
obstruction, representation LOD, camera-driven floor rings, dynamic dabs,
shadows, haze, finish, quality presets, and runtime diagnostics. The active
Autumn field uses the reference-scale `256/1025` terrain contract, separate
render/playable bounds, and seeded near/middle/far forest content.

Stage 2 is an implementation step toward the visual language of Oil Paint. It
does not promise pixel parity or a complete user-facing painting mode.

## Stage 2.5 — engine/world modularization

Completed internal refactor:

- `main.rs` is a thin entrypoint and `src/app/` owns lifecycle/input/update/
  render/UI/diagnostics composition;
- `src/engine/contracts/` owns CPU-only surface, layout, haze, render, and
  physics packet contracts;
- `src/engine/runtime/`, `camera/`, `physics/`, `paint/`, and `render/` own
  reusable runtime services and adapters;
- `src/engine/world/`, `contracts/grid.rs`, and the nested app/engine support
  modules keep world definitions, deterministic generation, character support,
  targets, and runtime helpers out of the source root;
- `src/worlds/autumn/` owns Autumn CPU generation and returns `WorldBuildOutput`;
- a synthetic world source validates the runtime without Autumn coupling;
- no compatibility facades or stale legacy modules remain in `src/`.

Stage 2.5 does not add a second playable world or new material parity. Native
Low/Balanced smoke checks remain part of the handoff gate.

## Stage 3 — visual parity for one world

Future work focuses on measured Autumn comparisons: composition and density,
dab material/impasto, palette and lighting, haze/sky/shadows/finish, character
presentation, and camera behavior. Pixel parity is not promised.

Detailed plan: [Stage 3 Autumn parity plan](stage-3-autumn-parity-plan.md).
Milestones M1 (mechanics and collisions), M2 (locomotion) and M3 (the painted
wanderer) are implemented; their manual macOS checks passed on 4 Dec 2026. The
pointer-lock spike is still open.

## After Stage 3

Aurora can be added as a separate world module over the engine contracts:
ridge terrain, snow/rock layers, spruce forest, fjord, cabin, and aurora
specific effects.
