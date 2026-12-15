//! Effect.Random consumer semantics: the OS entropy surface
//! (`random-bytes`, its lengths and its freshness), the bias-free
//! bounded draws built on it (`random-u64-below` over its rejection
//! region, `random-u64-in-range`'s half-open shift, `random-u64`'s full
//! word), the named bound refusals (`EmptyBound`, `EmptyRange`), and the
//! hex renderers (`hex-of-bytes`, `random-hex`).
//!
//! Each test compiles a real project: the module under test
//! (`prelude/effect/random.cinch`) is written beside `Main.cinch`, which
//! drives it through the CLI pipeline like `modules.rs` does. The checks
//! are top-level functions returning 0 or the check's weight; `main`
//! sums the weights, so a nonzero exit code is a bitmask naming the
//! failed checks (check k contributes 2^(k-1)) and any failure mode of
//! one check shares its bit, keeping every total inside the 8-bit exit
//! status. The checks are top-level because a `case` in a `let` binder's
//! right-hand side must indent past the binder's column under the layout
//! rules (the `lib_foldable.rs` note).
//!
//! The probabilistic checks are pinned, not sampled into flakiness: two
//! 32-byte draws colliding has probability 2^-256, 64 draws of a uniform
//! 4-value draw all equalling the first has probability 4^-63, and two
//! 64-bit draws colliding has probability 2^-64. A fixed expectation is
//! therefore safe for each, and the reasoning is repeated at each
//! observation's site.

mod common;

use cinch::driver::Mode;
use std::path::PathBuf;

const RANDOM: &str = include_str!("../prelude/effect/random.cinch");

/// The module under test, plus a `Main.cinch` that drives it.
fn run_main(name: &str, main_src: &str) -> i32 {
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "cinch_random_{}_{}",
        std::process::id(),
        name
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project dir");
    std::fs::write(dir.join("Random.cinch"), RANDOM).expect("write Effect.Random");
    std::fs::write(dir.join("Main.cinch"), main_src).expect("write Main");
    // The checker's elaboration recursion runs near the default test
    // thread stack at the whole-prelude baseline, so compile on a thread
    // with a generous stack (as `tests/lib_base64.rs` and
    // `tests/runtime_prims.rs` do); `common::drive` compiles on one.
    match common::drive(Mode::Run, &dir, "Main.cinch", None) {
        Ok(code) => code,
        Err(e) => panic!("{name}: compilation failed: {e}"),
    }
}

fn expect_ok(name: &str, main_src: &str) {
    let code = run_main(name, main_src);
    assert_eq!(code, 0, "{name}: check bitmask {code}");
}

#[test]
fn random_bytes_have_the_requested_length_and_two_draws_differ() {
    expect_ok(
        "lengths",
        common::cinch_corpus::source("lib_random", "random_bytes_have_the_requested_length_and_two_draws_differ"),
    );
}

#[test]
fn bounded_draws_stay_in_range_and_reach_distinct_values() {
    expect_ok(
        "bounds",
        common::cinch_corpus::source("lib_random", "bounded_draws_stay_in_range_and_reach_distinct_values"),
    );
}

#[test]
fn bound_and_range_errors_are_named_constructors() {
    expect_ok(
        "errors",
        common::cinch_corpus::source("lib_random", "bound_and_range_errors_are_named_constructors"),
    );
}

#[test]
fn hex_renderers_are_lower_case_with_two_characters_per_byte() {
    expect_ok(
        "hex",
        common::cinch_corpus::source("lib_random", "hex_renderers_are_lower_case_with_two_characters_per_byte"),
    );
}
