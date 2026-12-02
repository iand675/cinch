# `cinch/vulkan`

Generated directly from Khronos `vk.xml` by [`cinch-gfx-gen`](../../tools/gfx-gen/README.md) (pure Rust, wired into `flake.nix` and `devenv.nix`).

## Type-Level DX (Haskell `expipiplus1/vulkan` Lineage + Cinch Extensions)

| Feature | Vulkan C Pain Point | `cinch/vulkan` Solution |
| --- | --- | --- |
| Auto-populated `sType` | Forgetting `sType` causes silent UB | `signature Zero a` + generated `Zero` instances fill `sType` from `vk.xml` |
| Checked `pNext` chains | Passing wrong extension struct in `pNext` | `signature Extends base ext` generated from `vk.xml` `structextends` (59 checked pairs) |
| Type-safe bitmasks | Mixing `VkBufferUsageFlags` with `VkImageUsageFlags` | Phantom-tagged `Flags tag` (`flags-or :: Flags tag -> Flags tag -> Flags tag`) |
| Lifetime-scoped handles | Use-after-destroy of `VkBuffer` / `VkDevice` | `Region`-indexed `#[repr(transparent)]` handles (`VkInstance r`, `VkDevice r`, `VkFence r`) |
| Command buffer typestate | Submitting unrecorded command buffers | `VkCommandBuffer r CmdInitial` / `CmdRecording` / `CmdExecutable` |
| Direct C ABI bindings | Manual FFI wrappers | 49 `foreign import ccall` commands generated straight from `vk.xml` |

## Regenerate

Inside `nix develop` or `devenv shell`:

```bash
cinch-gen-vulkan
# or directly:
cinch-gfx-gen vulkan --vk-xml "$CINCH_VK_XML" --out packages/vulkan
```

Or via Cargo:

```bash
cargo run --manifest-path tools/gfx-gen/Cargo.toml -- vulkan --vk-xml /usr/share/vulkan/registry/vk.xml --out packages/vulkan
```

## Verify & Run (Hardware GPU or Mesa Lavapipe)

```bash
cd packages/vulkan/examples
cinch pkg install
cinch run ./LavapipeProbe.cinch
```
