//! Algebra family tests: `Algebra.Semigroup` and `Algebra.Monoid`.
//!
//! The consumer-visible semantics of `<>` and `mempty` per
//! instance, with the class laws asserted over sample values:
//! associativity of `<>`, and left/right unit for every `Monoid`
//! instance. The law checks are exhaustive over their sample sets (all
//! ordered triples of the samples, all samples for the units).
//!
//! The law programs import the compiled standard library. Separate
//! cases exercise Text.Regex and rebuilding the Algebra module sources.

mod common;

use cinch::driver::Mode;
use std::path::PathBuf;

const SEMIGROUP: &str = include_str!("../prelude/algebra/semigroup.cinch");
const MONOID: &str = include_str!("../prelude/algebra/monoid.cinch");
/// `Text.Regex` is not part of the embedded prelude, so its consumer
/// test writes it beside the entry as a file project (the shape
/// `lib_benchmark.rs` uses for `Text.Scan`).
const REGEX: &str = include_str!("../prelude/text/regex.cinch");

/// Helpers shared by the law programs: structural equality on the
/// sample carriers (List and Option of Nat, Ordering), the newtype
/// observers, and the sample values indexed by tag so a law can be
/// checked over every ordered triple of samples with one recursion.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_algebra", "helpers")
}

/// The `Main` module of a law program: the standard imports (with the
/// `<>` fixity inherited from its declaring module) around the
/// shared helpers and the program body.
fn main_module(body: &str) -> String {
    let mut src = String::from(
        common::cinch_corpus::source("lib_algebra", "main_module"),
    );
    src.push_str(helpers_src());
    src.push('\n');
    src.push_str(body);
    src.push('\n');
    src
}

fn expect_exit(name: &str, body: &str, expected: i32) {
    expect_project_exit(name, &[("Main.cinch", &main_module(body))], expected);
}

fn expect_project_exit(name: &str, files: &[(&str, &str)], expected: i32) {
    let dir = std::env::temp_dir().join(format!("cinch_algebra_{}_{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project dir");
    for (file, source) in files {
        std::fs::write(dir.join(file), source).expect("write module");
    }
    match common::drive(Mode::Run, &dir, "Main.cinch", None) {
        Ok(code) => assert_eq!(code, expected, "{name}: expected exit {expected}, got {code}"),
        Err(e) => panic!("{name}: compilation failed: {e}"),
    }
    common::cleanup(&dir);
}

/// A temp project for the `Text.Regex` consumer: the real module source
/// beside a `Main`, so `import text/regex` resolves to it and every
/// other import falls back to the embedded prelude.
fn expect_regex_exit(name: &str, main: &str, expected: i32) {
    expect_project_exit(name, &[("text/regex.cinch", REGEX), ("Main.cinch", main)], expected);
}

// ---------------------------------------------------------------- List

#[test]
fn list_append_is_associative() {
    // Every ordered triple of the sample lists: (xs <> ys) <> zs and
    // xs <> (ys <> zs) agree.
    expect_exit(
        "list-assoc",
        common::cinch_corpus::source("lib_algebra", "list_append_is_associative"),
        0,
    );
}

#[test]
fn list_mempty_is_the_identity_for_append() {
    expect_exit(
        "list-units",
        common::cinch_corpus::source("lib_algebra", "list_mempty_is_the_identity_for_append"),
        0,
    );
}

// -------------------------------------------------------------- Option

#[test]
fn option_first_some_is_associative() {
    expect_exit(
        "option-assoc",
        common::cinch_corpus::source("lib_algebra", "option_first_some_is_associative"),
        0,
    );
}

#[test]
fn option_mempty_is_the_identity_for_first_some() {
    expect_exit(
        "option-units",
        common::cinch_corpus::source("lib_algebra", "option_mempty_is_the_identity_for_first_some"),
        0,
    );
}

// ------------------------------------------------------------ Ordering

#[test]
fn ordering_composition_is_associative() {
    expect_exit(
        "ordering-assoc",
        common::cinch_corpus::source("lib_algebra", "ordering_composition_is_associative"),
        0,
    );
}

#[test]
fn ordering_mempty_is_the_identity_for_composition() {
    expect_exit(
        "ordering-units",
        common::cinch_corpus::source("lib_algebra", "ordering_mempty_is_the_identity_for_composition"),
        0,
    );
}

// -------------------------------------------------------------- String

#[test]
fn string_concatenation_is_associative_with_empty_string_identity() {
    expect_exit(
        "string",
        common::cinch_corpus::source("lib_algebra", "string_concatenation_is_associative_with_empty_string_identity"),
        0,
    );
}

// ---------------------------------------------------------- Sum/Product

#[test]
fn sum_newtype_adds_and_obeys_the_laws() {
    expect_exit(
        "sum",
        common::cinch_corpus::source("lib_algebra", "sum_newtype_adds_and_obeys_the_laws"),
        0,
    );
}

#[test]
fn product_newtype_multiplies_and_obeys_the_laws() {
    expect_exit(
        "product",
        common::cinch_corpus::source("lib_algebra", "product_newtype_multiplies_and_obeys_the_laws"),
        0,
    );
}

// ---------------------------------------------------------------- Dual

#[test]
fn dual_newtype_reverses_composition_and_obeys_the_laws() {
    // Carrier: Dual over List Nat, so Dual's Semigroup needs the
    // `Semigroup (List t)` subdict and Dual's Monoid the `Monoid
    // (List t)` one.
    expect_exit(
        "dual",
        common::cinch_corpus::source("lib_algebra", "dual_newtype_reverses_composition_and_obeys_the_laws"),
        0,
    );
}

// ----------------------------------------------------------- First/Last

#[test]
fn first_newtype_keeps_the_leftmost_some_and_obeys_the_laws() {
    expect_exit(
        "first",
        common::cinch_corpus::source("lib_algebra", "first_newtype_keeps_the_leftmost_some_and_obeys_the_laws"),
        0,
    );
}

#[test]
fn last_newtype_keeps_the_rightmost_some_and_obeys_the_laws() {
    expect_exit(
        "last",
        common::cinch_corpus::source("lib_algebra", "last_newtype_keeps_the_rightmost_some_and_obeys_the_laws"),
        0,
    );
}

// ---------------------------------------------------------------- Endo

#[test]
fn endo_newtype_composes_and_obeys_the_laws() {
    expect_exit(
        "endo",
        common::cinch_corpus::source("lib_algebra", "endo_newtype_composes_and_obeys_the_laws"),
        0,
    );
}

// ------------------------------------------------------------- Function

#[test]
fn function_semigroup_is_pointwise_and_obeys_the_laws() {
    expect_exit(
        "function-semigroup",
        common::cinch_corpus::source("lib_algebra", "function_semigroup_is_pointwise_and_obeys_the_laws"),
        0,
    );
}

#[test]
fn function_mempty_is_the_pointwise_identity() {
    expect_exit(
        "function-monoid",
        common::cinch_corpus::source("lib_algebra", "function_mempty_is_the_pointwise_identity"),
        0,
    );
}

// ---------------------------------------------------------------- Pair

#[test]
fn tuple_semigroup_and_monoid_are_componentwise_and_obeys_the_laws() {
    expect_exit(
        "pair",
        common::cinch_corpus::source("lib_algebra", "tuple_semigroup_and_monoid_are_componentwise_and_obeys_the_laws"),
        0,
    );
}

// -------------------------------------------------------------- mconcat

#[test]
fn mconcat_folds_through_the_identity_for_strings_lists_and_sums() {
    // `mconcat` is the class-generic fold: the empty list gives the
    // instance's `mempty` (the identity), a non-empty one gives the
    // running `<>`. Observed for String, List Nat (append) and Sum.
    expect_exit(
        "mconcat",
        common::cinch_corpus::source("lib_algebra", "mconcat_folds_through_the_identity_for_strings_lists_and_sums"),
        0,
    );
}

// ------------------------------------------------------------ All / Any

#[test]
fn all_and_any_fold_bool_lists_through_mconcat() {
    // The two boolean monoids: `All` (conjunction, identity True) and
    // `Any` (disjunction, identity False). The empty list reads through
    // `mconcat` as the identity, a mixed list shows each operation.
    expect_exit(
        "bool-monoids",
        common::cinch_corpus::source("lib_algebra", "all_and_any_fold_bool_lists_through_mconcat"),
        0,
    );
}

// ------------------------------------------------------ sconcat / stimes

#[test]
fn sconcat_and_stimes_combine_a_carrier() {
    // `sconcat` is the list-level `<>` with the empty case as `None`;
    // `stimes` repeats. A non-commutative carrier (List Nat) shows the
    // order is preserved, and Sum gives the numeric reading.
    expect_exit(
        "sconcat-stimes",
        common::cinch_corpus::source("lib_algebra", "sconcat_and_stimes_combine_a_carrier"),
        0,
    );
}

// ------------------------------------ the re-pointed callers (behaviour)

#[test]
fn string_concat_all_still_concatenates_in_order() {
    // `string-concat-all` (Data.String) is now `mconcat`; the same
    // output as before, since String's `<>` is concatenation and its
    // identity is the empty string.
    expect_exit(
        "string-concat-all",
        common::cinch_corpus::source("lib_algebra", "string_concat_all_still_concatenates_in_order"),
        0,
    );
}

#[test]
fn regex_escape_goes_through_mconcat_behaviour_preserving() {
    // `regex-escape` (Text.Regex) used a private `concat-strings`; it
    // now calls `mconcat`. The escaped output is unchanged: a
    // metacharacter gains a leading backslash, plain characters pass
    // through, and the empty input is the empty string.
    let main = common::cinch_corpus::source("lib_algebra", "regex_escape_goes_through_mconcat_behaviour_preserving");
    expect_regex_exit("regex-escape", main, 0);
}

// ------------------------------------------- the real files as project

#[test]
fn modules_load_as_a_multi_file_project() {
    // The real `seed/prelude/Algebra/*.cinch` files, consumed the
    // way a project consumes them: `import algebra/semigroup` /
    // `import algebra/monoid` resolved from beside the entry file
    // (decision D42).
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "cinch_algebra_proj_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project dir");
    std::fs::write(dir.join("Semigroup.cinch"), SEMIGROUP).expect("write Semigroup");
    std::fs::write(dir.join("Monoid.cinch"), MONOID).expect("write Monoid");
    let main = main_module(
        common::cinch_corpus::source("lib_algebra", "modules_load_as_a_multi_file_project"),
    );
    std::fs::write(dir.join("Main.cinch"), main).expect("write Main");
    let code = common::run(&dir, "Main.cinch");
    assert_eq!(code, 0);
    common::cleanup(&dir);
}

#[test]
fn source_signature_uses_the_object_instance_and_the_current_source_body() {
    let source = SEMIGROUP.replace("Cons ((<>) x y) (combine-pairs more)", "Cons y (combine-pairs more)");
    assert_ne!(source, SEMIGROUP);
    let main = common::cinch_corpus::source("lib_algebra", "source_signature_uses_the_object_instance_and_the_current_source_body");
    expect_project_exit("algebra-source-body", &[("Semigroup.cinch", &source), ("Main.cinch", main)], 0);
}

#[test]
fn changed_source_signature_cannot_use_the_old_list_dictionary() {
    let signature = common::cinch_corpus::source("lib_algebra", "changed_source_signature_cannot_use_the_old_list_dictionary");
    let main = common::cinch_corpus::source("lib_algebra", "changed_source_signature_cannot_use_the_old_list_dictionary_2");
    let dir = common::project("algebra-incompatible-signature", &[("Semigroup.cinch", signature), ("Main.cinch", main)]);
    let result = common::drive(Mode::Build, &dir, "Main.cinch", Some(dir.join("client")));
    assert!(result.is_err(), "accepted an incompatible dictionary: {result:?}");
    common::cleanup(&dir);
}
