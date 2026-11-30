//! The constant-stack tail-call proof (spec requirement mapping row
//! 122, `surf#9-tail-constant-stack`): tail recursion runs in constant
//! stack, self and mutual, over REAL programs compiled through the same
//! driver the CLI uses.
//!
//! The proof is depth: each program drives its recursion 1,000,001
//! calls deep. Without the loop-header lowering (a saturated self tail
//! call jumps back to the function's loop header) and the `musttail`
//! lowering (mutual tail calls between units of one tail signature,
//! widened across arities by `core.rs::tail_widths`), each call would
//! push a frame and a million frames would exhaust the stack; the
//! control case pins exactly that, over the same depth without tail
//! calls. The programs run on an 8 MiB stack (`CINCH_STACK_SIZE=8M`, the
//! platform's main-thread default): the runtime's own 1 GiB reservation
//! would hold a million small frames and prove nothing. The tail marks
//! name the lowering that is actually in force (`core.rs::tail_report`,
//! the `tail_calls` manifest section's source): a silently falling back
//! group would die like the control, so the marks are asserted beside
//! the runs.

mod common;

use cinch::core::tail_report;
use cinch::driver::{check_sources, Mode};

/// Build a `Main` through the driver and run it on an 8 MiB stack:
/// `Some(code)` is the program's `main :: Int` result, `None` a death on
/// a signal.
fn run_on_8mib(name: &str, src: &str) -> Option<i32> {
    let dir = std::env::temp_dir().join(format!("cinch_tail_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("project directory");
    let entry = dir.join("Main.cinch");
    std::fs::write(&entry, src).expect("write Main.cinch");
    let exe = dir.join("Main");
    if let Err(e) = common::drive(Mode::Build, &dir, "Main.cinch", Some(exe.clone())) {
        panic!("{name}: compilation failed: {e}");
    }
    let status = std::process::Command::new(&exe)
        .env("CINCH_STACK_SIZE", "8M")
        .env("CINCH_HEAP_LIMIT", "2G")
        .status()
        .unwrap_or_else(|e| panic!("{name}: run {}: {e}", exe.display()));
    let _ = std::fs::remove_dir_all(&dir);
    status.code()
}

/// Run a `Main` on the 8 MiB stack; the exit code is the program's
/// `main :: Int` result (0 on success).
fn expect_ok(name: &str, src: &str, expected: i32) {
    assert_eq!(run_on_8mib(name, src), Some(expected), "{name}: expected exit {expected}");
}

/// The `mark` of the recursive group containing `member` in the checked
/// program's tail report.
fn group_mark(name: &str, src: &str, member: &str) -> String {
    let program =
        check_sources(src, "<test>").unwrap_or_else(|e| panic!("{name}: check failed: {e}"));
    tail_report(&program)
        .into_iter()
        .find(|g| g.members.iter().any(|m| m == member))
        .map(|g| g.mark)
        .unwrap_or_else(|| panic!("{name}: no recursive group contains {member}"))
}

/// Self tail recursion, 1,000,001 deep (the loop-header self jump): the
/// countdown sums 1..=1_000_000 and the group's tail mark is the
/// lowering's own word, `marked`.
#[test]
fn self_tail_recursion_runs_a_million_deep_in_constant_stack() {
    let src = r#"
module Main where
  sum-to :: Int -> Int -> Int
  sum-to acc n = if n == 0 then acc else sum-to (acc + n) (n - 1)

  main :: Int
  main = if sum-to 0 1000000 == 500000500000 then 0 else 1
"#;
    expect_ok("self-tail-1m", src, 0);
    assert_eq!(
        group_mark("self-tail-1m", src, "Main.sum-to"),
        "marked",
        "the self tail group must be tail-marked (surface grammar local amendments section 9)"
    );
}

/// Mutual tail recursion, 1,000,001 deep (`musttail` ping-pong between
/// signature-identical units): the odd depth lands on the `pong` base
/// case and the group's tail mark is `marked`.
#[test]
fn mutual_tail_recursion_runs_a_million_deep_in_constant_stack() {
    let src = r#"
module Main where
  ping :: Int -> Int
  ping n = if n == 0 then 0 else pong (n - 1)

  pong :: Int -> Int
  pong n = if n == 0 then 1 else ping (n - 1)

  main :: Int
  main = if ping 1000001 == 1 then 0 else 1
"#;
    expect_ok("mutual-tail-1m", src, 0);
    assert_eq!(
        group_mark("mutual-tail-1m", src, "Main.ping"),
        "marked",
        "the mutual tail group must be tail-marked (surface grammar local amendments section 9)"
    );
}

/// Mutual tail recursion across arities, 1,000,001 deep: `walk` takes
/// two words and `step` one, so `musttail` is legal only because the
/// group lowers under one widened signature (`step`'s body runs in a
/// two-word worker; `core.rs::tail_widths`). This is the shape of
/// `Text.Lex`'s layout loop, whose depth is the token count.
#[test]
fn mixed_arity_mutual_tail_recursion_runs_a_million_deep_in_constant_stack() {
    let src = r#"
module Main where
  walk :: Int -> Int -> Int
  walk n acc = if n == 0 then acc else step (n - 1)

  step :: Int -> Int
  step n = if n == 0 then 7 else walk n 0

  main :: Int
  main = if walk 1000001 5 == 7 then 0 else 1
"#;
    expect_ok("mixed-arity-tail-1m", src, 0);
    assert_eq!(
        group_mark("mixed-arity-tail-1m", src, "Main.step"),
        "marked",
        "the mixed-arity tail group must be tail-marked (surface grammar local amendments section 9)"
    );
}

/// The control that makes the depth honest: the same 1,000,000-deep
/// descent with NO tail call to lower. Every call pushes a frame, the
/// frames exhaust the 8 MiB stack, and the binary takes the runtime's
/// stack `Exhausted` exit (73, `seed/runtime/src/stack.rs`). A green
/// run here would mean the tests above proved nothing about depth.
#[test]
fn deep_recursion_without_a_tail_call_exhausts_the_stack() {
    let src = r#"
module Main where
  deep :: Int -> Int
  deep n = if n == 0 then 0 else 1 + deep (n - 1)

  main :: Int
  main = if deep 1000000 == 1000000 then 0 else 1
"#;
    match run_on_8mib("deep-recursion-control", src) {
        Some(0) => panic!(
            "deep-recursion-control: the non-tail descent ran 1,000,000 deep to completion: \
             the stack-overflow premise of the constant-stack proof is gone"
        ),
        Some(73) => {}
        Some(code) => panic!("deep-recursion-control: expected the Exhausted exit 73, got exit {code}"),
        None => panic!("deep-recursion-control: died on a signal instead of the Exhausted exit"),
    }
}

/// Nested checked arguments must not turn a saturated recursive call into a partial closure.
/// The exact recurrence runs over 64 KiB on the ordinary eight-mebibyte stack.
#[test]
fn nested_checked_tail_arguments_preserve_constant_stack_and_exact_result() {
    let source = include_str!("../../compiler/programs/Run.NestedArgumentTail.cinch");
    expect_ok("nested-checked-tail", source, 0);
    assert_eq!(
        group_mark("nested-checked-tail", source, "Main.fingerprint"),
        "marked"
    );
}

/// Fusing an internal partial call preserves strict prefix effects, single execution and returned functions.
#[test]
fn scoped_argument_calls_preserve_prefix_and_returned_function_evaluation_order() {
    expect_ok(
        "scoped-argument-order",
        include_str!("../../compiler/programs/Run.ScopedArgumentOrder.cinch"),
        0,
    );
}

/// Runtime-selected functions can saturate before their type's last arrow;
/// their bodies run before excess arguments read a shared mutable byte.
#[test]
fn returned_functions_preserve_dynamic_arity_and_each_strict_boundary() {
    expect_ok(
        "returned-argument-order",
        include_str!("../../compiler/programs/Run.ReturnedArgumentOrder.cinch"),
        0,
    );
}

/// Fusing a one-shot partial application keeps its saved computations
/// before intervening writes and still permits constant-stack direct calls.
#[test]
fn saved_partial_arguments_keep_their_original_strict_position() {
    expect_ok(
        "saved-partial-order",
        include_str!("../../compiler/programs/Run.SavedPartialOrder.cinch"),
        0,
    );
}

/// Source optimization must retain constructor-tail recursion, including when
/// a shared input must survive a map and when an owned input can be reused.
#[test]
fn trmc_source_build_and_map_preserve_stack_and_shared_inputs() {
    let source = r#"
module Main where
  data Chain where
    End :: Chain
    Link :: Nat -> Chain -> Chain

  build :: Nat -> Chain
  build n = if n == 0 then End else Link n (build (n - 1))

  bump :: Chain -> Chain
  bump xs = case xs of
    End -> End
    Link x rest -> Link (x + 1) (bump rest)

  total :: Chain -> Nat -> Nat
  total xs acc = case xs of
    End -> acc
    Link x rest -> total rest (acc + x)

  main :: Int
  main =
    let xs = build 500000 in
    let ys = bump xs in
    if total xs 0 == 125000250000
        && total ys 0 == 125000750000
        && total (bump (build 500000)) 0 == 125000750000
    then 0 else 1
"#;
    expect_ok("trmc-source-shared-and-owned", source, 0);
}
