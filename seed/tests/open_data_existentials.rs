//! A constructor of an `open data` type may quantify type variables of its
//! own (`rest` in `WDim: (d: Nat) -> W rest -> W (Dim d rest)`). Matching
//! it binds them as existentials: fresh branch-local rigid types, refined
//! where the scrutinee's index fixes them. A recursive call at such a type
//! (`rank rest`) must lower with a representation class for it; the
//! constructor's source name for the variable has none.

use std::path::{Path, PathBuf};
use std::process::Command;

fn run(source: &str) -> (Option<i32>, String) {
    let dir = tempfile::tempdir().expect("project dir");
    std::fs::write(dir.path().join("Main.cinch"), source).unwrap();
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("prelude");
    let out = Command::new(PathBuf::from(env!("CARGO_BIN_EXE_cinch")))
        .current_dir(dir.path())
        .args(["run", "Main.cinch"])
        .env("CINCH_BASE", &base)
        .env("CINCH_STDLIB", &base)
        .env("CINCH_NO_QUERY_CACHE", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_RC_DEBUG", "1")
        .output()
        .expect("run cinch");
    (out.status.code(), String::from_utf8_lossy(&out.stderr).into_owned())
}

/// The program exits with `code`, and every block it allocated was freed
/// exactly once.
fn exits(source: &str, code: i32) {
    let (status, stderr) = run(source);
    assert_eq!(status, Some(code), "{stderr}");
    assert!(stderr.contains("leaked=0"), "{stderr}");
}

const SHAPES: &str = "\
data Z
  | ZZ: Z

data Dim (n: Nat) t
  | DimV: Dim n t

open data W sh
extend W
  | WZ: W Z
extend W
  | WDim: (d: Nat) -> W rest -> W (Dim d rest)
extend W
  | WNil: W []
extend W
  | WCons: (d: Nat) -> W rest -> W (Cons d rest)
";

/// The shape of `nd.cinch`'s `shape-rank` and `shape-size`: each recursive
/// call runs at the existential index of the matched constructor.
#[test]
fn a_recursive_call_at_an_open_constructor_s_existential_runs() {
    exits(
        &format!(
            "{SHAPES}
rank: forall sh. W sh -> Int
rank w = case w of
  WZ -> 0
  WDim _ rest -> 1 + rank rest
  WNil -> 0
  WCons _ rest -> 1 + rank rest

size: forall sh. W sh -> Nat
size w = case w of
  WZ -> 1
  WDim d rest -> d * size rest
  WNil -> 1
  WCons d rest -> d * size rest

main: Int
main = rank (WDim 2 (WDim 3 (WDim 5 WZ))) + rank (WCons 1 WNil) + (if size (WDim 2 (WDim 3 (WDim 5 WZ))) == 30 then 38 else 0)
"
        ),
        42,
    );
}

/// A nested match refines one existential by another, and a dependent
/// field (`d`) appears inside a promoted list in the constructor's result
/// (`W (Cons d rest)`): the refined index carries the pattern's own field.
#[test]
fn nested_matches_refine_existentials_through_a_type_family() {
    exits(
        &format!(
            "{SHAPES}
type family InitShape sh {{
  InitShape Z = Z;
  InitShape (Dim _ Z) = Z;
  InitShape (Dim n rest) = Dim n (InitShape rest);
  InitShape [] = [];
  InitShape (Cons _ []) = [];
  InitShape (Cons d rest) = Cons d (InitShape rest);
}}

rank: forall sh. W sh -> Int
rank w = case w of
  WZ -> 0
  WDim _ rest -> 1 + rank rest
  WNil -> 0
  WCons _ rest -> 1 + rank rest

winit: forall sh. W sh -> W (InitShape sh)
winit w = case w of
  WZ -> WZ
  WDim d rest -> case rest of
    WZ -> WZ
    WDim d2 rest2 -> WDim d (winit (WDim d2 rest2))
    WNil -> WDim d (winit WNil)
    WCons d2 rest2 -> WDim d (winit (WCons d2 rest2))
  WNil -> WNil
  WCons d rest -> case rest of
    WNil -> WNil
    WCons d2 rest2 -> WCons d (winit (WCons d2 rest2))
    WZ -> WCons d (winit WZ)
    WDim d2 rest2 -> WCons d (winit (WDim d2 rest2))

main: Int
main = 10 * rank (winit (WDim 2 (WDim 3 (WDim 5 WZ)))) + rank (winit (WCons 7 (WCons 8 WNil))) + 21
"
        ),
        42,
    );
}

/// An existential that only a field carries, opened by the function the
/// constructor packed with it: counted payloads and raw ones.
#[test]
fn an_existential_field_is_used_by_its_packed_function() {
    exits(
        "\
open data Ex
extend Ex
  | MkEx: a -> (a -> Int) -> Ex

use-ex: Ex -> Int
use-ex e = case e of
  MkEx x f -> f x

total: List Int -> Int
total xs = case xs of
  Nil -> 0
  Cons y ys -> y + total ys

bit: Bool -> Int
bit b = if b then 2 else 0

main: Int
main = use-ex (MkEx [10, 20, 5] total) + use-ex (MkEx True bit) + use-ex (MkEx 5 (\\n -> n))
",
        42,
    );
}

/// Control: closed `data` takes no constructor-local type parameters, so
/// its counterpart of `WDim` indexes by a dependent field (`k`), and the
/// recursive call runs at the index the match binds.
#[test]
fn a_closed_indexed_type_recurses_at_its_matched_index() {
    exits(
        "\
data Vec (n: Nat) a
  | VNil: Vec 0 a
  | VCons: (k: Nat) -> a -> Vec k a -> Vec (k + 1) a

len: forall (n: Nat) a. Vec n a -> Int
len v = case v of
  VNil -> 0
  VCons k _ rest -> 1 + len rest

main: Int
main = 40 + len (VCons 1 [1] (VCons 0 [2, 3] VNil))
",
        42,
    );
}
