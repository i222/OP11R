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

Текущий проект находится на Stage 1: реализован один Autumn world slice с
terrain, path, painterly dabs, shadows, finish pass, physics, камерой и
character bridge.

Stage 2 — будущая попытка воспроизвести полную визуальную выразительность
оригинального Oil Paint. Browser target, production packaging и обещание pixel
parity не входят в Stage 1.
