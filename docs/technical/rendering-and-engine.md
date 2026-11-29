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
2. sky и terrain underpainting;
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
