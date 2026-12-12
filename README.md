# Oil Paint World Rust

An experimental native desktop implementation in Rust that attempts to
recreate the visual language and interactive walk of
[Oil Paint](https://patch.gg/blendi/oil-paint). This is an independent
technical implementation, not an official port or a finished game.

[Русская версия README](README.ru.md)

## Status

### Stage 1 — Native foundation and visual baseline

The visual content remains the Stage 1 Autumn baseline:

- a native `winit` window and `wgpu` renderer using the best available native
  GPU backend (Metal on macOS, Vulkan on Linux, and DX12/Vulkan on Windows);
- procedural terrain, path, trees, undergrowth, and painterly dabs;
- sky, static shadows, an offscreen scene pass, and a canvas/finish pass;
- Rapier physics, a controllable character, and a follow camera;
- GLB asset probing and a character adapter with placeholder fallback;
- deterministic input replay, runtime diagnostics, and PNG capture.

### Stage 2 — World framework current slice

The active Autumn runtime now uses the reference-scale terrain field
(`256/1025`) with separate render and playable bounds. Trees use a
deterministic reference-sized forest population with near/middle/far detail,
the clearing hero oak, and entrance gate landmarks. Camera-driven
carpet/undergrowth rings replace the near static floor, while haze, painted
horizon underpainting, and normal-aware bark shading preserve distance depth.
The Stage 1 authored population stays available as a compatibility baseline.

This Stage 2 slice is an implementation step toward reproducing the visual
character of the original Oil Paint: world composition, dab density and
behavior, lighting, atmosphere, paint material, character presentation, and a
broader scene experience. It is not a promise of pixel parity.

Detailed implementation plan: [Stage 2 plan](docs/plans/stage-2-world-framework-plan.md).
Project roadmap: [roadmap](docs/plans/roadmap.md).

### Stage 2.5 — Engine/world modularization

Stage 2.5 is the completed internal architecture slice:

- `main.rs` is a thin native entrypoint;
- `src/app/` owns lifecycle, input, update, rendering, UI, diagnostics, and
  capture composition;
- `src/engine/` owns reusable CPU contracts, `WorldRuntime`, LOD, camera,
  physics, paint data, and renderer adapters;
- `src/worlds/autumn/` owns Autumn-only CPU generation and returns
  `WorldBuildOutput` without creating GPU or Rapier state;
- a synthetic world source validates the engine runtime without Autumn content.

This refactor preserves controls, replay, physics authority, world-space dabs,
diagnostics, screenshot capture, and render order. It does not add a second
playable world or claim new material parity.

Detailed plan: [Stage 2.5 engine/world modularization](docs/plans/stage-2.5-engine-world-modularization-plan.md).

### Stage 3 — Autumn parity (in progress)

Stage 3 moves the Autumn wood toward the original Oil Paint project. Milestone
M1 (mechanics and collisions) is implemented: a kinematic character controller,
the reference locomotion rules, trunk colliders for near trees, the reference
follow camera, and the reference key bindings. M2 adds the reference clip
state machine, 8-way blend space, phase-matched CPU playback, root-track
extraction, posture correction (trunk, head, relaxed hands, arm clearance), and
planted-foot IK. M3 paints the wanderer: his body, hat and cloak are three-tone
brush triangles, and his pins, hat and cloak are dabs that follow his bones.
The M5 figure-lighting pass now applies world-tree shade and a soft five-tap
self-shadow to the painted triangles; figure dabs also receive figure-map
glaze. The manual macOS checks for M1–M3 passed on 4 Dec 2026; the pointer-lock
spike is still open.

M4 ports the reference forest: its random sequence and planting order, the tree
growth, and the bark and leaf dabs at the reference's counts per tier. Tests check
these against the reference's own numbers at full dab density. M4 also includes
the reference carpet and growth rings, litter palette, and 2,600 GPU-instanced
sky strokes. Automated tests check the golden tree, bark and leaf totals, and the High
static dab-layer budgets within ±5%. M4 is complete and was accepted after
visual review.

The M5 MSAA slice is integrated: Low defaults to 1×, Balanced/High to 4×, and
the startup dialog offers an individual toggle that resets when a preset is
selected. Supported 4× uses color resolve plus a WGSL minimum-of-four depth
resolve; unsupported adapters fall back to 1× with the reason shown in
diagnostics. Shadow maps, finish, and UI remain 1×. Low 1× / Balanced 4× Metal
smoke runs, including live resize, capture, and clean shutdown, passed on
4 Dec 2026.

The M5 lighting slice now uses one world-sun direction for sky, terrain, haze,
figure paint, and shadow cameras. The world shadow map follows quality
(2048×1280 on Low, 4096×2560 on Balanced/High); reference crown lobes cast into
it through shadow-only ellipsoid proxies, and foliage blends toward a backlit
palette as the view turns toward the sun. Since world geometry and sun are
static, the world shadow map is rendered once and reused; the figure shadow map
still updates each enabled frame. World dabs and figure triangles sample the
world map; triangles combine it with the five-tap figure map, and character
dabs receive the figure-map glaze. Remaining figure/mist parity and full
performance measurement are still open (the latter is M7); the user opted to
skip the M5 visual edge review.
Sun shafts use 22 view-ray samples over up to 85 m; they are
enabled on Balanced/High, disabled on Low, and visible in finish mode (`4` after
Backquote). Haze keeps the thinner `0.0075` density by default; the startup
dialog can select the reference `0.0105` density, and choosing a quality preset
resets that option. Runtime diagnostics now split last-frame CPU-side elapsed
time into update, UI, render/submit, capture, and full-frame values; approximate
GPU time and its share of the preset frame budget are sampled with wgpu
timestamp queries when supported. Unsupported adapters show `GPU: n/a` while
keeping the CPU timings; sustained performance targets remain part of M7.

M6 uses CPU `WorldWind` for the reference `gustAt` and `0.4 + 3.2·gust²` air
field in cloak physics and falling-leaf motion/visibility. In WGSL,
`world_gust_at` shares the two-band reference gust between floor growth and
canopy leaves. Stable per-leaf thresholds trigger the warm pale-back
(`1.0, 0.92, 0.6`) during gusts; reference leaves use `q.x`, while authored
canopy dabs use stable hashes. It complements rather than replaces M5's
view-dependent sun backlight. The dynamic field now uses the reference budgets:
2,400 falling leaves (900 on Low) and a 260-slot kick-particle pool. Both
effects use reference sun/shade tints driven by world and figure shadow
visibility; kicks emit on grounded footfalls above 2.4 m/s.

Detailed plan: [Stage 3 Autumn parity plan](docs/plans/stage-3-autumn-parity-plan.md).

## Preview

![Stage 1 Autumn world overview](docs/media/screenshot-1795942477954.png)

*Stage 1 overview: the procedural Autumn world slice with its path, trees,
ground dabs, and runtime diagnostics overlay.*

![Stage 1 character and painterly path](docs/media/screenshot-1795942521841.png)

*Stage 1 close-up: the character bridge, painterly path surface, foliage, and
interactive controls.*

![Stage 2 startup configuration](docs/media/Screenshot%202026-11-30%20at%2019.01.17.png)

*Stage 2 setup: world, resolution, quality preset, and performance budgets are
selected before world generation.*

![Stage 2 Autumn forest runtime](docs/media/screenshot-1796061957549.png)

*Stage 2 runtime checkpoint: the reference-scale Autumn forest with
near/middle/far tree detail, painterly ground coverage, distance haze, and the
runtime diagnostics bar.*

![Stage 3 M4 Autumn forest](docs/media/screenshot-1796298363770.png)

*Stage 3 M4 checkpoint: the reference-scale Autumn forest port with the painted
wanderer and golden-checked tree, bark, and foliage generation.*

![Stage 3 M4 forest floor in progress](docs/media/screenshot-1796302587394.png)

*Mid-M4 snapshot: the wanderer among the painted forest floor and fallen-leaf
carpet, with the reference-scale trees in the background.*

![Stage 3 M4 sky strokes](docs/media/screenshot-1796325627874.png)

*M4 Sky checkpoint: the upward view shows 2,600 broad, pale diagonal sky strokes.
It was captured with a custom low-density forest profile to expose the sky, not
with the High preset.*

![Stage 3 M5 foliage from the side turned away from the sun](docs/media/screenshot-1796387532417.png)

*Balanced 4× Metal capture from the side turned away from the sun.*

![Stage 3 M5 sun-facing foliage backlight](docs/media/screenshot-1796389270012.png)

*At the sun-facing angle, the view-dependent backlight brightens the foliage
and front-facing paint.*

![Stage 3 M6 gust-driven canopy pale-back](docs/media/screenshot-1796409243563.png)

*Balanced 4× Metal capture: gusts add a warm pale-back to some canopy dabs;
the effect is intermittent, with M5's view-dependent backlight still active.*

## Quick start

Requirements: current stable Rust and a `wgpu`-compatible graphics adapter.
macOS with Metal remains the primary target; native backend selection also
supports Vulkan on Linux and DX12/Vulkan on Windows.

Install Rust from scratch with the official `rustup` installer:

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
rustup default stable
```

```sh
git lfs install
git lfs pull
cargo run --release -- --clear warm
```

Run the command from the repository root. `--clear` accepts `warm`, `cool`, and
`dark`.

When no performance parameters are provided, the application opens a graphical
startup dialog before building the world. It supports world and resolution
selection, a quality preset, and individual controls for terrain cells,
content extent, dab/forest density, haze density, leaves, particles, shadows,
MSAA, FPS, and frame latency. Low defaults to 1× MSAA; Balanced and High
default to 4×.
`--setup` forces the dialog; `--no-setup` accepts the safe defaults.

On an older GPU, start with a bounded performance preset:

```sh
cargo run --release -- --quality low --resolution 800x500
```

To choose the world, window size, and quality before world generation:

```sh
cargo run --release -- --setup
```

The current world choice is `autumn`; supported resolutions are `800x500`,
`960x640`, and `1280x800`; quality presets are `low`, `balanced`, and `high`.
The dialog is prefilled with the safe `Autumn test`, `800x500`, and `Low`
selection. Quality reduces generated and uploaded dab/tree/effect counts,
disables shadows in `Low`, and paces presentation; it is not only viewport
scaling.

Without Git LFS, the application can still start with a placeholder character.
Full character-bridge validation requires:

- `assets/figure/starter-man.glb`;
- `assets/figure/starter-man-clips.glb`.

To test alternate GLB files:

```sh
cargo run --release -- \
  --body-asset path/to/starter-man.glb \
  --clips-asset path/to/starter-man-clips.glb
```

The shorter `--asset <path>` option can be used as a clips-asset override.

For a one-shot capture, `--capture-after <seconds>` writes one PNG and its runtime
report to `artifacts/` after that many seconds of run time, then quits. It does not
open the startup dialog unless `--setup` is also given. A value that is not a finite
number of at least 0 is ignored, and the application runs normally.

```sh
cargo run --release -- --no-setup --quality low --resolution 800x500 --capture-after 20
```

## Controls

Main controls (the reference bindings, plus the Stage 2 camera and replay keys):

- `W` / `A` / `S` / `D` or arrow keys — move, relative to the camera;
- `Shift` — sprint while held; `Alt` — walk while held; `Q` — cycles run, walk and sprint (run by default);
- `Space` — jump;
- `F` or right mouse button — strafe;
- left-mouse drag — look: the view turns with the mouse;
- mouse wheel — zoom in and out;
- `K` — follow / free camera; in free mode the drag orbits and the wheel zooms;
- `P` — start the scripted replay;
- `Backquote` — turn the debug keys on or off;
- `Escape` — close the window.

Debug keys, active after `Backquote`:

- `1` / `2` / `3` — warm / cool / dark clear preset;
- `+` / `-` — zoom;
- `U` — mutate the selected dab;
- `4` — raw scene / finish pass;
- `5` — depth/world-position debug;
- `6` — world shadow-map depth debug (empty areas are black);
- `L` — toggle static shadows;
- `B` — show the brush atlas;
- `R` / `H` / `G` / `T` — switch debug channel;
- `C` — copy runtime diagnostics;
- camera button — save a timestamped PNG and runtime report to `artifacts/`.

The runtime diagnostics include the selected world/resolution/quality and the
effective density/FPS/shadow budgets. See the detailed
[Stage 2 performance plan](docs/plans/stage-2-performance-plan.md).

## Architecture

```text
src/main.rs
├── app/
│   ├── lifecycle and input
│   ├── CPU/runtime update
│   ├── render/UI composition
│   └── diagnostics and capture
├── engine/
│   ├── contracts and packets
│   ├── runtime/LOD/rings
│   ├── camera/physics/paint
│   └── GPU renderer adapters
└── worlds/autumn/
    └── CPU-only Autumn generation

shaders/
└── WGSL passes for dabs, terrain, sky, shadows, grid, and finish
```

Core dependencies:

- `wgpu` — GPU abstraction and render passes;
- `winit` — window and input events;
- `rapier3d` — physics and character movement;
- `gltf` — GLB parsing and asset diagnostics;
- `glam` — math;
- `egui` — runtime diagnostics.

See the [technical documentation](docs/technical/README.md) for more detail.

## Repository layout

- `src/` — Rust runtime;
- `shaders/` — WGSL shaders;
- `tools/golden/` — Node scripts that regenerate the golden test constants; the app does not need them;
- `assets/` — character assets and attribution;
- `docs/technical/` — current technical documentation;
- `artifacts/` — local timestamped screenshots and runtime reports;
- `tmp/` — local temporary data.

## Current limitations

- only one Autumn slice is currently supported;
- the application targets native desktop, not the web;
- there is no user-facing paint mode: dabs are generated by the scene;
- full visual animation parity is still in progress;
- visual parity with the original is not currently claimed;
- mouse look is a left-mouse drag for now; pointer lock is not implemented;
- gamepad input is not supported;
- release packaging, an installer, and CI are not configured yet.

## License and attribution

The source code is distributed under the [MIT License](LICENSE).

This project is inspired by [Oil Paint](https://patch.gg/blendi/oil-paint) and
uses separately attributed character assets:

- Patch's starter man — MakeHuman, CC0 1.0;
- animation clips — Quaternius Universal Animation Library, CC0;
- see [`assets/README.md`](assets/README.md) for provenance and usage notes.
