//! Integration, RFC 9112 response anti-smuggling, request-injection hardening,
//! incremental client connection state machine (`H1ClientConn`), keep-alive reuse
//! safety, and zero-allocation hot-loop tests for HTTP/1.1 client support in
//! `Net.Http.V1.{Parser,Conn}`.
//!
//! Routed through `common::drive_with_profile_opts` so the exact same suite
//! runs against both the Rust seed and the Stage 3 self-hosted compiler.

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::{DriverOptions, Mode};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

fn fresh_dir(tag: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "cinch-net-http-client-v1-{tag}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn build_and_run_leak_checked(tag: &str, src: &str, expected_code: i32) -> (String, String) {
    let dir = fresh_dir(tag);
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    let exe = dir.join(format!("http1-client-{tag}"));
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
// 1. Compile-time #[no-alloc] audit across all client V1 hot-path exports
// =========================================================================

#[test]
fn net_http_client_v1_no_alloc_audit() {
    let dir = fresh_dir("no-alloc-audit");
    std::fs::write(
        dir.join("Main.cinch"),
        r#"
module Main where
  import Data.Bool
  import Data.Machine
  import Engine.Types
  import Net.Http.Types
  import Net.Http.V1.Parser
  import Net.Http.V1.Conn

  #[no-alloc]
  audit-client-hot-path :: I64 -> I64 -> I64 -> I64 -> I64 -> I64 ->{MVar} U32
  audit-client-hot-path conn-addr rx-base hdrs-out resp-out tx-base iov-base =
    let _init = h1-client-conn-slot-init conn-addr 8 1048576 in
    let c0 = h1-client-conn-load-dma conn-addr in
    let c1 = h1-client-conn-begin-request c0 (eq-u32 0 1) in
    let _s1 = h1-client-conn-store-dma conn-addr c1 in
    let rv = h1-parse-response-dma rx-base 64 hdrs-out 64 (eq-u32 0 1) in
    let _hh = response-view-has-header rv hdr-content-length in
    let _hf = response-view-has-flag rv resp-flag-keep-alive in
    let _hp = response-view-header-at rv 0 in
    let _rs = response-view-reason-span rv in
    let ev = h1-client-conn-step-dma conn-addr rx-base 0 64 hdrs-out 64 resp-out in
    let c2 = h1-client-conn-load-dma conn-addr in
    let _re = h1-client-conn-can-reuse c2 in
    let _c3 = h1-client-conn-reset-for-reuse (h1-client-conn-on-eof c2) in
    let _vm = h1-validate-method-dma tx-base 3 in
    let _vt = h1-validate-target-dma tx-base 1 in
    let _vh = h1-validate-host-dma tx-base 4 in
    let _vn = h1-validate-header-name-dma tx-base 4 in
    let _vv = h1-validate-header-value-dma tx-base 4 in
    let n = h1-serialize-request-dma tx-base 0 1024 tx-base 3 tx-base 1 tx-base 4 443 443 (eq-u32 0 0) 0 0 0 0 in
    let niov = h1-build-request-iovec iov-base 0 tx-base n 0 0 in
    wrapping-add-u32 ev.cev-consumed niov

  main :: Int
  main = 0
"#,
    )
    .expect("write Main.cinch");

    let opts = DriverOptions::default();
    common::drive_with_profile_opts(
        Mode::Check,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        None,
        &TargetProfile::native(),
        &opts,
    )
    .expect("Net.Http.V1 client #[no-alloc] hot-path audit must check cleanly");
    let _ = std::fs::remove_dir_all(&dir);
}

// =========================================================================
// 2. Response parser: fast-path, RFC 9112 framing, & 30+ smuggling attacks
// =========================================================================

#[test]
fn response_parser_rfc9112_conformance_and_smuggling_corpus() {
    let src = r#"
module Main where
  import Data.Bool
  import Data.Bytes
  import Data.Machine
  import Data.Nat
  import Data.String
  import Engine.Types
  import Net.Http.Types
  import Net.Http.V1.Parser
  import Net.Http.V1.Conn
  import Prim.Atomic

  copy-bytes-to-dma :: Bytes -> Nat -> I64 -> Nat ->{MVar} Unit
  copy-bytes-to-dma b i dst n =
    if i >= n then ()
    else if i < bytes-len b then
      let _ = raw-store-u8 (wrapping-add-i64 dst (nat-to-i64 i)) (bytes-get-u8 b i) in
      copy-bytes-to-dma b (i + 1) dst n
    else ()

  copy-str-to-dma :: String -> I64 ->{MVar} U32
  copy-str-to-dma s dst =
    let b = string-to-bytes s in
    let n = bytes-len b in
    let _ = copy-bytes-to-dma b 0 dst n in
    wrapping-i64-to-u32 (nat-to-i64 n)

  dma-eq-bytes :: I64 -> U32 -> Bytes -> Nat -> Nat ->{MVar} Bool
  dma-eq-bytes base off b i n =
    if i >= n then True
    else if i < bytes-len b then
      let got = raw-load-u8 (wrapping-add-i64 base (wrapping-add-i64 (u32-to-i64 off) (nat-to-i64 i))) in
      let exp = bytes-get-u8 b i in
      if eq-u8 got exp then dma-eq-bytes base off b (i + 1) n
      else False
    else False

  dma-eq-str :: I64 -> U32 -> U32 -> String ->{MVar} Bool
  dma-eq-str base off len expected =
    let b = string-to-bytes expected in
    if u32-to-nat len /= bytes-len b then False
    else dma-eq-bytes base off b 0 (bytes-len b)

  expect-resp-err :: I64 -> I64 -> String -> U8 ->{MVar} Bool
  expect-resp-err buf hdrs wire want =
    let n = copy-str-to-dma wire buf in
    let rv = h1-parse-response-dma buf n hdrs 64 False in
    eq-u8 rv.respv-status want

  -- Check byte-by-byte H1NeedMore on every prefix 0..n-1, then H1Ok at n.
  check-resp-incremental :: I64 -> I64 -> U32 -> U32 -> Bool ->{MVar} Bool
  check-resp-incremental buf hdrs prefix full-len is-head =
    if ge-u32 prefix full-len then
      let rv = h1-parse-response-dma buf full-len hdrs 64 is-head in
      eq-u8 rv.respv-status h1-ok && eq-u32 rv.respv-consumed full-len
    else
      let rv = h1-parse-response-dma buf prefix hdrs 64 is-head in
      if ne-u8 rv.respv-status h1-need-more then False
      else check-resp-incremental buf hdrs (wrapping-add-u32 prefix 1) full-len is-head

  main :: Unit ->{IO, MVar} Int
  main _ =
    let dma = engine-dma-alloc 32768 4096 in
    if eq-u64 dma 0 then 99
    else
      let buf = wrapping-u64-to-i64 dma in
      let hdrs = wrapping-add-i64 buf 8192 in

      -- === Part A: Valid responses across fast & slow paths ===
      -- A1: Fast-path HTTP/1.1 200 OK with rich response headers
      let s1 = "HTTP/1.1 200 OK\r\nDate: Fri, 28 Nov 2025 14:00:00 GMT\r\nServer: cinch/1.0\r\nContent-Type: application/json\r\nContent-Length: 42\r\nContent-Encoding: gzip\r\nSet-Cookie: sid=abc\r\nLocation: /next\r\nRetry-After: 5\r\nAlt-Svc: h3=\":443\"\r\nETag: \"v1\"\r\nVary: Accept-Encoding\r\nCache-Control: max-age=60\r\nX-Req-Id: r99\r\nConnection: keep-alive\r\n\r\n" in
      let n1 = copy-str-to-dma s1 buf in
      let rv1 = h1-parse-response-dma buf n1 hdrs 64 False in
      let hp0 = response-view-header-at rv1 0 in
      let rspan1 = response-view-reason-span rv1 in
      let a1-ok = (
        eq-u8 rv1.respv-status h1-ok
          && eq-u8 rv1.respv-version version-code-http11
          && eq-u16 rv1.respv-status-code 200
          && eq-u8 rv1.respv-body-kind resp-body-kind-fixed
          && eq-u64 rv1.respv-content-length 42
          && eq-u16 rv1.respv-header-count 14
          && eq-u32 rv1.respv-consumed n1
          && dma-eq-str buf rspan1.span-off rspan1.span-len "OK"
          && eq-u8 hp0.hp-known hdr-date
          && response-view-has-header rv1 hdr-server
          && response-view-has-header rv1 hdr-content-type
          && response-view-has-header rv1 hdr-etag
          && response-view-has-header rv1 hdr-vary
          && response-view-has-header rv1 hdr-cache-control
          && response-view-has-flag rv1 resp-flag-keep-alive
          && response-view-has-flag rv1 resp-flag-has-cl
          && response-view-has-flag rv1 resp-flag-has-location
          && response-view-has-flag rv1 resp-flag-has-alt-svc
          && response-view-has-flag rv1 resp-flag-has-retry-after
          && response-view-has-flag rv1 resp-flag-has-content-encoding
          && response-view-has-flag rv1 resp-flag-has-set-cookie
          && not (response-view-has-flag rv1 resp-flag-bodyless)
          && not (response-view-has-flag rv1 resp-flag-eof-body)
          && check-resp-incremental buf hdrs 0 n1 False) in

      -- A2: 404 Not Found with chunked encoding + Bytes wrapper
      let s2 = "HTTP/1.1 404 Not Found\r\nTransfer-Encoding: chunked\r\nConnection: keep-alive\r\n\r\n" in
      let rv2 = h1-parse-response-bytes (string-to-bytes s2) hdrs 64 False in
      let a2-ok = (
        eq-u8 rv2.respv-status h1-ok
          && eq-u16 rv2.respv-status-code 404
          && eq-u8 rv2.respv-body-kind resp-body-kind-chunked
          && response-view-has-flag rv2 resp-flag-chunked
          && response-view-has-flag rv2 resp-flag-keep-alive) in

      -- A3: 204 No Content & 304 Not Modified (inherently bodyless even with CL!)
      let n3a = copy-str-to-dma "HTTP/1.1 204 No Content\r\nDate: Fri, 28 Nov 2025 14:00:00 GMT\r\n\r\n" buf in
      let rv3a = h1-parse-response-dma buf n3a hdrs 64 False in
      let n3b = copy-str-to-dma "HTTP/1.1 304 Not Modified\r\nContent-Length: 999\r\nETag: \"abc\"\r\n\r\n" buf in
      let rv3b = h1-parse-response-dma buf n3b hdrs 64 False in
      let a3-ok = (
        eq-u8 rv3a.respv-status h1-ok
          && eq-u16 rv3a.respv-status-code 204
          && eq-u8 rv3a.respv-body-kind resp-body-kind-none
          && response-view-has-flag rv3a resp-flag-bodyless
          && response-view-has-flag rv3a resp-flag-keep-alive
          && eq-u8 rv3b.respv-status h1-ok
          && eq-u16 rv3b.respv-status-code 304
          && eq-u8 rv3b.respv-body-kind resp-body-kind-none
          && eq-u64 rv3b.respv-content-length 999
          && response-view-has-flag rv3b resp-flag-bodyless
          && response-view-has-flag rv3b resp-flag-has-cl
          && response-view-has-flag rv3b resp-flag-keep-alive) in

      -- A4: HEAD request with Content-Length: 4096 (MUST be bodyless!)
      let n4 = copy-str-to-dma "HTTP/1.1 200 OK\r\nContent-Length: 4096\r\n\r\n" buf in
      let rv4 = h1-parse-response-dma buf n4 hdrs 64 True in
      let a4-ok = (
        eq-u8 rv4.respv-status h1-ok
          && eq-u16 rv4.respv-status-code 200
          && eq-u8 rv4.respv-body-kind resp-body-kind-none
          && eq-u64 rv4.respv-content-length 4096
          && response-view-has-flag rv4 resp-flag-bodyless
          && response-view-has-flag rv4 resp-flag-keep-alive) in

      -- A5: Close-delimited EOF body (no CL, no TE -> resp-body-kind-eof & keep-alive FORCED False!)
      let n5 = copy-str-to-dma "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\n\r\n" buf in
      let rv5 = h1-parse-response-dma buf n5 hdrs 64 False in
      let a5-ok = (
        eq-u8 rv5.respv-status h1-ok
          && eq-u8 rv5.respv-body-kind resp-body-kind-eof
          && response-view-has-flag rv5 resp-flag-eof-body
          && not (response-view-has-flag rv5 resp-flag-keep-alive)) in

      -- A6: HTTP/1.0 default close vs HTTP/1.0 with Connection: keep-alive + CL,
      -- plus empty reason-phrase ("HTTP/1.1 200\r\n" and "HTTP/1.1 200 \r\n")
      let n6a = copy-str-to-dma "HTTP/1.0 200 OK\r\nContent-Length: 5\r\n\r\n" buf in
      let rv6a = h1-parse-response-dma buf n6a hdrs 64 False in
      let n6b = copy-str-to-dma "HTTP/1.0 200 OK\r\nContent-Length: 5\r\nConnection: keep-alive\r\n\r\n" buf in
      let rv6b = h1-parse-response-dma buf n6b hdrs 64 False in
      let n6c = copy-str-to-dma "HTTP/1.1 200\r\nContent-Length: 0\r\n\r\n" buf in
      let rv6c = h1-parse-response-dma buf n6c hdrs 64 False in
      let n6d = copy-str-to-dma "HTTP/1.1 200 \r\nContent-Length: 0\r\n\r\n" buf in
      let rv6d = h1-parse-response-dma buf n6d hdrs 64 False in
      let a6-ok = (
        eq-u8 rv6a.respv-status h1-ok
          && eq-u8 rv6a.respv-version version-code-http10
          && not (response-view-has-flag rv6a resp-flag-keep-alive)
          && eq-u8 rv6b.respv-status h1-ok
          && response-view-has-flag rv6b resp-flag-keep-alive
          && eq-u8 rv6c.respv-status h1-ok
          && eq-u32 rv6c.respv-reason-len 0
          && eq-u8 rv6d.respv-status h1-ok
          && eq-u32 rv6d.respv-reason-len 0) in

      -- === Part B: 28+ adversarial smuggling & response-splitting attack vectors ===
      -- 1. CL + TE smuggling
      let e01 = expect-resp-err buf hdrs "HTTP/1.1 200 OK\r\nContent-Length: 5\r\nTransfer-Encoding: chunked\r\n\r\n" h1-err-smuggling-te-cl in
      -- 2. TE + CL smuggling
      let e02 = expect-resp-err buf hdrs "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nContent-Length: 5\r\n\r\n" h1-err-smuggling-te-cl in
      -- 3. Duplicate conflicting Content-Length
      let e03 = expect-resp-err buf hdrs "HTTP/1.1 200 OK\r\nContent-Length: 5\r\nContent-Length: 10\r\n\r\n" h1-err-duplicate-cl in
      -- 4. Duplicate identical Content-Length
      let e04 = expect-resp-err buf hdrs "HTTP/1.1 200 OK\r\nContent-Length: 5\r\nContent-Length: 5\r\n\r\n" h1-err-duplicate-cl in
      -- 5. Comma-separated Content-Length
      let e05 = expect-resp-err buf hdrs "HTTP/1.1 200 OK\r\nContent-Length: 5, 5\r\n\r\n" h1-err-bad-cl in
      -- 6. Negative Content-Length
      let e06 = expect-resp-err buf hdrs "HTTP/1.1 200 OK\r\nContent-Length: -1\r\n\r\n" h1-err-bad-cl in
      -- 7. Plus-signed Content-Length
      let e07 = expect-resp-err buf hdrs "HTTP/1.1 200 OK\r\nContent-Length: +5\r\n\r\n" h1-err-bad-cl in
      -- 8. Non-digit Content-Length
      let e08 = expect-resp-err buf hdrs "HTTP/1.1 200 OK\r\nContent-Length: 12a\r\n\r\n" h1-err-bad-cl in
      -- 9. U64 overflow Content-Length
      let e09 = expect-resp-err buf hdrs "HTTP/1.1 200 OK\r\nContent-Length: 18446744073709551616\r\n\r\n" h1-err-bad-cl in
      -- 10. Duplicate Transfer-Encoding: chunked
      let e10 = expect-resp-err buf hdrs "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nTransfer-Encoding: chunked\r\n\r\n" h1-err-bad-te in
      -- 11. Non-final Transfer-Encoding: chunked, gzip
      let e11 = expect-resp-err buf hdrs "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked, gzip\r\n\r\n" h1-err-bad-te in
      -- 12. Unknown Transfer-Encoding
      let e12 = expect-resp-err buf hdrs "HTTP/1.1 200 OK\r\nTransfer-Encoding: bogus\r\n\r\n" h1-err-bad-te in
      -- 13. HTTP/1.0 with Transfer-Encoding: chunked
      let e13 = expect-resp-err buf hdrs "HTTP/1.0 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n" h1-err-bad-te in
      -- 14. Bare LF in status line
      let e14 = expect-resp-err buf hdrs "HTTP/1.1 200 OK\nContent-Length: 0\r\n\r\n" h1-err-bare-lf in
      -- 15. Bare CR in status line
      let e15 = expect-resp-err buf hdrs "HTTP/1.1 200 OK\rContent-Length: 0\r\n\r\n" h1-err-bare-cr in
      -- 16. Bare LF in header line
      let e16 = expect-resp-err buf hdrs "HTTP/1.1 200 OK\r\nX-A: 1\n\r\n" h1-err-bare-lf in
      -- 17. Bare CR in header line
      let e17 = expect-resp-err buf hdrs "HTTP/1.1 200 OK\r\nX-A: 1\rX-B: 2\r\n\r\n" h1-err-bare-cr in
      -- 18. obs-fold with SP
      let e18 = expect-resp-err buf hdrs "HTTP/1.1 200 OK\r\nX-A: 1\r\n folded\r\n\r\n" h1-err-obs-fold in
      -- 19. obs-fold with HTAB
      let e19 = expect-resp-err buf hdrs "HTTP/1.1 200 OK\r\nX-A: 1\r\n\tfolded\r\n\r\n" h1-err-obs-fold in
      -- 20. Space before colon
      let e20 = expect-resp-err buf hdrs "HTTP/1.1 200 OK\r\nX-A : 1\r\n\r\n" h1-err-space-before-colon in
      -- 21. HTAB before colon
      let e21 = expect-resp-err buf hdrs "HTTP/1.1 200 OK\r\nX-A\t: 1\r\n\r\n" h1-err-space-before-colon in
      -- 22. Bad header name (non-tchar)
      let e22 = expect-resp-err buf hdrs "HTTP/1.1 200 OK\r\nX(A): 1\r\n\r\n" h1-err-bad-header-name in
      -- 23. Bad status codes: 20, 2000, 099, 600, abc
      let e23a = expect-resp-err buf hdrs "HTTP/1.1 20 OK\r\n\r\n" h1-err-bad-status-code in
      let e23b = expect-resp-err buf hdrs "HTTP/1.1 2000 OK\r\n\r\n" h1-err-bad-status-code in
      let e23c = expect-resp-err buf hdrs "HTTP/1.1 099 Low\r\n\r\n" h1-err-bad-status-code in
      let e23d = expect-resp-err buf hdrs "HTTP/1.1 600 High\r\n\r\n" h1-err-bad-status-code in
      let e23e = expect-resp-err buf hdrs "HTTP/1.1 abc Bad\r\n\r\n" h1-err-bad-status-code in
      -- 24. Bad HTTP version
      let e24a = expect-resp-err buf hdrs "HTTP/2.0 200 OK\r\n\r\n" h1-err-bad-version in
      let e24b = expect-resp-err buf hdrs "HTTP/0.9 200 OK\r\n\r\n" h1-err-bad-version in
      -- 25. NUL & CTL & DEL in header value
      let n25 = copy-str-to-dma "HTTP/1.1 200 OK\r\nX-A: ab_cd\r\n\r\n" buf in
      let _z1 = raw-store-u8 (wrapping-add-i64 buf 25) 0 in
      let e25a = eq-u8 (h1-parse-response-dma buf n25 hdrs 64 False).respv-status h1-err-bad-header-value in
      let _z2 = raw-store-u8 (wrapping-add-i64 buf 25) 7 in
      let e25b = eq-u8 (h1-parse-response-dma buf n25 hdrs 64 False).respv-status h1-err-bad-header-value in
      let _z3 = raw-store-u8 (wrapping-add-i64 buf 25) 127 in
      let e25c = eq-u8 (h1-parse-response-dma buf n25 hdrs 64 False).respv-status h1-err-bad-header-value in
      -- 26. NUL & CTL & DEL in reason phrase
      let n26 = copy-str-to-dma "HTTP/1.1 200 O_K\r\n\r\n" buf in
      let _r1 = raw-store-u8 (wrapping-add-i64 buf 14) 0 in
      let e26a = eq-u8 (h1-parse-response-dma buf n26 hdrs 64 False).respv-status h1-err-bad-reason in
      let _r2 = raw-store-u8 (wrapping-add-i64 buf 14) 1 in
      let e26b = eq-u8 (h1-parse-response-dma buf n26 hdrs 64 False).respv-status h1-err-bad-reason in
      let _r3 = raw-store-u8 (wrapping-add-i64 buf 14) 127 in
      let e26c = eq-u8 (h1-parse-response-dma buf n26 hdrs 64 False).respv-status h1-err-bad-reason in
      -- 27. Too many headers (caller max-headers = 2, response has 3)
      let n27 = copy-str-to-dma "HTTP/1.1 200 OK\r\nX-A: 1\r\nX-B: 2\r\nX-C: 3\r\n\r\n" buf in
      let e27 = eq-u8 (h1-parse-response-dma buf n27 hdrs 2 False).respv-status h1-err-too-many-headers in
      -- 28. Chunk hex overflow, bad chunk CRLF, and forbidden Content-Length trailer
      let n28a = copy-str-to-dma "10000000000000000\r\n" buf in
      let e28a = eq-u8 (h1-parse-chunk-size buf 0 n28a).cs-status h1-err-bad-chunk-size in
      let n28b = copy-str-to-dma "XY" buf in
      let e28b = eq-u8 (h1-parse-chunk-crlf buf 0 n28b) h1-err-bad-chunk-crlf in
      let n28c = copy-str-to-dma "Content-Length: 5\r\n\r\n" buf in
      let e28c = eq-u8 (h1-parse-trailers buf 0 n28c 8).tr-status h1-err-bad-trailer in

      let _free = engine-dma-free dma 32768 in
      if not a1-ok then 1
      else if not a2-ok then 2
      else if not a3-ok then 3
      else if not a4-ok then 4
      else if not a5-ok then 5
      else if not a6-ok then 6
      else if not (e01 && e02 && e03 && e04 && e05 && e06 && e07 && e08 && e09) then 10
      else if not (e10 && e11 && e12 && e13 && e14 && e15 && e16 && e17 && e18 && e19) then 11
      else if not (e20 && e21 && e22 && e23a && e23b && e23c && e23d && e23e) then 12
      else if not (e24a && e24b && e25a && e25b && e25c && e26a && e26b && e26c && e27) then 13
      else if not (e28a && e28b && e28c) then 14
      else 0
"#;
    build_and_run_leak_checked("resp-parser-smuggling", src, 0);
}

// =========================================================================
// 3. Request serializer injection-hardening + round-trip & iovec test
// =========================================================================

#[test]
fn request_serializer_injection_hardening_and_roundtrip() {
    let src = r#"
module Main where
  import Data.Bool
  import Data.Bytes
  import Data.Machine
  import Data.Nat
  import Data.String
  import Engine.Types
  import Net.Http.Types
  import Net.Http.V1.Parser
  import Net.Http.V1.Conn
  import Prim.Atomic

  copy-bytes-to-dma :: Bytes -> Nat -> I64 -> Nat ->{MVar} Unit
  copy-bytes-to-dma b i dst n =
    if i >= n then ()
    else if i < bytes-len b then
      let _ = raw-store-u8 (wrapping-add-i64 dst (nat-to-i64 i)) (bytes-get-u8 b i) in
      copy-bytes-to-dma b (i + 1) dst n
    else ()

  copy-str-to-dma :: String -> I64 ->{MVar} U32
  copy-str-to-dma s dst =
    let b = string-to-bytes s in
    let n = bytes-len b in
    let _ = copy-bytes-to-dma b 0 dst n in
    wrapping-i64-to-u32 (nat-to-i64 n)

  dma-eq-bytes :: I64 -> U32 -> Bytes -> Nat -> Nat ->{MVar} Bool
  dma-eq-bytes base off b i n =
    if i >= n then True
    else if i < bytes-len b then
      let got = raw-load-u8 (wrapping-add-i64 base (wrapping-add-i64 (u32-to-i64 off) (nat-to-i64 i))) in
      let exp = bytes-get-u8 b i in
      if eq-u8 got exp then dma-eq-bytes base off b (i + 1) n
      else False
    else False

  dma-eq-str :: I64 -> U32 -> U32 -> String ->{MVar} Bool
  dma-eq-str base off len expected =
    let b = string-to-bytes expected in
    if u32-to-nat len /= bytes-len b then False
    else dma-eq-bytes base off b 0 (bytes-len b)

  main :: Unit ->{IO, MVar} Int
  main _ =
    let dma = engine-dma-alloc 32768 4096 in
    if eq-u64 dma 0 then 99
    else
      let slab = wrapping-u64-to-i64 dma in
      let tx = slab in
      let s0 = wrapping-add-i64 slab 4096 in
      let s1 = wrapping-add-i64 slab 4352 in
      let s2 = wrapping-add-i64 slab 4608 in
      let s3 = wrapping-add-i64 slab 4864 in
      let s4 = wrapping-add-i64 slab 5120 in
      let s5 = wrapping-add-i64 slab 5376 in
      let extra = wrapping-add-i64 slab 8192 in
      let hdrs = wrapping-add-i64 slab 12288 in
      let iov = wrapping-add-i64 slab 16384 in

      -- Valid GET request with default port (443 == 443 -> omits :443) + extra header
      let mlen = copy-str-to-dma "GET" s0 in
      let tlen = copy-str-to-dma "/v1/items?limit=10" s1 in
      let hlen = copy-str-to-dma "api.cinch.dev" s2 in
      let n0len = copy-str-to-dma "Accept" s3 in
      let v0len = copy-str-to-dma "application/json" s4 in
      let _set0 = h1-req-header-set extra 0 s3 n0len s4 v0len in
      let out1 = h1-serialize-request-dma tx 0 2048 s0 mlen s1 tlen s2 hlen 443 443 True extra 1 0 0 in
      let rv1 = h1-parse-request-dma tx 0 out1 0 hdrs in
      let ok-get = (
        le-u32 out1 2048
          && dma-eq-str tx 0 out1 "GET /v1/items?limit=10 HTTP/1.1\r\nHost: api.cinch.dev\r\nConnection: keep-alive\r\nAccept: application/json\r\n\r\n"
          && eq-u8 rv1.rv-status h1-ok
          && eq-u8 rv1.rv-method method-code-get
          && eq-u32 rv1.rv-consumed out1) in

      -- Valid POST request with non-default port (8080 != 80 -> includes :8080) + body + iovec
      let pm-len = copy-str-to-dma "POST" s0 in
      let pt-len = copy-str-to-dma "/submit" s1 in
      let ph-len = copy-str-to-dma "127.0.0.1" s2 in
      let pb-len = copy-str-to-dma "{\"ok\":true}" s5 in
      let head-len = h1-serialize-request-head-dma tx 0 2048 s0 pm-len s1 pt-len s2 ph-len 8080 80 False False (u32-to-u64 pb-len) 0 0 in
      let niov = h1-build-request-iovec iov 0 tx head-len s5 pb-len in
      let full-len = h1-serialize-request-dma tx 0 2048 s0 pm-len s1 pt-len s2 ph-len 8080 80 False 0 0 s5 pb-len in
      let rv2 = h1-parse-request-dma tx 0 full-len 0 hdrs in
      let ok-post = (
        eq-u32 niov 2
          && eq-u64 (raw-load-u64 (wrapping-add-i64 iov 8)) (u32-to-u64 head-len)
          && eq-u64 (raw-load-u64 (wrapping-add-i64 iov 24)) (u32-to-u64 pb-len)
          && dma-eq-str tx 0 full-len "POST /submit HTTP/1.1\r\nHost: 127.0.0.1:8080\r\nConnection: close\r\nContent-Length: 11\r\n\r\n{\"ok\":true}"
          && eq-u8 rv2.rv-status h1-ok
          && eq-u64 rv2.rv-body-len 11) in

      -- === Injection attacks MUST all be rejected (> cap) ===
      let bad-m1 = copy-str-to-dma "GET\r\nEvil" s3 in
      let bad-m2 = copy-str-to-dma "GET HTTP" s4 in
      let inj-m1 = gt-u32 (h1-serialize-request-dma tx 0 2048 s3 bad-m1 s1 pt-len s2 ph-len 80 80 True 0 0 0 0) 2048 in
      let inj-m2 = gt-u32 (h1-serialize-request-dma tx 0 2048 s4 bad-m2 s1 pt-len s2 ph-len 80 80 True 0 0 0 0) 2048 in
      let inj-m3 = not (h1-validate-method-dma s0 0) in

      -- Target CRLF, space, NUL, DEL
      let bad-t1 = copy-str-to-dma "/a\r\nX-Inj: 1" s3 in
      let bad-t2 = copy-str-to-dma "/a b" s4 in
      let bad-t3 = copy-str-to-dma "/a_b" s5 in
      let _tnul = raw-store-u8 (wrapping-add-i64 s5 2) 0 in
      let inj-t1 = gt-u32 (h1-serialize-request-dma tx 0 2048 s0 pm-len s3 bad-t1 s2 ph-len 80 80 True 0 0 0 0) 2048 in
      let inj-t2 = gt-u32 (h1-serialize-request-dma tx 0 2048 s0 pm-len s4 bad-t2 s2 ph-len 80 80 True 0 0 0 0) 2048 in
      let inj-t3 = gt-u32 (h1-serialize-request-dma tx 0 2048 s0 pm-len s5 bad-t3 s2 ph-len 80 80 True 0 0 0 0) 2048 in

      -- Host CRLF, path slash, space, NUL
      let bad-h1 = copy-str-to-dma "a.com\r\nX-Inj: 1" s3 in
      let bad-h2 = copy-str-to-dma "a.com/evil" s4 in
      let bad-h3 = copy-str-to-dma "a_com" s5 in
      let _hnul = raw-store-u8 (wrapping-add-i64 s5 1) 0 in
      let inj-h1 = gt-u32 (h1-serialize-request-dma tx 0 2048 s0 pm-len s1 pt-len s3 bad-h1 80 80 True 0 0 0 0) 2048 in
      let inj-h2 = gt-u32 (h1-serialize-request-dma tx 0 2048 s0 pm-len s1 pt-len s4 bad-h2 80 80 True 0 0 0 0) 2048 in
      let inj-h3 = gt-u32 (h1-serialize-request-dma tx 0 2048 s0 pm-len s1 pt-len s5 bad-h3 80 80 True 0 0 0 0) 2048 in

      -- Header name injection (colon, space, CRLF, empty) & value injection (CRLF, LF, CR, NUL, DEL)
      let hn-ok = copy-str-to-dma "X-Safe" s3 in
      let hn-bad1 = copy-str-to-dma "X-Bad\r\n" s4 in
      let hn-bad2 = copy-str-to-dma "X:Bad" s5 in
      let inj-hn1 = gt-u32 (h1-write-header-safe-dma tx 0 2048 s4 hn-bad1 s3 hn-ok) 2048 in
      let inj-hn2 = gt-u32 (h1-write-header-safe-dma tx 0 2048 s5 hn-bad2 s3 hn-ok) 2048 in
      let inj-hn3 = not (h1-validate-header-name-dma s3 0) in

      let hv-crlf = copy-str-to-dma "val\r\nInjected: 1" s4 in
      let hv-lf = copy-str-to-dma "val\nInjected: 1" s5 in
      let _eh = h1-req-header-set extra 0 s3 hn-ok s4 hv-crlf in
      let inj-hv1 = gt-u32 (h1-serialize-request-dma tx 0 2048 s0 pm-len s1 pt-len s2 ph-len 80 80 True extra 1 0 0) 2048 in
      let inj-hv2 = gt-u32 (h1-write-header-safe-dma tx 0 2048 s3 hn-ok s5 hv-lf) 2048 in
      let hv-ctl = copy-str-to-dma "ab_cd" s5 in
      let _vnul = raw-store-u8 (wrapping-add-i64 s5 2) 0 in
      let inj-hv3 = not (h1-validate-header-value-dma s5 hv-ctl) in
      let _vdel = raw-store-u8 (wrapping-add-i64 s5 2) 127 in
      let inj-hv4 = not (h1-validate-header-value-dma s5 hv-ctl) in

      let _free = engine-dma-free dma 32768 in
      if not ok-get then 1
      else if not ok-post then 2
      else if not (inj-m1 && inj-m2 && inj-m3) then 3
      else if not (inj-t1 && inj-t2 && inj-t3) then 4
      else if not (inj-h1 && inj-h2 && inj-h3) then 5
      else if not (inj-hn1 && inj-hn2 && inj-hn3) then 6
      else if not (inj-hv1 && inj-hv2 && inj-hv3 && inj-hv4) then 7
      else 0
"#;
    build_and_run_leak_checked("req-serializer-injection", src, 0);
}

// =========================================================================
// 4. H1ClientConn state machine: 1xx chains, DoS cap, 101, byte-by-byte
//    fixed/chunked+trailers/EOF, max-body-bytes, & keep-alive reuse safety
// =========================================================================

#[test]
fn client_conn_state_machine_incremental_and_reuse_safety() {
    let src = r#"
module Main where
  import Data.Bool
  import Data.Bytes
  import Data.Machine
  import Data.Nat
  import Data.String
  import Engine.Types
  import Net.Http.Types
  import Net.Http.V1.Parser
  import Net.Http.V1.Conn
  import Prim.Atomic

  copy-bytes-to-dma :: Bytes -> Nat -> I64 -> Nat ->{MVar} Unit
  copy-bytes-to-dma b i dst n =
    if i >= n then ()
    else if i < bytes-len b then
      let _ = raw-store-u8 (wrapping-add-i64 dst (nat-to-i64 i)) (bytes-get-u8 b i) in
      copy-bytes-to-dma b (i + 1) dst n
    else ()

  copy-str-to-dma :: String -> I64 ->{MVar} U32
  copy-str-to-dma s dst =
    let b = string-to-bytes s in
    let n = bytes-len b in
    let _ = copy-bytes-to-dma b 0 dst n in
    wrapping-i64-to-u32 (nat-to-i64 n)

  dma-eq-bytes :: I64 -> U32 -> Bytes -> Nat -> Nat ->{MVar} Bool
  dma-eq-bytes base off b i n =
    if i >= n then True
    else if i < bytes-len b then
      let got = raw-load-u8 (wrapping-add-i64 base (wrapping-add-i64 (u32-to-i64 off) (nat-to-i64 i))) in
      let exp = bytes-get-u8 b i in
      if eq-u8 got exp then dma-eq-bytes base off b (i + 1) n
      else False
    else False

  dma-eq-str :: I64 -> U32 -> U32 -> String ->{MVar} Bool
  dma-eq-str base off len expected =
    let b = string-to-bytes expected in
    if u32-to-nat len /= bytes-len b then False
    else dma-eq-bytes base off b 0 (bytes-len b)

  copy-dma-slice :: I64 -> U32 -> I64 -> U32 -> U32 ->{MVar} Unit
  copy-dma-slice src soff dst doff rem =
    if eq-u32 rem 0 then ()
    else
      let b = raw-load-u8 (wrapping-add-i64 src (u32-to-i64 soff)) in
      let _ = raw-store-u8 (wrapping-add-i64 dst (u32-to-i64 doff)) b in
      copy-dma-slice src (wrapping-add-u32 soff 1) dst (wrapping-add-u32 doff 1) (wrapping-sub-u32 rem 1)

  -- Drain all steps available up to `avail-end` from `rx-off`, appending body
  -- bytes into `body-out` at `body-pos`. Returns packed U64: `(body-pos << 32) | rx-off`.
  drain-avail :: I64 -> I64 -> U32 -> U32 -> I64 -> I64 -> I64 -> U32 -> U32 ->{MVar} U64
  drain-avail conn-addr rx-base rx-off avail-end hdrs resp-out body-out body-pos budget =
    if eq-u32 budget 0 then bit-or-u64 (wrapping-shl-u64 (u32-to-u64 body-pos) 32) (u32-to-u64 rx-off)
    else
      let ev = h1-client-conn-step-dma conn-addr rx-base rx-off avail-end hdrs 64 resp-out in
      if eq-u8 ev.cev-kind h1c-ev-need-more then
        bit-or-u64 (wrapping-shl-u64 (u32-to-u64 body-pos) 32) (u32-to-u64 rx-off)
      else if eq-u8 ev.cev-kind h1c-ev-error || eq-u8 ev.cev-kind h1c-ev-closed || eq-u8 ev.cev-kind h1c-ev-upgraded then
        bit-or-u64 (wrapping-shl-u64 (u32-to-u64 body-pos) 32) (u32-to-u64 (wrapping-add-u32 rx-off ev.cev-consumed))
      else
        let next-bpos = (
          if eq-u8 ev.cev-kind h1c-ev-body-chunk && gt-u32 ev.cev-data-len 0 then
            let _c = copy-dma-slice rx-base ev.cev-data-off body-out body-pos ev.cev-data-len in
            wrapping-add-u32 body-pos ev.cev-data-len
          else body-pos) in
        let next-off = wrapping-add-u32 rx-off ev.cev-consumed in
        if eq-u8 ev.cev-next-state h1c-state-complete then
          bit-or-u64 (wrapping-shl-u64 (u32-to-u64 next-bpos) 32) (u32-to-u64 next-off)
        else if eq-u32 ev.cev-consumed 0 then
          bit-or-u64 (wrapping-shl-u64 (u32-to-u64 next-bpos) 32) (u32-to-u64 next-off)
        else
          drain-avail conn-addr rx-base next-off avail-end hdrs resp-out body-out next-bpos (wrapping-sub-u32 budget 1)

  -- Feed `rx-base[0..total-len)` strictly 1 byte at a time!
  feed-byte-by-byte :: I64 -> I64 -> U32 -> U32 -> U32 -> I64 -> I64 -> I64 -> U32 ->{MVar} U64
  feed-byte-by-byte conn-addr rx-base rx-off avail-end total-len hdrs resp-out body-out body-pos =
    if gt-u32 avail-end total-len then
      bit-or-u64 (wrapping-shl-u64 (u32-to-u64 body-pos) 32) (u32-to-u64 rx-off)
    else
      let res = drain-avail conn-addr rx-base rx-off avail-end hdrs resp-out body-out body-pos 64 in
      let next-off = wrapping-u64-to-u32 res in
      let next-bpos = wrapping-u64-to-u32 (wrapping-shr-u64 res 32) in
      feed-byte-by-byte conn-addr rx-base next-off (wrapping-add-u32 avail-end 1) total-len hdrs resp-out body-out next-bpos

  main :: Unit ->{IO, MVar} Int
  main _ =
    let dma = engine-dma-alloc 32768 4096 in
    if eq-u64 dma 0 then 99
    else
      let slab = wrapping-u64-to-i64 dma in
      let rx = slab in
      let body-out = wrapping-add-i64 slab 8192 in
      let hdrs = wrapping-add-i64 slab 16384 in
      let conn-addr = wrapping-add-i64 slab 20480 in
      let resp-slot = wrapping-add-i64 slab 20608 in

      -- === Test 1: Multi-1xx chain (100 Continue + 103 Early Hints + 200 OK fixed body) byte-by-byte ===
      let _i1 = h1-client-conn-slot-init conn-addr 8 4096 in
      let _b1 = h1-client-conn-store-dma conn-addr (h1-client-conn-begin-request (h1-client-conn-load-dma conn-addr) False) in
      let w1 = "HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 103 Early Hints\r\nLink: </app.css>; rel=preload\r\n\r\nHTTP/1.1 200 OK\r\nContent-Length: 11\r\n\r\nhello world" in
      let n1 = copy-str-to-dma w1 rx in
      let r1 = feed-byte-by-byte conn-addr rx 0 1 n1 hdrs resp-slot body-out 0 in
      let cons1 = wrapping-u64-to-u32 r1 in
      let blen1 = wrapping-u64-to-u32 (wrapping-shr-u64 r1 32) in
      let c1 = h1-client-conn-load-dma conn-addr in
      let t1-ok = (
        eq-u32 cons1 n1
          && eq-u32 blen1 11
          && dma-eq-str body-out 0 blen1 "hello world"
          && eq-u8 c1.cc-state h1c-state-complete
          && eq-u8 c1.cc-interim-count 2
          && eq-u16 c1.cc-last-status 200
          && eq-u32 c1.cc-requests-completed 1
          && h1-client-conn-can-reuse c1) in

      -- === Test 2: Reuse the exact same keep-alive connection for a chunked + trailers response byte-by-byte! ===
      let c2-idle = h1-client-conn-reset-for-reuse c1 in
      let _b2 = h1-client-conn-store-dma conn-addr (h1-client-conn-begin-request c2-idle False) in
      let w2 = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n6;ext=1\r\n world\r\n0\r\nX-Checksum: ok\r\n\r\n" in
      let n2 = copy-str-to-dma w2 rx in
      let r2 = feed-byte-by-byte conn-addr rx 0 1 n2 hdrs resp-slot body-out 0 in
      let cons2 = wrapping-u64-to-u32 r2 in
      let blen2 = wrapping-u64-to-u32 (wrapping-shr-u64 r2 32) in
      let c2 = h1-client-conn-load-dma conn-addr in
      let t2-ok = (
        eq-u8 c2-idle.cc-state h1c-state-idle
          && eq-u32 cons2 n2
          && eq-u32 blen2 11
          && dma-eq-str body-out 0 blen2 "hello world"
          && eq-u8 c2.cc-state h1c-state-complete
          && eq-u32 c2.cc-requests-completed 2
          && h1-client-conn-can-reuse c2) in

      -- === Test 3: Reuse same connection for HEAD response with Content-Length: 5000 (bodyless!) ===
      let c3-idle = h1-client-conn-reset-for-reuse c2 in
      let _b3 = h1-client-conn-store-dma conn-addr (h1-client-conn-begin-request c3-idle True) in
      let w3 = "HTTP/1.1 200 OK\r\nContent-Length: 5000\r\n\r\n" in
      let n3 = copy-str-to-dma w3 rx in
      let ev3 = h1-client-conn-step-dma conn-addr rx 0 n3 hdrs 64 resp-slot in
      let c3 = h1-client-conn-load-dma conn-addr in
      let t3-ok = (
        eq-u8 ev3.cev-kind h1c-ev-response-head
          && eq-u8 ev3.cev-next-state h1c-state-complete
          && eq-u32 ev3.cev-consumed n3
          && eq-u32 c3.cc-requests-completed 3
          && h1-client-conn-can-reuse c3) in

      -- === Test 4: Infinite-1xx DoS protection (cap = 2, 3rd 100 Continue MUST trigger ProtocolError!) ===
      let _i4 = h1-client-conn-slot-init conn-addr 2 4096 in
      let _b4 = h1-client-conn-store-dma conn-addr (h1-client-conn-begin-request (h1-client-conn-load-dma conn-addr) False) in
      let w4 = "HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 100 Continue\r\n\r\n" in
      let n4 = copy-str-to-dma w4 rx in
      let _r4 = drain-avail conn-addr rx 0 n4 hdrs resp-slot body-out 0 16 in
      let c4 = h1-client-conn-load-dma conn-addr in
      let t4-ok = (
        eq-u8 c4.cc-state h1c-state-protocol-error
          && eq-u8 c4.cc-last-err h1c-err-too-many-interim
          && not (h1-client-conn-can-reuse c4)) in

      -- === Test 5: 101 Switching Protocols -> ClientUpgraded (NOT reusable!) ===
      let _i5 = h1-client-conn-slot-init conn-addr 8 4096 in
      let _b5 = h1-client-conn-store-dma conn-addr (h1-client-conn-begin-request (h1-client-conn-load-dma conn-addr) False) in
      let w5 = "HTTP/1.1 101 Switching Protocols\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\r\n" in
      let n5 = copy-str-to-dma w5 rx in
      let ev5 = h1-client-conn-step-dma conn-addr rx 0 n5 hdrs 64 resp-slot in
      let c5 = h1-client-conn-load-dma conn-addr in
      let t5-ok = (
        eq-u8 ev5.cev-kind h1c-ev-upgraded
          && eq-u8 c5.cc-state h1c-state-upgraded
          && eq-u32 ev5.cev-consumed n5
          && not (h1-client-conn-can-reuse c5)) in

      -- === Test 6: Close-delimited EOF body byte-by-byte -> finishes on on-eof, can-reuse MUST be False! ===
      let _i6 = h1-client-conn-slot-init conn-addr 8 4096 in
      let _b6 = h1-client-conn-store-dma conn-addr (h1-client-conn-begin-request (h1-client-conn-load-dma conn-addr) False) in
      let w6 = "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\n\r\neof-body-data" in
      let n6 = copy-str-to-dma w6 rx in
      let r6 = feed-byte-by-byte conn-addr rx 0 1 n6 hdrs resp-slot body-out 0 in
      let blen6 = wrapping-u64-to-u32 (wrapping-shr-u64 r6 32) in
      let c6-mid = h1-client-conn-load-dma conn-addr in
      let c6-end = h1-client-conn-on-eof c6-mid in
      let t6-ok = (
        eq-u8 c6-mid.cc-state h1c-state-reading-eof-body
          && eq-u32 blen6 13
          && dma-eq-str body-out 0 blen6 "eof-body-data"
          && eq-u8 c6-end.cc-state h1c-state-complete
          && not (h1-client-conn-can-reuse c6-end)) in

      -- === Test 7: Connection: close, HTTP/1.0 default, mid-body EOF truncation, & max-body-bytes cap ===
      -- 7a: Connection: close -> Complete, can-reuse == False
      let _i7a = h1-client-conn-slot-init conn-addr 8 4096 in
      let _b7a = h1-client-conn-store-dma conn-addr (h1-client-conn-begin-request (h1-client-conn-load-dma conn-addr) False) in
      let n7a = copy-str-to-dma "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: 2\r\n\r\nhi" rx in
      let _r7a = drain-avail conn-addr rx 0 n7a hdrs resp-slot body-out 0 16 in
      let c7a = h1-client-conn-load-dma conn-addr in
      let c7a-rst = h1-client-conn-reset-for-reuse c7a in
      -- 7b: HTTP/1.0 default -> Complete, can-reuse == False
      let _i7b = h1-client-conn-slot-init conn-addr 8 4096 in
      let _b7b = h1-client-conn-store-dma conn-addr (h1-client-conn-begin-request (h1-client-conn-load-dma conn-addr) False) in
      let n7b = copy-str-to-dma "HTTP/1.0 200 OK\r\nContent-Length: 2\r\n\r\nhi" rx in
      let _r7b = drain-avail conn-addr rx 0 n7b hdrs resp-slot body-out 0 16 in
      let c7b = h1-client-conn-load-dma conn-addr in
      -- 7c: Mid-body EOF truncation -> ProtocolError, can-reuse == False
      let _i7c = h1-client-conn-slot-init conn-addr 8 4096 in
      let _b7c = h1-client-conn-store-dma conn-addr (h1-client-conn-begin-request (h1-client-conn-load-dma conn-addr) False) in
      let n7c = copy-str-to-dma "HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\nshort" rx in
      let _r7c = drain-avail conn-addr rx 0 n7c hdrs resp-slot body-out 0 16 in
      let c7c = h1-client-conn-on-eof (h1-client-conn-load-dma conn-addr) in
      -- 7d: max-body-bytes cap exceeded (cap = 10, fixed CL = 11) -> ProtocolError
      let _i7d = h1-client-conn-slot-init conn-addr 8 10 in
      let _b7d = h1-client-conn-store-dma conn-addr (h1-client-conn-begin-request (h1-client-conn-load-dma conn-addr) False) in
      let n7d = copy-str-to-dma "HTTP/1.1 200 OK\r\nContent-Length: 11\r\n\r\nhello world" rx in
      let _r7d = drain-avail conn-addr rx 0 n7d hdrs resp-slot body-out 0 16 in
      let c7d = h1-client-conn-load-dma conn-addr in
      -- 7e: max-body-bytes cap exceeded on chunked body (cap = 8, chunk = 10) -> ProtocolError
      let _i7e = h1-client-conn-slot-init conn-addr 8 8 in
      let _b7e = h1-client-conn-store-dma conn-addr (h1-client-conn-begin-request (h1-client-conn-load-dma conn-addr) False) in
      let n7e = copy-str-to-dma "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\na\r\n0123456789\r\n0\r\n\r\n" rx in
      let _r7e = drain-avail conn-addr rx 0 n7e hdrs resp-slot body-out 0 16 in
      let c7e = h1-client-conn-load-dma conn-addr in
      let t7-ok = (
        eq-u8 c7a.cc-state h1c-state-complete && not (h1-client-conn-can-reuse c7a) && eq-u8 c7a-rst.cc-state h1c-state-closing
          && eq-u8 c7b.cc-state h1c-state-complete && not (h1-client-conn-can-reuse c7b)
          && eq-u8 c7c.cc-state h1c-state-protocol-error && eq-u8 c7c.cc-last-err h1c-err-unexpected-eof && not (h1-client-conn-can-reuse c7c)
          && eq-u8 c7d.cc-state h1c-state-protocol-error && eq-u8 c7d.cc-last-err h1c-err-body-too-large
          && eq-u8 c7e.cc-state h1c-state-protocol-error && eq-u8 c7e.cc-last-err h1c-err-body-too-large) in

      let _free = engine-dma-free dma 32768 in
      if not t1-ok then 1
      else if not t2-ok then 2
      else if not t3-ok then 3
      else if not t4-ok then 4
      else if not t5-ok then 5
      else if not t6-ok then 6
      else if not t7-ok then 7
      else 0
"#;
    build_and_run_leak_checked("client-conn-state-machine", src, 0);
}

// =========================================================================
// 5. 20,000-iteration zero-alloc / zero-atomic-RC hot-loop verification
// =========================================================================

#[test]
fn client_v1_zero_alloc_and_zero_atomic_rc_hot_loop() {
    let src = r#"
module Main where
  import Data.Bool
  import Data.Bytes
  import Data.Machine
  import Data.Nat
  import Data.String
  import Engine.Types
  import Net.Http.Types
  import Net.Http.V1.Parser
  import Net.Http.V1.Conn
  import Prim.Atomic

  copy-bytes-to-dma :: Bytes -> Nat -> I64 -> Nat ->{MVar} Unit
  copy-bytes-to-dma b i dst n =
    if i >= n then ()
    else if i < bytes-len b then
      let _ = raw-store-u8 (wrapping-add-i64 dst (nat-to-i64 i)) (bytes-get-u8 b i) in
      copy-bytes-to-dma b (i + 1) dst n
    else ()

  copy-str-to-dma :: String -> I64 ->{MVar} U32
  copy-str-to-dma s dst =
    let b = string-to-bytes s in
    let n = bytes-len b in
    let _ = copy-bytes-to-dma b 0 dst n in
    wrapping-i64-to-u32 (nat-to-i64 n)

  #[no-alloc]
  hot-loop :: I64 -> U32 -> I64 -> I64 -> I64 -> U32 -> I64 -> U32 -> I64 -> U32 -> U32 -> U32 -> U64 ->{MVar} U64
  hot-loop rx rx-len hdrs tx m-addr m-len t-addr t-len h-addr h-len i limit acc =
    if ge-u32 i limit then acc
    else
      let nreq = h1-serialize-request-dma tx 0 1024 m-addr m-len t-addr t-len h-addr h-len 443 443 (eq-u32 0 0) 0 0 0 0 in
      let rv = h1-parse-response-dma rx rx-len hdrs 64 (eq-u32 0 1) in
      if ne-u8 rv.respv-status h1-ok then 0
      else if gt-u32 nreq 1024 then 0
      else
        let next-acc = wrapping-add-u64 acc (wrapping-add-u64 (u32-to-u64 nreq) (u32-to-u64 rv.respv-consumed)) in
        hot-loop rx rx-len hdrs tx m-addr m-len t-addr t-len h-addr h-len (wrapping-add-u32 i 1) limit next-acc

  main :: Unit ->{IO, MVar} Int
  main _ =
    let dma = engine-dma-alloc 32768 4096 in
    if eq-u64 dma 0 then 99
    else
      let slab = wrapping-u64-to-i64 dma in
      let rx = slab in
      let tx = wrapping-add-i64 slab 4096 in
      let hdrs = wrapping-add-i64 slab 8192 in
      let m-addr = wrapping-add-i64 slab 12288 in
      let t-addr = wrapping-add-i64 slab 12416 in
      let h-addr = wrapping-add-i64 slab 12544 in
      let rx-len = copy-str-to-dma "HTTP/1.1 200 OK\r\nDate: Fri, 28 Nov 2025 14:00:00 GMT\r\nServer: cinch/1.0\r\nContent-Type: application/json\r\nContent-Length: 128\r\nConnection: keep-alive\r\n\r\n" rx in
      let m-len = copy-str-to-dma "GET" m-addr in
      let t-len = copy-str-to-dma "/api/v1/users" t-addr in
      let h-len = copy-str-to-dma "api.cinch.dev" h-addr in
      let _rst = engine-thread-counters-reset () in
      let sum = hot-loop rx rx-len hdrs tx m-addr m-len t-addr t-len h-addr h-len 0 20000 0 in
      let allocs = engine-thread-alloc-count () in
      let atomic-rcs = engine-thread-atomic-rc-count () in
      let _free = engine-dma-free dma 32768 in
      if eq-u64 sum 0 then 1
      else if ne-u64 allocs 0 then 2
      else if ne-u64 atomic-rcs 0 then 3
      else 0
"#;
    build_and_run_leak_checked("zero-alloc-hot-loop", src, 0);
}
