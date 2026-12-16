//! Real checked-source byte/world consumers. Payload length is symbolic and
//! observations use the same initial byte memory as raw DMA, not sample bytes.

use cinch::core::TargetProfile;
use cinch::prim_verify::translate_val::build_core_assertion_obligation_with_context;
use cinch::prim_verify::{Policy, VerificationStatus, VerifierEngine};

fn compiler_stack(body: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new().stack_size(64 * 1024 * 1024)
        .spawn(body).unwrap().join().unwrap();
}

fn check(source: &str) -> cinch::source_carriers::CheckedSourceProgram {
    cinch::driver::check_sources_profile_with_source(source, "Main.cinch", &TargetProfile::native()).unwrap()
}

fn verify(checked: &cinch::source_carriers::CheckedSourceProgram, name: &str, positive: bool) {
    let context = checked.context();
    let obligation = build_core_assertion_obligation_with_context(&context, name)
        .unwrap_or_else(|error| panic!("{name}: {error}"));
    let status = VerifierEngine::default_engine(Policy::jpl_strict()).verify(&obligation).status;
    if positive {
        assert!(matches!(status, VerificationStatus::Verified { .. }), "{name}: {status:?}");
    } else {
        assert!(matches!(status, VerificationStatus::Disproved { .. }), "{name}: expected semantic counterexample, got {status:?}");
    }
}

#[test]
fn actual_owned_byte_writes_and_alias_epochs() {
    compiler_stack(|| {
        let checked = check(crate::common::cinch_corpus::source("net_formal_proofs_bytes", "actual_owned_byte_writes_and_alias_epochs"));
        verify(&checked, "Main.writeRead", true);
        verify(&checked, "Main.oldScalar", true);
        verify(&checked, "Main.staleRead", false);
        verify(&checked, "Main.readableIsNotWritable", false);
    });
}

#[test]
fn actual_variable_length_copy_observes_complete_prestate() {
    compiler_stack(|| {
        let checked = check(crate::common::cinch_corpus::source("net_formal_proofs_bytes", "actual_variable_length_copy_observes_complete_prestate"));
        verify(&checked, "Main.copyAll", true);
    });
}

fn hkdf_source() -> String {
    let mut source = include_str!("../../prelude/crypto/tls.cinch").to_owned();
    let parameters = "(out1 :: U16) -> (label1 :: Bytes) -> (context1 :: Bytes) -> (out2 :: U16) -> (label2 :: Bytes) -> (context2 :: Bytes) -> U32";
    for (name, conclusion) in [
        ("outInjective", "eq-u16 out1 out2"),
        ("labelInjective", "bytes-compare label1 label2 == 0"),
        ("contextInjective", "bytes-compare context1 context2 == 0"),
    ] {
        source.push_str(&format!("  {name} :: {parameters}\n  {name} out1 label1 context1 out2 label2 context2 =\n    if bytes-len label1 <= 255 && bytes-len context1 <= 255 && bytes-len label2 <= 255 && bytes-len context2 <= 255 then\n      let left = tls-hkdf-label-encode out1 label1 context1 in\n      let right = tls-hkdf-label-encode out2 label2 context2 in\n      if bytes-compare left right == 0 then if {conclusion} then 1 else 0 else 1\n    else 1\n"));
    }
    source
}

fn check_hkdf(source: &str) -> cinch::source_carriers::CheckedSourceProgram {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("prelude/crypto/tls.cinch");
    let edits = std::collections::BTreeMap::from([
        (path.display().to_string(), source.to_owned()),
    ]);
    cinch::driver::check_project_sources_profile_with_source(&path, &edits,
        &TargetProfile::native()).unwrap()
}

#[test]
fn actual_hkdf_full_encoded_contents_are_injective() {
    compiler_stack(|| {
        let source = hkdf_source();
        let checked = check_hkdf(&source);
        for name in ["Crypto.Tls.outInjective", "Crypto.Tls.labelInjective", "Crypto.Tls.contextInjective"] {
            verify(&checked, name, true);
        }
        let discarded = source.replacen(
            "full-label, bytes-from-u8s [b3], context]",
            "bytes-new (bytes-len full-label), bytes-from-u8s [b3], context]", 1);
        assert_ne!(source, discarded);
        let changed = check_hkdf(&discarded);
        verify(&changed, "Crypto.Tls.labelInjective", false);
    });
}
