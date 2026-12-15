//! Bounds, lifetime and UTF-8 boundary controls for native word/SWAR kernels.
mod common;

use cinch::driver::Mode;

/// Compare bytes against the platform's independently validated UTF-8 parser.
/// Every possible high byte and every alignment around the eight-byte fast path
/// is checked; multibyte sequences cross block boundaries and truncated tails.
#[test]
fn swar_validation_matches_utf8_for_all_byte_values_and_block_boundaries() {
    let mut vectors = Vec::new();
    for prefix in 0..=17 {
        for byte in 0..=255 {
            let mut bytes = vec![b'a'; prefix];
            bytes.push(byte);
            vectors.push(bytes);
        }
        for suffix in ["é", "€", "🦀"] {
            let mut bytes = vec![b'a'; prefix];
            bytes.extend(suffix.as_bytes());
            bytes.extend_from_slice(b"tail");
            for removed in 0..suffix.len() {
                vectors.push(bytes[..prefix + suffix.len() - removed].to_vec());
            }
            vectors.push(bytes);
        }
    }
    // Generate data at runtime rather than thousands of syntax-level test bodies.
    let corpus = vectors
        .iter()
        .map(|b| {
            let payload = b.iter().map(|v| format!("{v:02x}")).collect::<String>();
            format!("{} {}", u8::from(std::str::from_utf8(b).is_ok()), payload)
        })
        .collect::<Vec<_>>()
        .join("\n");
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(
        directory.path().join("text/hex.cinch"),
        include_str!("../prelude/text/hex.cinch"),
    )
    .unwrap();
    std::fs::write(
        directory.path().join("data/bytes/word.cinch"),
        include_str!("../prelude/data/bytes/word.cinch"),
    )
    .unwrap();
    // A line-oriented corpus is a runtime file, not compiler constant folding.
    let corpus_path = directory.path().join("corpus.txt");
    std::fs::write(&corpus_path, corpus).unwrap();
    let quoted = serde_json::to_string(&corpus_path.to_string_lossy()).unwrap();
    std::fs::write(
        directory.path().join("text/scan.cinch"),
        include_str!("../prelude/text/scan.cinch"),
    )
    .unwrap();
    let source = common::cinch_corpus::fill(&common::cinch_corpus::source("lib_word_utf8", "swar_validation_matches_utf8_for_all_byte_values_and_block_boundaries"), &[("quoted", &(quoted).to_string())]);
    std::fs::write(directory.path().join("Main.cinch"), source).unwrap();
    assert_eq!(
        common::drive(Mode::Run, directory.path(), "Main.cinch", None).unwrap(),
        0
    );
}

/// Ephemeral backing buffers remain alive across private raw loads under
/// poisoning and leak checking, including unaligned reads of the final word.
#[test]
fn bounded_word_loads_retain_ephemeral_buffers_and_release_them_afterwards() {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(
        directory.path().join("data/bytes/word.cinch"),
        include_str!("../prelude/data/bytes/word.cinch"),
    )
    .unwrap();
    std::fs::write(directory.path().join("Main.cinch"), common::cinch_corpus::source("lib_word_utf8", "bounded_word_loads_retain_ephemeral_buffers_and_release_them_afterwards")).unwrap();
    let executable = directory.path().join("words");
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
        Some(executable.clone()),
        &profile,
    )
    .unwrap();
    let result = std::process::Command::new(executable)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "32M")
        .output()
        .unwrap();
    assert_eq!(
        result.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(String::from_utf8_lossy(&result.stderr).contains("leaked=0"));
}
