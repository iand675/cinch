//! Explicit region quantifiers keep pure factories in the runtime-identity namespace.
mod common;

/// A pure constructor factory still stores callbacks tied to the captured cell owner.
fn actions_src() -> &'static str {
    common::cinch_corpus::source("explicit_region_quantifiers", "actions")
}

/// Copy actual source dependencies without replacing the embedded base family.
fn project(main: &str) -> std::path::PathBuf {
    common::project("explicit_region_quantifiers", &[
        ("data/mutable/var.cinch", include_str!("../prelude/data/mutable/var.cinch")),
        ("Actions.cinch", actions_src()),
        ("Main.cinch", main),
    ])
}

/// Pure and nested factories preserve real mutable-cell observations at runtime.
#[test]
fn pure_factories_and_nested_region_quantifiers_execute() {
    let dir = project(common::cinch_corpus::source("explicit_region_quantifiers", "pure_factories_and_nested_region_quantifiers_execute"));
    assert_eq!(common::run(&dir, "Main.cinch"), 0);
    common::cleanup(&dir);
}

/// Refusals must come from the intended consumer after its dependencies check.
fn reject(declarations: &str) {
    let source = format!("-- | Refuse conflicting region uses.\n  import Actions\n{declarations}\n  -- | A valid entrypoint keeps the refusal local to the conflicting declaration.\n  main: Int\n  main = 0\n");
    let dir = project(&source);
    let error = common::check(&dir, "Main.cinch").expect_err("region constraints must remain enforced");
    assert!(error.contains("Main.cinch"), "dependency failed before intended refusal: {error}");
    assert!(error.contains("region") || error.contains("Region"), "{error}");
    common::cleanup(&dir);
}

/// Distinct explicitly quantified identities cannot be exchanged by a pure function.
#[test]
fn explicit_regions_cannot_be_relabelled() {
    reject("  -- | This declaration intentionally conflicts with the runtime identity kind.\n  bad: forall (r: Region) (s: Region). Work r -> Work s\n  bad value = value");
}

/// A runtime identity is not a mathematical index value.
#[test]
fn explicit_regions_cannot_be_numeric_indices() {
    reject("  -- | An indexed family accepts mathematical naturals.\n  data Indexed (n: Nat)\n    -- | The only test index is zero.\n    | Item: Indexed 0\n  -- | A runtime identity cannot supply a natural index.\n  bad: forall (r: Region). Indexed r -> Int\n  bad value = 0");
}

/// Explicit row and region namespaces must remain disjoint.
#[test]
fn explicit_regions_cannot_be_row_tails() {
    reject("  -- | This declaration intentionally conflicts with the runtime identity kind.\n  bad: forall (r: Region). ( [..r] Int) -> Int\n  bad callback = 0");
}

/// Nested region annotations cannot disguise a numeric index.
#[test]
fn nested_explicit_regions_cannot_be_numeric_indices() {
    reject("  -- | An indexed family accepts mathematical naturals.\n  data Indexed (n: Nat)\n    -- | The only test index is zero.\n    | Item: Indexed 0\n  -- | A runtime identity cannot supply a natural index.\n  bad: (forall (r: Region). Indexed r -> Int) -> Int\n  bad callback = 0");
}

/// A caller cannot turn one concrete identity into an action valid under every identity.
#[test]
fn nested_universal_region_cannot_capture_a_specific_identity() {
    reject("  -- | This declaration intentionally conflicts with the runtime identity kind.\n  bad: forall (s: Region). Work s -> (forall (r: Region). Work r)\n  bad value = value");
}

/// Runtime identities cannot stand for inhabited value types.
#[test]
fn explicit_regions_cannot_be_value_types() {
    reject("  -- | An identity kind cannot supply a value domain.\n  bad: forall (r: Region). r -> r\n  bad value = value");
}

/// Nested runtime identities cannot become effect row tails.
#[test]
fn nested_explicit_regions_cannot_be_row_tails() {
    reject("  -- | An identity kind cannot supply a callback row.\n  bad: (forall (r: Region). ( [..r] Int) -> Int) -> Int\n  bad callback = 0");
}

/// A capability constraint cannot turn a runtime identity into an inhabited type.
#[test]
fn capability_regions_cannot_be_value_types() {
    reject("  -- | The capability fixes identity kind and cannot authorize a value domain.\n  bad: forall (r: Region). r -> r\n  bad value = value");
}

/// A concrete type cannot manufacture a kernel capability identity.
#[test]
fn capability_arguments_require_region_variables() {
    reject("  -- | Mathematical naturals are not runtime capability identities.\n  bad: (io: Io Nat) => Unit -> Unit\n  bad unit = unit");
}
