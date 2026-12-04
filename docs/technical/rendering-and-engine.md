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

## Scene MSAA

The startup dialog defaults to 1× on Low and 4× on Balanced/High; the individual
`4× MSAA` toggle can override the preset until another preset is selected. If
the adapter cannot use 4× for the selected scene color and depth formats, the
renderer falls back to 1× and reports both the requested and active counts with
the reason.

At 4×, the sky, terrain, world color, figure color, and dab/floor-ring pipelines
render into multisampled scene color and depth. Wgpu resolves color into the
single-sample scene texture. `depth_resolve.wgsl` reads the four depth samples,
chooses the minimum (nearest covered surface), and writes it into the
single-sample depth texture consumed by finish. Shadow maps, finish, and egui
remain 1×. Resize recreates the attachments and refreshes the resolve bindings.

## Pass order

1. world shadow depth pass on the initial enabled frame (cached afterward);
2. figure shadow depth pass: the debug ring and the painted wanderer's triangles;
3. scene pass: sky, terrain, world, figure, and dab/floor-ring pipelines; color
   resolves here when 4× is active;
4. WGSL scene-depth resolve into single-sample depth when 4× is active;
5. finish/raw fullscreen pass;
6. egui diagnostics;
7. optional surface readback and presentation.

The order is intentionally preserved by `app/render.rs`. Finish and depth debug
remain runtime controls, not separate application modes. The wanderer's paint is
described in [character paint](character-paint.md).

## Dab contract

A `Dab` stores a world-space position, tangent direction, size, primary and
secondary colors, seed, brush cell, normal, height, semantics, and dynamics.
`DabDynamics` also carries the stable foliage gust threshold and an optional
sun/shade profile for falling leaves and kick particles. The brush atlas exposes
RGB, height, coverage, and streak channels. The WGSL dab pass applies coverage,
streak, height/impasto, wind/glaze parameters, and the shared
aerial-perspective contract.

The ordinary `Foliage` profile stores a fully backlit palette endpoint in
`secondary_color`; `dab.wgsl` blends toward it by
`pow(max(dot(view, sun), 0), 2)`. The palette endpoints are generated on the CPU,
and the shader uses the shared world-sun direction, so the backlight changes
with the view without rebuilding dab buffers. `FoliageCore` keeps its dark
anchor color.

Surface-laid dabs use terrain normals and remain pinned in world coordinates.
Tree, foliage, and growth-ring dabs may use camera-facing semantics. The
wanderer's pins, hat, and cloak are camera-facing cards written as surface-laid
dabs with the eye as their normal; the shader ignores their minimum screen size (see
[character paint](character-paint.md)). Camera orbit must not change any dab's
world anchor. The engine packet carries geometry and dab ranges keyed by stable
object ID.

## Wind and dynamic leaves

`engine/world/wind.rs` centralizes the reference CPU `gustAt` field and `air`
formula (`0.4 + 3.2·gust²` m/s) at world positions and time. The M6 slices use
it for cloak Verlet drag and falling-leaf drift/visibility; the shared
direction also feeds `WorldRenderFrame`. In WGSL, `world_gust_at` shares the
reference two-band gust formula between floor growth and canopy leaves. Each
ordinary canopy leaf carries a stable threshold: reference-generated leaves
store `q.x`, while authored leaves use a deterministic per-dab hash. When the
threshold is below `gust * 0.3`, the shader blends toward `(1.0, 0.92, 0.6)` by
`0.4 * mix(0.5, 1.0, sunAt(P + N * 0.9))`. The world-shadow visibility supplies
`sunAt`; a negative threshold disables the effect for non-leaves and core dabs.
This gust pale-back is separate from the M5 view-dependent sun backlight.

The frame-driven `DynamicDabField` uses the reference budgets: 2,400 falling
leaves (900 on Low) and a 260-slot kick-particle pool. Its instance data marks
falling-leaf and kick dabs with separate sun/shade profiles; kicks are emitted
on grounded footfalls above 2.4 m/s. The dab shader combines world-shadow and
figure-shadow visibility for `sunAt`, then blends
between the reference shade tints `(0.36, 0.3, 0.36)` and `(0.42, 0.3, 0.34)`
using the reference turnover terms (`0.72 + 0.28·turnOver` for leaves and
`0.75 + 0.25·turnOver` for kicks). Other dabs retain the existing cool-shadow
path.

## World and surface

The CPU surface is sampled once and rasterized into height, normal, and
classification buffers. Terrain mesh, placement, Rapier terrain, and camera
ground checks consume that raster or the same source contract. The Autumn
builder adds path, trees, floor, foliage, flowers, and undergrowth packets. The
tree layer holds each tree's bark marks in their own range, so representation LOD
fades a tree as a unit; the foliage layer holds the reference leaves, with the
ground foliage appended, and fades them per dab in the shader.
Reference crown lobes also travel through the CPU render packet as shadow-only
ellipsoid proxies: a detail-1 icosphere at `0.36 ×` the lobe radius, squashed to
`0.8 ×` on the vertical axis. `ShadowProxyRenderer` draws them only in the world
shadow-depth pass; it does not add color geometry or alter the figure shadow pass.

Representation LOD uses stable near/middle/far weights and hysteresis. The
carpet and growth rings evaluate their reference grids and stable dab identities
in WGSL from `instance_index`; they sample the shared surface raster and seeded
noise sheet, so camera movement does not rebuild or upload CPU dab arrays. The
legacy CPU ring representatives remain available for diagnostics/tests but are
not submitted to the renderer. Finite floor dabs use the `FloorStatic` profile
near the camera. Haze is a configurable parameter set, so a future night
configuration can pass `HazeSettings::NONE` without a renderer branch.
D5 keeps the accepted default density at `0.0075`; `StartupConfig::reference_haze`
exposes the reference density `0.0105` in the startup dialog (not as a CLI
option), and choosing a quality preset resets it. `WorldDefinition` receives
the selected density before world generation, and startup/runtime diagnostics
report it. The `WorldRenderFrame::mist_between` regression checks the shared
distance formula at 100 m and 300 m: default opacity `0.3625`/`0.8946`, reference
opacity `0.4675`/`0.9572`.

## Shadows and resize

`ShadowRenderer` owns independent world and figure depth targets. Autumn sets
the world map to 2048×1280 on Low and 4096×2560 on Balanced/High; the figure map
is 256×256. Each map has its own orthographic camera, with the figure camera
following the character. Terrain and world dabs sample the world map. Dab layers
that request a figure glaze sample the figure map with five taps, spaced by
1.5 texels; the depth bias and filter radius come from the world shadow contract.
The static world map is rendered once per world and reused; a dedicated shadow
vertex buffer keeps camera-driven color-LOD fades from invalidating it. The
figure map remains dynamic and is rendered each enabled frame.
The logical Depth32 footprint is 10.25 MiB on Low and 40.25 MiB on Balanced/High;
runtime diagnostics report this estimate. They also report the latest completed
approximate GPU frame time and its share of the preset budget when timestamp-query
features are supported; sustained full-scene performance profiling remains in M7.

Autumn supplies one normalized sun direction through `AutumnWorldBuilder::sun()`.
The app passes it to the sky, terrain and haze frame, figure paint, and both
shadow cameras. Terrain and world dabs sample the world depth map; dab layers
that request figure glaze sample the separate figure map. Painted figure
triangles evaluate `sunAt` from both maps at a small normal offset; the figure
map uses the reference's weighted five-tap filter, and the resulting light
level also drives the warm ground bounce and cool skylight in shade. Character
dabs opt into the figure-map glaze. On resize, surface configuration, camera
projection, scene targets, depth resources, screenshot size, and egui screen
descriptors must be updated together.

Surface format is selected from adapter capabilities; capture code handles the
actual format rather than assuming a fixed RGBA surface.
