# Build and validation

## Requirements

- a `wgpu`-compatible graphics adapter (macOS with Metal is the primary
  target);
- stable Rust with edition 2024 support;
- Git LFS for hydrated character assets;
- a `wgpu`-compatible graphics adapter.

The Cargo package is at the repository root. The current target is native Rust;
Node.js, npm, browsers, and Playwright are not required.

## Static quality gates

Run after Rust changes:

```sh
cargo fmt --check
cargo check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
git diff --check
```

`cargo test` covers deterministic seed/surface contracts, packet ownership,
LOD/ring behavior, dab semantics, the kinematic character controller and
locomotion rules, trunk collisions, camera follow and obstruction, and the
synthetic world source. Renderer checks also validate the WGSL depth-resolve
shader and the 1× fallback/4× sample-count policy. M2 additionally validates the 33-clip library,
8-way blend/transition logging, planted-foot slide at walk, run and sprint
speeds, locomotion playback rate against the measured stride, the 30 finger
joints used by relaxed hands, and a per-frame pose-change bound for a scripted
walk, run, stop and stand, in `engine::character::motion` and
`engine::character::skin`. GPU shader behavior still needs a native run on the
target platform.

M3 adds tests under `engine::character::figure`, `engine::contracts::figure` and
`engine::render::figure`. They cover the joints and meshes the paint needs; one
frame painting every part with more than 500 dabs; every fifth pin within 2 cm
of the painted body at step 40 of a walk; the pin stream, pin counts and hat
counts; the cloth staying finite, near its collar and above the ground; the GPU
struct sizes; and naga validation of `shaders/figure.wgsl` and `shaders/dab.wgsl`
(including its procedural floor-ring entry points). The body tests need the
hydrated GLB files and fail without them.

The M5 forest regression tests also check that every grown crown cluster has
one finite shadow lobe, that lobe-to-proxy scaling matches the reference, and
that proxies reach the world render packet. The Naga shader test validates
`shaders/shadow_proxy.wgsl` alongside the foliage backlight path in
`shaders/dab.wgsl`.
Runtime reports include `shadow_proxies=<count>` to distinguish missing proxy
data from a depth-pass or receiver visibility issue; a nonzero count does not
by itself verify the GPU shadow map contents. Debug key `6` displays the world
shadow-depth texture (empty texels are black, caster depths are grayscale);
this separates a populated caster map from a receiver-visibility issue.

## Autumn reference golden values

Some Autumn tests compare the port with values dumped from the reference project
(`src/world/forest.js`, `land.js`, `noise.js`, at commit `804c65f`, Release 1.1.3)
with Node v22 (checked with 22.23.2):

- `src/engine/world/golden.rs` (test-only): the noise permutation, 1024 noise
  samples, and the way distance and clearing at 1024 grid points. The tests in
  `engine::world::noise` and `engine::world::config` check them to 1e-12 and 1e-9.
- `src/worlds/autumn/golden.rs` (test-only): the first 64 `rng(4471)` draws, the
  planted tree count per tier and per species, the first and last trees, the
  leaf and bark dab counts per tier and per tree, the understorey counts, and the
  sums and the first leaves of the forest dabs. The tests in
  `worlds::autumn::{rng, forest, forest_grow, forest_dabs}` check counts exactly
  and sums and positions to 1e-9 relative.

The generator is in the repository, in `tools/golden/`. `dump.mjs` reads a copy of
the reference's `src/` from a golden folder and writes `out/golden.json`.
`to_rust.mjs` turns that file into the two Rust files above. The golden folder is
`tmp/golden/` (git-ignored) unless `GOLDEN_DIR` names another one. Its `ref/`
holds the copy of the reference, with `three` 0.186.1 installed beside it. The
reference original is never written. To regenerate, run from the repository root:

```sh
node tools/golden/dump.mjs
node tools/golden/to_rust.mjs
cargo fmt
```

These three steps reproduce the committed files byte for byte. The tests need
neither Node nor the golden folder.

These counts are the reference's at full density (`forest_density` and
`dab_density` 1.0, the High preset, 1025 raster). Lower presets thin the planted
trees and their marks by stable hashes, and the Low preset (the default) samples
the heights from a 513 raster, so its tree heights differ slightly. The landmarks
are never thinned.

## Native smoke checks

Run both bounded profiles from the repository root:

```sh
cargo run --release -- --no-setup --quality low --resolution 800x500 --clear warm
cargo run --release -- --no-setup --quality balanced --resolution 960x640 --clear warm
```

Check window creation, GPU adapter/backend diagnostics, resize, movement with
run, walk and sprint (Q cycles them), jump and strafe, drag look, wheel zoom,
K follow/free camera, and
P replay, then the debug layer toggled with `Backquote` (warm/cool/dark presets,
finish/depth/shadow-map/shadow-toggle/brush keys on 4, 5, 6, L, and B), camera obstruction by
trunks, screenshot capture, runtime reports, and clean shutdown. Compare
deterministic runtime fields with the Stage 2 checkpoints in `docs/media/`.
For MSAA, check Low starts at 1×, Balanced/High at 4×, changing presets restores
their defaults, and the selected-mode diagnostic reports requested and active
counts (including any fallback reason). Resize and capture in both 1× and 4×.
For the M5 forest pass, enable shadows with `L`, orbit between the sun-facing
and shaded sides of the foliage, and confirm crown-lobe shade reaches world
dabs and the wanderer. The figure's triangles should darken under tree shade
and show a soft self-shadow. Use `6` to
inspect the world shadow-depth map: black is clear depth and grayscale marks
casters. A populated map does not prove that the dab receiver samples the
expected region.
The 4 Dec Balanced 4× Metal angle captures show the foliage backlight brightening
when viewed from the sun-facing side. In the same view, toggling the shadow map
did not make crown-lobe shade on world dabs clearly distinguishable. A later
depth-debug capture shows a populated world map, with `shadow_proxies=12661`.
A fixed close view around the hero oak, captured with `--shadows on` and
`--shadows off`, shows cooler, darker world dabs under the canopy when shadows
are enabled. This confirms the receiver path is active, but individual
crown-lobe shadows are not yet cleanly separable from trunk and branch shadows;
keep user visual acceptance open. Figure triangles now sample the world map
and the five-tap figure map; compare them with shadows enabled and disabled.
For sun shafts, toggle finish with `4`: `sun_shafts=false` is expected on Low
and `true` on Balanced/High. The finish shader integrates 22 jittered samples
along each view ray, up to 85 m, using exponential attenuation, both shadow
maps, and the shared noise sheet for streak modulation. Raw mode shows no shafts.

For the painted wanderer, compare the body, hat, cloak and pins with the
reference views `start`, `close` and `back`, and check the cloak while running.
Known gaps are listed in [character paint](character-paint.md#deviations-from-the-reference);
review the new tree shade and soft self-shadow on the figure by eye.

## One-shot capture and the Stage 3 baseline

`--capture-after <seconds>` writes one PNG and its runtime report to `artifacts/`
after that many seconds of run time, then quits. The README's CLI section has the
details. The baseline below was taken this way on the development Mac (NVIDIA
GeForce GT 750M, Metal), at 800×500 (1600×1000 pixels at 2× scale), with
`--no-setup --max-fps 60 --capture-after 20`. It compares the HEAD rows, commit
`97f1331` (the state before M4), with the working-tree rows, which hold the M4 changes
now committed in `c8c98f9` and `9f09e14`. Both builds include the `src/app/` capture
files, so both take the same flag. The engine and world code of each row is its own
build's:

| Preset | Build | Tree objects (near / middle / far) | Bark dabs (`Tree` layer) | Leaf dabs (`Foliage` layer) | Frame interval (`dt_ms`) |
| --- | --- | --- | --- | --- | --- |
| Low, raster 513 | HEAD | 1027 (153 / 250 / 624) | 54 074 | 10 197 | 34.2 ms |
| Low, raster 513 | working tree | 1100 (133 / 273 / 694) | 8 549 | 57 629 | 37.9 ms |
| Balanced, raster 769 | HEAD | 1953 (272 / 489 / 1192) | 220 220 | 18 540 | 66.7 ms |
| Balanced, raster 769 | working tree | 2106 (265 / 503 / 1338) | 37 617 | 222 365 | 66.7 ms |
| High, raster 1025 | HEAD | 2893 (398 / 736 / 1759) | 617 764 | 33 372 | 66.7 ms |
| High, raster 1025 | working tree | 3109 (403 / 718 / 1988) | 106 345 | 599 704 | 66.7 ms |

At High the working tree matches the golden constants: 3109 trees (`TREE_COUNT`),
tiers 403 / 718 / 1988, bark 106 345 (`BARK_TOTAL`), and 566 332 forest leaves
(`LEAF_TOTAL`) plus the 33 372 dabs of `foliage_dabs`, which the port does not change.

The M4 High budget test checks the static dab layers within ±5%, and the carpet
(663,552 slots), growth (221,184 slots) and sky (2,600 strokes) budgets. Bark
(106,345) and forest leaves (566,332) are golden totals. The other layers are this
crate's own budgets, which guard against drift and are not reference counts. At
`floor_density=0.72` they are: TreeFloor 151,212 (`PER_TREE_DAB_TARGET` 1,500 and the
per-tree classes), Path 4,200 (`PATH_DAB_COUNT`), Undergrowth 12,960
(`UNDERGROWTH_DAB_TARGET` 18,000), and Flowers 691 (`FLOWER_DAB_TARGET` 960). Foliage
(599,704) is the 566,332 forest leaves plus the 33,372 existing ground-foliage dabs
(`GRASS_DAB_TARGET` 45,000 and `LEAF_DAB_TARGET` 1,350, scaled by 0.72).
`sky.wgsl` is included in the Naga shader validation test.

Capture a High checkpoint on macOS with:

```sh
cargo run --release -- --no-setup --quality high --resolution 800x500 --clear warm --capture-after 6
```

Frame intervals are FIFO presentation intervals. On a 60 Hz display, presentation
comes in steps of about 16.7 ms, so these numbers bound the frame cost from above;
they do not measure it. Runtime diagnostics report last-frame CPU-side elapsed
time for update, UI preparation, render command encoding/submission, capture
readback/PNG writing (zero on ordinary frames), and the whole frame. Render
submission includes surface acquisition and `queue.submit`; it does not measure
GPU execution. When the adapter supports both `TIMESTAMP_QUERY` and
`TIMESTAMP_QUERY_INSIDE_ENCODERS`, the renderer writes GPU timestamps around
shadow, scene, depth-resolve, finish, and UI passes. It resolves the pair into a
readback buffer asynchronously, allows at most one sample in flight, and reports
the latest completed `gpu_ms` and its `gpu_budget_percent` without blocking
ordinary frames. The percentage uses the selected preset's target frame interval.
Unsupported adapters report `gpu_timestamp_queries=unavailable` and `gpu_ms=n/a`;
CPU phase timings remain available. This is a per-frame diagnostic, not a
sustained benchmark; encoder timestamp boundaries are best-effort and may be
reordered by the driver. The 60-second preset runs and performance targets
remain in M7.

## Assets

Hydrate and verify the character files before character acceptance:

```sh
git lfs install
git lfs pull
file assets/figure/starter-man.glb assets/figure/starter-man-clips.glb
```

A missing or invalid GLB must remain a diagnostic placeholder fallback, not an
undocumented failure.

## Runtime outputs

The camera button writes a timestamped PNG and a neighboring runtime report to
`artifacts/`. These are local validation outputs, not source inputs. Do not
commit `target/`, temporary data, private captures, or machine-specific paths.
