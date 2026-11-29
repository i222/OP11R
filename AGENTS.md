# Oil Paint World Rust project instructions

These instructions apply to the whole repository.

## Project scope

- This repository is a native desktop Rust experiment inspired by and attempting
  to recreate the visual language of [Oil Paint](https://patch.gg/blendi/oil-paint).
- The reference project is read-only. Use it for behavior, visual, asset, and
  provenance reference; do not edit or vendor its source into this repository.
- The primary target is macOS with a native window and a Metal-backed `wgpu`
  surface. Do not add a browser, JavaScript, TypeScript, Vite, Tauri, GPUI, or
  webview architecture unless the user explicitly changes the target.
- This is a focused vertical slice, not a finished game or a promise of pixel
  parity with the reference project.

## Architecture

- The Cargo package lives at the repository root. Run Cargo commands from this
  directory.
- `src/main.rs` owns the `winit` event loop, application lifecycle, and
  composition of the runtime modules. Keep new subsystems in focused modules.
- Keep CPU world generation, camera state, input, Rapier physics, character
  adaptation, and GPU rendering separated by clear data boundaries.
- `wgpu` resources and render passes belong in renderer modules. WGSL source
  belongs in `shaders/` and is loaded with compile-time paths from `src/`.
- Preserve deterministic world generation, input replay, world-space dab
  placement, and stable camera/physics behavior when changing renderer code.
- Preserve the existing CLI options, keyboard controls, diagnostics, and
  screenshot behavior unless the user explicitly requests a behavior change.

## Assets and provenance

- Character GLB files live in `assets/figure/` and are tracked with Git LFS.
  Keep them as binary assets or valid LFS pointers; do not silently replace
  them with generated files.
- Keep asset attribution and license information in `assets/README.md`.
- Do not remove or weaken the project `LICENSE`, `.gitattributes`, or asset
  provenance while reorganizing the repository.
- Generated build output belongs in `target/`, screenshots and runtime reports
  in `artifacts/`, and temporary data in `tmp/`; these are not source inputs.

## Safety and change discipline

- Do not commit, push, reset, checkout, or stash on behalf of the user.
- Do not add secrets, credentials, private runtime data, or machine-specific
  paths.
- Ask before destructive or materially ambiguous changes outside the requested
  scope.
- Prefer existing dependencies and justify any new dependency in the relevant
  documentation.
- Keep user-facing behavior and technical claims aligned with the current
  implementation. Remove stale historical claims instead of presenting them as
  current features.

## Documentation

- `README.md` is the English public entry point and `README.ru.md` is its
  Russian counterpart: keep setup, controls, scope, limitations, attribution,
  and asset instructions synchronized.
- `docs/technical/` describes the current Rust implementation, render passes,
  module boundaries, assets, and validation. Do not describe removed browser
  modules as if they were part of this repository.
- Keep documentation concise and consistent with the source. Record future work
  as explicit limitations or follow-up items, not as completed features.

## Quality gates

After Rust changes, run the checks that apply to the change:

```bash
cargo fmt --check
cargo check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
```

For renderer or input changes, also perform a manual macOS run:

```bash
cargo run --release -- --clear warm
```

Check window creation, resize, controls, runtime diagnostics, screenshot
capture, and clean shutdown. If character assets are required, verify that Git
LFS has hydrated the files before treating character results as valid.
