//! Direct O(N) flat `deriving (...)` / `#[derive(...)]` / `#[json(...)]`,
//! flat `Data.Generic` (`DatatypeInfo`), and staged compile-time reflection
//! (`Syntax.reifyType` + `Syntax.parseDeclarations`) integration tests.
//! Routed through `common::run_executable`, `common::build_executable`,
//! and `common::check_diagnostics` so every test runs identically on both
//! the Rust seed and the self-hosted Stage 3 compiler.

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

  -- 2. `deriving (...)` before `where` (no Generic required for Eq!)
  record BeforeRec deriving Eq where
    flag :: Bool

  -- 3. `deriving (...)` after closing brace
  data AfterData where { A :: AfterData; B :: Int -> AfterData } deriving (Generic, Eq, Show)

  -- 4. `deriving (...)` on next line after layout block
  data NextLineData where
    NOne :: NextLineData
    NTwo :: String -> NextLineData
  deriving (Eq, Show)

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
    else if show (B 42) /= "(B 42)" || show A /= "A" then 7
    else if NTwo "ok" /= NTwo "ok" || NOne == NTwo "ok" then 8
    else if datatype-name (Proxy :: Proxy BareSingle) /= "BareSingle" then 9
    else
      let a1 = AttrRec { label = "k", count = 3 } in
      if a1 /= AttrRec { label = "k", count = 3 } then 10
      else if show a1 /= "AttrRec { label = k, count = 3 }" then 11
      else if not (datatype-is-newtype (Proxy :: Proxy UserId)) then 12
      else if not (datatype-is-newtype (Proxy :: Proxy Token)) then 13
      else if datatype-is-newtype (Proxy :: Proxy InsideRec) then 14
      else if datatype-name (Proxy :: Proxy UserId) /= "UserId" then 15
      else if datatype-module (Proxy :: Proxy UserId) /= "Main" then 16
      else if ctor-count (Proxy :: Proxy AfterData) /= 2 then 17
      else if not (datatype-is-record (Proxy :: Proxy InsideRec)) then 18
      else if datatype-is-record (Proxy :: Proxy AfterData) then 19
      else 0
"#;
    run_ok("deriving_positions_and_attribute_forms", &[("main.cinch", main)]);
}

#[test]
fn flat_deriving_wide_40_fields_and_24_ctors_plus_shapes() {
    let mut fields = String::new();
    let mut init_a = String::new();
    let mut init_b = String::new();
    for i in 1..=40 {
        fields.push_str(&format!("    f{i:02} :: Int\n"));
        if i > 1 {
            init_a.push_str(", ");
            init_b.push_str(", ");
        }
        init_a.push_str(&format!("f{i:02} = {i}"));
        init_b.push_str(&format!("f{i:02} = {}", if i == 40 { 999 } else { i }));
    }

    let mut sum_ctors = String::new();
    for i in 1..=24 {
        if i % 3 == 0 {
            sum_ctors.push_str(&format!("    S{i:02} :: WideSum24\n"));
        } else if i % 3 == 1 {
            sum_ctors.push_str(&format!("    S{i:02} :: Int -> WideSum24\n"));
        } else {
            sum_ctors.push_str(&format!("    S{i:02} :: Int -> String -> WideSum24\n"));
        }
    }

    let main = format!(
        r#"
module Main where
  import Data.Generic
  import Text.Show
  import Text.Json.Aeson

  -- Empty 0-constructor ADT
  data Empty where {{}}
    deriving (Generic, Eq, Show, ToJSON, FromJSON)

  -- 0-field record
  record UnitRec where {{}}
    deriving (Generic, Eq, Show, ToJSON, FromJSON)

  -- Wide 40-field record (O(N) direct flat codegen, zero M1/Prod/Rep tree)
  record Wide40 where
{fields}    deriving (Generic, Eq, Show, ToJSON, FromJSON)

  -- Wide 24-constructor sum type (O(N) direct flat codegen, zero M1/Sum/Rep tree)
  data WideSum24 where
{sum_ctors}    deriving (Generic, Eq, Show, ToJSON, FromJSON)

  -- Polymorphic + phantom parameter (phantom `p` must NOT require Eq/ToJSON/FromJSON)
  data NoEq where
    NoEq :: NoEq

  record Tagged p a where
    val :: a
    deriving (Generic, Eq, Show, ToJSON, FromJSON)

  -- Recursive ADT
  data Tree a where
    Leaf :: Tree a
    Branch :: Tree a -> a -> Tree a -> Tree a
    deriving (Generic, Eq, Show, ToJSON, FromJSON)

  -- DeriveAnyClass for user-defined signature with default method
  signature TagClass a where
    tag-val :: a -> Int
    tag-val _ = 123

  data CustomTagged where
    CT :: Int -> CustomTagged
    deriving (TagClass)

  main :: Int
  main =
    let w1 = Wide40 {{ {init_a} }} in
    let w2 = Wide40 {{ {init_a} }} in
    let w3 = Wide40 {{ {init_b} }} in
    if not (w1 == w2) || w1 == w3 then 1
    else if ctor-count (Proxy :: Proxy WideSum24) /= 24 then 2
    else if ctor-count (Proxy :: Proxy Empty) /= 0 then 3
    else if UnitRec {{}} /= UnitRec {{}} || show (UnitRec {{}}) /= "UnitRec {{}}" then 4
    else case (either-decode (encode w1) :: Result String Wide40) of
      Err _ -> 5
      Ok w1-rt ->
        if w1 /= w1-rt then 6
        else
          let s1 = S23 77 "hi" in
          let s2 = S24 in
          case (either-decode (encode s1) :: Result String WideSum24) of
            Err _ -> 7
            Ok s1-rt ->
              if s1 /= s1-rt then 8
              else case (either-decode (encode s2) :: Result String WideSum24) of
                Err _ -> 9
                Ok s2-rt ->
                  if s2 /= s2-rt then 10
                  else
                    let t1 = (Tagged {{ val = 5 }} :: Tagged NoEq Int) in
                    let t2 = (Tagged {{ val = 5 }} :: Tagged NoEq Int) in
                    if not (t1 == t2) then 11
                    else
                      let tr = Branch (Branch Leaf 1 Leaf) 2 (Branch Leaf 3 Leaf) in
                      case (either-decode (encode tr) :: Result String (Tree Int)) of
                        Err _ -> 12
                        Ok tr2 ->
                          if tr /= tr2 then 13
                          else if tag-val (CT 1) /= 123 then 14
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

#[test]
fn cross_module_deriving_works_cleanly() {
    let models = r#"
module Models where
  import Data.Generic
  import Text.Json.Aeson
  import Text.Show

  export Point, Shape, Circle, Rect

  #[json(field_label = "snake_case")]
  record Point where
    coord-x :: Int
    coord-y :: Int
    deriving (Generic, Eq, Show, ToJSON, FromJSON)

  #[json(sum = "object_with_single_field")]
  data Shape where
    Circle :: Int -> Shape
    Rect :: Point -> Point -> Shape
    deriving (Generic, Eq, Show, ToJSON, FromJSON)
"#;
    let main = r#"
module Main where
  import Data.Generic
  import Text.Json.Aeson
  import Models

  main :: Int
  main =
    let p = Point { coord-x = 3, coord-y = 4 } in
    let s = Rect p (Point { coord-x = 10, coord-y = 20 }) in
    if datatype-module (Proxy :: Proxy Point) /= "Models" then 1
    else if encode-string p /= "{\"coord_x\":3,\"coord_y\":4}" then 2
    else case (either-decode (encode s) :: Result String Shape) of
      Err _ -> 3
      Ok s2 -> if s == s2 then 0 else 4
"#;
    run_ok(
        "cross_module_deriving",
        &[("Models.cinch", models), ("main.cinch", main)],
    );
}

#[test]
fn staged_reify_type_and_parse_declarations_custom_deriver() {
    let main = r#"
module Main where
  import Text.Json.Aeson

  record Account where
    acct-id :: Int
    acct-owner :: String
    acct-note :: Option String

  data Status where
    Active :: Status
    Paused :: String -> Status

  #[repr(transparent)]
  record AccountKey where
    raw-key :: Int

  signature Describe a where
    describe :: a -> String

  signature PrefixedJson a where
    encode-prefixed :: a -> String

  stage count-ctors :: List ReifiedCtor -> Nat
  stage count-ctors cs = case cs of
    [] -> 0
    _ : rest -> 1 + count-ctors rest

  stage count-fields :: List ReifiedField -> Nat
  stage count-fields fs = case fs of
    [] -> 0
    _ : rest -> 1 + count-fields rest

  stage join-field-names :: List ReifiedField -> String
  stage join-field-names fs = case fs of
    [] -> ""
    (ReifiedField opt-name opt-head _ _ _ _) : rest ->
      let label = case opt-name of Some n -> n; None -> "_" in
      let hname = case opt-head of Some h -> h; None -> "_" in
      let item = string-concat label (string-concat ":" hname) in
      case rest of
        [] -> item
        _ -> string-concat item (string-concat "," (join-field-names rest))

  stage derive-describe :: Name -> Declarations
  stage derive-describe tname =
    case Syntax.reifyType tname of
      ReifiedType dt-name dt-mod is-rec is-nt params ctors _ ->
        let kind = if is-nt then "newtype" else if is-rec then "record" else "data" in
        let nctors = natStr (count-ctors ctors) in
        let fields-summary = (case ctors of
              (ReifiedCtor _ _ _ _ fs _) : _ -> join-field-names fs
              [] -> "") in
        let desc = string-concat kind (string-concat ":" (string-concat dt-mod (string-concat "." (string-concat dt-name (string-concat ":" (string-concat nctors (string-concat ":" fields-summary))))))) in
        let xb = Syntax.newBinding (sym-to-name 'x) in
        Syntax.instanceDecl (sym-to-name 'Describe) tname params []
          [SyntaxMethod (sym-to-name 'describe) [xb] (Syntax.strCode desc)]

  stage fresh-binds :: Nat -> List (SyntaxBinding Unit)
  stage fresh-binds n =
    if n == 0 then []
    else Syntax.newBinding (sym-to-name 'f) : fresh-binds (n - 1)

  stage bind-pats :: List (SyntaxBinding Unit) -> SyntaxPat
  stage bind-pats bs = case bs of
    [] -> SPNil
    b : rest -> SPCons (SPVar b) (bind-pats rest)

  stage make-pairs-code :: String -> List ReifiedField -> List (SyntaxBinding Unit) -> PackedCode
  stage make-pairs-code prefix fs bs = case (fs, bs) of
    ([], _) -> Syntax.refCode (sym-to-name 'Nil)
    (_, []) -> Syntax.refCode (sym-to-name 'Nil)
    ((ReifiedField opt-name _ _ _ _ _) : rest-f, b : rest-b) ->
      let fname = case opt-name of Some n -> n; None -> "_" in
      let pair-c = Syntax.applyCode (Syntax.refCode (sym-to-name 'Pair))
            [ Syntax.strCode (string-concat prefix fname)
            , Syntax.applyCode (Syntax.refCode (sym-to-name 'to-json)) [Syntax.bindRef b]
            ] in
      Syntax.applyCode (Syntax.refCode (sym-to-name 'Cons))
        [pair-c, make-pairs-code prefix rest-f rest-b]

  stage derive-prefixed-record-json :: String -> Name -> Declarations
  stage derive-prefixed-record-json prefix tname =
    case Syntax.reifyType tname of
      ReifiedType _ rt-mod _ _ params ctors _ ->
        case ctors of
          (ReifiedCtor cname _ _ _ fs _) : _ ->
            let xb = Syntax.newBinding (sym-to-name 'x) in
            let bs = fresh-binds (count-fields fs) in
            let obj-c = Syntax.applyCode (Syntax.refCode (sym-to-name 'object)) [make-pairs-code prefix fs bs] in
            let enc-c = Syntax.applyCode (Syntax.refCode (sym-to-name 'encode-string)) [obj-c] in
            let body = Syntax.caseCode (Syntax.bindRef xb)
                  [SyntaxAlt (SPTargetCon rt-mod cname (bind-pats bs)) enc-c] in
            Syntax.instanceDecl (sym-to-name 'PrefixedJson) tname params []
              [SyntaxMethod (sym-to-name 'encode-prefixed) [xb] body]
          [] -> Syntax.emptyDeclarations

  generate do
    emit (derive-describe (sym-to-name 'Account))
    emit (derive-describe (sym-to-name 'Status))
    emit (derive-describe (sym-to-name 'AccountKey))
    emit (derive-prefixed-record-json "x_" (sym-to-name 'Account))

  main :: Int
  main =
    let a = Account { acct-id = 7, acct-owner = "ian", acct-note = None } in
    let d-acct = describe a in
    let d-stat = describe Active in
    let d-key = describe (AccountKey { raw-key = 1 }) in
    if d-acct /= "record:Main.Account:1:acct-id:Int,acct-owner:String,acct-note:Option" then 1
    else if d-stat /= "data:Main.Status:2:" then 2
    else if d-key /= "newtype:Main.AccountKey:1:raw-key:Int" then 3
    else
      let encoded = encode-prefixed a in
      case decode-value-string encoded of
        Err _ -> 4
        Ok (VObject o) ->
          case (object-lookup "x_acct-id" o, object-lookup "x_acct-owner" o, object-lookup "x_acct-note" o) of
            (Some (VNumber _), Some (VString "ian"), Some VNull) -> 0
            _ -> 5
        Ok _ -> 6
"#;
    run_ok(
        "staged_reify_type_and_hygienic_custom_deriver",
        &[("main.cinch", main)],
    );
}

#[test]
fn library_shipped_attributes_and_custom_deriver_end_to_end() {
    let my_codec = r#"
module MyCodec where
  export MyWire, wire-schema, derive-my-wire

  signature MyWire a where
    wire-schema :: a -> String

  stage find-attr :: String -> List ReifiedAttr -> Option String
  stage find-attr wanted attrs = case attrs of
    [] -> None
    (ReifiedAttr aname aargs) : rest ->
      if aname == wanted then Some aargs
      else find-attr wanted rest

  stage format-fields :: String -> List ReifiedField -> String
  stage format-fields pfx fs = case fs of
    [] -> ""
    (ReifiedField opt-name _ _ _ _ fattrs) : rest ->
      let raw = case opt-name of Some n -> n; None -> "_" in
      let label = case find-attr "wire" fattrs of
            Some custom -> custom
            None -> string-concat pfx raw in
      case rest of
        [] -> label
        _ -> string-concat label (string-concat "," (format-fields pfx rest))

  #[deriver(MyWire)]
  stage derive-my-wire attributes (wire) :: Name -> Declarations
  stage derive-my-wire tname =
    case Syntax.reifyType tname of
      ReifiedType _ _ _ _ params ctors tattrs ->
        let pfx = case find-attr "wire" tattrs of Some p -> p; None -> "" in
        let summary = (case ctors of
              (ReifiedCtor _ _ _ _ fs _) : _ -> format-fields pfx fs
              [] -> "") in
        let xb = Syntax.newBinding (sym-to-name 'x) in
        Syntax.instanceDecl (sym-to-name 'MyWire) tname params []
          [SyntaxMethod (sym-to-name 'wire-schema) [xb] (Syntax.strCode summary)]
"#;
    let main = r#"
module Main where
  import MyCodec
  import Text.Json.Aeson

  -- Shadow library helpers locally in Main to prove derived ToJSON/FromJSON
  -- instances resolve hygienically to Text.Json.Types / Text.Json.Generic!
  object :: Int -> Int
  object x = x

  #[wire(v1_)]
  #[json(field_label = "snake")]
  record Packet where
    #[wire(pkt_id)]
    #[json(rename = "packet_id")]
    id :: Int
    payload-body :: String
    deriving (MyWire, ToJSON, FromJSON)

  main :: Int
  main =
    let p = Packet { id = 1, payload-body = "hi" } in
    if wire-schema p /= "pkt_id,v1_payload-body" then 1
    else if object 42 /= 42 then 2
    else
      let encoded = encode-string p in
      case decode-value-string encoded of
        Err _ -> 3
        Ok (VObject o) ->
          case (object-lookup "packet_id" o, object-lookup "payload_body" o) of
            (Some (VNumber _), Some (VString "hi")) ->
              (case (either-decode-string encoded :: Result String Packet) of
                Err _ -> 4
                Ok p2 ->
                  if p2.id == 1 && p2.payload-body == "hi" then 0 else 5)
            _ -> 6
        Ok _ -> 7
"#;
    run_ok(
        "library_shipped_attributes_and_custom_deriver_end_to_end",
        &[("MyCodec.cinch", my_codec), ("main.cinch", main)],
    );
}

#[test]
fn deriving_and_json_attr_negative_diagnostics() {
    let cases: &[(&str, &str)] = &[
        (
            "gadt_rejected",
            r#"
module Main where
  data Expr a where
    LitInt :: Int -> Expr Int
    LitBool :: Bool -> Expr Bool
    deriving (Generic)
  main :: Int
  main = 0
"#,
        ),
        (
            "erased_record_field_rejected",
            r#"
module Main where
  record WithErased where
    0 proof :: Int
    val :: Int
    deriving (Generic)
  main :: Int
  main = 0
"#,
        ),
        (
            "derive_attr_on_function_rejected",
            r#"
module Main where
  #[derive(Generic)]
  f :: Int -> Int
  f x = x
  main :: Int
  main = f 0
"#,
        ),
        (
            "unimported_library_attr_rejected",
            r#"
module Main where
  #[json(omit_nothing)]
  record Unimported where
    x :: Int
  main :: Int
  main = 0
"#,
        ),
        (
            "json_attr_on_function_rejected",
            r#"
module Main where
  import Text.Json.Aeson
  #[json(omit_nothing)]
  f :: Int -> Int
  f x = x
  main :: Int
  main = f 0
"#,
        ),
        (
            "json_attr_unknown_option_rejected",
            r#"
module Main where
  import Text.Json.Aeson
  #[json(bogus_option = true)]
  record Bad where
    x :: Int
    deriving (ToJSON)
  main :: Int
  main = 0
"#,
        ),
        (
            "json_attr_invalid_sum_mode_rejected",
            r#"
module Main where
  import Text.Json.Aeson
  #[json(sum = "not_a_mode")]
  data BadSum where
    A :: BadSum
    B :: Int -> BadSum
    deriving (ToJSON)
  main :: Int
  main = 0
"#,
        ),
    ];

    for (name, src) in cases {
        let dir = write_project(name, &[("main.cinch", src)]);
        let diags = common::check_diagnostics(&dir, "main.cinch");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            diags.is_err(),
            "{name}: expected compile-time error diagnostic, but compilation succeeded"
        );
    }
}
