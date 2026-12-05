//! Datatype-generic programming (`Data.Generic`) and `deriving (...)` / `#[derive(...)]`
//! integration tests. Routed through `common::run_executable`, `common::build_executable`,
//! and `common::check_diagnostics` so every test runs identically on both the Rust seed
//! and the self-hosted Stage 3 compiler.

mod common;

use cinch::driver::Package;
use std::path::PathBuf;
use std::process::Command;

const STDLIB_PKG: &str = include_str!("../prelude/.cinchpkg");
const GENERIC_SRC: &str = include_str!("../prelude/Data/Generic.cinch");
const SCIENTIFIC_SRC: &str = include_str!("../prelude/Data/Scientific.cinch");
const ARRAY_SRC: &str = include_str!("../prelude/Data/Array.cinch");
const BASE64_ENC_SRC: &str = include_str!("../prelude/Text/Base64/Encoding.cinch");
const JSON_TYPES_SRC: &str = include_str!("../prelude/Text/Json/Types.cinch");
const JSON_GENERIC_SRC: &str = include_str!("../prelude/Text/Json/Generic.cinch");
const JSON_AESON_SRC: &str = include_str!("../prelude/Text/Json/Aeson.cinch");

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
    std::fs::create_dir_all(&dir).expect("temp project dir");
    for (fname, src) in [
        ("Data.Generic.cinch", GENERIC_SRC),
        ("Data.Scientific.cinch", SCIENTIFIC_SRC),
        ("Data.Array.cinch", ARRAY_SRC),
        ("Text.Base64.Encoding.cinch", BASE64_ENC_SRC),
        ("Text.Json.Types.cinch", JSON_TYPES_SRC),
        ("Text.Json.Generic.cinch", JSON_GENERIC_SRC),
        ("Text.Json.Aeson.cinch", JSON_AESON_SRC),
    ] {
        std::fs::write(dir.join(fname), src).unwrap_or_else(|e| panic!("write {fname}: {e}"));
    }
    for (fname, src) in files {
        std::fs::write(dir.join(fname), src).unwrap_or_else(|e| panic!("write {fname}: {e}"));
    }
    dir
}

fn run_ok(name: &str, files: &[(&str, &str)]) {
    let dir = write_project(name, files);
    let code = common::run_executable(&dir, "main.cinch")
        .unwrap_or_else(|e| panic!("{name}: compilation/run failed: {e}"));
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(code, 0, "{name}: expected exit 0, got {code}");
}

#[test]
fn stdlib_manifest_registers_generic_and_aeson_modules() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/.cinchpkg");
    for name in [
        "Data.Generic",
        "Data.Scientific",
        "Text.Json.Types",
        "Text.Json.Generic",
        "Text.Json.Aeson",
    ] {
        pkg.modules
            .iter()
            .find(|m| m.name == name)
            .unwrap_or_else(|| panic!("{name} missing from seed/prelude/.cinchpkg modules"));
        assert!(
            pkg.order.iter().any(|m| m == name),
            "{name} missing from seed/prelude/.cinchpkg order"
        );
    }
}

#[test]
fn deriving_positions_and_attribute_forms() {
    let main = r#"
module Main where
  import Data.Generic
  import Text.Show

  -- 1. `deriving (...)` inside `where` block
  record InsideRec where
    x :: Int
    y :: String
    deriving (Generic, Eq, Show)

  -- 2. `deriving (...)` before `where`
  record BeforeRec deriving (Generic, Eq) where
    flag :: Bool

  -- 3. `deriving (...)` after closing brace
  data AfterData where { A :: AfterData; B :: Int -> AfterData } deriving (Generic, Eq, Show)

  -- 4. `deriving (...)` on next line after layout block
  data NextLineData where
    NOne :: NextLineData
    NTwo :: String -> NextLineData
  deriving (Generic, Eq)

  -- 5. Single class without parens
  data BareSingle where
    BS :: Int -> BareSingle
    deriving Generic

  -- 6. `#[derive(...)]` attribute
  #[derive(Generic, Eq, Show)]
  record AttrRec where
    label :: String
    count :: Nat

  -- 7. `#[repr(transparent)]` stacked with `#[derive(...)]` (both orders)
  #[repr(transparent)]
  #[derive(Generic, Eq)]
  record UserId where
    raw-id :: Int

  #[derive(Generic, Eq)]
  #[repr(transparent)]
  record Token where
    raw-token :: I64

  check-is-newtype :: forall d f. using (dt :: Datatype d) => M1 D d f -> Bool
  check-is-newtype m = is-newtype (m1-proxy m)

  check-datatype-name :: forall d f. using (dt :: Datatype d) => M1 D d f -> String
  check-datatype-name m = datatype-name (m1-proxy m)

  check-module-name :: forall d f. using (dt :: Datatype d) => M1 D d f -> String
  check-module-name m = module-name (m1-proxy m)

  roundtrip-generic :: forall a. using (g :: Generic a) => a -> a
  roundtrip-generic x = generic-to (generic-from x)

  main :: Int
  main =
    let r1 = InsideRec { x = 7, y = "hi" } in
    let r2 = InsideRec { x = 7, y = "hi" } in
    let r3 = InsideRec { x = 8, y = "hi" } in
    if not (r1 == r2) then 1
    else if r1 == r3 then 2
    else if show r1 /= "InsideRec { x = 7, y = hi }" then 3
    else if BeforeRec { flag = True } /= BeforeRec { flag = True } then 4
    else if BeforeRec { flag = True } == BeforeRec { flag = False } then 5
    else if B 42 /= B 42 || A == B 42 then 6
    else if show (B 42) /= "B 42" || show A /= "A" then 7
    else if NTwo "ok" /= NTwo "ok" || NOne == NTwo "ok" then 8
    else case roundtrip-generic (BS 9) of
      BS n ->
        if n /= 9 then 9
        else
          let a1 = AttrRec { label = "k", count = 3 } in
          if a1 /= AttrRec { label = "k", count = 3 } then 10
          else if show a1 /= "AttrRec { label = k, count = 3 }" then 11
          else
            let uid = UserId { raw-id = 99 } in
            let tok = Token { raw-token = 777 } in
            if not (check-is-newtype (generic-from uid)) then 12
            else if not (check-is-newtype (generic-from tok)) then 13
            else if check-is-newtype (generic-from r1) then 14
            else if check-datatype-name (generic-from uid) /= "UserId" then 15
            else if check-module-name (generic-from uid) /= "Main" then 16
            else 0
"#;
    run_ok("deriving_positions_and_attribute_forms", &[("main.cinch", main)]);
}

#[test]
fn generic_shapes_empty_wide_polymorphic_phantom_recursive() {
    let main = r#"
module Main where
  import Data.Generic
  import Text.Show

  -- Empty 0-constructor ADT
  data Empty where {}
    deriving (Generic, Eq)

  -- 0-field record
  record UnitRec where {}
    deriving (Generic, Eq, Show)

  -- Wide 12-field record (tests balanced Prod tree + raised dictionary resolution depth)
  record Wide12 where
    f01 :: Int
    f02 :: Int
    f03 :: Int
    f04 :: Int
    f05 :: Int
    f06 :: Int
    f07 :: Int
    f08 :: Int
    f09 :: Int
    f10 :: Int
    f11 :: Int
    f12 :: Int
    deriving (Generic, Eq)

  -- 6-constructor enum (tests balanced Sum tree)
  data Weekday where
    Mon :: Weekday
    Tue :: Weekday
    Wed :: Weekday
    Thu :: Weekday
    Fri :: Weekday
    Sat :: Weekday
    deriving (Generic, Eq, Show)

  -- Polymorphic + phantom type parameter (phantom `tag` must NOT require Eq/Show!)
  data NoEqMarker where
    NoEqMarker :: NoEqMarker

  record Tagged tag a where
    payload :: a
    deriving (Generic, Eq, Show)

  -- Recursive polymorphic ADT
  data Tree a where
    Leaf :: a -> Tree a
    Branch :: Tree a -> Tree a -> Tree a
    deriving (Generic, Eq, Show)

  default-tag-str :: String
  default-tag-str = "default-tag"

  -- Custom DeriveAnyClass class with default method
  signature TagName a where
    tag-name :: a -> String
    tag-name x = default-tag-str

  data CustomItem where
    CustomItem :: CustomItem
    deriving (TagName)

  roundtrip-generic :: forall a. using (g :: Generic a) => a -> a
  roundtrip-generic x = generic-to (generic-from x)

  main :: Int
  main =
    let u1 = UnitRec in
    let u2 = roundtrip-generic u1 in
    if u1 /= u2 then 1
    else
      let w1 = Wide12 { f01 = 1, f02 = 2, f03 = 3, f04 = 4, f05 = 5, f06 = 6, f07 = 7, f08 = 8, f09 = 9, f10 = 10, f11 = 11, f12 = 12 } in
      let w2 = roundtrip-generic w1 in
      let w3 = Wide12 { f01 = 1, f02 = 2, f03 = 3, f04 = 4, f05 = 5, f06 = 6, f07 = 7, f08 = 8, f09 = 9, f10 = 10, f11 = 11, f12 = 99 } in
      if w1 /= w2 then 2
      else if w1 == w3 then 3
      else if Mon /= Mon || Mon == Sat || show Thu /= "Thu" then 4
      else
        let t1 = (Tagged { payload = 42 } :: Tagged NoEqMarker Int) in
        let t2 = (Tagged { payload = 42 } :: Tagged NoEqMarker Int) in
        let t3 = (Tagged { payload = 43 } :: Tagged NoEqMarker Int) in
        if t1 /= t2 || t1 == t3 then 5
        else if show t1 /= "Tagged { payload = 42 }" then 6
        else
          let tr1 = Branch (Leaf 1) (Branch (Leaf 2) (Leaf 3)) in
          let tr2 = roundtrip-generic tr1 in
          let tr3 = Branch (Leaf 1) (Branch (Leaf 2) (Leaf 4)) in
          if tr1 /= tr2 || tr1 == tr3 then 7
          else if tag-name CustomItem /= "default-tag" then 8
          else 0
"#;
    run_ok("generic_shapes", &[("main.cinch", main)]);
}

#[test]
fn cross_module_generic_auto_exports_metadata_tags() {
    let model = r#"
module Model where
  export Account, Status, Active, Suspended

  data Status where
    Active :: Status
    Suspended :: String -> Status
    deriving (Generic, ToJSON, FromJSON, Eq, Show)

  record Account where
    user-name :: String
    status :: Status
    balance :: I64
    deriving (Generic, ToJSON, FromJSON, Eq)
"#;
    let main = r#"
module Main where
  import Model
  import Text.Json.Aeson

  decode-account :: Bytes -> Result String Account
  decode-account bs = either-decode bs

  main :: Int
  main =
    let a = Account { user-name = "ada", status = Suspended "review", balance = 500 } in
    let opts = with-field-label-modifier kebab-to-camel default-options in
    let v = generic-to-json opts a in
    case parse-either (generic-parse-json opts) v of
      Err _ -> 1
      Ok (a2 :: Account) ->
        if a /= a2 then 2
        else case decode-account (encode a) of
          Ok a3 -> if a == a3 then 0 else 3
          Err _ -> 4
"#;
    // Note: avoid pattern type annotation in Main
    let main_clean = main.replace("Ok (a2 :: Account)", "Ok a2");
    let dir = write_project(
        "cross_module_generic",
        &[("Model.cinch", model), ("main.cinch", &main_clean)],
    );
    let exe = common::build_executable(&dir, "main.cinch", "cross_mod_exe")
        .unwrap_or_else(|e| panic!("cross_module_generic build failed: {e}"));
    let output = Command::new(&exe)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .output()
        .expect("run cross_mod_exe");
    let stderr = String::from_utf8_lossy(&output.stderr);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        output.status.success(),
        "cross_module_generic exited {:?}, stderr:\n{stderr}",
        output.status.code()
    );
    assert!(
        stderr.contains("leaked=0"),
        "expected leaked=0 in stderr, got:\n{stderr}"
    );
}

#[test]
fn deriving_rejects_erased_fields_gadts_and_non_type_decls() {
    let erased_rec = r#"
module Main where
  record BadRec where
    val :: Int
    erased proof-field :: Int
    deriving (Generic)

  main :: Int
  main = 0
"#;
    let dir1 = write_project("neg_erased", &[("main.cinch", erased_rec)]);
    let res1 = common::check_diagnostics(&dir1, "main.cinch");
    let _ = std::fs::remove_dir_all(&dir1);
    assert!(
        res1.is_err(),
        "expected deriving (Generic) on erased record field to fail"
    );

    let gadt_src = r#"
module Main where
  data BadGadt a where
    IntCase :: Int -> BadGadt Int
    deriving (Generic)

  main :: Int
  main = 0
"#;
    let dir2 = write_project("neg_gadt", &[("main.cinch", gadt_src)]);
    let res2 = common::check_diagnostics(&dir2, "main.cinch");
    let _ = std::fs::remove_dir_all(&dir2);
    assert!(
        res2.is_err(),
        "expected deriving (Generic) on GADT constructor to fail"
    );

    let bad_attr = r#"
module Main where
  #[derive(Generic)]
  foo :: Int
  foo = 1

  main :: Int
  main = foo
"#;
    let dir3 = write_project("neg_attr_fn", &[("main.cinch", bad_attr)]);
    let res3 = common::check_diagnostics(&dir3, "main.cinch");
    let _ = std::fs::remove_dir_all(&dir3);
    assert!(
        res3.is_err(),
        "expected #[derive(Generic)] on function to fail"
    );
}
