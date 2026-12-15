//! Differential test suite verifying Text.Strconv against independent Go 1.24
//! strconv reference vectors (`tooling/strconv_vectors.go` -> `fixtures/strconv-vectors.json`).
mod common;

use serde_json::Value;

fn hex_of(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.as_bytes() {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

fn cinch_i64(v: i64) -> String {
    if v == i64::MIN {
        "min-bound-i64".into()
    } else if v < 0 {
        format!("(wrapping-neg-i64 {})", -v)
    } else {
        format!("{v}")
    }
}

fn cinch_err_opt(err: &str) -> &'static str {
    match err {
        "" => "None",
        "syntax" => "(Some StrconvSyntax)",
        "range" => "(Some StrconvRange)",
        "bad_base" => "(Some StrconvBadBase)",
        "bad_bit_size" => "(Some StrconvBadBitSize)",
        "bad_format" => "(Some StrconvBadFormat)",
        other => panic!("unexpected error class: {other}"),
    }
}

fn run_strconv_rows(tag: &str, rows: &[String]) {
    let main_src = format!(
        "{HELPERS}\n-- | Evaluate every vector row and return 200 on full pass or the failing row index.\nmain: Int\nmain = first [\n    {}\n  ] 0\n",
        rows.join(",\n    ")
    , HELPERS = helpers_src());
    let dir = common::project(
        tag,
        &[
            ("data/float.cinch", include_str!("../prelude/data/float.cinch")),
            (
                "data/unicode/tables.cinch",
                include_str!("../prelude/data/unicode/tables.cinch"),
            ),
            (
                "data/unicode/kernel.cinch",
                include_str!("../prelude/data/unicode/kernel.cinch"),
            ),
            (
                "text/strconv.cinch",
                include_str!("../prelude/text/strconv.cinch"),
            ),
            ("text/hex.cinch", include_str!("../prelude/text/hex.cinch")),
            ("Main.cinch", &main_src),
        ],
    );
    let code = common::run(&dir, "Main.cinch");
    common::cleanup(&dir);
    assert_eq!(
        code, 200,
        "{tag}: failed at row {code}: {}",
        rows.get(code as usize).map(String::as_str).unwrap_or("<out of range>")
    );
}

fn fixtures() -> Value {
    serde_json::from_str(include_str!("fixtures/strconv-vectors.json")).unwrap()
}

/// Every public and private declaration in Text.Strconv has canonical documentation.
#[test]
fn strconv_declarations_have_canonical_documentation() {
    common::assert_documented("Text.Strconv", include_str!("../prelude/text/strconv.cinch"));
}

/// Booleans and integers: parse-bool, format-bool, parse-int, parse-uint, atoi, format-int, format-uint, itoa.
#[test]
fn strconv_bool_and_int_vectors() {
    let f = fixtures();
    let mut rows = Vec::new();

    for v in f["parse_bool"].as_array().unwrap() {
        let inp = hex_of(v["input"].as_str().unwrap());
        let val = if v["value"].as_bool().unwrap() { "True" } else { "False" };
        let err = cinch_err_opt(v["err"].as_str().unwrap());
        rows.push(format!("chk-pbool \"{inp}\" {val} {err}"));
    }
    for v in f["format_bool"].as_array().unwrap() {
        let inp = if v["input"].as_bool().unwrap() { "True" } else { "False" };
        let out = hex_of(v["out"].as_str().unwrap());
        rows.push(format!("format-bool {inp} == hs \"{out}\""));
    }
    for v in f["parse_int"].as_array().unwrap() {
        let inp = hex_of(v["input"].as_str().unwrap());
        let base = cinch_i64(v["base"].as_i64().unwrap());
        let bits = cinch_i64(v["bit_size"].as_i64().unwrap());
        let val = cinch_i64(v["value"].as_i64().unwrap());
        let err = cinch_err_opt(v["err"].as_str().unwrap());
        rows.push(format!("chk-pint \"{inp}\" {base} {bits} {val} {err}"));
    }
    for v in f["parse_uint"].as_array().unwrap() {
        let inp = hex_of(v["input"].as_str().unwrap());
        let base = cinch_i64(v["base"].as_i64().unwrap());
        let bits = cinch_i64(v["bit_size"].as_i64().unwrap());
        let val = v["value"].as_u64().unwrap();
        let err = cinch_err_opt(v["err"].as_str().unwrap());
        rows.push(format!("chk-puint \"{inp}\" {base} {bits} {val} {err}"));
    }
    for v in f["atoi"].as_array().unwrap() {
        let inp = hex_of(v["input"].as_str().unwrap());
        let val = cinch_i64(v["value"].as_i64().unwrap());
        let err = cinch_err_opt(v["err"].as_str().unwrap());
        rows.push(format!("chk-atoi \"{inp}\" {val} {err}"));
    }
    for v in f["format_int"].as_array().unwrap() {
        let val = cinch_i64(v["value"].as_i64().unwrap());
        let base = cinch_i64(v["base"].as_i64().unwrap());
        let out = hex_of(v["out"].as_str().unwrap());
        rows.push(format!("chk-fint {val} {base} \"{out}\""));
    }
    for v in f["format_uint"].as_array().unwrap() {
        let val = v["value"].as_u64().unwrap();
        let base = cinch_i64(v["base"].as_i64().unwrap());
        let out = hex_of(v["out"].as_str().unwrap());
        rows.push(format!("chk-fuint {val} {base} \"{out}\""));
    }

    run_strconv_rows("strconv-bool-int", &rows);
}

/// Floating-point parsing: all 318 decimal, hexadecimal, special, midpoint, double-rounding, and error vectors.
#[test]
fn strconv_parse_float_vectors() {
    let f = fixtures();
    let mut rows = Vec::new();
    for v in f["parse_float"].as_array().unwrap() {
        let inp = hex_of(v["input"].as_str().unwrap());
        let bits_size = v["bit_size"].as_i64().unwrap();
        let raw_bits = v["bits"].as_u64().unwrap();
        let is_nan = if v["is_nan"].as_bool().unwrap() { "True" } else { "False" };
        let err = cinch_err_opt(v["err"].as_str().unwrap());
        if bits_size == 64 {
            rows.push(format!("chk-pf64 \"{inp}\" {raw_bits} {is_nan} {err}"));
        } else {
            rows.push(format!("chk-pf32 \"{inp}\" {raw_bits} {is_nan} {err}"));
        }
    }
    run_strconv_rows("strconv-parse-float", &rows);
}

/// Floating-point formatting (binary64): formats b, e, E, f, g, G, x, X across shortest and explicit precisions.
#[test]
fn strconv_format_float_64_vectors() {
    let f = fixtures();
    let f64_rows: Vec<String> = f["format_float"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|v| v["bit_size"].as_i64().unwrap() == 64)
        .map(|v| {
            let bits = v["bits"].as_u64().unwrap();
            let fmt = v["fmt"].as_str().unwrap().chars().next().unwrap();
            let prec = cinch_i64(v["prec"].as_i64().unwrap());
            let out = hex_of(v["out"].as_str().unwrap());
            format!("chk-ff64 {bits} '{fmt}' {prec} \"{out}\"")
        })
        .collect();
    assert!(!f64_rows.is_empty());
    for (idx, chunk) in f64_rows.chunks(500).enumerate() {
        run_strconv_rows(&format!("strconv-ff64-{idx}"), chunk);
    }
}

/// Floating-point formatting (binary32): formats b, e, E, f, g, G, x, X across shortest and explicit precisions.
#[test]
fn strconv_format_float_32_vectors() {
    let f = fixtures();
    let f32_rows: Vec<String> = f["format_float"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|v| v["bit_size"].as_i64().unwrap() == 32)
        .map(|v| {
            let bits = v["bits"].as_u64().unwrap();
            let fmt = v["fmt"].as_str().unwrap().chars().next().unwrap();
            let prec = cinch_i64(v["prec"].as_i64().unwrap());
            let out = hex_of(v["out"].as_str().unwrap());
            format!("chk-ff32 {bits} '{fmt}' {prec} \"{out}\"")
        })
        .collect();
    assert!(!f32_rows.is_empty());
    for (idx, chunk) in f32_rows.chunks(500).enumerate() {
        run_strconv_rows(&format!("strconv-ff32-{idx}"), chunk);
    }
}

/// Edge-case and exact round-trip verification for Dragonbox F64/F32 and JSON shortest formatting.
#[test]
fn strconv_dragonbox_edge_cases_and_round_trips() {
    let f64_cases: Vec<u64> = vec![
        0.0f64.to_bits(),
        (-0.0f64).to_bits(),
        1.0f64.to_bits(),
        (-1.0f64).to_bits(),
        2.5f64.to_bits(),
        (-42.625f64).to_bits(),
        0.1f64.to_bits(),
        0.2f64.to_bits(),
        0.3f64.to_bits(),
        1u64,                       // smallest positive subnormal 5e-324
        (1u64 << 63) | 1u64,        // negative smallest subnormal
        (1u64 << 52) - 1,           // largest subnormal
        1u64 << 52,                 // f64::MIN_POSITIVE
        (1u64 << 52) + 1,           // smallest normal + 1 ulp
        f64::MAX.to_bits(),         // max finite
        (-f64::MAX).to_bits(),      // min finite
        0x3e60_0000_0000_0000u64,   // 2^-25 exact binary halfway tie
        (1e-7f64).to_bits(),
        (1e-6f64).to_bits(),
        (1e-5f64).to_bits(),
        (1e-4f64).to_bits(),
        (1e5f64).to_bits(),
        (1e6f64).to_bits(),
        (1e20f64).to_bits(),
        (1e21f64).to_bits(),
        std::f64::consts::PI.to_bits(),
        std::f64::consts::E.to_bits(),
    ];
    let f32_cases: Vec<u32> = vec![
        0.0f32.to_bits(),
        (-0.0f32).to_bits(),
        1.0f32.to_bits(),
        (-1.0f32).to_bits(),
        0.1f32.to_bits(),
        0.2f32.to_bits(),
        0.3f32.to_bits(),
        1u32,                       // smallest f32 subnormal
        (1u32 << 31) | 1u32,        // negative smallest f32 subnormal
        (1u32 << 23) - 1,           // largest f32 subnormal
        1u32 << 23,                 // f32::MIN_POSITIVE
        (1u32 << 23) + 1,
        f32::MAX.to_bits(),
        (-f32::MAX).to_bits(),
        (1e-7f32).to_bits(),
        (1e-6f32).to_bits(),
        (1e-5f32).to_bits(),
        (1e20f32).to_bits(),
        (1e21f32).to_bits(),
        std::f32::consts::PI.to_bits(),
    ];
    let mut rows: Vec<String> = Vec::new();
    for bits in f64_cases {
        rows.push(format!("chk-rt64 {bits}"));
    }
    for bits in f32_cases {
        rows.push(format!("chk-rt32 {bits}"));
    }
    // Verify exact Dragonbox (sig, exp10) parts on canonical cases (including 2^-25 round-to-even tie)
    rows.push("chk-db64 0 0 0".into());
    rows.push(format!("chk-db64 {} 0 0", (-0.0f64).to_bits()));
    rows.push(format!("chk-db64 {} 1 0", 1.0f64.to_bits()));
    rows.push(format!("chk-db64 {} 25 (wrapping-neg-i64 1)", 2.5f64.to_bits()));
    rows.push(format!("chk-db64 {} 29802322387695312 (wrapping-neg-i64 24)", 0x3e60_0000_0000_0000u64)); // 2^-25
    rows.push("chk-db32 0 0 0".into());
    rows.push(format!("chk-db32 {} 0 0", (-0.0f32).to_bits()));
    rows.push(format!("chk-db32 {} 1 (wrapping-neg-i64 1)", (0.1f32).to_bits()));
    rows.push(format!("chk-db32 {} 2 (wrapping-neg-i64 1)", (0.2f32).to_bits()));
    run_strconv_rows("strconv-dragonbox-edges", &rows);
}

/// Quoting, unquoting, quoted-prefix, unquote-char, can-backquote, is-print, and is-graphic vectors.
#[test]
fn strconv_quote_unquote_and_rune_vectors() {
    let f = fixtures();
    let mut rows = Vec::new();

    for v in f["quote"].as_array().unwrap() {
        let inp_hex = v["input_hex"].as_str().unwrap();
        let valid_utf8 = if v["valid_utf8"].as_bool().unwrap() { "True" } else { "False" };
        let q = hex_of(v["quote"].as_str().unwrap());
        let a = hex_of(v["ascii"].as_str().unwrap());
        let g = hex_of(v["graphic"].as_str().unwrap());
        rows.push(format!("chk-quote \"{inp_hex}\" {valid_utf8} \"{q}\" \"{a}\" \"{g}\""));
    }
    for v in f["quote_rune"].as_array().unwrap() {
        let code = v["code"].as_i64().unwrap();
        let q = hex_of(v["quote"].as_str().unwrap());
        let a = hex_of(v["ascii"].as_str().unwrap());
        let g = hex_of(v["graphic"].as_str().unwrap());
        rows.push(format!("chk-qrune {code} \"{q}\" \"{a}\" \"{g}\""));
    }
    for v in f["unquote"].as_array().unwrap() {
        let inp = hex_of(v["input"].as_str().unwrap());
        let out_hex = v["out_hex"].as_str().unwrap();
        let valid_utf8 = if v["valid_utf8"].as_bool().unwrap() { "True" } else { "False" };
        let err = cinch_err_opt(v["err"].as_str().unwrap());
        rows.push(format!("chk-unquote \"{inp}\" \"{out_hex}\" {valid_utf8} {err}"));
    }
    for v in f["quoted_prefix"].as_array().unwrap() {
        let inp = hex_of(v["input"].as_str().unwrap());
        let out = hex_of(v["out"].as_str().unwrap());
        let err = cinch_err_opt(v["err"].as_str().unwrap());
        rows.push(format!("chk-qprefix \"{inp}\" \"{out}\" {err}"));
    }
    for v in f["unquote_char"].as_array().unwrap() {
        let inp = hex_of(v["input"].as_str().unwrap());
        let q = v["quote"].as_i64().unwrap();
        let val = v["value"].as_i64().unwrap();
        let mb = if v["multibyte"].as_bool().unwrap() { "True" } else { "False" };
        let tail = hex_of(v["tail"].as_str().unwrap());
        let err = cinch_err_opt(v["err"].as_str().unwrap());
        rows.push(format!("chk-uchar \"{inp}\" {q} {val} {mb} \"{tail}\" {err}"));
    }
    for v in f["can_backquote"].as_array().unwrap() {
        let inp = hex_of(v["input"].as_str().unwrap());
        let out = if v["out"].as_bool().unwrap() { "True" } else { "False" };
        rows.push(format!("can-backquote (hs \"{inp}\") == {out}"));
    }
    for v in f["rune_class"].as_array().unwrap() {
        let code = v["code"].as_i64().unwrap();
        let ip = if v["is_print"].as_bool().unwrap() { "True" } else { "False" };
        let ig = if v["is_graphic"].as_bool().unwrap() { "True" } else { "False" };
        rows.push(format!("chk-rclass {code} {ip} {ig}"));
    }

    run_strconv_rows("strconv-quote-rune", &rows);
}

/// Complex number parsing and formatting (complex128 and complex64).
#[test]
fn strconv_complex_vectors() {
    let f = fixtures();
    let mut rows = Vec::new();
    for v in f["parse_complex"].as_array().unwrap() {
        let inp = hex_of(v["input"].as_str().unwrap());
        let bits_size = v["bit_size"].as_i64().unwrap();
        let rb = v["real_bits"].as_u64().unwrap();
        let rnan = if v["real_is_nan"].as_bool().unwrap() { "True" } else { "False" };
        let ib = v["imag_bits"].as_u64().unwrap();
        let inan = if v["imag_is_nan"].as_bool().unwrap() { "True" } else { "False" };
        let err = cinch_err_opt(v["err"].as_str().unwrap());
        if bits_size == 128 {
            rows.push(format!("chk-pc128 \"{inp}\" {rb} {rnan} {ib} {inan} {err}"));
        } else {
            rows.push(format!("chk-pc64 \"{inp}\" {rb} {rnan} {ib} {inan} {err}"));
        }
    }
    for v in f["format_complex"].as_array().unwrap() {
        let rb = v["real_bits"].as_u64().unwrap();
        let ib = v["imag_bits"].as_u64().unwrap();
        let fmt = v["fmt"].as_str().unwrap().chars().next().unwrap();
        let prec = cinch_i64(v["prec"].as_i64().unwrap());
        let bits_size = v["bit_size"].as_i64().unwrap();
        let out = hex_of(v["out"].as_str().unwrap());
        if bits_size == 128 {
            rows.push(format!("chk-fc128 {rb} {ib} '{fmt}' {prec} \"{out}\""));
        } else {
            rows.push(format!("chk-fc64 {rb} {ib} '{fmt}' {prec} \"{out}\""));
        }
    }
    run_strconv_rows("strconv-complex", &rows);
}

/// Append APIs, prefix immutability, int-size, and explicit error contracts (bad base, bad format, messages).
#[test]
fn strconv_append_and_error_contracts() {
    let rows: Vec<String> = vec![
        "int-size == 64".into(),
        "strconv-error-message StrconvSyntax == \"invalid syntax\"".into(),
        "strconv-error-message StrconvRange == \"value out of range\"".into(),
        "strconv-error-message StrconvBadBase == \"invalid base\"".into(),
        "strconv-error-message StrconvBadBitSize == \"invalid bit size\"".into(),
        "strconv-error-message StrconvBadFormat == \"invalid format\"".into(),
        "append-bool (string-to-bytes \"v=\") True == string-to-bytes \"v=true\"".into(),
        "append-bool (string-to-bytes \"v=\") False == string-to-bytes \"v=false\"".into(),
        "(case append-int (string-to-bytes \"x=\") (wrapping-neg-i64 42) 16 of Ok b -> b == string-to-bytes \"x=-2a\"; Err _ -> False)".into(),
        "(case append-int (string-to-bytes \"x=\") 10 1 of Err StrconvBadBase -> True; _ -> False)".into(),
        "(case append-uint (string-to-bytes \"u=\") 255 16 of Ok b -> b == string-to-bytes \"u=ff\"; Err _ -> False)".into(),
        "(case append-uint (string-to-bytes \"u=\") 10 37 of Err StrconvBadBase -> True; _ -> False)".into(),
        "(case format-int 10 1 of Err StrconvBadBase -> True; _ -> False)".into(),
        "(case format-int 10 37 of Err StrconvBadBase -> True; _ -> False)".into(),
        "(case format-uint 10 1 of Err StrconvBadBase -> True; _ -> False)".into(),
        "(case format-uint 10 37 of Err StrconvBadBase -> True; _ -> False)".into(),
        "(case append-float64 (string-to-bytes \"f=\") (f64-from-bits 4609434218613702656) 'f' 2 of Ok b -> b == string-to-bytes \"f=1.50\"; Err _ -> False)".into(),
        "(case append-float32 (string-to-bytes \"f=\") (f32-from-bits 1069547520) 'f' 2 of Ok b -> b == string-to-bytes \"f=1.50\"; Err _ -> False)".into(),
        "(case format-float64 1 'z' (wrapping-neg-i64 1) of Err StrconvBadFormat -> True; _ -> False)".into(),
        "(case format-float32 1 'z' (wrapping-neg-i64 1) of Err StrconvBadFormat -> True; _ -> False)".into(),
        "(case append-float64 (bytes-new 0) 1 'q' 2 of Err StrconvBadFormat -> True; _ -> False)".into(),
        "(case append-float32 (bytes-new 0) 1 'q' 2 of Err StrconvBadFormat -> True; _ -> False)".into(),
        "(case format-complex128 (1, 2) 'z' (wrapping-neg-i64 1) of Err StrconvBadFormat -> True; _ -> False)".into(),
        "(case format-complex64 (1, 2) 'z' (wrapping-neg-i64 1) of Err StrconvBadFormat -> True; _ -> False)".into(),
        "append-quote (string-to-bytes \"q:\") \"hi\" == string-to-bytes \"q:\\\"hi\\\"\"".into(),
        "append-quote-to-ascii (string-to-bytes \"q:\") \"世\" == string-to-bytes \"q:\\\"\\\\u4e16\\\"\"".into(),
        "append-quote-to-graphic (string-to-bytes \"q:\") \"\\u{00a0}\" == string-to-bytes \"q:\\\"\\u{00a0}\\\"\"".into(),
        "append-quote-rune (string-to-bytes \"r:\") 'a' == string-to-bytes \"r:'a'\"".into(),
        "append-quote-rune-to-ascii (string-to-bytes \"r:\") '世' == string-to-bytes \"r:'\\\\u4e16'\"".into(),
        "append-quote-rune-to-graphic (string-to-bytes \"r:\") '\\u{00a0}' == string-to-bytes \"r:'\\u{00a0}'\"".into(),
    ];
    run_strconv_rows("strconv-contracts", &rows);
}

fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_strconv", "helpers")
}
