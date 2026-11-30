# Stage 2: план общего каркаса мира

Статус документа: Stage 2 implementation slices реализованы; native visual и
frame-time acceptance остаются финальным checkpoint. Отдельный performance plan
находится в
[stage-2-performance-plan.md](stage-2-performance-plan.md).

Верхнеуровневая карта этапов проекта находится в
[roadmap](roadmap.md). Stage 2.5 — engine/world modularization — начнётся
после завершения этого этапа и до Stage 3.

Цель Stage 2 — выделить единый native Rust/wgpu-каркас, поверх которого можно
будет реализовать оба мира из reference: Autumn wood и Aurora ridge. На этом
этапе не требуется наполнить сцены до визуального паритета. Требуется сделать
так, чтобы terrain, world layout, painterly layers, LOD, shadows и physics
строились из общих контрактов и не расходились между собой.

Первым рабочим содержимым остаётся текущий Autumn slice. После миграции он
должен выглядеть и управляться как раньше. Autumn и Aurora должны добавляться
как scene definitions, а не как независимые ветки runtime.

Текущий world-scale slice переводит активную Autumn definition на
reference-совместимый render field: `terrain_extent=256` и
`terrain_cells=256`, что даёт `1025×1025` CPU/GPU surface raster. Stage 1
definition с полем `48/72` остаётся явным compatibility baseline для тестов,
replay и визуального сравнения. Player/physics bounds отделены от render
field (`192` против `256`). Деревья Autumn уже получают reference-sized
seeded population по forest corridor, а finite leaf/grass/flower
underpainting покрывает отдельный Stage 2 `content_extent=150`. Текущий
floor/ring slice добавил quality-aware static budgets, camera-driven
carpet/undergrowth representatives и `FloorStatic` near replacement;
дальнейшее сокращение static coverage остаётся после screenshot/performance
comparison.

## Границы

Входит в Stage 2:

- `SceneId`/`WorldDefinition` и общий build/update lifecycle;
- единый `SurfaceField` для CPU sampling, mesh, dab placement и Rapier;
- детерминированные seed streams и стабильные object/cell IDs;
- `WorldLayout` и object registry с tier/LOD/collider/shadow metadata;
- общий render contract для underpainting, geometry, dabs, dynamic layers и
  finish;
- generic cell/ring LOD boundary;
- world-owned physics/collider packet;
- diagnostics, deterministic tests и документация контрактов.
- startup selection для world/resolution/quality и bounded GPU frame pacing;

Не входит в текущий framework-slice Stage 2:

- полная замена static near floor на camera-driven ring coverage;
- Aurora terrain, snow, mountains, cabin и aurora effects;
- пользовательский paint mode, inventory, sound или web/browser target;
- буквальный перенос JavaScript/Three.js-кода из reference;
- обещание pixel parity.

## Правила структуры и поддерживаемости

Эти правила обязательны для каждого implementation slice:

1. `main.rs` владеет только application shell: `winit`, input routing, UI,
   capture и порядок вызовов. World generation и layout не добавляются туда
   напрямую.
2. Данные проходят однонаправленный pipeline:
   `WorldDefinition → SurfaceField → WorldLayout → render/physics packets`.
   Renderer не генерирует world data и не знает о seed policy.
3. Pure deterministic code отделяется от `wgpu`, `winit` и Rapier. Такие
   модули получают unit/contract tests без запуска окна.
4. Scene-specific logic держится в definitions/adapters. Общие типы не
   получают условные ветки `if autumn`/`if aurora` на каждом вызове.
5. Никаких скрытых global mutable states, времени кадра в static generation
   или молчаливого truncation buffers. Ограничения и fallback видны в типах
   и diagnostics.
6. Новая архитектура сначала подключается через Stage 1 compatibility adapter.
   Удаление legacy пути допускается только после сравнения screenshot,
   replay, physics и capture.
7. Один implementation slice меняет одну границу подсистемы. Content
   population, renderer semantics и physics migration не смешиваются без
   отдельного regression checkpoint.
8. Имена новых типов должны отражать ownership (`WorldDefinition`,
   `SurfaceSample`, `WorldLayout`, `PhysicsPacket`), а не техническую деталь
   конкретного renderer.

Reference остаётся read-only источником поведения и визуальных контрактов.
Пути ниже указаны относительно корня reference-проекта:

- `src/world/land.js` —
  heightfield, path, clearing и land masks;
- `src/world/forest.js` —
  object tiers, underpainting, bark/leaf layers и colliders;
- `src/world/floor.js` —
  ground carpet и vegetation;
- `src/oilpaint/ground.js` —
  camera-following ring LOD;
- `src/oilpaint/dabs.js` —
  world-pinned и surface-laid dab semantics;
- `src/oilpaint/common.js` —
  shared time, wind, land, haze and paint uniforms;
- `src/main.js` —
  lifecycle and ordering of world, physics and render updates.

## Исходное состояние Stage 1

- [main.rs](../../src/main.rs) напрямую собирает
  terrain, отдельные dab generators, physics и renderers внутри `State::new`,
  а в `State::render` обновляет их разрозненно.
- [terrain.rs](../../src/engine/contracts/surface.rs) знает только
  height и normal. Path/material classification отдельно повторяется в
  генераторах.
- [world_slice.rs](../../src/worlds/autumn/tree.rs) и
  [tree.rs](../../src/worlds/autumn/tree.rs) описывают текущие
  объекты, но не имеют общей object identity, tier или LOD policy.
- [dab.rs](../../src/engine/paint/dab.rs) использует один
  статический batch и глобальный `MAX_DABS`; переполнение ограничивается
  молча.
- [ground.rs](../../src/engine/runtime/ground_ring.rs) и
  [ground_renderer.rs](../../src/engine/render/dabs.rs)
  содержат debug ring lines, а не reference ground-ring instances.
- [dab.wgsl](../../shaders/dab.wgsl) поддерживает
  упрощённую ориентацию карточки; в reference различаются camera-facing и
  surface-laid мазки, screen-space sizing, growth и base anchoring.

## Целевая архитектура

```mermaid
flowchart TD
    sceneConfig[SceneConfig] --> buildContext[WorldBuildContext]
    seed[WorldSeed] --> buildContext
    buildContext --> surface[SurfaceField]
    buildContext --> layout[WorldLayout]
    surface --> layout
    layout --> renderPacket[WorldRenderPacket]
    layout --> physicsPacket[PhysicsPacket]
    surface --> physicsPacket
    renderPacket --> worldRuntime[WorldRuntime]
    physicsPacket --> worldRuntime
    camera[CameraAndPlayer] --> worldRuntime
    clock[FixedWorldClock] --> worldRuntime
    worldRuntime --> renderers[WgpuRenderers]
    worldRuntime --> rapier[Rapier]
```

Основной инвариант: `SurfaceField` и `WorldLayout` — единственные источники
world coordinates. Terrain mesh, dabs, object underpainting, Rapier colliders,
camera collision и shadow casters получают координаты из них. Renderer не
создаёт независимую геометрию, которая может разойтись с physics или placement.

## Текущий прогресс

- [x] План и review-slices сохранены в этом документе.
- [x] Contracts-slice: `SceneId`, `WorldDefinition`, `WorldBounds`,
  `SpawnPoint`, `SurfaceSample`, `WorldFrame` и Stage 1 adapter добавлены и
  подключены к текущему runtime.
- [~] Deterministic seed API добавлен и проверен: `GenerationContext`
  связывает root seed с `generation_version`, а subsystem streams остаются
  независимыми. Версия `1` сохраняет Stage 1 stream values; миграция всех
  legacy content generators на context ещё не выполнена.
- [~] `SurfaceField` выделен в отдельный модуль и подключён через
  compatibility alias `Terrain`; добавлены CPU `SurfaceRaster`, height
  buffer и RGBA classification buffer с bilinear sampling. Перевод
  текущего world placement завершён; terrain mesh, Rapier heightfield,
  camera collision и GPU classification texture также используют raster.
  Path amount, clearing/open и moss channels теперь принадлежат
  configuration-owned surface contract; добавлен deterministic gradient
  noise adapter для clearing/moss. Stage 2 reference-like spline path,
  Euclidean/tangent `way_distance` и shared path exclusion теперь подключены;
  reference-compatible Perlin height/clearing/moss/ragged-path noise adapter
  также подключён; streamed `prepareLand` и exact dense map pipeline ещё
  впереди.
- [~] WorldLayout/object registry: стабильные tree `ObjectId`, species,
  `tier`, collider/render-layer/visibility/shadow metadata и один
  `WorldLayout`-источник tree geometry подключены к render, tree dabs и
  physics. Stage 2 Autumn population теперь строится через deterministic
  forest stream: beech/birch/maple/oak stands, near/middle/far detail,
  clearing hero oak и entrance gate landmarks. Middle/far trees имеют
  reference-like reduced geometry/detail representations и не получают
  Rapier colliders. Far сохраняет 3-ring/5-side trunk и crown blobs,
  ordinary leaf touches редеют отдельно от anchored core. Foliage/tree-floor/
  flower/undergrowth generators получают tree bases из registry; generic
  camera-driven representation LOD вынесен в отдельный обязательный Step 4.5.
- [~] Generic camera-driven representation LOD: `RepresentationBand`,
  normalized policy, hysteresis, continuous transition weights, stable anchors
  и runtime `RepresentationLodFrame` добавлены. `WorldRenderPacket` теперь
  отдаёт anchor/policy boundary, а `RepresentationRenderPacket` передаёт
  одинаковые weights geometry/dab/shadow adapters. Diagnostics показывают
  revision, band counts и visible count. Geometry adapter применяет
  visibility к одной батчированной tree vertex buffer, dab adapter — к
  object-owned tree ranges, shadow adapter отбрасывает невидимую геометрию в
  depth pass; foliage dabs дополнительно используют reference-like
  distance-based keep/fade в WGSL. Отдельные near/middle/far mesh payloads и
  optional GPU culling остаются follow-up, но смена band больше не должна
  целиком удалять объект.
- [~] Generic cell/ring LOD: `CellId`, deterministic representative
  selection, camera-following `RingSet`, growth/lod values и runtime
  diagnostics добавлены. `GroundRingLayer` теперь адаптирует carpet и
  undergrowth representatives в один combined surface-laid buffer и
  обновляет growth/lod при fractional camera motion. `RingCellGpu` хранит
  layer identity, а ring pipeline генерирует brush direction/size/palette в
  WGSL; CPU оставляет topology/surface samples. Static floor dabs получают
  `FloorStatic` profile и уступают camera-near coverage ring layers; дальнейшее
  сокращение finite static layer остаётся follow-up после visual/performance
  checkpoint.
- [x] Dab/render contracts: layer-owned append accounting без глобального
  silent truncation, surface-laid/camera-facing semantics, alive/growth/lift
  GPU fields, shared `WorldRenderFrame`, camera basis, camera-facing shader
  branch, explicit min/max screen-space sizing для обеих осей, spin,
  turnabout и base anchoring добавлены. Layer policies задают reference-like
  bounds для bark/leaf/ground/undergrowth/path/character. Ring и character
  получили отдельные GPU-owned buffers и revision-aware uploads. Production
  GPU-generated ring brush expansion добавлен. `DabDynamics` теперь переносит
  wind/glaze/phase/amplitude через отдельный GPU attribute; shader анимирует
  foliage/undergrowth и применяет character glaze через отдельную shadow map.
  Camera-following leaves и kick particles подключены отдельным
  `DynamicDabField`; brush coverage/streak/height теперь участвуют в
  oil-like dab compositing, а полная palette/haze/light parity остаётся
  впереди.
- [~] WorldRuntime/PhysicsPacket orchestration: CPU `WorldRuntime` теперь
  владеет definition, surface, layout, render/physics packets и ring state;
  `main.rs` делегирует ему progress-aware world build/update. GPU renderer
  lifecycle и Rapier update loop пока остаются в application shell.
- [x] World-scale boundary slice: активная Stage 2 Autumn definition
  использует reference-sized `256/1025` terrain coverage, а playable/physics
  extent отделён от render extent. Текущий `24` free-camera guard сохранён
  как compatibility limit до миграции distant ring/content coverage; он больше
  не маскирует terrain boundary, потому что render field уже расширен.
  Tree population уже покрывает forest corridor; Stage 2 finite
  leaf/grass/flower underpainting расширена до `content_extent=150`, а
  floor/ring slice добавил quality-aware static budgets, combined
  camera-driven carpet/undergrowth coverage и shader-owned static near
  replacement; дальнейшая density reduction остаётся отдельным checkpoint.
- [x] Performance startup slice: `StartupConfig` поддерживает один Autumn
  world, три resolution presets и `Low/Balanced/High`; quality budget
  проходит в `WorldConfig`, static/dynamic dab generation и shadow policy.
  Redraw loop использует quality-driven `WaitUntil` pacing, а runtime report
  показывает выбранный preset и его основные budgets. Native Low/Balanced
  startup smoke прошёл на Metal/NVIDIA GeForce GT 750M; screenshot и
  frame-time comparison остаются отдельным checkpoint.
- [~] Floor/ring performance slice: `floor_density` отделён от dab/forest
  density, static floor counts и `ring_carpet`/`ring_undergrowth` counts
  попали в diagnostics, а carpet/undergrowth используют общий combined
  upload. Low/Balanced screenshot и frame-time comparison ещё требуется.

### Implementation log

- Первый contracts-slice добавил
  [world.rs](../../src/engine/world/definition.rs) и
  [world_seed.rs](../../src/engine/world/seed.rs),
  подключил definition/seed/frame к
  [main.rs](../../src/main.rs), а world config
  передаётся в [terrain.rs](../../src/engine/contracts/surface.rs) и
  [physics.rs](../../src/engine/physics/rapier.rs).
- Существующие Stage 1 controls, replay, renderer и capture не заменялись.
- `WorldSeed::stream` подключён к terrain dab batch; остальные content
  generators пока используют legacy hash helpers до отдельной миграции.
- Общий `legacy_mix` вынесен в `world_seed.rs`, а path/foliage/flower/
  undergrowth/tree-floor placement helpers используют его без изменения
  текущей 32-bit формулы.
- `GenerationContext` добавлен в
  [world_seed.rs](../../src/engine/world/seed.rs) и
  создаётся из `WorldDefinition`; terrain `DabBatch` получает его stream.
  Generation version `1` использует совместимый derivation, а следующие
  версии получают отдельный seed namespace.
- WorldLayout slice добавил
  [world_layout.rs](../../src/engine/contracts/layout.rs):
  tree metadata и `TreeLayout` строятся один раз, после чего передаются в
  [world_slice.rs](../../src/worlds/autumn/tree.rs),
  `tree_dabs`, tree-dependent floor/foliage/flower/undergrowth dabs и
  `physics`. Визуальные параметры Stage 1 не менялись; прямой
  `tree::base_positions` путь удалён.
- Forest population slice расширил этот registry без смешивания его с GPU
  shader semantics: `TreeSpecies`/`TreeInstance` описывают beech, birch, oak
  и maple, а `tree::population` использует отдельный `SeedDomain::Forest`.
  Reference grid/corridor/path/clearing rules, hero oak и entrance gates
  получают стабильные descriptors; Stage 1 definition по-прежнему возвращает
  ровно три authored instances. `WorldTier` выбирается из forest corridor,
  middle/far geometry и dab counts сокращены явно, а colliders проходят в
  `PhysicsPacket` для всех деревьев внутри playable bounds. `TreeSource` также
  задаёт отдельные
  floor-dab budgets: authored baseline не меняется, а тысячи procedural
  trees не получают полный Stage 1 floor batch.
- Следующий packet slice добавил
  [world_packets.rs](../../src/engine/contracts/packets.rs):
  `WorldRenderPacket` владеет tree geometry, object metadata и all static dab
  layers, а `PhysicsPacket` владеет terrain snapshot и tree collider
  descriptors. `WorldRenderer` и `PhysicsState` получают эти данные через
  packets, без повторной генерации из layout.
  После slice проходят quality gates; тестов стало `11`.
- `ring_lod.rs` добавил generic `CellId`/`RingSet`: finest cell identity,
  negative-coordinate parent division, deterministic layer salt,
  representative leaf, camera-boundary rebuild and growth/lod values. `State`
  обновляет ring origin через `WorldRuntime`, а diagnostics показывают origin,
  levels и cell count. Ground debug renderer ещё не является production LOD
  renderer.
- `WorldRuntime` вынес CPU build/update orchestration из `main.rs`. Он один
  создаёт raster, layout, `WorldRenderPacket`, `PhysicsPacket` и ring state.
  `WorldRenderPacket` теперь владеет surface metadata, object render metadata
  и static dab layers; `PhysicsPacket` владеет terrain surface snapshot и
  tree collider descriptors.
- `DabBatch` больше не имеет глобального `MAX_DABS`: layer append возвращает
  requested/appended/dropped report, layer counts видны в diagnostics, а
  `DabRenderer` allocates фактический instance buffer. `Dab` получил
  compatibility semantics для surface-laid/camera-facing orientation,
  alive/growth/lift и reserved spin/turnabout fields.
- После этого slice `WorldConfig` получил единый `way_distance`/`path_amount`
  contract и deterministic gradient-noise adapter для current clearing/moss
  maps; Stage 1 path center remains the compatibility geometry source, while
  Stage 2 now selects the reference-like spline profile.
- После текущего framework slice проходят `cargo fmt --check`, `cargo check`,
  `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test` и
  `git diff --check`; contract suite содержит `56 passed`, release build
  также проходит. Автоматический smoke в текущем окружении подтверждает
  startup configuration, но не доходит до native window/Metal event loop
  за отведённое время; полноценный интерактивный Metal screenshot baseline
  остаётся ручным checkpoint на целевой macOS/GPU.
- Render-contract slice добавил
  [render_frame.rs](../../src/engine/paint/render_frame.rs):
  deterministic time/dt/wind/sun/bounds/surface metadata uniform. Camera
  position/right/up и frame uniform передаются через один camera buffer;
  terrain читает shared sun, а dab shader поддерживает camera-facing mode
  при сохранении Stage 1 surface-laid defaults.
- `DabRenderer` получил расширяемый dynamic upload path и explicit
  `DynamicUploadReport`; ring carpet и character pinned dab теперь используют
  отдельные GPU-owned buffers, ring загружается только при изменении revision,
  а diagnostics показывают static/ring/character instance counts.
- `GroundRingLayer` связывает `RingSet` с `SurfaceRaster`: при переходе
  camera cell он перестраивает стабильные compact ring inputs, которые
  загружаются в отдельный GPU pipeline вместе с dynamic character dab.
- `DabGpu` расширен явными `effects`/`screen_limits` attributes. WGSL теперь
  применяет min/max screen-space bounds отдельно к width/length, fallback axis
  для surface-laid edge-on views, spin/turnabout и base anchoring. Bark/leaf
  dabs используют camera-facing policy, а ground/path/undergrowth/flower/
  character layers получают собственные screen-size budgets. `DabDynamics`
  добавляет явный wind/glaze contract поверх этого layout, поэтому frame-driven
  effects не смешиваются со static world placement.
  Stage 1 static floor остаётся как compatibility layer, поэтому этот
  adapter не удаляет старое покрытие.
- Dynamic presentation slice добавил
  [dynamic_dabs.rs](../../src/engine/paint/dynamic_dabs.rs):
  deterministic camera-following falling leaves, bounded CPU kick particles
  от sprinting feet и отдельный dynamic upload buffer. Leaf/grass/tree dabs
  получают time-driven wind response в [dab.wgsl](../../shaders/dab.wgsl).
  `ShadowRenderer` теперь хранит отдельную figure shadow target; character
  geometry проходит через второй shadow pass, а ground dabs могут получить
  мягкий glaze без изменения tree shadow map.
- Camera obstruction slice подключил `PhysicsState` tree collider packet к
  `camera_collision`: camera boom сокращается только перед ближайшим
  вертикально пересекающимся collider и плавно восстанавливает requested
  distance после выхода из obstruction. Добавлены pure contract tests без
  запуска окна.
- После пользовательского performance report добавлен
  [stage-2-performance-plan.md](stage-2-performance-plan.md):
  quality selection меняет generated/uploaded budgets, а не только window
  size. `Low` по умолчанию ограничивает world raster/forest/dabs/effects,
  отключает shadows и задаёт 30 FPS pacing; `Balanced` и `High` сохраняют
  более полную картину для сравнительного smoke.
- Floor/ring slice добавил отдельный `floor_density` budget, quality-aware
  static floor generation и diagnostics для `static_floor`, `ring_carpet` и
  `ring_undergrowth`. Два layer-specific `RingSet` используют общий
  `GroundRingLayer` adapter и один combined GPU upload; `RingCellGpu`
  сохраняет layer identity для shader palette/scale. Static near coverage
  намеренно не удалялась до screenshot/performance сравнения.
- Generic representation LOD slice добавил
  [representation_lod.rs](../../src/engine/runtime/representation_lod.rs):
  policy normalization, continuous Near/Middle/Far weights, far visibility
  fade, hysteresis и stable object anchors. `WorldRuntime` обновляет frame
  без изменения layout/physics authority, а `WorldRenderPacket` и
  `RepresentationRenderPacket` передают static anchor/policy и одинаковые
  weights geometry/dabs/shadow adapters. Tree geometry/dab ranges сохраняют
  object identity; geometry visibility обновляется в одном vertex upload,
  tree dabs — в одном static-dab upload, а shadow pass использует тот же
  visibility attribute. Foliage shader сохраняет плавное уменьшение плотности
  и увеличение representative dab size на расстоянии.
- World scale вынесен в отдельные `terrain_extent`, `content_extent` и
  `physics_extent`: расширение terrain не разрежает текущие dabs и не
  превращает render boundary в player wall. `autumn_stage1()` сохранён как
  explicit baseline, а runtime использует `autumn_stage2()`.
- Path slice добавил `PathProfile::ReferenceSpline` в `WorldConfig`:
  Stage 1 сохраняет legacy sinusoid, а Stage 2 использует reference way
  control points, общий path distance для classification и один `SurfaceRaster`
  contract для path dabs и vegetation exclusion. Полный dense spline sampling
  reference пока не копируется буквально: raster classification использует
  дешёвую tangent-distance аппроксимацию, чтобы не делать сотни проходов на
  каждый texel.
- `world_noise.rs` добавил immutable compile-time permutation и reference-
  compatible Perlin adapter. Stage 2 height, clearing, moss и ragged path mask
  используют его; Stage 1 legacy noise и height formula не меняются.
- `SurfaceRasterBuilder` и `WorldBuildStage` разделили mesh cell count и exact
  surface resolution (`289` для Stage 1, `1025` для active Stage 2). Raster
  строится chunk-by-chunk с progress callback, а `WorldRuntime` сообщает
  границы `surface → layout → render-packet → physics-packet → ring`.
  Ring footprint не перекрывает authored path, а размер representative
  использует reference-like base brush size с умеренным `lod` multiplier;
  повторное масштабирование от размера cell зафиксировано regression-тестом
  после визуального артефакта с полосами.
- `RingSet::refresh` теперь обновляет distance-dependent `growth/lod` внутри
  той же finest cell, а `dab.wgsl` получает viewport и удерживает обе оси
  static dabs в явном min/max screen-space диапазоне. Surface-laid дabs
  получают fallback axis для edge-on views; camera-facing dabs поддерживают
  spin, turnabout и base anchoring. Это убирает наиболее резкий zoom pop;
  плавный GPU ring transition и time-driven dynamic material effects всё ещё
  остаются follow-up.
- `stage-17-ring-dab-pipeline` принимает `RingCellGpu` вместо готовых
  `DabGpu`: WGSL вычисляет representative direction, carpet size, palette,
  brush cell и shadow position. CPU не пересылает для ring готовые color/
  direction/size attributes; topology, path exclusion и surface sample
  остаются явной CPU boundary.
- `Camera` ограничивает maximum distance текущим finite Autumn world до
  `24.0`, чтобы follow/orbit zoom не показывал внешний край Stage 1 terrain
  как часть мира. Это временный compatibility guard до endless terrain ring.
- `SurfaceField` получил
  [SurfaceRaster](../../src/engine/contracts/surface.rs):
  height map, RGBA classification map (`path`, `openness/clearing`, `moss`,
  reserved) и CPU bilinear `sample`/`normal` API. Raster создаётся из
  текущего analytic Stage 1 source и хранится в runtime diagnostics.
  Terrain mesh, Rapier heightfield и camera collision теперь читают raster,
  а tree/path/foliage/floor/undergrowth/flower placement получает height и
  normal из raster.
  После slice проходят quality gates; тестов стало `13`.
- `TerrainRenderer` получил отдельный `TerrainSurfaceData` upload boundary:
  classification RGBA map загружается в `Rgba8Unorm` texture и передаётся в
  terrain WGSL pass через отдельную bind group. Альфа-канал остаётся
  валидностью карты, поэтому текущий Stage 1 цвет не меняется.
- После slice проходят `cargo fmt --check`, `cargo check`,
  `cargo clippy --all-targets --all-features -- -D warnings` и `cargo test`
  (`13 passed`). Остаётся внешний future-incompatibility warning зависимости
  `block v0.1.6`.
- `cargo run --release -- --clear warm` был запущен дважды для native smoke
  check, но в текущей среде чистая release-компиляция Metal/wgpu-зависимостей
  не дошла до создания окна и не вывела compile error проекта; процесс
  остановлен после проверки. GPU/manual regression остаётся отдельным
  pending checkpoint.
- Дополнительный debug smoke
  `cargo run -- --clear warm` дошёл до `Running` без startup panic/error;
  процесс остановлен после короткой проверки запуска. Полная интерактивная
  Metal regression и screenshot baseline ещё pending.

## Пошаговая реализация

### Шаг 1. Зафиксировать scene и world contracts

Предлагаемые новые focused-модули:

- `src/engine/world/definition.rs` — scene identity, definitions, and
  build/runtime-facing types;
- `src/engine/world/seed.rs` — deterministic seed API;
- `src/engine/contracts/layout.rs` — object/cell descriptors and registry;
- `src/engine/runtime/ring_lod.rs` — generic `CellId`/`RingSet` policy and
  representatives;
- `src/engine/runtime/world_runtime.rs` — CPU world build/update orchestration;
- `src/land_field.rs` — если `terrain.rs` станет слишком узким для surface
  data и classification.

Изменить [world_config.rs](../../src/engine/world/config.rs):

1. Ввести `SceneId`/`WorldId` с `Autumn` и `Aurora`; default пока `Autumn`.
2. Ввести `WorldDefinition` с bounds, spawn, generation version, seed,
   terrain spec, material channels, layer policies, LOD и shadow settings.
3. Ввести `WorldBounds`, `SpawnPoint`, `WorldClock`, `WorldFrame` и
   `SurfaceSample`.
4. Перенести текущие `WORLD_CONFIG` размеры, path и spawn в совместимый
   Autumn definition, не меняя существующие CLI controls.
5. Оставить `--clear` независимым от scene selection: clear preset отвечает
   за palette/background, а не за world data.

Критерий шага: Stage 1 ещё может собрать текущий мир через adapter, но
следующий код уже не обязан знать о глобальном `WORLD_CONFIG`.

### Шаг 2. Собрать deterministic generation context

В [world_seed.rs](../../src/engine/world/seed.rs) сделать
единый API по смыслу reference source `src/world/noise.js`:

1. root seed и `generation_version`;
2. стабильные subsystem streams: `terrain`, `forest`, `floor`, `effects`,
   `physics`;
3. derivation seed по scene, layer, cell и `ObjectId`;
4. hash sampling без shared mutable RNG и без зависимости от порядка обхода;
5. явное правило, что время кадра не участвует в static world generation.

Все локальные hash helpers в [dab_layout.rs](../../src/engine/paint/dab_layout.rs),
[tree_dabs.rs](../../src/worlds/autumn/tree_dabs.rs),
[foliage_dabs.rs](../../src/worlds/autumn/foliage_dabs.rs) и
остальных генераторах должны перейти на этот context. Seed `42` сохранить как
совместимый preset Stage 1.

Критерий шага: повторная сборка с одинаковыми `WorldDefinition`, seed и
generation version даёт одинаковые числовые samples, IDs и layout.

### Шаг 3. Выделить SurfaceField/LandField

Расширить [terrain.rs](../../src/engine/contracts/surface.rs) либо
создать [land_field.rs](../../src/land_field.rs):

Текущий status: CPU `SurfaceField`, `SurfaceRaster` boundary,
raster-backed terrain mesh, Rapier heightfield, camera collision,
classification texture upload, reference-like Stage 2 profile и
progress-aware dense raster builder реализованы;
reference Autumn land content и richer map channels остаются следующими
подшагами.

1. CPU API: `height_at`, `normal_at`, bounds/clamp и `sample(xz)`.
2. Classification API: path distance/amount, open/clearing amount, moss/biome
   channels и reserved channels для rock/water.
3. Raster representation для height map и classification map, пригодный для
   GPU textures; resolution задаётся явно в `WorldConfig`, а build может идти
   chunk-by-chunk через `SurfaceRasterBuilder`.
4. Один sampling source для terrain mesh, placement, dabs, camera/physics и
   Rapier heightfield.
5. Compatibility adapter для текущего analytic terrain.

Интерфейс должен отражать `prepareLand`, `wayDist` и `clearingAt` из reference
source `src/world/land.js`. Reference-like
path control points и общий `wayDist` contract уже подключены; точные Autumn
height/noise/clearing параметры остаются следующим content stage.

Критерий шага: для любой тестовой точки mesh height, placement height,
physics height и GPU-uploaded sample происходят из одной модели.

### Шаг 4. Создать WorldLayout и object registry

Добавить [world_layout.rs](../../src/engine/contracts/layout.rs)
и перестроить [world_slice.rs](../../src/worlds/autumn/tree.rs),
[tree.rs](../../src/worlds/autumn/tree.rs) и `*_dabs.rs` вокруг
общих descriptors:

Текущий status: Stage 1 compatibility slice выполнен для трёх authored
деревьев и всех текущих tree-dependent generators. Stage 2 Autumn теперь
добавляет deterministic tree population, species и tier-aware
representations; generic camera-driven representation LOD уже вынесен в
reusable engine contract и подключён к batched tree geometry/dab/shadow
adapters через stable object ranges. Отдельные near/middle/far mesh payloads
и full generic GPU culling остаются optional follow-up slices и не являются
обязательным условием этого контракта.

- стабильный `ObjectId`;
- transform, ground anchor, family/biome и seed;
- tier: `near`, `middle`, `far`;
- render layers: underpainting, dabs, dynamic, shadow;
- collider kind и collision policy;
- bounds/visibility metadata;
- optional parent/attachment для будущих character/prop systems.

Порядок сборки:

1. generator создаёт `WorldLayout`;
2. render adapter создаёт `WorldRenderPacket`;
3. dab adapter создаёт `DabLayer`;
4. shadow adapter создаёт shadow casters;
5. physics adapter создаёт `PhysicsPacket`.

Это убирает повторное вычисление tree bases/path gaps в
[foliage_dabs.rs](../../src/worlds/autumn/foliage_dabs.rs),
[undergrowth_dabs.rs](../../src/worlds/autumn/undergrowth_dabs.rs)
и [tree_floor_dabs.rs](../../src/worlds/autumn/tree_floor_dabs.rs).

Критерий шага: текущие три дерева проходят через registry, но визуальное
содержимое и screenshot Stage 1 не меняются.

### Шаг 4.5. Ввести generic camera-driven representation LOD

Это обязательный Stage 2 engine slice. Он не должен знать про Autumn,
beech/birch или конкретный shader. World module только описывает доступные
представления объекта, а engine выбирает и плавно смешивает их по расстоянию
до камеры.

Текущий status: чистый policy/frame contract и
`RepresentationRenderPacket` уже добавлены в `representation_lod.rs`,
`WorldRuntime` и `WorldRenderPacket`. Существующие tree geometry, static tree
dab и shadow adapters уже получают одну и ту же visibility boundary через
object-owned ranges и batched GPU buffers. Полные отдельные near/middle/far
payloads для geometry остаются следующим content slice.

Контракт должен разделять:

- стабильный `ObjectId`/world anchor, который не меняется при переходе LOD;
- `RepresentationId` и payload для `Near`, `Middle`, `Far` или будущих
  scene-specific bands;
- camera policy с порогами, hysteresis и transition interval;
- continuous transition weight/`alive`, а не boolean visibility;
- отдельные policies для geometry, dabs, shadow и optional dynamic layers;
- physics authority, которая не зависит от визуального перехода.

Правила engine:

1. объект не исчезает целиком при смене band: renderer получает старое и новое
   представления с transition weights либо одно representative coverage;
2. near/middle/far representations используют один world anchor и
   deterministic seed, поэтому мазки не скачут и не пересоздаются случайно;
3. topology пересчитывается только при пересечении порога или смене camera
   cell, а fractional motion обновляет только transition values;
4. visibility metadata становится исполняемым packet contract, а не только
   диагностическим полем;
5. отсутствие hard pop проверяется отдельно для orbit, zoom и прохода через
   каждый порог.

Autumn adapter на этом этапе поставляет свои bark/leaf/geometry counts и
palette, но не реализует собственную distance-selection ветку в `main.rs`.
GPU culling, frustum batching и полное удаление static floor не входят в
обязательный minimum этого slice.

Acceptance:

- один объект остаётся визуально представленным на всём диапазоне до
  intentional haze/cull limit;
- переход Near→Middle→Far монотонен по distance и не даёт hard pop;
- одинаковые `ObjectId`, anchors и seeds дают одинаковые representations;
- physics/colliders и replay не меняются от визуального LOD;
- pure tests покрывают thresholds, hysteresis, transition weights и
  camera-cell boundary.

### Шаг 5. Ввести generic cell/ring LOD

Текущий status: pure `CellId`/`RingSet` contract, deterministic
representatives, camera-boundary update, growth/lod values и diagnostics
реализованы в `ring_lod.rs` и подключены через `WorldRuntime`.
`RingCellGpu`/`stage-17-ring-dab-pipeline` генерируют brush expansion на GPU;
полная генерация topology и замена старого static floor пока не выполнены.

Заменить debug-only смысл [ground.rs](../../src/engine/runtime/ground_ring.rs)
на reusable `CellId`/`RingSet` boundary по контракту
reference source `src/oilpaint/ground.js`:

1. camera-following integer origin;
2. deterministic representative child selection;
3. ровно один render level на world cell;
4. `alive/growth` переход вместо hard swap;
5. стабильный world anchor при пересечении cell boundaries;
6. отдельные policies для carpet, undergrowth и будущих snow/rock layers.

[ground_renderer.rs](../../src/engine/render/dabs.rs)
должен стать renderer generic ring instances. Если debug grid нужен для
диагностики, вынести его в явно названный debug module и не смешивать с
production ground layer.

Одновременно в [dab.rs](../../src/engine/paint/dab.rs) убрать
единственный глобальный capacity limit: batches должны владеть capacity
по layer, расширяться или разбиваться на GPU buffers. Этот sub-slice
реализован через layer counts, explicit append report и фактический GPU
buffer size; дальнейшее разбиение на отдельные GPU buffers остаётся follow-up.

Критерий шага: движение камеры по границам cells не вызывает crawling,
дублирование или исчезновение representative мазков.

### Шаг 6. Расширить dab и render contracts

Текущий status: `DabSemantics`, six-field GPU instance layout, static
layer packets и append accounting добавлены; Stage 1 использует
surface-laid compatibility defaults. Shared frame uniform contract,
camera-facing geometry branch, minimum screen-space sizing, separate ring/
character upload paths и WGSL ring expansion подключены; полный min/max
screen-space sizing и dynamic effects остаются впереди.

В [dab.rs](../../src/engine/paint/dab.rs) и
[dab.wgsl](../../shaders/dab.wgsl) заложить
data model reference `Dab`:

- camera-facing или surface-laid orientation;
- surface normal/height и world direction;
- screen-space min/max size;
- base anchoring, lift, spin и turnabout;
- alive/growth, brush cell и seed;
- optional character-shadow glaze;
- отдельные static и dynamic upload paths.

Текущие Stage 1 dabs сохраняют совместимый static surface-laid режим.
Базовые coverage/streak/impasto semantics и view-facing foliage уже
подключены отдельным material slice; полная palette/haze/light parity не
должна смешиваться с дальнейшей миграцией world data.

В [dab_renderer.rs](../../src/engine/render/dabs.rs),
[terrain_renderer.rs](../../src/engine/render/terrain.rs),
[world_renderer.rs](../../src/engine/render/world.rs) и
[shadow_renderer.rs](../../src/engine/render/shadow.rs)
зафиксировать общий render order:

```text
underpainting
→ static geometry
→ static dabs
→ dynamic dabs
→ finish
```

Shared frame data должна иметь место для time, sun, wind, extent, surface maps
и shadow transforms, даже если часть полей в Stage 2 ещё использует значения
Autumn adapter.

### Шаг 7. Вынести orchestration в WorldRuntime

Текущий status: `WorldRuntime::build(definition)` владеет CPU surface,
layout, render/physics packets и ring state; `update(WorldFrame)` обновляет
frame/ring origin. `main.rs` больше не генерирует static world layers
напрямую. GPU renderer lifecycle, fixed physics update и UI/capture shell
пока остаются в `State`.

Добавить [world_runtime.rs](../../src/engine/runtime/world_runtime.rs).
[main.rs](../../src/main.rs) должен остаться
владельцем `winit` event loop, окна, input routing, UI и capture, а не
генерации каждого world layer.

Минимальный lifecycle:

1. `WorldRuntime::build(definition)` создаёт surface/layout/render
   packets/physics packet.
2. `WorldRuntime::update(WorldFrame)` обновляет frame и ring origins;
   fixed physics и dynamic layers пока остаются соседними adapters.
3. `WorldRuntime::render_shadow(...)` и `render_scene(...)` делегируют
   renderer modules.
4. `WorldRuntime::diagnostics()` возвращает scene id, seed, generation
   version, field resolution, layer counts, LOD origin и truncation status.

[physics.rs](../../src/engine/physics/rapier.rs) должен принимать
`PhysicsPacket`/world snapshot, а не заново искать terrain и tree layout.
Сохранить fixed `1/60`, authoritative player snapshot и deterministic replay.
Collider policy должна отделять доступную игровую область от render-only
границ: все деревья внутри playable bounds получают colliders, а деревья за
границей могут оставаться visual-only независимо от LOD tier.

Подключить [camera_follow.rs](../../src/engine/camera/camera_follow.rs)
и [camera_collision.rs](../../src/engine/physics/camera_collision.rs)
к world bounds и collider query, сохранив `K`, orbit и zoom. Camera boom
теперь сокращается перед playable tree colliders и плавно возвращается к
запрошенной дистанции; physics остаётся authoritative.

### Шаг 8. Lifecycle, diagnostics и документация

1. [x] Добавить staged build status: `surface`, `layout`, `render packets`,
   `physics` и `ring`.
2. [x] Не делать новый raster field или world generator незаметным
   блокирующим участком `State::new`; заложить progress boundary для будущего
   большого field.
3. [x] Добавить world id/seed/generation version/layer counts в runtime report.
4. [x] Обновить техническое описание после фактической миграции, не выдавая
   плановые подсистемы за готовые.
5. Не менять asset provenance, Git LFS policy и native-only target.

## Порядок интеграции и review slices

Чтобы изменения оставались проверяемыми, реализацию вести в следующих
логических slices:

1. **Contracts:** `WorldDefinition`, `SceneId`, `WorldFrame`, seed types и
   Autumn adapter. Runtime behaviour не меняется.
2. **Surface:** `SurfaceField`, samples, classification channels и общие
   mesh/physics queries.
3. **Layout:** `WorldLayout`, object IDs, render/physics packets и миграция
   трёх текущих деревьев.
4. **LOD:** `CellId`, `RingSet`, layer-owned dab buffers и diagnostics
   capacity.
5. **Render:** dab flags, shared frame uniforms и единый pass boundary.
6. **Runtime:** `WorldRuntime`, `main.rs` orchestration и `PhysicsPacket`.
7. **Validation/docs:** tests, runtime report, docs and manual captures.

Каждый slice должен оставлять проект собираемым и запускать текущий Autumn
world. Не следует одновременно портировать новую генерацию леса и менять
renderer semantics: иначе screenshot regression не покажет источник проблемы.

## Тесты и критерии готовности

### Unit и contract tests

Добавить tests рядом с pure world modules. Для настоящего integration test
можно создать `src/lib.rs` и вынести туда pure world contracts; если binary
остаётся единственной целью Cargo, использовать module-local `#[cfg(test)]`
tests, а не недоступный private API из `tests/`.

Обязательные проверки:

- одинаковые definition/seed/version дают одинаковые surface samples,
  object IDs, transforms и dab seeds;
- subsystem streams не зависят от общего mutable RNG;
- mesh, placement и physics используют одинаковые height/normal/classification;
- bounds, spawn и path classification корректны на границах;
- ring selection не дублирует и не теряет representative cells;
- layer batches не молча обрезаются;
- Autumn adapter сохраняет текущий spawn и replay route.

### Quality gates

После каждой существенной Rust-итерации:

```sh
cargo fmt --check
cargo check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
```

Для renderer/input изменений дополнительно:

```sh
cargo run --release -- --clear warm
```

Проверить Metal/GPU, resize, movement, turn, sprint, follow/free camera,
`P` replay, `F/D/L/B`, debug channels, `C`, PNG/runtime capture и clean
shutdown. Сравнить фиксированные captures с Stage 1 baseline и убедиться, что
world-space dabs не перемещаются при orbit.

## Следующие content milestones после каркаса

После принятия Stage 2 framework следующие этапы должны идти в таком порядке:

Первый floor/ring implementation slice выполняется по отдельному
[плану camera-driven floor](stage-2-floor-ring-plan.md): сначала общий
combined packet и quality-aware static budget, затем постепенная замена
static near coverage.

### Content A: Autumn surface contract

- [~] перенести reference Perlin/value-noise contract: height, clearing,
  moss и ragged path adapter подключены, exact streamed `prepareLand` ещё
  впереди;
- [x] сделать reference-like spline path и общий `wayDist` contract;
- [x] сделать clearing/open/moss maps по reference noise adapter;
- увеличить field resolution и extent по профилю качества; reference-scale
  `256/1025` уже подключён как отдельный world-scale slice;
- использовать land masks в terrain underpainting, placement и physics.

Основные источники reference: `src/world/land.js`
и `src/world/noise.js`.

### Content B: Autumn forest and floor

- [x] seeded placement beech/birch/maple/oak;
- [x] near/middle/far tree tiers;
- [x] entrance gate и clearing hero oak;
- [~] bark/leaf dabs, anchored foliage-core representatives and selective
  Rapier colliders; basic distance thinning/size fade is connected, while
  full multi-payload tree representation remains a follow-up;
- [~] expanded finite leaf carpet, understorey/flowers coverage
  (`content_extent=150`) now follows quality-aware floor budgets and has
  camera-driven carpet/undergrowth ring representatives; full static near
  replacement remains after visual/performance comparison;
- [~] enlarged stable shadow coverage (tree geometry is present across the
  forest, while shadow pass/culling policy still needs optimization).

Основные источники reference: `src/world/forest.js`
и `src/world/floor.js`.

### Content C: Painterly material and atmosphere

- view-facing/surface-laid dab implementation;
- [~] brush atlas coverage, streak/secondary-color mix and basic
  height-driven impasto/raking lighting are connected; full palette jitter,
  haze and paint-aware lighting parity remain ahead;
- shared noise/wind/haze uniforms;
- sky dabs, depth haze, sun shafts и canvas finish.

Основные источники reference: `src/oilpaint/dabs.js`,
`src/oilpaint/common.js` и `src/oilpaint/finish.js`.

### Content D: Dynamic Autumn presentation

- [x] wind sway for foliage and undergrowth dabs;
- [x] camera-following falling leaves;
- [x] deterministic footfall/kick particles;
- [x] character paint glaze through a separate figure shadow target;
- [x] camera obstruction against world colliders;
- [ ] character paint/cloak parity where hydrated assets allow it.

Основные источники reference: `src/world/leaves.js`,
`src/world/kick.js`, `src/figure/camera.js` и
`src/figure/cloak.js`.

### Content E: Aurora definition

- ridge terrain and rock/snow classification;
- snow/rock ring layers;
- spruce forest and crown collision;
- fjord, distant ranges, cabin and interior props;
- aurora/star/glow layers and optional first-person camera.

Основные источники reference: `src/night/`.
Этот milestone должен использовать уже готовые `WorldDefinition`,
`SurfaceField`, `WorldLayout`, `RenderLayer` и `PhysicsPacket`, а не добавлять
отдельный runtime lifecycle.

## Definition of Done для Stage 2

Stage 2 считается завершённым, когда:

1. существует один `WorldRuntime` для сборки/update/render world data;
2. Autumn adapter проходит через `SurfaceField` и `WorldLayout`;
3. renderer и Rapier получают packets из общих world coordinates;
4. seed/version дают воспроизводимый layout;
5. generic LOD boundary не зависит от конкретного Autumn или Aurora content;
6. capacity, layer counts и world metadata видны в diagnostics;
7. все quality gates проходят;
8. текущие controls, replay, screenshot capture и clean shutdown не ухудшились;
9. на старой GPU доступен Low fallback с ограниченным world/GPU budget и
   runtime diagnostics показывают выбранные параметры;
10. документация явно разделяет готовый framework и последующие content
   milestones.
