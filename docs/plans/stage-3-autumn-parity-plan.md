# Stage 3 — Autumn Parity Plan

Status: the decisions in section 7 are settled. Milestones M1, M2 and M3 are
implemented in code (see their status notes in section 5). The manual macOS checks
for M1–M3 passed on 4 Dec 2026; the pointer-lock spike is still open. M0 is closed:
the baseline is recorded and the golden values are checked by Rust tests; the
reference views and the reference-noise measurement were dropped (D8). M4 is
complete: the reference forest matches the golden dump at full density, and the user
declared M4 ready on 3 Dec 2026 (D8). D10 selects shader-based depth resolve for M5.
R2 passed on the NVIDIA GeForce GT 750M/Metal on 4 Dec 2026; M5 is unblocked.

Scope: the Autumn wood only. The reference is the original Oil Paint web project
(`scene=autumn`). It is read-only and never vendored here. Files are cited by
their path inside that project, for example `src/world/forest.js`.

## 1. Goal

Stage 3 makes the Autumn wood as close to the original as is practical, in four
layers, in priority order:

1. **Mechanics.** Start place and facing, walk, run, sprint, turning on the spot,
   starts and stops, jumps and landings, strafing, camera follow and zoom,
   collisions with near trunks (the wanderer slides along a trunk instead of
   passing through it), a 78 m leash and respawn.
2. **Composition.** The same way, clearing, corridor tiers, species stands and
   tree positions for the same seeds (decision D6).
3. **Painting language.** Dab sizes and LOD rules, brush marks, sky strokes,
   floor rings, sun shade, sun shafts through the mist, haze, finish.
4. **The wanderer.** The same clip set and rules, painted with pins, a hat and a
   cloak.

Pixel identity is not a goal. GPU precision, drivers, Rapier (Rust 0.36 against
the reference's JS 0.21) and MSAA resolve all differ. The user judges parity by eye,
and exact formulas, counts and constants are checked analytically (section 6, D8).

Out of scope: the Aurora (night) scene, sound, a browser or WebGPU build, new
worlds, and any change to the character GLBs in `assets/figure/`.

## 2. Does the toolkit allow all of it?

**Short answer: yes, with three caveats. They are decisions or measurements, not
missing technology.**

1. Pixel identity is not achievable in general. "Same look and same rules" is.
2. Frame cost on the target machine is the main risk. The reference README
   reports a 4.5 ms measurement on an RTX 4090. That card has roughly two orders
   of magnitude more raw FP32 throughput than a GeForce GT 750M (estimate from
   published peak figures). Reference dab budgets therefore cannot be assumed on
   that machine. M7 turns them into measured presets.
3. Pointer-lock look on macOS still needs its spike. The MSAA/depth spike and
   the full-scene 1×/4× resize/capture smoke passed on Metal; user edge review
   remains in M5.

Everything else maps onto existing crates and code:

- `wgpu 27.0.1`: instancing, depth textures with comparison sampling, and
  `MultisampleState` with `alpha_to_coverage_enabled` (checked in `wgpu-types`
  27.0.1).
- `winit 0.30.13`: on macOS, `CursorGrabMode::Locked` disassociates the cursor,
  while `Confined` returns `NotSupported` (checked in the crate source).
- `rapier3d 0.36.1`: `control::KinematicCharacterController` with `autostep`,
  `snap_to_ground`, `max_slope_climb_angle` and `min_slope_slide_angle`, plus
  cylinder and heightfield colliders. Rapier's docs warn that autostep is
  computationally expensive, so it is measured.
- `gltf 1.4.1` and `glam 0.30`: `assets/figure/starter-man-clips.glb` holds 33
  animations, including every clip the reference animator uses (`Walk_Fwd_L`,
  `Jog`, `Turn90_L`, `Jump_Land`, `AM_Idle_To_Walk`, `Idle_LookAround`, and
  others). `starter-man.glb` holds one skin and seven meshes.
- Existing code: the dab renderer, the brush atlas (same generator as the
  reference), the ring-LOD floor, the finish pass with canvas weave, highlight
  roll-off and the 0.22 varnish mix, and the Perlin noise ported from the
  reference.

### 2.1 Capability matrix

The "Ours" and "Verdict" columns describe the tree at the start of Stage 3. For the
current state, see section 3 and the milestone status notes in section 5.

Verdict legend: **Ready** present; **Tune** present, parameters differ; **Port**
new code on the existing toolkit; **Spike** prove on macOS first; **Dep** needs a
new crate; **Budget** works, cost must be measured.

The third column is the baseline at the start of Stage 3. Section 5 records what
each milestone changed since then.

| Area | Original | Ours at the start of Stage 3 | Verdict |
|---|---|---|---|
| Dab renderer (lie / camera-facing, pixel clamps) | `src/oilpaint/dabs.js` | `shaders/dab.wgsl`, `src/engine/render/dabs.rs` | Ready |
| Brush marks (8 cells) | `src/oilpaint/brush.js` | `src/engine/paint/brush.rs`, same generator | Ready |
| Floor rings (carpet, growth) | `src/oilpaint/ground.js`, `src/world/floor.js` | ring carpet and undergrowth layers | Tune |
| Tree tiers and corridor | `src/world/forest.js`: box corridor, cut-offs 40 / 92 / 185 | `forest_corridor_distance` (same formula) in `src/engine/world/config.rs`; tiers in `src/worlds/autumn/tree.rs` | Ready |
| Foliage per lobe | near 54, hero 150, middle 20, far 11 | near 48, middle 20, far 11 (`src/worlds/autumn/tree_dabs.rs`) | Tune |
| Sun shade map | 4096×2560 depth, box ±165×±104 m, bias 0.0009 | 1024² shadow map (`src/engine/render/shadow.rs`) | Port + Budget (4096×2560 Depth32 ≈ 40 MiB) |
| Figure shadow | 256², ±3.2 m, 5-tap soft | glaze path in `shaders/dab.wgsl`; figure map not confirmed | Port |
| MSAA 4× and alpha-to-coverage | dab pass and finish target | `sample_count: 1` (`src/engine/render/scene_target.rs`); default multisample in dab pipelines | Spike + Budget |
| Sun shafts | 22 steps over min(far, 85) m | none; `shaders/finish.wgsl` already rebuilds world position | Port |
| Finish: weave, roll-off, varnish 0.22 | `src/oilpaint/finish.js` | `shaders/finish.wgsl` has all three | Tune (verify constants) |
| Haze and sun glow | density 0.0105, glow (0.1, 0.08, 0.02) | density 0.0075 (`src/engine/contracts/haze.rs`); sun colour and glow ported | Decision D5 |
| Sky | plain wash + 2600 broad strokes | gradient only (`shaders/sky.wgsl`) | Port |
| Falling leaves | 2400 (900 in low), 64×26×64 m air box | 384 (`src/engine/paint/dynamic_dabs.rs`) | Tune + Budget |
| Kick particles | 260, CPU | 96 (same file) | Tune |
| Locomotion | clip state machine, 8-way blend, root motion | idle, walk, run only (`src/engine/character/animation.rs`) | Port (large) |
| Posture and IK | foot placement, trunk upright, head look, hand relax, arm clearance | none | Port (large) |
| Wanderer painting | pins (870), hat (460 dabs), cloak (19×14 cloth), palettes | debug triangles and one marker dab (`src/engine/character/adapter.rs`, `src/engine/render/world.rs`) | Port (large) |
| Controller | Rapier KCC: autostep 0.3 / 0.12, slope 46°, snap 0.45 | dynamic capsule with locked rotations, steering heuristic (`src/engine/physics/rapier.rs`) | Port (replace) |
| Trunk colliders | cylinders r×1.15, 10 m tall, near trees with wayDist < 60 | capsules for every tree inside the 192 m physics extent (`src/worlds/autumn/mod.rs`) | Change (D4) |
| Leash and respawn | more than 78 m from the way, or 6 m below ground → START | playable-extent clamp only | Port |
| Camera follow | 6.4 m, side 0.95, lift 0.85, pitch 0.05 | 5.8 m, pitch 0.30 (`src/engine/camera/camera_follow.rs`) | Tune |
| Keyboard and mouse | WASD camera-relative, Shift, Space, Alt / CapsLock walk, F and RMB strafe, LMB pointer lock, wheel | W/S move, A/D turn, Shift, F toggles finish, LMB drag orbit (`src/app/input.rs`, `src/engine/physics/rapier.rs`) | Decision D1 |
| Pointer lock | `requestPointerLock` | not used | Spike |
| Gamepad | sticks, A, L3, LT, d-pad | no gamepad crate in `Cargo.lock` | Dep (`gilrs`, D2) |
| Noise and RNG | LCG `s = s·1664525 + 1013904223`; Perlin with permutation seed 20261110 | Perlin ported (`src/engine/world/noise.rs`); trees use `SeedStream` (`src/engine/world/seed.rs`, SplitMix) and multiplicative hashes | Port RNG (D6), golden tests |
| Stills and scripted views | Playwright, clock stepped by hand, named views | PNG capture button, runtime report, and one-shot `--capture-after` (`src/app/capture.rs`); no scripted views | Decision D7 (open) |

## 3. Deviations already in the tree

- **Steering heuristic.** `obstacle_avoidance_turn` in `src/engine/physics/rapier.rs`
  turns the player away from trees. The original has no steering: the controller
  slides along trunks and the player steers. Remove in M1 unless the user wants
  it kept.
- **Tree colliders.** The Stage 2 change in `src/worlds/autumn/mod.rs` gives every
  tree inside the physics extent a collider. The original gives a cylinder only to
  near trees with `wayDist < 60`. D4 decides whether to revert this.
- **Sun direction.** The reference uses one sun, `normalize(-0.44, 0.5, -0.75)`, for
  the sky, the wanderer and the shade map. Ours has three vectors. The trees and the
  wanderer read the world's sun (`worlds::autumn::AutumnWorldBuilder::sun()`, given to
  the character when it is built). The sky (`src/engine/render/sky.rs`) keeps its own
  copy of the same vector. The terrain's diffuse light and the haze use
  `(-0.35, 0.82, 0.42)` from `WorldRenderFrame::from_world`
  (`src/engine/paint/render_frame.rs`). The tree and wanderer shadow maps are lit from
  `(-20, 28, 18)` (`light_view_projection` in `src/engine/render/shadow.rs`). So the
  wanderer is shaded from one side while his cast shadow falls as if lit from another.
  M5 moves all of them to the world's sun, because that changes the picture.
- **Haze density** was lowered at the user's request (0.0075 against the reference
  0.0105). It stays unless D5 changes it. The mist also starts 50 m from the eye:
  `mist_between` subtracts `haze_params.x = 50` (`shaders/dab.wgsl`,
  `src/engine/render/sky.rs`), and the reference has no start distance. Accepted on
  4 Dec 2026; M5 keeps it.
- **Tree planting** uses the reference LCG and forest loop order (M4, D6), in
  `src/worlds/autumn/rng.rs`, `forest.rs` and `forest_grow.rs`. The ground and scatter
  layers (TreeFloor, Path, Foliage grass and leaves, Undergrowth, Flowers) still use
  `legacy_mix` hashes (`src/engine/world/seed.rs`), so their positions are not the
  reference's. Their counts are this crate's own budgets, not reference counts (M4).
- **Carpet noise.** The reference's ground shader samples its own noise texture
  (`tNoise`, scales 13 and 3.7). The carpet ring samples a seeded, mipmapped 256²
  noise sheet (`src/engine/render/noise_sheet.rs`), so the grain differs in detail.
- **Spawn.** The original starts at START (0, 78) with yaw π, which faces the
  clearing along −z. Ours starts at `player_start_z` with `heading_yaw: 0.0`
  (`src/engine/world/definition.rs`). Verify our heading convention, then align.

## 4. Reference parameter sheet

All values come from the reference source. Keep each one as a named constant with
a comment that names the reference file.

### 4.1 Land and clock

- START (0, 78). CLEARING (11, −96), radius 21. The way is a sampled spline from
  START toward the clearing (`src/world/land.js`, `waySamples`).
- Height: noise 2.8 m at 74 m scale, 1.2 m at 26 m, 0.3 m at 8.3 m; clearing climb
  `5.5·sstep(70, −110, z)`; way wear `−0.28·exp(−wd²/3.2)`.
- Maps: 1025² with r = way, g = clearing, b = moss (`src/world/land.js`).
- Physics heightfield: 384 cells over ±192 m (`src/main.js`).
- Frame time is clamped to 1/20 s (`src/main.js`, `tick`).

### 4.2 Forest (`src/world/forest.js`)

- Corridor: `hypot(max(0, |x|−10), max(0, |z+8|−100))`. Cut above 185. A cell is
  kept when `rand() ≤ 0.84`.
- Tier: corridor < 40 → near (0); < 92 → middle (1); otherwise far (2).
- Rings / sides: near 9 / 9, middle 5 / 7, far 3 / 5.
- Leaf dabs per lobe: hero 150, near 54, middle 20, far 11. Touch size: hero 0.20,
  near 0.27, others 0.40.
- Bark marks: near `round(110 + 150·r)`, middle 36, far 0. Bark top capped at 14 m
  (near) or 18 m (others).
- Hero oak: tier 0, r 1.25, h 23, seed 77.
- Colliders: near trees with `wayDist < 60`, cylinder of radius `1.15·r`,
  half-height 5, centre `y + 4.5` (`src/world/forest.js` line 119 and
  `src/main.js` line 97).
- Leaf LOD: keep = `mix(1.0, 0.3, smoothstep(35, 130, dist))`.
- Seeded streams: `rng(4471)` and `rng(99173)`.
- RNG (`src/world/noise.js`): `s = (imul(s, 1664525) + 1013904223) >>> 0`, value
  `s / 2^32`. Noise permutation: a Fisher–Yates shuffle of 0…255 seeded with
  20261110, then doubled to 512 entries.

### 4.3 Wanderer and controller (`src/figure/player.js`, `src/figure/animator.js`)

- Capsule: radius 0.28 m, height 1.8 m. Spawn yaw π.
- KCC: up (0, 1, 0), offset 0.02 m, autostep height 0.3 m, min width 0.12 m,
  dynamic bodies excluded, snap to ground 0.45 m, max climb 46°, min slide 52°,
  slide enabled.
- Gravity 19 m/s², fall gravity 25 m/s², jump height 0.8 m (impulse
  √(2·19·0.8) ≈ 5.5 m/s), air control 2.5 m/s².
- Acceleration: walk 6, run 9, sprint 7 m/s². Deceleration 12 m/s². Turn rate:
  walk 9, run 7.5, sprint 5.2 rad/s.
- Speeds: walk 1.45, run 5.3, sprint 7.0, strafe walk 1.45, strafe jog 3.6 m/s
  (`SETUP.speeds`).
- Strafe cap: forward `lerp(3.6, 0.82·run, fwd²)`; backward
  `lerp(3.6, 1.15·walk, fwd²)`.
- Turn on the spot: free movement with heading error above 2.2 rad (Turn90 or
  Turn180); strafing at rest with error above 1.15 rad.
- Stops: `Sprint_To_Idle` above 5.7 m/s, `Run_To_Idle` above 2.4 m/s, otherwise
  `AM_Walk_To_Idle`.
- Starts from rest (`AM_Idle_To_Walk`, `Idle_To_Run`, `Idle_To_Sprint`) only when
  the heading error is below 0.9 rad.
- Idle: `Idle_LookAround` after 9 s still. `Idle_Tired` for 6 s after a sprint
  longer than 1.5 s, when he stops.
- Walls: when real movement stays below 60% of the intended speed (minus 0.2 m/s)
  for more than 3 frames, the speed clamps to real movement.
- Respawn: `feet.y < heightAt − 6` or `wayDist > 78` puts him back at START; yaw is
  not reset. The comment in `src/main.js` says he is "turned gently back", but the
  code only respawns. Do not add a turn-back unless the user asks for one.

### 4.4 Camera (`src/figure/camera.js`)

- Want distance 6.4 m. Each wheel step changes it by 0.5 m; clamp 2.8…13 m.
- Pivot damping: x and z rate 10, y rate 5. Distance damping: rate 18 when moving in
  (obstruction), 2.5 when moving out.
- Side offset 0.95 m, scaled by `min(1, want/6.4)`. Lift 0.85. Look-at point 6 m
  ahead of the pivot.
- Pitch: start 0.05, clamp −0.75…1.2 rad. Obstruction ray up to `want + 0.4`,
  minimum 0.8 m, 0.3 m margin. Floor clearance 0.45 m.

### 4.5 Input (`src/figure/input.js`)

- WASD move; Shift sprint; Space jump; Alt or CapsLock (toggle) walk; F strafe;
  RMB strafe while locked; LMB click requests pointer lock; sensitivity 0.0022 rad
  per count; wheel zoom.
- Gamepad: left stick moves (tilt sets speed); right stick looks (scale 3.2 and
  2.2, squared response); L3 toggles sprint; A jumps; LT strafes; d-pad up and down
  zoom.

### 4.6 Floor, leaves, kick, sky (`src/world/floor.js`, `leaves.js`, `kick.js`, `sky.js`)

- Carpet: a 192×192 grid of squares around the eye per level, finest square 0.14 m,
  3 dabs per square, 6 levels, minPx [5, 9], maxPx [4000, 4000]. Dab size
  `0.14 · (1.05…1.55, 1.7…2.6) · lod`.
- Growth: 96×96 squares of 0.42 m, 6 dabs per square, 4 levels, minPx [2.5, 12],
  maxPx [60, 420].
- Falling leaves: 2400 (900 with `?quality=low`), an air box 64×26×64 m that moves
  with the eye. Fall 0.9…2.2 m/s. Size 0.085×0.13 m, minPx [2.5, 3.5], maxPx
  [24, 36]. Gusts decide how many stay up; all settle into the carpet.
- Kick: 260 particles. Emission is 5.5 particles per metre travelled, while grounded
  above 2.4 m/s. Upward speed 1.0…3.4 m/s. Drag `exp(−2.2·dt)`. Gravity 6.5 m/s²,
  terminal speed −1.3 m/s. Size 0.09×0.14 m.
- Sky: dome radius 900 m. 2600 strokes on an 800 m sphere. Size
  (46…86) × (150…280) m. minPx [10, 20], maxPx [900, 1800]. Colour from
  `skyColour(v)`.

### 4.7 Light, haze, finish (`src/oilpaint/common.js`, `shade.js`, `finish.js`)

- Sun: normalize(−0.44, 0.5, −0.75). The trees, the wanderer and the sky use it; the
  terrain, the haze and the shadow maps do not (section 3, "Sun direction").
- Haze: colour (0.6, 0.6, 0.67); sun colour (1.0, 0.89, 0.62); density 0.0105;
  glow (0.1, 0.08, 0.02).
- Shade map: 4096×2560 over ±165×±104 m, centre (0, 11, −8), sun camera 400 m back,
  near 10, far 800, bias 0.0009.
- Figure shade: 256² over ±3.2 m, 30 m back along the sun, near 1, far 60, 5-tap
  soft sampling.
- Bounce on figure undersides (0.1, 0.045, 0.0). Glaze multiply (0.5, 0.38, 0.46)
  and add (0.03, 0.02, 0.06).
- Finish: MSAA 4×. Shafts: 22 steps over min(far, 85) m, off in low. Canvas weave.
  Roll-off `min(c, 0.8) + over/(1 + 5·over)`. Varnish mix 0.22.

### 4.8 Wanderer painting (`src/figure/figure.js`, `cloak.js`, `pins.js`)

- Palettes (light / half-tone / shade), from `DAY`: cloak (0.24, 0.50, 0.74) /
  (0.11, 0.27, 0.52) / (0.07, 0.11, 0.30); hat (1.00, 0.88, 0.52) /
  (0.80, 0.62, 0.32) / (0.45, 0.34, 0.27). Shirt, trousers, skin, boots, hair and
  eyes are listed in the same table.
- Hat: 8-point lathe profile, plus 460 dabs on brim and crown (0.065×0.15 m), fixed
  to the Head bone.
- Pins: 520 on the suit (sleeves run sideways, the rest runs down), 230 on skin
  (head, neck, arms past |x| 0.37), 70 on shoes, 50 on hair. Each pin follows the
  bones of its skin every frame.
- Cloak: 19×14 points, 0.088 m drop per row, ±2.45 rad across the back, 120 Hz
  substeps, collisions with body and ground. One dab per cloth quad (0.105×0.19 m).

## 5. Milestones

Effort is relative (S, M, L). Each milestone ends with an exit gate. The next
milestone starts only after the gate passes, or after the user waives it.

### M0 — Baseline and harness (S)

- Record our baseline: frame time per preset, dab counts per layer, tree counts per
  tier, shade-map size and memory.
- Reference views: the reference's 12 named views (`tools/shots.mjs`) and the
  reference-against-reference noise. Dropped (D8). The comparison scripts stay outside
  the repository (D9).
- Dump golden values with Node: the first 64 `rng` values for seed 4471, 1024
  `noise` samples, the permutation table, tree count per tier, the first 20 tree
  positions, and leaf dab count per tier.
- Exit: baseline and golden values recorded. Golden values become Rust test
  constants.

Status: closed. The baseline is recorded (one capture per preset and build, numbers in
`docs/technical/build-and-validation.md`; its frame times are FIFO presentation
intervals, not GPU cost). The golden values are Rust test constants, and the generator
in `tools/golden/` reproduces them byte for byte. The reference views and the noise
measurement were dropped, so M5 uses analytic checks, not tolerances.

### M1 — Mechanics and collisions (L)

Status: implemented in code, automated checks pass. The manual macOS walk into a
near trunk, recorded, passed on 4 Dec 2026. Open: the pointer-lock spike. Until the
spike is done,
left-mouse drag provides look and right mouse provides strafe without pointer lock.

- Replace the dynamic capsule with a KCC controller, in a new module proposed as
  `src/engine/physics/controller.rs`. Remove `obstacle_avoidance_turn`, and the
  manual penetration pass if the KCC covers it.
- Colliders per D4. If D4 keeps the reference policy: cylinders for near trees with
  `wayDist < 60`, radius `1.15·r`, half-height 5, centre `y + 4.5`.
- Leash and respawn: `wayDist > 78`, or 6 m below ground, returns to START. Reuse
  `reference_way_distance` in `src/engine/world/config.rs`, after checking it
  matches `wayDist` in `src/world/land.js`.
- Camera constants from 4.4. Input map per D1. Pointer lock per its spike. Gamepad
  per D2.
- Exit: tests covering KCC step height ≤ 0.3 m, slope ≤ 46°, sliding along a
  cylinder keeping tangential speed, no penetration under sustained push, leash and
  respawn, and the collider policy. Manual run: walk into a near trunk and slide
  along it, recorded.

### M2 — Locomotion animation (L)

Status: CPU clip library (33 clips), reference state modes, 8-way blends, phase
matching, root-track extraction, posture correction and foot IK are implemented.
Stride is measured from the feet, so playback matches the clip at run and sprint
(Sprint loop 3.96 m; a 1.30 m fallback had made Sprint play about 3× fast).
Planted feet pin where they land, at their own height, and release with an
eased pull. Relaxed hands blend the TPose and Idle finger rotations, and arm
clearance uses a rest-derived minimum with a damped push, as the reference does.
Gait selection follows the user's review: Q cycles run, walk and sprint (run by
default), replacing the walk toggle. Holding Alt walks and holding Shift sprints,
and either hold overrides the cycle while it is down. CapsLock is not used:
winit 0.30 on macOS does not deliver its presses to the application, so the
original toggle could never fire there. The cycle steps on the press and ignores
key repeat.
The automated gates pass: transition log, planted-foot slide 0.00 cm for walk,
run and sprint, playback rate, finger count, and a per-frame pose bound. The manual
macOS visual verification passed on 4 Dec 2026. The painted wanderer is M3 (see
below). Not ported: the anymove page's finger blend (its hand clip is not
vendored), and the reference's slope tilt and pelvis drop, so planted feet keep
their landing height on uneven ground.

- Port the clip-driven state machine from `src/figure/player.js` and
  `src/figure/animator.js`: modes move, start, stop, turn, jump, air, land and idle
  extra; an 8-way blend chosen by strafe angle; root motion from clip root tracks;
  phase matching for transitions.
- Port posture and IK once the state machine works: ground placement and leg IK,
  trunk upright and lean, head look, hand relax, arm clearance.
- Exit: a scripted sequence (idle → walk → run → sprint → stop → turn 180 → jump →
  land) logs the expected transitions. Foot slide ≤ 2 cm per stance. No pose pop
  longer than one frame.

### M3 — Wanderer painting (L)

Status: implemented in code, automated checks pass. The manual macOS visual review
by the user, by eye, against the reference's `start`, `close` and `back` (D8) passed on
4 Dec 2026. The body, hat and
cloak are three-tone triangles (`shaders/figure.wgsl`) and replace the debug mesh;
the orange pinned marker and the ground ring stay. Pins, hat and cloak are dabs.
Moved to M5: the figure shade map and glaze, and the tree shade term (`sunAt`) on
the wanderer's paint. Deviations: `docs/technical/character-paint.md`.

- Replace the debug triangles with dabs: body pins (520 / 230 / 70 / 50), hat (460),
  cloak (19×14 CPU cloth with DROP 0.088 and STEP 1/120), cloak dabs, and the
  `DAY` palettes.
- Figure shade map and glaze: moved to M5, with the sun shade map.
- Exit: pins stay within 2 cm of the painted body over a walk (automated: a pin test
  at mid-stride). Cloak stays bounded (automated: finite, above ground, within 2 m
  of its collar). There is no explicit velocity clamp: the step cap (six steps a
  frame) and a reset when the collar jumps more than 2 m bound the cloth. Visual
  review by the user, by eye (D8).

### M4 — World composition and painting (L)

- If D6 is yes: port the reference RNG (LCG) and the forest loop order. Keep
  `SeedStream` only for things outside the reference.
- Tree dabs at the reference counts (near 54, hero 150, middle 20, far 11), with the
  touch sizes, bark marks, rings and sides from 4.2.
- Floor: carpet and growth parameters from 4.6. Copy the litter palettes exactly.
  Match understorey counts.
- Sky strokes (2600).
- Exit (analytic, D8): tree count per tier equals the golden dump. Bark and forest-leaf
  totals equal the golden dump. The other layers are checked within ±5% of this crate's
  own budgets, which guard against drift; they are not reference-derived. The litter
  palettes equal the reference's values (checked by hand against `floor.js` and
  `common.js`, and guarded by a unit test). The user reviews the wood by eye.

Status: complete. The user declared M4 ready on 3 Dec 2026. The reference
RNG and forest loop order (D6), planting (corridor, tiers, species, landmarks),
growth (trunk rings and sides, limbs, leaves, bark marks, and understorey), and
bark/leaf dabs are checked against the golden dump at full forest and dab
density. Tree and leaf colours use the reference `paint3` and `jitter` with the
sun term only: cast shadows, view-dependent backlight, mist, gust pale-back, and
the reference `lobes` (its shade scene) are not ported yet. Owners, set on 4 Dec 2026:
cast shadows, backlight, mist and `lobes` in M5; gust pale-back in M6.
The reference litter palette, `paint3` and `jitter` are used by the finite
ground-leaf and tree-floor dab generators. The palette was checked by hand against
`floor.js` and `common.js`, and a unit test guards the copied values. Both camera-driven floor rings
now use the reference carpet/growth grids and `hash4` identities in WGSL; they
sample the shared height/classification raster and seeded, mipmapped 256² noise
sheet, with `floor_density` selecting stable subsets. The old CPU ring
representatives are no longer submitted. Growth and carpet GPU slot budgets are
checked. The sky pass now submits 2,600 GPU-instanced brush strokes generated
from the reference `rng(515)` stream, with its screen-space size, palette,
jitter, and brush-cell rules. High-quality tests check each dab layer against
its budget within ±5%; bark and forest-leaf counts are tied to the golden
totals, while the combined Foliage layer also includes the existing
33,372 ground-foliage dabs. The budgets of the other layers are this crate's own
(see the note in section 3), so they guard against drift rather than against the
reference. The High/Metal checkpoint was accepted with the M4 review.

### M5 — Light, shade, mist and finish (L)

Status: in progress. The scene-MSAA integration slice and automated gates pass.
Low 1× and Balanced 4× Metal smoke runs, live resize, capture, and clean shutdown
passed on 4 Dec 2026. The M1–M3 manual macOS gate and isolated R2 depth-resolve
spike also passed (section 8); user review of full-scene edge behavior remains
an M5 check, with performance measured in M7.

- Sun shade map at 4096×2560 (fallback 2048×1280 on low). Per-dab shade lookup with
  bias 0.0009. 5-tap soft figure shadow.
- Figure shade map and glaze, moved from M3: the figure shade map is 256² over ±3.2 m
  (section 4.7). The glaze multiplies by (0.5, 0.38, 0.46) and adds (0.03, 0.02, 0.06).
  The bounce on figure undersides is (0.1, 0.045, 0.0). The wanderer's paint reads
  `sunAt`.
- Backlight and the reference `lobes` (its shade scene) move here from M4.
- Scene MSAA integration: Low defaults to 1×; Balanced/High default to 4×, with
  an individual startup-dialog toggle that resets on preset selection. Check
  adapter format capabilities and fall back to 1× with the reason in startup
  and runtime diagnostics when 4× is unavailable. At 4×, `sky.rs`, `figure.rs`
  color, `dabs.rs`, `terrain.rs`, `floor_rings.rs`, and `world.rs` match the
  multisampled scene color/depth attachments. Color resolves through the scene
  pass; `depth_resolve.rs` / `shaders/depth_resolve.wgsl` writes the minimum of
  four depth samples to the single-sample depth texture consumed by finish.
  Shadow maps, finish, and UI stay 1×. Dab alpha-to-coverage is enabled only
  above 1×; the 1× path retains ordinary alpha blending. The 1×/4× Metal
  profile, resize, capture, and shutdown smoke passed on 4 Dec; review edge
  behavior by eye and measure full-scene cost in M7.
- Sun shafts in `shaders/finish.wgsl`: 22 steps over min(far, 85) m, off on low. The
  reference loop (`src/oilpaint/finish.js`, shafts block at lines 63–79) also uses
  weight `exp(-t·reach·0.022)`, thickness `1 - exp(-reach·0.03)`, the offset 0.34, gain
  0.8, glow `(1.0, 0.86, 0.56)·(0.16 + 0.95·sunward^2.5)`, and a streak from `tNoise`.
- Haze: density 0.0075 by default (D5). The reference density 0.0105 is a switch in the
  quality preset and the startup dialog, with no new CLI flag. The 50 m start offset
  stays (section 3). The formula is the reference `mistBetween`
  (`src/oilpaint/common.js`), with `uFocus` taken as the wanderer's position.
- One world sun: the sky, terrain, mist, shade map light and wanderer all take
  `AutumnWorldBuilder::sun()`, normalize(-0.44, 0.5, -0.75). Copies to remove: the sky's
  own vector (`src/engine/render/sky.rs`), `WorldRenderFrame::from_world`
  (-0.35, 0.82, 0.42), and the shadow light (-20, 28, 18) in
  `src/engine/render/shadow.rs`.
- Basic CPU phase timers are added here, so the cost record has per-phase numbers. GPU
  timestamps stay in M7.
- Exit (analytic, D8):
  - One world sun: the trees, the wanderer, the sky, the terrain and the shade maps read
    the same vector from the world, checked by a test.
  - Shade map: 4096×2560 (2048×1280 on low), box ±165×±104 m, bias 0.0009.
  - Sun shafts: 22 steps over min(far, 85) m, off on low. Finish: varnish 0.22.
  - Mist at 100 m and 300 m equals the reference `mistBetween` with the accepted 50 m
    start, checked by a test.
  - Per-layer dab counts stay within ±5% of the M4 totals.
  - Cost recorded against the M0 baseline: CPU time per phase (basic timers added in
    M5), GPU time with M7.
  - Metal smoke (1×/4×, live resize, capture, clean shutdown) passed on 4 Dec;
    preset-toggle reset is unit-tested. The user reviews edge behavior by eye.
  - No shimmer check on a still camera. The scene moves by design (wind, dynamic leaves,
    the wanderer's pose), so a frame-to-frame threshold would not measure shimmer.
  - The user reviews the lit wood, the wanderer and the mist by eye (D8).

### M6 — Atmosphere and dynamics (M)

Status: implemented; automated gates pass (verified 12 Dec 2026). One
deterministic `WorldWind` (`src/engine/world/wind.rs`: reference `gustAt` plus
the `0.4 + 3.2·gust²` air field) drives the cloak's air resistance, the falling
leaves, and the WGSL `world_gust_at` shared by floor growth and canopy
pale-back (per-dab hash threshold, lit while `threshold < gust·0.3`). Falling
leaves: 2400 (900 on low) in a 64×26×64 m air box that follows the camera,
gust-gated alive fade, wind drift folded into the box wrap so leaves stay near
the camera at any uptime. Kick: 260 particles, 5.5 per metre while grounded
above 2.4 m/s, reference drag, gravity and terminal velocity. Both effects
carry a shade-map sun profile. Open: the frame-cost exit is measured in M7,
and leaves, kick and pale-back still want the user's by-eye pass (D8).

- Wind: the reference `gustAt`, plus the CPU wind field from `src/main.js` (speed
  0.4 + 3.2·gust² m/s). It drives leaves, grass, bracken and the cloak.
- Gust pale-back on the trees, moved here from M4.
- Falling leaves 2400 (900 on low) and kick 260, with a sun/shade term from the
  shade map.
- Exit: leaves visible near the wanderer. Kick on footfalls above 2.4 m/s. Frame
  cost inside the preset budget.

### M7 — Performance and presets (M)

- Budgets per preset: dab counts, shade-map size, MSAA, shafts, leaves, kick
  particles. `low` mirrors `?quality=low` in the reference (900 leaves, no shafts),
  plus our shadow settings.
- Show CPU and GPU load next to FPS in diagnostics. Use wgpu timestamp queries where
  the adapter supports them, and CPU phase timings otherwise.
- Exit: the low preset holds the target FPS on the target GPU (D3). The high preset
  is measured and documented.

### M8 — Validation and docs (S)

- Captures for review use `--capture-after`. Side-by-side images of the 12 views are
  made only on request (D8). Manual macOS
  checklist from `AGENTS.md`. `cargo fmt --check`, `cargo check`,
  `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test`.
- Keep the Linux and Windows compile paths. macOS-only APIs stay under
  `cfg(target_os = "macos")`.
- Update `docs/technical/` (rendering-and-engine, architecture, build-and-validation),
  `README.md`, `README.ru.md` (controls, scope, limitations) and
  `docs/plans/roadmap.md`.
- Exit: docs match the source. Limitations listed, including pixel differences and
  gamepad, if D2 says no.

## 6. Validation

### 6.1 Automated (`cargo test`)

- Golden tests from M0: permutation table, noise samples, RNG sequence, tree count
  per tier, first tree positions.
- Controller: step, slope, slide, no penetration, leash and respawn, collider
  policy.
- Character: pin drift, transition table, cloak bounds.
- Budgets: dab count and shade-map size per preset.
- World guards (section 9).

### 6.2 Visual parity

- Judged by the user, by eye, per milestone (D8). The agent does not capture the
  reference's views and does not compute image metrics.
- Our side: one-shot captures with `--capture-after`, for example
  `--no-setup --quality low --resolution 800x500 --capture-after 20`. Each gives a PNG
  and a runtime report for the user to look at.
- Numbers that are not judged by eye are checked analytically in 6.1: counts,
  constants and formulas.

### 6.3 Performance

- Target GPU run: a 60 s walk per preset, driven by hand (a scripted walk needs D7,
  still open).
  Record frame time p50 and p95, CPU ms by phase, GPU ms when timestamps are
  available, dab counts, and GPU memory for the shade and MSAA targets. Store under
  `artifacts/parity/`.

### 6.4 Manual macOS checklist

From `AGENTS.md`: window creation, resize, controls, diagnostics, screenshot and
clean shutdown. Hydrate the character assets (`git lfs pull`) before judging
character results.

## 7. Decisions

D1 to D6 were answered when Stage 3 started. D7 is open. D8 to D10 were settled while
the plan was revised. The options below are kept for reference.

| ID | Decision |
|---|---|
| D1 | Original bindings. Debug keys move behind a Backquote toggle. |
| D2 | No gamepad in Stage 3. Recorded as a limitation. `gilrs` is not added. |
| D3 | Performance target is set after the M0 baseline. The baseline is recorded (one capture per preset and build; frame times are FIFO intervals). The target waits for GPU timing (M7). |
| D4 | Reference collider policy: only near trees with `wayDist < 60`, as cylinders. |
| D5 | Keep the thinner haze (0.0075). Add a switch to the reference density. |
| D6 | Port the reference RNG and forest loop order. |
| D7 | Add a dev-only scripted view option (`--view`) and a fixed clock. Open, and not needed while the reference views are dropped (D8). The one-shot `--capture-after` is in instead. |
| D8 | The user judges the visual match by eye. The gate is analytic: exact formulas, counts and constants. Reference views, the reference-noise measurement and image metrics are dropped. |
| D9 | Comparison and capture scripts stay outside the repository, in `tmp/parity-tools/`, with a README. They come back only when the user asks. |
| D10 | M5 depth: use a fullscreen WGSL pass to resolve the minimum of the four multisampled `Depth32Float` values into the existing single-sample depth target. `wgpu 27` has no depth `resolve_target`. R2 passed on Metal and this path is integrated; use a separate single-sample depth-only pass only if full-scene validation reveals a failure. |

Decisions of 4 Dec 2026 (answers to the pre-M5 questions):

- Gate: the manual macOS checks for M1–M3 passed. The pointer-lock spike stays open (M1).
- Mist: the 50 m start offset is kept and recorded as a deviation (section 3). M5 checks
  the mist against the reference `mistBetween` with this offset.
- Density switch (D5): the default stays 0.0075. The reference 0.0105 is a switch in the
  quality preset and the startup dialog. No new CLI flag.
- Leftovers: cast shadows, backlight, mist and `lobes` go to M5. Gust pale-back goes to M6.
- Cost: basic CPU phase timers are added in M5. GPU timestamps stay in M7.
- Start: M5 starts only after the MSAA spike (R2) is run and recorded.
- Depth (D10): the selected shader resolve uses the minimum sample because the current
  depth convention clears to 1.0 and uses `LessEqual`. R2 passed on the target Metal
  adapter; the full-scene path is integrated and its visual validation remains open.
- Low fallback: when rendering without MSAA (`sample_count = 1`), alpha-to-coverage is
  disabled and ordinary alpha blending is retained. Alpha-to-coverage with one sample
  is invalid.

Options as originally asked:

- **D1 Controls.**
  (a) Original bindings: WASD camera-relative with A/D strafe, Space jump, Alt or
  CapsLock walk, F and RMB strafe, LMB pointer lock. Debug keys move behind Backquote
  or Tab. *(Recommended.)*
  (b) Keep our letter keys (A/D turn, F finish, D depth, L shadow, B atlas, U mutate,
  P replay, K follow). Add only Space jump, Alt / CapsLock walk and RMB strafe.
  (c) Keep current controls. Add only Space jump.
- **D2 Gamepad.**
  (a) Add `gilrs` as a new dependency, justified in `docs/technical/`, after a macOS 13
  check. *(Recommended.)*
  (b) Skip in Stage 3 and list as a limitation.
- **D3 Performance target.**
  (a) Low preset at or above 30 FPS on the GT 750M at the default window size. High
  preset is the reference parameter set, measured, not promised. *(Recommended.)*
  (b) Low preset at or above 60 FPS.
  (c) Decide after the M0 baseline.
- **D4 Tree colliders.**
  (a) Reference policy: near trees with `wayDist < 60` are solid, middle and far trees
  are not. This reverts the Stage 2 broadening. *(Recommended.)*
  (b) Keep every tree in the physics extent solid (current state).
  (c) Near and middle trees solid.
- **D5 Haze density.**
  (a) Keep the thinner haze (0.0075) with a switch to the reference value. *(Recommended.)*
  (b) Match the reference (0.0105).
- **D6 Composition.**
  (a) Port the reference RNG and loop order, so tree positions match the original for
  the same seeds. Trees will move compared with the current build. *(Recommended.)*
  (b) Keep `SeedStream`. Composition stays similar but not identical.
- **D7 Capture tooling.**
  (a) Add a dev-only scripted view option, shaped like the reference's
  `--view x,z,fx,fz,run,dist,pitch,yaw`, plus a fixed clock. This is a new CLI option,
  so it needs approval. *(Recommended.)*
  (b) Use the existing replay (`P`) only. No fixed views.

## 8. Risks and technical debt

| ID | Risk | Mitigation |
|---|---|---|
| R1 | Frame cost on the GT 750M | The short Metal smoke showed 7.8 FPS on Low (1×) and 9.2 FPS on Balanced (4×) at 1600×1000; after resizing Balanced to 2048×1280 it showed 3.6 FPS. These are brief runtime diagnostics, not a controlled benchmark; M7 must measure and tune against the M0 baseline and D3 target. |
| R2 | MSAA depth on Metal | Isolated resolve and full-scene 1×/4× profile, resize, capture, and shutdown smoke passed; visual edge review remains in M5 and cost measurement in M7. Low without MSAA disables alpha-to-coverage. |
| R3 | macOS pointer lock through winit `Locked` | Spike: relative deltas, cursor hidden, restored on focus loss. Fallback: RMB look |
| R4 | Rapier 0.36 KCC differs from the JS 0.21 KCC | Scripted tests per behaviour; tune to tests, not to memory |
| R5 | Character port is large (animator about 600 lines, player about 380, cloak about 220) | Split into M2 and M3, each with its own gate |
| R6 | Visual judgement is subjective | The user judges by eye (D8); formulas, counts and constants are checked by tests |
| R7 | Character assets not hydrated | Check before judging character results (`AGENTS.md`) |

### R2 spike result and remaining technical debt

- **R2 passed** with `cargo run --example r2_msaa_depth_resolve` on the NVIDIA GeForce
  GT 750M (`Metal`, `DiscreteGpu`). The adapter supports 4× MSAA color resolve and
  sampleable 4× `Depth32Float`. The WGSL pass resolved the minimum of four depth samples
  into a single-sample target with no `wgpu` validation errors.
- The readback check found 429 partial-coverage color-edge pixels and zero pixels where
  the depth resolve lost foreground coverage. The side-by-side diagnostic is
  `artifacts/parity/r2-depth-resolve.png`.
- **TD1 — full-scene edge behavior and cost:** the 256×256 spike verifies the resolve
  mechanics, not the finished renderer. The integrated pass intentionally chooses
  foreground depth at any partially covered edge sample; check for visible edge
  expansion during M5's Metal review and measure full-scene cost in M7. This is an
  open validation item, not an implementation blocker.

## 9. Module boundaries (proposed)

These follow `AGENTS.md`: CPU world generation, camera state, input, physics, character
adaptation and GPU rendering stay separate.

- `src/engine/physics/controller.rs`: KCC adapter and leash logic (M1).
- `src/engine/character/` gains motion (state machine), rig (posture and IK), cloth
  and pins modules (M2, M3).
- `src/worlds/autumn/`: sky strokes, and the reference RNG (M4). Keep Autumn-specific
  constants here, not in the engine.
- `src/engine/render/`: shade map, sample-count-aware scene targets, and depth
  resolve (M5). WGSL stays in `shaders/`.
- `src/app/`: input bindings, dev-only view option if D7 is yes.

### World guards

These hold at every milestone and are checked again when Aurora starts:

- Engine code outside tests does not import `src/worlds/`. Two engine test modules
  (`engine::contracts::packets` and `engine::runtime::world_runtime`) import the Autumn
  builder; that is allowed.
- Known exception, to fix before a second world is added: the Autumn definitions and
  their config sit in `src/engine/world/` (`definition.rs`, `config.rs`). They move into
  `src/worlds/autumn/`.
- The world owns its light. `AutumnWorldBuilder::sun()` is the Autumn sun: the trees and
  the wanderer read it. M5 makes the sky, the terrain and the shade maps read it too.
- The synthetic world test (`engine::world_source`, `SceneId::Aurora`) stays green.
- Platform criterion: a new world is a folder in `src/worlds/` plus a registration in
  `src/app/`, with no edits in `src/engine/`. This is a direction, not a Stage 3 gate. It
  is checked when Aurora is added.

Order: Autumn M4 and M5 come first, then Aurora. When Aurora starts, the character is
checked for Autumn-specific code. It takes its light from the world and its assets from
the app, and it becomes a module that any world can use.

## 10. Documentation and repository rules for this stage

- Docs in English. No absolute paths. The reference is cited by its relative path
  inside the reference project.
- Temporary reference runs go under `tmp/`. Screenshots and reports go under
  `artifacts/`. Neither is committed.
- Comparison and capture scripts live in `tmp/parity-tools/` (git-ignored), with a
  README. They are not part of the repository (D9).
- Control and CLI changes update `README.md` and `README.ru.md` in the same change.
- New dependencies are justified in `docs/technical/`.
- Commits and pushes are made by the user, not by the agent.
