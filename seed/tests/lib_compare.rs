//! Documentation and independent fixture coverage for explicit comparison policies.

#[path = "common/corpus_frontend.rs"]
mod corpus_frontend;
#[path = "common/corpus_runner.rs"]
mod corpus_runner;

fn compare_text_literal(value: &str) -> String {
    serde_json::to_string(value)
        .unwrap()
        .replace("\\u0000", "\\u{0}")
}

fn compare_header() -> &'static str {
    r#"module Main where
  import Data.Compare
  import Data.Machine
  import Data.Ordering
  import Data.Core
  import Data.String

  -- | Construct an exact binary32 fixture through an actual foreign object.
  foreign import ccall "compare_from_f32" from-f32 :: U32 ->{Global} F32
  -- | Read exact binary32 result bits through an actual foreign object.
  foreign import ccall "compare_bits_f32" bits-f32 :: F32 ->{Global} U32
  -- | Construct an exact binary64 fixture through an actual foreign object.
  foreign import ccall "compare_from_f64" from-f64 :: U64 ->{Global} F64
  -- | Read exact binary64 result bits through an actual foreign object.
  foreign import ccall "compare_bits_f64" bits-f64 :: F64 ->{Global} U64

  -- | Project a comparison to the independent reference's numeric result.
  code :: Ordering -> I32
  code x = case x of
    LT -> -1
    EQ -> 0
    GT -> 1
"#
}

fn compare_scalar_source(kind: &str, rows: &[serde_json::Value]) -> String {
    let is_float = kind == "F32" || kind == "F64";
    let is_string = kind == "String";
    let stored = if is_float {
        format!("U{}", &kind[1..])
    } else {
        kind.to_owned()
    };
    let q = kind.to_lowercase();
    let mut values = Vec::with_capacity(rows.len());
    for row in rows {
        let raw = |v: &serde_json::Value| -> String {
            v.as_str().map(str::to_owned).unwrap_or_else(|| v.to_string())
        };
        let a = if is_string {
            compare_text_literal(row["x"].as_str().unwrap())
        } else {
            raw(&row["x"])
        };
        let b = if is_string {
            compare_text_literal(row["y"].as_str().unwrap())
        } else {
            raw(&row["y"])
        };
        let less = if row["less"].as_bool().unwrap() {
            "True"
        } else {
            "False"
        };
        values.push(format!("({a}, ({b}, ({}, {less})))", row["compare"]));
    }
    let a_expr = if is_float { format!("from-{q} x") } else { "x".to_owned() };
    let b_expr = if is_float { format!("from-{q} y") } else { "y".to_owned() };
    let extra = if is_float {
        format!(" && eq-i32 (code (compare-{q} a b)) expected && less-{q} a b == expectedLess")
    } else {
        String::new()
    };
    format!(
        "{}\n\
         \x20 -- | Frozen operands and independent expected comparison/precedence results.\n\
         \x20 fixtures :: List ({stored}, ({stored}, (I32, Bool)))\n\
         \x20 fixtures = {}\n\n\
         \x20 -- | Validate every frozen row, returning its one-based index on failure.\n\
         \x20 check :: List ({stored}, ({stored}, (I32, Bool))) -> Int ->{{Global}} Int\n\
         \x20 check rows index = case rows of\n\
         \x20   Nil -> 0\n\
         \x20   Cons row rest -> case row of\n\
         \x20     (x, pair) -> case pair of\n\
         \x20       (y, expectedPair) -> case expectedPair of\n\
         \x20         (expected, expectedLess) ->\n\
         \x20           let a = {a_expr} in\n\
         \x20           let b = {b_expr} in\n\
         \x20           if eq-i32 (code (compare a b)) expected && less a b == expectedLess{extra}\n\
         \x20           then check rest (index + 1) else index\n\n\
         \x20 -- | Run the entire {kind} comparison corpus.\n\
         \x20 main :: Unit ->{{Global}} Int\n\
         \x20 main unit = check fixtures 1\n",
        compare_header(),
        corpus_runner::list_of(&values),
    )
}

fn compare_defaults_source(data: &serde_json::Value) -> String {
    let mut checks: Vec<String> = Vec::new();
    for t in [
        "I8", "I16", "I32", "I64", "Isize", "U8", "U16", "U32", "U64", "Usize", "Int", "Nat",
    ] {
        checks.push(format!("is-default (default-value :: {t})"));
        checks.push(format!("is-default (first-non-default (Nil :: List {t}))"));
        checks.push(format!(
            "is-default (first-non-default (Cons (0 :: {t}) (Cons 0 Nil)))"
        ));
        checks.push(format!(
            "first-non-default (Cons (0 :: {t}) (Cons 7 (Cons 8 Nil))) == (7 :: {t})"
        ));
    }
    checks.extend([
        "first-non-default (Cons \"\" (Cons \"雪\" (Cons \"later\" Nil))) == \"雪\"".into(),
        "is-default (first-non-default (Nil :: List String))".into(),
        "first-non-default (Cons False (Cons True Nil))".into(),
        "first-non-default (Cons '\\u{0}' (Cons '雪' Nil)) == '雪'".into(),
        "is-default (first-non-default (Nil :: List Unit))".into(),
        "eq-i32 (first-non-default-by 99 (\\x -> eq-i32 x 0) Nil) 99".into(),
        "eq-i32 (first-non-default-by 99 (\\x -> eq-i32 x 0) (Cons 0 (Cons 42 Nil))) 42".into(),
        "eq-i32 (first-non-default-by 99 (\\x -> eq-i32 x 0) (Cons 0 (Cons 0 Nil))) 99".into(),
        "case first-non-default (Cons Blank (Cons (Value 0) (Cons (Value 7) Nil))) of Blank -> False; Value x -> eq-i32 x 0".into(),
        "eq-i32 (code (compare (Value 1) (Value 2))) -1".into(),
        "eq-i32 (code (compare (123456789012345678901234567890 :: Int) 0)) 1".into(),
        "eq-i32 (code (compare (123456789012345678901234567890 :: Nat) 0)) 1".into(),
        "eq-i32 (code (compare 'é' '雪')) -1".into(),
    ]);
    for (width, negative, nan) in [
        (32u32, 0x8000_0000u64, 0xffc0_1234u64),
        (64u32, 0x8000_0000_0000_0000u64, 0xfff8_1234_1234_5678u64),
    ] {
        let q = format!("f{width}");
        let u = format!("u{width}");
        checks.push(format!(
            "eq-{u} (bits-{q} (first-non-default (Nil :: List F{width}))) 0"
        ));
        checks.push(format!("is-default (from-{q} {negative})"));
        checks.push(format!(
            "eq-{u} (bits-{q} (first-non-default (Cons (from-{q} {negative}) Nil))) 0"
        ));
        checks.push(format!(
            "eq-{u} (bits-{q} (first-non-default (Cons (from-{q} {negative}) (Cons (from-{q} {nan}) Nil)))) {nan}"
        ));
        checks.push(format!("not (is-default (from-{q} {nan}))"));
        checks.push(format!(
            "eq-{u} (bits-{q} (first-non-default-by (from-{q} {negative}) (\\x -> feq-{q} x (i32-to-{q} 0)) Nil)) {negative}"
        ));
        let mut distinct: std::collections::BTreeSet<u64> = data[&q]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["x"].as_u64().unwrap())
            .collect();
        distinct.remove(&0);
        distinct.remove(&negative);
        for bits in distinct {
            checks.push(format!(
                "eq-{u} (bits-{q} (first-non-default (Cons (i32-to-{q} 0) (Cons (from-{q} {bits}) (Cons (i32-to-{q} 1) Nil))))) {bits}"
            ));
        }
    }
    let mut src = format!(
        "{}\n\
         \x20 -- | A custom record-like value with an explicit distinguished default.\n\
         \x20 data Choice where\n\
         \x20   -- | No candidate has been supplied.\n\
         \x20   Blank :: Choice\n\
         \x20   -- | A present payload, including zero.\n\
         \x20   Value :: I32 -> Choice\n\
         \x20 -- | A custom default proves first-non-default needs no global Eq instance.\n\
         \x20 implicit instance Default_Choice :: Default Choice where\n\
         \x20   default-value = Blank\n\
         \x20   is-default x = case x of Blank -> True; Value _ -> False\n\
         \x20 -- | Order absence before present values, then compare their payloads.\n\
         \x20 implicit instance Compare_Choice :: Compare Choice where\n\
         \x20   compare x y = case x of\n\
         \x20     Blank -> case y of Blank -> EQ; Value _ -> LT\n\
         \x20     Value a -> case y of Blank -> GT; Value b -> compare a b\n",
        compare_header()
    );
    for (i, expr) in checks.iter().enumerate() {
        src.push_str(&format!(
            "\n  -- | Check default/selection policy case {}.\n\
             \x20 step{i} :: Unit ->{{Global}} Int\n\
             \x20 step{i} unit = if ({expr}) then step{} unit else {}\n",
            i + 1,
            i + 1,
            i + 1,
        ));
    }
    src.push_str(&format!(
        "\n  -- | Successful termination of the policy corpus.\n\
         \x20 step{} :: Unit ->{{Global}} Int\n\
         \x20 step{} unit = 0\n\n\
         \x20 -- | Run every default/selection policy assertion.\n\
         \x20 main :: Unit ->{{Global}} Int\n\
         \x20 main unit = step0 unit\n",
        checks.len(),
        checks.len(),
    ));
    src
}

/// Public and private declarations must have canonical Cinch documentation.
#[test]
fn comparison_declarations_have_canonical_documentation() {
    let parsed = cinch::cinchdoc::parse_source(
        include_str!("../prelude/Data/Compare.cinch"),
        Some("Data.Compare"),
        "Data.Compare",
        None,
        false,
    )
    .unwrap();
    assert!(parsed.doc.is_some());
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    assert!(parsed.orphans.is_empty(), "{:?}", parsed.orphans);
    let mut declarations = Vec::new();
    cinch::cinchdoc::flatten(&parsed.declarations, &mut declarations);
    for declaration in declarations {
        let doc = declaration
            .doc
            .as_ref()
            .unwrap_or_else(|| panic!("{}: missing canonical documentation", declaration.id));
        assert!(!doc.legacy, "{}", declaration.id);
        let prose = doc.markdown.to_lowercase();
        assert!(!prose.contains("golang") && !prose.contains("go's") && !prose.contains("go "));
    }
}

/// The frozen corpus covers every operand pair, including NaN payloads and zero signs.
#[test]
fn comparison_fixture_corpus_is_complete() {
    let fixtures: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/compare-vectors.json")).unwrap();
    for field in ["f32", "f64"] {
        let rows = fixtures[field].as_array().unwrap();
        assert_eq!(rows.len(), 19 * 19, "{field}");
        assert!(rows
            .iter()
            .any(|row| row["compare"] == -1 && row["less"] == true));
        assert!(rows
            .iter()
            .any(|row| row["compare"] == 0 && row["less"] == false));
        assert!(rows
            .iter()
            .any(|row| row["compare"] == 1 && row["less"] == false));
    }
    assert_eq!(fixtures["integers"].as_array().unwrap().len(), 12 * 25);
    assert_eq!(fixtures["strings"].as_array().unwrap().len(), 10 * 10);
}

/// Execute the committed fixtures through the selected public CLI under both heap profiles.
#[test]
fn selected_cli_executes_comparison_fixtures_with_normal_and_poison_profiles() {
    use serde_json::{json, Value};
    use std::path::Path;

    let compiler_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let repository = compiler_root.parent().unwrap();
    let runtime = compiler_root.join("runtime/target/release/libcinchruntime.a");
    let work = tempfile::tempdir().unwrap();
    let frontend = corpus_frontend::Frontend::selected(&runtime);

    let data: Value = serde_json::from_str(include_str!("fixtures/compare-vectors.json")).unwrap();
    let compare_src = include_str!("../prelude/Data/Compare.cinch");
    std::fs::write(work.path().join("Data.Compare.cinch"), compare_src).unwrap();
    let i8_rows: Vec<Value> = data["integers"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["type"].as_str() == Some("I8"))
        .cloned()
        .collect();
    let cases = [
        ("I8", compare_scalar_source("I8", &i8_rows)),
        ("F32", compare_scalar_source("F32", data["f32"].as_array().unwrap())),
        ("Default", compare_defaults_source(&data)),
        ("String", compare_scalar_source("String", data["strings"].as_array().unwrap())),
    ];

    let bits_o = work.path().join("bits.o");
    corpus_runner::run_cmd(
        &[
            corpus_runner::clang_bin(),
            "-O2".into(),
            "-c".into(),
            repository.join("tooling/data/compare-bits.c").to_string_lossy().into_owned(),
            "-o".into(),
            bits_o.to_string_lossy().into_owned(),
        ],
        work.path(),
        &[],
    );

    let prepared = match &frontend {
        corpus_frontend::Frontend::Rust(rt) => corpus_runner::PreparedFrontend::prepare_rust(
            std::path::PathBuf::from(env!("CARGO_BIN_EXE_cinch")),
            rt,
            work.path(),
        ),
        corpus_frontend::Frontend::Native(dir) => {
            corpus_runner::PreparedFrontend::prepare_native(dir, false)
        }
    };

    let mut runs = Vec::new();
    for (name, consumer_src) in &cases {
        std::fs::write(work.path().join("Main.cinch"), consumer_src).unwrap();
        std::fs::write(
            work.path().join("bundle.source"),
            format!("{compare_src}\n{consumer_src}"),
        )
        .unwrap();
        runs.push(prepared.compile_link_and_run_case(work.path(), name, &[&bits_o], 2, false));
    }

    let mut report = json!({
        "format": 1,
        "compiler_host_stack_bytes": corpus_runner::COMPILER_HOST_STACK_BYTES,
        "frontends": { prepared.label: prepared.identity },
        "runs": runs,
    });
    if let Some(init) = prepared.runtime_init {
        report["runtime_initialization"] = init;
    }

    assert_eq!(report["compiler_host_stack_bytes"], 64 * 1024 * 1024);
    frontend.check_identity(&report);
    let rows = report["runs"].as_array().unwrap();
    assert_eq!(rows.len(), 4);
    let groups: std::collections::BTreeSet<_> = rows
        .iter()
        .map(|row| row["case"].as_str().unwrap())
        .collect();
    assert_eq!(
        groups,
        ["Default", "F32", "I8", "String"].into_iter().collect()
    );
    for row in rows {
        assert_eq!(row["frontend"], frontend.label());
        let profiles = row["profiles"].as_array().unwrap();
        assert_eq!(profiles.len(), 2);
        for (profile, (poison, heap)) in profiles.iter().zip([("0", "32M"), ("1", "256M")]) {
            assert_eq!(profile["poison"], poison);
            assert_eq!(profile["heap"], heap);
            assert_eq!(profile["stack"], "8M");
            assert!(profile["stderr"].as_str().unwrap().contains("leaked=0"));
        }
    }
}
