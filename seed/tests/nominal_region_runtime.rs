//! Erased nominal identities preserve managed, scalar and wide payload ownership.

mod common;

/// Exercise actual construction and mutation with one erased identity and one payload class.
fn source_src() -> &'static str {
    common::cinch_corpus::source("nominal_region_runtime", "source")
}

/// Both optimization levels preserve actual payloads with checked RC and poisoned reclamation.
#[test]
fn nominal_region_payload_classes_execute_without_identity_arguments() {
    for level in [0, 2] {
        let directory = tempfile::tempdir().unwrap();
        for (name, source) in [
            ("Main.cinch", source_src()),
            ("data/mutable/var.cinch", include_str!("../prelude/data/mutable/var.cinch")),
            ("data/wide.cinch", include_str!("../prelude/data/wide.cinch")),
        ] {
            std::fs::write(directory.path().join(name), source).unwrap();
        }
        let entry = directory.path().join("Main.cinch");
        let executable = directory.path().join("consumer");
        let output = executable.clone();
        let built = std::thread::Builder::new().stack_size(64 * 1024 * 1024)
            .spawn(move || {
                let profile = cinch::core::TargetProfile {
                    reclaim: true, rc_debug: true, ..cinch::core::TargetProfile::native()
                };
                cinch::driver::driver_with_profile_opts(
                    cinch::driver::Mode::Build, cinch::check::StageMode::Refresh,
                    &entry, Some(&output), &profile,
                    &cinch::driver::DriverOptions { opt_level: Some(level), ..Default::default() },
                )
            }).unwrap().join().unwrap();
        if let Err(error) = built {
            let retained = directory.keep();
            panic!("O{level}: {error}; retained source: {}", retained.display());
        }
        for poisoned in [false, true] {
            let result = std::process::Command::new(&executable)
                .env("CINCH_HEAP_LIMIT", if poisoned { "256M" } else { "32M" })
                .env("CINCH_STACK_SIZE", "8M")
                .env("CINCH_RC_DEBUG", if poisoned { "1" } else { "0" })
                .env("CINCH_LEAK_CHECK", "1").output().unwrap();
            let diagnostic = String::from_utf8_lossy(&result.stderr);
            if result.status.code() != Some(0) || !diagnostic.contains("cinch-leak: live=0 immortal=0 leaked=0") {
                let retained = directory.keep();
                panic!("O{level}, poisoned={poisoned}: {:?}; {diagnostic}; retained: {}", result.status.code(), retained.display());
            }
            assert!(result.stdout.is_empty());
        }
    }
}
