# Stage 2: performance and startup configuration plan

Статус: startup/quality implementation slice завершён; native frame-time,
present-latency и interactive Low/Balanced acceptance остаются ручным
checkpoint на целевой macOS/GPU.

Этот план появился после ручного наблюдения на macOS 13 со старой видеокартой:
CPU загружен умеренно, FPS-счётчик остаётся высоким, но GPU/present queue
перегружается большим количеством painterly dab instances и вызывает
секундные фризы окна и системы. Поэтому уменьшение только размера окна не
является достаточным решением.

## Цель

Дать пользователю безопасную точку входа до построения мира:

1. выбрать мир;
2. выбрать разрешение окна;
3. выбрать quality preset;
4. получить предсказуемый GPU budget и ограниченную частоту кадров.

Пока доступен один world choice — `Autumn test`. Контракт выбора уже отделён
от world definition, чтобы добавление Aurora не потребовало менять event loop.

## Quality contract

`QualityPreset` владеет только performance budget, а не визуальной логикой
конкретного renderer:

| Preset | Window | Terrain mesh | Surface raster | Static dabs | Forest | Effects | Shadows | FPS |
|---|---:|---:|---:|---:|---:|---:|---|---:|
| Low | 800×500 | 128 cells | 513×513 | 0.22 | 0.35 | 96 leaves / 24 particles | off | 30 |
| Balanced | 960×640 | 192 cells | 769×769 | 0.52 | 0.68 | 192 / 48 | on | 45 |
| High | 1280×800 | 256 cells | 1025×1025 | 1.00 | 1.00 | 384 / 96 | on | 60 |

Бюджет применяется до upload в GPU:

- static path, foliage, flowers, undergrowth, tree-floor и tree dabs
  генерируются в сокращённом количестве;
- forest population использует deterministic density gate с сохранением
  seed-derived cell identity;
- dynamic leaves и sprint particles получают bounded counts;
- Low не создаёт shadow work;
- `desired_maximum_frame_latency` и `WaitUntil` frame pacing ограничивают
  накопление Metal command/present queue.

`WorldConfig` остаётся единственным источником фактических generation
parameters. Renderer не должен самостоятельно трактовать `Low` или
`Balanced`.

## Пошаговая реализация

### Шаг 1. Startup contract

- [x] добавить `WorldChoice`, `ResolutionPreset` и `StartupConfig`;
- [x] сохранить `--clear` и добавить `--no-setup`;
- [x] добавить графический startup dialog до построения `State`;
- [x] добавить `--setup`, `--world autumn`, `--resolution`, `--quality` и
  `--preset`;
- [x] дать в диалоге выбор preset либо индивидуальных world/presentation
  budgets;
- [x] использовать безопасный default `800×500 + Low` в диалоге или при
  `--no-setup`;
- [x] создать окно с выбранным initial size до построения `State`.

### Шаг 2. Propagate budget into world build

- [x] добавить density fields в `WorldConfig`;
- [x] добавить `WorldDefinition::with_quality`;
- [x] связать terrain cells, raster resolution и content extent с preset;
- [x] масштабировать все static dab generators через общий `scaled_budget`;
- [x] масштабировать deterministic forest population;
- [x] сохранить Stage 1 `autumn_stage1()` и generation API для tests/replay.

### Шаг 3. Bound dynamic and shadow work

- [x] добавить `DynamicDabField::new_with_counts`;
- [x] сохранить `new()` как compatibility constructor для tests;
- [x] добавить `ShadowRenderer::set_enabled`;
- [x] применить shadow policy до первого кадра.

### Шаг 4. Pace presentation

- [x] заменить бесконечный redraw `Poll` на quality-driven `WaitUntil`;
- [x] задать 30/45/60 FPS intervals;
- [x] передать preset-specific `desired_maximum_frame_latency`;
- [ ] замерить frame time и present latency на целевой старой видеокарте;
- [ ] при необходимости добавить отдельный `VeryLow` или отключение
  post-process, но только после измерения.

### Шаг 5. Diagnostics and validation

- [x] показывать world, resolution, quality, max FPS, shadows и density в
  runtime diagnostics;
- [ ] зафиксировать Low/Balanced/High runtime reports и screenshots после
  последнего shader/layout изменения;
- [x] сравнить static/dynamic dab counts между preset;
- [x] защитить screen-space dab expansion от near-plane singularity, NaN
  basis и full-screen triangles; surface-laid layers не принудительно
  увеличиваются до minimum pixel size и получают отдельный absolute cap;
- [ ] проверить resize, replay, capture, camera controls и clean shutdown;
- [x] проверить, что при одинаковом preset build остаётся deterministic через
  world/packet/ring contract tests.

## Acceptance criteria

Performance slice считается готовым для перехода к следующему content slice,
если:

- приложение открывает startup setup без построения мира до выбора;
- `--quality low --resolution 800x500` заметно уменьшает generated/uploaded
  dab counts, а не только viewport;
- frame loop не держит постоянный `Poll` spin и не накапливает безгранично
  present work;
- Low не создаёт shadow pass work;
- Stage 1 compatibility tests, controls, replay и capture остаются рабочими;
- quality gates проходят;
- на целевой машине сделан ручной Metal smoke для Low и Balanced.

## Non-goals

- не менять physics authority и fixed-step movement;
- не добавлять web/browser architecture;
- не делать автоматическое определение GPU вместо явного выбора пользователя;
- не начинать Stage 2.5 modularization этим performance slice;
- не считать высокий FPS доказательством отсутствия GPU stalls: latency и
  ручное наблюдение остаются обязательными.

