# Техническая документация

Документы в этом разделе описывают текущую native Rust-реализацию, а не
исходную browser-архитектуру Oil Paint.

## Документы

- [Architecture](architecture.md) — жизненный цикл приложения, границы
  модулей и поток данных;
- [Rendering and engine](rendering-and-engine.md) — `wgpu` resources, render
  passes, dabs, terrain, shadows и finish;
- [Component inventory](component-inventory.md) — карта Rust-модулей и
  shader-файлов;
- [Assets and provenance](assets-and-inputs.md) — GLB, Git LFS и лицензии;
- [Build and validation](build-and-validation.md) — команды, диагностика и
  ручная проверка.
- [Stage 2 world framework plan](../plans/stage-2-world-framework-plan.md) — границы,
  контракты, пошаговая реализация и последующие Autumn/Aurora content
  milestones.

## Текущий технический baseline

- Rust edition 2024;
- native desktop window через `winit`;
- GPU abstraction и Metal backend через `wgpu`;
- CPU math через `glam`;
- physics через `rapier3d`;
- GLB parsing и skinning bridge через `gltf`;
- runtime diagnostics через `egui`.

Cargo package находится в корне репозитория. Все команды запускаются из корня.

## Visual checkpoint

![Stage 1 Autumn world overview](../media/screenshot-1795942477954.png)

*Stage 1 overview: terrain, path, tree layout, painterly ground coverage, and
the runtime diagnostics panel.*

![Stage 1 character and path detail](../media/screenshot-1795942521841.png)

*Stage 1 detail: the character bridge on the painterly path with the current
interactive controls visible.*

## Этапы и границы

Stage 1 остаётся regression compatibility baseline, а активный
visual/runtime slice находится в Stage 2: один Autumn world slice с terrain,
path, painterly dabs, shadows, finish pass, physics, камерой и character
bridge. В Stage 2 уже добавлены world contracts,
versioned deterministic seed context, `SurfaceField` adapter,
`SurfaceRaster`/`WorldLayout`/`WorldRuntime`, generic `CellId`/`RingSet`,
`representation_lod` policy/frame и render/physics packet slices with
raster-backed terrain and packet-owned static dab layers. Representation
visibility is now connected to batched geometry/dab/shadow adapters, GPU ring
brush expansion is connected; Stage 2 also has
reference-like path/noise profiles, chunked dense raster progress stages,
time-driven foliage, camera-following leaves, kick particles and character
glaze. Ring topology, combined carpet/undergrowth upload, static-floor
near replacement, haze-derived representation cull, painted horizon
underpainting and normal-aware bark shading are connected. Separate mesh
payloads/GPU culling and final native screenshot acceptance remain explicit
follow-ups.

Stage 2 — будущая попытка воспроизвести полную визуальную выразительность
оригинального Oil Paint. Browser target, production packaging и обещание pixel
parity не входят в Stage 1. Согласованный план общего world framework и
последующих content milestones находится в
[Stage 2 world framework plan](../plans/stage-2-world-framework-plan.md).
Верхнеуровневая карта этапов: [roadmap](../plans/roadmap.md).

Активная Autumn definition уже использует reference-scale terrain field
`256/1025` и seeded tree population по reference forest corridor с
near/middle/far tiers, hero oak и entrance gates. Stage 1 authored population
и его baseline остаются отдельным `autumn_stage1()` compatibility slice;
Stage 2 finite leaf/grass/flower underpainting использует
`content_extent=150`; полная camera-driven floor density остаётся следующим
density milestone only for further static-coverage reduction; the current
Stage 2 ring replacement contract is already active.
