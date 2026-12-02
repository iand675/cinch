//! Native versions of every former test_bench_base32_sources behavior.
use cinch_base32_bench::{frozen_closure, frozen_closure_with_reader, verify_artifacts, changed_sources, SOURCE};
use cinch_bootstrap::{json::{self, Json}, sha256, sys::TempDir};
use std::{collections::BTreeMap, fs, path::PathBuf};

#[test]
fn selected_root_overrides_and_cycles_are_read_once() {
    let dir = TempDir::new("base32-source-test-").unwrap();
    let root = dir.path().join("prelude"); fs::create_dir(&root).unwrap();
    fs::write(root.join("cinch-base.cinchpkg"), r#"{"modules":[{"name":"Data.Bytes"}]}"#).unwrap();
    let original = b"module A where\n  import B\n  import Data.Bytes\n";
    fs::write(root.join("A.cinch"), original).unwrap();
    fs::write(root.join("B.cinch"), "module B where\n").unwrap();
    let override_path = dir.path().join("B.cinch");
    fs::write(&override_path, "module B where\n  import A\n").unwrap();
    let overrides = BTreeMap::from([("B".to_owned(), override_path.clone())]);
    let mut reads = BTreeMap::<PathBuf,usize>::new();
    let found = frozen_closure_with_reader("module Main where\n  import A\n", &root, &overrides, |path| {
        *reads.entry(path.to_owned()).or_default() += 1; fs::read(path)
    }).unwrap();
    assert_eq!(found.keys().map(String::as_str).collect::<Vec<_>>(), ["A", "B"]);
    assert_eq!(found["B"].path, override_path.canonicalize().unwrap());
    assert_eq!(reads, BTreeMap::from([(root.join("A.cinch"), 1), (override_path, 1)]));
    fs::write(root.join("A.cinch"), "module A where\n").unwrap();
    assert_eq!(found["A"].bytes, original);
    assert_eq!(fs::read(root.join("B.cinch")).unwrap(), b"module B where\n");
    // Production's public entry uses the very same traversal, not a test-only lookup.
    let actual = frozen_closure("module Main where\n  import B\n", &root, &overrides).unwrap();
    assert_eq!(actual["B"].bytes, found["B"].bytes);
    assert_eq!(actual["A"].bytes, b"module A where\n");
    assert_eq!(fs::read_dir(&root).unwrap().count(), 3);
}

#[test]
fn unused_overrides_are_rejected_without_reading_missing_file() {
    let dir = TempDir::new("base32-unused-test-").unwrap();
    fs::write(dir.path().join("cinch-base.cinchpkg"), r#"{"modules":[]}"#).unwrap();
    let overrides = BTreeMap::from([("Unused".to_owned(), dir.path().join("missing.cinch"))]);
    let error = frozen_closure_with_reader("module Main where\n", dir.path(), &overrides, |_| panic!("unused source must not be opened")).unwrap_err();
    assert!(error.contains("Unused"), "{error}");
    // Embedded modules do not count as reachable source-distributed overrides.
    fs::write(dir.path().join("cinch-base.cinchpkg"), r#"{"modules":[{"name":"Unused"}]}"#).unwrap();
    assert!(frozen_closure("import Unused\n", dir.path(), &overrides).unwrap_err().contains("Unused"));
}

fn metadata(snapshots: &std::path::Path) -> Json {
    json::obj([
        ("compiler_sha256", Json::Str("compiler".into())),
        ("compiler_source_sha256", Json::Str("compiler sources".into())),
        ("runtime_source_sha256", Json::Str("runtime".into())),
        ("driver_sha256", Json::Str(sha256::digest(SOURCE.as_bytes()))),
        ("opt_level", Json::Int(2)), ("rc_debug_capability", Json::Bool(true)),
        ("sources", Json::Object(BTreeMap::from([("Effect.Base32".into(), Json::Str(sha256::digest(b"source")))]))),
        ("source_snapshots", Json::Str(snapshots.to_string_lossy().into_owned())),
        ("executable_sha256", Json::Str(sha256::digest(b"bench"))),
        ("reference_executable_sha256", Json::Str(sha256::digest(b"reference"))),
        ("llvm_sha256", Json::Str(sha256::digest(b"ir"))),
        ("assembly_sha256", Json::Str(sha256::digest(b"assembly"))),
    ])
}
#[test]
fn retained_byte_provenance_is_enforced() {
    let dir = TempDir::new("base32-provenance-test-").unwrap();
    let snapshots = dir.path().join("sources"); fs::create_dir(&snapshots).unwrap();
    for (name, bytes) in [("bench", "bench"), ("reference", "reference"), ("bench.ll", "ir"), ("bench.s", "assembly"), ("sources/Effect.Base32.cinch", "source")] { fs::write(dir.path().join(name), bytes).unwrap(); }
    let report = metadata(&snapshots);
    verify_artifacts(dir.path(), &report, false).unwrap(); verify_artifacts(dir.path(), &report, true).unwrap();
    fs::write(snapshots.join("Effect.Base32.cinch"), "changed source").unwrap();
    assert!(verify_artifacts(dir.path(), &report, false).unwrap_err().contains("frozen source changed"));
    fs::write(snapshots.join("Effect.Base32.cinch"), "source").unwrap();
    fs::write(dir.path().join("bench"), "changed executable").unwrap();
    assert!(verify_artifacts(dir.path(), &report, false).unwrap_err().contains("artifact changed: bench"));
}
#[test]
fn comparisons_admit_exactly_declared_changes() {
    let before = metadata(std::path::Path::new("/snapshots")); let mut after = before.clone();
    let allowed = vec!["Effect.Base32".to_owned()];
    assert!(changed_sources(&before, &after, &allowed).is_err());
    after.as_object_mut().unwrap().get_mut("sources").unwrap().as_object_mut().unwrap().insert("Effect.Base32".into(), Json::Str("new bytes".into()));
    assert_eq!(changed_sources(&before, &after, &allowed).unwrap(), allowed);
    after.as_object_mut().unwrap().insert("compiler_sha256".into(), Json::Str("different compiler".into()));
    assert!(changed_sources(&before, &after, &allowed).unwrap_err().contains("compiler_sha256"));
    after = before.clone(); after.as_object_mut().unwrap().get_mut("sources").unwrap().as_object_mut().unwrap().insert("Other".into(), Json::Str("extra".into()));
    assert!(changed_sources(&before, &after, &allowed).unwrap_err().contains("closures differ"));
}

#[test]
fn source_import_admission_keeps_former_regex_behavior() {
    let dir = TempDir::new("base32-import-test-").unwrap();
    fs::write(dir.path().join("cinch-base.cinchpkg"), r#"{"modules":[]}"#).unwrap();
    fs::create_dir(dir.path().join("A")).unwrap();
    fs::write(dir.path().join("A/lower_2.cinch"), "module A.lower_2 where\n").unwrap();
    let found = frozen_closure("-- import Missing\nmodule Main where\n  import\n A.lower_2 as Alias\n", dir.path(), &BTreeMap::new()).unwrap();
    assert_eq!(found.keys().map(String::as_str).collect::<Vec<_>>(), ["A.lower_2"]);
    assert_eq!(found["A.lower_2"].bytes, b"module A.lower_2 where\n");
}
