//! End-to-end tests for effects, capabilities and sequencing (P6):
//! handlers (`handle ... with Eff`, operation clauses, one-shot resumptions),
//! runtime capabilities (`(io: Runtime r) =>`, `with` supplies, `@{...}`)
//! and `do` notation over the direct, `Result` and `Option` providers.

mod common;

use common::source_frontend::{check_sources, run_source};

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

#[test]
fn symbolic_effect_labels_check_their_region_without_declaring_operations() {
    let source = common::cinch_corpus::source("effects", "symbolic_effect_labels_check_their_region_without_declaring_operations");
    check_sources(source, "symbolic-region.cinch").unwrap();
    for (label, source) in [
        ("non-region", source.replace("forall r.", "forall (r:Type).")),
        ("unresolved owner", source.replace("Observe r", "Missing/Observe r")),
    ] {
        assert!(check_sources(&source, "invalid-symbolic-region.cinch").is_err(), "{label}");
    }
}

// ---------------------------------------------------------------- handlers

#[test]
fn handled_operation_returns_through_its_clause() {
    // The clause resumes the continuation once: `k 5` runs the rest of the
    // handled computation (`+ 10`) and the return clause (`* 2`), and the
    // clause's own value is the result of the `handle`.
    expect_ok(
        "handle-resume",
        common::cinch_corpus::source("effects", "handled_operation_returns_through_its_clause"),
        30,
    );
    // A clause that never resumes simply returns its value: the rest of
    // the handled computation never runs.
    expect_ok(
        "handle-drop",
        common::cinch_corpus::source("effects", "handled_operation_returns_through_its_clause_2"),
        7,
    );
    // A clause may ignore its resumption binder entirely.
    expect_ok(
        "handle-return-only",
        common::cinch_corpus::source("effects", "handled_operation_returns_through_its_clause_3"),
        15,
    );
}

#[test]
fn unhandled_operation_is_rejected_at_check_time() {
    // An unhandled operation surfaces its label honestly, so a pure
    // definition cannot hide it (decision D23: the check-time rejection is
    // the rule; the elaboration falls back to the fault path as defense in
    // depth for library code that never runs).
    expect_err(
        "unhandled-main",
        common::cinch_corpus::source("effects", "unhandled_operation_is_rejected_at_check_time"),
        "must be pure",
    );
    expect_err(
        "unhidden-effect",
        common::cinch_corpus::source("effects", "unhandled_operation_is_rejected_at_check_time_2"),
        common::cinch_corpus::source("effects", "unhandled_operation_is_rejected_at_check_time_5"),
    );
    // Tail-resumptive handlers dispatch across calls via evidence passing.
    expect_ok(
        "handled-through-call-tail",
        common::cinch_corpus::source("effects", "unhandled_operation_is_rejected_at_check_time_3"),
        1,
    );
    // A non-tail-resumptive handler reaching the label through a call now
    // captures the continuation across the call via cooperative yield bubbling.
    expect_ok(
        "handled-through-call-nontail",
        common::cinch_corpus::source("effects", "unhandled_operation_is_rejected_at_check_time_4"),
        2,
    );
}

#[test]
fn handler_effect_typing_shows_introduced_effects() {
    // The effects a clause body performs appear in the handler's type and
    // in the `handle` expression's performed row (core specification
    // section 6: handling an effect does not establish totality). Divergence
    // is a totality property rather than a handleable effect, so the clause
    // reaches for a second algebraic effect to be visible in the row.
    expect_err(
        "effectful-clause",
        common::cinch_corpus::source("effects", "handler_effect_typing_shows_introduced_effects"),
        common::cinch_corpus::source("effects", "handler_effect_typing_shows_introduced_effects_3"),
    );
    // The clause's effect reaches the entry point too when nothing hides it.
    expect_err(
        "effectful-clause-at-main",
        common::cinch_corpus::source("effects", "handler_effect_typing_shows_introduced_effects_2"),
        "must be pure",
    );
}

#[test]
fn one_shot_resumption_rejects_a_second_resume() {
    // The resumption is one-shot: a second `resume` is a usage error even
    // when the continuation captures nothing linear (design section 3).
    expect_err(
        "two-resumes",
        common::cinch_corpus::source("effects", "one_shot_resumption_rejects_a_second_resume"),
        "must be used at most once",
    );
}

#[test]
fn resumption_not_duplicating_a_linear_capture_is_rejected() {
    // The continuation of `poke` consumes the `%1` parameter `lin`, so the
    // resumption must run exactly once: resuming twice would duplicate the
    // linear capture, and the usage checker rejects the second resume.
    expect_err(
        "resume-duplicates-linear",
        common::cinch_corpus::source("effects", "resumption_not_duplicating_a_linear_capture_is_rejected"),
        "must be used exactly once",
    );
    // Dropping the resumption would drop the linear capture: also
    // rejected.
    expect_err(
        "resume-drops-linear",
        common::cinch_corpus::source("effects", "resumption_not_duplicating_a_linear_capture_is_rejected_2"),
        "must be used exactly once",
    );
    // Resuming exactly once consumes the capture exactly once: accepted,
    // and the capture is consumed on the resumed path.
    expect_ok(
        "resume-once-linear",
        common::cinch_corpus::source("effects", "resumption_not_duplicating_a_linear_capture_is_rejected_3"),
        6,
    );
}

#[test]
fn a_case_resumes_exactly_once_on_every_returning_branch() {
    let alternatives = (0..32).map(|i| format!("{i} -> k {i}")).collect::<Vec<_>>().join("; ");
    let source = common::cinch_corpus::fill(&common::cinch_corpus::source("effects", "a_case_resumes_exactly_once_on_every_returning_branch"), &[("alternatives", &(alternatives).to_string())]);
    expect_ok("resume-case", &source, 6);
    expect_err("resume-case-drops", &source.replace("_ -> k 1", "_ -> 99"), "must be used exactly once");
}

// ---------------------------------------------------------------- capabilities

#[test]
fn with_supplies_a_capability() {
    expect_ok(
        "with-supply",
        common::cinch_corpus::source("effects", "with_supplies_a_capability"),
        7,
    );
    // The capability binder is a term-level value too.
    expect_ok(
        "with-supply-forward",
        common::cinch_corpus::source("effects", "with_supplies_a_capability_2"),
        7,
    );
}

#[test]
fn with_rejects_a_wrong_type_supply() {
    expect_err(
        "with-int-supply",
        common::cinch_corpus::source("effects", "with_rejects_a_wrong_type_supply"),
        "must have type `Runtime r`",
    );
}

#[test]
fn explicit_capability_supplies_apply_at_the_call() {
    expect_ok(
        "explicit-supply",
        common::cinch_corpus::source("effects", "explicit_capability_supplies_apply_at_the_call"),
        7,
    );
    expect_err(
        "explicit-supply-unknown-name",
        common::cinch_corpus::source("effects", "explicit_capability_supplies_apply_at_the_call_2"),
        "no type or capability parameter",
    );
    expect_err(
        "explicit-supply-wrong-type",
        common::cinch_corpus::source("effects", "explicit_capability_supplies_apply_at_the_call_3"),
        common::cinch_corpus::source("effects", "explicit_capability_supplies_apply_at_the_call_4"),
    );
}

#[test]
fn capability_scoping_is_lexical() {
    // An inner `with` shadows the outer provider.
    expect_ok(
        "with-shadows",
        common::cinch_corpus::source("effects", "capability_scoping_is_lexical"),
        7,
    );
    // With no provider in scope, a capability want is rejected.
    expect_err(
        "no-capability",
        common::cinch_corpus::source("effects", "capability_scoping_is_lexical_2"),
        "capability in scope",
    );
    // A capability name does not exist outside its `with` scope.
    expect_err(
        "capability-out-of-scope",
        common::cinch_corpus::source("effects", "capability_scoping_is_lexical_3"),
        "unknown name io",
    );
}

// ---------------------------------------------------------------- do notation

#[test]
fn do_blocks_sequence_through_the_direct_provider() {
    expect_ok(
        "do-direct",
        common::cinch_corpus::source("effects", "do_blocks_sequence_through_the_direct_provider"),
        7,
    );
    // A `let` statement binds a pure value strictly in either
    // interpretation.
    expect_ok(
        "do-let",
        common::cinch_corpus::source("effects", "do_blocks_sequence_through_the_direct_provider_2"),
        3,
    );
    expect_err(
        "do-let-impure",
        common::cinch_corpus::source("effects", "do_blocks_sequence_through_the_direct_provider_3"),
        "must be pure",
    );
    // Refutable bindings need a typed failure operation; the bootstrap
    // providers do not supply one (decision D25).
    expect_err(
        "do-refutable",
        common::cinch_corpus::source("effects", "do_blocks_sequence_through_the_direct_provider_4"),
        "failure operation",
    );
}

#[test]
fn do_let_binds_a_whole_local_block_group() {
    // The surface EBNF `do_statement = "let", local_block`: one `let`
    // statement binds a whole group (the binding-group form of the
    // surface grammar local amendments section 9), and later members see
    // earlier ones as if the group were nested single `let`s.
    expect_ok(
        "do-let-group",
        common::cinch_corpus::source("effects", "do_let_binds_a_whole_local_block_group"),
        7,
    );
    // The explicit-brace local block takes the whole local grammar: a
    // signature, a local function equation, and a value bound from them.
    expect_ok(
        "do-let-group-grammar",
        common::cinch_corpus::source("effects", "do_let_binds_a_whole_local_block_group_2"),
        41,
    );
    // A `~` memo binding is a group member too; its body is deferred to
    // `demand` (laziness and reclamation specification section 5).
    expect_ok(
        "do-let-group-memo",
        common::cinch_corpus::source("effects", "do_let_binds_a_whole_local_block_group_3"),
        41,
    );
    // One group never binds the same name twice: a second binding is a
    // mistake, not a shadow of the first.
    expect_err(
        "do-let-group-duplicate",
        common::cinch_corpus::source("effects", "do_let_binds_a_whole_local_block_group_4"),
        "duplicate binding `x` in the `let` group",
    );
    // Every strict member keeps the pure discipline: a `let` statement
    // does not sequence effects in either interpretation.
    expect_err(
        "do-let-group-impure",
        common::cinch_corpus::source("effects", "do_let_binds_a_whole_local_block_group_5"),
        "must be pure",
    );
    // Under a tail-resumptive evidence-passing handler, local functions in `do`
    // run directly; under a non-tail CPS handler only simple value bindings
    // sequence (decision D24).
    expect_ok(
        "do-let-group-handled-tail",
        common::cinch_corpus::source("effects", "do_let_binds_a_whole_local_block_group_6"),
        6,
    );
    expect_ok(
        "do-let-group-handled",
        common::cinch_corpus::source("effects", "do_let_binds_a_whole_local_block_group_7"),
        7,
    );
}

#[test]
fn do_blocks_short_circuit_through_the_result_provider() {
    expect_ok(
        "do-result",
        common::cinch_corpus::source("effects", "do_blocks_short_circuit_through_the_result_provider"),
        45,
    );
    // Two active sequencing providers in one selection scope are
    // ambiguous.
    expect_err(
        "do-two-providers",
        common::cinch_corpus::source("effects", "do_blocks_short_circuit_through_the_result_provider_2"),
        "two active sequencing providers",
    );
}

#[test]
fn do_blocks_short_circuit_through_the_option_provider() {
    expect_ok(
        "do-option",
        common::cinch_corpus::source("effects", "do_blocks_short_circuit_through_the_option_provider"),
        5,
    );
}

#[test]
fn do_keeps_effect_honesty() {
    // A `do` block sequences values; the desugared binds do not hide the
    // statements' effects.
    expect_err(
        "do-hides-nothing",
        common::cinch_corpus::source("effects", "do_keeps_effect_honesty"),
        "must be pure",
    );
    // ... and a declared row still checks against the body.
    expect_err(
        "do-effect-row",
        common::cinch_corpus::source("effects", "do_keeps_effect_honesty_2"),
        common::cinch_corpus::source("effects", "do_keeps_effect_honesty_5"),
    );
    // An honest row is accepted end to end through `do` under a handler
    // that dispatches the operation from the handled computation itself.
    expect_ok(
        "do-effect-row-ok",
        common::cinch_corpus::source("effects", "do_keeps_effect_honesty_3"),
        5,
    );
    // A definition declaring the row keeps it: the program checks.
    expect_ok(
        "do-effect-row-declared",
        common::cinch_corpus::source("effects", "do_keeps_effect_honesty_4"),
        0,
    );
}

#[test]
fn duplicate_handler_operation_clauses_are_rejected() {
    // A duplicate previously vanished behind the first matching clause,
    // even when its body was ill-typed. Check both inline dispatch and a
    // first-class handler value so neither elaboration path drops it.
    for handled in [
        "handle poke with Poke\n  return x -> x\n  poke resume k -> k 1\n  poke resume k -> ()",
        "let { h = handler Poke\n    return x -> x\n    poke resume k -> k 1\n    poke resume k -> () } in handle poke with h",
    ] {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("effects", "duplicate_handler_operation_clauses_are_rejected"), &[("_n_handled", &(handled).to_string())]);
        expect_err("duplicate operation clause", &source, "duplicate handler clause for operation poke");
    }
}

#[test]
fn handler_operation_type_parameters_are_universal_and_scoped() {
    expect_err(
        "handler cannot specialize polymorphic result",
        common::cinch_corpus::source("effects", "handler_operation_type_parameters_are_universal_and_scoped"),
        common::cinch_corpus::source("effects", "handler_operation_type_parameters_are_universal_and_scoped_4"),
    );
    expect_err(
        "handler-local type cannot escape through the answer",
        common::cinch_corpus::source("effects", "handler_operation_type_parameters_are_universal_and_scoped_2"),
        "operation-local type parameter escapes",
    );
    expect_ok(
        "polymorphic failure may abort at either result type",
        common::cinch_corpus::source("effects", "handler_operation_type_parameters_are_universal_and_scoped_3"),
        7,
    );
}

/// Explicit kind annotations retain row identity and refuse conflicting region/value uses.
#[test]
fn row_parameter_annotations_and_names_preserve_their_kind() {
    for scheme in [
        "forall e. ( [..e] Unit) -> [..e] Unit",
        "forall (e:Row). ( [..e] Unit) -> [..e] Unit",
        "forall (unused:Row). Unit -> Unit",
    ] {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("effects", "row_parameter_annotations_and_names_preserve_their_kind"), &[("_n_scheme", &(scheme).to_string())]);
        check_sources(&source, "row-kind.cinch").unwrap_or_else(|e| panic!("{scheme}: {e}"));
    }
    for scheme in [
        "forall (e:Type). ( [..e] Unit) -> [..e] Unit",
        "forall (e:Nat). ( [..e] Unit) -> [..e] Unit",
        "forall (e:Region). ( [..e] Unit) -> [..e] Unit",
        "forall e. e -> ( [..e] Unit) -> [..e] Unit",
        "forall (e:Row). e -> e",
        "forall e. Runtime e -> ( [..e] Unit) -> [..e] Unit",
    ] {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("effects", "row_parameter_annotations_and_names_preserve_their_kind_2"), &[("_n_scheme", &(scheme).to_string())]);
        let error=check_sources(&source,"row-kind.cinch").expect_err(scheme).to_string();
        let expected = "incompatible kind or non-row use";
        assert!(error.contains(expected), "{scheme}: {error}");
    }
}

#[test]
fn operation_values_are_pure_and_preserve_handler_boundaries() {
    expect_ok("operation value passed without performing its effect", common::cinch_corpus::source("effects", "operation_values_are_pure_and_preserve_handler_boundaries"), 43);
    expect_ok("operation alias construction before a handler stays pure", common::cinch_corpus::source("effects", "operation_values_are_pure_and_preserve_handler_boundaries_2"), 44);
    // Tail-resumptive handlers dispatch operation values across calls via
    // evidence passing; non-tail handlers still enforce the local boundary.
    expect_ok("first class call dispatches under tail-resumptive evidence handler", common::cinch_corpus::source("effects", "operation_values_are_pure_and_preserve_handler_boundaries_3"), 43);
    expect_ok("operation alias call dispatches under tail-resumptive evidence handler", common::cinch_corpus::source("effects", "operation_values_are_pure_and_preserve_handler_boundaries_4"), 43);
    expect_ok("first class call under non-tail handler dispatches via evidence passing", common::cinch_corpus::source("effects", "operation_values_are_pure_and_preserve_handler_boundaries_5"), 44);
    expect_err("operation value cannot erase effect", common::cinch_corpus::source("effects", "operation_values_are_pure_and_preserve_handler_boundaries_6"), common::cinch_corpus::source("effects", "operation_values_are_pure_and_preserve_handler_boundaries_7"));
}
