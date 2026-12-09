//! Aeson-mirrored JSON library (`Text.Json.Aeson`, `Text.Json.Types`, `Text.Json.Generic`,
//! `Data.Scientific`) integration tests covering:
//!   - All manual numeric instances (`Int`, `Nat`, `I8`..`I128`, `Isize`, `U8`..`U128`, `Usize`,
//!     `F32`, `F64`, `Scientific`) with boundary, overflow, fractional, and DoS-exponent checks
//!   - All manual scalar & container instances (`Bool`, `Char`, `List Char`, `String`, `Sym`,
//!     `Unit`, `Ordering`, `Bytes`, `Option`, `Result`, `List`, `NonEmpty`, `Array`, `Set`,
//!     `Map`, `HashMap`, `Identity`, `Const`, tuples 2..5, `Value`, `Object`, `JsonArray`,
//!     `Key`, `Data.Json.Json` bridge, `ToJSONKey`/`FromJSONKey`)
//!   - Manual aeson operators (`:=`, `%=`, `@:`, `@:?`, `@:!`, `@!=`), `Parser` Functor/Applicative/
//!     Monad/Alternative, JSONPath error formatting, streaming `Encoding` agreement, pretty printing
//!   - Generic `ToJSON`/`FromJSON` deriving across all `Options` and `SumEncoding` strategies
//!   - Leak-checked native execution (`CINCH_RC_DEBUG=1 CINCH_LEAK_CHECK=1`, `leaked=0`)
//!
//! Routed through `common::run_executable` and `common::build_executable` so every test
//! runs identically on both the Rust seed and the self-hosted Stage 3 compiler.

mod common;

use std::path::PathBuf;
use std::process::Command;

const GENERIC_SRC: &str = include_str!("../prelude/data/generic.cinch");
const SCIENTIFIC_SRC: &str = include_str!("../prelude/data/scientific.cinch");
const ARRAY_SRC: &str = include_str!("../prelude/data/array.cinch");
const BASE64_ENC_SRC: &str = include_str!("../prelude/text/base64/encoding.cinch");
const JSON_TYPES_SRC: &str = include_str!("../prelude/text/json/types.cinch");
const JSON_GENERIC_SRC: &str = include_str!("../prelude/text/json/generic.cinch");
const JSON_AESON_SRC: &str = include_str!("../prelude/text/json/aeson.cinch");

fn write_project(name: &str, main: &str) -> PathBuf {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "cinch_json_aeson_{}_{}_{}",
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
        ("main.cinch", main),
    ] {
        std::fs::write(dir.join(fname), src).unwrap_or_else(|e| panic!("write {fname}: {e}"));
    }
    dir
}

fn run_ok(name: &str, main: &str) {
    let dir = write_project(name, main);
    let code = common::run_executable(&dir, "main.cinch")
        .unwrap_or_else(|e| panic!("{name}: compilation/run failed: {e}"));
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(code, 0, "{name}: expected exit 0, got {code}");
}

#[test]
fn manual_numeric_instances_and_bounds() {
    let main = r#"
module Main where
  import Text.Json.Aeson
  import Data.Machine
  import Data.Wide

  roundtrip-eq :: forall a. using (tj :: ToJSON a, fj :: FromJSON a, eq :: Eq a) => a -> Bool
  roundtrip-eq x =
    let enc = encode x in
    let via-val = encode-value (to-json x) in
    if bytes-compare enc via-val /= 0 then False
    else case either-decode enc of
      Ok y -> x == y
      Err _ -> False

  roundtrip-i128 :: I128 -> Bool
  roundtrip-i128 x =
    let enc = encode x in
    let via-val = encode-value (to-json x) in
    if bytes-compare enc via-val /= 0 then False
    else case (either-decode enc :: Result String I128) of
      Ok y -> x == y
      Err _ -> False

  roundtrip-u128 :: U128 -> Bool
  roundtrip-u128 x =
    let enc = encode x in
    let via-val = encode-value (to-json x) in
    if bytes-compare enc via-val /= 0 then False
    else case (either-decode enc :: Result String U128) of
      Ok y -> x == y
      Err _ -> False

  is-err-int :: String -> Bool
  is-err-int s = case (either-decode-string s :: Result String Int) of Err _ -> True; Ok _ -> False

  is-err-nat :: String -> Bool
  is-err-nat s = case (either-decode-string s :: Result String Nat) of Err _ -> True; Ok _ -> False

  is-err-i8 :: String -> Bool
  is-err-i8 s = case (either-decode-string s :: Result String I8) of Err _ -> True; Ok _ -> False

  is-err-u8 :: String -> Bool
  is-err-u8 s = case (either-decode-string s :: Result String U8) of Err _ -> True; Ok _ -> False

  is-err-u64 :: String -> Bool
  is-err-u64 s = case (either-decode-string s :: Result String U64) of Err _ -> True; Ok _ -> False

  is-ok-sci :: String -> Bool
  is-ok-sci s = case (either-decode-string s :: Result String Scientific) of Ok _ -> True; Err _ -> False

  main :: Int
  main =
    -- Arbitrary-precision Int (including > 128-bit integer) and Nat
    let big-int = (1234567890123456789012345678901234567890 :: Int) in
    let neg-big = (-9876543210987654321098765432109876543210 :: Int) in
    let n0 = (0 :: Nat) in
    let n1 = (999999999999 :: Nat) in
    -- All signed fixed-width integers
    let v-i8-min = (-128 :: I8) in
    let v-i8-max = (127 :: I8) in
    let v-i16-min = (-32768 :: I16) in
    let v-i16-max = (32767 :: I16) in
    let v-i32-min = (-2147483648 :: I32) in
    let v-i32-max = (2147483647 :: I32) in
    let v-i64-min = (-9223372036854775808 :: I64) in
    let v-i64-max = (9223372036854775807 :: I64) in
    let v-i128-min = (-170141183460469231731687303715884105728 :: I128) in
    let v-i128-max = (170141183460469231731687303715884105727 :: I128) in
    let v-isize = (-424242 :: Isize) in
    -- All unsigned fixed-width integers
    let v-u8-min = (0 :: U8) in
    let v-u8-max = (255 :: U8) in
    let v-u16-max = (65535 :: U16) in
    let v-u32-max = (4294967295 :: U32) in
    let v-u64-max = (18446744073709551615 :: U64) in
    let v-u128-max = (340282366920938463463374607431768211455 :: U128) in
    let v-usize = (123456 :: Usize) in
    -- Floats & Scientific
    let f64-val = (3.141592653589793 :: F64) in
    let f32-val = (2.5 :: F32) in
    let nan64 = (div-f64 0.0 0.0 :: F64) in
    let inf64 = (div-f64 1.0 0.0 :: F64) in
    let sci1 = scientific 1 0 in
    let sci2 = scientific 10 (-1) in
    let sci3 = scientific 100 (-2) in
    if not (roundtrip-eq big-int) then 1
    else if not (roundtrip-eq neg-big) then 2
    else if not (roundtrip-eq n0 && roundtrip-eq n1) then 3
    else if not (roundtrip-eq v-i8-min && roundtrip-eq v-i8-max) then 4
    else if not (roundtrip-eq v-i16-min && roundtrip-eq v-i16-max) then 5
    else if not (roundtrip-eq v-i32-min && roundtrip-eq v-i32-max) then 6
    else if not (roundtrip-eq v-i64-min && roundtrip-eq v-i64-max) then 7
    else if not (roundtrip-i128 v-i128-min && roundtrip-i128 v-i128-max) then 8
    else if not (roundtrip-eq v-isize) then 9
    else if not (roundtrip-eq v-u8-min && roundtrip-eq v-u8-max) then 10
    else if not (roundtrip-eq v-u16-max && roundtrip-eq v-u32-max) then 11
    else if not (roundtrip-eq v-u64-max && roundtrip-u128 v-u128-max && roundtrip-eq v-usize) then 12
    else if not (sci1 == sci2 && sci2 == sci3 && roundtrip-eq (scientific 12345 (-2))) then 13
    -- F64 / F32 round-trip and NaN/Inf -> null (aeson behavior)
    else case (either-decode (encode f64-val) :: Result String F64) of
      Err _ -> 14
      Ok f64-out ->
        if not (feq-f64 f64-val f64-out) then 15
        else case (either-decode (encode f32-val) :: Result String F32) of
          Err _ -> 16
          Ok f32-out ->
            if not (feq-f32 f32-val f32-out) then 17
            else if encode-string nan64 /= "null" || encode-string inf64 /= "null" then 18
            -- Out-of-bounds, negative, fractional, and exponent-DoS rejections
            else if not (is-err-i8 "128" && is-err-i8 "-129" && is-err-i8 "1.5") then 19
            else if not (is-err-u8 "-1" && is-err-u8 "256" && is-err-u8 "2.25") then 20
            else if not (is-err-nat "-1" && is-err-nat "3.14") then 21
            else if not (is-err-u64 "18446744073709551616") then 22
            else if not (is-ok-sci "1e1000000" && is-err-int "1e1000000") then 23
            else 0
"#;
    run_ok("manual_numeric_instances_and_bounds", main);
}

#[test]
fn manual_scalars_containers_keys_and_bridge() {
    let main = r#"
module Main where
  import Text.Json.Aeson
  import Data.Array as DArr
  import Data.Const
  import Data.HashMap
  import Data.Identity
  import Data.Json as Legacy
  import Data.Map (Map, map-from-pairs, map-lookup)
  import Data.NonEmpty
  import Data.Ordering
  import Data.Set (Set, set-from-list, set-member, set-size)
  import Data.Sym

  is-err-non-empty :: String -> Bool
  is-err-non-empty s = case (either-decode-string s :: Result String (NonEmpty Int)) of
    Err _ -> True
    Ok _ -> False

  list-eq :: forall a. using (e :: Eq a) => List a -> List a -> Bool
  list-eq xs ys = case (xs, ys) of
    (Nil, Nil) -> True
    (Cons a at, Cons b bt) -> if a == b then list-eq at bt else False
    _ -> False

  opt-eq :: forall a. using (e :: Eq a) => Option a -> Option a -> Bool
  opt-eq x y = case (x, y) of
    (None, None) -> True
    (Some a, Some b) -> a == b
    _ -> False

  main :: Int
  main =
    -- Bool, Char, List Char (aeson encodes List Char as JSON string!), Unit, Ordering, Sym
    let chars = (['h', 'e', 'l', 'l', 'o'] :: List Char) in
    if encode-string True /= "true" || encode-string False /= "false" then 1
    else if encode-string 'z' /= "\"z\"" then 2
    else if encode-string chars /= "\"hello\"" then 3
    else case (either-decode-string "\"world\"" :: Result String (List Char)) of
      Err _ -> 4
      Ok cs ->
        if not (list-eq cs ['w', 'o', 'r', 'l', 'd']) then 5
        -- String escaping and Unicode surrogate pair decoding
        else if encode-string "a\"b\\c\nd\te" /= "\"a\\\"b\\\\c\\nd\\te\"" then 6
        else case (either-decode-string "\"\\u0041\\uD83D\\uDE00\"" :: Result String String) of
          Err _ -> 7
          Ok uni ->
            if uni /= "A\u{1F600}" then 8
            else if encode-string () /= "[]" then 9
            else if encode-string LT /= "\"LT\"" || encode-string EQ /= "\"EQ\"" || encode-string GT /= "\"GT\"" then 10
            else
              -- Bytes (RFC 4648 base64)
              let raw = string-to-bytes "cinch-json" in
              case (either-decode (encode raw) :: Result String Bytes) of
                Err _ -> 11
                Ok raw2 ->
                  if bytes-compare raw raw2 /= 0 then 12
                  else
                    -- Option, Result, List, NonEmpty
                    let opt-none = (None :: Option Int) in
                    let opt-some = (Some 42 :: Option Int) in
                    let res-ok = (Ok 7 :: Result String Int) in
                    let res-err = (Err "boom" :: Result String Int) in
                    if encode-string opt-none /= "null" || encode-string opt-some /= "42" then 13
                    else if encode-string res-ok /= "{\"Ok\":7}" || encode-string res-err /= "{\"Err\":\"boom\"}" then 14
                    else if not (is-err-non-empty "[]") then 15
                    else case (either-decode-string "[10,20,30]" :: Result String (NonEmpty Int)) of
                      Err _ -> 16
                      Ok ne ->
                        if not (list-eq (unrefine ne) [10, 20, 30]) || encode-string ne /= "[10,20,30]" then 17
                        else
                          -- Array & Set
                          let arr = DArr.array-from-list ([1, 2, 3] :: List Int) in
                          case (either-decode (encode arr) :: Result String (Array Int)) of
                            Err _ -> 18
                            Ok arr2 ->
                              if not (list-eq (DArr.array-to-list arr2) [1, 2, 3]) then 19
                              else
                                let st = set-from-list ([3, 1, 2] :: List Int) in
                                case (either-decode (encode st) :: Result String (Set Int)) of
                                  Err _ -> 20
                                  Ok st2 ->
                                    if set-size st2 /= 3 || not (set-member 2 st2) then 21
                                    else
                                      -- HashMap String String (object keys), HashMap Int String & Map Int Int (pair keys)
                                      let ms = (hash-map-insert "b" "two" (hash-map-insert "a" "one" hash-map-empty) :: HashMap String String) in
                                      let mi = (map-from-pairs [(10, 100), (20, 200)] :: Map Int Int) in
                                      let hm = (hash-map-insert 1 "ok" hash-map-empty :: HashMap Int String) in
                                      case (either-decode (encode ms) :: Result String (HashMap String String)) of
                                        Err _ -> 22
                                        Ok ms2 ->
                                          if not (opt-eq (hash-map-lookup "b" ms2) (Some "two")) then 23
                                          else case (either-decode (encode mi) :: Result String (Map Int Int)) of
                                            Err _ -> 24
                                            Ok mi2 ->
                                              if not (opt-eq (map-lookup 20 mi2) (Some 200)) then 25
                                              else case (either-decode (encode hm) :: Result String (HashMap Int String)) of
                                                Err _ -> 26
                                                Ok hm2 ->
                                                  if not (opt-eq (hash-map-lookup 1 hm2) (Some "ok")) then 27
                                                  else
                                                    -- Identity, Const, Tuples 2..5
                                                    let idv = (Identity 55 :: Identity Int) in
                                                    let cv = (Const "kept" :: Const String Int) in
                                                    let t2 = ((1, "a") :: (Int, String)) in
                                                    let t3 = ((2, True, "b") :: (Int, Bool, String)) in
                                                    let t4 = ((1, 2, 3, 4) :: (Int, Int, Int, Int)) in
                                                    let t5 = ((5, 4, 3, 2, 1) :: (Int, Int, Int, Int, Int)) in
                                                    case (either-decode (encode idv) :: Result String (Identity Int)) of
                                                      Err _ -> 28
                                                      Ok (Identity idv2) ->
                                                        if idv2 /= 55 then 29
                                                        else case (either-decode (encode cv) :: Result String (Const String Int)) of
                                                          Err _ -> 30
                                                          Ok (Const cv2) ->
                                                            if cv2 /= "kept" then 31
                                                            else case (either-decode (encode t2) :: Result String (Int, String)) of
                                                              Err _ -> 32
                                                              Ok (a2, b2) ->
                                                                if a2 /= 1 || b2 /= "a" then 33
                                                                else case (either-decode (encode t3) :: Result String (Int, Bool, String)) of
                                                                  Err _ -> 34
                                                                  Ok (a3, b3, c3) ->
                                                                    if a3 /= 2 || not b3 || c3 /= "b" then 35
                                                                    else case (either-decode (encode t4) :: Result String (Int, Int, Int, Int)) of
                                                                      Err _ -> 36
                                                                      Ok (w4, x4, y4, z4) ->
                                                                        if w4 + x4 + y4 + z4 /= 10 then 37
                                                                        else case (either-decode (encode t5) :: Result String (Int, Int, Int, Int, Int)) of
                                                                          Err _ -> 38
                                                                          Ok (v1, v2, v3, v4, v5) ->
                                                                            if v1 + v2 + v3 + v4 + v5 /= 15 then 39
                                                                            else
                                                                              -- Legacy Data.Json.Json bridge + Sym
                                                                              let leg = Legacy.JObj "k" (Legacy.JNum 9) Legacy.JObjEnd in
                                                                              let val = value-from-json leg in
                                                                              if bytes-compare (encode-value val) (string-to-bytes "{\"k\":9}") /= 0 then 40
                                                                              else
                                                                                let sym = intern "hello_sym" in
                                                                                case (either-decode (encode sym) :: Result String Sym) of
                                                                                  Err _ -> 41
                                                                                  Ok sym2 -> if sym-name sym2 == "hello_sym" then 0 else 42
"#;
    run_ok("manual_scalars_containers_keys_and_bridge", main);
}

#[test]
fn manual_operators_parser_monad_and_jsonpath_errors() {
    let main = r#"
module Main where
  import Text.Json.Aeson
  import Category.Alternative
  import Category.Applicative
  import Category.Functor
  import Category.Monad
  import Algebra.Semigroup

  record Item where
    title :: String
    qty   :: Int
    note  :: Option String
    deriving (Generic)

  opt-str-eq :: Option String -> Option String -> Bool
  opt-str-eq a b = case (a, b) of
    (None, None) -> True
    (Some x, Some y) -> x == y
    _ -> False

  item-eq :: Item -> Item -> Bool
  item-eq a b = a.title == b.title && a.qty == b.qty && opt-str-eq a.note b.note

  items-eq :: List Item -> List Item -> Bool
  items-eq xs ys = case (xs, ys) of
    (Nil, Nil) -> True
    (Cons a at, Cons b bt) -> if item-eq a b then items-eq at bt else False
    _ -> False

  implicit instance ToJSON_Item :: ToJSON Item where
    to-json it = object [ "title" := it.title, "qty" := it.qty, "note" := it.note ]
    to-encoding it = pairs ("title" %= it.title <> "qty" %= it.qty <> "note" %= it.note)

  implicit instance FromJSON_Item :: FromJSON Item where
    parse-json = with-object "Item" (\o ->
      Item <$> (o @: "title") <*> ((o @:? "qty") @!= 1) <*> (o @:? "note"))

  record Order where
    items :: List Item
    deriving (Generic, ToJSON, FromJSON)

  main :: Int
  main =
    let it1 = Item { title = "book", qty = 3, note = Some "gift" } in
    let it2 = Item { title = "pen", qty = 1, note = None } in
    let ord = Order { items = [it1, it2] } in
    -- Streaming Encoding must decode to the exact same JSON Value as `to-json`
    let enc-bytes = encode ord in
    case decode-value enc-bytes of
      Err _ -> 1
      Ok enc-val ->
        if enc-val /= to-json ord then 11
        -- Pretty printing roundtrips back to the exact same value
        else case (either-decode-string (encode-pretty-string ord) :: Result String Order) of
          Err _ -> 2
          Ok ord2 ->
            if not (items-eq ord.items ord2.items) then 3
            -- `@:?` with `@!=` default when field is omitted
            else case (either-decode-string "{\"title\":\"mug\"}" :: Result String Item) of
              Err _ -> 4
              Ok mug ->
                if not (item-eq mug (Item { title = "mug", qty = 1, note = None })) then 5
                -- Exact JSONPath error reporting (`Error in $.items[1].qty: ...`)
                else case (either-decode-string "{\"items\":[{\"title\":\"a\",\"qty\":2},{\"title\":\"b\",\"qty\":\"bad\"}]}" :: Result String Order) of
                  Ok _ -> 6
                  Err msg ->
                    -- Verify path starts with `Error in $.items[1].qty: `
                    let expected-prefix = "Error in $.items[1].qty: " in
                    let plen = string-length expected-prefix in
                    if string-length msg < plen then 7
                    else if string-slice msg 0 plen /= expected-prefix then 8
                    -- Parser fallback (`parser-alt`) + Monad `>>=`
                    else
                      let p = with-object "Alt" (\o -> parser-alt (o @: "primary") (o @: "fallback") >>= (\x -> pure (x + 1))) in
                      case parse-either p (object ["fallback" := (98 :: Int)]) of
                        Ok n -> if n == 99 then 0 else 9
                        Err _ -> 10
"#;
    run_ok("manual_operators_parser_monad_and_jsonpath_errors", main);
}

#[test]
fn derived_json_attributes_and_all_sum_encodings_with_leak_check() {
    let main = r#"
module Main where
  import Text.Json.Aeson

  #[json(field_label = "camel_case", omit_nothing, reject_unknown)]
  #[derive(ToJSON, FromJSON)]
  record Config where
    user-name :: String
    max-retries :: Int
    optional-tag :: Option String

  cfg-eq :: Config -> Config -> Bool
  cfg-eq a b =
    a.user-name == b.user-name
    && a.max-retries == b.max-retries
    && (case (a.optional-tag, b.optional-tag) of
      (None, None) -> True
      (Some x, Some y) -> x == y
      _ -> False)

  #[json(drop_prefix = "usr-", field_label = "snake_case")]
  record PrefixedUser where
    usr-first-name :: String
    usr-login-count :: Int
    deriving (ToJSON, FromJSON, Eq)

  #[json(unwrap_unary_records)]
  record Wrapper where
    inner-val :: Int
    deriving (ToJSON, FromJSON, Eq)

  #[repr(transparent)]
  record NewtypeId where
    raw-id :: Int
    deriving (ToJSON, FromJSON, Eq)

  #[json(tag_single_constructors, tag_field = "type")]
  record TaggedSingle where
    amount :: Int
    deriving (ToJSON, FromJSON, Eq)

  data Color where
    Red :: Color
    Green :: Color
    Blue :: Color
    deriving (ToJSON, FromJSON, Eq)

  #[json(all_nullary_to_string_tag = false, constructor_tag = "snake_case")]
  data VerboseFlag where
    FlagAlpha :: VerboseFlag
    FlagBeta :: VerboseFlag
    deriving (ToJSON, FromJSON, Eq)

  data EventTagged where
    ETPing :: EventTagged
    ETClick :: Int -> Int -> EventTagged
    ETMsg :: String -> EventTagged
    deriving (ToJSON, FromJSON, Eq)

  #[json(sum = "tagged_object", tag_field = "kind", contents_field = "payload", reject_unknown)]
  data EventCustomTag where
    ECPing :: EventCustomTag
    ECClick :: Int -> Int -> EventCustomTag
    ECMsg :: String -> EventCustomTag
    deriving (ToJSON, FromJSON, Eq)

  #[json(sum = "object_with_single_field")]
  data EventSingleField where
    ESPing :: EventSingleField
    ESClick :: Int -> Int -> EventSingleField
    ESMsg :: String -> EventSingleField
    deriving (ToJSON, FromJSON, Eq)

  #[json(sum = "two_elem_array")]
  data EventTwoArr where
    EAPing :: EventTwoArr
    EAClick :: Int -> Int -> EventTwoArr
    EAMsg :: String -> EventTwoArr
    deriving (ToJSON, FromJSON, Eq)

  #[json(sum = "untagged")]
  data EventUntagged where
    EUClick :: Int -> Int -> EventUntagged
    EUMsg :: String -> EventUntagged
    deriving (ToJSON, FromJSON, Eq)

  data Expr where
    Lit :: Int -> Expr
    Add :: Expr -> Expr -> Expr
    deriving (ToJSON, FromJSON, Eq)

  record Envelope a where
    req-id :: Int
    body :: a
    deriving (ToJSON, FromJSON, Eq)

  check-rt :: forall a. using (tj :: ToJSON a, fj :: FromJSON a, eq :: Eq a) => a -> Bool
  check-rt x =
    let enc = encode x in
    let expected = to-json x in
    case decode-value enc of
      Err _ -> False
      Ok jv ->
        if jv /= expected then False
        else case from-json jv of
          JsonSuccess y -> x == y
          JsonError _ -> False

  main :: Int
  main =
    -- 1. All-nullary enum encodes as string tag by default
    if encode-string Green /= "\"Green\"" then 1
    else case (either-decode-string "\"Blue\"" :: Result String Color) of
      Err _ -> 2
      Ok c ->
        if c /= Blue then 3
        -- 2. Label modifiers utilities still exported and accurate
        else if camel-to2 '_' "HTTPStatus" /= "http_status" then 4
        else if camel-to2 '_' "camelCase" /= "camel_case" then 5
        else if kebab-to-camel "user-name" /= "userName" then 6
        else if kebab-to-snake "max-retries" /= "max_retries" then 7
        else if drop-prefix "cfg-" "cfg-host" /= "host" then 8
        -- 3. `#[json(field_label = "camel_case", omit_nothing, reject_unknown)]`
        else
          let cfg = Config { user-name = "ian", max-retries = 3, optional-tag = None } in
          let cfg-json = encode-string cfg in
          let cfg-val = to-json cfg in
          if cfg-json /= "{\"userName\":\"ian\",\"maxRetries\":3}" then 9
          else case decode-value-string cfg-json of
            Err _ -> 10
            Ok jv ->
              if jv /= cfg-val then 24
              else case jv of
                VObject o ->
                  if object-member "optionalTag" o then 11
                  else case (either-decode-string cfg-json :: Result String Config) of
                    Err _ -> 12
                    Ok cfg2 ->
                      if not (cfg-eq cfg cfg2) then 13
                      else case (either-decode-string "{\"userName\":\"ian\",\"maxRetries\":3,\"extra\":1}" :: Result String Config) of
                        Ok _ -> 15
                        Err _ ->
                          -- 4. `drop_prefix` + `snake_case`, `unwrap_unary_records`, `#[repr(transparent)]`, `tag_single_constructors`
                          let pu = PrefixedUser { usr-first-name = "ada", usr-login-count = 5 } in
                          if encode-string pu /= "{\"first_name\":\"ada\",\"login_count\":5}" then 16
                          else if not (check-rt pu) then 17
                          else if encode-string (Wrapper { inner-val = 77 }) /= "77" then 18
                          else if not (check-rt (Wrapper { inner-val = 77 })) then 19
                          else if encode-string (NewtypeId { raw-id = 42 }) /= "42" then 25
                          else if not (check-rt (NewtypeId { raw-id = 42 })) then 26
                          else if encode-string (TaggedSingle { amount = 9 }) /= "{\"type\":\"TaggedSingle\",\"amount\":9}" then 27
                          else if not (check-rt (TaggedSingle { amount = 9 })) then 28
                          else if encode-string FlagAlpha /= "{\"tag\":\"flag_alpha\"}" then 29
                          else if not (check-rt FlagBeta) then 30
                          -- 5. All 4 SumEncoding modes via `#[json(sum = "...")]`
                          else
                            let ok-all =
                                  check-rt ETPing
                                  && check-rt (ETClick 10 20)
                                  && check-rt (ETMsg "hi")
                                  && check-rt ECPing
                                  && check-rt (ECClick 3 4)
                                  && check-rt (ECMsg "cust")
                                  && check-rt ESPing
                                  && check-rt (ESClick 5 6)
                                  && check-rt (ESMsg "yo")
                                  && check-rt EAPing
                                  && check-rt (EAClick 7 8)
                                  && check-rt (EAMsg "arr")
                                  && check-rt (EUClick 9 10)
                                  && check-rt (EUMsg "bare")
                            in
                            if not ok-all then 20
                            else
                              -- 6. Recursive + polymorphic standalone derived ToJSON/FromJSON
                              let expr = Add (Lit 10) (Add (Lit 20) (Lit 12)) in
                              let env = Envelope { req-id = 42, body = expr } in
                              case (either-decode (encode env) :: Result String (Envelope Expr)) of
                                Err _ -> 21
                                Ok env2 -> if env == env2 then 0 else 22
                _ -> 23
"#;
    let dir = write_project("derived_json_attributes_and_sum_encodings", main);
    let exe = common::build_executable(&dir, "main.cinch", "aeson_derived_exe")
        .unwrap_or_else(|e| panic!("build failed: {e}"));
    let output = Command::new(&exe)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .output()
        .expect("run aeson_derived_exe");
    let stderr = String::from_utf8_lossy(&output.stderr);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        output.status.success(),
        "derived_json_attributes_and_sum_encodings exited {:?}, stderr:\n{stderr}",
        output.status.code()
    );
    assert!(
        stderr.contains("leaked=0"),
        "expected leaked=0 in stderr, got:\n{stderr}"
    );
}
