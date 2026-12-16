//! Tier 1-2 IEEE-754 floating-point refinements: predicate implication lattice,
//! IEEE-accurate branch facts & conditional negation, soundness negative tests,
//! runtime narrowing / total conversions, `Data.Float` smart constructors, and
//! sound LLVM `nnan` fast-math flags.
//!
//! Routed through `common::source_frontend` and `common::run` so every test
//! runs on both the Rust seed and the Stage 3 self-hosted compiler.
mod common;

use common::source_frontend::{check_sources, emit_ir, run_source};

// LLVM's quoted global names may escape every UTF-8 byte. Compare actual
// identifiers, not one backend's textual spelling.
fn readable_ir(ir: &str) -> String {
    let bytes = ir.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    let mut global = false;
    while at < bytes.len() {
        if !global && bytes[at..].starts_with(b"@\"") {
            out.extend_from_slice(b"@\"");
            global = true;
            at += 2;
        } else if global && bytes[at] == b'\\' && at + 2 < bytes.len() {
            let digit = |b: u8| (b as char).to_digit(16);
            if let (Some(high), Some(low)) = (digit(bytes[at + 1]), digit(bytes[at + 2])) {
                out.push((high * 16 + low) as u8);
                at += 3;
            } else {
                out.push(bytes[at]);
                at += 1;
            }
        } else {
            if global && bytes[at] == b'"' {
                global = false;
            }
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(out).expect("LLVM global identities are UTF-8")
}

fn float_implementation_ir(source_ir: &str) -> std::borrow::Cow<'_, str> {
    if std::env::var_os("CINCH_TEST_COMPILER").is_none_or(|path| path.is_empty()) {
        return std::borrow::Cow::Borrowed(source_ir);
    }
    use sha2::{Digest, Sha256};
    let path = std::env::var_os("CINCH_TEST_LIBRARY_IR")
        .expect("selected frontend must expose its admitted provider LLVM IR");
    let expected = std::env::var("CINCH_TEST_LIBRARY_IR_SHA256")
        .expect("selected frontend must expose the receipt's provider IR digest");
    let bytes = std::fs::read(path).expect("read admitted provider LLVM IR");
    assert_eq!(format!("{:x}", Sha256::digest(&bytes)), expected, "provider IR must match its receipt");
    std::borrow::Cow::Owned(String::from_utf8(bytes).expect("provider LLVM IR is UTF-8"))
}

fn assert_float_implementations(source_ir: &str, refined: &str, width: u8) {
    let implementations = readable_ir(&float_implementation_ir(source_ir));
    let scalar = if width == 32 { "float" } else { "double" };
    for (name, opcode) in [("add", "fadd"), ("sub", "fsub"), ("mul", "fmul"), ("div", "fdiv")] {
        let instruction = format!("{opcode} nnan {scalar}");
        let global = format!("{name}-finite-f{width}");
        let encoded = global.replace('-', "$2d");
        let body = if refined.contains(&instruction) {
            refined
        } else {
            extract_ir_function(&implementations, &global)
                .or_else(|| extract_ir_function(&implementations, &encoded))
                .unwrap_or_else(|| panic!("missing actual admitted implementation of {global}"))
        };
        assert!(body.contains(&instruction), "{global} must emit {instruction}:\n{body}");
        assert!(
            !body.contains("ninf") && !body.contains("reassoc") && !body.contains("contract"),
            "{global} may overflow and must not strengthen its flags:\n{body}"
        );
    }
}

#[test]
fn float_implication_lattice_and_literals_accepted() {
    let src = common::cinch_corpus::source("float_refinements", "float_implication_lattice_and_literals_accepted");
    check_sources(src, "float_lattice.cinch")
        .expect("Tier 1-2 float refinement lattice and literal checks should succeed");
}

#[test]
fn ieee_branch_facts_and_conditional_negation() {
    let src = common::cinch_corpus::source("float_refinements", "ieee_branch_facts_and_conditional_negation");
    check_sources(src, "float_branches.cinch")
        .expect("IEEE branch facts and conditional negation under NotNaN should succeed");
}

#[test]
fn float_arithmetic_closure_and_total_conversions_accepted() {
    let src = common::cinch_corpus::source("float_refinements", "float_arithmetic_closure_and_total_conversions_accepted");
    check_sources(src, "float_ops_conversions.cinch")
        .expect("float arithmetic closure and total InRange conversions should succeed");
}

#[test]
fn ieee_soundness_negative_cases_rejected() {
    let cases: &[(&str, &str)] = &[
        (
            "not (x < y) without NotNaN must NOT prove x >= y",
            common::cinch_corpus::source("float_refinements", "ieee_soundness_negative_cases_rejected"),
        ),
        (
            "not (x < y) with only one NotNaN must NOT prove x >= y",
            common::cinch_corpus::source("float_refinements", "ieee_soundness_negative_cases_rejected_2"),
        ),
        (
            "not (x <= y) without NotNaN must NOT prove x > y",
            common::cinch_corpus::source("float_refinements", "ieee_soundness_negative_cases_rejected_3"),
        ),
        (
            "Finite + Finite must NOT claim Finite (overflow to ±Inf)",
            common::cinch_corpus::source("float_refinements", "ieee_soundness_negative_cases_rejected_4"),
        ),
        (
            "add-finite-f64 result must NOT claim Finite",
            common::cinch_corpus::source("float_refinements", "ieee_soundness_negative_cases_rejected_5"),
        ),
        (
            "NotNaN - NotNaN must NOT claim NotNaN (Inf - Inf = NaN)",
            common::cinch_corpus::source("float_refinements", "ieee_soundness_negative_cases_rejected_6"),
        ),
        (
            "Finite / Finite without NonZero divisor must NOT claim NotNaN (0.0 / 0.0 = NaN)",
            common::cinch_corpus::source("float_refinements", "ieee_soundness_negative_cases_rejected_7"),
        ),
        (
            "Positive F64 must NOT imply Finite F64 (+Inf is Positive)",
            common::cinch_corpus::source("float_refinements", "ieee_soundness_negative_cases_rejected_8"),
        ),
        (
            "float strict inequality x > 0 must NOT imply x >= 1 (0.5 is a counterexample)",
            common::cinch_corpus::source("float_refinements", "ieee_soundness_negative_cases_rejected_9"),
        ),
        (
            "InRange 0 10 F64 must NOT imply Positive F64",
            common::cinch_corpus::source("float_refinements", "ieee_soundness_negative_cases_rejected_10"),
        ),
        (
            "InRange 0 10 F64 must NOT narrow to InRange 2 8 F64",
            common::cinch_corpus::source("float_refinements", "ieee_soundness_negative_cases_rejected_11"),
        ),
        (
            "raw F64 rejected where NotNaN F64 is expected",
            common::cinch_corpus::source("float_refinements", "ieee_soundness_negative_cases_rejected_12"),
        ),
        (
            "raw F64 rejected where Finite F64 is expected",
            common::cinch_corpus::source("float_refinements", "ieee_soundness_negative_cases_rejected_13"),
        ),
        (
            "float literal 0.0 rejected for Positive F64",
            common::cinch_corpus::source("float_refinements", "ieee_soundness_negative_cases_rejected_14"),
        ),
        (
            "float literal -0.5 rejected for NonNegative F64",
            common::cinch_corpus::source("float_refinements", "ieee_soundness_negative_cases_rejected_15"),
        ),
        (
            "float literal 1.5 rejected for InRange 0 1 F64",
            common::cinch_corpus::source("float_refinements", "ieee_soundness_negative_cases_rejected_16"),
        ),
        (
            "f64-to-i64 rejects Finite F64 without InRange",
            common::cinch_corpus::source("float_refinements", "ieee_soundness_negative_cases_rejected_17"),
        ),
        (
            "f64-to-u32 rejects negative lower bound InRange (-10) 10 F64",
            common::cinch_corpus::source("float_refinements", "ieee_soundness_negative_cases_rejected_18"),
        ),
        (
            "F32 underflow to zero must NOT justify a NonZero division result",
            common::cinch_corpus::source("float_refinements", "ieee_soundness_negative_cases_rejected_19"),
        ),
        (
            "F64 integer upper endpoint rounds out of I64 range",
            common::cinch_corpus::source("float_refinements", "ieee_soundness_negative_cases_rejected_20"),
        ),
        (
            "F32 integer upper endpoint rounds out of I32 range",
            common::cinch_corpus::source("float_refinements", "ieee_soundness_negative_cases_rejected_21"),
        ),
        (
            "IEEE inequality against zero alone does not exclude NaN",
            common::cinch_corpus::source("float_refinements", "ieee_soundness_negative_cases_rejected_22"),
        ),
        (
            "negative zero is not NonZero",
            common::cinch_corpus::source("float_refinements", "ieee_soundness_negative_cases_rejected_23"),
        ),
        (
            "dependent float weakening preserves caller value identities",
            common::cinch_corpus::source("float_refinements", "ieee_soundness_negative_cases_rejected_24"),
        ),
        (
            "generic NotNaN alias rejects a concrete integer carrier",
            common::cinch_corpus::source("float_refinements", "ieee_soundness_negative_cases_rejected_25"),
        ),
        (
            "generic Finite alias rejects a concrete boolean carrier",
            common::cinch_corpus::source("float_refinements", "ieee_soundness_negative_cases_rejected_26"),
        ),
        (
            "a same-spelled user operator cannot claim primitive closure",
            common::cinch_corpus::source("float_refinements", "ieee_soundness_negative_cases_rejected_27"),
        ),
    ];

    for (name, src) in cases {
        let result = check_sources(src, "float_negative.cinch");
        assert!(
            result.is_err(),
            "IEEE soundness negative case MUST be rejected: {name}"
        );
    }
}

#[test]
fn float_refinements_runtime_narrowing_and_conversions() {
    let src = common::cinch_corpus::source("float_refinements", "float_refinements_runtime_narrowing_and_conversions");
    let code = run_source(src)
        .expect("runtime float refinement decisions and total conversions should run");
    assert_eq!(code, 0, "float refinement runtime verification failed");
}

#[test]
fn data_float_smart_constructors_and_types_run() {
    let main_src = common::cinch_corpus::source("float_refinements", "data_float_smart_constructors_and_types_run");
    let dir = common::project(
        "data_float_refinements",
        &[
            ("data/float.cinch", include_str!("../prelude/data/float.cinch")),
            ("Main.cinch", main_src),
        ],
    );
    assert_eq!(common::run(&dir, "Main.cinch"), 0, "Data.Float smart constructors should pass");
    common::cleanup(&dir);
}

fn extract_ir_function<'a>(ir: &'a str, needle: &str) -> Option<&'a str> {
    let mut start = 0;
    for line in ir.split_inclusive('\n') {
        if line.trim_start().starts_with("define ") && line.contains(needle) {
            let rest = &ir[start..];
            let end = rest.find("\n}\n")? + 3;
            return Some(&rest[..end]);
        }
        start += line.len();
    }
    None
}

#[test]
fn sound_llvm_nnan_emitted_only_for_refined_float_ops() {
    let unrefined = common::cinch_corpus::source("float_refinements", "sound_llvm_nnan_emitted_only_for_refined_float_ops");
    let ir_raw = readable_ir(&emit_ir(unrefined).expect("emit IR for unrefined F64 ops"));
    let raw_fn = extract_ir_function(&ir_raw, "raw-ops")
        .or_else(|| extract_ir_function(&ir_raw, "raw$2dops"))
        .expect("raw-ops function should appear in emitted IR");
    assert!(
        !raw_fn.contains("nnan")
            && !raw_fn.contains("finite-f64")
            && !raw_fn.contains("finite$2df64"),
        "unrefined F64 arithmetic must NOT emit `nnan` or call `*-finite-f64`; got:\n{raw_fn}"
    );
    assert!(
        !raw_fn.contains("ninf") && !raw_fn.contains("reassoc") && !raw_fn.contains("contract"),
        "unrefined F64 arithmetic must NOT emit `ninf`, `reassoc`, or `contract`; got:\n{raw_fn}"
    );

    // Refined `Finite` operands on ordinary `add-f64`/`sub-f64`/`mul-f64` and
    // `Finite && NonZero` divisor on `div-f64` automatically emit sound `nnan`
    // (and NEVER `reassoc`, `contract`, or `ninf`).
    let refined = common::cinch_corpus::source("float_refinements", "sound_llvm_nnan_emitted_only_for_refined_float_ops_2");
    let ir_ref = readable_ir(&emit_ir(refined).expect("emit IR for refined Finite F64 ops"));
    let ref_fn = extract_ir_function(&ir_ref, "refined-ops")
        .or_else(|| extract_ir_function(&ir_ref, "refined$2dops"))
        .expect("refined-ops function should appear in emitted IR");
    let uses_finite_ops = (ref_fn.contains("add-finite-f64") || ref_fn.contains("add$2dfinite$2df64"))
        && (ref_fn.contains("sub-finite-f64") || ref_fn.contains("sub$2dfinite$2df64"))
        && (ref_fn.contains("mul-finite-f64") || ref_fn.contains("mul$2dfinite$2df64"))
        && (ref_fn.contains("div-finite-f64") || ref_fn.contains("div$2dfinite$2df64"));
    let inlines_nnan = ref_fn.contains("fadd nnan double")
        && ref_fn.contains("fsub nnan double")
        && ref_fn.contains("fmul nnan double")
        && ref_fn.contains("fdiv nnan double");
    assert!(
        uses_finite_ops || inlines_nnan,
        "refined Finite F64 arithmetic should lower through `*-finite-f64` / `nnan`; got:\n{ref_fn}"
    );
    assert_float_implementations(&ir_ref, ref_fn, 64);
    for line in ir_ref.lines() {
        let trimmed = line.trim();
        if trimmed.contains("fadd ") || trimmed.contains("fsub ") || trimmed.contains("fmul ") || trimmed.contains("fdiv ") {
            assert!(
                !trimmed.contains("reassoc") && !trimmed.contains("contract") && !trimmed.contains("ninf"),
                "sound float fast-math must NEVER emit `reassoc`, `contract`, or unsound `ninf`: {trimmed}"
            );
        }
    }
}

#[test]
fn f32_rounded_zero_division_keeps_ieee_nan_and_no_fast_math() {
    let src = common::cinch_corpus::source("float_refinements", "f32_rounded_zero_division_keeps_ieee_nan_and_no_fast_math");
    let ir = readable_ir(&emit_ir(src).expect("emit F32 division by an underflowed literal"));
    let body = extract_ir_function(&ir, "rounded-zero")
        .or_else(|| extract_ir_function(&ir, "rounded$2dzero"))
        .expect("rounded-zero must appear in emitted IR");
    assert!(
        !body.contains("nnan") && !body.contains("finite-f32") && !body.contains("finite$2df32"),
        "rounded-zero divisor must never justify nnan:\n{body}"
    );
    assert_eq!(run_source(src).expect("run F32 rounded-zero division"), 0);
}

#[test]
fn float_subnormal_boundaries_and_f32_closure() {
    let src = common::cinch_corpus::source("float_refinements", "float_subnormal_boundaries_and_f32_closure");
    let ir = readable_ir(&emit_ir(src).expect("emit F32 refinement closure and subnormal decisions"));
    let refined = extract_ir_function(&ir, "refined32").expect("refined32 appears in IR");
    let raw = extract_ir_function(&ir, "raw32").expect("raw32 appears in IR");
    assert!(
        !raw.contains("nnan") && !raw.contains("ninf")
            && !raw.contains("finite-f32") && !raw.contains("finite$2df32"),
        "raw F32 operations must retain IEEE semantics:\n{raw}"
    );
    let finite_calls = ["add", "sub", "mul", "div"].iter().all(|op| {
        refined.contains(&format!("{op}-finite-f32")) || refined.contains(&format!("{op}$2dfinite$2df32"))
    });
    let inline_ops = ["fadd", "fsub", "fmul", "fdiv"].iter()
        .all(|op| refined.contains(&format!("{op} nnan float")));
    assert!(finite_calls || inline_ops, "all four F32 operations need justified nnan:\n{refined}");
    assert_float_implementations(&ir, refined, 32);
    for line in ir.lines().filter(|line| ["fadd ", "fsub ", "fmul ", "fdiv "].iter().any(|op| line.contains(op))) {
        assert!(
            !line.contains("ninf") && !line.contains("reassoc") && !line.contains("contract"),
            "finite F32 operands do not justify finite results: {line}"
        );
    }
    assert_eq!(run_source(src).expect("run smallest subnormal boundaries"), 0);
}

#[test]
fn finite_class_identity_survives_float_predicate_names() {
    let main = common::cinch_corpus::source("float_refinements", "finite_class_identity_survives_float_predicate_names");
    let dir = common::project("finite_class_float_names", &[
        ("data/finite.cinch", include_str!("../prelude/data/finite.cinch")),
        ("Main.cinch", main),
    ]);
    assert_eq!(common::run(&dir, "Main.cinch"), 0);
    common::cleanup(&dir);
}

#[test]
fn dependent_float_literal_witnesses_preserve_rounding_and_bits() {
    let src = common::cinch_corpus::source("float_refinements", "dependent_float_literal_witnesses_preserve_rounding_and_bits");
    assert_eq!(run_source(src).expect("run dependent IEEE literal witnesses"), 0);

    for (label, carrier, predicate, argument) in [
        ("negative fraction is not Positive", "F64", "Positive", "(-0.5)"),
        ("rounded F32 zero is not Positive", "F32", "Positive", "1e-46"),
        ("rounded F32 zero is not NonZero", "F32", "NonZero", "1e-46"),
        ("negative zero is not NonZero", "F64", "NonZero", "(-0.0)"),
        ("F32 overflow is not Finite", "F32", "Finite", "1e40"),
        ("F64 overflow is not Finite", "F64", "Finite", "1e400"),
        ("F32 NaN is not NotNaN", "F32", "NotNaN", "(f32-from-bits 2143289344)"),
        ("F64 NaN is not NotNaN", "F64", "NotNaN", "(f64-from-bits 9221120237041090561)"),
    ] {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("float_refinements", "dependent_float_literal_witnesses_preserve_rounding_and_bits_3"), &[("_n_predicate", &(predicate).to_string()), ("_n_carrier", &(carrier).to_string()), ("_n_argument", &(argument).to_string())]);
        assert!(check_sources(&source, "literal_negative.cinch").is_err(), "{label}");
    }
    let rounded_outside = common::cinch_corpus::source("float_refinements", "dependent_float_literal_witnesses_preserve_rounding_and_bits_2");
    assert!(check_sources(rounded_outside, "rounded_outside.cinch").is_err(),
        "F32 obligations must use rounded 16777216, not source decimal 16777217");
}
