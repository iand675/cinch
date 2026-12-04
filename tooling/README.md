# Cinch build, verification, and editor tooling (`tooling/`)

`tooling/` houses the bootstrap orchestration scripts, profiling/benchmark drivers, Nix binary-cache derivations, Tree-sitter grammars for Cinch and Cinch Core, the standalone LSP launcher, and editor integrations.

## Directory overview

| Path | Purpose |
| --- | --- |
| `bootstrap.sh` | Four-stage self-hosting ladder driver (`build`, `smoke`, `check`, `status`, `hydrate`), backed by `tools/cinch-bootstrap` |
| `shard-ir.sh` | Deterministic LLVM IR splitter for parallel Clang compilation and linking |
| `module-build.sh` | Fast incremental, per-module parallel builder for `compiler/*.cinch` |
| `verify-bootstrap.sh` | Frozen-snapshot end-to-end verification across compiler, runtime, tooling, and Stage 3 |
| `run-bootstrap-ladder.sh` | Type-checks `compiler/*.cinch` modules or runs individual `compiler/programs/Run.*.cinch` rungs |
| `run-stage-targets.sh` | Routes portable Rust integration suites through a staged Cinch compiler; `--filter TEST` selects a focused test |
| `check-compiler-layout.sh` | Guards `compiler/` top-level layout, evidence categories, and stale path references |
| `profile-build.sh`, `bench-compiler.sh` | Stage build profiler and compiler latency regression harness |
| `stdlib-bench.sh`, `stdlib-bench-compare.sh` | Native standard-library benchmark driver and paired interleaved comparison tool |
| `base32-bench.sh`, `compare-base32-encoding.sh` | Base32 benchmark and comparison with byte-frozen source closures |
| `generate-html-entities.sh`, `render-pem-consumer.sh`, `render-pem-kernels.sh` | Reproducible generated tables and corpus consumers |
| `build_base_artifact.sh` | Builds and admits a current-source base library receipt for staged tests |
| `generate_unicode_tables.sh`, `generate_unicode_names.sh` | Native Unicode model/source generation and freshness checks |
| `audit-stdlib-surface.sh` | Audits `design/stdlib-surface.json` against a reference Go SDK |
| `cinch-nightly`, `nightly-release.md` | Native Stage 3 nightly binary verification and GitHub prerelease publisher |
| `nix/` | Offline Rust tool packages and cacheable compiler ladder derivations; see [`nix/README.md`](nix/README.md) |
| `tree-sitter-cinch/` | Tree-sitter grammar and external scanner (`src/scanner.c`) for `.cinch` surface syntax |
| `tree-sitter-cinch-core/` | Tree-sitter grammar for textual `.core` files (`design/core-output.md` section 10) |
| `editors/` | Integrations for Vim/Neovim, Emacs, Sublime Text, VS Code/Cursor, and Zed |
| `lsp-driver/` | Standalone Cargo binary launching `cinch::lsp::LspServer::run` over stdio |
| `check-grammar-drift.sh`, `check-real-files-parse.sh` | Tree-sitter regeneration, corpus assertions, and whole-tree parse checks |
| `tests/` | Tool integration fixtures and standalone historical experiment tests; native bootstrap regression suites live in `tools/cinch-bootstrap/tests/` |

---

## Bootstrap builds, sharding, and PGO

### Parallel sharded linking
Above `-j 1`, the Rust bootstrap driver splits each stage's monolithic `.ll` file into `K` balanced shards grouped by module prefix (keeping `.app`/`.clo`/`.blk`/`.dec<N>`/`#tail` companions together), compiles shards in parallel, and links them in deterministic shard order:

```sh
CINCH_HEAP_LIMIT=2G tooling/bootstrap.sh build --stage 3 -j 2
```

`-j` (or `CINCH_BOOTSTRAP_JOBS`, defaulting to half the machine's cores) is recorded as a stage input; `-j 1` compiles a single translation unit. Because the split is a pure function of IR text and `K`, Stage 2 and Stage 3 remain byte-identical. Stage 1 uses `shard-ir.sh` as a `CINCH_CLANG` wrapper around the pinned Rust seed's link.

### Profile-guided stage compilers (PGO)
Stages 2 and 3 link with PGO by default (`--no-pgo` or `CINCH_BOOTSTRAP_PGO=0` disables; `--pgo-seed` opts Stage 1 in):

```sh
CINCH_HEAP_LIMIT=2G tooling/bootstrap.sh build --stage 3
CINCH_HEAP_LIMIT=2G tooling/bootstrap.sh build --stage 3 --no-pgo
```

Profiles train on the `Text.{Lex,Scan,Parse,Json,Builder}` toolkit workload, merge with `llvm-profdata`, and cache under `build/bootstrap/pgo/` keyed by compiler source, workload, `llvm-profdata`, and IR digests. Shards compile from content-addressed paths (`build/bootstrap/shards/<ir-digest>/`) so Clang's path-sensitive PGO matching preserves byte-identical Stage 2 and Stage 3 binaries.

### Fast development builds
For iterating on `compiler/*.cinch` without a full audited ladder (not a substitute for `tooling/bootstrap.sh check`):

```sh
# Sharded dev stage build with content-addressed shard cache
tooling/bootstrap.sh build --stage 2 --dev

# Incremental per-module parallel build
tooling/module-build.sh --builder build/bootstrap/stage3/cinch --out build/modules -j 2
tooling/run-stage-targets.sh --compiler build/modules/cinch --out build/dev-evidence --allow-dirty ownership lattice
```

Missing specialization roots discovered during modular builds are recorded in `<out>/discovered-roots.json` and can be added to `compiler/pins/module-object-roots.json`.

### Selected-stage library authority
Staged tests export `CINCH_TEST_LIBRARY_IR` and `CINCH_TEST_LIBRARY_IR_SHA256` only after admitting the exact provider identity recorded by the selected stage. The absolute LLVM path and lowercase digest come from that receipt, not inherited environment settings.

A selected current-artifact epoch is immutable: its retained compiler, base source/package closure, roots, object, LLVM IR, runtime, configuration, and interface ABI must still match the stage receipt. Its source fingerprint is authenticated producer provenance, not a new proof that today's checkout contains the producer's full compiler-source closure. A later provider cannot replace it, even when some output bytes match. Normal current-source artifact admission remains strict about today's source tree.

Foreign target libraries are rebuilt with that same admitted producer, retained base package, roots, and root-source variant. The cross receipt binds object, LLVM IR, interface package, configuration, actual target ABI, and producer identity; neither a mutable seed pin nor a native-target fallback supplies missing authority.

The `typed_mutation_installed` and `bootstrap_native_dictionary_evaluator`
targets additionally receive `CINCH_TYPED_MUTATION_STAGED` and
`CINCH_TYPED_MUTATION_INTERFACES` from the same admitted stage selection.
These identify the raw selected compiler and its closed interface manifest:
pure `mutate --verify` does not need the object-emission wrapper. Other targets
and Cargo prebuilds receive neither variable; inherited values cannot select a
different compiler or provider.

---

## Profiling and latency checks

### Build profiler (`profile-build.sh`)
Measures chain wall/frontend/Clang `-ftime-trace` times, single-file `check`/`emit-ir` latency with `sample` profiles, stage target suites, and shard scaling sweeps (`many-small`, `wide-graph`, `deep-chain`, `huge-module`):

```sh
tooling/profile-build.sh all
tooling/profile-build.sh chain --stage 3
tooling/profile-build.sh check examples/source/01-bounded-index.cinch --repeat 7
tooling/profile-build.sh sweep --jobs 1 2
```

### Compiler latency harness (`bench-compiler.sh`)
Compares two compilers across `hello` (cold/warm store), `graph`, `symbols`, and `self` workloads (default 15% CPU tolerance):

```sh
tooling/bench-compiler.sh --compiler /path/to/stage3/cinch \
  --bundle /path/to/stage1/compiler.cinch \
  --workloads hello graph symbols self > baseline.json

tooling/bench-compiler.sh --compiler /path/to/candidate/stage3/cinch \
  --bundle /path/to/stage1/compiler.cinch \
  --workloads hello graph symbols self --baseline baseline.json
```

The supported commands use Rust `std` tools plus shell (Node for the existing
website tooling), with no Python interpreter dependency. Nix exposes the native
tools directly and `devenv` installs them; without Nix, launchers build offline
with Cargo. Bootstrap tool tests run with
`cargo test --offline --manifest-path tools/cinch-bootstrap/Cargo.toml -j 2`.

Historical one-off archive, fixture-generator, profiling and per-feature
qualification scripts remain Python. They are not called by the supported
bootstrap, staged test, release, gate, conformance or benchmark commands.
`bench_stdlib.py` is only a shared source/closure helper for those retained
experiments; its former command-line runner is now `stdlib-bench.sh`.

### Coverage cutover

The former aggregate Python tests now run as native suites:
`cinch-unicode-tools` covers Unicode import/model/source equality and UTF-8
corpora; `cinch-base32-bench` covers byte-frozen cyclic source closures;
`cinch-tooling` covers HTML packing, PEM corpus reproduction, SDK audit admission,
incremental builds, editor structures and frozen-verification integrity.

Two obsolete textual assertions were deliberately deleted: the hard-coded
inline-LLVM module-name list and the 16-line/no-branch source-shape limit.
They contradicted accepted SIMD kernels. The aggregate compiler gate retains
real `prim_verify_engine_ext`, `prim_atomic`, `prim_sys_io` memory-contract/TCB
admission and `engine_codegen_audit` emitted-LLVM/native checks. The frozen
verifier also runs the maintained formal wave sweep, primitive proofs and
codegen audits; no broader source allowlist replaces those checks.

The five staged incremental process cases remain native tests, including
ownership in optimized, RC-debug and concurrent modes. SSA frame-slot names
and the presence of one particular arena-entry call are not behavioral
contracts. Those runs instead require real numeric allocation reports and
zero live/leaked owners; concurrent heap reports need not contain arena fields.

---

## Tree-sitter grammars and checks

Generated parser files (`src/parser.c`, `src/grammar.json`, `src/node-types.json`) are intentionally not committed. The drift check always regenerates from `grammar.js` before running corpus assertions:

```sh
tooling/check-grammar-drift.sh            # surface grammar (tree-sitter-cinch)
tooling/check-grammar-drift.sh --core     # Core grammar (tree-sitter-cinch-core)
tooling/check-real-files-parse.sh --core  # parse Core samples/goldens with zero ERROR nodes
tooling/check-real-files-parse.sh --surface
```

- **Surface grammar (`tree-sitter-cinch/`):** targets [`specifications/surface-syntax-and-grammar.md`](../specifications/surface-syntax-and-grammar.md) and [`specifications/surface-grammar-local-amendments.md`](../specifications/surface-grammar-local-amendments.md). `src/scanner.c` ports `seed/src/lexer.rs` and `seed/src/layout.rs` to handle context-sensitive rules (kebab-case dashes vs minus, negative literals, `'a'` vs `'sym`, `$` operator runs, layout blocks, and balanced verbatim fragments). Comments stay scanner trivia so the LSP highlights them via semantic tokens.
- **Core grammar (`tree-sitter-cinch-core/`):** scannerless grammar targeting [`design/core-output.md`](../design/core-output.md) sections 4 and 10 (`source.cinch-core`, `.core`, `core 1` file signature, `--` line comments as named `comment` nodes).

### Known surface-grammar gaps
- Tree-sitter cannot reproduce two hard lexer rejections: tabs in indentation and newlines between `#[` and an attribute name.
- `check-real-files-parse.sh --surface` still reports parse errors on prelude files using newer refinement syntax not yet added to `grammar.js`.

---

## Language server and editors

`cinch lsp` runs the stdio JSON-RPC language server directly; `lsp-driver/` exposes the same entry point as a small standalone binary (`cargo run --manifest-path tooling/lsp-driver/Cargo.toml --release`).

Every editor integration under `editors/` supports both `.cinch` (`cinch`) and `.core` (`cinch-core`):

| Editor | Location | Validation check |
| --- | --- | --- |
| Vim / Neovim | `editors/vim/` | `tooling/editors/vim/test/run.sh [vim\|nvim]` |
| Emacs | `editors/emacs/` | `tooling/editors/emacs/test/run.sh <emacs>` |
| Sublime Text | `editors/sublime/` | `tooling/editors/sublime/test/check.sh` |
| VS Code / Cursor | `editors/vscode/` | `node tooling/editors/vscode/test/check.mjs` |
| Zed | `editors/zed/` | `tooling/editors/zed/test/check.sh` |

### Installing the Zed dev extension

```sh
cargo build --release --manifest-path seed/Cargo.toml
tooling/editors/zed/sync-grammar.sh
```

Then in Zed: `zed: extensions` -> `Install Dev Extension` -> select `tooling/editors/zed`. Enable combined semantic tokens so LSP highlights comments and resolved symbols alongside Tree-sitter:

```json
{ "languages": { "Cinch": { "semantic_tokens": "combined" } } }
```

## Tooling tests and CI

```sh
tooling/check-compiler-layout.sh
tooling/bootstrap.sh check -j 2
for crate in cinch-bootstrap cinch-gates-bench cinch-tooling cinch-stdlib-bench cinch-malleable cinch-unicode-tools cinch-base32-bench; do
  cargo test --offline --manifest-path "tools/$crate/Cargo.toml" -j 2
done
sh tooling/tests/run_stage3_lsp.sh
sh tooling/tests/run_stage3_model_cli.sh
```

CI workflows under `.github/workflows/` run Nix binary-cache builds (`ladder-cache.yml`), nightly Stage 3 releases (`publish-nightly.yml`), website builds (`website.yml`), and registry catalogue refreshes (`catalogue-refresh.yml`).
