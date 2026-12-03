# `cinch/webgl`

Type-safe WebGL2 bindings and portable JavaScript host bridge for Cinch programs targeting `wasm32-unknown-unknown`.

## Modules

- `WebGL` — top-level facade re-exporting all submodules.
- `WebGL.Types` — strict value records (`GlColor4`, `GlViewport`, `GlVec2`, `GlVec3`, `GlVec4`).
- `WebGL.Enums` — WebGL2 / OpenGL ES 3.0 constants.
- `WebGL.Handles` — region-scoped phantom handles (`WebGlProgram r`, `WebGlBuffer r tgt`, `WebGlUniform ty`).
- `WebGL.Raw` — `foreign import ccall "cinch_webgl_*"` Wasm host imports.
- `WebGL.Draw` — ergonomic shader compilation, uniform setters, zero-copy `Bytes` VBO uploads, and draw calls.

## JavaScript host bridge

Import [`js/cinch-webgl-bridge.mjs`](js/cinch-webgl-bridge.mjs) in the browser and pass `webglHost.getImports(() => instance.exports.memory)` into `env` when instantiating the compiled `.wasm` module:

```js
import { CinchWebGLHost } from './cinch-webgl-bridge.mjs';

const glHost = new CinchWebGLHost(canvas);
let memory;
const { instance } = await WebAssembly.instantiateStreaming(fetch('/sketch.wasm'), {
  env: { ...glHost.getImports(() => memory) },
});
memory = instance.exports.memory;
instance.exports.sketch_init();
```
