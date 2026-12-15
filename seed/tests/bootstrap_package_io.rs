//! Package I/O keeps the failing path and operation in diagnostics, while
//! successful mappings remain readable after the descriptor is closed.
mod common;

#[test]
fn package_io_reports_missing_and_empty_files_and_keeps_mapped_bytes_alive() {
    let source = common::cinch_corpus::source("bootstrap_package_io", "package_io_reports_missing_and_empty_files_and_keeps_mapped_bytes_alive");
    let dir = common::project("package_io_diagnostics", &[
        ("cinch/package.cinch", include_str!("../../compiler/cinch/package.cinch")),
        ("Main.cinch", source),
    ]);
    std::fs::write(dir.join("empty.cpk"), b"").unwrap();
    std::fs::write(dir.join("payload.cpk"), b"abc").unwrap();
    let executable = common::build_executable(&dir, "Main.cinch", "package-io")
        .expect("compile the actual package reader");
    let output = std::process::Command::new(executable).current_dir(&dir).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}\nproject: {}",
               String::from_utf8_lossy(&output.stderr), dir.display());
}
