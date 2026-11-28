//! Integration tests for Wave 6 `Stream.Log` (`Stream.Log.Partition` and
//! `Stream.Log.Broker`):
//!
//!   1. Stdlib manifest registration (`seed/prelude/.cinchpkg`), canonical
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

const STREAM_LOG_PARTITION: &str = include_str!("../prelude/Stream/Log/Partition.cinch");
const STREAM_LOG_BROKER: &str = include_str!("../prelude/Stream/Log/Broker.cinch");
const STDLIB_PKG: &str = include_str!("../prelude/.cinchpkg");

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
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/.cinchpkg");
    for (name, rel_path) in [
        ("Stream.Log.Partition", "Stream/Log/Partition.cinch"),
        ("Stream.Log.Broker", "Stream/Log/Broker.cinch"),
    ] {
        let entry = pkg
            .modules
            .iter()
            .find(|m| m.name == name)
            .unwrap_or_else(|| panic!("{name} missing from seed/prelude/.cinchpkg modules"));
        assert_eq!(entry.path, rel_path);
        assert!(
            pkg.order.iter().any(|m| m == name),
            "{name} missing from seed/prelude/.cinchpkg order"
        );
    }

    let pos = |name: &str| {
        pkg.order
            .iter()
            .position(|m| m == name)
            .unwrap_or_else(|| panic!("{name} missing from order"))
    };
    assert!(pos("Store.Wal.Engine") < pos("Stream.Log.Partition"));
    assert!(pos("Engine.Reactor.Darwin") < pos("Stream.Log.Partition"));
    assert!(pos("Stream.Log.Partition") < pos("Stream.Log.Broker"));
    assert!(pos("Engine.Ring.Spsc") < pos("Stream.Log.Broker"));
    assert!(pos("Engine.Simd.Crc32c") < pos("Stream.Log.Broker"));

    common::assert_documented("Stream.Log.Partition", STREAM_LOG_PARTITION);
    common::assert_documented("Stream.Log.Broker", STREAM_LOG_BROKER);

    let dir = common::project(
        "stream-log-abi-no-alloc",
        &[
            ("Stream.Log.Partition.cinch", STREAM_LOG_PARTITION),
            ("Stream.Log.Broker.cinch", STREAM_LOG_BROKER),
            (
                "Main.cinch",
                r#"
module Main where
  import Data.Machine
  import Engine.Types
  import Stream.Log.Partition
  import Stream.Log.Broker

  #[no-alloc]
  probe-partition-no-alloc :: LogPartition -> I64 -> I64 ->{MVar} U64
  probe-partition-no-alloc part kbuf vbuf =
    let off = partition-produce-stage part (time-ns-of 1000) kbuf 4 vbuf 8 in
    let lk = sparse-index-lookup (partition-index part) 0 in
    let sp = partition-fetch-splice-plan part 0 4096 in
    let _sq1 = partition-splice-sqe-file-to-pipe sp (fd-of 10) (io-token-pack op-code-splice 1 1) in
    let _sq2 = partition-splice-sqe-pipe-to-sock sp (fd-of 11) (fd-of 12) (io-token-pack op-code-splice 1 2) in
    wrapping-add-u64 off (u32-to-u64 lk.slr-byte-pos)

  #[no-alloc]
  probe-broker-no-alloc :: StreamBroker -> I64 -> I64 -> I64 ->{MVar} U32
  probe-broker-no-alloc b kbuf vbuf wire-buf =
    let pid = broker-partition-for-key kbuf 4 4 in
    let own-core = broker-owner-core pid 2 in
    let _st = broker-commit-offset b 0 pid 10 in
    let co = broker-consumer-offset b 0 pid in
    let n1 = broker-wire-encode-produce wire-buf 256 1 pid broker-flag-auto-commit (time-ns-of 42) kbuf 4 vbuf 8 in
    let pr = broker-wire-decode-produce wire-buf n1 in
    let n2 = broker-wire-encode-fetch wire-buf 256 2 pid co.bor-offset 4096 16 in
    let fr = broker-wire-decode-fetch wire-buf n2 in
    let n3 = broker-wire-encode-commit wire-buf 256 3 pid 0 11 in
    let cr = broker-wire-decode-commit wire-buf n3 in
    wrapping-add-u32 (wrapping-add-u32 (u16-to-u32 own-core) (u16-to-u32 pr.bpr-status))
      (wrapping-add-u32 (u16-to-u32 fr.bfr-status) (u16-to-u32 cr.bcr-status))

  main :: Int
  main =
    if eq-u32 partition-record-header-size 24
      && eq-u32 partition-default-index-interval 4096
      && eq-u32 broker-wire-header-size 24
      && eq-u16 (broker-owner-core 3 2) 1
    then 0 else 1
"#,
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
        "module Main where\n  import Stream.Log.Partition\n  import Stream.Log.Broker\n  main :: Int\n  main = if eq-u16 (broker-owner-core 7 4) 3 then 0 else 1\n",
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
    let src = r#"
module Main where
  import Data.Bool
  import Data.Machine
  import Data.Option
  import Data.Result
  import Engine.Sim
  import Engine.Sim.Faults
  import Engine.Types
  import Prim.Atomic
  import Store.Wal.Format
  import Store.Wal.Engine
  import Stream.Log.Partition

  -- Deterministic 12-byte key and 80-byte value for record `off`.
  #[no-alloc]
  fill-key :: I64 -> U64 ->{MVar} Unit
  fill-key dst off =
    let _0 = raw-store-u64 dst (bit-xor-u64 (wrapping-mul-u64 off 0x9E3779B97F4A7C15) 0x4B45593030303030) in
    raw-store-u32 (wrapping-add-i64 dst 8) (wrapping-u64-to-u32 (wrapping-add-u64 off 1337))

  #[no-alloc]
  fill-val :: I64 -> U64 -> U32 -> U32 ->{MVar} Unit
  fill-val dst off i len =
    if ge-u32 i len then ()
    else
      let b = wrapping-u64-to-u8 (bit-xor-u64 (wrapping-mul-u64 (wrapping-add-u64 off (u32-to-u64 i)) 0x517CC1B727220A95) 0xA5) in
      let _ = raw-store-u8 (wrapping-add-i64 dst (u32-to-i64 i)) b in
      fill-val dst off (wrapping-add-u32 i 1) len

  #[no-alloc]
  verify-bytes :: I64 -> I64 -> U32 -> U32 ->{MVar} Bool
  verify-bytes a b i len =
    if ge-u32 i len then eq-u32 0 0
    else if ne-u8 (raw-load-u8 (wrapping-add-i64 a (u32-to-i64 i))) (raw-load-u8 (wrapping-add-i64 b (u32-to-i64 i))) then eq-u32 0 1
    else verify-bytes a b (wrapping-add-u32 i 1) len

  -- Verify a single decoded record at `off` matches deterministic key, val, and ts.
  verify-single-fetch :: forall (r :: Region). WalDiskOps r -> LogPartition -> U64 -> I64 -> I64 -> I64 ->{IO, IO r, MVar, Mut r} Bool
  verify-single-fetch ops part off kbuf vbuf dst =
    let res = partition-fetch-dma ops part off dst 4096 1 in
    if ne-u32 res.pfr-status part-status-ok || ne-u32 res.pfr-records 1 || ne-u64 res.pfr-next-offset (wrapping-add-u64 off 1) then False
    else
      let view = log-record-decode-dma dst res.pfr-bytes in
      let _fk = fill-key kbuf off in
      let _fv = fill-val vbuf off 0 80 in
      let exp-ts = wrapping-add-u64 1000000000 (wrapping-mul-u64 off 1000) in
      eq-u8 view.lrv-valid 1
        && eq-u64 view.lrv-offset off
        && eq-u64 view.lrv-timestamp-ns exp-ts
        && eq-u32 view.lrv-key-len 12
        && eq-u32 view.lrv-val-len 80
        && verify-bytes view.lrv-key-addr kbuf 0 12
        && verify-bytes view.lrv-val-addr vbuf 0 80

  -- Stage `batch-n` records starting at `start-off`, checking that HWM hides
  -- uncommitted records, then commit and verify HWM advances.
  produce-batch :: forall (r :: Region). WalDiskOps r -> LogPartition -> I64 -> I64 -> I64 -> U64 -> U64 -> U64 ->{IO, IO r, MVar, Mut r} U32
  produce-batch ops part kbuf vbuf dst i end-off hwm-before =
    if ge-u64 i end-off then
      -- Before group commit: HWM MUST still equal `hwm-before`, and fetching `hwm-before` MUST return empty!
      let hwm-mid = partition-hwm part in
      let hidden = partition-fetch-dma ops part hwm-before dst 4096 4 in
      let sp-hidden = partition-fetch-splice-plan part hwm-before 4096 in
      if ne-u64 hwm-mid hwm-before || ne-u32 hidden.pfr-records 0 || ne-u8 sp-hidden.spl-valid 0 then 10
      else
        case partition-group-commit ops part of
          Err _ -> 11
          Ok new-hwm ->
            if ne-u64 new-hwm end-off || ne-u64 (partition-hwm part) end-off then 12
            else 0
    else
      let _fk = fill-key kbuf i in
      let _fv = fill-val vbuf i 0 80 in
      let ts = time-ns-of (wrapping-add-u64 1000000000 (wrapping-mul-u64 i 1000)) in
      let assigned = partition-produce-stage part ts kbuf 12 vbuf 80 in
      if ne-u64 assigned i then 13
      else produce-batch ops part kbuf vbuf dst (wrapping-add-u64 i 1) end-off hwm-before

  -- Produce 500 records across 10 group-commit batches of 50 records each.
  produce-ten-batches :: forall (r :: Region). WalDiskOps r -> LogPartition -> I64 -> I64 -> I64 -> U64 ->{IO, IO r, MVar, Mut r} U32
  produce-ten-batches ops part kbuf vbuf dst batch-idx =
    if ge-u64 batch-idx 10 then 0
    else
      let start = wrapping-mul-u64 batch-idx 50 in
      let end-o = wrapping-add-u64 start 50 in
      let rc = produce-batch ops part kbuf vbuf dst start end-o start in
      if ne-u32 rc 0 then rc
      else produce-ten-batches ops part kbuf vbuf dst (wrapping-add-u64 batch-idx 1)

  -- Verify every record in `[i .. end-off)` via multi-record fetches of 10 records.
  verify-all-sequential :: forall (r :: Region). WalDiskOps r -> LogPartition -> I64 -> I64 -> I64 -> U64 -> U64 ->{IO, IO r, MVar, Mut r} Bool
  verify-all-sequential ops part kbuf vbuf dst i end-off =
    if ge-u64 i end-off then True
    else if not (verify-single-fetch ops part i kbuf vbuf dst) then False
    else verify-all-sequential ops part kbuf vbuf dst (wrapping-add-u64 i 1) end-off

  -- Verify random-access O(log N) sparse-index fetches across the entire 500-record log.
  verify-random-offsets :: forall (r :: Region). WalDiskOps r -> LogPartition -> I64 -> I64 -> I64 ->{IO, IO r, MVar, Mut r} Bool
  verify-random-offsets ops part kbuf vbuf dst =
    verify-single-fetch ops part 0 kbuf vbuf dst
      && verify-single-fetch ops part 1 kbuf vbuf dst
      && verify-single-fetch ops part 17 kbuf vbuf dst
      && verify-single-fetch ops part 49 kbuf vbuf dst
      && verify-single-fetch ops part 50 kbuf vbuf dst
      && verify-single-fetch ops part 123 kbuf vbuf dst
      && verify-single-fetch ops part 249 kbuf vbuf dst
      && verify-single-fetch ops part 250 kbuf vbuf dst
      && verify-single-fetch ops part 387 kbuf vbuf dst
      && verify-single-fetch ops part 499 kbuf vbuf dst

  main :: forall (r :: Region). Unit ->{IO, IO r, MVar, Mut r} Int
  main _ =
    let scratch-u = engine-dma-alloc 16384 4096 in
    if eq-u64 scratch-u 0 then 90
    else
      let scratch = wrapping-u64-to-i64 scratch-u in
      let kbuf = scratch in
      let vbuf = wrapping-add-i64 scratch 256 in
      let dst = wrapping-add-i64 scratch 4096 in
      let torn-buf = wrapping-add-i64 scratch 8192 in
      let w = sim-world-new 606060 faults-clean in
      -- 64 x 4 KiB = 256 KiB virtual segment disk
      let fd = sim-disk-open w 4096 64 in
      let ops = wal-sim-disk-ops w 4096 64 in
      case partition-new 0 fd 262144 32768 512 4096 7 of
        None ->
          let _f = engine-dma-free scratch-u 16384 in 1
        Some part1 ->
          let e-init = partition-init ops part1 in
          if not (io-error-is-ok e-init) then
            let _d = partition-destroy part1 in
            let _f = engine-dma-free scratch-u 16384 in 2
          else
            -- 1. Produce 500 records across 10 group-commit batches (50/batch),
            --    verifying HWM hides uncommitted staged records before every commit!
            let rc-prod = produce-ten-batches ops part1 kbuf vbuf dst 0 in
            let idx-cnt1 = sparse-index-count (partition-index part1) in
            let dur-end1 = partition-durable-end-pos part1 in
            let rand-ok1 = if eq-u32 rc-prod 0 then verify-random-offsets ops part1 kbuf vbuf dst else False in
            let beyond = partition-fetch-dma ops part1 500 dst 4096 4 in
            let sp-ok = partition-fetch-splice-plan part1 250 16384 in

            -- 2. Stage 3 uncommitted records (500..502) and inject a corrupted/torn tail
            --    block directly on disk at `dur-end1`, plus an un-fsynced crash!
            let _fk500 = fill-key kbuf 500 in
            let _fv500 = fill-val vbuf 500 0 80 in
            let _st500 = partition-produce-stage part1 (time-ns-of 2000000000) kbuf 12 vbuf 80 in
            let hwm-still500 = partition-hwm part1 in
            -- Write a valid-looking record header for LSN 501 at `dur-end1`, then flip a byte!
            let wal1 = partition-wal part1 in
            let _wr = wal-write-record-raw torn-buf wal-flag-data 501 (wal-durable-chain-crc wal1) 7 vbuf 80 in
            let _pad = wal-format-block-raw torn-buf (wal-record-total-len 80) 4096 in
            let cptr = wrapping-add-i64 torn-buf 50 in
            let _flip = raw-store-u8 cptr (bit-xor-u8 (raw-load-u8 cptr) 0xFF) in
            let _tw = ops.wal-disk-pwrite-dma fd torn-buf 4096 dur-end1 in
            let _tfs = ops.wal-disk-fsync fd in
            let _crash = sim-disk-crash-power-loss! w fd in
            let _d1 = partition-destroy part1 in

            if ne-u32 rc-prod 0 then
              let _f = engine-dma-free scratch-u 16384 in int-from-i64 (u32-to-i64 rc-prod)
            else if lt-u32 idx-cnt1 10 || not rand-ok1 || ne-u32 beyond.pfr-records 0 || ne-u64 hwm-still500 500 || ne-u8 sp-ok.spl-valid 1 then
              let _f = engine-dma-free scratch-u 16384 in 20
            else
              -- 3. Reopen fresh LogPartition & recover from `fd`:
              --    must reject torn tail (`wal-status-bad-crc`), restore exact `hwm == 500`,
              --    and rebuild exact `SparseIndex` (`prr-index-entries == idx-cnt1`)!
              case partition-new 0 fd 262144 32768 512 4096 7 of
                None ->
                  let _f = engine-dma-free scratch-u 16384 in 21
                Some part2 ->
                  case partition-recover ops part2 fd of
                    Err _ ->
                      let _d2 = partition-destroy part2 in
                      let _f = engine-dma-free scratch-u 16384 in 22
                    Ok rep ->
                      let idx-cnt2 = sparse-index-count (partition-index part2) in
                      let all500-ok = verify-all-sequential ops part2 kbuf vbuf dst 0 500 in
                      let beyond2 = partition-fetch-dma ops part2 500 dst 4096 4 in
                      -- 4. Resume producing 10 new records (500..509) cleanly over torn tail!
                      let rc-resume = produce-batch ops part2 kbuf vbuf dst 500 510 500 in
                      let ok509 = if eq-u32 rc-resume 0 then verify-single-fetch ops part2 509 kbuf vbuf dst else False in
                      let hwm-final = partition-hwm part2 in
                      let _d2 = partition-destroy part2 in
                      let _f = engine-dma-free scratch-u 16384 in
                      if ne-u64 rep.prr-hwm 500 || ne-u64 rep.prr-record-count 500 then 23
                      else if ne-u32 rep.prr-stop-status wal-status-bad-crc then 24
                      else if ne-u32 rep.prr-index-entries idx-cnt1 || ne-u32 idx-cnt2 idx-cnt1 then 25
                      else if ne-u64 rep.prr-next-write-offset dur-end1 then 26
                      else if not all500-ok || ne-u32 beyond2.pfr-records 0 then 27
                      else if ne-u32 rc-resume 0 || not ok509 || ne-u64 hwm-final 510 then 28
                      else 0
"#;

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

    let src = r#"
module Main where
  import Data.Bool
  import Data.Bytes
  import Data.Machine
  import Data.Nat
  import Data.Option
  import Data.Result
  import Data.String
  import Engine.Reactor.Darwin
  import Engine.Ring.Spsc
  import Engine.Runtime
  import Engine.Types
  import Prim.Atomic
  import Prim.Sys.Io.Darwin
  import Store.Wal.Format
  import Store.Wal.Engine
  import Stream.Log.Partition
  import Stream.Log.Broker
  import Text.Show

  foreign import ccall "stream_get_worker_closure" getStreamWorkerClo :: Unit ->{IO} I64

  -- Shared coordination DMA slab (`cfg-user-ctx`, 4096 bytes):
  --   +0  : bxp-base           :: I64
  --   +8  : bxp-total-bytes    :: U64
  --   +16 : bxp-next-off       :: U64
  --   +24 : bxp-slots-off      :: U64
  --   +32 : bxp-cores          :: U32
  --   +36 : bxp-slots-per-core :: U32
  --   +40 : atomic sf-port     :: I64 (Core 0 publishes live loopback TCP port for sendfile)
  --   +48 : atomic phase1-done :: I64 (incremented by each worker after cross-core routing)
  --   +56 : atomic error-code  :: I64
  --   +64 : atomic p0-sf-bytes :: I64 (expected durable sendfile byte count of Partition 0)
  --   +72 : atomic p0-hwm      :: I64
  --   +80 : atomic p50-ns      :: I64 (produce-to-consume p50 latency in ns)
  --   +88 : atomic p99-ns      :: I64 (produce-to-consume p99 latency in ns)
  --   +96 : atomic max-ns      :: I64 (produce-to-consume max latency in ns)
  --   +104: atomic sf-sent-ok  :: I64 (set to 1 by Core 0 after sendfile completes)
  --   +112: atomic p0-file-pos :: I64 (sparse-index starting byte pos for sendfile)

  load-bxpool :: I64 ->{MVar} BrokerXCorePool
  load-bxpool coord =
    BrokerXCorePool
      (raw-load-i64 coord)
      (raw-load-u64 (wrapping-add-i64 coord 8))
      (raw-load-u64 (wrapping-add-i64 coord 16))
      (raw-load-u64 (wrapping-add-i64 coord 24))
      (raw-load-u32 (wrapping-add-i64 coord 32))
      (raw-load-u32 (wrapping-add-i64 coord 36))

  fill-rec :: I64 -> I64 -> U32 -> U64 ->{MVar} Unit
  fill-rec kbuf vbuf pid seq =
    let _k0 = raw-store-u32 kbuf pid in
    let _k1 = raw-store-u64 (wrapping-add-i64 kbuf 4) seq in
    let _v0 = raw-store-u64 vbuf (bit-xor-u64 (wrapping-mul-u64 seq 0x9E3779B97F4A7C15) (u32-to-u64 pid)) in
    let _v1 = raw-store-u64 (wrapping-add-i64 vbuf 8) (wrapping-add-u64 seq 0xCAFE0000) in
    let _v2 = raw-store-u64 (wrapping-add-i64 vbuf 16) (u32-to-u64 pid) in
    raw-store-u64 (wrapping-add-i64 vbuf 24) seq

  -- Bubble-sort `n` U64 latency samples in DMA memory at `arr`.
  sort-pass :: I64 -> U32 -> U32 ->{MVar} Unit
  sort-pass arr j limit =
    if ge-u32 j limit then ()
    else
      let a-ptr = wrapping-add-i64 arr (wrapping-shl-i64 (u32-to-i64 j) 3) in
      let b-ptr = wrapping-add-i64 a-ptr 8 in
      let va = raw-load-u64 a-ptr in
      let vb = raw-load-u64 b-ptr in
      let _sw = if gt-u64 va vb then (let _0 = raw-store-u64 a-ptr vb in raw-store-u64 b-ptr va) else () in
      sort-pass arr (wrapping-add-u32 j 1) limit

  sort-u64-dma :: I64 -> U32 -> U32 ->{MVar} Unit
  sort-u64-dma arr i n =
    if ge-u32 i n then ()
    else
      let _p = sort-pass arr 0 (wrapping-sub-u32 (wrapping-sub-u32 n 1) i) in
      sort-u64-dma arr (wrapping-add-u32 i 1) n

  -- Core 0 benchmark & routing verification: runs 64 end-to-end PRODUCE -> FETCH -> COMMIT_OFFSET
  -- wire-frame cycles cycling across ALL 4 partitions (0, 1, 2, 3), exercising local partitions
  -- (0, 2) AND cross-core CoreMesh SPSC partitions (1, 3), recording per-op latency in `lat-arr`!
  run-core0-workload :: StreamBroker -> I64 -> I64 -> I64 -> I64 -> I64 -> U32 -> U32 ->{IO, MVar} Bool
  run-core0-workload b kbuf vbuf rx-buf tx-buf lat-arr i total =
    if ge-u32 i total then True
    else
      let _in = broker-mesh-poll-inbox-darwin b 16 in
      let pid = bit-and-u32 i 3 in
      let seq = u32-to-u64 i in
      let _f = fill-rec kbuf vbuf pid seq in
      let t0 = darwin-clock-monotonic-ns () in
      -- 1. Encode & dispatch PRODUCE wire frame (auto-commit = durable + visible immediately)
      let p-len = broker-wire-encode-produce rx-buf 4096 (wrapping-add-u32 i 1) pid broker-flag-auto-commit (time-ns-of t0) kbuf 12 vbuf 32 in
      let p-rep-len = broker-handle-wire-frame-darwin b rx-buf p-len tx-buf 4096 in
      let p-hdr = broker-wire-decode-header tx-buf in
      let assigned-off = raw-load-u64 (wrapping-add-i64 tx-buf 24) in
      -- 2. Encode & dispatch FETCH wire frame for `assigned-off`
      let f-len = broker-wire-encode-fetch rx-buf 4096 (wrapping-add-u32 i 1000) pid assigned-off 2048 1 in
      let f-rep-len = broker-handle-wire-frame-darwin b rx-buf f-len tx-buf 4096 in
      let f-hdr = broker-wire-decode-header tx-buf in
      let rec-cnt = raw-load-u32 (wrapping-add-i64 tx-buf 40) in
      let batch-bytes = raw-load-u32 (wrapping-add-i64 tx-buf 44) in
      let view = log-record-decode-dma (wrapping-add-i64 tx-buf 48) batch-bytes in
      let t1 = darwin-clock-monotonic-ns () in
      let lat = saturating-sub-u64 t1 t0 in
      let _sl = raw-store-u64 (wrapping-add-i64 lat-arr (wrapping-shl-i64 (u32-to-i64 i) 3)) lat in
      -- 3. Encode & dispatch COMMIT_OFFSET wire frame for consumer group 0
      let c-len = broker-wire-encode-commit rx-buf 4096 (wrapping-add-u32 i 2000) pid 0 (wrapping-add-u64 assigned-off 1) in
      let c-rep-len = broker-handle-wire-frame-darwin b rx-buf c-len tx-buf 4096 in
      let c-hdr = broker-wire-decode-header tx-buf in
      let ok = (
        eq-u32 p-rep-len 48
          && eq-u16 p-hdr.bwh-status broker-status-ok
          && ge-u32 f-rep-len 48
          && eq-u16 f-hdr.bwh-status broker-status-ok
          && eq-u32 rec-cnt 1
          && eq-u8 view.lrv-valid 1
          && eq-u64 view.lrv-offset assigned-off
          && eq-u32 view.lrv-key-len 12
          && eq-u32 view.lrv-val-len 32
          && eq-u64 (raw-load-u64 (wrapping-add-i64 view.lrv-val-addr 24)) seq
          && eq-u32 c-rep-len 40
          && eq-u16 c-hdr.bwh-status broker-status-ok) in
      if not ok then False
      else run-core0-workload b kbuf vbuf rx-buf tx-buf lat-arr (wrapping-add-u32 i 1) total

  -- Core 1 workload: produce 16 records hitting all 4 partitions (0..3) and verify
  -- cross-core SPSC forwarding to Core 0 (partitions 0, 2) + local writes (partitions 1, 3)!
  run-core1-workload :: StreamBroker -> I64 -> I64 -> I64 -> U32 -> U32 ->{IO, MVar} Bool
  run-core1-workload b kbuf vbuf dst i total =
    if ge-u32 i total then True
    else
      let _in = broker-mesh-poll-inbox-darwin b 16 in
      let pid = bit-and-u32 i 3 in
      let seq = wrapping-add-u64 10000 (u32-to-u64 i) in
      let _f = fill-rec kbuf vbuf pid seq in
      let ts = time-ns-of (darwin-clock-monotonic-ns ()) in
      let pr = broker-produce-sync-darwin b pid ts kbuf 12 vbuf 32 True in
      let _in2 = broker-mesh-poll-inbox-darwin b 16 in
      let fr = broker-fetch-sync-darwin b pid pr.bop-offset dst 2048 1 in
      let view = log-record-decode-dma dst fr.bop-bytes in
      let ok = (
        eq-u16 pr.bop-status broker-status-ok
          && eq-u16 fr.bop-status broker-status-ok
          && eq-u32 fr.bop-count 1
          && eq-u8 view.lrv-valid 1
          && eq-u64 view.lrv-offset pr.bop-offset
          && eq-u64 (raw-load-u64 (wrapping-add-i64 view.lrv-val-addr 24)) seq) in
      if not ok then False
      else run-core1-workload b kbuf vbuf dst (wrapping-add-u32 i 1) total

  -- Core 0 accept + zero-copy `sendfile` transfer of Partition 0 over live loopback TCP.
  accept-and-sendfile-loop :: WorkerState -> StreamBroker -> LogPartition -> Fd -> I32 -> U64 -> U64 -> I64 ->{IO, MVar} I32
  accept-and-sendfile-loop ws b part0 lfd peer-raw sent-so-far total-want coord =
    if worker-is-shutdown-requested ws then peer-raw
    else
      let _in = broker-mesh-poll-inbox-darwin b 32 in
      let cur-peer = (
        if lt-i32 peer-raw 0 then
          case darwin-tcp-accept-nonblock lfd of
            Ok cfd -> cfd.fd-raw
            Err _ -> -1
        else peer-raw) in
      if ge-i32 cur-peer 0 && lt-u64 sent-so-far total-want then
        let sf = partition-fetch-sendfile-fd-darwin part0 (fd-of cur-peer) 0 sent-so-far (wrapping-sub-u64 total-want sent-so-far) in
        let next-sent = if eq-u32 sf.sfr-status part-status-ok && gt-i64 sf.sfr-sent-bytes 0 then wrapping-add-u64 sent-so-far (wrapping-i64-to-u64 sf.sfr-sent-bytes) else sent-so-far in
        let _mark = if ge-u64 next-sent total-want then atomic-store-release-i64 (wrapping-add-i64 coord 104) 1 else () in
        let _p = cpu-pause () in
        accept-and-sendfile-loop ws b part0 lfd cur-peer next-sent total-want coord
      else
        let _p = cpu-pause () in
        accept-and-sendfile-loop ws b part0 lfd cur-peer sent-so-far total-want coord

  -- Core 1 steady-state inbox pump until shutdown.
  peer-pump-loop :: WorkerState -> StreamBroker ->{IO, MVar} Unit
  peer-pump-loop ws b =
    if worker-is-shutdown-requested ws then ()
    else
      let n = broker-mesh-poll-inbox-darwin b 32 in
      let _p = if eq-u32 n 0 then cpu-pause () else () in
      peer-pump-loop ws b

  #[inline(never)]
  id-opt-part :: Option LogPartition -> Option LogPartition
  id-opt-part o = o

  open-part :: U32 -> String ->{IO, MVar} Option LogPartition
  open-part pid path-str =
    let flags = wrapping-i64-to-i32 (bit-or-i64 (bit-or-i64 o-rdwr o-creat) o-trunc) in
    case darwin-open-direct (string-to-bytes path-str) flags of
      Err _ -> id-opt-part None
      Ok fd ->
        case partition-new pid fd 524288 32768 512 4096 1 of
          None ->
            let _c = darwin-close-fd fd in id-opt-part None
          Some part ->
            if io-error-is-ok (partition-init-darwin part) then id-opt-part (Some part)
            else
              let _dp = partition-destroy part in
              let _c = darwin-close-fd fd in id-opt-part None

  worker-entry :: I64 ->{IO, MVar} I64
  worker-entry slot-addr =
    let now-ms = div-u64 (darwin-clock-monotonic-ns ()) 1000000 in
    case runtime-boot-init slot-addr now-ms of
      None -> -1
      Some ws ->
        let coord = runtime-boot-user-ctx slot-addr in
        let cid = worker-core-id ws in
        let bxpool = load-bxpool coord in
        case broker-new cid 2 4 16 (worker-mesh ws) bxpool of
          None ->
            let _dw = worker-state-destroy ws in -2
          Some b0 ->
            let work-dma = engine-dma-alloc 32768 4096 in
            if eq-u64 work-dma 0 then
              let _db = broker-destroy b0 in
              let _dw = worker-state-destroy ws in -3
            else
              let wbase = wrapping-u64-to-i64 work-dma in
              let kbuf = wbase in
              let vbuf = wrapping-add-i64 wbase 256 in
              let rx-buf = wrapping-add-i64 wbase 4096 in
              let tx-buf = wrapping-add-i64 wbase 12288 in
              let lat-arr = wrapping-add-i64 wbase 24576 in
              if eq-u16 cid.core-id-raw 0 then
                case open-part 0 "__PART0_PATH__" of
                  None ->
                    let _e = atomic-store-release-i64 (wrapping-add-i64 coord 56) (-10) in
                    let _r = runtime-boot-mark-ready slot-addr in
                    let _fw = engine-dma-free work-dma 32768 in
                    let _db = broker-destroy b0 in
                    let _dw = worker-state-destroy ws in -10
                  Some p0 ->
                    case open-part 2 "__PART2_PATH__" of
                      None ->
                        let _e = atomic-store-release-i64 (wrapping-add-i64 coord 56) (-11) in
                        let _r = runtime-boot-mark-ready slot-addr in
                        let fd0 = partition-active-fd p0 in
                        let _dp0 = partition-destroy p0 in
                        let _c0 = darwin-close-fd fd0 in
                        let _fw = engine-dma-free work-dma 32768 in
                        let _db = broker-destroy b0 in
                        let _dw = worker-state-destroy ws in -11
                      Some p2 ->
                        let fd0 = partition-active-fd p0 in
                        let fd2 = partition-active-fd p2 in
                        let b1 = broker-register-partition b0 p0 in
                        let b2 = broker-register-partition b1 p2 in
                        case darwin-tcp-listen-reuseport 0 32 of
                          Err _ ->
                            let _e = atomic-store-release-i64 (wrapping-add-i64 coord 56) (-12) in
                            let _r = runtime-boot-mark-ready slot-addr in
                            let _dp2 = partition-destroy p2 in
                            let _c2 = darwin-close-fd fd2 in
                            let _dp0 = partition-destroy p0 in
                            let _c0 = darwin-close-fd fd0 in
                            let _fw = engine-dma-free work-dma 32768 in
                            let _db = broker-destroy b2 in
                            let _dw = worker-state-destroy ws in -12
                          Ok (lfd, port) ->
                            let _sp = atomic-store-release-i64 (wrapping-add-i64 coord 40) (u16-to-i64 port) in
                            let _rdy = runtime-boot-mark-ready slot-addr in
                            -- Run 64 end-to-end PRODUCE -> FETCH -> COMMIT_OFFSET wire cycles across all 4 partitions!
                            let ok-w0 = run-core0-workload b2 kbuf vbuf rx-buf tx-buf lat-arr 0 64 in
                            -- Also test METADATA wire frame & keyless round-robin routing!
                            let m-len = broker-wire-encode-metadata-req rx-buf 4096 9999 in
                            let m-rep = broker-handle-wire-frame-darwin b2 rx-buf m-len tx-buf 4096 in
                            let m-hdr = broker-wire-decode-header tx-buf in
                            let m-nparts = raw-load-u32 (wrapping-add-i64 tx-buf 24) in
                            let ok-meta = eq-u16 m-hdr.bwh-status broker-status-ok && eq-u32 m-nparts 4 && ge-u32 m-rep 40 in
                            -- Verify consumer group 0 committed offset on local partition 0!
                            let co0 = broker-consumer-offset b2 0 0 in
                            let ok-co = eq-u8 co0.bor-found 1 && gt-u64 co0.bor-offset 0 in
                            let _s = sort-u64-dma lat-arr 0 64 in
                            let p50 = raw-load-u64 (wrapping-add-i64 lat-arr (wrapping-shl-i64 32 3)) in
                            let p99 = raw-load-u64 (wrapping-add-i64 lat-arr (wrapping-shl-i64 62 3)) in
                            let pmax = raw-load-u64 (wrapping-add-i64 lat-arr (wrapping-shl-i64 63 3)) in
                            let _l0 = atomic-store-release-i64 (wrapping-add-i64 coord 80) (wrapping-u64-to-i64 p50) in
                            let _l1 = atomic-store-release-i64 (wrapping-add-i64 coord 88) (wrapping-u64-to-i64 p99) in
                            let _l2 = atomic-store-release-i64 (wrapping-add-i64 coord 96) (wrapping-u64-to-i64 pmax) in
                            let _e1 = if not (ok-w0 && ok-meta && ok-co) then atomic-store-release-i64 (wrapping-add-i64 coord 56) (-13) else () in
                            let _d1 = atomic-fetch-add-acqrel-i64 (wrapping-add-i64 coord 48) 1 in
                            -- Wait until Core 1 finishes phase 1 so Partition 0's durable-end is stable for sendfile!
                            let _wait = wait-peer-phase1 b2 (wrapping-add-i64 coord 48) 20000000 in
                            -- Stage one uncommitted record on Partition 0 to prove sendfile NEVER exposes it!
                            let _f-un = fill-rec kbuf vbuf 0 999999 in
                            let _st-un = partition-produce-stage p0 (time-ns-of 999999999) kbuf 12 vbuf 32 in
                            let lk0 = sparse-index-lookup (partition-index p0) 0 in
                            let sf-start = u32-to-u64 lk0.slr-byte-pos in
                            let sf-end = partition-durable-end-pos p0 in
                            let sf-total = saturating-sub-u64 sf-end sf-start in
                            let _p0h = atomic-store-release-i64 (wrapping-add-i64 coord 72) (wrapping-u64-to-i64 (partition-hwm p0)) in
                            let _p0p = atomic-store-release-i64 (wrapping-add-i64 coord 112) (wrapping-u64-to-i64 sf-start) in
                            let _p0b = atomic-store-release-i64 (wrapping-add-i64 coord 64) (wrapping-u64-to-i64 sf-total) in
                            let last-peer = accept-and-sendfile-loop ws b2 p0 lfd (-1) 0 sf-total coord in
                            let _cp = if ge-i32 last-peer 0 then darwin-close-fd (fd-of last-peer) else IoOk in
                            let _cl = darwin-close-fd lfd in
                            let total-ops = wrapping-add-u64 (broker-ops-local b2) (broker-ops-remote b2) in
                            let _pub = runtime-boot-publish-and-done slot-addr ws 0 0 (wrapping-u64-to-i64 total-ops) in
                            let _dp2 = partition-destroy p2 in
                            let _c2 = darwin-close-fd fd2 in
                            let _dp0 = partition-destroy p0 in
                            let _c0 = darwin-close-fd fd0 in
                            let _fw = engine-dma-free work-dma 32768 in
                            let _db = broker-destroy b2 in
                            let _dw = worker-state-destroy ws in 0
              else
                case open-part 1 "__PART1_PATH__" of
                  None ->
                    let _e = atomic-store-release-i64 (wrapping-add-i64 coord 56) (-20) in
                    let _r = runtime-boot-mark-ready slot-addr in
                    let _fw = engine-dma-free work-dma 32768 in
                    let _db = broker-destroy b0 in
                    let _dw = worker-state-destroy ws in -20
                  Some p1 ->
                    case open-part 3 "__PART3_PATH__" of
                      None ->
                        let _e = atomic-store-release-i64 (wrapping-add-i64 coord 56) (-21) in
                        let _r = runtime-boot-mark-ready slot-addr in
                        let fd1 = partition-active-fd p1 in
                        let _dp1 = partition-destroy p1 in
                        let _c1 = darwin-close-fd fd1 in
                        let _fw = engine-dma-free work-dma 32768 in
                        let _db = broker-destroy b0 in
                        let _dw = worker-state-destroy ws in -21
                      Some p3 ->
                        let fd1 = partition-active-fd p1 in
                        let fd3 = partition-active-fd p3 in
                        let b1 = broker-register-partition b0 p1 in
                        let b2 = broker-register-partition b1 p3 in
                        let _rdy = runtime-boot-mark-ready slot-addr in
                        let ok-w1 = run-core1-workload b2 kbuf vbuf tx-buf 0 16 in
                        let _e1 = if not ok-w1 then atomic-store-release-i64 (wrapping-add-i64 coord 56) (-22) else () in
                        let _d1 = atomic-fetch-add-acqrel-i64 (wrapping-add-i64 coord 48) 1 in
                        let _pmp = peer-pump-loop ws b2 in
                        let total-ops = wrapping-add-u64 (broker-ops-local b2) (broker-ops-remote b2) in
                        let _pub = runtime-boot-publish-and-done slot-addr ws 0 0 (wrapping-u64-to-i64 total-ops) in
                        let _dp3 = partition-destroy p3 in
                        let _c3 = darwin-close-fd fd3 in
                        let _dp1 = partition-destroy p1 in
                        let _c1 = darwin-close-fd fd1 in
                        let _fw = engine-dma-free work-dma 32768 in
                        let _db = broker-destroy b2 in
                        let _dw = worker-state-destroy ws in 0

  wait-peer-phase1 :: StreamBroker -> I64 -> U64 ->{IO, MVar} Unit
  wait-peer-phase1 b addr budget =
    if ge-i64 (atomic-load-acquire-i64 addr) 2 || eq-u64 budget 0 then ()
    else
      let _in = broker-mesh-poll-inbox-darwin b 16 in
      let _p = cpu-pause () in
      wait-peer-phase1 b addr (wrapping-sub-u64 budget 1)

  foreign export ccall "stream_broker_worker_entry" worker-entry :: I64 ->{IO, MVar} I64

  wait-atomic-gt :: I64 -> I64 -> U64 ->{MVar} Bool
  wait-atomic-gt addr thresh rem =
    if gt-i64 (atomic-load-acquire-i64 addr) thresh then True
    else if eq-u64 rem 0 then False
    else
      let _p = cpu-pause () in
      wait-atomic-gt addr thresh (wrapping-sub-u64 rem 1)

  recv-exact :: Fd -> I64 -> U64 -> U64 -> U64 ->{IO, MVar} Bool
  recv-exact fd buf got want budget =
    if ge-u64 got want then True
    else if eq-u64 budget 0 then False
    else
      let rem64 = wrapping-sub-u64 want got in
      let chunk = if gt-u64 rem64 65536 then (65536 :: U32) else wrapping-u64-to-u32 rem64 in
      let nr = darwin-recv-dma fd (wrapping-add-i64 buf (wrapping-u64-to-i64 got)) chunk in
      if gt-i32 nr 0 then recv-exact fd buf (wrapping-add-u64 got (u32-to-u64 (wrapping-i32-to-u32 nr))) want budget
      else if eq-i32 nr (-35) || eq-i32 nr (-4) || eq-i32 nr (-57) then
        let _p = cpu-pause () in
        recv-exact fd buf got want (wrapping-sub-u64 budget 1)
      else False

  -- Verify all received 4 KiB WAL blocks from zero-copy `sendfile(2)` match the exact
  -- on-disk bytes of `part0.wal` AND pass `wal-scan-block-raw` (CRC32C + hash chain)!
  verify-sendfile-wal-blocks :: I64 -> U64 -> U64 -> U64 -> U32 -> U64 ->{MVar} U64
  verify-sendfile-wal-blocks buf off total-bytes expect-lsn prev-crc rec-acc =
    if ge-u64 off total-bytes then rec-acc
    else
      let blk = wrapping-add-i64 buf (wrapping-u64-to-i64 off) in
      let sc = wal-scan-block-raw blk 4096 expect-lsn prev-crc in
      if ne-u32 sc.scan-status wal-status-ok then 0xFFFFFFFFFFFFFFFF
      else
        verify-sendfile-wal-blocks buf (wrapping-add-u64 off 4096) total-bytes
          (wrapping-add-u64 sc.scan-last-lsn 1) sc.scan-last-crc (wrapping-add-u64 rec-acc (u32-to-u64 sc.scan-records))

  bytes-eq-dma :: I64 -> I64 -> U64 -> U64 ->{MVar} Bool
  bytes-eq-dma a b i n =
    if ge-u64 i n then True
    else if ne-u8 (raw-load-u8 (wrapping-add-i64 a (wrapping-u64-to-i64 i))) (raw-load-u8 (wrapping-add-i64 b (wrapping-u64-to-i64 i))) then False
    else bytes-eq-dma a b (wrapping-add-u64 i 1) n

  verify-live-sendfile-loopback :: U16 -> U64 -> U64 -> U64 ->{IO, MVar} U32
  verify-live-sendfile-loopback port start-pos total-bytes expect-hwm =
    let rx-cap = wrapping-add-u64 total-bytes 4096 in
    let dma = engine-dma-alloc (wrapping-mul-u64 rx-cap 2) 4096 in
    if eq-u64 dma 0 then 50
    else
      let rx-buf = wrapping-u64-to-i64 dma in
      let disk-buf = wrapping-add-i64 rx-buf (wrapping-u64-to-i64 rx-cap) in
      case darwin-tcp-connect-nonblock ipv4-loopback port of
        Err _ ->
          let _f = engine-dma-free dma (wrapping-mul-u64 rx-cap 2) in 51
        Ok cli ->
          let got-ok = recv-exact cli rx-buf 0 total-bytes 50000000 in
          let _ccli = darwin-close-fd cli in
          if not got-ok then
            let _f = engine-dma-free dma (wrapping-mul-u64 rx-cap 2) in 52
          else
            -- Validate every WAL block received via sendfile with LRAT-verified CRC32C!
            let rec-cnt = verify-sendfile-wal-blocks rx-buf 0 total-bytes 1 wal-initial-chain-seed 0 in
            -- Read exact same bytes from disk and verify 100% byte-for-byte identity!
            let ro-flags = wrapping-i64-to-i32 o-rdonly in
            case darwin-open-direct (string-to-bytes "__PART0_PATH__") ro-flags of
              Err _ ->
                let _f = engine-dma-free dma (wrapping-mul-u64 rx-cap 2) in 53
              Ok rfd ->
                let nr = darwin-pread-dma rfd disk-buf (wrapping-u64-to-u32 total-bytes) start-pos in
                let _cr = darwin-close-fd rfd in
                let exact = eq-i32 nr (wrapping-u64-to-i32 total-bytes) && bytes-eq-dma rx-buf disk-buf 0 total-bytes in
                let _f = engine-dma-free dma (wrapping-mul-u64 rx-cap 2) in
                if ne-u64 rec-cnt expect-hwm then 54
                else if not exact then 55
                else 0

  main :: Unit ->{IO, MVar} Int
  main _ =
    let coord-u = engine-dma-alloc 4096 4096 in
    if eq-u64 coord-u 0 then 1
    else
      case broker-xcore-pool-new 2 32 of
        None ->
          let _f = engine-dma-free coord-u 4096 in 2
        Some bxpool ->
          let coord = wrapping-u64-to-i64 coord-u in
          let _0 = raw-store-i64 coord bxpool.bxp-base in
          let _1 = raw-store-u64 (wrapping-add-i64 coord 8) bxpool.bxp-total-bytes in
          let _2 = raw-store-u64 (wrapping-add-i64 coord 16) bxpool.bxp-next-off in
          let _3 = raw-store-u64 (wrapping-add-i64 coord 24) bxpool.bxp-slots-off in
          let _4 = raw-store-u32 (wrapping-add-i64 coord 32) bxpool.bxp-cores in
          let _5 = raw-store-u32 (wrapping-add-i64 coord 36) bxpool.bxp-slots-per-core in
          let _fn = atomic-fence-release () in
          let cfg = WorkerConfig 2 4096 8 32 32 32 256 2 16384 128 500000 coord in
          let clo = wrapping-i64-to-u64 (getStreamWorkerClo ()) in
          case runtime-spawn-workers cfg clo of
            None ->
              let _dx = broker-xcore-pool-destroy bxpool in
              let _fc = engine-dma-free coord-u 4096 in 3
            Some rt ->
              let rdy = runtime-wait-all-ready rt 100000000 in
              let p1-ok = if rdy then wait-atomic-gt (wrapping-add-i64 coord 48) 1 200000000 else False in
              let sf-ready = if p1-ok then wait-atomic-gt (wrapping-add-i64 coord 64) 0 100000000 else False in
              let port-i = atomic-load-acquire-i64 (wrapping-add-i64 coord 40) in
              let sf-bytes = atomic-load-acquire-i64 (wrapping-add-i64 coord 64) in
              let p0-hwm = atomic-load-acquire-i64 (wrapping-add-i64 coord 72) in
              let p0-pos = atomic-load-acquire-i64 (wrapping-add-i64 coord 112) in
              let sf-rc = (
                if sf-ready && gt-i64 port-i 0 && gt-i64 sf-bytes 0 then
                  verify-live-sendfile-loopback (wrapping-i64-to-u16 port-i) (wrapping-i64-to-u64 p0-pos) (wrapping-i64-to-u64 sf-bytes) (wrapping-i64-to-u64 p0-hwm)
                else 49) in
              let _sh = runtime-request-shutdown rt in
              let join-rc = runtime-join-all rt in
              let err-c = atomic-load-acquire-i64 (wrapping-add-i64 coord 56) in
              let p50-ns = atomic-load-acquire-i64 (wrapping-add-i64 coord 80) in
              let p99-ns = atomic-load-acquire-i64 (wrapping-add-i64 coord 88) in
              let max-ns = atomic-load-acquire-i64 (wrapping-add-i64 coord 96) in
              let ops0 = runtime-worker-slot-user-out rt (core-id 0) in
              let ops1 = runtime-worker-slot-user-out rt (core-id 1) in
              let p50-us = wrapping-u64-to-i64 (div-u64 (wrapping-i64-to-u64 p50-ns) 1000) in
              let p99-us = wrapping-u64-to-i64 (div-u64 (wrapping-i64-to-u64 p99-ns) 1000) in
              let max-us = wrapping-u64-to-i64 (div-u64 (wrapping-i64-to-u64 max-ns) 1000) in
              let line0 = string-concat "stream-log-metrics: p50_us=" (show (int-from-i64 p50-us)) in
              let line1 = string-concat line0 (string-concat " p99_us=" (show (int-from-i64 p99-us))) in
              let line2 = string-concat line1 (string-concat " max_us=" (show (int-from-i64 max-us))) in
              let line3 = string-concat line2 (string-concat " sendfile_bytes=" (show (int-from-i64 sf-bytes))) in
              let line4 = string-concat line3 (string-concat " p0_hwm=" (show (int-from-i64 p0-hwm))) in
              let line5 = string-concat line4 (string-concat " ops0=" (show (int-from-i64 ops0))) in
              let line6 = string-concat line5 (string-concat " ops1=" (string-concat (show (int-from-i64 ops1)) "\n")) in
              let out-b = string-to-bytes line6 in
              let _pr = sys-held out-b (darwin-send-dma (fd-of 1) (bytes-data out-b) (wrapping-i64-to-u32 (bytes-len-i64 out-b))) in
              let _dr = runtime-destroy rt in
              let _dx = broker-xcore-pool-destroy bxpool in
              let _fc = engine-dma-free coord-u 4096 in
              if not rdy then 4
              else if not p1-ok || ne-i64 err-c 0 then 5
              else if ne-u32 sf-rc 0 then int-from-i64 (u32-to-i64 sf-rc)
              else if ne-i64 join-rc 0 then 6
              else if lt-i64 p0-hwm 20 then 7
              -- Assert sub-2 ms (2,000,000 ns) p99 produce-to-consume latency!
              else if gt-i64 p99-ns 2000000 then 8
              else 0
"#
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
    let src = r#"
module Main where
  import Data.Bool
  import Data.Machine
  import Data.Option
  import Engine.Ring.Spsc
  import Engine.Types
  import Prim.Atomic
  import Stream.Log.Partition
  import Stream.Log.Broker

  -- Pre-populate `SparseIndex` with 256 deterministic 4 KiB-strided entries.
  seed-index :: SparseIndex -> U32 -> U32 ->{MVar} Unit
  seed-index idx i limit =
    if ge-u32 i limit then ()
    else
      let boff = wrapping-mul-u64 (u32-to-u64 i) 32 in
      let bpos = wrapping-add-u32 4096 (wrapping-shl-u32 i 12) in
      let _ = sparse-index-append idx boff bpos 0 in
      seed-index idx (wrapping-add-u32 i 1) limit

  -- 50,000 steady-state cycles exercising:
  --   1. O(log N) `sparse-index-lookup` across 256 entries
  --   2. `partition-produce-stage` (with `partition-stage-reset` on batch wrap)
  --   3. `broker-partition-for-key` (64-bit wyhash) + `broker-owner-core` +
  --      `broker-commit-offset` + `broker-consumer-offset`
  --   4. Compact binary wire-frame encode + CRC32C validate + decode for
  --      PRODUCE, FETCH, and COMMIT_OFFSET!
  #[no-alloc]
  hot-loop50k :: LogPartition -> StreamBroker -> I64 -> I64 -> I64 -> U32 -> U64 ->{MVar} U64
  hot-loop50k part broker kbuf vbuf wire-buf rem acc =
    if eq-u32 rem 0 then acc
    else
      let target-off = wrapping-mul-u64 (u32-to-u64 (bit-and-u32 rem 255)) 32 in
      let lk = sparse-index-lookup (partition-index part) target-off in
      let _w = raw-store-u64 kbuf (u32-to-u64 rem) in
      let _v = raw-store-u64 vbuf target-off in
      -- Produce stage (reset when 16 KiB batch fills)
      let off0 = partition-produce-stage part (time-ns-of target-off) kbuf 8 vbuf 32 in
      let off = (
        if eq-u64 off0 partition-offset-invalid then
          let _rst = partition-stage-reset part in
          partition-produce-stage part (time-ns-of target-off) kbuf 8 vbuf 32
        else off0) in
      -- Partition routing + consumer offset table
      let pid = broker-partition-for-key kbuf 8 4 in
      let _own = broker-owner-core pid 2 in
      let _cm = broker-commit-offset broker 0 pid off in
      let co = broker-consumer-offset broker 0 pid in
      -- Binary wire frame encode + CRC32C validate + decode (PRODUCE + FETCH + COMMIT_OFFSET)
      let n1 = broker-wire-encode-produce wire-buf 512 rem pid broker-flag-auto-commit (time-ns-of target-off) kbuf 8 vbuf 32 in
      let pr = broker-wire-decode-produce wire-buf n1 in
      let n2 = broker-wire-encode-fetch wire-buf 512 rem pid co.bor-offset 4096 16 in
      let fr = broker-wire-decode-fetch wire-buf n2 in
      let n3 = broker-wire-encode-commit wire-buf 512 rem pid 0 off in
      let cr = broker-wire-decode-commit wire-buf n3 in
      let ok = (
        if eq-u8 lk.slr-found 1 then
          if ne-u64 off partition-offset-invalid then
            if eq-u16 pr.bpr-status broker-status-ok then
              if eq-u16 fr.bfr-status broker-status-ok then
                eq-u16 cr.bcr-status broker-status-ok
              else eq-u32 0 1
            else eq-u32 0 1
          else eq-u32 0 1
        else eq-u32 0 1) in
      let next-acc = if ok then wrapping-add-u64 acc 1 else acc in
      hot-loop50k part broker kbuf vbuf wire-buf (wrapping-sub-u32 rem 1) next-acc

  main :: Unit ->{IO, MVar} Int
  main _ =
    let dma = engine-dma-alloc 8192 4096 in
    if eq-u64 dma 0 then 90
    else
      let base = wrapping-u64-to-i64 dma in
      let kbuf = base in
      let vbuf = wrapping-add-i64 base 128 in
      let wire-buf = wrapping-add-i64 base 4096 in
      case partition-new 0 (fd-of 0) 262144 16384 512 4096 1 of
        None ->
          let _f = engine-dma-free dma 8192 in 1
        Some part ->
          let _si = seed-index (partition-index part) 0 256 in
          case core-mesh-new 2 64 of
            None ->
              let _dp = partition-destroy part in
              let _f = engine-dma-free dma 8192 in 2
            Some mesh ->
              case broker-xcore-pool-new 2 8 of
                None ->
                  let _dm = core-mesh-destroy mesh in
                  let _dp = partition-destroy part in
                  let _f = engine-dma-free dma 8192 in 3
                Some bxpool ->
                  case broker-new (core-id 0) 2 4 16 mesh bxpool of
                    None ->
                      let _dx = broker-xcore-pool-destroy bxpool in
                      let _dm = core-mesh-destroy mesh in
                      let _dp = partition-destroy part in
                      let _f = engine-dma-free dma 8192 in 4
                    Some broker ->
                      -- Reset counters immediately before 50,000-cycle hot loop!
                      let _rst = engine-thread-counters-reset () in
                      let done = hot-loop50k part broker kbuf vbuf wire-buf 50000 0 in
                      let allocs = engine-thread-alloc-count () in
                      let atomic-rcs = engine-thread-atomic-rc-count () in
                      let _db = broker-destroy broker in
                      let _dx = broker-xcore-pool-destroy bxpool in
                      let _dm = core-mesh-destroy mesh in
                      let _dp = partition-destroy part in
                      let _f = engine-dma-free dma 8192 in
                      if ne-u64 done 50000 then 10
                      else if ne-u64 allocs 0 then 11
                      else if ne-u64 atomic-rcs 0 then 12
                      else 0
"#;

    build_and_run_leak_checked("steady-state-50k-zero-alloc", src, &[], 0);
}
