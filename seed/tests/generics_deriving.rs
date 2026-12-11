//! `deriving (...)` and `#[derive(...)]` with the built-in derivers
//! (`Generic`, `Eq`, `Show`, `ToJSON`, `FromJSON`), flat `data/generic`
//! (`DatatypeInfo`), and staged compile-time reflection
//! (`Syntax.reifyType` + `Syntax.parseDeclarations`) integration tests.
//! Routed through `common::run_executable`, `common::build_executable`,
//! and `common::check_diagnostics` so every test runs identically on both
//! the Rust seed and the self-hosted Stage 3 compiler. The base modules a
//! program imports (or a deriver's declarations import) load on demand
//! from the toolchain's base, so a project holds only its own sources.

mod common;

use cinch::driver::Package;
use std::path::PathBuf;
use std::process::Command;

const STDLIB_PKG: &str = include_str!("../prelude/package.toml");

fn write_project(name: &str, files: &[(&str, &str)]) -> PathBuf {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "cinch_generics_deriving_{}_{}_{}",
        name,
        std::process::id(),
        n
    ));
    let _ = std::fs::remove_dir_all(&dir);
    for (fname, src) in files {
        let path = dir.join(fname);
        let parent = path.parent().expect("a project file has a directory");
        std::fs::create_dir_all(parent).unwrap_or_else(|e| panic!("mkdir for {fname}: {e}"));
        std::fs::write(&path, src).unwrap_or_else(|e| panic!("write {fname}: {e}"));
    }
    dir
}

fn run_code(name: &str, files: &[(&str, &str)]) -> i32 {
    let dir = write_project(name, files);
    let code = common::run_executable(&dir, "main.cinch")
        .unwrap_or_else(|e| panic!("{name}: compilation/run failed: {e}"));
    let _ = std::fs::remove_dir_all(&dir);
    code
}

fn run_ok(name: &str, files: &[(&str, &str)]) {
    assert_eq!(run_code(name, files), 0, "{name}: expected exit 0");
}

#[test]
fn stdlib_manifest_registers_generic_and_aeson_modules() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/package.toml");
    for name in [
        "data/generic",
        "data/scientific",
        "text/json/types",
        "text/json/generic",
        "text/json/aeson",
    ] {
        pkg.modules
            .iter()
            .find(|m| m.name == name)
            .unwrap_or_else(|| panic!("{name} missing from seed/prelude/package.toml modules"));
    }
}

/// The built-in `Show` and `Eq` derivers on an enumeration, a record and a
/// parameterised type: the program compares what `show` returns and what
/// `==` answers, so a missing or wrong instance fails the exit code. The
/// `Show` deriver's declarations import `text/show` under an alias the
/// module never wrote; their instance resolves through that import.
#[test]
fn derived_show_and_eq_run_on_enum_record_and_parameterised_types() {
    let main = r#"
import text/show (show)

data Color | Red: Color | Green: Color
  deriving (Eq, Show)

data Point = { x: Int, y: Int }
  deriving (Eq, Show)

data Pair a | Pair: a -> a -> Pair a
  deriving (Eq, Show)

main: Int
main =
  if not (show Red == "Red" && show Green == "Green") then 1
  else if not (Red == Red && not (Red == Green)) then 2
  else if not (show (Point 1 2) == "Point { x = 1, y = 2 }") then 3
  else if not (Point 1 2 == Point 1 2 && not (Point 1 2 == Point 2 1)) then 4
  else if not (show (Pair 1 2) == "(Pair 1 2)" && show (Pair Red Green) == "(Pair Red Green)") then 5
  else if not (Pair 1 2 == Pair 1 2 && not (Pair Red Red == Pair Red Green)) then 6
  else 42
"#;
    assert_eq!(run_code("derived_show_and_eq", &[("main.cinch", main)]), 42);
}

/// A deriver whose declarations import a base module the program never
/// names loads that module: `deriving (Generic)` needs `data/generic`
/// although the module imports nothing.
#[test]
fn a_derivers_import_loads_a_base_module_the_program_does_not_import() {
    let main = r#"
data Color | Red: Color | Green: Color
  deriving (Generic)

#[derive(Generic)]
data Point = { x: Int, y: Int }

main: Int
main = 0
"#;
    run_ok("deriver_loads_base_module", &[("main.cinch", main)]);
}

#[test]
fn deriving_positions_and_attribute_forms() {
    let main = r#"
import data/generic
import text/show (show)

-- 1. `deriving (...)` after a record's closing brace
data InsideRec = { x: Int, y: String }
  deriving (Generic, Eq, Show)

-- 2. `deriving` before the body
data BeforeRec deriving Eq = { flag: Bool }

-- 3. `deriving (...)` before the constructors
data AfterData deriving (Generic, Eq, Show)
  | A: AfterData
  | B: Int -> AfterData

-- 4. `deriving (...)` after the constructors
data NextLineData
  | NOne: NextLineData
  | NTwo: String -> NextLineData
  deriving (Eq, Show)

-- 5. A single class without parentheses
data BareSingle
  | BS: Int -> BareSingle
  deriving Generic

-- 6. The `#[derive(...)]` attribute
#[derive(Generic, Eq, Show)]
data AttrRec = { label: String, count: Nat }

-- 7. `#[repr(transparent)]` stacked with `#[derive(...)]`, both orders
#[repr(transparent)]
#[derive(Generic, Eq)]
data UserId = { raw-id: Int }

#[derive(Generic, Eq)]
#[repr(transparent)]
data Token = { raw-token: I64 }

main: Int
main =
  let r1 = InsideRec { x = 7, y = "hi" } in
  let r2 = InsideRec { x = 7, y = "hi" } in
  let r3 = InsideRec { x = 8, y = "hi" } in
  if not (r1 == r2) then 1
  else if r1 == r3 then 2
  else if show r1 /= "InsideRec { x = 7, y = hi }" then 3
  else if not (BeforeRec { flag = True } == BeforeRec { flag = True }) then 4
  else if BeforeRec { flag = True } == BeforeRec { flag = False } then 5
  else if not (B 42 == B 42) || A == B 42 then 6
  else if show (B 42) /= "(B 42)" || show A /= "A" then 7
  else if not (NTwo "ok" == NTwo "ok") || NOne == NTwo "ok" then 8
  else if datatype-name (Proxy: Proxy BareSingle) /= "BareSingle" then 9
  else
    let a1 = AttrRec { label = "k", count = 3 } in
    if not (a1 == AttrRec { label = "k", count = 3 }) then 10
    else if show a1 /= "AttrRec { label = k, count = 3 }" then 11
    else if not (datatype-is-newtype (Proxy: Proxy UserId)) then 12
    else if not (datatype-is-newtype (Proxy: Proxy Token)) then 13
    else if datatype-is-newtype (Proxy: Proxy InsideRec) then 14
    else if datatype-name (Proxy: Proxy UserId) /= "UserId" then 15
    else if datatype-module (Proxy: Proxy UserId) /= "main" then 16
    else if ctor-count (Proxy: Proxy AfterData) /= 2 then 17
    else if not (datatype-is-record (Proxy: Proxy InsideRec)) then 18
    else if datatype-is-record (Proxy: Proxy AfterData) then 19
    else 0
"#;
    run_ok("deriving_positions_and_attribute_forms", &[("main.cinch", main)]);
}

#[test]
fn flat_deriving_wide_40_fields_and_24_ctors_plus_shapes() {
    let mut fields = Vec::with_capacity(40);
    let mut init_a = Vec::with_capacity(40);
    let mut init_b = Vec::with_capacity(40);
    for i in 1..=40 {
        fields.push(format!("f{i:02}: Int"));
        init_a.push(format!("f{i:02} = {i}"));
        init_b.push(format!("f{i:02} = {}", if i == 40 { 999 } else { i }));
    }
    let (fields, init_a, init_b) = (fields.join(", "), init_a.join(", "), init_b.join(", "));

    let mut sum_ctors = String::new();
    for i in 1..=24 {
        sum_ctors.push_str(&match i % 3 {
            0 => format!("  | S{i:02}: WideSum24\n"),
            1 => format!("  | S{i:02}: Int -> WideSum24\n"),
            _ => format!("  | S{i:02}: Int -> String -> WideSum24\n"),
        });
    }

    let main = format!(
        r#"
import data/generic
import text/show (show)

-- A type with no constructors
data Empty
  deriving (Generic, Eq, Show)

-- A record with no fields
data UnitRec = {{}}
  deriving (Generic, Eq, Show)

-- 40 fields: one flat instance, no representation tree
data Wide40 = {{ {fields} }}
  deriving (Generic, Eq, Show)

-- 24 constructors
data WideSum24
{sum_ctors}  deriving (Generic, Eq, Show)

-- The phantom `p` needs no instance
data NoEq
  | NoEq: NoEq

data Tagged p a = {{ val: a }}
  deriving (Generic, Eq, Show)

-- A recursive type
data Tree a
  | Leaf: Tree a
  | Branch: Tree a -> a -> Tree a -> Tree a
  deriving (Generic, Eq, Show)

main: Int
main =
  let w1 = Wide40 {{ {init_a} }} in
  let w2 = Wide40 {{ {init_a} }} in
  let w3 = Wide40 {{ {init_b} }} in
  if not (w1 == w2) || w1 == w3 then 1
  else if ctor-count (Proxy: Proxy WideSum24) /= 24 then 2
  else if ctor-count (Proxy: Proxy Empty) /= 0 then 3
  else if not (UnitRec {{}} == UnitRec {{}}) || show (UnitRec {{}}) /= "UnitRec {{}}" then 4
  else if not (S23 77 "hi" == S23 77 "hi") || S23 77 "hi" == S23 77 "ho" || S24 == S21 then 5
  else if show (S23 77 "hi") /= "(S23 77 hi)" || show S24 /= "S24" then 6
  else if not ((Tagged {{ val = 5 }}: Tagged NoEq Int) == (Tagged {{ val = 5 }}: Tagged NoEq Int)) then 7
  else if show (Tagged {{ val = 5 }}: Tagged NoEq Int) /= "Tagged {{ val = 5 }}" then 8
  else
    let tr = Branch (Branch Leaf 1 Leaf) 2 (Branch Leaf 3 Leaf) in
    if not (tr == Branch (Branch Leaf 1 Leaf) 2 (Branch Leaf 3 Leaf)) || tr == Branch Leaf 2 Leaf then 9
    else if show (Branch Leaf 1 Leaf) /= "(Branch Leaf 1 Leaf)" then 10
    else 0
"#
    );
    let dir = write_project("flat_wide_40_and_24", &[("main.cinch", &main)]);
    let exe = common::build_executable(&dir, "main.cinch", "flat_wide_exe")
        .unwrap_or_else(|e| panic!("flat_wide_40_and_24 build failed: {e}"));
    let output = Command::new(&exe)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .output()
        .expect("run flat_wide_exe");
    let stderr = String::from_utf8_lossy(&output.stderr);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        output.status.success(),
        "flat_wide_40_and_24 exited {:?}, stderr:\n{stderr}",
        output.status.code()
    );
    assert!(
        stderr.contains("leaked=0"),
        "expected leaked=0 in stderr, got:\n{stderr}"
    );
}

/// Instances derived in one module serve another: `Generic` records the
/// defining module, and `Eq` and `Show` answer for the imported types.
#[test]
fn cross_module_deriving_works_cleanly() {
    let models = r#"
export Point, Shape, Circle, Rect

data Point = { coord-x: Int, coord-y: Int }
  deriving (Generic, Eq, Show)

data Shape
  | Circle: Int -> Shape
  | Rect: Point -> Point -> Shape
  deriving (Generic, Eq, Show)
"#;
    let main = r#"
import data/generic
import text/show (show)
import Models

main: Int
main =
  let p = Point { coord-x = 3, coord-y = 4 } in
  let s = Rect p (Point { coord-x = 10, coord-y = 20 }) in
  if datatype-module (Proxy: Proxy Point) /= "Models" then 1
  else if show p /= "Point { coord-x = 3, coord-y = 4 }" then 2
  else if not (s == Rect p (Point { coord-x = 10, coord-y = 20 })) || s == Circle 3 then 3
  else if show (Circle 3) /= "(Circle 3)" then 4
  else 0
"#;
    run_ok(
        "cross_module_deriving",
        &[("Models.cinch", models), ("main.cinch", main)],
    );
}

/// The JSON derivers across modules, with `#[json(...)]` options.
#[test]
fn cross_module_json_deriving_round_trips() {
    let models = r#"
import text/json/aeson

export Point, Shape, Circle, Rect

#[json(field_label = "snake_case")]
data Point = { coord-x: Int, coord-y: Int }
  deriving (Generic, Eq, Show, ToJSON, FromJSON)

#[json(sum = "object_with_single_field")]
data Shape
  | Circle: Int -> Shape
  | Rect: Point -> Point -> Shape
  deriving (Generic, Eq, Show, ToJSON, FromJSON)
"#;
    let main = r#"
import data/generic
import text/json/aeson
import Models

main: Int
main =
  let p = Point { coord-x = 3, coord-y = 4 } in
  let s = Rect p (Point { coord-x = 10, coord-y = 20 }) in
  if datatype-module (Proxy: Proxy Point) /= "Models" then 1
  else if encode-string p /= "{\"coord_x\":3,\"coord_y\":4}" then 2
  else case (either-decode (encode s): Result String Shape) of
    Err _ -> 3
    Ok s2 -> if s == s2 then 0 else 4
"#;
    run_ok(
        "cross_module_json_deriving",
        &[("Models.cinch", models), ("main.cinch", main)],
    );
}

#[test]
fn staged_reify_type_and_parse_declarations_custom_deriver() {
    let main = r#"
import text/json/aeson

data Account = {
  acct-id: Int,
  acct-owner: String,
  acct-note: Option String,

}
data Status
  | Active: Status
  | Paused: String -> Status

#[repr(transparent)]
data AccountKey = {
  raw-key: Int,

}
signature Describe a
  describe: a -> String

stage count-ctors: List ReifiedCtor -> Nat
stage count-ctors cs = case cs of
  [] -> 0
  _ : rest -> 1 + count-ctors rest

stage count-fields: List ReifiedField -> Nat
stage count-fields fs = case fs of
  [] -> 0
  _ : rest -> 1 + count-fields rest

stage join-field-names: List ReifiedField -> String
stage join-field-names fs = case fs of
  [] -> ""
  (ReifiedField opt-name fty _) : rest ->
    let label = case opt-name of Some n -> n; None -> "_" in
    let item = strAppend label (strAppend ":" fty) in
    case rest of
      [] -> item
      _ -> strAppend item (strAppend "," (join-field-names rest))

stage derive-describe: Name -> Declarations
stage derive-describe tname =
  case Syntax.reifyType tname of
    ReifiedType dt-name dt-mod is-rec is-nt params ctors ->
      let kind = if is-nt then "newtype" else if is-rec then "record" else "data" in
      let nctors = natStr (count-ctors ctors) in
      let fields-summary = (case ctors of
            (ReifiedCtor _ _ _ fs) : _ -> join-field-names fs
            [] -> "") in
      let desc = strAppend kind (strAppend ":" (strAppend dt-mod (strAppend "." (strAppend dt-name (strAppend ":" (strAppend nctors (strAppend ":" fields-summary))))))) in
      let src = strAppend "implicit instance Describe_" (strAppend dt-name
        (strAppend " :: Describe " (strAppend dt-name
        (strAppend " where\n  describe _ = \"" (strAppend desc "\""))))) in
      Syntax.parseDeclarations src

stage derive-prefixed-record-json: String -> Name -> Declarations
stage derive-prefixed-record-json prefix tname =
  case Syntax.reifyType tname of
    ReifiedType dt-name _ _ _ _ ctors ->
      case ctors of
        (ReifiedCtor cname _ _ fs) : _ ->
          let n = count-fields fs in
          let pat-vars = make-vars "__f" 0 n in
          let pairs = make-pairs prefix fs 0 in
          let src = strAppend "encode-prefixed-" (strAppend dt-name
            (strAppend " :: " (strAppend dt-name
            (strAppend " -> String\nencode-prefixed-" (strAppend dt-name
            (strAppend " x = case x of " (strAppend cname (strAppend pat-vars
            (strAppend " -> encode-string (object [" (strAppend pairs "])")))))))))) in
          Syntax.parseDeclarations src
        [] -> Syntax.emptyDeclarations

stage make-vars: String -> Nat -> Nat -> String
stage make-vars pfx idx total =
  if idx >= total then ""
  else strAppend " " (strAppend pfx (strAppend (natStr idx) (make-vars pfx (idx + 1) total)))

stage make-pairs: String -> List ReifiedField -> Nat -> String
stage make-pairs prefix fs idx = case fs of
  [] -> ""
  (ReifiedField opt-name _ _) : rest ->
    let fname = case opt-name of Some n -> n; None -> "_" in
    let entry = strAppend "\"" (strAppend prefix (strAppend fname (strAppend "\" := __f" (natStr idx)))) in
    case rest of
      [] -> entry
      _ -> strAppend entry (strAppend ", " (make-pairs prefix rest (idx + 1)))

generate do
  emit (derive-describe (sym-to-name 'Account))
  emit (derive-describe (sym-to-name 'Status))
  emit (derive-describe (sym-to-name 'AccountKey))
  emit (derive-prefixed-record-json "x_" (sym-to-name 'Account))

main: Int
main =
  let a = Account { acct-id = 7, acct-owner = "ian", acct-note = None } in
  let d-acct = describe a in
  let d-stat = describe Active in
  let d-key = describe (AccountKey { raw-key = 1 }) in
  if d-acct /= "record:Main.Account:1:acct-id:Int,acct-owner:String,acct-note:Option String" then 1
  else if d-stat /= "data:Main.Status:2:" then 2
  else if d-key /= "newtype:Main.AccountKey:1:raw-key:Int" then 3
  else
    let encoded = encode-prefixed-Account a in
    case decode-value-string encoded of
      Err _ -> 4
      Ok (VObject o) ->
        case (object-lookup "x_acct-id" o, object-lookup "x_acct-owner" o, object-lookup "x_acct-note" o) of
          (Some (VNumber _), Some (VString "ian"), Some VNull) -> 0
          _ -> 5
      Ok _ -> 6
"#;
    run_ok(
        "staged_reify_type_and_parse_declarations_custom_deriver",
        &[("main.cinch", main)],
    );
}

/// Each refusal names what the deriver cannot do, not a parse error.
#[test]
fn deriving_negative_diagnostics() {
    let cases: &[(&str, &str, &str)] = &[
        (
            "gadt_rejected",
            r#"
data Expr a
  | LitInt: Int -> Expr Int
  | LitBool: Bool -> Expr Bool
  deriving (Generic)
main: Int
main = 0
"#,
            "must return Expr applied to its parameters",
        ),
        (
            "erased_record_field_rejected",
            r#"
data WithErased = { erased proof: Eq 3 3, val: Int }
  deriving (Generic)
main: Int
main = 0
"#,
            "cannot derive for record `WithErased` with erased field `proof`",
        ),
        (
            "derive_attr_on_function_rejected",
            r#"
#[derive(Generic)]
f: Int -> Int
f x = x
main: Int
main = f 0
"#,
            "`#[derive(...)]` attaches to a `data` or `record` declaration",
        ),
        (
            "signature_without_deriver_rejected",
            r#"
signature TagClass a
  tag-val: a -> Int
  tag-val _ = 123

data CustomTagged
  | CT: Int -> CustomTagged
  deriving (TagClass)
main: Int
main = 0
"#,
            "E-META-UNHANDLED-DERIVE",
        ),
    ];

    for (name, src, expected) in cases {
        let dir = write_project(name, &[("main.cinch", src)]);
        let diags = common::check_diagnostics(&dir, "main.cinch");
        let _ = std::fs::remove_dir_all(&dir);
        let err = diags.expect_err(&format!("{name}: expected a compile-time error"));
        assert!(err.contains(expected), "{name}: expected `{expected}` in:\n{err}");
    }
}

/// `#[json(...)]` is checked where it is attached: a type's options and a
/// field's, each refusal naming the option or the position.
#[test]
fn json_attr_negative_diagnostics() {
    let cases: &[(&str, &str, &str)] = &[
        (
            "json_attr_on_function_rejected",
            r#"
#[json(omit_nothing)]
f: Int -> Int
f x = x
main: Int
main = f 0
"#,
            "`#[json(...)]` attaches to a `data` or `record` declaration or to a record field",
        ),
        (
            "json_attr_unknown_option_rejected",
            r#"
#[json(bogus_option = true)]
data Bad = { x: Int }
  deriving (ToJSON)
main: Int
main = 0
"#,
            "unknown option `bogus_option` in `#[json(...)]`",
        ),
        (
            "json_attr_invalid_sum_mode_rejected",
            r#"
#[json(sum = "not_a_mode")]
data BadSum
  | A: BadSum
  | B: Int -> BadSum
  deriving (ToJSON)
main: Int
main = 0
"#,
            "unknown `sum` mode `not_a_mode` in `#[json(...)]`",
        ),
        (
            "json_field_option_rejected",
            r#"
data Renamed = {
  #[json(rename = "x")]
  a: Int,
}
main: Int
main = 0
"#,
            "unknown field option `rename = \"x\"` in `#[json(...)]` (a record field takes `flatten`)",
        ),
        (
            "json_flatten_on_type_rejected",
            r#"
#[json(flatten)]
data Flat = { a: Int }
main: Int
main = 0
"#,
            "unknown option `flatten` in `#[json(...)]`",
        ),
    ];

    for (name, src, expected) in cases {
        let dir = write_project(name, &[("main.cinch", src)]);
        let diags = common::check_diagnostics(&dir, "main.cinch");
        let _ = std::fs::remove_dir_all(&dir);
        let err = diags.expect_err(&format!("{name}: expected a compile-time error"));
        assert!(err.contains(expected), "{name}: expected `{expected}` in:\n{err}");
    }
}
