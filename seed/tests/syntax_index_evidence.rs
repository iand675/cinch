//! Index applications retain their complete checked evidence telescope.
mod common;
use common::source_frontend::{check_sources, run_source};

fn source(constraint: &str, captured: bool) -> String {
    let body = "case (tag :: Tagged (measure payload)) of { Tag value -> value }";
    let body = if captured {
        format!("wrap!(({body}))")
    } else {
        body.into()
    };
    common::cinch_corpus::fill(&common::cinch_corpus::source("syntax_index_evidence", "source"), &[("constraint", &(constraint).to_string()), ("body", &(body).to_string())])
}

#[test]
fn captured_index_applications_accept_available_dictionary_evidence() {
    for captured in [false, true] {
        assert_eq!(
            run_source(&source("eq: Eq a", captured)).unwrap(),
            42
        );
    }
}

#[test]
fn captured_index_applications_use_an_explicit_lexical_dictionary() {
    for captured in [false, true] {
        let program = source("eq: Eq a", captured).replace(
            common::cinch_corpus::source("syntax_index_evidence", "captured_index_applications_use_an_explicit_lexical_dictionary"),
            common::cinch_corpus::source("syntax_index_evidence", "captured_index_applications_use_an_explicit_lexical_dictionary_2"),
        );
        assert_eq!(run_source(&program).unwrap(), 42);
    }
}

#[test]
fn index_applications_require_their_dictionary_even_outside_macros() {
    for captured in [false, true] {
        let program = source("eq: Eq a", captured)
            .replace(
                common::cinch_corpus::source("syntax_index_evidence", "index_applications_require_their_dictionary_even_outside_macros"),
                common::cinch_corpus::source("syntax_index_evidence", "index_applications_require_their_dictionary_even_outside_macros_2"),
            )
            .replace("(payload :: Int)", "(payload :: Token)")
            .replace("main = use 7", "main = use (Token 7)");
        let error = check_sources(&program, "missing-index-dictionary.cinch")
            .err()
            .expect("type-level application must check its dictionary requirements")
            .to_string();
        assert!(error.contains("Eq") && error.contains("Token"), "{error}");
    }
}

#[test]
fn captured_index_applications_discharge_true_proof_obligations() {
    for captured in [false, true] {
        assert_eq!(
            run_source(&source("0 == 0", captured)).unwrap(),
            42
        );
    }
}

#[test]
fn index_applications_cannot_discard_false_proof_obligations() {
    for captured in [false, true] {
        let error = check_sources(&source("0 == 1", captured), "false-index-obligation.cinch")
            .err()
            .expect("an index application cannot erase its function's false obligation")
            .to_string();
        assert!(error.contains("0") && error.contains("1"), "{error}");
    }
}

#[test]
fn captured_index_applications_retain_the_selected_lexical_dictionary() {
    let program = lexical_dictionary_source();
    for provider in ["Forty", "FortyOne"] {
        let source = program.replace(
            "measureDict = Forty)",
            &format!("measureDict = {provider})"),
        );
        assert_eq!(
            run_source(&source).unwrap(),
            42
        );
    }
    let substituted = program.replace(
        "use payload tag = wrap!",
        "use payload tag = with (measureDict = FortyOne) in wrap!",
    );
    let error = check_sources(&substituted, "different-index-dictionary.cinch")
        .err()
        .expect("the index computed with a different dictionary is not the parameter's index")
        .to_string();
    assert!(
        error.contains("index") || error.contains("dictionary"),
        "{error}"
    );
}

fn lexical_dictionary_source() -> &'static str {
    common::cinch_corpus::source("syntax_index_evidence", "lexical_dictionary_source")
}

#[test]
fn captured_index_keeps_its_source_provider_under_a_generated_provider() {
    let source = lexical_dictionary_source().replace(
        "macro wrap arg = Syntax.capture arg",
        "macro wrap arg = let captured = Syntax.capture arg in [| with (measureDict = FortyOne) in $(captured) |]",
    );
    assert_eq!(run_source(&source).unwrap(), 42);
}

#[test]
fn copied_generic_functions_retain_their_inner_dictionary_scope() {
    let source = lexical_dictionary_source().replace(
        common::cinch_corpus::source("syntax_index_evidence", "copied_generic_functions_retain_their_inner_dictionary_scope_2"),
        common::cinch_corpus::source("syntax_index_evidence", "copied_generic_functions_retain_their_inner_dictionary_scope"),
    );
    assert_eq!(run_source(&source).unwrap(), 84);
}

#[test]
fn declaration_evidence_can_select_a_later_user_instance() {
    let program = lexical_dictionary_source()
        .replace("  named instance Forty: IndexedMeasure Int\n    readMeasure value = 40\n", "")
        .replace(common::cinch_corpus::source("syntax_index_evidence", "declaration_evidence_can_select_a_later_user_instance"), "use:")
        .replace("main = with (measureDict = Forty) in", "main =");
    let program = format!("{program}\n  implicit instance Forty :: IndexedMeasure Int where\n    readMeasure value = 40\n");
    assert_eq!(run_source(&program).unwrap(), 42);
}

#[test]
fn declaration_evidence_does_not_discard_proof_obligations() {
    for captured in [false, true] {
        let error = check_sources(&source("eq: Eq a, 0 == 1", captured), "false-later-evidence.cinch")
            .err().expect("the strict declaration pass must check the false obligation").to_string();
        assert!(error.contains("0") && error.contains("1"), "{error}");
    }
}

#[test]
fn declaration_evidence_selects_the_later_refinement_specific_instance() {
    let program = common::cinch_corpus::source("syntax_index_evidence", "declaration_evidence_selects_the_later_refinement_specific_instance");
    // Numeric comparison refinements are carrier facts, so unconstrained
    // generic calls use Nat's instance. Semantic points retain their own.
    assert_eq!(run_source(program).unwrap(), 0);
    let semantic = program.replace("n < 10", "NonZero n").replace("((7 :: Nat) < 10)", "(NonZero (7 :: Nat))");
    assert_eq!(run_source(&semantic).unwrap(), 42);
    let base_only = semantic.replace("  instance Specific: Count Small where\\n    readCount value = 41\\n", "");
    assert_eq!(run_source(&base_only).unwrap(), 0);
}

#[test]
fn declaration_evidence_is_shared_consistently_across_dependent_headers() {
    let program = common::cinch_corpus::source("syntax_index_evidence", "declaration_evidence_is_shared_consistently_across_dependent_headers");
    assert_eq!(run_source(program).unwrap(), 42);
}

#[test]
fn declaration_evidence_cannot_turn_recursive_instances_into_proofs() {
    for captured in [false, true] {
        let program = source("requires: Recursive a", captured).replace(
            common::cinch_corpus::source("syntax_index_evidence", "declaration_evidence_cannot_turn_recursive_instances_into_proofs"),
            common::cinch_corpus::source("syntax_index_evidence", "declaration_evidence_cannot_turn_recursive_instances_into_proofs_2"),
        );
        let error = check_sources(&program, "recursive-declaration-evidence.cinch")
            .err().expect("recursive instance requirements must not become provisional evidence").to_string();
        assert!(error.contains("recursive instance") || error.contains("dictionary resolution too deep"), "{error}");
        let nonrecursive = program.replace("(again: Recursive a) => ", "");
        assert_eq!(run_source(&nonrecursive).unwrap(), 42);
    }
}

#[test]
fn declaration_evidence_can_determine_a_type_from_multiple_constraints() {
    let program = common::cinch_corpus::source("syntax_index_evidence", "declaration_evidence_can_determine_a_type_from_multiple_constraints");
    assert_eq!(run_source(program).unwrap(), 42);
    let missing = program.replace("  instance One: OnlyInt Int where\\n    witness = ()\\n", "");
    let error = check_sources(&missing, "missing-specific-evidence.cinch")
        .err().expect("unresolved constraints must not choose a provisional type").to_string();
    assert!(error.contains("OnlyInt"), "{error}");
}
