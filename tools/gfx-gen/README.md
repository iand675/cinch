# `cinch-gfx-gen` (`tools/gfx-gen/`)

Pure-Rust, zero-external-dependency Khronos registry -> Cinch package
generators for [`packages/vulkan/`](../../packages/vulkan/README.md) (`cinch/vulkan`)
and [`packages/opengl/`](../../packages/opengl/README.md) (`cinch/opengl`).

Wired directly into both [`flake.nix`](../../flake.nix) and [`devenv.nix`](../../devenv.nix)
so entering the Nix dev shell provides `cinch-gfx-gen`, the Khronos `vk.xml`
and `glcorearb.h` headers (`$CINCH_VK_XML`, `$CINCH_GL_HEADER`), and the
one-command wrappers `cinch-gen-vulkan`, `cinch-gen-opengl`, and `cinch-gen-gfx`.

## Architecture

- `Cargo.toml` — standalone zero-dependency Rust crate (`cinch-gfx-gen`)
- `src/xml.rs` — zero-dependency XML tree parser for Khronos `vk.xml`
- `src/vulkan.rs` — `vk.xml` -> `packages/vulkan/` (`Zero` auto-`sType` structs, 59 `Extends` `pNext` proofs, phantom bitmask `Flags`, `Region`-indexed handles, `Vulkan.Raw`, `Vulkan.Scoped`)
- `src/opengl.rs` — `glcorearb.h` -> `packages/opengl/` (phantom `ShaderStage`/`BufferTarget`/`TextureTarget`/`GlUniform`, Haskell `StateVar`-style state variables, `OpenGL.Raw`, headless EGL helper)
- `src/main.rs` — CLI (`vulkan`, `opengl`, `all`) with `$CINCH_VK_XML` / `$CINCH_GL_HEADER` defaults

## Usage via Nix Shell (`nix develop` / `devenv shell`)

```bash
# Regenerate both packages from the Nix-pinned Khronos registries:
cinch-gen-gfx

# Or individually:
cinch-gen-vulkan
cinch-gen-opengl

# Or invoke via nix run without entering a shell:
nix run .#cinch-gfx-gen -- all
```

## Usage via Cargo (without Nix)

```bash
cargo run --manifest-path tools/gfx-gen/Cargo.toml -- all \
  --vk-xml /usr/share/vulkan/registry/vk.xml \
  --gl-header /usr/include/GL/glcorearb.h \
  --out-root packages

cargo test --manifest-path tools/gfx-gen/Cargo.toml
```
