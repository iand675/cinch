# Checking against compiled interfaces

Status: design, awaiting the integration owner's approval. Nothing here is implemented yet.

This document specifies how the seed compiler (`seed/`) checks a program against a dependency's compiled interface package instead of re-reading, re-parsing and re-checking that dependency's `.cinch` source. The base library is the first dependency it applies to; every vendored package follows the same path. It replaces the checked-checker snapshot in `seed/src/base_cache.rs`, and it makes the seed read the same structured interface content that the self-hosted compiler (`compiler/`, Stage 3) already writes and reads.

It implements [`specifications/modules-and-compilation-specification.md`](../specifications/modules-and-compilation-specification.md) sections 4 (verification interfaces and compilation), 8 (hygiene and binding: definition-site resolution and expansion provenance), 9 (dependencies across stages and modules) and 12 (compilation pipeline and artifacts). The artifact format is the one in [`compilation-and-interfaces.md`](compilation-and-interfaces.md) section 1; the package model is [`package-management.md`](package-management.md) sections 2 and 3. The invariants in `AGENTS.md` ("Never weaken proofs, refinements, or contracts across incremental caches") bind every section below.

---

## 1. Where the seed stands

### 1.1 Every dependency is checked from source

- The driver hands the parsed base modules and every program module, vendored packages included, to one call: `check::with_base_cache(... check_program_with_interface_hashes_owned(prelude_modules, modules, ...))` (`seed/src/driver.rs:8392-8408`).
- `--package-object` changes only code generation. `package_object_modules` (`driver.rs:7772-7803`) subtracts the package's modules from `emit_modules` (`driver.rs:8040-8051`); the modules are still parsed and checked. The driver says so: "The checked program still holds those bodies (the embedded family is checked first), so they are removed here" (`driver.rs:8654-8661`).
- Inside the checker the base and the program share one `Checker` (`seed/src/check.rs:6856-7762`, roughly 400 fields). Header collection runs Steps 1 to 5 over base and program modules in one order (`seed/src/check_decls.rs:35466-35625`), `finish_headers` computes layouts, foreign contracts, statics and verifies the base's `prim` bodies (`check_decls.rs:35673-35698`), and the base's bodies are checked before staging because "its functions and instances run during compile-time evaluation" (`check_decls.rs:35843-35853`).
- `base_cache.rs` stores that `Checker` plus the base's parsed syntax as a `BaseCheckpoint` (`check_decls.rs:35014-35026`), keyed on base bytes, compiler identity, environment and the settings in `base_check_config` (`check_decls.rs:35036-35060`). `base_split_refusal` (`check_decls.rs:35062-35103`) and the post-header checks in the split path (`check_decls.rs:35766-35831`) list every case where the program reaches into the base's own checking.

### 1.2 The interface already exists, but the seed never reads it as a checker input

`Iface` (`seed/src/interface.rs:1192-1241`) is written for every checked module and packed into CINCHPK1 (`seed/src/package_interfaces.rs:140-178`). The seed reads it back only for coherence and link checks, for `world` meta rules (`world_ifaces`, `driver.rs:8305-8320`, `check_decls.rs:35308-35320`), and in one test-only importer, `import_iface_assertions` (`check_decls.rs:12683`, called only from `check_decls.rs:55430`). No seed code turns a `resolved` scheme back into a checker type: the only readers of `resolved` walk it for identity graphs (`check_decls.rs:33861-33875`, `34069-34094`).

### 1.3 Stage 3 checks every module against interfaces

`tools/cinch-bootstrap/src/module_build.rs:957-1100` compiles each `compiler/` module with `--emit-object --interfaces provider.cpk`, where `provider.cpk` packs the base rows plus every built dependency's `layer.cpk` contract (`module_build.rs:650-690`). The self-hosted loader parses each contract once into a `LoadedInterface` (`compiler/cinch/load.cinch:78-93`) and the elaborator turns each one into a `DInterface` declaration carrying the whole document (`compiler/cinch/infer.cinch:1112-1130`). Its passes read the rows directly: nominal contracts and kinds (`infer/body.cinch:562-602`, `infer/driver.cinch:685-728`), instance rows (`infer/temporal.cinch:1306-1364`), capability types (`infer/alloc.cinch:562`), foreign rows (`infer/proof.cinch:948`), checked instance method bodies (`infer.cinch:1050`), and value schemes parsed from the row's canonical `scheme` text (`load.cinch:57-58`, `925-927`; `checked-scheme-spelling` at `load.cinch:701-703` requires that text to equal `resolved.scheme`).

Two things the steer assumed are not there yet, in either compiler:

- No interface carries `item_sealed_fact`. `SealedFact` is declared in `compiler/cinch/query/types.cinch:100-105` and nothing produces or reads it. Only `prim_proofs` (a receipt without the statement hash) and `LawFact` status strings travel.
- No interface carries `Transparent` bodies beyond the first-order numeric fragment (`seed/src/total.rs:1-70`: `total_body`, measures, `method_bodies`). `VisTransparent` exists only in the Stage 3 query cache key (`compiler/cinch/query/item-tree.cinch:237-262`). The portable declaration table `native_module` (section 3.3) carries span-free bodies for every portable function, Transparent or not.

### 1.4 The two compilers do not speak one schema today

The seed writes and accepts only schema 11 (`interface.rs:27`, `1912-1916`) and requires `meta_schemas`, `meta_facts`, `meta_rules`, `open_variants` and `call_summary` (`interface.rs:2319-2335`). Stage 3 writes schema 10 (`compiler/cinch/interface.cinch:101-102`) with none of those keys, plus top-level `upgrades` and `hotpatch` that schema 11 moved into `meta_facts` (`compiler/cinch/export.cinch:467-478`). The seed cannot read a Stage 3 `layer.cpk`. `compilation-and-interfaces.md` section 1 ("Both `seed/` and `compiler/` speak interface schema 10") is stale.

### 1.5 Measured shape of the base interface

From `build/Main.cpk` of a one-line program (`main: Int`, `main = 42`), built by the seed at the lane base (`4ec61f8e`), debug profile. The base closure is 55 modules:

| Table | Rows | Structured today |
|---|---|---|
| `exports.values` | 3191 | `resolved` present on 3050; absent on 141 |
| `exports.types` / ctors | 245 / 206 | ctor `resolved` on all 206; field types are display strings |
| `exports.signatures` / methods | 244 / 432 | `resolved` absent on 10 methods |
| `exports.instances` | 264 | `resolved` absent on 1; 45 checked `method_bodies` |
| `exports.native_module` declarations | DSig 1008, DFun 1008, DPrim 466, DInstance 257, DClass 117, DData 55 | 395 identities listed `unsupported` |
| `prim_proofs` / `assertions` / `laws` | 412 / 112 / 53 | fact rows |
| `total_body` on values | 90 | packed checked graphs |

The 141 values without `resolved` are proposition-typed proof items (`data/bool.and-assoc: (a: Bool) -> ... == ...`), refinements over builtin measures (`int-div: Int -> { r: Int | NonZero r } -> Int`), indexed region types (`vec-stream: forall (n: Nat) a region. Ref region Vec n a -> ...`) and the `Nonempty` evidence constraint. The `unsupported` identities are classes with associated declarations (`category/functor.Functor`), `prop` declarations (`algebra/arithmetic.NonZero`), proof items, and every declaration kind `native_wire` has no tag for (section 3.3).

The same run with `CINCH_BASE_CACHE=0 CINCH_TRACE_DRIVER_PHASES=1 cinch check` spent 0.43 s in header collection, 1.19 s in `finish_headers` (layouts, foreign contracts, statics, base `prim` verification) and 1.93 s checking base bodies, out of 3.6 s before staging. Debug build; proportions only.

---

## 2. Inventory: what a consumer's check reads from a dependency

Each row names the checker state the source path derives from the dependency's syntax, where it is filled, what the interface carries today, and in what form. "Display" means a rendered string no reader may parse for identities (`interface.rs:553-555`). "Canonical" means the identity-qualified `resolved` text that Stage 3 parses. "Portable" means the identity-resolved, span-free syntax tree of `native_module` (`seed/src/native_wire.rs`).

### 2.1 Names, modules and parsing

| Item | Seed state (filled at) | Interface today | Form / gap |
|---|---|---|---|
| Module set, nesting | `module_names`, `parent_module`, `nested_children`, `embedded_modules`, `shadowed_modules` (`check_decls.rs:35404-35432`) | `module`, `imports` (`IfaceRef`), `extra.parent_module` (`check_decls.rs:36378-36383`) | Structured. No `embedded`/package-owner flag. |
| Import views and export surface | `module_views` (`check_decls.rs:6544`), `module_exports`, `module_surface` (`finish_module_surface`, `check_decls.rs:37607`, `37883`), `declared_surface_names` | export rows' `name` plus defining `symbol`; re-exports appear as rows of the facade (`prelude` lists `int-div`) | Structured for public names. Private surface and import aliases absent; the consumer needs only the public surface. |
| Fixities | facade fixity table read before any module parses (`driver.rs:1415-1450`), `module_fixities` (`check_decls.rs:6790`) | `exports.fixities` (public operators) | Structured. The driver must read it before parsing the program (section 4.6). |
| Name resolution recorded in syntax | `declaration_bindings`, `ast::Name::record_binding` (`check_decls.rs:6596-6605`); the reason `BaseCheckpoint` keeps the AST (`check_decls.rs:35018-35020`) | portable syntax is already identity-resolved (`native_wire.rs:846`, resolver at `check_decls.rs:36252-36277`) | Portable. |

### 2.2 Types and declarations

| Item | Seed state (filled at) | Interface today | Form / gap |
|---|---|---|---|
| `data`, `record`, constructors | `TypeKind` (`check.rs:5171-5185`), `types`/`qualified_types` (`check_decls.rs:3104`), constructor `values`, `ctor_local_ty_params`, `strict_positive_payload` | `TypeExport` (`interface.rs:605-625`), `CtorExport` (`interface.rs:532-541`), `NominalContract` (`interface.rs:576-589`); `DData`/`DRecord` portable rows | Ctor schemes canonical; field types display; positivity payload and GADT local parameters absent. |
| `codata`, `opaque`, capability, `Share` | `codata_types` (`check_decls.rs:5804`), `capability_types` (`5678`) | `TypeExport.kind`, `capability`, `share`; `DCodata` portable | `opaque` and `codata` without portable rows. |
| Refinement types (`refine`) | `TypeKind.refine: RefineInfo` (`check.rs:4971`) | `RefinementExport { binder, carrier, predicate }` (`interface.rs:637-641`) | Display strings. |
| Type aliases | `type_aliases` (`check_decls.rs:3369`), `expanded_type_aliases` | `extra.type_aliases` on 3 of 55 modules | Partial, no portable row. |
| Type and data families, instances | `idx_type_families` (`check_decls.rs:5535`, `8547`), `data_type_family_returns` (`8550`), `data_instance_patterns`, `data_instance_ctors`, `open_data_families`, `data_family_ctor_modules` | Seed writes none. Stage 3 writes `type_families`, `data_families`, `promoted_ctors`, `data_param_kinds`, `promoted_fns` (`export.cinch:450-462`); the seed keeps them as opaque `extra` (`interface.rs:2337-2341`) | Gap. Family equations are `Transparent` and must be span-free bodies. |
| Effects and operations | `effects: EffectInfo` (`check.rs:5755`, filled `check_decls.rs:9329`), `effect_bindings` (`6578`), `effect_ops`, `type_param_effects` | operations as values with display-only schemes (`export.cinch:65-67`) | Gap: no effect declaration row. |
| Module parameters and units | `module_params` (`check_decls.rs:10477`), `own_mod_param_asts`/`mod_param_asts` (AST), `unit_decls` (`6774`) | `params` (display), `units` (`UnitExport`) | Display; parameter syntax absent. |

### 2.3 Values and schemes

| Item | Seed state (filled at) | Interface today | Form / gap |
|---|---|---|---|
| Value schemes | `ValueInfo` (`check.rs:4953-4958`), `values`/`qualified` (`check_decls.rs:1129-1186`), `top_schemes` (`4689`), `syntax_implicit_values`, `syntax_context_values` | `ValueExport.scheme` (display) and `resolved: ResolvedScheme` (canonical text plus `quantifiers`, `nominals`, `measures`; `interface.rs:504-563`) | Canonical on 3050/3191. Effects (`[IO r]`), multiplicities (`%1`), refinements (`{ r: T | p }`), dependent binders and `=>` constraints are spelled in the text. Absent for propositions, measure refinements, indexed region types. |
| Private values | same tables, every module member | only portable `DSig` rows and `native_module.bindings` (`resolved` per function body, `native_wire.rs:11-15`) | Portable for supported declarations. |
| Kernel eligibility, keyed ordering | `fn_hints` (`check_decls.rs:30191`) | `ValueExport.kernel`, `keyed_ordering` | Structured. |

### 2.4 Classes and instances

| Item | Seed state (filled at) | Interface today | Form / gap |
|---|---|---|---|
| Classes | `SigInfo` (`check.rs:5432-5440`) with `defaults: Vec<(String, Vec<ast::Equation>)>`; `sigs`/`class_sigs`/`qualified_sigs` (`check_decls.rs:5679-5681`), `method_defaults` (`11142`), `class_law_contracts` (`9141`) | `SigExport`, `MethodExport` (slot, canonical scheme, `default` clauses JSON), `ClassLawExport` syntax (`interface.rs:645-734`); `DClass` portable | Defaults are re-checked inside every consumer instance that omits them, so their syntax and spans are needed. Associated members unsupported in `DClass` (`native_wire.rs:667`). |
| Instances and coherence | `InstanceInfo` (`check.rs:5452-5468`), `instance_list` (`check_decls.rs:11189`), `instances` (by class), `instances_by_name`, `instance_declarations`, `known_inst_names`, `instance_defs_pending` (`6937`), `named_instance_methods`, `DeclarationInstanceSeed` fixpoint (`check_decls.rs:35631-35672`) | `InstanceExport` (`interface.rs:738-756`): target and context display, `resolved`, `method_contracts`, `method_bodies`, `implicit`; `DInstance` portable; `check_coherence` (`interface.rs:128-150`) | Ordinal in `instance_list` not recorded; resolution and ambiguity messages depend on it. Unnamed instances are named from their span (`native_wire.rs:686`). |
| Derived instances | `derive.rs` desugars `deriving` into ordinary instances before collection (`derive.rs:1-8`); derive requests read syntax (`check_decls.rs:44654-44700`) | appear as ordinary instances | No provenance that an instance was derived. |
| Represent instances, niches | `represent_instances`, `implicit_reprs` (`check_represent.rs:432-434`), `poly_repr_templates` (`2417`), `niche_plans` (`check_decls.rs:30427`), `layout_recipes` (`8280`), `unboxed_ctors` (`30260`) | `abi.layouts` for `repr` types only, `units` | Recomputable from headers; plans absent. |

### 2.5 Proof-bearing items, Transparent bodies, prims

| Item | Seed state (filled at) | Interface today | Form / gap |
|---|---|---|---|
| `prop`, logical, `spec`, `corec`, proofs | `prop_defs` (`check_decls.rs:8675`), `logical`/`corec` (`4919-4922`), `spec_equations` (`7152`), `checked_proofs` (`10723`), `proof_todos`, `lemma_records`, `proof_records` | proof items as values without `resolved`; `assumptions.declared` | Gap: no sealed fact. |
| Simp lemmas and rewrite rules | `simp_lemmas` (`check_decls.rs:10735`, `47636`), read across modules by the consumer (`check_terms.rs:10734-10745`); `rewrites`, `pending_law_rewrites` (`47652`, `48618`) | none | Gap. |
| Laws | `law_obligations`, `law_rows` (`check_decls.rs:19381-19406`), `mutation_laws` | `LawFact` (status string), `ClassLawExport.syntax` | Status only. |
| Transparent bodies for unfolding | `erasure_bodies` (`check_decls.rs:17877-17880`), `interface_total_bodies` (`check_total.rs:631`), `ev_poly_defs` (`check_decls.rs:17915`), `native_source_cohort` | `total_body`, `measures`, `method_bodies` (first-order numeric graphs); portable `DFun` rows (all supported functions) | The split path refuses a program whose "proofs reach base definitions" (`check_decls.rs:35815-35822`); bodies beyond the numeric fragment travel only as portable syntax. |
| `prim` plans and receipts | `pending_prims` (`check_decls.rs:7770`), `prims`, `prims_by_unit` (`check.rs:9019`), `PrimPlan` (`core.rs:5577`), verified by `check_prims_for` (`check_decls.rs:18302`) | `prim_proofs` (`PrimProofFact`, no body hash, `interface.rs:993-999`); `DPrim` portable rows carry the target IR text | Consumer needs a `PrimPlan` for every prim it calls; the receipt must replace re-verification. |
| Machines, temporal contracts | `pending_machines`, `critical_machines` (`check_decls.rs:6941`), `temporal_rows` (`check_temporal_def.rs:351`), `contract_facts` | `ContractFact` rows | No machine rows. |
| Safety, cancellation, termination | `safety_attrs` (`check_decls.rs:28204`), `safety_facts` (`12624`), `module_safety` (`6438`), `diverges_defs` (`4786`), `decreases_attrs`, wrap sets | `AssertionFact` (sorted strings) | Structured strings; `import_iface_assertions` is the model importer. |
| Foreign, statics | `foreign_plans` (`check_decls.rs:2028-2043`), `module_foreign`, `statics` (`18263`) | `ForeignExport` (structured), `assumptions.foreign` | Statics absent. |
| Task forwarders | `task_forwarders`, `prepare_task_forwarders` | none; Stage 3 says their transfer obligations "cannot travel through this interface schema" (`export.cinch:866-874`) | Gap. |

### 2.6 Compile-time evaluation and staging

| Item | Seed state (filled at) | Interface today | Form / gap |
|---|---|---|---|
| Ordinary definitions run at compile time | `compile_ordinary_on_demand` checks a definition early from `top_equations` of any module (`check_decls.rs:39781-39830`) | portable `DFun` rows (only `modifier: None` equations, `native_wire.rs:627-633`) | Portable, unspanned. |
| Instance methods run at compile time | `ensure_instance` re-checks a pending instance declaration (`check_decls.rs:39835-39860`), `eval_dictionary_projection` | `DInstance` portable | Portable, unspanned. |
| `stage` definitions and macros | `staging` (`check_decls.rs:4929-4932`), `macros: MacroInfo` with definition span (`check.rs:7775-7784`, `check_decls.rs:4940`), `compile_unit` (`check_decls.rs:37530`), `stage_definition_scopes`, `staging_fns`, `macro_attr_names`, `module_stage_imports` | none (stage-modified equations are not portable rows) | Gap. Hygiene requires definition-site resolution (spec section 8), which identity-resolved syntax gives by construction. |
| Expansion provenance | expansion arena indexed by generated span (`seed/src/lexer.rs:160-170`) | none | Gap; base checks record no expansions today (`check_decls.rs:35756-35757`). |

### 2.7 Meta, reflection and open types

| Item | Seed state (filled at) | Interface today | Form / gap |
|---|---|---|---|
| Meta declarations | `meta_state` (`meta_driver.rs:427`): tables, lattices, attrs, rules, lints, facts, `use meta`, snapshots, tests, `meta fn` names (`check_decls.rs:6945-7075`) | `meta_schemas`, `meta_facts`, `meta_rules` (serialized `RelPlan`), `call_summary` | Structured for exported tables and rules. Seed only. |
| Reflection projections | `source_decls_snap` (`check_decls.rs:6624-6626`) feeds `meta/source-decls` (`44389-44420`), `meta/types`/`meta/fields`/`meta/ctors` (`44730-44960`), `meta/source-instances`/`meta/instances` (`45150-45170`), `meta/ParamNeeds` from syntax types (`45390-45420`), derive requests (`44654`) | none | Gap. All skip `embedded_modules` (the base) but include vendored modules, whose rows come from their source today. |
| Open types | `open_type_scopes` (`check_decls.rs:5563`, `9354`), `static_open_ctors`, `open_world_ctors_meta`, `meta_open_variants`, `seal_package_open_data` (`49397`) | `TypeExport.open_scope`, `open_variants` | Structured; already applied from `world_ifaces` (`check_decls.rs:35308-35320`). |
| Upgrades, hotpatch | `upgrade_evidence` (`check_decls.rs:20950`), `hotpatch_entries` (`20976`) | `meta_facts` rows | Structured. |

### 2.8 Editor, diagnostics, determinism

| Item | Seed state | Interface today | Gap |
|---|---|---|---|
| Go-to-definition, hover | `analysis.rs:1491-1502` parses the prelude to index it; `editor_references` | none | Needs provenance (section 3.4) or the shipped source. |
| Diagnostic locations | `Span` is an interned `(line, col)` (`lexer.rs:28-40`); the file comes from `module_files` (`check_decls.rs:34878-34888`) | none | Needs provenance. |
| Name counters | `lam_counter` is global: hoisted lambdas are `{hint}.lam{n}` (`check.rs:790-860`), `letrec#n` (`check.rs:21399`), `$law-equality-n`, `<law-predicate>.n`, optic names | n/a | A program's symbol names depend on how many lambdas its dependencies hoisted. |
| Interned ids, display | `value_layout_intern`, `region_counter` (`check.rs:8494`), `?m{n}` display (`types.rs:4747`) | n/a | Same dependence. |

---

## 3. The interface schema both compilers read

### 3.1 One schema, versioned inside CINCHPK1 v1

- The file format stays CINCHPK1 format 1: the nine sections (`strings`, `modules`, `values`, `bodies`, `edges`, `nodes`, `operands`, `documents`, `abi`; `package_interfaces.rs:140-178`) and the tagged document encoding (`package_interfaces.rs:217-310`) do not change. Everything below is new keys inside each module's document.
- The document's `schema` becomes 12 in both compilers at once. Schema 12 is schema 11 plus the tables in sections 3.3 to 3.6. Stage 3 parity: Stage 3 moves from 10 to 12, writes `meta_schemas`, `meta_facts`, `meta_rules`, `open_variants` and `call_summary` (empty where it has no meta implementation) and stops writing top-level `upgrades`/`hotpatch`. Both readers reject any other version; there is no compatibility shim.
- Each new table carries its own `schema` integer, as `native_module` already does (`native_wire.rs:1428-1430`), so a table can evolve without renumbering the document.
- `compilation-and-interfaces.md` section 1 is corrected when schema 12 lands.

### 3.2 Contract rows (existing, made total)

`exports.values`, `types`, `signatures`, `instances`, `fixities`, `foreign` and their `resolved` schemes stay the contract projection that `iface_hash` covers and Stage 3 elaborates. Schema 12 makes `resolved` mandatory on every value, constructor, method and instance row of a module that publishes a declaration table: the 152 rows absent today (section 1.5) gain canonical spellings for propositions (`==`, `<=` over identity-qualified terms), builtin measure refinements (`NonZero`, `r < a1`), indexed region types and evidence constraints. The importer validates against these rows (section 4.3); it does not elaborate them.

### 3.3 Declaration table (`exports.native_module`, generalized)

The table every seed interface already carries (`check_decls.rs:36376`, refused if missing at `36370-36375`) becomes the module's complete declaration table, schema 2:

```text
native_module = { schema: 2, module, source_hash,
                  declarations: [Decl],        -- every declaration of the module, public and private
                  bindings: [{identity, resolved, mutator}],
                  unsupported: [] }            -- must be empty for an importable module
```

- Syntax is identity-resolved and span-free, as today: every global reference is an `i.`-spelled identity (`interface.rs:80-95`), every binder is local, so a reader needs no scope and definition-site resolution holds by construction (spec section 8).
- Coverage grows from `DSig DFun DData DRecord DCodata DClass DInstance DPrim DMutator` (`native_wire.rs:626-707`) to every `ast::Decl` variant (`ast.rs:2190-2220`): `DTypeAlias`, `DOpaque`, `DRefine`/`DProp`, `DTypeFamily` with equations, `DDataFamily`, `DTypeInstance`, `DDataInstance`, `DOpenData`, `DExtend`, `DEffect` with operations, `DStatic`, `DForeign`, `DMachine`, `DContract`, `DProof`/`DSpec`/`DLaw`/`DRewrite`/`DCorec` (statement and body), class associated members, `stage`- and `macro`-modified `DSig`/`DFun`, every `meta` declaration (`MetaDecl` variants at `ast.rs:1924-1965`), module parameter blocks, and a generic `DAttributed [attr] decl` wrapper so attributes travel with the declaration. Tags follow Stage 3's existing spellings in `compiler/cinch/mutation-wire.cinch:205-222` and `compiler/cinch/incremental.cinch:100-170` (`DEffect`, `DForeign`, `DStatic`, `DOpaque`, `DRefine`, `DFixity`, ...). Stage 3 parity: its `declaration-document` gains the same tags and its `native-module-valid` (`mutation-wire.cinch:424-440`) the same schema.
- Declaration order is source order within the module. The table is the only carrier of a declaration's syntax; there is no second encoding of the same declaration.

### 3.4 Provenance table (`provenance`, outside the contract hash)

```text
provenance = { schema: 1, file: "<package-relative path>",
               spans: [[decl_index, [[line, col], ...]]],    -- pre-order over span-bearing nodes
               expansions: [[call_span, macro_identity]] }
```

- One `(line, col)` per span-bearing node, in the pre-order the decoder visits, per declaration. The decoder zips them back as it rebuilds syntax; a count mismatch refuses the artifact.
- `provenance` is excluded from `iface_hash` exactly as `source_hash`, `compiler` and `units` are (`interface.rs:1716-1755`): moving a definition does not change the contract, and Transparent bodies in the contract stay span-free as `AGENTS.md` requires.
- Unnamed instances are named from their span (`native_wire.rs:686`), so their spans must round-trip exactly.

### 3.5 Sealed facts (`sealed`, in the contract hash)

One row per proof-bearing item (`proof`, `spec`, `law`, `rewrite`, `prim`, `machine`, `refines`, `contract`, `corec`), field for field Stage 3's `SealedFact` (`query/types.cinch:100-105`) plus the receipt it hashes:

```text
sealed = [{ name: <identity>, kind, statement_hash, sealed: Bool,
            receipt: { tier, tcb: [..], semantics_id, evidence_hash } , receipt_hash }]
```

- `statement_hash` is the FNV hash of the item's canonical, span-free statement (its portable declaration row minus the body for opaque proofs).
- `prim_proofs`, the law `status` strings and `ContractFact` become projections of `sealed`; they are kept as views for readers, not as second sources.
- The importer never re-runs a verification the receipt covers; a consumer that needs a stronger tier than the receipt names re-verifies from the portable row and reports it as its own receipt.

### 3.6 Instance ordinals and derived provenance

`InstanceExport` gains `ordinal` (the instance's position among the module's instances in collection order) and `derived: Option<class identity>`. Both are in the contract hash: instance search order is observable in diagnostics.

### 3.7 What stays outside the importer

- `ifaceopt` Core templates and bodies (`seed/src/ifaceopt.rs:1-45`) remain optimisation artifacts for the inliner, outside interface identity. The importer never reads them; compile-time evaluation uses portable bodies (section 4.5).
- Object code and execution ABI (`abi` section, `package.abi.json`) belong to the BaseAsLibrary lane.

---

## 4. The importer

### 4.1 Imported and source modules

The checker gets one new input: the mapped packages a build checks against. Every module is either **source** (parsed and checked as today) or **imported** (from a mapped package). `Checker` gains `imported: HashMap<String, ImportedModule>` recording the package identity, document and contract hash per imported module. Imported modules:

- are never passed to `check_module_bodies`, never produce `FnDef`s in `fns`, never get `fns` removed afterwards;
- answer every header query (`lookup_type`, `resolve_var`, `lookup_sig`, instance search) from the same tables a source module fills, so no consumer-side reader needs to know where an item came from;
- publish their interface by passing the package's own document through unchanged, so `build/Main.cpk` is byte-identical to the source path's (`seed/tests/base_cache.rs:166-189` pins this for the cache);
- keep `embedded_modules` semantics for the base (reflection exclusions at `check_decls.rs:44305`, `44390`, `44834`, `45160` are unchanged).

### 4.2 Admission

Before any table is touched, per package, in manifest order:

1. CINCHPK1 header and section directory (`package_interfaces.rs:140-178`); every document's `iface_hash` and module name against the manifest row (`package_interfaces.rs:198-224`).
2. Schema 12; every table schema known; `native_module.unsupported` empty.
3. Profile identity: the package was built for the consumer's target profile, build profiles, staging mode and checker settings, the same inputs `base_check_config` keys on today (`check_decls.rs:35036-35060`). Conditional declarations are resolved before syntax exists (`check_decls.rs:35150-35155`), so a package is per-profile.
4. Compiler identity: the artifact's `compiler` equals this compiler's. A mismatch refuses with a diagnostic naming both; it never falls back silently.
5. Import closure: every `IfaceRef` resolves to an admitted module with the same hash.

### 4.3 Header import

The importer decodes each imported module's declaration table into header syntax (signatures, type, class, instance, effect, family and meta declarations; bodies stay undecoded rows) with names pre-bound to their identities and spans restored from provenance, then runs the checker's own header passes over it: Steps 1 to 5 (`check_decls.rs:35466-35625`), `convert_instance_heads`, `validate_scheme_and_type_opacity`, `finish_headers` minus verification. This is the "base only" half of today's split path (`HeaderPart::Base`, `check_decls.rs:35629-35672`), fed from the artifact instead of the parser.

- Identical tables by construction: the same conversion code runs over the same identity-resolved syntax, in the same module order (the package's SCC order, `interface.rs:425-468`), so schemes, kinds, instance ordinals and layout plans match the source path's.
- Validation, not a second source: after import, each imported value, constructor, method and instance's scheme is rendered canonically and compared with its contract row's `resolved.scheme`; `compute_layouts` results are compared with `abi.layouts`. A mismatch refuses the artifact as corrupt.
- `prim` plans are built from `DPrim` rows; `check_prims_for` admits the `sealed` receipt instead of verifying (`check_decls.rs:18302`, `18860-18880`). Laws, temporal contracts, safety assertions and divergence facts install from `sealed` and `assertions` (generalizing `import_iface_assertions`, `check_decls.rs:12683-12700`).
- Cost: header collection was 0.43 s of a 3.6 s base check in the measurement of section 1.5; verification and body checking, the rest, do not run.

Why replay headers rather than install checked tables directly: the alternative is a serialization of the seed's `Ty`/`Scheme`/`TypeKind`/`InstanceInfo`, which is a seed-private encoding Stage 3 cannot read, the "checked-checker-state snapshot" this lane replaces under another name. Elaborating a contract row's canonical text instead (Stage 3's approach) covers public items only, while the seed checker reads private instances, private helpers of Transparent bodies and private types reached through nominal contracts; and re-deriving a scheme from its rendering is not guaranteed to reproduce binder names and order byte for byte. Header replay reads the one shared declaration table, covers private items, and reuses the code whose output it must equal.

### 4.4 Bodies the consumer needs

Imported bodies are decoded lazily, only for these readers, and checked by the ordinary checker exactly when the source path would check them:

| Reader | Source path today | Interface path |
|---|---|---|
| Compile-time evaluation of an ordinary definition | `compile_ordinary_on_demand` (`check_decls.rs:39781-39830`) over `top_equations` | same function; `top_equations` decodes the definition's `DFun` row on first use |
| Compile-time instance methods | `ensure_instance` (`check_decls.rs:39835-39860`) | same; decodes the `DInstance` row |
| `stage` definitions and macros | `compile_unit` (`check_decls.rs:37530`) | same; decodes stage-modified rows; `MacroInfo.span` from provenance |
| Class defaults in consumer instances | `SigInfo.defaults` AST | decoded from `DClass` member rows with spans |
| Proof unfolding of Transparent items | `erasure_bodies`, `interface_total_bodies`, `native_source_cohort` | decoded Transparent row, checked on demand, recorded in `checked_early` |
| Simp lemmas, rewrites | `simp_lemmas`, `rewrites` from checked proofs | rebuilt from `DProof`/`DRewrite` statements; soundness from `sealed` |

A body checked on demand for an imported module is checked under that module's scope, which for identity-resolved syntax is empty: no consumer declaration can capture a name in it (spec section 8).

### 4.5 Meta tables and reflection

- Imported `meta` declarations decode into `meta_state` as Step 5 collects them from source (`check_decls.rs:6945-7075`), with spans from provenance.
- `source_decls_snap` (`check_decls.rs:6624-6626`) is filled from the decoded declaration table, attributes included, so `populate_meta_step1`/`step2` (`check_decls.rs:44216`, `44717`) produce the same `meta/source-decls`, `meta/types`, `meta/fields`, `meta/ctors`, `meta/source-instances`, `meta/ParamNeeds` rows and derive requests for vendored packages as today, and still none for the base.
- `world_ifaces` stops being a separate list: imported modules are the world. `apply_program`'s open-scope install (`check_decls.rs:35308-35320`) and Step 3 demand (`check_decls.rs:35887-35960`) read the imported modules.

### 4.6 Driver

- The base package's exported fixities are read from its artifact before the program is parsed, replacing the facade parse in `parse_prelude_package` (`driver.rs:1415-1450`).
- Modules covered by a mapped package are removed from `project.order` before parsing, not only from `emit_modules` (`driver.rs:8040-8051`).
- WIT adapters: today their vocabulary is spliced into the facade text before parsing (`driver.rs:4320-4337`) and forces an inline base (`check_decls.rs:35082-35084`). Under this design the adapter vocabulary is a synthesized source module importing the base, checked as source.

### 4.7 Diagnostics

A diagnostic located in an imported module (a default method body failing at the consumer's instance, a compile-time evaluation error inside a dependency function, a macro expansion) renders with the span from provenance and the file the source path would print. Today that file is `module_files[module]`, the path the driver discovered (`driver.rs:8272-8281`), which depends on where the source sits. Section 6 slice 0 makes both paths print `<package>/<package-relative path>`; the provenance `file` is that string.

---

## 5. Differential testing

Every slice is gated on byte-identical outputs between the source path and the interface path.

1. **Modes.** `DriverOptions` gains `dependency_checking: Source | Interface`. `Source` is today's behaviour; `Interface` maps the packages the build names (`--package-object`, and the base artifact from slice 8). Both modes run in one binary.
2. **Corpus runner** (`seed/tests/interface_differential.rs`): for each program, build the dependency artifacts once (`cinch emit-object` / `pkg::materialize`), then run `check`, `emit-ir`, `build` and `core emit --stage=checked` in both modes and compare exit status, stdout, stderr, SARIF, the `.ll`, `build/<entry>.cpk` and the Core dump byte for byte. Corpus: `seed/tests` programs (`package_link`, `pkg_postgres`, `m1_3b_relational_pipeline`, `m1_3c_relational_pipeline`, the `meta_*` suites, `termination_regressions`), `examples/`, the checked reference examples, a set of deliberately failing programs (one per diagnostic family that can point into a dependency), and the `compiler/` module graph as the largest consumer of the base.
3. **Table digest.** A debug-only `Checker::import_digest()` renders, sorted, every table section 2 lists for the imported modules. In `Interface` mode under `CINCH_INTERFACE_CHECK=verify`, the driver also runs the source path in-process and reports the first differing table and key. End-output diffs say that something differs; the digest says which table.
4. **Self-consistency first.** Slice 0 lands the runner comparing `Source` against `Source` (two runs, cold) so nondeterminism is found before any importer code exists.
5. **Reference path.** The reference is the split path (base checked alone, program on top), not the combined check: section 7, risk 2.

---

## 6. Slice plan

Each slice lands green on the full gates (`cargo test --lib` against the recorded failure baseline, `package_link`, `pkg_postgres`, `m1_3b_relational_pipeline`, `m1_3c_relational_pipeline`, the `meta_*` suites, the differential runner). Until slice 7 the importer runs only under `dependency_checking = Interface`, which nothing selects by default; it refuses a package it cannot fully import with a diagnostic naming the declaration, and never mixes source and imported checking within one package.

| Slice | Content | Stage 3 parity | Rough size |
|---|---|---|---|
| 0. Determinism and schema | Per-definition name counters (`lam`, `letrec#`, `$law-equality-`, `<law-predicate>.`, optic names); structural keys for `value_layout_intern` and region names; diagnostic file display `<package>/<path>`; schema 12 in both compilers (seed requires it, Stage 3 writes meta tables); differential runner `Source` vs `Source`. Goldens change once. | schema 12 writer and reader | M, about 1000 lines plus golden updates |
| 1. Types, values, effects | Declaration table schema 2 for `DSig`, data/record/codata/opaque, aliases, effects and operations, fixities; provenance table; decoder to header syntax; header import Steps 1 to 5 for these kinds; `resolved` made total for values and constructors (the 141); scheme and layout validation; `Checker.imported`; `.cpk` passthrough. | same tags in `declaration-document`; `provenance` written | L, about 3000 lines |
| 2. Classes, instances, coherence | `DClass` with associated members, defaults with spans, laws; `DInstance` with `ordinal` and `derived`; `DeclarationInstanceSeed` over imported heads; coherence; derived instances. | `ordinal`, `derived` | L, about 2000 lines |
| 3. Families and Transparent bodies | `DTypeFamily`/`DDataFamily`/instances with span-free equations (replacing Stage 3's `extra.type_families` tables with declaration rows); `refine`, `spec`, `total`, `stage`, `machine` bodies; on-demand body check for unfolding and `native_source_cohort`. | move family tables into declaration rows | L, about 2000 lines |
| 4. Sealed facts | `sealed` table; `prim` plans from `DPrim` with receipt admission; laws, temporal contracts, machines, safety and divergence facts; simp lemmas and rewrites; proof records. | write `SealedFact` rows | M-L, about 1500 lines |
| 5. Meta and reflection | All `MetaDecl` rows; `meta_state` and `source_decls_snap` from imported declarations; reflection projections; `world_ifaces` folded into imported modules. | carry meta declaration rows (Stage 3 has no meta engine; it validates and passes them through) | M-L, about 1500 lines |
| 6. Compile-time evaluation | Stage- and macro-modified rows, `MacroInfo` spans, expansion provenance; lazy `top_equations` decoding for `compile_ordinary_on_demand`, `ensure_instance`, `compile_unit`. | stage rows in `declaration-document` | L, about 1500 lines |
| 7. Vendored packages | `--package-object` and installed dependencies check through the importer by default; their modules are not parsed; `world_ifaces` path deleted. | none | M, about 800 lines |
| 8. The base | Base artifact (BaseAsLibrary lane) checked through the importer; fixities from the artifact; WIT adapters as a synthesized module; delete `base_cache.rs`, `BaseCheckpoint`, `base_split_refusal`, `#[derive(Snap)]` on `Checker` and the `snap` machinery it alone needs; migrate the ten tests that mutate a private `CINCH_BASE` copy to build a base artifact from that copy; LSP reads provenance (or shipped sources) for go-to-definition. | Stage 3 reads the seed-built base artifact unchanged | L, about 2500 lines, mostly deletions |

---

## 7. Risks

Ordered by how hard byte identity will be.

1. **Global counters.** User symbol names depend on dependency checking today (`{hint}.lam{n}` with a checker-wide counter, `check.rs:790-860`, `21399`). Without slice 0 no imported dependency can produce identical IR. Slice 0 changes every golden that contains a hoisted lambda name, once.
2. **Program headers that change dependency bodies.** In the combined check a program's headers can alter how base bodies check: an instance of a base class at a base type, an extension of a base open type, a proof that reaches a base definition, a module named like a base type (`check_decls.rs:35766-35831`). A precompiled dependency cannot see its consumers, so for these programs the interface path matches the split path and not the combined one. The decision needed is in section 8, question 2.
3. **Instance order and the declaration-evidence fixpoint.** Resolution and ambiguity messages follow `instance_list` order; headers that need global evidence iterate provisional checkers to a fixpoint (`check_decls.rs:35631-35672`). Importing in the package's SCC order with recorded ordinals must reproduce the order exactly.
4. **Spans.** Unnamed instance identities, `meta/source-decls` spans and every diagnostic inside a dependency need exact `(line, col)`. Expansion spans index a thread-local arena by position (`lexer.rs:160-170`), so a dependency with macro expansions shifts the consumer's expansion indices; provenance must record expansions and the importer must replay them in order.
5. **File paths in diagnostics** (section 4.7): changing the source path's rendering is a visible output change.
6. **Per-profile artifacts.** Conditional declarations, `prim` body selection, word size, `jpl`, `deny_todo`, `allow_eval` and staging mode are fixed when a package is checked (`check_decls.rs:35036-35060`, `35150-35155`). One artifact per profile; a mismatch refuses.
7. **Contract hash includes every body.** `exports.native_module` is part of `iface_hash` (`interface.rs:1709-1713`), and it holds every portable function body plus `source_hash`, so any edit changes the hash and early cutoff never fires for seed-built modules. Not a byte-identity risk; an invalidation one (section 8, question 3).
8. **Schema skew with Stage 3.** Stage 3 writes 10, the seed reads 11 only. Slice 0 moves both; a Stage 3 change can require moving bootstrap pins, which this lane may not do.
9. **Compiler identity.** `.cpk` passthrough is identical only when the producer and the consumer are the same compiler build; admission refuses otherwise.

---

## 8. Open questions

For the integration owner unless marked for the user.

1. **Header replay.** Approve section 4.3: the importer rebuilds headers from the shared declaration table and validates them against the contract rows, instead of deserializing checked tables or elaborating only contract rows.
2. **Program headers that reach into a dependency (user).** For the cases in risk 2, choose: (a) the dependency is closed, its bodies never see a consumer's instances or open-type extensions, and the combined-check results for such programs change (the split path already behaves this way); or (b) such programs are refused with a diagnostic (an orphan rule for instances of a dependency's class at a dependency's type). (a) is the recommendation; the spec's coherent default resolution (`interface.rs:120-127`) is satisfied by link-time coherence over the closed set.
3. **Hash policy for opaque bodies.** Keep every portable body in the contract hash (today), or split `native_module` into a hashed part (signatures, Transparent bodies, statements of sealed items) and an unhashed implementation part (opaque function bodies, read only for compile-time evaluation), restoring early cutoff. A compile-time evaluation result then depends on an unhashed body, so the consumer's cache key must include the implementation digest when it evaluated one.
4. **Reflection scope (user).** Keep today's behaviour (vendored packages appear in `meta/types` and friends, the base does not), or make both appear, or neither.
5. **Diagnostic file display.** Approve `<package>/<package-relative path>` for both paths.
6. **Stage 3 parity ownership and pins.** Who lands the Stage 3 half of slice 0 and later slices, and whether moving the library-provider pin for schema 12 is allowed under "no lockfile bumps".
7. **WIT adapters.** Approve the synthesized-module design (section 4.6) in place of facade splicing.
8. **Fallback before slice 7.** Confirm that until slice 7 the importer is opt-in and a package it cannot import fully is refused in `Interface` mode (never silently checked from source), while `Source` stays the default.
9. **LSP.** Go-to-definition into a dependency from provenance plus the shipped source, or from the artifact alone (no source text, location only).
