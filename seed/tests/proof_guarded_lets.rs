//! Strict let equations follow actual checked Nat bodies and lexical scopes.
mod common;
use common::source_frontend::check_sources;
fn check(body: &str) -> Result<(), String> {
    check_sources(&common::cinch_corpus::fill(&common::cinch_corpus::source("proof_guarded_lets", "check"), &[("_n_body", &(body).to_string())]), "checked-nat-let.cinch")
}
#[test]
fn guarded_subtraction_keeps_its_strict_let_equation() {
    check("offset: (extra <= total) => (total: Nat) -> (extra: Nat) -> { r: Nat | r + extra == total }\n  offset total extra = let result = total - extra in result").unwrap();
    check("offset: (extra <= total) => (total: Nat) -> (extra: Nat) -> { r: Nat | r + extra == total }\n  offset total extra = let result = total - extra in let alias = result in alias").unwrap();
    check("offset: (extra <= total) => (total: Nat) -> (extra: Nat) -> { r: Nat | r + extra == total }\n  offset total extra = let result = nat-sub total extra in result").unwrap();
}
#[test]
fn guarded_let_equations_do_not_supply_other_results_or_call_guards() {
    for body in [
        "bad: (extra <= total) => (total: Nat) -> (extra: Nat) -> { r: Nat | r + extra == total + 1 }\n  bad total extra = let result = total - extra in result",
        common::cinch_corpus::source("proof_guarded_lets", "guarded_let_equations_do_not_supply_other_results_or_call_guards"),
        "bad: (extra <= total) => (total: Nat) -> (extra: Nat) -> { r: Nat | r + extra == total }\n  bad total extra = let result = total - extra in let result = (0: Nat) in result",
        "bad: (extra <= total) => (total: Nat) -> (extra: Nat) -> { r: Nat | r == total }\n  bad total extra = let total = total - extra in total",
        common::cinch_corpus::source("proof_guarded_lets", "guarded_let_equations_do_not_supply_other_results_or_call_guards_2"),
    ] { assert!(check(body).is_err(), "forged let equation accepted: {body}"); }
}

#[test]
fn a_changed_selected_body_changes_the_retained_equation() {
    let provider = common::cinch_corpus::source("proof_guarded_lets", "a_changed_selected_body_changes_the_retained_equation");
    let client = common::cinch_corpus::source("proof_guarded_lets", "a_changed_selected_body_changes_the_retained_equation_2");
    assert!(check_sources(&format!("{provider}\n{client}"), "own-guarded-let.cinch").is_ok());
    let changed = provider.replace("= nat-sub x y", "= x");
    assert!(check_sources(&format!("{changed}\n{client}"), "changed-guarded-let.cinch").is_err());
    let changed_client = client.replace("r + extra == total", "r == total");
    assert!(check_sources(&format!("{changed}\n{changed_client}"), "actual-changed-guarded-let.cinch").is_ok());
    assert!(check_sources(&format!("{provider}\n{changed_client}"), "wrong-guarded-let.cinch").is_err());
}

#[test]
fn lexical_provenance_does_not_unfold_opaque_measure_facts() {
    check(common::cinch_corpus::source("proof_guarded_lets", "lexical_provenance_does_not_unfold_opaque_measure_facts")).unwrap();
}

#[test]
fn refined_nat_length_aliases_keep_the_actual_buffer_equation() {
    check(common::cinch_corpus::source("proof_guarded_lets", "refined_nat_length_aliases_keep_the_actual_buffer_equation")).unwrap();
    check(common::cinch_corpus::source("proof_guarded_lets", "refined_nat_length_aliases_keep_the_actual_buffer_equation_2")).unwrap();
    check(common::cinch_corpus::source("proof_guarded_lets", "refined_nat_length_aliases_keep_the_actual_buffer_equation_3")).unwrap();
}

#[test]
fn refined_nat_alias_equations_cannot_change_buffer_identity_or_bounds() {
    for body in [
        common::cinch_corpus::source("proof_guarded_lets", "refined_nat_alias_equations_cannot_change_buffer_identity_or_bounds_3"),
        common::cinch_corpus::source("proof_guarded_lets", "refined_nat_alias_equations_cannot_change_buffer_identity_or_bounds_4"),
        common::cinch_corpus::source("proof_guarded_lets", "refined_nat_alias_equations_cannot_change_buffer_identity_or_bounds"),
        common::cinch_corpus::source("proof_guarded_lets", "refined_nat_alias_equations_cannot_change_buffer_identity_or_bounds_2"),
        common::cinch_corpus::source("proof_guarded_lets", "refined_nat_alias_equations_cannot_change_buffer_identity_or_bounds_5"),
    ] {
        assert!(check(body).is_err(), "forged refined Nat alias equation accepted: {body}");
    }
}

#[test]
fn byte_offset_equations_retain_actual_observation_and_arithmetic_bodies() {
    assert!(check("offset: (extra + bytes-len x <= bytes-len out) => (extra: Nat) -> (x: Bytes) -> (out: Bytes) -> { r: Nat | r + extra + bytes-len x == bytes-len out }\n  offset extra x out = bytes-len out - (extra + bytes-len x)").is_ok(), "byte offset result equation");
    assert!(check("offset: (extra + bytes-len x <= bytes-len out) => (extra: Nat) -> (x: Bytes) -> (out: Bytes) -> { r: Nat | r + extra + bytes-len x == bytes-len out + 1 }\n  offset extra x out = bytes-len out - (extra + bytes-len x)").is_err(), "wrong byte offset result equation");
    assert!(check("copy: (extra + bytes-len x <= bytes-len out) => (extra: Nat) -> (x: Bytes) -> (out: Bytes) -> Unit\n  copy extra x out = copy-bytes-into out x (bytes-len out - (extra + bytes-len x)) 0 (bytes-len x)").is_ok(), "raw byte copy inline");
    assert!(check("copy: (extra + bytes-len x <= bytes-len out) => (extra: Nat) -> (x: Bytes) -> (out: Bytes) -> Unit\n  copy extra x out = let offset = bytes-len out - (extra + bytes-len x) in copy-bytes-into out x offset 0 (bytes-len x)").is_ok(), "raw byte copy strict offset");
    assert!(check(common::cinch_corpus::source("proof_guarded_lets", "byte_offset_equations_retain_actual_observation_and_arithmetic_bodies_3")).is_ok(), "refined byte copy inline");
    assert!(check(common::cinch_corpus::source("proof_guarded_lets", "byte_offset_equations_retain_actual_observation_and_arithmetic_bodies_4")).is_ok(), "refined byte copy strict offset");
    assert!(check(common::cinch_corpus::source("proof_guarded_lets", "byte_offset_equations_retain_actual_observation_and_arithmetic_bodies_5")).is_err(), "byte copy missing guard");
    assert!(check("copy: (extra + bytes-len x <= bytes-len out) => (extra: Nat) -> (x: Bytes) -> (out: Bytes) -> Unit\n  copy extra x out = let offset = bytes-len out - (extra + bytes-len x) + 1 in copy-bytes-into out x offset 0 (bytes-len x)").is_err(), "byte copy wrong offset");
    assert!(check(common::cinch_corpus::source("proof_guarded_lets", "byte_offset_equations_retain_actual_observation_and_arithmetic_bodies")).is_ok(), "function let cannot capture argument");
    assert!(check(common::cinch_corpus::source("proof_guarded_lets", "byte_offset_equations_retain_actual_observation_and_arithmetic_bodies_2")).is_err(), "function let cannot repair wrong argument");
}
