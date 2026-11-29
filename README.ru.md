# Oil Paint World Rust

Русская версия README проекта **Oil Paint World Rust**.

Это экспериментальная native desktop-реализация на Rust, которая пытается
воспроизвести художественный подход и интерактивную прогулку проекта
[Oil Paint](https://patch.gg/blendi/oil-paint). Это независимая техническая
реализация, а не официальный порт и не готовая игра.

## Этапы

### Stage 1 — native foundation

Текущая реализация — Stage 1. Она проверяет базовую native-архитектуру и
содержит один рабочий Autumn world slice:

- native-окно на `winit` и `wgpu` с Metal backend;
- процедурный terrain, path, деревья, undergrowth и painterly dabs;
- sky, static shadows, offscreen scene pass и canvas/finish pass;
- Rapier physics, управляемый персонаж и follow-камера;
- GLB asset probe и character adapter с placeholder fallback;
- deterministic input replay, runtime diagnostics и PNG capture.

### Stage 2 — visual recreation

Stage 2 будет попыткой воспроизвести всю визуальную выразительность оригинального
Oil Paint: композицию мира, плотность и поведение мазков, свет, атмосферу,
материальность краски, персонажа и более полный набор сцен. Это направление
развития, а не обещание точной pixel parity.

## Предпросмотр

![Общий вид Autumn world на Stage 1](docs/media/screenshot-1795942477954.png)

*Общий вид Stage 1: процедурный Autumn world, path, деревья, ground dabs и
панель runtime diagnostics.*

![Персонаж и painterly path на Stage 1](docs/media/screenshot-1795942521841.png)

*Крупный план Stage 1: character bridge, painterly path, foliage и управление
интерактивной сценой.*

## Быстрый запуск

Требуется актуальный stable Rust и macOS с Metal.

```sh
git lfs install
git lfs pull
cargo run --release -- --clear warm
```

`--clear` поддерживает пресеты `warm`, `cool` и `dark`. Команду нужно запускать
из корня репозитория.

Если Git LFS недоступен, приложение всё равно может запуститься с
placeholder-персонажем. Для полноценной проверки character bridge нужны:

- `assets/figure/starter-man.glb`;
- `assets/figure/starter-man-clips.glb`.

Альтернативные GLB можно передать без изменения исходников:

```sh
cargo run --release -- \
  --body-asset /path/to/starter-man.glb \
  --clips-asset /path/to/starter-man-clips.glb
```

Также поддерживается общий параметр `--asset <path>` для clip asset.

## Управление

Основное управление:

- `1` / `2` / `3` — clear preset: warm / cool / dark;
- стрелки или drag ЛКМ — orbit camera;
- `+` / `-` и wheel — zoom;
- `W` / `S` — движение вперёд / назад;
- `A` / `D` — поворот персонажа;
- `Shift` + `W` / `S` — бег;
- `P` — scripted replay;
- `K` — free / follow camera;
- `Escape` — закрыть окно.

Диагностика renderer:

- `U` — изменить выбранный dab;
- `F` — raw scene / finish pass;
- `D` — depth/world-position debug;
- `L` — включить или выключить static shadow;
- `B` — показать brush atlas;
- `R` / `H` / `G` / `S` — переключить debug channel;
- `C` — скопировать runtime diagnostics;
- camera button — сохранить PNG с timestamp и runtime report в `artifacts/`.

## Архитектура

```text
src/main.rs
├── world/config, terrain, trees and ground
├── physics, movement and camera
├── character and GLB asset probe
├── dab/world/terrain/shadow/finish renderers
└── egui diagnostics and screenshot capture

shaders/
└── WGSL passes for dabs, terrain, sky, shadows, grid and finish
```

Основные зависимости:

- `wgpu` — GPU abstraction и render passes;
- `winit` — окно и input events;
- `rapier3d` — physics и character movement;
- `gltf` — GLB parsing и asset diagnostics;
- `glam` — математика;
- `egui` — runtime diagnostics.

Подробности находятся в [technical documentation](docs/technical/README.md).

## Структура репозитория

- `src/` — Rust runtime;
- `shaders/` — WGSL shaders;
- `assets/` — character assets и attribution;
- `docs/technical/` — актуальная техническая документация;
- `artifacts/` — локальные screenshots и runtime reports с timestamp;
- `tmp/` — локальные временные данные.

## Ограничения Stage 1

- поддерживается один Autumn slice;
- приложение рассчитано на native desktop, web-версия не поддерживается;
- paint mode для пользователя отсутствует: dabs генерируются сценой;
- character skinning и полноценная анимационная parity находятся в работе;
- visual parity с оригиналом пока не заявляется;
- release packaging, installer и CI пока не настроены.

## Лицензии и attribution

Исходный код распространяется по [MIT License](LICENSE).

Проект вдохновлён [Oil Paint](https://patch.gg/blendi/oil-paint) и использует
character assets с отдельной provenance:

- Patch's starter man — MakeHuman, CC0 1.0;
- animation clips — Quaternius Universal Animation Library, CC0;
- подробности и условия использования — [`assets/README.md`](assets/README.md).
