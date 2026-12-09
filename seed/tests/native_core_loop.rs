#[path = "common/numeric_provider.rs"]
mod numeric_provider;

use std::collections::BTreeMap;
use std::path::PathBuf;

use cinch::core::TargetProfile;
use cinch::prim_verify::translate_val::{build_core_assertion_obligation_with_context,
    build_core_loop_prefix_obligations_with_context};
use cinch::prim_verify::{Policy, VerificationStatus, VerifierEngine};
use cinch::source_carriers::CheckedSourceProgram;

const CONTROL_MODULE: &str = "module NativeLoopControl where\n  import Data.Bool\n  import Data.Bytes\n  import Prim.Machine\n  import Data.Nat\n  import Prim.Atomic\n";
const LOOP: &str = r#"
  induction-control :: I64 -> U32 -> U32 ->{MVar} Unit
  induction-control pointer left secret =
    if eq-u32 left 0 then () else
      let old = raw-load-u8 pointer in
      let _ = raw-store-u8 pointer (bit-xor-u8 old (wrapping-u32-to-u8 secret)) in
      induction-control (wrapping-add-i64 pointer 1) (wrapping-sub-u32 left 1) (rotate-right-u32 secret 8)
"#;

fn proof_thread(run: impl FnOnce() + Send) {
    std::thread::scope(|scope| {
        std::thread::Builder::new().stack_size(64 * 1024 * 1024)
            .spawn_scoped(scope, run).unwrap().join().unwrap();
    });
}

fn checked_with_edits(extra: &str, overrides: &[(&str, String)]) -> cinch::Result<CheckedSourceProgram> {
    let prelude = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("prelude");
    let path = prelude.join("NativeLoopControl.cinch");
    let mut edits = BTreeMap::from([(path.display().to_string(), format!("{CONTROL_MODULE}\n{extra}"))]);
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
    let declarations = r#"
module NativeLoopControl where
  foreign import ccall "cinch.prim.eqU32" eq-u32 :: U32 -> U32 -> Bool
  foreign import ccall "cinch.prim.wrappingAddI64" wrapping-add-i64 :: I64 -> I64 -> I64
  foreign import ccall "cinch.prim.wrappingSubU32" wrapping-sub-u32 :: U32 -> U32 -> U32
  foreign import ccall "cinch.prim.rotateRightU32" rotate-right-u32 :: U32 -> U32 -> U32
  foreign import ccall "cinch.prim.wrappingU32ToU8" wrapping-u32-to-u8 :: U32 -> U8
  foreign import ccall "cinch.prim.bitXorU8" bit-xor-u8 :: U8 -> U8 -> U8
  prim raw-load-u8 :: I64 ->{MVar} U8 where
    unsafe llvm {
      %address = inttoptr i64 %0 to ptr
      %byte = load i8, ptr %address, align 1
      ret i8 %byte
    }
  prim raw-store-u8 :: I64 -> U8 ->{MVar} Unit where
    unsafe llvm {
      %address = inttoptr i64 %0 to ptr
      store i8 %1, ptr %address, align 1
      ret void
    }
"#;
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
        let source = checked_tiny_raw_loop(LOOP);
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
            assert_eq!(LOOP.matches(from).count(), 1);
            let source = checked_tiny_raw_loop(&LOOP.replacen(from, to, 1));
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
        let source = checked(r#"
  natural-clamp-all :: Bytes -> Nat -> Nat -> Bool
  natural-clamp-all bytes off count =
    let bound = bytes-len bytes in
    let start = if off < bound then off else bound in
    let finish = start + count in
    let end = if finish < bound then finish else bound in
    start <= bound && end <= bound

  natural-huge-literal :: Bool
  natural-huge-literal = (18446744073709551616 + 1) > (0 :: Nat)
"#);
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
        let source = checked(r#"
  natural-unsupported-order :: Nat -> Nat -> Bool
  natural-unsupported-order a b = if a < b then True else True
"#);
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
        const COPY: &str = r#"
  allocation-copy-control :: Bytes -> Unit
  allocation-copy-control src =
    let out = bytes-new (bytes-len src + 1) in
    let copied = bytes-copy-range out src 0 0 (bytes-len src) in
    let terminated = bytes-set out (bytes-len src) 0 in
    ()
"#;
        checked(COPY);
        let short = COPY.replace("bytes-new (bytes-len src + 1)", "bytes-new 0");
        let error = checked_with_edits(&short, &[]).err().expect("a too-short actual allocation cannot satisfy the copy bound");
        assert!(error.message.contains("needs `Dec` evidence"), "{error:?}");
        let nat = include_str!("../prelude/data/nat.cinch");
        let arithmetic = "(+) x y = nat-add x y";
        assert_eq!(nat.matches(arithmetic).count(), 1);
        let false_arithmetic = nat.replacen(arithmetic, "(+) x y = 0", 1);
        let error = checked_with_edits(COPY, &[("Data/Nat.cinch", false_arithmetic)])
            .err().expect("a selected false arithmetic body is not a mathematical equation");
        assert!(error.message.contains("arithmetic") || error.message.contains("needs `Dec` evidence"), "{error:?}");
        let error = checked_with_edits(r#"
  foreign import ccall "loop_control_mutate" control-mutate :: Bytes ->{MVar} Unit
  control-keep :: (saved :: I64) -> Unit -> refined (out == saved) I64
  control-keep saved ignored = saved
  control-stale :: (left :: Bytes) -> (right :: Bytes) ->{MVar} refined (out == bytes-compare left right) I64
  control-stale left right =
    control-keep (bytes-compare left right) (control-mutate left)
"#, &[]).err().expect("a saved argument must not acquire its observer's post-mutation reading");
        assert!(error.message.contains("needs `Dec` evidence") || error.message.contains("stale evidence"), "{error:?}");
    });
}

#[test]
fn actual_beyond_word_counterexample_has_a_real_mathematical_witness() {
    proof_thread(|| {
        let source = checked(r#"
  natural-big-false :: Nat -> Bool
  natural-big-false value =
    if value > (18446744073709551615 :: Nat) then value == 0 else True
"#);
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
        const JOIN: &str = r#"
  join-byte-read :: Bool -> Bytes -> U64
  join-byte-read choose bytes =
    let selected = if choose && 0 < bytes-len bytes then u8-to-u64 (bytes-get-u8 bytes 0) else 0 in
    selected
"#;
        checked(JOIN);
        let out_of_range = JOIN.replace("else 0 in", "else 256 in");
        let error = checked_with_edits(&out_of_range, &[]).err()
            .expect("projecting a private equality must preserve the actual 0..255 range");
        assert!(error.message.contains("255"), "{error:?}");
        let error = checked_with_edits(r#"
  join-byte-no-escape :: using (0 < bytes-len bytes) => Bool -> (bytes :: Bytes) -> refined (out == u8-to-u64 (bytes-get-u8 bytes 0)) U64
  join-byte-no-escape choose bytes =
    let selected = if choose then u8-to-u64 (bytes-get-u8 bytes 0) else 0 in
    selected
"#, &[]).err().expect("the false branch cannot inherit the true branch's saved byte equation");
        assert!(error.message.contains("needs `Dec` evidence"), "{error:?}");
    });
}

#[test]
fn actual_checked_result_uses_saved_postcondition_and_parent_natural_domain() {
    proof_thread(|| {
        const RESULT: &str = r#"
  keep-natural-result :: (value :: Nat) -> refined (out == value) Nat
  keep-natural-result value = value
  forward-natural-result :: (start :: Nat) -> (advance :: Nat) -> refined (start <= out) Nat
  forward-natural-result start advance =
    let shifted = start + advance in
    keep-natural-result shifted
"#;
        checked(RESULT);
        let false_result = RESULT.replace("refined (start <= out) Nat", "refined (start + advance + 1 <= out) Nat");
        let error = checked_with_edits(&false_result, &[]).err()
            .expect("saving an actual result must not strengthen its checked postcondition");
        assert!(error.message.contains("needs `Dec` evidence") || error.message.contains("disproved"), "{error:?}");
    });
}

#[test]
fn actual_immutable_result_retains_only_its_checked_reading_identity() {
    proof_thread(|| {
        const READING: &str = r#"
  immutable-range-reading :: Bool -> Nat -> (bound :: Nat) -> refined (out <= bound) Nat
  immutable-range-reading choose value bound =
    if choose && value < bound then value else bound
  immutable-reading-result :: (choose :: Bool) -> (value :: Nat) -> (bound :: Nat) -> refined (out == immutable-range-reading choose value bound) Nat
  immutable-reading-result choose value bound =
    let selected = immutable-range-reading choose value bound in
    selected
"#;
        checked(READING);
        let stronger = READING.replace(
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
        let source = checked(r#"
  import Engine.Simd.Mask
  owned-prefix-roundtrip :: U8 -> U8 -> U64 -> U64 -> U32 -> U32 -> Nat -> Bool
  owned-prefix-roundtrip first second off count key phase watch =
    let bytes = bytes-new 2 in
    let _ = bytes-set-u8 bytes 0 first in
    let _ = bytes-set-u8 bytes 1 second in
    let before = if watch < 2 then bytes-get-u8 bytes watch else 0 in
    let _ = ws-mask-bytes-in-place-at-phase bytes off count key phase in
    let _ = ws-mask-bytes-in-place-at-phase bytes off count key phase in
    let after = if watch < 2 then bytes-get-u8 bytes watch else 0 in
    eq-u8 before after
"#);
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
        let source = checked_tiny_raw_loop(r#"
  foreign import ccall "cinch.runtime.bytesLen" control-len :: Bytes -> InRange 0 9223372036854775807 Nat
  foreign import ccall "cinch.runtime.bytesLenI64" control-len-i64 :: (bytes :: Bytes) -> refined (0 <= r && r == control-len bytes) I64
  foreign import ccall "cinch.runtime.bytesNew" control-new :: (n :: Nat) -> refined (control-len out == n) Bytes
  foreign import ccall "cinch.runtime.bytesGetU8At" control-get :: using (0 <= index, index < control-len-i64 bytes) => (bytes :: Bytes) -> (index :: I64) -> U8
  foreign import ccall "cinch.runtime.bytesSetU8At" control-set :: using (0 <= index, index < control-len-i64 bytes) => (bytes :: Bytes) -> (index :: I64) -> U8 -> Unit
  foreign import ccall "cinch.prim.leI64" control-le :: I64 -> I64 -> Bool
  foreign import ccall "cinch.prim.ltI64" control-lt :: I64 -> I64 -> Bool
  foreign import ccall "cinch.prim.eqU8" control-eq :: U8 -> U8 -> Bool
  induction-owned :: using (end == control-len bytes) => (bytes :: Bytes) -> I64 -> (end :: Nat) -> U32 -> Unit
  induction-owned bytes index end key =
    if control-le 0 index then
      if control-lt index (control-len-i64 bytes) then
        let byte = bit-xor-u8 (control-get bytes index) (wrapping-u32-to-u8 key) in
        let _ = control-set bytes index byte in
        induction-owned bytes (wrapping-add-i64 index 1) end (rotate-right-u32 key 8)
      else ()
    else ()
  owned-control-root :: U32 -> Bool
  owned-control-root key =
    let bytes = control-new 2 in
    let _ = induction-owned bytes 0 2 key in
    let _ = induction-owned bytes 0 2 key in
    control-eq (control-get bytes 0) 0
"#);
        let source = with_native_runtime(source, "native-loop-tiny-scoped-runtime");
        let goal = build_core_assertion_obligation_with_context(&source.context(),
            "NativeLoopControl.owned-control-root").expect("real tiny checked owned caller");
        let status = VerifierEngine::default_engine(Policy::jpl_strict()).verify(&goal).status;
        assert!(matches!(status, VerificationStatus::Verified { .. }), "{status:?}");
    });
}
