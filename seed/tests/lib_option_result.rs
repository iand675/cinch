//! `Data.Maybe`/`Data.Either` combinators: the folds, conversions and
//! projections a caller expects beside `Option` and `Result`, checked
//! for consumer-visible behaviour.
//!
//! Every check compiles and RUNS a real program through the CLI pipeline
//! (`driver`, `Mode::Run`), like lib_category.rs and lib_foldable.rs.
//! The `Main` modules import nothing, which is part of the claim under
//! test: every name here reaches a program through the implicit prelude
//! surface alone (`Data.Option` and `Data.Result` are facade
//! re-exports, so adding a name to their `export` line is all an
//! addition needs). The one exception is the `(<|>)` comparison, whose
//! program imports `Category.Alternative` explicitly, because the class
//! modules are deliberately not part of the implicit surface.
//!
//! Each program's `main` sums one top-level `check` function per
//! assertion, each returning 0 or its bit, so a nonzero exit code is the
//! bitmask of the failed checks (check k contributes bit 2^(k-1)). The
//! checks are top-level because a `case` in a `let` binder's right-hand
//! side must indent past the binder's column under the layout rules.
//!
//! Coverage: `maybe`/`either` on both branches; `from-option`/
//! `from-result` on the present and the absent case; `is-some`/
//! `is-none`/`is-ok`/`is-err` on both cases; `cat-options` mixing `Some`
//! and `None` (and all-`None`, and the empty list); `map-option`/
//! `map-result`/`map-err` leaving the other side untouched; the
//! `option-to-list`/`list-to-option` round trip including the empty list
//! to `None`; `result-to-option`/`option-to-result`; `or-else` on all
//! three shapes and its agreement with the `Alternative` choice; and
//! `partition-results` with the `results`/`errors` projections on
//! all-`Ok`, all-`Err`, mixed and empty lists.

mod common;

use cinch::driver::Mode;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The structural-equality helpers and shared sample values every
/// program carries. Two `Option`s, `List`s or `Result`s are compared
/// element by element by hand: the containers' own `Eq` instances are
/// deliberately not shipped with their types (D119), so a test that
/// needs one states it, and a helper keeps the comparison in the
/// program where the exit code can see it.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_option_result", "helpers")
}

/// One program: the module header, its imports when it needs any, the
/// shared helpers, then the checks and `main`.
fn program(imports: &str, body: &str) -> String {
    format!("{imports}{HELPERS}\n{body}\n", HELPERS = helpers_src())
}

fn run_main(name: &str, src: &str) -> i32 {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "cinch_optres_{}_{}_{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst),
        name
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project dir");
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main");
    match common::drive(Mode::Run, &dir, "Main.cinch", None) {
        Ok(code) => code,
        Err(e) => panic!("{name}: compilation failed: {e}"),
    }
}

fn expect_ok(name: &str, body: &str) {
    let code = run_main(name, &program("", body));
    assert_eq!(code, 0, "{name}: check bitmask {code}");
}

#[test]
fn option_folds_defaults_and_presence_tests() {
    expect_ok(
        "option-folds",
        common::cinch_corpus::source("lib_option_result", "option_folds_defaults_and_presence_tests"),
    );
}

#[test]
fn option_list_conversions_round_trip() {
    expect_ok(
        "option-list",
        common::cinch_corpus::source("lib_option_result", "option_list_conversions_round_trip"),
    );
}

#[test]
fn cat_options_map_option_and_or_else() {
    expect_ok(
        "cat-map-alt",
        common::cinch_corpus::source("lib_option_result", "cat_options_map_option_and_or_else"),
    );
}

#[test]
fn either_from_result_and_result_presence_tests() {
    expect_ok(
        "result-folds",
        common::cinch_corpus::source("lib_option_result", "either_from_result_and_result_presence_tests"),
    );
}

#[test]
fn result_maps_and_conversions_touch_one_side() {
    expect_ok(
        "result-maps",
        common::cinch_corpus::source("lib_option_result", "result_maps_and_conversions_touch_one_side"),
    );
}

#[test]
fn partition_results_and_projections() {
    // A `case` over the returned pair lives in a top-level check, and
    // the two lists are compared with `same-list`, since a tuple of
    // lists has no shipped `Eq`.
    expect_ok(
        "partition",
        common::cinch_corpus::source("lib_option_result", "partition_results_and_projections"),
    );
}

#[test]
fn or_else_is_the_alternative_choice() {
    // `or-else` is the prelude's spelling of `Control.Applicative`'s
    // `(<|>)` for `Option`, which a caller reaches only with this
    // import; the check proves they agree on the three shapes.
    let body = common::cinch_corpus::source("lib_option_result", "or_else_is_the_alternative_choice");
    let code = run_main(
        "or-else-alt",
        &program(common::cinch_corpus::source("lib_option_result", "or_else_is_the_alternative_choice_2"), body),
    );
    assert_eq!(code, 0, "or-else-alt: check bitmask {code}");
}
