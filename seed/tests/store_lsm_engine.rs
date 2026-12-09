//! Integration tests for Wave 6 NVMe-Native LSM Storage Engine (`Store.Lsm.MemTable`,
//! `Store.Lsm.Compaction`, and `Store.Lsm.Engine`):
//!
//!   1. Stdlib package manifest registration (`seed/prelude/.cinchpkg`),
//!      canonical documentation, and `#[no-alloc]` hot-path safety audit.
//!   2. Full LSM lifecycle test: `put` / `overwrite` / `delete` / tombstone
//!      non-resurrection across L0 -> L1 -> L2 compactions, sorted range scans
//!      spanning MemTable + multiple SSTable levels, `BlockedBloom` negative-
//!      lookup skipping, `S3FifoPool` page cache hits, and Castagnoli CRC32C
//!      tamper detection.
//!   3. **5,000-Seed Deterministic Crash + Compaction Chaos Suite**:
//!      randomized sequences of `put`, `overwrite`, `delete`, `flush`, `compact`,
//!      `crash_clean`, `crash_torn_wal_tail`, and `lsm-recover` over `Engine.Sim`
//!      -> asserts 100% exact equality against a reference linear KV model across
//!      all 5,000 seeds (zero lost committed writes, zero resurrected deleted
//!      keys, zero corruptions).
//!   4. Live macOS `F_NOCACHE` disk persistence + reopen recovery + steady-state
//!      50,000 point-lookup loop (MemTable + S3-FIFO/Bloom/SSTable cache hits)
//!      asserting p99 lookup < 250 us, `allocs == 0`, `atomic_rc == 0`, and
//!      `CINCH_RC_DEBUG=1 CINCH_LEAK_CHECK=1` (`leaked=0`).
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
use std::time::Instant;

const STORE_LSM_MEMTABLE: &str = include_str!("../prelude/store/lsm/mem-table.cinch");
const STORE_LSM_COMPACTION: &str = include_str!("../prelude/store/lsm/compaction.cinch");
const STORE_LSM_ENGINE: &str = include_str!("../prelude/store/lsm/engine.cinch");
const STDLIB_PKG: &str = include_str!("../prelude/.cinchpkg");

fn fresh_dir(tag: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "cinch-store-lsm-engine-{tag}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn build_and_run_leak_checked(tag: &str, src: &str, expected_code: i32) -> (String, String) {
    let dir = fresh_dir(tag);
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    let exe = dir.join(format!("lsm-engine-{tag}"));
    let opts = DriverOptions::default();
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
        .env("CINCH_HEAP_LIMIT", "1024M")
        .output()
        .expect("run built binary");
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    let _ = std::fs::remove_dir_all(&dir);

    assert_eq!(
        out.status.code(),
        Some(expected_code),
        "{tag}: expected exit {expected_code}, got {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        out.status.code()
    );
    assert!(
        stderr.contains("cinch-leak: live=0 immortal=0 leaked=0"),
        "{tag}: expected clean leak check (`leaked=0`), got stderr:\n{stderr}"
    );
    (stdout, stderr)
}

// =========================================================================
// 1. Manifest registration, documentation & #[no-alloc] hot-path audit
// =========================================================================

#[test]
fn store_lsm_engine_manifest_docs_and_no_alloc_check() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/.cinchpkg");
    for (name, path) in [
        ("Store.Lsm.MemTable", "Store/Lsm/MemTable.cinch"),
        ("Store.Lsm.Compaction", "Store/Lsm/Compaction.cinch"),
        ("Store.Lsm.Engine", "Store/Lsm/Engine.cinch"),
    ] {
        let entry = pkg
            .modules
            .iter()
            .find(|m| m.name == name)
            .unwrap_or_else(|| panic!("{name} missing from seed/prelude/.cinchpkg modules"));
        assert_eq!(entry.path, path);
        assert!(
            pkg.order.iter().any(|n| n == name),
            "{name} missing from seed/prelude/.cinchpkg order"
        );
    }

    let pos = |name: &str| {
        pkg.order
            .iter()
            .position(|n| n == name)
            .unwrap_or_else(|| panic!("{name} missing from order"))
    };
    assert!(pos("Store.Lsm.Bloom") < pos("Store.Lsm.Compaction"));
    assert!(pos("Store.Lsm.BufferPool") < pos("Store.Lsm.Compaction"));
    assert!(pos("Store.Lsm.MemTable") < pos("Store.Lsm.Compaction"));
    assert!(pos("Store.Wal.Engine") < pos("Store.Lsm.Compaction"));
    assert!(pos("Store.Lsm.Compaction") < pos("Store.Lsm.Engine"));

    common::assert_documented("Store.Lsm.MemTable", STORE_LSM_MEMTABLE);
    common::assert_documented("Store.Lsm.Compaction", STORE_LSM_COMPACTION);
    common::assert_documented("Store.Lsm.Engine", STORE_LSM_ENGINE);

    let src = r#"
module Main where
  import Data.Bool
  import Data.Machine
  import Data.Option
  import Engine.Types
  import Prim.Atomic
  import Store.Lsm.Bloom
  import Store.Lsm.BufferPool
  import Store.Lsm.MemTable
  import Store.Lsm.Compaction
  import Store.Lsm.Engine

  -- Compile-time #[no-alloc] audit across MemTable, Compaction, and Engine hot paths.
  #[no-alloc]
  audit-lsm-no-alloc :: LsmMemTable -> LsmEngine -> I64 -> I64 -> I64 ->{MVar} U32
  audit-lsm-no-alloc mt eng kbuf vbuf obuf =
    let _k0 = raw-store-u64 kbuf 0x303030305F79656B in
    let _v0 = raw-store-u64 vbuf 0x1122334455667788 in
    let r1 = memtable-put-raw mt kbuf 8 vbuf 8 1 in
    let _v1 = raw-store-u64 vbuf 0xAABBCCDDEEFF0011 in
    let r2 = memtable-put-raw mt kbuf 8 vbuf 8 5 in
    let r3 = memtable-delete-raw mt kbuf 8 9 in
    -- Snapshot point lookups at read_seq = 1, 5, 9, 100
    let lk1 = memtable-get-raw mt kbuf 8 1 in
    let lk5 = memtable-get-raw mt kbuf 8 5 in
    let lk9 = memtable-get-raw mt kbuf 8 9 in
    let lk100 = memtable-get-raw mt kbuf 8 100 in
    let ok-snap = (if eq-u32 lk1.ml-status mt-status-found then
        if eq-u64 (raw-load-u64 lk1.ml-val-addr) 0x1122334455667788 then
          if eq-u32 lk5.ml-status mt-status-found then
            if eq-u64 (raw-load-u64 lk5.ml-val-addr) 0xAABBCCDDEEFF0011 then
              if eq-u32 lk9.ml-status mt-status-tombstone then
                eq-u32 lk100.ml-status mt-status-tombstone
              else eq-u32 0 1
            else eq-u32 0 1
          else eq-u32 0 1
        else eq-u32 0 1
      else eq-u32 0 1) in
    -- Ordered iteration: (key, 9) -> (key, 5) -> (key, 1)
    let it0 = memtable-iter-first mt in
    let s0 = memtable-iter-seq it0 in
    let it1 = memtable-iter-next it0 in
    let s1 = memtable-iter-seq it1 in
    let it2 = memtable-iter-next it1 in
    let s2 = memtable-iter-seq it2 in
    let it3 = memtable-iter-next it2 in
    let ok-iter = (if eq-u64 s0 9 then
        if eq-u64 s1 5 then
          if eq-u64 s2 1 then not (memtable-iter-valid it3)
          else eq-u32 0 1
        else eq-u32 0 1
      else eq-u32 0 1) in
    -- Approx bytes & O(1) freeze
    let ab = memtable-approx-bytes mt in
    let _fz = memtable-freeze mt in
    let r4 = memtable-put-raw mt kbuf 8 vbuf 8 12 in
    let ok-fz = if memtable-is-frozen mt then eq-u32 r4 mt-err-frozen else eq-u32 0 1 in
    -- Engine #[no-alloc] cached lookup fast path
    let act = lsm-active-memtable eng in
    let _ins = memtable-put-raw act kbuf 8 vbuf 8 7 in
    let glk = lsm-get-cached-raw eng kbuf 8 obuf 64 in
    let ok-eng = (if eq-u32 glk.lg-status lsm-status-found then
        if eq-u32 glk.lg-val-len 8 then eq-u64 (raw-load-u64 obuf) 0xAABBCCDDEEFF0011
        else eq-u32 0 1
      else eq-u32 0 1) in
    if ne-u32 r1 mt-ok then 1
    else if ne-u32 r2 mt-ok then 1
    else if ne-u32 r3 mt-ok then 1
    else if not ok-snap then 2
    else if not ok-iter then 3
    else if eq-u64 ab 0 then 4
    else if not ok-fz then 5
    else if not ok-eng then 6
    else 0

  main :: Unit ->{IO, MVar} Int
  main _ =
    let mt = memtable-new 32768 in
    let dma = engine-dma-alloc 4096 4096 in
    if not (memtable-is-valid mt) || eq-u64 dma 0 then 99
    else
      case lsm-engine-new (fd-of 0) (fd-of 1) (lsm-config-default ()) of
        None ->
          let _0 = memtable-destroy mt in
          let _1 = engine-dma-free dma 4096 in 98
        Some eng ->
          let kbuf = wrapping-u64-to-i64 dma in
          let vbuf = wrapping-add-i64 kbuf 128 in
          let obuf = wrapping-add-i64 kbuf 256 in
          let _rst = engine-thread-counters-reset () in
          let rc = audit-lsm-no-alloc mt eng kbuf vbuf obuf in
          let allocs = engine-thread-alloc-count () in
          let atomic-rcs = engine-thread-atomic-rc-count () in
          let _d0 = lsm-engine-destroy eng in
          let _d1 = memtable-destroy mt in
          let _d2 = engine-dma-free dma 4096 in
          if ne-u32 rc 0 then int-from-i64 (u32-to-i64 rc)
          else if ne-u64 allocs 0 then 20
          else if ne-u64 atomic-rcs 0 then 21
          else 0
"#;

    let dir = fresh_dir("iface-check");
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    common::drive_with_profile(
        Mode::Check,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        None,
        &TargetProfile::native(),
    )
    .expect("Store.Lsm.{MemTable,Compaction,Engine} typecheck cleanly with #[no-alloc]");
    let ifaces = common::check_interfaces(&dir, "Main.cinch").expect("check_interfaces");
    assert!(ifaces.iter().any(|i| i.module == "Main"));
    let _ = std::fs::remove_dir_all(&dir);

    build_and_run_leak_checked("manifest-docs-no-alloc", src, 0);
}

// =========================================================================
// 2. Full LSM lifecycle: L0->L1->L2 tombstone non-resurrection, range scans,
//    Bloom negative skips, S3-FIFO cache hits, and CRC32C tamper detection
// =========================================================================

#[test]
fn store_lsm_full_lifecycle_compaction_scan_bloom_cache_and_tamper() {
    let src = r#"
module Main where
  import Data.Bool
  import Data.Bytes
  import Data.Machine
  import Data.Option
  import Data.Result
  import Data.Mutable.HashTable
  import Data.Mutable.Var
  import Engine.Sim
  import Engine.Sim.Faults
  import Engine.Types
  import Prim.Atomic
  import Store.Lsm.Bloom
  import Store.Lsm.BufferPool
  import Store.Lsm.MemTable
  import Store.Lsm.Compaction
  import Store.Lsm.Engine
  import Store.Wal.Engine

  -- Write fixed 8-byte sortable ASCII key "k0000000" .. "k0009999" into `buf`.
  #[no-alloc]
  write-key :: I64 -> U32 ->{MVar} Unit
  write-key buf idx =
    let d3 = div-u32 idx 1000 in
    let r3 = rem-u32 idx 1000 in
    let d2 = div-u32 r3 100 in
    let r2 = rem-u32 r3 100 in
    let d1 = div-u32 r2 10 in
    let d0 = rem-u32 r2 10 in
    let _0 = raw-store-u8 buf 107 in
    let _1 = raw-store-u8 (wrapping-add-i64 buf 1) 48 in
    let _2 = raw-store-u8 (wrapping-add-i64 buf 2) 48 in
    let _3 = raw-store-u8 (wrapping-add-i64 buf 3) 48 in
    let _4 = raw-store-u8 (wrapping-add-i64 buf 4) (wrapping-add-u8 48 (wrapping-u32-to-u8 d3)) in
    let _5 = raw-store-u8 (wrapping-add-i64 buf 5) (wrapping-add-u8 48 (wrapping-u32-to-u8 d2)) in
    let _6 = raw-store-u8 (wrapping-add-i64 buf 6) (wrapping-add-u8 48 (wrapping-u32-to-u8 d1)) in
    raw-store-u8 (wrapping-add-i64 buf 7) (wrapping-add-u8 48 (wrapping-u32-to-u8 d0))

  -- Insert keys [i .. end) with value = base + i.
  put-range :: forall (r :: Region). LsmStorageOps r -> LsmEngine -> I64 -> I64 -> U32 -> U32 -> U64 ->{IO, IO r, MVar, Mut r} Bool
  put-range ops eng kbuf vbuf i end base =
    if ge-u32 i end then True
    else
      let _k = write-key kbuf i in
      let _v = raw-store-u64 vbuf (wrapping-add-u64 base (u32-to-u64 i)) in
      let rc = lsm-put-raw ops eng kbuf 8 vbuf 8 in
      if ne-u32 rc lsm-ok then False
      else put-range ops eng kbuf vbuf (wrapping-add-u32 i 1) end base

  -- Delete keys [i .. end).
  del-range :: forall (r :: Region). LsmStorageOps r -> LsmEngine -> I64 -> U32 -> U32 ->{IO, IO r, MVar, Mut r} Bool
  del-range ops eng kbuf i end =
    if ge-u32 i end then True
    else
      let _k = write-key kbuf i in
      let rc = lsm-delete-raw ops eng kbuf 8 in
      if ne-u32 rc lsm-ok then False
      else del-range ops eng kbuf (wrapping-add-u32 i 1) end

  -- Verify keys [i .. end) have exact value = base + idx.
  check-present-range :: forall (r :: Region). LsmStorageOps r -> LsmEngine -> I64 -> I64 -> U32 -> U32 -> U64 ->{IO, IO r, MVar, Mut r} Bool
  check-present-range ops eng kbuf obuf i end base =
    if ge-u32 i end then True
    else
      let _k = write-key kbuf i in
      let r = lsm-get-raw ops eng kbuf 8 obuf 64 in
      if ne-u32 r.lg-status lsm-status-found || ne-u32 r.lg-val-len 8 then False
      else if ne-u64 (raw-load-u64 obuf) (wrapping-add-u64 base (u32-to-u64 i)) then False
      else check-present-range ops eng kbuf obuf (wrapping-add-u32 i 1) end base

  -- Verify keys [i .. end) are NOT FOUND.
  check-absent-range :: forall (r :: Region). LsmStorageOps r -> LsmEngine -> I64 -> I64 -> U32 -> U32 ->{IO, IO r, MVar, Mut r} Bool
  check-absent-range ops eng kbuf obuf i end =
    if ge-u32 i end then True
    else
      let _k = write-key kbuf i in
      let r = lsm-get-raw ops eng kbuf 8 obuf 64 in
      if ne-u32 r.lg-status lsm-status-not-found then False
      else check-absent-range ops eng kbuf obuf (wrapping-add-u32 i 1) end

  -- Probe absent odd keys "k0000001", "k0000003", ... inside SSTable [k0000000..k0000400] range.
  probe-bloom-negatives :: forall (r :: Region). LsmStorageOps r -> LsmEngine -> I64 -> I64 -> U32 -> U32 ->{IO, IO r, MVar, Mut r} Bool
  probe-bloom-negatives ops eng kbuf obuf i end =
    if ge-u32 i end then True
    else
      let _k = write-key kbuf (wrapping-add-u32 (wrapping-shl-u32 i 1) 1) in
      let r = lsm-get-raw ops eng kbuf 8 obuf 64 in
      if ne-u32 r.lg-status lsm-status-not-found then False
      else probe-bloom-negatives ops eng kbuf obuf (wrapping-add-u32 i 1) end

  -- Put even keys 0, 2, 4, ..., 2*(n-1).
  put-even-keys :: forall (r :: Region). LsmStorageOps r -> LsmEngine -> I64 -> I64 -> U32 -> U32 -> U64 ->{IO, IO r, MVar, Mut r} Bool
  put-even-keys ops eng kbuf vbuf i n base =
    if ge-u32 i n then True
    else
      let k = wrapping-shl-u32 i 1 in
      let _k = write-key kbuf k in
      let _v = raw-store-u64 vbuf (wrapping-add-u64 base (u32-to-u64 k)) in
      let rc = lsm-put-raw ops eng kbuf 8 vbuf 8 in
      if ne-u32 rc lsm-ok then False
      else put-even-keys ops eng kbuf vbuf (wrapping-add-u32 i 1) n base

  run-lifecycle :: forall (r :: Region). I64 ->{IO, IO r, MVar, Mut r} U32
  run-lifecycle scratch =
    let kbuf = scratch in
    let vbuf = wrapping-add-i64 scratch 64 in
    let obuf = wrapping-add-i64 scratch 128 in
    let sbuf = wrapping-add-i64 scratch 256 in
    let ebuf = wrapping-add-i64 scratch 320 in
    let w = sim-world-new 0x123456789ABCDEF0 faults-clean in
    let wal-fd = sim-disk-open w 4096 4096 in
    let man-fd = sim-disk-open w 4096 16 in
    let sst-map = hash-table-new () in
    let ops = lsm-sim-storage-ops w 4096 1024 sst-map in
    let cfg = LsmConfig 65536 60000 64 4 4 64 4194304 16384 1 in
    case lsm-engine-new wal-fd man-fd cfg of
      None -> 1
      Some eng ->
        let e-init = lsm-engine-init ops eng in
        if not (io-error-is-ok e-init) then
          let _ = lsm-engine-destroy eng in 2
        else
          -- Phase 1: Put keys 0..29 (base 1000) -> flush to L0 -> compact L0->L1 -> compact L1->L2!
          let ok1 = put-range ops eng kbuf vbuf 0 30 1000 in
          let fl1 = lsm-flush ops eng in
          let c1 = lsm-compact ops eng in
          let c2 = lsm-compact ops eng in
          if not ok1 || ne-u32 fl1 lsm-ok || ne-u32 c1.cres-status compact-ok || ne-u32 c2.cres-status compact-ok then
            let _ = lsm-engine-destroy eng in 3
          else if ne-u32 (lsm-level-table-count eng 2) 1 || ne-u32 (lsm-level-table-count eng 0) 0 || ne-u32 (lsm-level-table-count eng 1) 0 then
            let _ = lsm-engine-destroy eng in 4
          else
            -- Phase 2: Delete keys 10..19 AND overwrite keys 0..4 (base 2000) -> flush to L0 -> compact L0->L1!
            -- Tombstones MUST be preserved at L1 (non-bottommost) so keys 10..19 NEVER resurrect from L2!
            let ok2 = del-range ops eng kbuf 10 20 && put-range ops eng kbuf vbuf 0 5 2000 in
            let fl2 = lsm-flush ops eng in
            let c3 = lsm-compact ops eng in
            if not ok2 || ne-u32 fl2 lsm-ok || ne-u32 c3.cres-status compact-ok then
              let _ = lsm-engine-destroy eng in 5
            else if ne-u64 c3.cres-tombstones-dropped 0 || ne-u32 (lsm-level-table-count eng 1) 1 then
              -- Non-bottommost L0->L1 MUST NOT drop tombstones!
              let _ = lsm-engine-destroy eng in 6
            else if not (check-present-range ops eng kbuf obuf 0 5 2000)
              || not (check-present-range ops eng kbuf obuf 5 10 1000)
              || not (check-absent-range ops eng kbuf obuf 10 20)
              || not (check-present-range ops eng kbuf obuf 20 30 1000) then
              let _ = lsm-engine-destroy eng in 7
            else
              -- Phase 3: Compact L1->L2 (bottommost!): tombstones delete L2 keys 10..19 AND are GC'd!
              let c4 = lsm-compact ops eng in
              if ne-u32 c4.cres-status compact-ok || ne-u64 c4.cres-tombstones-dropped 10 then
                let _ = lsm-engine-destroy eng in 8
              else if not (check-present-range ops eng kbuf obuf 0 5 2000)
                || not (check-present-range ops eng kbuf obuf 5 10 1000)
                || not (check-absent-range ops eng kbuf obuf 10 20)
                || not (check-present-range ops eng kbuf obuf 20 30 1000) then
                let _ = lsm-engine-destroy eng in 9
              else
                -- Phase 4: Cross-level sorted Range Scan spanning L2 + L0 + Active MemTable!
                -- Put keys 12..15 (base 3000) -> flush to L0; delete 22..24 and put 14 (9999) in Active MemTable.
                let ok4a = put-range ops eng kbuf vbuf 12 16 3000 in
                let fl4 = lsm-flush ops eng in
                let ok4b = del-range ops eng kbuf 22 25 in
                let _k14 = write-key kbuf 14 in
                let _v14 = raw-store-u64 vbuf 9999 in
                let rc14 = lsm-put-raw ops eng kbuf 8 vbuf 8 in
                if not ok4a || ne-u32 fl4 lsm-ok || not ok4b || ne-u32 rc14 lsm-ok then
                  let _ = lsm-engine-destroy eng in 10
                else
                  -- Scan [k0000003 .. k0000025]:
                  -- Live keys expected: 3,4 (2000+i), 5..9 (1000+i), 12,13 (3000+i), 14 (9999), 15 (3015), 20,21 (1000+i), 25 (1025)
                  -- Total = 2 + 5 + 2 + 1 + 1 + 2 + 1 = 14 live keys in strictly ascending order!
                  let _ws = write-key sbuf 3 in
                  let _we = write-key ebuf 25 in
                  let scan-bad = var-new False in
                  let prev-k = var-new (0 :: U64) in
                  let sum-v = var-new (0 :: U64) in
                  let scanned = lsm-range-scan-raw ops eng sbuf 8 ebuf 8 (\ka kl va vl _sq ->
                    if ne-u32 kl 8 || ne-u32 vl 8 then
                      let _ = var-write scan-bad True in False
                    else
                      -- Parse big-endian key ordering check by comparing against previous key bytes
                      let kv = raw-load-u64 va in
                      let _ = var-write sum-v (wrapping-add-u64 (var-read sum-v) kv) in
                      let knum = (wrapping-add-u64 (wrapping-mul-u64 (u8-to-u64 (wrapping-sub-u8 (raw-load-u8 (wrapping-add-i64 ka 6)) 48)) 10)
                                                   (u8-to-u64 (wrapping-sub-u8 (raw-load-u8 (wrapping-add-i64 ka 7)) 48))) in
                      if le-u64 knum (var-read prev-k) then
                        let _ = var-write scan-bad True in False
                      else
                        let _ = var-write prev-k knum in True) in
                  -- Expected sum:
                  -- (2003+2004) + (1005+1006+1007+1008+1009) + (3012+3013) + 9999 + 3015 + (1020+1021) + 1025
                  -- = 4007 + 5035 + 6025 + 9999 + 3015 + 2041 + 1025 = 31147
                  if var-read scan-bad || ne-u32 scanned 14 || ne-u64 (var-read sum-v) 31147 then
                    let _ = lsm-engine-destroy eng in 11
                  else
                    -- Phase 5: Bloom negative lookup skip & S3-FIFO page cache hit verification
                    let ok5 = put-even-keys ops eng kbuf vbuf 100 300 50000 in
                    let fl5 = lsm-flush ops eng in
                    let skips-before = lsm-bloom-skips eng in
                    let ok-neg = probe-bloom-negatives ops eng kbuf obuf 100 300 in
                    let skips-after = lsm-bloom-skips eng in
                    let skips-delta = wrapping-sub-u64 skips-after skips-before in
                    -- Warm cache for even keys 200..220, then re-read and assert S3-FIFO cache hits!
                    let _warm = check-present-range ops eng kbuf obuf 0 5 2000 in
                    let hits-before = lsm-cache-hits eng in
                    let reads-before = lsm-disk-reads eng in
                    let ok-hot = check-present-range ops eng kbuf obuf 0 5 2000 in
                    let hits-after = lsm-cache-hits eng in
                    let reads-after = lsm-disk-reads eng in
                    if not ok5 || ne-u32 fl5 lsm-ok || not ok-neg || lt-u64 skips-delta 150 then
                      let _ = lsm-engine-destroy eng in 12
                    else if not ok-hot || le-u64 hits-after hits-before || ne-u64 reads-after reads-before then
                      let _ = lsm-engine-destroy eng in 13
                    else
                      -- Phase 6: Castagnoli CRC32C tamper detection on SSTable data block!
                      -- Find an L2 SSTable, flip 1 byte in data page 0 on its SimDisk, reopen fresh engine (cold cache),
                      -- and verify lsm-get-raw returns lsm-status-corrupt!
                      let vm = lsm-manifest eng in
                      let t0 = version-manifest-get-table vm 0 in
                      let t0-fd = sst-file-fd t0 in
                      let _d1 = lsm-engine-destroy eng in
                      case sim-disk-pread w t0-fd 0 4096 of
                        Err _ -> 14
                        Ok blk-bytes ->
                          if 42 < bytes-len blk-bytes then
                            let orig = bytes-get-u8 blk-bytes 42 in
                            let _flip = bytes-set-u8 blk-bytes 42 (bit-xor-u8 orig 1) in
                            let _pw = sim-disk-pwrite w t0-fd 0 blk-bytes in
                            let _fs = sim-disk-fsync w t0-fd in
                            case lsm-engine-new wal-fd man-fd cfg of
                              None -> 15
                              Some eng2 ->
                                let rec = lsm-recover ops eng2 in
                                if ne-u32 rec.lrr-status lsm-ok then
                                  let _ = lsm-engine-destroy eng2 in 16
                                else
                                  -- Key 0 lives in L2 SSTable page 0 (now tampered!)
                                  let _k0 = write-key kbuf 0 in
                                  let r-corrupt = lsm-get-raw ops eng2 kbuf 8 obuf 64 in
                                  let _d2 = lsm-engine-destroy eng2 in
                                  if ne-u32 r-corrupt.lg-status lsm-status-corrupt then 17
                                  else 0
                          else 18

  main :: forall (r :: Region). Unit ->{IO, IO r, MVar, Mut r} Int
  main _ =
    let s-u64 = engine-dma-alloc 4096 4096 in
    if eq-u64 s-u64 0 then 99
    else
      let rc = run-lifecycle (wrapping-u64-to-i64 s-u64) in
      let _f = engine-dma-free s-u64 4096 in
      int-from-i64 (u32-to-i64 rc)
"#;

    build_and_run_leak_checked("full-lifecycle-compaction-tamper", src, 0);
}

// =========================================================================
// 3. 5,000-Seed Deterministic Crash + Compaction Chaos Suite
// =========================================================================

#[test]
fn store_lsm_5000_seed_crash_and_compaction_chaos() {
    let src = r#"
module Main where
  import Data.Bool
  import Data.Bytes
  import Data.Machine
  import Data.Nat
  import Data.Option
  import Data.String
  import Data.Mutable.HashTable
  import Data.Mutable.Var
  import Engine.Sim
  import Engine.Sim.Faults
  import Engine.Types
  import Prim.Atomic
  import Store.Lsm.Compaction
  import Store.Lsm.Engine
  import Text.Show

  foreign import ccall "write" c-write :: I32 -> I64 -> I64 ->{IO} I64

  write-str :: String ->{IO} Unit
  write-str s =
    let b = string-to-bytes s in
    let _ = c-write 1 (bytes-data b) (nat-to-i64 (bytes-len b)) in
    let _ = bytes-len b in
    ()

  -- 16-key reference linear KV model stored in DMA scratch (0 allocs):
  --   ref-pres[0..15] at scratch + 256 (`U32` 0/1 per key)
  --   ref-vals[0..15] at scratch + 384 (`U64` value per key)
  #[inline(always)]
  #[no-alloc]
  write-chaos-key :: I64 -> U32 ->{MVar} Unit
  write-chaos-key buf idx =
    let d1 = div-u32 idx 10 in
    let d0 = rem-u32 idx 10 in
    let _0 = raw-store-u32 buf 0x5F79656B in
    let _1 = raw-store-u8 (wrapping-add-i64 buf 4) 48 in
    let _2 = raw-store-u8 (wrapping-add-i64 buf 5) 48 in
    let _3 = raw-store-u8 (wrapping-add-i64 buf 6) (wrapping-add-u8 48 (wrapping-u32-to-u8 d1)) in
    raw-store-u8 (wrapping-add-i64 buf 7) (wrapping-add-u8 48 (wrapping-u32-to-u8 d0))

  #[no-alloc]
  clear-ref-model :: I64 -> U32 ->{MVar} Unit
  clear-ref-model sc i =
    if ge-u32 i 16 then ()
    else
      let _0 = raw-store-u32 (wrapping-add-i64 (wrapping-add-i64 sc 256) (wrapping-shl-i64 (u32-to-i64 i) 2)) 0 in
      let _1 = raw-store-u64 (wrapping-add-i64 (wrapping-add-i64 sc 384) (wrapping-shl-i64 (u32-to-i64 i) 3)) 0 in
      clear-ref-model sc (wrapping-add-u32 i 1)

  #[inline(always)]
  #[no-alloc]
  ref-set :: I64 -> U32 -> U64 ->{MVar} Unit
  ref-set sc k v =
    let _0 = raw-store-u32 (wrapping-add-i64 (wrapping-add-i64 sc 256) (wrapping-shl-i64 (u32-to-i64 k) 2)) 1 in
    raw-store-u64 (wrapping-add-i64 (wrapping-add-i64 sc 384) (wrapping-shl-i64 (u32-to-i64 k) 3)) v

  #[inline(always)]
  #[no-alloc]
  ref-del :: I64 -> U32 ->{MVar} Unit
  ref-del sc k =
    raw-store-u32 (wrapping-add-i64 (wrapping-add-i64 sc 256) (wrapping-shl-i64 (u32-to-i64 k) 2)) 0

  #[inline(always)]
  #[no-alloc]
  ref-is-live :: I64 -> U32 ->{MVar} Bool
  ref-is-live sc k =
    ne-u32 (raw-load-u32 (wrapping-add-i64 (wrapping-add-i64 sc 256) (wrapping-shl-i64 (u32-to-i64 k) 2))) 0

  #[inline(always)]
  #[no-alloc]
  ref-val :: I64 -> U32 ->{MVar} U64
  ref-val sc k =
    raw-load-u64 (wrapping-add-i64 (wrapping-add-i64 sc 384) (wrapping-shl-i64 (u32-to-i64 k) 3))

  #[no-alloc]
  ref-live-count :: I64 -> U32 -> U32 ->{MVar} U32
  ref-live-count sc i acc =
    if ge-u32 i 16 then acc
    else
      let next = if ref-is-live sc i then wrapping-add-u32 acc 1 else acc in
      ref-live-count sc (wrapping-add-u32 i 1) next

  -- Crash all virtual SSTable disks in `sst-map` for ids `1..max-id`.
  crash-sst-disks :: forall (r :: Region). SimWorld r -> HashTable r Nat I32 -> U32 -> U32 ->{Mut r} Unit
  crash-sst-disks w sst-map fid limit =
    if ge-u32 fid limit then ()
    else
      let _ = (case hash-table-lookup sst-map (u32-to-nat fid) of
          Some raw ->
            let _c = sim-disk-crash-power-loss! w (fd-of raw) in ()
          None -> ()) in
      crash-sst-disks w sst-map (wrapping-add-u32 fid 1) limit

  -- Verify 100% point-lookup equality across all 16 keys against the reference linear model.
  verify-all-keys :: forall (r :: Region). LsmStorageOps r -> LsmEngine -> I64 -> U32 ->{IO, IO r, MVar, Mut r} U32
  verify-all-keys ops eng sc k =
    if ge-u32 k 16 then 0
    else
      let kbuf = sc in
      let obuf = wrapping-add-i64 sc 128 in
      let _wk = write-chaos-key kbuf k in
      let r = lsm-get-raw ops eng kbuf 8 obuf 64 in
      if ref-is-live sc k then
        if ne-u32 r.lg-status lsm-status-found then 30
        else if ne-u32 r.lg-val-len 8 then 31
        else if ne-u64 (raw-load-u64 obuf) (ref-val sc k) then 32
        else verify-all-keys ops eng sc (wrapping-add-u32 k 1)
      else
        if ne-u32 r.lg-status lsm-status-not-found then 33
        else verify-all-keys ops eng sc (wrapping-add-u32 k 1)

  -- Verify full range scan matches the reference linear model (exact live count + values + order).
  verify-range-scan :: forall (r :: Region). LsmStorageOps r -> LsmEngine -> I64 ->{IO, IO r, MVar, Mut r} U32
  verify-range-scan ops eng sc =
    let bad = var-new False in
    let last-k = var-new (-1 :: I32) in
    let emitted = lsm-range-scan-raw ops eng 0 0 0 0 (\ka kl va vl _sq ->
      if ne-u32 kl 8 || ne-u32 vl 8 then
        let _ = var-write bad True in False
      else
        let d1 = u8-to-u32 (wrapping-sub-u8 (raw-load-u8 (wrapping-add-i64 ka 6)) 48) in
        let d0 = u8-to-u32 (wrapping-sub-u8 (raw-load-u8 (wrapping-add-i64 ka 7)) 48) in
        let k = wrapping-add-u32 (wrapping-mul-u32 d1 10) d0 in
        let ki = wrapping-u32-to-i32 k in
        if ge-u32 k 16 || le-i32 ki (var-read last-k) then
          let _ = var-write bad True in False
        else if not (ref-is-live sc k) || ne-u64 (raw-load-u64 va) (ref-val sc k) then
          let _ = var-write bad True in False
        else
          let _ = var-write last-k ki in True) in
    if var-read bad then 35
    else if ne-u32 emitted (ref-live-count sc 0 0) then 36
    else 0

  -- Execute `steps` randomized operations on seed `seed-id`:
  --   0..4  : put / overwrite
  --   5..6  : delete
  --   7     : flush MemTable -> L0 SSTable + manifest sync
  --   8     : leveled compaction (L0->L1 or L1->L2) + manifest sync
  --   9     : clean power-loss crash (drop MemTable/cache) + lsm-recover
  --   10..11: torn uncommitted WAL tail + power-loss crash (100% torn sector) + lsm-recover
  chaos-step-loop
    :: forall (r :: Region).
       SimWorld r
    -> HashTable r Nat I32
    -> LsmStorageOps r
    -> Fd
    -> Fd
    -> LsmConfig
    -> LsmEngine
    -> I64
    -> U32
    -> U32
    -> U64
    ->{IO, IO r, MVar, Mut r} U32
  chaos-step-loop w sst-map ops wal-fd man-fd cfg eng sc step limit seed-val =
    if ge-u32 step limit then
      let rc1 = verify-all-keys ops eng sc 0 in
      let rc2 = if eq-u32 rc1 0 then verify-range-scan ops eng sc else rc1 in
      let _d = lsm-engine-destroy eng in
      rc2
    else
      let r0 = sim-world-next-u64 w in
      let op = wrapping-u64-to-u32 (rem-u64 r0 12) in
      let k = wrapping-u64-to-u32 (bit-and-u64 (wrapping-shr-u64 r0 8) 15) in
      let val = bit-xor-u64 (wrapping-mul-u64 (wrapping-add-u64 seed-val (u32-to-u64 step)) 0x9E3779B97F4A7C15) (u32-to-u64 k) in
      let kbuf = sc in
      let vbuf = wrapping-add-i64 sc 64 in
      let _wk = write-chaos-key kbuf k in
      let _wv = raw-store-u64 vbuf val in
      if lt-u32 op 5 then
        let rc = lsm-put-raw ops eng kbuf 8 vbuf 8 in
        if ne-u32 rc lsm-ok then
          let _d = lsm-engine-destroy eng in 10
        else
          let _rm = ref-set sc k val in
          chaos-step-loop w sst-map ops wal-fd man-fd cfg eng sc (wrapping-add-u32 step 1) limit seed-val
      else if lt-u32 op 7 then
        let rc = lsm-delete-raw ops eng kbuf 8 in
        if ne-u32 rc lsm-ok then
          let _d = lsm-engine-destroy eng in 11
        else
          let _rm = ref-del sc k in
          chaos-step-loop w sst-map ops wal-fd man-fd cfg eng sc (wrapping-add-u32 step 1) limit seed-val
      else if eq-u32 op 7 then
        let rc = lsm-flush ops eng in
        if ne-u32 rc lsm-ok then
          let _d = lsm-engine-destroy eng in 12
        else
          chaos-step-loop w sst-map ops wal-fd man-fd cfg eng sc (wrapping-add-u32 step 1) limit seed-val
      else if eq-u32 op 8 then
        let res = lsm-compact ops eng in
        if ne-u32 res.cres-status compact-ok && ne-u32 res.cres-status compact-err-empty then
          let _d = lsm-engine-destroy eng in 13
        else
          chaos-step-loop w sst-map ops wal-fd man-fd cfg eng sc (wrapping-add-u32 step 1) limit seed-val
      else
        -- Crash & Recover!
        --   op == 9  : clean power-loss crash (drops volatile MemTable & S3-FIFO cache)
        --   op == 10 : torn uncommitted WAL tail (2500B payload spanning 4 KiB half-sector tear at byte 2048!)
        --   op == 11 : silent bit-flip in uncommitted WAL tail block (rejected by Castagnoli CRC32C!)
        let _tear = (if eq-u32 op 10 then
            let _wv2 = raw-store-u64 (wrapping-add-i64 sc 1024) 0xDEADBEEFCAFEBABE in
            let _wv3 = raw-store-u64 (wrapping-add-i64 sc 3200) 0xFEEDFACE12345678 in
            let _st = lsm-stage-unfsynced-put-raw ops eng kbuf 8 (wrapping-add-i64 sc 1024) 2500 in
            let _sf = sim-world-set-faults w (SimFaultConfig 0 0 0 0 0 0 0 0 0 1000000 0 0) in
            ()
          else if eq-u32 op 11 then
            let _sf = sim-world-set-faults w (SimFaultConfig 0 0 0 0 0 0 0 0 0 0 1000000 0) in
            let _st = lsm-stage-unfsynced-delete-raw ops eng kbuf 8 in
            let _fs = sim-disk-fsync w wal-fd in
            let _sf2 = sim-world-set-faults w faults-clean in
            ()
          else
            sim-world-set-faults w faults-clean) in
        let max-fid = version-manifest-next-file-id (lsm-manifest eng) in
        let _cw = sim-disk-crash-power-loss! w wal-fd in
        let _cm = sim-disk-crash-power-loss! w man-fd in
        let _cs = crash-sst-disks w sst-map 1 max-fid in
        let _clr-f = sim-world-set-faults w faults-clean in
        let _d = lsm-engine-destroy eng in
        -- Reopen a brand-new LsmEngine (empty volatile MemTables & S3-FIFO cache) and recover!
        case lsm-engine-new wal-fd man-fd cfg of
          None -> 14
          Some eng2 ->
            let rep = lsm-recover ops eng2 in
            if ne-u32 rep.lrr-status lsm-ok then
              let _d2 = lsm-engine-destroy eng2 in 15
            else
              let vrc = verify-all-keys ops eng2 sc 0 in
              if ne-u32 vrc 0 then
                let _d2 = lsm-engine-destroy eng2 in vrc
              else
                chaos-step-loop w sst-map ops wal-fd man-fd cfg eng2 sc (wrapping-add-u32 step 1) limit seed-val

  run-one-seed :: forall (r :: Region). I64 -> U32 ->{IO, IO r, MVar, Mut r} U32
  run-one-seed sc seed-idx =
    let seed-val = wrapping-add-u64 (u32-to-u64 seed-idx) 0x6C736D5F6368616F in
    let _cl = clear-ref-model sc 0 in
    let w = sim-world-new seed-val faults-clean in
    let wal-fd = sim-disk-open w 4096 1024 in
    let man-fd = sim-disk-open w 4096 8 in
    let sst-map = hash-table-new () in
    let ops = lsm-sim-storage-ops w 4096 256 sst-map in
    let cfg = LsmConfig 16384 6144 16 2 2 16 131072 8192 1 in
    case lsm-engine-new wal-fd man-fd cfg of
      None -> 20
      Some eng ->
        let e-init = lsm-engine-init ops eng in
        if not (io-error-is-ok e-init) then
          let _d = lsm-engine-destroy eng in 21
        else
          chaos-step-loop w sst-map ops wal-fd man-fd cfg eng sc 0 18 seed-val

  run-all-seeds :: forall (r :: Region). I64 -> U32 -> U32 ->{IO, IO r, MVar, Mut r} U32
  run-all-seeds sc cur total =
    if ge-u32 cur total then 0
    else
      let rc = run-one-seed sc cur in
      if ne-u32 rc 0 then
        let _p1 = write-str "FAIL_SEED=" in
        let _p2 = write-str (show (u32-to-nat cur)) in
        let _p3 = write-str " RC=" in
        let _p4 = write-str (show (u32-to-nat rc)) in
        let _p5 = write-str "\n" in
        rc
      else run-all-seeds sc (wrapping-add-u32 cur 1) total

  main :: forall (r :: Region). Unit ->{IO, IO r, MVar, Mut r} Int
  main _ =
    let sc-u64 = engine-dma-alloc 8192 4096 in
    if eq-u64 sc-u64 0 then 99
    else
      let sc = wrapping-u64-to-i64 sc-u64 in
      let rc = run-all-seeds sc 0 5000 in
      let _f = engine-dma-free sc-u64 8192 in
      let _p = if eq-u32 rc 0 then write-str "CHAOS_SEEDS_PASSED=5000\n" else () in
      int-from-i64 (u32-to-i64 rc)
"#;

    let t0 = Instant::now();
    let (stdout, _stderr) = build_and_run_leak_checked("chaos-5000-seeds", src, 0);
    let elapsed = t0.elapsed();
    assert!(
        stdout.contains("CHAOS_SEEDS_PASSED=5000"),
        "expected CHAOS_SEEDS_PASSED=5000 in stdout:\n{stdout}"
    );
    eprintln!(
        "[Store.Lsm.Engine 5,000-seed crash+compaction chaos] 5,000/5,000 seeds passed (incl. compile+run): {:.2}s, leaked=0",
        elapsed.as_secs_f64()
    );
}

// =========================================================================
// 4. Live macOS F_NOCACHE persistence + reopen recovery + 50,000 steady-state
//    point lookups (p99 < 250 us, allocs == 0, atomic_rc == 0, leaked == 0)
// =========================================================================

#[cfg(target_os = "macos")]
#[test]
fn store_lsm_darwin_f_nocache_persistence_and_50k_zero_alloc_lookups() {
    let tmp_dir = fresh_dir("darwin-live-lsm");
    let wal_path = tmp_dir.join("lsm.wal");
    let man_path = tmp_dir.join("lsm.manifest");
    let dir_escaped = tmp_dir
        .to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"");
    let wal_escaped = wal_path
        .to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"");
    let man_escaped = man_path
        .to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"");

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
  import Engine.Types
  import Prim.Atomic
  import Prim.Sys.Io.Darwin
  import Store.Lsm.Bloom
  import Store.Lsm.BufferPool
  import Store.Lsm.MemTable
  import Store.Lsm.Compaction
  import Store.Lsm.Engine
  import Text.Show

  foreign import ccall "write" c-write :: I32 -> I64 -> I64 ->{IO} I64

  write-str :: String ->{IO} Unit
  write-str s =
    let b = string-to-bytes s in
    let _ = c-write 1 (bytes-data b) (nat-to-i64 (bytes-len b)) in
    let _ = bytes-len b in
    ()

  write-kv :: String -> U64 ->{IO} Unit
  write-kv prefix v =
    let _0 = write-str prefix in
    let _1 = write-str (show (nat-from-i64 (mask-i64 (wrapping-u64-to-i64 v) 9223372036854775807))) in
    write-str "\n"

  #[inline(always)]
  #[no-alloc]
  write-live-key :: I64 -> U32 ->{MVar} Unit
  write-live-key buf idx =
    let d3 = div-u32 idx 1000 in
    let r3 = rem-u32 idx 1000 in
    let d2 = div-u32 r3 100 in
    let r2 = rem-u32 r3 100 in
    let d1 = div-u32 r2 10 in
    let d0 = rem-u32 r2 10 in
    let _0 = raw-store-u32 buf 0x6D736C6B in
    let _1 = raw-store-u8 (wrapping-add-i64 buf 4) (wrapping-add-u8 48 (wrapping-u32-to-u8 d3)) in
    let _2 = raw-store-u8 (wrapping-add-i64 buf 5) (wrapping-add-u8 48 (wrapping-u32-to-u8 d2)) in
    let _3 = raw-store-u8 (wrapping-add-i64 buf 6) (wrapping-add-u8 48 (wrapping-u32-to-u8 d1)) in
    raw-store-u8 (wrapping-add-i64 buf 7) (wrapping-add-u8 48 (wrapping-u32-to-u8 d0))

  put-batch :: forall (r :: Region). LsmStorageOps r -> LsmEngine -> I64 -> I64 -> U32 -> U32 -> U64 ->{IO, IO r, MVar, Mut r} Bool
  put-batch ops eng kbuf vbuf i end base =
    if ge-u32 i end then True
    else
      let _k = write-live-key kbuf i in
      let _v = raw-store-u64 vbuf (wrapping-add-u64 base (u32-to-u64 i)) in
      let rc = lsm-put-raw ops eng kbuf 8 vbuf 8 in
      if ne-u32 rc lsm-ok then False
      else put-batch ops eng kbuf vbuf (wrapping-add-u32 i 1) end base

  del-batch :: forall (r :: Region). LsmStorageOps r -> LsmEngine -> I64 -> U32 -> U32 ->{IO, IO r, MVar, Mut r} Bool
  del-batch ops eng kbuf i end =
    if ge-u32 i end then True
    else
      let _k = write-live-key kbuf i in
      let rc = lsm-delete-raw ops eng kbuf 8 in
      if ne-u32 rc lsm-ok then False
      else del-batch ops eng kbuf (wrapping-add-u32 i 1) end

  verify-live-range :: forall (r :: Region). LsmStorageOps r -> LsmEngine -> I64 -> I64 -> U32 -> U32 -> U64 ->{IO, IO r, MVar, Mut r} Bool
  verify-live-range ops eng kbuf obuf i end base =
    if ge-u32 i end then True
    else
      let _k = write-live-key kbuf i in
      let r = lsm-get-raw ops eng kbuf 8 obuf 64 in
      if ne-u32 r.lg-status lsm-status-found || ne-u32 r.lg-val-len 8 then False
      else if ne-u64 (raw-load-u64 obuf) (wrapping-add-u64 base (u32-to-u64 i)) then False
      else verify-live-range ops eng kbuf obuf (wrapping-add-u32 i 1) end base

  verify-del-range :: forall (r :: Region). LsmStorageOps r -> LsmEngine -> I64 -> I64 -> U32 -> U32 ->{IO, IO r, MVar, Mut r} Bool
  verify-del-range ops eng kbuf obuf i end =
    if ge-u32 i end then True
    else
      let _k = write-live-key kbuf i in
      let r = lsm-get-raw ops eng kbuf 8 obuf 64 in
      if ne-u32 r.lg-status lsm-status-not-found then False
      else verify-del-range ops eng kbuf obuf (wrapping-add-u32 i 1) end

  -- 50,000 steady-state point lookups mixing:
  --   * Active MemTable hits (keys 150..199)
  --   * S3-FIFO + BlockedBloom + SSTable cache hits (keys 0..99, 120..149)
  --   * Deleted/Bloom-skipped negative lookups (keys 100..119, 500..549)
  -- Records latency in 1-microsecond histogram buckets [0..511] (511 = >= 511 us)
  -- inside DMA `hist` with ZERO heap allocations and ZERO atomic RC ops!
  hot-lookup50k :: LsmEngine -> I64 -> I64 -> I64 -> U32 -> U32 -> U32 ->{IO, MVar} U32
  hot-lookup50k eng kbuf obuf hist i limit ok-acc =
    if ge-u32 i limit then ok-acc
    else
      let sel = rem-u32 i 250 in
      let k = if lt-u32 sel 200 then sel else wrapping-add-u32 sel 300 in
      let _wk = write-live-key kbuf k in
      let t0 = darwin-clock-monotonic-ns () in
      let res = lsm-get-cached-raw eng kbuf 8 obuf 64 in
      let t1 = darwin-clock-monotonic-ns () in
      let dt-ns = saturating-sub-u64 t1 t0 in
      let dt-us = div-u64 dt-ns 1000 in
      let bkt = if gt-u64 dt-us 511 then (511 :: U32) else wrapping-u64-to-u32 dt-us in
      let bp = wrapping-add-i64 hist (wrapping-shl-i64 (u32-to-i64 bkt) 2) in
      let _hb = raw-store-u32 bp (wrapping-add-u32 (raw-load-u32 bp) 1) in
      let good = (if lt-u32 k 100 then
          if eq-u32 res.lg-status lsm-status-found then eq-u64 (raw-load-u64 obuf) (wrapping-add-u64 10000 (u32-to-u64 k)) else eq-u32 0 1
        else if lt-u32 k 120 then
          eq-u32 res.lg-status lsm-status-not-found
        else if lt-u32 k 200 then
          if eq-u32 res.lg-status lsm-status-found then eq-u64 (raw-load-u64 obuf) (wrapping-add-u64 20000 (u32-to-u64 k)) else eq-u32 0 1
        else
          eq-u32 res.lg-status lsm-status-not-found) in
      let next-ok = if good then wrapping-add-u32 ok-acc 1 else ok-acc in
      hot-lookup50k eng kbuf obuf hist (wrapping-add-u32 i 1) limit next-ok

  -- Compute percentile bucket (in microseconds) from 512-bucket histogram.
  hist-percentile :: I64 -> U32 -> U32 -> U32 ->{MVar} U32
  hist-percentile hist i cum goal =
    if ge-u32 i 512 then 511
    else
      let c = raw-load-u32 (wrapping-add-i64 hist (wrapping-shl-i64 (u32-to-i64 i) 2)) in
      let next = wrapping-add-u32 cum c in
      if ge-u32 next goal then i
      else hist-percentile hist (wrapping-add-u32 i 1) next goal

  run-live-darwin :: forall (r :: Region). I64 ->{IO, IO r, MVar, Mut r} U32
  run-live-darwin sc =
    let kbuf = sc in
    let vbuf = wrapping-add-i64 sc 64 in
    let obuf = wrapping-add-i64 sc 128 in
    let hist = wrapping-add-i64 sc 4096 in
    let dir-path = string-to-bytes "__LSM_DIR__" in
    let wal-path = string-to-bytes "__WAL_PATH__" in
    let man-path = string-to-bytes "__MAN_PATH__" in
    let create-flags = wrapping-i64-to-i32 (bit-or-i64 (bit-or-i64 o-rdwr o-creat) o-trunc) in
    let reopen-flags = wrapping-i64-to-i32 o-rdwr in
    let ops = lsm-darwin-storage-ops dir-path in
    let cfg = LsmConfig 65536 56000 64 4 4 64 4194304 16384 1 in
    case (darwin-open-direct wal-path create-flags, darwin-open-direct man-path create-flags) of
      (Ok wfd1, Ok mfd1) ->
        case lsm-engine-new wfd1 mfd1 cfg of
          None ->
            let _0 = darwin-close-fd wfd1 in
            let _1 = darwin-close-fd mfd1 in 1
          Some eng1 ->
            let e-init = lsm-engine-init ops eng1 in
            -- Batch 1: keys 0..119 (base 10000) -> flush -> compact L0->L1 -> compact L1->L2
            let ok1 = put-batch ops eng1 kbuf vbuf 0 120 10000 in
            let fl1 = lsm-flush ops eng1 in
            let c1 = lsm-compact ops eng1 in
            let c2 = lsm-compact ops eng1 in
            -- Batch 2: delete 100..119, put 120..149 (base 20000) -> flush to L0 -> compact L0->L1
            let ok2 = del-batch ops eng1 kbuf 100 120 && put-batch ops eng1 kbuf vbuf 120 150 20000 in
            let fl2 = lsm-flush ops eng1 in
            let c3 = lsm-compact ops eng1 in
            -- Batch 3: put 150..199 (base 20000) left in WAL + Active MemTable (unflushed!)
            let ok3 = put-batch ops eng1 kbuf vbuf 150 200 20000 in
            let _d1 = lsm-engine-destroy-with ops eng1 in
            let _cw1 = darwin-close-fd wfd1 in
            let _cm1 = darwin-close-fd mfd1 in
            if not (io-error-is-ok e-init) || not ok1 || ne-u32 fl1 lsm-ok || ne-u32 c1.cres-status compact-ok || ne-u32 c2.cres-status compact-ok then 2
            else if not ok2 || ne-u32 fl2 lsm-ok || ne-u32 c3.cres-status compact-ok || not ok3 then 3
            else
              -- Reopen completely fresh F_NOCACHE fds and recover!
              case (darwin-open-direct wal-path reopen-flags, darwin-open-direct man-path reopen-flags) of
                (Ok wfd2, Ok mfd2) ->
                  case lsm-engine-new wfd2 mfd2 cfg of
                    None ->
                      let _0 = darwin-close-fd wfd2 in
                      let _1 = darwin-close-fd mfd2 in 4
                    Some eng2 ->
                      let rep = lsm-recover ops eng2 in
                      if ne-u32 rep.lrr-status lsm-ok || ne-u64 rep.lrr-wal-replayed 50 then
                        let _d2 = lsm-engine-destroy-with ops eng2 in
                        let _cw2 = darwin-close-fd wfd2 in
                        let _cm2 = darwin-close-fd mfd2 in 5
                      else
                        -- Verify every live and deleted key (also warms S3-FIFO cache for all SSTable pages!)
                        let v-ok = (verify-live-range ops eng2 kbuf obuf 0 100 10000
                          && verify-del-range ops eng2 kbuf obuf 100 120
                          && verify-live-range ops eng2 kbuf obuf 120 200 20000) in
                        if not v-ok then
                          let _d2 = lsm-engine-destroy-with ops eng2 in
                          let _cw2 = darwin-close-fd wfd2 in
                          let _cm2 = darwin-close-fd mfd2 in 6
                        else
                          -- Steady-state 50,000 point-lookup benchmark:
                          -- assert p99 < 250 us, allocs == 0, atomic_rc == 0!
                          let _rst = engine-thread-counters-reset () in
                          let ok-cnt = hot-lookup50k eng2 kbuf obuf hist 0 50000 0 in
                          let allocs = engine-thread-alloc-count () in
                          let atomic-rcs = engine-thread-atomic-rc-count () in
                          let p50-us = hist-percentile hist 0 0 25000 in
                          let p99-us = hist-percentile hist 0 0 49500 in
                          let _p0 = write-kv "LOOKUP_OK=" (u32-to-u64 ok-cnt) in
                          let _p1 = write-kv "P50_US=" (u32-to-u64 p50-us) in
                          let _p2 = write-kv "P99_US=" (u32-to-u64 p99-us) in
                          let _p3 = write-kv "ALLOCS=" allocs in
                          let _p4 = write-kv "ATOMIC_RC=" atomic-rcs in
                          let _d2 = lsm-engine-destroy-with ops eng2 in
                          let _cw2 = darwin-close-fd wfd2 in
                          let _cm2 = darwin-close-fd mfd2 in
                          if ne-u32 ok-cnt 50000 then 10
                          else if ne-u64 allocs 0 then 11
                          else if ne-u64 atomic-rcs 0 then 12
                          else if ge-u32 p99-us 250 then 13
                          else 0
                _ -> 14
      _ -> 15

  main :: forall (r :: Region). Unit ->{IO, IO r, MVar, Mut r} Int
  main _ =
    let sc-u64 = engine-dma-alloc 8192 4096 in
    if eq-u64 sc-u64 0 then 99
    else
      let rc = run-live-darwin (wrapping-u64-to-i64 sc-u64) in
      let _f = engine-dma-free sc-u64 8192 in
      int-from-i64 (u32-to-i64 rc)
"#
    .replace("__LSM_DIR__", &dir_escaped)
    .replace("__WAL_PATH__", &wal_escaped)
    .replace("__MAN_PATH__", &man_escaped);

    let (stdout, _stderr) =
        build_and_run_leak_checked("darwin-f-nocache-and-50k-lookups", &src, 0);
    let _ = std::fs::remove_dir_all(&tmp_dir);

    let parse_metric = |prefix: &str| -> u64 {
        stdout
            .lines()
            .find(|l| l.starts_with(prefix))
            .unwrap_or_else(|| panic!("missing {prefix} in stdout:\n{stdout}"))
            .trim_start_matches(prefix)
            .trim()
            .parse()
            .expect("parse metric")
    };
    let ok = parse_metric("LOOKUP_OK=");
    let p50 = parse_metric("P50_US=");
    let p99 = parse_metric("P99_US=");
    let allocs = parse_metric("ALLOCS=");
    let atomic_rc = parse_metric("ATOMIC_RC=");
    assert_eq!(ok, 50000);
    assert_eq!(allocs, 0);
    assert_eq!(atomic_rc, 0);
    assert!(p99 < 250, "expected p99 < 250 us, got p99={p99} us");
    eprintln!(
        "[Store.Lsm.Engine live macOS F_NOCACHE + 50k lookups] ok={ok}/50000 p50={p50}us p99={p99}us allocs={allocs} atomic_rc={atomic_rc} leaked=0"
    );
}
