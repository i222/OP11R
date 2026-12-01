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
synthetic world source. M2 additionally validates the 33-clip library,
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
struct sizes; and naga validation of `shaders/figure.wgsl`. The body tests need
the hydrated GLB files and fail without them.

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
finish/depth/shadow/brush keys on 4, 5, L, and B), camera obstruction by
trunks, screenshot capture, runtime reports, and clean shutdown. Compare
deterministic runtime fields with the Stage 2 checkpoints in `docs/media/`.

For the painted wanderer, compare the body, hat, cloak and pins with the
reference views `start`, `close` and `back`, and check the cloak while running.
Known gaps are listed in [character paint](character-paint.md#deviations-from-the-reference),
including the disagreement between his shading and his cast shadow.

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
