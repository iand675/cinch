//! Totality is a property of the definition, not an effect label (surface
//! syntax v2 section 7.7): a function is termination-checked by default,
//! `#[diverges]` is the explicit opt-out, and a non-terminating definition
//! without it is refused.
//!
//! These pin the pair the stdlib relies on: the retired `Diverge` effect
//! label was replaced by the attribute, so every function that genuinely may
//! not terminate must carry `#[diverges]`, and an unmarked one must be
//! rejected rather than silently accepted.

mod common;

use common::source_frontend::check_sources;

fn accepts(name: &str, src: &str) {
    if let Err(error) = check_sources(src, name) {
        panic!("{name}: expected the module to check: {error}");
    }
}

fn rejects(name: &str, src: &str, needle: &str) {
    match check_sources(src, name) {
        Ok(()) => panic!("{name}: expected an error containing {needle:?}"),
        Err(error) => assert!(
            error.contains(needle),
            "{name}: error {error:?} does not contain {needle:?}"
        ),
    }
}

#[test]
fn an_unmarked_non_terminating_function_is_refused() {
    rejects(
        "unmarked-loop",
        "loop: Nat -> Nat\n\
         loop n = loop n\n\
         \n\
         main: Int\n\
         main = 0\n",
        "is not proved terminating",
    );
}

#[test]
fn diverges_marks_a_non_terminating_function() {
    accepts(
        "marked-loop",
        "#[diverges]\n\
         loop: Nat -> Nat\n\
         loop n = loop n\n\
         \n\
         main: Int\n\
         main = 0\n",
    );
}

#[test]
fn an_unmarked_non_terminating_effectful_function_is_refused() {
    // An effect row is not a totality escape: `[IO r]` says what authority
    // the body uses, never that it stops.
    rejects(
        "unmarked-effectful-loop",
        "spin: forall r. Nat -> [IO r] Nat\n\
         spin n = spin n\n\
         \n\
         main: Int\n\
         main = 0\n",
        "is not proved terminating",
    );
}

#[test]
fn a_structural_descent_needs_no_marker() {
    // A function that provably terminates stays total: the marker is an
    // opt-out, never a requirement.
    accepts(
        "structural-descent",
        "data Peano\n\
         \x20 | Pz\n\
         \x20 | Ps Peano\n\
         \n\
         down: Peano -> Nat\n\
         down p = case p of\n\
         \x20 Pz -> 0\n\
         \x20 Ps q -> down q\n\
         \n\
         main: Int\n\
         main = 0\n",
    );
}

#[test]
fn a_diverging_polymorphic_return_needs_nonempty_evidence() {
    // `#[diverges]` states that the definition may not return, so its
    // return type must be inhabited; for a type variable that is the
    // caller's `Nonempty b` obligation (surface syntax v2 section 7.7).
    rejects(
        "diverges-without-nonempty",
        "#[diverges]\n\
         spin: forall a. a -> a\n\
         spin x = spin x\n\
         \n\
         main: Int\n\
         main = 0\n",
        "Nonempty",
    );
    accepts(
        "diverges-with-nonempty",
        "#[diverges]\n\
         spin: forall a. (ne: Nonempty a) => a -> a\n\
         spin x = spin x\n\
         \n\
         main: Int\n\
         main = 0\n",
    );
}

#[test]
fn diverges_on_an_uninhabited_return_is_rejected() {
    // `#[diverges] loop: False` would prove anything, so the kernel
    // refuses it outright (surface syntax v2 section 7.7).
    rejects(
        "diverges-on-false",
        "data False\n\
         \n\
         #[diverges]\n\
         boom: False\n\
         boom = boom\n\
         \n\
         main: Int\n\
         main = 0\n",
        "inhabited",
    );
}

#[test]
fn nonempty_resolves_structurally() {
    // Scalars, tuples of inhabited types and ADTs with one inhabited
    // constructor carry the evidence; an empty data type does not.
    accepts(
        "nonempty-inhabited",
        "data Pair\n\
         \x20 | MkPair: U32 -> U32 -> Pair\n\
         \n\
         need: forall a. (ne: Nonempty a) => a -> a\n\
         need x = x\n\
         \n\
         main: Int\n\
         main = 0\n",
    );
    rejects(
        "nonempty-uninhabited",
        "data Void\n\
         \n\
         need: forall a. (ne: Nonempty a) => a -> a\n\
         bad: Void -> U32\n\
         bad v = need 0\n\
         \n\
         main: Int\n\
         main = 0\n",
        "Nonempty",
    );
}
