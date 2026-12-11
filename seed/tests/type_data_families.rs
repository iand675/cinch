//! Integration tests for Cinch type families, data families, GADT branch
//! refinement, and rank-polymorphic N-dimensional arrays (`Data.Array.ND`).

mod common;

use std::process::Command;

const SOURCES: &[(&str, &str)] = &[
    ("data/array.cinch", include_str!("../prelude/data/array.cinch")),
    ("data/array/packed.cinch", include_str!("../prelude/data/array/packed.cinch")),
    ("data/tensor.cinch", include_str!("../prelude/data/tensor.cinch")),
    ("data/columnar.cinch", include_str!("../prelude/data/columnar.cinch")),
    ("data/array/compute.cinch", include_str!("../prelude/data/array/compute.cinch")),
    ("data/array/nd.cinch", include_str!("../prelude/data/array/nd.cinch")),
];

fn run_cinch(tag: &str, extra_modules: &[(&str, &str)], main_src: &str) {
    let mut sources = SOURCES.to_vec();
    sources.extend_from_slice(extra_modules);
    sources.push(("Main.cinch", main_src));
    let dir = common::project(tag, &sources);
    let exe = common::build(&dir, "Main.cinch", "program").expect("build program");
    let out = Command::new(&exe)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(
        out.status.code(),
        Some(0),
        "tag={tag}\nstdout:\n{stdout}\nstderr:\n{stderr}\ndir: {}",
        dir.display()
    );
    assert!(stderr.contains("leaked=0"), "tag={tag}: blocks leaked\nstderr:\n{stderr}");
    common::cleanup(&dir);
}

fn expect_build_error(tag: &str, extra_modules: &[(&str, &str)], main_src: &str, expected_substrings: &[&str]) {
    let mut sources = SOURCES.to_vec();
    sources.extend_from_slice(extra_modules);
    sources.push(("Main.cinch", main_src));
    let dir = common::project(tag, &sources);
    let res = common::build(&dir, "Main.cinch", "program");
    common::cleanup(&dir);
    let err = match res {
        Ok(exe) => panic!("tag={tag}: expected compile error, but succeeded producing {}", exe.display()),
        Err(e) => e,
    };
    for sub in expected_substrings {
        assert!(
            err.to_lowercase().contains(&sub.to_lowercase()),
            "tag={tag}: expected error containing `{sub}`, got:\n{err}"
        );
    }
}

#[test]
fn closed_and_open_type_families_reduce_types_and_nats() {
    run_cinch(
        "tf_closed_open",
        &[(
            "Ext.cinch",
            r#"import data/array/nd
import data/core
import data/nat

-- Extend open type family `AccumType` from another module!
type instance AccumType Int = Int

-- Extend open data family across module boundaries!
data family Boxed a
data instance Boxed Int
  | BoxInt: Int -> Boxed Int

export Boxed, BoxInt
"#,
        )],
        r#"import data/array/nd
import data/machine
import Ext

-- Extend open data family `Ext.Boxed` in Main!
data instance Boxed Bool
  | BoxBool: Bool -> Boxed Bool

-- Closed type family with ordered overlapping equations.
type family IsInt a: Nat {
  IsInt Int = 1;
  IsInt _ = 0;

}
-- Verify `Type`-returning open type family across modules.
id-accum-f32: AccumType F32 -> F32
id-accum-f32 x = x

id-accum-u8: AccumType U8 -> U32
id-accum-u8 x = x

id-accum-int: AccumType Int -> Int
id-accum-int x = x

-- Verify `Nat`-returning closed type family + `using` proof discharge!
check-rank: (Rank (Shape3 2 3 4) == 3, Size (Shape3 2 3 4) == 24, LastDim (Shape3 2 3 4) == 4, IsInt Int == 1, IsInt Bool == 0) => Int -> Int
check-rank x = x

-- Verify cross-module open data family pattern matching + refutation!
unbox-int: Boxed Int -> Int
unbox-int b = case b of
  BoxInt n -> n

unbox-bool: Boxed Bool -> Bool
unbox-bool b = case b of
  BoxBool flag -> flag

main: Int
main =
  let a = id-accum-int 42
      b = id-accum-u8 7
      c = id-accum-f32 1.5
      d = unbox-int (BoxInt 10)
      e = unbox-bool (BoxBool True)
  in if a == 42 && u32-to-i64 b == 7 && saturating-f32-to-i64 c == 1 && d == 10 && e
     then check-rank 0
     else 1
"#,
    );
}

/// A higher-kinded-data row module: `Col ctx n a` is the raw or counted
/// field type at `ResultCtx` and a column reference at `ExprCtx s`.
const ROW_FAMILY_MODULE: &str = r#"import data/option
import data/string

data Nullity | Required | Optional
data ResultCtx | ResultCtx
data ExprCtx s | ExprCtx

data ColRef s (n: Nullity) a = { column: String }

type family Col (ctx: Type) (n: Nullity) (a: Type): Type {
  Col ResultCtx Required a = a;
  Col ResultCtx Optional a = Option a;
  Col (ExprCtx s) n a = ColRef s n a
}

data Account ctx = {
  id: Col ctx Required I32,
  login: Col ctx Required String,
  note: Col ctx Optional String,
  balance: Col ctx Required Int,
}

data Change ctx
  | Opened (Col ctx Required I32) (Col ctx Required String)
  | Closed (Col ctx Required I32)

export Nullity, Required, Optional, ResultCtx, ExprCtx, ColRef, Col, Account, Change, Opened, Closed
"#;

/// A record or sum whose field types are type family applications over
/// its parameters (a higher-kinded-data row) lays out each such field by
/// the reduced type at the instantiation: `Col ResultCtx Required I32` is a
/// raw `I32` word, `Col (ExprCtx s) n a` a counted block. The field values
/// are even, so a raw word the block mistakenly counts is dereferenced as a
/// pointer when the block is dropped rather than skipped as an immediate.
#[test]
fn family_typed_fields_take_their_class_from_the_instantiation() {
    run_cinch(
        "tf_family_fields",
        &[(
            "Row.cinch",
            ROW_FAMILY_MODULE,
        )],
        r#"import data/option
import data/string
import relation/eq ((==), (/=))
import Row

data Decoder a = { run: U64 -> a }

signature Column a
  column-at: U64 -> a

instance Column I32
  column-at i = 900

instance Column String
  column-at i = "ada"

instance Column Int
  column-at i = 123456789012345678901234567890

-- The row is built inside a closure: the constructor is checked before
-- the enclosing type fixes its context.
decoder: Decoder (Account ResultCtx)
decoder = Decoder { run = \i -> Account (column-at i) (column-at i) None (column-at i) }

exprs: forall s. Account (ExprCtx s)
exprs = Account { id = ColRef { column = "id" }, login = ColRef { column = "login" }, note = ColRef { column = "note" }, balance = ColRef { column = "balance" } }

#[noinline]
login-of: Account ResultCtx -> String
login-of a = a.login

#[noinline]
changes: U64 -> List (Change ResultCtx)
changes i = [Opened (column-at i) (column-at i), Closed (column-at i)]

change-id: Change ResultCtx -> I32
change-id c = case c of
  Opened n _ -> n
  Closed n -> n

main: Int
main =
  let
    row = decoder.run 0
    e = (exprs: Account (ExprCtx Unit))
    cs = changes 0
  in if row.id /= 900 || login-of row /= "ada" || row.note /= None then 1
  else if row.balance /= 123456789012345678901234567890 then 2
  else if e.login.column /= "login" then 3
  else case cs of
    [Opened n h, c] -> if n == 900 && h == "ada" && change-id c == 900 then 0 else 4
    _ -> 5
"#,
    );
}

/// Generic code over the context runs as a copy specialized at each
/// instantiation, which reduces the family: a reader at `ResultCtx` (a raw
/// `I32`) and at `ExprCtx s` (a counted column reference), a generic
/// constructor wrapper, a generic function mapped over a list from another
/// generic function, one held in a record, and one used before it is
/// defined. The values drop without leaks.
#[test]
fn generic_code_over_family_typed_fields_runs_at_each_instantiation() {
    run_cinch(
        "tf_family_generic",
        &[("Row.cinch", ROW_FAMILY_MODULE)],
        r#"import data/list
import data/option
import data/string
import relation/eq ((==), (/=))
import Row

-- Generic over the context: read at ResultCtx (a raw I32) and at
-- ExprCtx (a counted column reference).
account-id: forall ctx. Account ctx -> Col ctx Required I32
account-id a = a.id

account-login: forall ctx. Account ctx -> Col ctx Required String
account-login a = a.login

-- Generic construction.
account: forall ctx. Col ctx Required I32 -> Col ctx Required String -> Col ctx Optional String -> Col ctx Required Int -> Account ctx
account i l n b = Account i l n b

-- Generic over the context through another generic function.
ids: forall ctx. List (Account ctx) -> List (Col ctx Required I32)
ids rows = map account-id rows

-- Generic construction used at each context.
result-account: I32 -> String -> Option String -> Int -> Account ResultCtx
result-account i l n b = account i l n b

expr-account: forall s. String -> Account (ExprCtx s)
expr-account t = account (ColRef { column = "id" }) (ColRef { column = "login" }) (ColRef { column = t }) (ColRef { column = "balance" })

-- A generic function held in a record at one instantiation.
data Reader = { read: Account ResultCtx -> I32 }

reader: Reader
reader = Reader { read = account-id }

main: Int
main =
  let
    row = result-account 900 "ada" (Some "note") 123456789012345678901234567890
    e = (expr-account "note": Account (ExprCtx Unit))
    rows = [row, result-account 902 "grace" None 4]
  in if account-id row /= 900 || account-login row /= "ada" then 1
  else if (account-id e).column /= "id" || (account-login e).column /= "login" then 2
  else if ids rows /= [900, 902] then 3
  else if reader.read row /= 900 then 4
  else late-id row
    
-- Defined after its use.
late-id: forall ctx. Account ctx -> Int
late-id a = case later-read a of
  _ -> 0

later-read: forall ctx. Account ctx -> Col ctx Optional String
later-read a = a.note
"#,
    );
}

/// An instance method is not specialized by the types of the dictionary
/// that carries it, so one whose code reads a family-typed field at the
/// instance's own parameters is refused where the dictionary is used,
/// naming the field and the family, rather than run in its generic form.
#[test]
fn a_family_layout_dependent_instance_method_is_refused() {
    expect_build_error(
        "tf_family_instance",
        &[("Row.cinch", ROW_FAMILY_MODULE)],
        r#"import data/string
import relation/eq ((==), (/=))
import Row

account-id: forall ctx. Account ctx -> Col ctx Required I32
account-id a = a.id

signature Width a
  width: a -> Int

instance Width (Account ctx)
  width a = case account-id a of
    _ -> 4

result-row: Account ResultCtx
result-row = Account 900 "ada" None 7

main: Int
main = if width result-row == 4 then 0 else 1
"#,
        &["E-FAMILY-LAYOUT", "field `id`", "type family `Col`"],
    );
}

#[test]
fn type_and_data_family_errors_are_diagnosed() {
    // 1. Adding `type instance` to a closed type family is rejected.
    expect_build_error(
        "tf_err_closed_inst",
        &[],
        r#"import data/array/nd
type instance InitShape Int = Int
main: Int
main = 0
"#,
        &["closed type family"],
    );

    // 2. Overlapping `type instance` for an open type family is rejected.
    expect_build_error(
        "tf_err_overlap_type",
        &[],
        r#"import data/array/nd
type instance AccumType F32 = F64
main: Int
main = 0
"#,
        &["overlapping"],
    );

    // 3. Overlapping `data instance` for an open data family is rejected.
    expect_build_error(
        "tf_err_overlap_data",
        &[],
        r#"import data/array/nd
data instance ShapeWitness Z
  | SWZ2: ShapeWitness Z
main: Int
main = 0
"#,
        &["overlapping"],
    );

    // 4. Impossible arm on a data family is rejected (SWZ cannot build ShapeWitness (Dim 3 Z)).
    expect_build_error(
        "df_err_impossible_arm",
        &[],
        r#"import data/array/nd
bad: ShapeWitness (Shape1 3) -> Nat
bad w = case w of
  SWZ -> 0
  SWDim d _ -> d
main: Int
main = 0
"#,
        &["impossible arm"],
    );

    // 5. Using a Nat-returning type family in a Type position is rejected.
    expect_build_error(
        "tf_err_nat_in_type_pos",
        &[],
        r#"import data/array/nd
bad: Rank (Shape1 3) -> Int
bad x = 0
main: Int
main = 0
"#,
        &["index value"],
    );

    // 6. Non-terminating type family terminates safely via fuel bound (does not hang).
    expect_build_error(
        "tf_err_nonterm_fuel",
        &[],
        r#"type family Loop a {
  Loop a = Loop a;
}
bad: Loop Int -> Int
bad x = x
main: Int
main = 0
"#,
        &["mismatch"],
    );
}

#[test]
fn nd_array_static_shape_and_reshape_checks_reject_mismatches() {
    // 1. Statically invalid reshape: 2x3x4 (size 24) -> 5x5 (size 25) rejected at compile time!
    expect_build_error(
        "nd_err_bad_reshape",
        &[],
        r#"import data/array/nd
bad: NDView (Shape3 2 3 4) F32 -> Option (NDView (Shape2 5 5) F32)
bad v = nd-reshape v (SWDim 5 (SWDim 5 SWZ))
main: Int
main = 0
"#,
        &["24", "25"],
    );

    // 2. Statically mismatched N-D shapes in dot product: 2x3 vs 3x2 rejected at compile time!
    expect_build_error(
        "nd_err_bad_dot_shape",
        &[],
        r#"import data/array/compute
import data/array/nd
bad: NDView (Shape2 2 3) F32 -> NDView (Shape2 3 2) F32 -> F32
bad a b = nd-dot-f32 a b FloatExactTree
main: Int
main = 0
"#,
        &["mismatch"],
    );
}

#[test]
fn nd_array_rank_polymorphic_0d_1d_2d_3d_4d_end_to_end() {
    run_cinch(
        "nd_e2e_01234d",
        &[],
        r#"import data/array
import data/array/packed
import data/tensor
import data/array/compute
import data/array/nd
import data/machine

-- One single function that works over ANY rank N (0D, 1D, 2D, 3D, 4D, ...)!
sum-of-squares: forall sh. NDView sh F32 -> F32
sum-of-squares v = nd-dot-f32 v v FloatExactTree

main: Int
main =
  -- Build a 3D array (2 x 3 x 4 = 24 elements): values 1.0, 2.0, ..., 24.0.
  let w3 = SWDim 2 (SWDim 3 (SWDim 4 SWZ))
      v3 = nd-tabulate-f32 w3 (\k -> if k + 1 <= 1000000 then i64-to-f32 (nat-to-i64 (k + 1)) else 0.0)
  in if nd-rank v3 /= 3 || nd-size v3 /= 24 then 1
     else
       -- 1. Zero-copy statically shape-checked reshapes across 3D -> 2D -> 4D -> 1D!
       --    Size (Shape3 2 3 4) == 24 == Size (Shape2 6 4) == Size (Shape4 2 2 3 2) == Size (Shape1 24).
       let w2 = SWDim 6 (SWDim 4 SWZ)
           w4 = SWDim 2 (SWDim 2 (SWDim 3 (SWDim 2 SWZ)))
           w1 = SWDim 24 SWZ
       in case nd-reshape v3 w2 of
         None -> 2
         Some v2 -> case nd-reshape v2 w4 of
           None -> 3
           Some v4 -> case nd-reshape v4 w1 of
             None -> 4
             Some v1 ->
               -- 2. Rank-polymorphic `sum-of-squares` agrees identically across 1D, 2D, 3D, 4D!
               --    Sum_{k=1..24} k^2 = 24*25*49/6 = 4900.
               let s1 = saturating-f32-to-i64 (sum-of-squares v1)
                   s2 = saturating-f32-to-i64 (sum-of-squares v2)
                   s3 = saturating-f32-to-i64 (sum-of-squares v3)
                   s4 = saturating-f32-to-i64 (sum-of-squares v4)
               in if s1 /= 4900 || s2 /= 4900 || s3 /= 4900 || s4 /= 4900 then 5
                  else
                    -- 3. Rank-polymorphic `nd-reduce-last-f32` reduces innermost axis at EVERY rank!
                    --    4D (2x2x3x2) -> 3D (2x2x3) -> 2D (2x2) -> 1D (2) -> 0D (Z)!
                    let r3 = nd-reduce-last-f32 v4 FloatExactTree
                        r2 = nd-reduce-last-f32 r3 FloatExactTree
                        r1 = nd-reduce-last-f32 r2 FloatExactTree
                        r0 = nd-reduce-last-f32 r1 FloatExactTree
                    in if nd-rank r3 /= 3 || nd-rank r2 /= 2 || nd-rank r1 /= 1 || nd-rank r0 /= 0 then 6
                       else
                         -- 0D scalar `r0 :: NDView Z F32` indexed with `CoordZ`!
                         -- Sum_{k=1..24} k = 300.
                         case nd-get r0 CoordZ of
                           None -> 7
                           Some total ->
                             if saturating-f32-to-i64 total /= 300 then 8
                             else
                               -- 4. Zero-copy N-D transpose (`nd-transpose`: 2x3x4 -> 3x2x4, `nd-transpose-all`: 2x3x4 -> 4x3x2)
                               --    and bounds-checked `NDCoord` indexing!
                               --    In v3 (2x3x4), element (1, 2, 3) is at linear index 1*12 + 2*4 + 3 = 23 -> value 24.0.
                               --    In tr2 = nd-transpose v3 (3x2x4), element (2, 1, 3) must be 24.0!
                               --    In trAll = nd-transpose-all v3 (4x3x2), element (3, 2, 1) must be 24.0!
                               let tr2 = nd-transpose v3
                                   tr-all = nd-transpose-all v3
                               in if nd-is-contiguous tr2 || nd-is-contiguous tr-all then 9
                                  else case decide (2 < 3) of
                                    No _ -> 10
                                    Yes b23 -> case decide (1 < 2) of
                                      No _ -> 11
                                      Yes b12 -> case decide (3 < 4) of
                                        No _ -> 12
                                        Yes b34 ->
                                          let c-tr2 = CoordCons (Fin 2 b23) (CoordCons (Fin 1 b12) (CoordCons (Fin 3 b34) CoordZ))
                                              c-all = CoordCons (Fin 3 b34) (CoordCons (Fin 2 b23) (CoordCons (Fin 1 b12) CoordZ))
                                          in case nd-get tr2 c-tr2 of
                                            None -> 13
                                            Some x1 -> case nd-get tr-all c-all of
                                              None -> 14
                                              Some x2 ->
                                                if saturating-f32-to-i64 x1 /= 24 || saturating-f32-to-i64 x2 /= 24 then 15
                                                else
                                                  -- 5. Zero-copy `nd-slice-outer` drops rank 3 -> 2 (slice frame 1 of 2x3x4 -> 3x4)
                                                  --    Element (2, 3) of slice 1 must be 24.0!
                                                  let sl = nd-slice-outer v3 (Fin 1 b12)
                                                      c-sl = CoordCons (Fin 2 b23) (CoordCons (Fin 3 b34) CoordZ)
                                                  in case nd-get sl c-sl of
                                                    None -> 16
                                                    Some x3 ->
                                                      if nd-rank sl == 2 && saturating-f32-to-i64 x3 == 24 then 0 else 17
"#,
    );
}

#[test]
fn nd_array_tensor_boundary_stencil_and_histogram_across_ranks() {
    run_cinch(
        "nd_tensor_stencil_hist",
        &[],
        r#"import data/array
import data/array/packed
import data/tensor
import data/array/compute
import data/array/nd
import data/machine

main: Int
main =
  -- Build a 4D Tensor (2 cameras x 2 frames x 3 height x 3 width = 36 pixels)
  -- and validate dynamically into `NDView (Shape4 2 2 3 3) U8` via `nd-from-tensor`.
  let raw = array-tabulate-u8 36 (\k -> if k + 10 <= 1000000 then wrapping-i64-to-u8 (nat-to-i64 (k + 10)) else 0)
      dims = array-from-list [2, 2, 3, 3]
      w4 = SWDim 2 (SWDim 2 (SWDim 3 (SWDim 3 SWZ)))
      batch2 = SWDim 2 (SWDim 2 SWZ)
      id-weights = array-from-i32s [0, 0, 0, 0, 1, 0, 0, 0, 0]
  in case tensor-reshape dims raw of
    None -> 1
    Some t ->
      -- Wrong rank witness (3D) must fail runtime validation cleanly!
      let bad-w3 = SWDim 4 (SWDim 3 (SWDim 3 SWZ))
      in if is-some (nd-from-tensor bad-w3 t) then 2
         else case nd-from-tensor w4 t of
           None -> 3
           Some v4 ->
             -- Apply rank-polymorphic 2D stencil over 4D batch (`AppendShape (Shape2 2 2) (Shape2 3 3)`)!
             case nd-stencil2d-batch-u8 batch2 v4 id-weights 1 EdgeClamp 2 of
               None -> 4
               Some blurred ->
                 -- Apply rank-polymorphic histogram over the innermost axis (`ReplaceLast (Shape4 2 2 3 3) 64` -> `2 x 2 x 3 x 64`)!
                 case nd-histogram-last-u8 blurred 64 of
                   None -> 5
                   Some hist4 ->
                     -- Rank stays 4, size becomes 2*2*3*64 = 768!
                     -- Row (0, 0, 0) had pixels [10, 11, 12], so bin 10 has count 1!
                     if nd-rank hist4 /= 4 || nd-size hist4 /= 768 then 6
                     else case decide (0 < 2) of
                       No _ -> 7
                       Yes b02 -> case decide (0 < 3) of
                         No _ -> 8
                         Yes b03 -> case decide (10 < 64) of
                           No _ -> 9
                           Yes b10 ->
                             let c = CoordCons (Fin 0 b02) (CoordCons (Fin 0 b02) (CoordCons (Fin 0 b03) (CoordCons (Fin 10 b10) CoordZ)))
                             in case nd-get hist4 c of
                               None -> 10
                               Some cnt -> if u32-to-i64 cnt == 1 then 0 else 11
"#,
    );
}

#[test]
fn ndarray_type_level_dim_list_3d_end_to_end() {
    run_cinch(
        "ndarray_dim_list_3d",
        &[],
        r#"import data/array
import data/array/packed
import data/array/compute
import data/array/nd
import data/machine

-- Compile-time shape algebra over `[(10, Int32), (20, Int32), (30, Int32)]`
-- AND `[2, 3, 4]` without any `Dim ... Z` chaining!
check-list-algebra:
  (
    Rank [(10, Int32), (20, Int32), (30, Int32)] == 3,
    Size [(10, Int32), (20, Int32), (30, Int32)] == 6000,
    HeadDim [(10, Int32), (20, Int32), (30, Int32)] == 10,
    LastDim [(10, Int32), (20, Int32), (30, Int32)] == 30,
    Rank [2, 3, 4] == 3,
    Size [2, 3, 4] == 24
  ) => Int -> Int
check-list-algebra x = x

-- Explicitly typed 3D array: `NDArray [(10, Int32), (20, Int32), (30, Int32)]`!
mk-cube: Unit -> NDArray [(10, Int32), (20, Int32), (30, Int32)]
mk-cube _ =
  let w = DWAxis 10 (DWAxis 20 (DWAxis 30 DWEmpty))
  in ndarray-tabulate-i32 w (\k -> if k <= 1000000 then wrapping-i64-to-i32 (nat-to-i64 k) else 0)

-- Transpose swaps the two outer axes in the type: `[(10, Int32), (20, Int32), (30, Int32)]`
-- -> `[(20, Int32), (10, Int32), (30, Int32)]`.
swap-cube: NDArray [(10, Int32), (20, Int32), (30, Int32)] -> NDArray [(20, Int32), (10, Int32), (30, Int32)]
swap-cube a = ndarray-transpose a

-- Compile-time size-checked reshape: `10 x 20 x 30` (6000) -> `200 x 30` (6000).
flatten-outer: NDArray [(10, Int32), (20, Int32), (30, Int32)] -> Option (NDArray [(200, Int32), (30, Int32)])
flatten-outer a =
  let w2 = DWAxis 200 (DWAxis 30 DWEmpty)
  in ndarray-reshape a w2

-- Reduce innermost axis: `[(10, Int32), (20, Int32), (30, Int32)]` -> `[(10, Int32), (20, Int32)]`.
sum-last: NDArray [(10, Int32), (20, Int32), (30, Int32)] -> NDArray [(10, Int32), (20, Int32)]
sum-last a = ndarray-reduce-last-i32 a ReduceAddWrap

-- Convert `NDArray [(10, Int32), (20, Int32), (30, Int32)]` -> `NDView [10, 20, 30] I32`.
as-view: NDArray [(10, Int32), (20, Int32), (30, Int32)] -> NDView [10, 20, 30] I32
as-view a = ndarray-to-view a

-- Also exercise `NDView [2, 3, 4] F32` directly with promoted list shape!
mk-f32-list-view: Unit -> NDView [2, 3, 4] F32
mk-f32-list-view _ =
  let w = SWCons 2 (SWCons 3 (SWCons 4 SWNil))
  in nd-tabulate-f32 w (\k -> if k <= 1000 then i64-to-f32 (nat-to-i64 (k + 1)) else 0.0)

transpose-list-view: NDView [2, 3, 4] F32 -> NDView [3, 2, 4] F32
transpose-list-view v = nd-transpose v

main: Int
main =
  let cube = mk-cube ()
      swapped = swap-cube cube
      reduced = sum-last cube
      view3 = as-view cube
      fview = transpose-list-view (mk-f32-list-view ())
  in if ndarray-rank cube /= 3 || ndarray-size cube /= 6000 then 1
     else if ndarray-rank swapped /= 3 || ndarray-size swapped /= 6000 then 2
     else if ndarray-rank reduced /= 2 || ndarray-size reduced /= 200 then 3
     else if nd-rank view3 /= 3 || nd-size view3 /= 6000 then 4
     else if nd-rank fview /= 3 || nd-size fview /= 24 then 5
     else case flatten-outer cube of
       None -> 6
       Some mat ->
         if ndarray-rank mat /= 2 || ndarray-size mat /= 6000 then 7
         else case decide (2 < 10) of
           No _ -> 8
           Yes b2 -> case decide (3 < 20) of
             No _ -> 9
             Yes b3 -> case decide (5 < 30) of
               No _ -> 10
               Yes b5 ->
                 -- Original (2, 3, 5) = 2*600 + 3*30 + 5 = 1295;
                 -- In swapped (3, 2, 5) it must read the exact same element 1295!
                 let c-orig = DCoordCons (Fin 2 b2) (DCoordCons (Fin 3 b3) (DCoordCons (Fin 5 b5) DCoordEmpty))
                     c-swap = DCoordCons (Fin 3 b3) (DCoordCons (Fin 2 b2) (DCoordCons (Fin 5 b5) DCoordEmpty))
                 in case ndarray-get cube c-orig of
                   None -> 11
                   Some v1 -> case ndarray-get swapped c-swap of
                     None -> 12
                     Some v2 ->
                       -- First row of `reduced` sums 0..29 = 435!
                       case decide (0 < 10) of
                         No _ -> 13
                         Yes b010 -> case decide (0 < 20) of
                           No _ -> 14
                           Yes b020 ->
                             let c00 = DCoordCons (Fin 0 b010) (DCoordCons (Fin 0 b020) DCoordEmpty)
                             in case ndarray-get reduced c00 of
                               None -> 15
                               Some row0 ->
                                 if i32-to-i64 v1 == 1295 && i32-to-i64 v2 == 1295 && i32-to-i64 row0 == 435
                                 then check-list-algebra 0
                                 else 16
"#,
    );
}

#[test]
fn promoted_data_types_string_literals_and_type_level_arithmetic() {
    run_cinch(
        "promoted_data_and_lits",
        &[(
            "Layouts.cinch",
            r#"import data/core
import data/nat
import data/string

-- Ordinary data declarations whose constructors promote automatically
-- to the type level (DataKinds-style), even across module boundaries!
data Layout
  | RowMajor: Layout
  | ColMajor: Layout

-- Data type whose constructor shares the SAME name as its parent type
-- and carries both a `Nat` index and a `Type` field!
data Axis
  | Axis: Nat -> Type -> Axis

type family FlipLayout (l: Layout): Layout {
  FlipLayout RowMajor = ColMajor;
  FlipLayout ColMajor = RowMajor;

}
type family AxisExtent (ax: Axis): Nat {
  AxisExtent (Axis n _) = n;

}
type family AxisElem (ax: Axis): Type {
  AxisElem (Axis _ t) = t;

}
type family NamedSize (axes: List (String, Nat)): Nat {
  NamedSize [] = 1;
  NamedSize (Cons (_, n) rest) = n * NamedSize rest;

}
type family HasBatchAxis (axes: List (String, Nat)): Nat {
  HasBatchAxis (Cons ("batch", _) _) = 1;
  HasBatchAxis _ = 0;

}
export Layout, RowMajor, ColMajor
export Axis
export FlipLayout, AxisExtent, AxisElem, NamedSize, HasBatchAxis
"#,
        )],
        r#"import data/core
import data/array
import data/array/packed
import data/array/compute
import data/array/nd
import data/machine
import data/string
import Layouts

-- GADT indexed by promoted `Layout` constructors!
data Matrix (l: Layout) (m: Nat) (n: Nat) a
  | RowMat: Array a -> Matrix RowMajor m n a
  | ColMat: Array a -> Matrix ColMajor m n a

-- Named tensor indexed by type-level list of `(String, Nat)` literal pairs!
data NamedTensor (axes: List (String, Nat)) a
  | MkNamed: Array a -> NamedTensor axes a

-- Same-named promoted data constructor `Axis 16 Int32` as a type index!
data AxisBuf (ax: Axis)
  | MkAxisBuf: Array (AxisElem ax) -> AxisBuf ax

transpose-layout: forall (m: Nat) (n: Nat) a. Matrix RowMajor m n a -> Matrix (FlipLayout RowMajor) n m a
transpose-layout mat = case mat of
  RowMat buf -> ColMat buf

-- Type-level arithmetic inside promoted list & tuple literals!
mk-arith-nd: (d: Nat) -> NDArray [(d + 1, Int32), (d * 2, Int32)]
mk-arith-nd d =
  let w = DWAxis (d + 1) (DWAxis (d * 2) DWEmpty)
  in ndarray-tabulate-i32 w (\k -> if k <= 1000 then wrapping-i64-to-i32 (nat-to-i64 k) else 0)

verify-proofs:
  (
    AxisExtent (Axis 16 Int32) == 16,
    NamedSize [("batch", 2), ("height", 4), ("width", 8)] == 64,
    HasBatchAxis [("batch", 2), ("height", 4)] == 1,
    HasBatchAxis [("height", 4), ("width", 8)] == 0
  ) => Int -> Int
verify-proofs x = x

main: Int
main =
  let rm = (RowMat (array-from-f32s [1, 2, 3, 4, 5, 6]): Matrix RowMajor 2 3 F32)
      cm = (transpose-layout rm: Matrix ColMajor 3 2 F32)
      nt = (MkNamed (array-tabulate-f32 64 (\_ -> 1.0)): NamedTensor [("batch", 2), ("height", 4), ("width", 8)] F32)
      ab = (MkAxisBuf (array-tabulate-i32 16 (\_ -> 7)): AxisBuf (Axis 16 Int32))
      ar = (mk-arith-nd 3: NDArray [(4, Int32), (6, Int32)])
  in case cm of
    ColMat b -> case nt of
      MkNamed nb -> case ab of
        MkAxisBuf axbuf ->
          if array-length b == 6 && array-length nb == 64 && array-length axbuf == 16 && ndarray-size ar == 24
          then verify-proofs 0
          else 1
"#,
    );
}

#[test]
fn promoted_data_and_ndarray_compile_time_rejections() {
    // 1. Shape mismatch between `NDArray [(10, Int32), (20, Int32)]` and `[(10, Int32), (21, Int32)]`.
    expect_build_error(
        "nd_err_list_shape_mismatch",
        &[],
        r#"import data/array/nd
need21: NDArray [(10, Int32), (21, Int32)] -> Nat
need21 a = ndarray-size a
main: Int
main =
  let w = DWAxis 10 (DWAxis 20 DWEmpty)
      a = (ndarray-tabulate-i32 w (\_ -> 0): NDArray [(10, Int32), (20, Int32)])
      _ = need21 a
  in 0
"#,
        &["20", "21"],
    );

    // 2. Reshape size mismatch on `NDArray`: 10*20 = 200 /= 10*21 = 210.
    expect_build_error(
        "nd_err_list_reshape_size",
        &[],
        r#"import data/array/nd
bad: NDArray [(10, Int32), (20, Int32)] -> Option (NDArray [(10, Int32), (21, Int32)])
bad a = ndarray-reshape a (DWAxis 10 (DWAxis 21 DWEmpty))
main: Int
main = 0
"#,
        &["200", "210"],
    );

    // 3. Kind error: passing `[10, 20]` (`List Nat`) where `List (Nat, Type)` is required.
    expect_build_error(
        "nd_err_kind_list_nat_not_pair",
        &[],
        r#"import data/array/nd
bad: NDArray [10, 20] -> Nat
bad a = ndarray-size a
main: Int
main = 0
"#,
        &["numeral", "expected"],
    );

    // 4. Kind error: swapped tuple component kinds `[(Int32, 10)]` instead of `[(10, Int32)]`.
    expect_build_error(
        "nd_err_kind_swapped_tuple",
        &[],
        r#"import data/array/nd
bad: NDArray [(Int32, 10)] -> Nat
bad a = ndarray-size a
main: Int
main = 0
"#,
        &["index"],
    );

    // 5. Kind error: passing a plain type `Int32` where `List (Nat, Type)` is expected.
    expect_build_error(
        "nd_err_kind_plain_type",
        &[],
        r#"import data/array/nd
bad: NDArray Int32 -> Nat
bad a = ndarray-size a
main: Int
main = 0
"#,
        &["not a promoted value"],
    );

    // 6. Kind error: wrong promoted data constructor (`Some 1` where `Layout` is expected).
    expect_build_error(
        "nd_err_kind_wrong_ctor",
        &[],
        r#"import data/core
data Layout
  | RowMajor: Layout
  | ColMajor: Layout
data Tagged (l: Layout)
  | MkTagged: Tagged l
bad: Tagged (Some 1) -> Int
bad _ = 0
main: Int
main = 0
"#,
        &["promoted constructor", "expected"],
    );
}

/// A record literal of a higher-kinded record checks its fields at the
/// expected instantiation, as the positional constructor does: at
/// `R ResultCtx` the field type `Col ResultCtx (ColSpec NotNull w I32)`
/// reduces to `I32`, so `R { a = 7 }` checks like `R 7`.
#[test]
fn a_record_literal_checks_fields_at_the_expected_context() {
    run_cinch(
        "hkd_record_literal",
        &[],
        r#"
data Nullity
  | NotNull
  | Null

data WritePolicy
  | RequiredWrite
  | DefaultWrite

data ColSpec (n: Nullity) (w: WritePolicy) (a: Type)
  | MkColSpec

data ResultCtx | ResultCtx

data WriteCtx s | WriteCtx

type family Col (ctx: Type) (cs: Type): Type {
  Col ResultCtx (ColSpec NotNull w a) = a;
  Col ResultCtx (ColSpec Null w a) = Option a;
  Col (WriteCtx s) (ColSpec n w a) = Unit
}

data R ctx = { a: Col ctx (ColSpec NotNull RequiredWrite I32), b: Col ctx (ColSpec Null DefaultWrite I32) }

by-field: R ResultCtx
by-field = R { a = 7, b = Some 2 }

positional: R ResultCtx
positional = R 7 (Some 2)

written: R (WriteCtx Int)
written = R { a = (), b = () }

main: Int
main = case by-field of
  R { a = x, b = _ } -> case positional of
    R { a = y, b = _ } -> if x == y then 0 else 1
"#,
    );
}
