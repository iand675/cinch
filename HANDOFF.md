# Handoff (2026-12-16)

This wave landed the four open correctness/architecture workstreams together with integration fixes (`main` updated, 0 Rust warnings across all 4 crates, cold 4-stage fixed point verified, `11 / 11` core Stage 3 parity suites passing).

Every lane works in its own `jws new <lane>` sibling workspace under `dasl-<lane>` (never editing `main` directly) and never bumps lockfiles or telemetry baselines inside feature lanes.

- **Process discipline on this machine:** keep `-j 2` max per parallel build/test lane, never `cargo test --tests`, never `pkill`, never `lldb`.

---

## Completed in the 2026-12-15/16 Integration Wave

- **Termination Prover Campaign & `redundant-diverges` Warning (`seed/` + `compiler/`):** Closed inequality exit guards, bit-shift/division strict descent (`wrapping-shr-u64`, `raw-div-u64`, `nat-div`, `shr`), prelude arithmetic wrappers, `let x = if ...` branch-fact propagation, wrapped/guarded fixed-width loops, `U64` arithmetic bounds (`compiler/cinch/infer/termination/arith.cinch`), `CLambda` SCT traversal (`compiler/cinch/logical.cinch`), and `#[allow(...)]`/`#[deny(...)]` attribute parsing on non-function declarations; added the `redundant-diverges` warning honoring `#[allow(redundant-diverges)]` and `#[deny-warnings]` in both Seed and Stage 3; removed 1,051 redundant `#[diverges]` annotations across `seed/prelude/` and `packages/` (making `data/string.string-length` total under compiled base interfaces).
- **Base Library Slice 8:** Switched Seed program checking to compiled base interfaces (`base.o` + `build/package.cpk`) by default, removed `seed/src/base_cache.rs` and `#[derive(Snap)]`, and verified `base_artifact` (`15/15`), `interface_differential`, `package_link`, and `instantiation_objects`.
- **`solver-relay` Soundness Closure:** Closed `N1` (rigid handler type parameters), `N2`/`R2` (nested buffer-evidence observation), `R1` (call evaluation origins), and `P1`–`P3` (arg uses at call point, constructor field dating, callee-made writes) in both Seed and Stage 3 (`compiler/cinch/infer/temporal.cinch`, `compiler/cinch/core/syntax.cinch`), verified `refinement_call_arguments` (`58/58`).
- **Whole-Base Probe, LLVM `speculatable` Fix & Checker Perf:** Fixed `net/http/v2/frame` POD field-carrier metadata, hardened `task_capture` (`24/24`) and `proof_lean_verus` Stage 3 `Prop` data parity, fixed `UnitSpill::spill` clearing `header` before `noundef` detection for `speculatable` (`llvm_contract`), fixed `Front::Partial` `delta.json` emission in `tools/cinch-bootstrap/src/module_build.rs`, and sped up Seed `Checker` `emit-ir --per-module` by ~9x CPU (`Arc<StagingCx>`, incremental reverse-edge `ev_closure_cache` invalidation, termination-only fact walks, compact worklist `extract_flow_edges`).

---

## Remaining Open Workstreams

## 1. Stage 3 Schema 12 Writer & Remaining Stage 3 Parity

- **Interface writer schema 12:** Switch `compiler/cinch/interface.cinch` (`iface-schema-version` 10 -> 12) and `compiler/cinch/export.cinch` + bootstrap validator to emit schema 12 (`sealed`, `meta_*`, `open_variants`, `call_summary`, `item_sealed_fact`, Transparent bodies, class/instance admission), verify `bootstrap_interface`, and enable `--lowering-scope` / `--dependency-checking`.
- **Stage 3 base artifact & linking parity:** `base-artifact` switch in Stage 3 (drop `library-object-roots.json`, `linked_private_units`, Slice 2b instantiation objects, own `Tuple.N`/`<builtin>`, Linux `--gc-sections`, `tools/cinch-bootstrap` `bootstrap_tests.rs:619`).
- **Remaining Stage 3 language/tooling items:** Overloaded record field `HasField`, `Upgrade` instance / `meta/upgrades` evidence, `M1.4` meta CLI + LSP surface, open-data constructor existentials, `solver-relay` / termination parity, flat arena tables & `compiler/` self-dogfooding M5–M7, and the remaining Stage 3 full-matrix triage items in [`compiler/notes/stage3-suite-handoff.md`](compiler/notes/stage3-suite-handoff.md) (plus `syntax_sigil_identifiers` `CINCHPK1`/`CINCHPK4` package epoch mismatch).

## 2. Termination Annotation Cleanup Tail (`compiler/` & Residual Stdlib)

- Strip the newly surfaced `#[diverges]` warnings across `compiler/` modules (~70 functions proved terminating under the upgraded prover) and clean up remaining stdlib/package annotations (`data/bytes-builder`, `data/vector`, `text/json`, `text/toml`, `text/yaml`, `text/flate`, `text/zstd`, `crypto/*`, `image/*`, `net/*`, `engine/*`) where local kernel/prover adjustments eliminate `#[diverges]`.

## 3. Stale Fixtures, Doc Examples & Corpus/CLI Debt

- Clean up known stale/retired fixtures & debt: `lib_csv_record` 0/8, `concurrent_stdlib` 3/10, `type_data_families` 8, `temporal_machine` 11, `model_fair_each` 4, `sct_termination` 3, doc blocks (`learn/03` 2 & 7, `reference/20` 4/5/11/14/16, `reference/23` 6/10/14, `20-foreign` 4/5, `state-machines` 19/20), Kafka concurrency `Var r` redesign (`kafka/client/group.cinch`, `network/cluster.cinch`, `connection.cinch`), corpus slice 2 (`concurrency`, `optimizer`, `codata`, `wasm`, `examples/gpu-pipeline`, `http-world-record`), `packages/cli` follow-ups (quoteRef error span, stderr writer, repeatable options, `--`, dependency commands, global options/env/completions), `lane/site-libref` regeneration, nullary `IO`, `nat-to-u64-clamped` consolidation, and old module names in `seed/src/`.
- **Additional task-capture audit:** Confirm `Concurrent e` sending obligation, re-check nested closures, erased/higher-order args, `%aff`, `run-blocking-or-abandon`, row-parameterized ADTs, `timeout`, `par-both-scope`, and ensure imported bases do not trust unvalidated one-shot flags.
