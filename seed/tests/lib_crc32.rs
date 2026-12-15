//! Prepared CRC-32 checksums and version-one binary checkpoints.
mod common;
use cinch::driver::Mode;

#[test]
fn prepared_crc32_checkpoint_and_stream() {
    let directory = tempfile::tempdir().unwrap();
    for (name, source) in [
        ("Text.Crc32", include_str!("../prelude/text/crc32.cinch")),
        ("Effect.Crc32", include_str!("../prelude/effect/crc32.cinch")),
        ("Effect.Stream", include_str!("../prelude/effect/stream.cinch")),
        ("Text.Binary", include_str!("../prelude/text/binary.cinch")),
        ("Data.Bytes.Word", include_str!("../prelude/data/bytes/word.cinch")),
    ] {
        std::fs::write(directory.path().join(format!("{name}.cinch")), source).unwrap();
    }
    let source = common::cinch_corpus::source("lib_crc32", "prepared_crc32_checkpoint_and_stream");
    std::fs::write(directory.path().join("Main.cinch"), source).unwrap();
    let exe = directory.path().join("consumer");
    let profile = cinch::core::TargetProfile {
        reclaim: true,
        rc_debug: true,
        ..cinch::core::TargetProfile::native()
    };
    common::drive_with_profile(
        Mode::Build,
        cinch::check::StageMode::Refresh,
        directory.path(),
        "Main.cinch",
        Some(exe.clone()),
        &profile,
    )
    .unwrap();
    for debug in ["0", "1"] {
        let output = std::process::Command::new(&exe)
            .env("CINCH_RC_DEBUG", debug)
            .env("CINCH_LEAK_CHECK", "1")
            .output()
            .unwrap();
        let diagnostics = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{diagnostics}");
        assert!(diagnostics.contains("leaked=0"), "{diagnostics}");
    }
}
