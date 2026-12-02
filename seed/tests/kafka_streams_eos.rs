//! Native production EOS v2, exhaustive shipped-controller model and real guard
//! tampering. All compilation follows the selected source frontend via common.
mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::Mode;
use serde_json::Value;

const KERNEL: &str = include_str!("../../packages/kafka-client/Kafka/Streams/Kernel.cinch");
const SPEC: &str = include_str!("../../packages/kafka-client/Kafka/Streams/Spec.cinch");
const MODEL_MAIN: &str = "module Main where\n  import Data.Int\n  import Kafka.Streams.Spec\n  main :: Int\n  main = 0\n";

const STALLED_MAIN: &str = "module TestEosStalled where\n  import Data.Core\n  import Data.Int\n  import Data.Result\n  import Data.Option\n  import Data.String\n  import TestStreamsEos\n\n  main :: forall (r :: Region). Unit ->{Async r, IO r, Mut r, Cancel r, MVar, Diverge} Int\n  main _ = with (io = newIO ()) in\n    case test-owned-default-mode False () of\n      Err why -> let _ = ioWrite (string-to-bytes (string-concat why \"\\n\")) in 1\n      Ok _ ->\n        let _ = ioWrite (string-to-bytes \"[eos-stalled-close-complete]\\n\") in\n        case ioRead 1 of None -> 1; Some _ -> 0\n";

#[test]
fn native_eos_source_checks_real_deadline_views_and_default_owner() {
    let dir = common::kafka_broker::project("kafka_eos_sourcecheck", &[
        ("TestStreamsEos.cinch", include_str!("../../packages/kafka-client/tests/TestStreamsEos.cinch")),
        ("TestEosStalled.cinch", STALLED_MAIN),
    ]).unwrap();
    let result = common::drive_with_profile(Mode::Check, StageMode::Refresh, &dir,
        "TestEosStalled.cinch", None, &TargetProfile::native());
    common::cleanup(&dir);
    result.unwrap_or_else(|e| panic!("real EOS source check failed:\n{e}"));
}

#[test]
fn native_eos_runtime_checks_prepared_service_and_same_state_deadline_views() {
    let dir = common::kafka_broker::project("kafka_eos_runtime_sourcecheck", &[
        ("Main.cinch", "module Main where\n  import Data.Int\n  import Kafka\n  main :: Int\n  main = 0\n"),
    ]).unwrap();
    let result = common::drive_with_profile(Mode::Check, StageMode::Refresh, &dir,
        "Main.cinch", None, &TargetProfile::native());
    common::cleanup(&dir);
    result.unwrap_or_else(|e| panic!("production EOS runtime source check failed:\n{e}"));
}

#[test]
fn native_eos_cancellation_closes_partial_endtxn_before_client_exit_and_restores_committed_truth() {
    use std::time::Duration;
    let dir = common::kafka_broker::project("kafka_eos_partial_cancel", &[
        ("TestStreamsEos.cinch", include_str!("../../packages/kafka-client/tests/TestStreamsEos.cinch")),
        ("TestEosStalled.cinch", STALLED_MAIN),
    ]).unwrap();
    let result = (|| -> Result<(), String> {
        let server = common::kafka_broker::build(&dir, "MockBroker.cinch", "mock-broker")?;
        let executable = common::kafka_broker::build(&dir, "TestEosStalled.cinch", "stalled-eos")?;
        let mut broker = common::kafka_broker::NativeBroker::spawn(&server).map_err(|e| e.to_string())?;
        let run = (|| -> Result<(), String> {
            // Third real EndTxn has committed in the native Mock. Deliver only
            // one byte of its response header; no Kafka state is edited here.
            let gate = broker.stall_nth(26, 3, 1);
            let mut client = common::kafka_broker::BoundedClient::spawn(broker.command(&executable))
                .map_err(|e| e.to_string())?;
            let receipt = gate.wait(Duration::from_secs(10)).map_err(|e| e.to_string())?;
            receipt.wait_peer_closed(Duration::from_secs(5)).map_err(|e| e.to_string())?;
            client.expect_line("[eos-stalled-close-complete]", Duration::from_secs(10)).map_err(|e| e.to_string())?;
            // The client waits on stdin, proving socket teardown was real while
            // it remained alive, after fresh broker-truth restoration assertions.
            let _ = gate.release();
            client.send(b"x").map_err(|e| e.to_string())?;
            let output = client.wait(Duration::from_secs(5)).map_err(|e| e.to_string())?;
            if !output.status.success() { return Err(format!("partial EndTxn client exited {}: {}", output.status, String::from_utf8_lossy(&output.stdout))); }
            broker.wait_connections_closed(Duration::from_secs(2)).map_err(|e| e.to_string())?;
            Ok(())
        })();
        let stopped = broker.shutdown().map_err(|e| e.to_string());
        run.and(stopped)
    })();
    common::cleanup(&dir);
    result.unwrap_or_else(|e| panic!("real EOS partial-frame cancellation failed:\n{e}"));
}

#[test]
fn native_eos_connected_sources_commit_and_restore_all_source_partitions() {
    let dir = common::kafka_broker::project("kafka_eos_connected", &[
        ("TestStreamsEos.cinch", include_str!("../../packages/kafka-client/tests/TestStreamsEos.cinch")),
        ("Connected.cinch", "module Connected where\n  import Data.Core\n  import Data.Int\n  import Data.Result\n  import Data.String\n  import TestStreamsEos\n  main :: forall (r :: Region). Unit ->{Async r, IO r, Mut r, Cancel r, MVar, Diverge} Int\n  main _ = with (io = newIO ()) in\n    case test-connected-source-tasks () of\n      Err why -> let _ = ioWrite (string-to-bytes why) in 1\n      Ok _ -> 0\n"),
    ]).unwrap();
    let result = (|| -> Result<(), String> {
        let server = common::kafka_broker::build(&dir, "MockBroker.cinch", "mock-broker")?;
        let executable = common::kafka_broker::build(&dir, "Connected.cinch", "connected-eos")?;
        let mut broker = common::kafka_broker::NativeBroker::spawn(&server).map_err(|e| e.to_string())?;
        let run = broker.run(&executable, &[], std::time::Duration::from_secs(10))
            .map_err(|e| format!("connected-source native deadline: {e}"))
            .and_then(|output| if output.status.success() { Ok(()) } else {
                Err(format!("connected-source native result {}: {}", output.status, String::from_utf8_lossy(&output.stdout)))
            });
        let stopped = broker.shutdown().map_err(|e| e.to_string());
        run.and(stopped)
    })();
    common::cleanup(&dir);
    result.unwrap_or_else(|e| panic!("connected-source transactional regression failed:\n{e}"));
}

#[test]
fn native_eos_background_heartbeat_drives_commit_before_actual_rejoin() {
    use std::time::{Duration, Instant};
    let dir = common::kafka_broker::project("kafka_eos_background", &[
        ("TestStreamsEos.cinch", include_str!("../../packages/kafka-client/tests/TestStreamsEos.cinch")),
        ("Background.cinch", "module Background where\n  import Data.Core\n  import Data.Int\n  import Data.Result\n  import Data.String\n  import TestStreamsEos\n  main :: forall (r :: Region). Unit ->{Async r, IO r, Mut r, Cancel r, MVar, Diverge} Int\n  main _ = with (io = newIO ()) in\n    case test-background-rejoin () of\n      Err why -> let _ = ioWrite (string-to-bytes why) in 1\n      Ok _ -> 0\n"),
    ]).unwrap();
    let result = (|| -> Result<(), String> {
        let server = common::kafka_broker::build(&dir, "MockBroker.cinch", "mock-broker")?;
        let executable = common::kafka_broker::build(&dir, "Background.cinch", "background-eos")?;
        let mut broker = common::kafka_broker::NativeBroker::spawn(&server).map_err(|e| e.to_string())?;
        let run = (|| -> Result<(), String> {
            let gate = broker.stall_nth(12, 1, 1);
            let mut client = common::kafka_broker::BoundedClient::spawn(broker.command(&executable))
                .map_err(|e| e.to_string())?;
            client.close_input();
            let deadline = Instant::now() + Duration::from_secs(10);
            let _receipt = gate.wait(Duration::from_secs(5)).map_err(|e| format!("first real heartbeat wire receipt: {e}"))?;
            eprintln!("native EOS observed first real heartbeat response");
            let _ = gate.release();
            for stage in ["joined", "heartbeat", "input", "processed", "injected", "rejoin-event",
                "rejoined", "restored", "fresh-heartbeat", "complete"]
            {
                let expected = format!("[eos-background] {stage}");
                client.expect_line(&expected, deadline.saturating_duration_since(Instant::now()))
                    .map_err(|e| format!("background heartbeat stage {stage:?}: {e}"))?;
                eprintln!("native EOS background completed: {stage}");
            }
            let output = client.wait(deadline.saturating_duration_since(Instant::now()))
                .map_err(|e| format!("background heartbeat final cleanup: {e}"))?;
            if output.status.success() { Ok(()) } else {
                Err(format!("background heartbeat result {}: {}", output.status, String::from_utf8_lossy(&output.stdout)))
            }
        })();
        let stopped = broker.shutdown().map_err(|e| e.to_string());
        run.and(stopped)
    })();
    common::cleanup(&dir);
    result.unwrap_or_else(|e| panic!("actual background heartbeat/rejoin regression failed:\n{e}"));
}


#[test]
fn native_streams_eos_transactions_restore_rebalances_and_unknown_outcomes() {
    let dir = common::kafka_broker::project("kafka_streams_native_eos", &[
        ("TestStreamsEos.cinch", include_str!("../../packages/kafka-client/tests/TestStreamsEos.cinch")),
    ]).unwrap_or_else(|e| panic!("native EOS fixture setup failed:\n{e}"));
    let result = (|| -> Result<(), String> {
        let server = common::kafka_broker::build(&dir, "MockBroker.cinch", "mock-broker")?;
        let executable = common::kafka_broker::build(&dir, "TestStreamsEos.cinch", "streams-eos")?;
        let mut broker = common::kafka_broker::NativeBroker::spawn(&server)
            .map_err(|e| format!("native Mock broker spawn: {e}"))?;
        let run = (|| -> Result<(), String> {
            let mut client = common::kafka_broker::BoundedClient::spawn(broker.command(&executable))
                .map_err(|e| format!("native EOS spawn: {e}"))?;
            client.close_input();
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
            // Observe each real scenario barrier without resetting the process
            // deadline. The final fixed count still requires every case.
            for name in include_str!("../../packages/kafka-client/tests/TestStreamsEos.cinch")
                .lines().filter_map(|line| line.split_once("run-named \"")
                    .and_then(|(_, tail)| tail.split('"').next()))
            {
                if let Err(error) = client.expect_line(&format!("[ok] {name}"),
                    deadline.saturating_duration_since(std::time::Instant::now()))
                {
                    let diagnostic = match client.wait(deadline.saturating_duration_since(std::time::Instant::now())) {
                        Ok(output) => format!("{}:\n{}", output.status, String::from_utf8_lossy(&output.stdout)),
                        Err(error) => error.to_string(),
                    };
                    return Err(format!("native EOS did not finish {name:?}: {error}\n{diagnostic}"));
                }
                eprintln!("native EOS completed: {name}");
            }
            let output = client.wait(deadline.saturating_duration_since(std::time::Instant::now()))
                .map_err(|e| format!("bounded native EOS run: {e}"))?;
            let stdout = String::from_utf8_lossy(&output.stdout);
            if !output.status.success() {
                return Err(format!("native EOS test exited {}:\n{stdout}", output.status));
            }
            let passed = stdout.lines().filter(|line| line.starts_with("[ok] ")).count();
            if passed != 27 { return Err(format!("expected all 27 native EOS scenarios, observed {passed}:\n{stdout}")); }
            Ok(())
        })();
        let stopped = broker.shutdown().map_err(|e| format!("native Mock shutdown: {e}"));
        run.and(stopped)
    })();
    common::cleanup(&dir);
    result.unwrap_or_else(|e| panic!("native Streams EOS behavior failed:\n{e}"));
}

fn has_entry(value: &Value, key: &str, expected: &Value) -> bool {
    match value {
        Value::Object(object) => object.get(key) == Some(expected)
            || object.values().any(|child| has_entry(child, key, expected)),
        Value::Array(array) => array.iter().any(|child| has_entry(child, key, expected)),
        _ => false,
    }
}

fn model_project(label: &str, kernel: &str) -> std::path::PathBuf {
    common::project(label, &[
        ("Kafka.Streams.Kernel.cinch", kernel),
        ("Kafka.Streams.Spec.cinch", SPEC),
        ("Main.cinch", MODEL_MAIN),
    ])
}

#[test]
fn eos_shipped_controller_proof_and_temporal_refinement_are_exhaustive() {
    std::env::set_var("CINCH_MODEL_FAIL_ON_CAPPED", "1");
    let dir = model_project("kafka_streams_eos_model", KERNEL);
    let checked = common::drive_with_profile(
        Mode::Check, StageMode::Refresh, &dir, "Main.cinch", None, &TargetProfile::native(),
    );
    let manifest = checked.as_ref().ok().map(|_| {
        serde_json::from_str::<Value>(
            &std::fs::read_to_string(dir.join("build/Main.manifest.json")).unwrap(),
        ).unwrap()
    });
    common::cleanup(&dir);
    checked.unwrap_or_else(|e| panic!("shipped EOS controller verification failed:\n{e}"));
    let manifest = manifest.unwrap();
    for contract in [
        "streamsEosSafety", "streamsEosTerminalAbsorbing", "streamsEosDeadlockFree",
        "streamsEosEventuallyRestores", "streamsEosTransactionResolves",
    ] {
        assert!(has_entry(&manifest, "contract", &Value::String(contract.into())),
            "missing checked contract {contract}:\n{manifest}");
    }
    assert!(!has_entry(&manifest, "capped", &Value::Bool(true)),
        "EOS model must reach closure rather than a state cap:\n{manifest}");
}

#[test]
fn eos_models_reject_bypassed_commit_and_restore_guards_in_actual_kernel() {
    std::env::set_var("CINCH_MODEL_FAIL_ON_CAPPED", "1");
    for (label, before, after, contract) in [
        (
            "kafka_streams_eos_commit_tamper",
            "eq-u8 event eos-request-commit && eos-commit-allowed s.phase s.ack-mask",
            "eq-u8 event eos-request-commit && eq-u8 s.phase eos-open",
            "streamsEosSafety",
        ),
        (
            "kafka_streams_eos_restore_tamper",
            "eq-u8 event eos-restore-done && eq-u8 s.phase eos-restoring && restored",
            "eq-u8 event eos-restore-done && eq-u8 s.phase eos-restoring",
            "streamsEosSafety",
        ),
        (
            "kafka_streams_eos_closed_escape_tamper",
            "if eq-u8 s.phase eos-closed then None",
            "if False then None",
            "streamsEosTerminalAbsorbing",
        ),
        (
            "kafka_streams_eos_fenced_escape_tamper",
            "else if eq-u8 s.phase eos-fenced then",
            "else if False then",
            "streamsEosTerminalAbsorbing",
        ),
    ] {
        let tampered = KERNEL.replace(before, after);
        assert_ne!(tampered, KERNEL, "mutation must change the shipped guard");
        let dir = model_project(label, &tampered);
        let result = common::drive_with_profile(
            Mode::Check, StageMode::Refresh, &dir, "Main.cinch", None, &TargetProfile::native(),
        );
        common::cleanup(&dir);
        let error = result.expect_err("bypassed shipped EOS guard must violate its attached contract");
        assert!(error.contains(contract),
            "expected an EOS safety counterexample, not an unrelated compile failure:\n{error}");
    }
}

#[test]
fn task_assignment_model_is_exhaustive_and_sensitive_to_actual_claim_projection() {
    std::env::set_var("CINCH_MODEL_FAIL_ON_CAPPED", "1");
    let assigner = include_str!("../../packages/kafka-client/Kafka/Streams/Assignor.cinch");
    let tampered = assigner.replace(
        "(eq-i32 tp.partition partition && member tp.topic shape.sources)",
        "False",
    );
    assert_ne!(assigner, tampered, "mutation must remove actual retained-source claims");
    for (label, source, should_pass) in [
        ("streams_task_assignment", assigner, true),
        ("streams_task_assignment_tamper", tampered.as_str(), false),
    ] {
        let dir = common::kafka_broker::project(label, &[
            ("Kafka.Streams.AssignorSpec.cinch", include_str!("../../packages/kafka-client/Kafka/Streams/AssignorSpec.cinch")),
            ("Main.cinch", "module Main where\n  import Data.Int\n  import Kafka.Streams.AssignorSpec\n  main :: Int\n  main = 0\n"),
        ]).unwrap();
        std::fs::write(dir.join("Kafka.Streams.Assignor.cinch"), source).unwrap();
        let result = common::drive_with_profile(
            Mode::Check, StageMode::Refresh, &dir, "Main.cinch", None, &TargetProfile::native(),
        );
        let manifest = result.as_ref().ok().map(|_| serde_json::from_str::<Value>(
            &std::fs::read_to_string(dir.join("build/Main.manifest.json")).unwrap(),
        ).unwrap());
        common::cleanup(&dir);
        if should_pass {
            result.unwrap_or_else(|e| panic!("actual task assignment model failed:\n{e}"));
            let manifest = manifest.unwrap();
            for contract in ["streamsTaskSafety", "streamsTaskDeadlockFree", "streamsTaskBalances"] {
                assert!(has_entry(&manifest, "contract", &Value::String(contract.into())),
                    "missing checked task assignment contract {contract}:\n{manifest}");
            }
            assert!(!has_entry(&manifest, "capped", &Value::Bool(true)),
                "task assignment must be exhaustively explored:\n{manifest}");
        } else {
            let error = result.expect_err("forgetting real task claims must permit an unsafe transfer");
            assert!(error.contains("streamsTaskSafety"),
                "expected an actual task safety counterexample:\n{error}");
        }
    }
}

#[test]
fn native_eos_protocol_timeout_fencing_and_unknown_member_responses_are_not_eof() {
    use std::time::{Duration, Instant};
    let source = "module ProtocolFaults where\n  import Data.Core\n  import Data.Int\n  import Data.Result\n  import Data.String\n  import TestStreamsEos\n\n  failed :: forall (r :: Region). using (io :: Io r) => String ->{IO r} Int\n  failed why = let _ = ioWrite (string-to-bytes (string-concat why \"\\n\")) in 1\n\n  main :: forall (r :: Region). Unit ->{Async r, IO r, Mut r, Cancel r, MVar, Diverge} Int\n  main _ = with (io = newIO ()) in\n    case test-unknown-member-rejoin () of\n      Err why -> failed why\n      Ok _ ->\n        let _ = ioWrite (string-to-bytes \"[eos-protocol] unknown-member\\n\") in\n        case test-failure-stage \"eos-protocol-timeout\" 0 0 of\n          Err why -> failed why\n          Ok _ ->\n            let _ = ioWrite (string-to-bytes \"[eos-protocol] timeout7\\n\") in\n            case test-fencing () of\n              Err why -> failed why\n              Ok _ -> let _ = ioWrite (string-to-bytes \"[eos-protocol] fenced90\\n\") in 0\n";
    let dir = common::kafka_broker::project("kafka_eos_protocol_faults", &[
        ("TestStreamsEos.cinch", include_str!("../../packages/kafka-client/tests/TestStreamsEos.cinch")),
        ("ProtocolFaults.cinch", source),
    ]).unwrap();
    let result = (|| -> Result<(), String> {
        let server = common::kafka_broker::build(&dir, "MockBroker.cinch", "mock-broker")?;
        let executable = common::kafka_broker::build(&dir, "ProtocolFaults.cinch", "protocol-eos")?;
        let mut broker = common::kafka_broker::NativeBroker::spawn(&server).map_err(|e| e.to_string())?;
        let run = (|| -> Result<(), String> {
            let mut client = common::kafka_broker::BoundedClient::spawn(broker.command(&executable))
                .map_err(|e| e.to_string())?;
            client.close_input();
            let deadline = Instant::now() + Duration::from_secs(10);
            for stage in ["unknown-member", "timeout7", "fenced90"] {
                if let Err(error) = client.expect_line(&format!("[eos-protocol] {stage}"),
                    deadline.saturating_duration_since(Instant::now())) {
                    let diagnostic = match client.wait(deadline.saturating_duration_since(Instant::now())) {
                        Ok(output) => String::from_utf8_lossy(&output.stdout).into_owned(),
                        Err(error) => error.to_string(),
                    };
                    return Err(format!("protocol stage {stage:?}: {error}\n{diagnostic}"));
                }
                eprintln!("native EOS protocol completed: {stage}");
            }
            let output = client.wait(deadline.saturating_duration_since(Instant::now()))
                .map_err(|e| e.to_string())?;
            if output.status.success() { Ok(()) } else {
                Err(format!("protocol client exited {}: {}", output.status, String::from_utf8_lossy(&output.stdout)))
            }
        })();
        let stopped = broker.shutdown().map_err(|e| e.to_string());
        run.and(stopped)
    })();
    common::cleanup(&dir);
    result.unwrap_or_else(|e| panic!("real protocol response integration failed:\n{e}"));
}
