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

#[test]
fn distinct_fn_id_dispatch_omits_env_len_load_and_zero_cap_is_static() {
    let source = r#"module Main where
  pick-zero-cap :: I64 -> (I64 -> I64)
  pick-zero-cap k =
    if k == 0 then (\x -> wrapping-add-i64 x 1)
    else (\x -> wrapping-add-i64 x 2)
  build-zero-ops :: I64 -> List (I64 -> I64)
  build-zero-ops n =
    if n == 0 then Nil
    else Cons (pick-zero-cap (wrapping-sub-i64 n 1)) (build-zero-ops (wrapping-sub-i64 n 1))
  apply-all :: List (I64 -> I64) -> I64 -> I64
  apply-all fs acc = case fs of
    Nil -> acc
    Cons f rest -> apply-all rest (f acc)
  main :: Int
  main = int-from-i64 (apply-all (build-zero-ops 4) 35)
"#;
    // n=4 -> +2, n=3 -> +2, n=2 -> +2, n=1 -> +1 => 35 + 7 = 42
    let ir = build_run_and_check_ir("cid-distinct-zerocap", source);
    assert_no_indirect_apply("cid-distinct-zerocap", &ir);
    if let Some(picker) = program_units(&ir)
        .into_iter()
        .find(|u| {
            u.lines().next().is_some_and(|h| {
                h.contains("@\"Main.pick-zero-cap") || h.contains("@\"cinch.typed.m.Main.pick$2dzero$2dcap")
            })
        })
    {
        assert!(
            !picker.contains("@cinch_alloc"),
            "cid-distinct-zerocap: zero-capture closures must use static blocks, not cinch_alloc:\n{picker}"
        );
    } else {
        for unit in program_units(&ir) {
            let header = unit.lines().next().unwrap_or("");
            if !header.contains(".app\"(") && !header.contains(".tapp\"(") {
                assert!(
                    !unit.contains(".app\"") && !unit.contains(".clo#h"),
                    "cid-distinct-zerocap: inlined enum web should not reference .app\" or .clo#h:\n{unit}"
                );
            }
        }
    }
    let apply_all = program_units(&ir)
        .into_iter()
        .find(|u| {
            u.lines().next().is_some_and(|h| {
                h.contains("@\"Main.apply-all") || h.contains("@\"cinch.typed.m.Main.apply$2dall")
            })
        })
        .expect("Main.apply-all emitted");
    assert!(
        !apply_all.contains(", i64 2\n") && !apply_all.contains(", i64 16\n"),
        "cid-distinct-zerocap: distinct fn_id ClosureIs must skip word-2 env_len load:\n{apply_all}"
    );
}

#[test]
fn borrowed_closure_env_avoids_dup_drop_on_borrowed_capture() {
    let source = r#"module Main where
  read-str-score :: String -> I64 -> I64
  read-str-score s acc =
    let n = string-length s in
    if n <= 1000 then wrapping-add-i64 acc (nat-to-i64 n) else acc
  build-ops :: I64 -> String -> List (I64 -> I64)
  build-ops n s =
    if n == 0 then Nil
    else if n == 1 then Cons (\x -> read-str-score s x) (build-ops 0 s)
    else Cons (\x -> wrapping-add-i64 x (read-str-score s 1)) (build-ops (wrapping-sub-i64 n 1) s)
  apply-all :: List (I64 -> I64) -> I64 -> I64
  apply-all fs acc = case fs of
    Nil -> acc
    Cons f rest -> apply-all rest (f acc)
  main :: Int
  main =
    let s = string-concat "hello" "world" in
    int-from-i64 (apply-all (build-ops 2 s) 21)
"#;
    // n=2: +10+1 = +11; n=1: +10 => 21 + 11 + 10 = 42
    let ir = build_run_and_check_ir("cid-borrow-env", source);
    assert_no_indirect_apply("cid-borrow-env", &ir);
    let apply_all = program_units(&ir)
        .into_iter()
        .find(|u| {
            u.lines().next().is_some_and(|h| {
                h.contains("@\"Main.apply-all") || h.contains("@\"cinch.typed.m.Main.apply$2dall")
            })
        })
        .expect("Main.apply-all emitted");
    assert!(
        !apply_all.contains("cinch.rc.dup") && !apply_all.contains("@cinch_dup"),
        "cid-borrow-env: borrowed ClosureEnv should not dup captured String in apply-all:\n{apply_all}"
    );
}

#[test]
fn guarded_open_with_devirt_handles_mixed_known_and_unknown_closure() {
    let source = r#"module Main where
  foreign import ccall "cinch.runtime.arrayReplicate"
    arr-fill :: forall a. Nat -> a -> Array a
  foreign import ccall "cinch.runtime.arrayGet"
    arr-get :: forall a. Array a -> Nat -> Option a
  run-with :: Bool -> Array (I64 -> I64) -> I64 -> I64
  run-with use-known arr x =
    let f = if use-known then (\y -> wrapping-add-i64 y 20) else (case arr-get arr 0 of Some g -> g; None -> (\y -> y)) in
    f x
  main :: Int
  main =
    let arr = arr-fill 1 (\y -> wrapping-add-i64 y 5) in
    let a = run-with True arr 12 in
    let b = run-with False arr 5 in
    int-from-i64 (wrapping-add-i64 a b)
"#;
    // a = 12 + 20 = 32, b = 5 + 5 = 10 => 32 + 10 = 42
    let _ir = build_run_and_check_ir("cid-guarded-open", source);
}

#[test]
fn polyvariant_shared_consumer_splits_six_lambdas_across_two_sites() {
    let source = r#"module Main where
  data List a where
    Nil :: List a
    Cons :: a -> List a -> List a
  build1 :: I64 -> I64 -> List (I64 -> I64)
  build1 n k =
    if n == 0 then Nil
    else if n == 1 then Cons (\x -> wrapping-add-i64 x k) (build1 0 k)
    else if n == 2 then Cons (\x -> wrapping-add-i64 x (wrapping-add-i64 k 1)) (build1 1 k)
    else Cons (\x -> wrapping-add-i64 x (wrapping-add-i64 k 2)) (build1 2 k)
  build2 :: I64 -> I64 -> List (I64 -> I64)
  build2 n k =
    if n == 0 then Nil
    else if n == 1 then Cons (\x -> wrapping-add-i64 x (wrapping-add-i64 k 10)) (build2 0 k)
    else if n == 2 then Cons (\x -> wrapping-add-i64 x (wrapping-add-i64 k 11)) (build2 1 k)
    else Cons (\x -> wrapping-add-i64 x (wrapping-add-i64 k 15)) (build2 2 k)
  apply-all :: List (I64 -> I64) -> I64 -> I64
  apply-all fs acc = case fs of
    Nil -> acc
    Cons f rest -> apply-all rest (f acc)
  main :: Int
  main =
    let r1 = apply-all (build1 3 1) 0 in
    let r2 = apply-all (build2 3 0) 0 in
    int-from-i64 (wrapping-add-i64 r1 r2)
"#;
    // build1: 1+2+3 = 6; build2: 10+11+15 = 36 => 42
    let ir = build_run_and_check_ir("cid-poly-6", source);
    assert_no_indirect_apply("cid-poly-6", &ir);
}

#[test]
fn polyvariant_two_singleton_sites_eliminate_dispatch_branches() {
    let source = r#"module Main where
  data Wrapper where
    Wrap :: I64 -> (I64 -> I64) -> Wrapper
  fold-wrap :: I64 -> Wrapper -> I64 -> I64
  fold-wrap n w acc =
    if n == 0 then acc
    else case w of
      Wrap k f -> fold-wrap (wrapping-sub-i64 n 1) w (f (wrapping-add-i64 acc k))
  main :: Int
  main =
    let a = fold-wrap 2 (Wrap 1 (\x -> wrapping-add-i64 x 2)) 2 in
    let b = fold-wrap 2 (Wrap 1 (\x -> wrapping-mul-i64 x 2)) 7 in
    int-from-i64 (wrapping-add-i64 a b)
"#;
    // a: 2 -> (2+1)+2=5 -> (5+1)+2=8
    // b: 7 -> (7+1)*2=16 -> (16+1)*2=34
    // total = 42
    let ir = build_run_and_check_ir("cid-poly-singletons", source);
    assert_no_indirect_apply("cid-poly-singletons", &ir);
}

#[test]
fn dict_concretization_singleton_method_in_data() {
    let source = r#"module Main where
  signature Scorer a where
    score :: a -> I64 -> I64
  data ConstScorer where
    MkConst :: I64 -> ConstScorer
  implicit instance Scorer_ConstScorer :: Scorer ConstScorer where
    score s x = case s of
      MkConst k -> wrapping-add-i64 k x
  data List a where
    Nil :: List a
    Cons :: a -> List a -> List a
  build-scorers :: I64 -> ConstScorer -> List (I64 -> I64)
  build-scorers n c =
    if n == 0 then Nil
    else Cons (\x -> score c x) (build-scorers (wrapping-sub-i64 n 1) c)
  apply-all :: List (I64 -> I64) -> I64 -> I64
  apply-all fs acc = case fs of
    Nil -> acc
    Cons f rest -> apply-all rest (f acc)
  main :: Int
  main = int-from-i64 (apply-all (build-scorers 3 (MkConst 14)) 0)
"#;
    // 3 * 14 = 42
    let ir = build_run_and_check_ir("cid-dict-singleton", source);
    assert_no_indirect_apply("cid-dict-singleton", &ir);
}

#[test]
fn dict_concretization_multi_instance_in_data() {
    let source = r#"module Main where
  signature Scorer a where
    score-val :: a -> I64 -> I64
  data S1 where
    MkS1 :: I64 -> S1
  data S2 where
    MkS2 :: I64 -> S2
  data S3 where
    MkS3 :: I64 -> S3
  implicit instance Scorer_S1 :: Scorer S1 where
    score-val s x = case s of
      MkS1 k -> wrapping-add-i64 x k
  implicit instance Scorer_S2 :: Scorer S2 where
    score-val s x = case s of
      MkS2 k -> wrapping-add-i64 x (wrapping-mul-i64 k 2)
  implicit instance Scorer_S3 :: Scorer S3 where
    score-val s x = case s of
      MkS3 k -> wrapping-add-i64 x (wrapping-add-i64 k 5)
  data List a where
    Nil :: List a
    Cons :: a -> List a -> List a
  build-multi :: I64 -> List (I64 -> I64)
  build-multi n =
    if n == 0 then Nil
    else if n == 1 then Cons (score-val (MkS1 10)) (build-multi 0)
    else if n == 2 then Cons (score-val (MkS2 6)) (build-multi 1)
    else Cons (score-val (MkS3 15)) (build-multi 2)
  apply-all :: List (I64 -> I64) -> I64 -> I64
  apply-all fs acc = case fs of
    Nil -> acc
    Cons f rest -> apply-all rest (f acc)
  main :: Int
  main = int-from-i64 (apply-all (build-multi 3) 0)
"#;
    // S3: +20, S2: +12, S1: +10 => 20 + 12 + 10 = 42
    let ir = build_run_and_check_ir("cid-dict-multi", source);
    assert_no_indirect_apply("cid-dict-multi", &ir);
}

#[test]
fn web_tier2_single_obj_capture_passthrough() {
    let source = r#"module Main where
  data BoxVal where
    MkBoxVal :: I64 -> BoxVal
  add-box :: BoxVal -> I64 -> I64
  add-box b acc = case b of
    MkBoxVal k -> wrapping-add-i64 k acc
  build-ops :: I64 -> BoxVal -> List (I64 -> I64)
  build-ops n b =
    if n == 0 then Nil
    else Cons (\x -> add-box b x) (build-ops (wrapping-sub-i64 n 1) b)
  apply-all :: List (I64 -> I64) -> I64 -> I64
  apply-all fs acc = case fs of
    Nil -> acc
    Cons f rest -> apply-all rest (f acc)
  main :: Int
  main = int-from-i64 (apply-all (build-ops 3 (MkBoxVal 14)) 0)
"#;
    // 3 * 14 = 42
    let ir = build_run_and_check_ir("cid-web-tier2", source);
    assert_no_indirect_apply("cid-web-tier2", &ir);
    let build = program_units(&ir)
        .into_iter()
        .find(|u| {
            u.lines().next().is_some_and(|h| {
                h.contains("@\"Main.build-ops") || h.contains("@\"cinch.typed.m.Main.build$2dops")
            })
        })
        .expect("Main.build-ops emitted");
    assert!(
        !build.contains(".app"),
        "cid-web-tier2: single Obj capture passthrough must not allocate a closure with .app:\n{build}"
    );
}

#[test]
fn web_tier3_captureless_multi_lambda_enum() {
    let source = r#"module Main where
  pick :: I64 -> I64 -> I64
  pick k =
    if k == 0 then (\x -> wrapping-add-i64 x 1)
    else if k == 1 then (\x -> wrapping-add-i64 x 5)
    else (\x -> wrapping-mul-i64 x 2)
  build-ops :: I64 -> List (I64 -> I64)
  build-ops n =
    if n == 0 then Nil
    else Cons (pick (wrapping-sub-i64 n 1)) (build-ops (wrapping-sub-i64 n 1))
  apply-all :: List (I64 -> I64) -> I64 -> I64
  apply-all fs acc = case fs of
    Nil -> acc
    Cons f rest -> apply-all rest (f acc)
  main :: Int
  main = int-from-i64 (apply-all (build-ops 3) 18)
"#;
    // list = [k=2 (*2), k=1 (+5), k=0 (+1)] => ((18 * 2) + 5) + 1 = 42
    let ir = build_run_and_check_ir("cid-web-tier3", source);
    assert_no_indirect_apply("cid-web-tier3", &ir);
    if let Some(pick_u) = program_units(&ir)
        .into_iter()
        .find(|u| {
            u.lines().next().is_some_and(|h| {
                h.contains("@\"Main.pick") || h.contains("@\"cinch.typed.m.Main.pick")
            })
        })
    {
        assert!(
            !pick_u.contains("@cinch_alloc") && !pick_u.contains(".app"),
            "cid-web-tier3: captureless multi-lambda web should lower to static enum constructors:\n{pick_u}"
        );
    } else {
        for unit in program_units(&ir) {
            let header = unit.lines().next().unwrap_or("");
            if !header.contains(".app\"(") && !header.contains(".tapp\"(") {
                assert!(
                    !unit.contains(".app\"") && !unit.contains(".clo#h"),
                    "cid-web-tier3: inlined captureless multi-lambda web should not reference .app\" or .clo#h:\n{unit}"
                );
            }
        }
    }
}

#[test]
fn web_tier4_capturing_multi_lambda_compact_adt() {
    let source = r#"module Main where
  data TagBox where
    MkTag :: I64 -> TagBox
  build-ops :: I64 -> I64 -> List (I64 -> I64)
  build-ops n k =
    if n == 0 then Nil
    else if n == 1 then Cons (\x -> wrapping-add-i64 x (wrapping-mul-i64 k 3)) (build-ops 0 k)
    else if n == 2 then Cons (\x -> wrapping-add-i64 x (wrapping-add-i64 k 10)) (build-ops 1 k)
    else Cons (\x -> wrapping-mul-i64 x 2) (build-ops 2 k)
  apply-all :: List (I64 -> I64) -> I64 -> I64
  apply-all fs acc = case fs of
    Nil -> acc
    Cons f rest -> apply-all rest (f acc)
  main :: Int
  main = int-from-i64 (apply-all (build-ops 3 5) 6)
"#;
    // n=3: 6*2=12; n=2: 12+(5+10)=27; n=1: 27+(5*3)=42
    let ir = build_run_and_check_ir("cid-web-tier4", source);
    assert_no_indirect_apply("cid-web-tier4", &ir);
    let build = program_units(&ir)
        .into_iter()
        .find(|u| {
            u.lines().next().is_some_and(|h| {
                h.contains("@\"Main.build-ops") || h.contains("@\"cinch.typed.m.Main.build$2dops")
            })
        })
        .expect("Main.build-ops emitted");
    assert!(
        !build.contains(".app"),
        "cid-web-tier4: compact ADT closure web should not emit .app closure allocations:\n{build}"
    );
}

#[test]
fn opt_phase5_dead_and_const_capture_pruning() {
    let source = r#"module Main where
  apply-add :: I64 -> I64 -> I64 -> I64 -> I64
  apply-add a dead-b const-c x =
    if a < 0 then 0 else wrapping-add-i64 (wrapping-add-i64 a const-c) x
  build-ops :: I64 -> I64 -> List (I64 -> I64)
  build-ops n k =
    if n == 0 then Nil
    else if n == 1 then Cons (apply-add k n 10) (build-ops 0 k)
    else Cons (\x -> wrapping-mul-i64 x 2) (build-ops 1 k)
  apply-all :: List (I64 -> I64) -> I64 -> I64
  apply-all fs acc = case fs of
    Nil -> acc
    Cons f rest -> apply-all rest (f acc)
  main :: Int
  main = int-from-i64 (apply-all (build-ops 2 6) 13)
"#;
    // n=2: 13*2 = 26; n=1: 26 + (6 + 10) = 42
    let ir = build_run_and_check_ir("cid-p5-prune", source);
    assert_no_indirect_apply("cid-p5-prune", &ir);
    for unit in program_units(&ir) {
        let header = unit.lines().next().unwrap_or("");
        if !header.contains(".app\"(") && !header.contains(".tapp\"(") {
            assert!(
                !unit.contains(".app\""),
                "cid-p5-prune: specialized web must not reference .app\":\n{unit}"
            );
        }
    }
}

#[test]
fn opt_phase5_caller_provided_env() {
    let source = r#"module Main where
  add-step :: I64 -> I64 -> I64 -> I64
  add-step k scale x = wrapping-add-i64 (wrapping-mul-i64 k scale) x
  apply-twice :: (I64 -> I64) -> I64 -> I64
  apply-twice f x = f (f x)
  main :: Int
  main =
    let k = 8 in
    let step = add-step k 2 in
    let res1 = step 4 in
    int-from-i64 (apply-twice step (wrapping-sub-i64 res1 10))
"#;
    // k=8, scale=2 => +16. res1 = 4+16 = 20. res1-10 = 10. apply-twice step 10 = 10+16+16 = 42
    let ir = build_run_and_check_ir("cid-p5-caller-env", source);
    assert_no_indirect_apply("cid-p5-caller-env", &ir);
    for unit in program_units(&ir) {
        let header = unit.lines().next().unwrap_or("");
        if !header.contains(".app\"(") && !header.contains(".tapp\"(") {
            assert!(
                !unit.contains(".app\""),
                "cid-p5-caller-env: caller-provided env substitution must not leave .app\":\n{unit}"
            );
        }
    }
}

#[test]
fn opt_phase5_curried_over_and_under_applied() {
    let source = r#"module Main where
  add3 :: I64 -> I64 -> I64 -> I64
  add3 a b c = wrapping-add-i64 a (wrapping-add-i64 b c)
  make-curried :: I64 -> (I64 -> I64 -> I64)
  make-curried k = \x -> (\y -> wrapping-add-i64 k (wrapping-add-i64 x y))
  build-partial :: I64 -> I64 -> List (I64 -> I64 -> I64)
  build-partial n a =
    if n == 0 then Nil
    else Cons (add3 a) (build-partial (wrapping-sub-i64 n 1) a)
  build-over :: I64 -> I64 -> List (I64 -> I64 -> I64)
  build-over n k =
    if n == 0 then Nil
    else if n <= 2 then Cons (make-curried k) (build-over (wrapping-sub-i64 n 1) k)
    else Cons (\a b -> wrapping-add-i64 k (wrapping-add-i64 a b)) (build-over (wrapping-sub-i64 n 1) k)
  step-under :: List (I64 -> I64 -> I64) -> I64 -> (I64 -> I64)
  step-under fs b = case fs of
    Nil -> \c -> c
    Cons f _ -> f b
  run-over :: List (I64 -> I64 -> I64) -> I64 -> I64 -> I64
  run-over fs a b = case fs of
    Nil -> 0
    Cons f rest -> wrapping-add-i64 (f a b) (run-over rest 0 0)
  main :: Int
  main =
    let g = step-under (build-partial 1 6) 12 in
    let part1 = g 8 in
    let part2 = run-over (build-over 4 2) 5 3 in
    int-from-i64 (wrapping-add-i64 part1 part2)
"#;
    // part1 = 6 + 12 + 8 = 26. part2 = (2 + 5 + 3) + 3*(2 + 0 + 0) = 16. 26 + 16 = 42
    let ir = build_run_and_check_ir("cid-p5-curry", source);
    assert_no_indirect_apply("cid-p5-curry", &ir);
}

#[test]
fn opt_phase5_stack_allocated_closure_and_defunc_adt() {
    let source = r#"module Main where
  use-local :: I64 -> I64 -> I64 -> I64
  use-local flag a b =
    let f = if flag == 0 then (\x -> wrapping-add-i64 x a) else (\x -> wrapping-mul-i64 x b) in
    wrapping-add-i64 (f 10) (f 11)
  main :: Int
  main = int-from-i64 (wrapping-add-i64 (use-local 0 10 3) 1)
"#;
    // (10 + 10) + (11 + 10) + 1 = 42
    let ir = build_run_and_check_ir("cid-p5-stack", source);
    assert_no_indirect_apply("cid-p5-stack", &ir);
}

#[test]
fn opt_phase6_high_cardinality_switch_web() {
    let source = r#"module Main where
  build-six :: I64 -> I64 -> List (I64 -> I64)
  build-six n k =
    if n <= 0 then Nil
    else
      let rem = wrapping-sub-i64 n 1 in
      let fn-n = (if n == 1 then (\x -> wrapping-add-i64 x k) else if n == 2 then (\x -> wrapping-add-i64 (wrapping-mul-i64 x 2) k) else if n == 3 then (\x -> wrapping-sub-i64 x k) else if n == 4 then (\x -> wrapping-add-i64 x (wrapping-mul-i64 k 2)) else if n == 5 then (\x -> wrapping-add-i64 x 5) else (\x -> wrapping-add-i64 x 7)) in
      Cons fn-n (build-six rem k)
  apply-all :: List (I64 -> I64) -> I64 -> I64
  apply-all fs acc = case fs of
    Nil -> acc
    Cons f rest -> apply-all rest (wrapping-add-i64 acc (f 1))
  main :: Int
  main = int-from-i64 (wrapping-add-i64 (apply-all (build-six 6 3) 0) 14)
"#;
    // (1+3) + (2+3) + (1-3) + (1+6) + (1+5) + (1+7) + 14 = 28 + 14 = 42
    let ir = build_run_and_check_ir("cid-p6-high-card", source);
    assert_no_indirect_apply("cid-p6-high-card", &ir);
}

#[test]
fn opt_phase6_const_and_dead_obj_capture_pruning() {
    let source = r#"module Main where
  import Data.String (string-compare, string-byte-length, pack)
  build :: I64 -> String -> String -> List (I64 -> I64)
  build n live-s dead-s =
    if n <= 0 then Nil
    else if n == 2 then
      Cons (\x -> wrapping-add-i64 (wrapping-mul-i64 0 (if string-compare dead-s "x" == 0 then 1 else 2)) (wrapping-add-i64 x (wrapping-add-i64 n (if string-byte-length live-s == 5 then 5 else 0)))) (build (wrapping-sub-i64 n 1) live-s dead-s)
    else
      Cons (\x -> wrapping-sub-i64 x n) (build (wrapping-sub-i64 n 1) live-s dead-s)
  eval :: List (I64 -> I64) -> I64 -> I64
  eval fs acc = case fs of
    Nil -> acc
    Cons f rest -> eval rest (wrapping-add-i64 acc (f 10))
  main :: Int
  main =
    let live-s = "hello" in
    let dead-s = pack ['a', 'b', 'c'] in
    int-from-i64 (wrapping-add-i64 (eval (build 2 live-s dead-s) 0) 16)
"#;
    // (10 + 2 + 5) + (10 - 1) + 16 = 17 + 9 + 16 = 42
    let ir = build_run_and_check_ir("cid-p6-const-dead-obj", source);
    assert_no_indirect_apply("cid-p6-const-dead-obj", &ir);
}

#[test]
fn opt_phase6_duplicate_capture_dedup() {
    let source = r#"module Main where
  use-dup :: I64 -> I64 -> I64 -> I64
  use-dup a b x = wrapping-add-i64 x (wrapping-add-i64 a b)
  build :: I64 -> I64 -> List (I64 -> I64)
  build n v =
    if n <= 0 then Nil
    else if n == 1 then Cons (use-dup v v) (build 0 v)
    else Cons (\x -> wrapping-add-i64 x v) (build (wrapping-sub-i64 n 1) v)
  eval :: List (I64 -> I64) -> I64 -> I64
  eval fs acc = case fs of
    Nil -> acc
    Cons f rest -> eval rest (wrapping-add-i64 acc (f 5))
  main :: Int
  main = int-from-i64 (eval (build 2 11) (wrapping-sub-i64 0 1))
"#;
    // -1 + (5 + 11) + (5 + 11 + 11) = -1 + 16 + 27 = 42
    let ir = build_run_and_check_ir("cid-p6-dup", source);
    assert_no_indirect_apply("cid-p6-dup", &ir);
}

#[test]
fn opt_phase6_nested_product_flattening() {
    let source = r#"module Main where
  data Pair where
    MkPair :: I64 -> I64 -> Pair
  add-pair :: Pair -> I64 -> I64
  add-pair p x = case p of
    MkPair a b -> wrapping-add-i64 x (wrapping-add-i64 a b)
  build :: I64 -> Pair -> List (I64 -> I64)
  build n p =
    if n <= 0 then Nil
    else if n == 1 then Cons (add-pair p) (build 0 p)
    else Cons (\x -> wrapping-sub-i64 x 1) (build (wrapping-sub-i64 n 1) p)
  eval :: List (I64 -> I64) -> I64 -> I64
  eval fs acc = case fs of
    Nil -> acc
    Cons f rest -> eval rest (wrapping-add-i64 acc (f 10))
  main :: Int
  main =
    let p = MkPair 12 11 in
    int-from-i64 (eval (build 2 p) 0)
"#;
    // (10 - 1) + (10 + 12 + 11) = 9 + 33 = 42
    let ir = build_run_and_check_ir("cid-p6-flat", source);
    assert_no_indirect_apply("cid-p6-flat", &ir);
}

#[test]
fn opt_phase6_lss_stats_manifest() {
    let source = r#"module Main where
  build :: I64 -> I64 -> List (I64 -> I64)
  build n k =
    if n <= 0 then Nil
    else if n == 1 then Cons (\x -> wrapping-add-i64 x k) (build 0 k)
    else if n == 2 then Cons (\x -> wrapping-add-i64 x (wrapping-mul-i64 k 2)) (build 1 k)
    else Cons (\x -> wrapping-sub-i64 x k) (build (wrapping-sub-i64 n 1) k)
  eval :: List (I64 -> I64) -> I64 -> I64
  eval fs acc = case fs of
    Nil -> acc
    Cons f rest -> eval rest (wrapping-add-i64 acc (f 10))
  main :: Int
  main = int-from-i64 (wrapping-add-i64 (eval (build 3 3) 0) 6)
"#;
    // (10 - 3) + (10 + 6) + (10 + 3) + 6 = 7 + 16 + 13 + 6 = 42
    let dir = common::project("cid-p6-stats", &[("Main.cinch", source)]);
    let exe = dir.join("main");
    let code = common::drive(Mode::Build, &dir, "Main.cinch", Some(exe.clone()))
        .unwrap_or_else(|e| panic!("cid-p6-stats: build failed: {e}"));
    assert_eq!(code, 0, "cid-p6-stats: build exit code");
    let out = Command::new(&exe)
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "2G")
        .output()
        .expect("run built program");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(42), "cid-p6-stats: exit status; stderr:\n{stderr}");
    assert!(stderr.contains("cinch-leak: live=0 immortal=0 leaked=0"), "cid-p6-stats: leaks:\n{stderr}");

    if let Some(fe) = common::external_frontend::configured().expect("frontend check") {
        let out_ll = dir.join("lss-stats.ll");
        let mut cmd = Command::new(&fe.compiler);
        cmd.arg("--emit-ir").arg("--lss-stats")
            .arg("--interfaces").arg(&fe.interfaces);
        if let Some(objects) = std::env::var_os("CINCH_TEST_OBJECTS") {
            cmd.arg("--objects").arg(objects);
        }
        cmd.arg(dir.join("Main.cinch")).arg(&out_ll);
        let stats_out = cmd.output().expect("run stage3 --lss-stats");
        let stdout = String::from_utf8_lossy(&stats_out.stdout);
        let serr = String::from_utf8_lossy(&stats_out.stderr);
        assert!(stats_out.status.success(), "cid-p6-stats: --lss-stats failed: stdout={stdout}\nstderr={serr}");
        assert!(
            stdout.contains("lss stats: devirt=1")
                && stdout.contains("adt=1")
                && stdout.contains("remaining_apply="),
            "cid-p6-stats: expected Stage 3 --lss-stats summary, got:\n{stdout}"
        );
        let ir = std::fs::read_to_string(&out_ll).expect("read --lss-stats IR");
        assert_no_indirect_apply("cid-p6-stats", &ir);
    } else {
        let manifest_path = dir.join("build").join("Main.manifest.json");
        let manifest = std::fs::read_to_string(&manifest_path)
            .unwrap_or_else(|e| panic!("read {}: {e}", manifest_path.display()));
        assert!(
            manifest.contains("\"lss\"") && manifest.contains("\"devirtualized_calls\"") && manifest.contains("\"remaining_indirect_apply\":0"),
            "cid-p6-stats: expected simplifier.lss telemetry in manifest:\n{manifest}"
        );
    }
    common::cleanup(&dir);
}

#[test]
fn opt_phase7_unboxed_raw_passthrough_web() {
    let source = r#"module Main where
  step-loop :: I64 -> I64 -> (I64 -> I64)
  step-loop n k =
    if n == 0 then (\x -> wrapping-add-i64 x k)
    else step-loop (wrapping-sub-i64 n 1) (wrapping-add-i64 k n)
  apply-twice :: (I64 -> I64) -> I64 -> I64
  apply-twice f x = f (f x)
  main :: Int
  main =
    let f = step-loop 4 11 in
    int-from-i64 (apply-twice f 0)
"#;
    let ir = build_run_and_check_ir("cid-p7-raw-pass", source);
    assert_no_indirect_apply("cid-p7-raw-pass", &ir);
    for unit in program_units(&ir) {
        let header = unit.lines().next().unwrap_or("");
        if !header.contains(".app\"(") && !header.contains(".tapp\"(") {
            assert!(
                !unit.contains("@cinch_alloc") && !unit.contains(".app\"") && !unit.contains("#Defunc$"),
                "cid-p7-raw-pass: monomorphic raw passthrough web must eliminate allocs, .app, and #Defunc$:\n{unit}"
            );
        }
    }
}

#[test]
fn opt_phase7_unboxed_raw_enum_tag_web() {
    let source = r#"module Main where
  pick :: I64 -> (I64 -> I64)
  pick k =
    if k == 0 then (\x -> wrapping-add-i64 x 6)
    else if k == 1 then (\x -> wrapping-mul-i64 x 3)
    else (\x -> wrapping-add-i64 x 2)
  loop-pick :: I64 -> I64 -> I64
  loop-pick n acc =
    if n == 0 then acc
    else
      let f = pick (wrapping-sub-i64 n 1) in
      loop-pick (wrapping-sub-i64 n 1) (f acc)
  main :: Int
  main = int-from-i64 (loop-pick 3 10)
"#;
    let ir = build_run_and_check_ir("cid-p7-raw-enum", source);
    assert_no_indirect_apply("cid-p7-raw-enum", &ir);
    for unit in program_units(&ir) {
        let header = unit.lines().next().unwrap_or("");
        if !header.contains(".app\"(") && !header.contains(".tapp\"(") {
            assert!(
                !unit.contains("@cinch_alloc") && !unit.contains(".app\"") && !unit.contains("#Defunc$"),
                "cid-p7-raw-enum: monomorphic enum tag web must lower to raw i64 tags without #Defunc$ or allocs:\n{unit}"
            );
        }
    }
}

#[test]
fn opt_phase7_frame_stack_allocated_raw_closure() {
    let source = r#"module Main where
  foreign import ccall "cinch.runtime.arrayReplicate"
    arr-fill :: forall a. Nat -> a -> Array a
  foreign import ccall "cinch.runtime.arrayGet"
    arr-get :: forall a. Array a -> Nat -> Option a
  apply-mixed :: I64 -> (I64 -> I64) -> I64 -> I64
  apply-mixed n f x =
    if n <= 0 then x
    else
      let res = f x in
      wrapping-add-i64 0 (apply-mixed (wrapping-sub-i64 n 1) (\z -> z) res)
  call-with-msg :: I64 -> String -> I64 -> I64 -> I64
  call-with-msg steps msg extra k =
    if steps <= 0 then 0
    else
      let slen = string-length msg in
      let g = (\y -> wrapping-add-i64 y (wrapping-add-i64 (if slen <= 1000 then nat-to-i64 slen else 0) extra)) in
      let r = apply-mixed steps g k in
      wrapping-add-i64 (wrapping-add-i64 r 1) (call-with-msg (wrapping-sub-i64 steps 1) msg extra k)
  main :: Int
  main =
    let dyn = case arr-get (arr-fill 1 (1 :: I64)) 0 of Some v -> v; None -> 0 in
    let arr = arr-fill 1 (\y -> wrapping-add-i64 y 5) in
    let fallback = case arr-get arr 0 of Some h -> apply-mixed dyn h 5; None -> 0 in
    let s = string-concat "hello" "world!" in
    int-from-i64 (wrapping-add-i64 (call-with-msg dyn s 10 10) fallback)
"#;
    let ir = build_run_and_check_ir("cid-p7-frame-clo", source);
    let caller = program_units(&ir)
        .into_iter()
        .find(|u| {
            u.lines().next().is_some_and(|h| {
                h.contains("call-with-msg") || h.contains("call$2dwith$2dmsg")
            })
        })
        .unwrap_or_else(|| panic!("Main.call-with-msg emitted; units:\n{}", program_units(&ir).iter().filter_map(|u| u.lines().next()).collect::<Vec<_>>().join("\n")));
    assert!(
        !caller.contains("@cinch_alloc") && (caller.contains("@cinch_frame_release") || caller.contains("alloca")),
        "cid-p7-frame-clo: non-escaping single-use raw closure must be frame-stack allocated instead of @cinch_alloc:\n{caller}"
    );
}

#[test]
fn opt_phase8_continuation_contification() {
    let source = r#"module Main where
  foreign import ccall "cinch.runtime.arrayReplicate"
    arr-fill :: forall a. Nat -> a -> Array a
  foreign import ccall "cinch.runtime.arrayGet"
    arr-get :: forall a. Array a -> Nat -> Option a
  cps-sum :: I64 -> I64 -> (I64 -> I64) -> I64
  cps-sum n acc k =
    if n <= 0 then k acc
    else cps-sum (wrapping-sub-i64 n 1) (wrapping-add-i64 acc n) k
  #[inline(never)]
  pick-k :: I64 -> I64 -> (I64 -> I64)
  pick-k mode offset =
    if mode == 0 then (\res -> wrapping-add-i64 res offset)
    else if mode == 1 then (\res -> wrapping-mul-i64 res 2)
    else (\res -> wrapping-add-i64 res 1)
  run-both :: I64 -> I64 -> I64 -> I64
  run-both mode n offset = cps-sum n 0 (pick-k mode offset)
  main :: Int
  main =
    let dyn = case arr-get (arr-fill 1 (4 :: I64)) 0 of Some v -> v; None -> 0 in
    let m0 = wrapping-sub-i64 dyn 4 in
    let m1 = wrapping-sub-i64 dyn 3 in
    int-from-i64 (wrapping-add-i64 (run-both m0 dyn 12) (run-both m1 dyn 12))
"#;
    let ir = build_run_and_check_ir("cid-p8-contify", source);
    assert_no_indirect_apply("cid-p8-contify", &ir);
    assert!(
        ir.contains("$24cont") || ir.contains("$cont"),
        "cid-p8-contify: expected contified direct-return helper `$cont` in IR:\n{ir}"
    );
    for unit in program_units(&ir) {
        let header = unit.lines().next().unwrap_or("");
        if header.contains("$cont") || header.contains("$24cont") {
            assert!(
                !unit.contains("@cinch_alloc") && !unit.contains("@__apply"),
                "cid-p8-contify: contified helper must run as direct scalar loop:\n{unit}"
            );
        }
    }
}

#[test]
fn opt_phase8_factory_1cfa_cloning() {
    let source = r#"module Main where
  foreign import ccall "cinch.runtime.arrayReplicate"
    arr-fill :: forall a. Nat -> a -> Array a
  foreign import ccall "cinch.runtime.arrayGet"
    arr-get :: forall a. Array a -> Nat -> Option a
  #[inline(never)]
  wrap-op :: (I64 -> I64) -> I64 -> (I64 -> I64)
  wrap-op inner bias = (\x -> wrapping-add-i64 (inner x) bias)
  use-a :: I64 -> I64 -> I64
  use-a a x =
    let f = wrap-op (\z -> wrapping-add-i64 z 10) a in
    f x
  use-b :: I64 -> I64 -> I64
  use-b b x =
    let f = wrap-op (\z -> wrapping-mul-i64 z 2) b in
    f x
  main :: Int
  main =
    let dyn = case arr-get (arr-fill 1 (1 :: I64)) 0 of Some v -> v; None -> 0 in
    let a = wrapping-add-i64 dyn 14 in
    let b = wrapping-add-i64 dyn 4 in
    let x = wrapping-add-i64 dyn 3 in
    int-from-i64 (wrapping-add-i64 (use-a a x) (use-b b x))
"#;
    let ir = build_run_and_check_ir("cid-p8-factory-1cfa", source);
    assert_no_indirect_apply("cid-p8-factory-1cfa", &ir);
    assert!(
        ir.contains("$24fac") || ir.contains("$fac"),
        "cid-p8-factory-1cfa: expected 1-CFA factory clone `$fac` in IR:\n{ir}"
    );
    for unit in program_units(&ir) {
        let header = unit.lines().next().unwrap_or("");
        if header.contains(".app\"(") || header.contains(".tapp\"(") || header.contains(".lam") {
            continue;
        }
        if header.contains("use$2da")
            || header.contains("use$2db")
            || header.contains("use-a")
            || header.contains("use-b")
            || header.contains("wrap$2dop$24fac")
            || header.contains("wrap-op$fac")
        {
            assert!(
                !unit.contains("@cinch_alloc") && !unit.contains("@__apply"),
                "cid-p8-factory-1cfa: 1-CFA factory cloning must separate static call sites so consumers eliminate closures:\n{unit}"
            );
        }
    }
}

#[test]
fn opt_phase9_mutual_recursive_contification() {
    let source = r#"module Main where
  foreign import ccall "cinch.runtime.arrayReplicate"
    arr-fill :: forall a. Nat -> a -> Array a
  foreign import ccall "cinch.runtime.arrayGet"
    arr-get :: forall a. Array a -> Nat -> Option a
  #[inline(never)]
  cps-even :: I64 -> I64 -> (I64 -> I64) -> I64
  #[inline(never)]
  cps-odd :: I64 -> I64 -> (I64 -> I64) -> I64
  cps-even n acc k =
    if n <= 0 then k acc
    else cps-odd (wrapping-sub-i64 n 1) (wrapping-add-i64 acc n) k
  cps-odd n acc k =
    if n <= 0 then k (wrapping-add-i64 acc 100)
    else cps-even (wrapping-sub-i64 n 1) (wrapping-add-i64 acc (wrapping-mul-i64 n 2)) k
  #[inline(never)]
  pick-k :: I64 -> I64 -> (I64 -> I64)
  pick-k mode offset =
    if mode == 0 then (\res -> wrapping-add-i64 res offset)
    else if mode == 1 then (\res -> wrapping-mul-i64 res 2)
    else (\res -> wrapping-add-i64 res 1)
  run-k :: I64 -> I64 -> I64 -> I64
  run-k mode n offset = cps-even n 0 (pick-k mode offset)
  main :: Int
  main =
    let dyn = case arr-get (arr-fill 1 (5 :: I64)) 0 of Some v -> v; None -> 0 in
    let m0 = wrapping-sub-i64 dyn 5 in
    let m1 = wrapping-sub-i64 dyn 4 in
    let r0 = run-k m0 dyn 7 in
    let r1 = run-k m1 (wrapping-sub-i64 dyn 1) 7 in
    int-from-i64 (wrapping-sub-i64 (wrapping-add-i64 r0 r1) 114)
"#;
    let ir = build_run_and_check_ir("cid-p9-mutual-cont", source);
    assert_no_indirect_apply("cid-p9-mutual-cont", &ir);
    let mut saw_even_cont = false;
    let mut saw_odd_cont = false;
    for unit in program_units(&ir) {
        let header = unit.lines().next().unwrap_or("");
        if header.contains(".app\"(") || header.contains(".tapp\"(") || header.contains(".lam") {
            continue;
        }
        if (header.contains("cps$2deven") || header.contains("cps-even"))
            && (header.contains("$24cont") || header.contains("$cont"))
        {
            saw_even_cont = true;
            assert!(
                !unit.contains("@cinch_alloc") && !unit.contains("@__apply"),
                "cid-p9-mutual-cont: cps-even$cont must run without closure alloc or @__apply:\n{unit}"
            );
        }
        if (header.contains("cps$2dodd") || header.contains("cps-odd"))
            && (header.contains("$24cont") || header.contains("$cont"))
        {
            saw_odd_cont = true;
            assert!(
                !unit.contains("@cinch_alloc") && !unit.contains("@__apply"),
                "cid-p9-mutual-cont: cps-odd$cont must run without closure alloc or @__apply:\n{unit}"
            );
        }
    }
    assert!(
        saw_even_cont && saw_odd_cont,
        "cid-p9-mutual-cont: expected BOTH cps-even$cont and cps-odd$cont in IR:\n{ir}"
    );
}

#[test]
fn opt_phase11_unboxed_closures_in_containers() {
    let source = r#"module Main where
  foreign import ccall "cinch.runtime.arrayReplicate"
    arr-fill :: forall a. Nat -> a -> Array a
  foreign import ccall "cinch.runtime.arrayGet"
    arr-get :: forall a. Array a -> Nat -> Option a

  data Box a where
    Box :: a -> Box a

  data FnPair where
    FnPair :: I64 -> (I64 -> I64) -> FnPair

  #[inline(never)]
  pick-opt :: I64 -> Option (I64 -> I64)
  pick-opt mode =
    if mode == 0 then Some (\x -> wrapping-add-i64 x 1)
    else if mode == 1 then Some (\x -> wrapping-mul-i64 x 2)
    else None

  #[inline(never)]
  eval-opt :: Option (I64 -> I64) -> I64 -> I64
  eval-opt opt x = case opt of
    Some f -> f x
    None -> 0

  #[inline(never)]
  mk-adder :: I64 -> (I64 -> I64)
  mk-adder delta = \x -> wrapping-add-i64 x delta

  #[inline(never)]
  sum-fns :: List (I64 -> I64) -> I64 -> I64
  sum-fns xs x = case xs of
    Nil -> 0
    Cons f rest -> wrapping-add-i64 (f x) (sum-fns rest x)

  #[inline(never)]
  apply-box :: Box (I64 -> I64) -> I64 -> I64
  apply-box b x = case b of
    Box f -> f x

  #[inline(never)]
  apply-pair :: FnPair -> I64 -> I64
  apply-pair p x = case p of
    FnPair n f -> wrapping-add-i64 n (f x)

  #[inline(never)]
  opt-str-flag :: Option String -> I64
  opt-str-flag o = case o of
    Some _ -> 0
    None -> 1

  #[inline(never)]
  list-str-flag :: List String -> I64
  list-str-flag xs = case xs of
    Nil -> 1
    Cons _ _ -> 0

  #[inline(never)]
  box-str-flag :: Box String -> I64
  box-str-flag b = case b of
    Box _ -> 0

  main :: Int
  main =
    let dyn = case arr-get (arr-fill 1 (5 :: I64)) 0 of Some v -> v; None -> 0 in
    let r-opt0 = eval-opt (pick-opt (wrapping-sub-i64 dyn 5)) 10 in
    let r-opt1 = eval-opt (pick-opt (wrapping-sub-i64 dyn 4)) 4 in
    let r-opt2 = eval-opt (pick-opt (wrapping-add-i64 dyn 4)) 10 in
    let r-list = sum-fns (Cons (mk-adder dyn) (Cons (mk-adder (wrapping-sub-i64 dyn 2)) Nil)) 2 in
    let r-box = apply-box (Box (mk-adder (wrapping-sub-i64 dyn 1))) 1 in
    let r-pair = apply-pair (FnPair 4 (mk-adder (wrapping-sub-i64 dyn 3))) 0 in
    let r-str = wrapping-add-i64 (opt-str-flag (Some "hi")) (wrapping-add-i64 (list-str-flag (Cons "a" Nil)) (box-str-flag (Box "ok"))) in
    let total = wrapping-add-i64 (wrapping-add-i64 r-opt0 r-opt1) (wrapping-add-i64 r-opt2 (wrapping-add-i64 r-list (wrapping-add-i64 r-box (wrapping-add-i64 r-pair r-str)))) in
    int-from-i64 total
"#;
    let ir = build_run_and_check_ir("cid-p11-container-unbox", source);
    assert_no_indirect_apply("cid-p11-container-unbox", &ir);
    let mut checked_pick_opt = false;
    let mut checked_mk_adder = false;
    for unit in program_units(&ir) {
        let header = unit.lines().next().unwrap_or("");
        if header.contains(".app\"(") || header.contains(".tapp\"(") || header.contains(".lam") {
            continue;
        }
        if header.contains("pick$2dopt") || header.contains("pick-opt") {
            checked_pick_opt = true;
            assert!(
                !unit.contains("@__apply"),
                "cid-p11-container-unbox: pick-opt must not invoke @__apply:\n{unit}"
            );
        }
        if header.contains("mk$2dadder") || header.contains("mk-adder") {
            checked_mk_adder = true;
            assert!(
                !unit.contains("@cinch_alloc") && !unit.contains("@__apply"),
                "cid-p11-container-unbox: mk-adder raw-capture unboxed closure must not allocate a closure block:\n{unit}"
            );
        }
    }
    assert!(
        checked_pick_opt && checked_mk_adder,
        "cid-p11-container-unbox: expected pick-opt and mk-adder units in IR:\n{ir}"
    );
}

#[test]
fn opt_phase12_effect_handler_closures_and_resumptions() {
    let source = r#"module Main where
  foreign import ccall "cinch.runtime.arrayReplicate"
    arr-fill :: forall a. Nat -> a -> Array a
  foreign import ccall "cinch.runtime.arrayGet"
    arr-get :: forall a. Array a -> Nat -> Option a

  effect Ask where
    ask :: I64 ->{Ask} I64

  effect Abort where
    fail :: I64 ->{Abort} I64

  #[inline(never)]
  invoke-asks :: I64 ->{Ask} I64
  invoke-asks base = wrapping-add-i64 (ask base) (ask (wrapping-add-i64 base 1))

  #[inline(never)]
  run-tail :: I64 -> (I64 -> I64) -> I64
  run-tail offset f =
    handle invoke-asks 3 with (handler Ask where
      return x -> wrapping-add-i64 x 1
      ask n resume k -> k (f (wrapping-add-i64 n offset)))

  #[inline(never)]
  run-abort :: I64 -> I64
  run-abort d =
    handle wrapping-add-i64 (fail d) 100 with (handler Abort where
      return x -> x
      fail n resume k -> wrapping-add-i64 n 1)

  #[inline(never)]
  run-capture :: I64 -> I64
  run-capture d =
    handle ask d with (handler Ask where
      return x -> x
      ask n resume k -> wrapping-add-i64 (k n) 0)

  main :: Int
  main =
    let dyn = case arr-get (arr-fill 1 (5 :: I64)) 0 of Some v -> v; None -> 0 in
    let dbl = \y -> wrapping-mul-i64 y 2 in
    let r0 = run-tail dyn dbl in
    let r1 = run-abort (wrapping-sub-i64 dyn 1) in
    let r2 = run-capture (wrapping-sub-i64 dyn 3) in
    int-from-i64 (wrapping-add-i64 r0 (wrapping-add-i64 r1 r2))
"#;
    let ir = build_run_and_check_ir("cid-p12-effect-resumption", source);
    let mut checked_tail_unit = false;
    for unit in program_units(&ir) {
        let header = unit.lines().next().unwrap_or("");
        if header.contains(".app\"(") || header.contains(".tapp\"(") {
            continue;
        }
        if header.contains("run$2dtail") || header.contains("run-tail") {
            checked_tail_unit = true;
            assert!(
                !unit.contains("@__apply"),
                "cid-p12-effect-resumption: tail-resumptive handler/return clause must not call @__apply:\n{unit}"
            );
        }
    }
    assert!(
        checked_tail_unit,
        "cid-p12-effect-resumption: expected Main.run-tail units in IR:\n{ir}"
    );
}

fn assert_specialize_compile_fails(tag: &str, source: &str) {
    let dir = common::project(tag, &[("Main.cinch", source)]);
    let res = common::drive(Mode::Check, &dir, "Main.cinch", None);
    common::cleanup(&dir);
    assert!(
        !matches!(res, Ok(0)),
        "{tag}: expected compile failure, got Ok(0)"
    );
}

#[test]
fn opt_phase12b_specialize_annotation_kcfa() {
    // 1. Default `#[specialize]` (= depth 2): clones 2-level `outer -> mid`.
    let src_depth2 = r#"module Main where
  foreign import ccall "cinch.runtime.arrayReplicate"
    arr-fill :: forall a. Nat -> a -> Array a
  foreign import ccall "cinch.runtime.arrayGet"
    arr-get :: forall a. Array a -> Nat -> Option a

  #[inline(never)]
  mid :: (I64 -> I64) -> I64 -> I64
  mid g y = g y

  #[inline(never)]
  #[specialize]
  outer :: (I64 -> I64) -> I64 -> I64
  outer f x = mid f x

  main :: Int
  main =
    let dyn = case arr-get (arr-fill 1 (2 :: I64)) 0 of Some v -> v; None -> 0 in
    let s1 = outer (\y -> wrapping-add-i64 y 1) dyn in
    let s2 = outer (\y -> wrapping-add-i64 y 2) dyn in
    let s3 = outer (\y -> wrapping-add-i64 y 3) dyn in
    let s4 = outer (\y -> wrapping-mul-i64 y 5) dyn in
    let s5 = outer (\y -> wrapping-mul-i64 y 10) dyn in
    int-from-i64 (wrapping-add-i64 s1 (wrapping-add-i64 s2 (wrapping-add-i64 s3 (wrapping-add-i64 s4 s5))))
"#;
    let ir2 = build_run_and_check_ir("cid-p12b-spec-d2", src_depth2);
    assert_no_indirect_apply("cid-p12b-spec-d2", &ir2);
    assert!(
        ir2.contains("mid$24lss") || ir2.contains("mid$lss"),
        "cid-p12b-spec-d2: expected 2-CFA specialization clones of `mid`:\n{ir2}"
    );

    // 2. Explicit `#[specialize(3)]`: propagates across 3-level `p1 -> p2 -> p3`.
    let src_depth3 = r#"module Main where
  foreign import ccall "cinch.runtime.arrayReplicate"
    arr-fill :: forall a. Nat -> a -> Array a
  foreign import ccall "cinch.runtime.arrayGet"
    arr-get :: forall a. Array a -> Nat -> Option a

  #[inline(never)]
  p3 :: (I64 -> I64) -> I64 -> I64
  p3 h z = h z

  #[inline(never)]
  p2 :: (I64 -> I64) -> I64 -> I64
  p2 g y = p3 g y

  #[inline(never)]
  #[specialize(3)]
  p1 :: (I64 -> I64) -> I64 -> I64
  p1 f x = p2 f x

  main :: Int
  main =
    let dyn = case arr-get (arr-fill 1 (2 :: I64)) 0 of Some v -> v; None -> 0 in
    let s1 = p1 (\y -> wrapping-add-i64 y 1) dyn in
    let s2 = p1 (\y -> wrapping-add-i64 y 2) dyn in
    let s3 = p1 (\y -> wrapping-add-i64 y 3) dyn in
    let s4 = p1 (\y -> wrapping-mul-i64 y 5) dyn in
    let s5 = p1 (\y -> wrapping-mul-i64 y 10) dyn in
    int-from-i64 (wrapping-add-i64 s1 (wrapping-add-i64 s2 (wrapping-add-i64 s3 (wrapping-add-i64 s4 s5))))
"#;
    let ir3 = build_run_and_check_ir("cid-p12b-spec-d3", src_depth3);
    assert_no_indirect_apply("cid-p12b-spec-d3", &ir3);
    assert!(
        ir3.contains("p3$24lss") || ir3.contains("p3$lss"),
        "cid-p12b-spec-d3: expected 3-CFA specialization clones of `p3`:\n{ir3}"
    );

    // 3. Negative compile-fail checks for invalid `#[specialize]` syntax/bounds/placement.
    assert_specialize_compile_fails(
        "cid-p12b-bad-zero",
        "module Main where\n  #[specialize(0)]\n  f :: I64 -> I64\n  f x = x\n  main :: Int\n  main = 0\n",
    );
    assert_specialize_compile_fails(
        "cid-p12b-bad-five",
        "module Main where\n  #[specialize(5)]\n  f :: I64 -> I64\n  f x = x\n  main :: Int\n  main = 0\n",
    );
    assert_specialize_compile_fails(
        "cid-p12b-bad-str",
        "module Main where\n  #[specialize(foo)]\n  f :: I64 -> I64\n  f x = x\n  main :: Int\n  main = 0\n",
    );
    assert_specialize_compile_fails(
        "cid-p12b-bad-empty",
        "module Main where\n  #[specialize()]\n  f :: I64 -> I64\n  f x = x\n  main :: Int\n  main = 0\n",
    );
    assert_specialize_compile_fails(
        "cid-p12b-bad-dup",
        "module Main where\n  #[specialize]\n  #[specialize(2)]\n  f :: I64 -> I64\n  f x = x\n  main :: Int\n  main = 0\n",
    );
    assert_specialize_compile_fails(
        "cid-p12b-bad-data",
        "module Main where\n  #[specialize]\n  data Box where\n    Box :: I64 -> Box\n  main :: Int\n  main = 0\n",
    );
}

#[test]
fn web_adt_partial_subset_callsite_rc_valid() {
    // Three capturing closures share one closed ADT web because a dispatch helper
    // merges subsets; each call site only sees 2 of 3 variants (`covered_keys < ordered`).
    let source = r#"module Main where
  foreign import ccall "cinch.runtime.arrayReplicate"
    arr-fill :: forall a. Nat -> a -> Array a
  foreign import ccall "cinch.runtime.arrayGet"
    arr-get :: forall a. Array a -> Nat -> Option a

  #[inline(never)]
  str-len-i64 :: String -> I64
  str-len-i64 s =
    let n = string-length s in
    if n <= 1000 then nat-to-i64 n else 0

  #[inline(never)]
  pick-ab :: I64 -> String -> String -> (I64 -> I64)
  pick-ab b sa sb =
    if b == 0 then (\x -> wrapping-add-i64 x (str-len-i64 sa))
    else (\x -> wrapping-add-i64 x (wrapping-mul-i64 (str-len-i64 sb) 2))

  #[inline(never)]
  pick-bc :: I64 -> String -> String -> (I64 -> I64)
  pick-bc b sb sc =
    if b == 0 then (\x -> wrapping-add-i64 x (str-len-i64 sb))
    else (\x -> wrapping-add-i64 x (wrapping-mul-i64 (str-len-i64 sc) 3))

  #[inline(never)]
  apply-f :: (I64 -> I64) -> I64 -> I64
  apply-f f x = f x

  main :: Int
  main =
    let dyn = case arr-get (arr-fill 1 (0 :: I64)) 0 of Some v -> v; None -> 1 in
    let f1 = pick-ab dyn "alpha" "beta12" in
    let f2 = pick-bc (wrapping-add-i64 dyn 1) "hi" "abcdef" in
    let r1 = if dyn == 0 then f1 10 else apply-f f1 10 in
    let r2 = if dyn == 0 then f2 9 else apply-f f2 9 in
    int-from-i64 (wrapping-add-i64 r1 r2)
"#;
    let ir = build_run_and_check_ir("cid-web-subset-rc", source);
    assert_no_indirect_apply("cid-web-subset-rc", &ir);
    for unit in program_units(&ir) {
        let header = unit.lines().next().unwrap_or("");
        if !header.contains(".app\"(") && !header.contains(".tapp\"(") {
            assert!(
                !unit.contains("__cinch_blackhole"),
                "cid-web-subset-rc: subset ADT web must not emit wildcard __cinch_blackhole traps:\n{unit}"
            );
        }
    }
}

#[test]
fn opt_phase12c_alpha_equiv_lambda_dedup_and_no_wildcard() {
    // Four separate source lambdas with alpha-equivalent capturing bodies
    // flow into a single consumer (`apply-f`). Deduplicating them collapses
    // what would be a 4-tag `#Defunc$` switch into a single passthrough target.
    let source = r#"module Main where
  foreign import ccall "cinch.runtime.arrayReplicate"
    arr-fill :: forall a. Nat -> a -> Array a
  foreign import ccall "cinch.runtime.arrayGet"
    arr-get :: forall a. Array a -> Nat -> Option a

  #[inline(never)]
  str-len-i64 :: String -> I64
  str-len-i64 s =
    let n = string-length s in
    if n <= 1000 then nat-to-i64 n else 0

  #[inline(never)]
  apply-f :: (I64 -> I64) -> I64 -> I64
  apply-f f x = f x

  #[inline(never)]
  choose-lam :: I64 -> String -> String -> String -> String -> (I64 -> I64)
  choose-lam k s1 s2 s3 s4 =
    if k == 0 then (\x -> wrapping-add-i64 x (wrapping-mul-i64 (str-len-i64 s1) 2))
    else if k == 1 then (\y -> wrapping-add-i64 y (wrapping-mul-i64 (str-len-i64 s2) 2))
    else if k == 2 then (\z -> wrapping-add-i64 z (wrapping-mul-i64 (str-len-i64 s3) 2))
    else (\w -> wrapping-add-i64 w (wrapping-mul-i64 (str-len-i64 s4) 2))

  main :: Int
  main =
    let dyn = case arr-get (arr-fill 1 (2 :: I64)) 0 of Some v -> v; None -> 0 in
    let f = choose-lam dyn "a" "bb" "ccc" "dddd" in
    int-from-i64 (apply-f f 36)
"#;
    let ir = build_run_and_check_ir("cid-p12c-alpha-dedup", source);
    assert_no_indirect_apply("cid-p12c-alpha-dedup", &ir);
    for unit in program_units(&ir) {
        let header = unit.lines().next().unwrap_or("");
        if !header.contains(".app\"(") && !header.contains(".tapp\"(") {
            assert!(
                !unit.contains("#Defunc$") && !unit.contains("__cinch_blackhole"),
                "cid-p12c-alpha-dedup: alpha-equivalent lambdas should merge into a single passthrough without #Defunc$ ADTs or wildcard traps:\n{unit}"
            );
            if header.contains("apply$2df") || header.contains("apply-f") || header.contains("choose$2dlam") || header.contains("choose-lam") {
                assert!(
                    !unit.contains("switch i64"),
                    "cid-p12c-alpha-dedup: merged lambda consumer/producer must not emit switch i64:\n{unit}"
                );
            }
        }
    }
}

#[test]
fn nested_record_closure_through_devirtualized_closure_env_preserves_compact_adt() {
    // Reproduces the Cinch.BytesContent / Cinch.Core `BCArithmetic` crash pattern:
    // - A multi-capture closure (`core-same a b`) lives inside a record (`Ops`).
    // - `input-len` closes over `ops` and `fallback` in a 2-variant lambda set
    //   (`core-input-len` | `root-input-len`), where `root-input-len` invokes
    //   both `fallback` (recursive partial closure env) and `ops`'s `same` field.
    // - `ClosureEnv` narrowing must keep `ops` precise so `same` is not lowered
    //   to a `#Defunc$` compact ADT at one site while called as a closure at another.
    let source42 = r#"module Main where
  foreign import ccall "cinch.runtime.arrayReplicate"
    arr-fill :: forall a. Nat -> a -> Array a
  foreign import ccall "cinch.runtime.arrayGet"
    arr-get :: forall a. Array a -> Nat -> Option a

  data Ops where
    Ops :: (String -> String -> I64) -> (String -> Nat -> I64) -> Ops

  #[inline(never)]
  str-len-i64 :: String -> I64
  str-len-i64 s =
    let n = string-length s in
    if n <= 1000 then nat-to-i64 n else 0

  #[inline(never)]
  core-same :: String -> String -> String -> String -> I64
  core-same a b x y =
    wrapping-add-i64
      (wrapping-add-i64 (str-len-i64 a) (str-len-i64 b))
      (wrapping-add-i64 (str-len-i64 x) (str-len-i64 y))

  #[inline(never)]
  core-input-len :: String -> String -> Nat -> I64
  core-input-len tag key epoch =
    let e64 = if epoch <= 1000 then nat-to-i64 epoch else 0 in
    wrapping-add-i64 (str-len-i64 tag) (wrapping-add-i64 (str-len-i64 key) e64)

  #[inline(never)]
  make-ops :: String -> String -> String -> Ops
  make-ops a b tag = Ops (core-same a b) (core-input-len tag)

  #[inline(never)]
  call-same :: Ops -> String -> String -> I64
  call-same ops x y = case ops of
    Ops eq-fn _ -> eq-fn x y

  #[inline(never)]
  root-input-len :: Ops -> String -> (String -> Nat -> I64) -> String -> Nat -> I64
  root-input-len ops root fallback key epoch =
    let eq = call-same ops key root in
    wrapping-add-i64 eq (fallback key epoch)

  #[inline(never)]
  ledger-ops :: Ops -> String -> Ops
  ledger-ops ops root = case ops of
    Ops eq-fn input-fn -> Ops eq-fn (root-input-len ops root input-fn)

  #[inline(never)]
  eval-ops :: Ops -> String -> Nat -> I64
  eval-ops ops key epoch = case ops of
    Ops _ input-fn -> input-fn key epoch

  main :: Int
  main =
    let dyn = case arr-get (arr-fill 1 (1 :: I64)) 0 of Some v -> v; None -> 0 in
    let base = make-ops "alphaxx" "betayyy" "tagg" in
    let wrapped = ledger-ops base "rootzzz" in
    let r1 = eval-ops base "abc" (if dyn == 1 then 3 else 5) in
    let r2 = eval-ops wrapped "de" (if dyn == 1 then 4 else 6) in
    int-from-i64 (wrapping-add-i64 r1 r2)
"#;
    // r1 = 4 + 3 + 3 = 10
    // r2 = (7 + 7 + 2 + 7) + (4 + 2 + 4) = 23 + 10 = 33 -> +7 = 43. Oops: "alphax" (6) + "betayyy" (7) = 13 -> +2+7 = 22 -> 32 + 10 = 42!
    let source42 = source42.replace("\"alphaxx\"", "\"alphax\"");
    let _ir = build_run_and_check_ir("cid-nested-closure-env-adt", &source42);
}

#[test]
fn widened_ctor_carrier_taints_nested_multi_capture_closure() {
    // A 2-capture `Obj` closure (`pair-score`) has a closed call site (`direct-call`)
    // AND is also stored inside a `Carrier` record that widens to `CtorSet::Unknown`
    // via a foreign array lookup. Deep ctor tainting must taint `pair-score` so it
    // is NOT lowered to a compact `#Defunc$` ADT while still called via raw `@__apply`
    // after `Carrier` destructuring.
    let source = r#"module Main where
  foreign import ccall "cinch.runtime.arrayReplicate"
    arr-fill :: forall a. Nat -> a -> Array a
  foreign import ccall "cinch.runtime.arrayGet"
    arr-get :: forall a. Array a -> Nat -> Option a

  data Carrier where
    Carrier :: (String -> String -> I64) -> String -> Carrier

  #[inline(never)]
  str-len-i64 :: String -> I64
  str-len-i64 s =
    let n = string-length s in
    if n <= 1000 then nat-to-i64 n else 0

  #[inline(never)]
  pair-score :: String -> String -> String -> String -> I64
  pair-score a b x y =
    wrapping-add-i64
      (wrapping-add-i64 (str-len-i64 a) (str-len-i64 b))
      (wrapping-add-i64 (str-len-i64 x) (str-len-i64 y))

  #[inline(never)]
  direct-call :: (String -> String -> I64) -> String -> String -> I64
  direct-call f x y = f x y

  #[inline(never)]
  consume-carrier :: Carrier -> I64
  consume-carrier c = case c of
    Carrier f s -> f s s

  main :: Int
  main =
    let direct = direct-call (pair-score "abcd" "efgh") "ij" "kl" in
    let boxed = Carrier (pair-score "mnopq" "rstuv") "wx" in
    let dyn = case arr-get (arr-fill 1 boxed) 0 of
          Some c -> consume-carrier c
          None -> 0 in
    let direct2 = direct-call (pair-score "12345" "67890") "ab" "cd" in
    int-from-i64 (wrapping-add-i64 direct (wrapping-sub-i64 dyn (wrapping-sub-i64 direct2 14)))
"#;
    // Wait: let's make arithmetic exact:
    // direct = 4 + 4 + 2 + 2 = 12
    // dyn = 5 + 5 + 2 + 2 = 14
    // direct2 = 5 + 5 + 2 + 2 = 14
    // direct + dyn + direct2 + 2? No: 12 + 14 + 14 + 2 = 42! Let's replace last expression cleanly.
    let source = source.replace(
        "wrapping-add-i64 direct (wrapping-sub-i64 dyn (wrapping-sub-i64 direct2 14))",
        "wrapping-add-i64 (wrapping-add-i64 direct dyn) (wrapping-add-i64 direct2 2)",
    );
    let ir = build_run_and_check_ir("cid-widened-ctor-taints-closure", &source);
    let _ = ir;
}
