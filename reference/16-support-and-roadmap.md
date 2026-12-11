# Current support and roadmap

This matrix summarizes what the **Rust compiler** (`seed/`) and self-hosted compiler (`compiler/`) implement today, where partial boundaries lie, and which specified features remain planned.

# Support labels

| Label | Meaning |
| --- | --- |
| <span class="support-tag support-tag--current">Current</span> | Implemented and usable end to end. |
| <span class="support-tag support-tag--partial">Partial</span> | A defined subset works; current limits are noted inline. |
| <span class="support-tag support-tag--api">API only</span> | Available through Rust library APIs or optional Cargo features without a default CLI workflow. |
| <span class="support-tag support-tag--planned">Coming soon</span> | Specified design direction not yet implemented. |

# Language and type system

| Feature | Status | Notes and guide |
| --- | --- | --- |
| Values, functions, `data` records and variants, `letrec`, strict evaluation | <span class="support-tag support-tag--current">Current</span> | Unified `data` syntax covers records and ADTs. [Expressions and patterns](03-expressions-and-patterns.md) |
| Exhaustive pattern coverage with guards | <span class="support-tag support-tag--current">Current</span> | Missing constructors fail compilation; failing guards fault at runtime (exit 70). [Chapter 03](03-expressions-and-patterns.md) |
| Top-level polymorphism, optional `forall`, `@T` application, rank-N types, higher kinds | <span class="support-tag support-tag--current">Current</span> | Unconstrained binders generalize in left-to-right occurrence order. [Types and kinds](04-types-and-kinds.md) |
| Local `forall` / `=>` signatures | <span class="support-tag support-tag--partial">Partial</span> | Top-level signatures support full polymorphism and constraints; local `forall`/`=>` annotations are not yet accepted. |
| Type classes (`signature`), default-implicit `instance`, dictionaries, defaults | <span class="support-tag support-tag--current">Current</span> | Unnamed `instance` is implicit by default; use `named instance` for explicit dictionaries. [Chapter 07](07-modules-and-packages.md) |
| Type families, `open data` / `extend`, associated `type` in `signature`, singletons | <span class="support-tag support-tag--current">Current</span> | Package- and world-scoped `open data` seal cleanly across builds. [Chapter 07](07-modules-and-packages.md), [Chapter 14](14-staging-and-macros.md) |
| Dependent core: universes, Pi/Sigma, indexed families, GADT refinement, erasure, layout intrinsics | <span class="support-tag support-tag--current">Current</span> | Proofs and indices erase (`%0`); `SizeOf`/`AlignOf`/`OffsetOf` work in both compilers. [Chapter 08](08-dependent-types-and-proofs.md) |
| First-class proof tactics (`by decide`, `omega`, `simp`, `grind`, `bv_decide`, and more) | <span class="support-tag support-tag--current">Current</span> | Certificate-checked arithmetic, simplification, congruence/SMT, and bitvector tactics, plus LSP goal inspection. [Chapter 08](08-dependent-types-and-proofs.md) |
| Refinements (`{ x: T \| P }`), `decide`, branch facts, narrowing, linear arithmetic | <span class="support-tag support-tag--current">Current</span> | [Refinements](06-refinements.md) |
| Native concrete optics (`.field`, `.Ctor`, `.[]`, `>>>`) | <span class="support-tag support-tag--current">Current</span> | Kind-indexed `Optic` / `IxOptic` without Van Laarhoven closure overhead. [Chapter 03](03-expressions-and-patterns.md) |
| Effect rows (`[E]`), `[IO r]`, `#[capability]`, and `<-?` sequencing | <span class="support-tag support-tag--partial">Partial</span> | Inline `handle ... with Eff` blocks (tail-resumptive, abortive, non-tail-resumptive, and `#[multishot]`) work across calls; cross-call dispatch for first-class `handler Eff` values and handler specialization remain <span class="support-tag support-tag--planned">Coming soon</span>. [Chapter 09](09-effects-and-capabilities.md) |
| Default totality, `#[decreases]`, and non-viral `#[diverges]` | <span class="support-tag support-tag--current">Current</span> | Functions are total by default; `#[diverges]` tracks transitively in `.cpk`. [Chapter 09](09-effects-and-capabilities.md) |
| Codata, `Later`, clocked `Later k`, guarded `corec` | <span class="support-tag support-tag--current">Current</span> | Syntactic `corec` and clocked `Later k` (`laterPure`, `laterAp`, `laterFix`, `forceClock`). [Laziness and codata](11-laziness-and-codata.md) |
| Numbers: arbitrary-precision `Int`/`Nat`, fixed-width scalars, checked/wrapping/saturating ops | <span class="support-tag support-tag--current">Current</span> | [Numbers and primitives](05-numbers-and-primitives.md) |
| Floating-point refinements (`NotNaN`, `Finite`, `InRange`) and rounding proofs | <span class="support-tag support-tag--partial">Partial</span> | `data/float` finite/NaN/range refinements and total `InRange` conversions work today; general IEEE-754 rounding and arithmetic error-bound proofs remain <span class="support-tag support-tag--planned">Coming soon</span>. [Refinements](06-refinements.md#floating-point-refinements) |
| Irrefutable function-argument patterns (`~p`) | <span class="support-tag support-tag--planned">Coming soon</span> | `~name` is currently the memo-binding form, not an irrefutable pattern. |
| Interned symbols (`data/symbol`), arrays (`data/array`, `data/tensor`), and AD | <span class="support-tag support-tag--current">Current</span> | Shape-indexed arrays with automatic loop fusion across GPU and multicore CPU backends. [Chapter 19](19-targets-and-components.md) |
| Proof-guided `#[rewrite]` / `compiler/RewriteRule`, law harvesting, fusion, CPR/CSR | <span class="support-tag support-tag--current">Current</span> | `signature` equality laws feed both `by simp` and Core simplification. [Rewrites and optimization](12-rewrites-and-optimization.md), [Type layout](24-type-layout.md) |
| Relational metaprogramming (`meta rule`, `quote-*`, `snapshot`) and `WrapFn` wrapping | <span class="support-tag support-tag--current">Current</span> | Convergent compile-time queries, relational deriving, interprocedural taint analysis (IFDS), and safe function wrapping. [Metaprogramming and wrapping](14-staging-and-macros.md) |
| Temporal contracts, `machine` model checking, `#[invariant]`, `#[liveness]`, `#[refines]` | <span class="support-tag support-tag--partial">Partial</span> | Bounded explicit-state model checking, fairness, symmetry/POR, stuttering refinement, `cinch model`, and fair `MVar` discharge work; unbounded inductive proofs beyond `max_states` are <span class="support-tag support-tag--planned">Coming soon</span>. [Chapter 17](17-upgrades-and-temporal-contracts.md) |
| Compiler attributes (`#[repr(...)]`, `#[unpack]`, `#[multiversion]`, `#[trust-contract]`) | <span class="support-tag support-tag--current">Current</span> | `#[repr(value)]`, `#[repr(niche)]`, and `#[repr(unboxed)]` work; custom `Represent` layout instances remain <span class="support-tag support-tag--planned">Coming soon</span>. [Chapter 23](23-attributes-and-pragmas.md) |
| Safety assertions (`#[no-alloc]`, `#[no-instrument]`, `#[constant-time]`) and `#![profile("jpl")]` | <span class="support-tag support-tag--current">Current</span> | [Safety assertions](22-safety-assertions-and-llvm.md) |

# Runtime, memory, and interop

| Feature | Status | Notes and guide |
| --- | --- | --- |
| Ownership, multiplicities (`%0`/`%1`/`%aff`/`%many`), regions, borrow checks | <span class="support-tag support-tag--current">Current</span> | [Ownership and memory](10-ownership-and-memory.md) |
| Perceus reference counting, stack allocation, leak/alloc diagnostics | <span class="support-tag support-tag--current">Current</span> | [Chapter 10](10-ownership-and-memory.md), [Chapter 25](25-allocators.md) |
| Deferred computations (`[] a`/`[E] a`), `~` memo cells, `Eval r` cycle checks | <span class="support-tag support-tag--current">Current</span> | [Laziness and codata](11-laziness-and-codata.md) |
| Structured concurrency: scopes, `spawn`, `Cancel r` checkpoints, dischargeable `[Blocking]` | <span class="support-tag support-tag--current">Current</span> | `#[diverges]` tasks require explicit cancellation checkpoints; `run-blocking*` discharges `[Blocking]`. [Concurrency and runtime](13-concurrency-and-runtime.md) |
| Software transactional memory (`effect/stm`) and fair `MVar` (`effect/concurrent/mvar`) | <span class="support-tag support-tag--current">Current</span> | `do (Stm)` local sequencing and FIFO-fair `MVar` handoffs. [Chapter 13](13-concurrency-and-runtime.md) |
| Bounded channels, `select`, and `race` (`effect/channel`) | <span class="support-tag support-tag--current">Current</span> | Linear ownership transfer, atomic `select`, and structured `race`. [Chapter 13](13-concurrency-and-runtime.md) |
| Region-delimited arenas and typed byte budgets (`effect/arena`) | <span class="support-tag support-tag--current">Current</span> | `with-arena`, `with-arena-budget`, and `arena-abort` with `O(1)` escape. [Allocators](25-allocators.md) |
| Replaceable global allocators, `Heap r`, and proven allocation bounds | <span class="support-tag support-tag--planned">Coming soon</span> | [Allocators](25-allocators.md) |
| C FFI (`foreign import`/`export`), `Direct` exports, `#[byval]`/`#[sret]`, `#[trust-contract]` | <span class="support-tag support-tag--current">Current</span> | Refined imports discharge at zero trust cost; refined external returns require audited `#[trust-contract]`. [FFI and primitives](15-ffi-layout-and-attributes.md) |
| Native C++17 bindings, exports, shared libraries, and Godot GDExtension | <span class="support-tag support-tag--current">Current</span> | `cinch cxx`, `cinch build --shared`, `--native-object`. [Chapter 01](01-using-the-compiler.md) |
| Inline `prim` bodies (`llvm`, `asm`), `verify-prims` & `verify-codegen` | <span class="support-tag support-tag--current">Current</span> | Containment checking plus formal verification of `prim/simd-ext`, `prim/wide`, and `text/crc64`. `clr` and `jvm` families remain <span class="support-tag support-tag--planned">Coming soon</span>. [Chapter 15](15-ffi-layout-and-attributes.md) |
| Runtime CPU ISA detection, `#[multiversion]`, & JIT slot patching | <span class="support-tag support-tag--current">Current</span> | 23-bit ISA registry, `SIGILL`-safe dispatch, and ORC LLJIT slot hot-patching. [Chapter 19](19-targets-and-components.md) |
| Pure-Cinch IR & binary codegen auditing (`engine/audit`) and `effect/benchmark` | <span class="support-tag support-tag--current">Current</span> | Native LLVM IR + `data/mach-o` / `data/elf` register-spill auditor and benchmarking library. |
| Runtime upgrades (`instance Upgrade` + `meta rule` + `effect/evolution`) | <span class="support-tag support-tag--partial">Partial</span> | Checking and runtime activation work; a service/bundle CLI workflow is <span class="support-tag support-tag--planned">Coming soon</span>. [Chapter 17](17-upgrades-and-temporal-contracts.md) |
| Direct syscall layer (`prim/sys`, `prim/sys/io`) | <span class="support-tag support-tag--partial">Partial</span> | Native backends cover Darwin, Linux, BSD, POSIX, and Windows UCRT; Windows I/O falls back to the portable backend. [Platform compatibility matrix](19-targets-and-components.md#platform-compatibility-matrix) |

# Targets, tooling, and packages

| Feature | Status | Notes and guide |
| --- | --- | --- |
| Core CLI (`check`, `fix`, `build`, `run`, `test`, `meta`, and IR/object emission) | <span class="support-tag support-tag--current">Current</span> | Includes SARIF diagnostics (`--format sarif`) and Core IR inspection (`cinch core`). [Using the compiler](01-using-the-compiler.md), [Metaprogramming and wrapping](14-staging-and-macros.md) |
| Cross-compilation targets (38 triples across macOS, Linux, BSD, illumos, Solaris, Windows, AIX, Wasm) | <span class="support-tag support-tag--partial">Partial</span> | `check`, `emit-ir`, and `emit-object` work for all 38 triples with Stage 3 parity; foreign native `build` requires `--runtime-archive` and cross `CINCH_CLANG`. [Platform compatibility matrix](19-targets-and-components.md#platform-compatibility-matrix) |
| WASI streams and WIT canonical-ABI component adapters | <span class="support-tag support-tag--api">API only</span> | Available through compiler library APIs; component packaging CLI is <span class="support-tag support-tag--planned">Coming soon</span>. [Chapter 19](19-targets-and-components.md) |
| Host/target profile separation and `#[when(...)]` over `meta/target` | <span class="support-tag support-tag--current">Current</span> | Remote target evaluation for foreign external snapshots is <span class="support-tag support-tag--planned">Coming soon</span>. [Chapter 07](07-modules-and-packages.md) |
| Documentation tooling (`cinch doc extract\|render\|html\|search\|lookup\|index\|test`) | <span class="support-tag support-tag--current">Current</span> | Hoogle-style CLI & web search plus Hackage-style HTML output. [Chapter 28](28-documentation.md) |
| Interactive REPL (`cinch repl`) | <span class="support-tag support-tag--current">Current</span> | TUI, completion, project reload, and canonical quantifier display. [Chapter 26](26-repl.md) |
| Language server (`cinch lsp`) | <span class="support-tag support-tag--current">Current</span> | Optic completion, `meta/elab-info` infoview, `#[lsp-badge]` inlays, CodeLenses, and verified quick-fixes. [Chapter 27](27-language-server.md) |
| JIT execution (`cinch jit`) | <span class="support-tag support-tag--api">API only</span> | Requires `--features jit`; includes live host-ISA specialization and atomic dispatch replacement. |
| Incremental declaration-level recheck | <span class="support-tag support-tag--api">API only</span> | Powers REPL/LSP and library APIs; batch `--watch` mode lives in [Chapter 32](32-file-watching.md). [Chapter 18](18-artifacts-and-incremental.md) |
| Package management (`cinch pkg add\|install\|info\|publish\|verify`) | <span class="support-tag support-tag--current">Current</span> | `.cpk` v1 (`CINCHPK1`) binary interfaces and `meta_plugins` capability allowlists; L2 SLSA builder trust and VSAs are <span class="support-tag support-tag--planned">Coming soon</span>. [Chapter 29](29-package-management.md) |
| Native link plans (`link`, `local_link`, `--print-link-plan`, `pkg-config`) | <span class="support-tag support-tag--partial">Partial</span> | macOS and Linux linkers work; Windows `import_libs`/`dll_dirs` are <span class="support-tag support-tag--planned">Coming soon</span>. |
| Self-hosted Cinch compiler (`compiler/`) | <span class="support-tag support-tag--current">Current</span> | 184 `cinch/*.cinch` modules that compile themselves to identical binaries across bootstrap stages and match the Rust compiler test suite. |

# Manual map by subsystem

| Subsystem | User's guide chapters |
| --- | --- |
| Core language, types, and proofs | [04 · Types](04-types-and-kinds.md), [06 · Refinements](06-refinements.md), [08 · Dependent proofs](08-dependent-types-and-proofs.md), [10 · Ownership](10-ownership-and-memory.md), [17 · Upgrades](17-upgrades-and-temporal-contracts.md) |
| Surface syntax and grammar | [02 · Lexical](02-lexical-structure.md), [03 · Expressions](03-expressions-and-patterns.md) |
| Modules, metaprogramming, and builds | [07 · Modules](07-modules-and-packages.md), [14 · Metaprogramming](14-staging-and-macros.md), [18 · Artifacts](18-artifacts-and-incremental.md), [29 · Packages](29-package-management.md) |
| Numbers and primitives | [05 · Numbers and primitives](05-numbers-and-primitives.md), [20 · Compiler vocabulary](20-compiler-vocabulary.md) |
| Memory, allocators, and laziness | [10 · Ownership and memory](10-ownership-and-memory.md), [11 · Laziness and codata](11-laziness-and-codata.md), [25 · Allocators](25-allocators.md) |
| Effects, sequencing, and concurrency | [09 · Effects and capabilities](09-effects-and-capabilities.md), [13 · Concurrency and runtime](13-concurrency-and-runtime.md) |
| FFI, attributes, and layout | [15 · FFI](15-ffi-layout-and-attributes.md), [22 · Safety assertions](22-safety-assertions-and-llvm.md), [23 · Attributes](23-attributes-and-pragmas.md), [24 · Type layout](24-type-layout.md) |
| Optimization and runtime evolution | [12 · Optimization](12-rewrites-and-optimization.md), [17 · Upgrades](17-upgrades-and-temporal-contracts.md) |
| Targets, SIMD, and WebAssembly | [19 · Targets and components](19-targets-and-components.md) |
| Developer tooling | [01 · CLI](01-using-the-compiler.md), [21 · Diagnostics](21-editors-and-diagnostics.md), [26 · REPL](26-repl.md), [27 · LSP](27-language-server.md), [28 · Documentation](28-documentation.md) |
