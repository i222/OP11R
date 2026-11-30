# Rendering и engine

## GPU backend

Рендерер построен поверх `wgpu` и WGSL. На macOS основной backend — Metal.
Оконный surface, device, queue и surface format создаются в `main.rs`, а
конкретные pipelines принадлежат renderer-модулям.

Ключевые ресурсы:

- camera uniform buffer;
- depth texture;
- offscreen scene color/depth target;
- static shadow depth texture;
- generated brush atlas;
- terrain и world instance buffers;
- egui render resources.

## Render pipeline

Текущий кадр проходит через следующие этапы:

1. static shadow pass для world geometry;
2. sky/horizon и terrain underpainting;
3. ground, tree, foliage, path и character geometry;
4. instanced painterly dab batches;
5. raw scene target или fullscreen finish pass;
6. egui diagnostics;
7. surface presentation.

Finish pass может реконструировать debug depth/world-position view. Переключение
raw/finish и depth debug доступно во время запуска.

## Dab model

`Dab` хранит world-space position, направление, размер, primary/secondary
цвета, seed, brush cell, normal и height. `dab_renderer` передаёт batches как
instance buffer и использует generated brush sheet из нескольких каналов:

- RGB — цвет;
- height — impasto/рельеф;
- coverage — видимость мазка;
- streak — вторичный цветовой канал.

`dab.wgsl` квантизирует atlas cell перед выборкой, использует coverage для
мягкого alpha edge, streak для смешивания secondary color и height для
направленного raking/impasto highlight. Это остаётся instanced quad pipeline:
новые dabs не создаются при zoom, меняются только shader-owned size/alive
значения. Тот же shader применяет world-space aerial perspective: цвет мазка
плавно смешивается с autumn air colour по расстоянию, а core dabs остаются
живыми до этого смешивания.

Finite floor layers используют отдельный `FloorStatic` LOD profile: на
`4–14 м` они плавно уступают near coverage camera-driven carpet/undergrowth
ring, а за пределами перехода остаются world-pinned compatibility
underpainting. Ring pipeline получает compact cell inputs и вычисляет brush
direction/size/palette в WGSL.

Surface-laid dabs используют terrain normal и остаются закреплены в world
coordinates. Tree, foliage и character dabs могут использовать другие
ориентации, но не должны менять world anchor только из-за orbit камеры.

## Terrain и world

Terrain генерируется CPU и используется одновременно для:

- видимой heightfield-поверхности;
- path и world placement;
- ground dabs;
- Rapier terrain collider;
- camera/physics ground queries.

Autumn world состоит из path, trees, tree floor, foliage, flowers и
undergrowth. Layout зависит от детерминированных параметров
`world_config`; renderer не должен создавать независимую геометрию, которая
расходится с physics representation.

Forest tree detail выбирается при deterministic population, а не при каждом
кадре: Near сохраняет limbs, Middle использует уменьшенный trunk, Far —
3-ring/5-side trunk. Stage 2 foliage не рисуется polygonal crown mesh:
несколько крупных lobes и dark-core dabs принадлежат tree dab layer и остаются
anchored; обычные leaf dabs имеют camera-distance keep/size fade. Это
отличается от camera-following ground ring, который выбирает representatives
по `CellId`. Stage 2 camera projection использует far plane `1200 м`, а
terrain, tree geometry и dab layers читают общий `haze/haze_sun/focus` contract
из camera uniform; дальние деревья не должны обрезаться на старой границе
`100 м`. Haze остаётся scene-owned опцией в `WorldConfig`: Autumn включает
её с tuned density/start distance, а Night может передать `HazeSettings::NONE`
без отдельной ветки в renderer.

`sky.wgsl` добавляет bounded painterly horizon/forest underpainting поверх
градиента, чтобы дальний лес переходил в воздух, а небо не выглядело
обрезанным. `grid.wgsl` получает face normals от tree geometry и применяет
normal-aware bark lighting/grain перед тем же haze contract; character/debug
vertices используют нейтральный up-normal.

## Shadows

`shadow_renderer` создаёт orthographic depth target и bind groups для
receiver pipelines. `world_renderer` рендерит world geometry в shadow pass,
а terrain и dab shaders используют shadow resources при основном проходе.

При изменении shadow path нужно проверять одновременно:

- отсутствие z-fighting и acne;
- корректное направление shadow;
- стабильность shadow при движении камеры;
- влияние shadow на terrain, dabs и character representation.

## Resize и форматы

Surface format и viewport выводятся в runtime diagnostics. При resize должны
обновляться:

- surface configuration;
- camera aspect/projection;
- scene target;
- depth target;
- screenshot readback dimensions;
- egui screen descriptor.

Нельзя фиксировать формат в shader или считать, что surface всегда RGBA:
capture код отдельно обрабатывает BGRA readback.
