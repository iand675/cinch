# `cinch/opengl`

Generated directly from Khronos `glcorearb.h` by [`tools/gfx-gen/gen_opengl.py`](../../tools/gfx-gen/gen_opengl.py).

## Type-Level DX (Haskell `OpenGL` + `StateVar` Lineage + Cinch Extensions)

| Feature | OpenGL C Pain Point | `cinch/opengl` Solution |
| --- | --- | --- |
| Phantom shader stages | Attaching wrong shader enum / mixing handles | `GlShader r VertexStage`, `GlShader r FragmentStage`, `ShaderStage` typeclass |
| Phantom buffer targets | Binding VBO to EBO slot | `GlBuffer r ArrayBuffer`, `GlBuffer r ElementArrayBuffer`, `BufferTarget` typeclass |
| Typed uniform locations | Uploading `Vec2` to a `Vec4` uniform | `GlUniform F32`, `GlUniform Vec2`, `GlUniform Vec4` |
| Haskell-style `StateVar` | Scattered `glEnable`/`glIsEnabled`/`glClearColor` | `clear-color`, `viewport-var`, `blend-enabled`, `depth-test-enabled` |
| Region-scoped handles | Leaking GL object IDs across context destruction | `Region`-indexed `#[repr(transparent)]` handles (`GlProgram r`, `GlTexture r t`) |
| Direct C ABI bindings | Hand-writing FFI prototypes | 27 `foreign import ccall` functions + 100 enums parsed from `glcorearb.h` |

## Regenerate

```bash
python3 tools/gfx-gen/gen_opengl.py --gl-header /usr/include/GL/glcorearb.h --out packages/opengl
```

## Verify & Run Headless (Mesa EGL)

```bash
clang -c packages/opengl/native/egl_headless.c -o /tmp/egl_headless.o
cinch run --native-object /tmp/egl_headless.o packages/opengl/examples/HeadlessClear.cinch
```
