//! Coinductive equality (`Bisim`) and guarded bisimulation proofs (`corec proof`).
//!
//! Comparing two streams (or any `codata` values) as equal objects requires a
//! bisimulation proof relating corresponding observations under a guarded rule.
//! `Bisim` is a propositional coinductive relation in `Prop` — erased at
//! runtime, never part of definitional equality, and distinct from `Eq`.

mod common;

use common::source_frontend::{check_sources, run_source};

fn expect_check_ok(name: &str, src: &str) {
    if let Err(e) = check_sources(src, "<test>") {
        panic!("{name}: expected the program to check, but it failed:\n{e}");
    }
}

fn expect_run_ok(name: &str, src: &str, expected: i32) {
    match run_source(src) {
        Ok(code) => assert_eq!(code, expected, "{name}: expected exit {expected}, got {code}"),
        Err(e) => panic!("{name}: run failed:\n{e}"),
    }
}

fn expect_check_err(name: &str, src: &str, needle: &str) {
    match check_sources(src, "<test>") {
        Ok(_) => panic!("{name}: expected an error containing {needle:?}, but the program checked"),
        Err(e) => {
            let msg = e.to_string();
            assert!(
                msg.contains(needle),
                "{name}: error {msg:?} does not contain {needle:?}"
            );
        }
    }
}

const STREAM_PRELUDE: &str = r#"
  codata Stream (a :: Type) where
    head :: a
    tail :: Later (Stream a)

  corec from :: Nat -> Stream Nat
  corec from n = Stream { head = n, tail = delay (\() -> from (n + 1)) }

  corec repeat :: forall a. a -> Stream a
  corec repeat x = Stream { head = x, tail = delay (\() -> repeat x) }

  corec map :: forall a b. (a -> b) -> Stream a -> Stream b
  corec map f xs = Stream { head = f xs.head, tail = delay (\() -> map f (force xs.tail)) }
"#;

// ---------------------------------------------------------------------------
// Positive tests: core bisimulation combinators & guarded coinductive proofs
// ---------------------------------------------------------------------------

#[test]
fn bisim_equivalence_combinators_check() {
    expect_check_ok(
        "bisim-combinators",
        &format!(
            r#"
module Main where
{STREAM_PRELUDE}

  proof self-bisim :: forall a. (xs :: Stream a) -> Bisim xs xs
  proof self-bisim xs = bisim-refl

  proof flip-bisim :: forall a. (xs :: Stream a) -> (ys :: Stream a) -> Bisim xs ys -> Bisim ys xs
  proof flip-bisim xs ys h = bisim-sym h

  proof chain-bisim :: forall a. (xs :: Stream a) -> (ys :: Stream a) -> (zs :: Stream a) -> Bisim xs ys -> Bisim ys zs -> Bisim xs zs
  proof chain-bisim xs ys zs h1 h2 = bisim-trans h1 h2

  proof lift-eq :: forall a. (xs :: Stream a) -> (ys :: Stream a) -> Eq xs ys -> Bisim xs ys
  proof lift-eq xs ys h = eq-to-bisim h

  main :: Int
  main = 0
"#
        ),
    );
}

#[test]
fn corec_proof_map_id_and_map_comp() {
    expect_check_ok(
        "map-id-and-comp",
        &format!(
            r#"
module Main where
{STREAM_PRELUDE}

  corec proof map-id :: forall a. (xs :: Stream a) -> Bisim (map (\x -> x) xs) xs
  corec proof map-id xs = Bisim {{
    head = refl,
    tail = delay (\() -> map-id (force xs.tail))
  }}

  corec proof map-comp :: forall a b c. (f :: b -> c) -> (g :: a -> b) -> (xs :: Stream a) -> Bisim (map f (map g xs)) (map (\x -> f (g x)) xs)
  corec proof map-comp f g xs = Bisim {{
    head = refl,
    tail = delay (\() -> map-comp f g (force xs.tail))
  }}

  main :: Int
  main = 0
"#
        ),
    );
}

#[test]
fn corec_proof_shift_from_arithmetic() {
    expect_check_ok(
        "shift-from",
        &format!(
            r#"
module Main where
{STREAM_PRELUDE}

  corec proof shift-from :: (n :: Nat) -> Bisim (map (\x -> x + 1) (from n)) (from (n + 1))
  corec proof shift-from n = Bisim {{
    head = refl,
    tail = delay (\() -> shift-from (n + 1))
  }}

  main :: Int
  main = 0
"#
        ),
    );
}

#[test]
fn corec_proof_multi_step_unrolled_repeat() {
    expect_check_ok(
        "repeat-vs-repeat2",
        &format!(
            r#"
module Main where
{STREAM_PRELUDE}

  corec repeat2 :: forall a. a -> Stream a
  corec repeat2 x = Stream {{
    head = x,
    tail = delay (\() -> Stream {{
      head = x,
      tail = delay (\() -> repeat2 x)
    }})
  }}

  corec proof repeat-eq-repeat2 :: forall a. (x :: a) -> Bisim (repeat x) (repeat2 x)
  corec proof repeat-eq-repeat2 x = Bisim {{
    head = refl,
    tail = delay (\() -> Bisim {{
      head = refl,
      tail = delay (\() -> repeat-eq-repeat2 x)
    }})
  }}

  main :: Int
  main = 0
"#
        ),
    );
}

#[test]
fn corec_proof_mutual_alternating_streams() {
    expect_check_ok(
        "mutual-corec-proof",
        &format!(
            r#"
module Main where
{STREAM_PRELUDE}

  corec alt-a :: Nat -> Nat -> Stream Nat
  corec alt-a x y = Stream {{ head = x, tail = delay (\() -> alt-b x y) }}

  corec alt-b :: Nat -> Nat -> Stream Nat
  corec alt-b x y = Stream {{ head = y, tail = delay (\() -> alt-a x y) }}

  corec pair-alt :: Nat -> Nat -> Stream Nat
  corec pair-alt x y = Stream {{
    head = x,
    tail = delay (\() -> Stream {{ head = y, tail = delay (\() -> pair-alt x y) }})
  }}

  corec proof alt-a-eq :: (x :: Nat) -> (y :: Nat) -> Bisim (alt-a x y) (pair-alt x y)
  corec proof alt-a-eq x y = Bisim {{
    head = refl,
    tail = delay (\() -> alt-b-eq x y)
  }}

  corec proof alt-b-eq :: (x :: Nat) -> (y :: Nat) -> Bisim (alt-b x y) (force (pair-alt x y).tail)
  corec proof alt-b-eq x y = Bisim {{
    head = refl,
    tail = delay (\() -> alt-a-eq x y)
  }}

  main :: Int
  main = 0
"#
        ),
    );
}

#[test]
fn bisim_elimination_and_congruence_proofs() {
    expect_check_ok(
        "bisim-elim-and-congr",
        &format!(
            r#"
module Main where
{STREAM_PRELUDE}

  proof head-eq :: forall a. (xs :: Stream a) -> (ys :: Stream a) -> Bisim xs ys -> Eq xs.head ys.head
  proof head-eq xs ys h = h.head

  proof tail-bisim :: forall a. (xs :: Stream a) -> (ys :: Stream a) -> Bisim xs ys -> Bisim (force xs.tail) (force ys.tail)
  proof tail-bisim xs ys h = force h.tail

  proof second-eq :: forall a. (xs :: Stream a) -> (ys :: Stream a) -> Bisim xs ys -> Eq (force xs.tail).head (force ys.tail).head
  proof second-eq xs ys h = (force h.tail).head

  corec proof manual-sym :: forall a. (xs :: Stream a) -> (ys :: Stream a) -> Bisim xs ys -> Bisim ys xs
  corec proof manual-sym xs ys h = Bisim {{
    head = sym h.head,
    tail = delay (\() -> manual-sym (force xs.tail) (force ys.tail) (force h.tail))
  }}

  corec proof manual-trans :: forall a. (xs :: Stream a) -> (ys :: Stream a) -> (zs :: Stream a) -> Bisim xs ys -> Bisim ys zs -> Bisim xs zs
  corec proof manual-trans xs ys zs h1 h2 = Bisim {{
    head = trans h1.head h2.head,
    tail = delay (\() -> manual-trans (force xs.tail) (force ys.tail) (force zs.tail) (force h1.tail) (force h2.tail))
  }}

  corec proof map-congr :: forall a b. (f :: a -> b) -> (xs :: Stream a) -> (ys :: Stream a) -> Bisim xs ys -> Bisim (map f xs) (map f ys)
  corec proof map-congr f xs ys h = Bisim {{
    head = subst h.head refl,
    tail = delay (\() -> map-congr f (force xs.tail) (force ys.tail) (force h.tail))
  }}

  main :: Int
  main = 0
"#
        ),
    );
}

#[test]
fn bisim_implies_finite_prefix_nth_equality() {
    expect_check_ok(
        "bisim-nth-prefix",
        &format!(
            r#"
module Main where
{STREAM_PRELUDE}

  data Count where
    Z :: Count
    S :: Count -> Count

  nth :: forall a. Count -> Stream a -> a
  nth Z xs = xs.head
  nth (S k) xs = nth k (force xs.tail)

  proof bisim-nth :: forall a. (k :: Count) -> (xs :: Stream a) -> (ys :: Stream a) -> Bisim xs ys -> Eq (nth k xs) (nth k ys)
  proof bisim-nth k xs ys h = case k of
    Z -> h.head
    S k2 -> bisim-nth k2 (force xs.tail) (force ys.tail) (force h.tail)

  main :: Int
  main = 0
"#
        ),
    );
}

#[test]
fn bisim_up_to_equivalence_in_guarded_tail() {
    expect_check_ok(
        "bisim-up-to-equiv",
        &format!(
            r#"
module Main where
{STREAM_PRELUDE}

  corec proof map-id-sym :: forall a. (xs :: Stream a) -> Bisim xs (map (\x -> x) xs)
  corec proof map-id-sym xs = Bisim {{
    head = refl,
    tail = delay (\() -> bisim-sym (bisim-sym (map-id-sym (force xs.tail))))
  }}

  corec proof map-id-trans :: forall a. (xs :: Stream a) -> Bisim (map (\x -> x) xs) xs
  corec proof map-id-trans xs = Bisim {{
    head = refl,
    tail = delay (\() -> bisim-trans (map-id-trans (force xs.tail)) bisim-refl)
  }}

  main :: Int
  main = 0
"#
        ),
    );
}

#[test]
fn general_codata_cotree_and_moore_machine() {
    expect_check_ok(
        "general-codata",
        r#"
module Main where
  codata CoTree (a :: Type) where
    label :: a
    left :: Later (CoTree a)
    right :: Later (CoTree a)

  corec const-tree :: forall a. a -> CoTree a
  corec const-tree x = CoTree {
    label = x,
    left = delay (\() -> const-tree x),
    right = delay (\() -> const-tree x)
  }

  corec map-tree :: forall a b. (a -> b) -> CoTree a -> CoTree b
  corec map-tree f t = CoTree {
    label = f t.label,
    left = delay (\() -> map-tree f (force t.left)),
    right = delay (\() -> map-tree f (force t.right))
  }

  corec proof map-tree-id :: forall a. (t :: CoTree a) -> Bisim (map-tree (\x -> x) t) t
  corec proof map-tree-id t = Bisim {
    label = refl,
    left = delay (\() -> map-tree-id (force t.left)),
    right = delay (\() -> map-tree-id (force t.right))
  }

  codata Moore (i :: Type) (o :: Type) where
    out :: o
    step :: i -> Later (Moore i o)

  corec map-moore :: forall i a b. (a -> b) -> Moore i a -> Moore i b
  corec map-moore f m = Moore {
    out = f m.out,
    step = \x -> delay (\() -> map-moore f (force (m.step x)))
  }

  corec proof map-moore-id :: forall i a. (m :: Moore i a) -> Bisim (map-moore (\y -> y) m) m
  corec proof map-moore-id m = Bisim {
    out = refl,
    step = \x -> delay (\() -> map-moore-id (force (m.step x)))
  }

  proof moore-step-bisim :: forall i a. (m1 :: Moore i a) -> (m2 :: Moore i a) -> (x :: i) -> Bisim m1 m2 -> Bisim (force (m1.step x)) (force (m2.step x))
  proof moore-step-bisim m1 m2 x h = force (h.step x)

  main :: Int
  main = 0
"#,
    );
}

#[test]
fn bisim_evidence_is_erased_at_runtime() {
    expect_run_ok(
        "bisim-erased-runtime",
        &format!(
            r#"
module Main where
{STREAM_PRELUDE}

  corec proof shift-from :: (n :: Nat) -> Bisim (map (\x -> x + 1) (from n)) (from (n + 1))
  corec proof shift-from n = Bisim {{
    head = refl,
    tail = delay (\() -> shift-from (n + 1))
  }}

  use-verified :: (xs :: Stream Nat) -> (ys :: Stream Nat) -> Bisim xs ys -> Nat
  use-verified xs ys _ = xs.head + ys.head

  main :: Int
  main =
    let r = use-verified (map (\x -> x + 1) (from 4)) (from 5) (shift-from 4) in
    if r == 10 then 0 else 1
"#
        ),
        0,
    );
}

// ---------------------------------------------------------------------------
// Negative soundness tests: every bogus proof MUST be rejected
// ---------------------------------------------------------------------------

#[test]
fn reject_unguarded_self_loop_corec_proof() {
    expect_check_err(
        "unguarded-self-loop",
        &format!(
            r#"
module Main where
{STREAM_PRELUDE}

  corec proof bogus :: (xs :: Stream Nat) -> (ys :: Stream Nat) -> Bisim xs ys
  corec proof bogus xs ys = bogus xs ys

  main :: Int
  main = 0
"#
        ),
        "guarded",
    );
}

#[test]
fn reject_recursive_call_in_head_observation() {
    expect_check_err(
        "recursive-call-in-head",
        &format!(
            r#"
module Main where
{STREAM_PRELUDE}

  corec proof bogus :: (xs :: Stream Nat) -> (ys :: Stream Nat) -> Bisim xs ys
  corec proof bogus xs ys = Bisim {{
    head = (bogus xs ys).head,
    tail = delay (\() -> bogus (force xs.tail) (force ys.tail))
  }}

  main :: Int
  main = 0
"#
        ),
        "guarded",
    );
}

#[test]
fn reject_guard_consuming_eliminator_trap() {
    // Classic Coq/Agda unsoundness trap: applying `force (...).tail` around a
    // coinductive call destroys the guard and would otherwise prove `Eq 1 2`.
    expect_check_err(
        "guard-consuming-elim",
        &format!(
            r#"
module Main where
{STREAM_PRELUDE}

  corec alt01 :: Stream Nat
  corec alt01 = Stream {{ head = 0, tail = delay (\() -> Stream {{ head = 1, tail = delay (\() -> alt01) }}) }}

  corec alt02 :: Stream Nat
  corec alt02 = Stream {{ head = 0, tail = delay (\() -> Stream {{ head = 2, tail = delay (\() -> alt02) }}) }}

  corec proof bogus :: Bisim alt01 alt02
  corec proof bogus = Bisim {{
    head = refl,
    tail = delay (\() -> force bogus.tail)
  }}

  main :: Int
  main = 0
"#
        ),
        "guarded",
    );
}

#[test]
fn reject_recursive_call_passed_to_user_helper() {
    expect_check_err(
        "recursive-call-under-helper",
        &format!(
            r#"
module Main where
{STREAM_PRELUDE}

  proof id-bisim :: (xs :: Stream Nat) -> (ys :: Stream Nat) -> Bisim xs ys -> Bisim xs ys
  proof id-bisim xs ys h = h

  corec proof bogus :: (xs :: Stream Nat) -> (ys :: Stream Nat) -> Bisim xs ys
  corec proof bogus xs ys = Bisim {{
    head = refl,
    tail = delay (\() -> id-bisim (force xs.tail) (force ys.tail) (bogus (force xs.tail) (force ys.tail)))
  }}

  main :: Int
  main = 0
"#
        ),
        "guarded",
    );
}

#[test]
fn reject_missing_delay_on_later_observation() {
    expect_check_err(
        "missing-delay",
        &format!(
            r#"
module Main where
{STREAM_PRELUDE}

  corec proof bogus :: (xs :: Stream Nat) -> Bisim xs xs
  corec proof bogus xs = Bisim {{
    head = refl,
    tail = bogus (force xs.tail)
  }}

  main :: Int
  main = 0
"#
        ),
        "delay",
    );
}

#[test]
fn reject_disproved_head_observation() {
    expect_check_err(
        "disproved-head",
        &format!(
            r#"
module Main where
{STREAM_PRELUDE}

  corec proof bogus :: Bisim (from 0) (from 1)
  corec proof bogus = Bisim {{
    head = refl,
    tail = delay (\() -> bogus)
  }}

  main :: Int
  main = 0
"#
        ),
        "",
    );
}

#[test]
fn reject_refl_for_bisim_and_bisim_for_eq() {
    expect_check_err(
        "refl-at-bisim",
        &format!(
            r#"
module Main where
{STREAM_PRELUDE}

  proof bad-refl :: (xs :: Stream Nat) -> Bisim xs xs
  proof bad-refl xs = refl

  main :: Int
  main = 0
"#
        ),
        "bisim-refl",
    );

    expect_check_err(
        "bisim-as-eq",
        &format!(
            r#"
module Main where
{STREAM_PRELUDE}

  proof bad-coerce :: (xs :: Stream Nat) -> (ys :: Stream Nat) -> Bisim xs ys -> Eq xs ys
  proof bad-coerce xs ys h = h

  main :: Int
  main = 0
"#
        ),
        "",
    );
}

#[test]
fn reject_bisim_on_non_codata_carrier() {
    expect_check_err(
        "bisim-non-codata",
        r#"
module Main where
  proof bad :: Bisim 1 1
  proof bad = bisim-refl

  main :: Int
  main = 0
"#,
        "codata",
    );
}

#[test]
fn reject_corec_proof_concluding_with_eq() {
    expect_check_err(
        "corec-proof-eq",
        r#"
module Main where
  corec proof bad :: (x :: Nat) -> Eq x x
  corec proof bad x = refl

  main :: Int
  main = 0
"#,
        "Bisim",
    );
}

#[test]
fn reject_mixed_corec_proof_and_inductive_proof_cycle() {
    expect_check_err(
        "mixed-cycle",
        &format!(
            r#"
module Main where
{STREAM_PRELUDE}

  corec proof a :: (xs :: Stream Nat) -> Bisim xs xs
  corec proof a xs = Bisim {{
    head = refl,
    tail = delay (\() -> b (force xs.tail))
  }}

  proof b :: (xs :: Stream Nat) -> Bisim xs xs
  proof b xs = a xs

  main :: Int
  main = 0
"#
        ),
        "",
    );
}

#[test]
fn reject_thunk_tail_as_coinductive_guard() {
    expect_check_err(
        "thunk-tail-not-guarded",
        r#"
module Main where
  codata PStream (a :: Type) where
    phead :: a
    ptail :: Thunk {Diverge} (PStream a)

  corec proof bad :: (xs :: PStream Nat) -> Bisim xs xs
  corec proof bad xs = Bisim {
    phead = refl,
    ptail = delay (\() -> bad (force xs.ptail))
  }

  main :: Int
  main = 0
"#,
        "",
    );
}

#[test]
fn reject_missing_observation_in_bisim_intro() {
    expect_check_err(
        "missing-obs",
        &format!(
            r#"
module Main where
{STREAM_PRELUDE}

  proof bad :: (xs :: Stream Nat) -> Bisim xs xs
  proof bad xs = Bisim {{ head = refl }}

  main :: Int
  main = 0
"#
        ),
        "tail",
    );
}
