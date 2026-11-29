# Assets и provenance

## Runtime assets

Единственные обязательные внешние runtime-файлы — character GLB:

- `assets/figure/starter-man.glb` — body mesh, skin и skeleton;
- `assets/figure/starter-man-clips.glb` — Idle/Walk/Run animation clips.

Оба файла отслеживаются через Git LFS. В обычном GitHub checkout без
установленного LFS вместо бинарного содержимого можно получить pointer.

Приложение проверяет наличие и формат файлов до загрузки character adapter.
Если asset отсутствует, повреждён или не содержит ожидаемые skin/animation
данные, runtime показывает status и использует placeholder/static fallback,
когда это возможно.

## Процедурные данные

Внешние текстуры мира не нужны. Во время запуска генерируются:

- terrain heightfield и path;
- tree, foliage, flower и undergrowth layout;
- painterly dab batches;
- brush atlas и его channels;
- sky;
- depth и shadow targets.

Такая схема сохраняет кодогенерируемый характер оригинального Oil Paint и
уменьшает объём runtime-пакета.

## Asset overrides

Для экспериментов с другими файлами:

```sh
cargo run --release -- \
  --body-asset /path/to/body.glb \
  --clips-asset /path/to/clips.glb
```

`--asset <path>` является сокращённым override для clips asset. Без override
поиск начинается с `assets/figure/`.

## Attribution

Character assets происходят из проекта
[Oil Paint](https://patch.gg/blendi/oil-paint):

- Patch's starter man — MakeHuman, CC0 1.0;
- animation clips — Quaternius Universal Animation Library, CC0;
- исходный код reference project — MIT.

Код этого репозитория также распространяется по [MIT License](../../LICENSE).
Asset provenance нельзя трактовать как передачу copyright на исходный
reference project; перед публикацией нужно сохранить эти notices рядом с
GLB-файлами.

## Правила для новых assets

- добавлять только файлы с понятным источником и лицензией;
- фиксировать источник и attribution в этом документе;
- не коммитить секреты, приватные модели или локальные export caches;
- не заменять GLB pointer случайным бинарным файлом без обновления provenance;
- для крупных бинарных файлов использовать Git LFS и проверить clone/pull
  сценарий на чистом checkout.
