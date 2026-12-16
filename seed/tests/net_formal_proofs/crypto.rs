//! Live crypto proof slices. No test imports the entire slow crypto modules.
//! Functional SIMD contracts are checked against the actual LLVM before their
//! source specs are substituted into extracted, otherwise unchanged let chains.
//! This is a value proof, not a whole-CPU or control/address-trace timing proof.

use super::{check_project, implementation_declaration};
use cinch::prim_verify::{
    prelude_bridge::extract_source_obligations, Policy, TrustTier, VerificationStatus,
    VerifierEngine,
};

const TLS: &str = include_str!("../../prelude/net/tls/fast.cinch");
const CHACHA: &str = include_str!("../../prelude/crypto/chacha20-poly1305.cinch");
fn header_src() -> &'static str { crate::common::cinch_corpus::source("net_formal_proofs_crypto", "header") }
fn main_src() -> &'static str { crate::common::cinch_corpus::source("net_formal_proofs_crypto", "main") }

fn declarations(source: &str, names: &[&str]) -> String {
    names.iter().map(|name| implementation_declaration(source, name)).collect()
}

fn source_fixture(definitions: &str, proofs: &str) -> String {
    format!("{HEADER}{definitions}{proofs}{MAIN}", HEADER = header_src(), MAIN = main_src())
}

fn prove_and_mutate(tag: &str, definitions: &str, proofs: &str, mutations: &[(&str, &str)]) {
    check_project(tag, &source_fixture(definitions, proofs))
        .unwrap_or_else(|error| panic!("{tag}: original live proof failed:\n{error}"));
    for (index, &(from, to)) in mutations.iter().enumerate() {
        assert!(definitions.contains(from), "{tag}: missing implementation mutation site {from}");
        let mutant = definitions.replacen(from, to, 1);
        check_project(&format!("{tag}-typed-{index}"), &source_fixture(&mutant, ""))
            .unwrap_or_else(|error| panic!("{tag}: mutant must typecheck without its theorem:\n{error}"));
        let error = check_project(&format!("{tag}-mutant-{index}"), &source_fixture(&mutant, proofs))
            .expect_err(&format!("{tag} mutant {index}: well-typed implementation mutation must invalidate the live proof"));
        assert!(
            error.contains("disproved") || error.contains("counterexample"),
            "{tag}: require semantic disproof, not unsupported syntax/type/authority: {error}"
        );
    }
}

#[test]
fn aes_full_block_subbytes_inverse_is_attached_and_sensitive() {
    let definitions = declarations(TLS, &[
        "gf256-inv-na", "aes-byte-rotl-na", "aes-affine-na", "aes-inv-affine-na",
        "aes-sub-bytes-na", "aes-inv-sub-bytes-na",
    ]);
    let proofs = declarations(TLS, &[
        "aes-sub-bytes-definition", "aes-inv-sub-bytes-definition", "aes-affine-bijective",
        "gf256-inv-involutive", "aes-sub-bytes-bijective",
    ]);
    check_project("crypto-aes-subbytes-u128", &source_fixture(&definitions, &proofs))
        .unwrap_or_else(|error| panic!("actual whole-block inverse theorem must prove: {error}"));
    // Finite real-entry-point witnesses make each mutant's SAT disproof small;
    // the universal implementation theorem above is checked independently.
    let witnesses = crate::common::cinch_corpus::source("net_formal_proofs_crypto", "aes_full_block_subbytes_inverse_is_attached_and_sensitive");
    prove_and_mutate("crypto-aes-subbytes-witness", &definitions, witnesses, &[
        ("gf256-inv-na (aes-inv-affine-na v)", "gf256-inv-na (aes-affine-na v)"),
        // An upper-lane-only defect was invisible to the old U8 theorem.
        ("bit-or-u128 lo4 hi4", "bit-xor-u128 (bit-or-u128 lo4 hi4) 0x10000000000000000000000000000000"),
    ]);
}

#[test]
fn aes_full_block_invmixcolumns_is_attached_and_sensitive() {
    let definitions = declarations(TLS, &[
        "aes-xtime-na", "aes-mix-columns-na", "aes-inv-mix-prep-na", "aes-inv-mix-columns-na",
    ]);
    let proofs = declarations(TLS, &[
        "aes-mix-columns-square", "aes-inv-mix-prep-involutive",
        "aes-inv-mix-columns-definition", "aes-inv-mix-columns-roundtrip",
    ]);
    prove_and_mutate("crypto-aes-invmix-u128", &definitions, &proofs, &[
        ("aes-inv-mix-prep-na (aes-mix-columns-na v)", "aes-mix-columns-na v"),
        ("simd-u32x4-rotr v 24", "simd-u32x4-rotr v 16"),
    ]);
}

#[test]
fn nonce_live_xor_and_register_constructor_are_injective() {
    prove_and_mutate("crypto-nonce-tail", &declarations(TLS, &["tls-fast-nonce-xor-seq"]),
        &declarations(TLS, &["tls-fast-nonce-injective"]), &[
            ("bit-xor-u64 iv-hi (swap-bytes-u64 seq)", "bit-xor-u64 iv-hi 0"),
        ]);
    prove_and_mutate("crypto-nonce96", &declarations(TLS, &["gcm-iv96-xor-seq"]),
        &declarations(TLS, &["gcm-iv96-injective"]), &[
            ("(u64-to-u128 (swap-bytes-u64 seq)) 32", "(u64-to-u128 (swap-bytes-u64 seq)) 96"),
        ]);
}

#[test]
fn poly1305_exact_rfc_clamp_preserves_all_unmasked_bits() {
    prove_and_mutate("crypto-poly1305-exact", &declarations(CHACHA, &["clamp-r0", "clamp-r1", "poly-s1"]),
        &declarations(CHACHA, &["poly1305-clamp-invariants", "poly1305-clamp-exact"]), &[
            ("1152921487695413247", "0x1ffffffc0fffffff"),
            ("1152921487695413244", "0x0ffffffc0fffffff"),
            // Extra clearing satisfies range/zero-bit invariants but violates RFC equality.
            ("1152921487695413247", "1152921487695413246"),
        ]);
}

#[test]
fn chacha_live_scalar_quarter_round_inverse_is_sensitive() {
    let definitions = declarations(TLS, &[
        "ChaChaQR", "chacha-half-qr1", "chacha-half-qr2",
        "chacha-inv-half-qr1", "chacha-inv-half-qr2",
    ]);
    let proofs = declarations(TLS, &[
        "chacha-half-qr1-inv", "chacha-half-qr2-inv", "chacha-qr-invertible",
    ]);
    prove_and_mutate("crypto-chacha-scalar", &definitions, &proofs, &[
        ("(bit-xor-u32 s.qr-b c1) 12", "(bit-xor-u32 s.qr-b c1) 11"),
        ("wrapping-add-u32 s.qr-c d1", "bit-xor-u32 s.qr-c d1"),
        ("bit-xor-u32 s.qr-d a2", "bit-xor-u32 s.qr-b a2"),
    ]);
}

// The shared declaration helper handles functions/records/proofs. These two
// declaration forms are specific to the actual local SIMD primitive contract.
fn primitive_declaration(source: &str, name: &str, is_spec: bool) -> String {
    let prefix = if is_spec { "  spec " } else { "  prim " };
    let start = source.find(&format!("{prefix}{name} ::")).expect("live primitive declaration");
    let rest = &source[start..];
    let equation = format!("  {name} ");
    let mut end = rest.len();
    let mut offset = rest.lines().next().unwrap().len() + 1;
    for line in rest.lines().skip(1) {
        if line.starts_with("  ") && line.as_bytes().get(2).is_some_and(|c| !c.is_ascii_whitespace())
            && !line.starts_with("  --") && !line.starts_with(&equation)
        {
            end = offset;
            break;
        }
        offset += line.len() + 1;
    }
    rest[..end].to_owned()
}

fn primitive_contract_source() -> String {
    let mut source = String::from(crate::common::cinch_corpus::source("net_formal_proofs_crypto", "primitive_contract_source"));
    for name in ["chacha-xor-v4", "chacha-rot-l1", "chacha-rot-l2", "chacha-rot-l3"] {
        source.push_str(&primitive_declaration(CHACHA, &format!("{name}-spec"), true));
        source.push_str(&primitive_declaration(CHACHA, name, false));
    }
    source
}

fn verify_primitive_contracts(source: &str, expect_disproof: bool) {
    let mut engine = VerifierEngine::default_engine(Policy::jpl_strict());
    let bodies = extract_source_obligations(source, &engine.semantics_refs())
        .expect("actual primitive bodies and source contracts must lower");
    let mut functional = 0;
    let mut disproved = false;
    for body in bodies {
        for obligation in body.obligations {
            let is_spec = obligation.name.contains("::spec(");
            let report = engine.verify(&obligation);
            match &report.status {
                VerificationStatus::Verified { receipt, .. } => {
                    assert_eq!(receipt.tier, TrustTier::KernelCert, "{report:?}");
                    functional += usize::from(is_spec);
                }
                VerificationStatus::Disproved { counterexample, .. } if expect_disproof && is_spec => {
                    assert!(counterexample.validated, "independently validate semantic counterexample");
                    disproved = true;
                }
                _ => panic!("primitive contract must prove or produce a real semantic disproof: {report:?}"),
            }
        }
    }
    if expect_disproof {
        assert!(disproved, "mutating actual primitive LLVM must falsify its source contract");
    } else {
        // XOR plus two endian bodies for each of the three lane permutations.
        assert_eq!(functional, 7, "every actual primitive body needs a functional receipt");
    }
}

#[test]
fn chacha_actual_simd_llvm_contracts_reject_operation_and_wiring_mutants() {
    let source = primitive_contract_source();
    verify_primitive_contracts(&source, false);
    for (from, to) in [
        ("%vr = xor <4 x i32>", "%vr = add <4 x i32>"),
        ("<i32 1, i32 2, i32 3, i32 0>", "<i32 0, i32 2, i32 3, i32 1>"),
        ("i128 %0, i128 %0, i128 96", "i128 %0, i128 %0, i128 64"),
    ] {
        assert!(source.contains(from));
        let mutant = source.replacen(from, to, 1);
        // Removing only source functional specs leaves the same actual LLVM
        // body subject to poison/UB checking, rather than accepting malformed IR.
        let mut body_only = mutant.clone();
        for name in ["chacha-xor-v4", "chacha-rot-l1", "chacha-rot-l2", "chacha-rot-l3"] {
            body_only = body_only.replace(&format!(" spec {name}-spec where"), " where");
        }
        let mut engine = VerifierEngine::default_engine(Policy::jpl_strict());
        let bodies = extract_source_obligations(&body_only, &engine.semantics_refs()).unwrap();
        for body in bodies {
            for obligation in body.obligations {
                assert!(matches!(engine.verify(&obligation).status, VerificationStatus::Verified { .. }));
            }
        }
        verify_primitive_contracts(&mutant, true);
    }
}

fn contracted_expression(expression: &str) -> String {
    let mut result = expression.to_owned();
    for name in ["chacha-xor-v4", "chacha-rot-l1", "chacha-rot-l2", "chacha-rot-l3"] {
        result = result.replace(name, &format!("{name}-spec"));
    }
    result
}

fn scalar_vector_spec() -> String {
    let mut definitions = declarations(TLS, &["ChaChaQR", "chacha-half-qr1", "chacha-half-qr2"]);
    for name in ["chacha-xor-v4", "chacha-rot-l1", "chacha-rot-l2", "chacha-rot-l3"] {
        // A normal pure definition allows the source proof elaborator to unfold
        // the contract whose actual LLVM was checked above, without an axiom.
        definitions.push_str(&primitive_declaration(CHACHA, &format!("{name}-spec"), true)
            .replacen("  spec ", "  ", 1));
    }
    for field in ["a", "b", "c", "d"] {
        definitions.push_str(&crate::common::cinch_corpus::fill(&crate::common::cinch_corpus::source("net_formal_proofs_crypto", "scalar_vector_spec"), &[("_n_field", &(field).to_string())]));
        for shift in [0, 32, 64, 96] {
            let lane = |v: &str| format!("(wrapping-u128-to-u32 (wrapping-shr-u128 {v} {shift}))");
            definitions.push_str(&format!("      ((chacha-half-qr2 (chacha-half-qr1 (ChaChaQR {} {} {} {}))).qr-{field})\n", lane("a"), lane("b"), lane("c"), lane("d")));
        }
    }
    definitions
}

// Extract assignments, not a copied scalar/quarter-round model. Every expression
// between the selected pure-chain boundaries is retained, including shadowing.
fn let_bindings(declaration: &str) -> Vec<(String, String)> {
    declaration.split("let ").skip(1).map(|part| {
        let (name, rest) = part.split_once(" = ").expect("live let binding");
        let (expression, _) = rest.split_once(" in").expect("live let continuation");
        (name.trim().to_owned(), expression.trim().to_owned())
    }).collect()
}

fn live_round_fixture(name: &str) -> (String, String) {
    let declaration = implementation_declaration(CHACHA, name);
    let bindings = let_bindings(&declaration);
    let mut definitions = scalar_vector_spec();
    let mut proofs = String::new();
    let mut index = 0;
    let mut rounds = 0;
    while index + 7 < bindings.len() {
        if !bindings[index].1.starts_with("simd-u32x4-add ")
            || !bindings[index + 1].1.starts_with("simd-u32x4-rotl ")
        {
            index += 1;
            continue;
        }
        let chunk = &bindings[index..index + 8];
        let shuffle = index + 10 < bindings.len()
            && bindings[index + 8].1.starts_with("chacha-rot-");
        let transposed = name.starts_with("c8-");
        let inputs: Vec<String> = if transposed {
            let q = rounds;
            if name.contains("diag") {
                [q, 4 + (q + 1) % 4, 8 + (q + 2) % 4, 12 + (q + 3) % 4]
                    .map(|i| format!("v{i}")).to_vec()
            } else {
                [q, q + 4, q + 8, q + 12].map(|i| format!("v{i}")).to_vec()
            }
        } else if rounds == 0 && matches!(name, "xor-blocks-fast" | "chacha-xor-tail") {
            ["i0", "k0", "k1", "i3"].map(str::to_owned).to_vec()
        } else if name == "hchacha-rounds" && rounds == 1 {
            ["a2", "b3", "c3", "d3"].map(str::to_owned).to_vec()
        } else {
            ["a", "b", "c", "d"].map(str::to_owned).to_vec()
        };
        // Parameters include all live state words, so wrong-word mutants remain
        // well typed and can only fail the semantic comparison below.
        let params: Vec<String> = if transposed {
            (0..16).map(|i| format!("v{i}")).collect()
        } else {
            ["a", "b", "c", "d", "i0", "k0", "k1", "i3", "a2", "b3", "c3", "d3"]
                .map(str::to_owned).to_vec()
        };
        let args = params.join(" ");
        let ty = "U128 -> ".repeat(params.len());
        let binders = params.iter().map(|p| format!("({p} :: U128) -> ")).collect::<String>();
        for (field, output) in [("a", 4), ("b", 7), ("c", 6), ("d", 5)] {
            let function = format!("live-r{rounds}-{field}");
            definitions.push_str(&format!("  {function} :: {ty}U128\n  {function} {args} =\n"));
            let end = index + if shuffle { 11 } else { 8 };
            for (binder, expression) in &bindings[index..end] {
                definitions.push_str(&format!("    let {binder} = {} in\n", contracted_expression(expression)));
            }
            let result = if shuffle && field != "a" {
                let offset = match field { "b" => 8, "c" => 9, "d" => 10, _ => unreachable!() };
                &bindings[index + offset].0
            } else {
                &chunk[output].0
            };
            definitions.push_str(&format!("    {result}\n"));
            let reference = format!("vector-qr-{field} {}", inputs.join(" "));
            let reference = if shuffle && field != "a" {
                let rotation = match (rounds % 2, field) {
                    (_, "c") => 2,
                    (0, "b") | (1, "d") => 1,
                    _ => 3,
                };
                format!("chacha-rot-l{rotation}-spec ({reference})")
            } else { reference };
            proofs.push_str(&crate::common::cinch_corpus::fill(&crate::common::cinch_corpus::source("net_formal_proofs_crypto", "live_round_fixture"), &[("_n_rounds", &(rounds).to_string()), ("_n_field", &(field).to_string()), ("_n_binders", &(binders).to_string()), ("_n_function", &(function).to_string()), ("_n_args", &(args).to_string()), ("_n_reference", &(reference).to_string())]));
        }
        rounds += 1;
        index += if shuffle { 11 } else { 8 };
    }
    let expected = match name {
        "c8-col-a" | "c8-col-b" | "c8-diag-a" | "c8-diag-b" => 4,
        "xor-blocks-fast" | "xor-blocks-s2" | "chacha-xor-tail" | "chacha-xor-tail-s2" => 8,
        "xor-blocks-s3" | "chacha-xor-tail-s3" => 4,
        "hchacha-rounds" => 2,
        _ => panic!("unknown live SIMD kernel {name}"),
    };
    assert_eq!(rounds, expected, "{name}: extraction must cover every actual quarter round");
    (definitions, proofs)
}

#[test]
fn chacha_all_live_simd_quarter_round_computations_match_scalar_proofs() {
    verify_primitive_contracts(&primitive_contract_source(), false);
    for name in [
        "c8-col-a", "c8-col-b", "c8-diag-a", "c8-diag-b", "xor-blocks-fast", "xor-blocks-s2",
        "xor-blocks-s3", "chacha-xor-tail", "chacha-xor-tail-s2", "chacha-xor-tail-s3", "hchacha-rounds",
    ] {
        check_live_round(name);
    }
}

#[test]
fn chacha_actual_kernel_bool_bv_and_active_shuffle_regression() {
    verify_primitive_contracts(&primitive_contract_source(), false);
    check_live_round("xor-blocks-fast");
}

fn check_live_round(name: &str) {
        let (definitions, proofs) = live_round_fixture(name);
        let mut mutations = vec![
            (") 16 in", ") 15 in"),
            ("simd-u32x4-add ", "bit-xor-u128 "),
        ];
        // The first shuffle in r0-a is evaluated but its b result is not
        // returned. Mutate the actual b-returning body, not that dead value.
        let shuffle_mutation = (!name.starts_with("c8-")).then(|| {
            let original = implementation_declaration(&definitions, "live-r0-b");
            let mutated = original.replacen("chacha-rot-l1-spec b", "chacha-rot-l3-spec b", 1);
            assert_ne!(original, mutated, "{name}: missing live b shuffle mutation");
            (original, mutated)
        });
        if let Some((original, mutated)) = &shuffle_mutation {
            mutations.push((original.as_str(), mutated.as_str()));
        }
        prove_and_mutate(&format!("crypto-simd-{name}"), &definitions, &proofs, &mutations);
}

fn transposed_wiring_fixture(name: &str) -> (String, String) {
    let declaration = implementation_declaration(CHACHA, name);
    let bindings = let_bindings(&declaration);
    let start = bindings.iter().position(|(_, expression)| expression.starts_with("simd-u32x4-add ")).unwrap();
    let chain = &bindings[start..];
    let continuation = declaration.lines().rev().find(|line| {
        line.trim_start().starts_with("c8-")
    }).expect("actual next-stage call");
    let arguments: Vec<_> = continuation.split_whitespace().collect();
    let states = &arguments[arguments.len() - 32..];
    let outputs = if name.ends_with("-a") { &states[..16] } else { &states[16..] };
    let mut definitions = scalar_vector_spec();
    let mut proofs = String::new();
    let params: Vec<_> = (0..16).map(|i| format!("v{i}")).collect();
    let args = params.join(" ");
    let binders = params.iter().map(|p| format!("({p} :: U128) -> ")).collect::<String>();
    for (index, output) in outputs.iter().enumerate() {
        let field = ["a", "b", "c", "d"][index / 4];
        let column = index % 4;
        let q = if name.contains("diag") { (column + 4 - index / 4) % 4 } else { column };
        let inputs = if name.contains("diag") {
            [q, 4 + (q + 1) % 4, 8 + (q + 2) % 4, 12 + (q + 3) % 4]
        } else {
            [q, q + 4, q + 8, q + 12]
        }.map(|i| format!("v{i}")).join(" ");
        definitions.push_str(&format!("  wired-r{index} :: {}U128\n  wired-r{index} {args} =\n", "U128 -> ".repeat(16)));
        for (binder, expression) in chain {
            definitions.push_str(&format!("    let {binder} = {} in\n", contracted_expression(expression)));
        }
        definitions.push_str(&format!("    {output}\n"));
        proofs.push_str(&crate::common::cinch_corpus::fill(&crate::common::cinch_corpus::source("net_formal_proofs_crypto", "transposed_wiring_fixture"), &[("_n_index", &(index).to_string()), ("_n_binders", &(binders).to_string()), ("_n_args", &(args).to_string()), ("_n_field", &(field).to_string()), ("_n_inputs", &(inputs).to_string())]));
    }
    (definitions, proofs)
}

#[test]
fn chacha_transposed_live_continuation_wiring_is_semantically_checked() {
    verify_primitive_contracts(&primitive_contract_source(), false);
    for name in ["c8-col-a", "c8-col-b", "c8-diag-a", "c8-diag-b"] {
        let (definitions, proofs) = transposed_wiring_fixture(name);
        // Change the actual selected continuation output, not its proof/spec.
        let from = if name.contains("diag") { "    e0b\n" } else { "    a0b\n" };
        let to = if name.contains("diag") { "    e1b\n" } else { "    a1b\n" };
        prove_and_mutate(&format!("crypto-simd-wiring-{name}"), &definitions, &proofs, &[(from, to)]);
    }
}
