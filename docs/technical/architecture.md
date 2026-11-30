# Архитектура

## Обзор

Приложение — один native desktop binary. `winit` управляет окном и событиями,
`wgpu` — GPU resources и passes, а CPU готовит terrain, world layout,
physics state и character pose.

```text
CLI
  └─ App / winit event loop
      └─ State
          ├─ WorldRuntime (surface, layout, packets, representation LOD, ring state)
          ├─ world definition, seed and frame contracts
          ├─ Rapier physics and movement
          ├─ camera and input replay
          ├─ GLB probe / character adapter
          ├─ wgpu renderers
          └─ egui diagnostics / capture
```

## Жизненный цикл

1. `app_config` читает стартовый clear preset, а
   `WorldDefinition::autumn_stage2` задаёт активную Autumn scene/seed/config.
   `WorldDefinition::autumn_stage1` остаётся явным baseline для replay и
   визуального сравнения.
2. `winit` создаёт native window и surface.
3. `State::new` выбирает adapter, создаёт device/queue и настраивает surface.
4. Создаются camera, depth target, scene target, shadow resources и renderer
   modules.
5. `WorldRuntime::build_with_progress` из world definition chunk-by-chunk
   создаёт `SurfaceField`/dense raster, `WorldLayout`,
   `WorldRenderPacket` со static dab layers, `PhysicsPacket` и
   camera-following `RingSet`/`RepresentationLodFrame`, сообщая owned build
   stages. Tree geometry и tree-dependent placement получают cached
   layouts/tree bases из registry.
6. Из `PhysicsPacket` создаётся Rapier world с terrain, boundary и player
   body; tree colliders и terrain snapshot приходят через packet.
7. `asset_probe` читает GLB metadata; `character_skin` и
   `character_animation` подключаются, если body и clips доступны.
8. `dynamic_dabs` обновляет camera-following leaves и sprint kick particles;
   `update` также передаёт shared time/wind frame в GPU.
9. Запускается event loop; `render` выполняет tree shadow, figure shadow,
   scene, dab, finish и UI passes.

## Границы модулей

### World data

`world`, `world_seed`, `world_config`, `surface_field`, `terrain`,
`terrain_mesh`, `world_slice`, `world_layout`, `world_packets`, `world_runtime`,
`ring_lod`, `representation_lod`, `tree`, `ground`, `dab_layout`, `path_dabs`,
`tree_dabs`, `tree_floor_dabs`, `foliage_dabs`, `flower_dabs` и
`undergrowth_dabs`, `dynamic_dabs` генерируют или описывают детерминированное содержимое
Autumn slice. `terrain.rs` оставлен compatibility alias для
`surface_field.rs`. `world.rs`, `world_seed.rs`, `surface_field.rs` и первый
`world_layout.rs`/`world_packets.rs`/`world_runtime.rs`, pure `ring_lod.rs` и
`representation_lod.rs` уже содержат Stage 2 contracts; `ground_ring.rs`
связывает ring representatives с компактным `RingCellGpu`, а `dab_renderer.rs`
расширяет их в WGSL ring pipeline. Autumn tree population уже содержит seeded
near/middle/far registry с hero/gate landmarks. Tree geometry/dab ranges
сохраняют object identity, а `WorldRenderer` и `DabRenderer` применяют общую
visibility часть representation packet без per-tree draw-call fan-out.
Near/middle/far payloads пока остаются одним object-owned batched buffer
(separate mesh payloads и GPU culling — optional follow-up), а static floor
near replacement уже подключён через `FloorStatic` shader profile поверх
camera-driven carpet/undergrowth ring.

`SurfaceField` содержит Stage 1 legacy и Stage 2 reference-like Autumn analytic
profiles, а `SurfaceRaster` предоставляет согласованные CPU
height/classification buffers. Terrain mesh, Rapier heightfield и GPU terrain
pass используют raster, camera collision также читает raster; текущие
tree/path/foliage/floor placement layers читают raster напрямую. Render field
и player/physics bounds разделены: активный Autumn использует terrain extent
`256`, physics extent `192`, а finite leaf/grass/flower content Stage 2
получает `content_extent=150`; tree registry уже покрывает reference forest
corridor. Полная camera-driven floor density остаётся отдельным slice.
Ring coverage и quality-aware static floor budgets подключены; дальнейшее
удаление finite static coverage остаётся только после native visual/frame-time
comparison.
`representation_lod` обновляет generic camera-driven Near/Middle/Far weights
и hysteresis по стабильным object anchors, не меняя world layout, replay или
physics authority. `WorldRuntime` собирает их в packet-owned dab layers и
отдаёт representation frame render adapters. Foliage dab shader дополнительно
использует smooth distance-based keep/fade, поэтому дальний объект получает
representative coverage вместо мгновенного удаления.
Auxiliary legacy modules сохраняют compatibility alias до отдельного cleanup
slice.

### Physics, movement and camera

`physics` владеет Rapier world и player snapshot. `movement` преобразует input
в направление и heading. `camera`, `camera_collision` и `camera_follow`
управляют orbit/follow режимами; `camera_collision` также сокращает boom
перед near tree colliders, не меняя physics snapshot. `replay` выполняет
deterministic scripted route.

### Character

`asset_probe` проверяет body/clips и распознаёт Git LFS pointer.
`character_skin` выполняет CPU skinning загруженного GLB, а
`character_animation` семплирует Idle/Walk/Run tracks. `character` выбирает
GLB, static mesh или placeholder fallback и добавляет pinned dab.

Rapier остаётся источником world position и velocity; horizontal root motion из
animation clips не применяется второй раз.

### Rendering

`render_frame`, `terrain_renderer`, `ground_renderer`, `world_renderer`, `dab_renderer`,
`sky_renderer`, `shadow_renderer`, `finish_renderer`, `depth` и `scene_target`
владеют соответствующими GPU resources и render passes. WGSL source находится
в `shaders`. `WorldRenderFrame` и camera basis проходят через общий camera
uniform; terrain и dab shaders используют один frame contract, а текущие
Stage 1 values сохраняют прежнюю palette/light baseline. `DabDynamics` передаёт
wind/glaze/phase/amplitude; `ShadowRenderer` держит отдельные tree и figure
depth targets, чтобы character glaze не смешивался с неподвижной картой деревьев.

### UI and capture

`controls_ui` и `debug_icons` строят egui overlay. `capture` выполняет
GPU readback в PNG и сохраняет timestamped runtime report рядом с изображением.

## Поток кадра

```text
input
  → physics / replay
  → character pose and camera
  → WorldRuntime frame/representation LOD/ring update
  → DynamicDabField update
  → shared WorldRenderFrame/camera uniform
  → world and dab buffers
  → tree shadow pass → figure shadow pass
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
- world scene, seed, bounds и spawn принадлежат `WorldDefinition`;
- procedural world и dab layout детерминированы;
- `WorldRuntime` — единственный CPU owner built world snapshot;
- мазки terrain остаются в world space;
- render order, depth testing и shadow resources сохраняют painterly look;
- отсутствие hydrated GLB не ломает запуск: используется диагностируемый
  fallback;
- runtime controls и capture diagnostics должны отражать фактическое состояние
  renderer, а не исторический stage label.
