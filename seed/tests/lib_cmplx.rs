//! Complex binary64 mathematics (`Data.Complex`) against Go's `math/cmplx` and complex division
//! (`tooling/cmplx_vectors.go`): every function's result on special values (signed zeros, unit
//! values, infinities, NaN), branch cuts, poles, Payne-Hanek range reduction above 2^30,
//! rescaling thresholds, and seeded multi-scale random inputs matches bit for bit (NaN payloads
//! aside).
mod common;

use serde_json::Value;

/// Every fixture key paired with its Cinch checker expression.
const ROWS: &[(&str, &str)] = &[
    ("conj", "unary-c conj"),
    ("exp", "unary-c exp"),
    ("log", "unary-c log"),
    ("log10", "unary-c log10"),
    ("sqrt", "unary-c sqrt"),
    ("sin", "unary-c sin"),
    ("cos", "unary-c cos"),
    ("tan", "unary-c tan"),
    ("cot", "unary-c cot"),
    ("sinh", "unary-c sinh"),
    ("cosh", "unary-c cosh"),
    ("tanh", "unary-c tanh"),
    ("asin", "unary-c asin"),
    ("acos", "unary-c acos"),
    ("atan", "unary-c atan"),
    ("asinh", "unary-c asinh"),
    ("acosh", "unary-c acosh"),
    ("atanh", "unary-c atanh"),
    ("abs", "unary-f abs"),
    ("phase", "unary-f phase"),
    ("polar", "polar-row"),
    ("rect", "rect-row"),
    ("is_nan", "pred-row is-nan"),
    ("is_inf", "pred-row is-inf"),
    ("complex_inf", "const-row complex-inf"),
    ("complex_nan", "const-row complex-nan"),
    ("pow", "binary-c pow"),
    ("div", "binary-c div"),
];

/// Every `math/cmplx` function and overflow-safe `div` matches the Go reference vectors bit for bit.
#[test]
fn cmplx_matches_reference() {
    let f: Value = serde_json::from_str(include_str!("fixtures/cmplx-vectors.json")).unwrap();
    let mut rows: Vec<String> = ROWS
        .iter()
        .map(|(key, check)| format!("{check} {:?}", f[*key].as_str().unwrap()))
        .collect();
    // Extra safety checks: total behavior on Pow(0, complex(NaN, ±Inf)) and aliases.
    rows.push("extra-checks ()".to_string());
    let dir = common::project(
        "cmplx",
        &[
            ("data/float.cinch", include_str!("../prelude/data/float.cinch")),
            ("data/complex.cinch", include_str!("../prelude/data/complex.cinch")),
            ("data/bytes/word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
            ("text/hex.cinch", include_str!("../prelude/text/hex.cinch")),
            (
                "Main.cinch",
                &common::cinch_corpus::fill(&common::cinch_corpus::source("lib_cmplx", "cmplx_matches_reference"), &[("_n_HELPERS", &(helpers_src()).to_string()), ("_p0", &(rows.join(",\n    ")).to_string())]),
            ),
        ],
    );
    assert_eq!(
        common::run(&dir, "Main.cinch"),
        200,
        "the exit status is the first failing row; 200 means all passed"
    );
    common::cleanup(&dir);
}

/// Every public and private declaration in `Data.Complex` has canonical module-owned documentation.
#[test]
fn complex_declarations_have_canonical_documentation() {
    common::assert_documented("Data.Complex", include_str!("../prelude/data/complex.cinch"));
}

/// Checked consumer helpers.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_cmplx", "helpers")
}
