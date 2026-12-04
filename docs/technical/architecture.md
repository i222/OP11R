# Architecture

## Scope

The project is one native desktop Rust binary. `winit` owns the window and
lifecycle, `wgpu` owns GPU resources and passes, CPU modules build deterministic
world packets, and Rapier owns player motion and collision authority.

```text
main.rs
└── app::run
    ├── app::state       GPU/runtime state
    ├── app::input       native event routing
    ├── app::update      simulation and upload preparation
    ├── app::render      pass order and presentation
    ├── app::ui          egui composition
    └── app::diagnostics runtime text and clipboard export

worlds::autumn::AutumnWorldBuilder
└── WorldBuildOutput (CPU only)
    ├── engine contracts: surface, layout, render packet, physics packet
    └── engine::runtime::WorldRuntime
        ├── representation LOD
        ├── camera-driven rings
        └── frame state
```

## Lifecycle

1. `app::config` reads the startup options and selects a world adapter.
2. `AutumnWorldBuilder` rasterizes the CPU surface, creates the generic object
   layout, and assembles render and physics packets while reporting build stages.
3. `State::new` creates the platform-selected `wgpu` instance and adapter,
   selects the supported scene sample count (1× or 4×), then creates the
   device, queue, surface, camera buffer, scene targets, and renderer resources.
   Unsupported requested 4× falls back to 1× with a diagnostic reason.
4. `PhysicsState` consumes the terrain and collider packet; it remains the
   authority for player position, velocity, and grounded state.
5. The character adapter probes GLB assets and selects a hydrated asset or a
   diagnostic placeholder fallback. With a hydrated body, it builds the painted
   wanderer (`FigurePaint`); a missing joint or mesh falls back to the debug body.
6. Each frame runs replay/physics, camera constraints, the character pose and
   paint, `WorldRuntime`, dynamic dabs, shared frame uploads, shadow/scene/finish/UI
   passes, optional capture, and presentation in that order.

## Module ownership

### Application

`src/app/` is the composition shell. It may select a world source and connect
adapters, but it does not generate Autumn content. `state.rs` owns mutable GPU
and runtime resources. `input.rs`, `update.rs`, `render.rs`, `ui.rs`, and
`diagnostics.rs` expose focused boundaries around that state.

### Engine

`src/engine/contracts/` owns CPU-only `SurfaceField`/`SurfaceRaster`, generic
object layout, aerial-perspective settings, geometry/dab ranges, render
packets, and physics packets. `src/engine/runtime/` owns camera-distance LOD,
ring replacement, and `WorldRuntime`. `paint/`, `camera/`, `physics/`, and
`render/` own reusable data and adapters.

The engine files do not import `worlds::autumn`, allocate GPU resources during
world building, or create Rapier state during generation. World definitions,
deterministic generation helpers, character support, render targets, and ring
services live in their owning engine submodules; no legacy root facades are
needed.

### World content

`src/worlds/autumn/` owns the Autumn builder, the reference wood (planting, growth,
and bark/leaf dabs), the authored Stage 1/2 trees, and the path/floor/foliage/
flower/undergrowth dabs. It returns CPU data through `WorldSource`; it has no
`wgpu` or Rapier ownership.

## Frame order

```text
native input
  → replay and Rapier physics
  → character pose and camera constraints
  → WorldRuntime LOD/ring update
  → wanderer paint (triangles and dabs, on the terrain height)
  → dynamic, ring, and character dab uploads; figure triangle upload
  → shared camera/world-frame upload
  → world shadow pass (tree meshes and crown-lobe proxies, cache miss only)
  → figure shadow pass (ring and wanderer triangles)
  → sky/terrain/world/figure/dab scene pass (sample-count-aware)
  → color resolve and WGSL minimum-of-four depth resolve when 4× is active
  → finish pass
  → egui UI pass
  → optional PNG readback and runtime report
  → surface presentation
```

## Invariants

- The physics snapshot is the source of truth for player position and velocity.
- World generation is deterministic for a definition, seed, and generation version.
- Render and physics adapters consume packets derived from one CPU build output.
- Dabs remain in world space; orbiting the camera does not regenerate placement.
- Haze is a parameterized render contract and can be disabled by a world config.
- Missing hydrated character assets produce a visible diagnostic fallback.
- The wanderer is repainted every frame from the pose that moves his skin. Each
  vertex and dab carries a bind-pose point through his joints. Only the cloth,
  the hat's attachment and the clock carry over between frames.
- Controls, replay, diagnostics, screenshots, and clean shutdown remain stable.
