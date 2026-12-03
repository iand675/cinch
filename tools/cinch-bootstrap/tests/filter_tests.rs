//! Filtered stage runs must preserve libtest selection and reject empty evidence.
use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

use cinch_bootstrap::stage_targets::run_in_slot;
use cinch_bootstrap::sys::TempDir;

fn filtered_run(summary: &str) -> (cinch_bootstrap::stage_targets::TargetRow, String) {
    let temp = TempDir::new("stage-filter-").unwrap();
    let root = temp.path();
    fs::create_dir_all(root.join("seed")).unwrap();
    let bin = root.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let cargo = bin.join("cargo");
    fs::write(&cargo, format!("#!/bin/sh\nprintf 'arg:%s\\n' \"$@\"\nprintf '%s\\n' '{summary}'\n")).unwrap();
    fs::set_permissions(&cargo, fs::Permissions::from_mode(0o755)).unwrap();
    let mut env = BTreeMap::new();
    env.insert("PATH".into(), bin.to_string_lossy().into_owned());
    env.insert("CINCH_STAGE_TEST_FILTER".into(), "selected_case".into());
    let out = root.join("evidence");
    let row = run_in_slot("fixture", &env, &out, &root.join("target"), root).unwrap();
    (row, fs::read_to_string(out.join("fixture.log")).unwrap())
}

#[test]
fn forwards_filter_and_preserves_counts() {
    let (row, log) = filtered_run("test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 2 filtered out;");
    assert_eq!(row.exit, 0);
    assert_eq!(row.passed, 1);
    assert!(log.contains("arg:selected_case\n"));
    assert!(log.contains("arg:--include-ignored\n"));
}

#[test]
fn unmatched_filter_is_not_passing_evidence() {
    let (row, _) = filtered_run("test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 3 filtered out;");
    assert_ne!(row.exit, 0);
    assert_eq!(row.failed, ["test filter selected no tests"]);
}

#[test]
fn cli_rejects_empty_filter() {
    let result = Command::new(env!("CARGO_BIN_EXE_cinch-stage-targets"))
        .args(["--filter", ""])
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("--filter must not be empty"));
}

#[test]
fn mutation_mode_forwards_selected_interfaces_and_runtime() {
    use cinch_bootstrap::stage_targets::compile_client_with_runner;
    let temporary = TempDir::new("stage-mutation-").unwrap();
    let objects = temporary.path().join("objects.json");
    fs::write(&objects, r#"{"metadata":"/selected/base.cpk"}"#).unwrap();
    let args = ["mutate", "Main.cinch", "--list"]
        .map(str::to_string);
    let mut commands = Vec::new();
    let exit = compile_client_with_runner(
        "/selected/stage3/cinch",
        objects.to_str().unwrap(),
        "/selected/runtime.a",
        &args,
        false,
        |command, _environment| {
            commands.push(command.to_vec());
            Ok(7)
        },
    ).unwrap();
    assert_eq!(exit, 7);
    assert_eq!(commands, [vec![
        "/selected/stage3/cinch", "--interfaces", "/selected/base.cpk",
        "--objects", objects.to_str().unwrap(),
        "mutate", "Main.cinch", "--list", "--runtime", "/selected/runtime.a",
    ]]);
}

#[test]
fn failed_repository_inspection_does_not_admit_an_unknown_tree() {
    let temporary = TempDir::new("stage-invalid-tree-").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_cinch-stage-targets"))
        .arg("--tree").arg(temporary.path())
        .arg("--out").arg(temporary.path().join("evidence"))
        .arg("fixture")
        .output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("cannot inspect working tree"));
    assert!(!temporary.path().join("evidence").exists());
}
