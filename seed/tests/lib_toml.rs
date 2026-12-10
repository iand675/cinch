//! TOML family tests: `text/toml` (full TOML 1.0/1.1 `TomlValue` decoder and
//! encoder ported from `wireform-toml`, plus the `Json` bridge).
//!
//! Each check is a top-level `check-*` function returning 0 or its bit;
//! `main` sums them, so a nonzero exit code is a bitmask naming the
//! failed checks (check k contributes bit 2^(k-1)).

mod common;

use std::path::PathBuf;

const TOML_SRC: &str = include_str!("../prelude/text/toml.cinch");

/// The Draft 0.3 `main.cinch` header: imports, structural `Json` and
/// `TomlValue` equality (NaN equals NaN for round-trip checks), builders,
/// and expectation helpers.
const HEADER: &str = r#"import text/toml
import data/json
import data/string
import data/int
import data/nat
import data/machine
import data/list
import data/result
import data/bool

same: Json -> Json -> Bool
same a b = case a of
  JNull -> case b of
    JNull -> True
    _ -> False
  JBool x -> case b of
    JBool y -> if x == y then True else False
    _ -> False
  JNum x -> case b of
    JNum y -> eq-i64 (int-cmp x y) 0
    _ -> False
  JFloat x -> case b of
    JFloat y -> if is-na-nf64 x && is-na-nf64 y then True else feq-f64 x y
    _ -> False
  JStr x -> case b of
    JStr y -> eq-i64 (string-compare x y) 0
    _ -> False
  JArr x xs -> case b of
    JArr y ys -> if same x y then same xs ys else False
    _ -> False
  JObj k x xs -> case b of
    JObj l y ys -> if eq-i64 (string-compare k l) 0 then (if same x y then same xs ys else False) else False
    _ -> False
  JArrEnd -> case b of
    JArrEnd -> True
    _ -> False
  JObjEnd -> case b of
    JObjEnd -> True
    _ -> False

#[diverges]
same-tv: TomlValue -> TomlValue -> Bool
same-tv a b = case a of
  TString x -> case b of
    TString y -> eq-i64 (string-compare x y) 0
    _ -> False
  TInteger x -> case b of
    TInteger y -> eq-i64 (int-cmp x y) 0
    _ -> False
  TFloat x -> case b of
    TFloat y -> if is-na-nf64 x && is-na-nf64 y then True else feq-f64 x y
    _ -> False
  TBool x -> case b of
    TBool y -> if x == y then True else False
    _ -> False
  TDateTime x -> case b of
    TDateTime y -> eq-i64 (string-compare x y) 0
    _ -> False
  TDate x -> case b of
    TDate y -> eq-i64 (string-compare x y) 0
    _ -> False
  TTime x -> case b of
    TTime y -> eq-i64 (string-compare x y) 0
    _ -> False
  TArray xs -> case b of
    TArray ys -> same-tv-list xs ys
    _ -> False
  TTable xs -> case b of
    TTable ys -> same-tv-kvs xs ys
    _ -> False

#[diverges]
same-tv-list: List TomlValue -> List TomlValue -> Bool
same-tv-list xs ys = case xs of
  Nil -> case ys of
    Nil -> True
    Cons _ _ -> False
  Cons a a-rest -> case ys of
    Nil -> False
    Cons b b-rest -> if same-tv a b then same-tv-list a-rest b-rest else False

#[diverges]
same-tv-kvs: List (String, TomlValue) -> List (String, TomlValue) -> Bool
same-tv-kvs xs ys = case xs of
  Nil -> case ys of
    Nil -> True
    Cons _ _ -> False
  Cons p ps -> case ys of
    Nil -> False
    Cons q qs -> case (p, q) of
      ((k1, v1), (k2, v2)) ->
        if eq-i64 (string-compare k1 k2) 0 then
          (if same-tv v1 v2 then same-tv-kvs ps qs else False)
        else False

arr-of: List Json -> Json
arr-of xs = case xs of
  Nil -> JArrEnd
  Cons y ys -> JArr y (arr-of ys)

obj-of: List (String, Json) -> Json
obj-of xs = case xs of
  Nil -> JObjEnd
  Cons p ps -> case p of
    (k, v) -> JObj k v (obj-of ps)

flt: String -> F64
flt s = f64-from-decimal (string-to-bytes s)

expect-parse: String -> Json -> Int -> Int
expect-parse src want bit = case toml-parse src of
  Err _ -> bit
  Ok got -> if same got want then 0 else bit

expect-decode: String -> TomlValue -> Int -> Int
expect-decode src want bit = case toml-decode src of
  Err _ -> bit
  Ok got -> if same-tv got want then 0 else bit

expect-decode-dup: String -> Int -> Int
expect-decode-dup src bit = case toml-decode src of
  Err e -> case e of
    TomlDuplicateKey _ -> 0
    _ -> bit
  Ok _ -> bit

expect-decode-syn: String -> Int -> Int
expect-decode-syn src bit = case toml-decode src of
  Err e -> case e of
    TomlSyntax _ _ -> 0
    _ -> bit
  Ok _ -> bit
"#;

fn run_main(name: &str, body: &str) -> i32 {
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "cinch_tomltest_{}_{}",
        std::process::id(),
        name
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("text")).expect("temp project dir");
    let src = format!("{HEADER}\n{body}");
    std::fs::write(dir.join("text").join("toml.cinch"), TOML_SRC).expect("write text/toml");
    std::fs::write(dir.join("main.cinch"), src).expect("write main");
    common::run_executable(&dir, "main.cinch")
        .unwrap_or_else(|e| panic!("{name}: compilation failed: {e}"))
}

fn expect_ok(name: &str, body: &str) {
    let code = run_main(name, body);
    assert_eq!(code, 0, "{name}: check bitmask {code}");
}

#[test]
fn parse_scalar_forms() {
    expect_ok(
        "scalars",
        r#"
check1: Int
check1 = expect-parse "a = \"x\"\n" (obj-of [("a", JStr "x")]) 1
check2: Int
check2 = expect-parse "a = \"x\\ny\"\n" (obj-of [("a", JStr "x\ny")]) 2
check3: Int
check3 = expect-parse "a = 'x\\ny'\n" (obj-of [("a", JStr "x\\ny")]) 4
check4: Int
check4 = expect-parse "a = \"\"\"\nhi\nthere\"\"\"\n" (obj-of [("a", JStr "hi\nthere")]) 8
check5: Int
check5 = expect-parse "a = '''\nra\\w'''\n" (obj-of [("a", JStr "ra\\w")]) 16
check6: Int
check6 = expect-parse "a = 1_000\nb = -5\n" (obj-of [("a", JNum 1000), ("b", JNum (int-neg (int-from-i64 5)))]) 32
check7: Int
check7 = expect-parse "a = 0xdead_beef\nb = 0o755\nc = 0b1010\n" (obj-of [("a", JNum (int-from-i64 3735928559)), ("b", JNum (int-from-i64 493)), ("c", JNum (int-from-i64 10))]) 64
check8: Int
check8 = expect-parse "a = 3.14\nb = -5e-3\nc = inf\nd = nan\n" (obj-of [("a", JFloat (flt "3.14")), ("b", JFloat (flt "-5e-3")), ("c", JFloat (flt "inf")), ("d", JFloat (flt "nan"))]) 128
main: Int
main = check1 + check2 + check3 + check4 + check5 + check6 + check7 + check8
"#,
    );
}

#[test]
fn parse_container_forms() {
    expect_ok(
        "containers",
        r#"
check1: Int
check1 = expect-parse "a = [1, 2, 3]\n" (obj-of [("a", arr-of [JNum 1, JNum 2, JNum 3])]) 1
check2: Int
check2 = expect-parse "a = [\n  1,\n  2, # two\n]\n" (obj-of [("a", arr-of [JNum 1, JNum 2])]) 2
check3: Int
check3 = expect-parse "a = [1, \"two\", true]\n" (obj-of [("a", arr-of [JNum 1, JStr "two", JBool True])]) 4
check4: Int
check4 = expect-parse "a = { x = 1, y = \"z\" }\n" (obj-of [("a", obj-of [("x", JNum 1), ("y", JStr "z")])]) 8
check5: Int
check5 = expect-parse "a.b.c = 1\n" (obj-of [("a", obj-of [("b", obj-of [("c", JNum 1)])])]) 16
check6: Int
check6 = expect-parse "[table]\na = 1\n\n[table.sub]\nc = true\n" (obj-of [("table", obj-of [("a", JNum 1), ("sub", obj-of [("c", JBool True)])])]) 32
check7: Int
check7 = expect-parse "[[servers]]\nhost = \"a\"\n\n[[servers]]\nhost = \"b\"\n" (obj-of [("servers", arr-of [obj-of [("host", JStr "a")], obj-of [("host", JStr "b")]])]) 64
check8: Int
check8 = expect-parse "\"quoted key\" = 1\nbare-key_2 = 2\n" (obj-of [("quoted key", JNum 1), ("bare-key_2", JNum 2)]) 128
main: Int
main = check1 + check2 + check3 + check4 + check5 + check6 + check7 + check8
"#,
    );
}

#[test]
fn parse_string_escape_forms_and_toml_1_1() {
    expect_ok(
        "escapes",
        r#"
check1: Int
check1 = expect-parse "a = \"\\u0041\"\n" (obj-of [("a", JStr "A")]) 1
check2: Int
check2 = expect-parse "a = \"\\U00000041\"\n" (obj-of [("a", JStr "A")]) 2
check3: Int
check3 = expect-parse "a = \"x\\ty\"\n" (obj-of [("a", JStr "x\ty")]) 4
check4: Int
check4 = expect-parse "a = \"x\\\"y\"\n" (obj-of [("a", JStr "x\"y")]) 8
check5: Int
check5 = expect-parse "a = \"\"\"\none \\\n   two\"\"\"\n" (obj-of [("a", JStr "one two")]) 16
check6: Int
check6 = expect-decode "a = \"\\x41\"\n" (TTable [("a", TString "A")]) 32
check7: Int
check7 = expect-decode "a = {\n  x = 1,\n  y = 2,\n}\n" (TTable [("a", TTable [("x", TInteger 1), ("y", TInteger 2)])]) 64
main: Int
main = check1 + check2 + check3 + check4 + check5 + check6 + check7
"#,
    );
}

#[test]
fn decode_datetime_forms_and_roundtrip() {
    expect_ok(
        "datetime",
        r#"
check1: Int
check1 = expect-decode "d = 1979-05-27T07:32:00Z\n" (TTable [("d", TDateTime "1979-05-27T07:32:00Z")]) 1
check2: Int
check2 = expect-decode "d = 1979-05-27 07:32:00-07:00\n" (TTable [("d", TDateTime "1979-05-27 07:32:00-07:00")]) 2
check3: Int
check3 = expect-decode "d = 2024-02-29\n" (TTable [("d", TDate "2024-02-29")]) 4
check4: Int
check4 = expect-decode-syn "d = 2023-02-29\n" 8
check5: Int
check5 = expect-decode "t = 07:32:00.999999\n" (TTable [("t", TTime "07:32:00.999999")]) 16
check6: Int
check6 =
  let doc = TTable [("dt", TDateTime "1979-05-27T07:32:00Z"), ("d", TDate "2024-02-29"), ("t", TTime "07:32:00")] in
  case toml-decode (toml-encode doc) of
    Err _ -> 32
    Ok got -> if same-tv got doc then 0 else 32
main: Int
main = check1 + check2 + check3 + check4 + check5 + check6
"#,
    );
}

#[test]
fn round_trip_and_emission_order() {
    expect_ok(
        "roundtrip",
        r#"
mk-doc: Nat -> Json
mk-doc _ = obj-of [("title", JStr "toml sample"), ("owner", obj-of [("name", JStr "cinch"), ("ports", arr-of [JNum 80, JNum 443]), ("enabled", JBool True)]), ("servers", arr-of [obj-of [("host", JStr "alpha"), ("port", JNum 8001)], obj-of [("host", JStr "beta"), ("port", JNum 8002)]])]

check1: Int
check1 = case toml-print (mk-doc 0) of
  Err _ -> 1
  Ok s -> case toml-parse s of
    Err _ -> 1
    Ok v2 -> if same v2 (mk-doc 0) then 0 else 1

check2: Int
check2 = case toml-print (mk-doc 0) of
  Err _ -> 2
  Ok s -> if eq-i64 (string-compare s "title = \"toml sample\"\n[owner]\nname = \"cinch\"\nports = [80, 443]\nenabled = true\n[[servers]]\nhost = \"alpha\"\nport = 8001\n[[servers]]\nhost = \"beta\"\nport = 8002") 0 then 0 else 2

check3: Int
check3 = case toml-print (obj-of [("k", JStr "a\nb\"c")]) of
  Err _ -> 4
  Ok s -> case toml-parse s of
    Err _ -> 4
    Ok v2 -> if same v2 (obj-of [("k", JStr "a\nb\"c")]) then 0 else 4

main: Int
main = check1 + check2 + check3
"#,
    );
}

#[test]
fn named_error_variants_and_conflicts() {
    expect_ok(
        "errors",
        r#"
check1: Int
check1 = case toml-parse "a = 1\na = 2\n" of
  Err e -> case e of
    TomlDuplicateKey k -> if eq-i64 (string-compare k "a") 0 then 0 else 1
    _ -> 1
  Ok _ -> 1

check2: Int
check2 = expect-decode-syn "a = \n" 2

check3: Int
check3 = case toml-parse "d = 1979-05-27T07:32:00Z\n" of
  Err e -> case e of
    TomlDateTime _ -> 0
    _ -> 4
  Ok _ -> 4

check4: Int
check4 = case toml-print JNull of
  Err e -> case e of
    TomlNotRepresentable _ -> 0
    _ -> 8
  Ok _ -> 8

check5: Int
check5 = case toml-print (JNum 1) of
  Err e -> case e of
    TomlNotRepresentable _ -> 0
    _ -> 16
  Ok _ -> 16

check6: Int
check6 = expect-decode-dup "a = { x = 1, x = 2 }\n" 32

check7: Int
check7 = expect-decode-dup "[a]\nx = 1\n[a]\ny = 2\n" 64

check8: Int
check8 = expect-decode-dup "a = { x = 1 }\n[a.b]\ny = 2\n" 128

main: Int
main = check1 + check2 + check3 + check4 + check5 + check6 + check7 + check8
"#,
    );
}
