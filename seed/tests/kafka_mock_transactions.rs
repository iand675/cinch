//! Exercise transaction isolation through native encoded Kafka wire requests.
//! Rust assembles the package sources; all broker behavior runs in Cinch.
mod common;

#[test]
fn native_kafka_mock_transaction_wire_semantics() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut sources = Vec::<(String, String)>::new();
    for package in ["kafka-protocol", "kafka-client"] {
        let dir = root.join("packages").join(package);
        let manifest: serde_json::Value = cinch::manifest::parse_manifest_json(
            &std::fs::read_to_string(dir.join("package.toml")).unwrap(),
        )
        .unwrap();
        for module in manifest["modules"].as_array().unwrap() {
            let name = module["name"].as_str().unwrap();
            if name == "Kafka.Client.Spec" {
                continue;
            }
            sources.push((
                format!("{name}.cinch"),
                std::fs::read_to_string(dir.join(module["path"].as_str().unwrap())).unwrap(),
            ));
        }
    }
    sources.push((
        "TestMockTransactions.cinch".into(),
        include_str!("../../packages/kafka-client/tests/test-mock-transactions.cinch").into(),
    ));
    let borrowed: Vec<_> = sources
        .iter()
        .map(|(name, text)| (name.as_str(), text.as_str()))
        .collect();
    let dir = common::project("kafka_mock_transaction_wire", &borrowed);
    let result = common::run_executable(&dir, "TestMockTransactions.cinch");
    common::cleanup(&dir);
    assert_eq!(
        result.unwrap_or_else(|e| panic!("native Kafka mock compilation failed:\n{e}")),
        0,
    );
}
