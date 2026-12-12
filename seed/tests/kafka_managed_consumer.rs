//! Real default Group/Consumer/Runtime paths over TCP to one native Mock.
//! Rust observes only process barriers, opaque transport, and socket lifetime.
mod common;

use common::kafka_broker::{self, BoundedClient, GatePhase, NativeBroker};
use std::path::{Path, PathBuf};
use std::process::Output;
use std::time::Duration;

const PROCESS_DEADLINE: Duration = Duration::from_secs(15);
const BARRIER_DEADLINE: Duration = Duration::from_secs(5);

struct Project(PathBuf);
impl Drop for Project {
    fn drop(&mut self) { common::cleanup(&self.0); }
}

fn passed(output: Output, scenario: &str) {
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "native managed scenario {scenario} failed: {}\n{stdout}", output.status);
    assert!(stdout.lines().any(|line| line == format!("PASS {scenario}")),
        "native managed scenario {scenario} omitted completion receipt:\n{stdout}");
    println!("managed scenario {scenario} passed");
}

fn client(broker: &NativeBroker, executable: &Path, scenario: &str) -> BoundedClient {
    let mut command = broker.command(executable);
    command.arg(scenario);
    BoundedClient::spawn(command).expect("spawn actual native managed client")
}

fn stalled_service(broker: &NativeBroker, executable: &Path, scenario: &str, partial: usize) {
    let (before, closed, api) = match scenario {
        "stall-close" => ("STALL", "SERVICE CLOSED", 12),
        "cancel-stall" => ("CANCEL STALL", "CANCEL CLOSED", 12),
        "deadline-fg" => ("DEADLINE FG", "DEADLINE CLOSED", 18),
        "deadline-worker" => ("DEADLINE WORKER", "DEADLINE CLOSED", 12),
        _ => panic!("unknown stalled service scenario {scenario}"),
    };
    let mut process = client(broker, executable, scenario);
    process.expect_line(before, BARRIER_DEADLINE).expect("native subscription/admission barrier");
    let gate = broker.stall_nth(api, 1, partial);
    // Heartbeat cleanup/cancellation cases first wait for the actual blocked
    // worker exchange. Deadline cases trigger their first measured request.
    if scenario.starts_with("deadline-") {
        process.send(&[1]).expect("release measured request barrier");
    }
    let receipt = gate.wait(BARRIER_DEADLINE).expect("actual Mock reply reached stall gate");
    assert_eq!(receipt.api_key, api);
    assert_eq!(receipt.prefix_bytes, partial);
    if !scenario.starts_with("deadline-") {
        process.send(&[1]).expect("return body or cancel owning scope after actual stalled heartbeat");
    }
    process.expect_line(closed, BARRIER_DEADLINE).expect("native service teardown completed while reply remained withheld");
    // The process is STILL ALIVE at an explicit second input barrier. A leaked
    // worker socket cannot be hidden by operating-system process-exit cleanup.
    receipt.wait_peer_closed(BARRIER_DEADLINE).expect("actual stalled socket closed before client process exit");
    gate.release();
    process.send(&[1]).expect("release post-cleanup assertions");
    passed(process.wait(PROCESS_DEADLINE).expect("bounded actual managed process"), scenario);
    broker.wait_connections_closed(BARRIER_DEADLINE).expect("all native client connections closed");
}

fn worker_ready_identity(broker: &NativeBroker, executable: &Path) {
    let mut process = client(broker, executable, "ready-mismatch");
    process.expect_line("PREPARED", BARRIER_DEADLINE).expect("actual initial cluster preparation");
    // Capture the foreground validation response from cluster A. While its
    // opaque bytes are withheld, a separate native control client resets the
    // actual broker to cluster B. Only worker readiness now sees B.
    let gate = broker.stall_nth(3, 1, 0);
    process.send(&[1]).expect("begin public service admission");
    let _receipt = gate.wait(BARRIER_DEADLINE).expect("actual foreground Metadata validation response");
    passed(broker.run(executable, &["reset-only"], PROCESS_DEADLINE).expect("native cluster B reset"), "reset-only");
    gate.release();
    passed(process.wait(PROCESS_DEADLINE).expect("bounded readiness mismatch process"), "ready-mismatch");
    broker.wait_connections_closed(BARRIER_DEADLINE).expect("failed admission leaves no worker connection");
}

fn owner_identity_pin(broker: &NativeBroker, executable: &Path) {
    let mut process = client(broker, executable, "restart-pin");
    process.expect_line("PIN MOVE", BARRIER_DEADLINE).expect("actual advertisement moved before handler success");
    let gate = broker.stall_nth(13, 1, 0);
    // The finite old Leave budget may expire while the control process starts.
    // Hold the next real metadata request BEFORE broker dispatch, so reprepare
    // cannot sample cluster A again before the native authority becomes B.
    let refresh = broker.stall_request_nth(3, 1);
    process.send(&[1]).expect("allow commit then real unknown-host fetch");
    let _receipt = gate.wait(BARRIER_DEADLINE).expect("actual old-membership LeaveGroup processed before reprepare");
    passed(broker.run(executable, &["reset-only"], PROCESS_DEADLINE).expect("native different-cluster reset"), "reset-only");
    gate.release();
    let receipt = refresh.wait(BARRIER_DEADLINE).expect("actual outer-owner metadata request before broker dispatch");
    assert_eq!(receipt.phase, GatePhase::Request);
    refresh.release();
    passed(process.wait(PROCESS_DEADLINE).expect("bounded default-owner identity pin process"), "restart-pin");
    broker.wait_connections_closed(BARRIER_DEADLINE).expect("reprepare identity refusal cleaned up every connection");
}

fn heartbeat_during_handler(broker: &NativeBroker, executable: &Path) {
    let mut process = client(broker, executable, "handler-blocked");
    process.expect_line("HANDLER BLOCKED", BARRIER_DEADLINE).expect("real default-runner handler entered and blocked before success");
    let first = broker.stall_nth(12, 1, 0);
    let _first_receipt = first.wait(BARRIER_DEADLINE).expect("native worker Heartbeat while default handler is blocked");
    // Independent native OffsetFetch succeeds while another socket's actual
    // Mock reply is stalled. No fetched-but-unhandled position is committed.
    passed(broker.run(executable, &["observe-handler"], PROCESS_DEADLINE).expect("concurrent native OffsetFetch observer"), "observe-handler");
    let second = broker.stall_nth(12, 1, 0);
    first.release();
    let _second_receipt = second.wait(BARRIER_DEADLINE).expect("worker completed first heartbeat and sent another while handler remained blocked");
    passed(broker.run(executable, &["observe-handler"], PROCESS_DEADLINE).expect("second actual uncommitted-prefix observer"), "observe-handler");
    second.release();
    process.send(&[1]).expect("allow actual handler success after independent heartbeats");
    passed(process.wait(PROCESS_DEADLINE).expect("bounded blocked-handler process"), "handler-blocked");
    broker.wait_connections_closed(BARRIER_DEADLINE).expect("blocked handler and observer socket cleanup");
}

fn unacknowledged_async_drain(broker: &NativeBroker, executable: &Path, scenario: &str) {
    let gate = broker.stall_request_nth(8, 1);
    let mut command = broker.command(executable);
    command.arg(scenario);
    let mut client = BoundedClient::spawn(command).expect("spawn async drain client");
    client.expect_line("ASYNC QUEUED", BARRIER_DEADLINE).expect("real record queued");
    let receipt = gate.wait(BARRIER_DEADLINE).expect("actual OffsetCommit request before Mock");
    assert_eq!(receipt.phase, GatePhase::Request);
    client.send(b"Q").expect("inspect real broker state while old commit is unprocessed");
    client.expect_line("COMMIT UNPROCESSED", BARRIER_DEADLINE)
        .expect("real OffsetFetch found no commit, then newer record was acknowledged");
    client.send(b"D").expect("finish owner while old commit remains unprocessed");
    client.expect_line("DRAIN CLOSED", BARRIER_DEADLINE).expect("owner committed pending ack and left");
    receipt.wait_peer_closed(BARRIER_DEADLINE).expect("worker socket closed before process exit");
    gate.release();
    client.send(b"D").expect("release completed client");
    passed(client.wait(PROCESS_DEADLINE).expect("bounded async drain exit"), scenario);
    broker.wait_connections_closed(BARRIER_DEADLINE).expect("async drain socket cleanup");
}

#[test]
fn native_managed_consumer_acceptance() {
    const SCENARIOS: &[&str] = &[
        "manual", "subscription", "rejoin", "lost", "cooperative", "explicit",
        "sync", "async", "manual-auto", "manual-no-auto", "restart-skip", "configured-skip", "batch",
        "batch-success", "raise", "stop", "resolution", "suspended-resolution", "extra",
        "explicit-leave", "async-close-drain", "async-early-drain", "ready-mismatch",
        "restart-pin", "handler-blocked", "stall-close", "cancel-stall", "deadline-fg", "deadline-worker",
    ];
    let selected = match std::env::var("CINCH_KAFKA_MANAGED_SCENARIOS") {
        Ok(names) => Some(names),
        Err(std::env::VarError::NotPresent) => None,
        Err(error) => panic!("read managed scenario selection: {error}"),
    };
    if let Some(names) = &selected {
        for name in names.split(',') {
            assert!(SCENARIOS.contains(&name), "unknown managed scenario {name:?}");
        }
    }
    let project = Project(kafka_broker::project("kafka_managed_native", &[
        ("TestManaged.cinch", include_str!("../../packages/kafka-client/tests/test-managed.cinch")),
    ]).expect("assemble manifest sources plus actual native broker/control/client"));
    let broker_executable = kafka_broker::build(&project.0, "mock-broker.cinch", "mock-broker")
        .expect("selected frontend builds actual native Mock broker");
    let executable = kafka_broker::build(&project.0, "TestManaged.cinch", "managed-client")
        .expect("selected frontend builds production managed consumer acceptance entry");
    let mut broker = NativeBroker::spawn(&broker_executable).expect("bind retained ephemeral localhost listener and spawn native authority");
    for &scenario in SCENARIOS {
        if !selected.as_deref().map_or(true, |names| names.split(',').any(|name| name == scenario)) {
            continue;
        }
        match scenario {
            "explicit-leave" => {
                // A redundant final Leave stalls after the real broker handles
                // it, exceeding the shared cleanup budget and failing its owner.
                let duplicate_leave = broker.stall_nth(13, 2, 0);
                passed(broker.run(&executable, &[scenario], PROCESS_DEADLINE)
                    .expect("bounded explicit managed Leave"), scenario);
                broker.wait_connections_closed(BARRIER_DEADLINE)
                    .expect("explicit Leave socket cleanup");
                drop(duplicate_leave);
            }
            "async-close-drain" | "async-early-drain" =>
                unacknowledged_async_drain(&broker, &executable, scenario),
            "ready-mismatch" => worker_ready_identity(&broker, &executable),
            "restart-pin" => owner_identity_pin(&broker, &executable),
            "handler-blocked" => heartbeat_during_handler(&broker, &executable),
            "stall-close" | "cancel-stall" | "deadline-fg" | "deadline-worker" => {
                // Whole-reply and partial-header stalls reach distinct real
                // blocked reads through the same default managed-service path.
                for partial in [0, 2] {
                    stalled_service(&broker, &executable, scenario, partial);
                }
            }
            _ => {
                passed(broker.run(&executable, &[scenario], PROCESS_DEADLINE)
                    .unwrap_or_else(|error| panic!("bounded managed scenario {scenario}: {error}")), scenario);
                broker.wait_connections_closed(BARRIER_DEADLINE)
                    .unwrap_or_else(|error| panic!("managed scenario {scenario} socket cleanup: {error}"));
            }
        }
    }
    broker.shutdown().expect("bounded native broker process/thread teardown");
}
