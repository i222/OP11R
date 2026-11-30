# Stage 2.5: Engine/World Modularization

Status: implemented, including the post-refactor root cleanup

## Goal

Separate reusable engine contracts and runtime services from Autumn-specific
world generation without changing the current native target, user controls,
seeded world behavior, physics authority, render order, diagnostics, or
screenshot capture.

Stage 2.5 is an internal Rust-module refactor inside the existing Cargo
package. It does not add a second Cargo package, browser layer, JavaScript
runtime, or new rendering features.

## Target dependency direction

```mermaid
flowchart LR
    entry["main.rs entrypoint"] --> app["app shell"]
    app --> selector["world selection"]
    selector --> autumn["worlds/autumn builder"]
    autumn --> contracts["engine contracts and packets"]
    contracts --> runtime["engine WorldRuntime"]
    runtime --> adapters["renderer and physics adapters"]
```

- `main.rs` is a thin entrypoint that creates the event loop and starts
  `app::App`.
- `src/app/` owns the `winit` lifecycle, application state, input routing,
  startup UI, diagnostics, capture orchestration, and frame composition.
- `src/engine/` owns generic world contracts, surface/layout/packet data,
  runtime updates, rings, representation LOD, dabs, camera, physics, and
  renderer adapters.
- `src/worlds/autumn/` owns Autumn configuration, noise, forest, floor,
  content generation, and world-specific dynamic presentation.
- World modules return CPU-owned data. They do not create `wgpu` resources or
  Rapier state.
- Engine modules do not import Autumn or Aurora content.

## Implemented module layout

```text
src/
├── app/
│   ├── mod.rs
│   ├── config.rs
│   ├── capture.rs
│   ├── controls.rs
│   ├── debug_icons.rs
│   ├── project.rs
│   ├── replay.rs
│   ├── startup_dialog.rs
│   ├── state.rs
│   ├── input.rs
│   ├── update.rs
│   ├── render.rs
│   ├── ui.rs
│   └── diagnostics.rs
├── engine/
│   ├── mod.rs
│   ├── contracts/
│   │   ├── haze.rs
│   │   ├── grid.rs
│   │   ├── surface.rs
│   │   ├── layout.rs
│   │   ├── quality.rs
│   │   └── packets.rs
│   ├── world/
│   │   ├── definition.rs
│   │   ├── config.rs
│   │   ├── noise.rs
│   │   └── seed.rs
│   ├── runtime/
│   │   ├── world_runtime.rs
│   │   ├── representation_lod.rs
│   │   ├── ring_lod.rs
│   │   └── ground_ring.rs
│   ├── character/
│   │   ├── adapter.rs
│   │   ├── animation.rs
│   │   ├── asset_probe.rs
│   │   └── skin.rs
│   ├── paint/
│   │   ├── dab.rs
│   │   ├── brush.rs
│   │   ├── dab_layout.rs
│   │   ├── dynamic_dabs.rs
│   │   └── render_frame.rs
│   ├── render/
│   │   ├── terrain.rs
│   │   ├── terrain_mesh.rs
│   │   ├── depth.rs
│   │   ├── scene_target.rs
│   │   ├── world.rs
│   │   ├── dabs.rs
│   │   ├── sky.rs
│   │   ├── shadow.rs
│   │   └── finish.rs
│   ├── physics/
│   │   ├── rapier.rs
│   │   └── camera_collision.rs
│   └── camera/
│       ├── orbit.rs
│       └── camera_follow.rs
└── worlds/
    ├── mod.rs
    └── autumn/
        ├── mod.rs
        ├── path_dabs.rs
        ├── tree_dabs.rs
        ├── tree_floor_dabs.rs
        ├── foliage_dabs.rs
        ├── undergrowth_dabs.rs
        ├── flower_dabs.rs
        └── mod.rs
```

The source root contains only `main.rs`. Supporting application, engine, and
world files are declared by their owning `mod.rs`; no compatibility facades
remain after the cleanup slice.

## Implementation slices

### 1. Freeze the current contracts

- Record the current seed `42`, Stage 1/Stage 2 definitions, spawn, bounds,
  packet ranges, layer order, diagnostics fields, and build-stage progress.
- Add deterministic assertions or fingerprints for surface samples, object
  IDs/tiers, geometry and dab ranges, colliders, ring cells, LOD weights, and
  build progress.
- Mark historical test counts in the older Stage 2 plan as historical and
  record the current validation baseline.

### 2. Split the application shell

- Create `src/app/` and move `App`, `State`, event handling, GPU
  initialization, frame update, render passes, egui panels, and runtime
  diagnostics out of `main.rs`.
- Keep `main.rs` limited to startup configuration, event-loop creation, and
  `app::App` startup.
- Preserve the order of physics, camera, world update, dynamic uploads,
  shadow pass, scene pass, finish pass, UI pass, capture, and presentation.
- Do not move world generation into `app`; the application only selects a
  world builder and composes engine services.

### 3. Introduce engine-owned generic contracts

- Create `src/engine/` without changing the Cargo package.
- Adapt the generic parts of `world.rs`, `world_seed.rs`, `surface_field.rs`,
  `ring_lod.rs`, and `representation_lod.rs`.
- Replace tree-specific layout and packet assumptions with generic object,
  geometry-range, dab-layer, surface, and collider packet contracts.
- Keep stable `ObjectId`, world anchors, tier/LOD metadata, packet ordering,
  world-space dab placement, and physics authority.
- Remove direct Autumn generator calls and Autumn-only `TreeSpecies` and
  `TreeSource` fields from engine packet code.

### 4. Put Autumn behind a CPU-only world builder

- Create `src/worlds/autumn/`.
- Move or adapt `world_config.rs`, `world_noise.rs`, `tree.rs`, and the
  Autumn path/tree/floor/foliage/undergrowth/flower generators behind the
  builder.
- Make the builder return engine-owned definitions and CPU packets.
- Preserve `autumn_stage1()`, `autumn_stage2()`, seed `42`, bounds, spawn,
  quality budgets, deterministic IDs, and all current dab ranges.

### 5. Make `WorldRuntime` generic

- Change `world_runtime.rs` to consume a `WorldBuildOutput` or world-source
  result.
- Keep the runtime responsible only for shared frame state, representation
  LOD, camera-driven rings, and progress/reporting contracts.
- Remove Autumn-specific construction from `WorldRuntime`.
- Keep existing renderer and physics constructors consuming packets; preserve
  render order and native behavior.

### 6. Add an independent test world

- Add a minimal synthetic world that exercises the engine build/runtime path
  without importing Autumn.
- Verify that engine code does not reference `worlds::autumn`, world code does
  not create `wgpu` resources or Rapier state, and runtime has no
  scene-specific branches.
- Keep compatibility adapters narrow and temporary.

### 7. Document, validate, and hand off

- Add English `//!` module documentation and focused `///` contract
  documentation for ownership, world-space coordinates, seed stability,
  packet ordering, physics authority, and GPU/Rapier boundaries.
- Comment only non-obvious invariants, compatibility decisions, and reasons
  for transition adapters.
- Keep technical docs and this plan in English. Update `README.md` in English
  and keep `README.ru.md` as its synchronized Russian counterpart.
- Synchronize the roadmap, technical architecture, component inventory,
  rendering/engine notes, build/validation instructions, and repository
  structure after the actual moves.

## Validation after every slice

```sh
cargo fmt --check
cargo check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
git diff --check
```

After the refactor, repeat the native Metal Low/Balanced checks:

```sh
cargo run --release -- --no-setup --quality low --resolution 800x500 --clear warm
cargo run --release -- --no-setup --quality balanced --resolution 960x640 --clear warm
```

Check startup, resize, controls, replay, camera obstruction, diagnostics,
brush atlas/debug channels, screenshot capture, runtime reports, and clean
shutdown. Compare deterministic runtime fields and the existing Stage 2
screenshots. Do not count a compile-only pass as native acceptance.

## Definition of done

- `src/app/`, `src/engine/`, and `src/worlds/autumn/` exist with clear
  ownership boundaries.
- `main.rs` is a thin entrypoint.
- Engine builds without Autumn/Aurora imports.
- Autumn world code does not create GPU resources or Rapier state.
- `WorldRuntime` is generic and does not generate Autumn content directly.
- A synthetic test world exercises engine contracts without Autumn.
- Autumn preserves seed/replay, controls, physics, world-space dabs,
  diagnostics, screenshots, render order, and clean shutdown.
- Rust quality gates pass, native Low/Balanced baselines do not regress, and
  all touched documentation describes the actual implementation.
- Stage 3 material and visual-parity work remains explicitly separate from
  this modularization stage.

## Implementation handoff

The static Rust gates and deterministic test suite pass after the modular
refactor. Native Metal Low/Balanced smoke runs remain the final machine-local
acceptance step because they require a graphical macOS session; their outputs
must be kept in `artifacts/` if captured.
