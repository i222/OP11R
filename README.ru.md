# Oil Paint World Rust

Русская версия README проекта **Oil Paint World Rust**.

Это экспериментальная native desktop-реализация на Rust, которая пытается
воспроизвести художественный подход и интерактивную прогулку проекта
[Oil Paint](https://patch.gg/blendi/oil-paint). Это независимая техническая
реализация, а не официальный порт и не готовая игра.

## Этапы

### Stage 1 — native foundation и визуальный baseline

Визуальное содержимое остаётся Stage 1 Autumn baseline:

- native-окно на `winit` и `wgpu` с выбором доступного GPU backend
  (Metal на macOS, Vulkan на Linux и DX12/Vulkan на Windows);
- процедурный terrain, path, деревья, undergrowth и painterly dabs;
- sky, static shadows, offscreen scene pass и canvas/finish pass;
- Rapier physics, управляемый персонаж и follow-камера;
- GLB asset probe и character adapter с placeholder fallback;
- deterministic input replay, runtime diagnostics и PNG capture.

### Stage 2 — текущий world framework slice

Активный Autumn runtime уже использует terrain field reference-размера
(`256/1025`) с раздельными render и playable bounds. Деревья теперь
генерируются детерминированной reference-sized population по лесному
corridor с near/middle/far детализацией, hero oak и entrance gate. Остальные
floor/understorey слои используют camera-driven carpet/undergrowth rings,
а haze, painted horizon underpainting и normal-aware bark shading сохраняют
дистанцию и глубину. Stage 1 authored population остаётся доступным как
compatibility baseline.

Этот срез Stage 2 — шаг к воспроизведению всей визуальной выразительности
оригинального Oil Paint: композиции мира, плотности и поведения мазков, света,
атмосферы, материальности краски, персонажа и более полного набора сцен. Это
не обещание точной pixel parity.

Подробный план реализации: [план Stage 2](docs/plans/stage-2-world-framework-plan.md).
Roadmap проекта: [roadmap](docs/plans/roadmap.md).

### Stage 2.5 — модульная архитектура engine/world

Stage 2.5 завершён как внутренний архитектурный срез:

- `main.rs` стал тонким native entrypoint;
- `src/app/` владеет lifecycle, input, update, render, UI, diagnostics и
  orchestration capture;
- `src/engine/` владеет reusable CPU contracts, `WorldRuntime`, LOD, camera,
  physics, paint data и renderer adapters;
- `src/worlds/autumn/` владеет только CPU-генерацией Autumn и возвращает
  `WorldBuildOutput`, не создавая GPU или Rapier state;
- synthetic world source проверяет engine runtime без Autumn content.

Рефакторинг сохраняет controls, replay, physics authority, world-space dabs,
diagnostics, screenshot capture и render order. Второй playable world и новая
material parity в этот срез не входят.

Подробный план: [Stage 2.5 engine/world modularization](docs/plans/stage-2.5-engine-world-modularization-plan.md).

### Stage 3 — визуальная parity Autumn (в работе)

Stage 3 приближает Autumn wood к оригинальному Oil Paint project. Milestone M1
(механика и коллизии) реализован: kinematic character controller, правила
locomotion эталона, trunk colliders для ближних деревьев, follow-камера эталона
и привязки управления эталона. M2 добавляет reference clip state machine,
8-way blend space, phase-matched CPU playback, root-track extraction, posture
correction (корпус, голова, расслабленные кисти, зазор локтей) и planted-foot
IK. M3 рисует персонажа: тело, шляпа и плащ сделаны трёхтоновыми мазками, а
пины, шляпа и плащ — dab-ами, которые следуют за его костями. Слой освещения
M5 теперь применяет тени деревьев и мягкую собственную тень из пяти выборок к
треугольникам персонажа; его dab-ы также получают figure-map glaze. Ручные
проверки на macOS для M1–M3 пройдены 4 декабря 2026; pointer-lock spike ещё
открыт.

M4 переносит лес эталона: его генератор случайных чисел и порядок посадки, рост
деревьев и мазки коры и листвы в количествах эталона по ярусам. Тесты сверяют
эти значения с числами эталона при полной плотности мазков. В M4 также
перенесены эталонные ковёр и кольцо роста, палитра опавших листьев и 2600
GPU-инстансированных мазков неба. Автоматические тесты проверяют golden-итоги
деревьев, коры и листвы, а также High-бюджеты статических слоёв мазков с
допуском ±5%. M4 завершён и принят после визуальной оценки.

Срез MSAA для M5 интегрирован: Low по умолчанию использует 1×, Balanced/High —
4×; в стартовом диалоге есть индивидуальный переключатель, который сбрасывается
при выборе пресета. При поддержке адаптера цвет разрешается штатно, а глубина —
WGSL-проходом с минимумом четырёх значений; иначе включается 1× и причина
попадает в диагностику. Shadow maps, finish и UI остаются 1×. Smoke-проверки
Low 1× / Balanced 4× на Metal, включая live resize, capture и штатное закрытие,
пройдены 4 декабря 2026.

Слой освещения M5 теперь использует единое направление world sun для неба,
terrain, дымки, рисунка персонажа и камер теней. Размер world shadow map
зависит от quality (2048×1280 для Low, 4096×2560 для Balanced/High); reference
crown lobes отбрасывают тени через отдельные эллипсоидные прокси, а мазки
листвы переходят к полностью подсвеченной палитре, когда взгляд направлен к
солнцу. Так как геометрия мира и солнце статичны, world shadow map строится
один раз и переиспользуется; shadow map персонажа обновляется каждый кадр при
включённых тенях. Мазки мира используют world shadow map; треугольники
персонажа объединяют тени деревьев и пятишаговую карту собственной тени, а
его dab-ы получают figure-map glaze. Sun shafts используют 22 шага вдоль луча
зрения на расстоянии до 85 м; включены в Balanced/High, выключены в Low и
отображаются при включённом finish (`4` после Backquote). Остаются parity
персонажа и дымки, а также полный замер производительности (M7); пользователь
попросил пропустить визуальную оценку краёв M5. По решению D5 плотность дымки
по умолчанию — `0.0075`; в стартовом диалоге можно выбрать reference-значение
`0.0105`.
Любой quality preset возвращает плотность к `0.0075`. В runtime diagnostics
отдельно отображается CPU wall-clock последнего кадра: update, UI,
render/submit, capture и кадр целиком. Примерное время GPU и доля бюджета
кадра preset берутся из wgpu timestamp queries, если адаптер их поддерживает;
иначе показывается `GPU: n/a`, а CPU-тайминги остаются доступны. Устойчивые
performance-замеры остаются задачей M7.

В M6 CPU `WorldWind` задаёт reference `gustAt` и поле `0.4 + 3.2·gust²` для
физики плаща и движения/видимости падающих листьев. В WGSL функция
`world_gust_at` использует общую двухполосную reference-формулу для роста
травяного покрова и листвы крон. При порывах стабильные пороги листьев включают
тёплый pale-back (`1.0, 0.92, 0.6`): листья reference-леса используют `q.x`,
а мазки авторских крон — собственные стабильные хеши. Эффект дополняет, а не
заменяет view-dependent backlight M5. Динамические эффекты используют бюджеты
reference: 2400 падающих листьев (900 в Low) и пул до 260 kick-частиц. Для
обоих эффектов reference sun/shade-окраска учитывает world shadow и тень
персонажа; kick-частицы появляются при опоре на землю и скорости выше 2,4 м/с.

Подробный план: [Stage 3 Autumn parity plan](docs/plans/stage-3-autumn-parity-plan.md).

## Предпросмотр

![Общий вид Autumn world на Stage 1](docs/media/screenshot-1795942477954.png)

*Общий вид Stage 1: процедурный Autumn world, path, деревья, ground dabs и
панель runtime diagnostics.*

![Персонаж и painterly path на Stage 1](docs/media/screenshot-1795942521841.png)

*Крупный план Stage 1: character bridge, painterly path, foliage и управление
интерактивной сценой.*

![Настройка запуска Stage 2](docs/media/Screenshot%202026-11-30%20at%2019.01.17.png)

*Настройка Stage 2: мир, разрешение, quality preset и performance budgets
выбираются до построения мира.*

![Autumn forest runtime на Stage 2](docs/media/screenshot-1796061957549.png)

*Runtime checkpoint Stage 2: reference-scale Autumn forest с near/middle/far
детализацией деревьев, painterly ground coverage, дальней дымкой и панелью
runtime diagnostics.*

![Лес Autumn на Stage 3 M4](docs/media/screenshot-1796298363770.png)

*Текущий визуальный checkpoint Stage 3 M4: лес эталона, нарисованный персонаж
и golden-проверки генерации деревьев, коры и листвы.*

![Лесная подстилка в процессе M4](docs/media/screenshot-1796302587394.png)

*Промежуточный снимок M4: персонаж среди мазкового лесного ковра из опавших
листьев; на заднем плане — деревья эталонного масштаба.*

![Небесные мазки Stage 3 M4](docs/media/screenshot-1796325627874.png)

*Checkpoint неба: ракурс вверх показывает 2600 широких светлых диагональных
мазков. Снимок сделан с custom-профилем низкой плотности леса, чтобы открыть
небо; это не сравнение в пресете High.*

![Stage 3 M5: лиственный лес со стороны, противоположной солнцу](docs/media/screenshot-1796387532417.png)

*Снимок Balanced 4× на Metal со стороны, противоположной солнцу.*

![Stage 3 M5: backlight листвы со стороны солнца](docs/media/screenshot-1796389270012.png)

*При взгляде со стороны солнца view-dependent backlight осветляет листву и
переднюю сторону мазков персонажа.*

![Stage 3 M6: gust pale-back листвы крон](docs/media/screenshot-1796409243563.png)

*Снимок Balanced 4× на Metal: порывы временно подмешивают тёплый pale-back к
части мазков кроны; view-dependent backlight M5 остаётся включённым.*

## Быстрый запуск

Требуются актуальный stable Rust и совместимый с `wgpu` графический адаптер.
macOS с Metal остаётся основной целевой платформой; нативный выбор backend
также поддерживает Vulkan на Linux и DX12/Vulkan на Windows.

Если Rust ещё не установлен, установите его официальным установщиком
`rustup`:

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
rustup default stable
```

```sh
git lfs install
git lfs pull
cargo run --release -- --clear warm
```

`--clear` поддерживает пресеты `warm`, `cool` и `dark`. Команду нужно запускать
из корня репозитория.

Если performance-параметры не указаны, приложение открывает графический
диалог выбора до построения мира. В нём можно выбрать мир, разрешение, готовый
quality preset или раскрыть индивидуальные параметры: плотность мазков и
леса и дымки, terrain cells, content extent, leaves, particles, shadows, MSAA,
FPS и frame latency. Low по умолчанию включает 1× MSAA, Balanced и High — 4×.
`--setup` принудительно открывает диалог, а `--no-setup` принимает безопасные
значения по умолчанию.

Для старой видеокарты используйте ограниченный performance preset:

```sh
cargo run --release -- --quality low --resolution 800x500
```

Можно выбрать параметры перед построением мира:

```sh
cargo run --release -- --setup
```

Сейчас доступен один мир `autumn`; разрешения — `800x500`, `960x640`,
`1280x800`; quality — `low`, `balanced`, `high`. Диалог предварительно
выбирает безопасную комбинацию `Autumn test`, `800x500`, `Low`. Quality уменьшает
количество генерируемых и загружаемых мазков/деревьев/эффектов, отключает
тени в `Low` и ограничивает частоту кадров; это снижает GPU queue pressure,
а не только размер окна.

Если Git LFS недоступен, приложение всё равно может запуститься с
placeholder-персонажем. Для полноценной проверки character bridge нужны:

- `assets/figure/starter-man.glb`;
- `assets/figure/starter-man-clips.glb`.

Альтернативные GLB можно передать без изменения исходников:

```sh
cargo run --release -- \
  --body-asset path/to/starter-man.glb \
  --clips-asset path/to/starter-man-clips.glb
```

Также поддерживается общий параметр `--asset <path>` для clip asset.

Для одноразового снимка `--capture-after <seconds>` сохраняет один PNG и его
runtime-отчёт в `artifacts/` через указанное число секунд работы и затем закрывает
приложение. Стартовый диалог при этом не открывается, если не передан `--setup`.
Значение, которое не является конечным числом не меньше 0, игнорируется, и приложение
работает обычно.

```sh
cargo run --release -- --no-setup --quality low --resolution 800x500 --capture-after 20
```

## Управление

Основное управление (привязки эталона, плюс клавиши камеры и replay из Stage 2):

- `W` / `A` / `S` / `D` или стрелки — движение относительно камеры;
- `Shift` — спринт, пока удерживается; `Alt` — ходьба, пока удерживается; `Q` — переключает бег, ходьбу и спринт по кругу (по умолчанию бег);
- `Space` — прыжок;
- `F` или правая кнопка мыши — стрейф;
- drag ЛКМ — взгляд мышью: камера поворачивается вслед за мышью;
- wheel — приближение и отдаление;
- `K` — камера follow / free; в free-режиме drag вращает камеру, wheel приближает и отдаляет;
- `P` — scripted replay;
- `Backquote` — включить или выключить debug-клавиши;
- `Escape` — закрыть окно.

Debug-клавиши, работают после `Backquote`:

- `1` / `2` / `3` — clear preset: warm / cool / dark;
- `+` / `-` — zoom;
- `U` — изменить выбранный dab;
- `4` — raw scene / finish pass;
- `5` — depth/world-position debug;
- `6` — depth-карта теней мира (пустые области отображаются чёрным);
- `L` — включить или выключить static shadow;
- `B` — показать brush atlas;
- `R` / `H` / `G` / `T` — переключить debug channel;
- `C` — скопировать runtime diagnostics;
- camera button — сохранить PNG с timestamp и runtime report в `artifacts/`.

Выбранные world/resolution/quality и фактические density/FPS/shadow budgets
видны в runtime diagnostics. Подробный performance plan находится в
[docs/plans/stage-2-performance-plan.md](docs/plans/stage-2-performance-plan.md).

## Архитектура

```text
src/main.rs
├── app/
│   ├── lifecycle и input
│   ├── CPU/runtime update
│   ├── render/UI composition
│   └── diagnostics и capture
├── engine/
│   ├── contracts и packets
│   ├── runtime/LOD/rings
│   ├── camera/physics/paint
│   └── GPU renderer adapters
└── worlds/autumn/
    └── CPU-only генерация Autumn

shaders/
└── WGSL-проходы для dabs, terrain, sky, shadows, grid и finish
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
- `tools/golden/` — Node-скрипты, которые пересоздают golden-константы тестов; приложению они не нужны;
- `assets/` — character assets и attribution;
- `docs/technical/` — актуальная техническая документация;
- `artifacts/` — локальные screenshots и runtime reports с timestamp;
- `tmp/` — локальные временные данные.

## Текущие ограничения

- поддерживается один Autumn slice;
- приложение рассчитано на native desktop, web-версия не поддерживается;
- paint mode для пользователя отсутствует: dabs генерируются сценой;
- полноценная visual animation parity находится в работе;
- visual parity с оригиналом пока не заявляется;
- взгляд мышью пока работает через drag ЛКМ; pointer lock не реализован;
- gamepad не поддерживается;
- release packaging, installer и CI пока не настроены.

## Лицензии и attribution

Исходный код распространяется по [MIT License](LICENSE).

Проект вдохновлён [Oil Paint](https://patch.gg/blendi/oil-paint) и использует
character assets с отдельной provenance:

- Patch's starter man — MakeHuman, CC0 1.0;
- animation clips — Quaternius Universal Animation Library, CC0;
- подробности и условия использования — [`assets/README.md`](assets/README.md).
