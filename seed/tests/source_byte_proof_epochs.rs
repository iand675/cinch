//! Real source proof uses, not runtime assertion-only byte checks.
mod common;
#[path = "common/numeric_provider.rs"]
mod numeric_provider;

use common::source_frontend::check_sources;

fn declarations_src() -> &'static str {
    common::cinch_corpus::source("source_byte_proof_epochs", "declarations")
}

fn source(body: &str) -> String {
    format!("{DECLARATIONS}\n{body}\n", DECLARATIONS = declarations_src())
}

fn on_compiler_stack(run: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new().stack_size(64 * 1024 * 1024)
        .spawn(run).unwrap().join().unwrap();
}

// An ordinary parsed-source checker component, not a Source frontend or SDK
// acceptance claim. Keep the same cases below stage-routed independently.
fn check_forward_native_component(source: &str, name: &str) -> Result<(), String> {
    let check = || -> cinch::Result<()> {
        let family = numeric_provider::family()?;
        let source = source.replacen("", r#"foreign import ccall "cinch.runtime.bytesLen" bytes-len: Bytes -> Nat
foreign import ccall "cinch.runtime.bytesNew" bytes-new: (n: Nat) -> { out: Bytes | bytes-len out == n }
foreign import ccall "cinch.runtime.bytesGet" bytes-get: Bytes -> Nat -> Nat
foreign import ccall "cinch.runtime.bytesSet" bytes-set: Bytes -> Nat -> Nat -> Unit
"#, 1);
        let user = cinch::driver::parse_source(&source, name, &family.base, &family.exported_fixities)?;
        let mut context = cinch::driver::StagingCx::default();
        context.fixities = family.fixities;
        context.fixities.extend(user.fixities);
        cinch::check::check_program_multi(&family.modules, &user.modules,
            &std::collections::HashMap::new(), &context)?;
        Ok(())
    };
    check().map_err(|error| error.to_string())
}

#[test]
fn actual_unchanged_observers_and_historical_scalars_remain_valid() {
    on_compiler_stack(|| {
        let program = source(common::cinch_corpus::source("source_byte_proof_epochs", "actual_unchanged_observers_and_historical_scalars_remain_valid"));
        check_sources(&program, "Main.cinch").unwrap_or_else(|error|
            panic!("unchanged/historical source consumer must check: {error}"));
    });
}

#[test]
fn actual_source_proofs_cannot_cross_byte_write_epochs() {
    on_compiler_stack(|| {
        let signature = "  stale: (left: Bytes) -> (right: Bytes) -> Eq (bytes-compare left right) 0 -> ByteClaim\n";
        let cases = [
            ("mutation", "  stale left right h =\n    let written = write-first left in\n    ByteClaim left right (by simp [h])\n"),
            ("possible-alias", "  stale left right h =\n    let alias = right in\n    let written = write-first alias in\n    ByteClaim left right (by simp [h])\n"),
            ("proof-let-before-write", "  stale left right h =\n    let copied = h in\n    let written = write-first left in\n    ByteClaim left right (by simp [copied])\n"),
            ("proof-let-after-write", "  stale left right h =\n    let written = write-first left in\n    let copied = h in\n    ByteClaim left right (by simp [copied])\n"),
            ("callee", "  stale left right h =\n    let written = write-first left in\n    ByteClaim left right (relay left right h)\n"),
            ("returned-proof", "  stale left right h =\n    let captured = ByteClaim left right h in\n    let written = write-first left in\n    case captured of\n      ByteClaim oldLeft oldRight oldProof -> ByteClaim oldLeft oldRight (by simp [oldProof])\n"),
            ("delayed-callee", "  stale left right h =\n    let later = \\unit -> ByteClaim left right (by simp [h]) in\n    let written = write-first left in\n    later ()\n"),
            ("monomorphic-delayed-callee", "  stale left right h =\\n    let later: Unit -> ByteClaim; later unit = ByteClaim left right (by simp [h]) in\\n    let written = write-first left in\\n    later ()\\n"),
            ("delayed-callee-alias", "  stale left right h =\n    let later = \\unit -> ByteClaim left right (by simp [h]) in\n    let alias = later in\n    let written = write-first left in\n    alias ()\n"),
            ("conditional-delayed-callee", "  stale left right h =\n    let later = if True then (\\unit -> ByteClaim left right (by simp [h])) else (\\unit -> ByteClaim left right (by simp [h])) in\n    let written = write-first left in\n    later ()\n"),
            ("returned-delayed-callee", "  stale left right h =\n    let later = \\unit -> ByteClaim left right (by simp [h]) in\n    let returned = keep-claim later in\n    let written = write-first left in\n    returned ()\n"),
            ("argument-writes-captured-callee", "  stale left right h =\n    let later = \\unit -> ByteClaim left right (by simp [h]) in\n    later (write-first left)\n"),
        ];
        for (name, body) in cases {
            let program = source(&format!("{signature}{body}"));
            let error = check_sources(&program, "Main.cinch")
                .expect_err(&format!("{name}: stale source proof was accepted"));
            assert!(error.contains("stale evidence"), "{name}: wrong rejection: {error}");
        }
        let unknown = source(common::cinch_corpus::source("source_byte_proof_epochs", "actual_source_proofs_cannot_cross_byte_write_epochs"));
        let error = check_sources(&unknown, "Main.cinch").expect_err("pure row is not a byte-content frame");
        assert!(error.contains("stale evidence"), "unknown pure call: {error}");
    });
}

#[test]
fn actual_checked_branch_observation_is_not_a_postwrite_axiom() {
    on_compiler_stack(|| {
        let program = source(common::cinch_corpus::source("source_byte_proof_epochs", "actual_checked_branch_observation_is_not_a_postwrite_axiom"));
        let error = check_sources(&program, "Main.cinch").expect_err("a branch observation must retain its prewrite epoch");
        assert!(error.contains("stale evidence"), "branch observer: {error}");
    });
}

#[test]
fn actual_source_copy_proof_seals_and_body_mutation_is_rejected() {
    on_compiler_stack(|| {
        let body = common::cinch_corpus::source("source_byte_proof_epochs", "actual_source_copy_proof_seals_and_body_mutation_is_rejected");
        check_sources(&source(body), "Main.cinch")
            .unwrap_or_else(|error| panic!("actual source copy proof must seal: {error}"));
        let changed = body.replace("bytes-copy-range out input 0 0 size", "bytes-copy-range out input 0 0 0");
        assert_ne!(body, changed);
        let error = check_sources(&source(&changed), "Main.cinch")
            .expect_err("changing the actual checked copy body must break its attached source proof");
        assert!(error.contains("source byte proof did not pass") && error.contains("Disproved"),
            "body mutant must reach the actual attached proof kernel: {error}");
    });
}

#[test]
fn erased_source_proof_cannot_write_an_existing_runtime_buffer() {
    on_compiler_stack(|| {
        let program = source(common::cinch_corpus::source("source_byte_proof_epochs", "erased_source_proof_cannot_write_an_existing_runtime_buffer"));
        let error = check_sources(&program, "Main.cinch")
            .expect_err("erased writes to preexisting buffers cannot prove current runtime observations");
        assert!(error.contains("source byte proof did not pass") && error.contains("Disproved"),
            "phantom write must fail the actual attached proof kernel: {error}");
    });
}

#[test]
fn source_refined_content_return_keeps_its_capture_epoch() {
    on_compiler_stack(|| {
        let program = source(common::cinch_corpus::source("source_byte_proof_epochs", "source_refined_content_return_keeps_its_capture_epoch"));
        let error = check_sources(&program, "Main.cinch")
            .expect_err("a refined byte-content result is not a fresh postwrite axiom");
        assert!(error.contains("stale evidence"), "wrong refined return rejection: {error}");
    });
}

#[test]
fn recursive_source_proof_is_not_its_own_pending_axiom() {
    on_compiler_stack(|| {
        let program = source(common::cinch_corpus::source("source_byte_proof_epochs", "recursive_source_proof_is_not_its_own_pending_axiom"));
        check_sources(&program, "Main.cinch").expect_err("a recursive pending proof is not evidence");
    });
}

fn forward_scalar_footprint_cases(check: fn(&str, &str) -> Result<(), String>) {
    on_compiler_stack(move || {
        let declarations = common::cinch_corpus::source("source_byte_proof_epochs", "forward_scalar_footprint_cases");
        check(&declarations.replace("BODY", "if saved < 128 then 1 else 2"), "Main.cinch")
            .unwrap_or_else(|error| panic!("actual forward scalar body must discharge its footprint debt: {error}"));
        check(&declarations.replace("BODY", "if saved < 128 then 1 else zLater saved"), "Main.cinch")
            .unwrap_or_else(|error| panic!("an independently closed scalar SCC must discharge its footprint debt: {error}"));
        let transitive = declarations.replace("BODY", "other saved").replace("  main: Int",
            "  other: Nat -> InRange 1 4 Nat\n  other saved = let bytes = bytes-new 1 in if bytes-get bytes 0 == 0 then 1 else 2\n\n  main: Int");
        let error = check(&transitive, "Main.cinch").expect_err("every actual transitive callee must close");
        assert!(error.contains("deferred byte footprint") && error.contains("did not discharge"),
            "transitive observer: {error}");
        for (case, body) in [
            ("write/read", "let bytes = bytes-new 1 in let written = bytes-set bytes 0 7 in if bytes-get bytes 0 == 0 then 1 else 2"),
            ("read", "let bytes = bytes-new 1 in if bytes-get bytes 0 == 0 then 1 else 2"),
            // Both actual retained branches count, even when the condition
            // is a proof-independent literal.
            ("all-branches", "if False then let bytes = bytes-new 1 in if bytes-get bytes 0 == 0 then 1 else 2 else 1"),
            ("dynamic", "let identity :: Nat -> Nat; identity value = value in if identity saved < 128 then 1 else 2"),
        ] {
            let error = check(&declarations.replace("BODY", body), "Main.cinch")
                .expect_err(&format!("{case}: a signature or shortened body is not a no-byte theorem"));
            assert!(error.contains("deferred byte footprint") && error.contains("did not discharge"),
                "{case}: expected the actual final structural gate, got: {error}");
        }
    });
}

fn forward_scalar_forgery_cases(check: fn(&str, &str) -> Result<(), String>) {
    on_compiler_stack(move || {
        let missing = common::cinch_corpus::source("source_byte_proof_epochs", "forward_scalar_forgery_cases");
        check(missing, "Main.cinch").expect_err("a missing body is not footprint evidence");
        let circular = common::cinch_corpus::source("source_byte_proof_epochs", "forward_scalar_forgery_cases_2");
        check(circular, "Main.cinch")
            .expect_err("a cyclic provisional lemma cannot erase its producer's byte reads");
        let raw = common::cinch_corpus::source("source_byte_proof_epochs", "forward_scalar_forgery_cases_3");
        let error = check(raw, "Main.cinch")
            .expect_err("a pure scalar signature cannot authorize a raw-memory observer");
        assert!(error.contains("RawPtr") || error.contains("deferred byte footprint")
            || error.contains("source byte proof did not pass"), "raw-memory rejection: {error}");
    });
}

#[test]
fn actual_forward_scalar_footprint_debts_close_before_source_authority() {
    forward_scalar_footprint_cases(check_sources);
}

#[test]
fn actual_forward_scalar_signatures_cannot_forge_missing_or_circular_producers() {
    forward_scalar_forgery_cases(check_sources);
}

#[test]
fn ordinary_native_forward_scalar_footprint_component() {
    forward_scalar_footprint_cases(check_forward_native_component);
}

#[test]
fn ordinary_native_forward_scalar_forgery_component() {
    forward_scalar_forgery_cases(check_forward_native_component);
}

#[test]
fn strict_erased_proof_rhs_cannot_commit_a_runtime_buffer_write() {
    on_compiler_stack(|| {
        let program = source(common::cinch_corpus::source("source_byte_proof_epochs", "strict_erased_proof_rhs_cannot_commit_a_runtime_buffer_write"));
        let error = check_sources(&program, "Main.cinch")
            .expect_err("the whole strict erased RHS must be guarded before its actual write");
        assert!(error.contains("source byte proof did not pass") && error.contains("Disproved"),
            "strict ghost RHS must reach the actual attached proof kernel: {error}");
    });
}

#[test]
fn generated_pattern_join_reaches_the_actual_proof_checkpoint() {
    fn contains_marker(core: &cinch::core::Core,
        origins: &std::collections::HashMap<cinch::core::LocalId, cinch::core::LocalId>,
        markers: &std::collections::HashSet<cinch::core::LocalId>) -> bool {
        use cinch::core::Core;
        match core {
            Core::Let(local, _, value, body) =>
                origins.get(local).is_some_and(|original| markers.contains(original))
                    || contains_marker(value, origins, markers) || contains_marker(body, origins, markers),
            Core::Join { body, rest, .. } =>
                contains_marker(body, origins, markers) || contains_marker(rest, origins, markers),
            Core::If(condition, yes, no) => contains_marker(condition, origins, markers)
                || contains_marker(&yes.body, origins, markers) || contains_marker(&no.body, origins, markers),
            Core::Case { scrut, alts } => contains_marker(scrut, origins, markers)
                || alts.iter().any(|alt| contains_marker(&alt.body, origins, markers)),
            Core::App(head, args) => contains_marker(head, origins, markers)
                || args.iter().any(|arg| contains_marker(arg, origins, markers)),
            Core::Jump { args, .. } => args.iter().any(|arg| contains_marker(arg, origins, markers)),
            _ => false,
        }
    }
    fn joined_marker(core: &cinch::core::Core,
        origins: &std::collections::HashMap<cinch::core::LocalId, cinch::core::LocalId>,
        markers: &std::collections::HashSet<cinch::core::LocalId>) -> bool {
        use cinch::core::Core;
        match core {
            Core::Join { body, rest, .. } => contains_marker(body, origins, markers)
                || joined_marker(body, origins, markers) || joined_marker(rest, origins, markers),
            Core::Let(_, _, value, body) =>
                joined_marker(value, origins, markers) || joined_marker(body, origins, markers),
            Core::If(condition, yes, no) => joined_marker(condition, origins, markers)
                || joined_marker(&yes.body, origins, markers) || joined_marker(&no.body, origins, markers),
            Core::Case { scrut, alts } => joined_marker(scrut, origins, markers)
                || alts.iter().any(|alt| joined_marker(&alt.body, origins, markers)),
            _ => false,
        }
    }
    on_compiler_stack(|| {
        let program = source(common::cinch_corpus::source("source_byte_proof_epochs", "joined_marker"));
        let profile = cinch::core::TargetProfile::native();
        let checked = cinch::driver::check_sources_profile_with_source(&program, "Main.cinch", &profile)
            .unwrap_or_else(|error| panic!("the actual generated join proof must seal: {error}"));
        let owner = cinch::core::GlobalId("Main.joinedCopyContents".into());
        let markers = checked.proof_sites().iter().filter(|site| site.owner == owner)
            .map(|site| site.original_marker).collect::<std::collections::HashSet<_>>();
        assert!(!markers.is_empty(), "the source proof must use its actual native checkpoint");
        let context = checked.context();
        assert!(joined_marker(&context.definition(&owner).unwrap().body,
            context.local_origins(&owner).unwrap(), &markers),
            "an actual generated Join target must contain the retained source checkpoint");

        let stale = source(common::cinch_corpus::source("source_byte_proof_epochs", "joined_marker_2"));
        let error = match cinch::driver::check_sources_profile_with_source(&stale, "Main.cinch", &profile) {
            Ok(_) => panic!("a shared pattern continuation must not refresh its incoming proof epoch"),
            Err(error) => error.to_string(),
        };
        assert!(error.contains("stale evidence"), "wrong generated-join stale rejection: {error}");
    });
}

fn hkdf_source_proofs_src() -> &'static str {
    common::cinch_corpus::source("source_byte_proof_epochs", "hkdf_source_proofs")
}

#[test]
fn actual_whole_tls_source_hkdf_content_proofs_seal() {
    on_compiler_stack(|| {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("prelude/crypto/tls.cinch");
        let original = include_str!("../prelude/crypto/tls.cinch");
        let whole_source = format!("{original}\n{HKDF_SOURCE_PROOFS}", HKDF_SOURCE_PROOFS = hkdf_source_proofs_src());
        let edits = std::collections::BTreeMap::from([(path.display().to_string(), whole_source)]);
        common::source_frontend::check_project_sources_profile(
            &path, &edits, &cinch::core::TargetProfile::native())
            .unwrap_or_else(|error| panic!("whole actual Crypto.Tls source by-simp proofs must seal: {error}"));
    });
}

#[test]
fn actual_whole_tls_source_hkdf_body_mutant_is_disproved() {
    on_compiler_stack(|| {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("prelude/crypto/tls.cinch");
        let original = include_str!("../prelude/crypto/tls.cinch");
        let changed = original.replacen(
            "let b0 = wrapping-u32-to-u8 (wrapping-shr-u32 hdr 24)",
            "let b0 = wrapping-u32-to-u8 (wrapping-shr-u32 hdr 16)", 1);
        assert_ne!(original, changed, "the actual encoder mutation must change its body");
        let whole_source = format!("{changed}\n{HKDF_SOURCE_PROOFS}", HKDF_SOURCE_PROOFS = hkdf_source_proofs_src());
        let edits = std::collections::BTreeMap::from([(path.display().to_string(), whole_source)]);
        let error = common::source_frontend::check_project_sources_profile(
            &path, &edits, &cinch::core::TargetProfile::native())
            .expect_err("losing the actual encoder's high output byte must break source injectivity");
        assert!(error.contains("source byte proof did not pass") && error.contains("Disproved"),
            "the whole source mutant must reach the actual attached proof kernel: {error}");
    });
}
