//! Integration, #[no-alloc] Tier-1 dispatch audit, showcase example build & run,
//! live single-port multi-protocol loopback (HTTP/1.1 + Alt-Svc + Date +
//! WebSocket 101 + Static sendfile 200/304/206 + HTTP/2 H2C + gRPC + UDP
//! QUIC/HTTP/3 + RFC 9297 H3 Datagram + Tier-2 Net.Http.Compat), deterministic
//! Engine.Sim tick, and 25,000-cycle zero-allocation / zero-atomic-RC /
//! leak-checked tests for `Net.Http.Server` and `Net.Http.Compat`.
//!
//! Routed through `common::drive_with_profile_opts` / `common::check_interfaces`
//! so the exact same suite runs against both the Rust seed and Stage 3.

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::{DriverOptions, Mode, Package};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

const STDLIB_PKG: &str = include_str!("../prelude/.cinchpkg");

fn fresh_dir(tag: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "cinch-net-http-unified-{tag}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn build_and_run_leak_checked(tag: &str, src: &str, expected_code: i32) -> (String, String) {
    let dir = fresh_dir(tag);
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    let exe = dir.join(format!("unified-{tag}"));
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
// 1. Manifest registration, #[no-alloc] Tier-1 server dispatch verification,
//    and `examples/http-world-record/Main.cinch` build + run verification
// =========================================================================

#[test]
fn net_http_unified_manifest_no_alloc_audit_and_world_record_example() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/.cinchpkg");
    for (name, rel_path) in [
        ("Net.Http.Server", "Net/Http/Server.cinch"),
        ("Net.Http.Compat", "Net/Http/Compat.cinch"),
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

    let pos_router = pkg.order.iter().position(|n| n == "Net.Http.Router").unwrap();
    let pos_v1 = pkg.order.iter().position(|n| n == "Net.Http.V1.Conn").unwrap();
    let pos_v2 = pkg.order.iter().position(|n| n == "Net.Http.V2.Conn").unwrap();
    let pos_v3 = pkg.order.iter().position(|n| n == "Net.Http.V3.Conn").unwrap();
    let pos_static = pkg.order.iter().position(|n| n == "Net.Http.Static").unwrap();
    let pos_ws = pkg.order.iter().position(|n| n == "Net.Http.WebSocket.Hub").unwrap();
    let pos_grpc = pkg.order.iter().position(|n| n == "Net.Http.Grpc").unwrap();
    let pos_server = pkg.order.iter().position(|n| n == "Net.Http.Server").unwrap();
    let pos_compat = pkg.order.iter().position(|n| n == "Net.Http.Compat").unwrap();
    assert!(pos_router < pos_server);
    assert!(pos_v1 < pos_server);
    assert!(pos_v2 < pos_server);
    assert!(pos_v3 < pos_server);
    assert!(pos_static < pos_server);
    assert!(pos_ws < pos_server);
    assert!(pos_grpc < pos_server);
    assert!(pos_server < pos_compat);

    // Compile-time #[no-alloc] audit across unified Tier-1 server dispatch APIs
    let dir = fresh_dir("no-alloc-audit");
    std::fs::write(
        dir.join("Main.cinch"),
        r#"
module Main where
  import Data.Bool
  import Data.Machine
  import Engine.Types
  import Net.Http.Router
  import Net.Http.Server
  import Net.Http.Types
  import Net.Http.V2.Conn
  import Net.Http.V3.Conn

  #[no-alloc]
  audit-unified-tier1-hot :: HttpServer -> H2Conn -> H3Conn -> I64 -> I64 -> I64 -> I64 -> I64 ->{MVar} U32
  audit-unified-tier1-hot srv h2 h3 conn-addr rx hdrs rv tx =
    let d1 = http-server-detect-tcp-proto rx 24 in
    let d2 = http-server-detect-alpn rx 2 in
    let d3 = http-server-detect-h2-stream-proto hdrs rx 4 in
    let _rc = http-server-refresh-clock srv 1795800000 in
    let w1 = http-server-dispatch-h1-dma srv conn-addr rx 0 64 hdrs rv tx 0 4096 in
    let fr2 = http-server-dispatch-h2-dma srv h2 rx 0 64 tx 0 4096 in
    let w3 = http-server-dispatch-h3-dma srv h3 0 rx 32 1 tx 0 4096 in
    let st = http-server-stats srv in
    wrapping-add-u32 (u8-to-u32 d1)
      (wrapping-add-u32 (u8-to-u32 d2)
        (wrapping-add-u32 (u8-to-u32 d3)
          (wrapping-add-u32 w1
            (wrapping-add-u32 fr2.fr-tx-pos
              (wrapping-add-u32 w3 (wrapping-u64-to-u32 st.stats-h1-requests))))))

  main :: Int
  main = 0
"#,
    )
    .expect("write Main.cinch");

    let ifaces = common::check_interfaces(&dir, "Main.cinch")
        .expect("Net.Http.Server #[no-alloc] Tier-1 audit must check cleanly");
    let main_iface = ifaces
        .iter()
        .find(|i| i.module == "Main")
        .expect("Main interface present");
    let entry = main_iface
        .assertions
        .iter()
        .find(|a| a.name == "audit-unified-tier1-hot")
        .expect("missing assertion for audit-unified-tier1-hot");
    assert!(
        entry.facts.iter().any(|f| f == "no-alloc"),
        "expected no-alloc fact on audit-unified-tier1-hot, got {:?}",
        entry.facts
    );
    let _ = std::fs::remove_dir_all(&dir);

    // Build and run `examples/http-world-record/Main.cinch` with leak check!
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let example_dir = manifest_dir
        .parent()
        .expect("repo root")
        .join("examples/http-world-record");
    assert!(
        example_dir.join("Main.cinch").is_file(),
        "examples/http-world-record/Main.cinch must exist"
    );

    let out_dir = fresh_dir("world-record-example");
    std::fs::copy(example_dir.join("Main.cinch"), out_dir.join("Main.cinch"))
        .expect("stage http-world-record Main.cinch into temp dir");
    let exe = out_dir.join("http-world-record");
    let opts = DriverOptions::default();
    common::drive_with_profile_opts(
        Mode::Build,
        StageMode::Refresh,
        &out_dir,
        "Main.cinch",
        Some(exe.clone()),
        &TargetProfile::native(),
        &opts,
    )
    .expect("examples/http-world-record/Main.cinch must compile cleanly");

    let run = Command::new(&exe)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "128M")
        .output()
        .expect("run http-world-record showcase");
    let stdout = String::from_utf8_lossy(&run.stdout);
    let stderr = String::from_utf8_lossy(&run.stderr);
    let _ = std::fs::remove_dir_all(&out_dir);

    assert_eq!(
        run.status.code(),
        Some(0),
        "http-world-record exited with {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        run.status.code()
    );
    assert!(
        stdout.contains("ALL PROTOCOLS OK"),
        "expected ALL PROTOCOLS OK in stdout, got:\n{stdout}"
    );
    assert!(
        stderr.contains("cinch-leak: live=0 immortal=0 leaked=0"),
        "expected clean leak check on http-world-record, got stderr:\n{stderr}"
    );
}

// =========================================================================
// 2. Unified Single-Port Multi-Protocol Loopback Integration Test
//    (HTTP/1.1 pipelined + Alt-Svc + Date, WS 101 + masked frame,
//     Static 200/304/206 sendfile, HTTP/2 H2C + gRPC unary with trailers,
//     UDP QUIC + HTTP/3 + RFC 9297 H3 Datagram, Tier-2 Net.Http.Compat,
//     TLS ClientHello/ALPN detection, and Engine.Sim deterministic tick)
// =========================================================================

#[test]
fn net_http_unified_single_port_multi_protocol_loopback_and_compat() {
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
  import Engine.Sim
  import Engine.Sim.Faults
  import Engine.Types
  import Net.Http.Compat
  import Net.Http.Grpc
  import Net.Http.Hpack.Codec
  import Net.Http.Router
  import Net.Http.Server
  import Net.Http.Static
  import Net.Http.Types
  import Net.Http.V1.Conn
  import Net.Http.V1.Parser
  import Net.Http.V2.Conn
  import Net.Http.V2.Frame
  import Net.Http.V2.Stream
  import Net.Http.V3.Conn
  import Net.Http.V3.Frame
  import Net.Http.WebSocket.Frame
  import Net.Quic.Conn
  import Net.Quic.Types
  import Prim.Atomic
  import Prim.Sys.Io.Darwin
  import Text.Http (HttpWireRequest, HttpWireResponse, http-response-text, req-path, resp-with-header)

  foreign import ccall "mkdir" c-mkdir :: I64 -> U16 ->{IO} I32
  foreign import ccall "unlink" c-unlink :: I64 ->{IO} I32
  foreign import ccall "rmdir" c-rmdir :: I64 ->{IO} I32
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

  cstr-bytes :: String -> Bytes
  cstr-bytes s =
    let b = string-to-bytes s in
    let n = bytes-len b in
    let z = bytes-new (n + 1) in
    let _c = if n <= bytes-len z && n <= bytes-len b then bytes-copy-range z b 0 0 n else () in
    let _0 = if n < bytes-len z then bytes-set-u8 z n 0 else () in
    z

  write-temp-file :: String -> String ->{IO, MVar} Bool
  write-temp-file path content =
    let pb = string-to-bytes path in
    case darwin-open-direct pb (wrapping-i64-to-i32 (bit-or-i64 (bit-or-i64 o-rdwr o-creat) o-trunc)) of
      Err _ -> False
      Ok fd ->
        let cb = string-to-bytes content in
        let n = wrapping-i64-to-u32 (bytes-len-i64 cb) in
        let wr = sys-held cb (darwin-pwrite-dma fd (bytes-data cb) n 0) in
        let _cl = darwin-close-fd fd in
        eq-i32 wr (wrapping-u32-to-i32 n)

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

  -- Find substring index in DMA or `4294967295`.
  dma-find-loop :: I64 -> U32 -> U32 -> Bytes -> Nat ->{MVar} U32
  dma-find-loop hay pos limit needle n =
    if gt-u32 pos limit then 4294967295
    else if dma-contains-at hay pos needle 0 n then pos
    else dma-find-loop hay (wrapping-add-u32 pos 1) limit needle n

  dma-find-str :: I64 -> U32 -> String ->{MVar} U32
  dma-find-str hay hlen s =
    let nb = string-to-bytes s in
    let n = bytes-len nb in
    let n32 = wrapping-i64-to-u32 (bytes-len-i64 nb) in
    if eq-u32 n32 0 || lt-u32 hlen n32 then 4294967295
    else dma-find-loop hay 0 (wrapping-sub-u32 hlen n32) nb n

  find-cr-dma :: I64 -> U32 -> U32 ->{MVar} U32
  find-cr-dma base pos end =
    if ge-u32 pos end then end
    else if eq-u8 (raw-load-u8 (wrapping-add-i64 base (u32-to-i64 pos))) 13 then pos
    else find-cr-dma base (wrapping-add-u32 pos 1) end

  dma-to-str :: I64 -> U32 ->{MVar} String
  dma-to-str addr len =
    let n = u32-to-nat len in
    let b = bytes-new n in
    let _ = copy-dma-to-bytes-loop addr b 0 n in
    case string-from-bytes b of
      Some s -> s
      None -> ""

  copy-dma-to-bytes-loop :: I64 -> Bytes -> Nat -> Nat ->{MVar} Unit
  copy-dma-to-bytes-loop src dst i n =
    if i >= n then ()
    else if i < bytes-len dst then
      let _ = bytes-set-u8 dst i (raw-load-u8 (wrapping-add-i64 src (nat-to-i64 i))) in
      copy-dma-to-bytes-loop src dst (i + 1) n
    else ()

  -- Ergonomic Tier-2 Text.Http handler mounted via Net.Http.Compat!
  compat-legacy-handler :: HttpWireRequest -> HttpWireResponse
  compat-legacy-handler req =
    let body = string-concat "compat-ok:" (req-path req) in
    resp-with-header (http-response-text 200 body) "X-Tier" "2"

  tcp-recv-until
    :: HttpServer -> (HttpServer -> I64 -> I64 -> I64 -> U32 -> U32 -> U8 ->{MVar} U32)
    -> Fd -> I64 -> U32 -> U32 -> String -> U32 ->{IO, MVar} U32
  tcp-recv-until srv compat-fn cfd dst cur cap needle tries =
    if (gt-u32 cur 0 && dma-contains-str dst cur needle) || eq-u32 tries 0 then cur
    else
      let _tk = http-server-worker-tick-with-compat srv 0 0 compat-fn in
      let nr = darwin-recv-dma cfd (wrapping-add-i64 dst (u32-to-i64 cur)) (saturating-sub-u32 cap cur) in
      if gt-i32 nr 0 then
        tcp-recv-until srv compat-fn cfd dst (wrapping-add-u32 cur (wrapping-i32-to-u32 nr)) cap needle tries
      else if eq-i32 nr 0 then cur
      else
        let _sl = c-usleep 500 in
        tcp-recv-until srv compat-fn cfd dst cur cap needle (wrapping-sub-u32 tries 1)

  tcp-send-all
    :: HttpServer -> (HttpServer -> I64 -> I64 -> I64 -> U32 -> U32 -> U8 ->{MVar} U32)
    -> Fd -> I64 -> U32 -> U32 -> U32 ->{IO, MVar} Bool
  tcp-send-all srv compat-fn cfd src off len tries =
    if ge-u32 off len then True
    else if eq-u32 tries 0 then False
    else
      let _tk = http-server-worker-tick-with-compat srv 0 0 compat-fn in
      let nw = darwin-send-dma cfd (wrapping-add-i64 src (u32-to-i64 off)) (wrapping-sub-u32 len off) in
      if gt-i32 nw 0 then
        tcp-send-all srv compat-fn cfd src (wrapping-add-u32 off (wrapping-i32-to-u32 nw)) len tries
      else
        let _sl = c-usleep 500 in
        tcp-send-all srv compat-fn cfd src off len (wrapping-sub-u32 tries 1)

  -- Client-side H2 frame parser loop checking both stream 1 (/plaintext) and stream 3 (gRPC trailers=0).
  scan-client-h2-loop
    :: H2Conn -> I64 -> U32 -> U32 -> I64 -> U32 -> Bool -> Bool -> Bool ->{MVar} Bool
  scan-client-h2-loop cli-h2 rx off len tx-tmp tx-pos got-h2-plain got-grpc-msg got-grpc-ok =
    if ge-u32 off len then got-h2-plain && got-grpc-msg && got-grpc-ok
    else
      let cf = grpc-client-feed cli-h2 rx off len tx-tmp tx-pos 1024 in
      if eq-u32 cf.gcfr-kind grpc-cf-need-more || eq-u32 cf.gcfr-consumed 0 then
        got-h2-plain && got-grpc-msg && got-grpc-ok
      else
        let next-off = wrapping-add-u32 off cf.gcfr-consumed in
        let plain2 = (
          if eq-u32 cf.gcfr-kind grpc-cf-data && eq-u32 cf.gcfr-stream-id 1 then
            dma-contains-str (wrapping-add-i64 rx (u32-to-i64 cf.gcfr-data-off)) cf.gcfr-data-len "Hello, World!"
          else got-h2-plain) in
        let gmsg2 = (
          if eq-u32 cf.gcfr-kind grpc-cf-data && eq-u32 cf.gcfr-stream-id 3 then
            let dec = grpc-frame-decode-raw rx cf.gcfr-data-off (wrapping-add-u32 cf.gcfr-data-off cf.gcfr-data-len) grpc-default-max-message-size in
            eq-u8 dec.gfd-state grpc-decode-ok && dma-contains-str dec.gfd-msg-addr dec.gfd-msg-len "grpc-echo-payload"
          else got-grpc-msg) in
        let gok2 = (
          if eq-u32 cf.gcfr-kind grpc-cf-trailers && eq-u32 cf.gcfr-stream-id 3 then
            let rm = grpc-parse-response-headers (h2-conn-decoded-hdrs-addr cli-h2) (h2-conn-decoded-text-addr cli-h2) (u16-to-u32 cf.gcfr-hdr-count) in
            ne-u8 rm.gres-has-grpc-status 0 && eq-u8 rm.gres-grpc-status grpc-code-ok
          else got-grpc-ok) in
        scan-client-h2-loop cli-h2 rx next-off len tx-tmp cf.gcfr-tx-pos plain2 gmsg2 gok2

  -- Encode a minimal H2 GET request on odd stream `sid` (`:method: GET`, `:scheme: http`, `:path`).
  send-h2-get :: H2Conn -> U32 -> String -> I64 -> U32 -> U32 ->{MVar} U32
  send-h2-get cli-h2 sid path tx pos cap =
    let st = h2-conn-streams cli-h2 in
    let _slot = h2-stream-open st sid (u32-to-i64 h2-default-initial-window-size) (u32-to-i64 h2-default-initial-window-size) in
    let hstart = wrapping-add-u32 pos h2-frame-header-len in
    let r1 = hpack-encode-indexed tx hstart cap 2 in -- `:method: GET`
    let r2 = hpack-encode-indexed tx r1.hw-next-pos cap 6 in -- `:scheme: http`
    let pb = string-to-bytes path in
    let plen = wrapping-i64-to-u32 (bytes-len-i64 pb) in
    let r3 = hpack-encode-int-raw tx r2.hw-next-pos cap 4 0 4 in -- literal without indexing, name idx 4 (`:path`)
    let r4 = hpack-encode-int-raw tx r3.hw-next-pos cap 7 0 (u32-to-u64 plen) in
    let _cp = copy-bytes-loop pb 0 (wrapping-add-i64 tx (u32-to-i64 r4.hw-next-pos)) (bytes-len pb) in
    let hend = wrapping-add-u32 r4.hw-next-pos plen in
    let hlen = wrapping-sub-u32 hend hstart in
    let _fh = h2-frame-write-headroom-raw (wrapping-add-i64 tx (u32-to-i64 hstart)) h2-frame-headers (bit-or-u8 h2-flag-end-headers h2-flag-end-stream) sid hlen in
    hend

  pump-h3-udp-loop :: HttpServer -> Fd -> QuicConn -> H3Conn -> I64 -> I64 -> I64 -> U64 -> U32 ->{IO, MVar} U64
  pump-h3-udp-loop srv cli-ufd cli-q cli-h3 pkt-buf srv-sa src-sa now-ns rounds =
    if eq-u32 rounds 0 then now-ns
    else
      let _cs = if quic-conn-needs-crypto-step cli-q then let _ = quic-conn-step-crypto cli-q now-ns in () else () in
      let _ci = if quic-conn-is-established cli-q then let _ = h3-conn-init-quic-streams cli-h3 cli-q in () else () in
      let tx = quic-conn-poll-tx cli-q pkt-buf 2048 now-ns in
      let _sd = if ne-u8 tx.tx-ok 0 then let _ = darwin-udp-sendto-dma cli-ufd pkt-buf tx.tx-len srv-sa in () else () in
      let _tk = http-server-worker-tick srv 0 0 in
      let nr = darwin-udp-recvfrom-dma cli-ufd pkt-buf 2048 src-sa 0 in
      let t1 = wrapping-add-u64 now-ns 2000000 in
      let _rx = if gt-i32 nr 0 then let _ = quic-conn-on-datagram cli-q pkt-buf (wrapping-i32-to-u32 nr) 1 t1 in () else () in
      let _cs2 = if quic-conn-needs-crypto-step cli-q then let _ = quic-conn-step-crypto cli-q t1 in () else () in
      let _pl = if quic-conn-is-established cli-q then let _ = h3-conn-poll-quic cli-h3 cli-q in () else () in
      let _sl = c-usleep 500 in
      pump-h3-udp-loop srv cli-ufd cli-q cli-h3 pkt-buf srv-sa src-sa (wrapping-add-u64 t1 1000000) (wrapping-sub-u32 rounds 1)

  build-router :: Unit ->{IO, MVar} Result String RouterFrozen
  build-router _ =
    let b0 = router-builder-new () in
    case router-add b0 route-method-get "/plaintext" 1 of
      Err e -> Err e
      Ok b1 -> case router-add b1 route-method-get "/json" 2 of
        Err e -> Err e
        Ok b2 -> case router-add b2 route-method-get "/users/:id" 3 of
          Err e -> Err e
          Ok b3 -> case router-add b3 route-method-get "/static/*path" 4 of
            Err e -> Err e
            Ok b4 -> case router-add b4 route-method-get "/ws" 5 of
              Err e -> Err e
              Ok b5 -> case router-add b5 route-method-post "/echo.EchoService/Unary" 6 of
                Err e -> Err e
                Ok b6 -> case router-add b6 route-method-get "/compat/hello" 7 of
                  Err e -> Err e
                  Ok b7 -> router-freeze b7

  test-sim-determinism :: forall r. RouterFrozen ->{IO, IO r, Mut r, MVar} Bool
  test-sim-determinism router =
    let cfg = http-server-config-with-port 8443 (http-server-config-default ()) in
    case http-server-new-embedded cfg router of
      Err _ -> False
      Ok sim-srv ->
        let _r1 = http-server-bind-inline-route sim-srv 1 200 "text/plain" "Hello, World!" in
        let w = sim-world-new 42 faults-clean in
        let (cli-fd, srv-fd) = sim-tcp-pair w 1 2 in
        let _s = sim-tcp-send w cli-fd (string-to-bytes "GET /plaintext HTTP/1.1\r\nHost: sim\r\n\r\n") in
        let _adv = sim-world-run-until-idle w in
        let _tk = http-server-sim-tick w sim-srv srv-fd (fd-invalid ()) in
        let _adv2 = sim-world-run-until-idle w in
        let ok = (case sim-tcp-recv w cli-fd 4096 of
          Err _ -> False
          Ok resp-b ->
            let resp-s = (case string-from-bytes resp-b of Some s -> s; None -> "") in
            let len-ok = bytes-len resp-b > 80 in
            let st = http-server-stats sim-srv in
            len-ok && eq-u64 st.stats-h1-requests 1 && eq-u64 st.stats-ticks 1 && (resp-s /= "")) in
        let _fd = http-server-destroy sim-srv in
        ok

  main :: forall r. Unit ->{IO, IO r, Mut r, MVar} Int
  main _ =
    let static-dir = "/tmp/cinch-unified-test-static" in
    let static-file = "/tmp/cinch-unified-test-static/hello.txt" in
    let dir-c = cstr-bytes static-dir in
    let _mk = sys-held dir-c (c-mkdir (bytes-data dir-c) 493) in
    let _wf = write-temp-file static-file "0123456789ABCDEF-cinch-static!" in
    case build-router () of
      Err _ -> 10
      Ok router ->
        let cfg = http-server-config-with-alt-svc 1 86400 (http-server-config-default ()) in
        case http-server-new cfg router of
          Err _ ->
            let _fr = router-destroy router in
            11
          Ok srv ->
            let _r1 = http-server-bind-inline-route srv 1 200 "text/plain" "Hello, World!" in
            let _r2 = http-server-bind-inline-route srv 2 200 "application/json" "{\"message\":\"Hello, World!\"}" in
            let _r3 = http-server-bind-param-route srv 3 200 "text/plain" "user:" "" in
            let _r4 = http-server-bind-static-route srv 4 in
            let _r5 = http-server-bind-ws-route srv 5 0 in
            let _r6 = http-server-bind-grpc-route srv 6 in
            let _r7 = http-server-bind-compat-route srv 7 in
            let compat-fn = compat-adapt-handler compat-legacy-handler in
            case static-cache-new (string-to-bytes static-dir) (string-to-bytes "index.html") 16 5000000000 of
              None ->
                let _fs = http-server-destroy srv in
                let _fr = router-destroy router in
                12
              Some scache ->
                let _as = http-server-attach-static srv scache "/static" in
                let port = http-server-port srv in
                let buf-u = engine-dma-alloc 32768 4096 in
                let tx-buf = wrapping-u64-to-i64 buf-u in
                let rx-buf = wrapping-add-i64 tx-buf 16384 in

                -- 0. Protocol auto-detection checks (TLS 0x16 0x03, ALPN h2/http1.1, H2C, H1)
                let _t0 = raw-store-u8 tx-buf 0x16 in
                let _t1 = raw-store-u8 (wrapping-add-i64 tx-buf 1) 0x03 in
                let det-tls = eq-u8 (http-server-detect-tcp-proto tx-buf 2) proto-detect-tls in
                let _a0 = copy-str-dma "h2" tx-buf in
                let alpn-h2 = eq-u8 (http-server-detect-alpn tx-buf 2) proto-mode-h2 in
                let _a1 = copy-str-dma "http/1.1" tx-buf in
                let alpn-h1 = eq-u8 (http-server-detect-alpn tx-buf 8) proto-mode-h1 in
                let ok-detect = det-tls && alpn-h2 && alpn-h1 in

                -- 1. Live HTTP/1.1 pipelined keep-alive: /plaintext + /json + /users/42
                let ok-h1 = (case darwin-tcp-connect-nonblock ipv4-loopback port of
                  Err _ -> False
                  Ok cfd ->
                    let reqs = "GET /plaintext HTTP/1.1\r\nHost: localhost\r\n\r\nGET /json HTTP/1.1\r\nHost: localhost\r\n\r\nGET /users/42 HTTP/1.1\r\nHost: localhost\r\n\r\n" in
                    let nreq = copy-str-dma reqs tx-buf in
                    let _sd = tcp-send-all srv compat-fn cfd tx-buf 0 nreq 40 in
                    let got = tcp-recv-until srv compat-fn cfd rx-buf 0 16384 "user:42" 80 in
                    let _cl = darwin-close-fd cfd in
                    dma-contains-str rx-buf got "Hello, World!"
                      && dma-contains-str rx-buf got "{\"message\":\"Hello, World!\"}"
                      && dma-contains-str rx-buf got "user:42"
                      && dma-contains-str rx-buf got "Alt-Svc: h3="
                      && dma-contains-str rx-buf got "Date: ") in

                -- 2. Live HTTP/1.1 -> WebSocket 101 Switching Protocols + masked frame round-trip
                let ok-ws = (case darwin-tcp-connect-nonblock ipv4-loopback port of
                  Err _ -> False
                  Ok cfd ->
                    let upg = "GET /ws HTTP/1.1\r\nHost: localhost\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n" in
                    let nupg = copy-str-dma upg tx-buf in
                    let _sd = tcp-send-all srv compat-fn cfd tx-buf 0 nupg 40 in
                    let got1 = tcp-recv-until srv compat-fn cfd rx-buf 0 16384 "\r\n\r\n" 80 in
                    let upg-ok = (dma-contains-str rx-buf got1 "HTTP/1.1 101 Switching Protocols"
                      && dma-contains-str rx-buf got1 "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=") in
                    let msg-buf = wrapping-add-i64 tx-buf 4096 in
                    let mlen = copy-str-dma "hello-ws-masked" msg-buf in
                    let flen = ws-frame-encode-masked-raw tx-buf 256 True ws-op-text 0xDEADBEEF msg-buf mlen in
                    let _sd2 = tcp-send-all srv compat-fn cfd tx-buf 0 flen 40 in
                    let got2 = tcp-recv-until srv compat-fn cfd rx-buf 0 16384 "hello-ws-masked" 80 in
                    let _cl = darwin-close-fd cfd in
                    upg-ok && dma-contains-str rx-buf got2 "hello-ws-masked") in

                -- 3. Live Static File GET /static/hello.txt (200 sendfile, 304 If-None-Match, 206 Range)
                let ok-static = (case darwin-tcp-connect-nonblock ipv4-loopback port of
                  Err _ -> False
                  Ok cfd ->
                    let req200 = "GET /static/hello.txt HTTP/1.1\r\nHost: localhost\r\n\r\n" in
                    let n200 = copy-str-dma req200 tx-buf in
                    let _sd1 = tcp-send-all srv compat-fn cfd tx-buf 0 n200 40 in
                    let got200 = tcp-recv-until srv compat-fn cfd rx-buf 0 16384 "0123456789ABCDEF-cinch-static!" 80 in
                    let ok-s200 = (dma-contains-str rx-buf got200 "HTTP/1.1 200 OK"
                      && dma-contains-str rx-buf got200 "0123456789ABCDEF-cinch-static!") in
                    -- Extract ETag value for 304 If-None-Match
                    let et-pos = dma-find-str rx-buf got200 "ETag: " in
                    let etag-str = (
                      if ne-u32 et-pos 4294967295 then
                        let vstart = wrapping-add-u32 et-pos 6 in
                        let vend = find-cr-dma rx-buf vstart got200 in
                        dma-to-str (wrapping-add-i64 rx-buf (u32-to-i64 vstart)) (saturating-sub-u32 vend vstart)
                      else "\"missing\"") in
                    let req304 = string-concat-all ["GET /static/hello.txt HTTP/1.1\r\nHost: localhost\r\nIf-None-Match: ", etag-str, "\r\n\r\n"] in
                    let n304 = copy-str-dma req304 tx-buf in
                    let _sd2 = tcp-send-all srv compat-fn cfd tx-buf 0 n304 40 in
                    let got304 = tcp-recv-until srv compat-fn cfd rx-buf 0 16384 "\r\n\r\n" 80 in
                    let ok-s304 = dma-contains-str rx-buf got304 "HTTP/1.1 304 Not Modified" in
                    let req206 = "GET /static/hello.txt HTTP/1.1\r\nHost: localhost\r\nRange: bytes=10-15\r\nConnection: close\r\n\r\n" in
                    let n206 = copy-str-dma req206 tx-buf in
                    let _sd3 = tcp-send-all srv compat-fn cfd tx-buf 0 n206 40 in
                    let got206 = tcp-recv-until srv compat-fn cfd rx-buf 0 16384 "ABCDEF" 80 in
                    let _cl = darwin-close-fd cfd in
                    let ok-s206 = (dma-contains-str rx-buf got206 "HTTP/1.1 206 Partial Content"
                      && dma-contains-str rx-buf got206 "Content-Range: bytes 10-15/30"
                      && dma-contains-str rx-buf got206 "ABCDEF") in
                    ok-s200 && ok-s304 && ok-s206) in

                -- 4. Live HTTP/2 (PRI * HTTP/2.0) multiplexed GET /plaintext (stream 1) + gRPC /echo.EchoService/Unary (stream 3, grpc-status: 0)
                let ok-h2-grpc = (case darwin-tcp-connect-nonblock ipv4-loopback port of
                  Err _ -> False
                  Ok cfd ->
                    let cli-h2 = h2-conn-new h2-role-client 16 in
                    let p0 = h2-preface-write-dma tx-buf 0 4096 in
                    let p1 = h2-conn-write-initial-settings cli-h2 tx-buf p0 4096 in
                    let p2 = send-h2-get cli-h2 1 "/plaintext" tx-buf p1 4096 in
                    let gpath = wrapping-add-i64 tx-buf 8192 in
                    let gplen = copy-str-dma "/echo.EchoService/Unary" gpath in
                    let gauth = wrapping-add-i64 tx-buf 8320 in
                    let galen = copy-str-dma "localhost" gauth in
                    let gpay = wrapping-add-i64 tx-buf 8448 in
                    let gpaylen = copy-str-dma "grpc-echo-payload" gpay in
                    let w1 = grpc-send-request-headers cli-h2 3 gpath gplen gauth galen 0 tx-buf p2 4096 in
                    let w2 = grpc-send-message cli-h2 3 0 gpay gpaylen 1 tx-buf w1.wr-tx-pos 4096 in
                    let _sd = tcp-send-all srv compat-fn cfd tx-buf 0 w2.wr-tx-pos 40 in
                    let got = tcp-recv-until srv compat-fn cfd rx-buf 0 16384 "grpc-status" 100 in
                    let _cl = darwin-close-fd cfd in
                    let tx-tmp = wrapping-add-i64 tx-buf 10240 in
                    let parsed-ok = scan-client-h2-loop cli-h2 rx-buf 0 got tx-tmp 0 False False False in
                    let _fh2 = h2-conn-destroy cli-h2 in
                    parsed-ok) in

                -- 5. Live UDP QUIC + HTTP/3 on the exact same port: GET /plaintext + RFC 9297 H3 Datagram
                let ok-h3 = (case darwin-udp-bind-reuseport 0 of
                  Err _ -> False
                  Ok (cli-ufd, _) ->
                    let scid = quic-cid-encode-core (core-id 0) 101 0 8 in
                    let dcid = quic-cid-encode-core (core-id 0) 202 0 8 in
                    let t0 = darwin-clock-monotonic-ns () in
                    let cli-q = quic-conn-new-client scid dcid 1 1280 t0 54321 in
                    case h3-conn-new h3-role-client of
                      None ->
                        let _fq = quic-conn-destroy cli-q in
                        let _cu = darwin-close-fd cli-ufd in
                        False
                      Some cli-h3 ->
                        let srv-sa = wrapping-add-i64 tx-buf 12288 in
                        let src-sa = wrapping-add-i64 tx-buf 12320 in
                        let _ws = darwin-sockaddr-write-dma srv-sa ipv4-loopback port in
                        let t1 = pump-h3-udp-loop srv cli-ufd cli-q cli-h3 tx-buf srv-sa src-sa t0 30 in
                        let h3-path = wrapping-add-i64 rx-buf 8192 in
                        let h3-plen = copy-str-dma "/plaintext" h3-path in
                        let h3-auth = wrapping-add-i64 rx-buf 8320 in
                        let h3-alen = copy-str-dma "localhost" h3-auth in
                        let sid = h3-conn-send-request-quic cli-h3 cli-q method-code-get h3-path h3-plen h3-auth h3-alen 0 0 in
                        let dg-pay = wrapping-add-i64 rx-buf 8448 in
                        let dg-len = copy-str-dma "rfc9297-dgram" dg-pay in
                        let _sdg = h3-conn-send-datagram cli-h3 cli-q sid dg-pay dg-len in
                        let _t2 = pump-h3-udp-loop srv cli-ufd cli-q cli-h3 tx-buf srv-sa src-sa t1 25 in
                        let dg-out = wrapping-add-i64 rx-buf 8704 in
                        let dg-rx = h3-conn-recv-datagram cli-h3 cli-q dg-out 64 in
                        let h3-st = h3-conn-req-status cli-h3 sid in
                        let h3-body-ok = dma-contains-str (h3-conn-last-data-addr cli-h3) (h3-conn-last-data-len cli-h3) "Hello, World!" in
                        let dg-ok = ne-u8 dg-rx.h3dg-ok 0 && dma-contains-str dg-out dg-rx.h3dg-payload-len "rfc9297-dgram" in
                        let _fh3 = h3-conn-destroy cli-h3 in
                        let _fq = quic-conn-destroy cli-q in
                        let _cu = darwin-close-fd cli-ufd in
                        eq-u16 h3-st 200 && h3-body-ok && dg-ok) in

                -- 6. Tier-2 Net.Http.Compat route round-trip over live loopback + direct compat-serve-h1-dma
                let ok-compat = (case darwin-tcp-connect-nonblock ipv4-loopback port of
                  Err _ -> False
                  Ok cfd ->
                    let req = "GET /compat/hello HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n" in
                    let nreq = copy-str-dma req tx-buf in
                    let _sd = tcp-send-all srv compat-fn cfd tx-buf 0 nreq 40 in
                    let got = tcp-recv-until srv compat-fn cfd rx-buf 0 16384 "compat-ok:/compat/hello" 80 in
                    let _cl = darwin-close-fd cfd in
                    let live-ok = (dma-contains-str rx-buf got "HTTP/1.1 200 OK"
                      && dma-contains-str rx-buf got "X-Tier: 2"
                      && dma-contains-str rx-buf got "compat-ok:/compat/hello") in
                    -- Also verify direct compat-request-from-dma + compat-write-response-dma with custom header
                    let hdrs-tmp = wrapping-add-i64 tx-buf 8192 in
                    let rv = h1-parse-request-dma tx-buf 0 nreq 0 hdrs-tmp in
                    let w2 = compat-serve-h1-dma compat-legacy-handler rv tx-buf 0 0 (http-server-clock srv) True port 86400 rx-buf 0 4096 in
                    let direct-ok = (gt-u32 w2 0
                      && dma-contains-str rx-buf w2 "X-Tier: 2"
                      && dma-contains-str rx-buf w2 "compat-ok:/compat/hello") in
                    live-ok && direct-ok) in

                -- 7. Deterministic Engine.Sim tick check
                let ok-sim = test-sim-determinism router in

                let st = http-server-stats srv in
                let _fb = engine-dma-free buf-u 32768 in
                let _fsc = static-cache-destroy scache in
                let _fsrv = http-server-destroy srv in
                let _frot = router-destroy router in
                let fc = cstr-bytes static-file in
                let _u1 = sys-held fc (c-unlink (bytes-data fc)) in
                let _u2 = sys-held dir-c (c-rmdir (bytes-data dir-c)) in
                if not ok-detect then 20
                else if not ok-h1 then 21
                else if not ok-ws then 22
                else if not ok-static then 23
                else if not ok-h2-grpc then 24
                else if not ok-h3 then 25
                else if not ok-compat then 26
                else if not ok-sim then 27
                else if eq-u64 st.stats-h1-requests 0 then 28
                else if eq-u64 st.stats-h2-requests 0 then 29
                else if eq-u64 st.stats-h3-requests 0 then 30
                else if eq-u64 st.stats-h3-datagrams 0 then 31
                else if eq-u64 st.stats-ws-upgrades 0 then 32
                else if eq-u64 st.stats-grpc-calls 0 then 33
                else if eq-u64 st.stats-static-hits 0 then 34
                else 0
"#;
    build_and_run_leak_checked("single-port-loopback", src, 0);
}

// =========================================================================
// 3. Steady-State 25,000 Unified Tier-1 Dispatch Cycles (H1 + H2 + H3)
//    Asserting allocs == 0, atomic_rc == 0, and CINCH_LEAK_CHECK=1 (leaked=0)
// =========================================================================

#[test]
fn net_http_unified_25000_tier1_dispatch_cycles_zero_alloc_zero_atomic_rc() {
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
  import Engine.Types
  import Net.Http.Hpack.Codec
  import Net.Http.Router
  import Net.Http.Server
  import Net.Http.Types
  import Net.Http.V1.Conn
  import Net.Http.V2.Conn
  import Net.Http.V2.Frame
  import Net.Http.V2.Stream
  import Net.Http.V3.Conn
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

  -- Build a single H2 GET /plaintext HEADERS frame with stream-id `sid` directly in DMA (`#[no-alloc]`).
  #[no-alloc]
  write-h2-get-frame :: I64 -> U32 -> I64 -> U32 ->{MVar} U32
  write-h2-get-frame dst sid path-addr path-len =
    let hstart = h2-frame-header-len in
    let r1 = hpack-encode-indexed dst hstart 256 2 in -- :method GET
    let r2 = hpack-encode-indexed dst r1.hw-next-pos 256 6 in -- :scheme http
    let r3 = hpack-encode-int-raw dst r2.hw-next-pos 256 4 0 4 in -- :path literal
    let r4 = hpack-encode-int-raw dst r3.hw-next-pos 256 7 0 (u32-to-u64 path-len) in
    let _cp = copy-dma-raw (wrapping-add-i64 dst (u32-to-i64 r4.hw-next-pos)) path-addr path-len in
    let hend = wrapping-add-u32 r4.hw-next-pos path-len in
    let hlen = wrapping-sub-u32 hend hstart in
    let _fh = h2-frame-write-headroom-raw (wrapping-add-i64 dst (u32-to-i64 hstart)) h2-frame-headers (bit-or-u8 h2-flag-end-headers h2-flag-end-stream) sid hlen in
    hend

  #[no-alloc]
  copy-dma-raw :: I64 -> I64 -> U32 ->{MVar} Unit
  copy-dma-raw dst src rem =
    if eq-u32 rem 0 then ()
    else
      let _ = raw-store-u8 dst (raw-load-u8 src) in
      copy-dma-raw (wrapping-add-i64 dst 1) (wrapping-add-i64 src 1) (wrapping-sub-u32 rem 1)

  -- Steady-state #[no-alloc] loop executing 25,000 unified Tier-1 dispatch cycles
  -- covering HTTP/1.1 + HTTP/2 + HTTP/3 routing and response serialization!
  #[no-alloc]
  tier1-bench-loop
    :: HttpServer -> H2Conn -> H3Conn
    -> I64 -> I64 -> U32 -> I64 -> I64
    -> I64 -> I64 -> U32
    -> I64 -> U32
    -> I64
    -> U32 -> U32 -> U64 ->{MVar} U64
  tier1-bench-loop srv h2 h3 h1-slot h1-rx h1-rx-len hdrs rv h2-rx path-addr path-len h3-rx h3-rx-len tx i n acc =
    if ge-u32 i n then acc
    else
      -- 1. HTTP/1.1 Tier-1 parse + route + Date + Alt-Svc + serialize
      let _hi = h1-conn-slot-init h1-slot 16 in
      let w1 = http-server-dispatch-h1-dma srv h1-slot h1-rx 0 h1-rx-len hdrs rv tx 0 2048 in
      -- 2. HTTP/2 Tier-1 frame feed + HPACK decode + route + HEADERS+DATA encode
      let sid2 = wrapping-add-u32 (wrapping-shl-u32 i 1) 1 in
      let f2-len = write-h2-get-frame h2-rx sid2 path-addr path-len in
      let fr2 = http-server-dispatch-h2-dma srv h2 h2-rx 0 f2-len tx 0 2048 in
      -- 3. HTTP/3 Tier-1 frame feed + QPACK decode + route + zero-HOL HEADERS+DATA encode
      let sid3 = wrapping-shl-u64 (u32-to-u64 i) 2 in
      let w3 = http-server-dispatch-h3-dma srv h3 sid3 h3-rx h3-rx-len 1 tx 0 2048 in
      let step-sum = wrapping-add-u64 (u32-to-u64 w1) (wrapping-add-u64 (u32-to-u64 fr2.fr-tx-pos) (u32-to-u64 w3)) in
      tier1-bench-loop srv h2 h3 h1-slot h1-rx h1-rx-len hdrs rv h2-rx path-addr path-len h3-rx h3-rx-len tx (wrapping-add-u32 i 1) n (wrapping-add-u64 acc step-sum)

  main :: Unit ->{IO, MVar} Int
  main _ =
    let b0 = router-builder-new () in
    case router-add b0 route-method-get "/plaintext" 1 of
      Err _ -> 10
      Ok b1 -> case router-add b1 route-method-get "/users/:id" 2 of
        Err _ -> 11
        Ok b2 -> case router-freeze b2 of
          Err _ -> 12
          Ok router ->
            let cfg = http-server-config-with-port 8443 (http-server-config-default ()) in
            case http-server-new-embedded cfg router of
              Err _ ->
                let _fr = router-destroy router in
                13
              Ok srv ->
                let _r1 = http-server-bind-inline-route srv 1 200 "text/plain" "Hello, World!" in
                let _r2 = http-server-bind-param-route srv 2 200 "text/plain" "user:" "" in
                let _rc = http-server-refresh-clock srv 1795800000 in
                let h2 = h2-conn-new h2-role-server 16 in
                case h3-conn-new h3-role-server of
                  None ->
                    let _fh2 = h2-conn-destroy h2 in
                    let _fs = http-server-destroy srv in
                    let _fr = router-destroy router in
                    14
                  Some h3 ->
                    let slab = engine-dma-alloc 32768 4096 in
                    let base = wrapping-u64-to-i64 slab in
                    let h1-slot = base in
                    let hdrs = wrapping-add-i64 base 256 in
                    let rv = wrapping-add-i64 base 2048 in
                    let h1-rx = wrapping-add-i64 base 4096 in
                    let h2-rx = wrapping-add-i64 base 8192 in
                    let h3-rx = wrapping-add-i64 base 12288 in
                    let path-buf = wrapping-add-i64 base 16384 in
                    let auth-buf = wrapping-add-i64 base 16640 in
                    let qtmp = wrapping-add-i64 base 17408 in
                    let tx = wrapping-add-i64 base 20480 in
                    -- Pre-populate H1 request, H2 preface + open state, and H3 request frame
                    let h1-len = copy-str-dma "GET /users/42 HTTP/1.1\r\nHost: bench\r\n\r\n" h1-rx in
                    let plen = copy-str-dma "/plaintext" path-buf in
                    let alen = copy-str-dma "bench" auth-buf in
                    -- Advance server H2Conn past 24-byte preface into Open state
                    let pref-len = h2-preface-write-dma h2-rx 0 256 in
                    let _pf = h2-conn-feed h2 h2-rx 0 pref-len tx 0 2048 in
                    -- Raise H2 connection send window to sustain 25,000 responses without stalling
                    let wu-len = h2-write-window-update-dma h2-rx 0 256 0 1000000000 in
                    let _wu = h2-conn-feed h2 h2-rx 0 wu-len tx 0 2048 in
                    -- Pre-encode zero-HOL H3 request frame
                    let h3-len = h3-encode-request-raw h3-rx 0 2048 method-code-get path-buf plen auth-buf alen 0 0 qtmp 1024 in
                    -- Reset thread allocation & atomic RC counters immediately before the 25,000-cycle hot loop
                    let _rst = engine-thread-counters-reset () in
                    let total-bytes = tier1-bench-loop srv h2 h3 h1-slot h1-rx h1-len hdrs rv h2-rx path-buf plen h3-rx h3-len tx 0 25000 0 in
                    let allocs = engine-thread-alloc-count () in
                    let atomic-rcs = engine-thread-atomic-rc-count () in
                    let st = http-server-stats srv in
                    let _fsb = engine-dma-free slab 32768 in
                    let _fh3 = h3-conn-destroy h3 in
                    let _fh2 = h2-conn-destroy h2 in
                    let _fs = http-server-destroy srv in
                    let _fr = router-destroy router in
                    if ne-u64 allocs 0 then 41
                    else if ne-u64 atomic-rcs 0 then 42
                    else if ne-u64 st.stats-h1-requests 25000 then 43
                    else if ne-u64 st.stats-h2-requests 25000 then 44
                    else if ne-u64 st.stats-h3-requests 25000 then 45
                    else if eq-u64 total-bytes 0 then 46
                    else 0
"#;
    build_and_run_leak_checked("25000-cycles-zero-alloc", src, 0);
}
