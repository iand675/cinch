# Handoff (2026-12-12)

State of the work when the previous set of agents stopped, and what to do next. Everything that passed review is on one branch, `lane/integrate`. Read `AGENTS.md` first. This file only covers the work that is in flight.

## Where things are

- **Branch:** `lane/integrate`. Everything below marked done is on it. `main` was not moved by this round, and the pins and telemetry baseline were not bumped.
- **Gates every change has been held to** (run each test target separately from `seed/`; a run that dies to an external SIGTERM is rerun alone):
  - `env -u CINCH_BASE -u CARGO_TARGET_DIR CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 cargo test --lib`: 776 passed, 42 failed. The 42 are a known set: compare failing names, not counts.
  - Suites: `interface_differential`, `base_artifact`, `base_cache`, `package_link`, `pkg_postgres`, `pkg_cli`, `family_layout_instances`, `meta_derive`, `generics_deriving`, `m1_3c_relational_pipeline`, `default_methods`, `instantiation_objects`, `meta_compiler_builders`, plus `tools/cinch-bootstrap` `cargo test --lib`.
  - Doc examples: `node website/scripts/verify-doc-examples.mjs --compiler seed/target/release/cinch --match <prefix> --jobs 4`.
- **Process discipline on this machine:** at most 3 heavy processes at once, never `cargo test --tests`, never `pkill`. Do not use `lldb`.
- **Whole-base probe:** `cd seed && ./target/debug/cinch check ../build/probe/all.cinch` exits 0 (every base module except `text/xml/stream`).
- **Known failures that are not regressions:** `lib_csv_record` 0/8; `concurrent_stdlib` 3/10; `type_data_families` 8 (fixed names); learn/03-functions examples 2 and 7 (7's doc is stale); reference/20 blocks 4, 5, 11, 14, 16; reference/23 blocks 6, 10, 14; `text/xml/stream` waits on termination proofs.
- **Performance bar:** artifact and cache changes must not make builds slower. Measure against a binary built from the integrate head, not an older baseline binary. On this machine a trivial `cinch run` takes about 1.8 s, and a cold base artifact build takes about 15 s.

## Top priority: the base is a proper library

The user's requirement: while compiling a program the seed never reads, parses or checks raw prelude/stdlib source. Programs check against the base's compiled interfaces and link its objects. When that works, delete the checker-snapshot base cache (`seed/src/base_cache.rs`, `#[derive(Snap)]`).

This is done through the interface importer, specified in [`design/interface-checking.md`](design/interface-checking.md). Its slice table (section 6) is the plan. Sections 6.1 and 6.2 describe slices 1 and 2 as built, and section 4.9 describes 2b.

| Slice | State |
|---|---|
| 0 determinism + schema 12 | done |
| 1 types, values, effects | done |
| 2 classes, instances, coherence | done |
| 2b templates + instantiation objects (deduped across the link, cached in `<shared>/instantiation/`) | done |
| 3 families, Transparent bodies, open-type templates | Family equations, checked specializations, proof-demanded spec unfolding, open headers and world-tag linking work. General template finalization and broader body coverage remain. |
| 4 sealed facts | In progress: checked proof and spec seals, assumption rejection, assertion and simp replay. Primitive plan admission, machines and full declaration coverage remain. |
| 5 meta and reflection (also removes the exclusion that leaves base modules loaded through the prelude facade with no reflection rows; the user wants the base covered) | todo |
| 6 compile-time evaluation | todo |
| 7 vendored packages check through the importer by default | todo |
| 8 the base checked through the importer; delete `base_cache.rs` and `Snap` | todo |

Things the next slices must respect:

- **No eager copies, no fallback.** Layout specialises by class vector, so no single copy of a polymorphic function serves every consumer. A copy a program needs is either one the defining object already has or an instantiation object built from the package's template. Eager per-vector copies were measured (base.o tripled, trivial runs 11% slower) and dropped. Until slice 7 the importer is opt-in (`dependency_checking = Interface`) and refuses what it can't import, naming the declaration. It never falls back to source.
- **Slice 3 family rule:** an interface must record whether a value is family-layout dependent and, if it is, carry a body to copy. Otherwise a use that needs the specialisation stays refused. It is never silently checked against the generic form.
  - `DTypeFamily` and `DTypeInstance` replay through header collection. The seed no longer has separate `data family` declarations. `exports.family_layout` schema 2 lists the units needing typed copies, including methods. `typed_templates` carries the checked inputs to `emit_specialized_copy`. A missing or unsupported template refuses import by name. See `family_layout_instances` for two layouts, dictionary methods and effect-polymorphic calls with the source removed. Keep extending the portable subset as coverage grows.
- **Differential tests:** at `module`/`local` scope the source path and the interface path must produce byte-identical `.ll`. At `whole` scope only behaviour is compared until slice 6 (the documented exception). See "A differential test can be vacuous when a CLI flag is silently dropped" in the agent log: check that the flag under test actually reached the build.
  - `cargo test --test interface_differential family_` runs the family probes. The source-free comparison also checks the consumer's `total_body` graph through a dependency's arithmetic helper. Numeric closures from value and method contracts now feed this graph; this is not general Transparent unfolding.

Package linking at `ae023a9a`:

1. Native builds can link both the base and package objects. An unchanged build uses the same link key on lookup and save. `base_cache` 9/9. A small debug package build (query cache disabled) measured about 6 s warm instead of 16 s. A fresh artifact cost 18 s total instead of 16.7 s without it. Keep the cold performance check open.
2. Path manifests follow the declaring package. Installed vendor copies take precedence. Different directories supplying the same dependency name are refused. The source-absent path case and the one-copy dictionary link pass (`instantiation_objects` 9/9, `package_link` 12/12, `pkg_cli` 6/6).
3. Both an instantiation hit and a consumer query-cache hit refresh the time read by `cache gc`. A dead-stripped final executable may keep only the method's closure accessor and worker, not the direct entry. Count providers as well as retained entries.

## Soundness lanes NOT landed (pushed on their own bookmarks; each has open independent-review findings)

Each must go to a fix agent and then another independent `reviewer` round (effort hi) until clean before it lands. Do not land unreviewed checker changes.

### lane/solver-relay = 412ea02b (on d6b3904f): byte-evidence staleness (proofs about mutable Bytes go stale after writes)
Three rounds so far. Round 3 review (reviewer probes in /tmp/relay-review/r3/<name>/Main.cinch, run forms in r3/run-<name>; may not survive a reboot) verdict: incorrect.
- New in the lane: N1 a handler label with a rigid type parameter (`handler Put a` inside `handler Put Nat`) is judged "cannot match" and skipped; fix: a label argument mentioning a type parameter is "may match", like regions (z1-rigid-inner-writes). N2 a refinement type whose predicate observes buffer content (`{ r: Nat | rd0 b <= r }`) is treated as evidence-free in `ty_may_hold_evidence`, `field_free`, `local_may_hold_evidence` (y7, y8, y9).
- Regressions vs round 2: R1 only the `decide` builtin attaches an evaluation origin; every call whose result may hold evidence needs one (u3 handle post-resume write, u4 return clause write). R2 refined components in Option/List/user fields (y3, y4, y6), same cause as N2.
- Pre-existing: P1 a later argument writes after an earlier proof/decision argument (`use-p b w W`): record every argument's uses again at the call point after the last argument (u5, u6, w4, w5). P2 constructor dated after its last field instead of its first (x1). P3 callee-made decision then a write in a tuple/argument (u1, u2).
- False refusals: k1/k2 (fresh decide after a write counted stale), v3n (refined value compared, no write).
- Also still open from earlier: decisions about `Mut` region values are not tracked at all (`Dec (0 < copyOut m)` across `refSet m 0`).
- Design summary of the lane: deferred code (memo demand, codata observation, force, effect performs, after-resume handler code, FromList literals, provider binds) writes where it runs; evidence age = oldest age a value holds or captures (generic walk over every Core node); uses recorded at args/fields/list elements/results; a call into a function whose body (transitively) does no byte reads/writes is not a write barrier.

### lane/termination-proofs2 = e4cc9b80 (on 4abcda2d): termination checker and XML/STM proofs
Contains: XML parser termination proofs (36 of 44 marks), `atomically-or-cancel` cancellation check on every retry path (+ stm runtime test, which cannot run until the STM redesign below), and termination-checker changes: `&&`/`||` guard facts with polarity, callee result refinements at `let`, declared result sorts, imported refinements, builtins recognised by resolved identity (not spelling) incl. the size-change fallback (5cff912a), `Sorts::term` never gives a difference `Nat`, binder-checked result refinements, no facts from foreign/trust-contract/prim refinements, guarded literal arms don't exclude, measure non-negativity needs every summand, and (e4cc9b80) a method call reads as the instance its dictionary selects: `+`/`-`/`*` are exact arithmetic only when the dispatched instance is the base's own; a named base instance (`with (sub = WrappingSubI64)`) reads as its intrinsic with side conditions (`gt-i64 n 0` with `n - 1` accepted; `ne-i64 n 0` with `n - 2` refused); dispatch asks the dictionary solver (solved want, else a rolled-back trial solve).
- First review (TP2Review) holes H1 to H4 and the pre-existing p10/p15/p16/p20/p24/p26 are fixed with tests; user-instance probes /tmp/tr-inst, /tmp/tr-inst2 and size-change probes /tmp/tr-sct1, /tmp/tr-sct2 refused.
- Gates at e4cc9b80: termination_regressions 84 passed / 4 ignored; whole-base probe exit 0; generics_deriving 12/12; pkg_postgres 9/9; refinements same 22 failing names as before; refinement_call_arguments 19/19; `--lib` 776 passed / 42 failed, same names.
- OPEN before landing: (a) fix (3): p06 `f: (i: Nat) -> { r: Nat | i < 5 }` with `f i = 0` is accepted because `pred_binder` takes `i` as the refined value. Spec reference/06-refinements.md: "A refinement predicate must reference the refined binder", reject text "must mention the refined binder" (not in the seed yet); `type Bad2 = { n: Nat | 3 < 5 }` is accepted today. Plan: refuse binder-free predicates in `{ x: T | P }`, the `refined` former and named refinement types; rename the conjunct-built view binder to `$it` in check_terms.rs (~2878, ~3017, ~4669); switch `pred_binder(&rv.pred)` in check.rs (grep; ~23445) to `rv.binder`; any stdlib refinement then refused is a real finding. (b) a fixture test for the accepted `with`-supplied named instance (the fixture base has no named instances; today only the whole-base probe covers the p384 shape). (c) independent re-review of all checker commits on the lane (5fdef799, 6a3b53b2, 2bdfd2cd, 67ca60f9, 7e018d88, 0b4bf928, 91c419db, da03bbea, 2be2de3e, 315c26ea, 5cff912a, e4cc9b80 or their rebased ids), then land.
- Note: `ge-i64 n 0` with `n - 1` under the wrapping instance is refused although it terminates (conservative).

### lane/task-capture = 0f0dcd17 (on 4abcda2d): mutable state must not cross into spawned tasks
- f088fd02: the capture obligation travels in `Concurrent`/`ParSafe` rows: a parameter whose type holds a computation with a Concurrent-constrained row variable is a sending position, checked at every caller; every crossing (spawn, with-background, timeout, both race branches) judged by what the body reaches; `prepare_task_forwarders` removed. New suite task_capture 6/6; concurrency suite same failing names as base; whole-base probe exit 0.
- 0f0dcd17 (stdlib API change, separate commit): `Effect.Clock.timeout` spawned its `work` with a closed row, a real capture bug; `timeout`, `run-timeout`, `worker-body`, `Effect.Time.timeout-after` now carry a `Concurrent e` work row.
- Spec question to confirm: spec 7.5 `Concurrent e` read as the sending obligation (alternative reading: an explicit Share marker on forwarders).
- Not yet run: stm, generics_deriving, pkg_postgres, --lib, stack_array_capture, reclamation_tasks, concurrent_stdlib (mk-tasks closed-row thunk list), salsa_compiler par-map-scope, channel race tests, lib_time_a. Not covered: run-blocking-with-cancel capture, a %1 value of type-parameter type moved into a task, globals as captures.
- Needs an independent review, then land.

### lane/lambda-term = 1572dd48 (on ea56d446): parked
3fae22aa (top-level `va = \n -> ...` values checked by the lambda's parameters) + 1572dd48 (eager self-reference named as eager cycle; spec/proof wording only for logical definitions). Review (LambdaTermReview) found it unsound through existing blind spots: (1) non-call references to recursion-group members (`apply vb n`, `let g = vb`, tuple/record field, `list/map vb`) produce no size-change edge; (2) any class method named map/fmap/foldr/foldl is trusted as structural. Pre-existing termination holes found there too: local `letrec` is never termination-checked; the call walk has no EffCheck/HandleEvidence/Perform branches (recursion through effectful calls invisible); class-dispatch calls are not edges; all-hidden-edge cycles accepted; `spec s n = fmap s n` accepted. Fix all in one termination-soundness lane on top of termination-proofs2, re-probe the base, review, land.

## Stdlib / corpus work queue
- STM redesign (ruling made): TL2-style commit: try-lock cells, abort the attempt to the retry loop on contention, reads that see an in-flux cell abort too, so no unbounded loop runs while a lock is held; publish/backoff loops get real `#[decreases]`; the only unbounded cycle is the retry loop, which in `atomically-or-cancel` polls cancel. Spawned tasks use `atomically-or-cancel`. Fixes the 10 pre-existing stm failures and lets `text/xml/stream` back into build/probe/all.cinch (import m314). Base it on lane/termination-proofs2.
- Spawn-reach proofs: any spawned task that formats a number is refused (cancel-checkpoint rule is transitive; sweep `#[diverges]` marks on bounded leaf loops, e.g. data/bytes-builder.cinch:497 write-u64-dec-loop). Tool: list marks reachable from common task bodies (formatting, builders, crypto, collections, json); prove them with `#[decreases]` in dependency order. ~2867 sweep marks remain overall; known provable: run-iters-io, bootstrap-stats-loop, finite-range, gen-list-loop, compare-blocks, xor-blocks.
- Termination checker completeness gaps (from TerminationProofs2/CorpusIo): refinements on fields of `case` results are not read (blocks many parsers); `let x = if c then a else b` is opaque; pattern-bound variables (`Ok n`) get no integer sort; same-name false cycles (binder named like a top-level function); refined parameters not used as facts; literal measure bounds with a `let` (`#[decreases(20 - i)]`) fail; mutual-recursion callee measures read in the caller's env.
- Kafka concurrency redesign: kafka/client/group.cinch:655/:699 spawn workers whose row has `Mut r` (broker pool state in `Var r` cells in kafka/network/cluster.cinch, connection.cinch; ~230 Var uses). Move to MVar/Atomic/TVar or one owning worker with channels. Then kafka_client_runtime 0/2, kafka_managed_consumer 0/1, kafka_streams_eos 2/10 (also `plan-component` termination). Remaining kafka termination: streams/topology plan-component/plan-cycle, streams/driver run-node cycle and replay-checkpoint, streams/types hopping-loop, streams/assignor expand-range/owned-range, streams/checkpoint get-sources/get-stores, streams/runtime process-queues. terminal-ui: 29 loops still unproved (list in CorpusIo report).
- Corpus slice 2: seed inline sources in concurrency (withScope needs IO r, `work ()` on nullary computations, helper-string indentation, spin/ioSleep termination, [Blocking] via run-blocking; `.replace("  main: Int...")` patterns silently match nothing), optimizer (retired `rewrite ... match/replace/justify` -> `#[rewrite]`; signature-law justifications are no longer optimizer rules), codata (`Thunk {} Int` -> `[] Int`, retired Diverge expectations), wasm (old `->{.., Diverge}` scheme, `Raw.decode`, `UsesEval`); examples gpu-pipeline (`Result DeviceError (Array U32)`), http-world-record (`dma-contains-loop` wraps on U32 max: count in Nat), examples/source 01-10, packages opengl, postgres `oid-bool` export; incremental: body-only edit marks module item `m:Base.` changed (3 tests).
- `axiom` now lowers to `Proof.todo` and is recorded as an assumption, not a checked proof. Verify with `proof_lean_verus axiom`.
- lib_csv_record 0/8; concurrent_stdlib 3/10; net_formal_proofs 4/30; kafka_formal_proofs 3/4; source_byte_proof_epochs 2/13, goal_tactics 9/17, prim_verify_diff 6/6, header_machine_proof 5/2, proof_lean_verus 10/3, tactic_seq_simp 2/3, negative_and_mutation 3/3: old syntax in fixtures, missing fixtures, termination; triage per suite.
- Retired `contract ... where` suites to attribute forms: temporal_machine 11, model_fair_each 4, sct_termination 3. type_data_families 8 tests on retired `data family`.
- Docs debt: reference/23 blocks 6, 10, 14; reference/20 blocks 4, 5, 11, 14, 16; learn/03 blocks 2, 7; 20-foreign 4/5; state-machines 19/20 (-11 duplicate declaration); 44 manual snippets.
- Old module names in seed/src: isa.rs:10, check_terms.rs (~19515, ~24781), codegen.rs:1795, analysis.rs:1918, driver.rs:1459, model_cli.rs:77, mutate.rs:1205.
- After the stdlib is fully green: regenerate the library reference on lane/site-libref (b2e24ecd) and land it with redirects; IO becomes nullary (`[IO] a`, spec 7.4/7.6 amendment; Runtime r -> Runtime; Async/Cancel/Scope keep r); consolidate ~35 private `nat-to-u64-clamped` copies into one exported function.
- packages/cli (from 80878): quoteRef error span 0:0 inside meta rules; stderr writer in runtime + prelude for cli errors; repeatable named options need an accumulate mode in text/option-parser; negative positional numbers need `--`; commands from dependency packages; global options/--version/env fallbacks/completions; verify spurious E-META-ORPHAN for a derived options type named like a prelude type (e.g. `Add`).

## Stage 3 (self-hosted compiler/) parity
`compiler/cinch` still does not check under the seed. The parser's stray `PBad` lines, AST declaration boundaries, old `Io r` signatures and generated runtime ABI syntax were repaired. The runtime ABI identity test passes. The `arrays self_hosted_intrinsic` probe now reaches `compiler/cinch/parse/type.cinch:154`: `parse-params` recurs on a `POk` remainder without evidence that the callee consumed input. Do not trust a parser by name or add false divergence annotations. The parity list remains:
- Derivers: compiler/cinch/parse.cinch and parse/decl.cinch carry their own derivers; the seed now derives Generic/Eq/Show/ToJSON/FromJSON through meta rules in prelude/meta/derive/*. compiler/ has no meta-rule engine at all, so every meta feature (quoteRef, attr `field` column, meta/fields.attrs, str_of StrBuf, `#[json]` meta attr, module-header meta attrs, ContextNeeds, Walkthrough 7 rules) is seed-only until it does.
- Overloaded record fields resolved by operand type with compiler-solved HasField (surface-syntax-v2 466).
- Interface schema 12: declaration table (class/instance rows from slice 2), admission checks, contract/body hash split, `item_sealed_fact` and Transparent bodies (correctness item), `--lowering-scope`, `--dependency-checking`.
- Linking: `linked_private_units` rule (one rule for the base artifact and package objects), instantiation objects (slice 2b).
- Base artifact switch: base_artifact.rs via `cinch base-artifact --out DIR`, bootstrap_objects.rs reads the package .cpk, drop library-object-roots.json, own Tuple.N/<builtin>, Linux --gc-sections; fix tools/cinch-bootstrap bootstrap_tests.rs:619.
- Termination checker rules (all rounds), attribute temporal surface incl. #[recurrence], in-machine property clauses, machine short names resolved in the attribute's own module, Upgrade instance + meta/upgrades evidence (drop `upgrade` decl), M1.4 meta CLI + LSP surface, open-data constructor existentials, proof-kernel sign extension + countermodel replay, call-argument refinement facts and if-join, task capture in Concurrent rows (when landed).
- Then: cold `tooling/bootstrap.sh check` to a Stage 2/3 fixed point, pins and telemetry baseline bump in one main integration wave, `jws land` into main.
- Later: flat arena tables in both compilers (own lane after Stage 3 builds); M5 to M7 (M7 dogfoods meta/ inside compiler/).

## Meta and quotation follow-ups

- A bare `quote-value` inside a list literal becomes `Code`.
- A quotation whose kind is undecided, checked as `Code`, keeps no reified body.

## Lane selfhost-iface: schema 12 canonical contract projection

Two commits on this lane, both scoped to the reader, the writer's hash entry point, the loader, the reader program and `seed/tests/bootstrap_interface.rs`:

- `bd4583b6` (parent `9ea5c853`): the identity rule dispatches on the document's own schema. Schema 10 keeps the byte-substitution rule; schema 12 projects structurally (drops root `provenance`, `exports.typed_templates`, `exports.prim_evidence`, `exports.family_layout.units`, the declaration table's body half, and reduces `call_summary` to `{summary_digest}`) and reprints canonically. `contract-document` is the shared document rule, `iface-hash-document` the identity a producer calls, `iface-implementation-hash` the seed's body half. The loader accepts both schemas and defers its projection to the reader. `iface-schema-version` stays 10 (what this writer emits); `iface-schema-contract` is 12 (newest rule implemented).
- `672ab429`: the declaration partition matches the integration seed's `native_wire::split_implementation` through `69e20ae9`: `DFun` and `DWorld` are implementation only; a `DPrim` whose every `PrimBody` is verified (field 3 `false`) and justified (field 5 non-null) keeps a header with each fragment (field 2) nulled and the whole row in the body; any unverified or unjustified `DPrim` is header only; `DAttributed` projects with its inner row; a nested wrapper past `projection-fuel = 64` stays header only. `body-table` keeps the seed's four keys in canonical order.

Measured: `tooling/check-compiler-layout.sh` clean; `cargo check --test bootstrap_interface` no errors; the partition and both projections typecheck and prove terminating under the lane's `cinch`, and behavioral probes exit 0 for every partition branch, the full `contract-document` shape and `body-table`.

Remaining limitations: this writer still emits schema 10 documents (no `sealed`, `meta_*`, `open_variants` or full `call_summary`), because the pinned provider and the bootstrap tool's schema 10 `validate_contract` have not moved; that move is an integration item. `cargo test --test bootstrap_interface` was not run (needs the checked package and a reader build; no build slot). `module-build` is still blocked by the pre-existing provider failure `cinch: unknown object unit root algebra/bits.&`. The test reads the `Lib` contract from `build/Main.cpk` because the loose `.cinchif` writer is gone.
