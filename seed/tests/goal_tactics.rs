//! Experimental goal-directed elaboration must preserve ordinary evidence rules.
mod common;

use common::source_frontend::check_sources;

fn checks(body: &str) {
    let src = format!("module Main where\n{body}\n  main :: Int\n  main = 0\n");
    if let Err(e) = check_sources(&src, "<tactic-test>") {
        panic!("expected acceptance: {e}");
    }
}

fn refusal(body: &str) -> String {
    let src = format!("module Main where\n{body}\n  main :: Int\n  main = 0\n");
    match check_sources(&src, "<tactic-test>") {
        Ok(_) => panic!("expected rejection"),
        Err(e) => e.to_string(),
    }
}

fn refuses(body: &str, needle: &str) {
    let err = refusal(body);
    assert!(err.contains(needle), "expected {needle:?}, got {err}");
}

#[test]
fn actual_expected_goals_and_multiple_facts_drive_search() {
    checks(r#"
  safe :: (i :: Nat) -> Nat -> (n :: Nat) -> Option (Fin n)
  safe i j n = if i <= j then
    if j + 1 <= n then Some (Fin i (Proof.search "assumption linear")) else None
    else None
  direct :: (i :: Nat) -> (n :: Nat) -> Option (Fin n)
  direct i n = case decide (i < n) of
    Yes bound -> Some (Fin i (Proof.search "assumption"))
    No _ -> None
"#);
}

#[test]
fn native_macro_contracts_preserve_goals_scope_and_checked_evidence() {
    let macros = r#"
  macro helper :: forall a. Syntax -> Code a
  macro helper source = Syntax.capture source
  macro attempt :: forall a. Code a
  macro attempt = helper!(Proof.search "assumption linear")
  macro relay :: forall a. Syntax -> Code a
  macro relay source = Syntax.capture source
"#;
    checks(&format!(r#"{macros}
  safe :: (i :: Nat) -> (n :: Nat) -> Option (Fin n)
  safe i n = case decide (i < n) of
    Yes bound -> let saved = i in let i = n in Some (Fin saved (relay!(attempt!())))
    No _ -> None
"#));
    refuses(&format!(r#"{macros}
  unsafe :: (i :: Nat) -> (n :: Nat) -> Fin n
  unsafe i n = Fin i (relay!(attempt!()))
"#), "could not prove");
    refuses(&format!(r#"{macros}
  unsafe :: (i :: Nat) -> (n :: Nat) -> Option (Fin n)
  unsafe i n = case decide (i < n) of
    Yes bound -> let i = n in Some (Fin i (relay!(attempt!())))
    No _ -> None
"#), "could not prove");
    refuses(&format!(r#"{macros}
  unsafe :: forall region. Mut region Nat -> Option (Fin 5)
  unsafe m = case decide (copyOut m < 5) of
    Yes bound -> let unit = refSet m 9 in Some (Fin (copyOut m) (relay!(attempt!())))
    No _ -> None
"#), "stale evidence");
    refuses(r#"
  macro helper :: forall a. Syntax -> Code a
  macro helper source = Syntax.capture source
  macro dishonest :: Code Int
  macro dishonest = helper!(Proof.search "assumption")
  unsafe :: (i :: Nat) -> (n :: Nat) -> Option (Fin n)
  unsafe i n = case decide (i < n) of
    Yes bound -> Some (Fin i (dishonest!()))
    No _ -> None
"#, "needs an expected proposition");
}

#[test]
fn native_tactic_diagnostics_keep_the_goal_insertion_site() {
    let source = r#"module Library where
  export attempt
  macro helper :: forall a. Syntax -> Code a
  macro helper source = Syntax.capture source
  macro attempt :: forall a. Code a
  macro attempt = helper!(Proof.search "linear")
module Main where
  import stage Library
  unsafe :: (i :: Nat) -> (n :: Nat) -> Fin n
  unsafe i n = Fin i (attempt!())
  main :: Int
  main = 0
"#;
    let error = cinch::driver::check_sources(source, "native-tactic-diagnostic.cinch")
        .err().expect("a missing fact cannot be supplied by the macro's definition scope");
    assert!(error.message.contains("could not prove `i < n`"), "{error}");
    let line = source.lines().position(|line| line.contains("unsafe i n =")).unwrap();
    let column = source.lines().nth(line).unwrap().find("attempt!").unwrap();
    let span = error.span.expect("the requested goal has a source site");
    assert_eq!((span.line() as usize, span.col() as usize), (line + 1, column + 1), "{error}");
}

#[test]
fn a_failed_assumption_does_not_solve_an_arithmetic_goal() {
    refuses(r#"
  safe :: (i :: Nat) -> (n :: Nat) -> Option (Fin n)
  safe i n = if i + 1 <= n then Some (Fin i (Proof.search "assumption")) else None
"#, "could not prove");
}

#[test]
fn missing_and_false_goals_are_refused() {
    refuses(r#"
  unsafe :: (i :: Nat) -> (n :: Nat) -> Fin n
  unsafe i n = Fin i (Proof.search "linear")
"#, "could not prove");
    refuses(r#"
  unsafe :: Fin 5
  unsafe = Fin 5 (Proof.search "linear")
"#, "obligation disproved");
}

#[test]
fn rebound_indices_cannot_reuse_old_facts() {
    refuses(r#"
  unsafe :: Nat -> (n :: Nat) -> Option (Fin n)
  unsafe i n = case decide (i < n) of
    Yes bound -> let i = n in Some (Fin i (Proof.search "assumption linear"))
    No _ -> None
"#, "could not prove");
}

#[test]
fn assumption_matches_free_local_indices_without_alpha_renaming() {
    for fact in ["n < i", "j < n"] {
        refuses(&format!(r#"
  unsafe :: (i :: Nat) -> Nat -> (n :: Nat) -> Option (Fin n)
  unsafe i j n = case decide ({fact}) of
    Yes bound -> Some (Fin i (Proof.search "assumption"))
    No _ -> None
"#), "could not prove");
    }
}

#[test]
fn tactics_preserve_bootstrap_value_identity_across_aliases_and_shadowing() {
    for (fact, plan) in [("i < n", "assumption"), ("i + 1 <= n", "linear")] {
        checks(&format!(r#"
  safe :: (i :: Nat) -> (n :: Nat) -> Option (Fin n)
  safe i n = case decide ({fact}) of
    Yes bound -> let saved = i in let i = n in Some (Fin saved (Proof.search "{plan}"))
    No _ -> None
"#));
    }
}

#[test]
fn arithmetic_tactics_keep_opaque_measure_goals_in_the_facts_scope() {
    for (fact, plan) in [("i < string-length name", "assumption"),
                         ("i + 1 <= string-length name", "linear")] {
        checks(&format!(r#"
  safe :: (name :: String) -> (i :: Nat) -> Option (Fin (string-length name))
  safe name i = if {fact} then Some (Fin i (Proof.search "{plan}")) else None
"#));
    }
    refuses(r#"
  outside :: (name :: String) -> (other :: String) -> (i :: Nat) -> Option (Fin (string-length name))
  outside name other i = if i < string-length other then Some (Fin i (Proof.search "assumption")) else None
"#, "could not prove");
}

#[test]
fn both_strategies_record_mutable_evidence_dependencies() {
    for (fact, plan) in [("copyOut m < 5", "assumption"), ("copyOut m + 1 <= 5", "linear")] {
        let body = format!(r#"
  unsafe :: forall region. Mut region Nat -> Option (Fin 5)
  unsafe m = case decide ({fact}) of
    Yes bound -> let u = refSet m 9 in Some (Fin (copyOut m) (Proof.search "{plan}"))
    No _ -> None
"#);
        refuses(&body, "stale evidence");
    }
}

#[test]
fn plans_are_literal_validated_and_limited_before_execution() {
    for plan in ["", "assumption bogus", "linear linear linear linear linear linear linear linear linear"] {
        refuses(&format!(r#"
  safe :: (i :: Nat) -> (n :: Nat) -> Option (Fin n)
  safe i n = case decide (i < n) of
    Yes bound -> Some (Fin i (Proof.search "{plan}"))
    No _ -> None
"#), "tactic plan needs");
    }
    refuses(r#"
  unsafe :: String -> Fin 5
  unsafe plan = Fin 2 (Proof.search plan)
"#, "one literal tactic plan");
}

#[test]
fn the_elaboration_hook_cannot_escape_into_runtime_or_inference() {
    refuses(r#"
  unsafe :: Unit
  unsafe = Proof.search "linear"
"#, "needs an expected proposition");
    refuses(r#"
  unsafe :: Unit
  unsafe = let attempt = Proof.search in ()
"#, "needs an expected proposition");
}

#[test]
fn arithmetic_certificate_checker_refuses_changed_goal_facts_and_empty_certificate() {
    use cinch::types::{check_linear_proof, linear_entails, DiffCert, ITerm, IdxCmp, IntSort, PTerm, Sorts};
    let i = ITerm::Var("i".into());
    let n = ITerm::Var("n".into());
    let goal = PTerm::Cmp(IdxCmp::Lt, Box::new(i.clone()), Box::new(n.clone()));
    let hyps = vec![goal.clone()];
    let sorts = Sorts { vars: vec![("i".into(), IntSort::Nat), ("n".into(), IntSort::Nat)], fns: vec![], values: vec![] };
    let proof = linear_entails(&hyps, &goal, &sorts).expect("a checked certificate").remove(0);
    assert!(check_linear_proof(&hyps, &proof, &sorts));
    assert!(!check_linear_proof(&[], &proof, &sorts));
    let mut changed = proof.clone();
    changed.goal = PTerm::Cmp(IdxCmp::Lt, Box::new(n), Box::new(i));
    assert!(!check_linear_proof(&hyps, &changed, &sorts));
    changed = proof;
    changed.cert = DiffCert::Cycle(vec![]);
    assert!(!check_linear_proof(&hyps, &changed, &sorts));
}

#[test]
fn expanded_tactics_refl_decide_omega_simp_grind_and_proof_combinators() {
    checks(r#"
  proof tls-max-bound :: 16384 + 22 <= 16645
  proof tls-max-bound = Proof.search "decide"

  proof arith-refl :: Eq (2 + 3) 5
  proof arith-refl = Proof.search "refl"

  proof record-frame-bound :: (n :: Nat) -> (h :: n <= 16384) -> n + 22 <= 16406
  proof record-frame-bound n h = Proof.search "omega"

  proof eq-sym-trans :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> (hab :: Eq a b) -> (hbc :: Eq b c) -> Eq c a
  proof eq-sym-trans a b c hab hbc = sym (trans hab hbc)

  proof eq-transport :: (a :: Nat) -> (b :: Nat) -> (hab :: Eq a b) -> (ha :: a < 10) -> b < 10
  proof eq-transport a b hab ha = subst hab ha

  proof prop-conj-disj :: forall (p :: Prop) (q :: Prop). (hp :: p) -> (hq :: q) -> (p && q) && (p || q)
  proof prop-conj-disj hp hq = and-intro (and-intro hp hq) (or-left hp)

  proof prop-proj :: forall (p :: Prop) (q :: Prop). (h :: p && q) -> q && p
  proof prop-proj h = and-intro (and-right h) (and-left h)

  proof prop-ex-falso :: forall (p :: Prop) (q :: Prop). (hp :: p) -> (hnp :: Not p) -> q
  proof prop-ex-falso hp hnp = contradict hp hnp

  proof prop-absurd :: forall (q :: Prop). (hf :: False) -> q
  proof prop-absurd hf = absurd hf

  simp-user :: (a :: Nat) -> (b :: Nat) -> (n :: Nat) -> Option (Fin n)
  simp-user a b n = case decide (a == b) of
    Yes eq -> case decide (b < n) of
      Yes lt -> Some (Fin a (Proof.search "simp"))
      No _ -> None
    No _ -> None

  grind-user :: (i :: Nat) -> (j :: Nat) -> (n :: Nat) -> Option (Fin n)
  grind-user i j n = if i == j && j + 1 <= n then Some (Fin i (Proof.search "grind")) else None
"#);
    // Soundness: stale mutable facts are rejected by omega, simp, and grind too.
    for plan in ["omega", "simp", "grind"] {
        refuses(&format!(r#"
  unsafe :: forall region. Mut region Nat -> Option (Fin 5)
  unsafe m = case decide (copyOut m < 5) of
    Yes bound -> let u = refSet m 9 in Some (Fin (copyOut m) (Proof.search "{plan}"))
    No _ -> None
"#), "stale evidence");
    }
    // Soundness: `decide` refuses non-ground goals even when a hypothesis is in scope.
    refuses(r#"
  unsafe :: (i :: Nat) -> (n :: Nat) -> Option (Fin n)
  unsafe i n = case decide (i < n) of
    Yes bound -> Some (Fin i (Proof.search "decide"))
    No _ -> None
"#, "could not prove");
}

#[test]
fn native_sizeof_offsetof_and_function_unfolding_lrat_rewrite() {
    // Runs on both the Rust seed and the Stage 3 self-hosted compiler:
    // verifies native `SizeOf`, `AlignOf`, `OffsetOf` layout reduction and
    // function-unfolding LRAT `rewrite ... justify verify` (plus negative checks).
    checks(r#"
  import Data.Machine

  #[repr(C)]
  record WireHdr where
    magic :: U16
    flags :: U8
    len :: U32
    seq :: U64

  proof wire-hdr-abi ::
    SizeOf U8 == 1
    && SizeOf U32 == 4
    && SizeOf U64 == 8
    && SizeOf (FixedArray 16 U8) == 16
    && SizeOf WireHdr == 16
    && AlignOf WireHdr == 8
    && OffsetOf WireHdr magic == 0
    && OffsetOf WireHdr flags == 2
    && OffsetOf WireHdr len == 4
    && OffsetOf WireHdr seq == 8
  proof wire-hdr-abi = Proof.search "decide"

  align32 :: U32 -> U32
  align32 n = bit-and-u32 (wrapping-add-u32 n 31) 4294967264

  rewrite align32-idempotent forall (x :: U32). where
    match align32 (align32 x)
    replace align32 x
    justify verify

  rewrite align32-low-bits-zero forall (x :: U32). where
    match bit-and-u32 (align32 x) 31
    replace 0
    justify verify
"#);

    // Negative: wrong SizeOf must be statically rejected.
    refuses(r#"
  #[repr(C)]
  record WireHdr where
    magic :: U16
    seq :: U64

  proof bad-size :: SizeOf WireHdr == 10
  proof bad-size = Proof.search "decide"
"#, "");

    // Negative: mutated implementation violating LRAT rewrite must be disproved.
    refuses(r#"
  import Data.Machine

  broken-align32 :: U32 -> U32
  broken-align32 n = bit-and-u32 (wrapping-add-u32 n 31) 4294967265

  rewrite broken-align32-low-bits-zero forall (x :: U32). where
    match bit-and-u32 (broken-align32 x) 31
    replace 0
    justify verify
"#, "");
}

#[test]
fn by_tactic_syntax_and_pluggable_macro_tactics() {
    // Runs on both the Rust seed and Stage 3 self-hosted compiler:
    // 1. Built-in tactics without strings: `by refl`, `by decide`, `by assumption`,
    //    `by linear`, `by omega`, `by simp`, `by grind`, `by a <|> b`, `by { a; b }`.
    // 2. Pluggable user/library tactics via pure `macro`s: zero-arg `by my-bound`,
    //    parameterized `by sym-trans hab hbc`, and mixed fallback `by only-refl <|> omega`
    //    and `by { only-refl; assumption; linear }` — all checked by the same small kernel.
    // 3. Ordinary identifiers named `by` remain valid in patterns, args, and operators.
    checks(r#"
  macro tactic :: forall a. Syntax -> Code a
  macro tactic source = Syntax.capture source

  macro my-bound :: forall a. Code a
  macro my-bound = tactic!(by assumption <|> omega)

  macro only-refl :: forall a. Code a
  macro only-refl = tactic!(by refl)

  macro exact :: forall a. Syntax -> Code a
  macro exact witness = Syntax.capture witness

  proof ground-bound :: 16384 + 22 <= 16645
  proof ground-bound = by decide

  proof arith-refl :: Eq (2 + 3) 5
  proof arith-refl = by refl

  proof frame-bound :: (n :: Nat) -> (h :: n <= 16384) -> n + 22 <= 16406
  proof frame-bound n h = by omega

  proof eq-chain :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> (hab :: Eq a b) -> (hbc :: Eq b c) -> Eq c a
  proof eq-chain a b c hab hbc = by exact (sym (trans hab hbc))

  proof pluggable-fallback :: (n :: Nat) -> (h :: n <= 100) -> n + 1 <= 101
  proof pluggable-fallback n h = by only-refl <|> omega

  safe-alt :: (i :: Nat) -> (j :: Nat) -> (n :: Nat) -> Option (Fin n)
  safe-alt i j n = if i <= j then
    if j + 1 <= n then Some (Fin i (by assumption <|> linear)) else None
    else None

  safe-block :: (i :: Nat) -> (j :: Nat) -> (n :: Nat) -> Option (Fin n)
  safe-block i j n = if i <= j then
    if j + 1 <= n then Some (Fin i (by { only-refl; assumption; linear })) else None
    else None

  safe-pluggable :: (i :: Nat) -> (j :: Nat) -> (n :: Nat) -> Option (Fin n)
  safe-pluggable i j n = if i <= j then
    if j + 1 <= n then Some (Fin i (by my-bound)) else None
    else None

  -- Contextual `by`: ordinary variable named `by` still works everywhere.
  scale-by :: Int -> Int -> Int
  scale-by by x = if by == 0 then 0 else by * x

  pass-by :: Int -> Int
  pass-by by = scale-by by by
"#);

    // Soundness 1: pluggable tactic returning non-Prop `Code Int` is still rejected by kernel.
    refuses(r#"
  macro tactic :: forall a. Syntax -> Code a
  macro tactic source = Syntax.capture source

  macro dishonest :: Code Int
  macro dishonest = tactic!(by assumption)

  unsafe :: (i :: Nat) -> (n :: Nat) -> Option (Fin n)
  unsafe i n = case decide (i < n) of
    Yes bound -> Some (Fin i (by dishonest))
    No _ -> None
"#, "needs an expected proposition");

    // Soundness 2: pluggable tactic cannot bypass stale mutable evidence invalidation.
    refuses(r#"
  macro tactic :: forall a. Syntax -> Code a
  macro tactic source = Syntax.capture source

  macro my-bound :: forall a. Code a
  macro my-bound = tactic!(by assumption <|> omega)

  unsafe :: forall region. Mut region Nat -> Option (Fin 5)
  unsafe m = case decide (copyOut m < 5) of
    Yes bound -> let u = refSet m 9 in Some (Fin (copyOut m) (by my-bound))
    No _ -> None
"#, "stale evidence");

    // Soundness 3: `by decide` refuses non-ground goals even with a hypothesis in scope.
    refuses(r#"
  unsafe :: (i :: Nat) -> (n :: Nat) -> Option (Fin n)
  unsafe i n = case decide (i < n) of
    Yes bound -> Some (Fin i (by decide))
    No _ -> None
"#, "could not prove");

    // Soundness 4: `by` cannot escape into runtime value inference.
    refuses(r#"
  bad :: Int
  bad = by decide
"#, "needs an expected proposition");
}

#[test]
fn bv_decide_proves_and_refutes_functions_records_and_bounded_loops() {
    // Runs on both the Rust seed and Stage 3 self-hosted compiler:
    // 1. Pure scalar function unfolding (`by bv_decide` proves over all 2^32 inputs via LRAT KernelCert).
    // 2. POD record construction & field-projection roundtrip (`by bv_decide` over all 2^64+ inputs).
    // 3. Bounded fixed-iteration recursive loop unrolling (`by bv_decide` folds constant loop guards).
    // 4. Hypothesis-guarded state-transition invariant (`(h :: ...) -> ... = by bv_decide`).
    // 5. Negative tamper tests: mutating any function body or guard is disproved with a counterexample.
    checks(r#"
  import Data.Machine

  align32 :: U32 -> U32
  align32 n = bit-and-u32 (wrapping-add-u32 n 31) 4294967264

  proof align32-idempotent-bv :: (x :: U32) -> Eq (align32 (align32 x)) (align32 x)
  proof align32-idempotent-bv x = by bv_decide

  proof align32-low-bits-bv :: (x :: U32) -> Eq (bit-and-u32 (align32 x) 31) 0
  proof align32-low-bits-bv x = by bv_decide

  #[repr(C, value)]
  record SplitU64 where
    split-lo :: U32
    split-hi :: U32

  split-u64 :: U64 -> SplitU64
  split-u64 x = SplitU64 (wrapping-u64-to-u32 x) (wrapping-u64-to-u32 (wrapping-shr-u64 x 32))

  join-u64 :: SplitU64 -> U64
  join-u64 s = bit-or-u64 (u32-to-u64 s.split-lo) (wrapping-shl-u64 (u32-to-u64 s.split-hi) 32)

  proof split-join-roundtrip :: (x :: U64) -> Eq (join-u64 (split-u64 x)) x
  proof split-join-roundtrip x = by bv_decide

  xor-rounds :: U32 -> U32 -> U32 -> U32
  xor-rounds rem k acc =
    if eq-u32 rem 0 then acc
    else xor-rounds (wrapping-sub-u32 rem 1) k (bit-xor-u32 acc k)

  proof xor-four-rounds-cancel :: (k :: U32) -> (x :: U32) -> Eq (xor-rounds 4 k x) x
  proof xor-four-rounds-cancel k x = by bv_decide

  step-seq :: U8 -> U64 -> U64
  step-seq phase seq =
    if eq-u8 phase 2 then
      if lt-u64 seq 18446744073709551615 then wrapping-add-u64 seq 1 else seq
    else seq

  proof step-seq-monotone ::
    (phase :: U8) -> (seq :: U64) ->
    (h1 :: Eq phase 2) ->
    (h2 :: Eq (lt-u64 seq 18446744073709551615) True) ->
    Eq (gt-u64 (step-seq phase seq) seq) True
  proof step-seq-monotone phase seq h1 h2 = by bv_decide

  proof step-seq-no-wrap-at-max ::
    (phase :: U8) ->
    Eq (step-seq phase 18446744073709551615) 18446744073709551615
  proof step-seq-no-wrap-at-max phase = by bv_decide
"#);

    // Negative 1: mutated alignment mask must be disproved by `bv_decide`.
    refuses(r#"
  import Data.Machine

  broken-align32 :: U32 -> U32
  broken-align32 n = bit-and-u32 (wrapping-add-u32 n 31) 4294967265

  proof broken-low-bits :: (x :: U32) -> Eq (bit-and-u32 (broken-align32 x) 31) 0
  proof broken-low-bits x = by bv_decide
"#, "disproved");

    // Negative 2: mutated record roundtrip (wrong shift 31 instead of 32) must be disproved.
    refuses(r#"
  import Data.Machine

  #[repr(C, value)]
  record SplitU64 where
    split-lo :: U32
    split-hi :: U32

  split-u64 :: U64 -> SplitU64
  split-u64 x = SplitU64 (wrapping-u64-to-u32 x) (wrapping-u64-to-u32 (wrapping-shr-u64 x 31))

  join-u64 :: SplitU64 -> U64
  join-u64 s = bit-or-u64 (u32-to-u64 s.split-lo) (wrapping-shl-u64 (u32-to-u64 s.split-hi) 32)

  proof broken-split-join :: (x :: U64) -> Eq (join-u64 (split-u64 x)) x
  proof broken-split-join x = by bv_decide
"#, "disproved");

    // Negative 3: odd number of XOR rounds does NOT cancel (`k = 1` counterexample).
    refuses(r#"
  import Data.Machine

  xor-rounds :: U32 -> U32 -> U32 -> U32
  xor-rounds rem k acc =
    if eq-u32 rem 0 then acc
    else xor-rounds (wrapping-sub-u32 rem 1) k (bit-xor-u32 acc k)

  proof broken-xor-three-rounds :: (k :: U32) -> (x :: U32) -> Eq (xor-rounds 3 k x) x
  proof broken-xor-three-rounds k x = by bv_decide
"#, "disproved");
}

#[test]
fn pattern_guards_carry_proofs_like_if_statements() {
    // Positive: every guard form (`case` and multi-equation, positive branch
    // and negated fallthrough, compound `&&`/`||`, variable/scrutinee/renamed/
    // swapped binders, constructor/tuple patterns, chained guards, and
    // dependent `nat-rem`) carries flow-sensitive proofs just like `if`.
    checks(r#"
  import Data.Bool
  import Data.Machine
  import Data.Nat (nat-rem)
  import Data.Option (Option, None, Some)

  case-con-guard :: Nat -> Option Nat -> Nat
  case-con-guard a opt = case opt of
    Some n | n > 0 -> a / n
    _ -> 0

  case-and-natrem :: Nat -> Nat -> Option (U64, U64) -> Nat
  case-and-natrem raw-k w opt = case opt of
    Some (lo, hi) | eq-u64 hi 0 && lt-u64 lo 256 && w > 0 -> nat-rem raw-k w
    _ -> 0

  case-wild-fallthrough :: Nat -> Nat -> Nat
  case-wild-fallthrough a w = case w of
    _ | w == 0 -> 0
    _ -> a / w

  case-var-same-fallthrough :: Nat -> Nat -> Nat
  case-var-same-fallthrough a w = case w of
    x | x == 0 -> 0
    x -> a / x

  case-var-scrut-fallthrough :: Nat -> Nat -> Nat
  case-var-scrut-fallthrough a w = case w of
    x | x == 0 -> 0
    _ -> a / w

  case-or-fallthrough :: Bool -> Nat -> Nat -> Nat
  case-or-fallthrough flag a w = case w of
    _ | flag || w == 0 -> 0
    _ -> a / w

  case-con-fallthrough :: Nat -> Option Nat -> Nat
  case-con-fallthrough a opt = case opt of
    Some x | x == 0 -> 0
    Some x -> a / x
    None -> 0

  case-con-tuple-fallthrough :: Option (Nat, Nat) -> Nat
  case-con-tuple-fallthrough opt = case opt of
    Some (a, b) | a >= b -> a - b
    Some (a, b) -> b - a
    None -> 0

  case-chained-guards :: Nat -> Nat
  case-chained-guards n = case n of
    x | x == 0 -> 0
    x | x < 10 -> 10 - x
    x -> x - 10

  eq-same-fallthrough :: Nat -> Nat -> Nat
  eq-same-fallthrough a b | b == 0 = 0
  eq-same-fallthrough a b = a / b

  eq-renamed-fallthrough :: Nat -> Nat -> Nat
  eq-renamed-fallthrough a x | x == 0 = 0
  eq-renamed-fallthrough a y = a / y

  eq-swapped-fallthrough :: Nat -> Nat -> Nat
  eq-swapped-fallthrough x y | x >= y = x - y
  eq-swapped-fallthrough y x = x - y

  eq-con-fallthrough :: Nat -> Option Nat -> Nat
  eq-con-fallthrough a (Some x) | x == 0 = 0
  eq-con-fallthrough a (Some x) = a / x
  eq-con-fallthrough a None = 0

  eq-nat-sub :: Nat -> Nat -> Nat
  eq-nat-sub x y | x >= y = x - y
  eq-nat-sub x y = y - x
"#);

    // Negative 1: insufficient guard (`w >= 0` does not prove `NonZero w`).
    refuses(r#"
  import Data.Nat (nat-rem)
  import Data.Option (Option, None, Some)

  bad-guard :: Nat -> Nat -> Option Nat -> Nat
  bad-guard raw-k w opt = case opt of
    Some _ | w >= 0 -> nat-rem raw-k w
    _ -> 0
"#, "NonZero");

    // Negative 2: guard on a refutable constructor (`Some _ | w == 0`) must NOT
    // leak `w /= 0` into `None -> ...`, because the `Some` pattern itself failed.
    refuses(r#"
  import Data.Option (Option, None, Some)

  bad-constructor-leak :: Nat -> Nat -> Option Nat -> Nat
  bad-constructor-leak a w opt = case opt of
    Some _ | w == 0 -> 0
    None -> a / w
    Some _ -> 0
"#, "NonZero");
}

#[test]
fn composable_simp_and_rewrite_tactics() {
    // Positive: `by simp [...]`, `by rewrite [...]`, `by rw [...]`, `<-` reverse
    // orientation, and `in <tactic>` chaining across quantified `proof` lemmas
    // and scoped equality hypotheses.
    checks(r#"
  import Data.Machine

  rot8 :: U32 -> U32
  rot8 x = bit-or-u32 (wrapping-shl-u32 x 8) (wrapping-shr-u32 x 24)

  rot16 :: U32 -> U32
  rot16 x = bit-or-u32 (wrapping-shl-u32 x 16) (wrapping-shr-u32 x 16)

  proof rot8-sq :: (x :: U32) -> Eq (rot8 (rot8 x)) (rot16 x)
  proof rot8-sq x = by bv_decide

  proof rot16-inv :: (x :: U32) -> Eq (rot16 (rot16 x)) x
  proof rot16-inv x = by bv_decide

  -- Composed order-4 proof via `by simp [rot8-sq, rot16-inv]` (zero SAT calls!).
  proof rot8-order-four :: (x :: U32) -> Eq (rot8 (rot8 (rot8 (rot8 x)))) x
  proof rot8-order-four x = by simp [rot8-sq, rot16-inv]

  -- `by rewrite [...] |> bv_decide` chains a lemma rewrite into SAT/LRAT.
  proof rot8-twice-xor :: (x :: U32) -> Eq (bit-xor-u32 (rot8 (rot8 x)) (rot16 x)) 0
  proof rot8-twice-xor x = by rewrite [rot8-sq] |> bv_decide

  -- `by rewrite [h1, <- h2]` with scoped hypotheses and reverse `<-` orientation.
  proof hyp-chain :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> (h1 :: Eq a b) -> (h2 :: Eq c b) -> Eq a c
  proof hyp-chain a b c h1 h2 = by rewrite [h1, <- h2]

  -- `by rw [h] |> refl` alias + chaining.
  proof rw-alias :: (a :: Nat) -> (b :: Nat) -> (h :: Eq a b) -> Eq (a + 1) (b + 1)
  proof rw-alias a b h = by rw [h] |> refl

  -- Explicit applied lemma inside `by rewrite [...]`.
  proof applied-lemma :: (x :: U32) -> Eq (rot8 (rot8 x)) (rot16 x)
  proof applied-lemma x = by rewrite [rot8-sq x]
"#);

    // Negative 1: citing a computational non-proof function MUST be rejected.
    refusal(r#"
  import Data.Machine

  id-u32 :: U32 -> U32
  id-u32 x = x

  proof bad-cite-fn :: (x :: U32) -> Eq (id-u32 x) x
  proof bad-cite-fn x = by simp [id-u32]
"#);

    // Negative 2: `by rewrite [...]` whose rule does not match the goal MUST fail.
    refuses(r#"
  proof bad-no-match :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> (h :: Eq a b) -> Eq c c
  proof bad-no-match a b c h = by rewrite [h]
"#, "could not match");

    // Negative 3: `by simp [...]` that cannot close the simplified goal MUST fail.
    refusal(r#"
  import Data.Machine

  rot8 :: U32 -> U32
  rot8 x = bit-or-u32 (wrapping-shl-u32 x 8) (wrapping-shr-u32 x 24)

  rot16 :: U32 -> U32
  rot16 x = bit-or-u32 (wrapping-shl-u32 x 16) (wrapping-shr-u32 x 16)

  proof rot8-sq :: (x :: U32) -> Eq (rot8 (rot8 x)) (rot16 x)
  proof rot8-sq x = by bv_decide

  proof bad-unclosed :: (x :: U32) -> Eq (rot8 (rot8 x)) x
  proof bad-unclosed x = by simp [rot8-sq]
"#);
}

#[test]
fn proof_case_guards_are_pure_and_exhaustive() {
    // Positive: pure `case` guards inside a `proof` declaration carry both the
    // positive guard fact and the negated fallthrough fact.
    checks(r#"
  proof nat-trichotomy-bound :: (n :: Nat) -> (n == 0) || (n >= 1)
  proof nat-trichotomy-bound n = case n of
    x | x == 0 -> by omega
    x -> by omega

  proof clamped-step :: (n :: Nat) -> (n < 10) || (n >= 10)
  proof clamped-step n = case n of
    x | x < 10 -> by omega
    _ -> by omega
"#);

    // Negative 1: non-exhaustive guarded `case` inside a `proof` MUST fail.
    refuses(r#"
  proof non-exhaustive-guard :: (n :: Nat) -> (n == 0)
  proof non-exhaustive-guard n = case n of
    x | x == 0 -> by assumption
"#, "non-exhaustive");
}

#[test]
fn structural_induction_checks_unbounded_list_reassembly() {
    checks(r#"
  append :: (xs :: List Bytes) -> (ys :: List Bytes) -> List Bytes
  append xs ys = case xs of
    Nil -> ys
    Cons x rest -> Cons x (append rest ys)

  proof append-right :: (xs :: List Bytes) -> Eq (append xs Nil) xs
  proof append-right xs = case xs of
    Nil -> refl
    Cons x rest -> by simp [append-right rest]

  proof append-right-guarded :: (xs :: List Bytes) -> Eq (append xs Nil) xs
  proof append-right-guarded xs = case xs of
    Nil -> refl
    Cons x rest | bytes-len x == 0 -> by simp [append-right-guarded rest]
    Cons x rest -> by simp [append-right-guarded rest]

  proof append-assoc :: (xs :: List Bytes) -> (ys :: List Bytes) -> (zs :: List Bytes) ->
    Eq (append (append xs ys) zs) (append xs (append ys zs))
  proof append-assoc xs ys zs = case xs of
    Nil -> refl
    Cons x rest -> by rewrite [append-assoc rest ys zs]

  -- Both constructors are checked for arbitrary Bytes values; no SAT
  -- bound, literal fragment, or assumed associativity enters the proof.
  proof reassemble-chunks :: (xs :: List Bytes) -> (ys :: List Bytes) -> (zs :: List Bytes) ->
    Eq (append (append xs ys) zs) (append xs (append ys zs))
  proof reassemble-chunks xs ys zs = append-assoc xs ys zs
"#);
}

#[test]
fn structural_induction_refuses_every_erased_recursion_escape() {
    for body in [
        "  proof loop :: (xs :: List Bytes) -> Eq xs xs\n  proof loop xs = loop xs\n",
        "  proof loop :: (xs :: List Bytes) -> Eq xs xs\n  proof loop xs = by simp [loop]\n",
        "  proof loop :: (xs :: List Bytes) -> Eq xs xs\n  proof loop xs = by simp [loop xs]\n",
        "  proof loop :: (xs :: List Bytes) -> (n :: Nat) -> (m :: Nat) -> Eq (n + m) (m + n)\n  proof loop xs n m = by rewrite [loop xs n m]\n",
        "  proof loop :: (xs :: List Bytes) -> Eq xs xs\n  proof loop xs = sym (loop xs)\n",
        "  proof loop :: (xs :: List Bytes) -> Eq xs xs\n  proof loop xs = let same = xs in loop same\n",
        // A subterm of ANOTHER parameter is not a decrease in its own
        // position: this loops forever once the second argument is rest.
        "  proof loop :: (xs :: List Bytes) -> (ys :: List Bytes) -> Eq xs xs\n  proof loop xs ys = case xs of\n    Nil -> refl\n    Cons x rest -> loop xs rest\n",
    ] {
        refusal(body);
    }
    refuses(r#"
  proof first :: (xs :: List Bytes) -> Eq xs xs
  proof first xs = by simp [second xs]
  proof second :: (xs :: List Bytes) -> Eq xs xs
  proof second xs = by simp [first xs]
"#, "recursive");
    refuses(r#"
  proof incomplete :: (xs :: List Bytes) -> Eq xs xs
  proof incomplete xs = case xs of
    Cons x rest -> by simp [incomplete rest]
"#, "non-exhaustive");
}

#[test]
fn dependent_bytes_bounds_survive_machine_work_and_writes() {
    checks(r#"
  import Data.Machine
  import Data.Wide (bit-xor-u128)
  copy-row :: using (limit + 16 <= bytes-len input, limit + 16 <= bytes-len out,
    0 <= a, a <= machine-limit, 0 <= b, b <= machine-limit) =>
    (input :: Bytes) -> (out :: Bytes) -> (limit :: Nat) ->
    (machine-limit :: refined (r == limit) I64) -> (a :: I64) -> (b :: I64) -> U128 -> Unit
  copy-row input out limit machine-limit a b mask =
    let scratch = bit-xor-u128 mask mask in
    let first = bytes-store-u128-at out a (bit-xor-u128 (bytes-load-u128-at input a) scratch) in
    bytes-store-u128-at out b (bit-xor-u128 (bytes-load-u128-at input b) mask)
"#);
    refuses(r#"
  import Data.Machine
  bad-row :: using (limit + 15 <= bytes-len input, 0 <= a, a <= machine-limit) =>
    (input :: Bytes) -> (limit :: Nat) ->
    (machine-limit :: refined (r == limit) I64) -> (a :: I64) -> U128
  bad-row input limit machine-limit a = bytes-load-u128-at input a
"#, "obligation");
}

#[test]
fn rewrite_cannot_invent_an_unused_uninhabited_parameter() {
    refusal(r#"
  data Empty where {}
  proof vacuous :: (never :: Empty) -> (x :: Nat) -> (y :: Nat) -> Eq x y
  proof vacuous never x y = case never of {}

  proof invented :: (x :: Nat) -> (y :: Nat) -> Eq x y
  proof invented x y = by simp [vacuous]
"#);
}

#[test]
fn structural_induction_detects_changed_implementation() {
    refuses(r#"
  append :: (xs :: List Bytes) -> (ys :: List Bytes) -> List Bytes
  append xs ys = case xs of
    Nil -> ys
    -- A real implementation mutation: this loses each fragment.
    Cons x rest -> append rest ys

  proof preserves-fragments :: (xs :: List Bytes) -> Eq (append xs Nil) xs
  proof preserves-fragments xs = case xs of
    Nil -> refl
    Cons x rest -> by simp [preserves-fragments rest]
"#, "could not be closed");
}

#[test]
fn dependent_refined_machine_ordering_keeps_exact_value_identity() {
    checks(r#"
  need :: using (0 <= offset, offset <= limit) => (n :: Nat) -> (limit :: refined (value == n) I64) -> (offset :: I64) -> Unit
  need n limit offset = ()
  forward :: using (0 <= offset, offset <= limit) => (n :: Nat) -> (limit :: refined (value == n) I64) -> (offset :: I64) -> Unit
  forward n limit offset = need n limit offset
"#);
    refuses(r#"
  need :: using (0 <= offset, offset <= limit) => (n :: Nat) -> (limit :: refined (value == n) I64) -> (offset :: I64) -> Unit
  need n limit offset = ()
  missing :: using (0 <= offset) => (n :: Nat) -> (limit :: refined (value == n) I64) -> (offset :: I64) -> Unit
  missing n limit offset = need n limit offset
"#, "offset <= limit");
    refuses(r#"
  need :: using (0 <= offset, offset <= limit) => (n :: Nat) -> (limit :: refined (value == n) I64) -> (offset :: I64) -> Unit
  need n limit offset = ()
  wrong :: using (0 <= offset, offset <= limit) => (n :: Nat) -> (m :: Nat) -> (limit :: refined (value == m) I64) -> (offset :: I64) -> Unit
  wrong n m limit offset = need n limit offset
"#, "refinement");
}
