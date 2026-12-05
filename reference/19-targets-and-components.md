# Target profiles, platform proofs, SIMD, and Wasm

A target profile declares what a compiled artifact may assume about its execution environment: target triple, word width, byte order, vector shape, supplied and required capabilities, artifact format, and whether runtime `eval` is admitted. The profile is an input to typechecking—not merely a backend flag—so width bounds, conditional `prim` bodies, and capability obligations are verified against the target before any IR is emitted. Every build records its target profile in `build/<Entry>.manifest.json`.

# Target profiles and artifact shapes

| Field | Role |
| --- | --- |
| `triple` | Target triple governing `Usize`/`Isize` widths, `prim` `when` conditions, and package manifest conditions. |
| `word_size` | Pointer and machine-word width in bits (`32` or `64`). |
| `endian` | Byte order (`little` or `big`). |
| `vector_shape` | Admitted SIMD vector shape (for example `fixed(8)`). |
| `features`, `required` | Capabilities supplied by the target profile, and capabilities the deployment contract must satisfy. |
| `allow_eval` | Whether runtime `eval` of a typed quotation is permitted. |
| `artifact` | Output shape: `native`, `core-wasm`, `browser`, `wasi-component`, or `wasi-0.2-compat`. |
| `fuel`, `measure` | Specialization driving bounds. |

Every build records both its `target` profile and its `wasm` lowering summary in `build/<Entry>.manifest.json`. A host native build records:

```json
{
  "target": {
    "admission": "the deployment contract must satisfy the recorded feature assumptions",
    "conditions": [],
    "endian": "little",
    "features": ["u32.wrappingAdd"],
    "profile": "native64",
    "vector_shape": "fixed(8)",
    "word_size": 64
  },
  "wasm": {
    "adapters": [],
    "artifact": "native",
    "available": ["u32.wrappingAdd"],
    "canonical_abi": "none",
    "lowerings": ["tasks:os-thread"],
    "required": [],
    "selected": {"features": ["u32.wrappingAdd"], "profile": "native64"}
  }
}
```

Compiling a minimal program lets you inspect the manifest for any target profile:

<!-- cinch:run exit=0 -->
```cinch
module Main where
  main :: Int
  main = 0
```

# Target triples and cross-compilation

Pass `--target <triple>` to `check`, `emit-ir`, `emit-object`, `build`, or `run` to select any of the **38 supported target triples** (36 OS/architecture targets from the Go 1.27.4 port matrix — excluding Plan 9 — plus `wasm32-unknown-unknown` and `wasm64-unknown-unknown`).

`check`, `emit-ir`, and `emit-object` (including `llc -filetype=obj` native object assembly) are implemented with **Rust seed (`seed/`) and Stage 3 self-hosted (`compiler/`) parity** across all 38 triples from any host. Type widths, `when` branch selection, and the emitted LLVM `target triple` and `target datalayout` are derived exclusively from `--target`.

## Platform compatibility matrix

| Triple | Word / Endian | Codegen & `.o` | `Prim.Sys` (FS/PID) | `Prim.Sys.Io` (Net/Poll) | Runtime `sys/` | Live execution |
| --- | --- | --- | --- | --- | --- | --- |
| **macOS (Darwin)** | | | | | | |
| `aarch64-apple-darwin` | 64 / LE | Seed + Stage 3 | `Darwin` (`libSystem`, `__error`) | `Darwin` (`kqueue`) | `darwin.rs` | Verified (host native) |
| `x86_64-apple-darwin` | 64 / LE | Seed + Stage 3 | `Darwin` (`libSystem`, `__error`) | `Darwin` (`kqueue`) | `darwin.rs` | Not yet run (Rosetta 2 / Intel) |
| **Linux (13 architectures)** | | | | | | |
| `x86_64-unknown-linux-gnu` | 64 / LE | Seed + Stage 3 | `Linux` (inline asm) | `Linux` (`io_uring`/`epoll`) | `linux.rs` | Verified (`qemu-user` / VM) |
| `aarch64-unknown-linux-gnu` | 64 / LE | Seed + Stage 3 | `Linux` (inline asm) | `Linux` (`io_uring`/`epoll`) | `linux.rs` | Verified (HVF VM) |
| `riscv64-unknown-linux-gnu` | 64 / LE | Seed + Stage 3 | `Linux` (inline asm) | `Linux` (`io_uring`/`epoll`) | `linux.rs` | Verified (`qemu-user`) |
| `powerpc64le-unknown-linux-gnu` | 64 / LE | Seed + Stage 3 | `Linux` (inline asm) | `Linux` (`io_uring`/`epoll`) | `linux.rs` | Verified (`qemu-user`) |
| `s390x-unknown-linux-gnu` | 64 / BE | Seed + Stage 3 | `Linux` (inline asm) | `Linux` (`io_uring`/`epoll`) | `linux.rs` | Verified (`qemu-user`, big-endian) |
| `i686-unknown-linux-gnu` | 32 / LE | Seed + Stage 3 | `Linux` (inline asm) | `Linux` (`io_uring`/`epoll`) | `linux.rs` | Not yet run (`qemu-user`) |
| `armv6-unknown-linux-gnueabihf` | 32 / LE | Seed + Stage 3 | `Linux` (inline asm) | `Linux` (`io_uring`/`epoll`) | `linux.rs` | Not yet run (`qemu-user`) |
| `powerpc64-unknown-linux-gnu` | 64 / BE | Seed + Stage 3 | `Linux` (inline asm) | `Linux` (`io_uring`/`epoll`) | `linux.rs` | Not yet run (`qemu-user`) |
| `mips-unknown-linux-gnu` | 32 / BE | Seed + Stage 3 | `Linux` (inline asm) | `Linux` (`io_uring`/`epoll`) | `linux.rs` | Not yet run (`qemu-user`) |
| `mipsel-unknown-linux-gnu` | 32 / LE | Seed + Stage 3 | `Linux` (inline asm) | `Linux` (`io_uring`/`epoll`) | `linux.rs` | Not yet run (`qemu-user`) |
| `mips64-unknown-linux-gnuabi64` | 64 / BE | Seed + Stage 3 | `Linux` (inline asm) | `Linux` (`io_uring`/`epoll`) | `linux.rs` | Not yet run (`qemu-user`) |
| `mips64el-unknown-linux-gnuabi64` | 64 / LE | Seed + Stage 3 | `Linux` (inline asm) | `Linux` (`io_uring`/`epoll`) | `linux.rs` | Not yet run (`qemu-user`) |
| `loongarch64-unknown-linux-gnu` | 64 / LE | Seed + Stage 3 | `Linux` (inline asm) | `Linux` (`io_uring`/`epoll`) | `linux.rs` | Not yet run (`qemu-user`) |
| **FreeBSD & DragonFlyBSD** | | | | | | |
| `aarch64-unknown-freebsd` | 64 / LE | Seed + Stage 3 | `Bsd` (direct `svc #0`) | `Posix` (`kqueue`) | `unix_libc.rs` | Verified (HVF VM, FreeBSD 14.5) |
| `x86_64-unknown-freebsd` | 64 / LE | Seed + Stage 3 | `Bsd` (direct `syscall`) | `Posix` (`kqueue`) | `unix_libc.rs` | Not yet run (QEMU cloud-init) |
| `i386-unknown-freebsd` | 32 / LE | Seed + Stage 3 | `Bsd` (direct `int 0x80`) | `Posix` (`kqueue`) | `unix_libc.rs` | Not yet run (QEMU) |
| `armv7-unknown-freebsd-eabihf` | 32 / LE | Seed + Stage 3 | `Bsd` (direct `svc #0`) | `Posix` (`kqueue`) | `unix_libc.rs` | Not yet run (QEMU) |
| `x86_64-unknown-dragonfly` | 64 / LE | Seed + Stage 3 | `Bsd` (direct `syscall`) | `Posix` (`kqueue`) | `unix_libc.rs` | Not yet run (QEMU ISO) |
| **OpenBSD** | | | | | | |
| `x86_64-unknown-openbsd` | 64 / LE | Seed + Stage 3 | `Posix` (`libc`/`__errno`, `pinsyscalls`) | `Posix` (`kqueue`) | `unix_libc.rs` | Not yet run (QEMU ISO) |
| `aarch64-unknown-openbsd` | 64 / LE | Seed + Stage 3 | `Posix` (`libc`/`__errno`, `pinsyscalls`) | `Posix` (`kqueue`) | `unix_libc.rs` | Not yet run (HVF VM ISO) |
| `i386-unknown-openbsd` | 32 / LE | Seed + Stage 3 | `Posix` (`libc`/`__errno`, `pinsyscalls`) | `Posix` (`kqueue`) | `unix_libc.rs` | Not yet run (QEMU ISO) |
| `armv7-unknown-openbsd-eabihf` | 32 / LE | Seed + Stage 3 | `Posix` (`libc`/`__errno`, `pinsyscalls`) | `Posix` (`kqueue`) | `unix_libc.rs` | Not yet run (QEMU) |
| `powerpc64-unknown-openbsd` | 64 / BE | Seed + Stage 3 | `Posix` (`libc`/`__errno`, `pinsyscalls`) | `Posix` (`kqueue`) | `unix_libc.rs` | Not yet run (QEMU) |
| `riscv64-unknown-openbsd` | 64 / LE | Seed + Stage 3 | `Posix` (`libc`/`__errno`, `pinsyscalls`) | `Posix` (`kqueue`) | `unix_libc.rs` | Not yet run (QEMU) |
| **NetBSD** | | | | | | |
| `x86_64-unknown-netbsd` | 64 / LE | Seed + Stage 3 | `Bsd` (direct `syscall`) | `Posix` (`kqueue`) | `unix_libc.rs` | Not yet run (QEMU) |
| `aarch64-unknown-netbsd` | 64 / LE | Seed + Stage 3 | `Bsd` (direct `svc #0`) | `Posix` (`kqueue`) | `unix_libc.rs` | Not yet run (HVF VM) |
| `i386-unknown-netbsd` | 32 / LE | Seed + Stage 3 | `Bsd` (direct `int 0x80`) | `Posix` (`kqueue`) | `unix_libc.rs` | Not yet run (QEMU) |
| `armv7-unknown-netbsd-eabihf` | 32 / LE | Seed + Stage 3 | `Bsd` (direct `svc #0`) | `Posix` (`kqueue`) | `unix_libc.rs` | Not yet run (QEMU) |
| **illumos & Solaris** | | | | | | |
| `x86_64-unknown-illumos` | 64 / LE | Seed + Stage 3 | `Posix` (`___errno`) | `Posix` | `unix_libc.rs` | Not yet run (OmniOS cloud-init) |
| `x86_64-pc-solaris` | 64 / LE | Seed + Stage 3 | `Posix` (`___errno`) | `Posix` | `unix_libc.rs` | Not yet run (manual Oracle ISO) |
| **Windows (MSVC / UCRT)** | | | | | | |
| `x86_64-pc-windows-msvc` | 64 / LE | Seed + Stage 3 | `Windows` (UCRT) | `Portable` (Winsock2 TODO) | `windows.rs` (FS/mem/TLS; `tcp_*` `-ENOSYS`) | Not yet run (manual ISO / Wine) |
| `aarch64-pc-windows-msvc` | 64 / LE | Seed + Stage 3 | `Windows` (UCRT) | `Portable` (Winsock2 TODO) | `windows.rs` (FS/mem/TLS; `tcp_*` `-ENOSYS`) | Not yet run (HVF VM + manual ISO) |
| `i686-pc-windows-msvc` | 32 / LE | Seed + Stage 3 | `Windows` (UCRT) | `Portable` (Winsock2 TODO) | `windows.rs` (FS/mem/TLS; `tcp_*` `-ENOSYS`) | Not yet run (WoW64 / Wine) |
| **AIX** | | | | | | |
| `powerpc64-ibm-aix` | 64 / BE | Seed + Stage 3 | `Posix` (`_Errno`) | `Posix` | `unix_libc.rs` | Not yet run (IBM PowerVS / hardware only) |
| **WebAssembly** | | | | | | |
| `wasm32-unknown-unknown` | 32 / LE | Seed + Stage 3 | `Portable` | `Portable` | `wasm.rs` | Verified (Node.js via `cinch run`) |
| `wasm64-unknown-unknown` | 64 / LE | Seed + Stage 3 | `Portable` | `Portable` | `wasm.rs` | Not yet run (Node.js / `wasm-ld -mwasm64`; Rust Tier 3 `-Z build-std`) |

### Current gaps and follow-ups

- **Windows networking & linking:** `Prim.Sys.Windows` covers UCRT file/PID syscalls and `seed/runtime/src/sys/windows.rs` covers filesystem, memory, TLS, and dynamic loading, but `Prim.Sys.Io.Windows` (Winsock2 / `WSAPoll`) and runtime `tcp_*` sockets remain to be implemented (`-ENOSYS`), along with Windows `import_libs`/`dll_dirs` in native link plans.
- **`wasm64` runtime archive:** Codegen, `.o` assembly, `wasm-ld -mwasm64` wiring, and 64-bit `Usize`/pointers work for `wasm64-unknown-unknown`, while building `libcinchruntime.a` requires a Rust nightly `-Z build-std` archive (Tier 3 Rust target) passed via `--runtime-archive`.
- **OpenBSD `pinsyscalls(2)`:** FreeBSD, NetBSD, and DragonFlyBSD use direct inline-assembly syscalls (`Prim.Sys.Bsd`); OpenBSD intentionally routes through `libc` (`Prim.Sys.Posix`) because OpenBSD 7.5+ kills processes that issue raw syscall instructions outside `libc.so`.
- **Live execution coverage:** 8 of 38 targets have been executed end-to-end (`darwin-arm64`, `freebsd-arm64`, `linux-{arm64,amd64,riscv64,ppc64le,s390x}`, and `wasm32-unknown-unknown`). Virtualization recipes for the remaining OS/arch targets live in [`tooling/vm/`](../tooling/vm/README.md) (`nix run .#vm-test` / `cinch-vm`), noting that Windows (unattended `autounattend.iso` ready) and Oracle Solaris require manually supplied ISOs and AIX requires IBM Power hardware/PowerVS.

Because the target profile governs typechecking, width-dependent errors fire before code generation. Under `--target wasm32-unknown-unknown`, `Usize` is 32 bits wide, so a 64-bit literal is rejected during `check`:

```text
$ cinch check --target wasm32-unknown-unknown Main.cinch
cinch: 3:7: integer literal 4294967296 is out of range for Usize (in Main.cinch)
```

## Linking cross-compiled binaries and Wasm modules

- **Foreign native targets:** `cinch build` requires a prebuilt `libcinchruntime.a` for the target architecture, passed via `--runtime-archive <path>`. The driver verifies the archive's validity and architecture before linking.
- **Freestanding WebAssembly (`wasm32-unknown-unknown`):** The runtime crate compiles for `wasm32-unknown-unknown` directly with Cargo (no C cross-toolchain required once the Rust `wasm32-unknown-unknown` target is installed), so `--runtime-archive` is not needed. Because freestanding Wasm has no `crt1.o` or `-lc`, the driver assembles the LLVM module with `clang -c` and links it against the runtime archive with `wasm-ld --no-entry --export-all`.

Building `wasm32-unknown-unknown` requires two tools on the host:

1. **`clang` 19 or newer** (overridable via `CINCH_CLANG`). Emitted IR uses `range(...)` return attributes (rejected by LLVM 18 and older) and `nocapture` on borrowed pointers (accepted by LLVM 19 and automatically upgraded by LLVM 21+).
2. **`wasm-ld`** (overridable via `CINCH_WASM_LD`). The driver resolves `wasm-ld` first from `CINCH_WASM_LD`, then via `clang -print-prog-name=wasm-ld`, and finally on `PATH`. On Nix systems where `wasm-ld` is not on the default `PATH`, locate it from `llvmPackages.bintools`:

```sh
CINCH_WASM_LD="$(nix-shell -p llvmPackages.bintools --run 'which wasm-ld')" \
  cinch build --target wasm32-unknown-unknown Main.cinch -o prog.wasm
```

## Running target artifacts

`cinch run` executes targets the host can run:

- **Host native target:** executes the linked binary directly.
- **`wasm32-unknown-unknown`:** invokes Node.js (overridable via `CINCH_NODE`) to instantiate the module, call the exported `main`, and return its exit code. Because a freestanding Wasm module has no command line, passing program arguments to `cinch run --target wasm32-unknown-unknown` is refused rather than silently dropped.
- **Other foreign native targets:** refused, because the host cannot execute the resulting binary.

## Cross-compiling the self-hosted `cinch` compiler

`tooling/cross-build.sh` cross-compiles the self-hosted `cinch` compiler binary itself (`compiler/`, `base.o`, `base.cpk`, and `libcinchruntime.a`) for any supported native target triple in the matrix:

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

Under the hood, `tooling/module-build.sh --target <triple>` renders `Cinch.Host` for `<triple>`, compiles all 111 compiler modules plus `Main` into target `.o` files in parallel on the host, records the link manifest in `build/cross/<triple>/link-objects.json`, and builds `libcinchruntime.a` via `cargo rustc --release --target <triple> --crate-type staticlib` (or inside `--vm` when a host `rust-std` target is not installed).

# Platform proof obligations and trust boundary

A capability required by an artifact that the selected target profile does not supply is refused at artifact admission, before any output is emitted:

```text
cinch: missing required capability: <name>
```

Capability requirements originate from the profile's `required` list, selected `target rewrite` rules, and component adapters (for example `wasm.component-model` for WIT adapters on Wasm artifacts).

A `prim` body conditioned on a capability via `when Available <Cap>` must name a declared capability `signature`, not an arbitrary type or string:

```text
cinch: 6:12: unknown capability `U32`: a `when` condition names a `signature` of the target profile's capability evidence (platform proofs and SIMD specification section 3)
```

Every build manifest also records the exact boundary between passes whose invariants were mechanically checked and components that belong to the trusted computing base:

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

Cinch delivers portable native binaries that automatically execute the fastest hardware SIMD and cryptographic instructions available on the host CPU — with zero `SIGILL` risk and machine-checked equivalence across architectures.

## Canonical 23-bit ISA capability registry

Both `seed/` (`seed/src/isa.rs`), the runtime (`seed/runtime/src/cpu_features.rs`), and the Stage 3 self-hosted compiler (`compiler/Cinch.Target.cinch`) share a single 1:1 23-bit ISA capability bitmask:

| Architecture | Capability names (`when Available <Name>`) | Hardware probe (`cinch_cpu_features()`) |
| --- | --- | --- |
| **ARM64 (`aarch64`)** | `ArmAes`, `ArmPmull`, `ArmCrc32`, `ArmSha2`, `ArmSha3` (`eor3`/`xar`), `ArmDotProd`, `ArmI8mm`, `ArmSve`, `ArmSve2`, `ArmSme`, `ArmSme2` | macOS: `sysctlbyname` (`hw.optional.arm.FEAT_*`); Linux: `getauxval(AT_HWCAP / AT_HWCAP2)` |
| **x86-64 (`x86_64`)** | `Sse42`, `AesNi`, `Clmul`, `Avx2`, `Bmi2`, `Fma`, `Avx512F`, `Avx512Bw`, `Avx512Vl`, `Vaes`, `Vpclmulqdq`, `ShaNi` | `CPUID` leaves 1 & 7 + `_xgetbv` XCR0 OS-state verification (YMM/ZMM) |

On first call, `cinch_cpu_features()` probes the live host CPU once and caches the result in a lock-free `AtomicU64`. Set `CINCH_CPU_FEATURES` to test or override tiers on the exact same binary:

- unset / `auto` — live host hardware probe.
- `baseline` / `none` / `0` — force `0` (portable scalar/baseline fallback) for bit-exact differential testing.
- comma-separated capability names (e.g. `ArmAes,ArmPmull`) — intersected with live host hardware unless prefixed with `force:`.

## Verified SIMD & crypto primitives (`Prim.Wide`, `Prim.SimdExt`)

Standard library SIMD and hardware crypto primitives live in `Prim.Wide` (128-bit lane ops, AES-NI / ARMv8 AES, PCLMULQDQ / PMULL, SHA-256, `eor3`/`xar`, and multi-tier wide DMA kernels across SME2/SME1/SVE/AVX-512/AVX2/NEON) and `Prim.SimdExt` (16-byte `pshufb`/`tbl` LUT shuffle and hardware Castagnoli CRC32C).

Non-`unsafe` `prim` bodies carrying `justify verify` are bit-blasted by `cinch verify-prims` into an AIG, solved via CDCL SAT, and independently re-checked via **LRAT `KernelCert`** proofs establishing bit-for-bit equivalence across x86-64, ARM64, and the portable LLVM fallback (`Prim.SimdExt` 18/18, `Prim.Wide` 143/143, and `Text.Crc64` 8/8 under `--policy=jpl`).

## Core Clone-Then-Inline multi-versioning (`#[multiversion]`)

Rather than branching on CPU features inside an inner loop, Cinch's Core multi-versioning pass (`seed/src/multiversion.rs` and `compiler/Cinch.RuntimeIr.cinch`) clones `#[multiversion]` functions — and automatically hoists hot/loop callers of runtime-dispatched `prim`s — into up to four descending hardware tiers (`<fn>$mv_hw_<mask>`) plus a portable `<fn>$mv_base` fallback:

1. Inside each `$mv_hw_<mask>` clone, internal calls to runtime-dispatched `prim`s and cloned helpers are rewritten directly to their specialized leaf units (`<prim>$isa_<mask>`), letting the Core simplifier and LLVM `-O3` inline hardware instructions directly into loops with zero branches or indirect calls.
2. The original `<fn>` becomes a single outer `cinch_cpu_features()` bitmask check tail-calling the most specific matching tier.
3. **Two-layer `SIGILL` soundness:** `simplify` refuses to inline any callee unless `(caller.required_isa & callee.required_isa) == callee.required_isa`, and `codegen` stamps LLVM `"target-features"="..."` per function so LLVM cannot hoist hardware instructions across a runtime guard while keeping `$mv_base` 100% baseline-safe.

## Live host-ISA JIT specialization and atomic slot hot-patching

Under the optional embedded LLVM ORC LLJIT (`cinch jit`), `seed/src/jit_specialize.rs` and `seed/src/jit.rs` resolve the live host ISA mask up front (`specialize_program_for_host`), remove runtime dispatch branches, optimize modules with LLVM `default<O3>` for the live host CPU, and support zero-frame live-replaceable dispatch slots (`@__cinch_isa_slot_<slot>` issuing an `acquire` atomic load + `musttail call`, atomically swapped via `@__cinch_isa_swap_<slot>` using `atomicrmw xchg acq_rel` and retiring the previous `LLVMOrcResourceTracker`).

# Library object artifacts

`cinch emit-object` compiles a library module (one without `main`) into a relocatable host or cross-target object file alongside its `.ll` IR and `.abi.json` manifest:

```sh
$ cinch emit-object Lib.cinch -o Lib.o
$ file Lib.o
Lib.o: Mach-O 64-bit object arm64
$ nm -g Lib.o | grep 'Lib\.double'
00000000001a04c0 T _Lib.double
00000000001a0518 T _Lib.double.app
00000000001a0768 T _Lib.double.object-closure
```

Each exported unit defines its qualified worker symbol, its curried apply stub (`.app`), and its closure descriptor (`.object-closure`).

- Passing a program with a `main` entry point to `emit-object` is refused:
  `cinch: object emission requires a library program without a process entry`
- Passing a non-empty `--object-roots <roots.json>` outside `emit-object` is refused:
  `cinch: explicit object roots require emit-object mode`

See [Chapter 18](18-artifacts-and-incremental.md) for the roots schema and ABI manifest fields.

# WIT interfaces and WebAssembly components

A `.wit` file defines a WebAssembly Component Model boundary. The driver discovers `*.wit` files in the directory of the entry file **only when the entry path includes a directory component**:

```sh
cinch check Main.cinch     # bare filename: no .wit discovery
cinch check ./Main.cinch   # discovers sibling *.wit files beside Main.cinch
```

Syntax errors in discovered `.wit` files report their own path and position (for example `cinch: ./broken.wit: 1:17: WIT: unexpected character '!'`).

## Canonical ABI lowering and `Raw` bindings

For each discovered WIT interface, the compiler computes the canonical-ABI lowering table, records it in the build manifest with `"canonical_abi": "wasi-0.3"`, and installs one qualified binding per WIT function under the `Raw` module:

```json
{
  "adapters": [
    {
      "core_params": ["i32", "i32", "i32", "i32"],
      "core_results": [],
      "export": false,
      "module": "Raw",
      "name": "decode",
      "package": "example:feed@0.1.0",
      "ret_area": {"align": 4, "cases": 2, "size": 16},
      "symbol": "example:feed@0.1.0/feeder#decode"
    },
    {
      "core_params": [],
      "core_results": ["i32"],
      "export": false,
      "module": "Raw",
      "name": "feed",
      "package": "example:feed@0.1.0",
      "symbol": "example:feed@0.1.0/feeder#feed"
    }
  ],
  "canonical_abi": "wasi-0.3"
}
```

In the example above, `list<u8>` flattens to `(i32, i32)` and a two-case `result` crosses through the return area (`ret_area`), giving `decode` four core parameters and no direct core result. Unsupported canonical shapes (such as more than 16 flattened parameters requiring parameter-area marshalling) are rejected with a specific gap diagnostic.

Emitting canonical-ABI adapter glue requires a Wasm target profile; emitting under a native host profile is refused:

```text
cinch: the canonical ABI glue for example:feed@0.1.0/feeder#decode is defined for the wasm32 target (WebAssembly and WASI specification section 4); emit under a Wasm artifact profile
```

With `--target wasm32-unknown-unknown`, the adapter links into the resulting freestanding core `.wasm` module.

## WASI streams and futures

WASI streams and futures are modeled as external handles—not productive codata `Stream` values. When a WIT adapter uses streams or futures, the generated vocabulary (`Prelude.Generated`) declares `WasiStream a`, `WasiFuture a`, `StreamError`, and `BoundaryError`, and installs three foreign operations with effect row `{Foreign Component, Diverge}`:

| Binding | Type | Effect row |
| --- | --- | --- |
| `wasiStreamRead` | `WasiStream a -> Result StreamError (Option a)` | `{Foreign Component, Diverge}` |
| `wasiStreamWrite` | `WasiStream a -> a -> Result StreamError Unit` | `{Foreign Component, Diverge}` |
| `wasiFutureWait` | `WasiFuture a -> a` | `{Foreign Component, Diverge}` |

End-of-stream, scheduling, and decode errors are therefore explicit values the caller handles rather than hidden runtime faults.

<span class="support-tag support-tag--planned">Coming soon</span> **Component-model wrapping and execution.** The WIT parser, canonical-ABI planner, and core-module adapter emission work under `--target wasm32-unknown-unknown`, producing a core `.wasm` module linked by `wasm-ld`. Component packaging (`.wasm` component binary emission and component instantiation) is planned.

# Target-IR backend families

Inline `prim` declarations dispatch by target-IR family name:

- `llvm` and admitted `asm` lower on native targets.
- `wasm` is available under Wasm target profiles.
- `clr` and `jvm` are reserved family names and are rejected if selected during lowering.

See [Chapter 15](15-ffi-layout-and-attributes.md) for `prim` body syntax, `when` predicates, and `unsafe` trust boundaries.
