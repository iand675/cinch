//! Integration tests for Wave 6 `Stream.Log` (`Stream.Log.Partition` and
//! `Stream.Log.Broker`):
//!
//!   1. Stdlib manifest registration (`seed/prelude/package.toml`), canonical
//!      CinchDoc coverage, exact POD ABI layouts (`SparseIndexEntry = 16B`,
//!      `LogRecordHeader = 24B`, `BrokerWireHeader = 24B`, ...), and transitive
//!      `#[no-alloc]` verification across hot paths.
//!   2. **Partition Group-Commit, Sparse Index & Crash Recovery**: produces
//!      500 records across multiple group-commit batches, verifies
//!      `high_watermark` hides uncommitted staged records, verifies O(log N)
//!      sparse-index random offset fetches, injects a torn tail + crash,
//!      reopens & runs `partition-recover`, and verifies 100% of committed
//!      records and sparse index entries rebuild cleanly.
//!   3. **Multi-Core Partitioned Broker & Live Loopback Zero-Copy `sendfile`
//!      Fetch**: 2 pinned OS workers routing `PRODUCE`/`FETCH`/`COMMIT_OFFSET`/
//!      `METADATA` across 4 partitions via `CoreMesh` SPSC + live macOS loopback
//!      `darwin-sendfile-fd` / `darwin-sendfile-dma` consumer fetch verifying
//!      byte-exact transfer and sub-2 ms p99 produce-to-consume latency.
//!   4. Steady-state 50,000 `sparse-index-lookup` + `partition-produce-stage` +
//!      wire-frame encode/decode cycles asserting `allocs == 0`,
//!      `atomic_rc == 0`, and `CINCH_RC_DEBUG=1 CINCH_LEAK_CHECK=1` (`leaked=0`).
//!
//! Routed through `common::drive_with_profile` / `common::drive_with_profile_opts` /
//! `common::check_interfaces` so the exact same suite runs against both the
//! Rust seed and the Stage 3 self-hosted compiler.

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::{DriverOptions, Mode, Package};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

const STREAM_LOG_PARTITION: &str = include_str!("../prelude/stream/log/partition.cinch");
const STREAM_LOG_BROKER: &str = include_str!("../prelude/stream/log/broker.cinch");
const STDLIB_PKG: &str = include_str!("../prelude/package.toml");

fn fresh_dir(tag: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "cinch-stream-log-{tag}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[cfg(target_os = "macos")]
fn escape_cinch_str(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

#[cfg(target_os = "macos")]
fn c_fixture(name: &str, src: &str) -> PathBuf {
    let dir = fresh_dir(&format!("cfix-{name}"));
    let c_path = dir.join(format!("{name}.c"));
    let o_path = dir.join(format!("{name}.o"));
    std::fs::write(&c_path, src).expect("write C fixture");
    let clang = std::env::var("CINCH_CLANG").unwrap_or_else(|_| "clang".to_string());
    let status = Command::new(&clang)
        .arg("-O2")
        .arg("-c")
        .arg(&c_path)
        .arg("-o")
        .arg(&o_path)
        .status()
        .expect("run clang");
    assert!(status.success(), "{name}: clang failed to compile C fixture");
    o_path
}

fn build_and_run_leak_checked(
    tag: &str,
    src: &str,
    objects: &[PathBuf],
    expected_code: i32,
) -> (String, String) {
    let dir = fresh_dir(tag);
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    let exe = dir.join(format!("stream-log-{tag}"));
    let mut opts = DriverOptions::default();
    opts.native_objects = objects.to_vec();
    let build_res = common::drive_with_profile_opts(
        Mode::Build,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        Some(exe.clone()),
        &TargetProfile::native(),
        &opts,
    );
    if let Err(e) = build_res {
        let _ = std::fs::remove_dir_all(&dir);
        panic!("{tag}: build failed:\n{e}");
    }

    let out = Command::new(&exe)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "512M")
        .output()
        .expect("run built binary");
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    let _ = std::fs::remove_dir_all(&dir);

    assert_eq!(
        out.status.code(),
        Some(expected_code),
        "{tag}: expected exit {expected_code}, got {:?} (status: {})\nstdout:\n{stdout}\nstderr:\n{stderr}",
        out.status.code(),
        out.status
    );
    assert!(
        stderr.contains("cinch-leak: live=0 immortal=0 leaked=0"),
        "{tag}: expected clean leak report (`leaked=0`), got stderr:\n{stderr}"
    );
    (stdout, stderr)
}

// =========================================================================
// 1. Manifest Registration, Exact POD ABI Layouts, Docs, & #[no-alloc]
// =========================================================================

#[test]
fn stream_log_manifest_abi_layout_docs_and_no_alloc() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/package.toml");
    for (name, rel_path) in [
        ("Stream.Log.Partition", "Stream/Log/Partition.cinch"),
        ("Stream.Log.Broker", "Stream/Log/Broker.cinch"),
    ] {
        let entry = pkg
            .modules
            .iter()
            .find(|m| m.name == name)
            .unwrap_or_else(|| panic!("{name} missing from seed/prelude/package.toml modules"));
        assert_eq!(entry.path, rel_path);
    }

    common::assert_documented("Stream.Log.Partition", STREAM_LOG_PARTITION);
    common::assert_documented("Stream.Log.Broker", STREAM_LOG_BROKER);

    let dir = common::project(
        "stream-log-abi-no-alloc",
        &[
            ("stream/log/partition.cinch", STREAM_LOG_PARTITION),
            ("stream/log/broker.cinch", STREAM_LOG_BROKER),
            (
                "Main.cinch",
                common::cinch_corpus::source("stream_log", "stream_log_manifest_abi_layout_docs_and_no_alloc"),
            ),
        ],
    );

    let ifaces = common::check_interfaces(&dir, "Main.cinch")
        .expect("Stream.Log.{Partition,Broker} must pass interface & #[no-alloc] checks");

    let iface_of = |name: &str| {
        ifaces
            .iter()
            .find(|i| i.module == name)
            .unwrap_or_else(|| panic!("missing interface for {name}"))
    };
    fn layout_of<'a>(
        iface: &'a cinch::interface::Iface,
        name: &str,
    ) -> &'a cinch::interface::AbiLayout {
        iface
            .layouts
            .iter()
            .find(|l| l.name == name)
            .unwrap_or_else(|| panic!("missing layout for {name} in {}", iface.module))
    }
    let assert_no_alloc = |iface: &cinch::interface::Iface, fn_name: &str| {
        let entry = iface
            .assertions
            .iter()
            .find(|a| a.name == fn_name)
            .unwrap_or_else(|| panic!("missing assertion for {}.{}", iface.module, fn_name));
        assert!(
            entry.facts.iter().any(|f| f == "no-alloc"),
            "expected no-alloc fact on {}.{}, got {:?}",
            iface.module,
            fn_name,
            entry.facts
        );
    };

    let part_i = iface_of("Stream.Log.Partition");
    let broker_i = iface_of("Stream.Log.Broker");
    let main_i = iface_of("Main");

    // Exact POD ABI sizes:
    assert_eq!(layout_of(part_i, "SparseIndexEntry").size, 16);
    assert_eq!(layout_of(part_i, "LogRecordHeader").size, 24);
    assert_eq!(layout_of(part_i, "LogRecordView").size, 48);
    assert_eq!(layout_of(part_i, "SparseLookupResult").size, 24);
    assert_eq!(layout_of(part_i, "PartitionFetchResult").size, 32);
    assert_eq!(layout_of(part_i, "SendfileFetchResult").size, 40);
    assert_eq!(layout_of(part_i, "SpliceFetchPlan").size, 40);

    assert_eq!(layout_of(broker_i, "BrokerWireHeader").size, 24);
    assert_eq!(layout_of(broker_i, "BrokerProduceReq").size, 48);
    assert_eq!(layout_of(broker_i, "BrokerFetchReq").size, 32);
    assert_eq!(layout_of(broker_i, "BrokerCommitReq").size, 24);
    assert_eq!(layout_of(broker_i, "BrokerOffsetResult").size, 16);
    assert_eq!(layout_of(broker_i, "BrokerOpResult").size, 32);

    for f in [
        "sparse-index-lookup",
        "sparse-index-append",
        "sparse-index-maybe-append",
        "sparse-index-reset",
        "log-record-write-dma",
        "log-record-decode-dma",
        "partition-produce-stage",
        "partition-stage-reset",
        "partition-fetch-splice-plan",
        "partition-splice-sqe-file-to-pipe",
        "partition-splice-sqe-pipe-to-sock",
    ] {
        assert_no_alloc(part_i, f);
    }

    for f in [
        "broker-wyhash-dma",
        "broker-partition-for-key",
        "broker-owner-core",
        "broker-partition-round-robin",
        "broker-route-partition",
        "broker-commit-offset",
        "broker-consumer-offset",
        "broker-wire-frame-crc",
        "broker-wire-validate-frame",
        "broker-wire-encode-produce",
        "broker-wire-decode-produce",
        "broker-wire-encode-fetch",
        "broker-wire-decode-fetch",
        "broker-wire-encode-commit",
        "broker-wire-decode-commit",
        "broker-wire-encode-metadata-reply",
    ] {
        assert_no_alloc(broker_i, f);
    }

    assert_no_alloc(main_i, "probe-partition-no-alloc");
    assert_no_alloc(main_i, "probe-broker-no-alloc");

    assert_eq!(common::run(&dir, "Main.cinch"), 0);
    common::cleanup(&dir);

    // Direct stdlib resolution check (no copied sources).
    let dir_std = fresh_dir("stdlib-direct");
    std::fs::write(
        dir_std.join("Main.cinch"),
        "import stream/log/partition\nimport stream/log/broker\nmain: Int\nmain = if eq-u16 (broker-owner-core 7 4) 3 then 0 else 1\n",
    )
    .expect("write Main.cinch");
    let code = common::drive_with_profile(
        Mode::Run,
        StageMode::Refresh,
        &dir_std,
        "Main.cinch",
        None,
        &TargetProfile::native(),
    )
    .expect("direct stdlib import of Stream.Log.{Partition,Broker}");
    let _ = std::fs::remove_dir_all(&dir_std);
    assert_eq!(code, 0);
}

// =========================================================================
// 2. Partition Group-Commit, Sparse Index & Crash Recovery (500 records)
// =========================================================================

#[test]
fn stream_log_partition_group_commit_sparse_index_and_crash_recovery() {
    let src = common::cinch_corpus::source("stream_log", "stream_log_partition_group_commit_sparse_index_and_crash_recovery");

    build_and_run_leak_checked("partition-500-group-commit-recovery", src, &[], 0);
}

// =========================================================================
// 3. Multi-Core Partitioned Broker (2 Pinned OS Workers, 4 Partitions,
//    CoreMesh SPSC) + Live Loopback Zero-Copy `sendfile` + Sub-2ms p99
// =========================================================================

#[cfg(target_os = "macos")]
#[test]
fn stream_log_multicore_broker_and_live_loopback_sendfile_fetch() {
    let seg_dir = fresh_dir("mc-broker-segs");
    let p0_esc = escape_cinch_str(&seg_dir.join("part0.wal").to_string_lossy());
    let p1_esc = escape_cinch_str(&seg_dir.join("part1.wal").to_string_lossy());
    let p2_esc = escape_cinch_str(&seg_dir.join("part2.wal").to_string_lossy());
    let p3_esc = escape_cinch_str(&seg_dir.join("part3.wal").to_string_lossy());

    let bridge = c_fixture(
        "stream_broker_worker_bridge",
        r#"
#include <stdint.h>

extern int64_t stream_broker_worker_entry(int64_t slot_addr);

typedef struct {
    uint64_t header;
    int64_t code;
    int64_t arity;
    int64_t nfilled;
} CinchStaticClosure;

#define IMMORTAL_CLOSURE_HEADER ((uint64_t)2ULL << 35)

static int64_t stub_stream_worker(int64_t self, int64_t argc, int64_t *argv) {
    (void)self;
    (void)argc;
    return stream_broker_worker_entry(argv[0]);
}

static CinchStaticClosure clo_stream_worker;

int64_t stream_get_worker_closure(void) {
    clo_stream_worker.header = IMMORTAL_CLOSURE_HEADER;
    clo_stream_worker.code = (int64_t)(uintptr_t)stub_stream_worker;
    clo_stream_worker.arity = 1;
    clo_stream_worker.nfilled = 0;
    return (int64_t)(uintptr_t)&clo_stream_worker.code;
}
"#,
    );

    let src = common::cinch_corpus::source("stream_log", "stream_log_multicore_broker_and_live_loopback_sendfile_fetch")
    .replace("__PART0_PATH__", &p0_esc)
    .replace("__PART1_PATH__", &p1_esc)
    .replace("__PART2_PATH__", &p2_esc)
    .replace("__PART3_PATH__", &p3_esc);

    let (stdout, _stderr) =
        build_and_run_leak_checked("multicore-broker-loopback-sendfile", &src, &[bridge], 0);
    let _ = std::fs::remove_dir_all(&seg_dir);
    eprintln!("{}", stdout.trim());
    assert!(
        stdout.contains("stream-log-metrics:"),
        "expected latency metrics output, got:\n{stdout}"
    );
}

// =========================================================================
// 4. Steady-State 50,000 Sparse-Index Lookup + Produce-Stage + Wire-Frame
//    Encode/Decode Hot Loop (`allocs == 0`, `atomic_rc == 0`, `leaked == 0`)
// =========================================================================

#[test]
fn stream_log_steady_state_50000_zero_alloc_zero_atomic_rc_zero_leak() {
    let src = common::cinch_corpus::source("stream_log", "stream_log_steady_state_50000_zero_alloc_zero_atomic_rc_zero_leak");

    build_and_run_leak_checked("steady-state-50k-zero-alloc", src, &[], 0);
}
