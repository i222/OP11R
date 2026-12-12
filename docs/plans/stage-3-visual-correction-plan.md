# Stage 3 — Visual Correction Plan

Status: analysis and plan, 12 Dec 2026. No code in this step. The reference
screenshots live outside the repository in `tmp/original-screens/` (14 PNGs,
local only); our comparison captures are the `--capture-after` PNGs in
`artifacts/` from 4 Dec 2026. Each item cites the screenshot that shows the
target look, the code that produces ours, the likely cause, the fix, and the
check that proves it. Items are ordered by payoff; C2 is a prerequisite for
C3 and C4.

Reference screens used below:

- `tmp/original-screens/birches.PNG` — white birch trunks with black scars,
  red undergrowth, gold carpet, grass tufts at the bases.
- `tmp/original-screens/birch-tops.PNG` — view up into birch crowns: thin
  white stems inside dense gold/green leaf mass, broad sky strokes behind.
- `tmp/original-screens/forest-top.PNG` — canopy from below: dark crown
  interiors, lit rims, elongated pointed leaf strokes in many directions.
- `tmp/original-screens/bush01.PNG`, `bush02.PNG`, `bush-top-view.PNG` —
  close bushes: thin dark stems, large hanging leaf dabs, one hue family
  per bush (green-yellow, red).
- `tmp/original-screens/bushes-and-a-view.PNG` — midground bushes on stems,
  a big trunk with long vertical bark strokes, straw grass fans in front.
- `tmp/original-screens/ground.PNG` — carpet close: short directional
  strokes, warm brown-violet shadow patches, radiating pale grass blades.
- `tmp/original-screens/gameplay-screenshot.PNG`,
  `gameplay-screenshot2.PNG` — overall scene: saturated warm carpet, white
  birch trunks in the haze, blue cloak from behind.
- `tmp/original-screens/player-view-from-behind.PNG` — cloak: vivid cobalt,
  bright vertical stamps, wide and knee-length.
- `tmp/original-screens/player-profile-idle.PNG` — blue cloak panels at the
  sides, straw hat with a darker crown, grey-lilac shirt.
- `tmp/original-screens/player-cape-physics.PNG` — cloak flying: heavy
  folds, bright blue top edge against the sun.
- `tmp/original-screens/player-in-a-bush.PNG` — player among bushes:
  leaves at eye height on stems around him, cloak over the shoulders.

## C1 — Birches are planted but do not read as birches (priority 1)

Status: implemented 12 Dec 2026 (step 1 of the fix; step 2 confirmed the
dump carries no trunk geometry, so bark marks stay untouched and golden
tests stay green). Birch trunk meshes now use a pale palette by species;
the user's by-eye check in a birch stand is still open.

**Original.** `birches.PNG`: trunks are paper-white with sporadic wide black
horizontal scars; `birch-tops.PNG`: the same white stems run through the
crowns. In `gameplay-screenshot.PNG` white trunks punctuate the hazy
background. The user never saw a birch in our build.

**Ours.** Birch stands exist: `stand > 0.42` on a Perlin field picks
`TreeSpecies::Birch` (`src/worlds/autumn/forest.rs:103-107`), radius
0.13–0.21 m, height 15–21 m, leaf family 4. Birch bark *dabs* use pale tones
(light `(1.0, 0.94, 0.74)`, `src/worlds/autumn/forest_dabs.rs:21-38`) with
across-banding and 16% black scars (`forest_dabs.rs:145-150`). But the trunk
*mesh* is painted from `BARK_COLORS` (`src/worlds/autumn/tree.rs:7-12`) —
four browns for every species — cycled by tube side in `push_tube`
(`tree.rs:458-466`), with no species input. Bark dabs are sparse
(36 middle-tier marks; near marks are small patches on a 15–21 m trunk,
`src/worlds/autumn/forest_grow.rs:390-410`), so the brown mesh wins and every
trunk reads brown/violet, as in our 4 Dec captures.

**Fix.**

1. Make trunk vertex colors species-aware: pass the species into the tube
   builder and give birch pale, near-white side colors with slight
   variation; keep the other species' browns. Vertex colors are not part of
   the golden sums, so this does not disturb the golden tests.
2. Before changing any bark *marks*, re-check the reference
   (`tools/golden/dump.mjs` and the reference `forest.js`): the golden sums
   pin bark positions and across sizes per kind. If the reference birch
   marks are denser/wider than our port, align the port and regenerate the
   golden constants from the dump; do not tune marks by eye alone.
3. Widen birch scars toward the wide black bands in `birches.PNG` only if
   step 2 supports it.

**Check.** A `--capture-after` shot inside a birch stand (find one from the
stand noise field) next to `birches.PNG`; a unit test that birch tube colors
are pale. Golden tests stay green (or are regenerated with the dump shown).

## C2 — Leaf strokes: shape and orientation (prerequisite for C3, C4)

Status: implemented 12 Dec 2026. Non-core leaf dabs now use a 2.15–3.05
ratio and a hanging long axis (outward-down, scattered by the seed hash,
projected into the leaf plane) derived in `leaf_dab` — no new growth
draws, so the golden stream is untouched. Verified by
`foliage_leaves_hang_with_elongated_ratio`; the by-eye check against
`birch-tops.PNG` / `forest-top.PNG` is still open.

**Original.** `forest-top.PNG` and `birch-tops.PNG`: leaf dabs are elongated
pointed ovals, roughly 3:1, pointing outward and downward from twigs in all
screen directions — from below they radiate and hang, never horizontal
stripes. `bush02.PNG` shows the same leaf shape hanging vertically.

**Ours.** Ratio is only 1.5–2.0, and the length axis is
`normal × Y` — an always-horizontal tangent (`forest_dabs.rs:220-228`);
normals are radial from the lobe centre (`forest_grow.rs:356`). From below,
our leaves therefore read as horizontal hanging strips (top of our 4 Dec
captures), and close up they are blunt chips, not leaves.

**Fix.**

1. Raise the ratio to about 2.6 ± 0.7 (width stays the golden-pinned
   `mark.size`; ratio is free).
2. Give each leaf a hanging direction: length axis = radial-out blended
   with down (`-Y`), with a per-leaf roll around the normal. Carry the
   direction on `LeafMark` (positions, sizes and family counts are
   golden-pinned; direction is not) and use it in `leaf_dab` instead of
   `normal × Y`.
3. Keep the brush-cell selection; pointed leaf look mostly comes from
   ratio + orientation + the existing atlas cells.

**Check.** Upward capture under a near crown compared with
`birch-tops.PNG`; a test that leaf directions have a downward bias
(mean pitch) and that golden leaf sums are unchanged.

## C3 — Crowns: hollow shells instead of filled volumes

Status: implemented 13 Dec 2026, within golden limits. The dump pins
`LEAF_POSITION_SUMS`, `LEAF_SIZE_SUM` and the first leaves exactly, so the
growth stream (`reach 0.72–1.12`) stays; the fill happens at dab conversion
in `leaf_dab`: plain touches pull inward against their outward normal by
0.55–1.3× their size (seed-hash `q[3]`, roughly 0.15–0.45 lobe radii) and
grow ×1.1, core dabs grow ×1.55 and darken so the interior reads as mass.
Counts, lobe proxies and marks are unchanged; golden tests green. The
64×100 px near-tier clamp (plan step 3) is left for the manual FPS pass.
By-eye check upward/eye-level vs `forest-top.PNG` still open.

**Original.** `forest-top.PNG`: crowns are dense masses — dark interiors,
lit outer rims, few sky holes. `gameplay-screenshot2.PNG`: canopy closes
over the clearing edges with saturated reds/golds.

**Ours.** Leaves sit on a shell: `reach = lr * (0.72 + rand * 0.4)`
(`forest_grow.rs:353-354`) — the lobe interior is empty except for 2 core
dabs per lobe (`forest_grow.rs:371-386`). Touch size is small
(0.27 near) and screen clamps cap foliage at 64×100 px
(`forest_dabs.rs:259-262`), so near crowns look sparse and washed; our 4 Dec
captures show see-through crowns with pale strips at the top of frame.

**Fix.**

1. Distribute reach through the volume (for example `lr * (0.35 + 0.7 * rand)`
   with density rising outward) instead of a thin shell; keep counts per
   lobe (golden `LEAF_TOTAL`, per-tier counts) unchanged.
2. Make the 2 core dabs larger and darker so the interior reads as mass,
   within what `LEAF_SIZE_SUM` allows; if the sum forbids it, redistribute
   size from outer leaves rather than adding dabs.
3. Revisit the 64×100 px foliage clamp for the near tier only after 1–2;
   measure FPS before raising it (GT 750M budget, M7).

**Check.** Upward and eye-level captures vs `forest-top.PNG`; dab-count
tests unchanged; FPS smoke on Balanced.

## C4 — Bushes and undergrowth: floating cards instead of stems with leaves

Status: partially implemented 12 Dec 2026, within golden limits. The golden
dump pins every understorey leaf position, size and family and every stem
mark's position, across and species — so leaves could not be moved onto
stems, resized, or made single-hue without breaking the reference sums
(the 20% foreign-family scatter is the reference's own). What changed:
stem marks are flagged (`BarkMark::stem`), lengthened (`along` is not
summed) so they visibly connect ground to cluster, and rendered as dark
unmossed lines; bush leaves now hang from C2. Verified by
`understorey_stem_dabs_are_dark_lines_not_mossy_bark` and
`understorey_stems_are_flagged_and_long`; by-eye check against `bush01.PNG`
/ `bush02.PNG` still open. If bushes still read as cards on the other
machine, the remaining lever is leaf *normals*/placement, which needs a
fresh reference dump decision first.

**Original.** `bush01.PNG`, `bush02.PNG`, `bushes-and-a-view.PNG`,
`player-in-a-bush.PNG`: each bush is thin dark stems rising from one base,
carrying large hanging leaves along them; the whole bush is one hue family
(green-yellow or red); stems are clearly visible against the carpet.

**Ours.** Understorey generation (`forest_grow.rs:436-510`) places 3–6 leaf
clusters as small spheres of leaves around floating centres, plus one thin
bark dab per cluster (across 0.05 m) as the "stem". Leaf orientation is the
C2 horizontal tangent; 20% of leaves take a random foreign family, breaking
the single-hue read. On screen the bushes are pale upright cards with no
visible stems (our 4 Dec captures).

**Fix.**

1. Grow 3–7 stems per bush from the base with slight branching; place
   leaves along stems, hanging (depends on C2 direction), largest mid-stem.
2. One family per bush (drop or shrink the 20% foreign-leaf scatter);
   darken and lengthen stem marks so they read against the carpet. Stem
   marks are bark marks — check the golden understorey bark sums before
   changing counts; sizes along the stem are freer than counts.
3. Raise leaf size for near-path bushes (first metres from the way), where
   the reference puts its hero bushes.

**Check.** Fixed-position captures at known bushes vs `bush01.PNG` /
`bush02.PNG`; golden understorey counts test updated only with dump
evidence.

## C5 — Grass tufts: scattered blades vs radiating fans

Status: implemented 12 Dec 2026. CPU grass now grows in tufts of five
blades from one base point (±0.15 m), fanning ±63° around a tuft azimuth
with stronger outward lean, in a straw-leaning palette; blade count is
unchanged. The WGSL growth ring already fanned per cell — its grass fan
lean was raised and the wind pull reduced so the fan stays readable.
Verified by `grass_blades_grow_in_tufts_from_shared_bases` and
`grass_blades_fan_outward_and_the_palette_is_straw`; by-eye check against
`ground.PNG` still open.

**Original.** `ground.PNG` and `bushes-and-a-view.PNG`: tufts are fans of
thin pale straw blades radiating from a single base point, visible across
the clearing as light punctuation.

**Ours.** CPU grass (`src/worlds/autumn/foliage_dabs.rs:125-186`) scatters
individual surface-laid blades in loose clusters of 5 within ~1.6 m, from a
dark green palette (`foliage_dabs.rs:19-27`); blades carry a random azimuth,
not a fan from a point. The GPU growth ring carries the near-field look, but
its blades do not form fans either. On our captures grass is small dark
spikes, easy to miss.

**Fix.**

1. Generate tufts: 5–9 blades from one base point, pitch fanning 15–50°,
   straw-pale palette mixing toward the reference growth colors; keep the
   total blade count (budget tests) unchanged.
2. Apply the same fan convention in the WGSL growth ring if its current
   per-dab hash orientation contradicts it.

**Check.** Top-down capture vs `ground.PNG`; tuft-base clustering test
(blades share a base within a few cm).

## C6 — Ground in shade reads near-black; reference shadow is warm and legible

Status: implemented 13 Dec 2026. New `DabSunShadeProfile::Floor` (code 3.0):
CPU ground litter and grass carry it, and the GPU floor ring/growth vertex
outputs were switched from profile 0 to `vec2(3.0, 1.0)`. The fragment mixes
`paint * (0.56, 0.49, 0.45)` to `paint` by the world shadow, so carpet strokes
keep a warm brown-violet floor in cast shadow. The general cool-shadow branch
and the leaf/kick dynamic paths are unchanged; litter palettes and golden
data untouched. By-eye check (`ground.PNG` view, shadows on) still open.

**Original.** `ground.PNG`: shadow patches are warm brown-violet with
visible strokes; lit carpet is gold. `gameplay-screenshot.PNG`: even the
shaded foreground keeps orange-brown paint texture.

**Ours.** In our 4 Dec captures the carpet shadow is almost black olive with
bright chips on top — contrast is much harder than the reference. The litter
palette itself is test-pinned to the reference values, so the cause is the
shading applied on top: shade-map/noise `sun_at` terms in the dab and ring
shaders drive the floor toward a dark floor value.

**Fix.**

1. A/B a fixed view with shadows on/off (`--shadows`) to separate cast-shadow
   darkness from the base shade curve.
2. Raise the shade floor for floor-litter with a warm bounce tint (the
   reference bounce `(0.1, 0.045, 0.0)` is the model), keeping the litter
   palette constants untouched.

**Check.** Same-view captures before/after; pixel-eyeball against
`ground.PNG` shadow patches. No palette test changes.

## C7 — Clothing: palettes are exact, lighting is not

Status: implemented 13 Dec 2026, data first. Measured on the settled cloth
rig with the world sun: the side away from the sun sat at `lit` median 0.00
(75% of cloak dabs in the pure shade tone), and the hat crown averaged 0.66
with zenith 0.84 (cream light tone). Fixes are cloth-only curve adjustments,
palettes and body/skin lighting untouched: cloak `lit` lifted to
`0.30 + 0.70 * lit` in `push_dabs` (away side now holds the half-tone edge,
sun side median stays ≥0.8), hat `lit` scaled ×0.82 (crown mean <0.58,
zenith ~0.69: mid-tan with sun stamps). Verified per plan step 3: cloak dab
size 0.105 × 0.19 m and hat 0.065 × 0.15 m already match; cloak drop is
1.08 m (hem at 0.37 m on the 1.8 m rig, mid-calf) from the reference grid,
left unchanged — the captures' "shorter cloak" reading was the shade tone
blending into the trousers. Regression tests pin both distributions.
By-eye check via `start`/`close`/`back` captures still open.

**Original.** `player-view-from-behind.PNG`: the cloak is vivid cobalt with
bright vertical light stamps, wide across the shoulders and reaching the
knees. `player-profile-idle.PNG`: saturated blue side panels, straw hat
with a mid-tan (not cream) crown. `player-cape-physics.PNG`: the flying
cloak keeps a bright blue top edge.

**Ours.** The `DAY` palettes are copied exactly (`palette.rs:47-56`), yet
our captures show a shorter, darker, medium-blue cloak and a pale cream
hat. The suspect is therefore `lit(normal)` (`palette.rs:61-64`) fed by
cloth/pin normals: a hanging cloak's normals point backward/down, so most
dabs land in half-tone/shade; the hat top faces up into full light and
blows out to the cream light tone.

**Fix.**

1. Do not touch palette constants. Inspect the normals the cloak cloth and
   body pins actually feed the painter (cloth face normals vs pin normals),
   and compare p50/p95 `lit` over cloak dabs against the reference's intent:
   the back of the cloak in reference views is mostly light/half mix.
2. Adjust the normal basis or the lit curve for cloth only if the data
   shows a systematic bias; keep body/skin lighting as is.
3. Verify cloak dab size against the plan (`0.105 × 0.19` m, section 4.8 of
   the Stage 3 plan) and the hat dab size (`0.065 × 0.15`), and cloak length
   against `player-view-from-behind.PNG` (knee-length) before changing
   cloth parameters.

**Check.** The reference's named views `start`, `close`, `back` recreated
with `--capture-after` plus idle/profile poses; by-eye pass (D8).

## C8 — Trunk impasto: flat mesh + sparse marks vs long vertical strokes

Status: implemented 13 Dec 2026. Non-birch trunk strokes now span
1.8–4.4 m (was 1.0–2.5), limb marks 2.5 m and twigs 2.3–4.6 m (`along` is
outside the golden sums and the RNG draw count is unchanged). At dab
conversion trunk strokes render ×1.3 wider than their marks (stems keep
mark width), and the `paint3` lighting curve steepened from
`dot*1.2+0.25` to `dot*1.7+0.08` so one warm lit stripe stands against
near-black violet-brown shade. Birch banding untouched. Golden tests
green; by-eye check vs the `bushes-and-a-view.PNG` foreground trunk open.

**Original.** `bushes-and-a-view.PNG` (foreground trunk) and `birches.PNG`:
bark is built from long vertical brush strokes; one warm lit stripe, the
rest near-black violet-brown.

**Ours.** The tube mesh is flat-shaded by side with sparse bark dabs
(along 1.0–2.5 m, `forest_grow.rs:405-409`; 110–260 marks on a near trunk),
so trunks read as smooth patchy cylinders — visible in our captures as
brown/violet blotches rather than strokes.

**Fix.** Lengthen non-birch bark marks along the trunk and increase their
width overlap within what the golden across-sums allow (along-length is not
in the golden sums); strengthen the lit/shade side contrast through the
existing `paint3` normal·sun term rather than new constants.

**Check.** Close trunk capture vs `bushes-and-a-view.PNG` foreground trunk;
golden bark tests green.

## Order of work and risks

1. **C1 birch trunk colors** (S) — biggest identity win, no golden risk.
2. **C2 leaf ratio + hanging direction** (M) — foundation for C3/C4.
3. **C4 bushes on stems** (M, after C2).
4. **C5 grass fans** (S–M).
5. **C6 ground shade floor** (S, shader constants).
6. **C3 crown volume fill** (M, after C2; watch FPS).
7. **C8 trunk stroke length** (S–M).
8. **C7 clothing lighting basis** (M; data first, no palette edits).

Each step ends with: `cargo fmt --check`, `cargo check`, clippy `-D
warnings`, `cargo test` (golden tests are the guardrail — any golden change
must come with fresh dump evidence from `tools/golden/`), one
`--capture-after` capture at a fixed pose compared with the cited reference
screen, and a short FPS smoke on Balanced. Pixel identity is not the goal
(Stage 3 plan, D8); the user judges by eye.

Main risks: golden sums silently forbidding a wanted change (surface them
early, per item), FPS on the GT 750M when C3 raises near-crown coverage
(measure per step), and color-space slips when comparing palette constants
(they are already test-pinned; fix lighting, not constants).
