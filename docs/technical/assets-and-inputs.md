# Assets and provenance

## Runtime assets

The only required external runtime files are the character GLBs:

- `assets/figure/starter-man.glb` — body mesh, skin, skeleton, and the mesh and
  material names the painter groups by (suit, skin, shoes, hair, eyes);
- `assets/figure/starter-man-clips.glb` — the 33 animation clips for the
  reference state modes (move, start, stop, turn, jump, air, land and idle).

Both files are tracked with Git LFS. A checkout without hydrated LFS content
may contain a text pointer. The application reports the status and uses a
placeholder/static fallback when the character cannot be loaded.

## Procedural data

The world has no required external environment textures. Startup generates the
terrain heightfield, path, object layout, painterly dab layers, brush atlas,
sky, depth target, and shadow targets from deterministic CPU inputs.

## Asset overrides

Use repository-relative or user-supplied paths when experimenting with GLBs:

```sh
cargo run --release --   --body-asset path/to/body.glb   --clips-asset path/to/clips.glb
```

`--asset path/to/clips.glb` is a shorthand clips override. The default search
location is `assets/figure/`.

## Attribution

The character assets are separately attributed:

- Patch's starter man — MakeHuman, CC0 1.0;
- animation clips — Quaternius Universal Animation Library, CC0;
- reference project inspiration — [Oil Paint](https://patch.gg/blendi/oil-paint).

Source code is distributed under the [MIT License](../../LICENSE). See
[`assets/README.md`](../../assets/README.md) for the repository-level notices.

## Rules for new assets

- record source and license information in this document and `assets/README.md`;
- keep large binaries in Git LFS;
- do not commit secrets, private models, export caches, or machine data;
- do not replace an LFS pointer with an unrelated binary without updating provenance.
