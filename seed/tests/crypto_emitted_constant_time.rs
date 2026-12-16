//! Checked-source -> production LLVM -> independent control/address trace replay.
//! These are narrow, unchanged production kernels, not replacement LLVM models.
//! Passing says nothing about whole-CPU timing or the memory safety of callers.

mod common;
use cinch::core::{GlobalId, TargetProfile};
use cinch::prim_verify::constant_time::{
    certify_checked, verify_checked_certificate, Abi, CheckedPolicy, InputPolicy,
    IntrinsicAssumption, IntrinsicContract, Type,
};
use cinch::source_carriers::CheckedSourceProgram;
use std::collections::HashMap;

const CHACHA: &str = include_str!("../prelude/crypto/chacha20-poly1305.cinch");
const ATOMIC: &str = include_str!("../prelude/prim/atomic.cinch");
const TLS: &str = include_str!("../prelude/net/tls/fast.cinch");
fn header_src() -> &'static str { common::cinch_corpus::source("crypto_emitted_constant_time", "header") }

// Keep the declaration bytes unchanged, including attributes, all primitive
// variants, specs and equations. No source-to-LLVM replacement lives here.
fn declaration(source: &str, name: &str, kind: &str) -> String {
    let lines: Vec<_> = source.lines().collect();
    let prefix = if kind == "record " { common::cinch_corpus::fill(&common::cinch_corpus::source("crypto_emitted_constant_time", "declaration"), &[("_n_name", &(name).to_string())]) }
        else { format!("  {kind}{name} ::") };
    let at = lines.iter().position(|line| line.starts_with(&prefix))
        .unwrap_or_else(|| panic!("missing actual declaration {name}"));
    let mut start = at;
    while start > 0 && (lines[start - 1].starts_with("  #[") || lines[start - 1].starts_with("  --")) {
        start -= 1;
    }
    let equation = format!("  {name} ");
    let end = (at + 1..lines.len()).find(|&index| {
        let line = lines[index];
        line.starts_with("  ")
            && line.as_bytes().get(2).is_some_and(|byte| !byte.is_ascii_whitespace())
            && !line.starts_with("  --") && !line.starts_with(&equation)
    }).unwrap_or(lines.len());
    format!("{}\n", lines[start..end].join("\n"))
}

fn checked(source: &str, profile: &TargetProfile) -> CheckedSourceProgram {
    let prelude = cinch::driver::parse_prelude(&[]).expect("real prelude");
    let parsed = cinch::driver::parse_source(source, "Main.cinch", &prelude.base,
        &prelude.exported_fixities).expect("actual source parsing");
    cinch::check::check_program_multi_full_with_source(&prelude.modules, &parsed.modules,
        &HashMap::new(), &cinch::check::StagingCx::default(), &[], profile)
        .expect("actual source checking").0
}

fn policy(checked: &CheckedSourceProgram, inputs: &[InputPolicy]) -> CheckedPolicy {
    let context = checked.context();
    let profile = context.target().expect("retained checked target");
    let ir = cinch::codegen::emit_library_ir_for_modules(profile, checked.program(), &["Main".into()])
        .expect("production library emission");
    let data_layout = ir.lines().find_map(|line| line.strip_prefix("target datalayout = \""))
        .and_then(|line| line.strip_suffix('"')).expect("actual target layout").to_owned();
    CheckedPolicy {
        inputs: inputs.to_vec(), target_triple: profile.triple.clone(), data_layout,
        intrinsics: Vec::new(), fixed_latency_integer_vector_ops: true,
        llvm_preserves_control_address_trace: true,
    }
}

fn roots_source() -> String {
    let mut source = header_src().to_owned();
    for name in ["clamp-r0", "clamp-r1", "poly-s1", "bump"] {
        source.push_str(&declaration(CHACHA, name, ""));
    }
    for name in ["chacha-xor-v4", "chacha-rot-l1", "chacha-rot-l2", "chacha-rot-l3"] {
        source.push_str(&declaration(CHACHA, &format!("{name}-spec"), "spec "));
        source.push_str(&declaration(CHACHA, name, "prim "));
    }
    source
}

#[test]
fn unchanged_poly1305_chacha_and_simd_roots_have_replayable_emitted_closures() {
    let checked = checked(&roots_source(), &TargetProfile::native());
    let context = checked.context();
    for (name, arity) in [("clamp-r0", 1), ("clamp-r1", 1), ("poly-s1", 1),
        ("bump", 1), ("chacha-xor-v4", 2), ("chacha-rot-l1", 1),
        ("chacha-rot-l2", 1), ("chacha-rot-l3", 1)] {
        let root = GlobalId::from(format!("Main.{name}"));
        let schema = policy(&checked, &vec![InputPolicy::Secret; arity]);
        let receipt = certify_checked(&context, &root, &schema)
            .unwrap_or_else(|error| panic!("actual {name}: {error}"));
        verify_checked_certificate(&context, &root, &schema, &receipt).expect("independent replay");
        assert_eq!(receipt.root, root.0.as_str());
        assert_eq!(receipt.root_abi.params.len(), arity);
        assert!(receipt.llvm.derivations.iter().any(|facts| facts.context.function == root.0.as_str()));
        assert!(receipt.llvm.derivations.iter().any(|facts| facts.secret_return));
        assert!(receipt.llvm.derivations.len() > 1, "actual wrapper/callee closure is covered");
    }
}

#[test]
fn unchanged_actual_chacha_quarter_round_records_use_checked_register_abi() {
    let names = ["chacha-half-qr1", "chacha-half-qr2", "chacha-inv-half-qr1", "chacha-inv-half-qr2"];
    let mut source = format!("{HEADER}{}", declaration(TLS, "ChaChaQR", "record "), HEADER = header_src());
    for name in names { source.push_str(&declaration(TLS, name, "")); }
    let checked = checked(&source, &TargetProfile::native());
    let mut schema = policy(&checked, &[InputPolicy::Secret]);
    for operation in ["fshl", "fshr"] {
        schema.intrinsics.push(IntrinsicAssumption {
            symbol: format!("llvm.{operation}.i32"),
            abi: Abi { result: Type::Int(32), params: vec![Type::Int(32); 3], convention: "ccc".into() },
            contract: IntrinsicContract::FixedLatencyRegisters,
        });
    }
    schema.intrinsics.push(IntrinsicAssumption {
        symbol: "llvm.memcpy.p0.p0.i64".into(),
        abi: Abi { result: Type::Void, params: vec![Type::Pointer, Type::Pointer, Type::Int(64), Type::Int(1)], convention: "ccc".into() },
        contract: IntrinsicContract::PublicMemoryTrace,
    });
    schema.intrinsics.push(IntrinsicAssumption {
        symbol: "llvm.memset.p0.i64".into(),
        abi: Abi { result: Type::Void, params: vec![Type::Pointer, Type::Int(8), Type::Int(64), Type::Int(1)], convention: "ccc".into() },
        contract: IntrinsicContract::PublicMemoryTrace,
    });
    for name in names {
        let root = GlobalId::from(format!("Main.{name}"));
        let receipt = certify_checked(&checked.context(), &root, &schema)
            .unwrap_or_else(|error| panic!("actual RFC 8439 root {name}: {error}"));
        assert_eq!(receipt.root_abi.params, vec![Type::Struct(vec![Type::Int(64), Type::Int(64)])]);
        assert_eq!(receipt.root_abi.result, Type::Struct(vec![Type::Int(64), Type::Int(64)]));
        verify_checked_certificate(&checked.context(), &root, &schema, &receipt).unwrap();
    }
}

#[test]
fn public_loop_with_secret_data_is_allowed_but_secret_loop_bound_is_not() {
    let source = common::cinch_corpus::fill(&common::cinch_corpus::source("crypto_emitted_constant_time", "public_loop_with_secret_data_is_allowed_but_secret_loop_bound_is_not"), &[("_n_HEADER", &(header_src()).to_string()), ("_p0", &(declaration(CHACHA, "bump", "")).to_string())]);
    let checked = checked(&source, &TargetProfile::native());
    let root = GlobalId("Main.rounds".into());
    let schema = policy(&checked, &[InputPolicy::Public, InputPolicy::Secret]);
    let receipt = certify_checked(&checked.context(), &root, &schema).expect("public loop trace");
    verify_checked_certificate(&checked.context(), &root, &schema, &receipt).unwrap();
    let mut secret_bound = schema.clone();
    secret_bound.inputs[0] = InputPolicy::Secret;
    let error = certify_checked(&checked.context(), &root, &secret_bound).unwrap_err();
    assert!(error.contains("secret-dependent branch"), "{error}");
    assert!(verify_checked_certificate(&checked.context(), &root, &secret_bound, &receipt).is_err());
}

#[test]
fn actual_crypto_source_branch_address_and_unknown_callee_mutants_are_rejected() {
    let original = declaration(CHACHA, "clamp-r0", "");
    let expression = "bit-and-u64 (wrapping-u128-to-u64 rk) 1152921487695413247";
    assert!(original.contains(expression));
    let branch = original.replace(expression, &format!("if eq-u128 rk 0 then 0 else {expression}"));
    let branch_checked = checked(&format!("{HEADER}{branch}", HEADER = header_src()), &TargetProfile::native());
    let root = GlobalId("Main.clamp-r0".into());
    let schema = policy(&branch_checked, &[InputPolicy::Secret]);
    let error = certify_checked(&branch_checked.context(), &root, &schema).unwrap_err();
    assert!(error.contains("secret-dependent branch"), "{error}");

    // An unchanged real raw-load body makes the mutant's address dependency
    // observable in production LLVM. Unsafe is not a trusted CT summary: the
    // full emitted primitive body is traversed and rejected independently.
    let address = original.replace("U128 -> U64", "U128 -> [MVar] U64")
        .replace(expression, "raw-load-u64 (wrapping-u64-to-i64 (wrapping-u128-to-u64 rk))");
    let address_checked = checked(&format!("{HEADER}{}{address}",
        declaration(ATOMIC, "raw-load-u64", "prim "), HEADER = header_src()), &TargetProfile::native());
    let schema = policy(&address_checked, &[InputPolicy::Secret]);
    let error = certify_checked(&address_checked.context(), &root, &schema).unwrap_err();
    assert!(error.contains("secret-dependent load address"), "{error}");

    let unknown = original.replace("U128 -> U64", "U128 -> [Foreign Ct, IO, Diverge] U64")
        .replace(expression, "unavailable (wrapping-u128-to-u64 rk)");
    let unknown_checked = checked(&format!("{HEADER}  foreign import ccall \"ct_unavailable\" unavailable: U64 -> [Foreign Ct, IO, Diverge] U64\n{unknown}", HEADER = header_src()),
        &TargetProfile::native());
    let schema = policy(&unknown_checked, &[InputPolicy::Secret]);
    let error = certify_checked(&unknown_checked.context(), &root, &schema).unwrap_err();
    assert!(error.contains("ordinary callee requires an actual body"), "{error}");
}

#[test]
fn checked_receipt_rejects_stale_body_policy_target_abi_and_dependency_facts() {
    let source = format!("{HEADER}{}", declaration(CHACHA, "clamp-r0", ""), HEADER = header_src());
    let profile = TargetProfile::native();
    let original = checked(&source, &profile);
    let root = GlobalId("Main.clamp-r0".into());
    let schema = policy(&original, &[InputPolicy::Secret]);
    let receipt = certify_checked(&original.context(), &root, &schema).expect("original emitted body");
    let changed = checked(&source.replace("1152921487695413247", "1152921487695413246"), &profile);
    assert!(verify_checked_certificate(&changed.context(), &root, &schema, &receipt).is_err());
    let mut changed_profile = profile.clone();
    changed_profile.name.push_str("-different-deployment-contract");
    let changed_target = checked(&source, &changed_profile);
    assert!(verify_checked_certificate(&changed_target.context(), &root, &schema, &receipt).is_err());
    let mut changed_policy = schema.clone();
    changed_policy.inputs[0] = InputPolicy::Public;
    assert!(verify_checked_certificate(&original.context(), &root, &changed_policy, &receipt).is_err());
    changed_policy = schema.clone();
    changed_policy.target_triple.push_str("-stale");
    assert!(certify_checked(&original.context(), &root, &changed_policy).is_err());
    changed_policy = schema.clone();
    changed_policy.data_layout.push_str("-stale");
    assert!(certify_checked(&original.context(), &root, &changed_policy).is_err());
    changed_policy = schema.clone();
    changed_policy.fixed_latency_integer_vector_ops = false;
    assert!(certify_checked(&original.context(), &root, &changed_policy).is_err());
    changed_policy = schema.clone();
    changed_policy.llvm_preserves_control_address_trace = false;
    assert!(certify_checked(&original.context(), &root, &changed_policy).is_err());
    let mut forged = receipt.clone();
    forged.root_abi.result = Type::Void;
    assert!(verify_checked_certificate(&original.context(), &root, &schema, &forged).is_err());
    forged = receipt.clone();
    forged.llvm.module_digest.push('0');
    assert!(verify_checked_certificate(&original.context(), &root, &schema, &forged).is_err());
    forged = receipt.clone();
    forged.llvm.derivations.clear();
    assert!(verify_checked_certificate(&original.context(), &root, &schema, &forged).is_err());
    forged = receipt.clone();
    for derivation in &mut forged.llvm.derivations {
        derivation.secret_values.values_mut().for_each(|secret| *secret = false);
        derivation.secret_return = false;
    }
    assert!(verify_checked_certificate(&original.context(), &root, &schema, &forged).is_err());
}

#[test]
fn actual_intrinsic_requires_exact_explicit_abi_contract() {
    let source = format!("{HEADER}  rotate :: U128 -> U128\n  rotate x = rotate-left-u128 x 7\n", HEADER = header_src());
    let checked = checked(&source, &TargetProfile::native());
    let root = GlobalId("Main.rotate".into());
    let mut schema = policy(&checked, &[InputPolicy::Secret]);
    let error = certify_checked(&checked.context(), &root, &schema).unwrap_err();
    assert!(error.contains("no explicit intrinsic assumption"), "{error}");
    schema.intrinsics.push(IntrinsicAssumption {
        symbol: "llvm.fshl.i128".into(),
        abi: Abi { result: Type::Int(128), params: vec![Type::Int(128); 3], convention: "ccc".into() },
        contract: IntrinsicContract::FixedLatencyRegisters,
    });
    let receipt = certify_checked(&checked.context(), &root, &schema).expect("explicit hardware contract");
    verify_checked_certificate(&checked.context(), &root, &schema, &receipt).unwrap();
    let mut changed = schema.clone();
    changed.intrinsics[0].abi.params.pop();
    assert!(certify_checked(&checked.context(), &root, &changed).is_err());
    assert!(verify_checked_certificate(&checked.context(), &root, &changed, &receipt).is_err());
}
