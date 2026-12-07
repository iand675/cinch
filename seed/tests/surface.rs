//! The P19 language surface acceptance table: collection literals and
//! their compile-time fold (surface grammar local amendments section 10),
//! exports and re-exports (section 11), import renaming and selection
//! (section 11), and the file-type converters (section 11). These tests
//! drive the real CLI pipeline over temp multi-file projects.

mod common;
use cinch::driver::Mode;
use std::path::{Path, PathBuf};

fn write_project(files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "cinch_surfacetest_{}_{}",
        std::process::id(),
        files.as_ptr() as usize
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project dir");
    for (name, src) in files {
        std::fs::write(dir.join(name), src).expect("write module");
    }
    dir
}

fn run_entry(dir: &Path, entry: &str) -> Result<i32, String> {
    common::drive(Mode::Run, dir, entry, None)
}

fn check_entry(dir: &Path, entry: &str) -> Result<(), String> {
    common::check(dir, entry)
}

/// The manifest's `literal_folds` boundary: `(kind, folded)` per site.
/// Rows are canonical JSON, keys in byte order: `{"folded":..,"kind":..}`.
fn literal_folds(dir: &Path) -> Vec<(String, bool)> {
    let text = std::fs::read_to_string(dir.join("build/Main.manifest.json"))
        .expect("manifest");
    let mut out = Vec::new();
    let start = text.find("\"literal_folds\":").expect("literal_folds section");
    let end = text[start..].find("\"lowering\":").map(|i| i + start).expect("next section");
    let mut rest = &text[start..end];
    while let Some(i) = rest.find("{\"folded\":") {
        let row = &rest[i + "{\"folded\":".len()..];
        let folded = row.starts_with("true");
        let k = row.find("\"kind\":\"").expect("kind") + "\"kind\":\"".len();
        let kind_end = row[k..].find('"').unwrap() + k;
        out.push((row[k..kind_end].to_string(), folded));
        rest = &row[kind_end..];
    }
    out
}

fn manifest_has(dir: &Path, needle: &str) -> bool {
    std::fs::read_to_string(dir.join("build/Main.manifest.json"))
        .map(|t| t.contains(needle))
        .unwrap_or(false)
}

fn iface_value_names(dir: &Path, module: &str) -> Vec<String> {
    let iface = common::project_interface(dir, "Main.cinch", module);
    iface.exports.values.into_iter().map(|v| v.name).collect()
}

// ---------------------------------------- D105/D110: collection literals

#[test]
fn collection_of_records_with_closed_callbacks_keeps_runtime_construction() {
    let dir = write_project(&[("Main.cinch", r#"
module Main where
  record Props where
    callback :: Unit -> Nat
  nodes :: List Props
  nodes = [Props { callback = \() -> 42 }]
  main :: Int
  main = case nodes of
    Cons props Nil -> if props.callback () == 42 then 0 else 1
    _ -> 2
"#)]);
    assert_eq!(run_entry(&dir, "Main.cinch").expect("closed callback remains executable"), 0);
    assert_eq!(literal_folds(&dir), vec![("list".to_string(), false)]);
}

#[test]
fn list_literal_folds_to_a_constant_and_a_runtime_call_stays() {
    // All-constant elements fold (the boundary records it); an element
    // that is a runtime value keeps its `from-list` call.
    let dir = write_project(&[(
        "Main.cinch",
        "module Main where\n\
         \x20 xs :: List Nat\n\
         \x20 xs = [1, 2, 3]\n\
         \x20 pick :: Nat -> List Nat\n\
         \x20 pick n = [n, 2]\n\
         \x20 main :: Int\n\
         \x20 main = if length xs == 3 && length (pick 7) == 2 then 0 else 1\n",
    )]);
    assert_eq!(run_entry(&dir, "Main.cinch").expect("run"), 0);
    let folds = literal_folds(&dir);
    assert_eq!(
        folds,
        vec![("list".to_string(), true), ("list".to_string(), false)],
        "the constant literal folds and the runtime one does not"
    );
}

#[test]
fn bytes_literal_folds_and_map_literal_round_trips() {
    let dir = write_project(&[(
        "Main.cinch",
        "module Main where\n\
         \x20 buf :: Bytes\n\
         \x20 buf = [1, 2, 3]\n\
         \x20 m :: Map Nat Nat\n\
         \x20 m = {1 => 10, 2 => 20}\n\
         \x20 main :: Int\n\
         \x20 main = case map-lookup 2 m of\n\
         \x20   None -> 1\n\
         \x20   Some v -> if v == 20 && bytes-len buf == 3 then 0 else 2\n",
    )]);
    assert_eq!(run_entry(&dir, "Main.cinch").expect("run"), 0);
    let folds = literal_folds(&dir);
    assert!(
        folds.iter().any(|(k, f)| k == "list" && *f),
        "the bytes list literal folds to a constant buffer: {folds:?}"
    );
    assert!(
        folds.iter().any(|(k, f)| k == "map" && *f),
        "the map literal folds to its constant tree: {folds:?}"
    );
}

#[test]
fn bytes_literal_folding_preserves_unsigned_byte_boundaries() {
    let dir = write_project(&[(
        "Main.cinch",
        r#"module Main where
  buf :: Bytes
  buf = [0, 127, 128, 255]
  main :: Int
  main = if bytes-len buf == 4 then
    if bytes-get buf 0 == 0 && bytes-get buf 1 == 127 && bytes-get buf 2 == 128 && bytes-get buf 3 == 255 then 0 else 1
    else 2
"#,
    )]);
    assert_eq!(run_entry(&dir, "Main.cinch").expect("run"), 0);
    assert_eq!(literal_folds(&dir), vec![("list".to_string(), true)]);
}

#[test]
fn map_literal_defaults_and_wrong_instance_are_reported() {
    // An unconstrained `{k => v}` defaults to `Map` (decision D142).
    let dir = write_project(&[(
        "Main.cinch",
        "module Main where\n\
         \x20 main :: Int\n\
         \x20 main = let m = {1 => 42} in case map-lookup 1 m of\n\
         \x20   None -> 1\n\
         \x20   Some v -> if v == 42 then 0 else 2\n",
    )]);
    assert_eq!(run_entry(&dir, "Main.cinch").expect("run"), 0);
    // A list literal at `Map` has no `FromList` instance.
    let dir = write_project(&[(
        "Main.cinch",
        "module Main where\n\
         \x20 bad :: Map Nat Nat\n\
         \x20 bad = [1, 2]\n\
         \x20 main :: Int\n\
         \x20 main = 0\n",
    )]);
    let err = check_entry(&dir, "Main.cinch").expect_err("wrong instance");
    assert!(err.contains("no instance for FromList"), "{err}");
}

#[test]
fn map_literal_uses_the_expected_containers_dictionary() {
    let dir = write_project(&[("Main.cinch", r#"
module Main where
  data ResultBox where
    Box :: Int -> ResultBox
  implicit instance BuildBox :: FromMap ResultBox Bool Int where
    from-map xs = case xs of
      Cons (True, value) Nil -> Box value
      _ -> Box 0
  choose :: Bool -> ResultBox
  choose key = let from-map ignored = Box 0 in {key => 42}
  main :: Int
  main = case choose True of Box n -> n
"#)]);
    assert_eq!(run_entry(&dir, "Main.cinch").unwrap(), 42);
}

#[test]
fn map_literal_keys_and_values_resolve_infix_chains() {
    // An infix chain in a map key or value resolves in place through
    // the `resolve_term` map arm (as the range literal does); before
    // the arm existed the chain reached the checker unresolved.
    let dir = write_project(&[(
        "Main.cinch",
        "module Main where\n\
         \x20 m :: Map Nat Nat\n\
         \x20 m = {1 + 2 => 3}\n\
         \x20 bump :: Nat -> Map Nat Nat\n\
         \x20 bump n = {n + 1 => n}\n\
         \x20 main :: Int\n\
         \x20 main = case map-lookup 3 m of\n\
         \x20   None -> 1\n\
         \x20   Some v -> case map-lookup 8 (bump 7) of\n\
         \x20     None -> 2\n\
         \x20     Some w -> if v == 3 && w == 7 then 0 else 3\n",
    )]);
    assert_eq!(run_entry(&dir, "Main.cinch").expect("run"), 0);
}

// ---------------------------------------- the range literal (Data.Enum)

#[test]
fn range_literals_desugar_through_the_enum_class() {
    // `[e1..e2]` is the step-one enumeration and `[e1, e2 .. e3]` the
    // stepped one, both inclusive, through the `Enum` class: exact
    // sequences over `Int`, a descending step, the empty descending
    // case, and the `Nat` instance.
    let dir = write_project(&[(
        "Main.cinch",
        "module Main where\n\
         \x20 xs :: List Int\n\
         \x20 xs = [1..10]\n\
         \x20 ns :: List Nat\n\
         \x20 ns = [2..4]\n\
         \x20 stepped :: Int -> Int -> Int -> List Int\n\
         \x20 stepped a b z = [a, b .. z]\n\
         \x20 same :: List Int -> List Int -> Bool\n\
         \x20 same a b = case a of\n\
         \x20   Nil -> (case b of Nil -> True; Cons _ _ -> False)\n\
         \x20   Cons x xr -> (case b of\n\
         \x20     Nil -> False\n\
         \x20     Cons y yr -> if x == y then same xr yr else False)\n\
         \x20 main :: Int\n\
         \x20 main =\n\
         \x20   if same xs [1, 2, 3, 4, 5, 6, 7, 8, 9, 10] then\n\
         \x20     (if same (stepped 1 4 10) [1, 4, 7, 10] then\n\
         \x20       (if same (stepped 10 8 0) [10, 8, 6, 4, 2, 0] then\n\
         \x20         (if length ns == 3 && same [3..1] [] then 0 else 4)\n\
         \x20       else 3)\n\
         \x20     else 2)\n\
         \x20   else 1\n",
    )]);
    assert_eq!(run_entry(&dir, "Main.cinch").expect("run"), 0);
}

#[test]
fn range_syntax_keeps_the_library_builders_when_local_functions_shadow_them() {
    let dir = write_project(&[(
        "Main.cinch",
        r#"module Main where
  enum-from-to :: Int -> Int -> List Int
  enum-from-to lo hi = []
  enum-from-then-to :: Int -> Int -> Int -> List Int
  enum-from-then-to lo next hi = []
  main :: Int
  main = let from-list :: List Int -> List Int; from-list ignored = [] in
    if length ([1..3] :: List Int) == 3 && length ([6,4..2] :: List Int) == 3 then 42 else 0
"#,
    )]);
    assert_eq!(run_entry(&dir, "Main.cinch").expect("run shadowed ranges"), 42);
}

#[test]
fn range_literal_folds_when_stage_known() {
    // Constant endpoints fold through the D92 evaluator to a constant
    // value (the boundary records it); runtime endpoints keep the class
    // calls (surface grammar local amendments section 10's rule).
    let dir = write_project(&[(
        "Main.cinch",
        "module Main where\n\
         \x20 xs :: List Int\n\
         \x20 xs = [1..3]\n\
         \x20 pick :: Int -> List Int\n\
         \x20 pick n = [n..n + 2]\n\
         \x20 main :: Int\n\
         \x20 main = if length xs == 3 && length (pick 7) == 3 then 0 else 1\n",
    )]);
    assert_eq!(run_entry(&dir, "Main.cinch").expect("run"), 0);
    let folds = literal_folds(&dir);
    assert_eq!(
        folds,
        vec![("range".to_string(), true), ("range".to_string(), false)],
        "the constant range folds and the runtime one does not"
    );
}

#[test]
fn range_without_an_enum_instance_is_reported() {
    // A range at a type with no `Enum` instance names the missing
    // instance (the wrong-instance negative of the class desugar).
    let dir = write_project(&[(
        "Main.cinch",
        "module Main where\n\
         \x20 data Toggle where\n\
         \x20   Off :: Toggle\n\
         \x20   On :: Toggle\n\
         \x20 bad :: List Toggle\n\
         \x20 bad = [Off..On]\n\
         \x20 main :: Int\n\
         \x20 main = 0\n",
    )]);
    let err = check_entry(&dir, "Main.cinch").expect_err("wrong instance");
    assert!(err.contains("no instance for Enum"), "{err}");
}

// ---------------------------------------- D107: exports and re-exports

#[test]
fn export_list_is_the_surface_and_re_exports_ride_it() {
    // With `export` declarations the surface is exactly the listed names.
    let dir = write_project(&[
        (
            "Conf.cinch",
            "module Conf where\n\
             \x20 export mine\n\
             \x20 mine :: Int\n\
             \x20 mine = 1\n\
             \x20 secret :: Int\n\
             \x20 secret = 2\n",
        ),
        (
            "Main.cinch",
            "module Main where\n\
             \x20 import Conf (mine)\n\
             \x20 main :: Int\n\
             \x20 main = if mine == 1 then 0 else 1\n",
        ),
    ]);
    assert_eq!(run_entry(&dir, "Main.cinch").expect("run"), 0);
    let names = iface_value_names(&dir, "Conf");
    assert!(names.contains(&"mine".to_string()), "{names:?}");
    assert!(!names.contains(&"secret".to_string()), "{names:?}");
    // An unexported name is not importable.
    let dir = write_project(&[
        (
            "Conf.cinch",
            "module Conf where\n\
             \x20 export mine\n\
             \x20 mine :: Int\n\
             \x20 mine = 1\n\
             \x20 secret :: Int\n\
             \x20 secret = 2\n",
        ),
        (
            "Main.cinch",
            "module Main where\n\
             \x20 import Conf (secret)\n\
             \x20 main :: Int\n\
             \x20 main = secret\n",
        ),
    ]);
    let err = check_entry(&dir, "Main.cinch").expect_err("hidden member");
    assert!(err.contains("has no member `secret`"), "{err}");
    // `export module X` re-exports everything imported from X, and the
    // exporting module's own listed name with it.
    let dir = write_project(&[
        (
            "Lib.cinch",
            "module Lib where\n\
             \x20 pub :: Int\n\
             \x20 pub = 1\n\
             \x20 hidden :: Int\n\
             \x20 hidden = 2\n",
        ),
        (
            "Conf.cinch",
            "module Conf where\n\
             \x20 export module Lib, mine\n\
             \x20 import Lib\n\
             \x20 mine :: Int\n\
             \x20 mine = pub + 10\n",
        ),
        (
            "Main.cinch",
            "module Main where\n\
             \x20 import Conf (mine, pub, hidden)\n\
             \x20 main :: Int\n\
             \x20 main = if mine == 11 && pub == 1 && hidden == 2 then 0 else 1\n",
        ),
    ]);
    assert_eq!(run_entry(&dir, "Main.cinch").expect("run"), 0);
    let names = iface_value_names(&dir, "Conf");
    assert!(names.contains(&"mine".to_string()), "{names:?}");
    assert!(names.contains(&"pub".to_string()), "{names:?}");
    assert!(names.contains(&"hidden".to_string()), "{names:?}");
}

#[test]
fn named_re_export_is_reachable_by_its_exported_name() {
    let dir = write_project(&[
        (
            "Lib.cinch",
            "module Lib where\n\
             \x20 parse :: Int -> Int\n\
             \x20 parse x = x + 1\n",
        ),
        (
            "Conf.cinch",
            "module Conf where\n\
             \x20 export Lib.parse\n\
             \x20 import Lib\n",
        ),
        (
            "Main.cinch",
            "module Main where\n\
             \x20 import Conf (parse)\n\
             \x20 main :: Int\n\
             \x20 main = if parse 1 == 2 then 0 else 1\n",
        ),
    ]);
    assert_eq!(run_entry(&dir, "Main.cinch").expect("run"), 0);
}

// ---------------------------------------- D108: import renaming/selection

#[test]
fn import_alias_hides_bare_names_and_renames_the_qualifier() {
    let dir = write_project(&[
        (
            "Lib.cinch",
            "module Lib where\n\
             \x20 greet :: Int -> Int\n\
             \x20 greet x = x + 1\n",
        ),
        (
            "Main.cinch",
            "module Main where\n\
             \x20 import Lib as L\n\
             \x20 main :: Int\n\
             \x20 main = if L.greet 1 == 2 then 0 else 1\n",
        ),
    ]);
    assert_eq!(run_entry(&dir, "Main.cinch").expect("run"), 0);
    // The bare name is not in scope.
    let dir = write_project(&[
        (
            "Lib.cinch",
            "module Lib where\n\
             \x20 greet :: Int -> Int\n\
             \x20 greet x = x + 1\n",
        ),
        (
            "Main.cinch",
            "module Main where\n\
             \x20 import Lib as L\n\
             \x20 main :: Int\n\
             \x20 main = greet 1\n",
        ),
    ]);
    let err = check_entry(&dir, "Main.cinch").expect_err("bare name hidden");
    assert!(err.contains("unknown name greet"), "{err}");
}

#[test]
fn member_selection_renames_and_hides_the_unselected() {
    let dir = write_project(&[
        (
            "Lib.cinch",
            "module Lib where\n\
             \x20 one :: Int\n\
             \x20 one = 1\n\
             \x20 two :: Int\n\
             \x20 two = 2\n",
        ),
        (
            "Main.cinch",
            "module Main where\n\
             \x20 import Lib (one as uno, two)\n\
             \x20 main :: Int\n\
             \x20 main = if uno + two == 3 then 0 else 1\n",
        ),
    ]);
    assert_eq!(run_entry(&dir, "Main.cinch").expect("run"), 0);
    // The unrenamed spelling of the renamed member is not in scope.
    let dir = write_project(&[
        (
            "Lib.cinch",
            "module Lib where\n\
             \x20 one :: Int\n\
             \x20 one = 1\n",
        ),
        (
            "Main.cinch",
            "module Main where\n\
             \x20 import Lib (one as uno)\n\
             \x20 main :: Int\n\
             \x20 main = one\n",
        ),
    ]);
    let err = check_entry(&dir, "Main.cinch").expect_err("renamed member");
    assert!(err.contains("unknown name one"), "{err}");
}

#[test]
fn duplicate_unrenamed_imported_names_error_names_both_sources() {
    let dir = write_project(&[
        (
            "A.cinch",
            "module A where\n\
             \x20 shared :: Int\n\
             \x20 shared = 1\n",
        ),
        (
            "B.cinch",
            "module B where\n\
             \x20 shared :: Int\n\
             \x20 shared = 2\n",
        ),
        (
            "Main.cinch",
            "module Main where\n\
             \x20 import A\n\
             \x20 import B\n\
             \x20 main :: Int\n\
             \x20 main = shared\n",
        ),
    ]);
    let err = check_entry(&dir, "Main.cinch").expect_err("duplicate names");
    assert!(
        err.contains("imported from both A and B"),
        "the error names both sources: {err}"
    );
    // Renaming one import is the fix.
    let dir = write_project(&[
        (
            "A.cinch",
            "module A where\n\
             \x20 shared :: Int\n\
             \x20 shared = 1\n",
        ),
        (
            "B.cinch",
            "module B where\n\
             \x20 shared :: Int\n\
             \x20 shared = 2\n",
        ),
        (
            "Main.cinch",
            "module Main where\n\
             \x20 import A\n\
             \x20 import B (shared as theirs)\n\
             \x20 main :: Int\n\
             \x20 main = if shared + theirs == 3 then 0 else 1\n",
        ),
    ]);
    assert_eq!(run_entry(&dir, "Main.cinch").expect("run"), 0);
}

// ---------------------------------------- D109: file-type converters

#[test]
fn json_txt_and_bytes_converters_bind_and_record_provenance() {
    let dir = write_project(&[
        ("config.json", "{\"port\": 8080, \"name\": \"svc\"}"),
        ("note.txt", "hello"),
        ("blob.bytes", "\x01\x02\x03"),
        (
            "Main.cinch",
            "module Main where\n\
             \x20 import data \"config.json\" as config\n\
             \x20 import data \"note.txt\" as note\n\
             \x20 import data \"blob.bytes\" as blob\n\
             \x20 sizes :: Int\n\
             \x20 sizes = if bytes-len blob == 3 && bytes-len (string-to-bytes note) == 5 then 0 else 100\n\
             \x20 main :: Int\n\
             \x20 main = sizes + (case config of\n\
             \x20   JObj k v rest -> case rest of\n\
             \x20     JObj k2 v2 rest2 -> 0\n\
             \x20     JObjEnd -> 1\n\
             \x20     JNull -> 2\n\
             \x20     JBool b -> 3\n\
             \x20     JNum n -> 4\n\
             \x20     JFloat f -> 5\n\
             \x20     JStr s -> 6\n\
             \x20     JArr a t -> 7\n\
             \x20     JArrEnd -> 8\n\
             \x20   JObjEnd -> 9\n\
             \x20   JNull -> 9\n\
             \x20   JBool b -> 9\n\
             \x20   JNum n -> 9\n\
             \x20   JFloat f -> 9\n\
             \x20   JStr s -> 9\n\
             \x20   JArr a t -> 9\n\
             \x20   JArrEnd -> 9)\n",
        ),
    ]);
    assert_eq!(run_entry(&dir, "Main.cinch").expect("run"), 0);
    // Provenance: converter identity and file content hash per binding.
    assert!(manifest_has(&dir, "\"converter\":\"json\""), "json provenance");
    assert!(manifest_has(&dir, "\"converter\":\"txt\""), "txt provenance");
    assert!(manifest_has(&dir, "\"converter\":\"bytes\""), "bytes provenance");
    assert!(manifest_has(&dir, "\"hash\":\""), "content hashes recorded");
    assert!(!manifest_has(&dir, "hello"), "contents stay out of the manifest");
}

#[test]
fn json_decodes_a_declared_record_type() {
    let dir = write_project(&[
        ("config.json", "{\"port\": 8080, \"debug\": true}"),
        (
            "Main.cinch",
            "module Main where\n\
             \x20 record Config where\n\
             \x20   port :: Nat\n\
             \x20   debug :: Bool\n\
             \x20 config :: Config\n\
             \x20 import data \"config.json\" as config\n\
             \x20 main :: Int\n\
             \x20 main = case config of\n\
             \x20   Config { port = p, debug = b } -> if p == 8080 && b then 0 else 1\n",
        ),
    ]);
    assert_eq!(run_entry(&dir, "Main.cinch").expect("run"), 0);
}

#[test]
fn typed_json_f32_rounds_once_at_the_target_precision() {
    // Decimal residuals smaller than f64 precision still decide which f32
    // neighbour is nearest. Include ties in both directions and both signs.
    let cases = [
        ("1.000000059604644775390625", "feq-f32 value 1"),
        ("1.0000000596046447753906250000000000000001", "feq-f32 value (add-f32 1 (div-f32 1 8388608))"),
        ("1.0000001788139343261718749999999999999999", "feq-f32 value (add-f32 1 (div-f32 1 8388608))"),
        ("1.000000178813934326171875", "feq-f32 value (add-f32 1 (div-f32 1 4194304))"),
        ("-1.0000000596046447753906250000000000000001", "feq-f32 value (neg-f32 (add-f32 1 (div-f32 1 8388608)))"),
        ("-1.0000001788139343261718749999999999999999", "feq-f32 value (neg-f32 (add-f32 1 (div-f32 1 8388608)))"),
        ("3.4028235677973366163753939545814256844799999e38", "feq-f32 value 340282346638528859811704183484516925440"),
        ("-0.0", "feq-f32 (div-f32 1 value) (neg-f32 (div-f32 1 0))"),
    ];
    for (number, predicate) in cases {
        let source = format!("module Main where\n  value :: F32\n  import data \"number.json\" as value\n  main :: Int\n  main = if {predicate} then 0 else 1\n");
        let dir = write_project(&[("number.json", number), ("Main.cinch", &source)]);
        assert_eq!(run_entry(&dir, "Main.cinch").expect("typed F32 JSON import"), 0, "decimal {number}");
        assert!(manifest_has(&dir, "\"converter\":\"json\""));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn converter_failures_name_the_file_and_the_converter() {
    let dir = write_project(&[
        ("config.json", "{not json"),
        (
            "Main.cinch",
            "module Main where\n\
             \x20 import data \"config.json\" as config\n\
             \x20 main :: Int\n\
             \x20 main = 0\n",
        ),
    ]);
    let err = check_entry(&dir, "Main.cinch").expect_err("bad json");
    assert!(
        err.contains("`json` converter") && err.contains("config.json"),
        "the error names the file and the converter: {err}"
    );
    let dir = write_project(&[
        ("thing.qoi", "x"),
        (
            "Main.cinch",
            "module Main where\n\
             \x20 import data \"thing.qoi\" as thing\n\
             \x20 main :: Int\n\
             \x20 main = 0\n",
        ),
    ]);
    let err = check_entry(&dir, "Main.cinch").expect_err("unknown extension");
    assert!(err.contains("no converter"), "{err}");
}


#[test]
fn generalized_empty_collection_dictionaries_keep_each_uses_element_type() {
    let dir = write_project(&[("Main.cinch", r#"
module Main where
  is-empty :: forall a. List a -> Bool
  is-empty xs = case xs of Nil -> True; Cons first rest -> False
  main :: Int
  main = let empty = [] in
    if is-empty (empty :: List Nat) && is-empty (empty :: List Bool) then 0 else 1
"#)]);
    assert_eq!(run_entry(&dir, "Main.cinch"), Ok(0));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn dollar_operator_works_infix_and_as_first_class_function() {
    let dir = write_project(&[(
        "Main.cinch",
        r#"
module Main where
  import Data.Option
  import Data.List
  import Function.Combinators

  inc :: Int -> Int
  inc x = x + 1

  double :: Int -> Int
  double x = x * 2

  apply-both :: (Int -> Int) -> (Int -> Int) -> Int -> Int
  apply-both f g x = ($) f (($) g x)

  main :: Int
  main =
    let
      a = inc $ inc $ 40
      b = inc $ case Some 41 of
        Some n -> n
        None -> 0
      c = ($) inc 41
      d = flip ($) 41 inc
      e = apply-both inc double 20
      fs = map (flip ($) 20) [inc, double]
      f-ok = case fs of
        [21, 40] -> True
        _ -> False
    in if a == 42 && b == 42 && c == 42 && d == 42 && e == 41 && f-ok then 0 else 1
"#,
    )]);
    assert_eq!(run_entry(&dir, "Main.cinch"), Ok(0));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn nested_cases_and_infix_block_operands_parse_without_parens() {
    let dir = write_project(&[(
        "Main.cinch",
        r#"
module Main where
  import Data.Option
  import Category.Monad
  import Effect.Sequencing

  nested-case :: Option Int -> Option Int -> Int
  nested-case ox oy = case ox of
    Some a -> case oy of
      Some b -> a + b
      None -> a
    None -> 0

  infix-cases :: Option Int -> Option Int -> Bool
  infix-cases ox oy =
    case ox of
      Some a -> a == 1
      None -> False
    && case oy of
      Some b -> b == 2
      None -> False

  case-prec :: Option Int -> Int
  case-prec ox =
    2 * case ox of
      Some n -> n
      None -> 0
    + 1

  if-and-let-cases :: Bool -> Option Int -> Int
  if-and-let-cases flag ox =
    let
      v = case ox of
        Some n -> n
        None -> 0
    in if flag then case ox of
      Some n -> n + v
      None -> 0
    else case ox of
      Some n -> n
      None -> 1

  do-with-case :: using (seq :: OptionSequencing) => Option Int -> Option Int
  do-with-case ox = do
    a <- case ox of
      Some n -> Some (n + 1)
      None -> None
    pure a

  bind-lambda :: Option Int -> Option Int
  bind-lambda ox = ox >>= \x -> Some (x + 22)

  main :: Int
  main =
    let
      ok1 = nested-case (Some 20) (Some 22) == 42
      ok2 = infix-cases (Some 1) (Some 2) && not (infix-cases (Some 1) None)
      ok3 = case-prec (Some 3) == 7
      ok4 = if-and-let-cases True (Some 21) == 42 && if-and-let-cases False None == 1
      ok5 = case do-with-case (Some 41) of
        Some 42 -> True
        _ -> False
      ok6 = case bind-lambda (Some 20) of
        Some 42 -> True
        _ -> False
    in if ok1 && ok2 && ok3 && ok4 && ok5 && ok6 then 0 else 1
"#,
    )]);
    assert_eq!(run_entry(&dir, "Main.cinch"), Ok(0));
    let _ = std::fs::remove_dir_all(&dir);
}

