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

`cargo test` сейчас служит smoke-проверкой Cargo target; отдельный набор
автоматических тестов для renderer пока не добавлен.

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

## Ручной smoke-check

После открытия окна нужно проверить:

- окно создаётся на Metal и показывает backend/GPU в diagnostics;
- warm/cool/dark переключаются клавишами `1`/`2`/`3`;
- orbit, zoom, movement, turn, sprint и follow camera работают;
- physics не позволяет персонажу провалиться под terrain или пройти через
  tree colliders;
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
replay, asset reports, finish/shadow mode и character state.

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
