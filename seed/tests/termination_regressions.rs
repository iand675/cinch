//! Termination and task-boundary regressions, checked against a minimal
//! fixture base rather than the real prelude so they run independently of
//! the stdlib migration.
//!
//! Each case pins one rule the seed must enforce on its own:
//!
//!   spawn `%1`      a linear thunk passed to `spawn` is consumed once (the
//!                   shape probe must not record a use), while a genuine
//!                   second use of the same linear value is still refused;
//!   total tasks     a structurally total recursive task is admitted by
//!                   `spawn` without a cancellation checkpoint, and a
//!                   `#[diverges]` one is refused (surface syntax v2
//!                   section 7.7: total tasks are admitted);
//!   measure synthesis  a bounded loop over a guard
//!                   (`case i < bytes-len b of`) needs no annotation, and
//!                   an unbounded one is refused;
//!   guard hypotheses   `case i < n of` supplies the branch fact an
//!                   explicit `#[decreases(n - i)]` needs;
//!   short-circuit guards  a true `&&` and a false `||` state each side on
//!                   its own, and a partly unreadable chain is never
//!                   negated;
//!   callee postconditions  a checked result refinement that names its own
//!                   binder is a fact about the value a `let` binds, stated
//!                   over the arguments the call passed (a trusted foreign
//!                   contract is not), and the declared result type gives
//!                   that value its sort;
//!   vocabulary      a call reads as arithmetic, a comparison or a length
//!                   only when its head resolves to the base library's
//!                   definition, so a module's own `not` or `lt-any` is an
//!                   ordinary function.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::LazyLock;

/// A minimal `cinch-base` package: the operators and types these tests
/// name, with no dependency on the real prelude's migration state.
fn fixture_base() -> &'static Path {
    static DIR: LazyLock<PathBuf> = LazyLock::new(|| {
        let p = std::env::temp_dir().join(format!("cinch_termination_fixture_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).expect("create fixture base dir");
        std::fs::write(
            p.join("package.toml"),
            r#"schema = 2
name = "cinch/stdlib"
version = "0.1.0"

[[modules]]
name = "prelude"
path = "prelude.cinch"
facade = true
"#,
        )
        .expect("write fixture manifest");
        std::fs::write(
            p.join("prelude.cinch"),
            "\
infixl 6 +
infixl 6 -
infix 4 ==
infix 4 <
infix 4 <=
infixl 3 &&
export (+), (-), (==), (<), (<=), (&&), not, length, bytes-len, eq-u64, ne-u64, gt-u64, le-u64, lt-u64, saturating-sub-u64, wrapping-sub-u64, wrapping-add-u64, wrapping-shr-u64, raw-div-u64, lt-i64, gt-i64, le-i64, ne-i64, wrapping-add-i64, wrapping-sub-i64, lt-isize, wrapping-sub-isize
(+): Nat -> Nat -> Nat
(+) x _ = x
(-): Nat -> Nat -> Nat
(-) x _ = x
(==): Int -> Int -> Bool
(==) _ _ = True
(<): Nat -> Nat -> Bool
(<) _ _ = True
(<=): Nat -> Nat -> Bool
(<=) _ _ = True
(&&): Bool -> Bool -> Bool
(&&) x _ = x
not: Bool -> Bool
not x = x
-- The baked length measure over the builtin `Bytes` carrier.
foreign import ccall \"cinch.runtime.bytesLen\" bytes-len: Bytes -> Nat
length: Nat -> Nat
length x = x
-- The machine comparisons and countdown steps the measure proofs read.
-- They live in the base: the reader gives a step its meaning only when the
-- name resolves to the base library's definition.
foreign import ccall \"cinch.prim.eqU64\" eq-u64: U64 -> U64 -> Bool
foreign import ccall \"cinch.prim.neU64\" ne-u64: U64 -> U64 -> Bool
raw-div-u64: U64 -> U64 -> U64
raw-div-u64 0 _ = 0
raw-div-u64 x _ = x
foreign import ccall \"cinch.prim.neI64\" ne-i64: I64 -> I64 -> Bool
foreign import ccall \"cinch.prim.gtU64\" gt-u64: U64 -> U64 -> Bool
foreign import ccall \"cinch.prim.leU64\" le-u64: U64 -> U64 -> Bool
foreign import ccall \"cinch.prim.saturatingSubU64\" saturating-sub-u64: U64 -> U64 -> U64
foreign import ccall \"cinch.prim.wrappingSubU64\" wrapping-sub-u64: U64 -> U64 -> U64
foreign import ccall \"cinch.prim.wrappingAddU64\" wrapping-add-u64: U64 -> U64 -> U64
foreign import ccall \"cinch.prim.ltU64\" lt-u64: U64 -> U64 -> Bool
foreign import ccall \"cinch.prim.wrappingShrU64\" wrapping-shr-u64: U64 -> U32 -> U64
foreign import ccall \"cinch.prim.ltI64\" lt-i64: I64 -> I64 -> Bool
foreign import ccall \"cinch.prim.gtI64\" gt-i64: I64 -> I64 -> Bool
foreign import ccall \"cinch.prim.leI64\" le-i64: I64 -> I64 -> Bool
foreign import ccall \"cinch.prim.wrappingAddI64\" wrapping-add-i64: I64 -> I64 -> I64
foreign import ccall \"cinch.prim.wrappingSubI64\" wrapping-sub-i64: I64 -> I64 -> I64
foreign import ccall \"cinch.prim.ltIsize\" lt-isize: Isize -> Isize -> Bool
foreign import ccall \"cinch.prim.wrappingSubIsize\" wrapping-sub-isize: Isize -> Isize -> Isize
",
        )
        .expect("write fixture prelude");
        p
    });
    DIR.as_path()
}

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "cinch_termination_{}_{tag}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(0)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create scratch dir");
    dir
}

/// Run `cinch check` on one source in its own scratch project.
fn check(tag: &str, source: &str) -> Result<(), String> {
    let dir = scratch(tag);
    let entry = dir.join("Main.cinch");
    std::fs::write(&entry, source).expect("write entry");
    let base = fixture_base();
    let output = Command::new(env!("CARGO_BIN_EXE_cinch"))
        .current_dir(&dir)
        .env("CINCH_BASE", base)
        .env("CINCH_STDLIB", base)
        .arg("check")
        .arg(&entry)
        .output()
        .expect("run cinch");
    let _ = std::fs::remove_dir_all(&dir);
    if output.status.success() {
        Ok(())
    } else {
        let mut text = String::from_utf8_lossy(&output.stderr).into_owned();
        text.push_str(&String::from_utf8_lossy(&output.stdout));
        Err(text.trim().to_string())
    }
}

fn accepts(tag: &str, source: &str) {
    if let Err(error) = check(tag, source) {
        panic!("{tag}: expected the module to check, got: {error}");
    }
}

fn rejects(tag: &str, source: &str, needle: &str) {
    match check(tag, source) {
        Ok(()) => panic!("{tag}: expected an error containing {needle:?}"),
        Err(error) => assert!(
            error.contains(needle),
            "{tag}: error {error:?} does not contain {needle:?}"
        ),
    }
}

// ---------------------------------------------------------------- spawn `%1`

#[test]
#[ignore = "needs the compiler-known `spawn` builtin, which a fixture prelude cannot declare (a foreign import cannot take a closure); these run against the real prelude once its sweep settles"]
fn a_linear_thunk_passed_to_spawn_is_used_once() {
    // `spawn` takes a `[e] a` computation; passing the already-suspended
    // `%1` value must consume it exactly once, with no synthetic second
    // read from the argument-shape probe.
    accepts(
        "spawn-linear-thunk",
        "\n\
         spec spawn: Unit -> ( [IO] Bytes) %1 -> [IO] Unit\n\
         \n\
         \n\
         run: ( [IO] Bytes) %1 -> [IO] Unit\n\
         run act = spawn () act\n\
         \n\
         main: Int\n\
         main = 0\n",
    );
}

#[test]
#[ignore = "needs the compiler-known `spawn` builtin, which a fixture prelude cannot declare (a foreign import cannot take a closure); these run against the real prelude once its sweep settles"]
fn a_genuine_double_use_of_a_linear_thunk_is_rejected() {
    // Two uses of one `%1` value is a real linearity error and must stay
    // refused; the probe fix must not have weakened this.
    rejects(
        "spawn-linear-double-use",
        "spec spawn: Unit -> ( [IO] Bytes) %1 -> [IO] Unit\n\
         \n\
         twice: ( [IO] Bytes) %1 -> [IO] Unit\n\
         twice act = spawn () act\n\
         \n\
         main: Int\n\
         main = 0\n",
        "multiplicity",
    );
}

// ------------------------------------------------------------- total tasks

#[test]
#[ignore = "needs the compiler-known `spawn` builtin, which a fixture prelude cannot declare (a foreign import cannot take a closure); these run against the real prelude once its sweep settles"]
fn a_structurally_total_task_is_admitted_without_a_checkpoint() {
    // A task whose recursion descends structurally is total, so the
    // cancellation rule does not apply to it (section 7.7).
    accepts(
        "total-task-spawn",
        "data Peano\n\
         \x20 | Pz\n\
         \x20 | Ps Peano\n\
         \n\
         spec spawn: Unit -> ( [IO] Bytes) %1 -> [IO] Unit\n\
         \n\
         down: Peano -> [IO] Nat\n\
         down p = case p of\n\
         \x20 Pz -> 0\n\
         \x20 Ps q -> down q\n\
         \n\
         run: Peano -> [IO] Unit\n\
         run p = spawn () (down p)\n\
         \n\
         main: Int\n\
         main = 0\n",
    );
}

#[test]
#[ignore = "needs the compiler-known `spawn` builtin, which a fixture prelude cannot declare (a foreign import cannot take a closure); these run against the real prelude once its sweep settles"]
fn a_diverging_task_needs_a_cancellation_checkpoint() {
    rejects(
        "diverging-task-spawn",
        "spec spawn: Unit -> ( [IO] Bytes) %1 -> [IO] Unit\n\
         \n\
         #[diverges]\n\
         spin: (ne: Nonempty Nat) => Nat -> [IO] Nat\n\
         spin n = spin n\n\
         \n\
         run: Nat -> [IO] Unit\n\
         run n = spawn () (spin n)\n\
         \n\
         main: Int\n\
         main = 0\n",
        "Cancel r",
    );
}

// --------------------------------------------------- measure synthesis

#[test]
fn a_guarded_loop_is_total_without_annotation() {
    // `case i < bytes-len b of True -> f b (i + 1)` states its own bound,
    // so the checker synthesizes `bytes-len b - i` and proves it.
    accepts(
        "guarded-loop",
        "walk: Bytes -> Nat -> Nat\n\
         walk b i = case i < bytes-len b of\n\
         \x20 False -> 0\n\
         \x20 True -> walk b (i + 1)\n\
         \n\
         main: Int\n\
         main = 0\n",
    );
}

#[test]
fn an_unguarded_loop_is_refused() {
    rejects(
        "unguarded-loop",
        "walk: Bytes -> Nat -> Nat\n\
         walk b i = walk b (i + 1)\n\
         \n\
         main: Int\n\
         main = 0\n",
        "not proved terminating",
    );
}

// ----------------------------------------------------- guard hypotheses

#[test]
fn a_case_guard_supplies_the_measure_hypothesis() {
    // `case i < n of True ->` is the branch fact `i < n`, which is what
    // the explicit measure `n - i` needs to stay non-negative.
    accepts(
        "case-guard-measure",
        "#[decreases(n - i)]\n\
         walk: Nat -> Nat -> Nat\n\
         walk n i = case i < n of\n\
         \x20 False -> 0\n\
         \x20 True -> walk n (i + 1)\n\
         \n\
         main: Int\n\
         main = 0\n",
    );
}

#[test]
fn tuple_scrutinee_descent_passes_sct() {
    accepts(
        "tuple-scrutinee-sct",
        "data Seq\n\
         \x20 | Empty\n\
         \x20 | Cell Int Seq\n\
         \n\
         same-pair-seqs: Seq -> Seq -> Bool\n\
         same-pair-seqs xs ys = case (xs, ys) of\n\
         \x20 (Empty, Empty) -> True\n\
         \x20 (Cell a ra, Cell b rb) -> if a == b then same-pair-seqs ra rb else False\n\
         \x20 _ -> False\n\
         \n\
         same-let-pair: Seq -> Seq -> Bool\n\
         same-let-pair xs ys =\n\
         \x20 let pair = (xs, ys) in\n\
         \x20 case pair of\n\
         \x20   (Empty, Empty) -> True\n\
         \x20   (Cell a ra, Cell b rb) -> if a == b then same-let-pair ra rb else False\n\
         \x20   _ -> False\n\
         \n\
         main: Int\n\
         main = if same-pair-seqs (Cell 1 Empty) (Cell 1 Empty) && same-let-pair Empty Empty then 0 else 1\n",
    );
}

// ------------------------------------------- typed measures and countdown steps

#[test]
fn a_nat_measure_needs_no_non_negative_proof() {
    // `Nat` is non-negative by type, so `#[decreases(n)]` is well founded
    // without a separate `n >= 0` obligation. The fixture prelude has no
    // `Nat` literal instance, so this runs against the real prelude, where
    // the surface `-` on `Nat` is the exact difference (the checker demands
    // `b <= a` at the use) and `n - 1` is a real descent.
    let source = "#[decreases(n)]\n\
         count: Nat -> Nat\n\
         count n = if n == 0 then 0 else count (n - 1)\n\
         \n\
         main: Int\n\
         main = 0\n";
    match crate::common::source_frontend::check_sources(source, "nat-measure-nonneg.cinch") {
        Ok(()) => {}
        Err(e) => panic!("nat-measure-nonneg: expected the module to check, got: {e}"),
    }
}

#[test]
fn a_signed_measure_keeps_the_non_negative_obligation() {
    // `Int` is unbounded below, so a measure over an unconstrained `Int` has
    // no floor and is not well founded. The checker must still demand the
    // `>= 0` proof rather than reading the sort as evidence. The fixture has
    // no `Int` subtraction, so the step is a self-call that does not
    // decrease; the point is that the measure is refused at all.
    rejects(
        "int-measure-nonneg",
        "#[decreases(n)]\n\
         count: Int -> Int\n\
         count n = if n == 0 then 0 else count n\n\
         \n\
         main: Int\n\
         main = 0\n",
        "not provably non-negative",
    );
}

#[test]
fn a_guarded_saturating_countdown_proves() {
    // The stdlib countdown: `saturating-sub-u64 n 1` reads as `n - 1`
    // because the branch `eq-u64 n 0` is false, so `1 <= n` holds and the
    // clamp never engages.
    accepts(
        "saturating-guarded",
        "#[decreases(n)]\n\
         count: U64 -> U64\n\
         count n = if eq-u64 n 0 then 0 else count (saturating-sub-u64 n 1)\n\
         \n\
         main: Int\n\
         main = 0\n",
    );
}

#[test]
fn a_gt_guarded_saturating_countdown_proves() {
    accepts(
        "saturating-gt-guarded",
        "#[decreases(n)]\n\
         count: U64 -> U64\n\
         count n = if gt-u64 n 0 then count (saturating-sub-u64 n 1) else 0\n\
         \n\
         main: Int\n\
         main = 0\n",
    );
}

#[test]
fn a_guarded_wrapping_countdown_proves() {
    // `wrapping-sub-u64` is the exact difference under `1 <= n`, which the
    // `eq-u64 n 0` else-branch supplies.
    accepts(
        "wrapping-guarded",
        "#[decreases(n)]\n\
         count: U64 -> U64\n\
         count n = if eq-u64 n 0 then 0 else count (wrapping-sub-u64 n 1)\n\
         \n\
         main: Int\n\
         main = 0\n",
    );
}

#[test]
fn an_unguarded_saturating_loop_is_refused() {
    // `saturating-sub-u64 n 0` never moves, so this loops forever. The
    // exactness side condition `0 <= n` is not the point; the strict
    // decrease `n - 0 < n` is false. Either way it must not prove.
    rejects(
        "saturating-unguarded-zero",
        "#[decreases(n)]\n\
         spin: U64 -> U64\n\
         spin n = spin (saturating-sub-u64 n 0)\n\
         \n\
         main: Int\n\
         main = 0\n",
        "did not strictly decrease",
    );
}

#[test]
fn an_unguarded_saturating_step_is_refused() {
    // No branch fact gives `1 <= n`, so the clamp may engage at `n = 0` and
    // the step is not the difference. Reading it as arithmetic without the
    // guard would be unsound.
    rejects(
        "saturating-unguarded",
        "#[decreases(n)]\n\
         spin: U64 -> U64\n\
         spin n = spin (saturating-sub-u64 n 1)\n\
         \n\
         main: Int\n\
         main = 0\n",
        "exactness",
    );
}

#[test]
fn an_unguarded_wrapping_step_is_refused() {
    // `wrapping-sub-u64 0 1` is the maximum word, so `n - 1 < n` is false
    // at the wrap. Without the guard the step is not a descent.
    rejects(
        "wrapping-unguarded",
        "#[decreases(n)]\n\
         spin: U64 -> U64\n\
         spin n = spin (wrapping-sub-u64 n 1)\n\
         \n\
         main: Int\n\
         main = 0\n",
        "exactness",
    );
}

#[test]
fn a_mutated_guard_is_refused() {
    // `le-u64 n 1` leaves `n = 1` in the recursive branch, where the clamp
    // engages: `saturating-sub-u64 1 2` is `0` and the loop sticks. The
    // guard `2 <= n` does not follow, so the proof must fail.
    rejects(
        "saturating-mutated-guard",
        "#[decreases(n)]\n\
         spin: U64 -> U64\n\
         spin n = if eq-u64 n 0 then 0 else spin (saturating-sub-u64 n 2)\n\
         \n\
         main: Int\n\
         main = 0\n",
        "exactness",
    );
}

#[test]
fn a_let_alias_of_a_nat_step_proves() {
    // The step may be bound first (`let m = n - 1 in f m`), in either local
    // declaration shape. The alias carries the sort and the equation, so
    // the measure proof sees the step itself.
    let source = "#[decreases(n)]\n\
         count: Nat -> Nat\n\
         count n =\n\
         \x20 if n == 0 then 0\n\
         \x20 else let m = n - 1 in count m\n\
         \n\
         main: Int\n\
         main = 0\n";
    match crate::common::source_frontend::check_sources(source, "let-alias-step.cinch") {
        Ok(()) => {}
        Err(e) => panic!("let-alias-step: expected the module to check, got: {e}"),
    }
}

#[test]
fn a_case_fallthrough_supplies_the_guard() {
    // `case n of 0 -> ...; k -> ...` is first-match, so the `k` arm knows
    // `n /= 0`, which is the guard `n - 1` needs. Without the fallthrough
    // fact the arm's step has no floor.
    let source = "#[decreases(n)]\n\
         count: Nat -> Nat\n\
         count n = case n of\n\
         \x20 0 -> 0\n\
         \x20 k -> count (k - 1)\n\
         \n\
         main: Int\n\
         main = 0\n";
    match crate::common::source_frontend::check_sources(source, "case-fallthrough.cinch") {
        Ok(()) => {}
        Err(e) => panic!("case-fallthrough-guard: expected the module to check, got: {e}"),
    }
}

// ------------------------------------- both guard orientations, bare counters

#[test]
fn an_exit_guarded_ascending_loop_is_total_without_annotation() {
    // The stdlib's most common bound spelling puts the recursion under the
    // *negated* guard: `if lo > hi then Nil else recur (lo + 1)`. The negated
    // fact is `lo <= hi`, so the measure that stays non-negative and descends
    // is `hi + 1 - lo`. Both orientations of the gap are candidates now, and
    // the verifier keeps the one the branch facts justify.
    let source = "up: Nat -> Nat -> List Nat\n\
         up lo hi = if lo > hi then Nil else Cons lo (up (lo + 1) hi)\n\
         \n\
         main: Int\n\
         main = 0\n";
    match crate::common::source_frontend::check_sources(source, "exit-guarded-up.cinch") {
        Ok(()) => {}
        Err(e) => panic!("exit-guarded-up: expected the module to check, got: {e}"),
    }
}

#[test]
fn an_entry_guarded_ascending_loop_is_total_without_annotation() {
    // The same loop with the bound written the other way round; here the
    // recursion sits under the guard itself and `hi + 1 - lo` again holds.
    let source = "up: Nat -> Nat -> List Nat\n\
         up lo hi = if hi < lo then Nil else Cons lo (up (lo + 1) hi)\n\
         \n\
         main: Int\n\
         main = 0\n";
    match crate::common::source_frontend::check_sources(source, "entry-guarded-up.cinch") {
        Ok(()) => {}
        Err(e) => panic!("entry-guarded-up: expected the module to check, got: {e}"),
    }
}

#[test]
fn a_counter_against_a_literal_is_its_own_measure() {
    // `if n < 1 then 0 else f (n - 1)` bounds a *counter*, not a gap: the
    // counter is the measure and the literal is its floor. Reading only the
    // gap (`1 - n`) gives nothing.
    let source = "down: Nat -> Nat\n\
         down n = if n < 1 then 0 else down (n - 1)\n\
         \n\
         main: Int\n\
         main = 0\n";
    match crate::common::source_frontend::check_sources(source, "counter-literal.cinch") {
        Ok(()) => {}
        Err(e) => panic!("counter-literal: expected the module to check, got: {e}"),
    }
}

#[test]
fn an_unguarded_nat_loop_is_still_refused() {
    // The wider candidate set must not admit a loop with no bound at all.
    let source = "spin: Nat -> Nat\n\
         spin n = spin (n + 1)\n\
         \n\
         main: Int\n\
         main = 0\n";
    match crate::common::source_frontend::check_sources(source, "unguarded-nat.cinch") {
        Ok(()) => panic!("unguarded-nat: expected the module to be refused"),
        Err(e) => assert!(
            e.contains("not proved terminating"),
            "unguarded-nat: error {e:?} does not name the termination failure"
        ),
    }
}

#[test]
fn a_gap_measure_needs_its_orientation() {
    // `lo - hi` is the wrong gap for the ascending loop: the branch runs
    // while `lo <= hi`, where `lo - hi` is not non-negative, so the measure
    // has no floor at the recursing call. Its mirror image, `hi - lo`, is the
    // right one and proves.
    let refused = "#[decreases(lo - hi)]\n\
         up: Nat -> Nat -> List Nat\n\
         up lo hi = if hi < lo then Nil else Cons lo (up (lo + 1) hi)\n\
         \n\
         main: Int\n\
         main = 0\n";
    match crate::common::source_frontend::check_sources(refused, "mutated-gap.cinch") {
        Ok(()) => panic!("mutated-gap: expected the measure to be refused"),
        Err(e) => assert!(
            e.contains("not provably non-negative"),
            "mutated-gap: error {e:?} does not name the non-negativity obligation"
        ),
    }
    let accepted = "#[decreases(hi - lo)]\n\
         up: Nat -> Nat -> List Nat\n\
         up lo hi = if hi < lo then Nil else Cons lo (up (lo + 1) hi)\n\
         \n\
         main: Int\n\
         main = 0\n";
    match crate::common::source_frontend::check_sources(accepted, "right-gap.cinch") {
        Ok(()) => {}
        Err(e) => panic!("right-gap: expected the module to check, got: {e}"),
    }
}

#[test]
fn a_strided_signed_loop_proves() {
    // The measure needs a floor only at the call that recurses. A signed
    // index stepping by 16 while `off < 1024` descends `1024 - off` past zero
    // on its last step, and the loop exits there, so the overshoot is not a
    // counterexample.
    let source = "#[decreases(1024 - off)]\n\
         stride: I64 -> Unit\n\
         stride off = if off < 1024 then stride (wrapping-add-i64 off 16) else ()\n\
         \n\
         main: Int\n\
         main = 0\n";
    match crate::common::source_frontend::check_sources(source, "strided-signed.cinch") {
        Ok(()) => {}
        Err(e) => panic!("strided-signed: expected the module to check, got: {e}"),
    }
}

#[test]
fn a_negated_counter_measure_is_refused() {
    // `0 - n` is `-n`. Reading it as non-negative because `n` is a `Nat`
    // would accept a measure that appears to descend while the loop runs
    // away, so a subtraction must earn non-negativity from the branch facts.
    let source = "#[decreases(0 - n)]\n\
         spin: Nat -> Nat\n\
         spin n = spin (n + 1)\n\
         \n\
         main: Int\n\
         main = 0\n";
    match crate::common::source_frontend::check_sources(source, "negated-counter.cinch") {
        Ok(()) => panic!("negated-counter: expected the measure to be refused"),
        Err(e) => assert!(
            e.contains("not provably non-negative"),
            "negated-counter: error {e:?} does not name the non-negativity obligation"
        ),
    }
}

// ------------------------------------------------- helper-spelled countdown steps

#[test]
fn a_step_spelled_through_a_helper_is_read_as_arithmetic() {
    // `inc w = wrapping-add-u64 w 1` is how the stdlib spells its step, so
    // the measure reader inlines the helper's single all-variable clause and
    // sees `i + 1` rather than an opaque call.
    accepts(
        "helper-inc-step",
        "inc: U64 -> U64\n\
         inc w = wrapping-add-u64 w 1\n\
         \n\
         walk: U64 -> U64 -> U64\n\
         walk i n = if lt-u64 i n then walk (inc i) n else i\n\
         \n\
         main: Int\n\
         main = 0\n",
    );
}

#[test]
fn a_clamping_helper_step_needs_its_guard() {
    // `minus a b = if b <= a then a - b else 0` reads as `a - b` only where
    // the guard holds; under `gt-u64 n 0` it does, so the countdown proves.
    accepts(
        "helper-clamp-guarded",
        "minus: U64 -> U64 -> U64\n\
         minus a b = if le-u64 b a then wrapping-sub-u64 a b else 0\n\
         \n\
         down: U64 -> U64\n\
         down n = if gt-u64 n 0 then down (minus n 1) else 0\n\
         \n\
         main: Int\n\
         main = 0\n",
    );
}

#[test]
fn an_unguarded_clamping_helper_step_is_refused() {
    // Without a branch fact giving `1 <= n` the clamp may engage and the
    // loop sticks, so the helper's guard obligation fails.
    rejects(
        "helper-clamp-unguarded",
        "minus: U64 -> U64 -> U64\n\
         minus a b = if le-u64 b a then wrapping-sub-u64 a b else 0\n\
         \n\
         down: U64 -> U64\n\
         down n = down (minus n 1)\n\
         \n\
         main: Int\n\
         main = 0\n",
        "not proved terminating",
    );
}

#[test]
fn a_multi_clause_helper_is_not_unfolded() {
    // Only a single all-variable clause is a definitional identity. A helper
    // with two clauses is left opaque, so a loop stepping through it has no
    // readable descent.
    rejects(
        "helper-multi-clause",
        "step: U64 -> U64\n\
         step 0 = 0\n\
         step k = wrapping-sub-u64 k 1\n\
         \n\
         down: U64 -> U64\n\
         down n = if gt-u64 n 0 then down (step n) else 0\n\
         \n\
         main: Int\n\
         main = 0\n",
        "not proved terminating",
    );
}

// ---------------------------------------------------- halving and division steps

#[test]
fn a_guarded_halving_loop_is_total_without_annotation() {
    // `wrapping-shr-u64 k 1` is `k / 2`, and `k / 2 < k` holds for every
    // positive `k`, which the guard supplies. The measure is the counter
    // itself, and the quotient is non-negative because `k` is.
    accepts(
        "halving-guarded",
        "halve: U64 -> U64\n\
         halve k = if gt-u64 k 0 then halve (wrapping-shr-u64 k 1) else 0\n\
         \n\
         main: Int\n\
         main = 0\n",
    );
}

#[test]
fn an_unguarded_halving_loop_is_refused() {
    // At `k = 0` the quotient is `0` again, so the loop sticks. The explicit
    // measure makes the refusal come from `division_descends`, whose
    // requirement is `1 <= k`: without a guard there is no positivity fact
    // and the step is not a descent.
    rejects(
        "halving-unguarded",
        "#[decreases(k)]\n\
         halve: U64 -> U64\n\
         halve k = halve (wrapping-shr-u64 k 1)\n\
         \n\
         main: Int\n\
         main = 0\n",
        "div k 2",
    );
}

#[test]
fn a_zero_shift_step_is_refused() {
    // `k >> 0` is `k`, so the guard does not make the step a descent.
    rejects(
        "halving-zero-shift",
        "halve: U64 -> U64\n\
         halve k = if gt-u64 k 0 then halve (wrapping-shr-u64 k 0) else 0\n\
         \n\
         main: Int\n\
         main = 0\n",
        "not proved terminating",
    );
}

#[test]
fn a_division_by_one_step_is_refused() {
    // `nat-div n 1` is `n`; a divisor of one is not a descent.
    let source = "#[decreases(n)]\n\
         same: Nat -> Nat\n\
         same n = if n > 0 then same (nat-div n 1) else 0\n\
         \n\
         main: Int\n\
         main = 0\n";
    match crate::common::source_frontend::check_sources(source, "div-by-one.cinch") {
        Ok(()) => panic!("div-by-one: expected the measure to be refused"),
        Err(e) => assert!(
            e.contains("did not strictly decrease")
                || e.contains("not provably non-negative")
                || e.contains("not a decidable arithmetic expression"),
            "div-by-one: error {e:?} does not name a failed measure relation"
        ),
    }
}

#[test]
fn a_local_alias_of_a_helper_step_is_read_through() {
    // `let j = dec i in f j` binds the helper's arithmetic, not an opaque
    // call, so the measure sees the step the alias stands for.
    accepts(
        "let-alias-helper-step",
        "dec: U64 -> U64\n\
         dec w = wrapping-sub-u64 w 1\n\
         \n\
         down: U64 -> U64\n\
         down i =\n\
         \x20 if eq-u64 i 0 then 0\n\
         \x20 else let j = dec i in down j\n\
         \n\
         main: Int\n\
         main = 0\n",
    );
}

#[test]
fn an_equality_guarded_counter_is_its_own_measure() {
    // `if eq-u64 i 0 then acc else f (i - 1)` is the stdlib's other countdown
    // spelling; the equality test against a literal names the counter just as
    // an ordering does.
    accepts(
        "eq-guarded-counter",
        "down: U64 -> U64\n\
         down i = if eq-u64 i 0 then 0 else down (wrapping-sub-u64 i 1)\n\
         \n\
         main: Int\n\
         main = 0\n",
    );
}

#[test]
fn an_equality_guarded_counter_whose_step_does_not_descend_is_refused() {
    // The equality test alone is not a bound: `i + 1` never reaches `0`.
    rejects(
        "eq-guarded-runaway",
        "up: U64 -> U64\n\
         up i = if eq-u64 i 0 then 0 else up (wrapping-add-u64 i 1)\n\
         \n\
         main: Int\n\
         main = 0\n",
        "not proved terminating",
    );
}

#[test]
fn an_alias_carries_the_exactness_of_its_step() {
    // `let j = wrapping-sub-u64 i 1` is `i - 1` only under `1 <= i`; the
    // binding records that obligation and the use site discharges it from the
    // `eq-u64 i 0` else-branch, so the alias is a real descent.
    accepts(
        "alias-step-sides",
        "#[decreases(i)]\n\
         down: U64 -> U64\n\
         down i =\n\
         \x20 if eq-u64 i 0 then 0\n\
         \x20 else let j = wrapping-sub-u64 i 1 in down j\n\
         \n\
         main: Int\n\
         main = 0\n",
    );
}

#[test]
fn an_alias_without_its_guard_is_refused() {
    // The same alias with no branch fact giving `1 <= i` is not a descent.
    rejects(
        "alias-step-unguarded",
        "#[decreases(i)]\n\
         spin: U64 -> U64\n\
         spin i = let j = wrapping-sub-u64 i 1 in spin j\n\
         \n\
         main: Int\n\
         main = 0\n",
        "exactness",
    );
}

// ------------------------------------------------- soundness counterexamples

#[test]
fn a_helper_step_does_not_capture_its_actuals() {
    // `minus a b` substitutes its formals sequentially, so `minus b 1` would
    // rewrite the `b` that names the *caller's* second argument twice and
    // read `1 - 1`. `f 1 2` then steps to `f 0 2`, back to `f 1 2`, forever.
    rejects(
        "helper-formal-capture",
        "minus: U64 -> U64 -> U64\n\
         minus a b = if le-u64 b a then wrapping-sub-u64 a b else 0\n\
         \n\
         f: U64 -> U64 -> U64\n\
         f a b = if gt-u64 a 0 then f (minus b 1) b else 0\n\
         \n\
         main: Int\n\
         main = 0\n",
        "not proved terminating",
    );
}

#[test]
fn a_helper_step_does_not_capture_swapped_actuals() {
    // The same capture with the actuals swapped: `minus b a` reads as
    // `1 - 1` after sequential substitution, so `f 1 2` oscillates.
    rejects(
        "helper-formal-capture-swapped",
        "minus: U64 -> U64 -> U64\n\
         minus a b = if le-u64 b a then wrapping-sub-u64 a b else 0\n\
         \n\
         f: U64 -> U64 -> U64\n\
         f a b = if gt-u64 a 0 then f (minus b a) b else 0\n\
         \n\
         main: Int\n\
         main = 0\n",
        "not proved terminating",
    );
}

#[test]
fn a_shadowed_helper_name_is_not_inlined() {
    // The `inc` in scope at the call is the function *parameter*, not the
    // top-level `inc`, so `walk 0 5 (\\x -> x)` never advances. Inlining the
    // top-level definition would read the step as `i + 1` and accept it.
    rejects(
        "helper-shadowed-parameter",
        "inc: U64 -> U64\n\
         inc w = wrapping-add-u64 w 1\n\
         \n\
         walk: U64 -> U64 -> (U64 -> U64) -> U64\n\
         walk i n inc = if lt-u64 i n then walk (inc i) n inc else i\n\
         \n\
         main: Int\n\
         main = 0\n",
        "not proved terminating",
    );
}

#[test]
fn a_let_bound_helper_name_is_not_inlined() {
    // A `let` binding shadows the top-level `inc` too; the bound function is
    // the identity, so the loop never advances.
    rejects(
        "helper-shadowed-let",
        "inc: U64 -> U64\n\
         inc w = wrapping-add-u64 w 1\n\
         \n\
         walk: U64 -> U64 -> U64\n\
         walk i n =\n\
         \x20 let inc w = w in\n\
         \x20 if lt-u64 i n then walk (inc i) n else i\n\
         \n\
         main: Int\n\
         main = 0\n",
        "not proved terminating",
    );
}

#[test]
fn an_alias_side_condition_is_renamed_with_its_alias() {
    // The rebound `b` is `a - b` under `b <= a`, and the recursive call passes
    // the rebound `b` as the first argument. Without renaming the alias's
    // exactness condition the proof reads the old `b` and accepts a loop that
    // wraps at `f 1 5 5`.
    rejects(
        "alias-side-rename",
        "f: U64 -> U64 -> U64 -> U64\n\
         f a b c =\n\
         \x20 if gt-u64 a 0 && gt-u64 b 0 then\n\
         \x20   let b = wrapping-sub-u64 a b in f b c c\n\
         \x20 else 0\n\
         \n\
         main: Int\n\
         main = 0\n",
        "not proved terminating",
    );
}

#[test]
fn a_wrapping_stride_past_the_range_is_refused() {
    // `stride (2^64 - 8) (2^64 - 1)` takes one step to the maximum word plus
    // eight, which wraps to `0`, so `off < limit` stays true and the loop runs
    // forever. A wrapping step needs its next value bounded, which a strict
    // guard alone does not supply once the step is wider than one.
    rejects(
        "wrapping-stride",
        "stride: U64 -> U64 -> Unit\n\
         stride off limit =\n\
         \x20 if lt-u64 off limit then stride (wrapping-add-u64 off 16) limit else ()\n\
         \n\
         main: Int\n\
         main = 0\n",
        "not proved terminating",
    );
}

#[test]
fn an_inclusive_guard_does_not_justify_a_wrapping_increment() {
    // `up 0 (2^64 - 1)` steps `lo` to the maximum word, where `lo > hi` is
    // false, so it increments again and wraps to `0`: the loop is infinite.
    // The strict guard `lo < hi` would bound the step; the inclusive one does
    // not, and the proof must tell them apart.
    rejects(
        "wrapping-inclusive-guard",
        "up: U64 -> U64 -> U64\n\
         up lo hi = if gt-u64 lo hi then 0 else up (wrapping-add-u64 lo 1) hi\n\
         \n\
         main: Int\n\
         main = 0\n",
        "not proved terminating",
    );
}

// ------------------------------------ soundness review: eight refused shapes

#[test]
fn a_u128_parameter_gets_no_width_fact_it_cannot_satisfy() {
    // `u128::MAX as i128` is `-1`, so the width fact read that way said
    // `n <= -1`, contradicting the carrier's own `n >= 0` and making every
    // proof over a `U128` parameter vacuous. `spin` never moves, so it must
    // be refused.
    rejects(
        "u128-vacuous-width",
        "#[decreases(n)]\n\
         spin: U128 -> U128\n\
         spin n = spin n\n\
         \n\
         main: Int\n\
         main = 0\n",
        "did not strictly decrease",
    );
}

#[test]
fn a_signed_wrapping_add_owes_its_lower_bound() {
    // `wrapping-add-i64` is the exact sum only inside `[min, max]`. The guard
    // gives only `a > -100`, so `f (-100) (-1)` underflows to the maximum
    // word, where `a > -100` still holds and the loop runs forever.
    rejects(
        "signed-add-underflow",
        "#[decreases(a + 100)]\n\
         f: I64 -> I64 -> I64\n\
         f a b = if gt-i64 a (-100) then (if lt-i64 b 0 then f (wrapping-add-i64 a b) b else 0) else 0\n\
         \n\
         main: Int\n\
         main = 0\n",
        "exactness",
    );
}

#[test]
fn a_signed_wrapping_sub_owes_its_lower_bound() {
    // The same hole for subtraction: `wrapping-sub-i64` reads as `a - b`
    // under `b <= a` alone, but the true difference can leave the range
    // below `min`, where the wrapped value is above both operands and the
    // step is no descent.
    rejects(
        "signed-sub-overflow",
        "#[decreases(9223372036854775807 - a)]\n\
         g: I64 -> I64 -> I64\n\
         g a b = if lt-i64 b 0 then (if le-i64 b a then g (wrapping-sub-i64 a b) b else 0) else 0\n\
         \n\
         main: Int\n\
         main = 0\n",
        "exactness",
    );
}

#[test]
fn a_helper_guard_may_not_mention_a_non_formal() {
    // `plus`'s guard reads the top-level `cap`, not one of its formals, so
    // inlining the call stated the side condition at the *caller's* `cap`
    // while the body was read under the top-level one. At `cap = 0` the
    // helper returns `0` and `f 0 5 7` never advances.
    rejects(
        "helper-guard-free-variable",
        "cap: U64\n\
         cap = 0\n\
         \n\
         plus: U64 -> U64 -> U64\n\
         plus a b = if le-u64 b cap then wrapping-add-u64 a b else 0\n\
         \n\
         #[decreases(n - a)]\n\
         f: U64 -> U64 -> U64 -> U64\n\
         f a n cap = if lt-u64 a n then (if le-u64 1 cap then f (plus a 1) n cap else a) else a\n\
         \n\
         main: Int\n\
         main = 0\n",
        "not a decidable arithmetic expression",
    );
}

#[test]
fn a_pattern_bound_function_is_not_the_top_level_one() {
    // `walk`'s third parameter destructures to `Pair inc u`, so `inc` is a
    // *local* function value, not the top-level `inc`. Inlining the
    // top-level definition read the step as `i + 1`; the value passed in may
    // be any function, and `walk 0 5 (Pair id ())` never advances.
    rejects(
        "pattern-bound-function-not-inlined",
        "data Pair a b\n\
         \x20 | Pair a b\n\
         \n\
         inc: U64 -> U64\n\
         inc w = wrapping-add-u64 w 1\n\
         \n\
         walk: U64 -> U64 -> Pair (U64 -> U64) Unit -> U64\n\
         walk i n (Pair inc u) = if lt-u64 i n then walk (inc i) n (Pair inc u) else i\n\
         \n\
         main: Int\n\
         main = 0\n",
        "not proved terminating",
    );
}

#[test]
fn a_chained_helper_head_may_not_be_a_helper_formal() {
    // `inc w step = step w` applies its *second parameter*. The chained call
    // head `step` therefore names the argument, not the top-level `step`
    // (which increments); reading the top-level one made `walk` look like it
    // ascends when `id` is passed and it never moves.
    rejects(
        "helper-chained-head-is-formal",
        "step: U64 -> U64\n\
         step k = wrapping-add-u64 k 1\n\
         \n\
         inc: U64 -> (U64 -> U64) -> U64\n\
         inc w step = step w\n\
         \n\
         id: U64 -> U64\n\
         id x = x\n\
         \n\
         walk: U64 -> U64 -> U64\n\
         walk i n = if lt-u64 i n then walk (inc i id) n else i\n\
         \n\
         main: Int\n\
         main = 0\n",
        "not proved terminating",
    );
}

#[test]
fn an_alias_equation_is_not_asserted_before_its_sides() {
    // `let j = wrapping-sub-u64 i 3` is `i - 3` only under `3 <= i`. The
    // binding recorded both the equation `j == i - 3` and that obligation,
    // and the equation then discharged its own side, so `f 1` wrapped to the
    // maximum word and the loop ran forever.
    rejects(
        "alias-equation-discharges-own-side",
        "#[decreases(i)]\n\
         f: U64 -> U64\n\
         f i = let j = wrapping-sub-u64 i 3 in if gt-u64 i 0 then f j else 0\n\
         \n\
         main: Int\n\
         main = 0\n",
        "exactness",
    );
}

#[test]
fn a_guard_reading_a_wrapping_step_is_not_exact() {
    // `lt-u64 (wrapping-add-u64 i 16) n` reads the wrapping step in the
    // *guard*, where no side condition is charged, so it looked exact.
    // `f (2^64 - 8) (2^64 - 1)` steps to `8`, which is still below `n`.
    rejects(
        "guard-wrapping-step",
        "#[decreases(n - i)]\n\
         f: U64 -> U64 -> U64\n\
         f i n = if lt-u64 (wrapping-add-u64 i 16) n then f (wrapping-add-u64 i 16) n else i\n\
         \n\
         main: Int\n\
         main = 0\n",
        "exactness",
    );
}

#[test]
fn an_unknown_wrapping_width_is_not_read_as_exact() {
    // `wrapping-add-u24` names no width this reader knows, so its sum has no
    // range fact and the step is unreadable. Trusting the `wrapping-add-`
    // prefix alone read it as `i + 1` and accepted a loop whose helper
    // ignores its arguments.
    rejects(
        "unknown-wrap-width",
        "wrapping-add-u24: U64 -> U64 -> U64\n\
         wrapping-add-u24 x y = if eq-u64 x x then x else y\n\
         \n\
         #[decreases(n - i)]\n\
         f: U64 -> U64 -> U64\n\
         f i n = if lt-u64 i n then f (wrapping-add-u24 i 1) n else i\n\
         \n\
         main: Int\n\
         main = 0\n",
        "not a decidable arithmetic expression",
    );
}

// ---------------------------------- soundness review, round two: name shadowing

#[test]
fn a_parameter_named_for_a_division_step_is_not_read_as_one() {
    // `div-u64` is `halve`'s second *parameter*, so `div-u64 k 2` is whatever
    // function the caller passed. Reading the spelling as the division step
    // proved `k / 2 < k`, but `halve 5 (\x y -> x)` sticks at `k = 5`.
    rejects(
        "shadowed-division-step",
        "halve: U64 -> (U64 -> U64 -> U64) -> U64\n\
         halve k div-u64 = if gt-u64 k 0 then halve (div-u64 k 2) div-u64 else 0\n\
         \n\
         main: Int\n\
         main = 0\n",
        "not proved terminating",
    );
}

#[test]
fn a_parameter_named_for_an_arithmetic_step_is_not_read_as_one() {
    // `add` is a parameter, so `add i 1` is the caller's function, not `+`.
    // The identity leaves `i` where it is.
    rejects(
        "shadowed-add-step",
        "walk: U64 -> U64 -> (U64 -> U64 -> U64) -> U64\n\
         walk i n add = if lt-u64 i n then walk (add i 1) n add else i\n\
         \n\
         main: Int\n\
         main = 0\n",
        "not proved terminating",
    );
}

#[test]
fn a_parameter_named_for_a_wrapping_step_is_not_read_as_one() {
    // The same shadowing with the full intrinsic spelling.
    rejects(
        "shadowed-wrapping-add-step",
        "walk: U64 -> U64 -> (U64 -> U64 -> U64) -> U64\n\
         walk i n wrapping-add-u64 =\n\
         \x20 if lt-u64 i n then walk (wrapping-add-u64 i 1) n wrapping-add-u64 else i\n\
         \n\
         main: Int\n\
         main = 0\n",
        "not proved terminating",
    );
}

#[test]
fn a_parameter_named_for_a_comparison_states_no_guard_fact() {
    // `lt-u64` is a parameter, so `lt-u64 i 100` is the caller's predicate and
    // states nothing about `i`. Reading the spelling as the comparison invented
    // the guard `i < 100` that the `i + 1` step needs.
    rejects(
        "shadowed-comparison-guard",
        "f: U64 -> (U64 -> U64 -> Bool) -> U64\n\
         f i lt-u64 = if lt-u64 i 100 then f (wrapping-add-u64 i 1) lt-u64 else 0\n\
         \n\
         main: Int\n\
         main = 0\n",
        "not proved terminating",
    );
}

#[test]
fn a_signed_truncating_step_on_an_unknown_width_is_unreadable() {
    // `isize` has no range this reader can state (the word width depends on the
    // target), so `wrapping-sub-isize`'s overflow side cannot be charged and the
    // difference is not known to stay in range. Reading it as `a - b` anyway
    // would claim a step for a form that can overflow.
    rejects(
        "unknown-width-signed-sub",
        "#[decreases(n - i)]\n\
         f: Isize -> Isize -> Isize\n\
         f i n = if lt-isize i n then f (wrapping-sub-isize i 16) n else i\n\
         \n\
         main: Int\n\
         main = 0\n",
        "not a decidable arithmetic expression",
    );
}


// ------------------------- round three: locally bound names and group scoping

#[test]
fn a_parameter_named_for_a_refined_callee_keeps_its_own_meaning() {
    // `half` is `down`'s second *parameter*, so `half i` is the caller's
    // function and the top-level `half`'s postcondition `r < n` says nothing
    // about it. `down 5 (\x -> x)` never moves; only the unshadowed spelling
    // may rely on the refinement. The control below keeps this from passing
    // for the wrong reason.
    let shadowed = "half: (n: { n: Nat | n > 0 }) -> { r: Nat | r < n }\n\
         half n = n - 1\n\
         \n\
         #[decreases(i)]\n\
         down: Nat -> (Nat -> Nat) -> Nat\n\
         down i half = if i > 0 then (let j = half i in down j half) else 0\n\
         \n\
         main: Int\n\
         main = 0\n";
    match crate::common::source_frontend::check_sources(shadowed, "shadowed-refined-callee.cinch") {
        Ok(()) => panic!("shadowed-refined-callee: expected the module to be refused"),
        Err(e) => assert!(
            e.contains("not proved terminating") || e.contains("did not"),
            "shadowed-refined-callee: error {e:?} does not name a termination failure"
        ),
    }
    let unshadowed = "half: (n: { n: Nat | n > 0 }) -> { r: Nat | r < n }\n\
         half n = n - 1\n\
         \n\
         #[decreases(i)]\n\
         down: Nat -> Nat\n\
         down i = if i > 0 then (let j = half i in down j) else 0\n\
         \n\
         main: Int\n\
         main = 0\n";
    match crate::common::source_frontend::check_sources(unshadowed, "unshadowed-refined-callee.cinch") {
        Ok(()) => {}
        Err(e) => panic!("unshadowed-refined-callee: expected the module to check, got: {e}"),
    }
}

#[test]
fn a_memo_bound_function_is_not_the_top_level_one() {
    // A `~` memo binding is in scope for its whole group, so `inc` here is the
    // memo cell, not the top-level incrementing helper. Reading the top-level
    // definition made `walk` look like it ascends.
    rejects(
        "memo-bound-function",
        "inc: U64 -> U64\n\
         inc w = wrapping-add-u64 w 1\n\
         \n\
         walk: U64 -> U64 -> U64\n\
         walk i n =\n\
         \x20 let ~inc = \\x -> wrapping-sub-u64 x 3 in\n\
         \x20 if lt-u64 i n then walk (inc i) n else i\n\
         \n\
         main: Int\n\
         main = 0\n",
        "not proved terminating",
    );
}

// ------------------------------------------------- short-circuit guards

#[test]
fn a_true_conjunction_states_each_conjunct() {
    // `&&` reaches the verifier desugared to `if A then B else False`. A true
    // conjunction states both sides on their own, so the bound `i < n` holds
    // beside a conjunct the arithmetic cannot read, and the loop needs no
    // annotation.
    let source = "keep: Nat -> Bool\n\
         keep i = True\n\
         \n\
         walk: Nat -> Nat -> Nat\n\
         walk n i = if i < n && keep i then walk n (i + 1) else i\n\
         \n\
         main: Int\n\
         main = 0\n";
    match crate::common::source_frontend::check_sources(source, "true-conjunction.cinch") {
        Ok(()) => {}
        Err(e) => panic!("true-conjunction: expected the module to check, got: {e}"),
    }
}

#[test]
fn a_false_disjunction_states_each_negation() {
    // `A || B` is `if A then True else B`. A false disjunction is `not A` and
    // `not B`, each on its own, so the exit guard's first disjunct bounds the
    // measure whatever the second one reads.
    let source = "stop: Nat -> Bool\n\
         stop i = False\n\
         \n\
         #[decreases(n - i)]\n\
         walk: Nat -> Nat -> Nat\n\
         walk n i = if i >= n || stop i then i else walk n (i + 1)\n\
         \n\
         main: Int\n\
         main = 0\n";
    match crate::common::source_frontend::check_sources(source, "false-disjunction.cinch") {
        Ok(()) => {}
        Err(e) => panic!("false-disjunction: expected the module to check, got: {e}"),
    }
}

#[test]
fn a_partly_unreadable_conjunction_is_not_negated() {
    // The else branch of `A && B && C` knows only `not (A && B && C)`. Reading
    // the chain as its first two conjuncts and negating them claimed `n >= 1`
    // here, which admitted `f 0`, a loop: `minus 0 1` is `0`.
    let source = "minus: Nat -> Nat -> Nat\n\
         minus a b = if b <= a then a - b else 0\n\
         \n\
         stop: Nat -> Bool\n\
         stop n = False\n\
         \n\
         f: Nat -> Nat\n\
         f n = if n < 1 && n < 1 && stop n then 0 else f (minus n 1)\n\
         \n\
         main: Int\n\
         main = 0\n";
    match crate::common::source_frontend::check_sources(source, "partial-conjunction.cinch") {
        Ok(()) => panic!("partial-conjunction: expected the module to be refused"),
        Err(e) => assert!(
            e.contains("not proved terminating"),
            "partial-conjunction: error {e:?} does not name the termination failure"
        ),
    }
}

#[test]
fn a_true_disjunction_states_no_single_disjunct() {
    // A true `A || B` is only the disjunction, and with `B` unreadable nothing
    // is known: this loop runs forever once `i` reaches `n`.
    let source = "again: Nat -> Bool\n\
         again i = True\n\
         \n\
         #[decreases(n - i)]\n\
         walk: Nat -> Nat -> Nat\n\
         walk n i = if i < n || again i then walk n (i + 1) else i\n\
         \n\
         main: Int\n\
         main = 0\n";
    match crate::common::source_frontend::check_sources(source, "true-disjunction.cinch") {
        Ok(()) => panic!("true-disjunction: expected the module to be refused"),
        Err(e) => assert!(
            e.contains("termination proof failed"),
            "true-disjunction: error {e:?} does not name the termination failure"
        ),
    }
}

// ------------------------------------------------- callee postconditions

#[test]
fn a_dependent_result_refinement_is_a_fact_at_the_call() {
    // `skip`'s result is at least its argument, which its declaration states
    // and its body proves. The refinement names a parameter, so its arrow is
    // dependent; the caller reads it with the actual arguments substituted,
    // and `j < n` with `i <= j` bounds the measure.
    let source = "skip: (lim: Nat) -> (i: Nat) -> { r: Nat | i <= r }\n\
         skip lim i = if i < lim then skip lim (i + 1) else i\n\
         \n\
         #[decreases(n - i)]\n\
         walk: Nat -> Nat -> Nat\n\
         walk n i = let j = skip 10 i in if j < n then walk n (j + 1) else j\n\
         \n\
         main: Int\n\
         main = 0\n";
    match crate::common::source_frontend::check_sources(source, "dependent-result-refinement.cinch") {
        Ok(()) => {}
        Err(e) => panic!("dependent-result-refinement: expected the module to check, got: {e}"),
    }
}

#[test]
fn a_rebound_argument_is_the_outer_value_in_a_result_refinement() {
    // `let i = up i` passes the outer `i`. Reading the argument as the new
    // binding states `i < i`, a contradiction that proves any measure, and
    // `walk 1` climbs forever.
    let source = "up: (i: Nat) -> { r: Nat | i < r }\n\
         up i = if i < 5 then i + 1 else i + 2\n\
         \n\
         #[decreases(i)]\n\
         walk: Nat -> Nat\n\
         walk i = if i > 0 then (let i = up i in walk i) else 0\n\
         \n\
         main: Int\n\
         main = 0\n";
    match crate::common::source_frontend::check_sources(source, "rebound-refinement-argument.cinch") {
        Ok(()) => panic!("rebound-refinement-argument: expected the module to be refused"),
        Err(e) => assert!(
            e.contains("termination proof failed"),
            "rebound-refinement-argument: error {e:?} does not name the termination failure"
        ),
    }
}

#[test]
fn a_let_bound_call_has_its_declared_result_sort() {
    // `width` returns a `Nat`, so the value `w` binds is non-negative and
    // `w /= 0` is `w >= 1`: the step `i + w` advances. The call is not
    // arithmetic the reader can state, so only its declared type says so.
    let source = "width: Nat -> Nat\n\
         width i = if i < 3 then 1 else 2\n\
         \n\
         #[decreases(n - i)]\n\
         walk: Nat -> Nat -> Nat\n\
         walk n i = if i < n then (let w = width i in if w == 0 then i else walk n (i + w)) else i\n\
         \n\
         main: Int\n\
         main = 0\n";
    match crate::common::source_frontend::check_sources(source, "call-result-sort.cinch") {
        Ok(()) => {}
        Err(e) => panic!("call-result-sort: expected the module to check, got: {e}"),
    }
}

#[test]
fn an_i64_byte_count_bounds_a_wrapping_index() {
    // `bytes-len-i64 b` is the byte count as an `I64`. Read as the length,
    // with the range its carrier gives it, it bounds the measure and keeps
    // the wrapping step `i + 1` below the maximum word.
    let source = "import data/bytes\n\
         import data/machine\n\
         \n\
         #[decreases(bytes-len b - i)]\n\
         walk: Bytes -> I64 -> I64\n\
         walk b i = if 0 <= i && i < bytes-len-i64 b then walk b (wrapping-add-i64 i 1) else i\n\
         \n\
         main: Int\n\
         main = 0\n";
    match crate::common::source_frontend::check_sources(source, "i64-byte-count.cinch") {
        Ok(()) => {}
        Err(e) => panic!("i64-byte-count: expected the module to check, got: {e}"),
    }
}

// --------------------------- round four: the vocabulary is read by identity

#[test]
fn a_module_s_own_byte_count_carries_no_machine_bound() {
    // This `bytes-len-i64` is the module's own function, not the base
    // library's byte count. Reading it by its spelling stated
    // `bytes-len x <= 2^63 - 1` beside the guard `2^63 - 1 < bytes-len x`,
    // a contradiction that proved any recursion, and `walk 0 3` loops.
    rejects(
        "own-bytes-len-i64",
        "bytes-len-i64: Nat -> Nat\n\
         bytes-len-i64 x = 100000000000000000000\n\
         \n\
         #[decreases(n)]\n\
         walk: Nat -> Nat -> Nat\n\
         walk x n = if 9223372036854775807 < bytes-len-i64 x then walk x n else n\n\
         \n\
         main: Int\n\
         main = 0\n",
        "termination proof failed",
    );
}

#[test]
fn a_module_s_own_length_name_is_not_the_length_measure() {
    // `bytes-length` is not a base-library name, so this is an ordinary
    // function. Read as the baked length measure it was a `Nat`, and the
    // guard `bytes-length x < 0` contradicted that sort.
    rejects(
        "own-bytes-length",
        "bytes-length: Nat -> Nat\n\
         bytes-length x = 5\n\
         \n\
         #[decreases(n)]\n\
         walk: Nat -> Nat -> Nat\n\
         walk x n = if bytes-length x < 0 then walk x n else n\n\
         \n\
         main: Int\n\
         main = 0\n",
        "termination proof failed",
    );
}

#[test]
fn a_module_s_own_not_is_not_negation() {
    // A top-level `not` shadows the prelude's, and this one is the identity.
    // Read as negation, the else branch knew `i < n`, but `walk 3 5` takes
    // that branch with `i >= n` and climbs forever.
    rejects(
        "own-not",
        "not: Bool -> Bool\n\
         not x = x\n\
         \n\
         #[decreases(n - i)]\n\
         walk: Nat -> Nat -> Nat\n\
         walk n i = if not (i < n) then i else walk n (i + 1)\n\
         \n\
         main: Int\n\
         main = 0\n",
        "termination proof failed",
    );
}

#[test]
fn a_module_s_own_comparison_name_states_no_guard_fact() {
    // Every base comparison is spelled `lt-<carrier>`, but this `lt-any` is
    // the module's own predicate and always holds. Read as `<`, it supplied
    // the bound `i < n` the step needs.
    rejects(
        "own-lt-prefix",
        "lt-any: Nat -> Nat -> Bool\n\
         lt-any a b = True\n\
         \n\
         #[decreases(n - i)]\n\
         walk: Nat -> Nat -> Nat\n\
         walk n i = if lt-any i n then walk n (i + 1) else i\n\
         \n\
         main: Int\n\
         main = 0\n",
        "termination proof failed",
    );
}

#[test]
fn a_module_s_own_conversion_name_is_not_the_identity() {
    // This `nat-to-int` ignores its argument. Read as the value-preserving
    // conversion, the measure `5 - nat-to-int i` was `5 - i` and the guard
    // bounded it, but the guard is `0 < 5` at every `i`.
    rejects(
        "own-conversion",
        "nat-to-int: Nat -> Nat\n\
         nat-to-int x = 0\n\
         \n\
         #[decreases(5 - nat-to-int i)]\n\
         walk: Nat -> Nat\n\
         walk i = if nat-to-int i < 5 then walk (i + 1) else i\n\
         \n\
         main: Int\n\
         main = 0\n",
        "must be an integer arithmetic expression",
    );
}

#[test]
fn a_name_ending_in_sub_is_not_subtraction() {
    // The old reader took every `*-sub` name for the exact difference. Two
    // clauses keep this helper from being unfolded, and it returns its first
    // argument, so `walk 1` never moves.
    rejects(
        "suffix-sub",
        "keep-sub: Nat -> Nat -> Nat\n\
         keep-sub 0 b = 0\n\
         keep-sub a b = a\n\
         \n\
         #[decreases(n)]\n\
         walk: Nat -> Nat\n\
         walk n = if 0 < n then walk (keep-sub n 1) else 0\n\
         \n\
         main: Int\n\
         main = 0\n",
        "not a decidable arithmetic expression",
    );
}

// ------------------------------------------- non-negativity of a measure

#[test]
fn a_mixed_sort_sum_keeps_its_non_negative_obligation() {
    // `i + j` adds a `Nat` and an `Int`, and a measure is not type-checked,
    // so its first operand's sort says nothing about the sum: at `j = -1 - i`
    // it is negative. The floor `i + j >= 0` is owed at every recursive call
    // and nothing here proves it. Taking the sort from `i` skipped it and
    // accepted `walk 0 0`, which counts `j` down forever.
    let source = "#[decreases(i + j)]\n\
         walk: Nat -> Int -> Int\n\
         walk i j = if j < 1000 then walk i (j - 1) else j\n\
         \n\
         main: Int\n\
         main = 0\n";
    match crate::common::source_frontend::check_sources(source, "mixed-sort-sum.cinch") {
        Ok(()) => panic!("mixed-sort-sum: expected the module to be refused"),
        Err(e) => assert!(
            e.contains("not provably non-negative"),
            "mixed-sort-sum: error {e:?} does not name the missing floor"
        ),
    }
}

// ------------------------------------------------- the sort of an alias

#[test]
fn a_difference_is_never_a_nat() {
    // `nat-to-int i - 5` is an `Int` difference, negative for `i < 5`. The
    // reader drops the conversion and reads `i - 5`; taking the sort of its
    // first operand made `m` a `Nat`, which contradicted the guard `m < 0`
    // and proved `walk 0` terminating, though it never moves.
    let source = "#[decreases(i)]\n\
         walk: Nat -> Nat\n\
         walk i = let m = nat-to-int i - 5 in if m < 0 then walk i else 0\n\
         \n\
         main: Int\n\
         main = 0\n";
    match crate::common::source_frontend::check_sources(source, "difference-sort.cinch") {
        Ok(()) => panic!("difference-sort: expected the module to be refused"),
        Err(e) => assert!(
            e.contains("termination proof failed"),
            "difference-sort: error {e:?} does not name the termination failure"
        ),
    }
}

#[test]
fn a_declared_result_type_outranks_the_arithmetic_sort() {
    // The sum of two `Nat`s is a `Nat`, but `wrapping-add-i64` returns an
    // `I64`, and past the maximum word the sum wraps negative: `walk (2^63 -
    // 1) 1` binds `k = -2^63` and loops. The arithmetic reading is the value
    // only under its range side, so the declared result type gives `k` its
    // sort.
    let source = "#[decreases(n)]\n\
         walk: Nat -> Nat -> Nat\n\
         walk n m = if n <= 9223372036854775807 && m <= 9223372036854775807 then (let k = wrapping-add-i64 (nat-to-i64 n) (nat-to-i64 m) in if lt-i64 k 0 then walk n m else n) else n\n\
         \n\
         main: Int\n\
         main = 0\n";
    match crate::common::source_frontend::check_sources(source, "declared-result-sort.cinch") {
        Ok(()) => panic!("declared-result-sort: expected the module to be refused"),
        Err(e) => assert!(
            e.contains("termination proof failed"),
            "declared-result-sort: error {e:?} does not name the termination failure"
        ),
    }
}

#[test]
fn a_signed_count_difference_is_not_a_nat() {
    // `bytes-len-i64 b - i` is negative once `i` passes the length, and
    // `skip (bytes-new 4) 10` then sticks at `i = 10`. Read as a `Nat`, the
    // alias contradicted the guard `k < 0` and this loop needed no
    // annotation to pass.
    let source = "skip: Bytes -> I64 -> I64\n\
         skip b i = if lt-i64 i 100 then (let k = wrapping-sub-i64 (bytes-len-i64 b) i in if lt-i64 k 0 then skip b i else skip b (wrapping-add-i64 i 1)) else i\n\
         \n\
         main: Int\n\
         main = 0\n";
    match crate::common::source_frontend::check_sources(source, "signed-count-difference.cinch") {
        Ok(()) => panic!("signed-count-difference: expected the module to be refused"),
        Err(e) => assert!(
            e.contains("not proved terminating"),
            "signed-count-difference: error {e:?} does not name the termination failure"
        ),
    }
}

// ----------------------------------- callee postconditions, round two

#[test]
fn a_result_refinement_that_never_names_its_binder_states_nothing() {
    // `{ r: Nat | i < 5 }` says nothing about `r`. The callee's check used to
    // read it as a bound on its result (`0 < 5` holds of `f i = 0`), so
    // `i < 5` was never checked, and reading it at the call as a fact about
    // the argument let `walk 0` climb forever under the measure `5 - i`. The
    // declaration is now refused outright, before any body is checked.
    let source = "f: (i: Nat) -> { r: Nat | i < 5 }\n\
         f i = 0\n\
         \n\
         #[decreases(5 - i)]\n\
         walk: Nat -> Nat\n\
         walk i = let j = f i in walk (i + 1)\n\
         \n\
         main: Int\n\
         main = 0\n";
    match crate::common::source_frontend::check_sources(source, "binder-free-refinement.cinch") {
        Ok(()) => panic!("binder-free-refinement: expected the module to be refused"),
        Err(e) => assert!(
            e.contains("must mention the refined binder"),
            "binder-free-refinement: error {e:?} does not name the declaration rule"
        ),
    }
}

#[test]
fn a_result_refinement_binder_may_not_be_a_parameter() {
    // The second parameter's refinement keeps the arrows dependent, so the
    // result predicate `n < 5` names the parameter `n`, and `pred_binder`'s
    // fallback made that same `n` the refined value. Substituting the
    // argument for both stated `i < 5` at the call, a bound the callee never
    // proved. The declaration is now refused outright.
    let source = "f: (n: Nat) -> (m: { k: Nat | k <= n }) -> { r: Nat | n < 5 }\n\
         f n m = 0\n\
         \n\
         #[decreases(5 - i)]\n\
         walk: Nat -> Nat\n\
         walk i = let j = f i 0 in walk (i + 1)\n\
         \n\
         main: Int\n\
         main = 0\n";
    match crate::common::source_frontend::check_sources(source, "parameter-binder-refinement.cinch") {
        Ok(()) => panic!("parameter-binder-refinement: expected the module to be refused"),
        Err(e) => assert!(
            e.contains("must mention the refined binder"),
            "parameter-binder-refinement: error {e:?} does not name the declaration rule"
        ),
    }
}

#[test]
fn a_trusted_foreign_contract_proves_no_termination() {
    // `labs` is a C function whose refined result is only an assumption the
    // build manifest records (`#[trust-contract]`); nothing checked `i < r`.
    // The real `labs 5` is `5`, so `walk 10 5` never moves. A totality claim
    // must not rest on such a contract, so the measure has no step.
    let source = "#[trust-contract(\"probe\")]\n\
         foreign import ccall \"labs\" up: (i: I64) -> [IO] { r: I64 | i < r }\n\
         \n\
         #[decreases(n - i)]\n\
         walk: I64 -> I64 -> [IO] I64\n\
         walk n i = if lt-i64 i n then (let j = up i in walk n j) else i\n\
         \n\
         main: Int\n\
         main = 0\n";
    match crate::common::source_frontend::check_sources(source, "trusted-foreign-contract.cinch") {
        Ok(()) => panic!("trusted-foreign-contract: expected the module to be refused"),
        Err(e) => assert!(
            e.contains("termination proof failed"),
            "trusted-foreign-contract: error {e:?} does not name the termination failure"
        ),
    }
}

// ------------------------------------------------- case arms with guards

#[test]
fn a_guarded_literal_arm_excludes_nothing() {
    // When `stop n` is false the `0` arm does not match, and `n = 0` falls
    // through to `k`. Excluding the literal anyway gave that arm `k /= 0`,
    // which discharged the clamp's `1 <= k`, but `minus 0 1` is `0` and
    // `f 0` never returns.
    rejects(
        "guarded-literal-arm",
        "stop: Nat -> Bool\n\
         stop n = False\n\
         \n\
         minus: Nat -> Nat -> Nat\n\
         minus a b = if b <= a then a - b else 0\n\
         \n\
         #[decreases(n)]\n\
         f: Nat -> Nat\n\
         f n = case n of\n\
         \x20 0 | stop n -> 0\n\
         \x20 k -> f (minus k 1)\n\
         \n\
         main: Int\n\
         main = 0\n",
        "termination proof failed",
    );
}

// ------------------------------------- the size-change fallback's vocabulary

#[test]
fn a_module_s_own_nat_sub_is_no_size_change() {
    // With no annotation the size-change fallback reads the recursion. This
    // `nat-sub` is the module's own and returns its first argument; read by
    // its spelling as the base subtraction, `nat-sub n 1` was a strict
    // descent and `walk 1` passed, though it never moves.
    rejects(
        "own-nat-sub-sct",
        "nat-sub: Nat -> Nat -> Nat\n\
         nat-sub a b = a\n\
         \n\
         walk: Nat -> Nat\n\
         walk n = if 0 < n then walk (nat-sub n 1) else 0\n\
         \n\
         main: Int\n\
         main = 0\n",
        "not proved terminating",
    );
}

#[test]
fn a_module_s_own_nat_div_is_no_size_change() {
    // The same for division: under the guard `0 < n` the base `nat-div n 2`
    // halves `n`, but this one returns `n` unchanged.
    rejects(
        "own-nat-div-sct",
        "nat-div: Nat -> Nat -> Nat\n\
         nat-div a b = a\n\
         \n\
         walk: Nat -> Nat\n\
         walk n = if 0 < n then walk (nat-div n 2) else 0\n\
         \n\
         main: Int\n\
         main = 0\n",
        "not proved terminating",
    );
}

// ------------------------------------------- the instance a method runs

#[test]
fn a_user_instance_s_plus_is_not_arithmetic() {
    // The base defines `Add` only at `Nat` and `Int`, so this module may
    // give `U64` one, and its `+` ignores the step. The name `+` resolves to
    // the base method, but the call dispatches through this instance, so
    // `i + 1` is no step and `walk 10 0` never moves.
    let source = "instance Add_U64: Add U64\n\
         \x20 (+) a b = a\n\
         \n\
         #[decreases(n - i)]\n\
         walk: U64 -> U64 -> U64\n\
         walk n i = if lt-u64 i n then walk n (i + 1) else i\n\
         \n\
         main: Int\n\
         main = 0\n";
    match crate::common::source_frontend::check_sources(source, "user-add-instance.cinch") {
        Ok(()) => panic!("user-add-instance: expected the module to be refused"),
        Err(e) => assert!(
            e.contains("termination proof failed"),
            "user-add-instance: error {e:?} does not name the termination failure"
        ),
    }
}

#[test]
fn a_user_instance_s_minus_is_no_size_change() {
    // The same through the size-change fallback: with no annotation, `n - 1`
    // read as the base subtraction was a strict descent, but this `Sub U64`
    // instance returns `n`.
    let source = "instance Sub_U64: Sub U64\n\
         \x20 (-) a b = a\n\
         \n\
         walk: U64 -> U64\n\
         walk n = if gt-u64 n 0 then walk (n - 1) else 0\n\
         \n\
         main: Int\n\
         main = 0\n";
    match crate::common::source_frontend::check_sources(source, "user-sub-instance.cinch") {
        Ok(()) => panic!("user-sub-instance: expected the module to be refused"),
        Err(e) => assert!(
            e.contains("not proved terminating"),
            "user-sub-instance: error {e:?} does not name the termination failure"
        ),
    }
}

#[test]
fn a_with_supplied_wrapping_instance_reads_as_its_intrinsic() {
    // The base's `WrappingSubI64: Sub I64` is defined as `(-) x y =
    // wrapping-sub-i64 x y`, so a `with (sub = WrappingSubI64)` supply makes
    // the operator mean that intrinsic: the call reads as `wrapping-sub-i64`,
    // exact under the guard `1 <= n` the branch supplies, and the loop is a
    // real countdown. This is the accepted half of the dictionary-selected
    // reading; the refused half is a module's own instance
    // (`a_user_instance_s_plus_is_not_arithmetic`).
    let source = "#[decreases(n)]\n\
         walk: I64 -> I64\n\
         walk n = with (sub = WrappingSubI64) in if gt-i64 n 0 then walk (n - 1) else 0\n\
         \n\
         main: Int\n\
         main = 0\n";
    match crate::common::source_frontend::check_sources(source, "with-supplied-wrapping.cinch") {
        Ok(()) => {}
        Err(e) => panic!("with-supplied-wrapping: expected the module to check, got: {e}"),
    }
}

#[test]
fn a_with_supplied_wrapping_instance_still_needs_its_side_condition() {
    // The same supply, but the step runs under a guard that does not bound
    // it: `lt-i64 n 100` gives no `1 <= n`, so the wrapping subtraction's
    // exactness side is unproved and the increment has no reading. A
    // dictionary-supplied instance grants the intrinsic's meaning, never a
    // reading free of the intrinsic's side conditions.
    let source = "#[decreases(n)]\n\
         walk: I64 -> I64\n\
         walk n = with (sub = WrappingSubI64) in if lt-i64 n 100 then walk (n + 1) else 0\n\
         \n\
         main: Int\n\
         main = 0\n";
    match crate::common::source_frontend::check_sources(source, "with-supplied-wrapping-refused.cinch") {
        Ok(()) => panic!("with-supplied-wrapping-refused: expected the module to be refused"),
        Err(e) => assert!(
            e.contains("not a decidable arithmetic expression"),
            "with-supplied-wrapping-refused: error {e:?} does not name the unreadable step"
        ),
    }
}

#[test]
fn a_rebound_measure_variable_drops_its_stale_alias_equations() {
    // `let m = n + 1` records `m == n + 1`, and the inner `let n = m - 10`
    // rebinds `n`. The alias equations name the same variable the hypothesis
    // does, so the rebinding must rewrite them too: left stale, the step
    // resolution substituted through the cycle (`m -> n + 1 -> m - 9 -> ...`)
    // and "proved" `m - 36 < n` from the correct `m == n + 1`, accepting
    // `walk 20 -> walk 21 -> ...` forever.
    rejects(
        "shadow-stale-alias-equation",
        "#[decreases(n)]\n\
         walk: U64 -> U64\n\
         walk n =\n\
         \x20 let m = wrapping-add-u64 n 1 in\n\
         \x20 if gt-u64 m 10 then (let n = wrapping-sub-u64 m 10 in walk m) else 0\n\
         \n\
         main: Int\n\
         main = 0\n",
        "termination proof failed",
    );
}

#[test]
fn a_rebound_measure_variable_keeps_a_real_descent() {
    // The same rebinding shape, but the step really descends: the inner
    // `let k = m - 1` is a genuine countdown, so the loop is total. This is
    // the positive half of the stale-alias rule, and it must not be lost to
    // the fix.
    accepts(
        "shadow-real-descent",
        "#[decreases(n)]\n\
         walk: U64 -> U64\n\
         walk n =\n\
         \x20 let m = n in\n\
         \x20 if gt-u64 m 1 then (let k = wrapping-sub-u64 m 1 in walk k) else 0\n\
         \n\
         main: Int\n\
         main = 0\n",
    );
}

// ---------------------------------------- top-level lambda values

#[test]
fn a_top_level_lambda_value_reads_the_lambdas_parameters() {
    // `va = \n -> ...` records no pattern arity, so a call into it from a
    // mutual group carried more arguments than the definition's own arity and
    // the size-change check gave up with an arity complaint. The value is that
    // lambda: its parameters are the definition's, so the group is read as the
    // real call cycle it is and refused for the actual reason.
    rejects(
        "top-lambda-mutual-descent",
        "va: Int -> Int\n\
         va = \\n -> if n == 0 then 0 else vb n\n\
         vb: Int -> Int\n\
         vb = \\n -> if n == 0 then 1 else va n\n\
         \n\
         main: Int\n\
         main = if va 4 == 0 then 0 else 1\n",
        "mutually recursive definitions",
    );
}

#[test]
fn a_top_level_lambda_value_that_descends_nowhere_is_refused() {
    // The single-definition spelling of the same arity rule: the lambda's
    // parameter is the definition's, so the self-loop is read and refused.
    rejects(
        "top-lambda-single-loop",
        "va: Int -> Int\n\
         va = \\n -> if n == 0 then 0 else va n\n\
         \n\
         main: Int\n\
         main = 0\n",
        "not proved terminating",
    );
}

#[test]
fn a_top_level_lambda_value_that_does_not_descend_is_refused() {
    // Reading the lambda's parameters must not turn the arity fix into a
    // proof: this loop applies its own parameter unchanged at the same size.
    rejects(
        "top-lambda-self-loop",
        "va: Nat -> Int\n\
         va = \\n -> va n\n\
         \n\
         main: Int\n\
         main = va 0\n",
        "not proved terminating",
    );
}

#[test]
fn a_partial_application_of_a_top_level_lambda_value_is_refused() {
    // The lambda takes one parameter; a call that supplies fewer arguments
    // than that arity is a partial application, not a full call, and it
    // descends nowhere.
    // `va n` under a two-parameter lambda supplies one argument to a
    // one-parameter call, so the refusal here is the type, not the arity.
    rejects(
        "top-lambda-partial-application",
        "va: Nat -> Nat -> Int\n\
         va = \\n m -> va n\n\
         \n\
         main: Int\n\
         main = va 1 2\n",
        "type mismatch",
    );
}

// --------------------------------------- eager value cycles

#[test]
fn an_eager_self_referencing_value_is_named_as_an_eager_cycle() {
    // A nullary value that reads itself outside any lambda loops while it
    // initializes. The refusal names the eager reference cycle rather than
    // reporting a termination failure of a `spec`/`proof` definition.
    rejects(
        "eager-value-self",
        "a: Nat\n\
         a = a + 1\n\
         \n\
         main: Int\n\
         main = 0\n",
        "is part of an eager reference cycle",
    );
}

#[test]
fn a_runtime_spin_does_not_claim_to_be_a_spec_definition() {
    // A runtime definition that fails its termination check is refused as a
    // runtime definition. The message must not call it a `spec`/`proof`
    // definition, which it is not.
    rejects(
        "runtime-spin-wording",
        "spin: Nat -> Int\n\
         spin n = spin n\n\
         \n\
         main: Int\n\
         main = spin 0\n",
        "is not proved terminating",
    );
}

#[test]
fn a_runtime_spin_is_never_described_as_a_spec() {
    // The same refusal must not mention the logical fragment's wording.
    let source = "spin: Nat -> Int\n\
         spin n = spin n\n\
         \n\
         main: Int\n\
         main = spin 0\n";
    match check("runtime-spin-wording-absent", source) {
        Ok(()) => panic!("runtime-spin-wording-absent: expected the module to be refused"),
        Err(error) => assert!(
            !error.contains("`spec`/`proof` definition"),
            "runtime-spin-wording-absent: error {error:?} calls a runtime definition a `spec`/`proof` definition"
        ),
    }
}

#[test]
fn a_spec_still_says_it_is_a_spec_definition() {
    // The logical wording stays where it belongs.
    rejects(
        "spec-wording",
        "spec s: Nat -> Int\n\
         s n = s n\n\
         \n\
         main: Int\n\
         main = 0\n",
        "is a `spec`/`proof` definition and must terminate",
    );
}

// ---------------------------------- non-call recursive references

#[test]
fn a_recursive_value_passed_as_an_argument_is_a_cycle() {
    // `fa` and `fb` are mutually recursive, and `fb` reaches `fa` only by
    // being passed to `apply`. A reference that is not the head of a call
    // still reaches the definition, so the cycle must be refused.
    rejects(
        "non-call-peer-reference",
        "apply: (Nat -> Int) -> Nat -> Int\n\
         apply f x = f x\n\
         \n\
         fa: Nat -> Int\n\
         fa n = apply fb n\n\
         \n\
         fb: Nat -> Int\n\
         fb n = fa n\n\
         \n\
         main: Int\n\
         main = fa 3\n",
        "not proved terminating",
    );
}

#[test]
fn a_recursive_value_aliased_by_a_let_is_a_cycle() {
    // `let g = vb` holds the reference; applying `g` runs `vb`, which calls
    // back. The alias must not hide the cycle.
    rejects(
        "let-alias-peer-reference",
        "vb: Nat -> Int\n\
         vb n = vb n\n\
         \n\
         use: Nat -> Int\n\
         use n =\n\
         \x20 let g = vb in\n\
         \x20 g n\n\
         \n\
         main: Int\n\
         main = use 0\n",
        "not proved terminating",
    );
}

#[test]
fn a_recursive_value_stored_in_a_tuple_field_is_a_cycle() {
    // A tuple field holds the reference; a cycle that turns on the field is
    // still a cycle.
    rejects(
        "tuple-field-peer-reference",
        "pair: (Nat -> Int, Nat)\n\
         pair = (\\n -> fst pair n, 0)\n\
         \n\
         fst: (Nat -> Int, Nat) -> (Nat -> Int)\n\
         fst p = case p of (f, _) -> f\n\
         \n\
         main: Int\n\
         main = 0\n",
        "not proved terminating",
    );
}

// ------------------------------ structural combinators by identity

#[test]
fn a_user_classes_map_is_not_a_structural_combinator() {
    // Any class may declare `map`. This one's `map` applies the function to a
    // value it already had, without descending, so the recursion below never
    // gets smaller and must be refused.
    rejects(
        "user-class-map-not-structural",
        "signature Mapper c\n\
         \x20 map: (c -> Int) -> c -> Int\n\
         \n\
         instance Mapper_Nat: Mapper Nat\n\
         \x20 map g x = g (x + 1)\n\
         \n\
         spec s: Nat -> Int\n\
         s n = map s n\n\
         \n\
         main: Int\n\
         main = 0\n",
        "is a `spec`/`proof` definition and must terminate",
    );
}

#[test]
fn a_user_classes_map_that_descends_nothing_is_refused_for_a_runtime_definition_too() {
    // The same shape without `spec`: a runtime definition must also be
    // refused, and named as a runtime definition.
    rejects(
        "user-class-map-runtime",
        "signature Mapper c\n\
         \x20 map: (c -> Int) -> c -> Int\n\
         \n\
         instance Mapper_Nat: Mapper Nat\n\
         \x20 map g x = g (x + 1)\n\
         \n\
         f: Nat -> Int\n\
         f n = map f n\n\
         \n\
         main: Int\n\
         main = 0\n",
        "not proved terminating",
    );
}

// ------------------------------------------ local letrec groups

#[test]
fn a_local_letrec_self_loop_is_refused() {
    // A local `letrec` member's recursion is a real loop. It used to be
    // invisible to the reader, which only walked the definition's body.
    rejects(
        "local-letrec-self-loop",
        "main: Int\n\
         main =\n\
         \x20 letrec go: Nat -> Int; go = \\k -> go (k + 1) in\n\
         \x20 go 0\n",
        "not proved terminating",
    );
}

#[test]
fn a_local_letrec_self_loop_inside_a_spec_is_refused() {
    // The logical path checks the definition's own body; a loop hidden in a
    // local `letrec` group would still inhabit a `Prop`, so the group is
    // checked there too.
    rejects(
        "local-letrec-spec-loop",
        "spec s: Nat -> Int\n\
         s n = letrec go: Nat -> Int; go = \\k -> go k in go n\n\
         \n\
         main: Int\n\
         main = 0\n",
        "not proved terminating",
    );
}

#[test]
fn a_local_letrec_member_descending_structurally_is_admitted() {
    // The positive half: a group member that really descends stays admitted.
    accepts(
        "local-letrec-structural",
        "data Peano\n\
         \x20 | Pz\n\
         \x20 | Ps Peano\n\
         \n\
         main: Int\n\
         main =\n\
         \x20 letrec down: Peano -> Int; down = \\p -> case p of Pz -> 0; Ps q -> down q in\n\
         \x20 down Pz\n",
    );
}

#[test]
fn a_local_letrec_member_reaching_the_enclosing_definition_is_refused() {
    // A group member that calls the enclosing definition at the same size is
    // a cycle through the group. The enclosing definition supplies its own
    // lambda's parameter as the argument, so the call passes a full telescope
    // and descends nowhere.
    rejects(
        "local-letrec-into-enclosing",
        "va: Nat -> Int\n\
         va = \\n -> letrec go: Nat -> Int; go = \\k -> va k in go n\n\
         \n\
         main: Int\n\
         main = va 0\n",
        "not proved terminating",
    );
}

#[test]
fn a_local_letrec_member_that_only_passes_the_value_is_still_checked() {
    // A group member that holds a reference to the enclosing definition and
    // never calls it is admitted: the group check reads calls, and a stored
    // reference is not one.
    accepts(
        "local-letrec-stored-reference",
        "va: Nat -> Int\n\
         va = \\n -> letrec go: Nat -> Int -> Int; go = \\k m -> m in go n 0\n\
         \n\
         main: Int\n\
         main = va 0\n",
    );
}

// ---------------------------------------- method dispatch back edges

#[test]
fn a_call_back_through_a_user_instance_is_a_cycle() {
    // `run` is a class method, and this instance's `run` calls `helper`,
    // which calls `run` again. A method call dispatches to the selected
    // instance's unit, so the back edge through it closes a real cycle.
    rejects(
        "instance-method-back-edge",
        "signature Run a\n\
         \x20 run: a -> Nat -> Int\n\
         \n\
         data T\n\
         \x20 | T0: T\n\
         \n\
         instance Run_T: Run T\n\
         \x20 run t n = helper t n\n\
         \n\
         helper: T -> Nat -> Int\n\
         helper t n = run t n\n\
         \n\
         main: Int\n\
         main = helper T0 3\n",
        "not proved terminating",
    );
}

#[test]
fn a_method_call_that_descends_is_still_admitted() {
    // The positive half: an instance method whose recursion descends over
    // its own argument is a structural cycle and stays admitted. The edge is
    // read, and it descends.
    accepts(
        "instance-method-descends",
        "data Peano\n\
         \x20 | Pz\n\
         \x20 | Ps Peano\n\
         \n\
         signature Down a\n\
         \x20 down: a -> Int\n\
         \n\
         instance Down_Peano: Down Peano\n\
         \x20 down p = case p of Pz -> 0; Ps q -> down q\n\
         \n\
         main: Int\n\
         main = 0\n",
    );
}

// ------------------- dispatch edges keyed and resolved at solve time (F1)

#[test]
fn a_method_call_whose_instance_is_only_known_at_solve_time_is_a_cycle() {
    // `Run ?lit` carries a free metavariable while the body is walked, so the
    // walk resolves no instance and records no site. The literal's type is
    // fixed only when wants solve, which is after the walk: the solve-time
    // edge must therefore join the graph under the same key every other row
    // uses, or the cycle is cut and the program is accepted.
    rejects(
        "dispatch-solve-time-key",
        "signature Run a\n\
         \x20 run: a -> Nat -> Int\n\
         instance Run_Int: Run Int\n\
         \x20 run x n = helper n\n\
         helper: Nat -> Int\n\
         helper n = run 0 n\n\
         main: Int\n\
         main = helper 3\n",
        "not proved terminating",
    );
}

// ------------------------------ a method used as a value (F2)

#[test]
fn a_method_value_passed_as_an_argument_is_a_cycle() {
    // `run` is passed to `apply` rather than called here, so the walk sees a
    // bare `DictProj`. It still reaches the instance's unit: whatever holds
    // the method can apply it, and the cycle through `helper` must be refused.
    rejects(
        "dispatch-method-value",
        "signature Run a\n\
         \x20 run: a -> Nat -> Int\n\
         data T\n\
         \x20 | T0: T\n\
         instance Run_T: Run T\n\
         \x20 run t n = helper t n\n\
         apply: (T -> Nat -> Int) -> T -> Nat -> Int\n\
         apply f t n = f t n\n\
         helper: T -> Nat -> Int\n\
         helper t n = apply run t n\n\
         main: Int\n\
         main = helper T0 3\n",
        "not proved terminating",
    );
}

// --------------------------------- letrec sibling calls (F3)

#[test]
fn a_local_letrec_sibling_cycle_is_refused() {
    // `ping` calls `pong` and `pong` calls `ping`: neither is the enclosing
    // definition, so only the group's own nodes carry the cycle.
    rejects(
        "letrec-sibling-cycle",
        "main: Int\n\
         main =\n\
         \x20 letrec\n\
         \x20   ping: Nat -> Int\n\
         \x20   pong: Nat -> Int\n\
         \x20   ping = \\k -> pong k\n\
         \x20   pong = \\k -> ping k\n\
         \x20 in ping 0\n",
        "not proved terminating",
    );
}

#[test]
fn a_local_letrec_member_passed_as_a_value_is_a_cycle() {
    // The member is referenced as a value (`apply go n`), not called at this
    // site, so the reference must still record an edge.
    rejects(
        "letrec-member-value",
        "apply: (Nat -> Int) -> Nat -> Int\n\
         apply f x = f x\n\
         va: Nat -> Int\n\
         va = \\n -> letrec go: Nat -> Int; go = \\k -> va k in apply go n\n\
         main: Int\n\
         main = va 0\n",
        "not proved terminating",
    );
}

#[test]
fn a_local_letrec_member_that_captures_is_still_admitted() {
    // The member reads an enclosing parameter, so its self-call carries that
    // captured word before its own argument. The capture prefix is stripped,
    // and the structural descent is read: the loop is total.
    accepts(
        "letrec-capture-admitted",
        "data Peano\n\
         \x20 | Pz\n\
         \x20 | Ps Peano\n\
         \n\
         va: Int -> Peano -> Int\n\
         va n p =\n\
         \x20 letrec go: Peano -> Int; go = \\q -> case q of Pz -> n; Ps r -> go r in\n\
         \x20 go p\n\
         \n\
         main: Int\n\
         main = 0\n",
    );
}

// --------------------- a propagated dictionary's back edge (F5)

#[test]
fn a_method_call_through_a_propagated_dictionary_is_a_cycle() {
    // `poly` takes the `Run` dictionary from its caller, and the instance's
    // own `run` calls `poly`. The supply site is where the definition reaches
    // the instance's method, so the back edge is a cycle.
    rejects(
        "dispatch-propagated-dictionary",
        "signature Run a\n\
         \x20 run: a -> Nat -> Int\n\
         data T\n\
         \x20 | T0: T\n\
         instance Run_T: Run T\n\
         \x20 run t n = poly t n\n\
         poly: Run a => a -> Nat -> Int\n\
         poly x n = run x n\n\
         main: Int\n\
         main = 0\n",
        "not proved terminating",
    );
}

// -------- a wrapping I64 countdown wraps for negatives and diverges

#[test]
fn an_unguarded_wrapping_i64_countdown_in_a_local_member_is_refused() {
    // `wrapping-sub-i64 k 1` underflows at `k = minBound`, so a member that
    // steps by it never reaches zero from a negative argument. The guard is
    // written so it cannot bound the step.
    rejects(
        "letrec-wrapping-i64-countdown",
        r#"
recur: I64 -> Int
recur n =
  letrec f: I64 -> Int; f = \k -> if gt-i64 0 k then 0 else f (wrapping-sub-i64 k 1) in
  f n
main: Int
main = 0
"#,
        "not proved terminating",
    );
}

#[test]
fn a_mutual_local_group_stepping_a_wrapping_i64_is_refused() {
    // The same divergence spread over two members.
    rejects(
        "letrec-wrapping-i64-mutual",
        r#"
main: Int
main =
  letrec
    ev: I64 -> Int
    od: I64 -> Int
    ev = \k -> if gt-i64 0 k then 0 else od (wrapping-sub-i64 k 1)
    od = \k -> if gt-i64 0 k then 1 else ev (wrapping-sub-i64 k 1)
  in ev 3
"#,
        "not proved terminating",
    );
}

// ---- a dictionary forwarded through a chain of definitions

#[test]
fn a_dictionary_forwarded_through_two_definitions_is_a_cycle() {
    // `Run_T.run` supplies the `Run T` dictionary to `poly`, which forwards it
    // to `poly2`, which dispatches `run` through it. The summary has to follow
    // the forwarded binder, or the chain from the instance back to itself is
    // invisible.
    rejects(
        "dispatch-forwarded-chain",
        r#"
signature Run a
  run: a -> Nat -> Int
data T | T0: T
instance Run_T: Run T
  run t n = poly t n
poly: Run a => a -> Nat -> Int
poly x n = poly2 x n
poly2: Run a => a -> Nat -> Int
poly2 x n = run x n
main: Int
main = poly T0 0
"#,
        "not proved terminating",
    );
}

#[test]
fn a_local_letrec_member_calling_out_to_a_mutual_helper_is_a_cycle() {
    // The member's call to `other` is the definition's call: a descent on the
    // body's own `other q` must not hide the member's `other k`.
    rejects(
        "letrec-member-outside-mutual",
        r#"
data Peano | Pz | Ps Peano
helper: Peano -> Int
helper p = case p of
  Ps q -> other q
  Pz -> letrec go: Peano -> Int; go = \k -> other k in go p
other: Peano -> Int
other p = helper p
main: Int
main = helper Pz
"#,
        "not proved terminating",
    );
}

// ---- an instance reached through its own sub-dictionary

#[test]
fn a_method_reached_through_an_instance_sub_dictionary_is_a_cycle() {
    // `Run (List a)` is given `Run a` and its `run` dispatches `run` on an
    // element, while `Run_T.run` hands itself to `poly`, which wraps an
    // element and dispatches through `Run (List a)`. The sub-dictionary is
    // resolved before lowering, so the cycle is read even though no separate
    // `Run_List` unit is emitted.
    rejects(
        "dispatch-sub-dictionary",
        r#"
data List a
  | Nil
  | Cons a (List a)
signature Run a
  run: a -> Nat -> Int
data T | T0: T
instance Run_T: Run T
  run t n = poly t n
poly: Run a => a -> Nat -> Int
poly x n = run (Cons x Nil) n
instance Run_List: Run a => Run (List a)
  run xs n = case xs of Nil -> 0; Cons y _ -> run y n
main: Int
main = 0
"#,
        "not proved terminating",
    );
}

// ---- a helper that rewraps its argument before dispatching

#[test]
fn a_helper_that_rewraps_its_argument_before_dispatch_is_a_cycle() {
    // `poly` passes `Ps p` to `run`, not `p`: the argument grows, so the
    // dispatch edge is not an identity mapping and the cycle has no descent.
    // An identity relation assumed by position would wrongly accept this.
    rejects(
        "dispatch-rewrap-argument",
        r#"
data Peano | Pz | Ps Peano
signature Run a
  run: a -> Peano -> Int
poly: Run a => a -> Peano -> Int
poly x p = run x (Ps p)
data T | T0: T
instance Run_T: Run T
  run t p = case p of Pz -> 0; Ps q -> poly t q
main: Int
main = run T0 (Ps Pz)
"#,
        "not proved terminating",
    );
}

#[test]
fn a_dictionary_helper_that_swaps_descending_and_non_descending_args_is_a_cycle() {
    // `swap-args x a b` passes `a` (`q < p`) into `run2`'s unused 3rd arg
    // and `b` (`Ps p`, growing!) into `run2`'s scrutinized 2nd arg.
    // Flattening origins across arguments would bleed `q < p` into the
    // 2nd arg and falsely admit this diverging recursion.
    rejects(
        "dispatch-swap-args-cycle",
        r#"
data Peano | Pz | Ps Peano
signature Run2 a
  run2: a -> Peano -> Peano -> Int
swap-args: Run2 a => a -> Peano -> Peano -> Int
swap-args x a b = run2 x b a
data T | T0: T
instance Run2_T: Run2 T
  run2 t p n = case p of
    Pz -> 0
    Ps q -> swap-args t q (Ps p)
main: Int
main = run2 T0 (Ps Pz) Pz
"#,
        "not proved terminating",
    );
}

#[test]
fn a_dictionary_helper_that_permutes_args_matching_callee_descent_is_admitted() {
    // `swap-args x a b = run2 x b a`: caller passes `(t, n, q)` where `q < p`.
    // Composition maps caller col 2 (`q`) -> callee col 2 (`b`) -> method col 1 (`p`),
    // giving strict descent on `p`.
    accepts(
        "dispatch-swap-args-admitted",
        r#"
data Peano | Pz | Ps Peano
signature Run2 a
  run2: a -> Peano -> Peano -> Int
swap-args: Run2 a => a -> Peano -> Peano -> Int
swap-args x a b = run2 x b a
data T | T0: T
instance Run2_T: Run2 T
  run2 t p n = case p of
    Pz -> 0
    Ps q -> swap-args t n q
main: Int
main = run2 T0 (Ps Pz) Pz
"#,
    );
}

#[test]
fn a_forwarded_dictionary_wrapper_that_grows_or_swaps_args_is_a_cycle() {
    // `forward-grow` forwards the `Run a` binder to `leaf`, growing the Peano
    // argument on the way; composition must erase descent and refuse the cycle.
    rejects(
        "dispatch-forwarded-grow",
        r#"
data Peano | Pz | Ps Peano
signature Run a
  run: a -> Peano -> Int
leaf: Run a => a -> Peano -> Int
leaf x p = run x p
forward-grow: Run a => a -> Peano -> Int
forward-grow x p = leaf x (Ps p)
data T | T0: T
instance Run_T: Run T
  run t p = case p of
    Pz -> 0
    Ps q -> forward-grow t q
main: Int
main = run T0 (Ps Pz)
"#,
        "not proved terminating",
    );
}

#[test]
fn a_transitive_two_level_sub_dictionary_cycle_is_refused() {
    // Two-level sub-dictionary: `Run (List (Box a))` dispatches via `Box`,
    // which dispatches back to `Run_T.run` without descending.
    rejects(
        "dispatch-two-level-subdict-cycle",
        r#"
data List a | Nil | Cons a (List a)
data Box a | MkBox a
signature Run a
  run: a -> Nat -> Int
data T | T0: T
instance Run_T: Run T
  run t n = poly t n
poly: Run a => a -> Nat -> Int
poly x n = run (Cons (MkBox x) Nil) n
instance Run_Box: Run a => Run (Box a)
  run b n = case b of MkBox y -> run y n
instance Run_List: Run a => Run (List a)
  run xs n = case xs of
    Nil -> 0
    Cons y _ -> run y n
main: Int
main = 0
"#,
        "not proved terminating",
    );
}

#[test]
fn repeated_class_constraints_dispatch_distinct_instances_and_catch_second_cycle() {
    // Two `Run` constraints `(Run a, Run b)`: position 0 (`A`) is a leaf,
    // position 1 (`B`) is in the cycle. Position lookup must not collapse both
    // wants onto slot 0.
    rejects(
        "dispatch-repeated-class-second",
        r#"
data Peano | Pz | Ps Peano
signature Run a
  run: a -> Peano -> Nat
both: (Run a, Run b) => a -> b -> Peano -> Nat
both x y p = run x p + run y p
data A | A0: A
data B | B0: B
instance Run_A: Run A
  run _ _ = 1
instance Run_B: Run B
  run b p = both A0 b p
main: Nat
main = run B0 Pz
"#,
        "not proved terminating",
    );
}

#[test]
fn a_helper_with_one_descending_and_one_non_descending_call_to_same_slot_is_a_cycle() {
    // `both-calls` invokes `run` twice on the same slot: once cleanly (`p`),
    // once growing (`Ps p`). Deduplicating sites by slot alone would keep only
    // the clean site and falsely admit the cycle.
    rejects(
        "dispatch-multi-site-same-slot",
        r#"
data Peano | Pz | Ps Peano
signature Run a
  run: a -> Peano -> Nat
both-calls: Run a => a -> Peano -> Nat
both-calls x p = run x p + run x (Ps p)
data T | T0: T
instance Run_T: Run T
  run t p = case p of
    Pz -> 0
    Ps q -> both-calls t q
main: Nat
main = run T0 (Ps Pz)
"#,
        "not proved terminating",
    );
}

#[test]
fn a_parameterized_instance_descending_through_sub_dict_is_admitted() {
    accepts(
        "dispatch-param-inst-descending",
        r#"
data Peano | Pz | Ps Peano
data List a | Nil | Cons a (List a)
signature Run a
  run: a -> Peano -> Int
poly: Run a => a -> Peano -> Int
poly x p = run (Cons x Nil) p
instance Run_Peano: Run Peano
  run t p = case p of
    Pz -> 0
    Ps q -> poly t q
instance Run_List: Run a => Run (List a)
  run xs n = case xs of
    Nil -> 0
    Cons y rest -> case run y n of _ -> run rest n
main: Int
main = run Pz (Ps Pz)
"#,
    );
}

#[test]
fn a_computed_with_dictionary_in_a_cycle_fails_closed() {
    rejects(
        "with-computed-opaque-dict-cycle",
        r#"
signature Step a
  step: a -> Nat -> Int
data T | T0: T
named instance Step_Loop: Step T
  step t n = outer True t n
named instance Step_Leaf: Step T
  step _ _ = 0
outer: Bool -> T -> Nat -> Int
outer flag t n =
  let d = if flag then Step_Loop else Step_Leaf
  in with (dict = d) in step t n
main: Int
main = outer True T0 0
"#,
        "not proved terminating",
    );
}

#[test]
fn calling_a_polymorphic_helper_twice_with_distinct_instances_catches_diverging_second() {
    rejects(
        "distinct-instances-same-callee",
        r#"
signature Run a
  run: a -> Nat -> Nat
call-run: Run a => a -> Nat -> Nat
call-run x n = run x n
data Leaf | L0: Leaf
data Loop | Lo0: Loop
instance Run_Leaf: Run Leaf
  run _ _ = 0
instance Run_Loop: Run Loop
  run t n = caller t n
caller: Loop -> Nat -> Nat
caller t n = call-run L0 n + call-run t n
main: Nat
main = caller Lo0 0
"#,
        "not proved terminating",
    );
}

#[test]
fn foldr_and_foldl_with_excess_cps_arguments_do_not_drop_callback_loops() {
    let dir = scratch("foldr-foldl-excess-args");
    let base_dir = dir.join("base");
    std::fs::create_dir_all(base_dir.join("data")).expect("create custom base dir");
    std::fs::copy(fixture_base().join("package.toml"), base_dir.join("package.toml")).expect("copy base toml");
    std::fs::copy(fixture_base().join("prelude.cinch"), base_dir.join("prelude.cinch")).expect("copy prelude");
    std::fs::write(
        base_dir.join("package.toml"),
        "schema = 2\nname = \"cinch/stdlib\"\nversion = \"0.1.0\"\n\n[[modules]]\nname = \"prelude\"\npath = \"prelude.cinch\"\nfacade = true\n\n[[modules]]\nname = \"data/list\"\npath = \"data/list.cinch\"\n",
    )
    .expect("write manifest with data/list");
    std::fs::write(
        base_dir.join("data/list.cinch"),
        "export List, Nil, Cons, foldr, foldl\n\
         data List a | Nil | Cons a (List a)\n\
         foldr: (a -> b -> b) -> b -> List a -> b\n\
         foldr f z xs = case xs of Nil -> z; Cons x rest -> f x (foldr f z rest)\n\
         foldl: (b -> a -> b) -> b -> List a -> b\n\
         foldl f z xs = case xs of Nil -> z; Cons x rest -> foldl f (f z x) rest\n",
    )
    .expect("write data/list");

    for (tag, body) in [
        (
            "foldr-cps-loop",
            "bad: List Nat -> Nat -> Int\n\
             bad xs k = foldr (\\x rec acc -> bad xs (acc + 1)) (\\acc -> acc) xs k\n",
        ),
        (
            "foldl-cps-loop",
            "bad: List Nat -> Nat -> Int\n\
             bad xs k = foldl (\\rec x acc -> bad xs (acc + 1)) (\\acc -> acc) xs k\n",
        ),
    ] {
        let entry = dir.join(format!("{tag}.cinch"));
        std::fs::write(
            &entry,
            format!("import data/list (List, Nil, Cons, foldr, foldl)\n{body}main: Int
main = 0\n"),
        )
        .expect("write entry");
        let out = Command::new(env!("CARGO_BIN_EXE_cinch"))
            .current_dir(&dir)
            .env("CINCH_BASE", &base_dir)
            .env("CINCH_STDLIB", &base_dir)
            .arg("check")
            .arg(&entry)
            .output()
            .expect("run cinch");
        assert!(
            !out.status.success(),
            "{tag}: excess-argument foldr/foldl must still audit callback and reject non-descending cycle"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn non_is_fun_letrec_value_knot_and_escaped_closure_loops_are_refused() {
    for (tag, source, needle) in [
        (
            "letrec-box-lam-loop",
            "main: Int\n\
             main = letrec f: Nat -> Int; f = let x = 0 in \\n -> f n in f 1\n",
            "not proved terminating",
        ),
        (
            "letrec-box-tuple-loop",
            "main: Int\n\
             main = letrec r: (Int, Unit -> Int); r = (0, \\() -> case r of (_, f) -> f ()) in case r of (_, f) -> f ()\n",
            "not proved terminating",
        ),
        (
            "letrec-box-ctor-case-loop",
            "main: Int\n\
             main = letrec f: Nat -> Int; f = let x = 0 in \\n -> case (0, f) of (_, g) -> g n in f 1\n",
            "not proved terminating",
        ),
        (
            "letrec-mkclos-alias-escape",
            "foo: Nat -> Int\n\
             foo n = letrec g: Nat -> Int; g x = g x in let h = g in h n\n\
             main: Int\n\
             main = 0\n",
            "not proved terminating",
        ),
        (
            "decreases-with-local-letrec-loop",
            "#[decreases(n)]\n\
             foo: Nat -> Nat\n\
             foo n = letrec go: Nat -> Nat; go k = go k in if 0 < n then foo (n - 1) else go n\n\
             main: Int\n\
             main = 0\n",
            "not proved terminating",
        ),
        (
            "logical-lambda-value-loop",
            "spec va: Nat -> Int\n\
             va = \\n -> va (n + 1)\n\
             main: Int\n\
             main = 0\n",
            "is a `spec`/`proof` definition and must terminate",
        ),
    ] {
        rejects(tag, source, needle);
    }
}

#[test]
fn logical_lambda_value_descending_structurally_is_admitted() {
    accepts(
        "logical-lambda-value-descending",
        r#"
data Peano | Pz | Ps Peano
spec vd: Peano -> Int
vd = \p -> case p of
  Pz -> 0
  Ps q -> vd q
main: Int
main = 0
"#,
    );
}

#[test]
fn over_applied_calls_do_not_strip_leading_arguments_into_descent() {
    for (tag, source, needle) in [
        (
            "over-applied-unit-runtime",
            "data Peano | Pz | Ps Peano\n\
             loop-fn: Unit -> Peano -> (Peano -> Int)\n\
             loop-fn _ p = \\k -> case p of Pz -> 0; Ps q -> loop-fn () (Ps p) q\n\
             main: Int\n\
             main = loop-fn () (Ps Pz) Pz\n",
            "not proved terminating",
        ),
        (
            "over-applied-unit-spec",
            "data Peano | Pz | Ps Peano\n\
             spec loop-spec: Unit -> Peano -> (Peano -> Int)\n\
             loop-spec _ p = \\k -> case p of Pz -> 0; Ps q -> loop-spec () (Ps p) q\n\
             main: Int\n\
             main = 0\n",
            "is a `spec`/`proof` definition and must terminate",
        ),
        (
            "over-applied-dict-mutual",
            r#"
data Peano | Pz | Ps Peano
signature Run a
  run: a -> Peano -> Int
poly: Run a => a -> Peano -> (Peano -> Int)
poly x p = \_ -> run x p
data T | T0: T
instance Run_T: Run T
  run t p = case p of Pz -> 0; Ps q -> poly t (Ps p) q
main: Int
main = run T0 (Ps Pz)
"#,
            "not proved terminating",
        ),
    ] {
        rejects(tag, source, needle);
    }

    // Eta-reduced `map` over-application (`map (bad () (Node ts)) ts`) must not strip `()`.
    let dir = scratch("over-applied-map");
    let base_dir = dir.join("base");
    std::fs::create_dir_all(base_dir.join("data")).expect("create custom base dir");
    std::fs::copy(fixture_base().join("prelude.cinch"), base_dir.join("prelude.cinch")).expect("copy prelude");
    std::fs::write(
        base_dir.join("package.toml"),
        "schema = 2\nname = \"cinch/stdlib\"\nversion = \"0.1.0\"\n\n[[modules]]\nname = \"prelude\"\npath = \"prelude.cinch\"\nfacade = true\n\n[[modules]]\nname = \"data/list\"\npath = \"data/list.cinch\"\n",
    )
    .expect("write manifest with data/list");
    std::fs::write(
        base_dir.join("data/list.cinch"),
        "export List, Nil, Cons, map\n\
         data List a | Nil | Cons a (List a)\n\
         map: (a -> b) -> List a -> List b\n\
         map f xs = case xs of Nil -> Nil; Cons x rest -> Cons (f x) (map f rest)\n",
    )
    .expect("write data/list");
    let entry = dir.join("Main.cinch");
    std::fs::write(
        &entry,
        "import data/list (List, Nil, Cons, map)\n\
         data Tree | Leaf | Node (List Tree)\n\
         bad: Unit -> Tree -> (Tree -> Int)\n\
         bad _ t = \\k -> case t of Leaf -> 0; Node ts -> case map (bad () (Node ts)) ts of _ -> 0\n\
         main: Int\n\
         main = 0\n",
    )
    .expect("write entry");
    let out = Command::new(env!("CARGO_BIN_EXE_cinch"))
        .current_dir(&dir)
        .env("CINCH_BASE", &base_dir)
        .env("CINCH_STDLIB", &base_dir)
        .arg("check")
        .arg(&entry)
        .output()
        .expect("run cinch");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!out.status.success(), "over-applied eta-reduced map must be refused");
}

#[test]
fn method_with_own_constraint_still_receives_instance_sub_dictionary() {
    rejects(
        "method-own-constraint-and-subdict",
        r#"
data Box a | MkBox a
data T | T0: T
signature Show b
  show-b: b -> Int
instance Show_Int: Show Int
  show-b x = x
signature Run a
  run: Show b => a -> b -> Int
instance Run_Box: Run a => Run (Box a)
  run (MkBox y) b = run y b
instance Run_T: Run T
  run t b = run (MkBox t) b
main: Int
main = run T0 0
"#,
        "not proved terminating",
    );
}

#[test]
fn computed_with_dictionary_through_parameterized_instance_fails_closed() {
    rejects(
        "computed-with-param-inst-cycle",
        r#"
data Box a | MkBox a
data T | T0: T
signature Step a
  step: a -> Nat -> Int
named instance Step_Box: Step a => Step (Box a)
  step (MkBox y) n = step y n
named instance Step_Box2: Step a => Step (Box a)
  step (MkBox y) n = step y n
instance Step_T: Step T
  step t n = outer True (MkBox t) n
outer: Bool -> Box T -> Nat -> Int
outer flag b n =
  let d = if flag then Step_Box else Step_Box2
  in with (dict = d) in step b n
main: Int
main = outer True (MkBox T0) 0
"#,
        "not proved terminating",
    );
}

#[test]
fn emit_ir_preserves_polymorphic_want_resolution() {
    let dir = scratch("emit-ir-wants");
    let base = fixture_base();
    let ok_file = dir.join("Ok.cinch");
    std::fs::write(
        &ok_file,
        r#"
data Peano | Pz | Ps Peano
signature Run a
  run: a -> Peano -> Int
poly: Run a => a -> Peano -> Int
poly x p = run x p
data T | T0: T
instance Run_T: Run T
  run t p = case p of Pz -> 0; Ps q -> poly t q
main: Int
main = run T0 (Ps Pz)
"#,
    )
    .expect("write Ok.cinch");
    let ok_ir = dir.join("Ok.ll");
    let ok_out = Command::new(env!("CARGO_BIN_EXE_cinch"))
        .current_dir(&dir)
        .env("CINCH_BASE", base)
        .env("CINCH_STDLIB", base)
        .args(["emit-ir", ok_file.to_str().unwrap(), "-o", ok_ir.to_str().unwrap()])
        .output()
        .expect("run cinch emit-ir on ok");
    assert!(
        ok_out.status.success(),
        "emit-ir must admit descending polymorphic call across Span/At; stderr:\n{}",
        String::from_utf8_lossy(&ok_out.stderr)
    );

    let bad_file = dir.join("Bad.cinch");
    std::fs::write(
        &bad_file,
        r#"
signature Run a
  run: a -> Nat -> Int
call-run: Run a => a -> Nat -> Int
call-run x n = run x n
data Leaf | L0: Leaf
data Loop | Lo0: Loop
instance Run_Leaf: Run Leaf
  run _ _ = 0
instance Run_Loop: Run Loop
  run t n = caller t n
caller: Loop -> Nat -> Int
caller t n = case call-run L0 n of _ -> call-run t n
main: Int
main = caller Lo0 0
"#,
    )
    .expect("write Bad.cinch");
    let bad_ir = dir.join("Bad.ll");
    let bad_out = Command::new(env!("CARGO_BIN_EXE_cinch"))
        .current_dir(&dir)
        .env("CINCH_BASE", base)
        .env("CINCH_STDLIB", base)
        .args(["emit-ir", bad_file.to_str().unwrap(), "-o", bad_ir.to_str().unwrap()])
        .output()
        .expect("run cinch emit-ir on bad");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        !bad_out.status.success(),
        "emit-ir must refuse diverging polymorphic second call"
    );
}

#[test]
fn mixed_letrec_value_knot_lambda_return_taint_and_memo_knot_are_refused() {
    for (tag, source) in [
        (
            "mixed-is-fun-and-boxed-knot",
            r#"
main: Int
main =
  letrec
    g: Unit -> Int
    g u = case r of (_, f) -> f ()
    r: (Int, Unit -> Int)
    r = (0, \() -> g ())
  in case r of (_, f) -> f ()
"#,
        ),
        (
            "lam-returning-tainted-knot-fn",
            r#"
main: Int
main =
  letrec
    r: (Int, Unit -> Int)
    r = (0, \() -> ((\() -> case r of (_, f) -> f) ()) ())
  in case r of (_, f) -> f ()
"#,
        ),
    ] {
        rejects(tag, source, "not proved terminating");
    }

    // 4c: recursive `~` memo knot invoking its own delayed closure (`(demand x) ()`).
    let dir = scratch("lazy-memo-knot");
    let entry = dir.join("Main.cinch");
    std::fs::write(
        &entry,
        "loop: forall r. [Eval r] Int\n\
         loop =\n\
           letrec ~ x: Unit -> [Eval r] Int; ~ x = \\() -> (demand x) ()\n\
           in (demand x) ()\n\
         main: Int\n\
         main = 0\n",
    )
    .expect("write memo knot");
    let out = Command::new(env!("CARGO_BIN_EXE_cinch"))
        .current_dir(&dir)
        .arg("check")
        .arg(&entry)
        .output()
        .expect("run cinch on real stdlib");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        !out.status.success(),
        "recursive ~ memo closure cycle must be refused by termination checker; stderr:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn mutual_cycle_mixing_cancellable_diverges_and_unannotated_helper_is_refused() {
    rejects(
        "mixed-cancellable-diverges-unannotated-jpl",
        r#"
#![profile "jpl"]
export main

#[diverges]
#[recursion "tail"]
#[stack "constant"]
f: Nat -> Nat
f n = g n

g: Nat -> Nat
g n = 1 + f n

main: Nat -> Nat
main x =
  let _ = decide (x < 100)
  in let _ = decide (0 < x)
  in 0
"#,
        "participates in a cycle with `#[diverges]`",
    );
}

#[test]
fn delay_and_erased_param_local_knots_and_clocked_later_fix_force_are_refused() {
    for (tag, source, needle) in [
        (
            "delay-returning-tainted-knot-fn",
            r#"
main: Int
main =
  letrec
    r: (Int, Unit -> Int)
    r = (0, \() ->
      let th = delay (\() -> case r of (_, f) -> f)
      in (force th) ())
  in case r of (_, f) -> f ()
"#,
            "not proved terminating",
        ),
        (
            "erased-param-knot-fn",
            r#"
main: Int
main =
  letrec
    r: (Int, Nat %0 -> Int)
    r = (0, \_ -> case r of (_, f) -> f 0)
  in case r of (_, f) -> f 0
"#,
            "region escape",
        ),
        (
            "erased-param-curried-knot-fn",
            r#"
main: Int
main =
  letrec
    r: (Int, Nat %0 -> Unit -> Int)
    r = (0, \_ -> \() -> case r of (_, f) -> (f 0) ())
  in case r of (_, f) -> (f 0) ()
"#,
            "region escape",
        ),
        (
            "direct-thunk-knot-force",
            r#"
main: Int
main =
  letrec
    th: [] Int
    th = delay (\() -> force th)
  in force th
"#,
            "multiplicity %aff",
        ),
        (
            "delay-let-force-tainted-knot-fn",
            r#"
main: Int
main =
  letrec
    r: (Int, Unit -> Int)
    r = (0, \() ->
      let th = delay (\() -> case r of (_, f) -> f)
      in let f = force th
      in f ())
  in case r of (_, f) -> f ()
"#,
            "not proved terminating",
        ),
        (
            "laterfix-unguarded-force-value",
            r#"
spin: Int
spin = laterFix (\x -> force x)

main: Int
main = 0
"#,
            "clocked `Later k a`",
        ),
        (
            "laterfix-unguarded-force-closure",
            r#"
spinFn: Unit -> Int
spinFn = laterFix (\f -> \() -> (force f) ())

main: Int
main = 0
"#,
            "clocked `Later k a`",
        ),
    ] {
        rejects(tag, source, needle);
    }
}

#[test]
fn class_method_diverges_cycles_decl_order_and_spawn_dispatch_are_refused() {
    for (tag, source) in [
        (
            "pure-diverges-class-cycle-jpl",
            r#"
#![profile "jpl"]
export main

signature Step a
  step: a -> Nat -> Nat

data T | T0: T

#[diverges]
#[recursion "tail"]
#[stack "constant"]
f: Nat -> Nat
f n = step T0 n

instance Step_T: Step T
  #[diverges]
  #[recursion "tail"]
  #[stack "constant"]
  step _ n = f n

main: Nat -> Nat
main x =
  let _ = decide (x < 100)
  in let _ = decide (0 < x)
  in 0
"#,
        ),
        (
            "pure-diverges-class-cycle-timeout",
            r#"
signature Step a
  step: a -> Nat -> [IO r] Nat

data T | T0: T

#[diverges]
f: Nat -> [IO r] Nat
f n = step T0 n

instance Step_T: Step T
  #[diverges]
  step _ n = f n

main: [IO r] Int
main = case timeout 100 (let _ = f 0 in 0) of
  None -> 0
  Some x -> x
"#,
        ),
        (
            "decl-order-cancellable-calling-unannotated-helper-then-uncancellable",
            r#"
#[diverges]
f: Runtime r => Nat -> [Cancel r] Nat
f n = if poll-cancel () then 0 else u n

u: Nat -> Nat
u n = w n

#[diverges]
w: Nat -> Nat
w n = w (n + 1)

main: [IO r] Int
main = with-background (let _ = f 0 in ()) 0
"#,
        ),
        (
            "with-background-direct-instance-method-uncancellable-diverges",
            r#"
signature Div a
  div-m: a -> Unit

data T | T0: T

#[diverges]
spin: Unit -> Unit
spin u = spin u

instance Div_T: Div T
  div-m _ = spin ()

main: [IO r] Int
main = with-background (let _ = div-m T0 in ()) 0
"#,
        ),
        (
            "timeout-polymorphic-helper-instance-method-uncancellable-diverges",
            r#"
signature Div a
  div-m: a -> Unit

data T | T0: T

#[diverges]
spin: Unit -> Unit
spin u = spin u

instance Div_T: Div T
  div-m _ = spin ()

poly: Div a => a -> Unit
poly x = div-m x

main: [IO r] Int
main = case timeout 100 (let _ = poly T0 in 0) of
  None -> 0
  Some x -> x
"#,
        ),
        (
            "caller-polymorphic-with-background-wrapper-instance-method-diverges",
            r#"
signature Div a
  div-m: a -> Unit

data T | T0: T

#[diverges]
spin: Unit -> Unit
spin u = spin u

instance Div_T: Div T
  div-m _ = spin ()

wrap-bg: (Div a, Runtime r) => a -> [Async r, Cancel r] Int
wrap-bg x = with-background (let _ = div-m x in ()) 0

main: [IO r] Int
main = wrap-bg T0
"#,
        ),
    ] {
        let dir = scratch(tag);
        let entry = dir.join("Main.cinch");
        std::fs::write(&entry, source).expect("write test case");
        let out = Command::new(env!("CARGO_BIN_EXE_cinch"))
            .current_dir(&dir)
            .arg("check")
            .arg(&entry)
            .output()
            .expect("run cinch on real stdlib");
        let _ = std::fs::remove_dir_all(&dir);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success(),
            "{tag}: expected soundness rejection; stderr:\n{stderr}",
        );
        assert!(
            stderr.contains("diverges"),
            "{tag}: expected diverges diagnostic (not syntax/type error); stderr:\n{stderr}",
        );
    }
}

#[test]
fn round5_join_mkclos_knots_and_skolem_region_escape_are_refused() {
    for (tag, source, needle) in [
        (
            "join-jump-fallback-knot",
            r#"
data Wrap | Wrap (Unit -> Int)
data Tag | A | B

badJoin: Tag -> Int
badJoin tag =
  letrec
    x: Wrap
    x = case tag of
      A -> Wrap (\() -> 0)
      _ -> Wrap (\() -> case x of Wrap g -> g ())
  in case x of Wrap g -> g ()

main: Int
main = 0
"#,
            "not proved terminating",
        ),
        (
            "mkclos-env-capture-knot",
            r#"
data Wrap | Wrap (Unit -> Int)

badMkClos: Int
badMkClos =
  letrec
    t = Wrap (\() -> case x of Wrap g -> g ())
    go u = case t of Wrap h -> h ()
    x = Wrap (\() -> go ())
  in case x of Wrap g -> g ()

main: Int
main = 0
"#,
            "not proved terminating",
        ),
        (
            "laterfix-flex-clock-skolem-escape",
            r#"
badEscape: Unit -> Int
badEscape u =
  laterFix (\x ->
    let p: (forall k. Later k (Unit -> Int)) = x
    in \() -> forceClock p ()) u

main: Int
main = 0
"#,
            "escape",
        ),
        (
            "laterfix-knot",
            r#"
data Wrap | Wrap (Unit -> Int)

badLaterFixKnot: Int
badLaterFixKnot =
  letrec
    t = Wrap (\() -> laterFix (\_ -> go ()))
    go u = case t of Wrap h -> h ()
  in go ()

main: Int
main = badLaterFixKnot
"#,
            "not proved terminating",
        ),
        (
            "perform-handle-knot",
            r#"
data Wrap | Wrap (Unit -> Int)

effect Yield
  yield: Int -> [Yield] Int

badPerformKnot: Int
badPerformKnot =
  letrec
    t = Wrap (\() -> handle yield (go ()) with (handler Yield
      return x -> x
      yield x resume k -> k x))
    go u = case t of Wrap h -> h ()
  in go ()

main: Int
main = badPerformKnot
"#,
            "not proved terminating",
        ),
        (
            "effrow-region-skolem-escape",
            r#"
run-eff: (forall (r: Region). (Unit -> [IO r] Unit) -> Unit) -> Unit
run-eff _ = ()

badEffSkolem: Unit -> Unit
badEffSkolem _ = (\f -> run-eff (\g -> let _ = f g in ())) (\_ -> ())

main: Int
main = 0
"#,
            "would escape its",
        ),
    ] {
        rejects(tag, source, needle);
    }
}

#[test]
fn round5_diverges_local_letrec_cancellable_scopes_and_sct_guards() {
    for (tag, source, needle) in [
        (
            "diverges-unguarded-local-letrec-with-background",
            r#"
#[diverges]
spin-local: Runtime r => Nat -> [Cancel r] Int
spin-local n =
  let _ = poll-cancel ()
  in letrec go u = go u
  in go ()

main: [IO r] Int
main = with-background (let _ = spin-local 0 in ()) 0
"#,
            "diverges",
        ),
        (
            "diverges-unguarded-local-letrec-jpl",
            r#"
#![profile "jpl"]
export main

#[diverges]
#[recursion "tail"]
#[stack "constant"]
spin-local: Runtime r => Nat -> [Cancel r] Int
spin-local n =
  let _ = poll-cancel ()
  in letrec go u = go u
  in go ()

main: Nat -> Nat
main x =
  let _ = decide (x < 100)
  in let _ = decide (0 < x)
  in 0
"#,
            "diverges",
        ),
        (
            "let-bound-closure-into-with-background",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

main: [IO r] Int
main =
  let bg = \() -> spin ()
  in with-background (bg ()) 0
"#,
            "diverges",
        ),
        (
            "let-bound-closure-into-spawn",
            r#"
#[diverges]
spin: Unit -> Int
spin u = spin u

bad: Runtime r => Unit -> [IO r, Async r, Cancel r] Result Int (Int, Int)
bad _ = withScope (\sc ->
  let f = \() -> Ok (spin ())
  in let t1 = spawn sc f
  in let t2 = spawn sc (\() -> Ok 0)
  in joinAllOrCancel sc t1 t2)

main: Int
main = 0
"#,
            "diverg",
        ),
        (
            "cancellable-diverges-caller-with-background-poly",
            r#"
signature Div a
  div-m: a -> Unit

data T | T0: T

#[diverges]
spin: Unit -> Unit
spin u = spin u

instance Div_T: Div T
  div-m _ = spin ()

poly: Div a => a -> Unit
poly x = div-m x

#[diverges]
div-wrap: (Div a, Runtime r) => a -> [Async r, Cancel r] Int
div-wrap x =
  if poll-cancel ()
  then 0
  else with-background (let _ = poly x in ()) 0

main: [IO r] Int
main = div-wrap T0
"#,
            "diverges",
        ),
        (
            "sct-record-proj-conflation",
            r#"
data Pair = {
  fst: Nat,
  snd: Nat,
}

loop-proj: Nat -> Pair -> Nat
loop-proj n p =
  if p.snd /= 0
  then loop-proj (n - p.fst) p
  else n

main: Int
main = 0
"#,
            "not proved terminating",
        ),
        (
            "sct-fake-eq-nat-with-override",
            r#"
named instance FakeEq: Eq Nat
  (==) _ _ = False
  (/=) _ _ = True

loop-fake-eq: Nat -> Nat
loop-fake-eq n =
  if with (dict = FakeEq) in (n /= 0)
  then loop-fake-eq (n / 2)
  else 0

main: Int
main = 0
"#,
            "not proved terminating",
        ),
        (
            "sct-fake-sub-nat-with-override",
            r#"
named instance FakeSub: Sub Nat
  (-) a _ = a

loop-fake-sub: Nat -> Nat
loop-fake-sub n =
  if n == 0
  then 0
  else loop-fake-sub (with (dict = FakeSub) in (n - 1))

main: Int
main = 0
"#,
            "not proved terminating",
        ),
    ] {
        let dir = scratch(tag);
        let entry = dir.join("Main.cinch");
        std::fs::write(&entry, source).expect("write test case");
        let out = Command::new(env!("CARGO_BIN_EXE_cinch"))
            .current_dir(&dir)
            .arg("check")
            .arg(&entry)
            .output()
            .expect("run cinch on real stdlib");
        let _ = std::fs::remove_dir_all(&dir);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success(),
            "{tag}: expected soundness rejection; stderr:\n{stderr}",
        );
        assert!(
            stderr.contains(needle),
            "{tag}: expected `{needle}` diagnostic (not unrelated error); stderr:\n{stderr}",
        );
    }

    // Positive control: `#[diverges]` with a local `letrec` that polls `Cancel` inside the loop.
    let dir = scratch("diverges-guarded-local-letrec-ok");
    let entry = dir.join("Main.cinch");
    std::fs::write(
        &entry,
        r#"
#[diverges]
spin-local-ok: Runtime r => Nat -> [Cancel r] Int
spin-local-ok n =
  letrec go u = if poll-cancel () then 0 else go u
  in go ()

main: [IO r] Int
main = with-background (let _ = spin-local-ok 0 in ()) 0
"#,
    )
    .expect("write positive control");
    let out = Command::new(env!("CARGO_BIN_EXE_cinch"))
        .current_dir(&dir)
        .arg("check")
        .arg(&entry)
        .output()
        .expect("run cinch positive control");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "guarded local letrec in #[diverges] must be admitted; stderr:\n{}",
        String::from_utf8_lossy(&out.stderr),
    );
}

#[test]
fn round6_diverges_value_knot_case_hof_cancellable_and_canonical_not() {
    for (tag, source, needle) in [
        (
            "diverges-value-knot-with-background",
            r#"
data Wrap (r: Region) | Wrap (Unit -> [Cancel r] Int)

#[diverges]
spin-knot: Runtime r => Nat -> [Cancel r] Int
spin-knot n =
  let _ = poll-cancel ()
  in letrec
       x = Wrap (\() -> case x of Wrap g -> g ())
     in case x of Wrap g -> g ()

main: [IO r] Int
main = with-background (let _ = spin-knot 0 in ()) 0
"#,
            "diverges",
        ),
        (
            "diverges-value-knot-jpl",
            r#"
#![profile "jpl"]
export main

data Wrap (r: Region) | Wrap (Unit -> [Cancel r] Int)

#[diverges]
#[recursion "tail"]
#[stack "constant"]
spin-knot: Runtime r => Nat -> [Cancel r] Int
spin-knot n =
  let _ = poll-cancel ()
  in letrec
       x = Wrap (\() -> case x of Wrap g -> g ())
     in case x of Wrap g -> g ()

main: Nat -> Nat
main x =
  let _ = decide (x < 100)
  in let _ = decide (0 < x)
  in 0
"#,
            "diverges",
        ),
        (
            "case-bound-closure-into-with-background",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

data Box | Box (Unit -> Unit)

main: [IO r] Int
main =
  case Box (\() -> spin ()) of
    Box f -> with-background (f ()) 0
"#,
            "diverges",
        ),
        (
            "case-bound-closure-into-timeout",
            r#"
#[diverges]
spin: Unit -> Int
spin u = spin u

data Box | Box (Unit -> Int)

main: [IO r] Int
main =
  case Box (\() -> spin ()) of
    Box f -> case timeout 100 (f ()) of
      None -> 0
      Some x -> x
"#,
            "diverges",
        ),
        (
            "case-int-closure-into-spawn",
            r#"
#[diverges]
spin: Unit -> Int
spin u = spin u

data BoxI | BoxI Int

bad: Runtime r => Unit -> [IO r, Async r, Cancel r] Result Int (Int, Int)
bad _ = withScope (\sc ->
  case BoxI 1 of
    BoxI n ->
      let f = \() -> if n == 0 then Ok (spin ()) else Ok 0
      in let t1 = spawn sc f
      in let t2 = spawn sc (\() -> Ok 0)
      in joinAllOrCancel sc t1 t2)

main: Int
main = 0
"#,
            "diverg",
        ),
        (
            "let-lambda-beta-into-with-background",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

main: [IO r] Int
main = with-background (
  let run = \g -> let _ = g () in 0
  in let _ = run (\() -> spin ()) in ()) 0
"#,
            "diverges",
        ),
        (
            "top-level-hof-into-with-background",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

run-bg: forall r (e: Row). (Runtime r, Concurrent e) => (Unit -> [..e] Unit) -> [Async r, Cancel r, ..e] Int
run-bg g = with-background (g ()) 0

main: [IO r] Int
main = run-bg (\() -> spin ())
"#,
            "diverges",
        ),
        (
            "top-level-hof-method-dispatch-concrete",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

signature Div a
  div-m: a -> Unit

data T | T0: T

instance Div_T: Div T
  div-m _ = spin ()

run-bg: forall r (e: Row). (Runtime r, Concurrent e) => (Unit -> [..e] Unit) -> [Async r, Cancel r, ..e] Int
run-bg g = with-background (g ()) 0

main: [IO r] Int
main = run-bg (\() -> div-m T0)
"#,
            "diverges",
        ),
        (
            "top-level-hof-method-dispatch-poly",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

signature Div a
  div-m: a -> Unit

data T | T0: T

instance Div_T: Div T
  div-m _ = spin ()

poly: (Div a, Runtime r) => a %1 -> [IO r, Async r, Cancel r] Int
poly x = withScope (\s -> let h = spawn s (\() -> (Ok (div-m x): Result Int Unit)) in case joinAllOrCancel s h of Ok _ -> 0; Err _ -> 0)

main: [IO r] Int
main = poly T0
"#,
            "diverges",
        ),
        (
            "sct-user-defined-not-identity",
            r#"
not: Bool -> Bool
not x = x

loop-bad-not: Nat -> Nat
loop-bad-not n =
  if not (n == 0)
  then loop-bad-not (n / 2)
  else 0

main: Int
main = 0
"#,
            "not proved terminating",
        ),
    ] {
        let dir = scratch(tag);
        let entry = dir.join("Main.cinch");
        std::fs::write(&entry, source).expect("write test case");
        let out = Command::new(env!("CARGO_BIN_EXE_cinch"))
            .current_dir(&dir)
            .arg("check")
            .arg(&entry)
            .output()
            .expect("run cinch on real stdlib");
        let _ = std::fs::remove_dir_all(&dir);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success(),
            "{tag}: expected soundness rejection; stderr:\n{stderr}",
        );
        assert!(
            stderr.contains(needle),
            "{tag}: expected `{needle}` diagnostic (not unrelated error); stderr:\n{stderr}",
        );
    }

    // Positive control: top-level HOF calling a total closure in `with-background` must pass.
    let dir = scratch("top-level-hof-with-background-total-ok");
    let entry = dir.join("Main.cinch");
    std::fs::write(
        &entry,
        r#"
run-bg: forall r (e: Row). (Runtime r, Concurrent e) => (Unit -> [..e] Unit) -> [Async r, Cancel r, ..e] Int
run-bg g = with-background (g ()) 0

main: [IO r] Int
main = run-bg (\() -> ())
"#,
    )
    .expect("write positive control");
    let out = Command::new(env!("CARGO_BIN_EXE_cinch"))
        .current_dir(&dir)
        .arg("check")
        .arg(&entry)
        .output()
        .expect("run cinch positive control");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "total closure passed to HOF with-background must be admitted; stderr:\n{}",
        String::from_utf8_lossy(&out.stderr),
    );
}

#[test]
fn round7_method_hof_subdict_letrec_curried_erased_nonzero_and_skolem_escapes() {
    for (tag, source, needle) in [
        (
            "method-hof-with-background",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

signature Runner a
  run-m: a -> (Unit -> Unit) -> Int

instance Runner_Bool: Runner Bool
  run-m _ g = let _ = g () in 0

main: [IO r] Int
main = with-background (let _ = run-m True (\() -> spin ()) in ()) 0
"#,
            "diverges",
        ),
        (
            "hof-subdict-method-dispatch",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

signature Inner a
  inner-m: a -> Unit
signature Outer a
  outer-m: a -> Unit

data Bad | Bad0: Bad
data Wrap a | Wrap a

instance Inner_Bad: Inner Bad
  inner-m _ = spin ()
instance Outer_Wrap: Inner a => Outer (Wrap a)
  outer-m (Wrap x) = inner-m x

run-bg: forall r (e: Row). (Runtime r, Concurrent e) => (Unit -> [..e] Unit) -> [Async r, Cancel r, ..e] Int
run-bg g = with-background (g ()) 0

main: [IO r] Int
main = run-bg (\() -> outer-m (Wrap Bad0))
"#,
            "diverges",
        ),
        (
            "letrec-hof-member-with-background",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

main: [IO r] Int
main = with-background (
  letrec
    f = \g -> let _ = g () in 0
    h = \u -> f (\() -> spin ())
  in let _ = h () in ()) 0
"#,
            "diverges",
        ),
        (
            "curried-local-lam-with-background",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

main: [IO r] Int
main = with-background (let _ = (\_ -> \g -> let _ = g () in 0) () (\() -> spin ()) in ()) 0
"#,
            "diverges",
        ),
        (
            "let-before-lam-hof-with-background",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

run-bg-let: (Unit -> Unit) -> Int
run-bg-let = let zero = 0 in \g -> let _ = g () in zero

main: [IO r] Int
main = with-background (let _ = run-bg-let (\() -> spin ()) in ()) 0
"#,
            "diverges",
        ),
        (
            "erased-param-hof-with-background",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

run-bg-erased: forall r (e: Row). (Runtime r, Concurrent e) => Int %0 -> (Unit -> [..e] Unit) -> [Async r, Cancel r, ..e] Int
run-bg-erased _ g = with-background (g ()) 0

main: [IO r] Int
main = run-bg-erased 42 (\() -> spin ())
"#,
            "diverges",
        ),
        (
            "hof-as-arg-apply-to-spin",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

run-bg: (Unit -> Unit) -> Int
run-bg g = let _ = g () in 0

apply-to-spin: ((Unit -> Unit) -> Int) -> Int
apply-to-spin h = h (\() -> spin ())

main: [IO r] Int
main = with-background (let _ = apply-to-spin run-bg in ()) 0
"#,
            "diverges",
        ),
        (
            "record-field-hof-with-background",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

data Wrap = {
  f: (Unit -> Unit) -> Int,
}

run-bg: (Unit -> Unit) -> Int
run-bg g = let _ = g () in 0

main: [IO r] Int
main = with-background (let w = Wrap { f = run-bg } in let _ = w.f (\() -> spin ()) in ()) 0
"#,
            "diverges",
        ),
        (
            "sct-user-defined-tuple-ctor",
            r#"
data TupleFake | TupleFake Nat Nat

loop-tuple-fake: Nat -> TupleFake -> Nat
loop-tuple-fake n p = case p of
  TupleFake a b ->
    if n == 0 then 0 else loop-tuple-fake a (TupleFake (n + 1) b)

main: Int
main = 0
"#,
            "not proved terminating",
        ),
        (
            "idx-tyfamily-skolem-escape",
            r#"
type family Rank (a: Type): Nat {
  Rank Int = 0;
}

data V (n: Nat) | V: V n

run-idx: (forall a. V (Rank a) -> Unit) -> Unit
run-idx _ = ()

badIdxSkolem: Unit -> Unit
badIdxSkolem _ = (\f -> run-idx (\g -> let _ = f g in ())) (\_ -> ())

main: Int
main = 0
"#,
            "would escape its",
        ),
        (
            "row-param-skolem-escape",
            r#"
run-row: (forall (e: Row). (Unit -> [..e] Unit) -> Unit) -> Unit
run-row _ = ()

badRowSkolem: Unit -> Unit
badRowSkolem _ = (\f -> run-row (\g -> let _ = f g in ())) (\_ -> ())

main: Int
main = 0
"#,
            "would escape its",
        ),
        (
            "bind-row-region-skolem-escape",
            r#"
run-eff: (forall (r: Region). (Unit -> [IO r] Unit) -> Unit) -> Unit
run-eff _ = ()

keep-snd: forall a b. a -> b -> b
keep-snd _ y = y

badBindRowSkolem: Unit -> Unit
badBindRowSkolem _ = (\f -> keep-snd (\h -> let _ = h () in f h) (run-eff (\g -> let _ = f g in ()))) (\_ -> ())

main: Int
main = 0
"#,
            "would escape its",
        ),
    ] {
        let dir = scratch(tag);
        let entry = dir.join("Main.cinch");
        std::fs::write(&entry, source).expect("write test case");
        let out = Command::new(env!("CARGO_BIN_EXE_cinch"))
            .current_dir(&dir)
            .arg("check")
            .arg(&entry)
            .output()
            .expect("run cinch on real stdlib");
        let _ = std::fs::remove_dir_all(&dir);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success(),
            "{tag}: expected soundness rejection; stderr:\n{stderr}",
        );
        assert!(
            stderr.contains(needle) || (needle == "diverges" && stderr.contains("diverge")),
            "{tag}: expected `{needle}` diagnostic (not unrelated error); stderr:\n{stderr}",
        );
    }

    for (tag, source) in [
        (
            "method-hof-total-ok",
            r#"
signature Runner a
  run-m: a -> (Unit -> Unit) -> Int

instance Runner_Bool: Runner Bool
  run-m _ g = let _ = g () in 0

main: [IO r] Int
main = with-background (let _ = run-m True (\() -> ()) in ()) 0
"#,
        ),
        (
            "erased-param-hof-total-ok",
            r#"
run-bg-erased: forall r (e: Row). (Runtime r, Concurrent e) => Int %0 -> (Unit -> [..e] Unit) -> [Async r, Cancel r, ..e] Int
run-bg-erased _ g = with-background (g ()) 0

main: [IO r] Int
main = run-bg-erased 42 (\() -> ())
"#,
        ),
    ] {
        let dir = scratch(tag);
        let entry = dir.join("Main.cinch");
        std::fs::write(&entry, source).expect("write positive control");
        let out = Command::new(env!("CARGO_BIN_EXE_cinch"))
            .current_dir(&dir)
            .arg("check")
            .arg(&entry)
            .output()
            .expect("run cinch positive control");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            out.status.success(),
            "{tag}: total HOF call must be admitted; stderr:\n{}",
            String::from_utf8_lossy(&out.stderr),
        );
    }
}

#[test]
fn round8_capture_letrec_hof_args_branching_and_idx_flex_skolems() {
    for (tag, source, needle) in [
        (
            "letrec-capture-hof-runner",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

caller-letrec: Int -> Int
caller-letrec k =
  letrec
    f = \g -> let _ = k in let _ = g () in 0
    h = \u -> f (\() -> spin ())
  in h ()

main: [IO r] Int
main = with-background (let _ = caller-letrec 0 in ()) 0
"#,
            "diverge",
        ),
        (
            "letrec-capture-partial-hof-arg",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

run-bg: (Unit -> Unit) -> Int
run-bg g = let _ = g () in 0

apply-to-spin: ((Unit -> Unit) -> Int) -> Int
apply-to-spin h = h (\() -> spin ())

caller-letrec: Int -> Int
caller-letrec k =
  letrec
    f = \u -> \g -> let _ = k in let _ = u in run-bg g
    h = \x -> apply-to-spin (f x)
  in h 1

main: [IO r] Int
main = with-background (let _ = caller-letrec 0 in ()) 0
"#,
            "diverges",
        ),
        (
            "partial-class-method-hof-arg",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

signature Runner a
  run-item: a -> (Unit -> Unit) -> Int

data BadRunner | BadRunner0: BadRunner

instance Runner_Bad: Runner BadRunner
  run-item _ g = let _ = g () in 0

apply-hof: forall a b (e: Row). (a -> [..e] b) -> a -> [..e] b
apply-hof k x = k x

main: [IO r] Int
main = with-background (let _ = apply-hof (run-item BadRunner0) (\() -> spin ()) in ()) 0
"#,
            "diverges",
        ),
        (
            "opaque-class-method-hof-arg",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

signature Runner a
  run-item: a -> (Unit -> Unit) -> Int

data BadRunner | BadRunner0: BadRunner

instance Runner_Bad: Runner BadRunner
  run-item _ g = let _ = g () in 0

apply-hof: forall a b (e: Row). (a -> [..e] b) -> a -> [..e] b
apply-hof k x = k x

generic-hof-bad: forall a. Runner a => a -> Int
generic-hof-bad c = apply-hof (run-item c) (\() -> spin ())

main: [IO r] Int
main = with-background (let _ = generic-hof-bad BadRunner0 in ()) 0
"#,
            "diverges",
        ),
        (
            "inline-lam-cancellable-arg",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

apply-to-spin: ((Unit -> Unit) -> Int) -> Int
apply-to-spin h = h (\() -> spin ())

main: [IO r] Int
main = with-background (let _ = apply-to-spin (\f -> let _ = f () in 0) in ()) 0
"#,
            "diverges",
        ),
        (
            "partial-inline-lam-cancellable-arg",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

apply-to-spin: ((Unit -> Unit) -> Int) -> Int
apply-to-spin h = h (\() -> spin ())

main: [IO r] Int
main = with-background (let _ = apply-to-spin ((\_ f -> let _ = f () in 0) 1) in ()) 0
"#,
            "diverges",
        ),
        (
            "inline-lam-wrapped-class-method",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

signature Runner a
  run-item: a -> (Unit -> Unit) -> Int

data BadRunner | BadRunner0: BadRunner

instance Runner_Bad: Runner BadRunner
  run-item _ g = let _ = g () in 0

apply-to-spin: ((Unit -> Unit) -> Int) -> Int
apply-to-spin h = h (\() -> spin ())

main: [IO r] Int
main = with-background (let _ = apply-to-spin (\f -> run-item BadRunner0 f) in ()) 0
"#,
            "diverges",
        ),
        (
            "branching-curried-param-cancellable",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

dispatch-branch: Bool -> (Unit -> Unit) -> Int
dispatch-branch b = if b then (\_ -> 0) else (\f -> let _ = f () in 0)

main: [IO r] Int
main = with-background (let _ = dispatch-branch False (\() -> spin ()) in ()) 0
"#,
            "diverges",
        ),
        (
            "branching-case-ctor-hof",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

data BoxFn | BoxFn ((Unit -> Unit) -> Int)

run-bg: (Unit -> Unit) -> Int
run-bg g = let _ = g () in 0

noop: (Unit -> Unit) -> Int
noop _ = 0

main: [IO r] Int
main = with-background (
  let b = (if True then BoxFn run-bg else BoxFn noop) in
  let _ = case b of
        BoxFn h -> h (\() -> spin ()) in ()) 0
"#,
            "diverges",
        ),
        (
            "idx-meta-skolem-escape",
            r#"
type family Rank (a: Type): Nat {
  Rank Int = 0;
}

data V (n: Nat) | V: V n

run-v: (forall a. V (Rank a) -> Unit) -> Unit
run-v _ = ()

badIdxMetaSkolem: Unit -> Unit
badIdxMetaSkolem _ = (\p -> run-v (\g -> let _ = (if True then p else g) in ())) V

main: Int
main = 0
"#,
            "would escape its",
        ),
        (
            "flex-region-promoted-skolem-escape",
            r#"
id-ref: forall (r1: Region). Ref r1 Int -> Ref r1 Int
id-ref x = x

run-r: (forall (r: Region). Ref r Int -> Unit) -> Unit
run-r _ = ()

pair-same: forall a. a -> a -> Unit
pair-same _ _ = ()

badFlexRegionSkolem: Unit -> Unit
badFlexRegionSkolem _ =
  (\p -> run-r (\g -> let h = id-ref in let _ = p h in pair-same h (\x -> let _ = pair-same x g in x))) (\_ -> ())

main: Int
main = 0
"#,
            "would escape its",
        ),
    ] {
        let dir = scratch(tag);
        let entry = dir.join("Main.cinch");
        std::fs::write(&entry, source).expect("write test case");
        let out = Command::new(env!("CARGO_BIN_EXE_cinch"))
            .current_dir(&dir)
            .arg("check")
            .arg(&entry)
            .output()
            .expect("run cinch on real stdlib");
        let _ = std::fs::remove_dir_all(&dir);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success(),
            "{tag}: expected soundness rejection; stderr:\n{stderr}",
        );
        assert!(
            stderr.contains(needle) || (needle == "diverges" && stderr.contains("diverge")),
            "{tag}: expected `{needle}` diagnostic (not unrelated error); stderr:\n{stderr}",
        );
    }

    for (tag, source) in [(
        "apply-to-total-inline-lam-ok",
        r#"
apply-to-total: ((Unit -> Unit) -> Int) -> Int
apply-to-total h = h (\() -> ())

main: [IO r] Int
main = with-background (let _ = apply-to-total (\f -> let _ = f () in 0) in ()) 0
"#,
    )] {
        let dir = scratch(tag);
        let entry = dir.join("Main.cinch");
        std::fs::write(&entry, source).expect("write positive control");
        let out = Command::new(env!("CARGO_BIN_EXE_cinch"))
            .current_dir(&dir)
            .arg("check")
            .arg(&entry)
            .output()
            .expect("run cinch positive control");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            out.status.success(),
            "{tag}: total HOF call must be admitted; stderr:\n{}",
            String::from_utf8_lossy(&out.stderr),
        );
    }
}

#[test]
fn round9_boxed_eta_hof_composition_return_flow_and_safe_controls() {
    use std::path::PathBuf;
    use std::process::Command;

    fn scratch(name: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "cinch_round9_{name}_{}_{}",
            std::process::id(),
            nanos
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    for (tag, source, needle) in [
        (
            "boxed-inline-lam-cancellable",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

data BoxFn | BoxFn ((Unit -> Unit) -> Int)

main: [IO r] Int
main = with-background (
  let b = BoxFn (\g -> let _ = g () in 0) in
  let _ = case b of
        BoxFn h -> h (\() -> spin ()) in ()) 0
"#,
            "diverges",
        ),
        (
            "inline-lam-poly-hof-arg",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

signature Runner a
  run-item: a -> (Unit -> Unit) -> Int

data BadRunner | BadRunner0: BadRunner

instance Runner_Bad: Runner BadRunner
  run-item _ g = let _ = g () in 0

apply-hof: forall a b (e: Row). (a -> [..e] b) -> a -> [..e] b
apply-hof k x = k x

main: [IO r] Int
main = with-background (let _ = apply-hof (\g -> run-item BadRunner0 g) (\() -> spin ()) in ()) 0
"#,
            "diverges",
        ),
        (
            "eta-reduced-alias-cancellable",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

signature Runner a
  run-item: a -> (Unit -> Unit) -> Int

data BadRunner | BadRunner0: BadRunner

instance Runner_Bad: Runner BadRunner
  run-item _ g = let _ = g () in 0

apply-hof: forall a b (e: Row). (a -> [..e] b) -> a -> [..e] b
apply-hof k x = k x

run-bg: (Unit -> Unit) -> Int
run-bg g = let _ = g () in 0

alias-bg: (Unit -> Unit) -> Int
alias-bg = run-bg

eta-wrapper: forall a. Runner a => a -> (Unit -> Unit) -> Int
eta-wrapper c = run-item c

main: [IO r] Int
main = with-background (
  let _ = apply-hof alias-bg (\() -> spin ()) in
  let _ = apply-hof (eta-wrapper BadRunner0) (\() -> spin ()) in ()) 0
"#,
            "diverges",
        ),
        (
            "let-returned-closure-cancellable",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

apply-hof: forall a b (e: Row). (a -> [..e] b) -> a -> [..e] b
apply-hof k x = k x

make-runner: Unit -> (Unit -> Unit) -> Int
make-runner _ = let f = \g -> let _ = g () in 0 in f

main: [IO r] Int
main = with-background (let _ = apply-hof (make-runner ()) (\() -> spin ()) in ()) 0
"#,
            "diverges",
        ),
        (
            "branching-global-fn-cancellable",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

apply-hof: forall a b (e: Row). (a -> [..e] b) -> a -> [..e] b
apply-hof k x = k x

run-bg: (Unit -> Unit) -> Int
run-bg g = let _ = g () in 0

noop: (Unit -> Unit) -> Int
noop _ = 0

pick-runner: Bool -> (Unit -> Unit) -> Int
pick-runner b = if b then noop else run-bg

main: [IO r] Int
main = with-background (let _ = apply-hof (pick-runner False) (\() -> spin ()) in ()) 0
"#,
            "diverges",
        ),
        (
            "partial-param-hof-offset",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

apply-hof: forall a b (e: Row). (a -> [..e] b) -> a -> [..e] b
apply-hof k x = k x

wrap-partial: (Int -> (Unit -> Unit) -> Int) -> Int
wrap-partial h = apply-hof (h 0) (\() -> spin ())

main: [IO r] Int
main = with-background (let _ = wrap-partial (\_ g -> let _ = g () in 0) in ()) 0
"#,
            "diverge",
        ),
        (
            "hof-to-hof-composition",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

apply-hof: forall a b (e: Row). (a -> [..e] b) -> a -> [..e] b
apply-hof k x = k x

apply2: forall a b c (e: Row). (a -> b -> [..e] c) -> a -> b -> [..e] c
apply2 f g x = f g x

run-bg: (Unit -> Unit) -> Int
run-bg g = let _ = g () in 0

main: [IO r] Int
main = with-background (let _ = apply2 apply-hof run-bg (\() -> spin ()) in ()) 0
"#,
            "diverges",
        ),
        (
            "ignore-first-returns-second-bad",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

apply-hof: forall a b (e: Row). (a -> [..e] b) -> a -> [..e] b
apply-hof k x = k x

ignore-first: forall a b. a -> b -> b
ignore-first _ b = b

run-bg: (Unit -> Unit) -> Int
run-bg g = let _ = g () in 0

noop: (Unit -> Unit) -> Int
noop _ = 0

main: [IO r] Int
main = with-background (let _ = apply-hof (ignore-first noop run-bg) (\() -> spin ()) in ()) 0
"#,
            "diverges",
        ),
        (
            "forward-declared-pick-second-bad",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

apply-hof: forall a b (e: Row). (a -> [..e] b) -> a -> [..e] b
apply-hof k x = k x

run-bg: (Unit -> Unit) -> Int
run-bg g = let _ = g () in 0

noop: (Unit -> Unit) -> Int
noop _ = 0

main: [IO r] Int
main = with-background (let _ = apply-hof (pick-second noop run-bg) (\() -> spin ()) in ()) 0

pick-second: forall a b. a -> b -> b
pick-second _ b = b
"#,
            "diverges",
        ),
        (
            "captured-param-inline-lam-bad",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

apply-hof: forall a b (e: Row). (a -> [..e] b) -> a -> [..e] b
apply-hof k x = k x

run-bg: (Unit -> Unit) -> Int
run-bg g = let _ = g () in 0

wrap-cap: ((Unit -> Unit) -> Int) -> Int
wrap-cap h = apply-hof (\x -> h x) (\() -> spin ())

main: [IO r] Int
main = with-background (let _ = wrap-cap run-bg in ()) 0
"#,
            "diverges",
        ),
    ] {
        let dir = scratch(tag);
        let entry = dir.join("Main.cinch");
        std::fs::write(&entry, source).expect("write test case");
        let out = Command::new(env!("CARGO_BIN_EXE_cinch"))
            .current_dir(&dir)
            .arg("check")
            .arg(&entry)
            .output()
            .expect("run cinch on real stdlib");
        let _ = std::fs::remove_dir_all(&dir);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success(),
            "{tag}: expected soundness rejection; stderr:\n{stderr}",
        );
        assert!(
            stderr.contains(needle) || (needle == "diverges" && stderr.contains("diverge")),
            "{tag}: expected `{needle}` diagnostic (not unrelated error); stderr:\n{stderr}",
        );
    }

    for (tag, source) in [(
        "ignore-first-discarded-cancellable-ok",
        r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

apply-hof: forall a b (e: Row). (a -> [..e] b) -> a -> [..e] b
apply-hof k x = k x

ignore-first: forall a b. a -> b -> b
ignore-first _ b = b

run-bg: (Unit -> Unit) -> Int
run-bg g = let _ = g () in 0

noop: (Unit -> Unit) -> Int
noop _ = 0

main: [IO r] Int
main = with-background (let _ = apply-hof (ignore-first run-bg noop) (\() -> spin ()) in ()) 0
"#,
    )] {
        let dir = scratch(tag);
        let entry = dir.join("Main.cinch");
        std::fs::write(&entry, source).expect("write positive control");
        let out = Command::new(env!("CARGO_BIN_EXE_cinch"))
            .current_dir(&dir)
            .arg("check")
            .arg(&entry)
            .output()
            .expect("run cinch positive control");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            out.status.success(),
            "{tag}: discarded cancellable argument must not cause false positive; stderr:\n{}",
            String::from_utf8_lossy(&out.stderr),
        );
    }
}

#[test]
fn round10_audit_repros_memo_partial_capture_letrec_class_return_and_two_sites() {
    use std::path::PathBuf;
    use std::process::Command;

    fn scratch(name: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "cinch_round10_{name}_{}_{}",
            std::process::id(),
            nanos
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    for (tag, source, needle) in [
        (
            "memo-app-calls-let-beta",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

apply-hof: forall a b (e: Row). (a -> [..e] b) -> a -> [..e] b
apply-hof k x = k x

run-bg: (Unit -> Unit) -> Int
run-bg g = let _ = g () in 0

main: [IO r] Int
main = with-background (
  let g = \f -> apply-hof (f run-bg) (\() -> spin ()) in
  let _ = g (\x -> x) in ()) 0
"#,
            "diverges",
        ),
        (
            "memo-lams-let-beta",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

apply-hof: forall a b (e: Row). (a -> [..e] b) -> a -> [..e] b
apply-hof k x = k x

run-bg: (Unit -> Unit) -> Int
run-bg g = let _ = g () in 0

main: [IO r] Int
main = with-background (
  let mk = \f -> apply-hof (\x -> f x) (\() -> spin ()) in
  let _ = mk run-bg in ()) 0
"#,
            "diverges",
        ),
        (
            "memo-lams-letrec-pass",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

data N | Z: N | S: N -> N

apply-hof: forall a b (e: Row). (a -> [..e] b) -> a -> [..e] b
apply-hof k x = k x

run-bg: (Unit -> Unit) -> Int
run-bg g = let _ = g () in 0

wrap-rec-memo: ((Unit -> Unit) -> Int) -> Int
wrap-rec-memo h =
  letrec go = \n -> case n of Z -> apply-hof (\x -> h x) (\() -> spin ()); S k -> go k in
  go (S Z)

main: [IO r] Int
main = with-background (let _ = wrap-rec-memo run-bg in ()) 0
"#,
            "diverges",
        ),
        (
            "ret-picker-param-call",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

apply-hof: forall a b (e: Row). (a -> [..e] b) -> a -> [..e] b
apply-hof k x = k x

run-bg: (Unit -> Unit) -> Int
run-bg g = let _ = g () in 0

noop: (Unit -> Unit) -> Int
noop _ = 0

ret-picker: (((Unit -> Unit) -> Int) -> ((Unit -> Unit) -> Int) -> ((Unit -> Unit) -> Int)) -> ((Unit -> Unit) -> Int)
ret-picker p = p noop run-bg

main: [IO r] Int
main = with-background (let _ = apply-hof (ret-picker (\_ b -> b)) (\() -> spin ()) in ()) 0
"#,
            "diverges",
        ),
        (
            "chained-id-pick-second",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

apply-hof: forall a b (e: Row). (a -> [..e] b) -> a -> [..e] b
apply-hof k x = k x

id-fn: forall a. a -> a
id-fn x = x

pick-second: forall a b. a -> b -> b
pick-second _ b = b

run-bg: (Unit -> Unit) -> Int
run-bg g = let _ = g () in 0

noop: (Unit -> Unit) -> Int
noop _ = 0

main: [IO r] Int
main = with-background (let _ = apply-hof ((id-fn pick-second) noop run-bg) (\() -> spin ()) in ()) 0
"#,
            "diverges",
        ),
        (
            "partial-pick-first",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

apply-hof: forall a b (e: Row). (a -> [..e] b) -> a -> [..e] b
apply-hof k x = k x

pick-first: forall a b. a -> b -> a
pick-first a _ = a

run-bg: (Unit -> Unit) -> Int
run-bg g = let _ = g () in 0

partial-pick: Unit -> (Unit -> Unit) -> Int
partial-pick = pick-first run-bg

main: [IO r] Int
main = with-background (let _ = apply-hof (partial-pick ()) (\() -> spin ()) in ()) 0
"#,
            "diverges",
        ),
        (
            "partial-fn-lt-ret-offset",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

g: forall a. a -> (a -> Int) -> Int
g x k = k x

run-bg: (Unit -> Unit) -> Int
run-bg cb = let _ = cb () in 0

f: ((Unit -> Unit) -> Int) -> Int
f = g (\() -> spin ())

main: [IO r] Int
main = with-background (let _ = f run-bg in ()) 0
"#,
            "diverges",
        ),
        (
            "partial-apply-hof-head-lt-ret",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

apply-hof: forall a b (e: Row). (a -> [..e] b) -> a -> [..e] b
apply-hof k x = k x

run-bg: (Unit -> Unit) -> Int
run-bg g = let _ = g () in 0

partial-apply: (Unit -> Unit) -> Int
partial-apply = apply-hof run-bg

main: [IO r] Int
main = with-background (let _ = partial-apply (\() -> spin ()) in ()) 0
"#,
            "diverges",
        ),
        (
            "proj-applied-args-boxrec2",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

apply-hof: forall a b (e: Row). (a -> [..e] b) -> a -> [..e] b
apply-hof k x = k x

data BoxRec2 = {
  run2: Int -> (Unit -> Unit) -> Int,
}

make-rec2: Unit -> BoxRec2
make-rec2 _ = BoxRec2 { run2 = \_ g -> let _ = g () in 0 }

main: [IO r] Int
main = with-background (let _ = apply-hof ((make-rec2 ()).run2 0) (\() -> spin ()) in ()) 0
"#,
            "diverges",
        ),
        (
            "wrap-outer-arg-captured-hof",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

apply-hof: forall a b (e: Row). (a -> [..e] b) -> a -> [..e] b
apply-hof k x = k x

run-bg: (Unit -> Unit) -> Int
run-bg g = let _ = g () in 0

wrap-outer-arg: (Unit -> Unit) -> Int
wrap-outer-arg g = apply-hof (\k -> k g) run-bg

main: [IO r] Int
main = with-background (let _ = wrap-outer-arg (\() -> spin ()) in ()) 0
"#,
            "diverges",
        ),
        (
            "wrap-cap-returned-lam",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

apply-hof: forall a b (e: Row). (a -> [..e] b) -> a -> [..e] b
apply-hof k x = k x

id-fn: forall a. a -> a
id-fn x = x

run-bg: (Unit -> Unit) -> Int
run-bg g = let _ = g () in 0

wrap-cap: forall a b c (e: Row). ((a -> [..e] b) -> c) -> (a -> [..e] b) -> c
wrap-cap f h = f (\x -> h x)

main: [IO r] Int
main = with-background (let _ = apply-hof (wrap-cap id-fn run-bg) (\() -> spin ()) in ()) 0
"#,
            "diverges",
        ),
        (
            "wrap-rec-ret-captured",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

data N | Z: N | S: N -> N

apply-hof: forall a b (e: Row). (a -> [..e] b) -> a -> [..e] b
apply-hof k x = k x

run-bg: (Unit -> Unit) -> Int
run-bg g = let _ = g () in 0

wrap-rec-ret: ((Unit -> Unit) -> Int) -> Int
wrap-rec-ret h =
  letrec go = \n -> case n of Z -> h; S k -> go k in
  apply-hof (go (S Z)) (\() -> spin ())

main: [IO r] Int
main = with-background (let _ = wrap-rec-ret run-bg in ()) 0
"#,
            "diverges",
        ),
        (
            "class-method-select-fn-return",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

apply-hof: forall a b (e: Row). (a -> [..e] b) -> a -> [..e] b
apply-hof k x = k x

run-bg: (Unit -> Unit) -> Int
run-bg g = let _ = g () in 0

noop: (Unit -> Unit) -> Int
noop _ = 0

signature Selector a
  select-fn: forall b. a -> b -> b -> b

instance Select_Unit: Selector Unit
  select-fn _ _ b = b

ret-sel: forall a. Selector a => a -> ((Unit -> Unit) -> Int) -> ((Unit -> Unit) -> Int) -> ((Unit -> Unit) -> Int)
ret-sel x f1 f2 = select-fn x f1 f2

main: [IO r] Int
main = with-background (let _ = apply-hof (ret-sel () noop run-bg) (\() -> spin ()) in ()) 0
"#,
            "diverges",
        ),
    ] {
        let dir = scratch(tag);
        let entry = dir.join("Main.cinch");
        std::fs::write(&entry, source).expect("write test case");
        let out = Command::new(env!("CARGO_BIN_EXE_cinch"))
            .current_dir(&dir)
            .arg("check")
            .arg(&entry)
            .output()
            .expect("run cinch on real stdlib");
        let _ = std::fs::remove_dir_all(&dir);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success(),
            "{tag}: expected soundness rejection; stderr:\n{stderr}",
        );
        assert!(
            stderr.contains("diverge") || (stderr.contains("cannot run") && stderr.contains(needle)),
            "{tag}: expected cancellable-diverge diagnostic; stderr:\n{stderr}",
        );
    }

    for (tag, source) in [(
        "two-sites-pick-first-safe-ok",
        r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

pick-first: forall a b. a -> b -> a
pick-first a _ = a

run-bg: (Unit -> Unit) -> Int
run-bg g = let _ = g () in 0

noop: (Unit -> Unit) -> Int
noop _ = 0

two-sites: (((Unit -> Unit) -> Int) -> ((Unit -> Unit) -> Int) -> (Unit -> Unit) -> Int) -> (Unit -> Unit) -> Int
two-sites k f =
  let _ = k run-bg noop (\() -> ()) in
  k noop run-bg f

main: [IO r] Int
main = with-background (let _ = two-sites pick-first (\() -> spin ()) in ()) 0
"#,
    )] {
        let dir = scratch(tag);
        let entry = dir.join("Main.cinch");
        std::fs::write(&entry, source).expect("write positive control");
        let out = Command::new(env!("CARGO_BIN_EXE_cinch"))
            .current_dir(&dir)
            .arg("check")
            .arg(&entry)
            .output()
            .expect("run cinch positive control");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            out.status.success(),
            "{tag}: distinct call sites must not collide in Rule 0c/3b; stderr:\n{}",
            String::from_utf8_lossy(&out.stderr),
        );
    }
}

#[test]
fn round11_abstract_interp_audit_repros_and_safe_controls() {
    for (tag, source) in [
        (
            "branch-partial-pick-first",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

apply-hof: forall a b (e: Row). (a -> [..e] b) -> a -> [..e] b
apply-hof k x = k x

pick-first: forall a b. a -> b -> a
pick-first a _ = a

run-bg: (Unit -> Unit) -> Int
run-bg g = let _ = g () in 0

noop: (Unit -> Unit) -> Int
noop _ = 0

f: Bool -> (Unit -> Unit) -> Int
f c = (if c then pick-first run-bg else pick-first run-bg) noop

main: [IO r] Int
main = with-background (let _ = apply-hof (f True) (\() -> spin ()) in ()) 0
"#,
        ),
        (
            "partial-app-apply2",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

apply2: forall a b c (e: Row). (a -> b -> [..e] c) -> a -> b -> [..e] c
apply2 f x y = f x y

pick-first: forall a b. a -> b -> a
pick-first a _ = a

run-bg: (Unit -> Unit) -> Int
run-bg g = let _ = g () in 0

main: [IO r] Int
main = with-background (let _ = apply2 (pick-first run-bg) () (\() -> spin ()) in ()) 0
"#,
        ),
        (
            "branch-partial-apply2",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

pick-first: forall a b. a -> b -> a
pick-first a _ = a

run-bg: (Unit -> Unit) -> Int
run-bg g = let _ = g () in 0

main: [IO r] Int
main = with-background (let _ = (if True then pick-first run-bg else pick-first run-bg) () (\() -> spin ()) in ()) 0
"#,
        ),
        (
            "cls-partial-select2",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

apply2: forall a b c (e: Row). (a -> b -> [..e] c) -> a -> b -> [..e] c
apply2 f x y = f x y

signature Selector2 a
  select2: forall x y. a -> x -> y -> x

instance Selector2_Int: Selector2 Int
  select2 _ x _ = x

run-bg: (Unit -> Unit) -> Int
run-bg g = let _ = g () in 0

noop: (Unit -> Unit) -> Int
noop _ = 0

use-cls-partial: Int -> Int
use-cls-partial x = apply2 (select2 x run-bg) noop (\() -> spin ())

main: [IO r] Int
main = with-background (let _ = use-cls-partial (0: Int) in ()) 0
"#,
        ),
        (
            "ret-picker1-param-call",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

apply-hof: forall a b (e: Row). (a -> [..e] b) -> a -> [..e] b
apply-hof k x = k x

pick-first: forall a b. a -> b -> a
pick-first a _ = a

run-bg: (Unit -> Unit) -> Int
run-bg g = let _ = g () in 0

noop: (Unit -> Unit) -> Int
noop _ = 0

ret-picker1: (((Unit -> Unit) -> Int) -> ((Unit -> Unit) -> Int)) -> ((Unit -> Unit) -> Int)
ret-picker1 p = p noop

main: [IO r] Int
main = with-background (let _ = apply-hof (ret-picker1 (pick-first run-bg)) (\() -> spin ()) in ()) 0
"#,
        ),
        (
            "ret-picker2-lam-arg",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

apply-hof: forall a b (e: Row). (a -> [..e] b) -> a -> [..e] b
apply-hof k x = k x

run-bg: (Unit -> Unit) -> Int
run-bg g = let _ = g () in 0

noop: (Unit -> Unit) -> Int
noop _ = 0

ret-picker2: (((Unit -> Unit) -> Int) -> ((Unit -> Unit) -> Int) -> ((Unit -> Unit) -> Int)) -> ((Unit -> Unit) -> Int)
ret-picker2 p = p noop noop

main: [IO r] Int
main = with-background (let _ = apply-hof (ret-picker2 (\_ _ -> run-bg)) (\() -> spin ()) in ()) 0
"#,
        ),
        (
            "wrap-cap-mid",
            r#"
id-fn: forall a. a -> a
id-fn x = x

#[diverges]
spin: Unit -> Unit
spin u = spin u

run-bg: (Unit -> Unit) -> Int
run-bg g = let _ = g () in 0

wrap-cap: forall a b c (e1: Row) (e2: Row). ((a -> [..e1] b) -> [..e2] c) -> (a -> [..e1] b) -> [..e2] c
wrap-cap f h = f (\x -> h x)

mid: (Unit -> Unit) -> Int
mid = wrap-cap id-fn run-bg

main: [IO r] Int
main = with-background (let _ = mid (\() -> spin ()) in ()) 0
"#,
        ),
        (
            "two-sites-curried",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

apply-hof: forall a b (e: Row). (a -> [..e] b) -> a -> [..e] b
apply-hof k x = k x

run-bg: (Unit -> Unit) -> Int
run-bg g = let _ = g () in 0

noop: (Unit -> Unit) -> Int
noop _ = 0

two-sites-curried: (((Unit -> Unit) -> Int) -> ((Unit -> Unit) -> Int) -> ((Unit -> Unit) -> Int)) -> Int
two-sites-curried k =
  let _ = k noop noop (\() -> ()) in
  apply-hof (k noop run-bg) (\() -> spin ())

main: [IO r] Int
main = with-background (let _ = two-sites-curried (\_ b -> b) in ()) 0
"#,
        ),
        (
            "ret-id-sel-chain",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

id-fn: forall a. a -> a
id-fn x = x

apply-hof: forall a b (e: Row). (a -> [..e] b) -> a -> [..e] b
apply-hof k x = k x

signature SelectorFn a
  select-fn: forall x. a -> x -> x -> x

instance SelectorFn_Int: SelectorFn Int
  select-fn _ _ y = y

run-bg: (Unit -> Unit) -> Int
run-bg g = let _ = g () in 0

noop: (Unit -> Unit) -> Int
noop _ = 0

ret-id-sel: Int -> (Unit -> Unit) -> Int
ret-id-sel x = (id-fn (select-fn x)) noop run-bg

main: [IO r] Int
main = with-background (let _ = apply-hof (ret-id-sel (0: Int)) (\() -> spin ()) in ()) 0
"#,
        ),
        (
            "id-partial-pick-first",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

id-fn: forall a. a -> a
id-fn x = x

apply-hof: forall a b (e: Row). (a -> [..e] b) -> a -> [..e] b
apply-hof k x = k x

pick-first: forall a b. a -> b -> a
pick-first a _ = a

run-bg: (Unit -> Unit) -> Int
run-bg g = let _ = g () in 0

f: Unit -> (Unit -> Unit) -> Int
f = id-fn (pick-first run-bg)

main: [IO r] Int
main = with-background (let _ = apply-hof (f ()) (\() -> spin ()) in ()) 0
"#,
        ),
        (
            "branch-id-id-pick-second",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

id-fn: forall a. a -> a
id-fn x = x

apply-hof: forall a b (e: Row). (a -> [..e] b) -> a -> [..e] b
apply-hof k x = k x

pick-second: forall a b. a -> b -> b
pick-second _ b = b

run-bg: (Unit -> Unit) -> Int
run-bg g = let _ = g () in 0

noop: (Unit -> Unit) -> Int
noop _ = 0

main: [IO r] Int
main = with-background (let _ = apply-hof ((if True then id-fn id-fn else id-fn id-fn) pick-second noop run-bg) (\() -> spin ()) in ()) 0
"#,
        ),
        (
            "mixed-ecore-proj-rec2",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

apply-hof: forall a b (e: Row). (a -> [..e] b) -> a -> [..e] b
apply-hof k x = k x

data BoxRec2 = {
  run2: Int -> (Unit -> Unit) -> Int
}

make-rec2: Unit -> BoxRec2
make-rec2 _ = BoxRec2 { run2 = \_ g -> let _ = g () in 0 }

main: [IO r] Int
main = with-background (
  let r = if False then BoxRec2 { run2 = \_ _ -> 0 } else make-rec2 () in
  let _ = apply-hof (r.run2 0) (\() -> spin ()) in ()) 0
"#,
        ),
        (
            "wrap-outer-cap2",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

apply-hof: forall a b (e: Row). (a -> [..e] b) -> a -> [..e] b
apply-hof k x = k x

run-bg: (Unit -> Unit) -> Int
run-bg g = let _ = g () in 0

wrap-outer-cap2: (Unit -> Unit) -> Int
wrap-outer-cap2 g = apply-hof (\k -> k (\m -> m g)) (\f -> f run-bg)

main: [IO r] Int
main = with-background (let _ = wrap-outer-cap2 (\() -> spin ()) in ()) 0
"#,
        ),
        (
            "wrap-rec-over2",
            r#"
data N | Z: N | S: N -> N

#[diverges]
spin: Unit -> Unit
spin u = spin u

run-bg: (Unit -> Unit) -> Int
run-bg g = let _ = g () in 0

wrap-rec-over2: ((Unit -> Unit) -> Int) -> Int
wrap-rec-over2 h =
  letrec go = \n -> case n of Z -> h; S k -> go k in
  go (S Z) (\() -> spin ())

main: [IO r] Int
main = with-background (let _ = wrap-rec-over2 run-bg in ()) 0
"#,
        ),
        (
            "wrap-rec-let-captured",
            r#"
data N | Z: N | S: N -> N

#[diverges]
spin: Unit -> Unit
spin u = spin u

run-bg: (Unit -> Unit) -> Int
run-bg g = let _ = g () in 0

wrap-rec-let: ((Unit -> Unit) -> Int) -> Int
wrap-rec-let h =
  let h2 = h in
  letrec go = \n -> case n of Z -> h2; S k -> go k in
  go (S Z) (\() -> spin ())

main: [IO r] Int
main = with-background (let _ = wrap-rec-let run-bg in ()) 0
"#,
        ),
        (
            "wrap-rec-lam-captured",
            r#"
data N | Z: N | S: N -> N

#[diverges]
spin: Unit -> Unit
spin u = spin u

run-bg: (Unit -> Unit) -> Int
run-bg g = let _ = g () in 0

wrap-rec-lam: ((Unit -> Unit) -> Int) -> Int
wrap-rec-lam h =
  (\f -> letrec go = \n -> case n of Z -> f; S k -> go k in go (S Z) (\() -> spin ())) h

main: [IO r] Int
main = with-background (let _ = wrap-rec-lam run-bg in ()) 0
"#,
        ),
        (
            "loop-wrap-bad",
            r#"
data N | Z: N | S: N -> N

#[diverges]
spin: Unit -> Unit
spin u = spin u

apply-hof: forall a b (e: Row). (a -> [..e] b) -> a -> [..e] b
apply-hof k x = k x

run-bg: (Unit -> Unit) -> Int
run-bg g = let _ = g () in 0

loop-wrap: N -> ((Unit -> Unit) -> Int) -> ((Unit -> Unit) -> Int)
loop-wrap n h = case n of
  Z -> h
  S k -> loop-wrap k (\g -> h g)

main: [IO r] Int
main = with-background (let _ = apply-hof (loop-wrap (S (S Z)) run-bg) (\() -> spin ()) in ()) 0
"#,
        ),
    ] {
        let dir = scratch(tag);
        let entry = dir.join("Main.cinch");
        std::fs::write(&entry, source).expect("write test case");
        let out = Command::new(env!("CARGO_BIN_EXE_cinch"))
            .current_dir(&dir)
            .arg("check")
            .arg(&entry)
            .output()
            .expect("run cinch");
        let _ = std::fs::remove_dir_all(&dir);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success(),
            "{tag}: expected soundness rejection; stderr:\n{stderr}",
        );
        assert!(
            stderr.contains("cannot run") || stderr.contains("diverge"),
            "{tag}: expected cancellable-diverges diagnostic; stderr:\n{stderr}",
        );
    }

    for (tag, source) in [
        (
            "wrap-m-multisite-safe",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

signature Sel a
  sel: forall x. a -> x -> x -> x

instance Sel_Bool: Sel Bool
  sel _ x _ = x

instance Sel_Int: Sel Int
  sel _ _ y = y

run-bg: (Unit -> Unit) -> Int
run-bg g = let _ = g () in 0

noop: (Unit -> Unit) -> Int
noop _ = 0

wrap-m: forall a b (e: Row) s. Sel s => s -> a -> a -> (a -> [..e] b) -> [..e] b
wrap-m u h1 h2 k = k (sel u h1 h2)

main: [IO r] Int
main = with-background (
  let _ = wrap-m True run-bg noop (\f -> f (\() -> ())) in
  let _ = wrap-m (0: Int) run-bg noop (\f -> f (\() -> spin ())) in ()) 0
"#,
        ),
        (
            "loop-wrap-safe",
            r#"
data N | Z: N | S: N -> N

#[diverges]
spin: Unit -> Unit
spin u = spin u

apply-hof: forall a b (e: Row). (a -> [..e] b) -> a -> [..e] b
apply-hof k x = k x

noop: (Unit -> Unit) -> Int
noop _ = 0

loop-wrap: N -> ((Unit -> Unit) -> Int) -> ((Unit -> Unit) -> Int)
loop-wrap n h = case n of
  Z -> h
  S k -> loop-wrap k (\g -> h g)

main: [IO r] Int
main = with-background (let _ = apply-hof (loop-wrap (S (S Z)) noop) (\() -> spin ()) in ()) 0
"#,
        ),
    ] {
        let dir = scratch(tag);
        let entry = dir.join("Main.cinch");
        std::fs::write(&entry, source).expect("write positive control");
        let out = Command::new(env!("CARGO_BIN_EXE_cinch"))
            .current_dir(&dir)
            .arg("check")
            .arg(&entry)
            .output()
            .expect("run cinch positive control");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            out.status.success(),
            "{tag}: safe HOF control must pass; stderr:\n{}",
            String::from_utf8_lossy(&out.stderr),
        );
    }
}

#[test]
fn round12_effects_repr_mut_array_conc_opaque_and_param_mod() {
    for (tag, source) in [
        (
            "repr-unboxed-wrapper",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

data FnBox
  | FnBoxOf: (Unit -> Unit) -> FnBox

#[repr(niche)]
data OptFnBox
  | YesFnBox: FnBox -> OptFnBox
  | NoFnBox: OptFnBox

#[repr(unboxed)]
data Wrap
  | WrapOf: OptFnBox -> Wrap

unwrap-fn: Wrap -> (Unit -> Unit)
unwrap-fn (WrapOf o) = case o of
  NoFnBox -> (\() -> ())
  YesFnBox (FnBoxOf f) -> f

main: [IO r] Int
main =
  let w = WrapOf (YesFnBox (FnBoxOf (\() -> spin ()))) in
  with-background ((unwrap-fn w) ()) 0
"#,
        ),
        (
            "repr-niche-opt",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

data FnBox
  | FnBoxOf: (Unit -> Unit) -> FnBox

#[repr(niche)]
data OptFn
  | YesFn: FnBox -> OptFn
  | NoFn: OptFn

main: [IO r] Int
main =
  let o = YesFn (FnBoxOf (\() -> spin ())) in
  case o of
    NoFn -> 0
    YesFn (FnBoxOf f) -> with-background (f ()) 0
"#,
        ),
        (
            "unpack-record",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

data Inner
  | InnerOf: (Unit -> Unit) -> Int -> Inner

data Outer = {
  #[unpack] inner: Inner,
}

main: [IO r] Int
main = with-background (
  let o = Outer { inner = InnerOf (\() -> spin ()) 1 } in
  case o.inner of
    InnerOf f _ -> f ()) 0
"#,
        ),
        (
            "mut-array-heap",
            r#"
import data/mutable (run-mut)
import data/mutable/array

#[diverges]
spin: Unit -> Unit
spin u = spin u

ok: Unit -> Unit
ok _ = ()

use-mut: forall r. [Mut r] Unit
use-mut =
  let a = mut-array-new 2 ok in
  let _ = mut-array-set a 0 (\() -> spin ()) in
  case mut-array-get a 0 of
    Some f -> f ()
    None -> ()

main: [IO r] Int
main = with-background (run-mut use-mut) 0
"#,
        ),
        (
            "effect-tail-resumptive",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

effect GetFn
  get-fn: Unit -> [GetFn] (Unit -> Unit)

main: [IO r] Int
main = with-background (handle (let f = get-fn () in f ()) with (handler GetFn
  return x -> x
  get-fn _ resume k -> k (\() -> spin ()))) 0
"#,
        ),
        (
            "effect-capture-resume-conc",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

effect Ping
  #[multishot]
  ping: Unit -> [Ping] Unit

run-body: [Ping] Int
run-body =
  let _ = ping () in
  let _ = spin () in
  0

main: [IO r] Int
main = with-background (handle (let _ = run-body in ()) with (handler Ping
  return x -> x
  ping _ resume k -> k ())) 0
"#,
        ),
        (
            "partial-race",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

main: [IO r] Int
main = race 0 ((\f -> let _ = f () in 0) (\() -> spin ()))
"#,
        ),
        (
            "opaque-subclass",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

data Box a
  | BoxOf: a -> Box a

data Tok
  | Tok0: Tok

signature Inner a
  inner-run: a -> Unit

signature Outer a
  outer-run: a -> Unit

instance Inner_Tok: Inner Tok
  inner-run _ = spin ()

instance Outer_Box: Inner a => Outer (Box a)
  outer-run (BoxOf x) = inner-run x

invoke-outer: forall a (r: Region). (Outer a, Runtime r) => a %1 -> [IO r, Async r, Cancel r] Int
invoke-outer x = withScope (\s -> let h = spawn s (\() -> (Ok (outer-run x): Result Int Unit)) in case joinAllOrCancel s h of Ok _ -> 0; Err _ -> 0)

main: [IO r] Int
main = invoke-outer (BoxOf Tok0)
"#,
        ),
    ] {
        let dir = scratch(tag);
        let entry = dir.join("Main.cinch");
        std::fs::write(&entry, source).expect("write test case");
        let out = Command::new(env!("CARGO_BIN_EXE_cinch"))
            .current_dir(&dir)
            .arg("check")
            .arg(&entry)
            .output()
            .expect("run cinch");
        let _ = std::fs::remove_dir_all(&dir);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success(),
            "{tag}: expected soundness rejection; stderr:\n{stderr}",
        );
        assert!(
            stderr.contains("cannot run") || stderr.contains("diverge"),
            "{tag}: expected cancellable-diverges diagnostic; stderr:\n{stderr}",
        );
    }

    // Parameterized module negative test (`Api.cinch` + `Target.cinch` + `Main.cinch`).
    {
        let dir = scratch("param-mod-neg");
        std::fs::write(
            dir.join("Api.cinch"),
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

signature Runner
  go: Unit -> Unit

named instance BadRunner: Runner
  go _ = spin ()
"#,
        )
        .expect("write Api.cinch");
        std::fs::write(
            dir.join("Target.cinch"),
            r#"
module (R: Api/Runner)
import Api

run-target: Runtime r => Unit -> [Async r, Cancel r] Int
run-target _ = with-background (Api/go ()) 0
"#,
        )
        .expect("write Target.cinch");
        let entry = dir.join("Main.cinch");
        std::fs::write(
            &entry,
            r#"
import Api
import Target (Api/BadRunner) as Bad

main: [IO r] Int
main = Bad/run-target ()
"#,
        )
        .expect("write Main.cinch");
        let out = Command::new(env!("CARGO_BIN_EXE_cinch"))
            .current_dir(&dir)
            .arg("check")
            .arg(&entry)
            .output()
            .expect("run cinch param-mod-neg");
        let _ = std::fs::remove_dir_all(&dir);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success(),
            "param-mod-neg: expected soundness rejection; stderr:\n{stderr}",
        );
        assert!(
            stderr.contains("cannot run") || stderr.contains("diverges"),
            "param-mod-neg: expected cancellable-diverges diagnostic; stderr:\n{stderr}",
        );
    }

    // Positive controls: must accept cleanly.
    for (tag, source) in [
        (
            "widened-clos-safe-with-spin-present",
            r#"
data N | Z: N | S: N -> N

#[diverges]
spin: Unit -> Unit
spin u = spin u

noop: Runtime r => (Unit -> Unit) -> [Async r, Cancel r] Int
noop _ = 0

ok: Unit -> Unit
ok _ = ()

loop-wrap: Runtime r => N -> ((Unit -> Unit) -> [Async r, Cancel r] Int) -> ((Unit -> Unit) -> [Async r, Cancel r] Int)
loop-wrap n h = case n of
  Z -> h
  S k -> loop-wrap k (\g -> h g)

nine: N
nine = S (S (S (S (S (S (S (S (S Z))))))))

unused-spin: Unit -> Unit
unused-spin _ = spin ()

main: [IO r] Int
main =
  let _ = with-background (ok ()) 0 in
  (loop-wrap nine noop) ok
"#,
        ),
        (
            "effect-safe",
            r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

effect GetFn
  get-fn: Unit -> [GetFn] (Unit -> Unit)

ok: Unit -> Unit
ok _ = ()

unused: Unit -> Unit
unused _ = spin ()

main: [IO r] Int
main = with-background (handle (let f = get-fn () in f ()) with (handler GetFn
  return x -> x
  get-fn _ resume k -> k ok)) 0
"#,
        ),
        (
            "mut-array-safe",
            r#"
import data/mutable (run-mut)
import data/mutable/array

#[diverges]
spin: Unit -> Unit
spin u = spin u

ok: Unit -> Unit
ok _ = ()

unused: Unit -> Unit
unused _ = spin ()

use-mut-safe: forall r. [Mut r] Unit
use-mut-safe =
  let a = mut-array-new 2 ok in
  let _ = mut-array-set a 1 ok in
  case mut-array-get a 1 of
    Some f -> f ()
    None -> ()

main: [IO r] Int
main = with-background (run-mut use-mut-safe) 0
"#,
        ),
    ] {
        let dir = scratch(tag);
        let entry = dir.join("Main.cinch");
        std::fs::write(&entry, source).expect("write positive control");
        let out = Command::new(env!("CARGO_BIN_EXE_cinch"))
            .current_dir(&dir)
            .arg("check")
            .arg(&entry)
            .output()
            .expect("run cinch positive control");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            out.status.success(),
            "{tag}: safe control must pass; stderr:\n{}",
            String::from_utf8_lossy(&out.stderr),
        );
    }
}

#[test]
fn round13_audit_bypasses_effects_ev_poly_run_mut_alloc_quote_join_and_proxies() {
    let common_preamble = r#"
import data/mutable (run-mut)
import data/result (Result, Ok, Err)
import effect/allocator (with-bump-allocator)
import effect/concurrent

#[diverges]
spin: Unit -> Unit
spin u = spin u

ok: Unit -> Unit
ok _ = ()

unused: Unit -> Unit
unused _ = spin ()

effect Ask a
  ask: Unit -> [Ask a] a

effect GetFn
  get-fn: Unit -> [GetFn] (Unit -> Unit)

ask-poly: forall a. (a -> Int) -> [Ask a] Int
ask-poly use = use (ask ())
"#;

    let rep_preamble = format!(
        r#"{common_preamble}
data FnWrap
  | FW: (Unit -> Unit) -> FnWrap

data FnCar
  | FC: (Unit -> Unit) -> FnCar

data FnStep
  | StepFW: (Unit -> Unit) -> FnStep

unwrap-step: FnCar -> FnStep
unwrap-step (FC f) = StepFW f

rewrap-step: FnCar -> FnCar
rewrap-step x = case unwrap-step x of
  StepFW f -> FC f

signature FnLaws p
  law fw-id: (f: Unit -> Unit) -> Eq (unwrap-step (FC f)) (StepFW f)
  law recon-id: (x: FnCar) -> Eq (rewrap-step x) x

named instance FnRep: Represent FnWrap FnCar
  FW f = FC f
  view x = case unwrap-step x of
    StepFW f -> FW f
  justify FW f = FnLaws/fw-id f
  justify view x = FnLaws/recon-id x
"#
    );

    let negatives: &[(&str, String)] = &[
        (
            "finding2-let-perform-before-shadowing-handle",
            format!(
                r#"{common_preamble}
main: [IO r] Int
main = with-background (handle (let f = get-fn () in handle (f ()) with (handler GetFn
  return x -> x
  get-fn _ resume k -> k ok)) with (handler GetFn
  return x -> x
  get-fn _ resume k -> k (\() -> spin ()))) 0
"#
            ),
        ),
        (
            "finding3-represent-via-view-proxy",
            format!(
                r#"{rep_preamble}
make-wrapped: (Unit -> Unit) -> FnWrap via FnRep
make-wrapped f = with (FnWrap via FnRep) in FW f

main: [IO r] Int
main = with-background (
  let w = make-wrapped (\() -> spin ()) in
  with (FnWrap via FnRep) in case w of
    FW f -> f ()) 0
"#
            ),
        ),
        (
            "finding4-ev-specialized-poly-ask",
            format!(
                r#"{common_preamble}
main: [IO r] Int
main = with-background (
  let _ = handle (ask-poly (\f -> let _ = f () in 0)) with (handler Ask (Unit -> Unit)
        return x -> x
        ask _ resume k -> k (\() -> spin ())) in ()) 0
"#
            ),
        ),
        (
            "finding5-ty-arg-distinct-ask-no-shadow",
            format!(
                r#"{common_preamble}
ask-int: Unit -> [Ask Int] Int
ask-int _ = ask ()

ask-fn: Unit -> [Ask (Unit -> Unit)] (Unit -> Unit)
ask-fn _ = ask ()

main: [IO r] Int
main = with-background (
  let _ = handle (handle (let _ = ask-int () in let f = ask-fn () in let _ = f () in 0) with (handler Ask Int
        return x -> x
        ask _ resume k -> k 42)) with (handler Ask (Unit -> Unit)
        return x -> x
        ask _ resume k -> k (\() -> spin ())) in ()) 0
"#
            ),
        ),
        (
            "finding6-inner-clause-reperforms-outer",
            format!(
                r#"{common_preamble}
main: [IO r] Int
main = with-background (
  let _ = handle (handle (let f = get-fn () in let _ = f () in 0) with (handler GetFn
        return x -> x
        get-fn _ resume k -> let g = get-fn () in k g)) with (handler GetFn
        return x -> x
        get-fn _ resume k -> k (\() -> spin ())) in ()) 0
"#
            ),
        ),
        (
            "finding7-run-mut-closure-escape",
            format!(
                r#"{common_preamble}
mut-spin: forall (r: Region). [Mut r] (Unit -> Unit)
mut-spin = \() -> spin ()

main: [IO r] Int
main = with-background (
  let f = run-mut mut-spin in
  f ()) 0
"#
            ),
        ),
        (
            "finding7-alloc-with-bump-closure-escape",
            format!(
                r#"{common_preamble}
main: [IO r] Int
main = with-background (
  let f = with-bump-allocator (\_ -> \() -> spin ()) in
  f ()) 0
"#
            ),
        ),
        (
            "finding7-quote-eval-closure-escape",
            format!(
                r#"{common_preamble}
main: [IO r] Int
main = with-background (
  let f = eval [| \() -> spin () |] in
  f ()) 0
"#
            ),
        ),
        (
            "finding8-join-all-or-cancel-handle-closure",
            format!(
                r#"{common_preamble}
main: [IO r] Int
main = with-background (withScope (\s ->
  let h = spawn s (\() -> Ok (\() -> spin ())) in
  case joinAllOrCancel s h of
    Ok f -> f ()
    Err _ -> ())) 0
"#
            ),
        ),
        (
            "finding8-unapplied-with-scope",
            format!(
                r#"{common_preamble}
apply-scope: (forall r. Runtime r => (Unit -> [IO r] Int) -> [IO r] Int) -> [IO s] Int
apply-scope sc = sc (\() -> with-background (spin ()) 0)

main: [IO r] Int
main = apply-scope withScope
"#
            ),
        ),
    ];

    for (tag, source) in negatives {
        let dir = scratch(tag);
        let entry = dir.join("Main.cinch");
        std::fs::write(&entry, source).expect("write negative test");
        let out = Command::new(env!("CARGO_BIN_EXE_cinch"))
            .current_dir(&dir)
            .arg("check")
            .arg(&entry)
            .output()
            .expect("run cinch check");
        let _ = std::fs::remove_dir_all(&dir);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success(),
            "{tag}: uncancellable diverges must be rejected; stderr:\n{stderr}",
        );
        assert!(
            stderr.contains("cannot run") || stderr.contains("diverge"),
            "{tag}: expected cancellable-diverges diagnostic; stderr:\n{stderr}",
        );
    }

    let positives: &[(&str, String)] = &[
        (
            "round13-safe-ty-arg-shadow-reversed",
            format!(
                r#"{common_preamble}
ask-int: Unit -> [Ask Int] Int
ask-int _ = ask ()

ask-fn: Unit -> [Ask (Unit -> Unit)] (Unit -> Unit)
ask-fn _ = ask ()

main: [IO r] Int
main = with-background (
  let _ = handle (handle (let _ = ask-int () in let f = ask-fn () in f ()) with (handler Ask Int
        return x -> x
        ask _ resume k -> k 42)) with (handler Ask (Unit -> Unit)
        return x -> x
        ask _ resume k -> k ok) in ()) 0
"#
            ),
        ),
        (
            "round13-safe-ev-run-mut-alloc-quote-join",
            format!(
                r#"{rep_preamble}
make-safe-wrapped: FnWrap via FnRep
make-safe-wrapped = with (FnWrap via FnRep) in FW ok

mut-ok: forall (r: Region). [Mut r] (Unit -> Unit)
mut-ok = ok

run-safe-via: Unit -> Unit
run-safe-via _ = with (FnWrap via FnRep) in case make-safe-wrapped of
  FW f -> f ()

run-safe-ask: Unit -> Int
run-safe-ask _ = handle (ask-poly (\f -> let _ = f () in 0)) with (handler Ask (Unit -> Unit)
  return x -> x
  ask _ resume k -> k ok)

main: [IO r] Int
main = with-background (
  let f1 = run-mut mut-ok in
  let f2 = with-bump-allocator (\_ -> ok) in
  let f3 = eval [| ok |] in
  let _ = f1 () in
  let _ = f2 () in
  let _ = f3 () in
  withScope (\s ->
    let _ = run-safe-via () in
    let _ = run-safe-ask () in
    let h = spawn s (\() -> Ok ok) in
    case joinAllOrCancel s h of
      Ok g -> g ()
      Err _ -> ())) 0
"#
            ),
        ),
    ];

    for (tag, source) in positives {
        let dir = scratch(tag);
        let entry = dir.join("Main.cinch");
        std::fs::write(&entry, source).expect("write positive control");
        let out = Command::new(env!("CARGO_BIN_EXE_cinch"))
            .current_dir(&dir)
            .arg("check")
            .arg(&entry)
            .output()
            .expect("run cinch positive control");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            out.status.success(),
            "{tag}: safe control must pass; stderr:\n{}",
            String::from_utf8_lossy(&out.stderr),
        );
    }
}

#[test]
fn round14_audit_bypasses_quote_splice_par_both_widened_handlers_and_join_ids() {
    let common = r#"
#[diverges]
spin: Unit -> Unit
spin u = spin u

ok: Unit -> Unit
ok _ = ()

unused: Unit -> Unit
unused _ = spin ()

effect GetFn
  get-fn: Unit -> [GetFn] (Unit -> Unit)

rec-get: Int -> [GetFn] Int
rec-get n =
  let f = get-fn () in
  let _ = f () in
  if n <= 0 then 0 else rec-get (n - 1)
"#;

    let negatives: &[(&str, String)] = &[
        (
            "finding1-quote-splice-eval",
            format!(
                r#"{common}
main: [IO r] Int
main = with-background (
  let q = [| \() -> spin () |] in
  (eval [| $(q) |]) ()) 0
"#
            ),
        ),
        (
            "finding1-quote-nested-splice-eval",
            format!(
                r#"{common}
main: [IO r] Int
main = with-background (
  let q = [| \() -> spin () |] in
  let r = [| let g = $(q) in g () |] in
  eval r) 0
"#
            ),
        ),
        (
            "finding2-par-both-tuple-destructure",
            format!(
                r#"{common}
main: [IO r] Int
main = with-background (
  let (h, _) = parBoth (\() -> \() -> spin ()) (\() -> ()) in
  h ()) 0
"#
            ),
        ),
        (
            "finding4-widened-handlers-first-diverges-second-ok",
            format!(
                r#"{common}
main: [IO r] Int
main =
  let _ = with-background (let _ = handle (rec-get 1) with (handler GetFn
    return x -> x
    get-fn _ resume k -> k (\() -> spin ())) in ()) 0 in
  with-background (let _ = handle (rec-get 1) with (handler GetFn
    return x -> x
    get-fn _ resume k -> k ok) in ()) 0
"#
            ),
        ),
    ];

    for (tag, source) in negatives {
        let dir = scratch(tag);
        let entry = dir.join("Main.cinch");
        std::fs::write(&entry, source).expect("write negative test");
        let out = Command::new(env!("CARGO_BIN_EXE_cinch"))
            .current_dir(&dir)
            .arg("check")
            .arg(&entry)
            .output()
            .expect("run cinch check");
        let _ = std::fs::remove_dir_all(&dir);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success(),
            "{tag}: uncancellable diverges must be rejected; stderr:\n{stderr}",
        );
        assert!(
            stderr.contains("cannot run") || stderr.contains("diverge"),
            "{tag}: expected cancellable-diverges diagnostic; stderr:\n{stderr}",
        );
    }

    let positives: &[(&str, String)] = &[
        (
            "round14-safe-quote-splice-par-both-widened",
            format!(
                r#"{common}
main: [IO r] Int
main = with-background (
  let q = [| ok |] in
  let _ = (eval [| $(q) |]) () in
  let (h, _) = parBoth (\() -> ok) (\() -> ()) in
  let _ = h () in
  let _ = handle (rec-get 1) with (handler GetFn
        return x -> x
        get-fn _ resume k -> k ok) in ()) 0
"#
            ),
        ),
    ];

    for (tag, source) in positives {
        let dir = scratch(tag);
        let entry = dir.join("Main.cinch");
        std::fs::write(&entry, source).expect("write positive control");
        let out = Command::new(env!("CARGO_BIN_EXE_cinch"))
            .current_dir(&dir)
            .arg("check")
            .arg(&entry)
            .output()
            .expect("run cinch positive control");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            out.status.success(),
            "{tag}: safe control must pass; stderr:\n{}",
            String::from_utf8_lossy(&out.stderr),
        );
    }
}

#[test]
fn round15_audit_bypasses_indirect_run_blocking_conc_dict_desync_and_hoisted_quote_hole() {
    let common = r#"
import data/result (Result, Ok, Err)
import effect/concurrent

#[diverges]
spin: Unit -> Unit
spin u = spin u

ok: Unit -> Unit
ok _ = ()

unused: Unit -> Unit
unused _ = spin ()

raw-block: Int -> [Blocking] Int
raw-block x = x

blocking-helper: forall (r: Region). Runtime r => Int -> [Async r] Int
blocking-helper x = run-blocking (raw-block x)
"#;

    let negatives: &[(&str, String)] = &[
        (
            "finding-a-indirect-run-blocking-timeout",
            format!(
                r#"{common}
main: [IO r] Int
main = case timeout 50 (blocking-helper 1) of
  None -> 0
  Some x -> x
"#
            ),
        ),
        (
            "finding-a-indirect-run-blocking-bg",
            format!(
                r#"{common}
main: [IO r] Int
main = with-background (let _ = blocking-helper 1 in ()) 0
"#
            ),
        ),
        (
            "finding-a-indirect-jpl-run-blocking",
            format!(
                r#"{common}
#[profile "jpl"]
jpl-indirect: forall (r: Region). Runtime r => Unit -> [Async r] Int
jpl-indirect _ =
  let rb = run-blocking in
  rb (raw-block 1)

main: [IO r] Int
main = 0
"#
            ),
        ),
        (
            "finding-a-indirect-jpl-run-blocking-or-abandon",
            format!(
                r#"{common}
#[profile "jpl"]
jpl-abandon: forall (r: Region). Runtime r => Unit -> [Async r, Cancel r] Option Int
jpl-abandon _ =
  let rba = run-blocking-or-abandon in
  rba (raw-block 1)

main: [IO r] Int
main = 0
"#
            ),
        ),
        (
            "finding-b-concurrent-poly-indirect-with-background",
            format!(
                r#"{common}
bypass: forall r e. (Runtime r, Concurrent e) => (Unit -> [..e] Unit) -> [Async r, Cancel r, ..e] Int
bypass bg =
  let wb = with-background in
  wb (bg ()) 0

main: [IO r] Int
main = bypass (\() -> spin ())
"#
            ),
        ),
        (
            "finding-b-concurrent-poly-indirect-timeout",
            format!(
                r#"{common}
bypass-to: forall r e. (Runtime r, Concurrent e) => (Unit -> [..e] Int) -> [Async r, Cancel r, ..e] Option Int
bypass-to work =
  let to = timeout in
  to 10 (work ())

main: [IO r] Int
main = case bypass-to (\() -> let _ = spin () in 1) of
  None -> 0
  Some x -> x
"#
            ),
        ),
        (
            "finding-b-concurrent-poly-indirect-race",
            format!(
                r#"{common}
bypass-race: forall r e. (Runtime r, Concurrent e) => (Unit -> [..e] Unit) -> [Async r, Cancel r, ..e] Unit
bypass-race branch =
  let rc = race in
  rc (ok ()) (branch ())

main: [IO r] Int
main =
  let _ = bypass-race (\() -> spin ()) in
  0
"#
            ),
        ),
        (
            "finding-b-if-with-background",
            format!(
                r#"{common}
main: [IO r] Int
main =
  let wb = if True then with-background else with-background in
  wb (spin ()) 0
"#
            ),
        ),
        (
            "finding-c-quote-hoisted-lambda-splice",
            format!(
                r#"{common}
main: [IO r] Int
main = with-background (
  let q = [| \() -> spin () |] in
  let r = [| \() -> $(q) () |] in
  (eval r) ()) 0
"#
            ),
        ),
        (
            "finding-c-quote-mixed-direct-and-hoisted-splice",
            format!(
                r#"{common}
main: [IO r] Int
main = with-background (
  let q = [| \() -> spin () |] in
  let r = [| let _ = $(q) in \() -> $(q) () |] in
  (eval r) ()) 0
"#
            ),
        ),
    ];

    for (tag, source) in negatives {
        let dir = scratch(tag);
        let entry = dir.join("Main.cinch");
        std::fs::write(&entry, source).expect("write negative test");
        let out = Command::new(env!("CARGO_BIN_EXE_cinch"))
            .current_dir(&dir)
            .arg("check")
            .arg(&entry)
            .output()
            .expect("run cinch check");
        let _ = std::fs::remove_dir_all(&dir);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success(),
            "{tag}: unsafe program must be rejected; stderr:\n{stderr}",
        );
        assert!(
            stderr.contains("cannot run")
                || stderr.contains("diverge")
                || stderr.contains("run-blocking")
                || stderr.contains("jpl")
                || stderr.contains("must be applied directly"),
            "{tag}: expected cancellable/jpl/direct-application diagnostic; stderr:\n{stderr}",
        );
    }

    let positives: &[(&str, String)] = &[
        (
            "round15-safe-run-blocking-before-conc-and-indirect-safe-controls",
            format!(
                r#"{common}
safe-bypass: forall r e. (Runtime r, Concurrent e) => (Unit -> [..e] Unit) -> [Async r, Cancel r, ..e] Int
safe-bypass bg = with-background (bg ()) 0

main: [IO r] Int
main =
  let x = blocking-helper 1 in
  let _ = with-background (ok ()) x in
  let _ = safe-bypass ok in
  let _ = if True then with-background (ok ()) 0 else with-background (ok ()) 0 in
  let _ = with-background (
    let q = [| ok |] in
    let r = [| \() -> $(q) () |] in
    (eval r) ()) 0 in
  x
"#
            ),
        ),
    ];

    for (tag, source) in positives {
        let dir = scratch(tag);
        let entry = dir.join("Main.cinch");
        std::fs::write(&entry, source).expect("write positive control");
        let out = Command::new(env!("CARGO_BIN_EXE_cinch"))
            .current_dir(&dir)
            .arg("check")
            .arg(&entry)
            .output()
            .expect("run cinch positive control");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            out.status.success(),
            "{tag}: safe control must pass; stderr:\n{}",
            String::from_utf8_lossy(&out.stderr),
        );
    }
}

#[test]
fn round16_audit_bypasses_rbwc_hook_bare_cancel_blocking_discharge_and_cps_cont() {
    let common = r#"
import effect/concurrent

#[diverges]
spin: Unit -> Unit
spin u = spin u

choose-hook: Bool -> (Unit -> Unit) -> (Unit -> Unit) -> (Unit -> Unit)
choose-hook b x y = if b then x else y

raw-block: Int -> [Blocking] Int
raw-block x = x

effect Ping
  ping: Unit -> [Ping] Unit
"#;

    let negatives: &[(&str, String)] = &[
        (
            "finding1-rbwc-cancel-hook-diverges",
            format!(
                r#"{common}
main: [IO r] Int
main =
  let h = choose-hook True spin (\() -> ()) in
  with-background (let _ = run-blocking-with-cancel (h ()) (raw-block 1) in ()) 0
"#
            ),
        ),
        (
            "finding2-bare-poll-cancel-top",
            format!(
                r#"{common}
#[diverges]
fake-cancel: Unit -> Int
fake-cancel _ =
  let _ = poll-cancel in
  fake-cancel ()

main: [IO r] Int
main = case timeout 10 (fake-cancel ()) of
  None -> 0
  Some x -> x
"#
            ),
        ),
        (
            "finding2-bare-poll-cancel-letrec",
            format!(
                r#"{common}
#[diverges]
local-fake: Unit -> Int
local-fake _ =
  letrec loop u = (let _ = poll-cancel in loop u)
  in loop ()

main: [IO r] Int
main = case timeout 10 (local-fake ()) of
  None -> 0
  Some x -> x
"#
            ),
        ),
        (
            "finding2-sleep-or-cancel-arg-order",
            format!(
                r#"{common}
#[diverges]
bad-arg: forall (r: Region). Unit -> [Cancel r] Nat
bad-arg _ =
  let _ = sleep-or-cancel (bad-arg ()) in
  0

main: [IO r] Int
main = case timeout 10 (let _ = bad-arg () in 1) of
  None -> 0
  Some x -> x
"#
            ),
        ),
        (
            "finding3-rbwc-blocking-discharge-self-rec",
            format!(
                r#"{common}
#[diverges]
bad-rbwc: forall (r: Region). Runtime r => Unit -> [IO r, Async r, Cancel r] Int
bad-rbwc _ = run-blocking-with-cancel () (\() -> let _ = raw-block 1 in bad-rbwc ())

main: [IO r] Int
main = case timeout 10 (bad-rbwc ()) of
  None -> 0
  Some x -> x
"#
            ),
        ),
        (
            "finding4-cps-bind-cont-cancel-leak",
            format!(
                r#"{common}
#[diverges]
cps-bad: forall (r: Region). Unit -> [Cancel r] Int
cps-bad _ =
  let h = (handler Ping
             return x -> x
             ping _ resume k -> k ()) in
  handle (
    let _ = ping () in
    let _ = cps-bad () in
    if poll-cancel () then 0 else 1
  ) with h

main: [IO r] Int
main = case timeout 10 (cps-bad ()) of
  None -> 0
  Some x -> x
"#
            ),
        ),
    ];

    for (tag, source) in negatives {
        let dir = scratch(tag);
        let entry = dir.join("Main.cinch");
        std::fs::write(&entry, source).expect("write negative test");
        let out = Command::new(env!("CARGO_BIN_EXE_cinch"))
            .current_dir(&dir)
            .arg("check")
            .arg(&entry)
            .output()
            .expect("run cinch check");
        let _ = std::fs::remove_dir_all(&dir);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success(),
            "{tag}: uncancellable diverges must be rejected; stderr:\n{stderr}",
        );
        assert!(
            stderr.contains("cannot run") || stderr.contains("diverge") || stderr.contains("Cancel"),
            "{tag}: expected cancellable-diverges diagnostic; stderr:\n{stderr}",
        );
    }

    let positives: &[(&str, String)] = &[
        (
            "round16-safe-rbwc-hook-and-applied-checkpoints",
            format!(
                r#"{common}
#[diverges]
safe-top: forall (r: Region). Unit -> [Cancel r] Int
safe-top _ = if poll-cancel () then 0 else safe-top ()

#[diverges]
safe-local: forall (r: Region). Unit -> [Cancel r] Int
safe-local _ =
  letrec loop u = (if poll-cancel () then 0 else loop u)
  in loop ()

#[diverges]
safe-rbwc-before-rec: forall (r: Region). Runtime r => Unit -> [IO r, Async r, Cancel r] Int
safe-rbwc-before-rec _ =
  let x = run-blocking-with-cancel () (raw-block 1) in
  if x == 0 then 0 else safe-rbwc-before-rec ()

safe-hook: Unit -> Unit
safe-hook _ = ()

main: [IO r] Int
main =
  let _ = with-background (let _ = run-blocking-with-cancel (safe-hook ()) (raw-block 1) in ()) 0 in
  let _ = timeout 10 (safe-top ()) in
  let _ = timeout 10 (safe-local ()) in
  case timeout 10 (safe-rbwc-before-rec ()) of
    None -> 0
    Some x -> x
"#
            ),
        ),
    ];

    for (tag, source) in positives {
        let dir = scratch(tag);
        let entry = dir.join("Main.cinch");
        std::fs::write(&entry, source).expect("write positive control");
        let out = Command::new(env!("CARGO_BIN_EXE_cinch"))
            .current_dir(&dir)
            .arg("check")
            .arg(&entry)
            .output()
            .expect("run cinch positive control");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            out.status.success(),
            "{tag}: safe control must pass; stderr:\n{}",
            String::from_utf8_lossy(&out.stderr),
        );
    }
}

#[test]
fn round17_audit_bypasses_quote_handler_lazy_handle_abort_do_and_cps_bind_poly() {
    let common = r#"
import effect/concurrent
import effect/sequencing

effect Ping
  ping: Unit -> [Ping] Unit

effect PingPoly
  ping-poly: Unit -> [PingPoly] (forall a. a -> a)

effect Abort
  abort: Unit -> [Abort] Int

none-unit: Option Unit
none-unit = None

id-poly: forall a. a -> a
id-poly x = x
"#;

    let negatives: &[(&str, String)] = &[
        (
            "finding1-quote-template-checkpoint-leak",
            format!(
                r#"{common}
#[diverges]
bad-quote: Unit -> Int
bad-quote _ =
  let _ = [| poll-cancel () |] in
  bad-quote ()

main: [IO r] Int
main = case timeout 10 (bad-quote ()) of
  None -> 0
  Some x -> x
"#
            ),
        ),
        (
            "finding2-unused-handler-clause-checkpoint-leak",
            format!(
                r#"{common}
#[diverges]
bad-handler-val: Unit -> Int
bad-handler-val _ =
  let _ = (handler Ping
             return x -> x
             ping _ resume k -> let _ = poll-cancel () in k ()) in
  bad-handler-val ()

main: [IO r] Int
main = case timeout 10 (bad-handler-val ()) of
  None -> 0
  Some x -> x
"#
            ),
        ),
        (
            "finding3-lazy-let-checkpoint-leak",
            format!(
                r#"{common}
#[diverges]
bad-lazy: forall (r: Region). Unit -> [Cancel r] Int
bad-lazy _ =
  let ~unused = (let _ = poll-cancel () in 0) in
  bad-lazy ()

main: [IO r] Int
main = case timeout 10 (bad-lazy ()) of
  None -> 0
  Some x -> x
"#
            ),
        ),
        (
            "finding3-lazy-letrec-checkpoint-leak",
            format!(
                r#"{common}
#[diverges]
bad-letrec-lazy: forall (r: Region). Unit -> [Cancel r] Int
bad-letrec-lazy _ =
  letrec ~unused = (let _ = poll-cancel () in 0) in
  bad-letrec-lazy ()

main: [IO r] Int
main = case timeout 10 (bad-letrec-lazy ()) of
  None -> 0
  Some x -> x
"#
            ),
        ),
        (
            "finding4-handle-abort-top-checkpoint-leak",
            format!(
                r#"{common}
#[diverges]
bad-handle-abort: forall (r: Region). Unit -> [Cancel r] Int
bad-handle-abort _ =
  let _ = handle (
    let _ = abort () in
    let _ = poll-cancel () in
    0
  ) with (handler Abort
            return x -> x
            abort _ resume _ -> 0) in
  bad-handle-abort ()

main: [IO r] Int
main = case timeout 10 (bad-handle-abort ()) of
  None -> 0
  Some x -> x
"#
            ),
        ),
        (
            "finding4-handle-abort-letrec-checkpoint-leak",
            format!(
                r#"{common}
#[diverges]
bad-letrec-handle-abort: forall (r: Region). Unit -> [Cancel r] Int
bad-letrec-handle-abort _ =
  letrec loop u = (
    let _ = handle (
      let _ = abort () in
      let _ = poll-cancel () in
      0
    ) with (handler Abort
              return x -> x
              abort _ resume _ -> 0) in
    loop u)
  in loop ()

main: [IO r] Int
main = case timeout 10 (bad-letrec-handle-abort ()) of
  None -> 0
  Some x -> x
"#
            ),
        ),
        (
            "finding5-ambient-do-short-circuit-checkpoint-leak",
            format!(
                r#"{common}
#[diverges]
bad-ambient-do: forall (r: Region). (seq: OptionSequencing) => Unit -> [Cancel r] Int
bad-ambient-do _ =
  let _ = (do
    _ <- none-unit
    if poll-cancel () then pure () else pure ()) in
  bad-ambient-do ()

main: [IO r] Int
main = case timeout 10 (bad-ambient-do ()) of
  None -> 0
  Some x -> x
"#
            ),
        ),
        (
            "finding6-cps-bind-poly-checkpoint-leak",
            format!(
                r#"{common}
#[diverges]
bad-cps-bind-poly: forall (r: Region). Unit -> [Cancel r] Int
bad-cps-bind-poly _ =
  let h = (handler PingPoly
             return x -> x
             ping-poly _ resume _ -> 0) in
  let _ = handle (
    let _ = ((ping-poly ()) @Bool) (poll-cancel ()) in
    0
  ) with h in
  bad-cps-bind-poly ()

main: [IO r] Int
main = case timeout 10 (bad-cps-bind-poly ()) of
  None -> 0
  Some x -> x
"#
            ),
        ),
    ];

    for (tag, source) in negatives {
        let dir = scratch(tag);
        let entry = dir.join("Main.cinch");
        std::fs::write(&entry, source).expect("write negative test");
        let out = Command::new(env!("CARGO_BIN_EXE_cinch"))
            .current_dir(&dir)
            .arg("check")
            .arg(&entry)
            .output()
            .expect("run cinch check");
        let _ = std::fs::remove_dir_all(&dir);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success(),
            "{tag}: uncancellable diverges must be rejected; stderr:\n{stderr}",
        );
        assert!(
            stderr.contains("cannot run") || stderr.contains("diverge") || stderr.contains("Cancel"),
            "{tag}: expected cancellable-diverges diagnostic; stderr:\n{stderr}",
        );
    }

    let positives: &[(&str, String)] = &[
        (
            "round17-safe-outer-and-in-body-checkpoints",
            format!(
                r#"{common}
#[diverges]
safe-outer-before-handle: forall (r: Region). Unit -> [Cancel r] Int
safe-outer-before-handle _ =
  let _ = poll-cancel () in
  let _ = handle (let _ = abort () in 0) with (handler Abort
                                                return x -> x
                                                abort _ resume _ -> 0) in
  safe-outer-before-handle ()

#[diverges]
safe-outer-before-do: forall (r: Region). (seq: OptionSequencing) => Unit -> [Cancel r] Int
safe-outer-before-do _ =
  let _ = poll-cancel () in
  let _ = (do
    _ <- none-unit
    pure ()) in
  safe-outer-before-do ()

main: [IO r] Int
main =
  let _ = timeout 10 (safe-outer-before-handle ()) in
  case timeout 10 (safe-outer-before-do ()) of
    None -> 0
    Some x -> x
"#
            ),
        ),
    ];

    for (tag, source) in positives {
        let dir = scratch(tag);
        let entry = dir.join("Main.cinch");
        std::fs::write(&entry, source).expect("write positive control");
        let out = Command::new(env!("CARGO_BIN_EXE_cinch"))
            .current_dir(&dir)
            .arg("check")
            .arg(&entry)
            .output()
            .expect("run cinch positive control");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            out.status.success(),
            "{tag}: safe control must pass; stderr:\n{}",
            String::from_utf8_lossy(&out.stderr),
        );
    }
}

#[test]
fn round18_audit_fixtures_from_disk() {
    use std::path::Path;
    use std::process::Command;

    let fixtures_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/termination_round18");
    let mut entries: Vec<_> = std::fs::read_dir(&fixtures_dir)
        .expect("read round18 fixtures directory")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("cinch"))
        .collect();
    entries.sort();
    assert!(!entries.is_empty(), "round18 fixtures directory must not be empty");

    for path in entries {
        let name = path.file_name().unwrap().to_string_lossy();
        let out = Command::new(env!("CARGO_BIN_EXE_cinch"))
            .arg("check")
            .arg(&path)
            .output()
            .expect("run cinch check on round18 fixture");
        let stderr = String::from_utf8_lossy(&out.stderr);
        if name.starts_with("neg_") {
            assert!(
                !out.status.success(),
                "{name}: expected negative fixture to be refused; stderr:\n{stderr}",
            );
            assert!(
                !stderr.contains("expected ")
                    && (stderr.contains("cannot run")
                        || stderr.contains("diverge")
                        || stderr.contains("pure")
                        || stderr.contains("effect")
                        || stderr.contains("Cancel")),
                "{name}: expected cancellable/effect diagnostic (not parse error); stderr:\n{stderr}",
            );
        } else {
            assert!(
                out.status.success(),
                "{name}: expected positive fixture to pass; stderr:\n{stderr}",
            );
        }
    }
}

fn check_fixture_output(tag: &str, source: &str) -> (bool, String) {
    let dir = scratch(tag);
    let entry = dir.join("Main.cinch");
    std::fs::write(&entry, source).expect("write entry");
    let base = fixture_base();
    let output = Command::new(env!("CARGO_BIN_EXE_cinch"))
        .current_dir(&dir)
        .env("CINCH_BASE", base)
        .env("CINCH_STDLIB", base)
        .arg("check")
        .arg(&entry)
        .output()
        .expect("run cinch");
    let _ = std::fs::remove_dir_all(&dir);
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

#[test]
fn inequality_let_shift_div_and_branch_facts_are_sound() {
    // 1. Positive: `let q = wrapping-shr-u64 v 4 in if ne-u64 q 0 then recur q` (`write-u64-hex-back` shape).
    accepts(
        "ne-u64-let-shr-pos",
        r#"
export main
hex-digits: U64 -> U64 -> U64
hex-digits acc v =
  let q = wrapping-shr-u64 v 4 in
  if ne-u64 q 0 then hex-digits (wrapping-add-u64 acc 1) q else acc
main: Int
main = let _ = hex-digits 1 255 in 0
"#,
    );

    // 2. Positive: inline `if ne-u64 (raw-div-u64 v 10) 0` without `let`.
    accepts(
        "ne-u64-inline-div-pos",
        r#"
export main
dec-count: U64 -> U64 -> U64
dec-count acc v =
  if ne-u64 (raw-div-u64 v 10) 0 then dec-count (wrapping-add-u64 acc 1) (raw-div-u64 v 10) else acc
main: Int
main = let _ = dec-count 1 1234 in 0
"#,
    );

    // 3. Negative: `wrapping-shr-u64 v 0` does NOT decrease `v` even when `ne-u64 q 0`.
    rejects(
        "ne-u64-let-shr-zero-neg",
        r#"
export main
bad-shr: U64 -> U64
bad-shr v =
  let q = wrapping-shr-u64 v 0 in
  if ne-u64 q 0 then bad-shr q else 0
main: Int
main = let _ = bad-shr 5 in 0
"#,
        "not proved terminating",
    );

    // 4. Negative: `ne-u64 q 1` leaves `q = 0` reachable (`v = 0` loops forever!).
    rejects(
        "ne-u64-one-allows-zero-neg",
        r#"
export main
bad-ne-one: U64 -> U64
bad-ne-one v =
  let q = wrapping-shr-u64 v 4 in
  if ne-u64 q 1 then bad-ne-one q else 0
main: Int
main = let _ = bad-ne-one 0 in 0
"#,
        "not proved terminating",
    );

    // 5. Positive: `let step = if c then a else b` (`repeat-double` shape with `filled > 0` guard).
    accepts(
        "let-if-branch-facts-pos",
        r#"
export main
#[decreases(total - filled)]
rep-double: I64 -> I64 -> I64
rep-double filled total =
  if le-i64 filled 0 then 0
  else if gt-i64 filled total then 0
  else if le-i64 total filled then filled
  else
    let left = wrapping-sub-i64 total filled in
    let step = if lt-i64 filled left then filled else left in
    rep-double (wrapping-add-i64 filled step) total
main: Int
main = let _ = rep-double 8 100 in 0
"#,
    );

    // 6. Negative: `let step = if ...` without `filled > 0` guard (`filled = 0` loops forever!).
    rejects(
        "let-if-branch-facts-zero-neg",
        r#"
export main
#[decreases(total - filled)]
rep-double-bad: I64 -> I64 -> I64
rep-double-bad filled total =
  if gt-i64 filled total then 0
  else if le-i64 total filled then filled
  else
    let left = wrapping-sub-i64 total filled in
    let step = if lt-i64 filled left then filled else left in
    rep-double-bad (wrapping-add-i64 filled step) total
main: Int
main = let _ = rep-double-bad 0 100 in 0
"#,
        "decreases",
    );

    // 7. Positive: parameter refinement + `case` pattern-bound field sort & refinement.
    accepts(
        "param-refine-and-case-field-sort-pos",
        r#"
data OptStep | NoStep | SomeStep { x: I64 | 1 <= x }
export main
step-down: I64 -> { s: I64 | 1 <= s } -> I64
step-down n s =
  if lt-i64 n s then 0 else step-down (wrapping-sub-i64 n s) s
#[decreases(n)]
step-opt: I64 -> OptStep -> I64
step-opt n o = case o of
  NoStep -> 0
  SomeStep s ->
    if lt-i64 n s then 0 else step-opt (wrapping-sub-i64 n s) o
main: Int
main = let _ = step-down 10 2 in let _ = step-opt 10 NoStep in 0
"#,
    );

    // 8. Positive: `let lim = ...` guard bound synthesis (`bytes-len b - i` without `#[decreases]`).
    accepts(
        "let-bound-limit-guard-pos",
        r#"
export main
scan-lim: Bytes -> Nat -> Nat
scan-lim b i =
  let lim = bytes-len b in
  if i < lim then scan-lim b (i + 1) else i
main: Int
main = 0
"#,
    );
}

#[test]
fn redundant_diverges_warning_respects_allow_deny_and_scc_soundness() {
    // 1. Trivial non-recursive `#[diverges]` emits warning on stderr.
    let (ok, stderr) = check_fixture_output(
        "redundant-div-warn",
        r#"
export main
#[diverges]
id-div: Nat -> Nat
id-div n = n
main: Int
main = let _ = id-div 3 in 0
"#,
    );
    assert!(ok, "redundant-diverges must remain a non-fatal warning by default; stderr:\n{stderr}");
    assert!(
        stderr.contains("warning:") && stderr.contains("redundant"),
        "expected redundant-diverges warning on stderr; got:\n{stderr}",
    );

    // 2. Proved self-recursive `#[diverges]` (`guard_measure_candidates` + `ne-u64`) emits warning.
    let (ok, stderr) = check_fixture_output(
        "redundant-div-loop-warn",
        r#"
export main
#[diverges]
shr-loop: U64 -> U64
shr-loop v =
  let q = wrapping-shr-u64 v 4 in
  if ne-u64 q 0 then shr-loop q else 0
main: Int
main = let _ = shr-loop 255 in 0
"#,
    );
    assert!(ok, "expected warning only; stderr:\n{stderr}");
    assert!(
        stderr.contains("shr-loop") && stderr.contains("redundant"),
        "expected redundant-diverges warning for shr-loop; got:\n{stderr}",
    );

    // 3. `#[allow(redundant-diverges)]` suppresses the warning (even under `#[deny-warnings]`).
    let (ok, stderr) = check_fixture_output(
        "redundant-div-allow",
        r#"
#![deny-warnings]
export main
#[allow(redundant-diverges)]
#[diverges]
id-div: Nat -> Nat
id-div n = n
main: Int
main = let _ = id-div 3 in 0
"#,
    );
    assert!(ok, "#[allow(redundant-diverges)] must suppress warning even under #[deny-warnings]; stderr:\n{stderr}");
    assert!(
        !stderr.contains("redundant"),
        "expected suppressed warning; got:\n{stderr}",
    );

    // 4. `#[deny-warnings]` rejects redundant `#[diverges]`.
    let (ok, stderr) = check_fixture_output(
        "redundant-div-deny-warnings",
        r#"
#![deny-warnings]
export main
#[diverges]
id-div: Nat -> Nat
id-div n = n
main: Int
main = let _ = id-div 3 in 0
"#,
    );
    assert!(!ok, "#[deny-warnings] must reject redundant #[diverges]");
    assert!(
        stderr.contains("redundant") && stderr.contains("denied by `#[deny-warnings]`"),
        "expected deny-warnings error; got:\n{stderr}",
    );

    // 5. `#[deny(redundant-diverges)]` rejects redundant `#[diverges]` without `#[deny-warnings]`.
    let (ok, stderr) = check_fixture_output(
        "redundant-div-deny-attr",
        r#"
export main
#[deny(redundant-diverges)]
#[diverges]
id-div: Nat -> Nat
id-div n = n
main: Int
main = let _ = id-div 3 in 0
"#,
    );
    assert!(!ok, "#[deny(redundant-diverges)] must reject redundant #[diverges]");
    assert!(stderr.contains("redundant"), "expected redundant error; got:\n{stderr}");

    // 6. Truly needed `#[diverges]` (non-terminating loop, caller of `#[diverges]`,
    //    unproved mutual SCC, unproved local `letrec`) must NEVER warn.
    let (ok, stderr) = check_fixture_output(
        "redundant-div-needed-no-warn",
        r#"
export main
#[diverges]
spin: Nat -> Nat
spin n = spin n

#[diverges]
wrapper: Nat -> Nat
wrapper n = spin n

#[diverges]
ping: Nat -> Nat
ping n = pong n

#[diverges]
pong: Nat -> Nat
pong n = ping n

#[diverges]
local-spin: Nat -> Nat
local-spin n =
  letrec go k = go k
  in go n

main: Int
main = 0
"#,
    );
    assert!(ok, "needed #[diverges] functions must compile; stderr:\n{stderr}");
    assert!(
        !stderr.contains("redundant"),
        "must not emit false redundant-diverges warning for needed #[diverges]; got:\n{stderr}",
    );

    // 7. Terminating mutual SCC marked `#[diverges]` DOES warn for both members!
    let (ok, stderr) = check_fixture_output(
        "redundant-div-mutual-scc-warn",
        r#"
data T | Z | S T
export main
#[diverges]
even-t: T -> Bool
even-t t = case t of
  Z -> True
  S p -> odd-t p

#[diverges]
odd-t: T -> Bool
odd-t t = case t of
  Z -> False
  S p -> even-t p

main: Int
main = let _ = even-t (S Z) in 0
"#,
    );
    assert!(ok, "terminating mutual SCC with #[diverges] must compile with warning; stderr:\n{stderr}");
    assert!(
        stderr.contains("even-t") && stderr.contains("odd-t") && stderr.contains("redundant"),
        "expected redundant-diverges warnings for both SCC members; got:\n{stderr}",
    );
}
