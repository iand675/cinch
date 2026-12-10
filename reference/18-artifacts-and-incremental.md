# Artifacts, interfaces, stores, and incremental compilation

Every build writes deterministic artifacts into `build/` beside your entry file and updates a content-addressed cache in your per-user package store. Knowing what lives in each file helps you answer two practical questions fast: which inputs produced a given binary, and why the compiler rechecked a module.

The package store is strictly advisory on batch CLI runs (`cinch check`, `cinch build`, `cinch run`). Because the driver checks from source and validates every cached entry against current hashes, cache corruption costs at most a rewrite and never alters program behavior.

# Build outputs

Compiling an entry file such as `main.cinch` populates `build/` beside it (regardless of `-o`):

```text
build/
  main.cpk               binary interface archive (CINCHPK1, schema 11)
  main.manifest.json     target profile, trust boundary, specialization, and provenance record
  main.stage.snap        captured compile-time snapshot inputs (one record per line)
  artifacts/             deterministic extra files emitted by compiler/Artifact rules
```

Running the same command with the same target profile produces identical outputs. Only `main.stage.snap` is ever read back from a prior build, and only when `CINCH_STAGE_MODE=replay` is set.

| Artifact | Contents | Consumers |
| --- | --- | --- |
| `<entry>.cpk` | Binary `CINCHPK1` archive holding checked module interfaces, `meta` facts/rules, call summaries, and optional Core unfoldings | Downstream packages, `cinch doc`, `cinch meta`, JIT, object admission |
| `<entry>.manifest.json` | Target profile, module hashes, assumptions, safety assertions, specialization report, and checked-vs-trusted boundary | Build audits, CI gates, native/JIT admission |
| `<entry>.stage.snap` | External file or process reads captured inside `snapshot` blocks | Replay builds (`CINCH_STAGE_MODE=replay`) |
| `artifacts/` | Deterministic files (such as OpenAPI specs or schemas) emitted by `compiler/Artifact` during Step 4 linking | Deployment pipelines, code generators |

# Module interfaces and `.cpk` packages

Writing one loose interface file per module creates thousands of tiny files on disk and slows down dependency loading. Instead, Cinch packs all checked interfaces for a build into a single binary-indexed `.cpk` archive (`CINCHPK1`, format version `1`, schema version `11`), written as `build/<entry>.cpk`, `build/package.cpk`, or `interfaces.cpk` in the package store. Downstream tools memory-map individual module contracts directly without parsing text.

To inspect any module inside a `.cpk` archive as readable JSON, run `cinch iface dump`:

```sh
cinch iface dump --json build/main.cpk
```

Each module record inside the archive follows schema version `11`:

```json
{
  "abi": {
    "convention": "uniform-word, curried apply stub",
    "layouts": [],
    "symbols": ["main=main/main"]
  },
  "assertions": [],
  "assumptions": {"declared": [], "foreign": [], "primitives": []},
  "call_summary": {"calls": [], "flows": []},
  "compiler": "0.1.0",
  "exports": {
    "fixities": [],
    "foreign": [],
    "instances": [],
    "signatures": [],
    "types": [],
    "values": [
      {
        "arity": 0,
        "diverges": false,
        "name": "main",
        "quantifiers": [],
        "resolved": {"measures": [], "nominals": [], "scheme": "Int"},
        "scheme": "Int",
        "symbol": "main/main"
      }
    ]
  },
  "imports": [{"iface_hash": "12777687666220289504", "in_scc": false, "module": "prelude"}],
  "language": "cinch",
  "laws": [],
  "meta_facts": [],
  "meta_rules": [],
  "meta_schemas": [],
  "module": "main",
  "open_variants": [],
  "params": [],
  "runtime_abi": 11,
  "scc_hash": null,
  "schema": 11,
  "source_hash": "8502167534619123955",
  "units": []
}
```

| Field | Meaning |
| --- | --- |
| `schema`, `runtime_abi` | Interface schema version (`11`) and runtime ABI contract version (`11`). |
| `language`, `compiler` | Surface language identifier (`"cinch"`) and compiler version. |
| `module`, `params` | Slash-separated module path and any module parameters (for example `["ord: Ord a"]`). |
| `source_hash` | 64-bit FNV-1a digest of the module's source text. |
| `scc_hash` | Shared canonical hash when this module belongs to an intra-package import cycle. |
| `imports` | Imported modules with `iface_hash` and `in_scc` cycle flag. |
| `exports.values` | Exported signatures, canonical `quantifiers` order (matching `@T` application), and totality/cancellation/`[Blocking]` flags. |
| `exports.types`, `signatures`, `instances` | Exported types, typeclasses, and dictionary instances. |
| `meta_schemas`, `meta_facts`, `meta_rules` | Exported `meta table`/`meta lattice` schemas, non-private facts, and serialized rule plans (whose compiled Core helpers live in `meta_reachable` `.cpk` units). |
| `open_variants` | Variants contributed to `world`-scoped `open data` types. |
| `call_summary` | Compact call, dispatch, and field-sensitive dataflow summary for cross-package `world` lints without shipping dependency source. |

## Contract hashing, Module SCCs, and interface chain verification

`source_hash` and `iface_hash` are 64-bit FNV-1a digests used for deterministic change detection:

- **Body edits stay local:** `source_hash` hashes the full file text, while `iface_hash` hashes only the exported contract (schemes, layouts, instances, assertions, and compact `call_summary` digest). Editing a private function body or changing an internal expression that preserves the signature and call summary leaves `iface_hash` unchanged, so downstream modules do not rebuild.
- **Mutually recursive modules without stub files:** Languages like Haskell force mutually recursive modules to maintain separate `.hs-boot` interface files. Cinch handles cycles natively inside a package: Step 2a groups any cyclic cluster of imports into a strongly connected component (a *Module SCC*), computes each module's `own_surface_hash`, and derives a shared canonical `scc_hash`. Imports inside the cluster mark `in_scc = true`, while cross-package import cycles remain rejected.
- **Chain verification:** Before loading an archive, the compiler recomputes each imported module's `iface_hash` and rejects any mismatch or missing dependency so stale artifacts never mix.

# The build manifest

When debugging why a binary was built with specific flags or assumptions, inspect `build/<entry>.manifest.json`. This JSON report records the target environment, trusted vs. checked compiler passes, and optimization decisions:

```json
{
  "entry": "main",
  "runtime_abi": 11,
  "target": {
    "profile": "native64",
    "endian": "little",
    "word_size": 64,
    "vector_shape": "fixed(8)",
    "features": ["u32/wrapping-add"],
    "admission": "the deployment contract must satisfy the recorded feature assumptions",
    "conditions": []
  },
  "staging": {"compiler": "0.1.0", "generated": {}, "inputs": [], "mode": "refresh"},
  "trust": {
    "level": 2,
    "name": "full-recheck",
    "rechecked": ["<builtin>.toNat"],
    "trusted": ["type preservation by construction", "effect-order preservation by construction"]
  },
  "lowering": {
    "checked": [
      "core structure and scoping",
      "usage of %1/%aff parameters",
      "memo and demand sharing",
      "decision-point weights",
      "contract identity"
    ],
    "trusted": ["LLVM code generation", "the runtime and its instruction model"]
  },
  "specialization": {
    "ran": true,
    "fuel": 8,
    "measure": 8,
    "discarded": [],
    "fused": [],
    "representation_unrecorded": 0,
    "representation_versions": ["<builtin>.vecStreamStep@R", "algebra/semigroup/combine-pairs@O"]
  },
  "wasm": {
    "artifact": "native",
    "canonical_abi": "none",
    "adapters": [],
    "required": [],
    "lowerings": ["tasks:os-thread"]
  },
  "modules": [{"iface_hash": "13309812562950837481", "module": "algebra/arithmetic"}]
}
```

In `specialization.representation_versions`, each specialized unit carries its representation vector after `@`: `R` (raw word), `O` (object pointer), or `T` (tagged value).

# The stage snapshot

`build/<entry>.stage.snap` captures external compile-time reads performed inside `snapshot` blocks (see [Metaprogramming and relational rules](14-staging-and-macros.md)). Each line is a six-column tab-separated record:

```text
<kind>	<snapshot-name>	<input-name>	<content-hash>	<recorded|live>	<escaped-content>
```

For example, reading `input.txt` containing `42\n` inside `snapshot "inputs"` records:

```text
file	inputs	input.txt	3157674352912849835	recorded	42\n
```

Control snapshot behavior with `CINCH_STAGE_MODE`:

| Mode | Behavior |
| --- | --- |
| `refresh` (default) | Executes compile-time reads and writes captured values to `<entry>.stage.snap`. |
| `replay` | Reads captured values from `<entry>.stage.snap` without touching external files or processes; fails if an input is missing. |
| `live` | Performs live reads without replaying from disk. |

# The package store

The package store caches compiled interface archives for the standard library core (`cinch-base`). Deleting the cache directory is always safe.

| Platform / environment | Store root |
| --- | --- |
| `CINCH_STORE` set | `$CINCH_STORE` |
| macOS | `$HOME/Library/Caches/cinch/store` |
| Linux / Unix with `XDG_CACHE_HOME` | `$XDG_CACHE_HOME/cinch/store` |
| Other | `$HOME/.cache/cinch/store` |

Each entry lives at `<root>/<package>/<version>/<key>/`:

```text
<root>/cinch-base/0.1.0/<key>/
  interfaces.cpk     checked binary interface archive for the closure
  store.json         entry manifest (schema 3)
```

`store.json` records the entry identity and per-module contract hashes:

```json
{
  "compiler": "0.1.0",
  "iface_schema": 11,
  "key": "13085239440471859661",
  "kinds": ["interface"],
  "language": "cinch",
  "modules": [
    {"bodies": [], "iface_hash": "5562156715741670451", "kinds": ["interface"], "module": "data/core"}
  ],
  "package": "cinch-base",
  "profile": "native64",
  "runtime_abi": 11,
  "store_schema": 3,
  "version": "0.1.0"
}
```

## Key derivation

The store key is the 64-bit FNV-1a digest over a canonical tab-separated record containing:

```text
package       package name from the manifest
version       package version
manifest      FNV-1a hash of the manifest bytes
iface_schema  interface schema version (11)
runtime_abi   runtime ABI version (11)
language      surface language ("cinch")
compiler      compiler package version
profile       rendered target profile fields
adapters      rendered WIT adapter set
module        one row per module in check order: name, path, facade/module kind
source        one row per module: path, FNV-1a hash of its source text
```

Changing a module's source, the target profile, the WIT adapter set, or a schema version produces a new key.

## Write policy, atomic replacement, and `--rebuild`

The store separates non-blocking CLI writes from strict verification loads:

- **Write path:** CLI compiles never fail over cache state. The driver compares the current compile's bytes against any existing entry; if missing or mismatched, it stages fresh files in `.{key}.{pid}.{seq}.staged` and swaps the directory via an atomic rename so concurrent readers never observe partial state.
- **Load path:** Validates the entry manifest, schema/ABI versions, content hashes, and import chain, returning a typed error on any mismatch.

| Write outcome | Condition |
| --- | --- |
| `Wrote` | No entry existed for the key. |
| `Verified` | An intact entry matched the current compile byte-for-byte. |
| `Repaired` | An entry was corrupt, mismatched, or overridden by `--rebuild`, and was replaced atomically. |
| `Skipped` | The compilation did not cover the standard-library core package. |

Pass `--rebuild` to `check`, `build`, `run`, `emit-ir`, or `emit-object` to force an atomic overwrite of the store entry.

# Library objects and `--object-roots`

`cinch emit-object` compiles a library module (one without `main`) into a relocatable native object, LLVM IR text, and physical ABI manifest. Put this module in `library.cinch`:

```cinch
export choose

choose: (a -> Bool) -> a -> a -> a
choose p x y = if p x then x else y
```

```sh
cinch emit-object library.cinch
```

This writes `library.o`, `library.ll`, `library.abi.json`, and `build/`. Because `choose` is polymorphic and has no callers inside `library.cinch`, `library.o` omits concrete specializations unless you request them in a roots file (`schema: 1`):

```json
{"schema": 1, "units": [{"symbol": "library/choose", "classes": "T"}]}
```

```sh
cinch emit-object library.cinch -o library.o --object-roots roots.json
```

With that root, `library.o` exports `library/choose@T` (parameters `["O", "T", "T"]`, result `T`, and closure accessor `library/choose@T.object-closure`). Class letters are `R` (raw word), `O` (object pointer), and `T` (tagged value).

A roots document accepts three arrays:

- `units`: `{"symbol": "<module/name>", "classes": "<R/O/T vector>"}`
- `dictionaries`: `{"symbol": "<module/Dict>", "classes": "<R/O/T vector>"}`
- `methods`: `{"class": "<module/Class>", "slot": <n>, "own": "<R/O/T vector>"}`

Invalid roots files fail with explicit diagnostics:

| Condition | Diagnostic | Exit |
| --- | --- | --- |
| Non-empty roots file passed outside `emit-object` | `cinch: explicit object roots require emit-object mode` | 1 |
| Unknown symbol | `cinch: unknown object unit root library/nope` | 1 |
| Invalid class letter | `cinch: object root vectors contain only R/O/T` | 2 |
| Wrong schema or unexpected keys | `cinch: object roots require schema 1 and only units/dictionaries/methods arrays` | 2 |

# Package objects (`--package-object`)

An installed package pairs a compiled native object (`package.o`) with `build/package.cpk` (falling back to `package.abi.json`) recording its module list, execution kind, and `object_content_hash`.

Pass precompiled package objects with `--package-object <path>` on `cinch build` and `cinch run`. The driver verifies the object hash before linking and excludes those modules from re-emission:

```text
cinch: vendor/acme/greet/0.1.0/package.o: object content hash does not match package.abi.json
```

<span class="support-tag support-tag--partial">Partial</span> **Linking `prelude`-using projects against `--package-object`.** Admission, hash verification, and module exclusion work today, while linking a `prelude`-using project against an external package object can still leave base-library symbols (such as `data/string/string-concat`) unresolved at link time. Until base-library package linking finishes, compile vendored package sources together with the project via `cinch build` or `cinch run`.

# Incremental compilation

Cinch compiles packages through a deterministic four-step pipeline designed for fast incremental cutoff:

| Step | Scope | Work performed |
| --- | --- | --- |
| Step 1 | Per-module (parallel) | Lex, parse, populate frozen `meta/source-*` and `meta/target` facts, and run conditional `#[when(...)]` filtering. |
| Step 2 | Package-wide | Group cyclic imports into Module SCCs (`scc_hash`), resolve signatures, and run stratified `meta rule` derivers to fixed point. |
| Step 3 | Per-module / SCC (parallel) | Typecheck, lower to Core IR, populate call/proof facts, package local `WrapFn` hooks, and write `.cpk` (`meta_reachable` Core units) + `.o`. |
| Step 4 | `world` link | Union exported facts and `call_summary` across dependencies, seal `world` `open data` tags, apply `--wrap` hooks, emit `compiler/Artifact` and `OptHint`, and link. |

Editing a helper function's implementation should not force the compiler to re-run project-wide derivers or cross-module lints. Inside `cinch lsp` and `cinch repl`, Cinch keeps flat `u32`-indexed tables resident in memory, groups queries by fine-grained keys (such as a single `(Signature, Type)` pair), and compares each function's compact `call_summary`. When a body edit leaves the signature and call summary unchanged, early cutoff skips Step-2 derivers and `world` lints completely.

# Diagnosing a stale build

When a build behaves unexpectedly or a `meta rule` runs slowly, inspect the build state directly:

1. **Re-run `cinch check`.** Because the package store never breaks a batch compile, any `cinch check` error reflects real source or interface state.
2. **Profile rule evaluation and query plans:** Run `cinch meta stats --explain-plan <rule>` to see per-stratum iterations, row counts, join order, and millisecond timings.
3. **Diff compiled metadata between commits:** Run `cinch meta diff main..HEAD` to inspect semantic changes across exported facts, `WrapFn` hooks, diagnostics, and `compiler/Artifact` outputs.
4. **Inspect interface-chain errors:** Chain verification reports `M was checked against X at HASH, but the loaded interface is HASH` on contract drift, or `M imports X, but no interface for it is in the artifact set` on missing dependencies.
5. **Remove `build/` or pass `--rebuild`.** Everything under `build/` regenerates cleanly from source (except `.stage.snap` under replay mode), and `--rebuild` refreshes the package store atomically.
6. **Isolate stores across checkouts with `CINCH_STORE`.** Distinct `CINCH_STORE` paths prevent checkouts from sharing store keys when debugging cache issues.
