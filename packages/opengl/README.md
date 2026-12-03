# `cinch/opengl`

Generated directly from Khronos `glcorearb.h` by [`cinch-gfx-gen`](../../tools/gfx-gen/README.md) (pure Rust, wired into `flake.nix` and `devenv.nix`).

## Type-Level DX (Haskell `OpenGL` + `StateVar` Lineage + Cinch Extensions)

| Feature | OpenGL C Pain Point | `cinch/opengl` Solution |
| --- | --- | --- |
| Phantom shader stages | Attaching wrong shader enum / mixing handles | `GlShader r VertexStage`, `GlShader r FragmentStage`, `ShaderStage` typeclass |
| Phantom buffer targets | Binding VBO to EBO slot | `GlBuffer r ArrayBuffer`, `GlBuffer r ElementArrayBuffer`, `BufferTarget` typeclass |
| Typed uniform locations | Uploading `Vec2` to a `Vec4` uniform | `GlUniform F32`, `GlUniform Vec2`, `GlUniform Vec4` |
| Haskell-style `StateVar` | Scattered `glEnable`/`glIsEnabled`/`glClearColor` | `clear-color`, `viewport-var`, `blend-enabled`, `depth-test-enabled` |
| Region-scoped handles | Leaking GL object IDs across context destruction | `Region`-indexed `#[repr(transparent)]` handles (`GlProgram r`, `GlTexture r t`) |
| Direct C ABI bindings | Hand-writing FFI prototypes | 28 `foreign import ccall` functions + 100 enums parsed from `glcorearb.h` |

## Regenerate

Inside `nix develop` or `devenv shell`:

```bash
cinch-gen-opengl
# or directly:
cinch-gfx-gen opengl --gl-header "$CINCH_GL_HEADER" --out packages/opengl
```

Or via Cargo:

```bash
cargo run --manifest-path tools/gfx-gen/Cargo.toml -- opengl --gl-header /usr/include/GL/glcorearb.h --out packages/opengl
```

## Verify & Run Headless (Mesa EGL)

```bash
clang -c packages/opengl/native/egl_headless.c -o /tmp/egl_headless.o
cd packages/opengl/examples
cinch pkg install
cinch run --native-object /tmp/egl_headless.o ./HeadlessClear.cinch
```
