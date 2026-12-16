//! Actual codec traces for the native state-indexed memory proof boundary.
//! Pure block/phase lemmas are separate from mutable heap restoration claims.

use std::collections::BTreeMap;
use std::path::PathBuf;

const QUIC: &str = include_str!("../../prelude/net/quic/varint.cinch");
const WS: &str = include_str!("../../prelude/net/http/web-socket/frame.cinch");
const MASK: &str = include_str!("../../prelude/engine/simd/mask.cinch");

fn source_module(source: &str) -> &str {
    source.lines().find_map(|line| {
        line.strip_prefix("module ").and_then(|line| line.strip_suffix(" where"))
    }).expect("actual defining module header")
}

fn source_path(source: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("prelude")
        .join(format!("{}.cinch", source_module(source).replace('.', "/")))
}

pub(super) fn check_project(tag: &str, source: &str) -> Result<(), String> {
    let path = source_path(source);
    let edits = BTreeMap::from([(path.display().to_string(), source.to_owned())]);
    super::common::source_frontend::check_project_sources_profile(
        &path, &edits, &cinch::core::TargetProfile::native())
        .map_err(|error| format!("{tag}: {error}"))
}

pub(super) fn check_actual_source(source: &str)
    -> cinch::Result<cinch::source_carriers::CheckedSourceProgram>
{
    check_actual_sources(&[source])
}

pub(super) fn check_actual_sources(sources: &[&str])
    -> cinch::Result<cinch::source_carriers::CheckedSourceProgram>
{
    let path = source_path(sources.first().expect("actual project root"));
    let edits = sources.iter().map(|source|
        (source_path(source).display().to_string(), (*source).to_owned())).collect();
    cinch::driver::check_project_sources_profile_with_source(
        &path, &edits, &cinch::core::TargetProfile::native())
}

pub(super) fn on_proof_thread(run: impl FnOnce() + Send) {
    std::thread::scope(|scope| {
        std::thread::Builder::new().stack_size(64 * 1024 * 1024)
            .spawn_scoped(scope, run).expect("spawn existing 64 MiB proof harness")
            .join().expect("actual proof harness thread")
    });
}

pub(super) fn assert_attached_source_disproof(
    tag: &str, source: &str, error: &cinch::Error, expected_proofs: &[&str],
) {
    let span = error.span.unwrap_or_else(|| panic!("{tag}: semantic refusal must retain its actual proof site: {error}"));
    let equation = source.lines().nth(span.line().saturating_sub(1) as usize)
        .unwrap_or_else(|| panic!("{tag}: refusal span is outside the actual source: {error}"));
    let proof = expected_proofs.iter().find(|name| {
        equation.trim_start().strip_prefix(**name)
            .is_some_and(|tail| tail.starts_with(' ') && tail.ends_with("= by bv_decide"))
    }).unwrap_or_else(|| panic!("{tag}: refusal must be at an expected actual attached proof, not another declaration: {error}"));
    let payload = error.message.strip_prefix("tactic `bv_decide` disproved `")
        .unwrap_or_else(|| panic!("{tag}: require the actual semantic disproof diagnostic: {error}"));
    let (goal, counterexample) = payload.rsplit_once("`: ")
        .unwrap_or_else(|| panic!("{tag}: missing actual proposition/counterexample: {error}"));
    assert!(!goal.is_empty(), "{tag}: disproof proposition must be present");
    let (summary, model) = counterexample.rsplit_once(" [")
        .unwrap_or_else(|| panic!("{tag}: missing emitted semantic model: {error}"));
    let confirmed = summary.strip_prefix("goal `")
        .and_then(|text| text.strip_suffix("` falsified (evaluator confirmed: true)"))
        .or_else(|| summary.strip_prefix("SMT disproved `")
            .and_then(|text| text.strip_suffix("` (evaluator confirmed: true)")));
    assert!(confirmed.is_some_and(|kind| !kind.is_empty()) && model.ends_with(']'),
        "{tag}: require the producer's independently evaluator-confirmed counterexample: {error}");
    eprintln!("SOURCE attached-proof negative {tag}: {proof} at {span}; not a native appended-claim receipt");
}


// These are assertions over the actual store/load trace, not an alternative codec.
// A state-indexed proof must establish True for every argument and initial heap.
// In particular, it must retain the effects of the encoder before decoding.
fn quic_trace_src() -> &'static str { crate::common::cinch_corpus::source("net_formal_proofs_wire", "quic_trace") }

fn ws_trace_src() -> &'static str { crate::common::cinch_corpus::source("net_formal_proofs_wire", "ws_trace") }

// Exhaustive universal cases, not sampled payloads: the three disjoint length
// ranges cover U64, and the two masks cover the checked Bool input domain.
fn ws_partition(claim: &str, extra: Option<&str>) -> (String, Vec<String>) {
    let mut source = String::new();
    let mut names = Vec::new();
    let extra_type = if extra.is_some() { " -> U32" } else { "" };
    let extra_arg = extra.map(|name| format!(" {name}")).unwrap_or_default();
    for (width, guard) in [
        ("short", "le-u64 plen 125"),
        ("extended16", "if gt-u64 plen 125 then le-u64 plen 65535 else False"),
        ("extended64", "gt-u64 plen 65535"),
    ] {
        for (direction, mask) in [("unmasked", "False"), ("masked", "True")] {
            // Splitting this cell's conjunction retains every header field and
            // wire-byte obligation without one unnecessarily large SAT miter.
            let split = claim == "wire-ws-header-claim"
                && width == "extended64" && direction == "masked";
            let parts: &[(&str, u32)] = if split {
                &[("-metadata", 1), ("-payload", 2), ("-mask0", 31),
                    ("-mask1", 32), ("-mask2", 33), ("-mask3", 34), ("-prefix", 4)]
            } else {
                &[("", 0)]
            };
            for &(suffix, part) in parts {
                let name = format!("{claim}-{width}-{direction}{suffix}");
                let callee = if split { "wire-ws-header-part-claim" } else { claim };
                let call_extra = if split { format!(" {part}") } else { extra_arg.clone() };
                source.push_str(&format!(
                    "  {name} :: WsParserState -> I64 -> U32 -> U32 -> Bool -> U8 -> U32 -> U64{extra_type} ->{{MVar}} Bool\n  {name} ps base off cap fin opcode key plen{extra_arg} =\n    if ({guard}) then {callee} ps base off cap fin opcode {mask} key plen{call_extra} else True\n"
                ));
                names.push(name);
            }
        }
    }
    (source, names)
}

// Arbitrary watched bytes make these pointwise whole-content claims, not a
// fixed-size payload enumeration. A prover must thread heap epochs through both
// calls, including the recursive SIMD/bulk/wide paths, before accepting them.
fn mask_trace_src() -> &'static str { crate::common::cinch_corpus::source("net_formal_proofs_wire", "mask_trace") }

#[test]
fn wire_actual_full_masking_trace_checks_without_assuming_heap_purity() {
    check_project("wire-full-mask-trace-types",
        &format!("{MASK}{MASK_TRACE}", MASK_TRACE = mask_trace_src()))
        .expect("actual Bytes, DMA, phase and bulk dispatch trace must typecheck");
}

fn mutate(source: &str, from: &str, to: &str) -> String {
    assert_eq!(source.matches(from).count(), 1, "exact live mutation site: {from}");
    source.replacen(from, to, 1)
}

fn native_assertion(tag: &str, source: &str, function: &str)
    -> cinch::Result<cinch::prim_verify::VerificationStatus>
{
    use cinch::prim_verify::translate_val::build_core_assertion_obligation_with_context;
    use cinch::prim_verify::{Policy, VerifierEngine};

    std::thread::scope(|scope| {
        std::thread::Builder::new().stack_size(64 * 1024 * 1024)
            .spawn_scoped(scope, || {
                let program = check_actual_source(source)?;
                let context = program.context();
                let obligation = build_core_assertion_obligation_with_context(
                    &context, &format!("{}.{function}", source_module(source)))
                    .unwrap_or_else(|error| panic!("{tag}: checked-state assertion lowering failed:\n{error}"));
                Ok(VerifierEngine::default_engine(Policy::jpl_strict()).verify(&obligation).status)
            }).expect("spawn existing 64 MiB TV harness")
            .join().expect("checked actual wire assertion thread")
    })
}

fn expect_verified(tag: &str, source: &str, function: &str) {
    let status = native_assertion(tag, source, function)
        .unwrap_or_else(|error| panic!("{tag}: actual positive module and attached proofs must check before its native claim:\n{error}"));
    assert!(matches!(status, cinch::prim_verify::VerificationStatus::Verified { .. }),
        "{tag}: actual checked implementation must prove, got {status:?}");
}

fn expect_disproved(tag: &str, source: &str, function: &str) {
    match native_assertion(tag, source, function) {
        Ok(status) => assert!(matches!(&status, cinch::prim_verify::VerificationStatus::Disproved {
            counterexample, ..
        } if counterexample.validated),
            "{tag}: a well-typed implementation mutant needs an evaluator-confirmed semantic counterexample, got {status:?}"),
        Err(error) => {
            let expected: &[&str] = match tag {
                "quic-one-tag" => &["quic-varint-roundtrip1b"],
                "quic-two-tag" => &["quic-varint-roundtrip2b"],
                "quic-eight-tag" => &["quic-varint-roundtrip8b"],
                "quic-tag" => &["quic-varint-roundtrip4b"],
                "ws-fin" => &["ws-header-bytes-roundtrip"],
                _ => panic!("{tag}: actual mutant failed before its native obligation, not an expected attached-proof refusal:\n{error}"),
            };
            assert_attached_source_disproof(tag, source, &error, expected);
        }
    }
}

#[test]
fn wire_tiny_actual_quic_trace_proves_before_symbolic_widths() {
    let smoke = crate::common::cinch_corpus::source("net_formal_proofs_wire", "wire_tiny_actual_quic_trace_proves_before_symbolic_widths");
    let source = format!("{QUIC}{QUIC_TRACE}{smoke}", QUIC_TRACE = quic_trace_src());
    check_project("wire-quic-selected-source", &source)
        .expect("selected source frontend must check the actual complete QUIC module and its original proofs");
    expect_verified("wire-quic-smoke", &source,
        "wire-quic-smoke");
}

#[test]
fn wire_actual_quic_all_widths_and_ws_all_headers_prove() {
    let quic = format!("{QUIC}{QUIC_TRACE}", QUIC_TRACE = quic_trace_src());
    for function in ["wire-quic-raw-claim", "wire-quic-fixed2b-claim",
        "wire-quic-fixed4b-claim", "wire-quic-fixed8b-claim"]
    {
        expect_verified(function, &quic, function);
    }
    let (partition, names) = ws_partition("wire-ws-header-claim", None);
    let ws = format!("{WS}{WS_TRACE}{partition}", WS_TRACE = ws_trace_src());
    for name in names {
        expect_verified(&name, &ws, &name);
    }
}

#[test]
fn wire_actual_decoder_bounds_and_truncated_headers_are_rejected() {
    let quic = format!("{QUIC}{QUIC_TRACE}", QUIC_TRACE = quic_trace_src());
    expect_verified("wire-quic-empty", &quic, "wire-quic-empty-claim");
    expect_verified("wire-quic-truncated", &quic, "wire-quic-truncated-claim");
    let (partition, names) = ws_partition("wire-ws-truncated-claim", Some("cut"));
    let ws = format!("{WS}{WS_TRACE}{partition}", WS_TRACE = ws_trace_src());
    for name in names {
        expect_verified(&name, &ws, &name);
    }
}

#[test]
fn wire_actual_codec_writes_preserve_arbitrary_bytes_outside_the_header() {
    expect_verified("wire-quic-footprint",
        &format!("{QUIC}{QUIC_TRACE}", QUIC_TRACE = quic_trace_src()),
        "wire-quic-footprint-claim");
    let (partition, names) = ws_partition("wire-ws-footprint-claim", Some("watch"));
    let ws = format!("{WS}{WS_TRACE}{partition}", WS_TRACE = ws_trace_src());
    for name in names {
        expect_verified(&name, &ws, &name);
    }
}

#[test]
fn wire_actual_codec_proofs_reject_well_typed_body_mutants() {
    let quic = QUIC;
    let ws = WS;
    let (header_cases, _) = ws_partition("wire-ws-header-claim", None);
    let (truncated_cases, _) = ws_partition("wire-ws-truncated-claim", Some("cut"));
    let ws_trace = format!("{WS_TRACE}{header_cases}{truncated_cases}", WS_TRACE = ws_trace_src());
    // Prove each original before its first mutant, even when this test is run
    // alone. A parse/type/lowering error is never accepted as a counterexample.
    let cases = [
        ("quic-invalid-result", &quic, "varint-decoded-err _ = VarintDecoded 0 0 0 0 0", "varint-decoded-err _ = VarintDecoded 0 0 1 0 0", quic_trace_src(), "wire-quic-empty-claim"),
        ("quic-truncation-bound", &quic, "if lt-u32 rem 4 then varint-decoded-err ()", "if lt-u32 rem 3 then varint-decoded-err ()", quic_trace_src(), "wire-quic-truncated-claim"),
        ("ws-truncation-status", &ws, "if lt-u32 avail 2 then header-err ws-parse-need-more 0", "if lt-u32 avail 2 then header-err ws-parse-err-protocol 0", ws_trace.as_str(), "wire-ws-truncated-claim-short-unmasked"),
        ("quic-one-tag", &quic, "quic-varint-pack1b v = wrapping-u64-to-u8 v", "quic-varint-pack1b v = bit-or-u8 0x40 (wrapping-u64-to-u8 v)", quic_trace_src(), "wire-quic-raw-claim"),
        ("quic-two-tag", &quic, "quic-varint-pack2b-b0 v = bit-or-u8 0x40", "quic-varint-pack2b-b0 v = bit-or-u8 0x80", quic_trace_src(), "wire-quic-fixed2b-claim"),
        ("quic-eight-tag", &quic, "quic-varint-pack8b v = swap-bytes-u64 (bit-or-u64 0xc000000000000000 v)", "quic-varint-pack8b v = swap-bytes-u64 (bit-or-u64 0x8000000000000000 v)", quic_trace_src(), "wire-quic-fixed8b-claim"),
        ("quic-capacity", &quic, "if lt-u32 rem 8 then 0", "if lt-u32 rem 7 then 0", quic_trace_src(), "wire-quic-raw-claim"),
        ("quic-tag", &quic, "0x80000000", "0x40000000", quic_trace_src(), "wire-quic-raw-claim"),
        ("quic-2b-offset", &quic, "let _1 = raw-store-u8 (wrapping-add-i64 p 1) (quic-varint-pack2b-b1 v) in\n      2", "let _1 = raw-store-u8 p (quic-varint-pack2b-b1 v) in\n      2", quic_trace_src(), "wire-quic-fixed2b-claim"),
        ("quic-8b-endian", &quic, "quic-varint-pack8b v = swap-bytes-u64 (bit-or-u64 0xc000000000000000 v)", "quic-varint-pack8b v = bit-or-u64 0xc000000000000000 v", quic_trace_src(), "wire-quic-fixed8b-claim"),
        ("quic-load-offset", &quic, "(quic-varint-unpack4b (raw-load-u32 p))", "(quic-varint-unpack4b (raw-load-u32 (wrapping-add-i64 p 1)))", quic_trace_src(), "wire-quic-fixed4b-claim"),
        ("ws-fin", &ws, "(bit-and-u8 fin 1) 7", "(bit-and-u8 fin 1) 6", ws_trace.as_str(), "wire-ws-header-claim-short-unmasked"),
        ("ws-extended-marker", &ws, "(ws-pack-b1 mask-u8 126)", "(ws-pack-b1 mask-u8 127)", ws_trace.as_str(), "wire-ws-header-claim-extended16-unmasked"),
        ("ws-16b-endian", &ws, "(wrapping-shr-u64 payload-len 8)", "(wrapping-shr-u64 payload-len 0)", ws_trace.as_str(), "wire-ws-header-claim-extended16-unmasked"),
        ("ws-64b-offset", &ws, "raw-store-u64 (wrapping-add-i64 dst 2) (swap-bytes-u64 payload-len)", "raw-store-u64 (wrapping-add-i64 dst 3) (swap-bytes-u64 payload-len)", ws_trace.as_str(), "wire-ws-header-claim-extended64-unmasked"),
        ("ws-header-size", &ws, "if masked then wrapping-add-u32 base 4 else base", "if masked then wrapping-add-u32 base 3 else base", ws_trace.as_str(), "wire-ws-header-claim-short-masked"),
        ("ws-mask-store", &ws, "(u32-to-i64 after-len)) mask-key", "(u32-to-i64 (wrapping-add-u32 after-len 1))) mask-key", ws_trace.as_str(), "wire-ws-header-claim-short-masked"),
        ("ws-mask-load", &ws, "(wrapping-add-u32 off 10))) else 0", "(wrapping-add-u32 off 9))) else 0", ws_trace.as_str(), "wire-ws-header-claim-extended64-masked-mask0"),
    ];
    let mut baselines = std::collections::HashSet::new();
    for (tag, implementation, from, to, trace, function) in cases {
        if baselines.insert(function) {
            expect_verified(&format!("{tag}-baseline"),
                &format!("{implementation}{trace}"), function);
        }
        let mutated = mutate(implementation, from, to);
        expect_disproved(tag, &format!("{mutated}{trace}"), function);
    }
}

#[test]
fn wire_live_mask_phase_proof_rejects_typed_rotation_mutation() {
    let proofs = super::implementation_declaration(WS, "ws-mask-key-phase");
    let body = format!("{MASK}\n{proofs}");
    check_project("wire-live-mask-phase", &body)
        .expect("live masking phase law must prove");
    check_project("wire-mask-rotation-types", &mutate(MASK,
        "rotate-right-u32 mask shift", "rotate-left-u32 mask shift"))
        .expect("rotation mutation must retain its actual type");
    let mutant = mutate(&body, "rotate-right-u32 mask shift", "rotate-left-u32 mask shift");
    let error = check_project("wire-mask-phase-disproved", &mutant)
        .expect_err("the wrong live phase direction must invalidate its proof");
    assert!(error.contains("disproved") || error.contains("counterexample"),
        "expected semantic proof rejection, not syntax/type rejection:\n{error}");
}

#[test]
fn wire_actual_mask_block_and_small_dma_traces_reject_body_tampering() {
    let block = crate::common::cinch_corpus::source("net_formal_proofs_wire", "wire_actual_mask_block_and_small_dma_traces_reject_body_tampering");
    expect_verified("wire-mask-live-block", &format!("{MASK}\n{block}"), "wire-mask-block-claim");

    let implementation = MASK;
    for len in [1, 4, 16, 128] {
        let smoke = crate::common::cinch_corpus::fill(&crate::common::cinch_corpus::source("net_formal_proofs_wire", "wire_actual_mask_block_and_small_dma_traces_reject_body_tampering_2"), &[("_n_len", &(len).to_string())]);
        expect_verified(&format!("wire-mask-{len}"),
            &format!("{implementation}{MASK_TRACE}{smoke}", MASK_TRACE = mask_trace_src()), "wire-mask-smoke");
    }
    let cases = [
        ("wire-mask-live-dma-rotation", "rotate-right-u32 mask shift",
            "rotate-left-u32 mask shift", 4),
        ("wire-mask-live-dma-key", "let w = bit-xor-u32 (raw-load-u32 addr) mask in",
            "let w = bit-xor-u32 (raw-load-u32 addr) 0 in", 4),
        ("wire-mask-live-bulk-offset", "raw-store-u128 (wrapping-add-i64 addr 48) v3",
            "raw-store-u128 (wrapping-add-i64 addr 49) v3", 128),
    ];
    for (tag, from, to, len) in cases {
        let smoke = crate::common::cinch_corpus::fill(&crate::common::cinch_corpus::source("net_formal_proofs_wire", "wire_actual_mask_block_and_small_dma_traces_reject_body_tampering_3"), &[("_n_len", &(len).to_string())]);
        let mutant = mutate(&implementation, from, to);
        expect_disproved(tag, &format!("{mutant}{MASK_TRACE}{smoke}", MASK_TRACE = mask_trace_src()),
            "wire-mask-smoke");
    }
}

#[test]
fn wire_actual_full_bytes_masking_restores_arbitrary_contents_for_all_lengths() {
    let source = format!("{MASK}{MASK_TRACE}", MASK_TRACE = mask_trace_src());
    expect_verified("wire-mask-full-bytes", &source, "wire-mask-bytes-claim");
}

#[test]
fn wire_actual_full_dma_masking_restores_arbitrary_contents_for_all_lengths() {
    let source = format!("{MASK}{MASK_TRACE}", MASK_TRACE = mask_trace_src());
    expect_verified("wire-mask-full-dma", &source, "wire-mask-dma-claim");
}

#[test]
fn wire_actual_binding_observer_uses_checked_identities_and_refuses_memory() {
    use cinch::core::{GlobalId, LocalId};
    use cinch::prim_verify::translate_val::{build_core_binding_obligation_with_context, CoreBindingObservation};
    use cinch::prim_verify::{Policy, VerificationStatus, VerifierEngine};
    use cinch::types::{ITerm, PTerm};
    on_proof_thread(|| {
        let body = crate::common::cinch_corpus::source("net_formal_proofs_wire", "wire_actual_binding_observer_uses_checked_identities_and_refuses_memory");
        let source = format!("{QUIC}{body}");
        let checked = check_actual_source(&source).expect("actual canonical module and appended observer controls");
        let context = checked.context();
        let owner = GlobalId("Net.Quic.Varint.wire-binding-roundtrip".into());
        let local = |owner: &GlobalId, name: &str| {
            let mut ids: Vec<_> = context.original_bindings(owner).expect("actual checker inventory")
                .filter(|binding| binding.name() == name).map(|binding| binding.original()).collect();
            ids.sort_unstable_by_key(|identity| identity.0);
            ids.dedup();
            assert_eq!(ids.len(), 1, "control selector must name a unique actual source binding");
            ids[0]
        };
        let request = CoreBindingObservation { owner: owner.clone(), first: local(&owner, "incremented"),
            last: local(&owner, "restored"), goal: PTerm::Eq(
                Box::new(ITerm::LocalValue(local(&owner, "restored"))),
                Box::new(ITerm::LocalValue(local(&owner, "input")))) };
        let obligation = build_core_binding_obligation_with_context(&context, &request)
            .expect("actual pure let region must lower");
        let status = VerifierEngine::default_engine(Policy::jpl_strict()).verify(&obligation).status;
        assert!(matches!(status, VerificationStatus::Verified { .. }), "{status:?}");
        let forged = CoreBindingObservation { first: LocalId(usize::MAX), ..request.clone() };
        assert!(build_core_binding_obligation_with_context(&context, &forged).is_err(),
            "an invented identity cannot select or authorize a body");

        let mutant = source.replacen("wrapping-sub-u32 incremented 1", "wrapping-add-u32 incremented 1", 1);
        let mutant_checked = check_actual_source(&mutant).expect("actual body mutant remains well typed");
        let mutant_context = mutant_checked.context();
        let original = |name: &str| {
            let mut ids: Vec<_> = mutant_context.original_bindings(&owner).expect("mutant's actual checker inventory")
                .filter(|binding| binding.name() == name).map(|binding| binding.original()).collect();
            ids.sort_unstable_by_key(|identity| identity.0);
            ids.dedup();
            assert_eq!(ids.len(), 1);
            ids[0]
        };
        let mutant_request = CoreBindingObservation { owner: owner.clone(),
            first: original("incremented"), last: original("restored"),
            goal: PTerm::Eq(Box::new(ITerm::LocalValue(original("restored"))),
                Box::new(ITerm::LocalValue(original("input")))) };
        let mutant_obligation = build_core_binding_obligation_with_context(&mutant_context, &mutant_request)
            .expect("same evaluator must lower the actual typed mutant");
        let status = VerifierEngine::default_engine(Policy::jpl_strict()).verify(&mutant_obligation).status;
        assert!(matches!(status, VerificationStatus::Disproved { counterexample, .. } if counterexample.validated),
            "actual body mutation requires an independently replayed counterexample");

        let observing = GlobalId("Net.Quic.Varint.wire-binding-observing".into());
        let observed = local(&observing, "observed");
        let request = CoreBindingObservation { owner: observing, first: observed, last: observed,
            goal: PTerm::Eq(Box::new(ITerm::LocalValue(observed)), Box::new(ITerm::LocalValue(observed))) };
        assert!(build_core_binding_obligation_with_context(&context, &request).is_err(),
            "even a reflexive goal cannot authorize an arbitrary memory observation without prefix authority");
    });
}
