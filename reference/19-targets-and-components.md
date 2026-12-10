# Target profiles, platform proofs, SIMD, and Wasm

Cross-compiling often breaks when a compiler checks types against the host machine and waits until codegen or runtime to fail on target mismatches. Cinch treats the target profile as a typechecking input before emitting IR: word widths (`Usize`/`Isize`), conditional `#[when(...)]` declarations, `prim` capability guards, and platform obligations all validate against the selected `--target`. Every build records its target profile in `build/<entry>.manifest.json`.

# Target profiles and artifact shapes

| Field | Role |
| --- | --- |
| `triple` | Target triple governing `Usize`/`Isize` widths, Step-1 `meta/target` fields, `prim` conditions, and package manifest rules. |
| `word_size` | Pointer and machine-word width in bits (`32` or `64`). |
| `endian` | Byte order (`little` or `big`). |
| `vector_shape` | Admitted SIMD vector shape (for example `fixed(8)`). |
| `features`, `required` | Capabilities supplied by the target profile, and capabilities the deployment environment must satisfy. |
| `allow_eval` | Whether runtime `eval` of a typed quotation is permitted. |
| `artifact` | Output shape: `native`, `core-wasm`, `browser`, `wasi-component`, or `wasi-0.2-compat`. |
| `fuel`, `measure` | Specialization driving bounds. |

Every build records both its `target` profile and its `wasm` lowering summary in `build/<entry>.manifest.json`:

```json
{
  "target": {
    "admission": "the deployment contract must satisfy the recorded feature assumptions",
    "conditions": [],
    "endian": "little",
    "features": ["u32/wrapping-add"],
    "profile": "native64",
    "vector_shape": "fixed(8)",
    "word_size": 64
  },
  "wasm": {
    "adapters": [],
    "artifact": "native",
    "available": ["u32/wrapping-add"],
    "canonical_abi": "none",
    "lowerings": ["tasks:os-thread"],
    "required": [],
    "selected": {"features": ["u32/wrapping-add"], "profile": "native64"}
  }
}
```

Compile a minimal program to inspect the manifest for any target profile:

<!-- cinch:run exit=0 -->
```cinch
main: Int
main = 0
```

# Target triples and cross-compilation

Pass `--target <triple>` to `check`, `emit-ir`, `emit-object`, `build`, or `run` to select any of the 38 supported target triples (36 OS and architecture targets plus `wasm32-unknown-unknown` and `wasm64-unknown-unknown`).

Both the Rust seed (`seed/`) and the self-hosted compiler (`compiler/`) support `check`, `emit-ir`, and `emit-object` across all 38 triples from any host. Type widths, `#[when(...)]` branch selection over Step-1 `meta/target`, and the emitted LLVM `target triple` and `target datalayout` derive exclusively from `--target`. Conditional `#[when(...)]` attributes filter declarations during Step 1 using `meta/target` fields (`target/os`, `target/arch`, `target/word_size`, `target/features`), whereas `when Available <Cap>` clauses select hardware-specific bodies inside `prim` blocks.

## Platform compatibility matrix

| Triple | Word / Endian | Codegen & `.o` | `prim/sys` (FS/PID) | `prim/sys/io` (Net/Poll) | Runtime `sys/` | Live execution |
| --- | --- | --- | --- | --- | --- | --- |
| **macOS (Darwin)** | | | | | | |
| `aarch64-apple-darwin` | 64 / LE | Seed + Stage 3 | `prim/sys/darwin` (`libSystem`, `__error`) | `prim/sys/darwin` (`kqueue`) | `darwin.rs` | Verified (host native) |
| `x86_64-apple-darwin` | 64 / LE | Seed + Stage 3 | `prim/sys/darwin` (`libSystem`, `__error`) | `prim/sys/darwin` (`kqueue`) | `darwin.rs` | Not yet run (Rosetta 2 / Intel) |
| **Linux (13 architectures)** | | | | | | |
| `x86_64-unknown-linux-gnu` | 64 / LE | Seed + Stage 3 | `prim/sys/linux` (inline asm) | `prim/sys/linux` (`io_uring`/`epoll`) | `linux.rs` | Verified (`qemu-user` / VM) |
| `aarch64-unknown-linux-gnu` | 64 / LE | Seed + Stage 3 | `prim/sys/linux` (inline asm) | `prim/sys/linux` (`io_uring`/`epoll`) | `linux.rs` | Verified (HVF VM) |
| `riscv64-unknown-linux-gnu` | 64 / LE | Seed + Stage 3 | `prim/sys/linux` (inline asm) | `prim/sys/linux` (`io_uring`/`epoll`) | `linux.rs` | Verified (`qemu-user`) |
| `powerpc64le-unknown-linux-gnu` | 64 / LE | Seed + Stage 3 | `prim/sys/linux` (inline asm) | `prim/sys/linux` (`io_uring`/`epoll`) | `linux.rs` | Verified (`qemu-user`) |
| `s390x-unknown-linux-gnu` | 64 / BE | Seed + Stage 3 | `prim/sys/linux` (inline asm) | `prim/sys/linux` (`io_uring`/`epoll`) | `linux.rs` | Verified (`qemu-user`, big-endian) |
| `i686-unknown-linux-gnu` | 32 / LE | Seed + Stage 3 | `prim/sys/linux` (inline asm) | `prim/sys/linux` (`io_uring`/`epoll`) | `linux.rs` | Not yet run (`qemu-user`) |
| `armv6-unknown-linux-gnueabihf` | 32 / LE | Seed + Stage 3 | `prim/sys/linux` (inline asm) | `prim/sys/linux` (`io_uring`/`epoll`) | `linux.rs` | Not yet run (`qemu-user`) |
| `powerpc64-unknown-linux-gnu` | 64 / BE | Seed + Stage 3 | `prim/sys/linux` (inline asm) | `prim/sys/linux` (`io_uring`/`epoll`) | `linux.rs` | Not yet run (`qemu-user`) |
| `mips-unknown-linux-gnu` | 32 / BE | Seed + Stage 3 | `prim/sys/linux` (inline asm) | `prim/sys/linux` (`io_uring`/`epoll`) | `linux.rs` | Not yet run (`qemu-user`) |
| `mipsel-unknown-linux-gnu` | 32 / LE | Seed + Stage 3 | `prim/sys/linux` (inline asm) | `prim/sys/linux` (`io_uring`/`epoll`) | `linux.rs` | Not yet run (`qemu-user`) |
| `mips64-unknown-linux-gnuabi64` | 64 / BE | Seed + Stage 3 | `prim/sys/linux` (inline asm) | `prim/sys/linux` (`io_uring`/`epoll`) | `linux.rs` | Not yet run (`qemu-user`) |
| `mips64el-unknown-linux-gnuabi64` | 64 / LE | Seed + Stage 3 | `prim/sys/linux` (inline asm) | `prim/sys/linux` (`io_uring`/`epoll`) | `linux.rs` | Not yet run (`qemu-user`) |
| `loongarch64-unknown-linux-gnu` | 64 / LE | Seed + Stage 3 | `prim/sys/linux` (inline asm) | `prim/sys/linux` (`io_uring`/`epoll`) | `linux.rs` | Not yet run (`qemu-user`) |
| **FreeBSD & DragonFlyBSD** | | | | | | |
| `aarch64-unknown-freebsd` | 64 / LE | Seed + Stage 3 | `prim/sys/bsd` (direct `svc #0`) | `prim/sys/posix` (`kqueue`) | `unix_libc.rs` | Verified (HVF VM, FreeBSD 14.5) |
| `x86_64-unknown-freebsd` | 64 / LE | Seed + Stage 3 | `prim/sys/bsd` (direct `syscall`) | `prim/sys/posix` (`kqueue`) | `unix_libc.rs` | Not yet run (QEMU cloud-init) |
| `i386-unknown-freebsd` | 32 / LE | Seed + Stage 3 | `prim/sys/bsd` (direct `int 0x80`) | `prim/sys/posix` (`kqueue`) | `unix_libc.rs` | Not yet run (QEMU) |
| `armv7-unknown-freebsd-eabihf` | 32 / LE | Seed + Stage 3 | `prim/sys/bsd` (direct `svc #0`) | `prim/sys/posix` (`kqueue`) | `unix_libc.rs` | Not yet run (QEMU) |
| `x86_64-unknown-dragonfly` | 64 / LE | Seed + Stage 3 | `prim/sys/bsd` (direct `syscall`) | `prim/sys/posix` (`kqueue`) | `unix_libc.rs` | Not yet run (QEMU ISO) |
| **OpenBSD** | | | | | | |
| `x86_64-unknown-openbsd` | 64 / LE | Seed + Stage 3 | `prim/sys/posix` (`libc`/`__errno`, `pinsyscalls`) | `prim/sys/posix` (`kqueue`) | `unix_libc.rs` | Not yet run (QEMU ISO) |
| `aarch64-unknown-openbsd` | 64 / LE | Seed + Stage 3 | `prim/sys/posix` (`libc`/`__errno`, `pinsyscalls`) | `prim/sys/posix` (`kqueue`) | `unix_libc.rs` | Not yet run (HVF VM ISO) |
| `i386-unknown-openbsd` | 32 / LE | Seed + Stage 3 | `prim/sys/posix` (`libc`/`__errno`, `pinsyscalls`) | `prim/sys/posix` (`kqueue`) | `unix_libc.rs` | Not yet run (QEMU ISO) |
| `armv7-unknown-openbsd-eabihf` | 32 / LE | Seed + Stage 3 | `prim/sys/posix` (`libc`/`__errno`, `pinsyscalls`) | `prim/sys/posix` (`kqueue`) | `unix_libc.rs` | Not yet run (QEMU) |
| `powerpc64-unknown-openbsd` | 64 / BE | Seed + Stage 3 | `prim/sys/posix` (`libc`/`__errno`, `pinsyscalls`) | `prim/sys/posix` (`kqueue`) | `unix_libc.rs` | Not yet run (QEMU) |
| `riscv64-unknown-openbsd` | 64 / LE | Seed + Stage 3 | `prim/sys/posix` (`libc`/`__errno`, `pinsyscalls`) | `prim/sys/posix` (`kqueue`) | `unix_libc.rs` | Not yet run (QEMU) |
| **NetBSD** | | | | | | |
| `x86_64-unknown-netbsd` | 64 / LE | Seed + Stage 3 | `prim/sys/bsd` (direct `syscall`) | `prim/sys/posix` (`kqueue`) | `unix_libc.rs` | Not yet run (QEMU) |
| `aarch64-unknown-netbsd` | 64 / LE | Seed + Stage 3 | `prim/sys/bsd` (direct `svc #0`) | `prim/sys/posix` (`kqueue`) | `unix_libc.rs` | Not yet run (HVF VM) |
| `i386-unknown-netbsd` | 32 / LE | Seed + Stage 3 | `prim/sys/bsd` (direct `int 0x80`) | `prim/sys/posix` (`kqueue`) | `unix_libc.rs` | Not yet run (QEMU) |
| `armv7-unknown-netbsd-eabihf` | 32 / LE | Seed + Stage 3 | `prim/sys/bsd` (direct `svc #0`) | `prim/sys/posix` (`kqueue`) | `unix_libc.rs` | Not yet run (QEMU) |
| **illumos & Solaris** | | | | | | |
| `x86_64-unknown-illumos` | 64 / LE | Seed + Stage 3 | `prim/sys/posix` (`___errno`) | `prim/sys/posix` | `unix_libc.rs` | Not yet run (OmniOS cloud-init) |
| `x86_64-pc-solaris` | 64 / LE | Seed + Stage 3 | `prim/sys/posix` (`___errno`) | `prim/sys/posix` | `unix_libc.rs` | Not yet run (manual Oracle ISO) |
| **Windows (MSVC / UCRT)** | | | | | | |
| `x86_64-pc-windows-msvc` | 64 / LE | Seed + Stage 3 | `prim/sys/windows` (UCRT) | `prim/sys/portable` (Winsock2 TODO) | `windows.rs` (FS/mem/TLS; `tcp_*` `-ENOSYS`) | Not yet run (manual ISO / Wine) |
| `aarch64-pc-windows-msvc` | 64 / LE | Seed + Stage 3 | `prim/sys/windows` (UCRT) | `prim/sys/portable` (Winsock2 TODO) | `windows.rs` (FS/mem/TLS; `tcp_*` `-ENOSYS`) | Not yet run (HVF VM + manual ISO) |
| `i686-pc-windows-msvc` | 32 / LE | Seed + Stage 3 | `prim/sys/windows` (UCRT) | `prim/sys/portable` (Winsock2 TODO) | `windows.rs` (FS/mem/TLS; `tcp_*` `-ENOSYS`) | Not yet run (WoW64 / Wine) |
| **AIX** | | | | | | |
| `powerpc64-ibm-aix` | 64 / BE | Seed + Stage 3 | `prim/sys/posix` (`_Errno`) | `prim/sys/posix` | `unix_libc.rs` | Not yet run (IBM PowerVS / hardware only) |
| **WebAssembly** | | | | | | |
| `wasm32-unknown-unknown` | 32 / LE | Seed + Stage 3 | `prim/sys/portable` | `prim/sys/portable` | `wasm.rs` | Verified (Node.js via `cinch run`) |
| `wasm64-unknown-unknown` | 64 / LE | Seed + Stage 3 | `prim/sys/portable` | `prim/sys/portable` | `wasm.rs` | Not yet run (Node.js / `wasm-ld -mwasm64`; Rust Tier 3 `-Z build-std`) |

### Current gaps and follow-ups

- **Windows networking and linking:** `prim/sys/windows` covers UCRT file and PID syscalls and `seed/runtime/src/sys/windows.rs` covers filesystem, memory, TLS, and dynamic loading. `prim/sys/io/windows` (Winsock2 / `WSAPoll`), runtime `tcp_*` sockets (`-ENOSYS`), and Windows `import_libs`/`dll_dirs` in native link plans remain to be implemented.
- **`wasm64` runtime archive:** Codegen, `.o` assembly, `wasm-ld -mwasm64` wiring, and 64-bit `Usize`/pointers work for `wasm64-unknown-unknown`; building `libcinchruntime.a` requires a Rust nightly `-Z build-std` archive passed via `--runtime-archive`.
- **OpenBSD `pinsyscalls(2)`:** FreeBSD, NetBSD, and DragonFlyBSD use direct inline-assembly syscalls (`prim/sys/bsd`), whereas OpenBSD routes through `libc` (`prim/sys/posix`) because OpenBSD 7.5+ terminates processes issuing raw syscall instructions outside `libc.so`.
- **Live execution coverage:** Eight targets (`darwin-arm64`, `freebsd-arm64`, five Linux architectures, and `wasm32-unknown-unknown`) run end-to-end today. Virtualization recipes for the remaining OS and architecture targets live in [`tooling/vm/`](../tooling/vm/README.md).

Because the target profile governs typechecking, width-dependent errors fire before code generation. Under `--target wasm32-unknown-unknown`, `Usize` is 32 bits wide, so a 64-bit literal fails `check`:

```text
$ cinch check --target wasm32-unknown-unknown main.cinch
cinch: 3:7: integer literal 4294967296 is out of range for Usize (in main.cinch)
```

## Linking cross-compiled binaries and Wasm modules

- **Foreign native targets:** `cinch build` requires a prebuilt `libcinchruntime.a` for the target architecture via `--runtime-archive <path>`. The driver verifies the archive architecture before linking.
- **Freestanding WebAssembly (`wasm32-unknown-unknown`):** Because the runtime crate compiles directly with Cargo, `--runtime-archive` is unnecessary. The driver assembles LLVM IR with `clang -c` and links against the runtime archive with `wasm-ld --no-entry --export-all`.

Building `wasm32-unknown-unknown` requires `clang` 19+ (`CINCH_CLANG`) and `wasm-ld` (`CINCH_WASM_LD`):

```sh
CINCH_WASM_LD="$(nix-shell -p llvmPackages.bintools --run 'which wasm-ld')" \
  cinch build --target wasm32-unknown-unknown main.cinch -o prog.wasm
```

## Running target artifacts

`cinch run` executes targets the host can run:

- **Host native target:** executes the linked binary directly.
- **`wasm32-unknown-unknown`:** invokes Node.js (`CINCH_NODE`) to run the exported `main` and return its exit code; passing program arguments to `cinch run --target wasm32-unknown-unknown` is refused because freestanding Wasm has no command line.
- **Other foreign native targets:** refused because the host cannot execute foreign machine code.

## Cross-compiling the self-hosted `cinch` compiler

`tooling/cross-build.sh` cross-compiles the self-hosted `cinch` compiler binary (`compiler/`, `base.o`, `base.cpk`, and `libcinchruntime.a`) for any native triple in the matrix:

```sh
# 1. Emit native target .o bundle + base.o/base.cpk on host (no target linker required):
tooling/cross-build.sh --target aarch64-unknown-freebsd --skip-link

# 2. Cross-compile objects on host, link inside a QEMU guest VM, and live smoke-test:
tooling/cross-build.sh --target x86_64-unknown-linux-gnu --vm linux-arm64

# 3. Link directly on host with a cross-linker/sysroot + prebuilt libcinchruntime.a:
CINCH_CLANG=clang tooling/cross-build.sh --target aarch64-unknown-linux-gnu \
  --runtime-archive /path/to/libcinchruntime.a \
  --link-arg --sysroot=/path/to/sysroot
```

Under the hood, `tooling/module-build.sh --target <triple>` synthesizes `cinch/host` (`host-triple`, `host-os`, `host-arch`, `host-libc`) for `<triple>`, compiles the compiler modules and `main` into target `.o` files in parallel, writes `build/cross/<triple>/link-objects.json`, and builds `libcinchruntime.a` via `cargo rustc`. Package `.cinchpkg` manifests can also omit redundant `"name"` fields when module paths match their relative filenames and attach target conditions per entry.

# Platform proof obligations and trust boundary

If an artifact requires a capability that the selected target profile omits, admission refuses it before emitting output:

```text
cinch: missing required capability: <name>
```

Capability requirements originate from the profile's `required` list, target-guarded `#[rewrite(target = ...)]` rules, and component adapters (such as `wasm.component-model`).

Inside a `prim` body, `when Available <Cap>` must name a declared capability `signature`:

```text
cinch: 6:12: unknown capability `U32`: a `when` condition names a `signature` of the target profile's capability evidence (platform proofs and SIMD specification section 3)
```

Every build manifest also records which invariants the compiler proved and which components remain in the trusted computing base:

```json
{
  "checked": [
    "core structure and scoping",
    "usage of %1/%aff parameters",
    "memo and demand sharing",
    "decision-point weights",
    "contract identity"
  ],
  "trusted": ["LLVM code generation", "the runtime and its instruction model"]
}
```

# SIMD, runtime CPU ISA detection, and multi-versioning

Portable binaries should use the fastest SIMD and cryptographic instructions on whichever CPU runs them, without risking `SIGILL` crashes on older hardware. Cinch achieves this through runtime CPU feature probing paired with verified Core multi-versioning.

## Canonical 23-bit ISA capability registry

`seed/src/isa.rs`, `seed/runtime/src/cpu_features.rs`, and `compiler/cinch/target.cinch` share a 23-bit ISA capability bitmask:

| Architecture | Capability names (`when Available <Name>`) | Hardware probe (`cinch_cpu_features()`) |
| --- | --- | --- |
| **ARM64 (`aarch64`)** | `ArmAes`, `ArmPmull`, `ArmCrc32`, `ArmSha2`, `ArmSha3` (`eor3`/`xar`), `ArmDotProd`, `ArmI8mm`, `ArmSve`, `ArmSve2`, `ArmSme`, `ArmSme2` | macOS: `sysctlbyname` (`hw.optional.arm.FEAT_*`); Linux: `getauxval(AT_HWCAP / AT_HWCAP2)` |
| **x86-64 (`x86_64`)** | `Sse42`, `AesNi`, `Clmul`, `Avx2`, `Bmi2`, `Fma`, `Avx512F`, `Avx512Bw`, `Avx512Vl`, `Vaes`, `Vpclmulqdq`, `ShaNi` | `CPUID` leaves 1 & 7 + `_xgetbv` XCR0 OS-state verification (YMM/ZMM) |

On first call, `cinch_cpu_features()` probes the host CPU once and caches the mask in a lock-free `AtomicU64`. Set `CINCH_CPU_FEATURES` to test or restrict tiers on the same binary:

- unset or `auto`: live hardware probe.
- `baseline`, `none`, or `0`: force `0` (portable fallback) for bit-exact differential testing.
- comma-separated names (for example `ArmAes,ArmPmull`): intersected with live hardware unless prefixed with `force:`.

## Verified SIMD and crypto primitives (`prim/wide`, `prim/simd-ext`)

Standard library SIMD and hardware crypto primitives live in `prim/wide` (128-bit lane operations, AES, PCLMULQDQ/PMULL, SHA-256, and wide DMA kernels) and `prim/simd-ext` (16-byte shuffle and Castagnoli CRC32C).

Non-`unsafe` `prim` bodies carrying `justify verify` are checked by `cinch verify-prims`, which lowers each body to a bit-level logic circuit (AIG) and verifies bit-for-bit equivalence across x86-64, ARM64, and the portable LLVM fallback using boolean SAT solving and independently audited **LRAT `KernelCert`** proof certificates (`prim/simd-ext` 18/18, `prim/wide` 143/143, and `text/crc64` 8/8 under `#![profile("jpl")]`).

## Core Clone-Then-Inline multi-versioning (`#[multiversion]`)

Rather than branching on CPU flags inside hot loops, Cinch's Core multi-versioning pass (`seed/src/multiversion.rs` and `compiler/cinch/runtime-ir.cinch`) clones `#[multiversion]` functions into up to four descending hardware tiers (`<fn>$mv_hw_<mask>`) plus a portable `<fn>$mv_base` fallback:

1. Inside each `$mv_hw_<mask>` clone, calls to runtime-dispatched primitives specialize directly to their leaf units (`<prim>$isa_<mask>`), letting LLVM `-O3` inline vector instructions with zero loop branches.
2. The original `<fn>` runs one `cinch_cpu_features()` check and tail-calls the best matching tier.
3. **Two-layer `SIGILL` soundness:** `simplify` refuses to inline a callee unless `(caller.required_isa & callee.required_isa) == callee.required_isa`, and codegen stamps LLVM `"target-features"` per function so instructions never hoist across a runtime guard.

## Live host-ISA JIT specialization and atomic slot hot-patching

Under the embedded LLVM ORC LLJIT (`cinch jit`), the JIT resolves the host ISA mask up front, strips runtime dispatch branches, optimizes with LLVM `default<O3>`, and swaps live dispatch slots atomically via `musttail` thunks.

# Library object artifacts and `world` linking

`cinch emit-object` compiles a library module (without `main`) into a relocatable `.o` alongside `.ll` IR and `.abi.json`:

```sh
$ cinch emit-object lib.cinch -o lib.o
$ file lib.o
lib.o: Mach-O 64-bit object arm64
$ nm -g lib.o | grep 'lib/double'
00000000001a04c0 T _lib/double
00000000001a0518 T _lib/double.app
00000000001a0768 T _lib/double.object-closure
```

Each exported unit defines its qualified worker symbol, curried apply stub (`.app`), and closure descriptor (`.object-closure`).

- Passing a program with `main` to `emit-object` fails with `cinch: object emission requires a library program without a process entry`.
- Passing non-empty `--object-roots <roots.json>` outside `emit-object` fails with `cinch: explicit object roots require emit-object mode`.

When linking precompiled library `.o` files into a final executable, Step 4 (`world` link) resolves cross-package extensions and hooks without recompiling dependency objects:

1. It unions exported `meta` facts, open variants, and `call_summary` data across dependencies, sealing `world`-scoped `open data` constructor tags (`__cinch_open_tag_*` symbols).
2. It writes deterministic files emitted via `compiler/Artifact` under `build/artifacts/`.
3. It applies `world`-scoped `compiler/WrapFn` hooks using native `--wrap=<mangled_sym>` flags or Mach-O thunks without recompiling dependency `.o` files.

Cross-module inlining inside a precompiled dependency `.o` can hide internal call sites from `world` wrappers (`W-META-WRAP-INLINED`). Annotate wrappable exports with `#[wrappable]` or build dependency objects with `--preserve-wrap-hooks`:

```sh
cinch emit-object lib.cinch --preserve-wrap-hooks -o lib.o
```

See [Chapter 18](18-artifacts-and-incremental.md) for the roots schema and ABI manifest fields.

# WIT interfaces and WebAssembly components

A `.wit` file defines a WebAssembly Component Model boundary. The driver discovers `*.wit` files beside the entry file when the entry path includes a directory component:

```sh
cinch check main.cinch     # bare filename: no .wit discovery
cinch check ./main.cinch   # discovers sibling *.wit files beside main.cinch
```

Syntax errors inside `.wit` files report their own path and line (`cinch: ./broken.wit: 1:17: WIT: unexpected character '!'`).

## Canonical ABI lowering and `raw` bindings

For each discovered WIT interface, the compiler builds the canonical-ABI lowering table, records `"canonical_abi": "wasi-0.3"` in the manifest, and installs one qualified binding per WIT function under `raw`:

```json
{
  "adapters": [
    {
      "core_params": ["i32", "i32", "i32", "i32"],
      "core_results": [],
      "export": false,
      "module": "raw",
      "name": "decode",
      "package": "example:feed@0.1.0",
      "ret_area": {"align": 4, "cases": 2, "size": 16},
      "symbol": "example:feed@0.1.0/feeder#decode"
    },
    {
      "core_params": [],
      "core_results": ["i32"],
      "export": false,
      "module": "raw",
      "name": "feed",
      "package": "example:feed@0.1.0",
      "symbol": "example:feed@0.1.0/feeder#feed"
    }
  ],
  "canonical_abi": "wasi-0.3"
}
```

In this lowering, `list<u8>` flattens to `(i32, i32)` and a two-case `result` crosses through `ret_area`, giving `decode` four core parameters and no direct core result. Emitting adapter glue requires a Wasm target profile:

```text
cinch: the canonical ABI glue for example:feed@0.1.0/feeder#decode is defined for the wasm32 target (WebAssembly and WASI specification section 4); emit under a Wasm artifact profile
```

With `--target wasm32-unknown-unknown`, the adapter links into the freestanding core `.wasm` module.

## WASI streams and futures

WASI streams and futures represent external handles rather than productive `codata` streams. When a WIT adapter uses streams or futures, the synthesized `prelude/generated` module declares `WasiStream a`, `WasiFuture a`, `StreamError`, and `BoundaryError`, and installs three foreign operations with `[Foreign Component]` effects (marked `#[diverges]` / `[Blocking]` where calls wait on the host):

| Binding | Type | Effect row |
| --- | --- | --- |
| `wasiStreamRead` | `WasiStream a -> [Foreign Component] Result StreamError (Option a)` | `[Foreign Component]` |
| `wasiStreamWrite` | `WasiStream a -> a -> [Foreign Component] Result StreamError Unit` | `[Foreign Component]` |
| `wasiFutureWait` | `WasiFuture a -> [Foreign Component] a` | `[Foreign Component]` |

End-of-stream, scheduling, and decode failures surface as explicit typed values rather than hidden runtime faults.

<span class="support-tag support-tag--planned">Coming soon</span> **Component-model wrapping and execution.** The WIT parser, canonical-ABI planner, and core-module adapter emission work under `--target wasm32-unknown-unknown`, producing a core `.wasm` module linked by `wasm-ld`. Component packaging (`.wasm` component binary emission and component instantiation) is planned.

# Target-IR backend families

Inline `prim` declarations dispatch by target-IR family name:

- `llvm` and admitted `asm` lower on native targets.
- `wasm` lowers under Wasm target profiles.
- `clr` and `jvm` are reserved family names and fail checking if selected.

See [Chapter 15](15-ffi-layout-and-attributes.md) for `prim` body syntax, `when` predicates, and `unsafe` trust boundaries.
