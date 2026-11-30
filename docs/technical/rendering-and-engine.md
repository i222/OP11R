# Rendering and engine

## GPU backend

The renderer uses `wgpu` and WGSL. The native application enables all supported
`wgpu` backends and selects the best adapter for the current platform: Metal
on macOS, typically Vulkan on Linux, and DX12 or Vulkan on Windows. The
surface, device, queue, format, and frame pacing are initialized by the app
state; GPU ownership remains inside engine/render and the paint adapters.

Key resources include the camera uniform, offscreen scene color/depth target,
depth target, shadow maps, brush atlas, terrain buffers, world geometry buffers,
dab instance buffers, and egui resources.

## Pass order

1. tree shadow depth pass;
2. figure shadow depth pass;
3. sky and terrain underpainting;
4. batched world geometry and static/dynamic dabs;
5. finish/raw fullscreen pass;
6. egui diagnostics;
7. optional surface readback and presentation.

The order is intentionally preserved by `app/render.rs`. Finish and depth debug
remain runtime controls, not separate application modes.

## Dab contract

A `Dab` stores a world-space position, tangent direction, size, primary and
secondary colors, seed, brush cell, normal, height, semantics, and dynamics.
The brush atlas exposes RGB, height, coverage, and streak channels. The WGSL
dab pass applies coverage, streak, height/impasto, wind/glaze parameters, and
the shared aerial-perspective contract.

Surface-laid dabs use terrain normals and remain pinned in world coordinates.
Tree, foliage, and character dabs may use camera-facing semantics, but camera
orbit must not change their world anchors. The engine packet carries geometry
and dab ranges keyed by stable object ID.

## World and surface

The CPU surface is sampled once and rasterized into height, normal, and
classification buffers. Terrain mesh, placement, Rapier terrain, and camera
ground checks consume that raster or the same source contract. The Autumn
builder adds path, trees, floor, foliage, flowers, and undergrowth packets.

Representation LOD uses stable near/middle/far weights and hysteresis. The
camera-driven carpet and undergrowth rings are separate replacement coverage;
finite floor dabs use the `FloorStatic` profile near the camera. Haze is a
configurable parameter set, so a future night configuration can pass
`HazeSettings::NONE` without a renderer branch.

## Shadows and resize

`ShadowRenderer` owns separate tree and figure depth targets. World and terrain
receivers consume the shared shadow bind groups. On resize, surface
configuration, camera projection, scene targets, depth resources, screenshot
size, and egui screen descriptors must be updated together.

Surface format is selected from adapter capabilities; capture code handles the
actual format rather than assuming a fixed RGBA surface.
