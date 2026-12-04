//! Closures stored in data structures: specialisation of capturing records,
//! factories, stateful ADT-rebuilding loops, branch-selected closures, and
//! lambda-set devirtualization of closures stored in recursive/homogeneous ADTs
//! (`List (I64 -> I64)`, `Option (I64 -> I64)`, `List Action`).
//!
//! Every test goes through `common::drive`, so it tests both the Rust seed
//! compiler and the self-hosted Stage 3 compiler via
//! `tooling/run_stage_targets.py --stage 3 closure_in_data`. Every execution
//! runs under `CINCH_LEAK_CHECK=1` and `CINCH_HEAP_LIMIT=2G`.

mod common;
use cinch::driver::Mode;
use std::path::Path;
use std::process::Command;

fn program_units(text: &str) -> Vec<&str> {
    text.split("\ndefine ")
        .filter(|d| {
            d.lines().next().is_some_and(|header| {
                header.contains("@\"Main.") || header.contains("@\"cinch.typed.m.Main.")
            })
        })
        .collect()
}

fn build_run_and_check_ir(tag: &str, source: &str) -> String {
    let dir = common::project(tag, &[("Main.cinch", source)]);
    let exe = dir.join("main");
    let code = common::drive(Mode::Build, &dir, "Main.cinch", Some(exe.clone()))
        .unwrap_or_else(|e| panic!("{tag}: build failed: {e}"));
    assert_eq!(code, 0, "{tag}: build exit code");

    let out = Command::new(&exe)
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "2G")
        .output()
        .expect("run built program");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        out.status.code(),
        Some(42),
        "{tag}: unexpected exit status; stderr:\n{stderr}"
    );
    assert!(
        stderr.contains("cinch-leak: live=0 immortal=0 leaked=0"),
        "{tag}: expected zero leaks; stderr:\n{stderr}"
    );

    let ll = dir.join("main.ll");
    let ir_code = common::drive(Mode::EmitIr, &dir, "Main.cinch", Some(ll.clone()))
        .unwrap_or_else(|e| panic!("{tag}: emit-ir failed: {e}"));
    assert_eq!(ir_code, 0, "{tag}: emit-ir exit code");
    let ir = std::fs::read_to_string(&ll).expect("read emitted IR");
    common::cleanup(&dir);
    ir
}

fn assert_no_indirect_apply(tag: &str, ir: &str) {
    let units = program_units(ir);
    assert!(!units.is_empty(), "{tag}: expected Main.* units in emitted IR");
    for unit in units {
        // Ignore the `.app` / `.tapp` apply stubs themselves (which may exist if
        // a closure block is constructed to store in a list); check that no
        // user function or specialized loop invokes `@__apply` indirectly.
        let header = unit.lines().next().unwrap_or("");
        if header.contains(".app\"(") || header.contains(".tapp\"(") {
            continue;
        }
        assert!(
            !unit.contains("@__apply"),
            "{tag}: unexpected indirect @__apply in unit:\n{unit}"
        );
    }
}

#[test]
fn capturing_closures_in_record_eliminate_apply() {
    let source = r#"module Main where
  data Hooks where
    Hooks :: (I64 -> I64) -> (I64 -> I64) -> Hooks
  run :: Hooks -> I64 -> I64 -> I64
  run h i acc = if i == 0 then acc else case h of
    Hooks before after -> run h (wrapping-sub-i64 i 1) (after (before acc))
  start :: I64 -> I64
  start d = run (Hooks (\x -> wrapping-add-i64 x d) (\x -> wrapping-sub-i64 x d)) 1000 42
  main :: Int
  main = int-from-i64 (start 7)
"#;
    let ir = build_run_and_check_ir("cid-hooks-capturing", source);
    assert_no_indirect_apply("cid-hooks-capturing", &ir);
}

#[test]
fn factory_constructed_record_of_closures_eliminates_apply() {
    let source = r#"module Main where
  data Hooks where
    Hooks :: (I64 -> I64) -> (I64 -> I64) -> Hooks
  make-hooks :: I64 -> Hooks
  make-hooks d = Hooks (\x -> wrapping-add-i64 x d) (\x -> wrapping-sub-i64 x d)
  run :: Hooks -> I64 -> I64 -> I64
  run h i acc = if i == 0 then acc else case h of
    Hooks before after -> run h (wrapping-sub-i64 i 1) (after (before acc))
  main :: Int
  main = int-from-i64 (run (make-hooks 13) 500 42)
"#;
    let ir = build_run_and_check_ir("cid-hooks-factory", source);
    assert_no_indirect_apply("cid-hooks-factory", &ir);
}

#[test]
fn stateful_adt_rebuilding_loop_ties_recursive_knot() {
    let source = r#"module Main where
  data Stepper where
    Stepper :: I64 -> (I64 -> I64) -> Stepper
  go :: Stepper -> I64 -> I64
  go st n = case st of
    Stepper cur f ->
      if n == 0 then cur else go (Stepper (f cur) f) (wrapping-sub-i64 n 1)
  start :: I64 -> I64
  start d = go (Stepper 2 (\x -> wrapping-add-i64 x d)) 10
  main :: Int
  main = int-from-i64 (start 4)
"#;
    let ir = build_run_and_check_ir("cid-stepper-loop", source);
    assert_no_indirect_apply("cid-stepper-loop", &ir);
}

#[test]
fn branch_selected_record_of_closures_splits_and_specialises() {
    let source = r#"module Main where
  data Hooks where
    Hooks :: (I64 -> I64) -> (I64 -> I64) -> Hooks
  run :: Hooks -> I64 -> I64 -> I64
  run h i acc = if i == 0 then acc else case h of
    Hooks before after -> run h (wrapping-sub-i64 i 1) (after (before acc))
  choose :: Bool -> I64 -> I64
  choose flag d =
    let h = if flag then Hooks (\x -> wrapping-add-i64 x d) (\x -> wrapping-sub-i64 x 1) else Hooks (\x -> wrapping-add-i64 x 1) (\x -> wrapping-add-i64 x d) in
    run h 10 2
  main :: Int
  main = int-from-i64 (choose True 5)
"#;
    let ir = build_run_and_check_ir("cid-branch-hooks", source);
    assert_no_indirect_apply("cid-branch-hooks", &ir);
}

#[test]
fn singleton_capturing_closure_in_list_devirtualizes() {
    let source = r#"module Main where
  build-ops :: I64 -> I64 -> List (I64 -> I64)
  build-ops n d =
    if n == 0 then Nil else Cons (\x -> wrapping-add-i64 x d) (build-ops (wrapping-sub-i64 n 1) d)
  apply-all :: List (I64 -> I64) -> I64 -> I64
  apply-all fs acc = case fs of
    Nil -> acc
    Cons f rest -> apply-all rest (f acc)
  main :: Int
  main = int-from-i64 (apply-all (build-ops 10 4) 2)
"#;
    let ir = build_run_and_check_ir("cid-list-singleton", source);
    assert_no_indirect_apply("cid-list-singleton", &ir);
}

#[test]
fn multi_lambda_list_with_scalar_and_counted_captures_devirtualizes() {
    // Three distinct closures in one `List (I64 -> I64)`:
    // 1. Capturing an uncounted scalar `I64`
    // 2. Capturing a heap-allocated counted `String`
    // 3. A top-level / partial-application function
    let source = r#"module Main where
  add-by :: I64 -> I64 -> I64
  add-by k x = wrapping-add-i64 x k
  str-len-i64 :: String -> I64
  str-len-i64 s = let n = string-length s in if n <= 1000 then nat-to-i64 n else 0
  build-ops :: I64 -> I64 -> String -> List (I64 -> I64)
  build-ops n d s =
    if n == 0 then Nil
    else if n == 1 then Cons (\x -> wrapping-add-i64 x d) (build-ops (wrapping-sub-i64 n 1) d s)
    else if n == 2 then Cons (\x -> wrapping-add-i64 x (str-len-i64 s)) (build-ops (wrapping-sub-i64 n 1) d s)
    else Cons (add-by 5) (build-ops (wrapping-sub-i64 n 1) d s)
  apply-all :: List (I64 -> I64) -> I64 -> I64
  apply-all fs acc = case fs of
    Nil -> acc
    Cons f rest -> apply-all rest (f acc)
  main :: Int
  main =
    let s = string-concat "hello" "world!" in
    int-from-i64 (apply-all (build-ops 4 10 s) 11)
"#;
    // 11 + 5 (n=4) + 5 (n=3) + 11 (n=2, len "helloworld!") + 10 (n=1) = 42
    let ir = build_run_and_check_ir("cid-list-multi", source);
    let apply_all = program_units(&ir)
        .into_iter()
        .find(|u| {
            u.lines().next().is_some_and(|h| {
                h.contains("@\"Main.apply-all") || h.contains("@\"cinch.typed.m.Main.apply$2dall")
            })
        })
        .expect("Main.apply-all emitted");
    assert!(
        !apply_all.contains("@__apply"),
        "cid-list-multi: Main.apply-all must devirtualize all three closures:\n{apply_all}"
    );
}

#[test]
fn custom_recursive_adt_and_option_of_closures_devirtualize() {
    let source = r#"module Main where
  data Action where
    Noop :: Action
    Step :: (I64 -> I64) -> Action
    MaybeStep :: Option (I64 -> I64) -> Action
  str-len-i64 :: String -> I64
  str-len-i64 s = let n = string-length s in if n <= 1000 then nat-to-i64 n else 0
  build-actions :: I64 -> I64 -> String -> List Action
  build-actions n d s =
    if n == 0 then Nil
    else if n == 1 then Cons (Step (\x -> wrapping-add-i64 x d)) (build-actions 0 d s)
    else if n == 2 then Cons (MaybeStep (Some (\x -> wrapping-add-i64 x (str-len-i64 s)))) (build-actions 1 d s)
    else Cons Noop (build-actions (wrapping-sub-i64 n 1) d s)
  step-action :: Action -> I64 -> I64
  step-action act acc = case act of
    Noop -> acc
    Step f -> f acc
    MaybeStep mf -> case mf of
      None -> acc
      Some f -> f acc
  run-actions :: List Action -> I64 -> I64
  run-actions xs acc = case xs of
    Nil -> acc
    Cons act rest -> run-actions rest (step-action act acc)
  main :: Int
  main =
    let s = string-concat "cinch" "lang" in
    int-from-i64 (run-actions (build-actions 4 20 s) 13)
"#;
    // 13 + 0 (n=4) + 0 (n=3) + 9 (n=2, len "cinchlang") + 20 (n=1) = 42
    let ir = build_run_and_check_ir("cid-adt-actions", source);
    assert_no_indirect_apply("cid-adt-actions", &ir);
}

#[test]
fn counted_closure_reused_twice_from_list_is_leak_free() {
    let source = r#"module Main where
  str-len-i64 :: String -> I64
  str-len-i64 s = let n = string-length s in if n <= 1000 then nat-to-i64 n else 0
  build-ops :: I64 -> String -> List (I64 -> I64)
  build-ops n s =
    if n == 0 then Nil
    else if n == 1 then Cons (\x -> wrapping-add-i64 x (str-len-i64 s)) (build-ops 0 s)
    else Cons (\x -> wrapping-add-i64 x 5) (build-ops (wrapping-sub-i64 n 1) s)
  apply-twice-all :: List (I64 -> I64) -> I64 -> I64
  apply-twice-all fs acc = case fs of
    Nil -> acc
    Cons f rest -> apply-twice-all rest (f (f acc))
  main :: Int
  main =
    let s = string-concat "abc" "defg" in
    int-from-i64 (apply-twice-all (build-ops 3 s) 8)
"#;
    // n=3: +5+5 = +10; n=2: +5+5 = +10; n=1: +7+7 = +14; 8 + 10 + 10 + 14 = 42
    let ir = build_run_and_check_ir("cid-list-reused", source);
    assert_no_indirect_apply("cid-list-reused", &ir);
}
