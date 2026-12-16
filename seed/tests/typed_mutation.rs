//! Real source consumers for typed-Core native plugins and scoped law evidence.
//! The same target runs through the seed or the configured staged frontend.
mod common;

use serde_json::Value;
use std::{path::PathBuf, process::{Command, Output}};

struct Fixture { directory: PathBuf }
impl Fixture {
    fn new(tag: &str, source: &str) -> Self {
        Self { directory: common::project(tag, &[("Main.cinch", source)]) }
    }
    fn with_commutative(tag: &str, source: &str, commutative: &str) -> Self {
        Self { directory: common::project(tag, &[
            ("algebra/commutative.cinch", commutative),
            ("Main.cinch", source),
        ]) }
    }
    fn check(&self) -> Result<(), String> {
        common::drive_with_profile(cinch::driver::Mode::Check, cinch::check::StageMode::Refresh,
            &self.directory, "Main.cinch", None, &cinch::core::TargetProfile::native()).map(|_| ())
    }
    fn run(&self) -> Result<i32, String> {
        common::drive_with_profile(cinch::driver::Mode::Run, cinch::check::StageMode::Refresh,
            &self.directory, "Main.cinch", None, &cinch::core::TargetProfile::native())
    }
    fn mutate(&self, extra: &[&str]) -> Output {
        let compiler = std::env::var_os("CINCH_TEST_COMPILER").map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(env!("CARGO_BIN_EXE_cinch")));
        Command::new(compiler).current_dir(&self.directory)
            .args(["mutate", "--verify", "--json"]).args(extra)
            .arg(self.directory.join("Main.cinch")).output().expect("execute actual selected mutation compiler")
    }
}
impl Drop for Fixture { fn drop(&mut self) { common::cleanup(&self.directory); } }
fn output_text(output: &Output) -> String {
    format!("stdout:\n{}\nstderr:\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}
fn report(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout).unwrap_or_else(|error| panic!("invalid actual mutation JSON: {error}\n{}", output_text(output)))
}
fn count(report: &Value, key: &str) -> u64 { report[key].as_u64().unwrap_or_else(|| panic!("missing {key} counter: {report}")) }

fn drop_plugin_src() -> &'static str {
    common::cinch_corpus::source("typed_mutation", "drop_plugin")
}

#[test]
fn typed_plugin_uses_resolved_operator_and_native_proof_observes_mutation() {
    let source = format!("{DROP_PLUGIN}\n{}", common::cinch_corpus::source("typed_mutation", "typed_plugin_uses_resolved_operator_and_native_proof_observes_mutation"), DROP_PLUGIN = drop_plugin_src());
    let fixture = Fixture::new("typed-native-proof", &source);
    fixture.check().expect("real native plugin candidate must be killed by the stated proof");
    let result = fixture.mutate(&["--fn", "bump"]);
    assert!(result.status.success(), "{}", output_text(&result));
    let document = report(&result);
    assert_eq!(count(&document, "total"), 1);
    assert_eq!(count(&document, "killed"), 1);
    assert_eq!(count(&document, "survived"), 0);
}

#[test]
fn unrelated_same_spelling_operator_does_not_match_defining_identity() {
    let source = format!("{DROP_PLUGIN}\n{}", common::cinch_corpus::source("typed_mutation", "unrelated_same_spelling_operator_does_not_match_defining_identity"), DROP_PLUGIN = drop_plugin_src());
    let fixture = Fixture::new("typed-defining-identity", &source);
    fixture.check().expect("same source spelling in another module is not the selected operator");
    let result = fixture.mutate(&["--fn", "keep"]);
    assert!(result.status.success(), "{}", output_text(&result));
    assert_eq!(count(&report(&result), "total"), 0);
}

#[test]
fn aliased_plugin_identifier_does_not_select_same_named_foreign_plugin() {
    let fixture = Fixture::new("typed-plugin-alias", common::cinch_corpus::source("typed_mutation", "aliased_plugin_identifier_does_not_select_same_named_foreign_plugin"));
    let error = fixture.check().expect_err("the selected plugin produces a real surviving mutant");
    assert!(error.contains("first defining plugin"), "{error}");
    assert!(!error.contains("second defining plugin"), "{error}");
    let result = fixture.mutate(&["--fn", "subject"]);
    assert!(!result.status.success(), "{}", output_text(&result));
    assert_eq!(count(&report(&result), "survived"), 1);
}

fn carrier_declarations_src() -> &'static str {
    common::cinch_corpus::source("typed_mutation", "carrier_declarations")
}

#[test]
fn exhaustive_carrier_law_filters_only_its_resolved_operator_and_type() {
    let source = format!("{CARRIER_DECLARATIONS}\n{}", common::cinch_corpus::source("typed_mutation", "exhaustive_carrier_law_filters_only_its_resolved_operator_and_type"), CARRIER_DECLARATIONS = carrier_declarations_src());
    // Mutate the actual semigroup implementation use, not an unrelated wrapper.
    let fixture = Fixture::new("typed-law-carrier-isolation", &source);
    let good = fixture.mutate(&["--fn", "CarrierLaws.certified", "--mutators", "CarrierLaws/law-sensitive-swap"]);
    assert!(good.status.success(), "{}", output_text(&good));
    assert_eq!(count(&report(&good), "total"), 0, "complete finite proof must suppress this exact swap");
    let bad = fixture.mutate(&["--fn", "CarrierLaws.uncertified", "--mutators", "CarrierLaws/law-sensitive-swap"]);
    assert!(!bad.status.success(), "{}", output_text(&bad));
    assert_eq!(count(&report(&bad), "survived"), 1, "Choice's evidence must not certify Other's left projection");
}

fn carrier_law_assumption_fixture(tag: &str, witness: &str, declarations: &str) -> Fixture {
    let original = "    (<>) a b = case a of Low -> b; High -> High";
    assert_eq!(carrier_declarations_src().matches(original).count(), 1);
    let body = format!("    (<>) a b = case MkLawMark ({witness}) of\n      MkLawMark _ -> case a of Low -> b; High -> High");
    let source = common::cinch_corpus::fill(&common::cinch_corpus::source("typed_mutation", "carrier_law_assumption_fixture"), &[("_p0", &(carrier_declarations_src().replace(original, &body)).to_string()), ("_n_declarations", &(declarations).to_string())]);
    Fixture::new(tag, &source)
}

#[test]
fn selected_proof_todo_is_not_finite_carrier_law_evidence() {
    let fixture = carrier_law_assumption_fixture("typed-law-selected-todo", "by todo \"not a universal law proof\"", "");
    let output = fixture.mutate(&["--fn", "CarrierLaws.certified", "--mutators", "CarrierLaws/law-sensitive-swap"]);
    assert!(!output.status.success(), "{}", output_text(&output));
    let report = report(&output);
    assert_eq!(count(&report, "total"), 1, "assumed evidence must not remove the checked swap");
    assert_eq!(count(&report, "survived"), 1);
}

#[test]
fn named_proof_todo_is_not_finite_carrier_law_evidence() {
    let fixture = carrier_law_assumption_fixture("typed-law-named-todo", "pending-proof", "  proof pending-proof: Eq Low High\\n  proof pending-proof = by todo \\\"explicitly assumed, not verified\\\"");
    let output = fixture.mutate(&["--fn", "CarrierLaws.certified", "--mutators", "CarrierLaws/law-sensitive-swap"]);
    assert!(!output.status.success(), "{}", output_text(&output));
    let report = report(&output);
    assert_eq!(count(&report, "total"), 1, "resolved erased proof dependencies retain their assumed status");
    assert_eq!(count(&report, "survived"), 1);
}

#[test]
fn unrelated_proof_todo_does_not_suppress_finite_carrier_law() {
    let source = common::cinch_corpus::fill(&common::cinch_corpus::source("typed_mutation", "unrelated_proof_todo_does_not_suppress_finite_carrier_law"), &[("_n_CARRIER_DECLARATIONS", &(carrier_declarations_src()).to_string())]);
    let fixture = Fixture::new("typed-law-unrelated-todo", &source);
    let output = fixture.mutate(&["--fn", "CarrierLaws.certified", "--mutators", "CarrierLaws/law-sensitive-swap"]);
    assert!(output.status.success(), "{}", output_text(&output));
    assert_eq!(count(&report(&output), "total"), 0, "an unrelated assumed proof is not a blanket law ban");
}

#[test]
fn bounded_samples_of_an_unbounded_carrier_never_become_equivalence_evidence() {
    let fixture = Fixture::new("typed-law-unbounded", common::cinch_corpus::source("typed_mutation", "bounded_samples_of_an_unbounded_carrier_never_become_equivalence_evidence"));
    let result = fixture.mutate(&["--fn", "combine"]);
    assert!(!result.status.success(), "{}", output_text(&result));
    let document = report(&result);
    assert_eq!(count(&document, "survived"), 1);
    assert_eq!(count(&document, "equivalent"), 0);
}

#[test]
fn checked_finite_associativity_uses_the_actual_carrier() {
    let source = format!("{CARRIER_DECLARATIONS}\n{}", common::cinch_corpus::source("typed_mutation", "checked_finite_associativity_uses_the_actual_carrier"), CARRIER_DECLARATIONS = carrier_declarations_src());
    let fixture = Fixture::new("typed-law-association", &source);
    fixture.check().expect("complete finite associativity proof must justify this exact reassociation");
    let result = fixture.mutate(&["--fn", "combine"]);
    assert!(result.status.success(), "{}", output_text(&result));
    assert_eq!(count(&report(&result), "total"), 0);
}

#[test]
fn domain_perturb_finite_bridge_constructs_checked_nominal_siblings() {
    let fixture = Fixture::new("typed-domain-bridge", common::cinch_corpus::source("typed_mutation", "domain_perturb_finite_bridge_constructs_checked_nominal_siblings"));
    let result = fixture.mutate(&["--fn", "initial"]);
    assert!(!result.status.success(), "{}", output_text(&result));
    let document = report(&result);
    assert_eq!(count(&document, "total"), 1);
    assert_eq!(count(&document, "survived"), 1);
    assert_eq!(count(&document, "killed"), 0);
}

#[test]
fn invalid_scope_type_and_opaque_handles_are_reported_not_counted_killed() {
    for (tag, candidate, expected) in [
        ("local", "CLocal (core-type expression) 999999", "local"),
        ("opaque", "COpaque (core-type expression) 999999", "opaque"),
        ("type", "CBool False", "type"),
    ] {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("typed_mutation", "invalid_scope_type_and_opaque_handles_are_reported_not_counted_killed"), &[("candidate", &(candidate).to_string())]);
        let fixture = Fixture::new(&format!("typed-invalid-{tag}"), &source);
        let error = fixture.check().expect_err("an invalid plugin candidate cannot kill a test");
        assert!(error.to_lowercase().contains(expected), "{tag}: {error}");
        let result = fixture.mutate(&["--fn", "subject"]);
        assert!(!result.status.success(), "{tag}: {}", output_text(&result));
        let text = output_text(&result);
        assert!(!text.contains("\"killed\":1"), "invalid candidate was fabricated as killed: {text}");
        assert!(text.to_lowercase().contains(expected), "{tag}: {text}");
    }
}

#[test]
fn effectful_conditional_branch_and_condition_replacements_are_not_counted_killed() {
    for (tag, replacement) in [
        ("branch-swap", "CIf ty condition no yes"),
        ("effectful-condition", "CIf ty no yes no"),
    ] {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("typed_mutation", "effectful_conditional_branch_and_condition_replacements_are_not_counted_killed"), &[("replacement", &(replacement).to_string())]);
        let fixture = Fixture::new(&format!("typed-effectful-{tag}"), &source);
        let result = fixture.mutate(&["--fn", "ConditionalTarget.loop", "--mutators", "UnsafeConditional/unsafe"]);
        let text = output_text(&result);
        assert!(!result.status.success(), "{text}");
        assert!(text.contains("plugin cannot change evaluation of an effectful or opaque checked site")
            || text.contains("mutator changes strict effect evaluation"), "{text}");
        assert!(!text.contains("\"killed\":"), "unsupported effects must not produce a mutation score: {text}");
    }
}

#[test]
fn effectful_global_and_local_condition_calls_are_not_counted_killed() {
    for (tag, head) in [("global", "core-value probe"), ("local", "callback")] {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("typed_mutation", "effectful_global_and_local_condition_calls_are_not_counted_killed"), &[("head", &(head).to_string())]);
        let fixture = Fixture::new(&format!("typed-effectful-condition-call-{tag}"), &source);
        fixture.check().unwrap_or_else(|error| panic!("{tag} baseline must typecheck: {error}"));
        let result = fixture.mutate(&["--fn", "ConditionalCallTarget.subject", "--mutators", "UnsafeConditionalCall/unsafe"]);
        let text = output_text(&result);
        assert!(!result.status.success(), "{tag}: {text}");
        assert!(text.contains("plugin candidate introduces an effectful call into a pure checked site")
            || text.contains("plugin cannot change evaluation of an effectful or opaque checked site")
            || text.contains("mutator changes strict effect evaluation"), "{tag}: {text}");
        assert!(!text.contains("\"killed\":") && !text.contains("\"total\":"),
            "unsupported {tag} call must not produce a mutation score: {text}");
    }
}

#[test]
fn unknown_plugin_alias_and_string_law_references_are_rejected() {
    let unknown = Fixture::new("typed-unknown-plugin", common::cinch_corpus::source("typed_mutation", "unknown_plugin_alias_and_string_law_references_are_rejected"));
    let error = unknown.check().expect_err("normal identifier resolution must reject unknown plugin aliases");
    assert!(error.contains("not-a-plugin"), "{error}");
    let string_law = Fixture::new("typed-string-law", common::cinch_corpus::source("typed_mutation", "unknown_plugin_alias_and_string_law_references_are_rejected_2"));
    let error = string_law.check().expect_err("law references are typed identifiers, not source strings");
    assert!(error.contains("LawId") || error.contains("type"), "{error}");
}

#[test]
fn a_proved_law_with_a_familiar_name_is_not_an_axiom_for_another_equation() {
    let fake_law = common::cinch_corpus::source("typed_mutation", "a_proved_law_with_a_familiar_name_is_not_an_axiom_for_another_equation");
    let fixture = Fixture::with_commutative("typed-forged-law-shape", common::cinch_corpus::source("typed_mutation", "a_proved_law_with_a_familiar_name_is_not_an_axiom_for_another_equation_2"), fake_law);
    let result = fixture.mutate(&["--fn", "combine"]);
    assert!(!result.status.success(), "{}", output_text(&result));
    assert_eq!(count(&report(&result), "survived"), 1,
        "proving x <> y == x <> y must not justify swapping a noncommutative projection");
}

#[test]
fn typed_quotation_retains_checked_expression_without_executing_it() {
    let fixture = Fixture::new("typed-quote-not-evaluation", common::cinch_corpus::source("typed_mutation", "typed_quotation_retains_checked_expression_without_executing_it"));
    assert_eq!(fixture.run().expect("quotation must neither execute nor inherit its operand's Diverge effect"), 0);
}

#[test]
fn typed_quotation_rejects_nonclosed_operands_and_first_class_intrinsic_use() {
    for (tag, declaration) in [
        ("nonclosed", common::cinch_corpus::source("typed_mutation", "typed_quotation_rejects_nonclosed_operands_and_first_class_intrinsic_use")),
        ("partial", common::cinch_corpus::source("typed_mutation", "typed_quotation_rejects_nonclosed_operands_and_first_class_intrinsic_use_3")),
    ] {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("typed_mutation", "typed_quotation_rejects_nonclosed_operands_and_first_class_intrinsic_use_2"), &[("_n_declaration", &(declaration).to_string())]);
        let fixture = Fixture::new(&format!("typed-quote-{tag}"), &source);
        let error = fixture.check().expect_err("unsupported quotation must not become a runtime external or fabricated identity");
        assert!(error.contains("core-value") || error.to_lowercase().contains("closed"), "{tag}: {error}");
    }
}

#[test]
fn incomplete_finite_enumeration_is_not_complete_carrier_evidence() {
    let fixture = Fixture::new("typed-incomplete-finite", common::cinch_corpus::source("typed_mutation", "incomplete_finite_enumeration_is_not_complete_carrier_evidence"));
    let result = fixture.mutate(&["--fn", "subject", "--mutators", "swap-non-comm"]);
    assert!(!result.status.success(), "an omitted real constructor cannot certify universal commutativity\n{}", output_text(&result));
    if let Ok(document) = serde_json::from_slice::<Value>(&result.stdout) {
        assert_eq!(count(&document, "equivalent"), 0);
        assert_eq!(count(&document, "survived"), 1);
    } else {
        let text = output_text(&result);
        assert!(text.contains("breaks class law"), "unexpected failure output: {text}");
    }
}

#[test]
fn installed_seed_uses_real_embedded_default_plugins_outside_the_checkout() {
    let fixture = Fixture { directory: common::project("typed-installed-seed", &[("Main.cinch", common::cinch_corpus::source("typed_mutation", "installed_seed_uses_real_embedded_default_plugins_outside_the_checkout"))]) };
    let bin = fixture.directory.join("installed/bin");
    std::fs::create_dir_all(&bin).expect("create isolated toolchain bin");
    let compiler = bin.join("cinch");
    std::fs::copy(env!("CARGO_BIN_EXE_cinch"), &compiler).expect("install the actual freshly built seed binary");
    let empty_stdlib = fixture.directory.join("empty-stdlib");
    std::fs::create_dir(&empty_stdlib).expect("create source-free stdlib root");
    std::fs::write(empty_stdlib.join("package.toml"), "schema = 2\nname = \"test/empty\"\nversion = \"0.0.0\"\nprelude = \"none\"\nmodules = []\n")
        .expect("write real empty source-package manifest to disable checkout fallback");
    let result = Command::new(compiler).current_dir(&fixture.directory)
        .env("CINCH_STDLIB", empty_stdlib)
        .args(["mutate", "--verify", "--json", "--fn", "subject"])
        .arg(fixture.directory.join("Main.cinch")).output().expect("run installed actual seed");
    assert!(!result.status.success(), "the real default branch mutant must remain visible\n{}", output_text(&result));
    let document = report(&result);
    assert_eq!(count(&document, "total"), 3);
    assert_eq!(count(&document, "survived"), 3);
    assert_eq!(count(&document, "killed"), 0);
    assert_eq!(count(&document, "equivalent"), 0);
}

#[test]
fn a_law_helper_requiring_commutativity_is_not_universal_evidence() {
    let fixture = Fixture::new("typed-precondition-not-proof", common::cinch_corpus::source("typed_mutation", "a_law_helper_requiring_commutativity_is_not_universal_evidence"));
    let result = fixture.mutate(&["--fn", "subject", "--mutators", "swap-non-comm"]);
    assert!(!result.status.success(), "assuming commutativity at a helper call cannot prove this noncommutative operator\n{}", output_text(&result));
    if let Ok(document) = serde_json::from_slice::<Value>(&result.stdout) {
        assert_eq!(count(&document, "equivalent"), 0);
        assert_eq!(count(&document, "survived"), 1);
    } else {
        let text = output_text(&result);
        assert!(text.contains("breaks class law"), "unexpected failure output: {text}");
    }
}

#[test]
fn reflection_authority_is_not_a_foreign_marker_or_public_symbol_constructor() {
    for (tag, declaration) in [
        ("foreign-marker", common::cinch_corpus::source("typed_mutation", "reflection_authority_is_not_a_foreign_marker_or_public_symbol_constructor")),
        ("private-symbol", "forged: CoreSymbol\nforged = MkCoreSymbol \"Data.Machine.wrapping-add-u8\""),
    ] {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("typed_mutation", "reflection_authority_is_not_a_foreign_marker_or_public_symbol_constructor_2"), &[("_n_declaration", &(declaration).to_string())]);
        let fixture = Fixture::new(&format!("typed-authority-{tag}"), &source);
        let error = fixture.check().expect_err("defining authority must come from the checked canonical module, never marker strings or inaccessible constructors");
        assert!(error.contains("quote") || error.contains("foreign") || error.contains("intrinsic") || error.contains("MkCoreSymbol"), "{tag}: {error}");
    }
}

#[test]
fn native_generated_unbounded_law_counterexample_fails_baseline_not_as_a_kill() {
    let fixture = Fixture::new("typed-generated-law-counterexample", common::cinch_corpus::source("typed_mutation", "native_generated_unbounded_law_counterexample_fails_baseline_not_as_a_kill"));
    let error = fixture.check().expect_err("the real native Sample/prop-check path must find the false unbounded law");
    assert!(error.contains("native generated counterexample"), "must report the actual generated law failure, not pretend samples proved it or skip native evaluation: {error}");
    let result = fixture.mutate(&["--fn", "subject"]);
    assert!(!result.status.success(), "{}", output_text(&result));
    let text = output_text(&result);
    assert!(text.contains("native generated counterexample"), "{text}");
    if let Ok(document) = serde_json::from_slice::<Value>(&result.stdout) {
        assert_eq!(document["killed"].as_u64().unwrap_or(0), 0, "an already false baseline law is never a killed mutant");
        assert_eq!(document["equivalent"].as_u64().unwrap_or(0), 0);
    }
}

#[test]
fn native_default_plugins_do_not_return_illtyped_heterogeneous_call_candidates() {
    let fixture = Fixture::new("typed-default-argument-types", common::cinch_corpus::source("typed_mutation", "native_default_plugins_do_not_return_illtyped_heterogeneous_call_candidates"));
    let result = fixture.mutate(&["--fn", "subject"]);
    let document = report(&result);
    assert!(count(&document, "total") > 0, "the valid duplicate-application candidate must still be generated");
    assert_eq!(count(&document, "killed"), 0, "returning an illtyped candidate is not a kill");
    assert_eq!(count(&document, "timed_out"), 0);
    assert_eq!(count(&document, "total"), count(&document, "survived") + count(&document, "equivalent"), "the native default set must not emit an invalid Int/Bool operand swap");
}
