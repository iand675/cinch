# Handoff (2026-12-12)

Resume on `lane/integrate` in the `integrate` jj workspace. Read `AGENTS.md` first. The staging checks through `bf8cc81b` include the reviewed task-capture changes. The three unmerged lanes below are pushed. Each has its own `HANDOFF.md`.

## Where things are

**Stopped at `f8f5e524` with a failing test.** Slice 7 switches the seed to interface checking by default for explicit package objects and reachable installed packages. This is a work-in-progress checkpoint, not a green landing. The previous checkpoint was `314b3922`.

- Passed: `pkg` tests for bundle materialization, native package dependencies and transitive path installs, plus `interface_checking_never_reads_the_dependency_s_source`.
- Failed: from `seed/`, `cargo test --test unboxed_ptr cross_module_cpk_polymorphic_val_specialization` reports `the instantiation object of Lib.polyFirst@V24a8R does not define it` at `tests/unboxed_ptr.rs:1147`.
- Likely cause, not fixed: `codegen.rs::object_abi` emits `V24a8`, but `driver.rs::parse_abi_class` accepts only `R`, `O`, `T`, `W`. `package_lss_and_units` skips the unit if a parameter fails to decode. `repr::parse_classes` already understands value layouts. No ABI fix or further tests were attempted after the stop request.

- **Branch:** `lane/integrate`. Everything below marked done is on it. `main` was not moved by this round, and the pins and telemetry baseline were not bumped.
- **Verification still owed:** rerun the full matrix on the final tree. The last full `interface_differential` run passed 35/35 before the suite grew to 53 tests. Later runs were focused. Run each target separately from `seed/`; rerun externally terminated targets alone.
  - `env -u CINCH_BASE -u CARGO_TARGET_DIR CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 cargo test --lib`: 776 passed, 42 failed. The 42 are a known set: compare failing names, not counts.
  - Suites: `interface_differential`, `base_artifact`, `base_cache`, `package_link`, `pkg_postgres`, `pkg_cli`, `family_layout_instances`, `meta_derive`, `generics_deriving`, `m1_3c_relational_pipeline`, `default_methods`, `instantiation_objects`, `meta_compiler_builders`, plus `tools/cinch-bootstrap` `cargo test --lib`.
  - Doc examples: `node website/scripts/verify-doc-examples.mjs --compiler seed/target/release/cinch --match <prefix> --jobs 4`.
- **Process discipline on this machine:** at most 3 heavy processes at once, never `cargo test --tests`, never `pkill`. Do not use `lldb`.
- **Whole-base probe is red:** `cd seed && ./target/debug/cinch check ../build/probe/all.cinch` fails at `625:43` in `net/http/v2/frame.h2-frame-header-pack-clears-rbit`: `checked POD source input requires retained field-carrier metadata`. Fresh builds of both `09cae702` (before task capture) and `4a79e02c` fail identically. The earlier pass including `text/xml/stream` predates this failure.
- **Known failures that are not regressions:** `lib_csv_record` 0/8; `concurrent_stdlib` 3/10; `type_data_families` 8 (fixed names); learn/03-functions examples 2 and 7 (7's doc is stale); reference/20 blocks 4, 5, 11, 14, 16; reference/23 blocks 6, 10, 14.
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
| 3 families, Transparent bodies, open-type templates | Seed importer done. Family equations, checked specializations, proof-demanded spec unfolding through private and sibling helpers, world-tag linking and machine bodies work without source. Constructor and match templates include explicit methods and inherited defaults, including first demand by a generator. Machine exploration rechecks transitions; admitting sealed temporal results belongs to slice 4. |
| 4 sealed facts | Seed importer done. Proof and spec seals, assumption rejection, assertion and simp replay, conditional Nat methods, qualified law assumptions and packaged LRAT replay for named and inline specs work. Checked proof citations cover only the selected primitive body. Assumed primitives and sample reports are unsealed. Machine exploration is distinct from predicate receipts. Sealed divergence applies before consumer headers; re-exports follow defining symbols. |
| 5 meta and reflection | Seed importer done for portable declarations. Package reflection respects visibility and reports all instances with defining identities. Derivers activate from the class request. Snapshot rows, rule plans and world metadata survive source removal. Unsupported quotation forms remain named refusals. |
| 6 compile-time evaluation | The seed loads ordinary functions, private helpers and instance methods on demand. Nested splices, private numeric dependencies, late dictionary demand and expansion diagnostics have source-free controls. Full gate matrix and self-host parity remain outstanding. |
| 7 vendored packages check through the importer by default | In progress, not green. See `f8f5e524` and the failing value-layout case above. |
| 8 the base checked through the importer; delete `base_cache.rs` and `Snap` | Opt-in `CINCH_BASE` installation works with just `base.o` and `build/package.cpk`, including cache hits and IR relinks. All 56 facade modules have resolved exported value schemes. See design section 6.6 for remaining outputs and plugins. Default and checkpoint removal still open. |

**Staging boundary.** `0bfb2058` loads dictionary methods and inherited defaults without emitting the dictionary twice. `98140777` and `b883db69` separate quotation binders from splice inputs and carry private numeric closures in `quoted_totals`. `4262a6c6` restores the enclosing encoder for nested splices and includes `DWorld` and signature defaults in quote-root discovery. The nested quote and packaged deriver tests passed. At `bf8cc81b` source and interface checks gave identical diagnostics for a generated type error at the original package location and a machine first demanding a dictionary after header admission. The latter reached the expected counterexample at State 1.

Before the default switch, `cargo test --test interface_differential -- staged_ packaged_deriver world_methods` passed 6/6 and `cargo test --test base_artifact relocated_base` passed 1/1. These results predate `f8f5e524`.

Things the next slices must respect:

- **No eager copies, no fallback.** Layout specialises by class vector. Use an existing copy in the defining object or an instantiation object built from the package's template. Eager per-vector copies tripled `base.o` and slowed trivial runs by 11%. Source checking is now an explicit comparison mode, not a fallback for a failed import.
- **Slice 3 family rule:** an interface must record whether a value is family-layout dependent and, if it is, carry a body to copy. Otherwise a use that needs the specialisation stays refused. It is never silently checked against the generic form.
  - `DTypeFamily` and `DTypeInstance` replay through header collection. The seed no longer has separate `data family` declarations. `exports.family_layout` schema 2 lists the units needing typed copies, including methods. `typed_templates` carries the checked inputs to `emit_specialized_copy`. A missing or unsupported template refuses import by name. See `family_layout_instances` for two layouts, dictionary methods and effect-polymorphic calls with the source removed. Keep extending the portable subset as coverage grows.
- **Differential tests:** at `module`/`local` scope the source path and the interface path must produce byte-identical `.ll`. At `whole` scope only behaviour is compared until slice 6 (the documented exception). See "A differential test can be vacuous when a CLI flag is silently dropped" in the agent log: check that the flag under test actually reached the build.
  - `cargo test --test interface_differential family_` runs the family probes. The source-free comparison also checks the consumer's `total_body` graph through a dependency's arithmetic helper. Numeric closures from value and method contracts now feed this graph; this is not general Transparent unfolding.

Package linking at `ae023a9a`:

1. Native builds can link both the base and package objects. An unchanged build uses the same link key on lookup and save. `base_cache` 9/9. A small debug package build (query cache disabled) measured about 6 s warm instead of 16 s. A fresh artifact cost 18 s total instead of 16.7 s without it. Keep the cold performance check open.
2. Path manifests follow the declaring package. Installed vendor copies take precedence. Different directories supplying the same dependency name are refused. The source-absent path case and the one-copy dictionary link pass (`instantiation_objects` 9/9, `package_link` 12/12, `pkg_cli` 6/6).
3. Both an instantiation hit and a consumer query-cache hit refresh the time read by `cache gc`. A dead-stripped final executable may keep only the method's closure accessor and worker, not the direct entry. Count providers as well as retained entries.

## Soundness and concurrency

Integrated `lane/termination-proofs2` through `a4c1cd26` after independent review. Binder-free predicates are rejected, aliases retain their actual binder, and the named wrapping instance has fixture coverage. `termination_regressions`: 88 passed, 4 ignored. `refinement_call_arguments`: 19 passed. The conservative wrapping subtraction refusal for `ge-i64 n 0` and `n - 1` remains.

Integrated `lane/stm-redesign` through `902511b8`. Contended reads and locks abort the attempt. Publication and backoff are bounded; `atomically-or-cancel` polls on retry. `stm` passed 17/17 including reverse-order publication, FIFO and cancellation. The full base probe passed with `text/xml/stream` restored as `m314`.

### Integrated: task capture

The reviewed `lane/task-capture` code through `cc4b4870` is integrated. Its separate notes are at `13d579ad`. One-shot analysis uses checked Core identities, saturated applications and a least fixed point. `4a79e02c` restores the caller's module and imports after nested staging. This fixed `unknown name Circle`, reproduced on both the original integration code and the first merge attempt. On the combined code: `task_capture` 19/19, `base_artifact relocated_base` 1/1, `interface_differential -- staged_quotes staged_instance` 2/2.

Still open: confirm whether `Concurrent e` is the sending obligation. Imported bases have no validated one-shot facts. Recheck nested closures, erased and higher-order arguments, `%aff`, `run-blocking-or-abandon`, row-parameterized ADTs, `timeout` and `par-both-scope`. Do not trust an imported one-shot flag.

### Unmerged lanes

Each must go to a fix agent and then another independent `reviewer` round (effort hi) until clean before it lands. Do not land unreviewed checker changes.

### lane/solver-relay: code `881c2ee2`, handoff `f2642e3d`

`af801c46` preserves region footprints. `881c2ee2` adds barriers for deferred writes and returned closures. Three targeted controls passed; full `refinement_call_arguments` and independent review are still required. Open: partial application, erased and dictionary argument offsets, aliased formals, indirect writes, repeated forwarding and shadowed proof uses. Carry actual formal identities through evidence carriers instead of scanning source names. Round 4 probes: `/tmp/relay-review/r4/RESULTS.md` if available.

Earlier review cases to retain as controls:
- New in the lane: N1 a handler label with a rigid type parameter (`handler Put a` inside `handler Put Nat`) is judged "cannot match" and skipped; fix: a label argument mentioning a type parameter is "may match", like regions (z1-rigid-inner-writes). N2 a refinement type whose predicate observes buffer content (`{ r: Nat | rd0 b <= r }`) is treated as evidence-free in `ty_may_hold_evidence`, `field_free`, `local_may_hold_evidence` (y7, y8, y9).
- Regressions vs round 2: R1 only the `decide` builtin attaches an evaluation origin; every call whose result may hold evidence needs one (u3 handle post-resume write, u4 return clause write). R2 refined components in Option/List/user fields (y3, y4, y6), same cause as N2.
- Pre-existing: P1 a later argument writes after an earlier proof/decision argument (`use-p b w W`): record every argument's uses again at the call point after the last argument (u5, u6, w4, w5). P2 constructor dated after its last field instead of its first (x1). P3 callee-made decision then a write in a tuple/argument (u1, u2).
- False refusals: k1/k2 (fresh decide after a write counted stale), v3n (refined value compared, no write).
- The lane now tracks region footprints, including writes in perform clauses. Re-review the `Mut` controls (`Dec (0 < copyOut m)` across `refSet m 0`) with the byte cases.
- Design summary of the lane: deferred code (memo demand, codata observation, force, effect performs, after-resume handler code, FromList literals, provider binds) writes where it runs; evidence age = oldest age a value holds or captures (generic walk over every Core node); uses recorded at args/fields/list elements/results; a call into a function whose body (transitively) does no byte reads/writes is not a write barrier.


### lane/termination-sound: code `5559e70c`, handoff `64f18752`

The agent reports `termination_regressions` 120 passed / 4 ignored, `letrec` 19/19 and two source-free refusals. The descending imported callback control is still ignored because it is falsely refused. The final change exports per-slot origins, removes the fallback that reused the supplier's argument origins, and forwards sub-dictionaries. It has not had independent re-review. Check rewrapping and reordered arguments, signature positions with repeated classes, transitive sub-dictionaries and binder forwarding to an import with no summary. Unknown relations must fail closed. Also revisit the guarded countdown inside `letrec` and retain unannotated inference coverage.

### lane/selfhost-iface: code `672ab429`, handoff `6df3d4c5`

The reader and projection probes passed on the lane, but real package parity is unverified. The writer still emits schema 10. `module-build` stopped at `unknown object unit root algebra/bits.&`. Run `bootstrap_interface` against an actual reader before landing. Include frozen snapshots and `quoted_totals` in the parity check.

## Stdlib / corpus work queue

The incremental module signature now excludes ordinary bodies. A provider edit rechecks readers that evaluated or specialized its code, including rules reading Core facts. The body-only, generated declaration, family projection, contract and signature controls passed. The first two source examples use `Vec/getCopy`; the filter counts down from the vector length. Its incremental library check and the bounded index runtime probe pass.

- Spawn-reach proofs: any spawned task that formats a number is refused (cancel-checkpoint rule is transitive; sweep `#[diverges]` marks on bounded leaf loops, e.g. data/bytes-builder.cinch:497 write-u64-dec-loop). Tool: list marks reachable from common task bodies (formatting, builders, crypto, collections, json); prove them with `#[decreases]` in dependency order. ~2867 sweep marks remain overall; known provable: run-iters-io, bootstrap-stats-loop, finite-range, gen-list-loop, compare-blocks, xor-blocks.
- Termination checker completeness gaps (from TerminationProofs2/CorpusIo): refinements on fields of `case` results are not read (blocks many parsers); `let x = if c then a else b` is opaque; pattern-bound variables (`Ok n`) get no integer sort; same-name false cycles (binder named like a top-level function); refined parameters not used as facts; literal measure bounds with a `let` (`#[decreases(20 - i)]`) fail; mutual-recursion callee measures read in the caller's env.
- Kafka concurrency redesign: kafka/client/group.cinch:655/:699 spawn workers whose row has `Mut r` (broker pool state in `Var r` cells in kafka/network/cluster.cinch, connection.cinch; ~230 Var uses). Move to MVar/Atomic/TVar or one owning worker with channels. Then kafka_client_runtime 0/2, kafka_managed_consumer 0/1, kafka_streams_eos 2/10 (also `plan-component` termination). Remaining kafka termination: streams/topology plan-component/plan-cycle, streams/driver run-node cycle and replay-checkpoint, streams/types hopping-loop, streams/assignor expand-range/owned-range, streams/checkpoint get-sources/get-stores, streams/runtime process-queues. terminal-ui: 29 loops still unproved (list in CorpusIo report).
- Corpus slice 2: seed inline sources in concurrency (withScope needs IO r, `work ()` on nullary computations, helper-string indentation, spin/ioSleep termination, [Blocking] via run-blocking; `.replace("  main: Int...")` patterns silently match nothing), optimizer (retired `rewrite ... match/replace/justify` -> `#[rewrite]`; signature-law justifications are no longer optimizer rules), codata (`Thunk {} Int` -> `[] Int`, retired Diverge expectations), wasm (old `->{.., Diverge}` scheme, `Raw.decode`, `UsesEval`); examples gpu-pipeline (`Result DeviceError (Array U32)`), http-world-record (`dma-contains-loop` wraps on U32 max: count in Nat), examples/source 03-10, packages opengl, postgres `oid-bool` export.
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
- Interface schema 12: `lane/selfhost-iface` through `672ab429` has a candidate reader and hash projections. The writer still emits schema 10. Verify against native package bytes, including `DWorld`, `DPrim` and summary digests. Finish class/instance declarations, admission, `item_sealed_fact`, Transparent bodies, `--lowering-scope` and `--dependency-checking`. The provider build stopped at `unknown object unit root algebra/bits.&`.
- Linking: `linked_private_units` rule (one rule for the base artifact and package objects), instantiation objects (slice 2b).
- Base artifact switch: base_artifact.rs via `cinch base-artifact --out DIR`, bootstrap_objects.rs reads the package .cpk, drop library-object-roots.json, own Tuple.N/<builtin>, Linux --gc-sections; fix tools/cinch-bootstrap bootstrap_tests.rs:619.
- Termination checker rules (all rounds), attribute temporal surface incl. #[recurrence], in-machine property clauses, machine short names resolved in the attribute's own module, Upgrade instance + meta/upgrades evidence (drop `upgrade` decl), M1.4 meta CLI + LSP surface, open-data constructor existentials, proof-kernel sign extension + countermodel replay, call-argument refinement facts and if-join, task capture in Concurrent rows (when landed).
- Then: cold `tooling/bootstrap.sh check` to a Stage 2/3 fixed point, pins and telemetry baseline bump in one main integration wave, `jws land` into main.
- Later: flat arena tables in both compilers (own lane after Stage 3 builds); M5 to M7 (M7 dogfoods meta/ inside compiler/).

## Meta and quotation follow-ups

- A bare `quote-value` inside a list literal becomes `Code`.
- A quotation whose kind is undecided, checked as `Code`, keeps no reified body.
- The seed now checks bare `quote-value` elements against the expected list element type. Keep the positive and negative cases in `meta_quote_capabilities` for Stage 3.
- The seed retains the body when uses select `Code`, and checks untyped syntax where it lands. `eval_executes_the_deferred_hole_body` exercises the runtime program, not just template splicing. Preserve this distinction in the self-hosted evaluator.

## lane/termination-sound (dictionary dispatch and termination soundness)

Merged Rounds 5–17 (`b47c2486`) into `lane/integrate`: bounded higher-order cancellability flow interpreter, indirect `run-blocking`/`run-blocking-with-cancel` tracking, applied cancel checkpoint isolation across quotations/handlers/lazy memos/`handle`/`do`/CPS, dictionary-dispatch origins/arity across interfaces, and `interface_differential` / `termination_regressions` suites.

## Lane selfhost-iface: schema 12 canonical contract projection

Two commits on this lane, both scoped to the reader, the writer's hash entry point, the loader, the reader program and `seed/tests/bootstrap_interface.rs`:

- `bd4583b6` (parent `9ea5c853`): the identity rule dispatches on the document's own schema. Schema 10 keeps the byte-substitution rule; schema 12 projects structurally (drops root `provenance`, `exports.typed_templates`, `exports.prim_evidence`, `exports.family_layout.units`, the declaration table's body half, and reduces `call_summary` to `{summary_digest}`) and reprints canonically. `contract-document` is the shared document rule, `iface-hash-document` the identity a producer calls, `iface-implementation-hash` the seed's body half. The loader accepts both schemas and defers its projection to the reader. `iface-schema-version` stays 10 (what this writer emits); `iface-schema-contract` is 12 (newest rule implemented).
- `672ab429`: the declaration partition matches the integration seed's `native_wire::split_implementation` through `69e20ae9`: `DFun` and `DWorld` are implementation only; a `DPrim` whose every `PrimBody` is verified (field 3 `false`) and justified (field 5 non-null) keeps a header with each fragment (field 2) nulled and the whole row in the body; any unverified or unjustified `DPrim` is header only; `DAttributed` projects with its inner row; a nested wrapper past `projection-fuel = 64` stays header only. `body-table` keeps the seed's four keys in canonical order.

Measured: `tooling/check-compiler-layout.sh` clean; `cargo check --test bootstrap_interface` no errors; the partition and both projections typecheck and prove terminating under the lane's `cinch`, and behavioral probes exit 0 for every partition branch, the full `contract-document` shape and `body-table`.

Remaining limitations: this writer still emits schema 10 documents (no `sealed`, `meta_*`, `open_variants` or full `call_summary`), because the pinned provider and the bootstrap tool's schema 10 `validate_contract` have not moved; that move is an integration item. `cargo test --test bootstrap_interface` was not run (needs the checked package and a reader build; no build slot). `module-build` is still blocked by the pre-existing provider failure `cinch: unknown object unit root algebra/bits.&`. The test reads the `Lib` contract from `build/Main.cpk` because the loose `.cinchif` writer is gone.
