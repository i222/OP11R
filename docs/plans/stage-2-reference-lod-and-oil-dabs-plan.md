# Stage 2: reference-like forest LOD и масляные мазки

Статус: CPU/GPU implementation slices завершены; quality gates пройдены.
После visual review дополнительно убраны Stage 2 polygonal crown clusters:
листва теперь dab-owned, а Far trunk buried в surface anchor. Stage 2 ещё не
закрыт до финального native visual checkpoint close/middle/far.

Первоначальная визуальная проверка этого slice была ограничена far plane
камеры `100 м` и отсутствием дымки. Stage 2 distance slice исправляет это;
оставшиеся visual checkpoints и tuning описаны в
[stage-2-distance-painting-plan.md](stage-2-distance-painting-plan.md).

Цель — приблизить Autumn forest к reference в двух базовых местах:

1. удалённые деревья сохраняют anchored trunk/core/blob representation и
   переходят к меньшему числу крупных мазков, а не исчезают как набор
   случайных карточек;
2. каждый dab использует coverage, streak и height channels существующего
   brush atlas, чтобы выглядеть как масляный мазок, а не как плоский quad.

Reference baseline:

- Near — полноценная geometry/foliage representation;
- Middle — упрощённый ствол, меньше крупных leaf touches;
- Far — низкополигональный ствол и несколько крупных blobs;
- dark-core мазки не прореживаются;
- camera distance меняет `alive` и размер leaf touches плавно, но не меняет
  world seed/anchor;
- ground ring остаётся отдельным cell-owned representative pipeline.

Источники reference (пути указаны относительно исходного проекта):

- `src/world/forest.js`;
- `src/oilpaint/dabs.js`;
- `src/oilpaint/brush.js`.

## Slice 1: reference contract и dab material

- [x] Зафиксировать в коде и документации разделение forest object LOD,
  foliage dab fade и ground ring LOD.
- [x] Централизованно квантизировать `brush_cell` в диапазон `0..7`, включая
  ring shader, чтобы atlas cells не пересекались.
- [x] Использовать `brush.g` как coverage с reference-like discard/smooth
  alpha.
- [x] Использовать `brush.r` как дешёвый impasto/raking relief по градиенту
  высоты.
- [x] Сохранить `brush.b` как streak/secondary-color mix.
- [x] Не добавлять на этом slice MSAA, compute culling, texture arrays или
  per-dab normal-map pass.

## Slice 2: core-preserving forest representation

- [x] Ввести явный geometry-detail contract Near/Middle/Far в `tree.rs`.
  Stage 1 authored trees остаются источником сравнения и миграции, но их
  визуальное поведение не ограничивает Stage 2.
- [x] Приблизить Stage 2 geometry к reference:
  - Near — полные trunk rings/sides и limbs;
  - Middle — уменьшенные rings/sides и limbs;
  - Far — 3-ring/5-side trunk без bark/limb dab representation и с
    несколькими крупными crown blobs.
- [x] Разделить обычные leaf touches и core touches в `tree_dabs.rs`.
- [x] Выдать core отдельный LOD profile, который остаётся живым при distance
  thinning.
- [x] Не использовать общий visual `visibility` для удаления объекта до
  intentional haze/cull range.
- [x] Добавить pure tests на стабильность anchors, Far trunk/core
  representation и неизменность collider/replay data.
- [x] Не рендерить Stage 2 foliage как крупные `grid`-полигоны: crown lobes
  принадлежат tree dab layer, а geometry сохраняет только trunk/limbs.
- [x] Заглублять generated Stage 2 trunk base на `0.30` в surface; старый
  authored Stage 1 offset не является обязательным для Stage 2.

## Slice 3: geometry/depth guard

- [x] Отбрасывать geometry fragments с нулевой representation alpha до depth
  write.
- [x] Сохранить один batched vertex upload без per-tree draw-call fan-out.
- [x] Не менять physics authority и world coordinates.

## Validation

После каждого slice:

```sh
cargo fmt --check
cargo check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
```

После интеграции:

```sh
cargo build --release
cargo run --release -- --no-setup --quality low --resolution 800x500
cargo run --release -- --no-setup --quality balanced --resolution 800x500
```

Нужны screenshot checkpoints с одной камерой для close/middle/far forest,
zoom-in/zoom-out и camera-cell boundary. Проверяется, что удалённое дерево не
исчезает целиком, leaf/core group остаётся anchored, а contour dabs читаются
как масляные мазки.

Последняя автоматическая проверка:

- `cargo fmt --check`, `cargo check`, `cargo clippy --all-targets
  --all-features -- -D warnings`, `cargo test` (59 tests), `git diff --check` —
  пройдены;
- `cargo build --release` — пройден;
- native Metal Low после crown/anchor fix дошёл до `Selected` без init/shader
  errors (`NVIDIA GeForce GT 750M`, `86652` dabs); процесс остановлен после
  smoke;
- Balanced и screenshot evidence должны быть повторно приняты после
  стабилизации native smoke, а не считаться завершёнными по одному compile
  result.

До закрытия Stage 2 остаётся: повторить native Low/Balanced, снять и
проверить close/middle/far и zoom/cell-boundary checkpoints, затем внести
только подтверждённые visual fixes.

Stage 2 не закрывается до visual checkpoint. Stage 2.5 modularization
начинается только после принятия этого slice.
