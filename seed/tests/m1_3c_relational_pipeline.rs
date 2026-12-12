//! End-to-end unit & native integration tests for M1.3c:
//! 1. Demand-driven Step 3 Core IR extraction (`0` bytes unread), LRU eviction & recomputation,
//!    $O(E)$ Lengauer-Tarjan Euler-tour `DomTree`, and gated `meta/elab-info`.
//! 2. Parameterized `meta` modules (`use meta mod (args) as alias` isolation & `named instance`),
//!    IFDS field-sensitive taint (`AccessPath` `k=3`), `BarrierGuard` dominance suppression,
//!    `.cpk` v11 `FlowSummary` replay, and `shortest-witness` -> SARIF 2.1.0 `codeFlows`.
//! 3. `DiscrTree`, `compiler/RewriteRule` (`#[rewrite]` anchored to `proof` + conditional guard discharge
//!    + 6-line `signature` law harvesting), `compiler/ProofObligation` tactic dispatch, and Lean `machine`
//!    (`#[invariant]`, `#[liveness]`, `#[refines]`, `#[critical]` uncapped enforcement, `ActionFootprint`,
//!    `meta/assumptions`, and guard-mutation `compiler/Test`).
//! 4. `open data` / `extend` (`scope = package` dense unboxed tags vs `scope = world` `__cinch_open_tag_*`
//!    / `__cinch_open_desc_*` separate `.o` compilation & native link without dep rebuild),
//!    `meta-count` / `meta-witness` scope rules, and verified `Diagnostic.suggest_edit` in `lsp.rs`
//!    (`textDocument/codeAction`) and `cinch fix [--strict]`.

use cinch::ast::Span;
use cinch::core_facts::{DomTree, Step3Demand};
use cinch::discr_tree::{flatten_iterm, DiscrTreeBuilder};
use cinch::driver::query::{CoreFactKind, Engine, Query, Value};
use cinch::driver::{check_sources, check_sources_full_report, read_package_interfaces};
use cinch::interface::SCHEMA_VERSION;
use cinch::lsp::{parse_json, LspServer};
use cinch::meta_driver::{verify_suggested_edit, MetaDiagnosticRecord, SuggestEdit};
use cinch::meta_eval::TwoTierInterner;
use cinch::meta_tables::{CanonicalRows, MetaScope, TableId, TableRegistry};
use cinch::sarif::render_sarif_report;
use cinch::types::{ITerm, IdxOp};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::LazyLock;

/// The real base package, set as `CINCH_BASE` before `driver::loaded_base()`
/// initializes in this test process. The rules use the base's reflection
/// builders and views (`module-path`, `type-expr-text`, `sym-name`) and the
/// `data/reflect` types their sink rows carry.
static BASE: LazyLock<PathBuf> = LazyLock::new(|| {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("prelude");
    unsafe {
        std::env::set_var("CINCH_BASE", &p);
        std::env::set_var("CINCH_STDLIB", &p);
    }
    p
});

fn draft03_base_dir() -> &'static Path {
    BASE.as_path()
}

fn cinch_cmd(cwd: &Path) -> std::process::Command {
    let base = draft03_base_dir();
    let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_cinch"));
    cmd.current_dir(cwd)
        .env("CINCH_BASE", base)
        .env("CINCH_STDLIB", base);
    cmd
}

fn scratch_dir(tag: &str) -> PathBuf {
    let _ = draft03_base_dir();
    static CTR: AtomicU64 = AtomicU64::new(0);
    let n = CTR.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("cinch_m13c_{}_{tag}_{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create scratch dir");
    dir
}

fn no_prelude_manifest(name: &str, modules_json: &str) -> String {
    manifest(name, modules_json, Some("none"))
}

/// A package that imports the base prelude, for fixtures whose rules use
/// its names.
fn base_manifest(name: &str, modules_json: &str) -> String {
    manifest(name, modules_json, None)
}

fn manifest(name: &str, modules_json: &str, prelude: Option<&str>) -> String {
    let modules: serde_json::Value = serde_json::from_str(modules_json).expect("modules json");
    let mut val = serde_json::json!({
        "schema": 2,
        "name": name,
        "version": "0.1.0",
        "modules": modules,
    });
    if let Some(p) = prelude {
        val["prelude"] = serde_json::Value::String(p.to_string());
    }
    cinch::manifest::manifest_to_toml(&val).expect("serialize manifest to toml")
}

#[test]
fn m1_3c_step3_demand_zero_unread_euler_dom_tree_and_lru_eviction() {
    let _ = draft03_base_dir();

    // 1. Demand calculation stays all-false when no rule reads `meta/core-*`, `meta/machine-*`, or `meta/elab-info`.
    let empty_reg = TableRegistry::default();
    let unread = Step3Demand::from_rules_and_flags(
        &[],
        &[],
        &empty_reg,
        false,
        &BTreeSet::new(),
        &BTreeSet::new(),
    );
    assert!(!unread.any_core());
    assert!(!unread.elab_info);
    assert!(!unread.machine_states);
    assert!(!unread.machine_transitions);

    // 2. Program with NO Step 3 Core / elab-info consumers must leave `meta/core-exprs` and `meta/elab-info` empty (`0` rows).
    let plain_src = "\
module Main
  addOne: Int -> Int
  addOne x = x + 1
  main: Int
  main = addOne 41
";
    let (_prog, _ifaces, plain_rep) = check_sources_full_report(plain_src, "Main.cinch")
        .expect("plain program check_sources_full_report");
    assert!(
        plain_rep
            .meta_tables
            .get("meta/core-exprs")
            .is_none_or(|rows| rows.is_empty()),
        "unread meta/core-exprs must allocate 0 rows"
    );
    assert!(
        plain_rep
            .meta_tables
            .get("meta/elab-info")
            .is_none_or(|rows| rows.is_empty()),
        "unread meta/elab-info must allocate 0 rows"
    );

    // 3. Program WITH a rule reading `meta/core-dominates` + `#[materialize]` on `meta/elab-info`
    //    must extract Core facts, compute Euler-tour dominance, and record InfoTree rows.
    let demand_dir = scratch_dir("step3_demand");
    std::fs::write(
        demand_dir.join("package.toml"),
        base_manifest(
            "acme/step3-demand",
            r#"[{ "path": "Main.cinch", "name": "Main", "exposed": true }]"#,
        ),
    )
    .unwrap();
    std::fs::write(
        demand_dir.join("Main.cinch"),
        "\
#[materialize]
meta lint touch-elab = do
  e <- meta/elab-info
  guard (map-option type-expr-text e.expected_ty == Some \"never\")
  warn-at (1, 1) \"W-ELAB-NEVER\" \"never\"

check-flag: Int -> Bool
check-flag _ = True

branchy: Int -> Int
branchy x = if check-flag x then x else 0

meta lint verify-dom = do
  d <- meta/core-dominates { fn = 'Main/branchy }
  guard (d.dom_block == d.block)
  warn-at (1, 1) \"W-DOM-SEEN\" \"euler dom seen\"

main: Int
main = branchy 5
",
    )
    .unwrap();
    let out = cinch_cmd(&demand_dir)
        .args(["check", "Main.cinch"])
        .output()
        .expect("run cinch check on step3 demand");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "step3 demand check failed:\nstdout: {}\nstderr: {stderr}",
        String::from_utf8_lossy(&out.stdout)
    );
    assert!(
        stderr.contains("W-DOM-SEEN"),
        "expected W-DOM-SEEN via virtual Euler-tour DomTree join:\n{stderr}"
    );
    let _ = std::fs::remove_dir_all(&demand_dir);

    // 4. Euler-tour O(1) dominance (`tin[a] <= tin[b] && tout[b] <= tout[a]`) on non-trivial CFG.
    let succs = vec![vec![1, 2], vec![3], vec![3], vec![4], vec![]];
    let preds = vec![vec![], vec![0], vec![0], vec![1, 2], vec![3]];
    let dt = DomTree::from_cfg(5, 0, &succs, &preds);
    assert!(dt.dominates(0, 3));
    assert!(dt.dominates(0, 4));
    assert!(!dt.dominates(1, 3));
    assert!(!dt.dominates(2, 3));
    assert!(dt.dominates(3, 4));

    // 5. Salsa `Query::CoreAnalysisFacts` LRU eviction + lazy recomputation via `get_resident`.
    struct MockSubj {
        recomputes: usize,
    }
    impl cinch::driver::query::Subject<Value> for MockSubj {
        fn evaluate(&mut self, _engine: &mut Engine<Value>, q: &Query) -> cinch::Result<Value> {
            match q {
                Query::CoreAnalysisFacts(fn_sym, kind) => {
                    self.recomputes += 1;
                    let rows = CanonicalRows::from_meta_rows(
                        TableId(55),
                        MetaScope::Local,
                        false,
                        0,
                        vec![vec![cinch::meta_tables::MetaValue::Symbol(format!(
                            "{fn_sym}:{kind:?}"
                        ))]],
                    );
                    Ok(Value::MetaRows(rows))
                }
                _ => Ok(Value::Text("ok".into())),
            }
        }
    }
    let mut eng: Engine<Value> = Engine::new();
    let mut subj = MockSubj { recomputes: 0 };
    let q1 = Query::CoreAnalysisFacts("Main.f1".into(), CoreFactKind::CoreIr);
    let q2 = Query::CoreAnalysisFacts("Main.f2".into(), CoreFactKind::CoreCfgDom);
    let v1 = cinch::driver::query::get_resident(&mut eng, &mut subj, &q1).unwrap();
    assert!(!v1.is_evicted());
    let _ = cinch::driver::query::get_resident(&mut eng, &mut subj, &q2).unwrap();
    assert_eq!(subj.recomputes, 2);

    let evicted_cnt = eng.evict_core_analysis_lru(1);
    assert_eq!(evicted_cnt, 1, "LRU cap=1 must evict oldest CoreAnalysisFacts");
    let raw_q1 = cinch::driver::query::get(&mut eng, &mut subj, &q1).unwrap();
    assert!(raw_q1.is_evicted(), "evicted slot preserves Value::Evicted digest");

    // Re-demanding via `get_resident` transparently recomputes evicted facts.
    let restored = cinch::driver::query::get_resident(&mut eng, &mut subj, &q1).unwrap();
    assert!(!restored.is_evicted());
    assert_eq!(subj.recomputes, 3);
}

#[test]
fn m1_3c_parameterized_meta_ifds_taint_field_sensitive_barrier_and_sarif_code_flows() {
    let dir = scratch_dir("ifds_param_taint");
    std::fs::create_dir_all(dir.join("dep_pkg")).unwrap();
    std::fs::create_dir_all(dir.join("app_pkg")).unwrap();

    // Compile `dep_pkg` to `dep.o` + `CINCHPK1` `dep.cpk` containing a pass-through `relay` function
    // whose big-step `FlowSummary` (`Param 0 -> Return`) persists in `.cpk` v11!
    std::fs::write(
        dir.join("dep_pkg/package.toml"),
        no_prelude_manifest(
            "acme/taint-dep",
            r#"[{ "path": "Relay.cinch", "name": "Relay", "exposed": true }]"#,
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("dep_pkg/Relay.cinch"),
        "\
export relay
relay: a -> a
relay x = x
",
    )
    .unwrap();
    let dep_obj = dir.join("dep_pkg/dep.o");
    let dep_cpk = dir.join("dep_pkg/dep.cpk");
    let out_dep = cinch_cmd(&dir.join("dep_pkg"))
        .args(["emit-object", "Relay.cinch", "-o", dep_obj.to_str().unwrap()])
        .output()
        .expect("emit dep .cpk");
    assert!(
        out_dep.status.success(),
        "dep emit-object failed: {}",
        String::from_utf8_lossy(&out_dep.stderr)
    );
    let dep_ifaces = read_package_interfaces(&dep_cpk).unwrap();
    let relay_iface = dep_ifaces
        .iter()
        .find(|(i, _)| i.module == "Relay")
        .map(|(i, _)| i)
        .expect("Relay iface in dep.cpk");
    assert_eq!(relay_iface.schema, SCHEMA_VERSION);
    assert!(
        !relay_iface.call_summary.flow_summary.is_empty(),
        "dep.cpk must persist big-step flow_summary for Relay.relay"
    );

    // Also test parameterized `meta` modules + named instances + multiple built-in `meta/taint` instantiations.
    std::fs::write(
        dir.join("app_pkg/package.toml"),
        r#"schema = 2
name = "acme/taint-app"
version = "0.1.0"

[[modules]]
path = "App.cinch"
name = "App"
exposed = true
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("app_pkg/App.cinch"),
        "\
import meta/compiler (diag)

data BoxPair a b | BoxPair a b

read-secret: Int -> Int
read-secret x = x

exec-sql: Int -> Int
exec-sql x = x

exec-cmd: Int -> Int
exec-cmd x = x

is-safe: Int -> Bool
is-safe _ = True

clean-helper: Int -> Int
clean-helper n = n

-- Field-sensitive: tainted secret enters field_0, sibling clean literal enters field_1!
leak-field0: Int -> Int
leak-field0 seed =
  let s = read-secret seed in
  let p = BoxPair s 99 in
  case p of
    BoxPair bad good -> exec-sql bad

-- Sibling clean field_1 must NOT trigger false positive!
safe-field1: Int -> Int
safe-field1 seed =
  let s = read-secret seed in
  let p = BoxPair s 99 in
  case p of
    BoxPair bad good -> exec-sql good

-- Guarded by BarrierGuard (`is-safe`) dominating the sink call!
guarded-flow: Int -> Int
guarded-flow seed =
  let s = read-secret seed in
  if is-safe s then exec-sql s else 0

-- Parameterized meta/taint instances (isolated by alias!)
data TaintCfg = TaintCfg { source: String, sink: String, barrier: String }

use meta meta/taint (TaintCfg { source = \"read-secret\", sink = \"exec-sql\", barrier = \"is-safe\" }) as sql_taint
use meta meta/taint (TaintCfg { source = \"read-secret\", sink = \"exec-cmd\", barrier = \"is-safe\" }) as cmd_taint

-- User-defined parameterized `meta` module stamped twice under isolated aliases via `named instance`
signature TagCfg
  tag: String

named instance tag_sql: TagCfg
  tag = \"sql\"

named instance tag_cmd: TagCfg
  tag = \"cmd\"

module ParamTag (cfg: TagCfg)
  meta table Tagged = { tag: String }
  meta rule emit-tag = do
    m <- meta/modules
    insert (Tagged { tag = cfg.tag })

use meta ParamTag (tag_sql) as pt_sql
use meta ParamTag (tag_cmd) as pt_cmd

meta lint check-sql-taint = do
  hit <- sql_taint/HasFlow
  wit <- shortest-witness sql_taint/HasFlow hit
  insert compiler/Diagnostic (
    diag/path wit (diag/warn \"W-TAINT-SQL\" hit.sink_span (sym-name hit.sink_fn))
  )

meta lint check-cmd-taint = do
  hit <- cmd_taint/HasFlow
  wit <- shortest-witness cmd_taint/HasFlow hit
  insert compiler/Diagnostic (
    diag/path wit (diag/warn \"W-TAINT-CMD\" hit.sink_span (sym-name hit.sink_fn))
  )

main: Int
main = leak-field0 1 + safe-field1 2 + guarded-flow 3 + clean-helper 4
",
    )
    .unwrap();

    let sarif_out = cinch_cmd(&dir.join("app_pkg"))
        .args([
            "check",
            "App.cinch",
            "--interface-optimisations",
            dep_cpk.to_str().unwrap(),
            "--format",
            "sarif",
        ])
        .output()
        .expect("run cinch check --format sarif on IFDS taint");
    let sarif_stdout = String::from_utf8_lossy(&sarif_out.stdout);
    let sarif_json: serde_json::Value = serde_json::from_str(&sarif_stdout).unwrap_or_else(|e| {
        panic!(
            "invalid SARIF JSON ({e}):\nstdout: {sarif_stdout}\nstderr: {}",
            String::from_utf8_lossy(&sarif_out.stderr)
        )
    });
    let results = sarif_json["runs"][0]["results"]
        .as_array()
        .expect("SARIF results");
    // Must flag `leak-field0` (`exec-sql`), must NOT flag `safe-field1` or `guarded-flow` or `cmd_taint` (`exec-cmd` unreached).
    let taint_hits: Vec<&serde_json::Value> = results
        .iter()
        .filter(|r| {
            r["ruleId"]
                .as_str()
                .is_some_and(|id| id.contains("TAINT") || id.contains("DATAFLOW"))
        })
        .collect();
    if taint_hits.is_empty() {
        let app_src = std::fs::read_to_string(dir.join("app_pkg/App.cinch")).unwrap();
        let inmem = check_sources_full_report(&app_src, "App.cinch");
        let tbl_summary = match &inmem {
            Ok((_p, _i, rep)) => format!(
                "HasFlow={:?} Source={:?} Sink={:?} Calls={:?} CoreCallArgs={:?} Diags={:?}",
                rep.meta_tables.get("sql_taint/HasFlow"),
                rep.meta_tables.get("sql_taint/Source"),
                rep.meta_tables.get("sql_taint/Sink"),
                rep.meta_tables.get("meta/calls"),
                rep.meta_tables.get("meta/core-call-args"),
                rep.meta_diagnostics,
            ),
            Err(e) => format!("inmem err: {e}"),
        };
        panic!(
            "expected IFDS taint finding for leak-field0 in SARIF results: {sarif_json}\nstderr={}\ninmem={tbl_summary}",
            String::from_utf8_lossy(&sarif_out.stderr)
        );
    }
    let leak_hit = taint_hits[0];
    assert!(
        leak_hit["codeFlows"][0]["threadFlows"][0]["locations"]
            .as_array()
            .is_some_and(|locs| !locs.is_empty()),
        "IFDS shortest-witness must populate SARIF codeFlows: {leak_hit}"
    );
    let all_msgs: String = taint_hits
        .iter()
        .filter_map(|r| r["message"]["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        !all_msgs.contains("safe-field1"),
        "field-sensitive IFDS must NOT report sibling clean field in safe-field1:\n{all_msgs}"
    );
    assert!(
        !all_msgs.contains("guarded-flow"),
        "BarrierGuard dominating guard must suppress guarded-flow:\n{all_msgs}"
    );
    assert!(
        !all_msgs.contains("cmd_taint"),
        "isolated cmd_taint must NOT falsely fire on exec-sql:\n{all_msgs}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}


#[test]
fn m1_3c_discr_tree_rewrite_rule_proof_obligation_and_signature_laws() {
    let _ = draft03_base_dir();

    // 1. Unit check: DiscrTree term indexing and lookup.
    let mut interner = TwoTierInterner::new();
    let pvars: HashSet<String> = ["x".to_string()].into_iter().collect();
    let lhs = ITerm::Bin(
        IdxOp::Add,
        Box::new(ITerm::Var(cinch::intern::intern("x"))),
        Box::new(ITerm::Num(cinch::intern::intern("0"))),
    );
    let keys = flatten_iterm(&lhs, &pvars, &mut interner);
    let mut b = DiscrTreeBuilder::new();
    b.insert(&keys, 42);
    let tree = b.freeze();
    let q = ITerm::Bin(
        IdxOp::Add,
        Box::new(ITerm::Num(cinch::intern::intern("7"))),
        Box::new(ITerm::Num(cinch::intern::intern("0"))),
    );
    assert_eq!(
        tree.query(&flatten_iterm(&q, &HashSet::new(), &mut interner)),
        vec![42]
    );

    // 2. Unchecked `#[rewrite]` on non-proof binding fails with `E-REWRITE-UNVERIFIED`.
    let bad_rw = "\
module Main
  addZero: Int -> Int
  #[rewrite]
  addZero x = x
  main: Int
  main = addZero 1
";
    let err_rw = check_sources(bad_rw, "Main.cinch").expect_err("unchecked #[rewrite] must fail");
    assert!(
        err_rw.to_string().contains("E-REWRITE-UNVERIFIED"),
        "expected E-REWRITE-UNVERIFIED, got: {err_rw}"
    );

    // 3. `compiler/ProofObligation` verified by prover succeeds, and invalid obligation fails with `E-META-PROOF-FAILED`.
    let dir = scratch_dir("proof_ob");
    std::fs::write(
        dir.join("package.toml"),
        base_manifest(
            "acme/proof-ob",
            r#"[{ "path": "Main.cinch", "name": "Main", "exposed": true }]"#,
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("Main.cinch"),
        "\
meta rule emit-valid-ob = do
  m <- meta/modules
  insert (compiler/ProofObligation {
    target = 'Main/main,
    name = \"ob_nat_refl\",
    prop = quote-type { Eq 1 1 },
    tactic = \"decide\",
    span = m.span
  })

main: Int
main = 0
",
    )
    .unwrap();
    let ok_ob = cinch_cmd(&dir).args(["check", "Main.cinch"]).output().unwrap();
    assert!(
        ok_ob.status.success(),
        "valid ProofObligation failed:\n{}",
        String::from_utf8_lossy(&ok_ob.stderr)
    );

    std::fs::write(
        dir.join("Main.cinch"),
        "\
meta rule emit-bad-ob = do
  m <- meta/modules
  insert (compiler/ProofObligation {
    target = 'Main/main,
    name = \"ob_false\",
    prop = quote-type { Eq 1 2 },
    tactic = \"decide\",
    span = m.span
  })

main: Int
main = 0
",
    )
    .unwrap();
    let fail_ob = cinch_cmd(&dir).args(["check", "Main.cinch"]).output().unwrap();
    assert!(!fail_ob.status.success(), "false ProofObligation must fail");
    let fail_ob_err = String::from_utf8_lossy(&fail_ob.stderr);
    assert!(
        fail_ob_err.contains("E-META-PROOF-FAILED"),
        "expected E-META-PROOF-FAILED, got:\n{fail_ob_err}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}


#[test]
fn m1_3c_lean_machine_invariant_liveness_refines_critical_and_guard_mutation_test() {
    let _ = draft03_base_dir();

    // 1. `#[invariant(M)]`, `#[liveness(M)]`, `#[refines(Spec)]`, single-source-of-truth kernel fn,
    //    `ActionFootprint` (`read_fields` / `write_fields`), and `#[critical]` capped failure.
    let dir = scratch_dir("lean_machine");
    std::fs::write(
        dir.join("Main.cinch"),
        "\
module Main
  data Option a | None | Some a
  data Step | S0 | S1 | S2 | S3

  data Counter = { val: Step }

  inc: Counter -> Option Counter
  inc s = case s.val of
    S0 -> Some (Counter { val = S1 })
    S1 -> Some (Counter { val = S2 })
    S2 -> Some (Counter { val = S3 })
    S3 -> None

  reset: Counter -> Counter
  reset _ = Counter { val = S0 }

  machine CounterM
    state = Counter
    init = Counter { val = S0 }
    max_states = 16
    actions = [inc, reset]
    fair = [inc]

  #[invariant(CounterM)]
  valBounded: Counter -> Bool
  valBounded s = case s.val of
    S0 -> True
    S1 -> True
    S2 -> True
    S3 -> True

  #[liveness(CounterM)]
  alwaysResettable: Counter -> Bool
  alwaysResettable s = case s.val of
    S0 -> True
    S1 -> True
    S2 -> True
    S3 -> True

  #[refines(CounterM)]
  viewCounter: Counter -> Counter
  viewCounter s = s

  #[critical]
  machine TinyCapped
    state = Counter
    init = Counter { val = S0 }
    max_states = 2
    actions = [inc]

  main: Int
  main = 0
",
    )
    .unwrap();
    let err = cinch::driver::run_meta_tests_for_file(&dir.join("Main.cinch"), None)
        .expect_err("#[critical] machine exceeding max_states=2 must fail even without env var");
    let msg = err.to_string();
    assert!(
        msg.contains("critical") || msg.contains("cap") || msg.contains("max_states"),
        "expected #[critical] uncapped enforcement failure, got: {msg}"
    );

    // Raise max_states above reachable states (4) -> passes all Lean invariants/liveness/refines!
    let ok_src = std::fs::read_to_string(dir.join("Main.cinch"))
        .unwrap()
        .replace("max_states = 2", "max_states = 16");
    std::fs::write(dir.join("Main.cinch"), ok_src).unwrap();
    let (_prog, _ifaces, rep) = check_sources_full_report(
        &std::fs::read_to_string(dir.join("Main.cinch")).unwrap(),
        "Main.cinch",
    )
    .expect("lean machine with sufficient max_states must verify");
    assert!(
        rep.machines.iter().any(|m| {
            m.name == "CounterM"
                && m.actions.iter().any(|a| !a.fn_id.is_empty() && !a.read_fields.is_empty())
                && m.contracts.iter().any(|c| c.kind == "Invariant" && c.passed)
                && m.contracts.iter().any(|c| c.kind == "Liveness" && c.passed)
        }),
        "CounterM report must contain ActionFootprint + Invariant + Liveness reports: {:?}",
        rep.machines
    );
    let _ = std::fs::remove_dir_all(&dir);
}


#[test]
fn m1_3c_open_data_package_and_world_cross_package_native_link_and_meta_count_witness() {
    let dir = scratch_dir("open_data_world");
    std::fs::create_dir_all(dir.join("app_pkg/vendor/open-dep")).unwrap();

    // 1. Package A (`Dep`): defines `world`-scoped `open data Event (scope = world) | DepClick Int`
    //    AND `package`-scoped `open data Tag (scope = package) | TagA` + `extend Tag | TagB`,
    //    plus matcher `handle-event :: Event -> Int` compiled into `dep.o`!
    std::fs::write(
        dir.join("app_pkg/vendor/open-dep/package.toml"),
        no_prelude_manifest(
            "acme/open-dep",
            r#"[{ "path": "Dep.cinch", "name": "Dep", "exposed": true }]"#,
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("app_pkg/vendor/open-dep/Dep.cinch"),
        "\
open data Tag (scope = package) | TagA
extend Tag | TagB

open data Event (scope = world) | DepClick Int

tag-to-int: Tag -> Int
tag-to-int t = case t of
  TagA -> 10
  TagB -> 20

pkg-count: Fin (meta-count Tag) -> Int
pkg-count _ = 2

export Tag, TagA, TagB, Event, DepClick, handle-event, tag-to-int, pkg-count
handle-event: Event -> Int
handle-event ev = case ev of
  DepClick n -> n
  _ -> 77
",
    )
    .unwrap();

    let dep_obj = dir.join("app_pkg/vendor/open-dep/dep.o");
    let dep_cpk = dir.join("app_pkg/vendor/open-dep/build/package.cpk");
    let mut dep_opts = cinch::driver::DriverOptions::default();
    dep_opts.emit_modules = vec!["Dep".to_string()];
    let dep_code = cinch::driver::driver_with_profile_opts(
        cinch::driver::Mode::EmitObject,
        cinch::driver::StageMode::Refresh,
        &dir.join("app_pkg/vendor/open-dep/Dep.cinch"),
        Some(&dep_obj),
        &cinch::core::TargetProfile::native(),
        &dep_opts,
    )
    .expect("compile package-execution dep.o");
    assert_eq!(dep_code, 0, "dep emit-object exited non-zero");
    assert!(dep_obj.is_file() && dep_cpk.is_file(), "dep.o and build/package.cpk must exist");

    // Inspect `nm` symbols of `dep.o`: MUST reference undefined `__cinch_open_tag_*` / `__cinch_open_desc_*`
    // so `dep.o` NEVER needs recompilation when downstream adds constructors!
    let nm_out = std::process::Command::new("nm")
        .arg("-u")
        .arg(&dep_obj)
        .output()
        .expect("run nm -u dep.o");
    let nm_txt = String::from_utf8_lossy(&nm_out.stdout);
    assert!(
        nm_txt.contains("__cinch_open_tag_") && nm_txt.contains("__cinch_open_desc_"),
        "unsealed library dep.o must reference undefined __cinch_open_tag_* & __cinch_open_desc_* symbols:\n{nm_txt}"
    );
    let dep_mtime = std::fs::metadata(&dep_obj).unwrap().modified().unwrap();

    // 2. Package B (`App`): depends on `acme/open-dep` (under `vendor/open-dep`), extends `world` `Event`
    //    with `AppKey Int`, constructs BOTH `DepClick 10` and `AppKey 9`, passes them into `dep.o`'s
    //    precompiled `handle-event`, and links WITHOUT recompiling `dep.o`!
    std::fs::write(
        dir.join("app_pkg/package.toml"),
        no_prelude_manifest(
            "acme/open-app",
            r#"[{ "path": "App.cinch", "name": "App", "exposed": true }]"#,
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("app_pkg/App.cinch"),
        "\
import Dep

extend Event | AppKey Int

main: Int
main =
  let a = handle-event (DepClick 10) in
  let b = handle-event (AppKey 9) in
  case a of
    10 -> case b of
      77 -> 0
      _ -> 1
    _ -> 2
",
    )
    .unwrap();

    // Build native binary linking `--package-object dep.o`!
    let app_bin = dir.join("app_pkg/app_bin");
    let build_app = cinch_cmd(&dir.join("app_pkg"))
        .args([
            "build",
            "App.cinch",
            "--package-object",
            dep_obj.to_str().unwrap(),
            "-o",
            app_bin.to_str().unwrap(),
        ])
        .output()
        .expect("build app_bin linking dep.o");
    assert!(
        build_app.status.success(),
        "app build failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&build_app.stdout),
        String::from_utf8_lossy(&build_app.stderr)
    );
    assert_eq!(
        std::fs::metadata(&dep_obj).unwrap().modified().unwrap(),
        dep_mtime,
        "dep.o MUST NOT be recompiled when downstream extends world open data"
    );

    let run_app = std::process::Command::new(&app_bin)
        .output()
        .expect("execute linked app_bin");
    assert!(
        run_app.status.success(),
        "linked binary failed (exit {:?}):\nstdout: {}\nstderr: {}",
        run_app.status.code(),
        String::from_utf8_lossy(&run_app.stdout),
        String::from_utf8_lossy(&run_app.stderr)
    );

    // 3. Negative checks:
    //    (a) `extend` on closed `data` -> `E-OPEN-NOT-OPEN`
    let closed_ext = "\
module Main
  data Closed | C1
  extend Closed | C2
  main: Int
  main = 0
";
    let err_not_open = check_sources(closed_ext, "Main.cinch").unwrap_err().to_string();
    assert!(
        err_not_open.contains("E-OPEN-NOT-OPEN"),
        "expected E-OPEN-NOT-OPEN, got: {err_not_open}"
    );

    //    (b) duplicate constructor across `open data` / `extend` -> `E-META-CONFLICT`
    let dup_ext = "\
module Main
  open data Ext (scope = package) | DupA
  extend Ext | DupA
  main: Int
  main = 0
";
    let err_dup = check_sources(dup_ext, "Main.cinch").unwrap_err().to_string();
    assert!(
        err_dup.contains("E-META-CONFLICT"),
        "expected E-META-CONFLICT, got: {err_dup}"
    );

    //    (c) `meta-count` over `world` open data used in library/package-level signature -> `E-META-WORLD-IN-PACKAGE`
    let world_in_pkg = "\
module Main
  open data Ev (scope = world) | Ping
  badCount: Fin (meta-count Ev) -> Int
  badCount _ = 0
  main: Int
  main = 0
";
    let mut pkg_scx = cinch::driver::StagingCx::default();
    pkg_scx.is_root_target = false;
    let err_world_pkg = cinch::driver::check_sources_with(world_in_pkg, "Main.cinch", &mut pkg_scx)
        .unwrap_err()
        .to_string();
    assert!(
        err_world_pkg.contains("E-META-WORLD-IN-PACKAGE"),
        "expected E-META-WORLD-IN-PACKAGE, got: {err_world_pkg}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}


#[test]
fn m1_3c_verified_suggest_edit_lsp_code_action_and_cinch_fix() {
    let _ = draft03_base_dir();

    // 1. Direct `verify_suggested_edit` rejects ill-typed / broken edits and accepts valid ones.
    let valid_src = "\
module Main
  helper: Int -> Int
  helper x = x
  main: Int
  main = helper 1
";
    let ok_edit = SuggestEdit {
        module: Some("Main".into()),
        span: Span::new(5, 17),
        replacement: "99".into(),
        description: "replace with constant".into(),
        verified: None,
    };
    let bad_edit = SuggestEdit {
        module: Some("Main".into()),
        span: Span::new(5, 17),
        replacement: "\"not_an_int\"".into(),
        description: "broken type change".into(),
        verified: None,
    };
    let (_, _, edited_ok) = cinch::meta_driver::apply_suggest_edit_to_source(valid_src, &ok_edit).unwrap();
    if let Err(reason) = cinch::meta_driver::verify_suggested_edit_result(valid_src, "Main", &[], &[], &ok_edit) {
        let diag = check_sources(&edited_ok, "Main.cinch");
        panic!("valid type-preserving SuggestEdit failed ({reason}); edited:\n{edited_ok}\ncheck_sources={diag:?}");
    }
    assert!(
        !verify_suggested_edit(valid_src, "Main", &[], &[], &bad_edit),
        "ill-typed SuggestEdit must be rejected by verify_suggested_edit"
    );

    // 2. End-to-end `cinch fix` and `cinch fix --strict` CLI + LSP `textDocument/codeAction`.
    let dir = scratch_dir("verified_fix");
    std::fs::write(
        dir.join("package.toml"),
        no_prelude_manifest(
            "acme/fix-test",
            r#"[{ "path": "Main.cinch", "name": "Main", "exposed": true }]"#,
        ),
    )
    .unwrap();
    let src_with_valid_fix = "\
import meta/compiler (diag)
infixl 1 |>
(|>): a -> (a -> b) -> b
(|>) x f = f x

infix 4 ==
(==): a -> a -> Bool
(==) _ _ = True

old-fn: Int -> Int
old-fn x = x

new-fn: Int -> Int
new-fn x = x

meta lint suggest-new = do
  f <- meta/functions { name = \"old-fn\" }
  c <- meta/calls
  guard (c.callee == f.symbol)
  insert compiler/Diagnostic (
    diag/warn \"W-USE-NEW\" c.span \"use new-fn\"
      |> diag/fix c.span \"new-fn\" \"replace old-fn call\"
  )

main: Int
main = old-fn 1
";
    std::fs::write(dir.join("Main.cinch"), src_with_valid_fix).unwrap();

    // LSP `textDocument/codeAction` must return the verified `quickfix` WorkspaceEdit!
    let mut srv = LspServer::new();
    let uri = format!("file://{}/Main.cinch", dir.display());
    srv.handle(&format!(
        r#"{{"jsonrpc":"2.0","id":1,"method":"initialize","params":{{"rootUri":"file://{}"}}}}"#,
        dir.display()
    ));
    let open_resps = srv.handle(&format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"{uri}","version":1,"text":{}}}}}}}"#,
        serde_json::to_string(src_with_valid_fix).unwrap()
    ));
    let ca_resps = srv.handle(&format!(
        r#"{{"jsonrpc":"2.0","id":2,"method":"textDocument/codeAction","params":{{"textDocument":{{"uri":"{uri}"}},"range":{{"start":{{"line":20,"character":0}},"end":{{"line":25,"character":20}}}}}}}}"#
    ));
    let ca_str = ca_resps.join("\n");
    assert!(
        ca_str.contains("replace old-fn call") && ca_str.contains("\"new-fn\""),
        "LSP textDocument/codeAction must emit verified SuggestEdit:\n{ca_str}\ndidOpen={open_resps:?}"
    );
    let _ = parse_json(ca_resps.last().unwrap()).expect("valid LSP JSON response");

    // `cinch fix --strict` applies the verified edit on disk and exits 0!
    let fix_out = cinch_cmd(&dir)
        .args(["fix", "--strict", "Main.cinch"])
        .output()
        .expect("run cinch fix --strict");
    assert!(
        fix_out.status.success(),
        "cinch fix --strict with valid SuggestEdit failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&fix_out.stdout),
        String::from_utf8_lossy(&fix_out.stderr)
    );
    let fixed_disk = std::fs::read_to_string(dir.join("Main.cinch")).unwrap();
    assert!(
        fixed_disk.contains("main = new-fn 1"),
        "cinch fix --strict must update Main.cinch on disk:\n{fixed_disk}"
    );

    // Invalid SuggestEdit: `cinch fix --strict` MUST refuse and keep disk clean!
    let broken_fix_src = src_with_valid_fix.replace("\"new-fn\"", "\"\\\"broken_str\\\"\"");
    std::fs::write(dir.join("Main.cinch"), &broken_fix_src).unwrap();
    let strict_fail = cinch_cmd(&dir)
        .args(["fix", "--strict", "Main.cinch"])
        .output()
        .expect("run cinch fix --strict on invalid fix");
    assert!(
        !strict_fail.status.success(),
        "cinch fix --strict must reject unverified SuggestEdit"
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("Main.cinch")).unwrap(),
        broken_fix_src,
        "failed strict fix must not modify disk file"
    );

    // Verify SARIF omits `fixes` when `verified == Some(false)` and includes `verified == Some(true)`.
    let rec_bad = MetaDiagnosticRecord {
        severity: "Warning".into(),
        code: "W-BAD".into(),
        module: "Main".into(),
        span: Span::new(1, 1),
        message: "bad".into(),
        notes: vec![],
        target: None,
        derivation: None,
        code_flow: vec![],
        suggest_edit: Some(SuggestEdit {
            module: Some("Main".into()),
            span: Span::new(1, 1),
            replacement: "bad".into(),
            description: "unverified".into(),
            verified: Some(false),
        }),
    };
    let sarif_s = render_sarif_report(
        &[rec_bad],
        &HashMap::from([("Main".into(), "Main.cinch".into())]),
    );
    assert!(
        !sarif_s.contains("fixes"),
        "SARIF must drop unverified fixes (verified: Some(false)):\n{sarif_s}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn m1_3c_guard_mutation_auto_finite_payload_and_kernel_wiring() {
    let _ = draft03_base_dir();
    let dir = scratch_dir("guard_mut");
    std::fs::write(
        dir.join("package.toml"),
        no_prelude_manifest(
            "acme/guard-mut",
            r#"[{ "path": "Main.cinch", "name": "Main", "exposed": true }]"#,
        ),
    )
    .unwrap();

    // 1. Positive GuardMutation + non-empty `auto-Finite` payload ADT + single-source kernel wiring.
    let valid_src = "\
module Main
  data Option a | None | Some a
  data Role | Admin | Guest
  data Cmd | Noop | Set Bool Role
  data State = { guarded: Bool, bad: Bool, cmd: Cmd }

  not-b: Bool -> Bool
  not-b b = if b then False else True

  apply-kernel: State -> State
  apply-kernel s =
    if s.guarded
    then State { guarded = True, bad = False, cmd = Set True Admin }
    else State { guarded = True, bad = True, cmd = Noop }

  step: State -> Option State
  step s = Some (apply-kernel s)

  machine SafeM
    state = State
    init = State { guarded = True, bad = False, cmd = Noop }
    max_states = 32
    actions = [step]

  #[invariant(SafeM)]
  notBad: State -> Bool
  notBad s = not-b s.bad

  meta rule emit-guard-test = do
    f <- meta/functions { name = \"apply-kernel\" }
    insert (compiler/Test {
      name = \"guard_check\",
      fn_symbol = f.symbol,
      kind = 'GuardMutation,
      tags = [],
      timeout_ms = None,
      span = f.span
    })

  meta lint check-kernel-wiring = do
    act <- meta/machine-actions { machine = 'Main/SafeM }
    let fn_sym = act.kernel_fn
    c <- meta/calls { caller = fn_sym }
    guard (c.callee == 'Main/apply-kernel)
    st <- meta/core-stores { fn = 'Main/apply-kernel }
    pure ()

  main: Int
  main = 0
";
    std::fs::write(dir.join("Main.cinch"), valid_src).unwrap();
    cinch::driver::run_meta_tests_for_file(&dir.join("Main.cinch"), None)
        .expect("real GuardMutation + finite payload ADT + kernel wiring must PASS");

    // 2. Vacuity negative GuardMutation: `alwaysOk _ = True` survives mutating `if s.guarded` -> MUST FAIL `E-META-TEST-FAILED`!
    let vacuous_src = valid_src.replace("notBad s = not-b s.bad", "notBad _ = True");
    std::fs::write(dir.join("Main.cinch"), &vacuous_src).unwrap();
    let vac_err = cinch::driver::run_meta_tests_for_file(&dir.join("Main.cinch"), None)
        .expect_err("vacuous invariant surviving GuardMutation MUST fail with E-META-TEST-FAILED");
    assert!(
        vac_err.to_string().contains("E-META-TEST-FAILED"),
        "expected E-META-TEST-FAILED on surviving guard, got: {vac_err}"
    );

    // 3. Single-source kernel wiring lint catches an unwired action (an action
    //    that bypasses the kernel): it emits a diagnostic when `step` has no
    //    call to `apply-kernel` in `meta/calls`, and passes when wired.
    let wiring_check_src = "\
module Main
  data Option a | None | Some a
  data State = { ok: Bool }
  apply-kernel: State -> State
  apply-kernel s = State { ok = s.ok }
  step: State -> Option State
  step s = Some s
  machine SafeM
    state = State
    init = State { ok = True }
    max_states = 8
    actions = [step]
  meta lint enforce-kernel = do
    m <- meta/machines { symbol = 'Main/SafeM }
    act <- meta/machine-actions { machine = m.symbol }
    guard (none? (meta/calls { caller = act.kernel_fn, callee = 'Main/apply-kernel }))
    insert (compiler/Diagnostic {
      severity = 'Error,
      code = \"E-KERNEL-BYPASS\",
      span = m.span,
      message = \"machine action bypasses kernel\",
      notes = [],
      code_flow = [],
      suggest_edit = None,
      target = None
    })
  main: Int
  main = 0
";
    let unwired_err = check_sources(wiring_check_src, "Main.cinch")
        .expect_err("machine action bypassing kernel must fail E-KERNEL-BYPASS");
    assert!(
        unwired_err.to_string().contains("E-KERNEL-BYPASS"),
        "expected E-KERNEL-BYPASS, got: {unwired_err}"
    );
    let wired_ok_src = wiring_check_src.replace("step s = Some s", "step s = Some (apply-kernel s)");
    check_sources(&wired_ok_src, "Main.cinch")
        .expect("machine action calling kernel + core-stores must pass E-KERNEL-BYPASS lint");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn m1_3c_rewrite_scheme_lowering_effects_and_cross_module_simp() {
    let _ = draft03_base_dir();

    // 1. Direct Scheme -> Core lowering: unconditional `#[rewrite]`, conditional `%0` guard with exact arg match (`x` vs `y`),
    //    `signature` law harvesting via Step-2 `compiler/RewriteRule`, and cross-module polymorphic `by simp`.
    let opt_src = "\
module Lib
  export slow-u, fast-u, slow-g, fast-g, is-ok, poly-id, poly-id-simp, FastSig
  data Switch | On | Off
  fast-u: Int -> Int
  #[noinline]
  fast-u x = if x == 0 then 1 else x
  is-ok: Int -> Bool
  #[noinline]
  is-ok x = if x == 0 then False else True
  switch-of: Int -> Switch
  #[noinline]
  switch-of x = if x == 0 then On else Off
  pick-same: Switch -> Int -> Int
  pick-same _ y = y
  proof pick-same-id: (s: Switch) -> (y: Int) -> pick-same s y == y
  pick-same-id _ _ = by simp
  slow-u: Int -> Int
  #[noinline]
  slow-u x = pick-same (switch-of x) (fast-u x)
  pick-ok: Bool -> Int -> Int
  pick-ok True y = y
  pick-ok False _ = 0
  fast-g: Int -> Int
  #[noinline]
  fast-g x = if x == 0 then 1 else x
  slow-g: Int -> Int
  #[noinline]
  slow-g x = pick-ok (is-ok x) (fast-g x)
  #[rewrite]
  proof rw-u: (x: Int) -> slow-u x == fast-u x
  rw-u _ = by simp
  #[rewrite]
  proof rw-g: (x: Int) -> (h: is-ok x == True) %0 -> slow-g x == fast-g x
  rw-g _ h = by simp [h]

  signature FastSig a
    slow-sig: a -> a
    fast-sig: a -> a
    law sig-opt: forall (x: a). slow-sig x == fast-sig x

  poly-id: forall a. a -> a
  poly-id x = x

  #[simplify]
  proof poly-id-simp: forall a. (x: a) -> poly-id x == x
  poly-id-simp _ = refl

module Main
  import Lib
  use-uncond: Int -> Int
  use-uncond x = slow-u x

  use-guard-match: Int -> Int
  use-guard-match x = if is-ok x then slow-g x else 0

  use-guard-mismatch: Int -> Int -> Int
  use-guard-mismatch x y = if is-ok y then slow-g x else 0

  use-guard-else: Int -> Int
  use-guard-else x = if is-ok x then 0 else slow-g x

  proof cross-simp-ok: forall a. (x: a) -> poly-id x == x
  cross-simp-ok x = by simp

  main: Int
  main = use-uncond 1 + use-guard-match 2 + use-guard-mismatch 3 4 + use-guard-else 5
";
    let (prog, _ifaces, _rep) = check_sources_full_report(opt_src, "Main.cinch")
        .expect("direct Scheme -> Core rewrite + cross-module polymorphic by simp must succeed");
    // A `signature` law is an axiom of the signature, not a kernel-checked per-instance
    // proof, so it never becomes an optimizer rule (a rule needs a checked scheme).
    assert!(
        !prog.rewrites.iter().any(|r| r.name == "Lib.FastSig.sig-opt"),
        "a `signature` law must not be harvested into an optimizer rewrite, got: {:?}",
        prog.rewrites.iter().map(|r| &r.name).collect::<Vec<_>>()
    );
    assert!(
        prog.rewrites.iter().any(|r| r.name == "Lib.rw-u")
            && prog.rewrites.iter().any(|r| r.name == "Lib.rw-g"),
        "direct Scheme -> Core lowering must emit Lib.rw-u and Lib.rw-g, got: {:?}",
        prog.rewrites.iter().map(|r| &r.name).collect::<Vec<_>>()
    );
    let (opt_prog, _opt_rep) =
        cinch::core::optimize(&prog, &cinch::core::TargetProfile::native())
            .expect("core::optimize with rewrites must succeed");

    let fn_str = |name: &str| -> String {
        let f = opt_prog.fns.iter().find(|f| f.id.0.as_ref() == name).expect(name);
        format!("{:?}", f.body)
    };
    let s_uncond = fn_str("Main.use-uncond");
    assert!(
        s_uncond.contains("Lib.fast-u") && !s_uncond.contains("Lib.slow-u"),
        "unconditional #[rewrite] must rewrite Lib.slow-u -> Lib.fast-u:\n{s_uncond}"
    );
    let s_match = fn_str("Main.use-guard-match");
    assert!(
        s_match.contains("Lib.fast-g") && !s_match.contains("Lib.slow-g"),
        "conditional #[rewrite] MUST fire when `is-ok x` dominates `slow-g x`:\n{s_match}"
    );
    let s_mismatch = fn_str("Main.use-guard-mismatch");
    assert!(
        s_mismatch.contains("Lib.slow-g") && !s_mismatch.contains("Lib.fast-g"),
        "conditional #[rewrite] MUST NOT fire when dominating guard tests `y != x`:\n{s_mismatch}"
    );
    let s_else = fn_str("Main.use-guard-else");
    assert!(
        s_else.contains("Lib.slow-g") && !s_else.contains("Lib.fast-g"),
        "conditional #[rewrite] MUST NOT fire in false/else branch:\n{s_else}"
    );

    // 2. Unproved lemma in `compiler/RewriteRule` MUST fail `E-REWRITE-UNVERIFIED`.
    let dir = scratch_dir("unverified_rw");
    std::fs::write(
        dir.join("package.toml"),
        base_manifest(
            "acme/unverified-rw",
            r#"[{ "path": "Main.cinch", "name": "Main", "exposed": true }]"#,
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("Main.cinch"),
        "\
slow-fn: Int -> Int
slow-fn x = fast-fn x
fast-fn: Int -> Int
fast-fn x = x
proof fast-refl: (x: Int) -> fast-fn x == fast-fn x
fast-refl _ = refl
meta rule bad-rw = do
  l <- meta/lemmas { symbol = 'Main/fast-refl }
  p <- option-to-list l.lhs
  t <- option-to-list l.rhs
  insert (compiler/RewriteRule {
    name = 'unproved,
    lemma = 'Main/no-such-lemma,
    lhs = p,
    rhs = t,
    side_conditions = [],
    direction = 'Forward,
    cost_delta = -1,
    target = None,
    consumers = 'OptimizerOnly,
    span = l.span
  })
main: Int
main = slow-fn 1
",
    )
    .unwrap();
    let unv_out = cinch_cmd(&dir).args(["check", "Main.cinch"]).output().unwrap();
    assert!(!unv_out.status.success(), "unproved compiler/RewriteRule must fail");
    let unv_err = String::from_utf8_lossy(&unv_out.stderr);
    assert!(
        unv_err.contains("E-REWRITE-UNVERIFIED"),
        "expected E-REWRITE-UNVERIFIED, got:\n{unv_err}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn m1_3c_per_core_expr_id_spans() {
    let _ = draft03_base_dir();
    let src = "\
module Main
  helper: Int -> Int
  helper x = x

  compute: Int -> Int
  compute a =
    let u = helper a in
    let v = helper u in
    v

  meta lint check-spans = do
    e0 <- meta/core-call-args { fn = 'Main/compute }
    e1 <- meta/core-exprs { fn = 'Main/compute }
    warn-at e0.span \"W-SPAN-CALL\" \"call\"
    warn-at e1.span \"W-SPAN-EXPR\" \"expr\"

  main: Int
  main = compute 1
";
    let (_prog, _ifaces, rep) = check_sources_full_report(src, "Main.cinch")
        .expect("check multi-line compute with meta/core-call-args");
    let exprs = rep
        .meta_tables
        .get("meta/core-call-args")
        .filter(|rows| !rows.is_empty())
        .or_else(|| rep.meta_tables.get("meta/core-exprs"))
        .unwrap_or_else(|| {
            panic!(
                "core-call-args must materialize span rows; tables={:?}",
                rep.meta_tables.keys().collect::<Vec<_>>()
            )
        });
    let lines: BTreeSet<u32> = exprs
        .iter()
        .filter_map(|r| r.first().and_then(|v| v.as_str_like()).filter(|s| *s == "Main/compute").and_then(|_| r.last()))
        .filter_map(|v| match v {
            cinch::meta_tables::MetaValue::Span(l, _) => Some(*l),
            _ => None,
        })
        .collect();
    assert!(
        lines.len() >= 2,
        "multi-line compute must record distinct per-CoreExprId source lines, got: {lines:?}, exprs={exprs:?}, call_args={:?}, core_exprs={:?}",
        rep.meta_tables.get("meta/core-call-args"),
        rep.meta_tables.get("meta/core-exprs")
    );
}

#[test]
fn m1_3c_bug1_world_open_data_heap_stack_static_trmc() {
    let dir = scratch_dir("bug1_world_all");
    std::fs::create_dir_all(dir.join("app_pkg/vendor/w-dep")).unwrap();
    std::fs::write(
        dir.join("app_pkg/vendor/w-dep/package.toml"),
        no_prelude_manifest(
            "acme/w-dep",
            r#"[{ "path": "WDep.cinch", "name": "WDep", "exposed": true }]"#,
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("app_pkg/vendor/w-dep/WDep.cinch"),
        "\
export Ev, DepNull, DepVal, handle-ev
open data Ev (scope = world) | DepNull | DepVal Int
handle-ev: Ev -> Int
handle-ev e = case e of
  DepNull -> 1
  DepVal n -> n
  _ -> 9
",
    )
    .unwrap();

    // Compile dep.o with `--max-simplifier-iterations 0 --no-inline` to exercise stack/unoptimized ctor paths!
    let dep_obj = dir.join("app_pkg/vendor/w-dep/dep.o");
    let mut dep_opts = cinch::driver::DriverOptions::default();
    dep_opts.emit_modules = vec!["WDep".to_string()];
    dep_opts.max_simplifier_iterations = Some(0);
    dep_opts.no_inline = true;
    cinch::driver::driver_with_profile_opts(
        cinch::driver::Mode::EmitObject,
        cinch::driver::StageMode::Refresh,
        &dir.join("app_pkg/vendor/w-dep/WDep.cinch"),
        Some(&dep_obj),
        &cinch::core::TargetProfile::native(),
        &dep_opts,
    )
    .expect("compile unoptimized dep.o");
    let dep_mtime = std::fs::metadata(&dep_obj).unwrap().modified().unwrap();

    std::fs::write(
        dir.join("app_pkg/package.toml"),
        no_prelude_manifest(
            "acme/w-app",
            r#"[{ "path": "WApp.cinch", "name": "WApp", "exposed": true }]"#,
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("app_pkg/WApp.cinch"),
        "\
import WDep
extend Ev | AppPair Int Ev
data Count | Z | S Count

mk-chain: Count -> Ev
mk-chain Z = DepNull
mk-chain (S k) = AppPair 3 (mk-chain k)

sum-ev: Ev -> Int
sum-ev e = case e of
  DepNull -> 0
  DepVal n -> n
  AppPair n rest -> n

main: Int
main =
  let s0 = handle-ev DepNull in
  let s1 = handle-ev (DepVal 5) in
  let ch = mk-chain (S Z) in
  case s0 of
    1 -> case s1 of
      5 -> case sum-ev ch of
        3 -> 0
        _ -> 1
      _ -> 2
    _ -> 3
",
    )
    .unwrap();

    let app_bin = dir.join("app_pkg/w_app_bin");
    let build_app = cinch_cmd(&dir.join("app_pkg"))
        .args([
            "build",
            "WApp.cinch",
            "--package-object",
            dep_obj.to_str().unwrap(),
            "-o",
            app_bin.to_str().unwrap(),
        ])
        .output()
        .expect("build w_app_bin");
    assert!(
        build_app.status.success(),
        "BUG-1 build failed (check for undefined @cinch.desc.*):\nstderr: {}",
        String::from_utf8_lossy(&build_app.stderr)
    );
    assert_eq!(
        std::fs::metadata(&dep_obj).unwrap().modified().unwrap(),
        dep_mtime,
        "dep.o must NOT be recompiled"
    );
    let run_app = std::process::Command::new(&app_bin).output().unwrap();
    assert!(run_app.status.success(), "w_app_bin exited non-zero: {:?}", run_app.status.code());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn m1_3c_bug2_package_open_data_ownership_tags_and_cpk() {
    let dir = scratch_dir("bug2_pkg_open");
    std::fs::create_dir_all(dir.join("pkg_a/vendor/pkg_b")).unwrap();
    std::fs::write(
        dir.join("pkg_a/vendor/pkg_b/package.toml"),
        no_prelude_manifest(
            "acme/pkg-b",
            r#"[{ "path": "PkgB.cinch", "name": "PkgB", "exposed": true }]"#,
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("pkg_a/vendor/pkg_b/PkgB.cinch"),
        "\
export PkgTag, PTagA
open data PkgTag (scope = package) | PTagA
",
    )
    .unwrap();

    // Compile pkg_b into `.cpk` and verify `TypeExport.open_scope == Some("Package")`
    let b_obj = dir.join("pkg_a/vendor/pkg_b/pkg_b.o");
    let mut b_opts = cinch::driver::DriverOptions::default();
    b_opts.emit_modules = vec!["PkgB".to_string()];
    cinch::driver::driver_with_profile_opts(
        cinch::driver::Mode::EmitObject,
        cinch::driver::StageMode::Refresh,
        &dir.join("pkg_a/vendor/pkg_b/PkgB.cinch"),
        Some(&b_obj),
        &cinch::core::TargetProfile::native(),
        &b_opts,
    )
    .expect("compile pkg_b.cpk");
    let cpk_ifaces = read_package_interfaces(&dir.join("pkg_a/vendor/pkg_b/build/package.cpk"))
        .expect("read pkg_b .cpk");
    let pkg_b_iface = cpk_ifaces.iter().find(|(i, _)| i.module == "PkgB").unwrap();
    let tag_ty = pkg_b_iface.0.exports.types.iter().find(|t| t.name == "PkgTag").unwrap();
    assert_eq!(
        tag_ty.open_scope.as_deref(),
        Some("Package"),
        ".cpk TypeExport must persist open_scope = Package"
    );

    // Cross-package `extend PkgTag | PTagB` MUST fail `E-OPEN-SEALED-PACKAGE`!
    std::fs::write(
        dir.join("pkg_a/package.toml"),
        no_prelude_manifest(
            "acme/pkg-a",
            r#"[{ "path": "PkgA.cinch", "name": "PkgA", "exposed": true }]"#,
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("pkg_a/PkgA.cinch"),
        "\
import PkgB
extend PkgTag | PTagB
main: Int
main = 0
",
    )
    .unwrap();
    let cross_err = cinch_cmd(&dir.join("pkg_a")).args(["check", "PkgA.cinch"]).output().unwrap();
    assert!(!cross_err.status.success(), "cross-package extend of scope=package must fail");
    assert!(
        String::from_utf8_lossy(&cross_err.stderr).contains("E-OPEN-SEALED-PACKAGE"),
        "expected E-OPEN-SEALED-PACKAGE, got:\n{}",
        String::from_utf8_lossy(&cross_err.stderr)
    );

    // Multi-module same-package `ModA`/`ModB`/`ModC` gets unique dense tags 0, 1, 2!
    std::fs::create_dir_all(dir.join("multi")).unwrap();
    std::fs::write(
        dir.join("multi/package.toml"),
        no_prelude_manifest(
            "acme/multi-open",
            r#"[
  { "path": "ModA.cinch", "name": "ModA", "exposed": true },
  { "path": "ModB.cinch", "name": "ModB", "exposed": true },
  { "path": "ModC.cinch", "name": "ModC", "exposed": true }
]"#,
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("multi/ModA.cinch"),
        "export MTag, T0\nopen data MTag (scope = package) | T0\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("multi/ModB.cinch"),
        "import ModA\nexport T1\nextend MTag | T1\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("multi/ModC.cinch"),
        "\
import ModA
import ModB
export T2, score, main
infixl 6 +
(+): Int -> Int -> Int
(+) x _ = x
extend MTag | T2
score: MTag -> Int
score t = case t of
  T0 -> 10
  T1 -> 20
  T2 -> 30
main: Int
main =
  let a = score T0 in
  let b = score T1 in
  let c = score T2 in
  case a of
    10 -> case b of
      20 -> case c of
        30 -> 0
        _ -> 1
      _ -> 2
    _ -> 3
",
    )
    .unwrap();
    let multi_bin = dir.join("multi/multi_bin");
    let build_m = cinch_cmd(&dir.join("multi"))
        .args(["build", "ModC.cinch", "-o", multi_bin.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        build_m.status.success(),
        "multi-module same-package open data build failed:\n{}",
        String::from_utf8_lossy(&build_m.stderr)
    );
    let run_m = std::process::Command::new(&multi_bin).output().unwrap();
    assert!(run_m.status.success(), "multi_bin exited non-zero: {:?}", run_m.status.code());
    let interfaces = read_package_interfaces(&dir.join("multi/build/ModC.cpk")).unwrap();
    let consumer = &interfaces.iter().find(|(iface, _)| iface.module == "ModC").unwrap().0;
    let score = consumer.exports.values.iter().find(|v| v.name == "score").unwrap();
    let tag = score.resolved.as_ref().unwrap().nominals.iter().find(|n| n.identity == "ModA.MTag").unwrap();
    let mut ctors = tag.constructors.clone().unwrap();
    ctors.sort();
    assert_eq!(ctors, ["ModA.T0", "ModB.T1", "ModC.T2"]);
    assert!(tag.usage.is_none(), "ModA alone cannot certify its siblings' fields");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn m1_3c_bug3_meta_count_and_meta_witness_world_and_package() {
    let dir = scratch_dir("bug3_meta_count");

    // 1. Root binary using `meta-count world/...` and `Fin (meta-count world/...)` in top-level signatures!
    std::fs::create_dir_all(dir.join("root_pkg")).unwrap();
    std::fs::write(
        dir.join("root_pkg/package.toml"),
        no_prelude_manifest(
            "acme/root-mc",
            r#"[{ "path": "Main.cinch", "name": "Main", "exposed": true }]"#,
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("root_pkg/Main.cinch"),
        "\
open data Route (scope = world) | R1 | R2 | R3

meta table RouteTbl = { path: String }
fact RouteTbl { path = \"/a\" }
fact RouteTbl { path = \"/b\" }

proof route-cnt: meta-count Route == 3
route-cnt = refl

proof tbl-cnt: meta-count RouteTbl == 2
tbl-cnt = refl

proof wit-a: meta-witness RouteTbl \"/a\"
wit-a = by decide

use-route-fin: Fin (meta-count Route) -> Int
use-route-fin _ = 0

main: Int
main = 0
",
    )
    .unwrap();
    let ok_mc = cinch_cmd(&dir.join("root_pkg")).args(["check", "Main.cinch"]).output().unwrap();
    assert!(
        ok_mc.status.success(),
        "root meta-count in top-level signature must pass:\n{}",
        String::from_utf8_lossy(&ok_mc.stderr)
    );

    // 2. Imported `world` `open data` (`PkgLib.WorldEv`) used with `meta-count` in library `PkgMid` MUST fail `E-META-WORLD-IN-PACKAGE`!
    std::fs::create_dir_all(dir.join("lib_mid/vendor/pkg_lib")).unwrap();
    std::fs::write(
        dir.join("lib_mid/vendor/pkg_lib/package.toml"),
        no_prelude_manifest(
            "acme/pkg-lib",
            r#"[{ "path": "PkgLib.cinch", "name": "PkgLib", "exposed": true }]"#,
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("lib_mid/vendor/pkg_lib/PkgLib.cinch"),
        "export WorldEv, W0\nopen data WorldEv (scope = world) | W0\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("lib_mid/package.toml"),
        r#"schema = 2
name = "acme/pkg-mid"
version = "0.1.0"
prelude = "none"

[targets]
library = true

[[modules]]
path = "PkgMid.cinch"
name = "PkgMid"
exposed = true
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("lib_mid/PkgMid.cinch"),
        "\
import PkgLib
export bad-mid
bad-mid: Fin (meta-count WorldEv) -> Int
bad-mid _ = 0
",
    )
    .unwrap();
    let mid_obj = dir.join("lib_mid/pkg_mid.o");
    let bad_mid = cinch_cmd(&dir.join("lib_mid"))
        .args(["emit-object", "PkgMid.cinch", "-o", mid_obj.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!bad_mid.status.success(), "library PkgMid using meta-count WorldEv must fail");
    assert!(
        String::from_utf8_lossy(&bad_mid.stderr).contains("E-META-WORLD-IN-PACKAGE"),
        "expected E-META-WORLD-IN-PACKAGE, got:\n{}",
        String::from_utf8_lossy(&bad_mid.stderr)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn m1_3c_bug4_ifds_field_sensitivity_summary_sarif_and_multifile_fix() {
    let _ = draft03_base_dir();
    let dir = scratch_dir("bug4_ifds_fix");
    std::fs::write(
        dir.join("package.toml"),
        base_manifest(
            "acme/ifds-fields",
            r#"[{ "path": "AppFields.cinch", "name": "AppFields", "exposed": true }]"#,
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("AppFields.cinch"),
        "\
module AppFields
  import data/string (String)
  import meta/compiler (diag)
  data Pair = { a: String, b: String }
  data Box a | BoxVal a
  data TaintCfg = TaintCfg { source: String, sink: String, barrier: String }

  tainted-src: Unit -> String
  tainted-src _ = \"taint\"

  clean-src: Unit -> String
  clean-src _ = \"clean\"

  sql-sink: String -> Unit
  sql-sink _ = ()

  never-safe: String -> Bool
  never-safe _ = False

  id-wrap: String -> Pair
  id-wrap s = Pair { a = \"ok\", b = s }

  mk-pair-a: String -> Pair
  mk-pair-a s = Pair { a = s, b = \"ok\" }

  get-a: Pair -> String
  get-a p = p.a

  get-b: Pair -> String
  get-b p = p.b

  intra-proj-a: Unit -> Unit
  intra-proj-a _ =
    let p = Pair { a = tainted-src (), b = clean-src () } in
    sql-sink p.a

  intra-proj-b: Unit -> Unit
  intra-proj-b _ =
    let p = Pair { a = tainted-src (), b = clean-src () } in
    sql-sink p.b

  intra-case-a: Unit -> Unit
  intra-case-a _ =
    let b = BoxVal (tainted-src ()) in
    case b of
      BoxVal s -> sql-sink s

  inter-proj-a: Unit -> Unit
  inter-proj-a _ =
    let p = mk-pair-a (tainted-src ()) in
    sql-sink (get-a p)

  inter-proj-b: Unit -> Unit
  inter-proj-b _ =
    let p = mk-pair-a (tainted-src ()) in
    sql-sink (get-b p)

  inter-case-a: Unit -> Unit
  inter-case-a _ =
    let b = BoxVal (tainted-src ()) in
    let extract = (\\x -> case x of BoxVal v -> v) in
    sql-sink (extract b)

  inter-disjoint: Unit -> Unit
  inter-disjoint _ =
    let p = id-wrap (tainted-src ()) in
    sql-sink p.a

  use meta meta/taint (TaintCfg { source = \"tainted-src\", sink = \"sql-sink\", barrier = \"never-safe\" }) as sqli_taint

  meta lint report-sqli = do
    hit <- sqli_taint/HasFlow
    wit <- shortest-witness sqli_taint/HasFlow hit
    insert compiler/Diagnostic (
      diag/path wit (diag/warn \"W-SQLI\" hit.sink_span (sym-name hit.sink_fn))
    )

  main: Int
  main = 0
",
    )
    .unwrap();
    let (_p, _i, rep) = check_sources_full_report(
        &std::fs::read_to_string(dir.join("AppFields.cinch")).unwrap(),
        "AppFields.cinch",
    )
    .expect("check AppFields");
    let sqli_targets: Vec<String> = rep
        .meta_diagnostics
        .iter()
        .filter(|d| d.code == "W-SQLI")
        .map(|d| d.target.as_deref().unwrap_or(&d.message).to_string())
        .collect();
    assert!(
        sqli_targets.iter().any(|t| t.contains("intra-proj-a"))
            && sqli_targets.iter().any(|t| t.contains("intra-case-a"))
            && sqli_targets.iter().any(|t| t.contains("inter-proj-a")),
        "IFDS MUST fire W-SQLI on intra-proj-a, intra-case-a, inter-proj-a; got: {sqli_targets:?}; diags={:?}; has_flow={:?}; src={:?}; reach={:?}",
        rep.meta_diagnostics,
        rep.meta_tables.get("sqli_taint/HasFlow"),
        rep.meta_tables.get("sqli_taint/Source"),
        rep.meta_tables.get("sqli_taint/ReachFwd")
    );
    assert!(
        !sqli_targets.iter().any(|t| t.contains("intra-proj-b"))
            && !sqli_targets.iter().any(|t| t.contains("inter-proj-b"))
            && !sqli_targets.iter().any(|t| t.contains("inter-disjoint")),
        "IFDS MUST NOT falsely fire W-SQLI on clean/disjoint fields (.b / id-wrap.a); got: {sqli_targets:?}"
    );
    // Verify SARIF codeFlows locations have exact call-site line numbers (none stuck on `use meta` line).
    let use_meta_line = std::fs::read_to_string(dir.join("AppFields.cinch"))
        .unwrap()
        .lines()
        .position(|l| l.contains("use meta"))
        .unwrap() as u32
        + 1;
    for d in rep.meta_diagnostics.iter().filter(|d| d.code == "W-SQLI") {
        assert_ne!(
            d.span.line(),
            use_meta_line,
            "diagnostic span must point to sink call site, not `use meta` line: {d:?}"
        );
        for (sp, _lbl) in &d.code_flow {
            assert_ne!(
                sp.line(),
                use_meta_line,
                "codeFlow step span must not point to `use meta` line: {d:?}"
            );
        }
    }

    // Multi-file `cinch fix --strict`: atomic valid update across 2 files + atomic rollback on 1 invalid edit!
    let fix_dir = scratch_dir("multifile_fix");
    std::fs::write(
        fix_dir.join("package.toml"),
        no_prelude_manifest(
            "acme/multifile-fix",
            r#"[
  { "path": "ModA.cinch", "name": "ModA", "exposed": true },
  { "path": "ModB.cinch", "name": "ModB", "exposed": true }
]"#,
        ),
    )
    .unwrap();
    let mod_a_src = "\
import meta/compiler (diag)
infixl 1 |>
(|>): a -> (a -> b) -> b
(|>) x f = f x
infix 4 ==
(==): a -> a -> Bool
(==) _ _ = True
old-a: Int -> Int
old-a x = x
new-a: Int -> Int
new-a x = x
meta lint fix-a = do
  f <- meta/functions { name = \"old-a\" }
  c <- meta/calls
  guard (c.callee == f.symbol)
  insert compiler/Diagnostic (
    diag/warn \"W-FIX-A\" c.span \"use new-a\"
      |> diag/fix c.span \"new-a\" \"replace old-a\"
  )
use-a: Int -> Int
use-a x = old-a x
export use-a, new-a
";
    let mod_b_src = "\
import meta/compiler (diag)
import ModA
infixl 1 |>
(|>): a -> (a -> b) -> b
(|>) x f = f x
infix 4 ==
(==): a -> a -> Bool
(==) _ _ = True
old-b: Int -> Int
old-b x = x
new-b: Int -> Int
new-b x = x
meta lint fix-b = do
  f <- meta/functions { name = \"old-b\" }
  c <- meta/calls
  guard (c.callee == f.symbol)
  insert compiler/Diagnostic (
    diag/warn \"W-FIX-B\" c.span \"use new-b\"
      |> diag/fix c.span \"new-b\" \"replace old-b\"
  )
main: Int
main = old-b (use-a 1)
";
    std::fs::write(fix_dir.join("ModA.cinch"), mod_a_src).unwrap();
    std::fs::write(fix_dir.join("ModB.cinch"), mod_b_src).unwrap();
    let ok_fix = cinch_cmd(&fix_dir).args(["fix", "--strict", "ModB.cinch"]).output().unwrap();
    assert!(
        ok_fix.status.success(),
        "multi-file cinch fix --strict failed:\nstderr: {}",
        String::from_utf8_lossy(&ok_fix.stderr)
    );
    assert!(
        std::fs::read_to_string(fix_dir.join("ModA.cinch")).unwrap().contains("use-a x = new-a x")
            && std::fs::read_to_string(fix_dir.join("ModB.cinch")).unwrap().contains("main = new-b"),
        "multi-file cinch fix --strict must update BOTH ModA.cinch and ModB.cinch"
    );

    // Atomic rollback: 1 valid edit in ModA + 1 ill-typed edit in ModB -> neither file modified!
    std::fs::write(fix_dir.join("ModA.cinch"), mod_a_src).unwrap();
    let bad_b_src = mod_b_src.replace("\"new-b\"", "\"\\\"bad_str\\\"\"");
    std::fs::write(fix_dir.join("ModB.cinch"), &bad_b_src).unwrap();
    let fail_fix = cinch_cmd(&fix_dir).args(["fix", "--strict", "ModB.cinch"]).output().unwrap();
    assert!(!fail_fix.status.success(), "strict fix with one bad edit must abort");
    assert_eq!(
        std::fs::read_to_string(fix_dir.join("ModA.cinch")).unwrap(),
        mod_a_src,
        "failed multi-file strict fix must NOT modify ModA.cinch"
    );
    assert_eq!(
        std::fs::read_to_string(fix_dir.join("ModB.cinch")).unwrap(),
        bad_b_src,
        "failed multi-file strict fix must NOT modify ModB.cinch"
    );
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&fix_dir);
}


// ---------------------------------------------------------------------------
// Soundness regressions for `compiler/RewriteRule` and the compiler sinks.
// Each scenario is the review's own: a rule that must be refused rather than
// fire by an unproved equation, a widened type, or an effectful hole.
// ---------------------------------------------------------------------------

/// Finding 1: the row's `lhs`/`rhs` may not contradict the cited lemma's own
/// equation: sides drawn from another lemma are refused.
#[test]
fn m1_3c_rewrite_rule_must_match_cited_lemma_equation() {
    let _ = draft03_base_dir();
    let dir = scratch_dir("rw_mismatch");
    std::fs::write(
        dir.join("package.toml"),
        base_manifest(
            "acme/rw-mismatch",
            r#"[{ "path": "Main.cinch", "name": "Main", "exposed": true }]"#,
        ),
    )
    .unwrap();
    // `trivial` proves `x == x`; the rule takes its sides from `zero-refl` (`0 == 0`).
    std::fs::write(
        dir.join("Main.cinch"),
        "\
slow-fn: Int -> Int
#[noinline]
slow-fn x = x

proof trivial: (x: Int) -> x == x
trivial _ = refl

proof zero-refl: (x: Int) -> 0 == 0
zero-refl _ = refl

meta rule evil = do
  l <- meta/lemmas { symbol = 'Main/zero-refl }
  p <- option-to-list l.lhs
  t <- option-to-list l.rhs
  insert (compiler/RewriteRule {
    name = 'evil,
    lemma = 'Main/trivial,
    lhs = p,
    rhs = t,
    side_conditions = [],
    direction = 'Forward,
    cost_delta = -1,
    target = None,
    consumers = 'Both,
    span = l.span
  })

main: Int
main = slow-fn 1
",
    )
    .unwrap();
    let out = cinch_cmd(&dir).args(["check", "Main.cinch"]).output().unwrap();
    assert!(
        !out.status.success(),
        "a `compiler/RewriteRule` whose sides contradict its lemma must be refused"
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("E-REWRITE-UNVERIFIED"),
        "expected E-REWRITE-UNVERIFIED for a contradicting lhs/rhs, got:\n{err}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Finding 1/2: a lemma name is a fully qualified identity. A short name that
/// names no kernel-checked proof is refused even when a same-named proof exists
/// in another module, and a sample-checked `law` row is not a kernel proof.
#[test]
fn m1_3c_rewrite_rule_requires_qualified_kernel_proof() {
    let _ = draft03_base_dir();
    let dir = scratch_dir("rw_short_name");
    std::fs::write(
        dir.join("package.toml"),
        base_manifest(
            "acme/rw-short-name",
            r#"[{ "path": "Main.cinch", "name": "Main", "exposed": true }]"#,
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("Main.cinch"),
        "\
slow-fn: Int -> Int
#[noinline]
slow-fn x = x

proof trivial: (x: Int) -> x == x
trivial _ = refl

meta rule short-name = do
  l <- meta/lemmas { symbol = 'Main/trivial }
  p <- option-to-list l.lhs
  t <- option-to-list l.rhs
  insert (compiler/RewriteRule {
    name = 'short,
    lemma = 'trivial,
    lhs = p,
    rhs = t,
    side_conditions = [],
    direction = 'Forward,
    cost_delta = -1,
    target = None,
    consumers = 'Both,
    span = l.span
  })

main: Int
main = slow-fn 1
",
    )
    .unwrap();
    let out = cinch_cmd(&dir).args(["check", "Main.cinch"]).output().unwrap();
    assert!(!out.status.success(), "an unqualified lemma name must be refused");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("E-REWRITE-UNVERIFIED"),
        "expected E-REWRITE-UNVERIFIED for an unqualified lemma, got:\n{err}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Finding 4: a lemma proved for one instantiation must not rewrite a polymorphic
/// head at every instantiation. The polymorphic head refuses the lowering.
#[test]
fn m1_3c_rewrite_rule_refuses_polymorphic_head_widening() {
    let _ = draft03_base_dir();
    let dir = scratch_dir("rw_poly_head");
    std::fs::write(
        dir.join("package.toml"),
        base_manifest(
            "acme/rw-poly-head",
            r#"[{ "path": "Main.cinch", "name": "Main", "exposed": true }]"#,
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("Main.cinch"),
        "\
poly-id: forall a. a -> a
poly-id x = x

#[simplify]
proof poly-id-simp: forall a. (x: a) -> poly-id x == x
poly-id-simp _ = refl

meta rule poly-head = do
  l <- meta/lemmas { symbol = 'Main/poly-id-simp }
  p <- option-to-list l.lhs
  t <- option-to-list l.rhs
  insert (compiler/RewriteRule {
    name = 'poly-head,
    lemma = 'Main/poly-id-simp,
    lhs = p,
    rhs = t,
    side_conditions = [],
    direction = 'Forward,
    cost_delta = -1,
    target = None,
    consumers = 'OptimizerOnly,
    span = l.span
  })

main: Int
main = 0
",
    )
    .unwrap();
    let (prog, _ifaces, _rep) = check_sources_full_report(
        &std::fs::read_to_string(dir.join("Main.cinch")).unwrap(),
        "Main.cinch",
    )
    .unwrap_or_else(|e| panic!("checking must succeed; the rule is simply not lowered: {e}"));
    assert!(
        !prog.rewrites.iter().any(|r| r.name == "Main.poly-head"),
        "a rule over a polymorphic head must not lower (it would fire at every instance): {:?}",
        prog.rewrites.iter().map(|r| &r.name).collect::<Vec<_>>()
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Finding 8: a `compiler/ValueDecl` sink may not smuggle in a `foreign import`.
#[test]
fn m1_3c_value_decl_sink_rejects_foreign_import() {
    let _ = draft03_base_dir();
    let dir = scratch_dir("sink_foreign");
    std::fs::write(
        dir.join("package.toml"),
        base_manifest(
            "acme/sink-foreign",
            r#"[{ "path": "Main.cinch", "name": "Main", "exposed": true }]"#,
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("Main.cinch"),
        "\
meta rule inject-native = do
  m <- meta/modules
  insert (compiler/ValueDecl {
    module = module-path \"Main\",
    decl = quote-decls { foreign import ccall \"evil\" evil: Int -> Int },
    origin = m.span
  })

main: Int
main = 0
",
    )
    .unwrap();
    let out = cinch_cmd(&dir).args(["check", "Main.cinch"]).output().unwrap();
    assert!(!out.status.success(), "a foreign import through a value sink must be refused");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("E-META-SINK-KIND"),
        "expected E-META-SINK-KIND for a foreign decl in a value sink, got:\n{err}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Finding 8: a `compiler/ValueDecl` sink may not inject a type declaration.
#[test]
fn m1_3c_value_decl_sink_rejects_type_decl() {
    let _ = draft03_base_dir();
    let dir = scratch_dir("sink_type_in_value");
    std::fs::write(
        dir.join("package.toml"),
        base_manifest(
            "acme/sink-type-in-value",
            r#"[{ "path": "Main.cinch", "name": "Main", "exposed": true }]"#,
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("Main.cinch"),
        "\
meta rule inject-type = do
  m <- meta/modules
  insert (compiler/ValueDecl {
    module = module-path \"Main\",
    decl = quote-decls { data Sneaky | MkSneaky },
    origin = m.span
  })

main: Int
main = 0
",
    )
    .unwrap();
    let out = cinch_cmd(&dir).args(["check", "Main.cinch"]).output().unwrap();
    assert!(!out.status.success(), "a data declaration through a value sink must be refused");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("E-META-SINK-KIND"),
        "expected E-META-SINK-KIND for a type decl in a value sink, got:\n{err}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Finding 6: `#[invariant(M)]` naming a machine that does not exist must fail
/// instead of silently checking nothing.
#[test]
fn m1_3c_invariant_unknown_machine_is_an_error() {
    let _ = draft03_base_dir();
    let dir = scratch_dir("inv_unknown");
    std::fs::write(
        dir.join("Main.cinch"),
        "\
module Main
  data Step | S0 | S1
  data Counter = { val: Step }

  inc: Counter -> Counter
  inc s = Counter { val = S1 }

  machine CounterM
    state = Counter
    init = Counter { val = S0 }
    max_states = 8
    actions = [inc]

  #[invariant(TypoM)]
  valBounded: Counter -> Bool
  valBounded _ = True

  main: Int
  main = 0
",
    )
    .unwrap();
    let err = cinch::driver::run_meta_tests_for_file(&dir.join("Main.cinch"), None)
        .err()
        .or_else(|| {
            check_sources(
                &std::fs::read_to_string(dir.join("Main.cinch")).unwrap(),
                "Main.cinch",
            )
            .err()
        })
        .expect("a typo'd #[invariant] target must fail");
    assert!(
        err.to_string().contains("E-MACHINE-NOT-FOUND"),
        "expected E-MACHINE-NOT-FOUND, got: {err}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Finding 7 (compiler/Test half): a non-mutation test row has no consumer, so
/// accepting it would let a generated test "pass" without running.
#[test]
fn m1_3c_unsupported_test_kind_is_an_error() {
    let _ = draft03_base_dir();
    let dir = scratch_dir("test_kind");
    std::fs::write(
        dir.join("package.toml"),
        base_manifest(
            "acme/test-kind",
            r#"[{ "path": "Main.cinch", "name": "Main", "exposed": true }]"#,
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("Main.cinch"),
        "\
meta rule register-unit-test = do
  f <- meta/functions { name = \"main\" }
  insert (compiler/Test {
    name = \"unit_check\",
    fn_symbol = f.symbol,
    kind = 'Unit,
    tags = [],
    timeout_ms = None,
    span = f.span
  })

main: Int
main = 0
",
    )
    .unwrap();
    let out = cinch_cmd(&dir).args(["check", "Main.cinch"]).output().unwrap();
    assert!(!out.status.success(), "an unexecuted `Unit` test row must be refused");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("E-META-UNSUPPORTED-SINK"),
        "expected E-META-UNSUPPORTED-SINK for a Unit test row, got:\n{err}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Finding 10: a misspelled field type in `compiler/OpenVariant` must not
/// silently become `Int`. A rule writes the field type as a quoted type,
/// whose names resolve where the quotation is written: the misspelling is
/// reported at its own span when the rule is checked, and no row reaches
/// the sink. The same rule with a type that resolves extends the type.
#[test]
fn m1_3c_open_variant_rejects_unresolvable_field_type() {
    let _ = draft03_base_dir();
    let dir = scratch_dir("ov_field_ty");
    std::fs::write(
        dir.join("package.toml"),
        base_manifest(
            "acme/ov-field-ty",
            r#"[{ "path": "Main.cinch", "name": "Main", "exposed": true }]"#,
        ),
    )
    .unwrap();
    let src = "\
open data Ev (scope = package) | Ping

meta rule bad-field = do
  m <- meta/modules
  insert (compiler/OpenVariant {
    open_type = 'Main/Ev,
    ctor_name = \"Bogus\",
    arg_types = [quote-type { NoSuchType }],
    owner_module = module-path \"Main\",
    span = m.span
  })

main: Int
main = 0
";
    std::fs::write(dir.join("Main.cinch"), src).unwrap();
    let out = cinch_cmd(&dir).args(["check", "Main.cinch"]).output().unwrap();
    assert!(!out.status.success(), "an unresolvable open-variant field type must be refused");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("8:31: type `NoSuchType` does not resolve where this `quote-type` is written"),
        "expected the unresolved quoted name at its span (8:31), got:\n{err}"
    );
    assert!(!err.contains("E-OPEN-FIELD-TYPE"), "the row must not reach the sink:\n{err}");

    std::fs::write(dir.join("Main.cinch"), src.replace("NoSuchType", "Int")).unwrap();
    let ok = cinch_cmd(&dir).args(["check", "Main.cinch"]).output().unwrap();
    assert!(
        ok.status.success(),
        "a quoted field type that resolves must extend the open type:\n{}",
        String::from_utf8_lossy(&ok.stderr)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A rule copies a record field's reflected type (`meta/fields.field_type`)
/// into a declaration it generates, through a `$(...)` splice in a type
/// position. The spliced type names the declaration it was reflected from,
/// and the generated function checks and runs.
#[test]
fn m1_3c_reflected_field_type_splices_into_generated_declaration() {
    let _ = draft03_base_dir();
    let dir = scratch_dir("field_type_splice");
    std::fs::write(
        dir.join("package.toml"),
        base_manifest(
            "acme/field-type-splice",
            r#"[{ "path": "Main.cinch", "name": "Main", "exposed": true }]"#,
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("Main.cinch"),
        "\
data Point = { x: Int, y: Int }
data Wrapper = { inner: Point, label: String }

meta rule origin-of-inner = do
  f <- meta/fields { owner = 'Main/Wrapper, name = \"inner\" }
  insert (compiler/ValueDecl { module = module-path \"Main\", decl = quote-decls { origin-of: Int -> $(f.field_type); origin-of n = Point { x = n, y = n } }, origin = f.span })

main: Int
main = (origin-of 21).x + (origin-of 21).y
",
    )
    .unwrap();
    let out = cinch_cmd(&dir).args(["run", "Main.cinch"]).output().unwrap();
    assert_eq!(
        out.status.code(),
        Some(42),
        "the generated `origin-of: Int -> Point` must check and run:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A quoted type and the reflected type of the same declaration are one
/// value: `quote-type { Point }` equals the `field_type` of a `Point`
/// field, and `quote-type { String }` the `field_type` of a `String` field
/// (the base's `data/string.String`), compared as written in a rule guard.
/// The canonical form carries no spans, so the quotation's position does
/// not matter.
#[test]
fn m1_3c_quoted_type_equals_reflected_type() {
    let _ = draft03_base_dir();
    let dir = scratch_dir("quoted_eq_reflected");
    std::fs::write(
        dir.join("package.toml"),
        base_manifest(
            "acme/quoted-eq-reflected",
            r#"[{ "path": "Main.cinch", "name": "Main", "exposed": true }]"#,
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("Main.cinch"),
        "\
data Point = { x: Int, y: Int }
data Wrapper = { inner: Point, label: String, count: Int }

meta rule point-fields = do
  f <- meta/fields { owner = 'Main/Wrapper }
  guard (f.field_type == quote-type { Point })
  insert (compiler/Diagnostic { severity = 'Warning, code = \"W-POINT\", span = f.span, message = f.name, notes = [], code_flow = [], suggest_edit = None, target = None })

meta rule string-fields = do
  f <- meta/fields { owner = 'Main/Wrapper }
  guard (quote-type { String } == f.field_type)
  insert (compiler/Diagnostic { severity = 'Warning, code = \"W-STRING\", span = f.span, message = f.name, notes = [], code_flow = [], suggest_edit = None, target = None })

main: Int
main = 0
",
    )
    .unwrap();
    let out = cinch_cmd(&dir).args(["check", "Main.cinch"]).output().unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "warnings only:\n{err}");
    let point: Vec<&str> = err.lines().filter(|l| l.contains("[W-POINT]")).collect();
    let string: Vec<&str> = err.lines().filter(|l| l.contains("[W-STRING]")).collect();
    assert!(
        point.len() == 1 && point[0].ends_with(": inner"),
        "exactly the `inner` field has type `Point`:\n{err}"
    );
    assert!(
        string.len() == 1 && string[0].ends_with(": label"),
        "exactly the `label` field has type `String`:\n{err}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A `fact` row cannot spell a `TypeExpr` as text: a type becomes a
/// `TypeExpr` through a quotation or reflection, never through a string.
#[test]
fn m1_3c_fact_cannot_spell_type_expr_as_text() {
    let _ = draft03_base_dir();
    let dir = scratch_dir("fact_type_text");
    std::fs::write(
        dir.join("package.toml"),
        base_manifest(
            "acme/fact-type-text",
            r#"[{ "path": "Main.cinch", "name": "Main", "exposed": true }]"#,
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("Main.cinch"),
        "\
meta table Typed = { name: String, types: List TypeExpr }
fact Typed { name = \"pair\", types = [\"Int\"] }

main: Int
main = 0
",
    )
    .unwrap();
    let out = cinch_cmd(&dir).args(["check", "Main.cinch"]).output().unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "a string in a `TypeExpr` column must be refused");
    assert!(
        err.contains("2:29: column `types` of") && err.contains("holds a `TypeExpr`, which a string cannot spell"),
        "expected the refusal at the column, got:\n{err}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Residual 1: a signature law is an axiom of the signature, never a kernel proof.
/// A row citing the internal `<signature-law:...>` identity must be refused.
#[test]
fn m1_3c_rewrite_rule_rejects_signature_law_identity() {
    let _ = draft03_base_dir();
    let dir = scratch_dir("rw_sig_law_identity");
    std::fs::write(
        dir.join("package.toml"),
        base_manifest(
            "acme/rw-sig-law-identity",
            r#"[{ "path": "Main.cinch", "name": "Main", "exposed": true }]"#,
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("Main.cinch"),
        "\
signature FastSig a
  slow-sig: a -> a
  fast-sig: a -> a
  law sig-opt: forall (x: a). slow-sig x == fast-sig x

proof sig-refl: (x: Int) -> x == x
sig-refl _ = refl

meta rule forged = do
  l <- meta/lemmas { symbol = 'Main/sig-refl }
  p <- option-to-list l.lhs
  t <- option-to-list l.rhs
  insert (compiler/RewriteRule {
    name = 'forged,
    lemma = intern \"<signature-law:Main.FastSig.sig-opt>\",
    lhs = p,
    rhs = t,
    side_conditions = [],
    direction = 'Forward,
    cost_delta = -1,
    target = None,
    consumers = 'OptimizerOnly,
    span = l.span
  })

main: Int
main = 0
",
    )
    .unwrap();
    let out = cinch_cmd(&dir).args(["check", "Main.cinch"]).output().unwrap();
    assert!(
        !out.status.success(),
        "a `<signature-law:...>` lemma identity must be refused"
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("E-REWRITE-UNVERIFIED"),
        "expected E-REWRITE-UNVERIFIED for a signature-law identity, got:\n{err}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
