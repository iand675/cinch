//! Caller-buffer ASCII85 codecs, consumed-input progress and independent finite-capacity fixtures.
mod common;

use serde_json::Value;

/// Quote a fixture's hex text without interpreting it through the codec under test.
fn bytes(hex: &str) -> String {
    format!("(read-bytes {hex:?})")
}

/// Execute the actual source modules with ordinary live-space and separate poisoned-free budgets.
fn run(body: &str) {
    run_observed(body, "", None);
}

/// Observe optional raw kernels and allocation totals without weakening ordinary live-space bounds.
fn run_observed(body: &str, extra: &str, allocation_budget: Option<u64>) {
    let directory = tempfile::tempdir().unwrap();
    for (name, source) in [
        (
            "Text.Ascii85",
            include_str!("../prelude/text/ascii85.cinch"),
        ),
        ("Text.Hex", include_str!("../prelude/text/hex.cinch")),
        (
            "Data.Bytes.Word",
            include_str!("../prelude/data/bytes/word.cinch"),
        ),
    ] {
        std::fs::write(directory.path().join(format!("{name}.cinch")), source).unwrap();
    }
    std::fs::write(directory.path().join("Main.cinch"), common::cinch_corpus::fill(&common::cinch_corpus::source("lib_ascii85_buffers", "run_observed"), &[("_n_HELPERS", &(helpers_src()).to_string()), ("_n_extra", &(extra).to_string()), ("_n_body", &(body).to_string())])).unwrap();
    let exe = directory.path().join("consumer");
    let profile = cinch::core::TargetProfile {
        reclaim: true,
        rc_debug: true,
        ..cinch::core::TargetProfile::native()
    };
    common::build_executable_with_profile(directory.path(), "Main.cinch", &exe, &profile)
    .unwrap();
    for debug in [false, true] {
        let output = std::process::Command::new(&exe)
            .env("CINCH_RC_DEBUG", if debug { "1" } else { "0" })
            .env(
                "CINCH_ALLOC_STATS",
                if allocation_budget.is_some() {
                    "1"
                } else {
                    "0"
                },
            )
            .env("CINCH_LEAK_CHECK", "1")
            .env("CINCH_STACK_SIZE", "8M")
            .env("CINCH_HEAP_LIMIT", if debug { "256M" } else { "32M" })
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(0),
            "debug={debug}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(String::from_utf8_lossy(&output.stderr).contains("leaked=0"));
        if let Some(budget) = allocation_budget {
            let text = String::from_utf8_lossy(&output.stderr);
            let line = text
                .lines()
                .find(|line| line.starts_with("cinch-alloc:"))
                .expect("allocation census");
            let total: u64 = line
                .split_whitespace()
                .find_map(|word| word.strip_prefix("bytes="))
                .unwrap()
                .parse()
                .unwrap();
            assert!(
                total <= budget,
                "unconsumed source is being recopied: {total} > {budget}"
            );
        }
    }
}

/// Reference finite destinations cover exact boundaries, malformed prefixes, finalization and ignored controls.
#[test]
fn ascii85_destinations_match_independent_progress_and_untouched_bytes() {
    let fixture: Value =
        serde_json::from_str(include_str!("fixtures/go-stdlib-vectors.json")).unwrap();
    let checks = fixture["ascii85_progress"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            let kind = match row["kind"].as_str().unwrap() {
                "" => 0,
                "byte" => 1,
                "tail" => 2,
                other => panic!("{other}"),
            };
            format!(
                "(decode-case {} {} {} {} {} {kind} {} {})",
                bytes(row["encoded_hex"].as_str().unwrap()),
                row["capacity"],
                if row["finish"].as_bool().unwrap() {
                    "True"
                } else {
                    "False"
                },
                row["written"],
                row["consumed"],
                row["offset"].as_i64().unwrap().max(0),
                bytes(row["destination_hex"].as_str().unwrap())
            )
        })
        .collect::<Vec<_>>();
    // Keep source/runtime fixture batches bounded rather than constructing one large strict Boolean list.
    for batch in checks.chunks(128) {
        run(&format!("all [{}]", batch.join(",\n")));
    }
}

/// Fresh bytes, interior encoding intervals and retrying an unfinished suffix match independent wire data.
#[test]
fn ascii85_encoding_buffers_and_all_two_chunk_progress_splits_match_wire_data() {
    let fixture: Value =
        serde_json::from_str(include_str!("fixtures/go-stdlib-vectors.json")).unwrap();
    let checks = fixture["buffers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            let encoded: String = row["ascii85"]
                .as_str()
                .unwrap()
                .as_bytes()
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            format!(
                "(encode-case {} {} && splits {} {} 0)",
                bytes(row["hex"].as_str().unwrap()),
                bytes(&encoded),
                bytes(&encoded),
                bytes(row["hex"].as_str().unwrap())
            )
        })
        .collect::<Vec<_>>();
    for batch in checks.chunks(5) {
        run(&format!("all [{}]", batch.join(",\n")));
    }
}

/// Every byte value crosses each scalar fallback position after an already completed SIMD group.
#[test]
fn ascii85_progress_checks_every_byte_and_lane_after_a_valid_prefix() {
    let mut table = Vec::new();
    for position in 0..5 {
        for byte in 0u16..256 {
            let mut word = 0u32;
            for lane in 0..5 {
                word = word.wrapping_mul(85).wrapping_add(
                    if lane == position && (33..=117).contains(&byte) {
                        u32::from(byte - 33)
                    } else {
                        0
                    },
                );
            }
            table.extend_from_slice(&word.to_be_bytes());
        }
    }
    let hex: String = table.iter().map(|byte| format!("{byte:02x}")).collect();
    run(&format!("positions {} 0", bytes(&hex)));
}

/// Capacity failures precede mutation and overlapping decoding reads its original source snapshot.
#[test]
fn ascii85_destination_errors_and_overlap_preserve_contracts() {
    run("short-encoding && invalid-offsets && overlap && overlap-expansion && overlap-error && source-offsets");
}

/// Small output intervals advance through a large source without repeatedly copying its unread suffix.
#[test]
fn ascii85_source_offsets_keep_small_destination_allocation_linear() {
    run_observed("large-offsets", "", Some(64 * 1024 * 1024));
}

/// Public buffer APIs handle empty, adjacent, disjoint, shrinking and expanding overlapping intervals safely.
#[test]
fn ascii85_overlap_kernel_handles_empty_adjacent_and_high_addresses() {
    run_observed(
        "(case ascii85-encode-into (bytes-new 0) 0 (bytes-new 0) of Ok n -> n == 0; _ -> False) && \
         (case ascii85-decode-into (bytes-new 0) 0 (bytes-new 0) True of Ok (n, used, None) -> n == 0 && used == 0; _ -> False) && \
         (case ascii85-decode-at (bytes-new 0) 0 (bytes-new 0) 0 True of Ok (n, used, None) -> n == 0 && used == 0; _ -> False) && \
         (let buf = bytes-from-u8s [1,2,3,4] in case ascii85-encode-into buf 0 buf of Err (Ascii85ShortDestination required available) -> required == 5 && available == 4 && same buf (bytes-from-u8s [1,2,3,4]); _ -> False) && \
         (let buf = bytes-from-u8s [85,85,85,85,33,33,33,33,33] in case ascii85-decode-at buf 0 buf 4 True of Ok (n, used, None) -> n == 4 && used == 5 && same buf (bytes-from-u8s [0,0,0,0,33,33,33,33,33]); _ -> False) && \
         (let buf = bytes-from-u8s [33,33,33,33,33,85,85,85,85] in case ascii85-decode-at buf 5 buf 0 True of Ok (n, used, None) -> n == 4 && used == 5 && same buf (bytes-from-u8s [33,33,33,33,33,0,0,0,0]); _ -> False) && \
         (let buf = bytes-from-u8s [33,33,33,33,33,33,33,33,33,33] in case ascii85-decode-into buf 0 buf False of Ok (n, used, None) -> n == 8 && used == 10 && same buf (bytes-from-u8s [0,0,0,0,0,0,0,0,33,33]); _ -> False) && \
         overlap && overlap-expansion && overlap-error",
        "",
        None,
    );
}

/// New public carriers and private progress loops have canonical module-owned documentation.
#[test]
fn ascii85_buffer_declarations_have_canonical_documentation() {
    let parsed = cinch::cinchdoc::parse_source(
        include_str!("../prelude/text/ascii85.cinch"),
        Some("Text.Ascii85"),
        "Text.Ascii85",
        None,
        false,
    )
    .unwrap();
    assert!(parsed.diagnostics.is_empty() && parsed.orphans.is_empty());
    let mut declarations = Vec::new();
    cinch::cinchdoc::flatten(&parsed.declarations, &mut declarations);
    for item in declarations {
        let doc = item
            .doc
            .as_ref()
            .unwrap_or_else(|| panic!("{}: missing docs", item.id));
        assert!(!doc.legacy);
        let text = doc.markdown.to_lowercase();
        assert!(!text.contains("golang") && !text.contains("go's") && !text.contains("go "));
    }
}

/// Runtime fixtures observe complete output, exact boundaries and sentinels independently of the codec.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_ascii85_buffers", "helpers")
}
