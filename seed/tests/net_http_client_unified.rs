//! Unified integration, `#[no-alloc]` audit, live loopback interop against
//! `Net.Http.Server` (HTTP/1.1 200-request keep-alive pooling with 199 pool
//! hits / 1 pool miss + Alt-Svc discovery, HTTP/2 H2C multiplexing, HTTP/3
//! over QUIC + RFC 9297 H3 Datagrams, RFC 6455 WebSocket handshake + SIMD
//! masked frame roundtrip), and `Engine.Sim` security/chaos tests for
//! `Net.Http.Client`.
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
        "cinch-net-http-client-{tag}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn build_and_run_leak_checked(tag: &str, src: &str, expected_code: i32) -> (String, String) {
    let dir = fresh_dir(tag);
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    let exe = dir.join(format!("hc-unified-{tag}"));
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
// 1. Manifest Registration & Compile-Time #[no-alloc] Audit of Net.Http.Client
// =========================================================================

#[test]
fn net_http_client_manifest_and_no_alloc_audit() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/.cinchpkg");
    let entry = pkg
        .modules
        .iter()
        .find(|m| m.name == "Net.Http.Client")
        .expect("Net.Http.Client missing from seed/prelude/.cinchpkg modules");
    assert_eq!(entry.path, "Net/Http/Client.cinch");

    let pos_v1 = pkg.order.iter().position(|n| n == "Net.Http.V1.Conn").unwrap();
    let pos_v2 = pkg.order.iter().position(|n| n == "Net.Http.V2.Conn").unwrap();
    let pos_v3 = pkg.order.iter().position(|n| n == "Net.Http.V3.Conn").unwrap();
    let pos_pool = pkg.order.iter().position(|n| n == "Net.Http.Proxy.Pool").unwrap();
    let pos_ws = pkg.order.iter().position(|n| n == "Net.Http.WebSocket.Frame").unwrap();
    let pos_spec = pkg.order.iter().position(|n| n == "Net.Http.Client.Spec").unwrap();
    let pos_pol = pkg.order.iter().position(|n| n == "Net.Http.Client.Policy").unwrap();
    let pos_client = pkg.order.iter().position(|n| n == "Net.Http.Client").unwrap();

    assert!(pos_v1 < pos_client);
    assert!(pos_v2 < pos_client);
    assert!(pos_v3 < pos_client);
    assert!(pos_pool < pos_client);
    assert!(pos_ws < pos_client);
    assert!(pos_spec < pos_client);
    assert!(pos_pol < pos_client);

    // Compile-time #[no-alloc] verification across every Tier-1 hot-path API in Net.Http.Client
    let dir = fresh_dir("no-alloc-audit");
    std::fs::write(
        dir.join("Main.cinch"),
        r#"
module Main where
  import Data.Bool
  import Data.Machine
  import Engine.Types
  import Net.Http.Client
  import Net.Http.Proxy.Pool
  import Net.Http.Types
  import Net.Http.V1.Conn
  import Net.Http.V3.Conn
  import Net.Http.WebSocket.Frame
  import Net.Quic.Conn

  #[no-alloc]
  audit-client-tier1-hot
    :: HttpClient -> ClientH2Conn -> H3Conn -> QuicConn
    -> I64 -> I64 -> I64 -> I64 -> I64
    ->{MVar} U32
  audit-client-tier1-hot hc h2c h3 q buf1 buf2 buf3 buf4 scratch =
    let ok = http-client-valid hc in
    let bid = http-client-origin-find-or-register hc 0x7F000001 8080 0 client-proto-h1 in
    let acq = http-client-pool-acquire hc bid 1000 in
    let _att = http-client-pool-attach-fd hc bid acq.par-slot (fd-invalid ()) pool-proto-h1 in
    let c0 = h1-client-conn-init 8 1048576 in
    let _rel = http-client-pool-release-h1 hc bid acq.par-slot c0 2000 in
    let _ev = http-client-pool-evict-expired hc bid 3000 in
    let _bm = http-client-pool-backend-metrics hc bid 3000 in
    let asp = http-client-alt-svc-parse-h3-port buf1 20 8080 in
    let _ar = http-client-alt-svc-record hc 0x7F000001 8080 8443 9999999 in
    let ase = http-client-alt-svc-lookup hc 0x7F000001 8080 5000 in
    let _ac = http-client-alt-svc-clear hc 0x7F000001 8080 in
    let hl = http-client-h1-prepare-request-dma hc 0x7F000001 8080 0 buf1 3 buf2 1 buf3 9 0 0 0 0 in
    let pr = http-client-h1-process-response-dma hc 0x7F000001 8080 5000 buf4 64 scratch 64 in
    let _fn = http-client-h1-finish-slot-dma hc bid acq.par-slot client-err-ok 200 1000 6000 in
    let sid = http-client-h2-send-request hc h2c method-code-get buf1 4 buf2 9 buf3 1 0 0 0 0 0 0 in
    let fed = http-client-h2-feed-dma hc h2c buf4 0 32 in
    let sr = http-client-h2-stream-result h2c sid in
    let _dg1 = http-client-h3-send-datagram h3 q 0 buf1 8 in
    let dg2 = http-client-h3-recv-datagram h3 q scratch 32 in
    let wsu = http-client-ws-build-upgrade-dma scratch 0 256 buf1 3 buf2 9 8080 buf3 24 in
    let wsv1 = http-client-ws-verify-accept-raw buf3 24 buf4 28 scratch in
    let wsv2 = http-client-ws-verify-accept hc buf4 64 buf3 24 in
    let wsm = http-client-ws-mask-frame-dma scratch 256 (eq-u32 0 0) ws-op-text 0x11223344 buf1 8 in
    let wsd = http-client-ws-decode-server-frame-dma (ws-parser-init-client ws-default-max-frame-size) buf4 0 16 in
    let st = http-client-stats hc in
    let b0 = if ok then (1 :: U32) else 0 in
    let b1 = if wsv1 then (1 :: U32) else 0 in
    let b2 = if wsv2 then (1 :: U32) else 0 in
    wrapping-add-u32 b0
      (wrapping-add-u32 b1
        (wrapping-add-u32 b2
          (wrapping-add-u32 (u8-to-u32 asp.asp-ok)
            (wrapping-add-u32 (u16-to-u32 ase.ase-h3-port)
              (wrapping-add-u32 hl
                (wrapping-add-u32 (u16-to-u32 pr.chr-status)
                  (wrapping-add-u32 sid
                    (wrapping-add-u32 fed
                      (wrapping-add-u32 (u16-to-u32 sr.h2sr-status)
                        (wrapping-add-u32 dg2.h3dg-payload-len
                          (wrapping-add-u32 wsu
                            (wrapping-add-u32 wsm
                              (wrapping-add-u32 wsd.wfr-consumed
                                (wrapping-u64-to-u32 st.cs-requests-total))))))))))))))

  main :: Int
  main = 0
"#,
    )
    .expect("write Main.cinch");

    let ifaces = common::check_interfaces(&dir, "Main.cinch")
        .expect("Net.Http.Client #[no-alloc] audit must check cleanly");
    let main_iface = ifaces
        .iter()
        .find(|i| i.module == "Main")
        .expect("Main interface present");
    let assert_entry = main_iface
        .assertions
        .iter()
        .find(|a| a.name == "audit-client-tier1-hot")
        .expect("missing assertion for audit-client-tier1-hot");
    assert!(
        assert_entry.facts.iter().any(|f| f == "no-alloc"),
        "expected no-alloc fact on audit-client-tier1-hot, got {:?}",
        assert_entry.facts
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// =========================================================================
// 2. Live Loopback HTTP/1.1 Keep-Alive against Net.Http.Server
//    (200 requests -> 199 pool hits / 1 pool miss, Alt-Svc discovery,
//     and 2,000-cycle steady-state 0 allocs / 0 atomic RC audit)
// =========================================================================

#[test]
fn net_http_client_live_h1_keepalive_200_requests_alt_svc_and_zero_alloc() {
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
  import Engine.Types
  import Net.Http.Client
  import Net.Http.Client.Policy
  import Net.Http.Proxy.Pool
  import Net.Http.Router
  import Net.Http.Server
  import Net.Http.Types
  import Net.Http.V1.Conn
  import Prim.Atomic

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

  dma-eq-str :: I64 -> U32 -> String ->{MVar} Bool
  dma-eq-str addr len s =
    let b = string-to-bytes s in
    let n32 = wrapping-i64-to-u32 (bytes-len-i64 b) in
    if ne-u32 len n32 then False
    else dma-eq-bytes addr b 0 (bytes-len b)

  dma-eq-bytes :: I64 -> Bytes -> Nat -> Nat ->{MVar} Bool
  dma-eq-bytes addr b i n =
    if i >= n then True
    else if i < bytes-len b then
      if ne-u8 (raw-load-u8 (wrapping-add-i64 addr (nat-to-i64 i))) (bytes-get-u8 b i) then False
      else dma-eq-bytes addr b (i + 1) n
    else False

  build-router :: Unit ->{IO, MVar} Result String RouterFrozen
  build-router _ =
    let b0 = router-builder-new () in
    case router-add b0 route-method-get "/plaintext" 1 of
      Err e -> Err e
      Ok b1 -> case router-add b1 route-method-get "/json" 2 of
        Err e -> Err e
        Ok b2 -> case router-add b2 route-method-get "/users/:id" 3 of
          Err e -> Err e
          Ok b3 -> router-freeze b3

  run-keepalive-loop
    :: HttpClient -> HttpServer -> U16
    -> I64 -> U32 -> I64 -> U32 -> I64 -> U32 -> I64 -> U32 -> I64 -> U32 -> I64
    -> U32 -> U32 ->{IO, MVar} Bool
  run-keepalive-loop hc srv port m-buf m-len p1-buf p1-len p2-buf p2-len p3-buf p3-len h-buf h-len body-out i n =
    if ge-u32 i n then True
    else
      let tick-fn = (\_ -> let _ = http-server-worker-tick srv 0 0 in ()) in
      let rem3 = rem-u32 i 3 in
      let (tbuf, tlen, want) = (
        if eq-u32 rem3 0 then (p1-buf, p1-len, "Hello, World!")
        else if eq-u32 rem3 1 then (p2-buf, p2-len, "{\"ok\":true}")
        else (p3-buf, p3-len, "user:42")) in
      let res = http-client-h1-exchange-dma-coop hc ipv4-loopback port 0
                  m-buf m-len tbuf tlen h-buf h-len 0 0 0 0 body-out 4096 tick-fn True in
      let expect-reused = if eq-u32 i 0 then (0 :: U8) else 1 in
      if ne-u8 res.chr-err client-err-ok then False
      else if ne-u16 res.chr-status 200 then False
      else if ne-u8 res.chr-reused expect-reused then False
      else if ne-u8 res.chr-kept-alive 1 then False
      else if not (dma-eq-str body-out res.chr-body-len want) then False
      else run-keepalive-loop hc srv port m-buf m-len p1-buf p1-len p2-buf p2-len p3-buf p3-len h-buf h-len body-out (wrapping-add-u32 i 1) n

  -- Pure #[no-alloc] steady-state hot loop verifying 0 allocs and 0 atomic RC across 2,000 cycles!
  #[no-alloc]
  steady-state-loop
    :: HttpClient -> U16 -> U32
    -> I64 -> U32 -> I64 -> U32 -> I64 -> U32
    -> I64 -> U32 -> I64
    -> U32 -> U32 -> U64 ->{MVar} U64
  steady-state-loop hc bid port-u32 m-buf m-len p-buf p-len h-buf h-len rx-buf rx-len body-out i n acc =
    if ge-u32 i n then acc
    else
      let port = wrapping-u32-to-u16 port-u32 in
      let now-ns = wrapping-add-u64 1000000000 (u32-to-u64 i) in
      let acq = http-client-pool-acquire hc bid now-ns in
      let hl = http-client-h1-prepare-request-dma hc ipv4-loopback port 0 m-buf m-len p-buf p-len h-buf h-len 0 0 0 0 in
      let pr = http-client-h1-process-response-dma hc ipv4-loopback port now-ns rx-buf rx-len body-out 1024 in
      let _kept = http-client-h1-finish-slot-dma hc bid acq.par-slot pr.chr-err pr.chr-status 500 now-ns in
      let step = wrapping-add-u64 (u32-to-u64 hl) (u32-to-u64 pr.chr-body-len) in
      steady-state-loop hc bid port-u32 m-buf m-len p-buf p-len h-buf h-len rx-buf rx-len body-out (wrapping-add-u32 i 1) n (wrapping-add-u64 acc step)

  main :: Unit ->{IO, MVar} Int
  main _ =
    case build-router () of
      Err _ -> 10
      Ok router ->
        let scfg = http-server-config-with-alt-svc 1 86400 (http-server-config-default ()) in
        case http-server-new scfg router of
          Err _ ->
            let _fr = router-destroy router in
            11
          Ok srv ->
            let _r1 = http-server-bind-inline-route srv 1 200 "text/plain" "Hello, World!" in
            let _r2 = http-server-bind-inline-route srv 2 200 "application/json" "{\"ok\":true}" in
            let _r3 = http-server-bind-param-route srv 3 200 "text/plain" "user:" "" in
            let port = http-server-port srv in
            let ccfg = http-client-config-with-alt-svc-h3 True
                         (http-client-config-with-ssrf (ssrf-policy-allow-loopback ())
                           (http-client-config-default ())) in
            case http-client-new ccfg of
              Err _ ->
                let _fs = http-server-destroy srv in
                let _fr = router-destroy router in
                12
              Ok hc ->
                let slab = engine-dma-alloc 16384 4096 in
                let base = wrapping-u64-to-i64 slab in
                let m-buf = base in
                let m-len = copy-str-dma "GET" m-buf in
                let p1-buf = wrapping-add-i64 base 64 in
                let p1-len = copy-str-dma "/plaintext" p1-buf in
                let p2-buf = wrapping-add-i64 base 128 in
                let p2-len = copy-str-dma "/json" p2-buf in
                let p3-buf = wrapping-add-i64 base 192 in
                let p3-len = copy-str-dma "/users/42" p3-buf in
                let h-buf = wrapping-add-i64 base 256 in
                let h-len = copy-str-dma "localhost" h-buf in
                let body-out = wrapping-add-i64 base 1024 in
                let ok200 = run-keepalive-loop hc srv port m-buf m-len p1-buf p1-len p2-buf p2-len p3-buf p3-len h-buf h-len body-out 0 200 in
                let st = http-client-stats hc in
                let now-ns = darwin-clock-monotonic-ns () in
                let alt = http-client-alt-svc-lookup hc ipv4-loopback port now-ns in
                let srv-st = http-server-stats srv in

                -- Now run 2,000 steady-state #[no-alloc] cycles on a fresh client to assert 0 allocs & 0 atomic RC!
                let rx-sample = wrapping-add-i64 base 8192 in
                let rx-slen = copy-str-dma "HTTP/1.1 200 OK\r\nContent-Length: 13\r\nConnection: keep-alive\r\nAlt-Svc: h3=\":8443\"; ma=3600\r\n\r\nHello, World!" rx-sample in
                let (ss-allocs, ss-atomics, ss-sum) = (
                  case http-client-new ccfg of
                    Err _ -> (999, 999, 0)
                    Ok hc2 ->
                      let bid2 = http-client-origin-find-or-register hc2 ipv4-loopback 8443 0 client-proto-h1 in
                      -- Seed 1 idle slot (with invalid fd -1 so teardown never touches OS fds)
                      let a0 = http-client-pool-acquire hc2 bid2 1000 in
                      let _att = http-client-pool-attach-fd hc2 bid2 a0.par-slot (fd-invalid ()) pool-proto-h1 in
                      let _rl = pool-release-idle (http-client-pool hc2) bid2 a0.par-slot 1000 in
                      let _rst = engine-thread-counters-reset () in
                      let tot = steady-state-loop hc2 bid2 8443 m-buf m-len p1-buf p1-len h-buf h-len rx-sample rx-slen body-out 0 2000 0 in
                      let al = engine-thread-alloc-count () in
                      let ar = engine-thread-atomic-rc-count () in
                      let _fh2 = http-client-destroy hc2 in
                      (al, ar, tot)) in

                let _fsb = engine-dma-free slab 16384 in
                let _fhc = http-client-destroy hc in
                let _fsrv = http-server-destroy srv in
                let _frot = router-destroy router in

                if not ok200 then 20
                else if ne-u64 st.cs-requests-total 200 then 21
                else if ne-u64 st.cs-responses-ok 200 then 22
                else if ne-u64 st.cs-h1-requests 200 then 23
                else if ne-u64 st.cs-pool-hits 199 then 24
                else if ne-u64 st.cs-pool-misses 1 then 25
                else if ne-u64 srv-st.stats-tcp-accepted 1 then 26
                else if ne-u64 srv-st.stats-h1-requests 200 then 27
                else if eq-u8 alt.ase-found 0 then 28
                else if ne-u16 alt.ase-h3-port port then 29
                else if eq-u64 st.cs-alt-svc-upgrades 0 then 30
                else if ne-u64 ss-allocs 0 then 31
                else if ne-u64 ss-atomics 0 then 32
                else if eq-u64 ss-sum 0 then 33
                else 0
"#;
    build_and_run_leak_checked("live-h1-keepalive-200", src, 0);
}

// =========================================================================
// 3. Live Loopback HTTP/2 Prior-Knowledge H2C Multiplexing against Net.Http.Server
// =========================================================================

#[test]
fn net_http_client_live_h2c_multiplexing_against_server() {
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
  import Engine.Types
  import Net.Http.Client
  import Net.Http.Client.Policy
  import Net.Http.Router
  import Net.Http.Server
  import Net.Http.Types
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

  dma-eq-str :: I64 -> U32 -> String ->{MVar} Bool
  dma-eq-str addr len s =
    let b = string-to-bytes s in
    let n32 = wrapping-i64-to-u32 (bytes-len-i64 b) in
    if ne-u32 len n32 then False
    else dma-eq-bytes addr b 0 (bytes-len b)

  dma-eq-bytes :: I64 -> Bytes -> Nat -> Nat ->{MVar} Bool
  dma-eq-bytes addr b i n =
    if i >= n then True
    else if i < bytes-len b then
      if ne-u8 (raw-load-u8 (wrapping-add-i64 addr (nat-to-i64 i))) (bytes-get-u8 b i) then False
      else dma-eq-bytes addr b (i + 1) n
    else False

  build-router :: Unit ->{IO, MVar} Result String RouterFrozen
  build-router _ =
    let b0 = router-builder-new () in
    case router-add b0 route-method-get "/plaintext" 1 of
      Err e -> Err e
      Ok b1 -> case router-add b1 route-method-get "/json" 2 of
        Err e -> Err e
        Ok b2 -> case router-add b2 route-method-get "/users/:id" 3 of
          Err e -> Err e
          Ok b3 -> router-freeze b3

  pump-h2-until-four :: HttpServer -> HttpClient -> ClientH2Conn -> U32 ->{IO, MVar} I32
  pump-h2-until-four srv hc h2c tries =
    let _tk = http-server-worker-tick srv 0 0 in
    let done = http-client-h2-poll-fd hc h2c in
    if ge-i32 done 4 || eq-u32 tries 0 then done
    else
      let _sl = c-usleep 400 in
      pump-h2-until-four srv hc h2c (wrapping-sub-u32 tries 1)

  main :: Unit ->{IO, MVar} Int
  main _ =
    case build-router () of
      Err _ -> 10
      Ok router ->
        let scfg = http-server-config-default () in
        case http-server-new scfg router of
          Err _ ->
            let _fr = router-destroy router in
            11
          Ok srv ->
            let _r1 = http-server-bind-inline-route srv 1 200 "text/plain" "Hello, H2!" in
            let _r2 = http-server-bind-inline-route srv 2 200 "application/json" "{\"h2\":2}" in
            let _r3 = http-server-bind-param-route srv 3 200 "text/plain" "user:" "" in
            let port = http-server-port srv in
            let ccfg = http-client-config-with-ssrf (ssrf-policy-allow-loopback ()) (http-client-config-default ()) in
            case http-client-new ccfg of
              Err _ ->
                let _fs = http-server-destroy srv in
                let _fr = router-destroy router in
                12
              Ok hc ->
                case darwin-tcp-connect-nonblock ipv4-loopback port of
                  Err _ ->
                    let _fh = http-client-destroy hc in
                    let _fs = http-server-destroy srv in
                    let _fr = router-destroy router in
                    13
                  Ok cfd ->
                    case http-client-h2-wrap-fd hc cfd of
                      Err _ ->
                        let _cl = darwin-close-fd cfd in
                        let _fh = http-client-destroy hc in
                        let _fs = http-server-destroy srv in
                        let _fr = router-destroy router in
                        14
                      Ok h2c ->
                        let slab = engine-dma-alloc 4096 4096 in
                        let base = wrapping-u64-to-i64 slab in
                        let sch-buf = base in
                        let sch-len = copy-str-dma "http" sch-buf in
                        let auth-buf = wrapping-add-i64 base 64 in
                        let auth-len = copy-str-dma "localhost" auth-buf in
                        let p1-buf = wrapping-add-i64 base 128 in
                        let p1-len = copy-str-dma "/plaintext" p1-buf in
                        let p2-buf = wrapping-add-i64 base 192 in
                        let p2-len = copy-str-dma "/json" p2-buf in
                        let p3-buf = wrapping-add-i64 base 256 in
                        let p3-len = copy-str-dma "/users/99" p3-buf in

                        -- Queue 4 concurrent multiplexed streams (1, 3, 5, 7) on ONE TCP connection!
                        let s1 = http-client-h2-send-request hc h2c method-code-get sch-buf sch-len auth-buf auth-len p1-buf p1-len 0 0 0 0 0 0 in
                        let s2 = http-client-h2-send-request hc h2c method-code-get sch-buf sch-len auth-buf auth-len p2-buf p2-len 0 0 0 0 0 0 in
                        let s3 = http-client-h2-send-request hc h2c method-code-get sch-buf sch-len auth-buf auth-len p3-buf p3-len 0 0 0 0 0 0 in
                        let s4 = http-client-h2-send-request hc h2c method-code-get sch-buf sch-len auth-buf auth-len p1-buf p1-len 0 0 0 0 0 0 in

                        let done = pump-h2-until-four srv hc h2c 150 in
                        let r1 = http-client-h2-stream-result h2c s1 in
                        let r2 = http-client-h2-stream-result h2c s2 in
                        let r3 = http-client-h2-stream-result h2c s3 in
                        let r4 = http-client-h2-stream-result h2c s4 in

                        let ok1 = ne-u8 r1.h2sr-done 0 && eq-u8 r1.h2sr-reset 0 && eq-u16 r1.h2sr-status 200 && dma-eq-str r1.h2sr-body-addr r1.h2sr-body-len "Hello, H2!" in
                        let ok2 = ne-u8 r2.h2sr-done 0 && eq-u8 r2.h2sr-reset 0 && eq-u16 r2.h2sr-status 200 && dma-eq-str r2.h2sr-body-addr r2.h2sr-body-len "{\"h2\":2}" in
                        let ok3 = ne-u8 r3.h2sr-done 0 && eq-u8 r3.h2sr-reset 0 && eq-u16 r3.h2sr-status 200 && dma-eq-str r3.h2sr-body-addr r3.h2sr-body-len "user:99" in
                        let ok4 = ne-u8 r4.h2sr-done 0 && eq-u8 r4.h2sr-reset 0 && eq-u16 r4.h2sr-status 200 && dma-eq-str r4.h2sr-body-addr r4.h2sr-body-len "Hello, H2!" in

                        let cst = http-client-stats hc in
                        let sst = http-server-stats srv in
                        let _fsb = engine-dma-free slab 4096 in
                        let _fh2 = http-client-h2-destroy h2c True in
                        let _fhc = http-client-destroy hc in
                        let _fsrv = http-server-destroy srv in
                        let _frot = router-destroy router in

                        if ne-u32 s1 1 || ne-u32 s2 3 || ne-u32 s3 5 || ne-u32 s4 7 then 20
                        else if lt-i32 done 4 then 21
                        else if not ok1 then 22
                        else if not ok2 then 23
                        else if not ok3 then 24
                        else if not ok4 then 25
                        else if ne-u64 cst.cs-h2-requests 4 then 26
                        else if ne-u64 cst.cs-responses-ok 4 then 27
                        else if ne-u64 sst.stats-tcp-accepted 1 then 28
                        else if ne-u64 sst.stats-h2-requests 4 then 29
                        else 0
"#;
    build_and_run_leak_checked("live-h2c-multiplex", src, 0);
}

// =========================================================================
// 4. End-to-End HTTP/3 over QUIC (`h3-conn-drive-quic`) + RFC 9297 H3 Datagrams
//    AND Live UDP Loopback HTTP/3 against Net.Http.Server
// =========================================================================

#[test]
fn net_http_client_h3_over_quic_and_rfc9297_datagrams() {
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
  import Engine.Types
  import Net.Http.Client
  import Net.Http.Client.Policy
  import Net.Http.Router
  import Net.Http.Server
  import Net.Http.Types
  import Net.Http.V3.Conn
  import Net.Quic.Conn
  import Net.Quic.Types
  import Prim.Atomic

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

  dma-eq-str :: I64 -> U32 -> String ->{MVar} Bool
  dma-eq-str addr len s =
    let b = string-to-bytes s in
    let n32 = wrapping-i64-to-u32 (bytes-len-i64 b) in
    if ne-u32 len n32 then False
    else dma-eq-bytes addr b 0 (bytes-len b)

  dma-eq-bytes :: I64 -> Bytes -> Nat -> Nat ->{MVar} Bool
  dma-eq-bytes addr b i n =
    if i >= n then True
    else if i < bytes-len b then
      if ne-u8 (raw-load-u8 (wrapping-add-i64 addr (nat-to-i64 i))) (bytes-get-u8 b i) then False
      else dma-eq-bytes addr b (i + 1) n
    else False

  main :: Unit ->{IO, MVar} Int
  main _ =
    let ccfg = http-client-config-with-ssrf (ssrf-policy-allow-loopback ()) (http-client-config-default ()) in
    case http-client-new ccfg of
      Err _ -> 10
      Ok hc ->
        let slab = engine-dma-alloc 8192 4096 in
        let base = wrapping-u64-to-i64 slab in
        let path-buf = base in
        let path-len = copy-str-dma "/plaintext" path-buf in
        let auth-buf = wrapping-add-i64 base 128 in
        let auth-len = copy-str-dma "localhost" auth-buf in
        let srv-body = wrapping-add-i64 base 256 in
        let srv-blen = copy-str-dma "h3-client-interop-ok" srv-body in
        let dg-tx = wrapping-add-i64 base 512 in
        let dg-tx-len = copy-str-dma "rfc9297-client-dgram" dg-tx in
        let dg-srv-tmp = wrapping-add-i64 base 768 in
        let body-out = wrapping-add-i64 base 1024 in
        let dg-rx-out = wrapping-add-i64 base 2048 in

        -- Part A: Direct AEAD-protected QUIC + HTTP/3 exchange via `http-client-h3-exchange-quic`
        let c-scid = quic-cid-encode-core (core-id 0) 11 0 8 in
        let c-dcid = quic-cid-encode-core (core-id 0) 22 0 8 in
        let s-scid = quic-cid-encode-core (core-id 0) 33 0 8 in
        let t0 = (1000000000 :: U64) in
        let cli-q = quic-conn-new-client c-scid c-dcid 1 1280 t0 12345 in
        let srv-q = quic-conn-new-server s-scid c-scid c-dcid 2 1280 t0 67890 in
        let ok-direct = (
          case h3-conn-new h3-role-client of
            None -> False
            Some cli-h3 ->
              case h3-conn-new h3-role-server of
                None ->
                  let _f1 = h3-conn-destroy cli-h3 in
                  False
                Some srv-h3 ->
                  let on-req = (\sh3 sq sid ->
                    let _sr = h3-conn-send-response-quic sh3 sq sid 200 srv-body srv-blen in
                    let dg = h3-conn-recv-datagram sh3 sq dg-srv-tmp 256 in
                    if ne-u8 dg.h3dg-ok 0 then
                      let _ec = h3-conn-send-datagram sh3 sq dg.h3dg-stream-id dg-srv-tmp dg.h3dg-payload-len in
                      ()
                    else ()) in
                  let r = http-client-h3-exchange-quic hc cli-h3 cli-q srv-h3 srv-q
                            method-code-get path-buf path-len auth-buf auth-len 0 0
                            body-out 1024 dg-tx dg-tx-len dg-rx-out 256 on-req t0 in
                  let ok = eq-u8 r.h3r-err client-err-ok
                             && eq-u16 r.h3r-status 200
                             && dma-eq-str body-out r.h3r-body-len "h3-client-interop-ok"
                             && ne-u8 r.h3r-dgram-ok 0
                             && dma-eq-str dg-rx-out r.h3r-dgram-len "rfc9297-client-dgram" in
                  let _f2 = h3-conn-destroy srv-h3 in
                  let _f1 = h3-conn-destroy cli-h3 in
                  ok) in
        let _fq1 = quic-conn-destroy cli-q in
        let _fq2 = quic-conn-destroy srv-q in

        -- Part B: Live UDP loopback HTTP/3 + RFC 9297 H3 Datagram against Net.Http.Server!
        let ok-udp = (
          let b0 = router-builder-new () in
          case router-add b0 route-method-get "/plaintext" 1 of
            Err _ -> False
            Ok b1 -> case router-freeze b1 of
              Err _ -> False
              Ok router ->
                case http-server-new (http-server-config-default ()) router of
                  Err _ ->
                    let _fr = router-destroy router in
                    False
                  Ok srv ->
                    let _r1 = http-server-bind-inline-route srv 1 200 "text/plain" "Hello, H3-UDP!" in
                    let port = http-server-port srv in
                    let tick-fn = (\_ -> let _ = http-server-worker-tick srv 0 0 in ()) in
                    let r2 = http-client-h3-exchange-udp hc ipv4-loopback port
                               method-code-get path-buf path-len auth-buf auth-len 0 0
                               body-out 1024 dg-tx dg-tx-len dg-rx-out 256 tick-fn in
                    let ok = eq-u8 r2.h3r-err client-err-ok
                               && eq-u16 r2.h3r-status 200
                               && dma-eq-str body-out r2.h3r-body-len "Hello, H3-UDP!"
                               && ne-u8 r2.h3r-dgram-ok 0
                               && dma-eq-str dg-rx-out r2.h3r-dgram-len "rfc9297-client-dgram" in
                    let _fs = http-server-destroy srv in
                    let _fr = router-destroy router in
                    ok) in

        let st = http-client-stats hc in
        let _fsb = engine-dma-free slab 8192 in
        let _fhc = http-client-destroy hc in
        if not ok-direct then 20
        else if not ok-udp then 21
        else if ne-u64 st.cs-h3-requests 2 then 22
        else if ne-u64 st.cs-responses-ok 2 then 23
        else 0
"#;
    build_and_run_leak_checked("h3-quic-and-datagrams", src, 0);
}

// =========================================================================
// 5. WebSocket RFC 6455 Client Handshake + Sec-WebSocket-Accept + SIMD Masked Frame
// =========================================================================

#[test]
fn net_http_client_ws_handshake_verify_accept_and_simd_masked_roundtrip() {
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
  import Engine.Types
  import Net.Http.Client
  import Net.Http.Client.Policy
  import Net.Http.Router
  import Net.Http.Server
  import Net.Http.Types
  import Net.Http.WebSocket.Frame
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

  dma-eq-str :: I64 -> U32 -> String ->{MVar} Bool
  dma-eq-str addr len s =
    let b = string-to-bytes s in
    let n32 = wrapping-i64-to-u32 (bytes-len-i64 b) in
    if ne-u32 len n32 then False
    else dma-eq-bytes addr b 0 (bytes-len b)

  dma-eq-bytes :: I64 -> Bytes -> Nat -> Nat ->{MVar} Bool
  dma-eq-bytes addr b i n =
    if i >= n then True
    else if i < bytes-len b then
      if ne-u8 (raw-load-u8 (wrapping-add-i64 addr (nat-to-i64 i))) (bytes-get-u8 b i) then False
      else dma-eq-bytes addr b (i + 1) n
    else False

  recv-loop :: HttpServer -> Fd -> I64 -> U32 -> U32 -> U32 -> U32 ->{IO, MVar} U32
  recv-loop srv fd dst cur cap min-bytes tries =
    if ge-u32 cur min-bytes || eq-u32 tries 0 then cur
    else
      let _tk = http-server-worker-tick srv 0 0 in
      let nr = darwin-recv-dma fd (wrapping-add-i64 dst (u32-to-i64 cur)) (saturating-sub-u32 cap cur) in
      if gt-i32 nr 0 then
        recv-loop srv fd dst (wrapping-add-u32 cur (wrapping-i32-to-u32 nr)) cap min-bytes tries
      else
        let _sl = c-usleep 400 in
        recv-loop srv fd dst cur cap min-bytes (wrapping-sub-u32 tries 1)

  send-all :: HttpServer -> Fd -> I64 -> U32 -> U32 -> U32 ->{IO, MVar} Bool
  send-all srv fd src off len tries =
    if ge-u32 off len then True
    else if eq-u32 tries 0 then False
    else
      let _tk = http-server-worker-tick srv 0 0 in
      let nw = darwin-send-dma fd (wrapping-add-i64 src (u32-to-i64 off)) (wrapping-sub-u32 len off) in
      if gt-i32 nw 0 then
        send-all srv fd src (wrapping-add-u32 off (wrapping-i32-to-u32 nw)) len tries
      else
        let _sl = c-usleep 400 in
        send-all srv fd src off len (wrapping-sub-u32 tries 1)

  main :: Unit ->{IO, MVar} Int
  main _ =
    let b0 = router-builder-new () in
    case router-add b0 route-method-get "/ws" 1 of
      Err _ -> 10
      Ok b1 -> case router-freeze b1 of
        Err _ -> 11
        Ok router ->
          case http-server-new (http-server-config-default ()) router of
            Err _ ->
              let _fr = router-destroy router in
              12
            Ok srv ->
              let _r1 = http-server-bind-ws-route srv 1 0 in
              let port = http-server-port srv in
              let ccfg = http-client-config-with-ssrf (ssrf-policy-allow-loopback ()) (http-client-config-default ()) in
              case http-client-new ccfg of
                Err _ ->
                  let _fs = http-server-destroy srv in
                  let _fr = router-destroy router in
                  13
                Ok hc ->
                  let slab = engine-dma-alloc 16384 4096 in
                  let base = wrapping-u64-to-i64 slab in
                  let path-buf = base in
                  let path-len = copy-str-dma "/ws" path-buf in
                  let bad-path = wrapping-add-i64 base 32 in
                  let bad-plen = copy-str-dma "/ws\r\nX-Inject: 1" bad-path in
                  let host-buf = wrapping-add-i64 base 64 in
                  let host-len = copy-str-dma "localhost" host-buf in
                  let key-buf = wrapping-add-i64 base 128 in
                  let key-len = copy-str-dma "dGhlIHNhbXBsZSBub25jZQ==" key-buf in
                  let tx-buf = wrapping-add-i64 base 512 in
                  let rx-buf = wrapping-add-i64 base 4096 in
                  let msg-buf = wrapping-add-i64 base 8192 in
                  let bad-resp = wrapping-add-i64 base 12288 in

                  -- 1. Injection guard on upgrade builder must reject CRLF in path
                  let bad-u = http-client-ws-build-upgrade-dma tx-buf 0 1024 bad-path bad-plen host-buf host-len port key-buf key-len in
                  let ok-inj = gt-u32 bad-u 1024 in

                  -- 2. Tampered Sec-WebSocket-Accept must be rejected
                  let bad-rlen = copy-str-dma "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: AAAAAAAAAAAAAAAAAAAAAAAAAAA=\r\n\r\n" bad-resp in
                  let ok-tamper-rej = not (http-client-ws-verify-accept hc bad-resp bad-rlen key-buf key-len) in

                  -- 3. Live RFC 6455 handshake + SIMD masked frame roundtrip against Net.Http.Server
                  let ok-live = (
                    case darwin-tcp-connect-nonblock ipv4-loopback port of
                      Err _ -> False
                      Ok cfd ->
                        let ulen = http-client-ws-build-upgrade-dma tx-buf 0 1024 path-buf path-len host-buf host-len port key-buf key-len in
                        let _sd1 = send-all srv cfd tx-buf 0 ulen 60 in
                        let got1 = recv-loop srv cfd rx-buf 0 4096 129 100 in
                        let accept-ok = http-client-ws-verify-accept hc rx-buf got1 key-buf key-len in
                        -- Send client masked frame using Engine.Simd.Mask via http-client-ws-mask-frame-dma
                        let mlen = copy-str-dma "cinch-ws-client-simd-ok" msg-buf in
                        let flen = http-client-ws-mask-frame-dma tx-buf 1024 True ws-op-text 0xCAFEBABE msg-buf mlen in
                        let _sd2 = send-all srv cfd tx-buf 0 flen 60 in
                        let got2 = recv-loop srv cfd rx-buf 0 4096 (wrapping-add-u32 mlen 2) 100 in
                        let _cl = darwin-close-fd cfd in
                        let ps = ws-parser-init-client ws-default-max-frame-size in
                        let fr = http-client-ws-decode-server-frame-dma ps rx-buf 0 got2 in
                        accept-ok
                          && eq-u8 fr.wfr-status ws-parse-ok
                          && eq-u8 fr.wfr-opcode ws-op-text
                          && dma-eq-str (wrapping-add-i64 rx-buf (u32-to-i64 fr.wfr-payload-off)) fr.wfr-payload-len "cinch-ws-client-simd-ok") in

                  let _fsb = engine-dma-free slab 16384 in
                  let _fhc = http-client-destroy hc in
                  let _fsrv = http-server-destroy srv in
                  let _frot = router-destroy router in
                  if not ok-inj then 20
                  else if not ok-tamper-rej then 21
                  else if not ok-live then 22
                  else 0
"#;
    build_and_run_leak_checked("ws-handshake-and-simd-mask", src, 0);
}

// =========================================================================
// 6. Security & Chaos under Engine.Sim:
//    - Redirect chain with cross-origin Authorization/Cookie stripping
//    - https -> http downgrade rejection
//    - SSRF block on initial target AND on redirect target (169.254.169.254)
//    - Non-idempotent POST NOT retried on 503 after write; GET IS retried
//    - Smuggling TE+CL response closes socket without pool poisoning
//    - Circuit breaker trips on consecutive upstream failures
// =========================================================================

#[test]
fn net_http_client_security_and_chaos_under_engine_sim() {
    let src = r#"
module Main where
  import Data.Bool
  import Data.Bytes
  import Data.Core
  import Data.Machine
  import Data.Mutable.Var
  import Data.Nat
  import Data.Option
  import Data.Result
  import Data.String
  import Engine.Sim
  import Engine.Sim.Faults
  import Engine.Types
  import Net.Http.Client
  import Net.Http.Client.Policy
  import Net.Http.Proxy.Pool
  import Net.Http.Types

  bytes-contains-str :: Bytes -> String -> Bool
  bytes-contains-str hay needle-s =
    let nb = string-to-bytes needle-s in
    let hlen = bytes-len hay in
    let nlen = bytes-len nb in
    if nlen == 0 then True
    else if hlen < nlen then False
    else bytes-find-loop hay nb 0 (hlen - nlen) nlen

  bytes-find-loop :: Bytes -> Bytes -> Nat -> Nat -> Nat -> Bool
  bytes-find-loop hay nb pos lim nlen =
    if pos > lim then False
    else if bytes-match-at hay nb pos 0 nlen then True
    else bytes-find-loop hay nb (pos + 1) lim nlen

  bytes-match-at :: Bytes -> Bytes -> Nat -> Nat -> Nat -> Bool
  bytes-match-at hay nb pos i nlen =
    if i >= nlen then True
    else if pos + i < bytes-len hay && i < bytes-len nb then
      if ne-u8 (bytes-get-u8 hay (pos + i)) (bytes-get-u8 nb i) then False
      else bytes-match-at hay nb pos (i + 1) nlen
    else False

  str-eq :: String -> String -> Bool
  str-eq a b = eq-i64 (string-compare a b) 0

  bytes-to-str :: Bytes -> String
  bytes-to-str b = case string-from-bytes b of
    Some s -> s
    None -> ""

  main :: forall r. Unit ->{IO, IO r, Mut r, MVar} Int
  main _ =
    let w = sim-world-new 777 faults-clean in
    let ccfg = http-client-config-with-retry
                 (retry-policy-with-backoff (retry-policy-with-max-retries (retry-policy-default ()) 3) 1000 5000)
                 (http-client-config-default ()) in
    case http-client-new ccfg of
      Err _ -> 10
      Ok hc ->
        -- 1. Redirect chain: https://origin-a.example/start -> 302 /step2 (same-origin, keeps Auth)
        --    -> 302 https://origin-b.example/final (cross-origin, MUST strip Authorization & Cookie!)
        let v-step2-had-auth = var-new False in
        let v-final-leaked = var-new False in
        let redir-srv = (\sw sfd url _ has-auth raw-req ->
          if str-eq url.cu-host "origin-a.example" && str-eq url.cu-path "/start" then
            let _s = sim-tcp-send sw sfd (string-to-bytes "HTTP/1.1 302 Found\r\nLocation: /step2\r\nContent-Length: 0\r\nConnection: keep-alive\r\n\r\n") in
            ()
          else if str-eq url.cu-host "origin-a.example" && str-eq url.cu-path "/step2" then
            let _w1 = var-write v-step2-had-auth (has-auth && bytes-contains-str raw-req "Bearer secret-tok") in
            let _s = sim-tcp-send sw sfd (string-to-bytes "HTTP/1.1 302 Found\r\nLocation: https://origin-b.example/final\r\nContent-Length: 0\r\nConnection: keep-alive\r\n\r\n") in
            ()
          else
            let leaked = has-auth || bytes-contains-str raw-req "secret-tok" || bytes-contains-str raw-req "sid=xyz" in
            let _w2 = var-write v-final-leaked leaked in
            let _s = sim-tcp-send sw sfd (string-to-bytes "HTTP/1.1 200 OK\r\nContent-Length: 7\r\nConnection: keep-alive\r\n\r\narrived") in
            ()) in
        let req1 = client-request-make method-code-get "https://origin-a.example/start" (bytes-new 0) "Bearer secret-tok" "sid=xyz" in
        let r1 = http-client-sim-exchange w hc req1 redir-srv in
        let ok-redir = eq-u8 r1.cresp-err client-err-ok
                         && eq-u16 r1.cresp-status 200
                         && eq-u8 r1.cresp-redirects 2
                         && not r1.cresp-auth-sent
                         && str-eq (bytes-to-str r1.cresp-body) "arrived"
                         && var-read v-step2-had-auth
                         && not (var-read v-final-leaked) in

        -- 2. https -> http downgrade rejection
        let v-downgrade-hit = var-new False in
        let down-srv = (\sw sfd url _ _ _ ->
          if str-eq url.cu-scheme "http" then
            let _w = var-write v-downgrade-hit True in
            let _s = sim-tcp-send sw sfd (string-to-bytes "HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nfail") in
            ()
          else
            let _s = sim-tcp-send sw sfd (string-to-bytes "HTTP/1.1 302 Found\r\nLocation: http://secure.example/plain\r\nContent-Length: 0\r\n\r\n") in
            ()) in
        let r2 = http-client-sim-exchange w hc (client-request-get "https://secure.example/start") down-srv in
        let ok-downgrade = eq-u8 r2.cresp-err client-err-redirect-downgrade && not (var-read v-downgrade-hit) in

        -- 3. SSRF block on initial target AND on redirect target (169.254.169.254)
        let v-ssrf-hit = var-new False in
        let ssrf-srv = (\sw sfd url _ _ _ ->
          if str-eq url.cu-host "169.254.169.254" then
            let _w = var-write v-ssrf-hit True in
            let _s = sim-tcp-send sw sfd (string-to-bytes "HTTP/1.1 200 OK\r\nContent-Length: 6\r\n\r\nsecret") in
            ()
          else
            let _s = sim-tcp-send sw sfd (string-to-bytes "HTTP/1.1 302 Found\r\nLocation: https://169.254.169.254/latest/meta-data/\r\nContent-Length: 0\r\n\r\n") in
            ()) in
        let r3a = http-client-sim-exchange w hc (client-request-get "http://169.254.169.254/latest/meta-data/") ssrf-srv in
        let r3b = http-client-sim-exchange w hc (client-request-get "https://public.example/go") ssrf-srv in
        let ok-ssrf = eq-u8 r3a.cresp-err client-err-ssrf-blocked
                        && eq-u8 r3b.cresp-err client-err-ssrf-blocked
                        && not (var-read v-ssrf-hit) in

        -- 4. Non-idempotent POST NOT retried on 503 after write; idempotent GET IS retried & succeeds!
        let v-post-hits = var-new (0 :: U32) in
        let post-srv = (\sw sfd _ _ _ _ ->
          let _w = var-write v-post-hits (wrapping-add-u32 (var-read v-post-hits) 1) in
          let _s = sim-tcp-send sw sfd (string-to-bytes "HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: keep-alive\r\n\r\n") in
          ()) in
        let req-post = client-request-make method-code-post "https://api-post.example/charge" (string-to-bytes "amt=100") "" "" in
        let r4a = http-client-sim-exchange w hc req-post post-srv in
        let ok-post-no-retry = eq-u8 r4a.cresp-err client-err-ok
                                 && eq-u16 r4a.cresp-status 503
                                 && eq-u8 r4a.cresp-retries 0
                                 && eq-u32 (var-read v-post-hits) 1 in

        let v-get-hits = var-new (0 :: U32) in
        let get-srv = (\sw sfd _ _ _ _ ->
          let n = wrapping-add-u32 (var-read v-get-hits) 1 in
          let _w = var-write v-get-hits n in
          if lt-u32 n 3 then
            let _s = sim-tcp-send sw sfd (string-to-bytes "HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: keep-alive\r\n\r\n") in
            ()
          else
            let _s = sim-tcp-send sw sfd (string-to-bytes "HTTP/1.1 200 OK\r\nContent-Length: 9\r\nConnection: keep-alive\r\n\r\nrecovered") in
            ()) in
        let r4b = http-client-sim-exchange w hc (client-request-get "https://api-get.example/data") get-srv in
        let ok-get-retry = eq-u8 r4b.cresp-err client-err-ok
                             && eq-u16 r4b.cresp-status 200
                             && eq-u8 r4b.cresp-retries 2
                             && eq-u32 (var-read v-get-hits) 3
                             && str-eq (bytes-to-str r4b.cresp-body) "recovered" in

        -- 5. Smuggling TE+CL response rejected & closes socket WITHOUT pool poisoning!
        let smug-srv = (\sw sfd _ _ _ _ ->
          let _s = sim-tcp-send sw sfd (string-to-bytes "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nContent-Length: 5\r\nConnection: keep-alive\r\n\r\n5\r\nhello\r\n0\r\n\r\n") in
          ()) in
        let r5 = http-client-sim-exchange w hc (client-request-get "https://smug.example/evil") smug-srv in
        let smug-ip = ssrf-ipv4-from-octets 203 0 113 115 in -- 's' = 115
        let smug-bid = http-client-origin-find-or-register hc smug-ip 443 1 client-proto-h1 in
        let smug-idle = pool-backend-idle-conns (http-client-pool hc) smug-bid in
        let st-mid = http-client-stats hc in
        let ok-smug = eq-u8 r5.cresp-err client-err-smuggling
                        && eq-u32 smug-idle 0
                        && gt-u64 st-mid.cs-smuggling-rejected 0 in

        -- 6. Circuit breaker trips after 4 consecutive upstream failures (with retries disabled)
        let cb-cfg = http-client-config-with-retry (retry-policy-none ()) (http-client-config-default ()) in
        let ok-cb = (
          case http-client-new cb-cfg of
            Err _ -> False
            Ok hc-cb ->
              let v-cb-hits = var-new (0 :: U32) in
              let fail-srv = (\sw sfd _ _ _ _ ->
                let _w = var-write v-cb-hits (wrapping-add-u32 (var-read v-cb-hits) 1) in
                let _s = sim-tcp-send sw sfd (string-to-bytes "HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\n\r\n") in
                ()) in
              let cb-req = client-request-get "https://flaky.example/op" in
              let _f1 = http-client-sim-exchange w hc-cb cb-req fail-srv in
              let _f2 = http-client-sim-exchange w hc-cb cb-req fail-srv in
              let _f3 = http-client-sim-exchange w hc-cb cb-req fail-srv in
              let _f4 = http-client-sim-exchange w hc-cb cb-req fail-srv in
              -- 5th call MUST fast-fail with client-err-circuit-open without hitting fail-srv!
              let r5-cb = http-client-sim-exchange w hc-cb cb-req fail-srv in
              let cb-ip = ssrf-ipv4-from-octets 203 0 113 102 in -- 'f' = 102
              let cb-bid = http-client-origin-find-or-register hc-cb cb-ip 443 1 client-proto-h1 in
              let cb-state = pool-backend-circuit-state (http-client-pool hc-cb) cb-bid (sim-world-now-ns w) in
              let _fcb = http-client-destroy hc-cb in
              eq-u8 r5-cb.cresp-err client-err-circuit-open
                && eq-u32 (var-read v-cb-hits) 4
                && eq-u8 cb-state cb-state-open) in

        let st = http-client-stats hc in
        let _fhc = http-client-destroy hc in
        if not ok-redir then 20
        else if not ok-downgrade then 21
        else if not ok-ssrf then 22
        else if not ok-post-no-retry then 23
        else if not ok-get-retry then 24
        else if not ok-smug then 25
        else if not ok-cb then 26
        else if lt-u64 st.cs-redirects-followed 2 then 27
        else if lt-u64 st.cs-retries-performed 2 then 28
        else if lt-u64 st.cs-ssrf-blocked 2 then 29
        else 0
"#;
    build_and_run_leak_checked("security-and-chaos-sim", src, 0);
}
