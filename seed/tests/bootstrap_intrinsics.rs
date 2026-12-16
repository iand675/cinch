//! Foreign declarations supplied after the Cinch checker has been compiled.
mod common;

#[test]
fn runtime_intrinsics_check_their_contract_and_retain_canonical_symbols() {
    let dir = common::project("source_intrinsics", &[
        ("cinch/ast.cinch", include_str!("../../compiler/cinch/ast.cinch")),
        ("cinch/report.cinch", include_str!("../../compiler/cinch/report.cinch")),
        ("cinch/check.cinch", include_str!("../../compiler/cinch/check.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.Intrinsics.cinch")),
    ]);
    let exe = common::build(&dir, "Main.cinch", "intrinsics").expect("build the Cinch intrinsic checker");
    let contracts = [
        ("cinch.runtime.textSha256", "Bytes -> Bytes", "probe input = native input"),
        ("cinch.runtime.textSha512", "Bytes -> Bytes", "probe input = native input"),
        ("cinch.runtime.textSha1", "Bytes -> Bytes", "probe input = native input"),
        ("cinch.runtime.textMd5", "Bytes -> Bytes", "probe input = native input"),
        ("cinch.runtime.textHmacSha256", "Bytes -> Bytes -> Bytes", "probe key input = native key input"),
        ("cinch.runtime.textF64ToDecimal", "F64 -> Bytes", "probe input = native input"),
        ("cinch.runtime.textF64FromDecimal", "Bytes -> F64", "probe input = native input"),
    ];
    let mut cases = Vec::new();
    for (symbol, scheme, body) in contracts {
        // These are the seed's actual runtime symbols, not source aliases.
        let cinch::core::PrimOp::Text(op) = cinch::core::PrimOp::from_symbol(symbol).unwrap() else { panic!("not a text intrinsic") };
        let external = op.extern_name();
        cases.push((symbol.to_owned(), external.to_owned(), common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_intrinsics", "runtime_intrinsics_check_their_contract_and_retain_canonical_symbols"), &[("_n_symbol", &(symbol).to_string()), ("_n_scheme", &(scheme).to_string()), ("_n_body", &(body).to_string())]), None));
    }
    for identity in ["cinch.runtime.natAdd", "cinch.runtime.natMul"] {
        let cinch::core::PrimOp::Nat(op) = cinch::core::PrimOp::from_symbol(identity).unwrap() else { panic!("not a Nat intrinsic") };
        let scheme = "Nat -> Nat -> Nat";
        cases.push((identity.into(), op.extern_name().into(), common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_intrinsics", "runtime_intrinsics_check_their_contract_and_retain_canonical_symbols_2"), &[("_n_identity", &(identity).to_string()), ("_n_scheme", &(scheme).to_string())]), None));
    }
    let symbol = "cinch.runtime.textSha256";
    for (identity, scheme) in [
        ("cinch.prim.eqI64", "I64 -> I64 -> Bool"),
        ("cinch.prim.wrappingAddI64", "I64 -> I64 -> I64"),
        ("cinch.prim.wrappingSubI64", "I64 -> I64 -> I64"),
    ] {
        assert_eq!(cinch::core::PrimOp::from_symbol(identity).unwrap().symbol(), identity);
        cases.push((identity.into(), identity.into(), common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_intrinsics", "runtime_intrinsics_check_their_contract_and_retain_canonical_symbols_3"), &[("_n_identity", &(identity).to_string()), ("_n_scheme", &(scheme).to_string())]), None));
    }
    for (name, identity, scheme, message) in [
        ("machine wrong carrier", "cinch.prim.eqI64", "Int -> Int -> Bool", common::cinch_corpus::source("bootstrap_intrinsics", "runtime_intrinsics_check_their_contract_and_retain_canonical_symbols_4")),
        ("machine wrong result", "cinch.prim.wrappingAddI64", "I64 -> I64 -> Bool", common::cinch_corpus::source("bootstrap_intrinsics", "runtime_intrinsics_check_their_contract_and_retain_canonical_symbols_5")),
        ("machine wrong arity", "cinch.prim.wrappingSubI64", "I64 -> I64", common::cinch_corpus::source("bootstrap_intrinsics", "runtime_intrinsics_check_their_contract_and_retain_canonical_symbols_6")),
        ("machine polymorphic", "cinch.prim.eqI64", "forall a. a -> a -> Bool", "cannot be polymorphic"),
        ("machine unknown operation", "cinch.prim.imaginaryI64", "I64 -> I64 -> I64", "is not a cinch intrinsic"),
        ("Nat intrinsic wrong carrier", "cinch.runtime.natMul", "Int -> Int -> Int", common::cinch_corpus::source("bootstrap_intrinsics", "runtime_intrinsics_check_their_contract_and_retain_canonical_symbols_7")),
    ] {
        cases.push((identity.into(), identity.into(), common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_intrinsics", "runtime_intrinsics_check_their_contract_and_retain_canonical_symbols_8"), &[("_n_identity", &(identity).to_string()), ("_n_scheme", &(scheme).to_string())]), Some((name, message))));
    }
    for (name, source, message) in [
        ("first class", common::cinch_corpus::source("bootstrap_intrinsics", "runtime_intrinsics_check_their_contract_and_retain_canonical_symbols_9"), None),
        ("named domain", common::cinch_corpus::source("bootstrap_intrinsics", "runtime_intrinsics_check_their_contract_and_retain_canonical_symbols_10"), None),
        ("wrong input", common::cinch_corpus::source("bootstrap_intrinsics", "runtime_intrinsics_check_their_contract_and_retain_canonical_symbols_11"), Some(common::cinch_corpus::source("bootstrap_intrinsics", "runtime_intrinsics_check_their_contract_and_retain_canonical_symbols_12"))),
        ("wrong output", common::cinch_corpus::source("bootstrap_intrinsics", "runtime_intrinsics_check_their_contract_and_retain_canonical_symbols_13"), Some(common::cinch_corpus::source("bootstrap_intrinsics", "runtime_intrinsics_check_their_contract_and_retain_canonical_symbols_14"))),
        ("wrong arity", common::cinch_corpus::source("bootstrap_intrinsics", "runtime_intrinsics_check_their_contract_and_retain_canonical_symbols_15"), Some(common::cinch_corpus::source("bootstrap_intrinsics", "runtime_intrinsics_check_their_contract_and_retain_canonical_symbols_16"))),
        ("polymorphic", common::cinch_corpus::source("bootstrap_intrinsics", "runtime_intrinsics_check_their_contract_and_retain_canonical_symbols_17"), Some("cannot be polymorphic")),
        ("wrong effects", common::cinch_corpus::source("bootstrap_intrinsics", "runtime_intrinsics_check_their_contract_and_retain_canonical_symbols_18"), Some("cannot be polymorphic")),
        ("unknown intrinsic", common::cinch_corpus::source("bootstrap_intrinsics", "runtime_intrinsics_check_their_contract_and_retain_canonical_symbols_19"), Some("is not a cinch intrinsic")),
        ("unknown C symbol", common::cinch_corpus::source("bootstrap_intrinsics", "runtime_intrinsics_check_their_contract_and_retain_canonical_symbols_20"), Some("accounted result effects")),
        ("wrong ABI", common::cinch_corpus::source("bootstrap_intrinsics", "runtime_intrinsics_check_their_contract_and_retain_canonical_symbols_21"), Some("requires foreign import ccall")),
        ("export", "foreign export ccall \"cinch.runtime.textSha256\" native :: Bytes -> Bytes", Some("a foreign export wraps a defined function")),
        ("duplicate", common::cinch_corpus::source("bootstrap_intrinsics", "runtime_intrinsics_check_their_contract_and_retain_canonical_symbols_22"), Some("duplicate intrinsic binding")),
        ("source replacement", common::cinch_corpus::source("bootstrap_intrinsics", "runtime_intrinsics_check_their_contract_and_retain_canonical_symbols_23"), Some("cannot also have a source definition")),
    ] {
        cases.push((symbol.into(), "cinch_text_sha256".into(), source.into(), message.map(|m| (name, m))));
    }
    for (identity, external, body, refusal) in cases {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_intrinsics", "runtime_intrinsics_check_their_contract_and_retain_canonical_symbols_24"), &[("_n_body", &(body).to_string())]);
        std::fs::write(dir.join("source.cinch"), &source).unwrap();
        std::fs::write(dir.join("identity.txt"), &identity).unwrap();
        std::fs::write(dir.join("external.txt"), &external).unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report = common::read_output(&dir, "intrinsic-report.txt");
        assert_eq!(output.status.code(), Some(if refusal.is_some() {4} else {0}), "{identity} {refusal:?}; project {}\n{source}\n{report}\n{}", dir.display(), String::from_utf8_lossy(&output.stderr));
        if let Some((name, message)) = refusal { assert!(report.contains(message), "{name}: {report}"); }
    }
    common::cleanup(&dir);
}
