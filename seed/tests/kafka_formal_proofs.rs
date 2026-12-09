//! Formal verification integration tests for the Kafka client & stdlib compression:
//! 1. Uncapped exhaustive temporal model checking (`CINCH_MODEL_FAIL_ON_CAPPED=1`) of
//!    `Kafka.Client.Spec` across all 4 `machine` models, 15 safety/stability/liveness
//!    contracts, and 4 checked stuttering refinements (`refines ... with measure`):
//!      - `KafkaTxnMachine` refines `AbstractAtomicTxn` (KIP-98/447 EOS + epoch fencing)
//!      - `KafkaRebalanceMachine` refines `AbstractPartitionOwnership` (cooperative sticky sharding, zero split-brain)
//!      - `KafkaIdempotentRecoveryMachine` refines `AbstractExactlyOnceQueue`
//!        under an explicit EXTERNAL broker deduplication contract.
//!      - `KafkaStreamsRecoveryMachine` uses the shipped checkpoint transitions;
//!        persistent storage and atomic remote commits are EXTERNAL assumptions.
//! 2. Machine-checked `by bv_decide` LRAT `KernelCert` proofs attached directly to
//!    `Kafka.Client.RetryClassifier` (`compute-backoff-ms-bounded`, `compute-backoff-ms-monotone`)
//!    and `Kafka.Client.Murmur2` (`to-positive-nonneg-and-idempotent`).
//! 3. Negative tamper-sensitivity tests verifying that:
//!      - Removing the shift-overflow guard from `compute-backoff-ms` is disproved by `bv_decide`.
//!      - Removing the revocation guard from `KafkaRebalanceMachine` is caught as a split-brain
//!        counterexample trace by the model checker.
//!      - Tampering with `snappy-mask-crc32c` is disproved by `bv_decide`.
//!
//! Routed through `common::drive_with_profile` / `common::source_frontend` for full Stage 3 parity.
mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::Mode;
use common::source_frontend::check_sources;

#[test]
fn kafka_client_spec_four_machines_refinements_uncapped_zero_violations() {
    std::env::set_var("CINCH_MODEL_FAIL_ON_CAPPED", "1");
    let dir = common::project(
        "kafka_client_spec_models",
        &[
            (
                "Kafka.Client.Kernel.cinch",
                include_str!("../../packages/kafka-client/Kafka/Client/Kernel.cinch"),
            ),
            (
                "Kafka.Client.Spec.cinch",
                include_str!("../../packages/kafka-client/Kafka/Client/Spec.cinch"),
            ),
            (
                "Main.cinch",
                r#"module Main where
  import Data.Int
  import Kafka.Client.Kernel
  import Kafka.Client.Spec
  main :: Int
  main = 0
"#,
            ),
        ],
    );
    let res = common::drive_with_profile(
        Mode::Check,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        None,
        &TargetProfile::native(),
    );
    if let Err(e) = res {
        common::cleanup(&dir);
        panic!("Kafka.Client.Spec formal verification failed:\n{e}");
    }
    let manifest = std::fs::read_to_string(dir.join("build/Main.manifest.json"))
        .unwrap_or_else(|e| panic!("missing build/Main.manifest.json: {e}"));
    common::cleanup(&dir);

    for needle in [
        "\"contract\":\"ktxnSafety\"",
        "\"contract\":\"ktxnTerminalAbsorbing\"",
        "\"contract\":\"ktxnDeadlockFree\"",
        "\"contract\":\"ktxnEventuallyResolves\"",
        "\"contract\":\"rebalZeroSplitBrain\"",
        "\"contract\":\"rebalDeadlockFree\"",
        "\"contract\":\"rebalConverges\"",
        "\"contract\":\"ipExactlyOnceSafety\"",
        "\"contract\":\"ipClosedAbsorbing\"",
        "\"contract\":\"ipDeadlockFree\"",
        "\"contract\":\"ipInFlightResolves\"",
        "\"contract\":\"stRecoverySafety\"",
        "\"contract\":\"stClosedAbsorbing\"",
        "\"contract\":\"stDeadlockFree\"",
        "\"contract\":\"stEventuallyRestores\"",
        "0 violations",
    ] {
        assert!(
            manifest.contains(needle),
            "expected verified contract {needle} in manifest:\n{manifest}"
        );
    }
    assert!(
        !manifest.contains("\"capped\":true"),
        "all 4 Kafka machines must be exhaustively verified uncapped:\n{manifest}"
    );
}

#[test]
fn kafka_client_bv_decide_backoff_and_murmur2_proofs_verify() {
    let dir = common::project(
        "kafka_client_bv_proofs",
        &[
            (
                "Text.Murmur.cinch",
                include_str!("../prelude/text/murmur.cinch"),
            ),
            (
                "Kafka.Errors.cinch",
                include_str!("../../packages/kafka-client/Kafka/Errors.cinch"),
            ),
            (
                "Kafka.Client.Murmur2.cinch",
                include_str!("../../packages/kafka-client/Kafka/Client/Murmur2.cinch"),
            ),
            (
                "Kafka.Client.RetryClassifier.cinch",
                include_str!("../../packages/kafka-client/Kafka/Client/RetryClassifier.cinch"),
            ),
            (
                "Main.cinch",
                r#"module Main where
  import Data.Int
  import Data.Machine
  import Data.Nat
  import Kafka.Client.Murmur2
  import Kafka.Client.RetryClassifier
  main :: Int
  main =
    let b = compute-backoff-ms 100 1000 10 in
    let bn = compute-backoff-nat 100 1000 10 in
    let p = to-positive (-12345 :: I32) in
    let pol = classify-policy-code 0 1 1 1 0 5 in
    if eq-i64 b 1000 && bn == 1000 && ge-i32 p 0 && eq-u8 pol 0 then 0 else 1
"#,
            ),
        ],
    );
    assert_eq!(common::run(&dir, "Main.cinch"), 0);
    common::cleanup(&dir);
}

#[test]
fn formal_proofs_are_mutation_sensitive_and_catch_real_bugs() {
    // 1. Buggy exponential backoff without shift-overflow guard wraps `0x0001_0000_0000_0000 << 16` to 0!
    let buggy_backoff = r#"module Main where
  import Data.Bool
  import Data.Int
  import Data.Machine

  buggy-backoff-ms :: I64 -> I64 -> I32 -> I64
  buggy-backoff-ms base-ms max-ms attempt =
    let shift = (
      if lt-i32 attempt 0 then (0 :: U32)
      else if gt-i32 attempt 16 then 16
      else wrapping-i32-to-u32 attempt
    ) in
    let raw = wrapping-shl-i64 base-ms shift in
    if gt-i64 raw max-ms || lt-i64 raw 0 then max-ms else raw

  proof buggy-backoff-bounded ::
    (base-ms :: I64) -> (max-ms :: I64) -> (attempt :: I32) ->
    (h1 :: Eq (ge-i64 base-ms 0) True) ->
    (h2 :: Eq (le-i64 base-ms max-ms) True) ->
    Eq (ge-i64 (buggy-backoff-ms base-ms max-ms attempt) base-ms) True
  proof buggy-backoff-bounded base-ms max-ms attempt h1 h2 = by bv_decide

  main :: Int
  main = 0
"#;
    assert!(
        check_sources(buggy_backoff, "buggy-backoff.cinch").is_err(),
        "bv_decide must disprove shift-wrapping exponential backoff"
    );

    // 2. Buggy cooperative rebalance: c1 grabs p1 without waiting for c0 to revoke -> split-brain!
    let buggy_rebal = r#"module Main where
  import Data.Bool
  import Data.Int
  import Data.Nat
  import Data.Option

  record BadRebal where
    c0-owns-p1 :: Bool
    c1-owns-p1 :: Bool

  c1-grab-unsafe :: BadRebal -> Option BadRebal
  c1-grab-unsafe s =
    if not s.c1-owns-p1 then Some (BadRebal { c0-owns-p1 = s.c0-owns-p1, c1-owns-p1 = True })
    else None

  machine BadRebalMachine where
    state = BadRebal
    init = BadRebal { c0-owns-p1 = True, c1-owns-p1 = False }
    actions = [c1-grab-unsafe]

  contract safety noSplitBrain for BadRebalMachine where
    always = (\s -> not (s.c0-owns-p1 && s.c1-owns-p1))

  main :: Int
  main = 0
"#;
    assert!(
        check_sources(buggy_rebal, "buggy-rebal.cinch").is_err(),
        "temporal model checker must catch split-brain partition ownership"
    );

    // 3. Buggy Snappy CRC-32C unmask (wrong rotation count 14 instead of 15) must be disproved by bv_decide!
    let buggy_snappy = r#"module Main where
  import Data.Int
  import Data.Machine

  mask-crc :: U32 -> U32
  mask-crc c = wrapping-add-u32 (rotate-right-u32 c 15) 0xa282ead8

  bad-unmask-crc :: U32 -> U32
  bad-unmask-crc m = rotate-left-u32 (wrapping-sub-u32 m 0xa282ead8) 14

  proof bad-bijection ::
    (c :: U32) ->
    Eq (bad-unmask-crc (mask-crc c)) c
  proof bad-bijection c = by bv_decide

  main :: Int
  main = 0
"#;
    assert!(
        check_sources(buggy_snappy, "buggy-snappy.cinch").is_err(),
        "bv_decide must disprove corrupted Snappy CRC-32C unmask"
    );

    // 4. Tampering with the real `Kafka.Client.Kernel.txn-kernel-step` (dropping the `part-added == 1`
    // guard before `txn-evt-produce`) MUST be disproved by `bv_decide` AND caught by `KafkaTxnMachine`!
    let tampered_kernel = include_str!("../../packages/kafka-client/Kafka/Client/Kernel.cinch")
        .replace(
            "if eq-u8 part-added 1 then kernel-pack txn-phase-in-txn 1\n        else kernel-pack txn-phase-in-txn 0",
            "kernel-pack txn-phase-in-txn 1",
        );
    assert_ne!(
        tampered_kernel,
        include_str!("../../packages/kafka-client/Kafka/Client/Kernel.cinch"),
        "tamper replacement must match Kafka.Client.Kernel"
    );
    let tamper_dir = common::project(
        "kafka_kernel_tamper",
        &[
            ("Kafka.Client.Kernel.cinch", &tampered_kernel),
            (
                "Kafka.Client.Spec.cinch",
                include_str!("../../packages/kafka-client/Kafka/Client/Spec.cinch"),
            ),
            (
                "Main.cinch",
                "module Main where\n  import Data.Int\n  import Kafka.Client.Spec\n  main :: Int\n  main = 0\n",
            ),
        ],
    );
    let tamper_res = common::drive_with_profile(
        Mode::Check,
        StageMode::Refresh,
        &tamper_dir,
        "Main.cinch",
        None,
        &TargetProfile::native(),
    );
    common::cleanup(&tamper_dir);
    assert!(
        tamper_res.is_err(),
        "tampered Kafka.Client.Kernel must be rejected at compile time"
    );
}

#[test]
fn streams_checkpoint_model_checks_the_shipped_counter_update() {
    let kernel = include_str!("../../packages/kafka-client/Kafka/Client/Kernel.cinch");
    let tampered = kernel.replace(
        "changelog-end = if finished then s.processed-src else s.changelog-end,",
        "changelog-end = s.changelog-end,",
    );
    assert_ne!(kernel, tampered, "mutation must hit the shipped checkpoint update");
    let dir = common::project(
        "kafka_streams_checkpoint_tamper",
        &[
            ("Kafka.Client.Kernel.cinch", &tampered),
            ("Kafka.Client.Spec.cinch", include_str!("../../packages/kafka-client/Kafka/Client/Spec.cinch")),
            ("Main.cinch", "module Main where\n  import Data.Int\n  import Kafka.Client.Spec\n  main :: Int\n  main = 0\n"),
        ],
    );
    let result = common::drive_with_profile(
        Mode::Check, StageMode::Refresh, &dir, "Main.cinch", None, &TargetProfile::native(),
    );
    common::cleanup(&dir);
    let error = result.expect_err("omitting the runtime checkpoint update must violate recovery safety");
    assert!(error.contains("stRecoverySafety"), "expected the attached recovery contract to fail:\n{error}");
}
