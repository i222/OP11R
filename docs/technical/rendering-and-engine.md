# Rendering and engine

## GPU backend

The renderer uses `wgpu` and WGSL. The native application enables all supported
`wgpu` backends and selects the best adapter for the current platform: Metal
on macOS, typically Vulkan on Linux, and DX12 or Vulkan on Windows. The
surface, device, queue, format, and frame pacing are initialized by the app
state; GPU ownership remains inside engine/render and the paint adapters.

Key resources include the camera uniform, offscreen scene color/depth target,
depth target, shadow maps, brush atlas, terrain buffers, world geometry buffers,
dab instance buffers, the GPU floor rings' height/classification/noise textures
and separate carpet/growth uniforms, the painted wanderer's triangle buffer with its
palette uniform and grain texture, and egui resources.

## Pass order

1. tree shadow depth pass;
2. figure shadow depth pass: the debug ring and the painted wanderer's triangles;
3. sky, terrain underpainting, and batched world geometry, with the debug ring;
4. painted wanderer triangles (`shaders/figure.wgsl`);
5. static, procedural carpet/growth, dynamic, and character dab batches (pins,
   hat, cloak, and the marker);
6. finish/raw fullscreen pass;
7. egui diagnostics;
8. optional surface readback and presentation.

The order is intentionally preserved by `app/render.rs`. Finish and depth debug
remain runtime controls, not separate application modes. The wanderer's paint is
described in [character paint](character-paint.md).

## Dab contract

A `Dab` stores a world-space position, tangent direction, size, primary and
secondary colors, seed, brush cell, normal, height, semantics, and dynamics.
The brush atlas exposes RGB, height, coverage, and streak channels. The WGSL
dab pass applies coverage, streak, height/impasto, wind/glaze parameters, and
the shared aerial-perspective contract.

Surface-laid dabs use terrain normals and remain pinned in world coordinates.
Tree, foliage, and growth-ring dabs may use camera-facing semantics. The
wanderer's pins, hat, and cloak are camera-facing cards written as surface-laid
dabs with the eye as their normal; the shader ignores their minimum screen size (see
[character paint](character-paint.md)). Camera orbit must not change any dab's
world anchor. The engine packet carries geometry and dab ranges keyed by stable
object ID.

## World and surface

The CPU surface is sampled once and rasterized into height, normal, and
classification buffers. Terrain mesh, placement, Rapier terrain, and camera
ground checks consume that raster or the same source contract. The Autumn
builder adds path, trees, floor, foliage, flowers, and undergrowth packets. The
tree layer holds each tree's bark marks in their own range, so representation LOD
fades a tree as a unit; the foliage layer holds the reference leaves, with the
ground foliage appended, and fades them per dab in the shader.

Representation LOD uses stable near/middle/far weights and hysteresis. The
carpet and growth rings evaluate their reference grids and stable dab identities
in WGSL from `instance_index`; they sample the shared surface raster and seeded
noise sheet, so camera movement does not rebuild or upload CPU dab arrays. The
legacy CPU ring representatives remain available for diagnostics/tests but are
not submitted to the renderer. Finite floor dabs use the `FloorStatic` profile
near the camera. Haze is a configurable parameter set, so a future night
configuration can pass `HazeSettings::NONE` without a renderer branch.

## Shadows and resize

`ShadowRenderer` owns separate tree and figure depth targets, both 1024² and lit
from one light matrix. World and terrain receivers consume the shared shadow bind
groups; the figure target feeds the glaze on world dabs. On resize, surface
configuration, camera projection, scene targets, depth resources, screenshot
size, and egui screen descriptors must be updated together.

Surface format is selected from adapter capabilities; capture code handles the
actual format rather than assuming a fixed RGBA surface.
