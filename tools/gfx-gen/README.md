# Khronos Graphics Package Generators (`tools/gfx-gen/`)

Schema-driven Cinch package generators that ingest official Khronos registry
specifications and emit installable schema-2 Cinch packages (`packages/vulkan/`
and `packages/opengl/`).

## Design lineage

Both generators adapt the best type-level ergonomic ideas from the Haskell
graphics ecosystem (`expipiplus1/vulkan` and `OpenGL` / `OpenGLRaw` / `StateVar`)
and pair them with Cinch's native `Region` lifetimes, `#[capability]` tokens,
`#[repr(C)]` / `#[repr(transparent)]`, and `signature` typeclasses:

| Generator | Spec Input | Output Package | Highlights |
| --- | --- | --- | --- |
| [`gen_vulkan.py`](gen_vulkan.py) | `/usr/share/vulkan/registry/vk.xml` | [`packages/vulkan/`](../../packages/vulkan/README.md) (`cinch/vulkan`) | Auto-populated `sType` via `Zero`, compile-time `pNext` chain verification (`Extends` from `vk.xml` `structextends`), phantom-tagged bitmask `Flags tag`, `Region`-indexed handles, 49 raw `libvulkan` FFI commands, runnable Mesa Lavapipe probe |
| [`gen_opengl.py`](gen_opengl.py) | `/usr/include/GL/glcorearb.h` | [`packages/opengl/`](../../packages/opengl/README.md) (`cinch/opengl`) | Phantom shader stages (`ShaderStage`), buffer targets (`BufferTarget`), texture targets (`TextureTarget`), typed `GlUniform ty`, Haskell-style `StateVar` (`clear-color`, `viewport-var`, `blend-enabled`), 100 core enums + 27 `libGL` commands, runnable Mesa EGL offscreen clear |

## Regenerate both packages

```bash
python3 tools/gfx-gen/gen_vulkan.py --vk-xml /usr/share/vulkan/registry/vk.xml --out packages/vulkan
python3 tools/gfx-gen/gen_opengl.py --gl-header /usr/include/GL/glcorearb.h --out packages/opengl
```
