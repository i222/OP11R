# Stage 2: camera-driven floor and ring slice

Статус: Slice A/B/C завершены. В M4 carpet и growth переведены на отдельные
процедурные WGSL draws с reference-параметрами. Старые CPU ring representatives
больше не отправляются в GPU; static floor сохраняется как дальний compatibility
layer. Native screenshot/frame-time сравнение Low/Balanced остаётся отдельной
ручной приёмкой.

Forest object Near/Middle/Far LOD и foliage dab fade не являются частью
`RingSet`: ring representatives остаются cell-owned и camera-following, а
дерево сохраняет собственный world anchor/core representation. Это разделение
обязательно сохраняется при выполнении Slice C.

## Почему этот slice следующий

В reference floor не является одним бесконечным static mesh. Ground carpet,
undergrowth и дальние representatives меняют плотность вокруг камеры.
Текущий runtime уже имеет generic `RingSet` и GPU-generated carpet dabs, но
основные `foliage`, `undergrowth`, `flower` и `tree-floor` layers пока
генерируются как один большой finite static packet. На Balanced это даёт
сотни тысяч instances и плохо подходит для старых Metal GPU.

Цель slice — перевести floor coverage на общий camera/ring policy поэтапно,
не ломая Stage 1 compatibility layer и не возвращая zoom artifacts.

## Фактический прогресс

- [x] `floor_density` отделён от `dab_density` в quality/world config и
  startup/CLI diagnostics.
- [x] Low/Balanced/High применяются к foliage, undergrowth, flowers и
  tree-floor budgets; tree/path density не перенастраивается этим параметром.
- [x] Ring policy получает predictable levels/cells-per-side от
  `floor_density`: Low уменьшает topology, Balanced сохраняет baseline, High
  расширяет coverage.
- [x] Carpet и growth используют отдельные GPU ring specs и WGSL entry points;
  quality density выбирает стабильное подмножество инстансов.
- [x] Старый CPU `RingSet` остаётся для diagnostics/tests, но его combined
  `RingCellGpu` representatives больше не передаются в renderer.
- [x] Path exclusion, world-space anchors, growth/lod refresh и deterministic
  tests сохранены для обоих слоёв.
- [x] Static `TreeFloor`/`Foliage`/`Undergrowth`/`Flowers` dabs получают
  `FloorStatic` profile и плавно уступают ближнюю зону ring coverage между
  `4–14 м`, сохраняя дальний finite underpainting.
- [x] Native startup smoke ранее проходил для Low (`513` raster, `30 FPS`,
  shadows off) и Balanced (`769` raster, `45 FPS`, shadows on) без
  initialization error на Metal/NVIDIA GeForce GT 750M.
- [ ] Сравнить Low/Balanced screenshots и frame-time на старой Metal GPU.
- [ ] После сравнения уменьшить static near coverage и повторно проверить
  zoom/orbit/camera-cell boundaries.

## Границы

Входит:

- отдельные ring policies для carpet и undergrowth;
- отдельные GPU policies для carpet и growth без camera-driven CPU dab arrays;
- path/clearing/tree exclusion для каждого ring layer;
- quality-aware static floor budget;
- diagnostics по static floor и ring layer counts;
- deterministic tests для topology, anchors, exclusion и quality budgets.

Не входит:

- полное удаление static floor за один commit;
- GPU culling всех forest objects;
- новый material/shader architecture;
- Aurora floor implementation;
- изменение Rapier authority.

## Порядок реализации

### Slice A — contract and packet boundary

1. Расширить `RingLayer` policy без копирования `RingSet` logic.
2. Сделать layer identity явной в `RingCellGpu`.
3. Собирать carpet/undergrowth representatives в одном runtime-owned
   combined buffer.
4. Сохранить stable `CellId`, world anchor и growth transition.

Acceptance:

- один `CellId` не появляется дважды в одном layer;
- разные layers могут иметь разные deterministic representatives;
- camera movement внутри finest cell не создаёт topology churn;
- path dabs не перекрываются ring footprint.

### Slice B — quality-aware static floor

1. Отделить floor density от tree/path dab density в `WorldConfig`.
2. Применить floor budget только к foliage/tree-floor/undergrowth/flowers.
3. Не менять Stage 1 definition и authored tree baseline.
4. Показать static/ring counts в diagnostics.

Acceptance:

- Low/ Balanced / High дают предсказуемые floor counts;
- static vector не создаётся в full budget после downscale;
- repeated build сохраняет counts и dab seeds.

### Slice C — gradual replacement

1. Сначала оставить reduced static floor как дальний compatibility/coverage
   layer.
2. [x] Near camera coverage отдать ring layers через `FloorStatic` cross-fade
   в dab shader.
3. Только после screenshot comparison уменьшать static near density дальше.
4. Проверить zoom/orbit/camera-cell boundary и clean shutdown.

## Регрессии, которые запрещены

- full-screen triangles или pop при пересечении near plane;
- path carpet overdraw;
- world-space anchors, зависящие от fractional camera position;
- silent truncation ring/static buffers;
- резкий рост CPU frame time из-за rebuild каждый кадр;
- изменение spawn, physics или replay.

## Validation

```sh
cargo fmt --check
cargo check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
cargo run --release -- --no-setup --quality low --resolution 800x500
```

Ручной checkpoint на старой GPU: Low → Balanced с одинаковой камерой,
screenshots до/после, runtime report с `static_floor`, procedural carpet/growth
slot counts, CPU ring diagnostics, FPS и frame time.

