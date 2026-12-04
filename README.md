# Cinch

Cinch is a strict functional systems language with dependent and refinement types, row-typed effects, linear ownership, precise reference counting (no garbage collector), and native LLVM and WebAssembly compilation.

The repository contains both the **Rust bootstrap compiler** (`seed/`) and the **self-hosted Cinch compiler** (`compiler/`), together with the runtime (`seed/runtime/`), standard library (`seed/prelude/`, 444 registered stdlib modules), official packages (`packages/`, e.g. `cinch/terminal-ui`), pure-Rust verification/benchmark tooling (`tools/cinch-gates-bench/`), editor tooling (`tooling/`), package registry prototype (`registry/`), and documentation site (`website/`, published at [cinch.systems](https://cinch.systems)).

## Highlights

- **Dependent types, refinements, tactics, & model checking:** stratified universes (`Type 0 : Type 1 : ...`, `Prop`), dependent functions and pairs (`Sigma`), indexed inductive families (`Vec`, `Fin`, `Dec`) with rigid-index GADT refinement, type/data families and `DataKinds`/singletons, zero-cost refinements (`NonEmpty`, `NonZero`, `InRange`), first-class proof tactics (`by decide`, `by omega`, `by simp`, `by grind`, `by bv_decide`, `by todo`, pluggable macro tactics) with LSP interactive proof goal inspection, compile-time `SizeOf`/`AlignOf`/`OffsetOf`, and built-in TLA+-style `machine` explicit-state model checking (`always`, `deadlock_free`, `eventually`, `leads_to`, `recur`, `stable`, fairness, POR/symmetry, stuttering `refines`).
- **Memory safety without a GC:** path-sensitive `%0`/`%1`/`%aff`/`%many` usage checking, region-scoped borrows (`Ref r a`, `Mut r a`), Perceus precise reference counting with worklist borrow inference, cross-object lent borrow ABI, and in-place reuse, ABI 10 self-describing block headers, Tiers 1–4 niche fusion/pointer tagging, `#[repr(value)]` POD structs & `FixedArray`, stack/frame allocation, and region-delimited arenas with typed byte budgets (`Effect.Arena`).
- **Row-typed effects & lexical capabilities:** algebraic effect rows, generalized `#[capability]`, one-shot and cross-call tail-resumptive/abortive handlers (`Effect.Throw`), lexically passed capabilities (`using (io :: Io r)`, `Effect.Reader`, `with (io = ...) in`), and selectable `do` sequencing modules.
- **Concurrency, data parallelism, & GPUs:** stackful green threads (`sched.rs`), linear `Task` handles (`withScope`, `spawn`, `joinAllOrCancel`), fair `MVar`, TL2 `Effect.Stm`, forward/reverse-mode automatic differentiation (`jvp`/`vjp`), and shape-indexed data-parallel arrays with Typed Array IR fusion across Apple Metal, OpenCL, NVIDIA CUDA, AMD HIP, WebGPU (WGSL), ISPC/SIMD, and multicore CPU backends.
- **Native LLVM, verified inline `prim`s, & runtime CPU multiversioning:** LLVM IR codegen with selective `tailcc` guaranteed tail calls, contification, Flambda-2 benefit inlining, call-pattern specialization, constructed product results, inline `prim` (`llvm`/`asm`) bodies formally verified via `cinch verify-prims` (LRAT `KernelCert` + `cvc5` Alethe SMT) and `cinch verify-codegen` translation validation, 23-bit runtime CPU ISA detection (`cinch_cpu_features()`), Core Clone-Then-Inline multi-tier multiversioning (`#[multiversion]`, ARM64 SME2/SVE2/SHA3/AES + x86-64 AVX-512/VAES/VPCLMULQDQ/SHA-NI) with two-layer `SIGILL` soundness, ORC LLJIT host-ISA specialization and atomic `musttail` slot hot-patching, pure-Cinch `Engine.Audit` LLVM IR & Mach-O/ELF spill auditing, C/C++ (`#[trust-contract]`) and Godot GDExtension interop (`cinch cxx`), `wasm32` / WIT targets, and compile-time safety assertions (`#[no-alloc]`, `#[profile("jpl")]`).
- **Self-hosting:** the Cinch compiler in `compiler/` (73 `Cinch.*.cinch` modules) compiles itself through a four-stage bootstrap ladder to a byte-for-byte Stage 2/Stage 3 fixed point on interface schema 10 and runtime ABI 10, with Stage 3 parity across tactics, LSP proof goals, `SizeOf`/`AlignOf`/`OffsetOf`, rigid-index GADTs, AD, and multi-tier wide-ISA multiversioning.

## Quick start

Enter the [devenv](https://devenv.sh) shell for Rust, LLVM/`clang`, Tree-sitter, and Node 24:

```sh
devenv shell
```

Build the Rust compiler and run an example:

```sh
cargo build --manifest-path seed/Cargo.toml --release --bin cinch
seed/target/release/cinch run examples/compiler/fib.cinch
```

Common workflows:

```sh
# Check, build, or inspect Core/LLVM IR
cinch check path/to/Main.cinch
cinch build path/to/Main.cinch -o main
cinch core emit path/to/Main.cinch
cinch repl
cinch lsp

# Run the Rust compiler and runtime test suites
cargo test --manifest-path seed/Cargo.toml --lib
cargo test --manifest-path seed/runtime/Cargo.toml

# Run the four-stage self-hosting bootstrap ladder (full cold build)
tooling/bootstrap.sh check

# Fast inner-loop compiler iteration (per-module incremental build + shared cache)
tooling/module-build.sh
tooling/module-build.sh --fixpoint
tooling/bootstrap.sh --seed-stage3 auto check

# Inspect or prune the cross-lane shared bootstrap cache (~/.cache/cinch-bootstrap)
tooling/bootstrap.sh cache status
tooling/bootstrap.sh cache gc --dry-run
tooling/bootstrap.sh cache gc

# One-time clone setup for conflict-free 3-way merges on compiler/pins/*-roots.json
tooling/setup-git-drivers.sh

# Queue a PR onto the CI integration release train or check train status
tooling/integration-train.sh board <PR_NUMBER>
tooling/integration-train.sh status
```

See [`tooling/README.md`](tooling/README.md) for full bootstrap, caching, PGO, and staged testing workflows. Standalone Stage 3 nightly binaries for Linux (`x86_64`, `aarch64`) and macOS (Apple Silicon) are published via GitHub prereleases and documented in [`tooling/nightly-release.md`](tooling/nightly-release.md).

## Documentation

| Guide | Contents |
| --- | --- |
| [**Documentation hub**](documentation.md) | Entry point for readers (served at `/documentation/`) |
| [**Language tutorial**](learn/00-tutorial.md) | 24-chapter hands-on tutorial with checked examples and exercises |
| [**Compiler user's guide**](reference/00-guide.md) | 31-chapter reference manual covering CLI, syntax, types, effects, FFI, layout, memory, TLA+ models, REPL, LSP, and packages |
| [**Support matrix & roadmap**](reference/16-support-and-roadmap.md) | Per-feature implementation status in `seed/` |
| [**Standard library reference**](library/00-index.md) | Generated API reference for all checked stdlib modules (published with Hoogle-style search at `/packages/stdlib/`) |
| [**Specifications**](specifications/) | Normative language, grammar, primitive, FFI, concurrency, Wasm, and runtime evolution specs |
| [**Design architecture**](design/README.md) | Consolidated architecture docs covering type system, reclamation, concurrency, codegen, self-hosting, and roadmap |

## Repository layout

| Path | Description |
| --- | --- |
| [`seed/`](seed/README.md) | Rust bootstrap compiler (Stage 0), CLI (`repl`, `lsp`, `doc`, `pkg`, `jit`, `cxx`, `verify-prims`, `verify-codegen`, `model`), `cinchruntime` (`seed/runtime/`), and standard library sources (`seed/prelude/`, 444 modules) |
| [`compiler/`](compiler/README.md) | Self-hosted Cinch compiler (`Cinch.*.cinch`, 73 modules), bootstrap pins (`pins/`), conformance log (`CONFORMANCE.md`), and verification evidence (`evidence/`) |
| [`packages/`](packages/) | First-party Cinch packages (`cinch/terminal-ui`) |
| [`tools/`](tools/) | Pure-Rust std verification, conformance, and benchmark drivers (`tools/cinch-gates-bench/`) |
| [`tooling/`](tooling/README.md) | Per-module bootstrap ladder driver, shared cache & GC, roots merge driver, modular build/profiling scripts, Nix cache derivations ([`tooling/nix/`](tooling/nix/README.md)), Tree-sitter grammars, and editor integrations |
| [`registry/`](registry/README.md) | Zero-dependency Node 24 + SQLite package registry prototype with public/private namespaces, DSSE statements, and SLSA verification |
| [`website/`](website/README.md) | Astro + Starlight documentation site, package catalogue, nightly downloads, and live WebAssembly Game of Life demo |
| [`examples/`](examples/catalogue.md) | Language examples, C/C++ interop ([`examples/cxx/`](examples/cxx/README.md)), Godot GDExtension ([`examples/godot/`](examples/godot/README.md)), and Metal GPU pipeline ([`examples/gpu-pipeline/`](examples/gpu-pipeline/README.md)) |
| [`benchmarks/`](benchmarks/stdlib/README.md) | Standard library and array/Futhark benchmark suites |
| [`learn/`](learn/00-tutorial.md), [`reference/`](reference/00-guide.md), [`library/`](library/00-index.md) | Published tutorial, reference manual, and generated stdlib API docs |
| [`specifications/`](specifications/), [`design/`](design/README.md) | Normative specifications and consolidated architecture docs |
