//! Word utilities against independent arithmetic fixtures and actual native consumers.
mod common;

use cinch::driver::Mode;
use serde_json::Value;

/// Turn a fixture value into runtime byte input, avoiding literal-only arithmetic checks.
fn input(value: &Value, width: u64) -> String {
    let hex: String = value
        .as_u64()
        .unwrap()
        .to_le_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let read = format!("read64 \"{hex}\"");
    if width == 64 {
        format!("({read})")
    } else {
        format!("(wrapping-u64-to-u{width} ({read}))")
    }
}

/// Render a reference carry or borrow as the language's explicit Boolean carrier.
fn flag(value: &Value) -> &'static str {
    if value.as_bool().unwrap() {
        "True"
    } else {
        "False"
    }
}

/// Compile source modules and validate their consumers with poisoned frees and a bounded heap.
fn run(checks: Vec<String>) {
    let dir = tempfile::tempdir().unwrap();
    for (name, source) in [
        ("Data.Word", include_str!("../prelude/data/word.cinch")),
        (
            "Data.Bytes.Word",
            include_str!("../prelude/data/bytes/word.cinch"),
        ),
        ("Text.Hex", include_str!("../prelude/text/hex.cinch")),
    ] {
        std::fs::write(dir.path().join(format!("{name}.cinch")), source).unwrap();
    }
    let mut source = helpers_src().to_string();
    // One runtime list avoids a quadratic collection of top-level test bindings
    // in the self-built frontend, while keeping every fixture operation live.
    source.push_str(common::cinch_corpus::source("lib_word_ops", "run_2"));
    source.push_str(
        &checks
            .iter()
            .map(|check| format!("    ({check})"))
            .collect::<Vec<_>>()
            .join(",\n"),
    );
    source.push_str(common::cinch_corpus::source("lib_word_ops", "run"));
    std::fs::write(dir.path().join("Main.cinch"), source).unwrap();
    let exe = dir.path().join("consumer");
    let profile = cinch::core::TargetProfile {
        reclaim: true,
        rc_debug: true,
        ..cinch::core::TargetProfile::native()
    };
    common::drive_with_profile(
        Mode::Build,
        cinch::check::StageMode::Refresh,
        dir.path(),
        "Main.cinch",
        Some(exe.clone()),
        &profile,
    )
    .unwrap();
    let output = std::process::Command::new(&exe)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "32M")
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stderr).contains("leaked=0"));
}

/// Bit counts, reversals and signed rotations agree at every width and modulo boundary.
#[test]
fn word_bit_operations_match_reference_widths_and_rotations() {
    let fixture: Value =
        serde_json::from_str(include_str!("fixtures/go-stdlib-vectors.json")).unwrap();
    let mut checks = vec![format!("eq-u32 word-bits {}", usize::BITS)];
    for row in fixture["word_ops"]["scalars"].as_array().unwrap() {
        let w = row["width"].as_u64().unwrap();
        let value = input(&row["value"], w);
        for (name, field) in [
            ("bit-length", "length"),
            ("leading-zeros", "leading"),
            ("trailing-zeros", "trailing"),
            ("count-ones", "ones"),
        ] {
            checks.push(format!("eq-u32 ({name}-u{w} {value}) {}", row[field]));
        }
        checks.push(format!(
            "eq-u{w} (reverse-bits-u{w} {value}) {}",
            row["reverse"]
        ));
        if w != 8 {
            checks.push(format!(
                "eq-u{w} (reverse-bytes-u{w} {value}) {}",
                row["swap"]
            ));
        }
        for rotate in row["rotates"].as_array().unwrap() {
            checks.push(format!(
                "eq-u{w} (rotate-signed-u{w} {value} ({} :: I64)) {}",
                rotate["count"], rotate["value"]
            ));
        }
        if w == u64::from(usize::BITS) {
            let native = format!("(wrapping-u64-to-usize {})", input(&row["value"], 64));
            checks.push(format!(
                "eq-usize (reverse-bits-usize {native}) {}",
                row["reverse"]
            ));
            checks.push(format!(
                "eq-usize (reverse-bytes-usize {native}) {}",
                row["swap"]
            ));
            checks.push(format!(
                "eq-u32 (bit-length-usize {native}) {}",
                row["length"]
            ));
            for rotate in row["rotates"].as_array().unwrap() {
                checks.push(format!(
                    "eq-usize (rotate-signed-usize {native} ({} :: I64)) {}",
                    rotate["count"], rotate["value"]
                ));
            }
        }
    }
    checks.push(format!(
        "reverse-all (read-bytes \"{}\") 0",
        fixture["word_ops"]["reverse8_hex"].as_str().unwrap()
    ));
    run(checks);
}

/// Wide products and carry/borrow chains retain every output bit, including an incoming flag.
#[test]
fn word_wide_arithmetic_matches_reference_carry_borrow_and_products() {
    let fixture: Value =
        serde_json::from_str(include_str!("fixtures/go-stdlib-vectors.json")).unwrap();
    let mut checks = Vec::new();
    for row in fixture["word_ops"]["arithmetic"].as_array().unwrap() {
        let w = row["width"].as_u64().unwrap();
        let a = input(&row["a"], w);
        let b = input(&row["b"], w);
        let c = flag(&row["carry"]);
        checks.push(format!(
            "(case add-carry-u{w} {a} {b} {c} of (sum,carry) -> eq-u{w} sum {} && carry == {})",
            row["sum"],
            flag(&row["out_carry"])
        ));
        checks.push(format!("(case sub-borrow-u{w} {a} {b} {c} of (difference,borrow) -> eq-u{w} difference {} && borrow == {})",row["difference"],flag(&row["borrow"])));
        checks.push(format!(
            "(case mul-wide-u{w} {a} {b} of (high,low) -> eq-u{w} high {} && eq-u{w} low {})",
            row["high"], row["low"]
        ));
        if w == u64::from(usize::BITS) {
            let a = format!("(wrapping-u64-to-usize {})", input(&row["a"], 64));
            let b = format!("(wrapping-u64-to-usize {})", input(&row["b"], 64));
            checks.push(format!("(case add-carry-usize {a} {b} {c} of (sum,carry) -> eq-usize sum {} && carry == {})",row["sum"],flag(&row["out_carry"])));
            checks.push(format!("(case sub-borrow-usize {a} {b} {c} of (difference,borrow) -> eq-usize difference {} && borrow == {})",row["difference"],flag(&row["borrow"])));
            checks.push(format!("(case mul-wide-usize {a} {b} of (high,low) -> eq-usize high {} && eq-usize low {})",row["high"],row["low"]));
        }
    }
    run(checks);
}

/// Division rejects zero and quotient overflow; remainder accepts high words above the divisor.
#[test]
fn word_division_matches_reference_and_names_invalid_inputs() {
    let fixture: Value =
        serde_json::from_str(include_str!("fixtures/go-stdlib-vectors.json")).unwrap();
    let mut checks = Vec::new();
    for row in fixture["word_ops"]["divisions"].as_array().unwrap() {
        let w = row["width"].as_u64().unwrap();
        let high = input(&row["high"], w);
        let low = input(&row["low"], w);
        let divisor = input(&row["divisor"], w);
        let widths: Vec<String> = if w == u64::from(usize::BITS) {
            vec![format!("u{w}"), "usize".into()]
        } else {
            vec![format!("u{w}")]
        };
        for ty in widths {
            let (h, l, d) = if ty == "usize" {
                (
                    format!("(wrapping-u{w}-to-usize {high})"),
                    format!("(wrapping-u{w}-to-usize {low})"),
                    format!("(wrapping-u{w}-to-usize {divisor})"),
                )
            } else {
                (high.clone(), low.clone(), divisor.clone())
            };
            let condition = if row["failed"].as_bool().unwrap() {
                if row["divisor"].as_u64().unwrap() == 0 {
                    "Err WordDivideByZero -> True; other -> False".into()
                } else {
                    "Err WordQuotientOverflow -> True; other -> False".into()
                }
            } else {
                format!(
                    "Ok (q,r) -> eq-{ty} q {} && eq-{ty} r {}; Err error -> False",
                    row["quotient"], row["remainder"]
                )
            };
            checks.push(format!("(case div-wide-{ty} {h} {l} {d} of {condition})"));
            if ty != "usize" && !row["failed"].as_bool().unwrap() {
                checks.push(format!("(let h = {h} in let l = {l} in let d = {d} in case decide (d /= 0) of No witness -> False; Yes nonzero -> case decide (h < d) of No witness -> False; Yes fits -> case div-wide-proven-{ty} h l d of (q,r) -> eq-{ty} q {} && eq-{ty} r {})",row["quotient"],row["remainder"]));
            }
            let remainder = if row["divisor"].as_u64().unwrap() == 0 {
                "Err WordDivideByZero -> True; other -> False".into()
            } else {
                format!(
                    "Ok value -> eq-{ty} value {}; Err error -> False",
                    row["modulus"]
                )
            };
            checks.push(format!("(case rem-wide-{ty} {h} {l} {d} of {remainder})"));
        }
    }
    run(checks);
}

/// Proof comparisons use unsigned high bits and the ABI extension of narrow signed scalars.
#[test]
fn word_machine_proof_ordering_preserves_signedness() {
    let mut checks = Vec::new();
    for width in [8, 16, 32, 64] {
        let maximum = if width == 64 {
            u64::MAX
        } else {
            (1u64 << width) - 1
        };
        let unsigned = input(&Value::from(maximum), width);
        checks.push(format!("order-u{width} {unsigned} 0 == 12"));
        checks.push(format!("order-u{width} 0 {unsigned} == 3"));
        checks.push(format!("order-u{width} {unsigned} {unsigned} == 10"));
        let signed = format!(
            "(wrapping-u64-to-i{width} {})",
            input(&Value::from(1u64 << (width - 1)), 64)
        );
        checks.push(format!("order-i{width} {signed} 0 == 3"));
        checks.push(format!("order-i{width} 0 {signed} == 12"));
        checks.push(format!("order-i{width} {signed} {signed} == 10"));
    }
    run(checks);
}

/// Public operations and private arithmetic kernels use canonical, language-owned documentation.
#[test]
fn word_operation_declarations_have_canonical_documentation() {
    let source = include_str!("../prelude/data/word.cinch");
    let parsed =
        cinch::cinchdoc::parse_source(source, Some("Data.Word"), "Data.Word", None, false).unwrap();
    assert!(parsed.diagnostics.is_empty());
    assert!(parsed.orphans.is_empty());
    let mut declarations = Vec::new();
    cinch::cinchdoc::flatten(&parsed.declarations, &mut declarations);
    for declaration in declarations {
        let doc = declaration
            .doc
            .as_ref()
            .unwrap_or_else(|| panic!("{}: missing docs", declaration.id));
        assert!(!doc.legacy);
        let text = doc.markdown.to_lowercase();
        assert!(!text.contains("golang") && !text.contains("go's") && !text.contains("go "));
    }
}

/// The private checked wrapper rejects a zero divisor before its trusted LLVM fragment is reachable.
#[test]
fn word_private_division_wrapper_requires_nonzero_evidence() {
    let source=common::cinch_corpus::fill(&common::cinch_corpus::source("lib_word_ops", "word_private_division_wrapper_requires_nonzero_evidence"), &[("_p0", &(include_str!("../prelude/data/word.cinch")).to_string())]);
    let result = std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(move || common::source_frontend::check_sources(&source, "zero-word-divisor.cinch"))
        .unwrap()
        .join()
        .unwrap();
    let error = result.expect_err("a zero divisor reached a trusted raw kernel");
    assert!(
        error.contains("precondition") || error.contains("obligation"),
        "{error}"
    );
}

/// Cross-target compilation checks native word width and the portable LLVM kernels.
#[test]
fn word_kernels_compile_for_32_bit_arm_and_big_endian_targets() {
    let directory = tempfile::tempdir().unwrap();
    for (triple, arch, endian, width, maximum) in [
        (
            "wasm32-unknown-unknown",
            "wasm32",
            "little",
            32,
            "4294967295",
        ),
        (
            "aarch64-unknown-linux-gnu",
            "aarch64",
            "little",
            64,
            "18446744073709551615",
        ),
        (
            "powerpc64-unknown-linux-gnu",
            "powerpc64",
            "big",
            64,
            "18446744073709551615",
        ),
    ] {
        let profile = cinch::driver::target_profile(&cinch::driver::DriverOptions {
            target: Some(triple.into()),
            ..cinch::driver::DriverOptions::default()
        })
        .unwrap();
        assert_eq!(profile.arch, arch);
        assert_eq!(profile.endian, endian);
        assert_eq!(profile.word_size, width);
        let source=common::cinch_corpus::fill(&common::cinch_corpus::source("lib_word_ops", "word_kernels_compile_for_32_bit_arm_and_big_endian_targets"), &[("_p0", &(include_str!("../prelude/data/word.cinch")).to_string()), ("_n_width", &(width).to_string()), ("_n_maximum", &(maximum).to_string())]);
        let ir = std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(move || common::source_frontend::emit_ir_profile(&source, &profile))
            .unwrap()
            .join()
            .unwrap()
            .unwrap();
        let path = directory.path().join(format!("{arch}.ll"));
        std::fs::write(&path, ir).unwrap();
        let output = std::process::Command::new(
            std::env::var("CINCH_CLANG").unwrap_or_else(|_| "clang".into()),
        )
        .args(["-target", triple, "-O2", "-c", "-x", "ir"])
        .arg(&path)
        .arg("-o")
        .arg(path.with_extension("o"))
        .output()
        .unwrap();
        assert!(
            output.status.success(),
            "{triple}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

/// Runtime fixture readers keep the observed arithmetic independent of constant folding.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_word_ops", "helpers")
}
