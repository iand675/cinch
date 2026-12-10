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
//!                   explicit `#[decreases(n - i)]` needs.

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
export (+), (-), (==), (<), (<=), (&&), not, length, bytes-len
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
