//! Comprehensive integration, POD ABI layout, `#[no-alloc]` audit, adversarial
//! L4/L7 DoS simulation suite, live unified `Net.Http.Server` DoS defense test,
//! and 100,000-cycle zero-allocation / zero-atomic-RC / leak-checked benchmark
//! for `Engine.Security.Dos` (Wave 7C `w7c-dos-shield`).
//!
//! Routed through `common::drive_with_profile_opts` / `common::check_interfaces`
//! so the exact same suite runs against both the Rust seed and Stage 3.

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::{DriverOptions, Mode, Package};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

const STDLIB_PKG: &str = include_str!("../prelude/.cinchpkg");

fn fresh_dir(tag: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "cinch-engine-security-dos-{tag}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn build_and_run_leak_checked(tag: &str, src: &str, expected_code: i32) -> (String, String) {
    let dir = fresh_dir(tag);
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    let exe = dir.join(format!("dos-{tag}"));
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
        .env("CINCH_HEAP_LIMIT", "128M")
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
// 1. Manifest Registration, POD ABI Layouts (`DosPolicy`, `ConnDosState`,
//    `DosTelemetry`), and Compile-Time `#[no-alloc]` Hot-Path Interface Audit
// =========================================================================

#[test]
fn engine_security_dos_manifest_pod_layouts_and_no_alloc_audit() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/.cinchpkg");
    let entry = pkg
        .modules
        .iter()
        .find(|m| m.name == "Engine.Security.Dos")
        .expect("Engine.Security.Dos missing from seed/prelude/.cinchpkg modules");
    assert_eq!(entry.path, "Engine/Security/Dos.cinch");

    let pos_types = pkg
        .order
        .iter()
        .position(|n| n == "Engine.Types")
        .expect("Engine.Types in order");
    let pos_dos = pkg
        .order
        .iter()
        .position(|n| n == "Engine.Security.Dos")
        .expect("Engine.Security.Dos in order");
    let pos_server = pkg
        .order
        .iter()
        .position(|n| n == "Net.Http.Server")
        .expect("Net.Http.Server in order");
    assert!(pos_types < pos_dos, "Engine.Security.Dos must follow Engine.Types");
    assert!(
        pos_dos < pos_server,
        "Engine.Security.Dos must precede Net.Http.Server"
    );

    // Compile-time #[no-alloc] audit across EVERY hot-path guard function & builder
    let dir = fresh_dir("no-alloc-audit");
    std::fs::write(
        dir.join("Main.cinch"),
        r#"
module Main where
  import Data.Bool
  import Data.Machine
  import Engine.Security.Dos
  import Engine.Types

  #[no-alloc]
  audit-dos-all-hot :: DosGuard -> I64 -> I64 -> U64 ->{MVar} U32
  audit-dos-all-hot g cds tx now-ns =
    let p0 = dos-policy-default () in
    let p1 = dos-policy-strict () in
    let p2 = dos-policy-permissive () in
    let p3 = (dos-with-header-timeout 5000000000 1000000000
      (dos-with-min-header-rate 512 8192 32 4096
        (dos-with-body-timeout 10000000000 2097152
          (dos-with-min-body-rate 2048
            (dos-with-write-timeout 5000000000 2000000000
              (dos-with-min-write-rate 2048
                (dos-with-idle-timeout 30000000000 500
                  (dos-with-max-conns 4096 64
                    (dos-with-per-ip-limits 64 50 100 500 1000
                      (dos-with-h2-budgets 20 40 8 100 4 64 16384
                        (dos-with-h3-quic-limits 30 256
                          (dos-with-ws-limits 32768 524288 32
                            (dos-with-overload-shed 85
                              (dos-with-hash-seed 12345 67890 p0)))))))))))))) in
    let _sp = dos-guard-set-policy g p3 in
    let _gp = dos-guard-policy g in
    let ip4 = dos-ip-v4 0x0A000001 in
    let ip6 = dos-ip-v6-slash64 0x20010DB800000001 in
    let kh = dos-keyed-hash-u64 p1.pol-hash-seed-lo p2.pol-hash-seed-hi ip6.ip-hi ip6.ip-lo in
    let _bi = dos-ip-bucket-index p3 ip4 1023 in
    let _ci = conn-dos-init-dma cds p3 ip4 now-ns in
    let v0 = dos-on-accept g ip4 now-ns in
    let v1 = dos-on-header-bytes g cds 64 4 24 now-ns in
    let v2 = dos-check-tick g cds now-ns in
    let v3 = dos-on-request-start g cds now-ns in
    let v4 = dos-on-body-bytes g cds 256 now-ns in
    let v5 = dos-on-write-progress g cds 512 now-ns in
    let v6 = dos-on-zero-window g cds now-ns in
    let v7 = dos-on-h2-reset g cds now-ns in
    let v8 = dos-on-h2-ctrl g cds now-ns in
    let v9 = dos-on-h2-continuation g cds (eq-u32 0 0) in
    let v10 = dos-on-h2-empty-frame g cds (eq-u32 0 1) in
    let v11 = dos-on-decompressed-headers g cds 128 (eq-u32 0 0) in
    let v12 = dos-check-h2-concurrent-streams g 8 in
    let v13 = dos-on-quic-initial g ip6 now-ns (eq-u32 0 1) in
    let _qr = dos-should-require-quic-retry g in
    let _qd = dos-on-quic-handshake-done g in
    let v14 = dos-on-ws-fragment g cds 64 (eq-u32 0 0) in
    let _cl = dos-on-close g ip4 in
    let w = dos-write-rejection-http1-dma (dos-reject429 ()) tx 0 256 in
    let tel = dos-telemetry-snapshot g in
    let sum0 = wrapping-add-u32 (u8-to-u32 v0.dos-verdict-code) (u8-to-u32 v1.dos-verdict-code) in
    let sum1 = wrapping-add-u32 (u8-to-u32 v2.dos-verdict-code) (u8-to-u32 v3.dos-verdict-code) in
    let sum2 = wrapping-add-u32 (u8-to-u32 v4.dos-verdict-code) (u8-to-u32 v5.dos-verdict-code) in
    let sum3 = wrapping-add-u32 (u8-to-u32 v6.dos-verdict-code) (u8-to-u32 v7.dos-verdict-code) in
    let sum4 = wrapping-add-u32 (u8-to-u32 v8.dos-verdict-code) (u8-to-u32 v9.dos-verdict-code) in
    let sum5 = wrapping-add-u32 (u8-to-u32 v10.dos-verdict-code) (u8-to-u32 v11.dos-verdict-code) in
    let sum6 = wrapping-add-u32 (u8-to-u32 v12.dos-verdict-code) (u8-to-u32 v13.dos-verdict-code) in
    let sum7 = wrapping-add-u32 (u8-to-u32 v14.dos-verdict-code) (wrapping-add-u32 w (wrapping-u64-to-u32 (wrapping-add-u64 kh tel.tel-slowloris))) in
    wrapping-add-u32 (wrapping-add-u32 (wrapping-add-u32 sum0 sum1) (wrapping-add-u32 sum2 sum3))
      (wrapping-add-u32 (wrapping-add-u32 sum4 sum5) (wrapping-add-u32 sum6 sum7))

  main :: Int
  main = 0
"#,
    )
    .expect("write Main.cinch");

    let ifaces = common::check_interfaces(&dir, "Main.cinch")
        .expect("Engine.Security.Dos #[no-alloc] audit must check cleanly");
    let main_iface = ifaces
        .iter()
        .find(|i| i.module == "Main")
        .expect("Main interface present");
    let entry = main_iface
        .assertions
        .iter()
        .find(|a| a.name == "audit-dos-all-hot")
        .expect("missing assertion for audit-dos-all-hot");
    assert!(
        entry.facts.iter().any(|f| f == "no-alloc"),
        "expected no-alloc fact on audit-dos-all-hot, got {:?}",
        entry.facts
    );
    let _ = std::fs::remove_dir_all(&dir);

    // Runtime POD layout + preset & DMA round-trip verification
    let pod_src = r#"
module Main where
  import Data.Bool
  import Data.Machine
  import Data.Option
  import Engine.Security.Dos
  import Engine.Types

  main :: Unit ->{IO, MVar} Int
  main _ =
    let pd = dos-policy-default () in
    let ps = dos-policy-strict () in
    let pp = dos-policy-permissive () in
    -- Verify exact documented default & strict thresholds
    let ok-def = (eq-u64 pd.pol-header-timeout-ns 10000000000
      && eq-u64 pd.pol-header-grace-ns 2000000000
      && eq-u32 pd.pol-min-header-rate-bps 256
      && eq-u32 pd.pol-max-header-bytes 16384
      && eq-u32 pd.pol-max-header-count 64
      && eq-u32 pd.pol-max-request-line-bytes 8192
      && eq-u64 pd.pol-body-timeout-ns 30000000000
      && eq-u32 pd.pol-min-body-rate-bps 1024
      && eq-u64 pd.pol-max-body-bytes 10485760
      && eq-u64 pd.pol-write-timeout-ns 15000000000
      && eq-u32 pd.pol-min-write-rate-bps 1024
      && eq-u64 pd.pol-max-zero-window-ns 5000000000
      && eq-u64 pd.pol-idle-keepalive-timeout-ns 60000000000
      && eq-u32 pd.pol-max-requests-per-conn 10000
      && eq-u32 pd.pol-max-conns-per-core 8192
      && eq-u32 pd.pol-max-conns-per-ip 256
      && eq-u32 pd.pol-per-ip-conn-rate-per-sec 100
      && eq-u32 pd.pol-per-ip-conn-burst 200
      && eq-u32 pd.pol-per-ip-req-rate-per-sec 1000
      && eq-u32 pd.pol-per-ip-req-burst 2000
      && eq-u32 pd.pol-h2-max-resets-per-sec 50
      && eq-u32 pd.pol-h2-reset-burst 100
      && eq-u32 pd.pol-h2-max-continuations 16
      && eq-u32 pd.pol-h2-max-ctrl-frames-per-sec 200
      && eq-u32 pd.pol-h2-max-empty-frames 8
      && eq-u32 pd.pol-h2-max-concurrent-streams 128
      && eq-u32 pd.pol-max-decompressed-header-bytes 32768
      && eq-u32 pd.pol-quic-retry-threshold-pct 50
      && eq-u32 pd.pol-quic-max-handshakes-in-flight 512
      && eq-u32 pd.pol-ws-max-frame-bytes 65536
      && eq-u32 pd.pol-ws-max-message-bytes 1048576
      && eq-u32 pd.pol-ws-max-fragments 64
      && eq-u32 pd.pol-shed-load-threshold-pct 90) in
    let ok-strict = (eq-u64 ps.pol-header-timeout-ns 3000000000
      && eq-u64 ps.pol-header-grace-ns 1000000000
      && eq-u32 ps.pol-min-header-rate-bps 1024
      && eq-u32 ps.pol-max-header-bytes 8192
      && eq-u32 ps.pol-max-header-count 32
      && eq-u32 ps.pol-max-request-line-bytes 4096
      && eq-u64 ps.pol-body-timeout-ns 10000000000
      && eq-u32 ps.pol-min-body-rate-bps 4096
      && eq-u64 ps.pol-max-body-bytes 1048576
      && eq-u64 ps.pol-write-timeout-ns 5000000000
      && eq-u32 ps.pol-min-write-rate-bps 4096
      && eq-u64 ps.pol-max-zero-window-ns 2000000000
      && eq-u64 ps.pol-idle-keepalive-timeout-ns 15000000000
      && eq-u32 ps.pol-max-requests-per-conn 1000
      && eq-u32 ps.pol-max-conns-per-core 2048
      && eq-u32 ps.pol-max-conns-per-ip 32
      && eq-u32 ps.pol-per-ip-conn-rate-per-sec 20
      && eq-u32 ps.pol-per-ip-conn-burst 40
      && eq-u32 ps.pol-per-ip-req-rate-per-sec 100
      && eq-u32 ps.pol-per-ip-req-burst 200
      && eq-u32 ps.pol-h2-max-resets-per-sec 10
      && eq-u32 ps.pol-h2-reset-burst 20
      && eq-u32 ps.pol-h2-max-continuations 6
      && eq-u32 ps.pol-h2-max-ctrl-frames-per-sec 60
      && eq-u32 ps.pol-h2-max-empty-frames 3
      && eq-u32 ps.pol-h2-max-concurrent-streams 64
      && eq-u32 ps.pol-max-decompressed-header-bytes 16384
      && eq-u32 ps.pol-quic-retry-threshold-pct 20
      && eq-u32 ps.pol-quic-max-handshakes-in-flight 128
      && eq-u32 ps.pol-ws-max-frame-bytes 16384
      && eq-u32 ps.pol-ws-max-message-bytes 262144
      && eq-u32 ps.pol-ws-max-fragments 16
      && eq-u32 ps.pol-shed-load-threshold-pct 80) in
    let ok-perm = (gt-u64 pp.pol-header-timeout-ns pd.pol-header-timeout-ns
      && gt-u32 pp.pol-max-conns-per-core pd.pol-max-conns-per-core) in
    -- Verify ConnDosState exact 96B stride & DMA round-trip
    let slab = engine-dma-alloc 4096 4096 in
    let cds-addr = wrapping-u64-to-i64 slab in
    let ip = dos-ip-v4 0xC0A8010A in
    let _init = conn-dos-init-dma cds-addr ps ip 999000000 in
    let loaded = conn-dos-load-dma cds-addr in
    let ok-cds = (eq-u32 conn-dos-state-stride 96
      && eq-u64 loaded.cds-ip-hi ip.ip-hi
      && eq-u64 loaded.cds-ip-lo ip.ip-lo
      && eq-u64 loaded.cds-phase-start-ns 999000000
      && eq-u32 loaded.cds-reset-tokens 20
      && eq-u32 loaded.cds-ctrl-tokens 60
      && eq-u8 loaded.cds-phase phase-reading-head
      && eq-u8 loaded.cds-active 1) in
    -- Verify DosGuard policy DMA round-trip
    case dos-guard-new ps 256 of
      None ->
        let _f = engine-dma-free slab 4096 in
        10
      Some g ->
        let got-pol = dos-guard-policy g in
        let tel = dos-telemetry-snapshot g in
        let ok-guard = (dos-guard-valid g
          && eq-u32 (dos-guard-table-cap g) 256
          && eq-u64 got-pol.pol-header-timeout-ns 3000000000
          && eq-u32 got-pol.pol-shed-load-threshold-pct 80
          && eq-u64 tel.tel-slowloris 0
          && eq-u64 tel.tel-ip-evictions 0) in
        let _dg = dos-guard-destroy g in
        let _f = engine-dma-free slab 4096 in
        if not ok-def then 1
        else if not ok-strict then 2
        else if not ok-perm then 3
        else if not ok-cds then 4
        else if not ok-guard then 5
        else 0
"#;
    build_and_run_leak_checked("pod-layouts", pod_src, 0);
}

// =========================================================================
// 2. Complete Adversarial DoS Attack Simulation Suite (Virtual Clock)
//    Slowloris, Slow POST / RUDY, Slow Read / CVE-2019-9511, Idle Keep-Alive,
//    Max Requests/Conn, Per-IP Cap + GCRA Rate Flood + IPv6 /64 + 10,000
//    Spoofed IPs, HTTP/2 Rapid Reset / Ctrl / CONTINUATION / Empty / Bomb,
//    QUIC Initial Flood -> Auto Stateless Retry, WS Fragment Bomb, Adaptive
//    90% Overload Shedding, Rejection Wire Format, & HashDoS Seed Divergence
// =========================================================================

#[test]
fn engine_security_dos_adversarial_attack_simulation_suite() {
    let src = r#"
module Main where
  import Data.Bool
  import Data.Bytes
  import Data.Core
  import Data.Machine
  import Data.Nat
  import Data.Option
  import Data.String
  import Engine.Security.Dos
  import Engine.Sim
  import Engine.Sim.Faults
  import Engine.Types
  import Prim.Atomic

  dma-contains-at :: I64 -> U32 -> Bytes -> Nat -> Nat ->{MVar} Bool
  dma-contains-at hay pos needle i n =
    if i >= n then True
    else if i < bytes-len needle then
      let hb = raw-load-u8 (wrapping-add-i64 hay (u32-to-i64 (wrapping-add-u32 pos (wrapping-i64-to-u32 (nat-to-i64 i))))) in
      if ne-u8 hb (bytes-get-u8 needle i) then False
      else dma-contains-at hay pos needle (i + 1) n
    else False

  dma-contains-loop :: I64 -> U32 -> U32 -> Bytes -> Nat ->{MVar} Bool
  dma-contains-loop hay pos limit needle n =
    if gt-u32 pos limit then False
    else if dma-contains-at hay pos needle 0 n then True
    else dma-contains-loop hay (wrapping-add-u32 pos 1) limit needle n

  dma-contains-str :: I64 -> U32 -> String ->{MVar} Bool
  dma-contains-str hay hlen s =
    let nb = string-to-bytes s in
    let n = bytes-len nb in
    let n32 = wrapping-i64-to-u32 (bytes-len-i64 nb) in
    if eq-u32 n32 0 then True
    else if lt-u32 hlen n32 then False
    else dma-contains-loop hay 0 (wrapping-sub-u32 hlen n32) nb n

  -- Helper: accept `n` connections from `ip` at `now-ns`, returning number allowed.
  accept-n-same-ip :: DosGuard -> IpKey -> U64 -> U32 -> U32 ->{MVar} U32
  accept-n-same-ip g ip now-ns rem acc =
    if eq-u32 rem 0 then acc
    else
      let v = dos-on-accept g ip now-ns in
      let next-acc = if dos-verdict-is-allow v then wrapping-add-u32 acc 1 else acc in
      accept-n-same-ip g ip now-ns (wrapping-sub-u32 rem 1) next-acc

  -- Helper: accept + close `n` times from `ip` at `now-ns` to test GCRA burst/rate.
  accept-close-burst :: DosGuard -> IpKey -> U64 -> U32 -> U32 ->{MVar} U32
  accept-close-burst g ip now-ns rem acc =
    if eq-u32 rem 0 then acc
    else
      let v = dos-on-accept g ip now-ns in
      if dos-verdict-is-allow v then
        let _cl = dos-on-close g ip in
        accept-close-burst g ip now-ns (wrapping-sub-u32 rem 1) (wrapping-add-u32 acc 1)
      else
        accept-close-burst g ip now-ns (wrapping-sub-u32 rem 1) acc

  -- Helper: 10,000 spoofed random IPs hitting a 1024-bucket guard (accept + close).
  spoofed-ip-flood :: DosGuard -> U32 -> U32 -> U64 -> U32 ->{MVar} U32
  spoofed-ip-flood g i total now-ns allowed =
    if ge-u32 i total then allowed
    else
      let ip = dos-ip-v4 (wrapping-add-u32 0x0B000001 (wrapping-mul-u32 i 2654435761)) in
      let t = wrapping-add-u64 now-ns (wrapping-mul-u64 (u32-to-u64 i) 1000) in
      let v = dos-on-accept g ip t in
      if dos-verdict-is-allow v then
        let _cl = dos-on-close g ip in
        spoofed-ip-flood g (wrapping-add-u32 i 1) total now-ns (wrapping-add-u32 allowed 1)
      else
        spoofed-ip-flood g (wrapping-add-u32 i 1) total now-ns allowed

  -- Helper: send `n` H2 resets at `now-ns`, returning count allowed.
  h2-reset-burst-loop :: DosGuard -> I64 -> U64 -> U32 -> U32 ->{MVar} U32
  h2-reset-burst-loop g cds now-ns rem acc =
    if eq-u32 rem 0 then acc
    else
      let v = dos-on-h2-reset g cds now-ns in
      let nxt = if dos-verdict-is-allow v then wrapping-add-u32 acc 1 else acc in
      h2-reset-burst-loop g cds now-ns (wrapping-sub-u32 rem 1) nxt

  -- Helper: send `n` H2 control frames at `now-ns`, returning count allowed.
  h2-ctrl-burst-loop :: DosGuard -> I64 -> U64 -> U32 -> U32 ->{MVar} U32
  h2-ctrl-burst-loop g cds now-ns rem acc =
    if eq-u32 rem 0 then acc
    else
      let v = dos-on-h2-ctrl g cds now-ns in
      let nxt = if dos-verdict-is-allow v then wrapping-add-u32 acc 1 else acc in
      h2-ctrl-burst-loop g cds now-ns (wrapping-sub-u32 rem 1) nxt

  -- Helper: send `n` QUIC Initials from distinct IPs.
  quic-initial-loop :: DosGuard -> U32 -> U32 -> U64 -> U32 ->{MVar} U32
  quic-initial-loop g i n now-ns allowed =
    if ge-u32 i n then allowed
    else
      let ip = dos-ip-v4 (wrapping-add-u32 0x0C000001 i) in
      let v = dos-on-quic-initial g ip now-ns False in
      let nxt = if dos-verdict-is-allow v then wrapping-add-u32 allowed 1 else allowed in
      quic-initial-loop g (wrapping-add-u32 i 1) n now-ns nxt

  quic-done-loop :: DosGuard -> U32 ->{MVar} Unit
  quic-done-loop g rem =
    if eq-u32 rem 0 then ()
    else
      let _d = dos-on-quic-handshake-done g in
      quic-done-loop g (wrapping-sub-u32 rem 1)

  -- Helper: open `n` connections from distinct IPs for adaptive load shedding test.
  open-distinct-ips :: DosGuard -> U32 -> U32 -> U64 -> U32 ->{MVar} U32
  open-distinct-ips g i n now-ns allowed =
    if ge-u32 i n then allowed
    else
      let ip = dos-ip-v4 (wrapping-add-u32 0x0D000001 i) in
      let v = dos-on-accept g ip now-ns in
      let nxt = if dos-verdict-is-allow v then wrapping-add-u32 allowed 1 else allowed in
      open-distinct-ips g (wrapping-add-u32 i 1) n now-ns nxt

  -- Helper: count how many of 64 IPs land in different buckets under two seeds.
  count-seed-divergences :: DosPolicy -> DosPolicy -> U32 -> U32 -> U32
  count-seed-divergences p1 p2 i acc =
    if ge-u32 i 64 then acc
    else
      let ip = dos-ip-v4 (wrapping-add-u32 0x0E000001 i) in
      let b1 = dos-ip-bucket-index p1 ip 1023 in
      let b2 = dos-ip-bucket-index p2 ip 1023 in
      let nxt = if ne-u32 b1 b2 then wrapping-add-u32 acc 1 else acc in
      count-seed-divergences p1 p2 (wrapping-add-u32 i 1) nxt

  -- Helper: WS fragment loop
  ws-frag-loop :: DosGuard -> I64 -> U32 -> U32 -> U32 ->{MVar} U32
  ws-frag-loop g cds frame-sz rem acc =
    if eq-u32 rem 0 then acc
    else
      let v = dos-on-ws-fragment g cds frame-sz False in
      let nxt = if dos-verdict-is-allow v then wrapping-add-u32 acc 1 else acc in
      ws-frag-loop g cds frame-sz (wrapping-sub-u32 rem 1) nxt

  test-entropy-seed-divergence :: forall r. Unit ->{IO, IO r, Mut r, MVar} Bool
  test-entropy-seed-divergence _ =
    let w1 = sim-world-new 111111 faults-clean in
    let w2 = sim-world-new 222222 faults-clean in
    let p1 = with-entropy-ops (sim-entropy-ops w1) (\_ -> dos-seed-from-entropy (dos-policy-default ())) in
    let p2 = with-entropy-ops (sim-entropy-ops w2) (\_ -> dos-seed-from-entropy (dos-policy-default ())) in
    let diffs = count-seed-divergences p1 p2 0 0 in
    ne-u64 p1.pol-hash-seed-lo p2.pol-hash-seed-lo && gt-u32 diffs 50

  main :: forall r. Unit ->{IO, IO r, Mut r, MVar} Int
  main _ =
    let slab = engine-dma-alloc 8192 4096 in
    let cds1 = wrapping-u64-to-i64 slab in
    let cds2 = wrapping-add-i64 cds1 128 in
    let tx-buf = wrapping-add-i64 cds1 4096 in
    let t0 = (10000000000 :: U64) in -- 10s base virtual clock
    let sec = (1000000000 :: U64) in

    -- =====================================================================
    -- A. SLOWLORIS (default & strict + legitimate fast client + 431 bombs)
    -- =====================================================================
    let ok-slowloris = (case dos-guard-new (dos-policy-default ()) 256 of
      None -> False
      Some gd ->
        let att-ip = dos-ip-v4 0x0A010101 in
        let good-ip = dos-ip-v4 0x0A010102 in
        let _i1 = conn-dos-init-dma cds1 (dos-policy-default ()) att-ip t0 in
        -- Attacker sends 1 byte at t=0, +1s, +2s (inside 2s grace -> allowed)
        let a0 = dos-on-header-bytes gd cds1 1 0 1 t0 in
        let a1 = dos-on-header-bytes gd cds1 1 0 2 (wrapping-add-u64 t0 sec) in
        let a2 = dos-on-header-bytes gd cds1 1 0 3 (wrapping-add-u64 t0 (wrapping-mul-u64 2 sec)) in
        -- At t = +2.1s (past 2s grace), only 4 bytes vs 256 B/s -> MUST reject 408!
        let a3 = dos-on-header-bytes gd cds1 1 0 4 (wrapping-add-u64 t0 2100000000) in
        -- Legitimate fast client sends 512 bytes in 50ms -> 100% allowed!
        let _i2 = conn-dos-init-dma cds2 (dos-policy-default ()) good-ip t0 in
        let g0 = dos-on-header-bytes gd cds2 512 8 32 (wrapping-add-u64 t0 50000000) in
        -- Oversized header (> 16 KiB) -> 431!
        let g1 = dos-on-header-bytes gd cds2 17000 10 32 (wrapping-add-u64 t0 60000000) in
        -- Strict preset: grace 1s, min 1024 B/s, max header count 32, max req line 4096
        let _sp = dos-guard-set-policy gd (dos-policy-strict ()) in
        let _i3 = conn-dos-init-dma cds1 (dos-policy-strict ()) att-ip t0 in
        let s0 = dos-on-header-bytes gd cds1 500 2 20 (wrapping-add-u64 t0 1100000000) in
        let _i4 = conn-dos-init-dma cds2 (dos-policy-strict ()) good-ip t0 in
        let s1 = dos-on-header-bytes gd cds2 128 33 20 (wrapping-add-u64 t0 10000000) in
        let _i5 = conn-dos-init-dma cds2 (dos-policy-strict ()) good-ip t0 in
        let s2 = dos-on-header-bytes gd cds2 128 2 4097 (wrapping-add-u64 t0 10000000) in
        let tel = dos-telemetry-snapshot gd in
        let _dg = dos-guard-destroy gd in
        dos-verdict-is-allow a0 && dos-verdict-is-allow a1 && dos-verdict-is-allow a2
          && dos-verdict-eq a3 (dos-reject408 ())
          && dos-verdict-is-allow g0
          && dos-verdict-eq g1 (dos-reject431 ())
          && dos-verdict-eq s0 (dos-reject408 ())
          && dos-verdict-eq s1 (dos-reject431 ())
          && dos-verdict-eq s2 (dos-reject431 ())
          && eq-u64 tel.tel-slowloris 2
          && eq-u64 tel.tel-header-bomb 3) in

    -- =====================================================================
    -- B. SLOW POST / RUDY (min body rate 408 + oversized body 413)
    -- =====================================================================
    let ok-slow-post = (case dos-guard-new (dos-policy-strict ()) 256 of
      None -> False
      Some gs ->
        let ip = dos-ip-v4 0x0A020101 in
        let _i1 = conn-dos-init-dma cds1 (dos-policy-strict ()) ip t0 in
        let _eb = dos-conn-enter-reading-body cds1 t0 in
        -- Trickle 100 bytes at +0.5s (allowed), another 100 bytes at +1.1s (200B < 4096 B/s -> 408!)
        let b0 = dos-on-body-bytes gs cds1 100 (wrapping-add-u64 t0 500000000) in
        let b1 = dos-on-body-bytes gs cds1 100 (wrapping-add-u64 t0 1100000000) in
        -- Fast body allowed, then > 1 MiB -> 413!
        let _i2 = conn-dos-init-dma cds2 (dos-policy-strict ()) ip t0 in
        let _eb2 = dos-conn-enter-reading-body cds2 t0 in
        let b2 = dos-on-body-bytes gs cds2 65536 (wrapping-add-u64 t0 200000000) in
        let b3 = dos-on-body-bytes gs cds2 1048576 (wrapping-add-u64 t0 250000000) in
        let tel = dos-telemetry-snapshot gs in
        let _dg = dos-guard-destroy gs in
        dos-verdict-is-allow b0 && dos-verdict-eq b1 (dos-reject408 ())
          && dos-verdict-is-allow b2 && dos-verdict-eq b3 (dos-reject413 ())
          && eq-u64 tel.tel-slow-post 2) in

    -- =====================================================================
    -- C. SLOW READ / CVE-2019-9511 DATA DRIBBLE (zero window & slow drain)
    -- =====================================================================
    let ok-slow-read = (case dos-guard-new (dos-policy-strict ()) 256 of
      None -> False
      Some gs ->
        let ip = dos-ip-v4 0x0A030101 in
        -- Vector 1: continuous zero-window stall >= 2s (strict) -> DosCloseImmediate
        let _i1 = conn-dos-init-dma cds1 (dos-policy-strict ()) ip t0 in
        let _ew = dos-conn-enter-writing-resp cds1 t0 in
        let z0 = dos-on-zero-window gs cds1 t0 in
        let z1 = dos-on-zero-window gs cds1 (wrapping-add-u64 t0 1500000000) in
        let z2 = dos-on-zero-window gs cds1 (wrapping-add-u64 t0 2000000000) in
        -- Vector 2: data dribble 100 B/s (< 4096 B/s strict) -> DosCloseImmediate
        let _i2 = conn-dos-init-dma cds2 (dos-policy-strict ()) ip t0 in
        let _ew2 = dos-conn-enter-writing-resp cds2 t0 in
        let w0 = dos-on-write-progress gs cds2 100 (wrapping-add-u64 t0 500000000) in
        let w1 = dos-on-write-progress gs cds2 100 (wrapping-add-u64 t0 1200000000) in
        let tel = dos-telemetry-snapshot gs in
        let _dg = dos-guard-destroy gs in
        dos-verdict-is-allow z0 && dos-verdict-is-allow z1 && dos-verdict-eq z2 (dos-close-immediate ())
          && dos-verdict-is-allow w0 && dos-verdict-eq w1 (dos-close-immediate ())
          && eq-u64 tel.tel-slow-read 2) in

    -- =====================================================================
    -- D. IDLE KEEP-ALIVE EXHAUSTION & MAX_REQUESTS_PER_CONN
    -- =====================================================================
    let ok-idle-keepalive = (
      let pol = dos-with-idle-timeout 15000000000 3 (dos-policy-strict ()) in
      case dos-guard-new pol 256 of
        None -> False
        Some g ->
          let ip = dos-ip-v4 0x0A040101 in
          let _i1 = conn-dos-init-dma cds1 pol ip t0 in
          let _id = dos-conn-enter-idle cds1 t0 in
          let k0 = dos-check-tick g cds1 (wrapping-add-u64 t0 14000000000) in
          let k1 = dos-check-tick g cds1 (wrapping-add-u64 t0 15000000000) in
          -- max_requests_per_conn = 3: req 1 & 2 allow, req 3 -> DosCloseAfterResp
          let _i2 = conn-dos-init-dma cds2 pol ip t0 in
          let r1 = dos-on-request-start g cds2 t0 in
          let r2 = dos-on-request-start g cds2 t0 in
          let r3 = dos-on-request-start g cds2 t0 in
          let tel = dos-telemetry-snapshot g in
          let _dg = dos-guard-destroy g in
          dos-verdict-is-allow k0 && dos-verdict-eq k1 (dos-close-immediate ())
            && dos-verdict-is-allow r1 && dos-verdict-is-allow r2
            && dos-verdict-eq r3 (dos-close-after-resp ())
            && eq-u64 tel.tel-idle-timeout 1) in

    -- =====================================================================
    -- E. PER-IP CONN CAP, GCRA RATE FLOOD, IPv6 /64, & 10,000 SPOOFED IPs
    -- =====================================================================
    let ok-per-ip-and-spoof = (case dos-guard-new (dos-policy-strict ()) 1024 of
      None -> False
      Some g ->
        let att-ip = dos-ip-v4 0x0A050101 in
        let good-ip = dos-ip-v4 0x0A050102 in
        -- Strict: max_conns_per_ip = 32, conn_burst = 40 -> 32 open allowed, 33rd -> 429
        let opened = accept-n-same-ip g att-ip t0 32 0 in
        let over-cap = dos-on-accept g att-ip t0 in
        -- Innocent IP completely unaffected!
        let innocent = dos-on-accept g good-ip t0 in
        let _clg = dos-on-close g good-ip in
        -- Another attacker IP tests GCRA conn burst (40 allowed at t0, 41st -> 429, +50ms -> allow!)
        let flood-ip = dos-ip-v4 0x0A050103 in
        let bursted = accept-close-burst g flood-ip t0 40 0 in
        let over-rate = dos-on-accept g flood-ip t0 in
        let recovered = dos-on-accept g flood-ip (wrapping-add-u64 t0 50000000) in
        let _clr = dos-on-close g flood-ip in
        -- IPv6 /64 subnet bucketing: same prefix shares bucket
        let v6a = dos-ip-v6-slash64 0x20010DB8CAFE0001 in
        let v6b = dos-ip-v6-slash64 0x20010DB8CAFE0001 in
        let v6-same = dos-ip-eq v6a v6b in
        -- 10,000 spoofed random IPs into 1024-bucket table -> 0 exhaustion, evictions > 0!
        let spoof-ok = spoofed-ip-flood g 0 10000 (wrapping-add-u64 t0 sec) 0 in
        let tel = dos-telemetry-snapshot g in
        let _dg = dos-guard-destroy g in
        eq-u32 opened 32 && dos-verdict-eq over-cap (dos-reject429 ())
          && dos-verdict-is-allow innocent
          && eq-u32 bursted 40 && dos-verdict-eq over-rate (dos-reject429 ())
          && dos-verdict-is-allow recovered
          && v6-same
          && eq-u32 spoof-ok 10000
          && gt-u64 tel.tel-ip-evictions 0
          && eq-u64 tel.tel-per-ip-conn-cap 1
          && eq-u64 tel.tel-per-ip-rate 1) in

    -- =====================================================================
    -- F. HTTP/2 RAPID RESET, CTRL FLOOD, CONTINUATION, EMPTY FRAMES, BOMB
    -- =====================================================================
    let ok-h2 = (case dos-guard-new (dos-policy-strict ()) 256 of
      None -> False
      Some g ->
        let ip = dos-ip-v4 0x0A060101 in
        let _i1 = conn-dos-init-dma cds1 (dos-policy-strict ()) ip t0 in
        -- Rapid Reset: burst=20, rate=10/s -> 20 allowed, 21st GOAWAY, +100ms refills 1!
        let r-ok = h2-reset-burst-loop g cds1 t0 20 0 in
        let r-rej = dos-on-h2-reset g cds1 t0 in
        let r-refill = dos-on-h2-reset g cds1 (wrapping-add-u64 t0 100000000) in
        -- Control frames: 60 allowed, 61st GOAWAY
        let c-ok = h2-ctrl-burst-loop g cds1 t0 60 0 in
        let c-rej = dos-on-h2-ctrl g cds1 t0 in
        -- CONTINUATION flood: max=6 -> 6 allowed, 7th GOAWAY
        let ct1 = dos-on-h2-continuation g cds1 False in
        let ct2 = dos-on-h2-continuation g cds1 False in
        let ct3 = dos-on-h2-continuation g cds1 False in
        let ct4 = dos-on-h2-continuation g cds1 False in
        let ct5 = dos-on-h2-continuation g cds1 False in
        let ct6 = dos-on-h2-continuation g cds1 False in
        let ct7 = dos-on-h2-continuation g cds1 False in
        -- Empty frames: max=3 -> 3 allowed, 4th GOAWAY; non-empty resets
        let ef1 = dos-on-h2-empty-frame g cds1 True in
        let ef2 = dos-on-h2-empty-frame g cds1 True in
        let ef3 = dos-on-h2-empty-frame g cds1 True in
        let ef4 = dos-on-h2-empty-frame g cds1 True in
        let ef-rst = dos-on-h2-empty-frame g cds1 False in
        let ef5 = dos-on-h2-empty-frame g cds1 True in
        -- Concurrent streams: 64 allowed, 65 GOAWAY
        let cs-ok = dos-check-h2-concurrent-streams g 64 in
        let cs-rej = dos-check-h2-concurrent-streams g 65 in
        -- HPACK/QPACK decompression bomb: max=16384 -> 16384 ok, +1 -> 431!
        let db1 = dos-on-decompressed-headers g cds1 16384 False in
        let db2 = dos-on-decompressed-headers g cds1 1 False in
        let tel = dos-telemetry-snapshot g in
        let _dg = dos-guard-destroy g in
        eq-u32 r-ok 20 && dos-verdict-eq r-rej (dos-goaway-enhance-your-calm ()) && dos-verdict-is-allow r-refill
          && eq-u32 c-ok 60 && dos-verdict-eq c-rej (dos-goaway-enhance-your-calm ())
          && dos-verdict-is-allow ct1 && dos-verdict-is-allow ct2 && dos-verdict-is-allow ct3
          && dos-verdict-is-allow ct4 && dos-verdict-is-allow ct5 && dos-verdict-is-allow ct6
          && dos-verdict-eq ct7 (dos-goaway-enhance-your-calm ())
          && dos-verdict-is-allow ef1 && dos-verdict-is-allow ef2 && dos-verdict-is-allow ef3
          && dos-verdict-eq ef4 (dos-goaway-enhance-your-calm ())
          && dos-verdict-is-allow ef-rst && dos-verdict-is-allow ef5
          && dos-verdict-is-allow cs-ok && dos-verdict-eq cs-rej (dos-goaway-enhance-your-calm ())
          && dos-verdict-is-allow db1 && dos-verdict-eq db2 (dos-reject431 ())
          && eq-u64 tel.tel-h2-flood 5
          && eq-u64 tel.tel-header-bomb 1) in

    -- =====================================================================
    -- G. QUIC INITIAL FLOOD -> AUTO STATELESS RETRY ACTIVATION & DRAIN
    -- =====================================================================
    let ok-quic = (case dos-guard-new (dos-policy-strict ()) 512 of
      None -> False
      Some g ->
        -- Strict: max_handshakes=128, retry_threshold_pct=20% -> 26 handshakes activates Retry!
        let n25 = quic-initial-loop g 0 25 t0 0 in
        let r-before = dos-should-require-quic-retry g in
        -- 26th pushes in_flight to 26 (26*100=2600 >= 128*20=2560) -> activates Retry!
        let v26 = dos-on-quic-initial g (dos-ip-v4 0x0C001000) t0 False in
        let r-after = dos-should-require-quic-retry g in
        -- 27th without token rejected (must send Stateless Retry); with valid token allowed!
        let v27-no-tok = dos-on-quic-initial g (dos-ip-v4 0x0C001001) t0 False in
        let v27-with-tok = dos-on-quic-initial g (dos-ip-v4 0x0C001002) t0 True in
        -- Drain 2 handshakes (27 -> 25) -> Retry automatically deactivates!
        let _dr = quic-done-loop g 2 in
        let r-drained = dos-should-require-quic-retry g in
        let tel = dos-telemetry-snapshot g in
        let _dg = dos-guard-destroy g in
        eq-u32 n25 25 && not r-before && dos-verdict-is-allow v26 && r-after
          && dos-verdict-eq v27-no-tok (dos-close-immediate ())
          && dos-verdict-is-allow v27-with-tok
          && not r-drained
          && ge-u64 tel.tel-quic-retry-triggered 2) in

    -- =====================================================================
    -- H. WEBSOCKET FRAGMENTATION & MESSAGE BOMB
    -- =====================================================================
    let ok-ws = (case dos-guard-new (dos-policy-strict ()) 256 of
      None -> False
      Some g ->
        let ip = dos-ip-v4 0x0A080101 in
        let _i1 = conn-dos-init-dma cds1 (dos-policy-strict ()) ip t0 in
        -- Oversized single frame (> 16384B) -> DosCloseImmediate
        let w-big = dos-on-ws-fragment g cds1 16385 True in
        -- 16 small fragments allowed, 17th -> DosCloseImmediate
        let fr-ok = ws-frag-loop g cds1 100 16 0 in
        let fr-rej = dos-on-ws-fragment g cds1 100 False in
        -- Message bytes bomb: 16 x 16384 = 262144 allowed? No, test > 262144 via custom 32 frags
        let pol2 = dos-with-ws-limits 32768 65536 32 (dos-policy-strict ()) in
        let _sp = dos-guard-set-policy g pol2 in
        let _i2 = conn-dos-init-dma cds2 pol2 ip t0 in
        let m1 = dos-on-ws-fragment g cds2 32768 False in
        let m2 = dos-on-ws-fragment g cds2 32768 False in
        let m3 = dos-on-ws-fragment g cds2 1 True in
        let tel = dos-telemetry-snapshot g in
        let _dg = dos-guard-destroy g in
        dos-verdict-eq w-big (dos-close-immediate ())
          && eq-u32 fr-ok 16 && dos-verdict-eq fr-rej (dos-close-immediate ())
          && dos-verdict-is-allow m1 && dos-verdict-is-allow m2
          && dos-verdict-eq m3 (dos-close-immediate ())
          && eq-u64 tel.tel-ws-flood 3) in

    -- =====================================================================
    -- I. ADAPTIVE 90% OVERLOAD SHEDDING & HTTP/1.1 REJECTION RESPONSES
    -- =====================================================================
    let ok-shed-and-wire = (
      let pol = dos-with-overload-shed 90 (dos-with-max-conns 100 100 (dos-policy-default ())) in
      case dos-guard-new pol 512 of
        None -> False
        Some g ->
          let n90 = open-distinct-ips g 0 90 t0 0 in
          let v91 = dos-on-accept g (dos-ip-v4 0x0D009999) t0 in
          let tel = dos-telemetry-snapshot g in
          let _dg = dos-guard-destroy g in
          let w408 = dos-write-rejection-http1-dma (dos-reject408 ()) tx-buf 0 256 in
          let ok408 = gt-u32 w408 0 && dma-contains-str tx-buf w408 "HTTP/1.1 408 Request Timeout" in
          let w413 = dos-write-rejection-http1-dma (dos-reject413 ()) tx-buf 0 256 in
          let ok413 = gt-u32 w413 0 && dma-contains-str tx-buf w413 "HTTP/1.1 413 Content Too Large" in
          let w429 = dos-write-rejection-http1-dma (dos-reject429 ()) tx-buf 0 256 in
          let ok429 = gt-u32 w429 0 && dma-contains-str tx-buf w429 "HTTP/1.1 429 Too Many Requests" && dma-contains-str tx-buf w429 "Retry-After: 1" in
          let w431 = dos-write-rejection-http1-dma (dos-reject431 ()) tx-buf 0 256 in
          let ok431 = gt-u32 w431 0 && dma-contains-str tx-buf w431 "HTTP/1.1 431 Request Header Fields Too Large" in
          let w503 = dos-write-rejection-http1-dma (dos-reject503 ()) tx-buf 0 256 in
          let ok503 = gt-u32 w503 0 && dma-contains-str tx-buf w503 "HTTP/1.1 503 Service Unavailable" && dma-contains-str tx-buf w503 "Retry-After: 1" in
          eq-u32 n90 90 && dos-verdict-eq v91 (dos-reject503 ()) && eq-u64 tel.tel-load-shed 1
            && ok408 && ok413 && ok429 && ok431 && ok503) in

    -- =====================================================================
    -- J. HASHDoS KEYED SEED DIVERGENCE VIA `EntropyOps`
    -- =====================================================================
    let ok-hashdos = test-entropy-seed-divergence () in

    let _fr = engine-dma-free slab 8192 in
    if not ok-slowloris then 11
    else if not ok-slow-post then 12
    else if not ok-slow-read then 13
    else if not ok-idle-keepalive then 14
    else if not ok-per-ip-and-spoof then 15
    else if not ok-h2 then 16
    else if not ok-quic then 17
    else if not ok-ws then 18
    else if not ok-shed-and-wire then 19
    else if not ok-hashdos then 20
    else 0
"#;
    build_and_run_leak_checked("adversarial-suite", src, 0);
}

// =========================================================================
// 3. Live Unified `Net.Http.Server` DoS Protection Test
//    Slowloris -> 408 Request Timeout + Close
//    Oversized Header Bomb -> 431 Request Header Fields Too Large + Close
//    Legitimate Fast Client -> 200 OK ("Hello, World!")
//    Accurate `http-server-dos-telemetry` counters!
// =========================================================================

#[test]
fn engine_security_dos_live_unified_server_protection() {
    let src = r#"
module Main where
  import Data.Bool
  import Data.Bytes
  import Data.Core
  import Data.Machine
  import Data.Nat
  import Data.Option
  import Data.Result
  import Data.String
  import Engine.Reactor.Darwin
  import Engine.Security.Dos
  import Engine.Types
  import Net.Http.Router
  import Net.Http.Server
  import Prim.Atomic

  foreign import ccall "usleep" c-usleep :: U32 ->{IO} I32

  copy-str-dma :: String -> I64 ->{MVar} U32
  copy-str-dma s dst =
    let b = string-to-bytes s in
    let n = bytes-len b in
    let _ = copy-bytes-loop b 0 dst n in
    wrapping-i64-to-u32 (bytes-len-i64 b)

  copy-bytes-loop :: Bytes -> Nat -> I64 -> Nat ->{MVar} Unit
  copy-bytes-loop b i dst n =
    if i >= n then ()
    else if i < bytes-len b then
      let _ = raw-store-u8 (wrapping-add-i64 dst (nat-to-i64 i)) (bytes-get-u8 b i) in
      copy-bytes-loop b (i + 1) dst n
    else ()

  fill-byte-dma :: I64 -> U32 -> U32 -> U8 ->{MVar} Unit
  fill-byte-dma dst i n b =
    if ge-u32 i n then ()
    else
      let _ = raw-store-u8 (wrapping-add-i64 dst (u32-to-i64 i)) b in
      fill-byte-dma dst (wrapping-add-u32 i 1) n b

  dma-contains-at :: I64 -> U32 -> Bytes -> Nat -> Nat ->{MVar} Bool
  dma-contains-at hay pos needle i n =
    if i >= n then True
    else if i < bytes-len needle then
      let hb = raw-load-u8 (wrapping-add-i64 hay (u32-to-i64 (wrapping-add-u32 pos (wrapping-i64-to-u32 (nat-to-i64 i))))) in
      if ne-u8 hb (bytes-get-u8 needle i) then False
      else dma-contains-at hay pos needle (i + 1) n
    else False

  dma-contains-loop :: I64 -> U32 -> U32 -> Bytes -> Nat ->{MVar} Bool
  dma-contains-loop hay pos limit needle n =
    if gt-u32 pos limit then False
    else if dma-contains-at hay pos needle 0 n then True
    else dma-contains-loop hay (wrapping-add-u32 pos 1) limit needle n

  dma-contains-str :: I64 -> U32 -> String ->{MVar} Bool
  dma-contains-str hay hlen s =
    let nb = string-to-bytes s in
    let n = bytes-len nb in
    let n32 = wrapping-i64-to-u32 (bytes-len-i64 nb) in
    if eq-u32 n32 0 then True
    else if lt-u32 hlen n32 then False
    else dma-contains-loop hay 0 (wrapping-sub-u32 hlen n32) nb n

  tcp-send-all :: HttpServer -> Fd -> I64 -> U32 -> U32 -> U32 ->{IO, MVar} Bool
  tcp-send-all srv cfd src off len tries =
    if ge-u32 off len then True
    else if eq-u32 tries 0 then False
    else
      let _tk = http-server-worker-tick srv 0 0 in
      let nw = darwin-send-dma cfd (wrapping-add-i64 src (u32-to-i64 off)) (wrapping-sub-u32 len off) in
      if gt-i32 nw 0 then
        tcp-send-all srv cfd src (wrapping-add-u32 off (wrapping-i32-to-u32 nw)) len tries
      else
        let _sl = c-usleep 1000 in
        tcp-send-all srv cfd src off len (wrapping-sub-u32 tries 1)

  tcp-recv-until-close :: HttpServer -> Fd -> I64 -> U32 -> U32 -> String -> U32 ->{IO, MVar} U32
  tcp-recv-until-close srv cfd dst cur cap needle tries =
    if (gt-u32 cur 0 && dma-contains-str dst cur needle) || eq-u32 tries 0 then cur
    else
      let _tk = http-server-worker-tick srv 0 0 in
      let nr = darwin-recv-dma cfd (wrapping-add-i64 dst (u32-to-i64 cur)) (saturating-sub-u32 cap cur) in
      if gt-i32 nr 0 then
        tcp-recv-until-close srv cfd dst (wrapping-add-u32 cur (wrapping-i32-to-u32 nr)) cap needle tries
      else if eq-i32 nr 0 then cur
      else
        let _sl = c-usleep 2000 in
        tcp-recv-until-close srv cfd dst cur cap needle (wrapping-sub-u32 tries 1)

  main :: Unit ->{IO, MVar} Int
  main _ =
    let b0 = router-builder-new () in
    case router-add b0 route-method-get "/plaintext" 1 of
      Err _ -> 10
      Ok b1 -> case router-freeze b1 of
        Err _ -> 11
        Ok router ->
          -- Tuned strict DoS policy: 80ms header timeout, 30ms grace, 2048B max header bytes
          let dos-pol0 = dos-with-min-header-rate 1024 2048 16 1024 (dos-policy-strict ()) in
          let dos-pol = dos-with-header-timeout 80000000 30000000 dos-pol0 in
          let cfg = server-config-with-dos-policy dos-pol (http-server-config-default ()) in
          case http-server-new cfg router of
            Err _ ->
              let _fr = router-destroy router in
              12
            Ok srv ->
              let _r1 = http-server-bind-inline-route srv 1 200 "text/plain" "Hello, World!" in
              let port = http-server-port srv in
              let buf-u = engine-dma-alloc 32768 4096 in
              let tx-buf = wrapping-u64-to-i64 buf-u in
              let rx-buf = wrapping-add-i64 tx-buf 16384 in

              -- 1. Slowloris attacker: sends partial header and stalls past 80ms -> 408 Request Timeout!
              let ok-slowloris = (case darwin-tcp-connect-nonblock ipv4-loopback port of
                Err _ -> False
                Ok cfd ->
                  let partial = "GET /plaintext HTTP/1.1\r\nX-Slow: a" in
                  let n = copy-str-dma partial tx-buf in
                  let _sd = tcp-send-all srv cfd tx-buf 0 n 40 in
                  let got = tcp-recv-until-close srv cfd rx-buf 0 8192 "408 Request Timeout" 120 in
                  let _cl = darwin-close-fd cfd in
                  dma-contains-str rx-buf got "HTTP/1.1 408 Request Timeout"
                    && dma-contains-str rx-buf got "Connection: close") in

              -- 2. Oversized-header attacker: sends 2500B header (> 2048B limit) -> 431!
              let ok-bomb = (case darwin-tcp-connect-nonblock ipv4-loopback port of
                Err _ -> False
                Ok cfd ->
                  let pfx = "GET /plaintext HTTP/1.1\r\nHost: localhost\r\nX-Bomb: " in
                  let np = copy-str-dma pfx tx-buf in
                  let _fl = fill-byte-dma (wrapping-add-i64 tx-buf (u32-to-i64 np)) 0 2500 65 in
                  let _e = copy-str-dma "\r\n\r\n" (wrapping-add-i64 tx-buf (u32-to-i64 (wrapping-add-u32 np 2500))) in
                  let total = wrapping-add-u32 np 2504 in
                  let _sd = tcp-send-all srv cfd tx-buf 0 total 40 in
                  let got = tcp-recv-until-close srv cfd rx-buf 0 8192 "431 Request Header Fields Too Large" 120 in
                  let _cl = darwin-close-fd cfd in
                  dma-contains-str rx-buf got "HTTP/1.1 431 Request Header Fields Too Large"
                    && dma-contains-str rx-buf got "Connection: close") in

              -- 3. Legitimate client: fast valid GET /plaintext -> 200 OK ("Hello, World!")!
              let ok-legit = (case darwin-tcp-connect-nonblock ipv4-loopback port of
                Err _ -> False
                Ok cfd ->
                  let req = "GET /plaintext HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n" in
                  let n = copy-str-dma req tx-buf in
                  let _sd = tcp-send-all srv cfd tx-buf 0 n 40 in
                  let got = tcp-recv-until-close srv cfd rx-buf 0 8192 "Hello, World!" 120 in
                  let _cl = darwin-close-fd cfd in
                  dma-contains-str rx-buf got "HTTP/1.1 200 OK"
                    && dma-contains-str rx-buf got "Hello, World!") in

              let tel = http-server-dos-telemetry srv in
              let st = http-server-stats srv in
              let _fb = engine-dma-free buf-u 32768 in
              let _fs = http-server-destroy srv in
              let _fr = router-destroy router in
              if not ok-slowloris then 21
              else if not ok-bomb then 22
              else if not ok-legit then 23
              else if eq-u64 tel.tel-slowloris 0 then 24
              else if eq-u64 tel.tel-header-bomb 0 then 25
              else if eq-u64 st.stats-h1-requests 0 then 26
              else 0
"#;
    build_and_run_leak_checked("live-server", src, 0);
}

// =========================================================================
// 4. Steady-State 100,000-Check Hot Loop:
//    `dos-on-accept` + `dos-on-header-bytes` + `dos-on-request-start` +
//    `dos-on-body-bytes` + `dos-on-write-progress` + `dos-on-close`
//    Asserting allocs == 0, atomic_rc == 0, and CINCH_LEAK_CHECK=1 (leaked=0)
// =========================================================================

#[test]
fn engine_security_dos_100000_hot_checks_zero_alloc_zero_atomic_rc() {
    let src = r#"
module Main where
  import Data.Bool
  import Data.Machine
  import Data.Option
  import Engine.Security.Dos
  import Engine.Types

  #[no-alloc]
  hot-loop :: DosGuard -> DosPolicy -> I64 -> U32 -> U32 -> U64 -> U32 ->{MVar} U32
  hot-loop g pol cds i n now-ns acc =
    if ge-u32 i n then acc
    else
      let ip = dos-ip-v4 (wrapping-add-u32 0x0A000001 (bit-and-u32 i 511)) in
      let t = wrapping-add-u64 now-ns (wrapping-mul-u64 (u32-to-u64 i) 100000) in
      let v0 = dos-on-accept g ip t in
      let _ci = conn-dos-init-dma cds pol ip t in
      let v1 = dos-on-header-bytes g cds 128 6 28 t in
      let v2 = dos-on-request-start g cds t in
      let v3 = dos-on-body-bytes g cds 512 t in
      let v4 = dos-on-write-progress g cds 1024 t in
      let _cl = dos-on-close g ip in
      let ok = (if dos-verdict-is-allow v0 then
        if dos-verdict-is-allow v1 then
          if dos-verdict-is-allow v2 then
            if dos-verdict-is-allow v3 then
              if dos-verdict-is-allow v4 then (1 :: U32) else 0
            else 0
          else 0
        else 0
      else 0) in
      hot-loop g pol cds (wrapping-add-u32 i 1) n now-ns (wrapping-add-u32 acc ok)

  main :: Unit ->{IO, MVar} Int
  main _ =
    let pol = dos-with-per-ip-limits 64 1000000 1000000 1000000 1000000 (dos-policy-default ()) in
    case dos-guard-new pol 2048 of
      None -> 10
      Some g ->
        let slab = engine-dma-alloc 4096 4096 in
        let cds = wrapping-u64-to-i64 slab in
        -- Warm up 64 iterations
        let _w = hot-loop g pol cds 0 64 1000000000 0 in
        -- Reset thread allocation & atomic RC counters, run 100,000 full cycles!
        let _rst = engine-thread-counters-reset () in
        let ok-count = hot-loop g pol cds 0 100000 20000000000 0 in
        let allocs = engine-thread-alloc-count () in
        let atomic-rc = engine-thread-atomic-rc-count () in
        let active-end = dos-guard-active-conns g in
        let _f = engine-dma-free slab 4096 in
        let _dg = dos-guard-destroy g in
        if ne-u32 ok-count 100000 then 21
        else if ne-u64 allocs 0 then 22
        else if ne-u64 atomic-rc 0 then 23
        else if ne-u32 active-end 0 then 24
        else 0
"#;
    build_and_run_leak_checked("100k-zero-alloc", src, 0);
}
