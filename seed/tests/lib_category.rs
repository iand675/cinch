//! Category-family library tests: the real `Functor`/`Applicative`/
//! `Monad`/`Alternative` classes (seed/prelude/Category/*.cinch)
//! with the shipped instance families (List, Option, Result e,
//! `((->) r)`), the `Identity` and `Const` universal visitors
//! (seed/prelude/data/identity.cinch, Data/Const.cinch), and the law
//! groups the classes must satisfy, checked over sample values.
//!
//! Each test compiles a client of the standard library through the
//! CLI pipeline. The law
//! statements are the polymorphic ones: quantified over the container
//! and decided through their `Eq` constraints, with `pure` stated
//! under an added `Applicative` constraint (decision D152) so a bare
//! `pure` reaches the class method through that constraint (decision
//! D153). The containers' `Eq` instances deliberately do not ship with
//! their types (D119 coherence: a shipped instance would be an
//! ambiguity with the locally declared ones below), so the tests
//! declare the ones they need. The law
//! groups:
//!   Functor:      identity and composition.
//!   Applicative:  homomorphism.
//!   Monad:        left and right identity, associativity in bind and
//!                 join form.
//!   Const:        the constant functor's identity, composition and
//!                 constant laws.
//! and the `((->) r)` family runs the same groups pointwise (there is
//! no `Eq` of functions).

mod common;

use cinch::driver::Mode;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The shared `Main` prefix: the imports, the structural equality
/// helpers and `Eq` instances the law statements need, and the law
/// statements themselves. `applicative-homomorphism` takes an `f b`
/// witness to pin the container at call sites: its other arguments
/// leave `f` undetermined, and dictionary resolution would be
/// ambiguous without it.
fn prefix_src() -> &'static str {
    common::cinch_corpus::source("lib_category", "prefix")
}

fn compile(name: &str, main_src: &str, mode: Mode) -> Result<i32, String> {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "cinch_cattest_{}_{}_{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst),
        name
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project dir");
    std::fs::write(dir.join("Main.cinch"), main_src).expect("write Main.cinch");
    common::drive(mode, &dir, "Main.cinch", None)
}

fn source(body: &str) -> String {
    format!("{PREFIX}\n{body}\n", PREFIX = prefix_src())
}

fn expect_ok(name: &str, body: &str, expected: i32) {
    match compile(name, &source(body), Mode::Run) {
        Ok(code) => assert_eq!(code, expected, "{name}: expected exit {expected}, got {code}"),
        Err(e) => panic!("{name}: compilation failed: {e}"),
    }
}

fn expect_err(name: &str, body: &str, needle: &str) {
    match compile(name, &source(body), Mode::Check) {
        Ok(_) => panic!("{name}: expected an error containing {needle:?}"),
        Err(e) => {
            assert!(
                e.contains(needle),
                "{name}: error {e:?} does not contain {needle:?}"
            );
        }
    }
}

#[test]
fn visitors_round_trip() {
    expect_ok(
        "visitors-round-trip",
        common::cinch_corpus::source("lib_category", "visitors_round_trip"),
        0,
    );
}

#[test]
fn identity_functor_laws() {
    expect_ok(
        "identity-functor-laws",
        common::cinch_corpus::source("lib_category", "identity_functor_laws"),
        0,
    );
}

#[test]
fn identity_applicative_homomorphism() {
    expect_ok(
        "identity-applicative-homomorphism",
        common::cinch_corpus::source("lib_category", "identity_applicative_homomorphism"),
        0,
    );
}

#[test]
fn identity_monad_identity_laws() {
    expect_ok(
        "identity-monad-identity-laws",
        common::cinch_corpus::source("lib_category", "identity_monad_identity_laws"),
        0,
    );
}

#[test]
fn identity_monad_associativity_laws() {
    expect_ok(
        "identity-monad-associativity-laws",
        common::cinch_corpus::source("lib_category", "identity_monad_associativity_laws"),
        0,
    );
}

#[test]
fn const_functor_laws() {
    expect_ok(
        "const-functor-laws",
        common::cinch_corpus::source("lib_category", "const_functor_laws"),
        0,
    );
}

#[test]
fn visitors_reject_wrong_shapes() {
    expect_err(
        "identity-rejects-non-identity",
        common::cinch_corpus::source("lib_category", "visitors_reject_wrong_shapes"),
        "cannot have type Identity",
    );
    expect_err(
        "const-rejects-non-const",
        common::cinch_corpus::source("lib_category", "visitors_reject_wrong_shapes_2"),
        "cannot have type Const",
    );
}

/// The law groups over the shipped instance families: List, Option and
/// `Result e` through the polymorphic statements, `Const` through the
/// functor group. Each check is a top-level function returning 0 or
/// its bit (check k contributes bit 2^(k-1)); `main` sums them, so a
/// nonzero exit is the failing checks' bitmask (the 8-bit exit status
/// bounds the groups, and the checks are top-level because a `case` in
/// a `let` binder's right-hand side must indent past the binder's
/// column under the layout rules).
#[test]
fn family_laws_over_shipped_instances() {
    expect_ok(
        "family-laws",
        common::cinch_corpus::source("lib_category", "family_laws_over_shipped_instances"),
        0,
    );
}

/// The `((->) r)` family has no `Eq` of functions, so its law groups
/// run pointwise at sample arguments.
#[test]
fn function_family_laws_pointwise() {
    expect_ok(
        "function-family-laws",
        common::cinch_corpus::source("lib_category", "function_family_laws_pointwise"),
        0,
    );
}

/// The Applicative free combinators: `void` keeps the shape and drops
/// the value, and `when`/`unless` run their action on one of the two
/// conditions only. The action is `None`, which a condition that does
/// not run it cannot produce: the branch that does not run yields
/// `pure ()`, so the two conditions are distinguishable in the result.
#[test]
fn applicative_void_when_and_unless() {
    expect_ok(
        "applicative-void-when-unless",
        common::cinch_corpus::source("lib_category", "applicative_void_when_and_unless"),
        0,
    );
}

/// `ap` (the `Control.Monad` name for `(<*>)`) and `replicate-m`: the
/// repetition's result count and order are the observed values, and
/// count 0 reports the empty list without running the action (a failing
/// action repeated zero times still succeeds).
#[test]
fn applicative_ap_and_replicate_m() {
    expect_ok(
        "applicative-ap-replicate-m",
        common::cinch_corpus::source("lib_category", "applicative_ap_and_replicate_m"),
        0,
    );
}

/// Kleisli composition: `>=>` runs the left step first and `<=<` is it
/// reversed (`(f <=< g) x == (g >=> f) x`), a failing step short
/// circuits either way, and the `Result` step pair shows the order in
/// which the two run (the failure reports the value the first step
/// produced). The `>=>` uses here are infix, so they also assert that
/// the operator's fixity travels with `import category/monad`.
#[test]
fn monad_kleisli_composition() {
    expect_ok(
        "monad-kleisli",
        common::cinch_corpus::source("lib_category", "monad_kleisli_composition"),
        0,
    );
}
