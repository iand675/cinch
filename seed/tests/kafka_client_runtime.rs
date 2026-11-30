//! Execute the shipped native Cinch client/Streams paths against the native
//! wire-protocol mock. Rust only assembles sources and invokes the test binary.
mod common;

fn run_native(entry: &str, source: &str) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut sources = Vec::<(String, String)>::new();
    for package in ["kafka-protocol", "kafka-client"] {
        let dir = root.join("packages").join(package);
        let manifest: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(dir.join(".cinchpkg")).unwrap(),
        ).unwrap();
        for module in manifest["modules"].as_array().unwrap() {
            let name = module["name"].as_str().unwrap();
            // Formal checking has its own focused test. The runtime facade
            // intentionally does not import the compile-time Spec module.
            if name == "Kafka.Client.Spec" { continue; }
            sources.push((
                format!("{name}.cinch"),
                std::fs::read_to_string(dir.join(module["path"].as_str().unwrap())).unwrap(),
            ));
        }
    }
    sources.push((format!("{entry}.cinch"), source.into()));
    let borrowed: Vec<_> = sources.iter().map(|(name, text)| (name.as_str(), text.as_str())).collect();
    let dir = common::project(&format!("kafka_native_{entry}"), &borrowed);
    let result = common::run_executable(&dir, &format!("{entry}.cinch"));
    common::cleanup(&dir);
    assert_eq!(result.unwrap_or_else(|e| panic!("native Kafka {entry} compilation failed:\n{e}")), 0);
}

#[test]
fn native_kafka_client_recovery_and_streams_checkpoints() {
    run_native("TestClient", include_str!("../../packages/kafka-client/tests/TestClient.cinch"));
}

#[test]
fn native_kafka_multi_broker_routing_and_recovery() {
    run_native("TestRouting", include_str!("../../packages/kafka-client/tests/TestRouting.cinch"));
}
