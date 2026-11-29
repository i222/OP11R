# Runtime assets

Character assets are used by the native Rust character probe and skinning
bridge:

- `figure/starter-man.glb` — body mesh, skin and skeleton;
- `figure/starter-man-clips.glb` — Idle, Walk and Run animation clips.

Both files are tracked with Git LFS. After cloning:

```sh
git lfs install
git lfs pull
```

Check that the files are hydrated binaries:

```sh
file assets/figure/starter-man.glb assets/figure/starter-man-clips.glb
```

The application can run with a placeholder/static character when the GLB files
are unavailable. To test different files:

```sh
cargo run --release -- \
  --body-asset /path/to/body.glb \
  --clips-asset /path/to/clips.glb
```

## Attribution

The character assets originate from
[Oil Paint](https://patch.gg/blendi/oil-paint):

- Patch's starter man — MakeHuman, CC0 1.0;
- animation clips — Quaternius Universal Animation Library, CC0;
- reference project code — MIT.

The asset licenses and the repository code license are separate. Keep this
notice with the files when redistributing the project.
