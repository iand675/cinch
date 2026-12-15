//! Foldable/Traversable/NonEmpty consumer semantics: the fold and
//! traversal classes over List, Option and NonEmpty, the refinement's
//! free semigroup instance (the container's own `<>` over `List`), and
//! the showcase behavior of `traverse` into `Result` (short-circuiting
//! on the FIRST error) and into `Option`.
//!
//! Each test compiles a consumer module through the CLI pipeline. The
//! standard library supplies the classes, instances and free combinators.
//!   Foldable:    foldr/to-list agreement (`foldr Cons Nil (to-list xs)
//!                == to-list xs`), to-list idempotence, length/null
//!                agreement with to-list, foldl/foldr agreement.
//!   Semigroup:   associativity of `<>` on NonEmpty, and concatenation
//!                as list append on the elements.
//!   Traversable: identity (`traverse Ok == Ok` / `traverse Some ==
//!                Some`), and first-error short-circuit order for both
//!                `traverse` and `sequence`.
//!   Combinators: the free folds (`fold-map`, `sum`, `product`,
//!                `concat`) at the identity an empty container gives and
//!                over a populated one, the partial family
//!                (`fold-right1`/`fold-left1`, `maximum`/`minimum`,
//!                `maximum-by`/`minimum-by`) as `Option` values, the
//!                search family (`elem`/`not-elem`, `find`,
//!                `any`/`all` with the vacuous cases), and the
//!                traversals' left-to-right order (`for`, `map-m`,
//!                `for-m`, `sequence-a`) observed in the result.
//!
//! Each check is a top-level `check-*` function returning 0 or its bit;
//! `main` sums them, so a nonzero exit code is a bitmask naming the
//! failed checks (check k contributes bit 2^(k-1)) and any failure mode
//! of one check shares that bit, keeping the total inside the 8-bit
//! exit status. The checks are top-level because a `case` in a `let`
//! binder's right-hand side must indent past the binder's column under
//! the layout rules.

mod common;

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

fn run_main(name: &str, main_src: &str) -> i32 {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "cinch_foldtest_{}_{}_{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst),
        name
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project dir");
    std::fs::write(dir.join("Main.cinch"), main_src).expect("write Main.cinch");
    match common::run_executable(&dir, "Main.cinch") {
        Ok(code) => code,
        Err(e) => panic!("{name}: compilation failed: {e}"),
    }
}

fn expect_ok(name: &str, main_src: &str) {
    let code = run_main(name, main_src);
    assert_eq!(code, 0, "{name}: check bitmask {code}");
}

#[test]
fn foldable_list_semantics_and_laws() {
    expect_ok(
        "foldable-list",
        common::cinch_corpus::source("lib_foldable", "foldable_list_semantics_and_laws"),
    );
}

#[test]
fn foldable_option_semantics_and_laws() {
    expect_ok(
        "foldable-option",
        common::cinch_corpus::source("lib_foldable", "foldable_option_semantics_and_laws"),
    );
}

#[test]
fn foldable_nonempty_semantics_and_laws() {
    // The refinement's `Foldable` transfer reads the refined value as
    // the list it is: the container's own folds over the transfer
    // (checks are top-level because a `case` in a `let` binder's
    // right-hand side must indent past the binder's column).
    expect_ok(
        "foldable-nonempty",
        common::cinch_corpus::source("lib_foldable", "foldable_nonempty_semantics_and_laws"),
    );
}

#[test]
fn semigroup_nonempty_associativity_and_concatenation() {
    // The refinement's `Semigroup` transfer is the container's own `<>`
    // (list append): concatenation as list append on the elements,
    // associative over samples (the P18 law layer checks both in
    // seed/tests/refinements.rs).
    expect_ok(
        "semigroup-nonempty",
        common::cinch_corpus::source("lib_foldable", "semigroup_nonempty_associativity_and_concatenation"),
    );
}

#[test]
fn traverse_list_result_short_circuits_on_first_error() {
    expect_ok(
        "traverse-list-result",
        common::cinch_corpus::source("lib_foldable", "traverse_list_result_short_circuits_on_first_error"),
    );
}

#[test]
fn traverse_list_option_short_circuits() {
    expect_ok(
        "traverse-list-option",
        common::cinch_corpus::source("lib_foldable", "traverse_list_option_short_circuits"),
    );
}

#[test]
fn traverse_option_container_into_result_and_option() {
    expect_ok(
        "traverse-option-container",
        common::cinch_corpus::source("lib_foldable", "traverse_option_container_into_result_and_option"),
    );
}

#[test]
fn traverse_nonempty_into_result_and_option() {
    // The refinement's `Traversable` transfer is the container's own
    // traversal (first-error short-circuit in traversal order), its
    // refined result observed as the list it is.
    expect_ok(
        "traverse-nonempty",
        common::cinch_corpus::source("lib_foldable", "traverse_nonempty_into_result_and_option"),
    );
}

#[test]
fn sequence_short_circuits_on_first_error() {
    expect_ok(
        "sequence-short-circuit",
        common::cinch_corpus::source("lib_foldable", "sequence_short_circuits_on_first_error"),
    );
}

/// The shared `Main` header for the free-combinator checks below: the
/// imports and the structural equality helpers, because `List` and
/// `Option` ship no `Eq` instance (decision D119: the instances live
/// with whoever declares the container, and a program's own declaration
/// is the only unambiguous one). Each body below is therefore only its
/// `check-*` functions and `main`; the checks are top-level because a
/// `case` in a `let` binder's right-hand side must indent past the
/// binder's column under the layout rules, and each returns 0 or its bit
/// so a nonzero exit code names the failing check.
fn combinators_src() -> &'static str {
    common::cinch_corpus::source("lib_foldable", "combinators")
}

/// Run `COMBINATORS` plus a body that ends in `main`, asserting exit 0.
fn expect_combinators(name: &str, body: &str) {
    expect_ok(name, &format!("{COMBINATORS}\n{body}\n", COMBINATORS = combinators_src()));
}

/// The Foldable free combinators over `List`: `fold-map`, `sum` and
/// `product` (with the identity the empty container must give),
/// `concat` at two carriers, and `maximum` on a container whose maximum
/// is not its last element.
#[test]
fn foldable_free_combinators_over_list() {
    expect_combinators(
        "foldable-free-list",
        common::cinch_corpus::source("lib_foldable", "foldable_free_combinators_over_list"),
    );
}

/// The same combinators at a second instance (`Option`), and the
/// partial folds: `fold-right1`/`fold-left1` report an empty container
/// as `None` and a one-element one as that element (the seed is never
/// combined with anything).
#[test]
fn foldable_free_combinators_over_option_and_the_partials() {
    expect_combinators(
        "foldable-free-option-partials",
        common::cinch_corpus::source("lib_foldable", "foldable_free_combinators_over_option_and_the_partials"),
    );
}

/// The fold direction (a difference is not commutative, so the two
/// folds must disagree) and the whole search family: `elem`/`not-elem`
/// hit and miss, and `find` hit and miss.
#[test]
fn foldable_fold_direction_and_search_combinators() {
    expect_combinators(
        "foldable-direction-search",
        common::cinch_corpus::source("lib_foldable", "foldable_fold_direction_and_search_combinators"),
    );
}

/// `maximum`/`minimum` and the comparator forms: the empty container is
/// `None`, a maximum that is not last still wins, and the `-by` forms
/// decide by the comparator handed to them (the reversed comparator
/// selects the opposite end).
#[test]
fn foldable_ordering_combinators() {
    expect_combinators(
        "foldable-ordering",
        common::cinch_corpus::source("lib_foldable", "foldable_ordering_combinators"),
    );
}

/// `any`/`all` over the empty container (the vacuous cases: `any` is
/// `False`, `all` is `True`) and over a populated one, hit and miss.
#[test]
fn foldable_boolean_combinators() {
    expect_combinators(
        "foldable-boolean",
        common::cinch_corpus::source("lib_foldable", "foldable_boolean_combinators"),
    );
}

/// The Traversable free combinators, with the sequencing order observed
/// in the result: the first element's error wins (a left-to-right walk,
/// the same order the shipped `traverse` assertions pin), a successful
/// walk keeps the element order, and a failing walk inside `Option`
/// reports `None`.
#[test]
fn traversable_free_combinators_sequence_in_order() {
    expect_combinators(
        "traversable-free",
        common::cinch_corpus::source("lib_foldable", "traversable_free_combinators_sequence_in_order"),
    );
}
