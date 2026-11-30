# Roadmap

Это верхнеуровневая карта этапов проекта. Детальные implementation plans
создаются перед началом соответствующего этапа и не заменяют этот документ.

## Stage 1 — native foundation и baseline

- native `winit`/`wgpu`/Metal application shell;
- terrain, physics, camera, character bridge и painterly dab baseline;
- controls, replay, diagnostics и screenshot capture.

Stage 1 сохраняется как исторический regression reference, но после перехода
к Stage 2 его визуальное поведение не является compatibility-ограничением.

## Stage 2 — общий world framework

Текущий этап: implementation slices собраны, native visual acceptance
остаётся финальным checkpoint перед Stage 2.5. Цель — собрать общий
deterministic framework для Autumn и будущего Aurora без обещания визуального
паритета:

- world contracts, seeded generation и shared surface field;
- world layout, render/physics packets и generic LOD boundary;
- dynamic dabs, shadows, physics и runtime diagnostics;
- camera obstruction against near world colliders;
- startup world/resolution/quality selection and bounded GPU frame pacing;
- расширенный reference-sized Autumn slice.
- camera-driven floor/ring slice: quality-aware static floor budgets,
  combined carpet/undergrowth ring coverage и `FloorStatic` near replacement;
  screenshot/performance checkpoint остаётся обязательной приёмкой.
- generic camera-driven representation LOD: stable world identity, near/middle/
  far representations, smooth transition weights и запрет hard pop. Базовый
  policy/frame contract и visibility application к batched geometry/dab/shadow
  adapters уже добавлены; отдельные near/middle/far mesh payloads остаются
  частью Stage 2 content. Autumn задаёт только scene-specific representation
  data.

Оставшиеся Stage 2 validation/follow-up slices описаны в
[плане Stage 2](stage-2-world-framework-plan.md), а performance recovery
slice — в [плане производительности](stage-2-performance-plan.md). Анализ
дальних объектов и живописной дальности (far plane, дымка, painted horizon,
bark underpainting, единая distance policy) — в
[stage-2-distance-painting-plan.md](stage-2-distance-painting-plan.md).

## Stage 2.5 — engine/world modularization

Обязательный архитектурный review перед Stage 3. Цель — отделить reusable
engine от scene-specific world content, не меняя пользовательское поведение.

Планируемые границы:

```text
src/engine/
  world contracts, runtime, surface API, layout, packets
  dabs, LOD, renderer adapters, shadows, physics, camera

src/worlds/
  autumn/   definition, path/noise, forest, floor, effects
  aurora/   definition и будущий scene content

src/app/ или main.rs
  winit lifecycle, input routing, UI, capture
```

Правила Stage 2.5:

- engine не импортирует Autumn или Aurora;
- world modules не создают напрямую `wgpu` и Rapier state;
- scene-specific code отдаёт definitions и packets через общие contracts;
- generic runtime не получает `if autumn`/`if aurora` branches;
- текущий Autumn baseline, controls, replay и capture сохраняются;
- сначала используются Rust modules внутри текущего crate, без premature
  разделения на Cargo packages.

Критерии завершения:

- Autumn подключается через world-module boundary;
- минимальный test world подтверждает независимость engine;
- renderer/physics используют только engine packets;
- quality gates и актуальные Stage 2 visual/runtime checks проходят;
- подробный plan и review slices согласованы до реализации.

## Stage 3 — visual parity одного мира

После Stage 2.5 первым целевым миром становится Autumn. Цель — максимально
приблизить его к оригиналу по фиксированным screenshot/runtime baselines:

- world composition и плотность леса;
- настройка floor/ring LOD и understorey поверх общего LOD-контракта;
- dab material, impasto, palette и lighting;
- haze, sky, shadows и canvas finish;
- character, cloak, camera и dynamic presentation.

Pixel parity не обещается: результат оценивается по измеримым визуальным
сравнениям и сохранению native Rust/wgpu target.

## После Stage 3

Aurora реализуется как отдельный world module поверх engine contracts:
ridge terrain, snow/rock layers, spruce forest, fjord, cabin и aurora effects.
