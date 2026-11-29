# Архитектура

## Обзор

Приложение — один native desktop binary. `winit` управляет окном и событиями,
`wgpu` — GPU resources и passes, а CPU готовит terrain, world layout,
physics state и character pose.

```text
CLI
  └─ App / winit event loop
      └─ State
          ├─ world data and terrain
          ├─ Rapier physics and movement
          ├─ camera and input replay
          ├─ GLB probe / character adapter
          ├─ wgpu renderers
          └─ egui diagnostics / capture
```

## Жизненный цикл

1. `app_config` читает стартовый clear preset.
2. `winit` создаёт native window и surface.
3. `State::new` выбирает adapter, создаёт device/queue и настраивает surface.
4. Создаются camera, depth target, scene target, shadow resources и renderer
   modules.
5. Генерируются terrain, path, trees, foliage и dab batches.
6. Создаётся Rapier world с terrain, boundary, tree colliders и player body.
7. `asset_probe` читает GLB metadata; `character_skin` и
   `character_animation` подключаются, если body и clips доступны.
8. Запускается event loop; `update` обновляет physics, replay, camera и
   runtime diagnostics, затем `render` выполняет GPU passes.

## Границы модулей

### World data

`world_config`, `terrain`, `terrain_mesh`, `world_slice`, `tree`, `ground`,
`dab_layout`, `path_dabs`, `tree_dabs`, `tree_floor_dabs`, `foliage_dabs`,
`flower_dabs` и `undergrowth_dabs` генерируют детерминированное содержимое
Autumn slice.

### Physics, movement and camera

`physics` владеет Rapier world и player snapshot. `movement` преобразует input
в направление и heading. `camera`, `camera_collision` и `camera_follow`
управляют orbit/follow режимами. `replay` выполняет deterministic scripted
route.

### Character

`asset_probe` проверяет body/clips и распознаёт Git LFS pointer.
`character_skin` выполняет CPU skinning загруженного GLB, а
`character_animation` семплирует Idle/Walk/Run tracks. `character` выбирает
GLB, static mesh или placeholder fallback и добавляет pinned dab.

Rapier остаётся источником world position и velocity; horizontal root motion из
animation clips не применяется второй раз.

### Rendering

`terrain_renderer`, `ground_renderer`, `world_renderer`, `dab_renderer`,
`sky_renderer`, `shadow_renderer`, `finish_renderer`, `depth` и `scene_target`
владеют соответствующими GPU resources и render passes. WGSL source находится
в `shaders/`.

### UI and capture

`controls_ui` и `debug_icons` строят egui overlay. `capture` выполняет
GPU readback в PNG и сохраняет timestamped runtime report рядом с изображением.

## Поток кадра

```text
input
  → physics / replay
  → character pose and camera
  → world and dab buffers
  → static shadow pass
  → scene color/depth pass
  → finish pass
  → egui diagnostics
  → surface
```

Resize пересоздаёт или изменяет surface-dependent resources и обновляет camera
projection. World anchors и terrain coordinates не должны зависеть от размера
окна.

## Архитектурные инварианты

- один источник истины для player transform — physics snapshot;
- procedural world и dab layout детерминированы;
- мазки terrain остаются в world space;
- render order, depth testing и shadow resources сохраняют painterly look;
- отсутствие hydrated GLB не ломает запуск: используется диагностируемый
  fallback;
- runtime controls и capture diagnostics должны отражать фактическое состояние
  renderer, а не исторический stage label.
