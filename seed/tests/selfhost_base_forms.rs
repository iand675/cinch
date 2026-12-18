//! Forms the self-hosted compiler's own sources lean on, observed from a
//! built program rather than from its IR, so the same test holds the seed
//! and a bootstrapped compiler to the same behaviour.
//!
//! The allocation totals come from the runtime's counting allocator
//! (`CINCH_ALLOC_STATS=1`, see `alloc_accounting.rs`). Every program runs
//! under a small heap cap, so a regression fails the test instead of
//! exhausting the machine.

mod common;

use common::source_frontend::run_project_source_report;

fn line(report: &str, prefix: &str) -> String {
    report
        .lines()
        .find(|l| l.starts_with(prefix))
        .map(str::to_owned)
        .unwrap_or_else(|| panic!("no {prefix} line in {report:?}"))
}

fn field(line: &str, name: &str) -> u64 {
    line.split_whitespace()
        .find_map(|w| w.strip_prefix(&format!("{name}=")))
        .and_then(|v| v.parse().ok())
        .unwrap_or_else(|| panic!("no {name} in {line:?}"))
}

/// A record owns a 262144-slot array (2 MiB) and is threaded through 30000
/// writes, each by a function that takes the record apart and writes the
/// array field. The record is the array's only owner, so every write is in
/// place: the program allocates the array once, plus a few small cells per
/// write. A compiler that holds the record until the function returns keeps
/// a second reference to the array across the write, and each write copies
/// all 2 MiB: 60 GiB over the run.
fn written_in_place(case: &str, arrays: u64) {
    let source = common::cinch_corpus::source("selfhost_base_forms", case);
    let (code, report) = run_project_source_report(source, &[("CINCH_ALLOC_STATS", "1"), ("CINCH_HEAP_LIMIT", "256M")])
        .expect("build and run");
    assert_eq!(code, 0, "{report}");
    let stats = line(&report, "cinch-alloc:");
    let (bytes, peak) = (field(&stats, "bytes"), field(&stats, "peak"));
    assert!(bytes < 16 << 20, "the array was copied: {stats}");
    assert!(peak < (arrays * 2 + 2) << 20, "more than {arrays} arrays were live at once: {stats}");
    assert_eq!(field(&stats, "live"), 0, "{stats}");
    let leaks = line(&report, "cinch-leak:");
    assert_eq!(field(&leaks, "leaked"), 0, "{leaks}");
}

#[test]
fn record_array_field_is_written_in_place() {
    written_in_place("record_array_field_in_place", 1);
}
