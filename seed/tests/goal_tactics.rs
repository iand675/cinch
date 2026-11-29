//! Experimental goal-directed elaboration must preserve ordinary evidence rules.
mod common;

use common::source_frontend::check_sources;

fn checks(body: &str) {
    let src = format!("module Main where\n{body}\n  main :: Int\n  main = 0\n");
    if let Err(e) = check_sources(&src, "<tactic-test>") {
        panic!("expected acceptance: {e}");
    }
}

fn refuses(body: &str, needle: &str) {
    let src = format!("module Main where\n{body}\n  main :: Int\n  main = 0\n");
    let err = match check_sources(&src, "<tactic-test>") {
        Ok(_) => panic!("expected rejection containing {needle:?}"),
        Err(e) => e.to_string(),
    };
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
