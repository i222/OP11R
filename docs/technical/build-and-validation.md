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
synthetic world source. GPU shader behavior still needs a native run on the
target platform.

## Native smoke checks

Run both bounded profiles from the repository root:

```sh
cargo run --release -- --no-setup --quality low --resolution 800x500 --clear warm
cargo run --release -- --no-setup --quality balanced --resolution 960x640 --clear warm
```

Check window creation, GPU adapter/backend diagnostics, resize, movement with
run, walk, jump and strafe, drag look and wheel zoom, the debug layer toggled
with `Backquote` (warm/cool/dark presets, K follow/free camera, P replay,
finish/depth/shadow/brush keys on 4, 5, L, and B), camera obstruction by
trunks, screenshot capture, runtime reports, and clean shutdown. Compare
deterministic runtime fields with the Stage 2 checkpoints in `docs/media/`.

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
