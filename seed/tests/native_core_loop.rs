mod common;

#[path = "common/numeric_provider.rs"]
mod numeric_provider;

use std::collections::BTreeMap;
use std::path::PathBuf;

use cinch::core::TargetProfile;
use cinch::prim_verify::translate_val::{build_core_assertion_obligation_with_context,
    build_core_loop_prefix_obligations_with_context};
use cinch::prim_verify::{Policy, VerificationStatus, VerifierEngine};
use cinch::source_carriers::CheckedSourceProgram;

fn control_module_src() -> &'static str { common::cinch_corpus::source("native_core_loop", "control_module") }
fn loop_src() -> &'static str {
    common::cinch_corpus::source("native_core_loop", "loop")
}

fn proof_thread(run: impl FnOnce() + Send) {
    std::thread::scope(|scope| {
        std::thread::Builder::new().stack_size(64 * 1024 * 1024)
            .spawn_scoped(scope, run).unwrap().join().unwrap();
    });
}

fn checked_with_edits(extra: &str, overrides: &[(&str, String)]) -> cinch::Result<CheckedSourceProgram> {
    let prelude = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("prelude");
    let path = prelude.join("NativeLoopControl.cinch");
    let mut edits = BTreeMap::from([(path.display().to_string(), format!("{CONTROL_MODULE}\n{extra}", CONTROL_MODULE = control_module_src()))]);
    for (relative, text) in overrides { edits.insert(prelude.join(relative).display().to_string(), text.clone()); }
    cinch::driver::check_project_sources_profile_with_source(&path, &edits, &TargetProfile::native())
}

fn checked(extra: &str) -> CheckedSourceProgram {
    checked_with_edits(extra, &[]).expect("actual tiny control module and canonical private dependency closure")
}


// These are complete checked test definitions, not an extracted MASK body.
// The original complete SDK consumers below and in wire.rs remain separate.
fn checked_tiny_raw_loop(body: &str) -> CheckedSourceProgram {
    let family = numeric_provider::family().expect("checked numeric source provider");
    let declarations = common::cinch_corpus::source("native_core_loop", "checked_tiny_raw_loop");
    let source = format!("{declarations}\n{body}");
    let user = cinch::driver::parse_source(&source, "actual-core-loop-control.cinch",
        &family.base, &family.exported_fixities).expect("complete tiny loop source");
    let mut staging = cinch::driver::StagingCx::default();
    staging.fixities = family.fixities;
    staging.fixities.extend(user.fixities);
    cinch::check::check_program_multi_full_with_source(&family.modules, &user.modules,
        &std::collections::HashMap::new(), &staging, &[], &TargetProfile::native())
        .expect("actual tiny loop source must be checked and sealed once").0
}
#[test]
fn actual_core_loop_entry_step_exit_frame_and_progress() {
    proof_thread(|| {
        let source = checked_tiny_raw_loop(loop_src());
        let context = source.context();
        let goals = build_core_loop_prefix_obligations_with_context(&context, "NativeLoopControl.induction-control")
            .expect("borrowed actual loop must produce induction obligations");
        assert!(goals.iter().any(|goal| goal.name.contains("entry-step-exit-memory-rank")));
        let mut engine = VerifierEngine::default_engine(Policy::jpl_strict());
        for goal in &goals {
            let status = engine.verify(goal).status;
            assert!(matches!(status, VerificationStatus::Verified { .. }), "{}: {status:?}", goal.name);
        }
    });
}

#[test]
fn actual_core_loop_rejects_progress_guard_and_body_mutants() {
    proof_thread(|| {
        for (from, to) in [
            ("wrapping-sub-u32 left 1", "wrapping-sub-u32 left 0"),
            ("if eq-u32 left 0", "if eq-u32 left 1"),
            ("bit-xor-u8 old (wrapping-u32-to-u8 secret)", "bit-xor-u8 old 0"),
        ] {
            assert_eq!(loop_src().matches(from).count(), 1);
            let source = checked_tiny_raw_loop(&loop_src().replacen(from, to, 1));
            let context = source.context();
            let goals = build_core_loop_prefix_obligations_with_context(&context, "NativeLoopControl.induction-control")
                .expect("mutant must still lower its actual entry/step/exit, not disappear as unsupported");
            let mut engine = VerifierEngine::default_engine(Policy::jpl_strict());
            assert!(goals.iter().any(|goal| matches!(engine.verify(goal).status,
                VerificationStatus::Disproved { counterexample, .. } if counterexample.validated)),
                "actual mutation {from} -> {to} must have an evaluator-confirmed countermodel");
        }
    });
}

#[test]
fn actual_all_nat_clamp_handles_beyond_word_inputs_and_addition() {
    proof_thread(|| {
        let source = checked(common::cinch_corpus::source("native_core_loop", "actual_all_nat_clamp_handles_beyond_word_inputs_and_addition"));
        let context = source.context();
        for name in ["natural-clamp-all", "natural-huge-literal"] {
            let goal = build_core_assertion_obligation_with_context(&context, &format!("NativeLoopControl.{name}"))
                .expect("actual unbounded Nat input/literal must not be truncated or overflow-faulted");
            let status = VerifierEngine::default_engine(Policy::jpl_strict()).verify(&goal).status;
            assert!(matches!(status, VerificationStatus::Verified { .. }), "{name}: {status:?}");
        }
    });
}

#[test]
fn actual_distinct_big_comparison_fails_closed_without_a_fake_countermodel() {
    proof_thread(|| {
        let source = checked(common::cinch_corpus::source("native_core_loop", "actual_distinct_big_comparison_fails_closed_without_a_fake_countermodel"));
        let context = source.context();
        let error = build_core_assertion_obligation_with_context(&context,
            "NativeLoopControl.natural-unsupported-order")
            .expect_err("distinct unbounded high quotients have no fabricated ordering");
        assert!(error.contains("unsupported reachable unbounded Nat observation"), "{error}");
    });
}

#[test]
fn actual_positional_result_preserves_checked_arithmetic_and_observation_epoch() {
    proof_thread(|| {
        fn copy_src() -> &'static str {
    common::cinch_corpus::source("native_core_loop", "copy")
}
        checked(copy_src());
        let short = copy_src().replace("bytes-new (bytes-len src + 1)", "bytes-new 0");
        let error = checked_with_edits(&short, &[]).err().expect("a too-short actual allocation cannot satisfy the copy bound");
        assert!(error.message.contains("needs `Dec` evidence"), "{error:?}");
        let nat = include_str!("../prelude/data/nat.cinch");
        let arithmetic = "(+) x y = nat-add x y";
        assert_eq!(nat.matches(arithmetic).count(), 1);
        let false_arithmetic = nat.replacen(arithmetic, "(+) x y = 0", 1);
        let error = checked_with_edits(copy_src(), &[("Data/Nat.cinch", false_arithmetic)])
            .err().expect("a selected false arithmetic body is not a mathematical equation");
        assert!(error.message.contains("arithmetic") || error.message.contains("needs `Dec` evidence"), "{error:?}");
        let error = checked_with_edits(common::cinch_corpus::source("native_core_loop", "actual_positional_result_preserves_checked_arithmetic_and_observation_epoch"), &[]).err().expect("a saved argument must not acquire its observer's post-mutation reading");
        assert!(error.message.contains("needs `Dec` evidence") || error.message.contains("stale evidence"), "{error:?}");
    });
}

#[test]
fn actual_beyond_word_counterexample_has_a_real_mathematical_witness() {
    proof_thread(|| {
        let source = checked(common::cinch_corpus::source("native_core_loop", "actual_beyond_word_counterexample_has_a_real_mathematical_witness"));
        let context = source.context();
        let goal = build_core_assertion_obligation_with_context(&context, "NativeLoopControl.natural-big-false")
            .expect("actual arbitrary Nat producer and guarded observations");
        let report = VerifierEngine::default_engine(Policy::jpl_strict()).verify(&goal);
        let VerificationStatus::Disproved { counterexample, .. } = report.status else {
            panic!("actual false claim requires a realized mathematical countermodel: {:?}", report.status);
        };
        assert!(counterexample.validated);
        let maximum = cinch::core::big::Big::from_dec("18446744073709551615").unwrap();
        assert!(counterexample.inputs.iter().any(|(_, value)| cinch::core::big::Big::from_dec(value)
            .is_some_and(|number| number.cmp(&maximum).is_gt())));
    });
}

#[test]
fn actual_numeric_if_join_preserves_ranges_without_escaping_private_equations() {
    proof_thread(|| {
        fn join_src() -> &'static str {
    common::cinch_corpus::source("native_core_loop", "join")
}
        checked(join_src());
        let out_of_range = join_src().replace("else 0 in", "else 256 in");
        let error = checked_with_edits(&out_of_range, &[]).err()
            .expect("projecting a private equality must preserve the actual 0..255 range");
        assert!(error.message.contains("255"), "{error:?}");
        let error = checked_with_edits(common::cinch_corpus::source("native_core_loop", "actual_numeric_if_join_preserves_ranges_without_escaping_private_equations"), &[]).err().expect("the false branch cannot inherit the true branch's saved byte equation");
        assert!(error.message.contains("needs `Dec` evidence"), "{error:?}");
    });
}

#[test]
fn actual_checked_result_uses_saved_postcondition_and_parent_natural_domain() {
    proof_thread(|| {
        fn result_src() -> &'static str {
    common::cinch_corpus::source("native_core_loop", "result")
}
        checked(result_src());
        let false_result = result_src().replace("{ out: Nat | start <= out }", "{ out: Nat | start + advance + 1 <= out }");
        let error = checked_with_edits(&false_result, &[]).err()
            .expect("saving an actual result must not strengthen its checked postcondition");
        assert!(error.message.contains("needs `Dec` evidence") || error.message.contains("disproved"), "{error:?}");
    });
}

#[test]
fn actual_immutable_result_retains_only_its_checked_reading_identity() {
    proof_thread(|| {
        fn reading_src() -> &'static str {
    common::cinch_corpus::source("native_core_loop", "reading")
}
        checked(reading_src());
        let stronger = reading_src().replace(
            "out == immutable-range-reading choose value bound",
            "out == (immutable-range-reading choose value bound) + 1");
        assert!(checked_with_edits(&stronger, &[]).is_err(),
            "an immutable reading identity must not strengthen its mathematical result");
    });
}

fn with_native_runtime(source: CheckedSourceProgram, output_name: &str) -> CheckedSourceProgram {
    let profile = TargetProfile::native();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let output = root.join("build").join(output_name);
    std::fs::create_dir_all(&output).unwrap();
    let inputs = cinch_bootstrap::bootstrap::collect_seed_sources(root).unwrap();
    let prefix = format!("{}/runtime/", cinch_bootstrap::bootstrap::SEED_TREE);
    let runtime = inputs.into_iter().filter(|(name, _)| name.starts_with(&prefix)).collect();
    use cinch_bootstrap::json::Json;
    let metadata = cinch_bootstrap::json::obj([
        ("runtime_abi", Json::Int(cinch::interface::RUNTIME_ABI_VERSION as i128)),
        ("target", Json::Str(profile.triple.clone())),
        ("word_size", Json::Int(profile.word_size as i128)),
        ("endian", Json::Str(profile.endian.clone())),
        ("reclaim", Json::Bool(profile.reclaim)), ("self_describing", Json::Bool(true)),
    ]);
    let authority = cinch_bootstrap::runtime_build::build_native_runtime(root, &runtime,
        &metadata, &output.join("libcinchruntime.a")).unwrap();
    let artifact = cinch::runtime_abi::SelectedRuntimeArtifact::from_authority_for_profile(
        &authority, &profile).unwrap();
    source.with_runtime_artifact(artifact).unwrap()
}

#[test]
fn actual_owned_bytes_call_consumes_same_journal_local_induction() {
    proof_thread(|| {
        let source = checked(common::cinch_corpus::source("native_core_loop", "actual_owned_bytes_call_consumes_same_journal_local_induction"));
        let source = with_native_runtime(source, "native-loop-scoped-runtime");
        let goal = build_core_assertion_obligation_with_context(&source.context(),
            "NativeLoopControl.owned-prefix-roundtrip").expect("actual closed producer and caller journal");
        let status = VerifierEngine::default_engine(Policy::jpl_strict()).verify(&goal).status;
        assert!(matches!(status, VerificationStatus::Verified { .. }), "{status:?}");
    });
}

#[test]
fn actual_tiny_owned_bytes_private_induction() {
    proof_thread(|| {
        let source = checked_tiny_raw_loop(common::cinch_corpus::source("native_core_loop", "actual_tiny_owned_bytes_private_induction"));
        let source = with_native_runtime(source, "native-loop-tiny-scoped-runtime");
        let goal = build_core_assertion_obligation_with_context(&source.context(),
            "NativeLoopControl.owned-control-root").expect("real tiny checked owned caller");
        let status = VerifierEngine::default_engine(Policy::jpl_strict()).verify(&goal).status;
        assert!(matches!(status, VerificationStatus::Verified { .. }), "{status:?}");
    });
}
