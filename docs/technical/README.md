# Technical documentation

This section describes the current native Rust implementation. It does not
describe the original browser project as if it were part of this repository.

## Documents

- [Architecture](architecture.md) — lifecycle, ownership boundaries, and data flow;
- [Rendering and engine](rendering-and-engine.md) — `wgpu` resources, passes,
  dabs, terrain, shadows, and finish;
- [Character paint](character-paint.md) — the painted wanderer: triangles, dabs,
  palettes, budgets, and deviations from the reference;
- [Component inventory](component-inventory.md) — current Rust modules and shaders;
- [Assets and provenance](assets-and-inputs.md) — GLB files, Git LFS, and licenses;
- [Build and validation](build-and-validation.md) — quality gates and native smoke checks.

The implementation plan for the completed Stage 2.5 slice is
[Stage 2.5 engine/world modularization](../plans/stage-2.5-engine-world-modularization-plan.md).
The broader project map is the [roadmap](../plans/roadmap.md).

## Current baseline

- Rust edition 2024 in the root Cargo package;
- native `winit` window and platform-selected `wgpu` surface (Metal on macOS,
  Vulkan on Linux, and DX12/Vulkan on Windows);
- CPU math through `glam`;
- Rapier physics and deterministic input replay;
- GLB probing, CPU character adaptation, the painted wanderer, and placeholder
  fallback;
- sample-count-aware 1×/4× scene rendering with WGSL depth resolve and a
  capability-checked 1× fallback;
- egui runtime diagnostics and PNG/runtime-report capture.

## Stage 2.5 result

Stage 2.5 is an internal modularization slice. `main.rs` is a thin entrypoint;
`src/app/` owns lifecycle, input, update, render composition, UI, and
diagnostics; `src/engine/` owns reusable CPU contracts, runtime services,
paint data, camera/physics services, and GPU adapters; and
`src/worlds/autumn/` owns Autumn-only CPU generation.

World builders return CPU-owned `WorldBuildOutput` packets. They do not create
`wgpu` resources or Rapier state. `WorldRuntime` consumes a `WorldSource`, and
the synthetic source test exercises the same runtime path without Autumn
content. Supporting modules are placed under `app/`, `engine/`, or
`worlds/`; the source root contains only the binary entrypoint.

Stage 2.5 does not claim new material parity or a second playable world. Those
remain later content and visual-parity work.

## Visual checkpoints

![Stage 1 Autumn overview](../media/screenshot-1795942477954.png)

*Stage 1 regression checkpoint: terrain, path, tree layout, painterly ground
coverage, and runtime diagnostics.*

![Stage 1 character and path](../media/screenshot-1795942521841.png)

*Stage 1 character bridge and painterly path checkpoint.*

![Stage 2 setup](../media/Screenshot%202026-11-30%20at%2019.01.17.png)

*Stage 2 setup dialog with world, resolution, quality, and performance budgets.*

![Stage 2 Autumn forest](../media/screenshot-1796061957549.png)

*Stage 2 reference-scale forest checkpoint with near/middle/far tree detail,
painted ground coverage, haze, and runtime diagnostics.*
