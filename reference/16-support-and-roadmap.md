# Current support and roadmap

This matrix summarizes what the **Rust compiler** (`seed/`) implements today, where partial boundaries lie, and which specified features remain planned. The Cinch-written self-hosted compiler (`compiler/`) is developed in parallel and does not narrow the Rust compiler's supported surface.

# Support labels

| Label | Meaning |
| --- | --- |
| <span class="support-tag support-tag--current">Current</span> | Implemented and usable end to end in the Rust compiler. |
| <span class="support-tag support-tag--partial">Partial</span> | A defined subset works; current limits are noted inline. |
| <span class="support-tag support-tag--api">API only</span> | Available through Rust library APIs or optional Cargo features without a default CLI workflow. |
| <span class="support-tag support-tag--planned">Coming soon</span> | Specified design direction not yet implemented. |

# Language and type system

| Feature | Status | Notes and guide |
| --- | --- | --- |
| Values, functions, `data`, `record`, `letrec`, strict evaluation | <span class="support-tag support-tag--current">Current</span> | [Expressions and patterns](03-expressions-and-patterns.md) |
| Exhaustive pattern coverage with guards | <span class="support-tag support-tag--current">Current</span> | Missing constructors fail compile; failing guards fault at runtime (exit 70). [Chapter 03](03-expressions-and-patterns.md) |
| Top-level polymorphism, rank-N types, and higher kinds | <span class="support-tag support-tag--current">Current</span> | [Types and kinds](04-types-and-kinds.md) |
| Local `forall` / `using` signatures | <span class="support-tag support-tag--partial">Partial</span> | Top-level signatures support full polymorphism and constraints; local `forall`/`using` annotations are not yet accepted. |
| Type classes (`signature`), instances, dictionaries, defaults | <span class="support-tag support-tag--current">Current</span> | Superclass entailment is explicit; state each needed constraint. [Chapter 07](07-modules-and-packages.md) |
| Type families, data families, `DataKinds`, promoted functions, and singletons | <span class="support-tag support-tag--current">Current</span> | Supported in both `seed/` and Stage 3 `compiler/`; associated type families inside `signature` declarations remain <span class="support-tag support-tag--planned">Coming soon</span>. [Chapter 07](07-modules-and-packages.md) |
| Dependent core: universes, Pi/Sigma, indexed families, rigid-index GADT refinement, erasure, positivity, `SizeOf`/`AlignOf`/`OffsetOf` | <span class="support-tag support-tag--current">Current</span> | Proofs and indices erase completely (`%0`); rigid-index GADT pattern refinement and compile-time ABI layout intrinsics work in both `seed/` and Stage 3. [Chapter 08](08-dependent-types-and-proofs.md) |
| First-class proof tactics (`by decide`, `omega`, `simp`, `grind`, `bv_decide`, `todo`), `Proof.orElse`, macro tactics | <span class="support-tag support-tag--current">Current</span> | Certificate-checked Presburger `omega`, terminating `simp`, Congruence Closure + Nelson-Oppen/Simplex `grind`, LRAT-certified `bv_decide`, manifest-tracked `by todo` (`--deny-todo`), and interactive LSP proof goal inspection with Stage 3 parity. [Chapter 08](08-dependent-types-and-proofs.md) |
| Refinements, `decide`, branch facts, flow-sensitive pattern guards, linear arithmetic | <span class="support-tag support-tag--current">Current</span> | [Refinements](06-refinements.md) |
| Effect rows, lexical capabilities (`Io r`, `#[capability]`, `Effect.Reader`), cross-call handlers (`Effect.Throw`) | <span class="support-tag support-tag--partial">Partial</span> | Generalized `#[capability]`, higher-rank `using`, type-parameterized effects, and cross-call tail-resumptive/abortive handlers work; non-tail-resumptive cross-call handlers and multi-shot resumptions remain deferred. [Chapter 09](09-effects-and-capabilities.md) |
| Stored effectful computations (`Comp {e} a`) | <span class="support-tag support-tag--planned">Coming soon</span> | Planned `Effect.Comp` wrapper; use explicit effectful closures or `Thunk {e} a` today. [Chapter 09](09-effects-and-capabilities.md) |
| Codata, `Later`, clocked `Later k`, guarded `corec` | <span class="support-tag support-tag--current">Current</span> | Syntactic `corec` and compositional clocked `Later k` (`laterPure`, `laterAp`, `laterFix`, `forceClock`). [Laziness and codata](11-laziness-and-codata.md) |
| Numbers: arbitrary-precision `Int`/`Nat`, fixed-width scalars, checked/wrapping/saturating ops | <span class="support-tag support-tag--current">Current</span> | [Numbers and primitives](05-numbers-and-primitives.md) |
| Refined floating-point predicates (NaN/infinity guards) | <span class="support-tag support-tag--planned">Coming soon</span> | Planned finite/range floating-point predicates. [Chapter 05](05-numbers-and-primitives.md) |
| Irrefutable function-argument patterns (`~p`) | <span class="support-tag support-tag--planned">Coming soon</span> | `~name` is currently the memo-binding form, not an irrefutable pattern. |
| Interned symbols (`Sym`), `Array`, `FixedArray`, `Tensor`, `Columnar`, forward/reverse AD (`jvp`/`vjp`) | <span class="support-tag support-tag--current">Current</span> | Shape-indexed arrays with Typed Array IR fusion across Metal, OpenCL, CUDA, HIP, WebGPU (WGSL), ISPC, and multicore CPU backends. [Data.Sym](../library/Data.Sym.md), [Data.Array](../library/Data.Array.md), [Data.Tensor](../library/Data.Tensor.md) |
| Rewrite rules, fusion, driving, CPR/CSR register returns, specialization reports | <span class="support-tag support-tag--current">Current</span> | Includes function-unfolding LRAT `rewrite ... justify verify` laws. [Rewrites and optimization](12-rewrites-and-optimization.md), [Type layout](24-type-layout.md) |
| Staging: `[|...|]`, splices, `quoteDecls`, hygienic expression & declaration macros, `data` imports | <span class="support-tag support-tag--current">Current</span> | [Staging and macros](14-staging-and-macros.md) |
| Temporal contracts, `machine` model checking, and `refines` | <span class="support-tag support-tag--partial">Partial</span> | Bounded explicit-state model checking (`always`, `deadlock_free`, `eventually`, `leads_to`, `recur`, `stable`), weak/strong fairness, symmetry reduction, POR, stuttering refinement (`refines` with strictly decreasing measures), `cinch model inspect\|trace\|dot`, and fair `MVar` discharge work (34/34 uncapped engine/protocol models); unbounded inductive proofs beyond `max_states` are <span class="support-tag support-tag--planned">Coming soon</span>. [Chapter 17](17-upgrades-and-temporal-contracts.md) |
| Compiler attributes (`#[...]`), `#[capability]`, `#[repr(C\|value\|niche\|packed\|align\|transparent\|uN)]`, `#[unpack]`/`#[nounpack]`, `#[multiversion]`, `#[bench]`, `#[trust-contract]` | <span class="support-tag support-tag--current">Current</span> | POD `#[repr(value)]` structs, `#[repr(niche)]`, and `FixedArray` work today; general multi-word `#[repr(unboxed)]` and checked `Represent` custom layout instances remain <span class="support-tag support-tag--planned">Coming soon</span>. [Chapter 23](23-attributes-and-pragmas.md) |
| Safety assertions and JPL profile | <span class="support-tag support-tag--current">Current</span> | [Safety assertions](22-safety-assertions-and-llvm.md) |

# Runtime, memory, and interop

| Feature | Status | Notes and guide |
| --- | --- | --- |
| Ownership, multiplicities (`%0`/`%1`/`%aff`/`%many`), regions, borrow checks | <span class="support-tag support-tag--current">Current</span> | [Ownership and memory](10-ownership-and-memory.md) |
| Reference-counted reclamation, stack allocation, leak/alloc diagnostics | <span class="support-tag support-tag--current">Current</span> | [Chapter 10](10-ownership-and-memory.md), [Chapter 25](25-allocators.md) |
| Thunks, `~` memo cells, black-hole and `Eval r` cycle checks | <span class="support-tag support-tag--current">Current</span> | [Laziness and codata](11-laziness-and-codata.md) |
| Structured concurrency: scopes, `spawn`, linear handles, cancellation | <span class="support-tag support-tag--current">Current</span> | [Concurrency and runtime](13-concurrency-and-runtime.md) |
| Software transactional memory (`TVar`, `atomically`, `retry`, `or-else`) and fair `MVar` | <span class="support-tag support-tag--current">Current</span> | [Effect.Stm](../library/Effect.Stm.md), [Effect.Concurrent.MVar](../library/Effect.Concurrent.MVar.md), [Chapter 13](13-concurrency-and-runtime.md) |
| Bounded channels, `select`, and `race` (`Effect.Channel`) | <span class="support-tag support-tag--current">Current</span> | Typed ownership-transferring bounded MPMC channels, split `Sender`/`Receiver`, atomic multi-channel `select`, and structured task `race`. [Chapter 13](13-concurrency-and-runtime.md) |
| Region-delimited arenas and typed byte budgets (`Effect.Arena`) | <span class="support-tag support-tag--current">Current</span> | `with-arena`, `with-arena-budget`, `arena-abort` with `O(1)` escape and static safety invariants. [Effect.Arena](../library/Effect.Arena.md), [Allocators](25-allocators.md) |
| Replaceable global allocators, `Heap r`, and proven allocation bounds | <span class="support-tag support-tag--planned">Coming soon</span> | [Allocators](25-allocators.md) |
| C FFI (`foreign import`/`export`), `#[byval]`/`#[sret]`, FFI preconditions & `#[trust-contract]`, `opaque`, `RawPtr` | <span class="support-tag support-tag--current">Current</span> | Refined `foreign import` parameters discharge at zero trust cost; refined external returns require audited `#[trust-contract]` (forbidden under `#[profile("jpl")]`). [FFI and primitives](15-ffi-layout-and-attributes.md) |
| Native C++17 bindings, exports, shared libraries, and Godot GDExtension | <span class="support-tag support-tag--current">Current</span> | `cinch cxx`, `cinch build --shared`, `--native-object`. [Chapter 01](01-using-the-compiler.md) |
| Inline `prim` bodies (`llvm`, `asm`), formal `verify-prims` (LRAT / `cvc5` Alethe) & `verify-codegen` | <span class="support-tag support-tag--current">Current</span> | Containment checking + AIG/CDCL/LRAT `KernelCert` verification (`Prim.SimdExt` 18/18, `Prim.Wide` 143/143, `Text.Crc64` 8/8) and LLVM translation validation (`SemGraph(Core) ⊑ SemGraph(LLVM)`). `clr` and `jvm` body families remain <span class="support-tag support-tag--planned">Coming soon</span>. [Chapter 15](15-ffi-layout-and-attributes.md) |
| Runtime CPU ISA detection, Clone-Then-Inline multiversioning (`#[multiversion]`), & JIT slot patching | <span class="support-tag support-tag--current">Current</span> | 23-bit ISA registry (`cinch_cpu_features()`, ARM64 SME2/SVE2/SHA3/AES + x86-64 AVX-512/VAES/VPCLMULQDQ/SHA-NI), two-layer `SIGILL` soundness, `CINCH_CPU_FEATURES` override, and ORC LLJIT host-ISA specialization / atomic `musttail` slot hot-patching with Stage 3 parity. [Chapter 19](19-targets-and-components.md) |
| Pure-Cinch IR & binary codegen auditing (`Engine.Audit`) and statistical benchmarking (`Effect.Benchmark`) | <span class="support-tag support-tag--current">Current</span> | Zero-external-tool LLVM IR + Mach-O ARM64 / ELF64 ARM64 & x86-64 register-spill auditor (`Data.MachO`, `Data.Elf`) and Criterion-style statistical benchmarking library. |
| Runtime upgrades (`upgrade`, migrations, versioned dispatch) | <span class="support-tag support-tag--partial">Partial</span> | Checking and runtime activation work; a service/bundle CLI workflow is <span class="support-tag support-tag--planned">Coming soon</span>. [Chapter 17](17-upgrades-and-temporal-contracts.md) |
| Direct syscall layer (`Prim.Sys`, `Prim.Sys.Io`) | <span class="support-tag support-tag--partial">Partial</span> | Native backends cover Darwin (`libSystem`/`kqueue`), Linux (inline asm across all 13 arches), FreeBSD/NetBSD/DragonFlyBSD (direct inline asm `Prim.Sys.Bsd` + `kqueue`), OpenBSD/illumos/Solaris/AIX (`Prim.Sys.Posix` + `Prim.Sys.Io.Posix`), and Windows UCRT (`Prim.Sys.Windows`). `Prim.Sys.Io.Windows` (Winsock2) currently falls back to `Portable`. See the [38-target compatibility matrix](19-targets-and-components.md#platform-compatibility-matrix). |

# Targets, tooling, and packages

| Feature | Status | Notes and guide |
| --- | --- | --- |
| `check`, `emit-ir`, `emit-object`, `build`, `run`, `core` | <span class="support-tag support-tag--current">Current</span> | [Using the compiler](01-using-the-compiler.md) |
| Cross-compilation targets (38 triples: macOS, Linux, FreeBSD, OpenBSD, NetBSD, DragonFlyBSD, illumos, Solaris, Windows, AIX, `wasm32`, `wasm64`) | <span class="support-tag support-tag--partial">Partial</span> | `check`, `emit-ir`, and `emit-object` (verified via `llc -filetype=obj` with Seed + Stage 3 parity) work for all 38 triples on any host. Live execution is verified on 8 targets (`darwin-arm64`, `freebsd-arm64`, 5 Linux arches, `wasm32`); foreign native `build` requires `--runtime-archive` and cross `CINCH_CLANG`. See the [platform compatibility matrix](19-targets-and-components.md#platform-compatibility-matrix). |
| WASI streams and WIT canonical-ABI component adapters | <span class="support-tag support-tag--api">API only</span> | Available through compiler library APIs; component packaging CLI is <span class="support-tag support-tag--planned">Coming soon</span>. [Chapter 19](19-targets-and-components.md) |
| Host/target profile separation and conditional imports/declarations (`when`) | <span class="support-tag support-tag--current">Current</span> | Remote target evaluation for foreign compile-time macros is <span class="support-tag support-tag--planned">Coming soon</span>. [Chapter 07](07-modules-and-packages.md) |
| Documentation tooling (`extract`, `render`, `html`, `search`, `lookup`, `index`, `test`) | <span class="support-tag support-tag--current">Current</span> | Hoogle-style CLI & web search plus Hackage-style HTML output. [Chapter 28](28-documentation.md) |
| Interactive REPL (`cinch repl`) | <span class="support-tag support-tag--current">Current</span> | Full-screen TUI, completion, project reload, native probes. [Chapter 26](26-repl.md) |
| Language server (`cinch lsp`) | <span class="support-tag support-tag--current">Current</span> | Diagnostics, hover, definition, completion, semantic tokens, and interactive proof goal inspection (with Stage 3 self-hosted parity) over stdio. [Chapter 27](27-language-server.md) |
| JIT execution (`cinch jit`) | <span class="support-tag support-tag--api">API only</span> | Requires building with `--features jit`; includes live host-ISA specialization and atomic `musttail` dispatch-slot replacement. |
| Incremental declaration-level recheck | <span class="support-tag support-tag--api">API only</span> | Used internally by REPL/LSP and library APIs; no batch `--watch` mode yet. [Chapter 18](18-artifacts-and-incremental.md) |
| Package management (`cinch pkg add\|install\|info\|publish\|verify`) | <span class="support-tag support-tag--current">Current</span> | Registry, path, and git packages with L1 SLSA provenance; L2 builder trust and VSAs are <span class="support-tag support-tag--planned">Coming soon</span>. [Chapter 29](29-package-management.md) |
| Native link plans (`link`, `local_link`, `--print-link-plan`, `pkg-config`) | <span class="support-tag support-tag--partial">Partial</span> | macOS and Linux linkers work; Windows `import_libs`/`dll_dirs` are <span class="support-tag support-tag--planned">Coming soon</span>. |
| Self-hosted Cinch compiler (`compiler/`) | <span class="support-tag support-tag--current">Current</span> | 73 `Cinch.*.cinch` modules reaching a byte-for-byte Stage 2/Stage 3 fixed point, with Stage 3 parity across tactics, LSP proof goals, `SizeOf`/`AlignOf`/`OffsetOf`, rigid-index GADTs, AD, and multi-tier wide-ISA multiversioning. |

# Manual map by subsystem

| Subsystem | User's guide chapters |
| --- | --- |
| Core language, types, and proofs | [04 · Types](04-types-and-kinds.md), [06 · Refinements](06-refinements.md), [08 · Dependent proofs](08-dependent-types-and-proofs.md), [10 · Ownership](10-ownership-and-memory.md), [17 · Upgrades](17-upgrades-and-temporal-contracts.md) |
| Surface syntax and grammar | [02 · Lexical](02-lexical-structure.md), [03 · Expressions](03-expressions-and-patterns.md) |
| Modules, staging, and builds | [07 · Modules](07-modules-and-packages.md), [14 · Staging](14-staging-and-macros.md), [18 · Artifacts](18-artifacts-and-incremental.md), [29 · Packages](29-package-management.md) |
| Numbers and primitives | [05 · Numbers and primitives](05-numbers-and-primitives.md), [20 · Compiler vocabulary](20-compiler-vocabulary.md) |
| Memory, allocators, and laziness | [10 · Ownership and memory](10-ownership-and-memory.md), [11 · Laziness and codata](11-laziness-and-codata.md), [25 · Allocators](25-allocators.md) |
| Effects, sequencing, and concurrency | [09 · Effects and capabilities](09-effects-and-capabilities.md), [13 · Concurrency and runtime](13-concurrency-and-runtime.md) |
| FFI, attributes, and layout | [15 · FFI](15-ffi-layout-and-attributes.md), [22 · Safety assertions](22-safety-assertions-and-llvm.md), [23 · Attributes](23-attributes-and-pragmas.md), [24 · Type layout](24-type-layout.md) |
| Optimization and runtime evolution | [12 · Optimization](12-rewrites-and-optimization.md), [17 · Upgrades](17-upgrades-and-temporal-contracts.md) |
| Targets, SIMD, and WebAssembly | [19 · Targets and components](19-targets-and-components.md) |
| Developer tooling | [01 · CLI](01-using-the-compiler.md), [21 · Diagnostics](21-editors-and-diagnostics.md), [26 · REPL](26-repl.md), [27 · LSP](27-language-server.md), [28 · Documentation](28-documentation.md) |
