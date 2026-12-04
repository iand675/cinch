//! Ordinary proposition-valued applications retain actual scoped Core evidence.
mod common;
use common::source_frontend::check_sources;

const ORDINARY_IDENTITY: &str = r#"module Main where
  identity :: (value :: Nat) -> Eq value value
  identity value = refl
  type ReflexiveValue = refine (value :: Nat) with Eq value value
  make :: Nat -> ReflexiveValue
  make value = ReflexiveValue value (identity value)
  main :: Int
  main = if unrefine (make 9) == 9 then 42 else 0
"#;

#[test]
fn ordinary_proposition_application_uses_its_actual_source_body() {
    check_sources(ORDINARY_IDENTITY, "erased-ordinary-identity").unwrap();
}

#[test]
fn ordinary_proposition_application_inside_combinator_keeps_checked_context() {
    let source = ORDINARY_IDENTITY.replace("(identity value)", "(sym (identity value))");
    check_sources(&source, "erased-ordinary-nested-identity").unwrap();
}

#[test]
fn ordinary_proposition_application_cannot_retarget_its_value() {
    let source = ORDINARY_IDENTITY.replace("(identity value)", "(identity (value + 1))");
    let error = check_sources(&source, "erased-ordinary-retarget").unwrap_err();
    assert!(error.contains("mismatch") || error.contains("obligation") || error.contains("refinement"),
        "retargeting must reach ordinary dependent evidence checking: {error}");
}

#[test]
fn ordinary_proposition_signature_does_not_replace_a_missing_definition() {
    let source = ORDINARY_IDENTITY.replace("  identity value = refl\n", "");
    let error = check_sources(&source, "erased-ordinary-header-only").unwrap_err();
    assert!(error.contains("body") || error.contains("definition") || error.contains("defining equation") || error.contains("defined") || error.contains("scope"),
        "a signature is not executable proof authority: {error}");
}

#[test]
fn ordinary_proposition_application_cannot_discard_a_strict_looping_argument() {
    let source = ORDINARY_IDENTITY
        .replace("  identity :: (value :: Nat)", "  identity :: (ignored :: Bool) -> (value :: Nat)")
        .replace("  identity value = refl", "  identity ignored value = refl")
        .replace("  type ReflexiveValue", "  loop :: Bool -> Bool\n  loop flag = loop flag\n  type ReflexiveValue")
        .replace("(identity value)", "(identity (loop True) value)");
    let error = check_sources(&source, "erased-ordinary-strict-loop").unwrap_err();
    assert!(!error.contains("portable native body"),
        "an export failure is not strict proof-argument termination evidence: {error}");
    assert!(error.contains("total") || error.contains("terminat") || error.contains("recurs") || error.contains("cycle"),
        "the ignored argument must fail actual strict erasure totality: {error}");
}

fn rejects_strict_execution(source: &str, name: &str) {
    let error = check_sources(source, name).unwrap_err();
    assert!(!error.contains("portable native body"),
        "an export failure is not strict execution evidence: {error}");
    assert!(error.contains("total") || error.contains("terminat") || error.contains("recurs") || error.contains("cycle"),
        "the actual expression must fail strict erasure totality: {error}");
}

#[test]
fn ordinary_proposition_may_ignore_an_uninvoked_looping_function_value() {
    let source = ORDINARY_IDENTITY
        .replace("  identity :: (value :: Nat)", "  identity :: (ignored :: (Bool -> Bool)) -> (value :: Nat)")
        .replace("  identity value = refl", "  identity ignored value = refl")
        .replace("  type ReflexiveValue", "  loop :: Bool -> Bool\n  loop flag = loop flag\n  type ReflexiveValue")
        .replace("(identity value)", "(identity loop value)");
    check_sources(&source, "erased-ordinary-function-value").unwrap();
}

#[test]
fn ordinary_proposition_does_not_audit_an_unrelated_runtime_loop() {
    let source = ORDINARY_IDENTITY
        .replace("  type ReflexiveValue", "  loop :: Bool -> Bool\n  loop flag = loop flag\n  type ReflexiveValue");
    check_sources(&source, "erased-ordinary-unrelated-loop").unwrap();
}

#[test]
fn ordinary_proposition_witness_cannot_skip_an_unused_let_rhs() {
    let source = ORDINARY_IDENTITY
        .replace("  type ReflexiveValue", "  loop :: Bool -> Bool\n  loop flag = loop flag\n  type ReflexiveValue")
        .replace("(identity value)", "(let ignored = loop True in identity value)");
    rejects_strict_execution(&source, "erased-ordinary-unused-let");
}

#[test]
fn ordinary_proposition_checks_the_actual_callee_body_not_only_its_arguments() {
    let source = ORDINARY_IDENTITY
        .replace("  identity value = refl", "  identity value = let ignored = loop True in refl")
        .replace("  type ReflexiveValue", "  loop :: Bool -> Bool\n  loop flag = loop flag\n  type ReflexiveValue");
    rejects_strict_execution(&source, "erased-ordinary-callee-body");
}

#[test]
fn ordinary_proposition_forces_a_zero_pattern_function_prefix() {
    let source = ORDINARY_IDENTITY
        .replace("  identity :: (value :: Nat)", "  identity :: (ignored :: Bool) -> (value :: Nat)")
        .replace("  identity value = refl", "  identity ignored value = refl")
        .replace("  type ReflexiveValue", "  loop :: Bool -> Bool\n  loop flag = loop flag\n  prefix :: Bool -> Bool\n  prefix = let ignored = loop True in loop\n  type ReflexiveValue")
        .replace("(identity value)", "(identity (prefix True) value)");
    rejects_strict_execution(&source, "erased-ordinary-function-prefix");
}

#[test]
fn ordinary_proposition_constructor_value_needs_no_runtime_observation() {
    let source = ORDINARY_IDENTITY
        .replace("  identity :: (value :: Nat)", "  identity :: (ignored :: List Bytes) -> (value :: Nat)")
        .replace("  identity value = refl", "  identity ignored value = refl")
        .replace("(identity value)", "(identity Nil value)");
    check_sources(&source, "erased-ordinary-constructor-value").unwrap();
}

#[test]
fn ordinary_proposition_constructor_fields_are_still_strict() {
    let source = ORDINARY_IDENTITY
        .replace("  identity :: (value :: Nat)", "  identity :: (ignored :: Option Bool) -> (value :: Nat)")
        .replace("  identity value = refl", "  identity ignored value = refl")
        .replace("  type ReflexiveValue", "  loop :: Bool -> Bool\n  loop flag = loop flag\n  type ReflexiveValue")
        .replace("(identity value)", "(identity (Some (loop True)) value)");
    rejects_strict_execution(&source, "erased-ordinary-constructor-field");
}
