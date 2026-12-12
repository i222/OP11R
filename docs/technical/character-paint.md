# Character paint

This describes the painted wanderer as implemented in this repository. The
reference is `src/figure/figure.js`, `cloak.js` and `pins.js` in the read-only
Oil Paint project. The work is Milestone M3 of the
[Stage 3 plan](../plans/stage-3-autumn-parity-plan.md).

## What is painted

Each frame the wanderer is painted from the pose the animator produced. The
paint has two parts:

- **Triangles**, drawn by `shaders/figure.wgsl`: the casual suit, skin, shoes,
  hair and eyes of the body (eyebrows and eyelashes are hidden); the hat (an
  8-point lathed crown and brim); and the cloak cloth, two triangles per square
  of a 19×14 point grid.
- **Dabs**, drawn by the existing dab pass: 870 pins on the body (520 on the
  suit, 230 on skin, 70 on shoes, 50 on hair), 460 hat dabs, one dab per cloak
  square (234), and the orange pinned-dab marker from the Stage 2 diagnostics.

Body triangles and pins keep the bind-pose point they came from. Each frame that
point is carried through the same joints as the skin under it, so the paint
stays on the body as he moves. The hat is fixed in the Head bone's space. The
cloak is simulated: its points follow its collar, not a bind-pose point.

The ground ring is still drawn by the world's debug layer. It is a diagnostic,
not a reference feature.

## Per-frame flow

1. `CharacterAdapter::update` computes the pose.
2. `CharacterAdapter::paint(camera, ground)` calls `FigurePaint::update`. It
   clears a `PaintedFigure` and fills it in this order: body triangles, hat
   triangles, cloak triangles, hat dabs, cloak dabs, pins. The reference adds its
   meshes in this order, so later dabs land on top. `ground` is the world's
   surface height, which the cloak lies on.
3. `app/update.rs` uploads the triangles with `FigureRenderer::update`
   (`src/engine/render/figure.rs`) and the dabs with
   `DabRenderer::update_character`.
4. `app/render.rs` draws the figure's cast shadow in the figure shadow pass,
   then the triangles in the scene pass, after the world and before the dabs.

The vertex buffer grows only when a frame has more vertices than it holds.

## Shading

`shaders/figure.wgsl` is the reference `paint()` for one triangle:

- `lit = clamp(dot(N, SUN) × 0.85 + 0.42, 0, 1)`, with `SUN` the world's sun: the
  reference sun `normalize(-0.44, 0.5, -0.75)`, given by
  `worlds::autumn::AutumnWorldBuilder::sun()` and passed to `FigurePaint`. Back faces
  flip `N`, and their colour is multiplied by 0.62 at the end.
- The slot's shade, half-tone and light are mixed by
  `lit + (grain - 0.5) × 0.2`, through two `smoothstep`s (0.24–0.36 and
  0.56–0.7). The suit's shirt gives way to the trousers below 0.98 m of the
  bind pose. The grain moves that line by up to ±2.5 cm, so it is ragged.
- Ground bounce `(0.1, 0.045, 0.0)` × `max(-N.y, 0)` × `(1 - lit)` is added in
  the shade. Sky light mixes the shade toward `(0.86, 0.92, 1.18)` by
  `(1 - lit) × max(N.y, 0) × 0.6`.
- Brush grain: two samples of the 256² grain sheet (`grain_sheet(256, 7)`, nine
  mip levels), taken at bind-pose coordinates so the grain stays on the body.
  The colour is scaled by `0.88 + 0.24 × m`.
- The world's aerial-perspective `hazed()` is applied last.

The palettes are the reference's `DAY` palettes, in `palette::TABLE`: eight
slots (shirt, trousers, skin, boots, hair, eyes, hat, cloak), each with three
tones. `FigurePaletteUniform` carries them with the sun and bounce: 416 bytes.
`FigureVertex` is 56 bytes. Both sizes are tested against the shader.

The figure pipeline does not cull, so both faces are drawn.

## Pins, hat and cloak

- **Pins** (`figure/pins.rs`): `PinSet` draws its points on the bind-pose mesh
  with the reference's LCG (seed 9151), weighted by the area of the face each
  draw falls on. `accepts` decides which part of the body a pin may sit on:
  sleeves run sideways and the rest of the suit runs down. Skin pins sit above
  1.52 m (head and neck) or past |x| 0.37 m (arms). A pin whose surface turns away
  from the camera is left out.
- **Hat** (`figure/hat.rs`): the lathe is generated from the reference profile.
  It sits at a fixed offset in the Head bone's space, so it follows the head
  through every pose. Its 460 dabs are one in three over the crown and the rest
  over the brim.
- **Cloak** (`figure/cloak.rs`): a Verlet cloth of 19×14 points, hung from a
  collar that spans ±2.45 rad across the back. Rows are 0.088 body-metres apart
  (the reference's `DROP`). Threads hold the cloth together, and the cloth is
  pushed out of twelve sticks (spine, shoulders, arms, legs and pelvis) and the
  hat's brim, and kept above the ground. It takes 1/120 s steps, at most six a frame,
  with seven constraint passes. Wind comes from a Perlin gust field that rolls
  across the ground.

Each card dab (pins, hat and cloak) is a reference camera-facing card. The
card lies on its surface, with the eye as its normal and its standoff in its own
sizes (the reference's `lift`).

## Dab budget

A frame carries at most 1,565 wanderer dabs: 870 pins, 460 hat, 234 cloak, and
the marker. `DabRenderer::update_character` caps the upload at
`CHARACTER_DAB_CAPACITY = 2048` and reports anything past it as dropped. The
budget is never reached, so nothing is dropped now. The app discards the report
for now, so diagnostics do not show it.

## Shadows

The figure's triangles are written to a separate 256² depth map with a ±3.2 m
orthographic camera that follows him. It uses the same world-owned sun direction
as the 2048×1280 Low or 4096×2560 Balanced/High world map. Dab layers that opt
into figure glaze sample this map using five taps at 1.5-texel spacing.
The triangle shader evaluates the reference `sunAt` at `world + normal * 0.08`:
it takes the minimum of the world-map visibility and the figure-map visibility.
The figure map uses the reference five weighted taps (`0.28` center and `0.18`
for each offset tap), with a `0.004` depth bias and `0.013` UV radius. The
shadowed light level also controls the warm ground bounce and cool skylight.
Character dabs opt into the figure-map glaze; terrain samples the world map,
not the figure map.

## Validation

Automated, in `cargo test`, in the modules under `src/engine/character/figure/`:

- Pins: LCG and counts, pin reproducibility. Palettes: the hash and
  paint mix against values from the reference formula; mesh-name grouping; hat
  counts; the cloth stays finite and near its collar in wind, its threads hold,
  it stays above the ground, sticks push it out to their radius, wind blows
  downwind, and every square gets a dab and two triangles.
- `figure::body_tests` (loads the GLB files; fails without them): every joint and
  mesh the paint needs exists; one frame paints every part with its palette and
  more than 500 dabs; every fifth pin at step 40 of a walk lies within 2 cm of a
  painted corner; the palette uniform lays out as the shader reads it.
- `contracts::figure`: GPU struct sizes match the shader.
- `render::figure`: `figure.wgsl` parses and validates with naga.

Manual macOS checks (`cargo run --release -- --clear warm`), passed on 4 Dec 2026:
visual review against the reference views `start`, `close` and `back`; hat
winding and normals; grain and edge quality on screen; the cloak in gusts.

## Deviations from the reference

1. **World-map edge fallback differs.** The reference adds a noise-patched
   fallback outside the world shadow projection. Figure triangles currently
   treat those positions as fully sunlit; the character remains within the
   current map bounds.
2. **No lantern term.** The reference's `uLamp` is zero in the Autumn scene, so
   the term is not ported.
3. **Minimum screen size ignored.** The reference gives camera-facing cards a
   minimum pixel size. `dab.wgsl` ignores the minimum for surface-laid dabs
   (`semantics.x <= 0.5`), and the wanderer's cards are surface-laid. The
   maximum still applies.
4. **Scale.** The body is scaled to the player's height (about 0.97). The cloth's
   threads, collar, stick radii and stand-off are scaled by the same factor.
   Gravity, wind and the ground are not.
5. **Pose timing.** Hat and pins are placed from this frame's pose. Whether the
   reference reads the previous frame's bone matrices was not checked.
6. **Hat winding and normals** were derived from the profile and not checked
   against the reference mesh. A wrong winding shows as a darkened hat face.
7. **Cloth velocity.** There is no explicit velocity clamp. The cloth is bounded
   by the step cap (six steps a frame), the frame time clamp (1/20 s), and a
   reset when the collar jumps more than 2 m.
8. **Debug aids kept.** The ground ring and the orange pinned-dab marker are
   still drawn.
9. **Body geometry is not indexed.** The body is drawn corner by corner, and
    its vertices are rebuilt every frame. This works, but it is the first
    performance follow-up.

## Files

- `src/engine/character/figure/mod.rs`: `FigurePaint`, the per-frame paint,
  body triangles, camera-facing `Card` dabs, and the palette uniform.
- `figure/palette.rs`: the palettes, bounce, `paint3`, `jitter`,
  `hash4` (evaluated in f64, so the values match the reference formula), and
  `PaintGroup`, which assigns mesh names to paint groups.
- `figure/pins.rs`, `figure/hat.rs`, `figure/cloak.rs`: the pins, hat and cloth.
- `src/engine/contracts/figure.rs`: `FigureVertex` and `FigurePaletteUniform`.
- `src/engine/render/figure.rs`: `FigureRenderer`, with its vertex buffer,
  palette uniform, grain texture, colour pipeline and shadow pipeline.
- `src/engine/render/dabs.rs`: `update_character` and the character dab buffer.
- `shaders/figure.wgsl`: the painted triangle shader.
