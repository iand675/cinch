//! Execute the shipped native Cinch client/Streams paths against the native
//! wire-protocol mock. Rust only assembles sources and invokes the test binary.
mod common;

fn run_native(entry: &str, source: &str) {
    let name = format!("{entry}.cinch");
    let dir = common::kafka_broker::project(&format!("kafka_native_{entry}"), &[(&name, source)])
        .expect("assemble canonical manifest sources and digest-bound explicit Mock");
    let result = common::run_executable(&dir, &format!("{entry}.cinch"));
    common::cleanup(&dir);
    assert_eq!(result.unwrap_or_else(|e| panic!("native Kafka {entry} compilation failed:\n{e}")), 0);
}

#[test]
fn native_kafka_client_recovery_and_streams_checkpoints() {
    run_native("TestClient", include_str!("../../packages/kafka-client/tests/test-client.cinch"));
}

#[test]
fn native_kafka_multi_broker_routing_and_recovery() {
    run_native("TestRouting", include_str!("../../packages/kafka-client/tests/test-routing.cinch"));
}
