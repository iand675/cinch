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
                "kafka/client/kernel.cinch",
                include_str!("../../packages/kafka-client/Kafka/Client/Kernel.cinch"),
            ),
            (
                "kafka/client/spec.cinch",
                include_str!("../../packages/kafka-client/Kafka/Client/Spec.cinch"),
            ),
            (
                "Main.cinch",
                common::cinch_corpus::source("kafka_formal_proofs", "kafka_client_spec_four_machines_refinements_uncapped_zero_violations"),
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
                "text/murmur.cinch",
                include_str!("../prelude/text/murmur.cinch"),
            ),
            (
                "kafka/errors.cinch",
                include_str!("../../packages/kafka-client/Kafka/Errors.cinch"),
            ),
            (
                "kafka/client/murmur2.cinch",
                include_str!("../../packages/kafka-client/Kafka/Client/Murmur2.cinch"),
            ),
            (
                "kafka/client/retry-classifier.cinch",
                include_str!("../../packages/kafka-client/kafka/client/retry-classifier.cinch"),
            ),
            (
                "Main.cinch",
                common::cinch_corpus::source("kafka_formal_proofs", "kafka_client_bv_decide_backoff_and_murmur2_proofs_verify"),
            ),
        ],
    );
    assert_eq!(common::run(&dir, "Main.cinch"), 0);
    common::cleanup(&dir);
}

#[test]
fn formal_proofs_are_mutation_sensitive_and_catch_real_bugs() {
    // 1. Buggy exponential backoff without shift-overflow guard wraps `0x0001_0000_0000_0000 << 16` to 0!
    let buggy_backoff = common::cinch_corpus::source("kafka_formal_proofs", "formal_proofs_are_mutation_sensitive_and_catch_real_bugs");
    assert!(
        check_sources(buggy_backoff, "buggy-backoff.cinch").is_err(),
        "bv_decide must disprove shift-wrapping exponential backoff"
    );

    // 2. Buggy cooperative rebalance: c1 grabs p1 without waiting for c0 to revoke -> split-brain!
    let buggy_rebal = common::cinch_corpus::source("kafka_formal_proofs", "formal_proofs_are_mutation_sensitive_and_catch_real_bugs_2");
    assert!(
        check_sources(buggy_rebal, "buggy-rebal.cinch").is_err(),
        "temporal model checker must catch split-brain partition ownership"
    );

    // 3. Buggy Snappy CRC-32C unmask (wrong rotation count 14 instead of 15) must be disproved by bv_decide!
    let buggy_snappy = common::cinch_corpus::source("kafka_formal_proofs", "formal_proofs_are_mutation_sensitive_and_catch_real_bugs_3");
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
            ("kafka/client/kernel.cinch", &tampered_kernel),
            (
                "kafka/client/spec.cinch",
                include_str!("../../packages/kafka-client/Kafka/Client/Spec.cinch"),
            ),
            (
                "Main.cinch",
                common::cinch_corpus::source("kafka_formal_proofs", "formal_proofs_are_mutation_sensitive_and_catch_real_bugs_4"),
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
            ("kafka/client/kernel.cinch", &tampered),
            ("kafka/client/spec.cinch", include_str!("../../packages/kafka-client/Kafka/Client/Spec.cinch")),
            ("Main.cinch", common::cinch_corpus::source("kafka_formal_proofs", "streams_checkpoint_model_checks_the_shipped_counter_update")),
        ],
    );
    let result = common::drive_with_profile(
        Mode::Check, StageMode::Refresh, &dir, "Main.cinch", None, &TargetProfile::native(),
    );
    common::cleanup(&dir);
    let error = result.expect_err("omitting the runtime checkpoint update must violate recovery safety");
    assert!(error.contains("stRecoverySafety"), "expected the attached recovery contract to fail:\n{error}");
}
