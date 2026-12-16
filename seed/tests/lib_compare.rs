//! Documentation and independent fixture coverage for explicit comparison policies.

mod common;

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
    common::cinch_corpus::source("lib_compare", "compare_header")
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
    common::cinch_corpus::fill(&common::cinch_corpus::source("lib_compare", "compare_scalar_source"), &[("_p0", &(compare_header()).to_string()), ("_n_stored", &(stored).to_string()), ("_p1", &(corpus_runner::list_of(&values)).to_string()), ("_n_a_expr", &(a_expr).to_string()), ("_n_b_expr", &(b_expr).to_string()), ("_n_extra", &(extra).to_string()), ("_n_kind", &(kind).to_string())])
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
    let mut src = common::cinch_corpus::fill(&common::cinch_corpus::source("lib_compare", "compare_defaults_source"), &[("_p0", &(compare_header()).to_string())]);
    for (i, expr) in checks.iter().enumerate() {
        src.push_str(&common::cinch_corpus::fill(&common::cinch_corpus::source("lib_compare", "compare_defaults_source_2"), &[("_p0", &(i + 1).to_string()), ("_n_i", &(i).to_string()), ("_n_expr", &(expr).to_string()), ("_p1", &(i + 1).to_string()), ("_p2", &(i + 1).to_string())]));
    }
    src.push_str(&common::cinch_corpus::fill(&common::cinch_corpus::source("lib_compare", "compare_defaults_source_3"), &[("_p0", &(checks.len()).to_string()), ("_p1", &(checks.len()).to_string())]));
    src
}

/// Public and private declarations must have canonical Cinch documentation.
#[test]
fn comparison_declarations_have_canonical_documentation() {
    let parsed = cinch::cinchdoc::parse_source(
        include_str!("../prelude/data/compare.cinch"),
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
    let compare_src = include_str!("../prelude/data/compare.cinch");
    std::fs::write(work.path().join("data/compare.cinch"), compare_src).unwrap();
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
