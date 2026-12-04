//! Ownership, usage, sharing and region tests (P5): the `%0`/`%1`/
//! `%aff`/`%many` usage discipline, the `Copy` class and `copyOut`,
//! `Ref`/`Mut` borrows with region escape checking, and the thunk
//! multiplicity discipline. See `../design/ownership-and-usage.md`.

mod common;

use common::source_frontend::{check_sources, run_source, run_source_io};

fn expect_ok(name: &str, src: &str, expected: i32) {
    match run_source(src) {
        Ok(code) => assert_eq!(code, expected, "{name}: expected exit {expected}, got {code}"),
        Err(e) => panic!("{name}: compilation failed: {e}"),
    }
}

fn expect_err(name: &str, src: &str, needles: &[&str]) {
    match check_sources(src, "<test>") {
        Ok(_) => panic!(
            "{name}: expected an error containing {needles:?}, but the program checked"
        ),
        Err(e) => {
            let msg = e.to_string();
            for n in needles {
                assert!(
                    msg.contains(n),
                    "{name}: error {msg:?} does not contain {n:?}"
                );
            }
        }
    }
}

// ------------------------------------------------------------ multiplicities

#[test]
fn strict_aliases_preserve_linear_and_affine_usage() {
    for multiplicity in ["%1", "%aff"] {
        expect_err(
            "alias-double-use",
            &format!(r#"
module Main where
  duplicate :: Nat {multiplicity} -> Nat
  duplicate value = let temporary = value in let alias = temporary in alias + alias
  main :: Int
  main = 0
"#),
            &["used 2 time"],
        );
    }
    expect_err(
        "linear-alias-drop",
        r#"
module Main where
  discard :: Nat %1 -> Nat
  discard value = let alias = value in 0
  main :: Int
  main = 0
"#,
        &["multiplicity %1", "never used"],
    );
    expect_ok(
        "linear-alias-branch",
        r#"
module Main where
  choose :: Bool -> Nat %1 -> Nat
  choose flag value = let alias = value in if flag then alias else alias
  main :: Int
  main = if choose True 42 == 42 then 0 else 1
"#,
        0,
    );
}

#[test]
fn branch_local_linear_lambda_parameters_keep_their_lexical_scope() {
    expect_ok(
        "branch-local-linear-lambdas",
        r#"
module Main where
  apply-once :: (Nat %1 -> Nat) -> Nat
  apply-once action = action 7
  choose :: Bool -> Nat
  choose flag = if flag then 0 else apply-once (\bb -> bb)
  choose-case :: Bool -> Nat
  choose-case flag = case flag of
    True -> 0
    False -> apply-once (\bb -> bb)
  choose-nested :: Bool -> Bool -> Nat
  choose-nested flag inner = if flag then 0 else apply-once (\bb -> if inner then bb else bb)
  main :: Int
  main = if choose True == 0 && choose False == 7 && choose-case False == 7
    && choose-nested False True == 7 && choose-nested False False == 7 then 0 else 1
"#,
        0,
    );
    expect_err(
        "linear-lambda-still-needs-every-inner-path",
        r#"
module Main where
  apply-once :: (Nat %1 -> Nat) -> Nat
  apply-once action = action 7
  choose :: Bool -> Bool -> Nat
  choose flag inner = if flag then 0 else apply-once (\bb -> if inner then bb else 0)
  main :: Int
  main = 0
"#,
        &["multiplicity %1"],
    );
    expect_err(
        "outer-linear-capture-still-needs-every-outer-path",
        r#"
module Main where
  apply-once :: (Nat %1 -> Nat) -> Nat
  apply-once action = action 7
  choose :: Bool -> Nat %1 -> Nat
  choose flag value = if flag then 0 else apply-once (\bb -> bb + value)
  main :: Int
  main = 0
"#,
        &["multiplicity %1"],
    );
}

#[test]
fn linear_double_use_is_rejected() {
    expect_err(
        "linear-double-use",
        r#"
module Main where
  dup :: Nat %1 -> Nat
  dup x = x + x

  main :: Int
  main = 0
"#,
        &["multiplicity %1", "used 2 time"],
    );
}

#[test]
fn linear_use_once_per_if_branch_is_accepted() {
    expect_ok(
        "linear-per-branch",
        r#"
module Main where
  pick :: Bool -> Nat %1 -> Nat
  pick b x = if b then x else x

  main :: Int
  main = if pick True 3 == 3 then 0 else 1
"#,
        0,
    );
}

#[test]
fn linear_use_once_per_case_branch_is_accepted() {
    expect_ok(
        "linear-per-case-branch",
        r#"
module Main where
  pick :: Bool -> Nat %1 -> Nat
  pick b x = case b of
    True -> x
    False -> x

  main :: Int
  main = if pick False 3 == 3 then 0 else 1
"#,
        0,
    );
}

#[test]
fn linear_dropped_on_one_path_is_rejected() {
    expect_err(
        "linear-dropped",
        r#"
module Main where
  dropOne :: Bool -> Nat %1 -> Nat
  dropOne b x = if b then x else 0

  main :: Int
  main = 0
"#,
        &["multiplicity %1", "unused on some path"],
    );
}

#[test]
fn erased_use_is_rejected_and_non_use_is_accepted() {
    expect_err(
        "erased-used",
        r#"
module Main where
  erase :: Nat %0 -> Nat
  erase x = x

  main :: Int
  main = 0
"#,
        &["multiplicity %0", "used 1 time"],
    );
    expect_ok(
        "erased-unused",
        r#"
module Main where
  erase :: Nat %0 -> Nat
  erase x = 7

  main :: Int
  main = if erase 1 == 7 then 0 else 1
"#,
        0,
    );
}

#[test]
fn erased_argument_has_no_worker_word() {
    let src = r#"
module Main where
  discard-word :: I64 %0 -> Int
  discard-word _ = 7

  main :: Int
  main = discard-word 928374615
"#;
    let program = cinch::driver::check_sources(src, "<test>").expect("check erased worker");
    let ir = cinch::codegen::emit(&program).expect("emit erased worker");
    assert!(ir.lines().any(|line| line.starts_with(r#"define i64 @"Main.discard-word"()"#)));
    assert!(ir.lines().any(|line| line.contains("@__apply(i64 %p0, i64 0,")));
    assert!(!ir.contains("928374615"));
    expect_ok("zero-word-worker", src, 7);
}

#[test]
fn erased_arrows_preserve_curried_stages_and_counted_captures() {
    expect_ok(
        "curried-erasure",
        r#"
module Main where
  data Packet where
    Packet :: Nat -> Packet

  hold :: Packet -> Unit %0 -> Nat -> Packet
  hold packet _ value = case packet of
    Packet stored -> Packet (stored + value)

  read-packet :: Packet -> Nat
  read-packet (Packet n) = n

  replay :: (Unit %0 -> Nat -> Packet) -> Nat
  replay call = read-packet (call () 2) + read-packet (call () 3)

  make :: Unit %0 -> Nat -> Nat
  make = \_ n -> n + 1

  main :: Unit %0 -> Int
  main () = if replay (hold (Packet 10)) == 25
              then if make () 5 == 6 then 0 else 1
              else 2
"#,
        0,
    );
}

#[test]
fn erased_boundary_preserves_the_callees_effects() {
    let src = r#"
module Main where
  import Effect.Io
  ping :: forall r. using (io :: Io r) => Unit %0 ->{IO r} Unit
  ping _ = ioWrite (string-to-bytes "ping")

  main :: Unit ->{IO r} Int
  main u = with (io = newIO ()) in
    let unused = ping () in 0
"#;
    let (code, stdout) = run_source_io(src, b"").expect("run erased IO call");
    assert_eq!((code, stdout.as_str()), (0, "ping"));
}

#[test]
fn erased_operand_must_typecheck_and_be_pure() {
    expect_err(
        "wrong-erased-operand-type",
        r#"
module Main where
  discard-word :: I64 %0 -> Int
  discard-word _ = 7
  main :: Int
  main = discard-word True
"#,
        &["I64", "Bool"],
    );
    expect_err(
        "effectful-erased-operand",
        r#"
module Main where
  foreign import ccall "fix_read" read-word :: I64 ->{Foreign Fix, IO} I64
  discard-word :: I64 %0 -> Int
  discard-word _ = 7
  main :: Int
  main = discard-word (read-word 0)
"#,
        &["multiplicity %0", "erased argument cannot perform effects"],
    );
}

#[test]
fn affine_double_use_is_rejected() {
    expect_err(
        "affine-double-use",
        r#"
module Main where
  twice :: Nat %aff -> Nat
  twice x = x + x

  main :: Int
  main = 0
"#,
        &["multiplicity %aff", "used 2 time"],
    );
    expect_ok(
        "affine-drop-or-use",
        r#"
module Main where
  atMost :: Bool -> Nat %aff -> Nat
  atMost b x = if b then x else 0

  main :: Int
  main = if atMost True 3 == 3 then 0 else 1
"#,
        0,
    );
}

#[test]
fn unrestricted_use_is_free() {
    expect_ok(
        "unrestricted",
        r#"
module Main where
  twice :: Nat %many -> Nat
  twice x = x + x

  main :: Int
  main = if twice 3 == 6 then 0 else 1
"#,
        0,
    );
}

#[test]
fn unannotated_binders_default_to_unrestricted() {
    // Unannotated parameters are unrestricted in this slice (decision
    // D15): previously checked programs keep their meaning.
    expect_ok(
        "default-many",
        r#"
module Main where
  twice :: Nat -> Nat
  twice x = x + x

  applyTwice :: (Nat -> Nat) -> Nat -> Nat
  applyTwice f x = f (f x)

  main :: Int
  main = if applyTwice twice 2 == 8 then 0 else 1
"#,
        0,
    );
}

// ------------------------------------------------------------ the Copy class

#[test]
fn copy_class_from_the_vector_filter_shape_works() {
    // The shape of examples/source/02-vector-filter.cinch with plain types:
    // borrow matching yields references, `copyOut` copies out of a borrow
    // with `Copy` evidence, and the recursive call reuses the predicate
    // and the tail borrow.
    expect_ok(
        "filter-shape",
        r#"
module Main where
  data List2 a where
    Nil2 :: List2 a
    Cons2 :: a -> List2 a -> List2 a

  filter2 :: forall a region. using (copy :: Copy a) =>
             (a -> Bool) -> Ref region (List2 a) -> List2 a
  filter2 predicate xs = case xs of
    Nil2 -> Nil2
    Cons2 x rest ->
      let keep = predicate (copyOut x)
      in if keep then Cons2 (copyOut x) (filter2 predicate rest)
         else filter2 predicate rest

  main :: Int
  main = case filter2 (\x -> x == 2) (borrow (Cons2 1 (Cons2 2 (Cons2 2 Nil2)))) of
    Cons2 a (Cons2 b Nil2) -> if a == 2 && b == 2 then 0 else 1
    Nil2 -> 2
    Cons2 a Nil2 -> 3
    Cons2 a (Cons2 b (Cons2 c rest)) -> 4
"#,
        0,
    );
}

#[test]
fn copy_dictionaries_follow_the_carrier_through_polymorphic_calls() {
    let duplicate = r#"module Main where
  duplicate :: forall a. using (copier :: Copy a) => a -> (a, a)
  duplicate x = (x, x)
"#;
    expect_ok(
        "tuple-copy-dictionary",
        &format!("{duplicate}  main :: Int\n  main = case duplicate ((42 :: Int), True) of ((x,b),(y,c)) -> if b && c && x == y then 0 else 1\n"),
        0,
    );
    for (name, declaration) in [
        ("bytes", "bad :: Bytes -> (Bytes, Bytes)"),
        ("abstract", "bad :: forall a. a -> (a, a)"),
    ] {
        let source = format!("{duplicate}  {declaration}\n  bad x = duplicate x\n  main :: Int\n  main = 0\n");
        expect_err(name, &source, &["no Copy evidence"]);
    }
}

#[test]
fn copy_class_is_structural_and_not_user_extensible() {
    expect_err(
        "copy-no-evidence",
        r#"
module Main where
  cacheId :: forall a. a -> a
  cacheId x = let ~y = x in y

  main :: Int
  main = 0
"#,
        &["no Copy evidence"],
    );
    expect_err(
        "copy-class-cannot-be-declared",
        r#"
module Main where
  signature Copy a where
    copy :: a -> a

  main :: Int
  main = 0
"#,
        &["compiler-known class"],
    );
    expect_err(
        "copy-class-has-no-instances",
        r#"
module Main where
  implicit instance Copy_Nat :: Copy Nat where
    copy x = x

  main :: Int
  main = 0
"#,
        &["compiler-known class"],
    );
}

#[test]
fn copy_out_coheres_with_multiplicity() {
    // Copying duplicates a value; a linear value must not be duplicated
    // (ownership and usage design, sections 2 and 3).
    expect_err(
        "copy-out-linear",
        r#"
module Main where
  steal :: Nat %1 -> Nat
  steal x = copyOut x

  main :: Int
  main = 0
"#,
        &["multiplicity %1", "copyOut"],
    );
    expect_err(
        "copy-out-affine-alias",
        "module Main where\n  steal :: Nat %aff -> Nat\n  steal x = let y = x in copyOut y\n  main :: Int\n  main = 0\n",
        &["multiplicity %aff", "copyOut"],
    );
    expect_err(
        "copy-out-linear-projection",
        "module Main where\n  record Pair where\n    first :: Nat\n    second :: Nat\n  get :: Pair %1 -> Nat\n  get p = copyOut p.first\n  main :: Int\n  main = 0\n",
        &["multiplicity %1", "copyOut"],
    );
    expect_ok(
        "copy-out-borrowed-linear-argument",
        "module Main where\n  get :: forall r. Ref r Nat %1 -> Nat\n  get x = copyOut x\n  main :: Int\n  main = if get (borrow 42) == 42 then 0 else 1\n",
        0,
    );
}

// ------------------------------------------------------------ regions and borrows

#[test]
fn scoped_borrow_is_accepted() {
    // A borrow introduced by `borrow` and consumed by `copyOut` in the
    // region's scope.
    expect_ok(
        "scoped-borrow",
        r#"
module Main where
  peek :: forall region. Ref region Nat -> Nat
  peek b = copyOut b + 1

  main :: Int
  main = if peek (borrow 41) == 42 then 0 else 1
"#,
        0,
    );
    // A memo demand's borrow is copied out inside the group's scope.
    expect_ok(
        "scoped-demand",
        r#"
module Main where
  main :: Int
  main = if copyOut (demand y) == 21 then 0 else 1
    where ~y = 20 + 1
"#,
        0,
    );
}

#[test]
fn borrow_escape_is_rejected() {
    expect_err(
        "demand-escape",
        r#"
module Main where
  ignore :: forall a. a -> Int
  ignore x = 1

  main :: Int
  main = ignore (let ~y = 2 in demand y)
"#,
        &["region", "escape"],
    );
    expect_err(
        "cell-capture-escape",
        r#"
module Main where
  ignore :: forall a. a -> Int
  ignore x = 1

  main :: Int
  main = ignore (let ~y = 2 in delay (\u -> copyOut (demand y)))
"#,
        &["region", "escape"],
    );
}

#[test]
fn borrow_of_a_body_temporary_cannot_have_a_caller_region() {
    // The signature quantifies `region`, so the caller names it and
    // supplies the place that lives in it. `borrow` lends a place the
    // body builds, and that place dies with the call, so no value with a
    // caller region can hold one: the result type is inhabited by a
    // place the caller passes in (ownership and usage design, section 4).
    expect_err(
        "borrowed-temporary-escapes",
        r#"
module Main where
  data List2 a where
    Nil2 :: List2 a
    Cons2 :: a -> List2 a -> List2 a

  bad :: forall region. Ref region (List2 Nat)
  bad = borrow (Cons2 1 Nil2)

  main :: Int
  main = 0
"#,
        &["region escape", "signature", "borrow"],
    );
    // The same hole through a `Mut` borrow: the copied sum is a temporary
    // too, even though its operand is a caller parameter.
    expect_err(
        "mut-borrowed-temporary-escapes",
        r#"
module Main where
  bad :: forall region. Mut region Nat -> Ref region Nat
  bad m = borrow (copyOut m + 1)

  main :: Int
  main = 0
"#,
        &["region escape", "borrow"],
    );
}

#[test]
fn borrows_from_caller_regions_still_check() {
    // A borrow built where the region is not the signature's is a
    // temporary inside the callee's own scope, and a borrow the caller
    // passes in is reborrowed nowhere: what the rule forbids is only a
    // body-made place wearing a caller region.
    expect_ok(
        "caller-region-borrow",
        r#"
module Main where
  peek :: forall region. Ref region Nat -> Nat
  peek b = copyOut b + 1

  twice :: forall region. Ref region Nat -> Nat
  twice p = peek p + peek p

  main :: Int
  main = if twice (borrow 7) == 16 then (if peek (borrow 41) == 42 then 0 else 2) else 1
"#,
        0,
    );
}

#[test]
fn borrow_matching_yields_field_borrows() {
    // The core notation table's `first`: matching a borrowed value binds
    // references to the fields, and the result may be a borrow of the
    // same region (core specification, section 1).
    expect_ok(
        "first-borrow",
        r#"
module Main where
  data List2 a where
    Nil2 :: List2 a
    Cons2 :: a -> List2 a -> List2 a

  firstOr :: forall a region. Ref region a -> Ref region (List2 a) -> Ref region a
  firstOr d xs = case xs of
    Nil2 -> d
    Cons2 x rest -> x

  main :: Int
  main = if copyOut (firstOr (borrow 0) (borrow (Cons2 5 Nil2))) == 5 then 0 else 1
"#,
        0,
    );
}

#[test]
fn nested_borrowed_patterns_preserve_the_field_region_and_require_copy() {
    let source = r#"
module Main where
  data Box a where
    Box :: a -> Box a

  field :: forall a region. Ref region (Box (Box a)) -> Ref region a
  field pair = case pair of
    Box (Box value) -> value

  main :: Int
  main = copyOut (field (borrow (Box (Box 42))))
"#;
    expect_ok("nested-shared-field", source, 42);
    let owned = source.replace("-> Ref region a\n", "-> a\n");
    expect_err("borrowed-field-is-not-an-owned-value", &owned, &["mismatch", "Ref"]);
}

#[test]
fn exclusive_borrows_are_lexically_unique() {
    expect_err(
        "two-mut-borrows",
        r#"
module Main where
  use2 :: forall region. Mut region Nat -> Mut region Nat -> Nat
  use2 a b = copyOut a

  main :: Int
  main = 0
"#,
        &["region", "exclusive"],
    );
    expect_err(
        "ref-with-mut-borrow",
        r#"
module Main where
  use2 :: forall region. Mut region Nat -> Ref region Nat -> Nat
  use2 a b = copyOut b

  main :: Int
  main = 0
"#,
        &["region", "exclusive"],
    );
}

// ------------------------------------------------------------ records and places

#[test]
fn linear_record_disjoint_projections_split_once() {
    // The shape of examples/source/06-counter-upgrade.cinch: `c.base` and
    // `c.delta` are disjoint places of the record, one split of a `%1`
    // value (ownership and usage design, section 2).
    expect_ok(
        "linear-record",
        r#"
module Main where
  record Counter where
    base :: Nat
    delta :: Nat

  increment :: Counter %1 -> Counter
  increment c = Counter { base = c.base, delta = c.delta + 1 }

  main :: Int
  main = let r = increment (Counter { base = 1, delta = 2 }) in
           if r.base == 1 && r.delta == 3 then 0 else 1
"#,
        0,
    );
    expect_err(
        "linear-record-repeated-place",
        r#"
module Main where
  record Counter where
    base :: Nat
    delta :: Nat

  twice :: Counter %1 -> Nat
  twice c = c.base + c.base

  main :: Int
  main = 0
"#,
        &["multiplicity %1", "used 2 time"],
    );
}

// ------------------------------------------------------------ thunk discipline

#[test]
fn linear_thunk_is_forced_exactly_once() {
    expect_err(
        "linear-thunk-twice",
        r#"
module Main where
  forceTwice :: Thunk {} Nat %1 -> Nat
  forceTwice t = force t + force t

  main :: Int
  main = 0
"#,
        &["multiplicity %1", "used 2 time"],
    );
    expect_err(
        "linear-thunk-never",
        r#"
module Main where
  forceNever :: Thunk {} Nat %1 -> Nat
  forceNever t = 0

  main :: Int
  main = 0
"#,
        &["multiplicity %1", "never used"],
    );
    expect_ok(
        "linear-thunk-once",
        r#"
module Main where
  forceOnce :: Thunk {} Nat %1 -> Nat
  forceOnce t = force t

  main :: Int
  main = if forceOnce (delay (\u -> 7)) == 7 then 0 else 1
"#,
        0,
    );
}

#[test]
fn affine_thunk_is_forced_at_most_once() {
    expect_err(
        "affine-thunk-twice",
        r#"
module Main where
  forceTwice :: Thunk {} Nat %aff -> Nat
  forceTwice t = force t + force t

  main :: Int
  main = 0
"#,
        &["multiplicity %aff", "used 2 time"],
    );
    expect_ok(
        "affine-thunk-drop-or-force",
        r#"
module Main where
  maybeForce :: Bool -> Thunk {} Nat %aff -> Nat
  maybeForce b t = if b then force t else 0

  main :: Int
  main = if maybeForce False (delay (\u -> 7)) == 0 then 0 else 1
"#,
        0,
    );
}

#[test]
fn unannotated_thunk_defaults_to_affine() {
    // A thunk is used at `%1` or `%aff` by default (laziness and
    // reclamation specification, section 3); the default is `%aff`.
    expect_err(
        "default-thunk-twice",
        r#"
module Main where
  forceTwice :: Thunk {} Nat -> Nat
  forceTwice t = force t + force t

  main :: Int
  main = 0
"#,
        &["multiplicity %aff", "used 2 time"],
    );
}

#[test]
fn linear_thunk_forced_once_per_branch_is_accepted() {
    expect_ok(
        "thunk-per-branch",
        r#"
module Main where
  forceBranch :: Bool -> Thunk {} Nat %1 -> Nat
  forceBranch b t = if b then force t else force t

  main :: Int
  main = if forceBranch True (delay (\u -> 5)) == 5 then 0 else 1
"#,
        0,
    );
}


#[test]
fn annotated_linear_lambda_owns_its_parameter_inside_its_body() {
    for expression in [
        r"((\token -> case token of { Token value -> value }) :: Token %1 -> Int) (Token 42)",
        r"((\(Token value) -> value) :: Token %1 -> Int) (Token 42)",
    ] {
        expect_ok("linear-lambda-parameter", &format!(
            "module Main where\n  data Token where\n    Token :: Int -> Token\n  main :: Int\n  main = {expression}\n"
        ), 42);
    }
}

#[test]
fn linear_lambda_parameter_still_cannot_be_captured_duplicated_or_dropped() {
    for expression in [
        r"((\token -> (\u -> case token of { Token value -> value }) ()) :: Token %1 -> Int) (Token 42)",
        r"((\token -> let first = (case token of { Token value -> value }) in case token of { Token value -> first + value }) :: Token %1 -> Int) (Token 42)",
        r"((\token -> 0) :: Token %1 -> Int) (Token 42)",
    ] {
        expect_err("linear-lambda-parameter-misuse", &format!(
            "module Main where\n  data Token where\n    Token :: Int -> Token\n  main :: Int\n  main = {expression}\n"
        ), &["multiplicity %1"]);
    }
}
