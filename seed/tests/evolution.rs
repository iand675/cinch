//! Runtime evolution (P13) tests: `upgrade` declarations with checked
//! migration field mapping, record views and schema compatibility
//! evidence, and the versioned dispatch / state migration runtime
//! (runtime evolution specification sections 1-13; supercompilation and
//! JIT specification section 6).
//!
//! The compile-time items (migration checking, record views, interface
//! evidence) are driven through `check_sources`. The runtime items
//! (complete update sets, code retention with live frames, no old code
//! over new state, target compatibility before reachability, and
//! transparent tiering with consumption-safe deoptimization) are driven
//! end to end through compiled programs calling the `cinch_evo_*` entry
//! points of the runtime's `evolution` module.

mod common;

use common::source_frontend::{check_source_interfaces, check_sources, run_source};
use cinch::interface::Iface;

fn expect_ok(name: &str, src: &str, expected: i32) {
    match run_source(src) {
        Ok(code) => assert_eq!(code, expected, "{name}: expected exit {expected}, got {code}"),
        Err(e) => panic!("{name}: compilation failed: {e}"),
    }
}

fn expect_err(name: &str, src: &str, needle: &str) {
    match check_sources(src, "<test>") {
        Ok(_) => panic!("{name}: expected an error containing {needle:?}, but the program checked"),
        Err(e) => {
            let msg = e.to_string();
            assert!(
                msg.contains(needle),
                "{name}: error {msg:?} does not contain {needle:?}"
            );
        }
    }
}

// ------------------------------------------------- upgrade: migration (item 1)

/// Two state revisions: `value` becomes `base` plus `delta`.
fn states_src() -> &'static str {
    common::cinch_corpus::source("evolution", "states")
}

#[test]
fn upgrade_with_a_checked_migration_migrates_old_state() {
    // `migrate: StateV1 %1 -> StateV2` is checked as the instance's method
    // and, when run, produces the observable new view (runtime evolution
    // specification section 3).
    expect_ok(
        "migrate-observable",
        &format!(
            "{STATES}instance Upgrade StateV1 StateV2
  migrate = migrate-v1
view-v2: StateV2 -> Nat
view-v2 s = s.base + s.delta
main: Int
main = if view-v2 (migrate (StateV1 {{ value = 5 }})) == 5 then 0 else 1
"
        , STATES = states_src()),
        0,
    );
}

#[test]
fn migration_type_mismatch_is_rejected() {
    // The migration must be exactly `Old %1 -> New`.
    expect_err(
        "migrate-wrong-type",
        &format!(
            "{STATES}bad: StateV1 %1 -> StateV1
bad s = s
instance Upgrade StateV1 StateV2
  migrate = bad
main: Int
main = 0
"
        , STATES = states_src()),
        "StateV2",
    );
}

#[test]
fn upgrade_without_a_migration_is_rejected() {
    // Every evolution names its migration: there is no implicit record view.
    expect_err(
        "no-migration",
        &format!("{STATES}instance Upgrade StateV1 StateV2\nmain: Int\nmain = 0\n", STATES = states_src()),
        "does not define method migrate",
    );
}

#[test]
fn upgrade_relates_record_types() {
    expect_err(
        "not-a-record",
        &format!(
            "{STATES}to-nat: StateV1 %1 -> Nat
to-nat s = s.value
instance Upgrade StateV1 Nat
  migrate = to-nat
main: Int
main = 0
"
        , STATES = states_src()),
        "an Upgrade instance relates two record types",
    );
}

#[test]
fn upgrade_strategy_is_a_constructor_not_a_string() {
    expect_err(
        "string-strategy",
        &format!(
            "{STATES}instance Upgrade StateV1 StateV2
  migrate = migrate-v1
  strategy = \"drain\"
main: Int
main = 0
"
        , STATES = states_src()),
        "an Upgrade strategy is one of the constructors",
    );
}

#[test]
fn upgrade_rollback_is_stated_directly() {
    // Whether a rollback is authorized is interface evidence, so the
    // instance states it as `None` or `Some f`, not a computed option.
    expect_err(
        "computed-rollback",
        &format!(
            "{STATES}back: StateV2 %1 -> StateV1
back s = StateV1 {{ value = s.base + s.delta }}
choose: Option (StateV2 %1 -> StateV1)
choose = Some back
instance Upgrade StateV1 StateV2
  migrate = migrate-v1
  rollback = choose
main: Int
main = 0
"
        , STATES = states_src()),
        "an Upgrade rollback is written `None` or `Some f`",
    );
}

// ------------------------------------ interface compatibility evidence (item 8)

#[test]
fn upgrade_evidence_records_the_migration_field_mapping() {
    // A checked migration records its schema compatibility evidence in
    // the module's interface (runtime evolution section 11): the added
    // fields and the fields the migration retypes and removes.
    let iface = iface_of(&format!(
        "{STATES}instance Upgrade StateV1 StateV2
  migrate = migrate-v1
main: Int
main = 0
"
    , STATES = states_src()));
    let upgrades = iface.upgrade_evidences();
    let ev = upgrades
        .iter()
        .find(|u| u.old == "StateV1" && u.new == "StateV2")
        .expect("the migration records its evidence");
    let mut added: Vec<&str> = ev.added.iter().map(|(n, _)| n.as_str()).collect();
    added.sort_unstable();
    assert_eq!(added, vec!["base", "delta"], "the migration produces the new fields");
    assert!(ev.retyped.is_empty(), "no field is retyped across this evolution");
    assert_eq!(ev.removed, vec!["value".to_string()], "removed fields are recorded");
    assert_eq!(ev.migrate_symbol.as_deref(), Some("migrate-v1"));
    assert!(!ev.rollback, "no rollback was authorized");
    assert_eq!(ev.strategy, None, "the instance left the strategy at its default");
}

#[test]
fn upgrade_evidence_records_added_and_retyped_fields() {
    // An added optional field keeps its type in the evidence, and a field
    // whose type changes is recorded as retyped.
    let iface = iface_of(
        common::cinch_corpus::source("evolution", "upgrade_evidence_records_added_and_retyped_fields"),
    );
    let upgrades = iface.upgrade_evidences();
    let ev = upgrades
        .iter()
        .find(|u| u.old == "StateV1" && u.new == "StateV2")
        .expect("the migration records its evidence");
    assert_eq!(ev.added, vec![("extra".to_string(), "Option Nat".to_string())]);
    assert_eq!(ev.retyped, vec!["value".to_string()]);
    assert!(ev.removed.is_empty());
}

#[test]
fn upgrade_with_rollback_and_strategy_records_full_evidence() {
    let iface = iface_of(
        common::cinch_corpus::source("evolution", "upgrade_with_rollback_and_strategy_records_full_evidence"),
    );
    let upgrades = iface.upgrade_evidences();
    let ev = upgrades
        .iter()
        .find(|u| u.old == "StateV1" && u.new == "StateV2")
        .expect("upgrade evidence recorded");
    assert!(ev.rollback);
    assert_eq!(ev.strategy.as_deref(), Some("coexist"));
    assert_eq!(ev.migrate_symbol.as_deref(), Some("migrate-v1"));
    assert_eq!(ev.rollback_symbol.as_deref(), Some("rollback-v2"));
    assert_eq!(ev.removed, vec!["value".to_string()]);

    let hotpatch = iface.hotpatch_entries();
    let mod_hp = hotpatch
        .iter()
        .find(|h| h.kind == "module" && h.name == "main")
        .expect("module #[hotpatch] recorded");
    assert_eq!(mod_hp.strategy.as_deref(), Some("drain"));
    assert_eq!(mod_hp.version, Some(2));

    let fn_hp = hotpatch
        .iter()
        .find(|h| h.kind == "fn" && h.name == "step")
        .expect("fn #[hotpatch] recorded");
    assert_eq!(fn_hp.slot, "step_v2");

    let st_hp = hotpatch
        .iter()
        .find(|h| h.kind == "state" && h.name == "StateV2")
        .expect("state #[hotpatch] recorded");
    assert_eq!(st_hp.state_repr, Some(2));
}

#[test]
fn rollback_type_mismatch_is_rejected() {
    expect_err(
        "rollback-wrong-type",
        &format!(
            "{STATES}bad-rb: StateV2 %1 -> StateV2
bad-rb s = s
instance Upgrade StateV1 StateV2
  migrate = migrate-v1
  rollback = Some bad-rb
main: Int
main = 0
"
        , STATES = states_src()),
        "StateV1",
    );
}

#[test]
fn invalid_hotpatch_strategy_is_rejected() {
    expect_err(
        "bad-hotpatch-strategy",
        common::cinch_corpus::source("evolution", "invalid_hotpatch_strategy_is_rejected"),
        "unknown hotpatch strategy",
    );
}


#[test]
fn repr_change_forces_dependent_replacement() {
    // A `#[repr]`-level change is a representation change (runtime
    // evolution section 2's dependency table): dependents that inlined
    // the old layout must be replaced. The layout is part of the
    // interface's contract projection, so a repr change alters the
    // interface identity and a dependent checked against the old identity
    // is stale (the `.cinchif` "checked against" chain extends to
    // versioned identities).
    let a = iface_of(
        common::cinch_corpus::source("evolution", "repr_change_forces_dependent_replacement"),
    );
    let b = iface_of(
        common::cinch_corpus::source("evolution", "repr_change_forces_dependent_replacement_2"),
    );
    assert_ne!(
        a.layouts, b.layouts,
        "a repr change alters the recorded layout"
    );
    assert_ne!(
        a.iface_hash(),
        b.iface_hash(),
        "a repr change alters the interface identity, forcing dependent replacement"
    );
}

// --------------------------------------- runtime: versioned dispatch (item 3)

/// The `cinch_evo_*` binding contracts a runtime test program uses. Each
/// takes and returns `I64` words over the runtime's `Global` state.
const EVO_DECLS: &str = r#"
  foreign import ccall "cinch_evo_module_new" evoNew: I64 -> [Global, IO] I64
  foreign import ccall "cinch_evo_version_new" evoVer: I64 -> I64 -> I64 -> [Global, IO] I64
  foreign import ccall "cinch_evo_current_version" evoCur: I64 -> [Global, IO] I64
  foreign import ccall "cinch_evo_update_begin" evoBeg: I64 -> I64 -> [Global, IO] I64
  foreign import ccall "cinch_evo_add_replacement" evoAdd: I64 -> I64 -> I64 -> [Global, IO] I64
  foreign import ccall "cinch_evo_mark_complete" evoCmp: I64 -> I64 -> I64 -> [Global, IO] I64
  foreign import ccall "cinch_evo_set_migration" evoMig: I64 -> I64 -> I64 -> I64 -> [Global, IO] I64
  foreign import ccall "cinch_evo_activate" evoAct: I64 -> [Global, IO] I64
  foreign import ccall "cinch_evo_feature_avail" evoFeat: I64 -> I64 -> [Global, IO] I64
  foreign import ccall "cinch_evo_frame_enter" evoEnt: I64 -> [Global, IO] I64
  foreign import ccall "cinch_evo_frame_exit" evoExt: I64 -> [Global, IO] I64
  foreign import ccall "cinch_evo_frame_version" evoFVer: I64 -> [Global, IO] I64
  foreign import ccall "cinch_evo_frame_resume" evoFRes: I64 -> I64 -> [Global, IO] I64
  foreign import ccall "cinch_evo_version_live" evoLive: I64 -> [Global, IO] I64
  foreign import ccall "cinch_evo_version_retired" evoRetd: I64 -> [Global, IO] I64
  foreign import ccall "cinch_evo_version_resident" evoRes: I64 -> [Global, IO] I64
  foreign import ccall "cinch_evo_version_try_drop" evoDrop: I64 -> I64 -> [Global, IO] I64
  foreign import ccall "cinch_evo_variant_install" evoVInst: I64 -> I64 -> I64 -> I64 -> [Global, IO] I64
  foreign import ccall "cinch_evo_variant_enter" evoVEnt: I64 -> [Global, IO] I64
  foreign import ccall "cinch_evo_variant_retire" evoVRet: I64 -> [Global, IO] I64
  foreign import ccall "cinch_evo_variant_retired" evoVRetd: I64 -> [Global, IO] I64
  foreign import ccall "cinch_evo_variant_resident" evoVRes: I64 -> [Global, IO] I64
  foreign import ccall "cinch_evo_deopt" evoDeopt: I64 -> I64 -> [Global, IO] I64
"#;

/// Run one runtime test body: a `main` whose result is its exit code.
fn run_evo(name: &str, body: &str, expected: i32) {
    let src = format!(
        "{EVO_DECLS}\n  main: [Global, IO] Int\n  main =\n{body}\n"
    );
    expect_ok(name, &src, expected);
}

#[test]
fn incomplete_update_set_is_rejected_at_activation() {
    // Section 8: an incomplete update set is rejected at activation and
    // never claims a changed symbol updates already-inlined code.
    run_evo(
        "incomplete-set",
        common::cinch_corpus::source("evolution", "incomplete_update_set_is_rejected_at_activation"),
        0,
    );
}

#[test]
fn live_frames_keep_old_code_and_never_resume_over_new_state() {
    // Section 6: old code is retained while a live frame can enter it.
    // Section 10: old code never resumes over a new state representation
    // without an authorized reverse transition.
    run_evo(
        "retention-and-resume",
        common::cinch_corpus::source("evolution", "live_frames_keep_old_code_and_never_resume_over_new_state"),
        0,
    );
}

#[test]
fn instruction_requirement_blocks_reachability() {
    // Section 13: a target with unmet instruction requirements never
    // becomes reachable; the dispatch is unchanged.
    run_evo(
        "target-compat",
        common::cinch_corpus::source("evolution", "instruction_requirement_blocks_reachability"),
        0,
    );
}

#[test]
fn variants_install_retire_and_deopt_with_live_frames() {
    // Supercompilation section 6: a variant installs beside its generic
    // form, retires safely with live frames, and deoptimization is
    // consumption-safe (each `%1`/`%aff` obligation transfers once).
    run_evo(
        "variant-deopt",
        common::cinch_corpus::source("evolution", "variants_install_retire_and_deopt_with_live_frames"),
        0,
    );
}

#[test]
fn deopt_refuses_an_unbalanced_linear_transfer() {
    // Supercompilation section 6: a deopt that cannot transfer every
    // linear obligation exactly once is refused, never partial.
    run_evo(
        "deopt-unbalanced",
        common::cinch_corpus::source("evolution", "deopt_refuses_an_unbalanced_linear_transfer"),
        0,
    );
}

/// The `.cinchif` of a single-module program: the compatibility evidence
/// and contract projection the "checked against" chain reads.
fn iface_of(src: &str) -> Iface {
    let ifaces = check_source_interfaces(src, "<test>").expect("the program checks");
    ifaces
        .into_iter()
        .find(|i| i.module == "main")
        .expect("the entry module publishes an interface")
}
