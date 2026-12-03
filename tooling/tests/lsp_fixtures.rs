pub const PROVED_TACTICS_HOVER_AND_CURSOR_ANYWHERE_IN_SPAN_SRC: &str = r#"module Main where
  proof ground-bound :: 16384 + 22 <= 16645
  proof ground-bound = by decide

  proof frame-bound :: (n :: Nat) -> (h :: n <= 16384) -> n + 22 <= 16406
  proof frame-bound n h = by omega

  direct :: (i :: Nat) -> (n :: Nat) -> Option (Fin n)
  direct i n = case decide (i < n) of
    Yes bound -> Some (Fin i (Proof.search "assumption"))
    No _ -> None

  main :: Int
  main = 0
"#;

pub const FAILING_PROOF_AND_PROOF_GOALS_LIST_SRC: &str = r#"module Main where
  bad :: (i :: Nat) -> (n :: Nat) -> Fin n
  bad i n = Fin i (by omega)

  good :: (n :: Nat) -> (h :: n <= 10) -> n + 1 <= 11
  good n h = by omega

  main :: Int
  main = 0
"#;

pub const STALE_MUTABLE_FACT_SHOWS_INVALIDATED_HYPOTHESIS_SRC: &str = r#"module Main where
  unsafe :: forall region. Mut region Nat -> Option (Fin 5)
  unsafe m = case decide (copyOut m < 5) of
    Yes bound -> let u = refSet m 9 in Some (Fin (copyOut m) (by omega))
    No _ -> None

  main :: Int
  main = 0
"#;

pub const MULTISTEP_TACTIC_BLOCK_REPORTS_PER_STEP_OUTCOMES_SRC: &str = r#"module Main where
  safe-block :: (i :: Nat) -> (j :: Nat) -> (n :: Nat) -> Option (Fin n)
  safe-block i j n = if i <= j then
    if j + 1 <= n then Some (Fin i (by { refl; assumption; linear })) else None
    else None

  main :: Int
  main = 0
"#;

pub const PROOF_HOLE_AND_VALUE_HOLE_SRC: &str = r#"module Main where
  proof-hole :: (i :: Nat) -> (n :: Nat) -> Fin n
  proof-hole i n = Fin i _

  val-hole :: Int -> String
  val-hole x = _

  main :: Int
  main = 0
"#;

pub const MULTIFILE_WORKSPACE_HOVER_DEFINITION_COMPLETION_AND_SEMANTIC_TOKENS_UTIL_SRC: &str = r#"module Util where
  export double, quad
  double :: Int -> Int
  double n = n + n
  quad :: Int -> Int
  quad n = double (double n)
"#;

pub const MULTIFILE_WORKSPACE_HOVER_DEFINITION_COMPLETION_AND_SEMANTIC_TOKENS_MAIN_SRC: &str = r#"module Main where
  import Util
  -- entry point
  proof ok :: 1 + 1 == 2
  proof ok = by decide
  main :: Int
  main = quad 21
"#;

pub const PLUGGABLE_OR_ELSE_TACTIC_AND_DIRECT_FAILING_PROOF_AND_DISPROVED_SRC: &str = r#"module Main where
  macro tactic :: forall a. Syntax -> Code a
  macro tactic source = Syntax.capture source
  macro only-refl :: forall a. Code a
  macro only-refl = tactic!(by refl)

  proof pluggable-fallback :: (n :: Nat) -> (h :: n <= 100) -> n + 1 <= 101
  proof pluggable-fallback n h = by only-refl <|> omega

  proof bad-disproved :: 5 < 3
  proof bad-disproved = by decide

  proof bad-direct :: (a :: Nat) -> (b :: Nat) -> (h :: Eq a b) -> Eq b a
  proof bad-direct a b h = h

  main :: Int
  main = 0
"#;

pub const TODO_PROOF_GOALS_HOVER_FIN_AND_WARNINGS_SRC: &str = r#"module Main where
  proof plain-todo :: (n :: Nat) -> (h :: n <= 10) -> n + 1 <= 100
  proof plain-todo n h = by todo

  proof reason-todo :: (a :: Nat) -> (b :: Nat) -> a + b == b + a
  proof reason-todo a b = by todo "handle carry later"

  make-fin :: (i :: Nat) -> (n :: Nat) -> Fin n
  make-fin i n = Fin i (by todo "caller guarantees i < n")

  direct-todo :: (i :: Nat) -> (n :: Nat) -> Fin n
  direct-todo i n = Fin i (Proof.todo "direct reason")

  main :: Int
  main = 0
"#;

pub const MIXED_PROOF_GOALS_LIST_IN_SOURCE_ORDER_SRC: &str = r#"module Main where
  proof g1-proved :: 1 + 1 == 2
  proof g1-proved = by decide

  proof g2-todo-plain :: (n :: Nat) -> n + 0 == n
  proof g2-todo-plain n = by todo

  proof g3-todo-reason :: (n :: Nat) -> n < n + 2
  proof g3-todo-reason n = by todo "later"

  g4-failed :: (i :: Nat) -> (n :: Nat) -> Fin n
  g4-failed i n = Fin i (by omega)

  g5-hole :: (i :: Nat) -> (n :: Nat) -> Fin n
  g5-hole i n = Fin i _

  main :: Int
  main = 0
"#;

pub const OR_ELSE_OMEGA_FALLBACK_TO_TODO_SRC: &str = r#"module Main where
  proof ok-fallback :: (n :: Nat) -> (h :: n <= 10) -> n + 1 <= 11
  proof ok-fallback n h = by omega <|> todo "never reached"

  proof caught-fallback :: (i :: Nat) -> (n :: Nat) -> i < n
  proof caught-fallback i n = by omega <|> todo "need stronger invariant"

  main :: Int
  main = 0
"#;

pub const TODO_WITH_STALE_HYPOTHESIS_AND_DENY_WARNINGS_SRC: &str = r#"module Main where
  stale-todo :: forall region. Mut region Nat -> Option (Fin 5)
  stale-todo m = case decide (copyOut m < 5) of
    Yes bound -> let u = refSet m 9 in Some (Fin (copyOut m) (by todo "re-prove after mutation"))
    No _ -> None

  main :: Int
  main = 0
"#;

pub const TODO_WITH_STALE_HYPOTHESIS_AND_DENY_WARNINGS_DENIED_SRC: &str = r#"#[deny-warnings]
module Main where
  proof p :: 1 + 1 == 2
  proof p = by todo "denied"

  main :: Int
  main = 0
"#;
