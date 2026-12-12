//! Exercise transaction isolation through native encoded Kafka wire requests.
//! Rust assembles the package sources; all broker behavior runs in Cinch.
mod common;

#[test]
fn native_kafka_mock_transaction_wire_semantics() {
    let dir = common::kafka_broker::project("kafka_mock_transaction_wire", &[(
        "TestMockTransactions.cinch",
        include_str!("../../packages/kafka-client/tests/test-mock-transactions.cinch"),
    )])
    .expect("assemble the kafka package sources");
    let result = common::run_executable(&dir, "TestMockTransactions.cinch");
    common::cleanup(&dir);
    assert_eq!(
        result.unwrap_or_else(|e| panic!("native Kafka mock compilation failed:\n{e}")),
        0,
    );
}
