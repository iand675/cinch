//! Integration tests for `#[simp]` proof lemmas, explicit `by simp [...]` /
//! `by rw [...]` (including `<-` reverse rewrites), and sequential tactic
//! composition `by { simp; omega }`, `by { rw [h]; omega }`, `by { simp; grind }`,
//! and `by { split; omega; simp }`.
//!
//! Routed through `common::source_frontend::check_sources` so every test runs
//! against both the Rust seed and the Stage 3 self-hosted compiler.
mod common;

use common::source_frontend::check_sources;

fn checks(body: &str) {
    let src = format!("module Main where\n{body}\n  main :: Int\n  main = 0\n");
    if let Err(e) = check_sources(&src, "<tactic-seq-simp-test>") {
        panic!("expected acceptance:\n{e}");
    }
}

fn checks_raw(src: &str) {
    if let Err(e) = check_sources(src, "<tactic-seq-simp-test>") {
        panic!("expected acceptance:\n{e}");
    }
}

fn refuses(body: &str, needle: &str) {
    let src = format!("module Main where\n{body}\n  main :: Int\n  main = 0\n");
    let err = match check_sources(&src, "<tactic-seq-simp-test>") {
        Ok(_) => panic!("expected rejection containing {needle:?}"),
        Err(e) => e.to_string(),
    };
    assert!(
        err.contains(needle),
        "expected error containing {needle:?}, got:\n{err}"
    );
}

#[test]
fn simp_attribute_ground_parameterized_and_propositional_lemmas() {
    checks(r#"
  -- Recursive function whose symbolic calls stay opaque unless rewritten by lemmas.
  rec-f :: Nat -> Nat
  rec-f x = case x of
    0 -> 1
    n -> rec-f (n - 1) + 2

  double :: Nat -> Nat
  double n = n + n

  magic-of :: Nat -> Nat
  magic-of n = case n of
    0 -> 42
    k -> magic-of (k - 1)

  #[simp]
  proof rec-f-zero :: Eq (rec-f 0) 1
  proof rec-f-zero = by refl

  #[simp]
  proof magic-val :: Eq (magic-of 0) 42
  proof magic-val = by refl

  #[simp]
  proof add-twice :: (x :: Nat) -> Eq (double x) (x + x)
  proof add-twice x = by simp

  #[simp]
  proof inc-pos :: (x :: Nat) -> x + 1 > 0
  proof inc-pos x = by omega

  -- Ground `#[simp]` lemma fires automatically in `by simp`.
  proof use-rec-f-zero :: (x :: Nat) -> Eq (x + rec-f 0) (x + 1)
  proof use-rec-f-zero x = by simp

  proof use-magic :: Eq (magic-of 0 + 8) 50
  proof use-magic = by simp

  -- Parameterized `#[simp]` lemma instantiates over compound Nat expressions.
  proof use-add-twice :: (a :: Nat) -> Eq (double (a + 1)) (2 * a + 2)
  proof use-add-twice a = by simp

  -- Propositional `#[simp]` lemma discharges matching inequalities automatically.
  proof use-inc-pos :: (a :: Nat) -> (2 * a) + 1 > 0
  proof use-inc-pos a = by simp

  -- Runtime function using `#[simp]` inside erased `Fin` bound (re-verified by Core).
  fin-with-simp :: (n :: Nat) -> Option (Fin n)
  fin-with-simp n = if 1 < n then Some (Fin (rec-f 0) (by simp)) else None
"#);

    // Negative 1: `#[simp]` rejected on non-`proof` declarations.
    refuses(
        r#"
  #[simp]
  ordinary :: Nat -> Nat
  ordinary x = x + 1
"#,
        "proof",
    );
    refuses(
        r#"
  #[simp]
  data Tag where
    MkTag :: Tag
"#,
        "proof",
    );
    refuses(
        r#"
  #[simp]
  record Pair where
    fst-v :: Nat
    snd-v :: Nat
"#,
        "proof",
    );

    // Negative 2: `#[simp]` rejects unexpected arguments.
    refuses(
        r#"
  #[simp(bad)]
  proof ok-eq :: Eq 1 1
  proof ok-eq = by refl
"#,
        "no arguments",
    );

    // Negative 3: duplicate `#[simp]` rejected.
    refuses(
        r#"
  #[simp]
  #[simp]
  proof ok-eq :: Eq 1 1
  proof ok-eq = by refl
"#,
        "two `simp`",
    );

    // Negative 4: unproved / failing `#[simp]` proof is rejected.
    refuses(
        r#"
  #[simp]
  proof bogus :: Eq 1 2
  proof bogus = by simp
"#,
        "",
    );

    // Negative 5: sort soundness — a `(x :: Nat)` `#[simp]` lemma MUST NOT fire on `Int`.
    refuses(
        r#"
  #[simp]
  proof nat-nonneg :: (x :: Nat) -> x >= 0
  proof nat-nonneg x = by omega

  proof bad-int-nonneg :: (y :: Int) -> y >= 0
  proof bad-int-nonneg y = by simp
"#,
        "could not prove",
    );
}

#[test]
fn runtime_simp_strict_rhs_keeps_callee_argument_and_branch_identity() {
    checks(r#"
  rec-f :: Nat -> Nat
  rec-f x = case x of
    0 -> 1
    n -> rec-f (n - 1) + 2
  #[simp]
  proof rec-f-zero :: Eq (rec-f 0) 1
  proof rec-f-zero = by refl
  through-let :: (n :: Nat) -> Option (Fin n)
  through-let n = if 1 < n then let actual = rec-f 0 in Some (Fin actual (by simp)) else None
"#);
    for body in [
        r#"
  rec-f :: Nat -> Nat
  rec-f x = case x of
    0 -> 1
    n -> rec-f (n - 1) + 2
  no-lemma :: (n :: Nat) -> Option (Fin n)
  no-lemma n = if 1 < n then Some (Fin (rec-f 0) (by simp)) else None
"#,
        r#"
  rec-f :: Nat -> Nat
  rec-f x = case x of
    0 -> 1
    n -> rec-f (n - 1) + 2
  #[simp]
  proof rec-f-zero :: Eq (rec-f 0) 1
  proof rec-f-zero = by refl
  missing-bound :: (n :: Nat) -> Option (Fin n)
  missing-bound n = Some (Fin (rec-f 0) (by simp))
"#,
        r#"
  rec-f :: Nat -> Nat
  rec-f x = case x of
    0 -> 1
    n -> rec-f (n - 1) + 2
  #[simp]
  proof rec-f-zero :: Eq (rec-f 0) 1
  proof rec-f-zero = by refl
  wrong-bound :: (n :: Nat) -> (m :: Nat) -> Option (Fin n)
  wrong-bound n m = if 1 < m then Some (Fin (rec-f 0) (by simp)) else None
"#,
        r#"
  rec-f :: Nat -> Nat
  rec-f x = case x of
    0 -> 1
    n -> rec-f (n - 1) + 2
  #[simp]
  proof rec-f-zero :: Eq (rec-f 0) 1
  proof rec-f-zero = by refl
  wrong-argument :: (n :: Nat) -> Option (Fin n)
  wrong-argument n = if 1 < n then Some (Fin (rec-f 1) (by simp)) else None
"#,
        r#"
  rec-f :: Nat -> Nat
  rec-f x = case x of
    0 -> 1
    n -> rec-f (n - 1) + 2
  other-f :: Nat -> Nat
  other-f x = case x of
    0 -> 2
    n -> other-f (n - 1) + 2
  #[simp]
  proof rec-f-zero :: Eq (rec-f 0) 1
  proof rec-f-zero = by refl
  wrong-callee :: (n :: Nat) -> Option (Fin n)
  wrong-callee n = if 1 < n then Some (Fin (other-f 0) (by simp)) else None
"#,
    ] {
        refuses(body, "could not prove");
    }
    refuses(r#"
  rec-f :: Nat -> Nat
  rec-f x = case x of
    0 -> 2
    n -> rec-f (n - 1) + 2
  #[simp]
  proof rec-f-zero :: Eq (rec-f 0) 1
  proof rec-f-zero = by refl
"#, "refl");
}

#[test]
fn explicit_simp_and_rw_lemmas_directions_cross_module_and_errors() {
    checks(r#"
  rec-f :: Nat -> Nat
  rec-f x = case x of
    0 -> 1
    n -> rec-f (n - 1) + 2

  -- Non-`#[simp]` checked module proof lemmas.
  proof rec-f-zero :: Eq (rec-f 0) 1
  proof rec-f-zero = by refl

  proof rec-f-one :: Eq (rec-f 1) 3
  proof rec-f-one = by decide

  -- Explicit `by simp [lemma]` picks up a non-`#[simp]` proof.
  proof explicit-simp :: (x :: Nat) -> Eq (x + rec-f 0 + rec-f 1) (x + 4)
  proof explicit-simp x = by simp [rec-f-zero, rec-f-one]

  -- Standalone `by rw [h]` (forward) and `by rw [<- h]` (reverse).
  proof rw-sym :: (a :: Nat) -> (b :: Nat) -> (h :: Eq a b) -> Eq b a
  proof rw-sym a b h = by rw [h]

  proof rw-rev-hyp :: (a :: Nat) -> (b :: Nat) -> (h :: Eq a b) -> (ha :: a < 10) -> b < 10
  proof rw-rev-hyp a b h ha = by rw [<- h]

  proof rw-chain :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> (h1 :: a == b) -> (h2 :: c == b) -> Eq a c
  proof rw-chain a b c h1 h2 = by rw [h1, h2]

  proof rw-module-lemma :: Eq (rec-f 0) 1
  proof rw-module-lemma = by rw [rec-f-zero]

  proof rw-rev-module-lemma :: Eq 1 (rec-f 0)
  proof rw-rev-module-lemma = by rw [<- rec-f-zero]

  -- Runtime `Fin` function using `by rw [<- eq]` (re-verified by Core).
  fin-rw :: (a :: Nat) -> (b :: Nat) -> (n :: Nat) -> Option (Fin n)
  fin-rw a b n = case decide (a == b) of
    Yes eq -> case decide (a < n) of
      Yes lt -> Some (Fin b (by rw [<- eq]))
      No _ -> None
    No _ -> None
"#);

    // Cross-module explicit `by simp [Lib.lemma]` and `by rw [Lib.lemma]`.
    checks_raw(r#"
module Lib where
  export rec-g, rec-g-zero

  rec-g :: Nat -> Nat
  rec-g x = case x of
    0 -> 7
    n -> rec-g (n - 1) + 1

  proof rec-g-zero :: Eq (rec-g 0) 7
  proof rec-g-zero = by refl

module Main where
  import Lib

  proof use-imported-simp :: Eq (rec-g 0 + 3) 10
  proof use-imported-simp = by simp [rec-g-zero]

  proof use-imported-rw :: Eq (rec-g 0) 7
  proof use-imported-rw = by rw [Lib.rec-g-zero]

  main :: Int
  main = 0
"#);

    // Negative 1: unknown name rejected in `by simp [...]` and `by rw [...]`.
    refuses(
        r#"
  proof bad :: Eq 1 1
  proof bad = by simp [does-not-exist]
"#,
        "could not find",
    );
    refuses(
        r#"
  proof bad :: Eq 1 1
  proof bad = by rw [does-not-exist]
"#,
        "could not find",
    );

    // Negative 2: non-proof variable rejected in `by rw [...]` and `by simp [...]`.
    refuses(
        r#"
  proof bad :: (x :: Nat) -> Eq x x
  proof bad x = by rw [x]
"#,
        "not a proof",
    );
    refuses(
        r#"
  proof bad :: (x :: Nat) -> Eq x x
  proof bad x = by simp [x]
"#,
        "not a proof",
    );

    // Negative 3: non-equality hypothesis rejected in `by rw [...]` and `by simp [...]`.
    refuses(
        r#"
  proof bad :: (a :: Nat) -> (b :: Nat) -> (h :: a < b) -> a < b
  proof bad a b h = by rw [h]
"#,
        "equality",
    );
    refuses(
        r#"
  proof bad :: (a :: Nat) -> (b :: Nat) -> (h :: a < b) -> a < b
  proof bad a b h = by simp [h]
"#,
        "equality",
    );

    // Negative 4: self-referential proof cannot cite itself via `by simp [evil]` or `by rw [evil]`.
    refuses(
        r#"
  proof evil :: Eq 1 2
  proof evil = by simp [evil]
"#,
        "",
    );
    refuses(
        r#"
  proof evil :: Eq 1 2
  proof evil = by rw [evil]
"#,
        "",
    );

    // Negative 5: `by rw [h]` fails cleanly when pattern does not match goal.
    refuses(
        r#"
  proof bad :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> (h :: Eq a b) -> Eq c c
  proof bad a b c h = by rw [h]
"#,
        "did not match",
    );

    // Negative 6: stale mutable evidence MUST be rejected by `rw` and `simp [...]`.
    refuses(
        r#"
  unsafe :: forall region. Mut region Nat -> Option (Fin 5)
  unsafe m = case decide (copyOut m == 2) of
    Yes eq -> let u = refSet m 9 in Some (Fin (copyOut m) (by { rw [eq]; omega }))
    No _ -> None
"#,
        "stale evidence",
    );
    refuses(
        r#"
  unsafe :: forall region. Mut region Nat -> Option (Fin 5)
  unsafe m = case decide (copyOut m == 2) of
    Yes eq -> let u = refSet m 9 in Some (Fin (copyOut m) (by simp [eq]))
    No _ -> None
"#,
        "stale evidence",
    );
    refuses(
        r#"
  unsafe :: forall region. Mut region Nat -> (a :: Nat) -> Option (Fin 5)
  unsafe m a = case decide (copyOut m == a) of
    Yes eq -> case decide (a < 5) of
      Yes lt -> let u = refSet m 9 in Some (Fin (copyOut m) (by rw [eq]))
      No _ -> None
    No _ -> None
"#,
        "stale evidence",
    );
}

#[test]
fn sequential_tactic_composition_simp_rw_split_omega_grind() {
    checks(r#"
  rec-f :: Nat -> Nat
  rec-f x = case x of
    0 -> 1
    n -> rec-f (n - 1) + 2

  rec-g :: Nat -> Nat
  rec-g x = case x of
    0 -> 3
    n -> rec-g (n - 1) + 1

  #[simp]
  proof rec-f-zero :: Eq (rec-f 0) 1
  proof rec-f-zero = by refl

  proof rec-g-zero :: Eq (rec-g 0) 3
  proof rec-g-zero = by refl

  -- 1. `by { simp; omega }`: neither `simp` alone (Presburger division `2*x <= 5 -> x <= 2`)
  --    nor `omega` alone (nonlinear `x * y - y * x`) can discharge this goal!
  proof simp-then-omega-nonlinear :: (x :: Int) -> (y :: Int) -> (h :: 2 * x + (x * y - y * x) <= 5) -> x <= 2
  proof simp-then-omega-nonlinear x y h = by { simp; omega }

  -- 2. `by { simp; omega }` using a `#[simp]` lemma on an opaque recursive function.
  proof simp-lemma-then-omega :: (x :: Nat) -> (h :: 2 * x <= 5) -> x + rec-f 0 <= 3
  proof simp-lemma-then-omega x h = by { simp; omega }

  -- 3. `by { simp [rec-g-zero]; omega }` using an explicit non-`#[simp]` lemma.
  proof explicit-simp-then-omega :: (x :: Nat) -> (h :: 2 * x <= 5) -> x + rec-g 0 <= 5
  proof explicit-simp-then-omega x h = by { simp [rec-g-zero]; omega }

  -- 4. `by { rw [h]; omega }` and `by { rw [<- h]; omega }`.
  proof rw-then-omega :: (a :: Nat) -> (b :: Nat) -> (h :: Eq a (2 * b)) -> (hb :: b <= 3) -> a <= 6
  proof rw-then-omega a b h hb = by { rw [h]; omega }

  proof rw-rev-then-omega :: (a :: Nat) -> (b :: Nat) -> (h :: Eq (2 * b) a) -> (hb :: b <= 3) -> a <= 6
  proof rw-rev-then-omega a b h hb = by { rw [<- h]; omega }

  -- 5. `by { simp; grind }`: `simp` cancels nonlinear noise + applies `#[simp]`,
  --    then `grind` finishes via congruence closure + arithmetic!
  proof simp-then-grind :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> (h1 :: a + (b * c) * 0 == b) -> (h2 :: rec-g b + 1 <= c) -> rec-g a < c
  proof simp-then-grind a b c h1 h2 = by { simp; grind }

  -- 6. `by { split; omega; simp }`:
  --    First conjunct needs `omega` (Presburger division),
  --    second conjunct needs `simp` (nonlinear polynomial congruence)!
  proof split-omega-simp :: (a :: Nat) -> (b :: Nat) -> (heq :: a == b) -> (hb :: 2 * a <= 5) -> (a <= 2) && Eq ((a + 1) * (a + 1)) ((b + 1) * (b + 1))
  proof split-omega-simp a b heq hb = by { split; omega; simp }

  -- 7. `by { split; rw [h]; omega; simp }`: multi-step first branch + second branch!
  proof split-rw-omega-simp :: (a :: Nat) -> (b :: Nat) -> (h :: Eq a (2 * b)) -> (hb :: b <= 3) -> (a <= 6) && Eq (rec-f 0 + b) (b + 1)
  proof split-rw-omega-simp a b h hb = by { split; rw [h]; omega; simp }

  -- 8. `by { split; omega }`: single closing tactic discharges both subgoals.
  proof split-both-omega :: (x :: Nat) -> (h :: 2 * x <= 5) -> (x <= 2) && (x + 1 <= 3)
  proof split-both-omega x h = by { split; omega }

  -- 9. Runtime `Fin` functions exercising Core re-verification of sequential `plan:` witnesses!
  fin-seq-simp-omega :: (x :: Nat) -> (y :: Nat) -> Option (Fin 3)
  fin-seq-simp-omega x y =
    if 2 * x + (x * y) * 0 <= 5 then Some (Fin x (by { simp; omega })) else None

  fin-seq-rw-omega :: (a :: Nat) -> (b :: Nat) -> Option (Fin 7)
  fin-seq-rw-omega a b = case decide (a == 2 * b) of
    Yes h -> if b <= 3 then Some (Fin a (by { rw [h]; omega })) else None
    No _ -> None
"#);

    // Negative 1: verify `simp` alone really CANNOT solve Presburger division.
    refuses(
        r#"
  proof need-omega :: (x :: Nat) -> (h :: 2 * x <= 5) -> x <= 2
  proof need-omega x h = by simp
"#,
        "could not prove",
    );

    // Negative 2: verify `omega` alone really CANNOT solve nonlinear noise.
    refuses(
        r#"
  proof need-simp :: (x :: Int) -> (y :: Int) -> (h :: 2 * x + (x * y - y * x) <= 5) -> x <= 2
  proof need-simp x y h = by omega
"#,
        "could not prove",
    );

    // Negative 3: `split` on non-conjunction fails cleanly.
    refuses(
        r#"
  proof bad-split :: (x :: Nat) -> x <= x
  proof bad-split x = by { split; omega }
"#,
        "conjunction",
    );

    // Negative 4: false goal rejected even with sequential composition.
    refuses(
        r#"
  proof false-seq :: (x :: Nat) -> (h :: 2 * x <= 6) -> x <= 2
  proof false-seq x h = by { simp; omega }
"#,
        "could not prove",
    );

    // Negative 5: stale mutable evidence rejected in `by { simp; omega }`.
    refuses(
        r#"
  unsafe :: forall region. Mut region Nat -> (y :: Nat) -> Option (Fin 3)
  unsafe m y = case decide (2 * copyOut m + (copyOut m * y) * 0 <= 5) of
    Yes h -> let u = refSet m 9 in Some (Fin (copyOut m) (by { simp; omega }))
    No _ -> None
"#,
        "stale evidence",
    );
}

#[test]
fn backward_compatibility_macro_fallback_and_or_else() {
    checks(r#"
  macro tactic :: forall a. Syntax -> Code a
  macro tactic source = Syntax.capture source

  macro only-refl :: forall a. Code a
  macro only-refl = tactic!(by refl)

  -- Macro closing tactic falling through to `assumption`, then `linear`.
  safe-block :: (i :: Nat) -> (j :: Nat) -> (n :: Nat) -> Option (Fin n)
  safe-block i j n = if i <= j then
    if j + 1 <= n then Some (Fin i (by { only-refl; assumption; linear })) else None
    else None

  -- `<|>` always means fallback: `simp` fails to close `2 * x <= 5 -> x <= 2`,
  -- so `<|>` restores the original goal and `omega` closes it!
  proof fallback-alt :: (x :: Nat) -> (h :: 2 * x <= 5) -> x <= 2
  proof fallback-alt x h = by simp <|> omega

  proof fallback-macro :: (n :: Nat) -> (h :: n <= 100) -> n + 1 <= 101
  proof fallback-macro n h = by only-refl <|> omega
"#);
    checks(r#"
  import Data.Machine

  -- Closing-only blocks retain the existing bitvector certificate path.
  proof closing-block-bv :: (x :: U32) -> Eq (bit-xor-u32 x x) 0
  proof closing-block-bv x = by { assumption; bv_decide }
"#);
}
