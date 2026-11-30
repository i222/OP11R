# Сборка и валидация

## Требования

- macOS с Metal;
- актуальный stable Rust с поддержкой edition 2024;
- Git LFS для hydrated character assets;
- рабочий графический adapter, совместимый с `wgpu`.

Cargo package находится в корне репозитория. Node.js, npm, браузер и
Playwright для текущего native target не нужны.

## Статические проверки

Перед публикацией и после изменений в Rust:

```sh
cargo fmt --check
cargo check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
cargo build --release
```

`cargo test` проверяет Cargo target и включает deterministic tests для Stage 2
world contracts/seed API, raster sampling, packet ownership, ring
representatives, object-owned geometry/dab ranges, representation thresholds
и dab capacity accounting. Отдельный набор автоматических GPU renderer tests
пока не добавлен; shader validation и Low/Balanced screenshot checkpoint
требуют native Metal run.

Полезно также проверить lockfile и дерево зависимостей:

```sh
cargo check --locked
cargo tree --locked
```

## Запуск

```sh
cargo run --release -- --clear warm
```

Проверяемые clear presets: `warm`, `cool`, `dark`. Body/clips можно заменить
через `--body-asset`, `--clips-asset` или `--asset`.

На старой GPU сначала используйте безопасный preset:

```sh
cargo run --release -- --quality low --resolution 800x500
```

Для интерактивного выбора до построения мира:

```sh
cargo run --release -- --setup
```

Без явных performance-параметров приложение открывает этот графический диалог
с безопасными значениями `Autumn test`, `800x500` и `Low`; мир строится только
после нажатия `Start world`. `--no-setup` пропускает диалог и принимает эти
значения. Доступны `--quality low|balanced|high` или `--preset ...`,
`--resolution 800x500`, `960x640` или `1280x800`, а также `--world autumn`.
Индивидуальные CLI-параметры: `--terrain-cells`, `--content-extent`,
`--dab-density`, `--forest-density`, `--leaves`, `--particles`, `--max-fps`,
`--frame-latency` и `--shadows on|off`. `Low` уменьшает generated/uploaded
dab/forest/effect counts, отключает shadows и ограничивает presentation до
30 FPS; это не только масштабирование viewport.

## Ручной smoke-check

После открытия окна нужно проверить:

- окно создаётся на Metal и показывает backend/GPU в diagnostics;
- warm/cool/dark переключаются клавишами `1`/`2`/`3`;
- orbit, zoom, movement, turn, sprint и follow camera работают;
- physics не позволяет персонажу провалиться под terrain или пройти через
  tree colliders;
- follow/free camera не входит в near tree colliders: boom сокращается перед
  препятствием и восстанавливает zoom distance после выхода;
- при движении листвы wind response остаётся плавным, falling leaves
  следуют за камерой, а sprint создаёт и затухает kick particles;
- character shadow glaze виден на ground dabs и не отключает tree shadows;
- `P` запускает replay и возвращает `replay=done`;
- `F`, `D`, `L`, `B` и debug channels меняют ожидаемый режим;
- resize не ломает surface, camera или finish pass;
- `C` копирует runtime diagnostics;
- camera button сохраняет timestamped PNG и runtime report в `artifacts/`;
- `Escape` корректно закрывает приложение.

## Assets

Проверка character bridge требует бинарных GLB:

```sh
file assets/figure/starter-man.glb assets/figure/starter-man-clips.glb
```

Ожидаемый тип — `glTF binary model`, а не текстовый Git LFS pointer. После
клонирования репозитория:

```sh
git lfs install
git lfs pull
```

Без hydrated GLB должен сохраниться диагностируемый placeholder fallback.

## Runtime diagnostics и captures

Runtime panel показывает backend, GPU, viewport, FPS, camera, player physics,
replay, render/playable/content extents, surface map resolution/texel counts,
render/physics packet coverage, forest object counts by near/middle/far tier,
representation LOD revision/band counts/visible count, ring origin/levels/cell count, per-layer dab
counts, startup world/resolution/quality, quality density/FPS/shadow budgets,
asset reports,
static/dynamic dab counts, shared render-frame metadata, finish/shadow mode и
character state.

- PNG от ручного screenshot сохраняется в `artifacts/screenshot-<timestamp>.png`;
- runtime report сохраняется рядом как
  `artifacts/screenshot-<timestamp>.runtime.txt`;
- эти файлы являются локальным результатом проверки и не заменяют source
  code или reproducible test.

## Release sanity-check

Перед публикацией нужно убедиться, что:

- `README.md` запускает проект из чистого checkout;
- `Cargo.lock`, `LICENSE`, `.gitattributes` и attribution docs присутствуют;
- LFS pointers объяснены, а hydrated assets не выдаются за исходники проекта;
- в репозитории нет `target/`, `tmp/`, приватных captures или machine paths;
- ограничения native target и отсутствие web parity явно указаны;
- CI или хотя бы локальный список quality gates соответствует командам выше.
