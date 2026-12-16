//! Default method implementations in a `signature` block.
//!
//! An equation beneath a method's signature is that method's default. An
//! instance that omits the method takes the default, checked at the
//! instance's types; an instance that defines it overrides it. A default
//! resolves names in the class's module (it is the class author's code),
//! is type-checked once at the class even before any instance takes it,
//! and is part of the class's interface contract, because an instance
//! elsewhere inlines it.

mod common;

use cinch::driver::Mode;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

fn project(files: &[(&str, &str)]) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let dir = std::env::temp_dir().join(format!(
        "cinch_class_defaults_{}_{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("project directory");
    for (name, src) in files {
        std::fs::write(dir.join(name), src).expect("write module");
    }
    dir
}

fn outcome(mode: Mode, dir: &Path) -> Result<i32, String> {
    common::drive(mode, dir, "Main.cinch", None)
}

/// The class module. `double-of` is private: a default may use it, an
/// instance in another module cannot name it.
fn shapes_src() -> &'static str {
    common::cinch_corpus::source("class_defaults", "shapes")
}

fn main_src() -> &'static str {
    common::cinch_corpus::source("class_defaults", "main")
}

#[test]
fn an_omitted_method_takes_its_default_and_a_definition_overrides_it() {
    // Bits: 1 the default (through the class module's private helper),
    // 2 the override, 4 a default using its method's own constraint,
    // 8 that default's empty case.
    let dir = project(&[("Shapes.cinch", shapes_src()), ("Main.cinch", main_src())]);
    assert_eq!(outcome(Mode::Run, &dir), Ok(0));
}

#[test]
fn a_wide_instance_keeps_equation_order_and_can_take_a_default() {
    let mut source = String::from("signature Wide a\n");
    for index in 0..10 {
        source.push_str(&format!("    method{index}: a -> Nat\n"));
    }
    source.push_str(
        "    method9 value = method0 value\\n  implicit instance WideBool: Wide Bool where\\n",
    );
    source.push_str("    method0 True = 1\n    method0 _ = 2\n");
    for index in (1..9).rev() {
        source.push_str(&format!("    method{index} _ = {index}\n"));
    }
    source.push_str(
        common::cinch_corpus::source("class_defaults", "a_wide_instance_keeps_equation_order_and_can_take_a_default"),
    );
    let dir = project(&[("Main.cinch", &source)]);
    assert_eq!(outcome(Mode::Run, &dir), Ok(0));
}

#[test]
fn an_omitted_method_without_a_default_is_still_refused() {
    let main = main_src().replace(
        "    size b = case b of\n      Box n -> n\n",
        "    twice b = 3\n",
    );
    let dir = project(&[("Shapes.cinch", shapes_src()), ("Main.cinch", &main)]);
    let err = outcome(Mode::Check, &dir).expect_err("size has no default");
    assert!(err.contains("instance Describe_Box does not define method size"), "{err}");
}

#[test]
fn a_default_for_an_undeclared_method_is_refused_at_the_class() {
    let shapes = shapes_src().replace(
        "    twice x = double-of (size x)\n",
        "    twice x = double-of (size x)\n    thrice x = 3\n",
    );
    let dir = project(&[("Shapes.cinch", &shapes), ("Main.cinch", main_src())]);
    let err = outcome(Mode::Check, &dir).expect_err("thrice is not a method");
    assert!(err.contains("`thrice` is not a method of Describe"), "{err}");
    assert!(err.contains("Shapes.cinch"), "the refusal names the class's file: {err}");
}

#[test]
fn an_ill_typed_default_is_reported_at_its_class_with_no_instance() {
    // No instance anywhere takes the broken default: the class's own check
    // must still find it.
    let shapes = shapes_src().replace("twice x = double-of (size x)", "twice x = double-of x");
    let main = common::cinch_corpus::source("class_defaults", "an_ill_typed_default_is_reported_at_its_class_with_no_instance");
    let dir = project(&[("Shapes.cinch", &shapes), ("Main.cinch", main)]);
    let err = outcome(Mode::Check, &dir).expect_err("the default is ill-typed");
    assert!(err.contains(common::cinch_corpus::source("class_defaults", "an_ill_typed_default_is_reported_at_its_class_with_no_instance_2")), "{err}");
    assert!(err.contains("Shapes.cinch"), "{err}");
}

/// The default identities `Shapes`'s interface records, by method.
fn default_ids(dir: &Path) -> Vec<(String, Option<String>)> {
    outcome(Mode::Build, dir).expect("the project builds");
    let text = common::project_interface(dir, "Main.cinch", "Shapes").to_json();
    let iface = cinch::interface::Iface::from_json(&text).expect("the interface parses");
    let mut out = Vec::new();
    for s in &iface.exports.signatures {
        for m in &s.methods {
            out.push((format!("{}.{}", s.name, m.name), m.default.as_ref().map(|body| body.to_json())));
        }
    }
    out.sort();
    out
}

#[test]
fn a_changed_default_changes_the_class_contract_and_only_that_method() {
    let dir = project(&[("Shapes.cinch", shapes_src()), ("Main.cinch", main_src())]);
    let before = default_ids(&dir);
    let get = |ids: &[(String, Option<String>)], k: &str| {
        ids.iter().find(|(n, _)| n == k).map(|(_, d)| d.clone()).expect(k)
    };
    assert!(get(&before, "Describe.twice").is_some(), "{before:?}");
    assert!(get(&before, "Combine.combine-all").is_some(), "{before:?}");
    assert_eq!(get(&before, "Describe.size"), None, "a method without a default records none");

    std::fs::write(
        dir.join("Shapes.cinch"),
        shapes_src().replace("twice x = double-of (size x)", "twice x = double-of (size x) + 0"),
    )
    .unwrap();
    let after = default_ids(&dir);
    assert_ne!(get(&before, "Describe.twice"), get(&after, "Describe.twice"));
    assert_eq!(get(&before, "Combine.combine-all"), get(&after, "Combine.combine-all"));
}

/// The prelude's own `mconcat` default taken where it is hardest: at a
/// function carrier (the instance's method type has one more arrow than
/// the default binds, so the taken copy is eta-expanded) and at a
/// refinement instance (checked at `NonZero`, whose methods the default
/// composes, rather than at the container `Int`, which has no `Monoid`).
fn carriers_src() -> &'static str {
    common::cinch_corpus::source("class_defaults", "carriers")
}

#[test]
fn the_mconcat_default_works_at_a_function_carrier_and_a_refinement() {
    // Bits: 1 pointwise over functions, 2 the NonZero product, 4 its unit.
    let dir = project(&[("Main.cinch", carriers_src())]);
    assert_eq!(outcome(Mode::Run, &dir), Ok(0));
}

#[test]
fn annotations_keep_definition_and_default_parameter_identities() {
    let class = common::cinch_corpus::source("class_defaults", "annotations_keep_definition_and_default_parameter_identities");
    let instance = common::cinch_corpus::source("class_defaults", "annotations_keep_definition_and_default_parameter_identities_2");
    for (name, source, accepted) in [
        (common::cinch_corpus::source("class_defaults", "annotations_keep_definition_and_default_parameter_identities_3"), format!("{class}{instance}"), true),
        ("term and type names remain separate", format!("{}{instance}", class.replace("identity x = (x :: a)", "identity a = (a :: a)")), true),
        ("unused default still checks abstract carrier", common::cinch_corpus::fill(&common::cinch_corpus::source("class_defaults", "annotations_keep_definition_and_default_parameter_identities_4"), &[("_p0", &(class.replace("identity x = (x :: a)", "identity x = (x :: Int)")).to_string())]), false),
        ("override cannot hide invalid generic default", format!("{}{}", class.replace("identity x = (x :: a)", "identity x = (True :: a)"), instance.replace("    seed x = x\n", "    seed x = x\n    identity x = x\n")), false),
        ("method parameter in inherited default", common::cinch_corpus::source("class_defaults", "annotations_keep_definition_and_default_parameter_identities_5").into(), true),
        ("generic body annotation", common::cinch_corpus::source("class_defaults", "annotations_keep_definition_and_default_parameter_identities_6").into(), true),
        ("different rigid parameters do not unify", common::cinch_corpus::source("class_defaults", "annotations_keep_definition_and_default_parameter_identities_7").into(), false),
        ("unknown type is not inferred", common::cinch_corpus::source("class_defaults", "annotations_keep_definition_and_default_parameter_identities_8").into(), false),
        (common::cinch_corpus::source("class_defaults", "annotations_keep_definition_and_default_parameter_identities_9"), common::cinch_corpus::source("class_defaults", "annotations_keep_definition_and_default_parameter_identities_10").into(), false),
        ("nested forall shadows the outer binder", common::cinch_corpus::source("class_defaults", "annotations_keep_definition_and_default_parameter_identities_11").into(), true),
        ("unused class parameter cannot be concretized", common::cinch_corpus::source("class_defaults", "annotations_keep_definition_and_default_parameter_identities_12").into(), false),
    ] {
        let result = common::source_frontend::check_sources(&source, "default-annotation-scope.cinch");
        assert_eq!(result.is_ok(), accepted, "{name}: {result:?}\n{source}");
    }
    let dir = project(&[("Defaults.cinch", class), ("Main.cinch", &instance[instance.find("").unwrap()..])]);
    assert_eq!(outcome(Mode::Run, &dir), Ok(42), "the inherited annotated default must execute");
    std::fs::remove_dir_all(dir).unwrap();
}
