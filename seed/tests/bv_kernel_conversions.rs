//! The `bv_decide` checked-body kernel carries every narrow machine scalar in
//! its 64-bit slot exactly as compiled code does: a signed integer
//! sign-extended, an unsigned one zero-extended. Each claim below goes through
//! a user definition, so the kernel re-checks it against the actual checked
//! Core and the prims' own `llvm` bodies.

mod common;

use cinch::driver::Mode;

fn check(tag: &str, source: &str) -> Result<i32, String> {
    let dir = common::project(tag, &[("Main.cinch", source)]);
    let result = common::drive(Mode::Check, &dir, "Main.cinch", None);
    common::cleanup(&dir);
    result
}

fn run(tag: &str, source: &str) -> i32 {
    let dir = common::project(tag, &[("Main.cinch", source)]);
    let code = common::run(&dir, "Main.cinch");
    common::cleanup(&dir);
    code
}

fn position_src() -> &'static str {
    common::cinch_corpus::source("bv_kernel_conversions", "position")
}

#[test]
fn stream_position_roundtrip_proves_over_signed_term_ids() {
    let source = common::cinch_corpus::fill(&common::cinch_corpus::source("bv_kernel_conversions", "stream_position_roundtrip_proves_over_signed_term_ids"), &[("POSITION", &(position_src()).to_string())]);
    assert_eq!(check("bv-kernel-position-roundtrip", &source), Ok(0));
}

#[test]
fn conversion_and_wrapping_identities_prove() {
    let source = common::cinch_corpus::source("bv_kernel_conversions", "conversion_and_wrapping_identities_prove");
    assert_eq!(check("bv-kernel-conversion-identities", source), Ok(0));
}

#[test]
fn false_conversion_claims_are_refused_with_validated_counterexamples() {
    let claims = [
        ("i32-to-u32-high-half", common::cinch_corpus::source("bv_kernel_conversions", "false_conversion_claims_are_refused_with_validated_counterexamples"), "(x: I32) -> f x < 2147483648"),
        ("u32-to-i32-sign", common::cinch_corpus::source("bv_kernel_conversions", "false_conversion_claims_are_refused_with_validated_counterexamples_2"), "(x: U32) -> f x >= 0"),
        ("u64-to-u32-truncates", common::cinch_corpus::source("bv_kernel_conversions", "false_conversion_claims_are_refused_with_validated_counterexamples_3"), "(x: U64) -> f x == x"),
        ("i32-to-u64-sign-extends", common::cinch_corpus::source("bv_kernel_conversions", "false_conversion_claims_are_refused_with_validated_counterexamples_4"), "(x: I32) -> f x < 4294967296"),
        ("i64-to-i32-truncates", common::cinch_corpus::source("bv_kernel_conversions", "false_conversion_claims_are_refused_with_validated_counterexamples_5"), "(x: I64) -> f x == x"),
        ("u8-to-i8-sign", common::cinch_corpus::source("bv_kernel_conversions", "false_conversion_claims_are_refused_with_validated_counterexamples_6"), "(x: U8) -> f x >= 0"),
        ("add-i8-sign", common::cinch_corpus::source("bv_kernel_conversions", "false_conversion_claims_are_refused_with_validated_counterexamples_7"), "(x: I8) -> f x >= 0"),
        ("add-i32-sign", common::cinch_corpus::source("bv_kernel_conversions", "false_conversion_claims_are_refused_with_validated_counterexamples_8"), "(x: I32) -> f x >= 0"),
    ];
    for (tag, definition, claim) in claims {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("bv_kernel_conversions", "false_conversion_claims_are_refused_with_validated_counterexamples_9"), &[("_n_definition", &(definition).to_string()), ("_n_claim", &(claim).to_string())]);
        let error = check(&format!("bv-kernel-false-{tag}"), &source)
            .expect_err(&format!("`{claim}` is false and must not be proved"));
        assert!(error.contains("Disproved") && error.contains("validated: true"),
            "`{claim}` must be refuted by a validated counterexample: {error}");
    }
}

/// The decimal values of a kernel counterexample's inputs, in parameter order.
fn counterexample_inputs(error: &str) -> Vec<i64> {
    let start = error.find("inputs: [").expect("a counterexample lists its inputs") + "inputs: [".len();
    let mut inputs = Vec::new();
    let mut rest = &error[start..];
    while let Some(open) = rest.find("(\"") {
        if rest[..open].contains(']') {
            break;
        }
        let pair = &rest[open + 2..];
        let value = &pair[pair.find(", \"").expect("an input pairs a name with a value") + 3..];
        let decimal = value.split_whitespace().next().expect("an input value starts with its decimal");
        inputs.push(decimal.parse().unwrap_or_else(|_| panic!("decimal input `{decimal}`")));
        rest = value;
    }
    inputs
}

fn i32_term(value: i64) -> String {
    if value >= 0 {
        value.to_string()
    } else if value == -2147483648 {
        "(wrapping-sub-i32 (wrapping-sub-i32 0 2147483647) 1)".to_owned()
    } else {
        format!("(wrapping-sub-i32 0 {})", -value)
    }
}

#[test]
fn a_kernel_counterexample_falsifies_its_claim_when_run() {
    let broken = position_src().replace("wrapping-shr-u64 pos pos-bits", "wrapping-shr-u64 pos (wrapping-sub-u32 pos-bits 1)");
    let claim = "decode (compute tid (bit-and-u32 off 65535) 16 init) 16 init == tid";
    let source = common::cinch_corpus::fill(&common::cinch_corpus::source("bv_kernel_conversions", "a_kernel_counterexample_falsifies_its_claim_when_run"), &[("broken", &(broken).to_string()), ("claim", &(claim).to_string())]);
    let error = check("bv-kernel-broken-roundtrip", &source).expect_err("a wrong decoder must not prove the roundtrip");
    assert!(error.contains("Disproved") && error.contains("validated: true"), "validated refutation: {error}");
    let inputs = counterexample_inputs(&error);
    let &[tid, off, init] = inputs.as_slice() else { panic!("three counterexample inputs: {inputs:?} in {error}") };
    let claim = claim.replace("tid", &i32_term(tid)).replace("init", &i32_term(init)).replace("off", &off.to_string());
    let program = common::cinch_corpus::fill(&common::cinch_corpus::source("bv_kernel_conversions", "a_kernel_counterexample_falsifies_its_claim_when_run_2"), &[("_n_broken", &(broken).to_string()), ("_n_claim", &(claim).to_string())]);
    assert_eq!(run("bv-kernel-broken-roundtrip-run", &program), 0,
        "the compiled program must falsify the claim at the kernel's counterexample ({tid}, {off}, {init})");
}
