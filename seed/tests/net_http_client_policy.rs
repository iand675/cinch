//! Integration, security-policy, RFC 9110 redirect, SSRF IPv4/IPv6 CIDR,
//! retry/timeout/zip-bomb guard, and zero-allocation / zero-atomic-RC /
//! leak-checked HTTP/2 client-to-server in-memory exchange tests for
//! `Net.Http.Client.Policy` and `Net.Http.V2.Conn` (client role).
//!
//! Routed through `common::drive_with_profile_opts` so the exact same suite
//! runs against both the Rust seed and the Stage 3 self-hosted compiler.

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
        "cinch-net-http-client-policy-{tag}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn build_and_run_leak_checked(tag: &str, src: &str, expected_code: i32) -> (String, String) {
    let dir = fresh_dir(tag);
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    let exe = dir.join(format!("hc-policy-{tag}"));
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
// 1. Manifest registration & compile-time #[no-alloc] audit
// =========================================================================

#[test]
fn net_http_client_policy_manifest_and_no_alloc_audit() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/.cinchpkg");
    let entry = pkg
        .modules
        .iter()
        .find(|m| m.name == "Net.Http.Client.Policy")
        .expect("Net.Http.Client.Policy missing from seed/prelude/.cinchpkg modules");
    assert_eq!(entry.path, "Net/Http/Client/Policy.cinch");

    let pos_types = pkg.order.iter().position(|n| n == "Net.Http.Types").unwrap();
    let pos_srv = pkg.order.iter().position(|n| n == "Net.Http.Server").unwrap();
    let pos_pol = pkg
        .order
        .iter()
        .position(|n| n == "Net.Http.Client.Policy")
        .expect("Net.Http.Client.Policy missing from seed/prelude/.cinchpkg order");
    assert!(pos_types < pos_pol);
    assert_eq!(pos_pol, pos_srv + 1, "expected Net.Http.Client.Policy right next to Net.Http.Server");

    let dir = fresh_dir("no-alloc-audit");
    std::fs::write(
        dir.join("Main.cinch"),
        r#"
module Main where
  import Data.Bool
  import Data.Machine
  import Net.Http.Types
  import Net.Http.Client.Policy
  import Net.Http.V2.Conn

  #[no-alloc]
  audit-policy-and-h2-client :: H2Conn -> I64 -> I64 ->{MVar} U64
  audit-policy-and-h2-client conn buf tx =
    let ip = ssrf-ipv4-from-octets 169 254 169 254 in
    let b4 = ssrf-ipv4-is-blocked (ssrf-policy-default ()) ip in
    let b6 = ssrf-ipv6-is-blocked (ssrf-policy-default ()) 0 (bit-or-u64 0x0000FFFF00000000 (u32-to-u64 ip)) in
    let m1 = client-redirect-rewrite-method 303 method-code-post in
    let d1 = client-redirect-drops-body 307 method-code-post in
    let st = client-should-strip-known-header (redirect-policy-default ()) (eq-u32 0 1) hdr-authorization in
    let rt = client-should-retry (retry-policy-default ()) method-code-post 503 (eq-u32 0 0) 0 in
    let bk = client-retry-backoff-ns (retry-policy-default ()) 2 42 in
    let rm = client-remaining-budget-ns 1000000 400000 200000 in
    let dc = client-check-decompress-bounds (decompress-policy-default ()) 1024 4096 in
    let pw = h2-conn-write-client-preface conn tx 0 256 in
    let sid = h2-conn-next-client-stream-id conn in
    let rq = h2-conn-send-request conn sid method-code-get buf 4 buf 8 buf 1 buf 0 buf 0 (eq-u32 0 0) tx 0 256 in
    let dt = h2-conn-send-request-data conn sid buf 4 (eq-u32 0 0) tx 0 256 in
    let f0 = if b4 then (1 :: U64) else 0 in
    let f1 = if b6 then (1 :: U64) else 0 in
    let f2 = if d1 then (1 :: U64) else 0 in
    let f3 = if st then (1 :: U64) else 0 in
    let f4 = if rt then (1 :: U64) else 0 in
    let f5 = if dc then (1 :: U64) else 0 in
    let fl = wrapping-add-u64 (wrapping-add-u64 (wrapping-add-u64 f0 f1) (wrapping-add-u64 f2 f3)) (wrapping-add-u64 f4 (wrapping-add-u64 f5 (u8-to-u64 m1))) in
    wrapping-add-u64 fl (wrapping-add-u64 (wrapping-add-u64 bk rm) (u32-to-u64 (wrapping-add-u32 pw.wr-tx-pos (wrapping-add-u32 rq.wr-tx-pos dt.wr-tx-pos))))

  main :: Int
  main = 0
"#,
    )
    .expect("write Main.cinch");

    let opts = DriverOptions::default();
    let res = common::drive_with_profile_opts(
        Mode::Check,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        None,
        &TargetProfile::native(),
        &opts,
    );
    let _ = std::fs::remove_dir_all(&dir);
    assert!(res.is_ok(), "no-alloc audit failed: {:?}", res.err());
}

// =========================================================================
// 2. Redirect Policy (RFC 9110 §15.4), URL Resolution & Origin Security
// =========================================================================

#[test]
fn redirect_policy_rfc9110_origin_resolution_and_security() {
    let src = r#"
module Main where
  import Data.Bool
  import Data.Machine
  import Data.Option
  import Data.String
  import Net.Http.Types
  import Net.Http.Client.Policy

  str-eq :: String -> String -> Bool
  str-eq a b = eq-i64 (string-compare a b) 0

  expect-url :: Option ClientUrl -> String -> Bool
  expect-url opt expected = case opt of
    None -> False
    Some u -> str-eq (client-url-to-string u) expected

  main :: Int
  main =
    let rdef = redirect-policy-default () in
    let sdef = ssrf-policy-default () in
    -- 1. Pure RFC 9110 §15.4 method & body rewrite rules
    let ok-s301 = (
      eq-u8 (client-redirect-rewrite-method 301 method-code-post) method-code-get
        && client-redirect-drops-body 301 method-code-post
        && eq-u8 (client-redirect-rewrite-method 301 method-code-put) method-code-put
        && not (client-redirect-drops-body 301 method-code-put)
        && eq-u8 (client-redirect-rewrite-method 301 method-code-delete) method-code-delete) in
    let ok-s302 = (
      eq-u8 (client-redirect-rewrite-method 302 method-code-post) method-code-get
        && client-redirect-drops-body 302 method-code-post
        && eq-u8 (client-redirect-rewrite-method 302 method-code-head) method-code-head
        && not (client-redirect-drops-body 302 method-code-head)) in
    let ok-s303 = (
      eq-u8 (client-redirect-rewrite-method 303 method-code-post) method-code-get
        && client-redirect-drops-body 303 method-code-post
        && eq-u8 (client-redirect-rewrite-method 303 method-code-put) method-code-get
        && client-redirect-drops-body 303 method-code-put
        && eq-u8 (client-redirect-rewrite-method 303 method-code-delete) method-code-get
        && client-redirect-drops-body 303 method-code-delete
        && eq-u8 (client-redirect-rewrite-method 303 method-code-head) method-code-head
        && not (client-redirect-drops-body 303 method-code-head)
        && eq-u8 (client-redirect-rewrite-method 303 method-code-get) method-code-get
        && not (client-redirect-drops-body 303 method-code-get)) in
    let ok-s307-s308 = (
      eq-u8 (client-redirect-rewrite-method 307 method-code-post) method-code-post
        && not (client-redirect-drops-body 307 method-code-post)
        && eq-u8 (client-redirect-rewrite-method 308 method-code-post) method-code-post
        && not (client-redirect-drops-body 308 method-code-post)
        && eq-u8 (client-redirect-rewrite-method 308 method-code-patch) method-code-patch
        && not (client-redirect-drops-body 308 method-code-patch)) in

    -- 2. Origin equality & cross-origin sensitive header stripping
    let ok-origin = (
      client-same-origin "http" "Example.COM" 80 "HTTP" "example.com" 0
        && client-same-origin "https" "api.example.com" 0 "HTTPS" "API.EXAMPLE.COM" 443
        && not (client-same-origin "http" "example.com" 80 "https" "example.com" 443)
        && not (client-same-origin "https" "example.com" 443 "https" "example.com" 8443)
        && not (client-same-origin "https" "a.example.com" 443 "https" "b.example.com" 443)) in

    let ok-strip = (
      client-should-strip-header rdef False "Authorization"
        && client-should-strip-header rdef False "proxy-authorization"
        && client-should-strip-header rdef False "COOKIE"
        && not (client-should-strip-header rdef False "Accept")
        && not (client-should-strip-header rdef True "Authorization")
        && not (client-should-strip-header rdef True "Cookie")
        && client-should-strip-known-header rdef False hdr-authorization
        && client-should-strip-known-header rdef False hdr-proxy-authorization
        && client-should-strip-known-header rdef False hdr-cookie
        && not (client-should-strip-known-header rdef False hdr-user-agent)
        && not (client-should-strip-known-header rdef True hdr-cookie)) in

    -- 3. Relative & absolute Location resolution + dangerous scheme & CRLF rejection
    let base-opt = client-parse-url "https://Example.COM:443/api/v1/items?page=1#top" in
    let ok-resolve = (
      case base-opt of
        None -> False
        Some base ->
          str-eq (client-url-to-string base) "https://example.com/api/v1/items?page=1"
            && expect-url (client-resolve-location base "/v2/docs?k=1") "https://example.com/v2/docs?k=1"
            && expect-url (client-resolve-location base "//cdn.example.org/a/b.png") "https://cdn.example.org/a/b.png"
            && expect-url (client-resolve-location base "sub/child") "https://example.com/api/v1/sub/child"
            && expect-url (client-resolve-location base "../v2/other?q=9") "https://example.com/api/v2/other?q=9"
            && expect-url (client-resolve-location base "?page=2") "https://example.com/api/v1/items?page=2"
            && expect-url (client-resolve-location base "http://other.example.net:8080/x") "http://other.example.net:8080/x"
            && (case client-resolve-location base "file:///etc/passwd" of None -> True; Some _ -> False)
            && (case client-resolve-location base "gopher://127.0.0.1:6379/_INFO" of None -> True; Some _ -> False)
            && (case client-resolve-location base "javascript:alert(1)" of None -> True; Some _ -> False)
            && (case client-resolve-location base "https://example.com/ok\r\nX-Injected: evil" of None -> True; Some _ -> False)
            && (case client-resolve-location base "https://example.com/ok\nBad: 1" of None -> True; Some _ -> False)
            && (case client-resolve-location base "" of None -> True; Some _ -> False)) in

    -- 4. End-to-end client-step-redirect checks (downgrade, max hops, same-origin, SSRF, loop)
    let ok-step = (
      case base-opt of
        None -> False
        Some base ->
          -- 303 cross-origin: follows, rewrites POST->GET, drops body, strips sensitive headers
          let r-cross = client-step-redirect rdef sdef base method-code-post 303 "https://cdn.example.org/done" 0 in
          -- https -> http downgrade blocked by default
          let r-down = client-step-redirect rdef sdef base method-code-get 302 "http://example.com/insecure" 0 in
          -- https -> http allowed when explicitly configured
          let allow-down = redirect-policy-with-https-downgrade rdef True in
          let r-down-ok = client-step-redirect allow-down sdef base method-code-get 302 "http://example.com/insecure" 0 in
          -- SameOriginOnly blocks cross-origin redirect
          let r-same-blk = client-step-redirect (redirect-policy-same-origin ()) sdef base method-code-get 302 "https://other.example.org/x" 0 in
          -- RedirectOff stops without error
          let r-off = client-step-redirect (redirect-policy-off ()) sdef base method-code-get 302 "/next" 0 in
          -- Max hops exceeded (hops-done == 10 >= 10)
          let r-hops = client-step-redirect rdef sdef base method-code-get 302 "/next" 10 in
          -- SSRF redirect to cloud metadata & userinfo bypass `https://public.example@169.254.169.254/`
          let r-ssrf-meta = client-step-redirect rdef sdef base method-code-get 302 "https://169.254.169.254/latest/meta-data/" 0 in
          let r-ssrf-uinfo = client-step-redirect rdef sdef base method-code-get 302 "https://example.com@127.0.0.1/admin" 0 in
          let r-ssrf-v6map = client-step-redirect rdef sdef base method-code-get 302 "https://[::ffff:169.254.169.254]/meta" 0 in
          -- Bad Location (CRLF & gopher://)
          let r-bad-crlf = client-step-redirect rdef sdef base method-code-get 302 "/ok\r\nEvil: 1" 0 in
          let r-bad-scheme = client-step-redirect rdef sdef base method-code-get 302 "gopher://example.com/" 0 in
          -- Loop detection via client-url-eq
          let r-self = client-step-redirect rdef sdef base method-code-get 307 "/api/v1/items?page=1" 0 in
          let is-loop = case r-self.ro-next-url of None -> False; Some u -> client-url-eq base u in
          redirect-decision-eq r-cross.ro-decision RedirectFollow
            && eq-u8 r-cross.ro-next-method method-code-get
            && r-cross.ro-drop-body
            && not r-cross.ro-same-origin
            && r-cross.ro-strip-sensitive
            && redirect-decision-eq r-down.ro-decision RedirectErrorDowngrade
            && redirect-decision-eq r-down-ok.ro-decision RedirectFollow
            && redirect-decision-eq r-same-blk.ro-decision RedirectErrorCrossOriginBlocked
            && redirect-decision-eq r-off.ro-decision RedirectStop
            && redirect-decision-eq r-hops.ro-decision RedirectErrorTooManyHops
            && redirect-decision-eq r-ssrf-meta.ro-decision RedirectErrorSsrfBlocked
            && redirect-decision-eq r-ssrf-uinfo.ro-decision RedirectErrorSsrfBlocked
            && redirect-decision-eq r-ssrf-v6map.ro-decision RedirectErrorSsrfBlocked
            && redirect-decision-eq r-bad-crlf.ro-decision RedirectErrorBadLocation
            && redirect-decision-eq r-bad-scheme.ro-decision RedirectErrorBadLocation
            && is-loop) in

    if not ok-s301 then 10
    else if not ok-s302 then 11
    else if not ok-s303 then 12
    else if not ok-s307-s308 then 13
    else if not ok-origin then 14
    else if not ok-strip then 15
    else if not ok-resolve then 16
    else if not ok-step then 17
    else 0
"#;
    build_and_run_leak_checked("redirect-policy", src, 0);
}

// =========================================================================
// 3. SSRF IPv4, IPv6, IPv4-Mapped Bypass & Host Guard
// =========================================================================

#[test]
fn ssrf_ipv4_ipv6_and_host_guard() {
    let src = r#"
module Main where
  import Data.Bool
  import Data.Machine
  import Net.Http.Client.Policy

  main :: Int
  main =
    let def = ssrf-policy-default () in
    let lo = ssrf-policy-allow-loopback () in
    let perm = ssrf-policy-permissive () in

    -- 1. IPv4 CIDR blocks under default policy
    let ok-v4-blocked = (
      ssrf-ipv4-is-blocked def (ssrf-ipv4-from-octets 127 0 0 1)
        && ssrf-ipv4-is-blocked def (ssrf-ipv4-from-octets 127 255 255 254)
        && ssrf-ipv4-is-blocked def (ssrf-ipv4-from-octets 10 0 0 1)
        && ssrf-ipv4-is-blocked def (ssrf-ipv4-from-octets 172 16 0 1)
        && ssrf-ipv4-is-blocked def (ssrf-ipv4-from-octets 172 31 255 255)
        && ssrf-ipv4-is-blocked def (ssrf-ipv4-from-octets 192 168 1 1)
        && ssrf-ipv4-is-blocked def (ssrf-ipv4-from-octets 169 254 169 254)
        && ssrf-ipv4-is-blocked def (ssrf-ipv4-from-octets 100 64 0 1)
        && ssrf-ipv4-is-blocked def (ssrf-ipv4-from-octets 100 127 255 254)
        && ssrf-ipv4-is-blocked def (ssrf-ipv4-from-octets 0 0 0 0)
        && ssrf-ipv4-is-blocked def (ssrf-ipv4-from-octets 224 0 0 1)
        && ssrf-ipv4-is-blocked def (ssrf-ipv4-from-octets 240 0 0 1)
        && ssrf-ipv4-is-blocked def (ssrf-ipv4-from-octets 255 255 255 255)) in

    -- 2. Public IPv4 allowed under default policy (including exact CIDR boundaries)
    let ok-v4-allowed = (
      not (ssrf-ipv4-is-blocked def (ssrf-ipv4-from-octets 1 1 1 1))
        && not (ssrf-ipv4-is-blocked def (ssrf-ipv4-from-octets 8 8 8 8))
        && not (ssrf-ipv4-is-blocked def (ssrf-ipv4-from-octets 93 184 216 34))
        && not (ssrf-ipv4-is-blocked def (ssrf-ipv4-from-octets 172 15 255 255))
        && not (ssrf-ipv4-is-blocked def (ssrf-ipv4-from-octets 172 32 0 1))
        && not (ssrf-ipv4-is-blocked def (ssrf-ipv4-from-octets 100 63 255 255))
        && not (ssrf-ipv4-is-blocked def (ssrf-ipv4-from-octets 100 128 0 1))) in

    -- 3. IPv6 CIDR + IPv4-mapped `::ffff:0:0/96` unwrapping (raw U64 halves)
    let meta-v4 = ssrf-ipv4-from-octets 169 254 169 254 in
    let lo-v4 = ssrf-ipv4-from-octets 127 0 0 1 in
    let pub-v4 = ssrf-ipv4-from-octets 1 1 1 1 in
    let ok-v6-raw = (
      ssrf-ipv6-is-blocked def 0 0                                                           -- ::
        && ssrf-ipv6-is-blocked def 0 1                                                      -- ::1
        && ssrf-ipv6-is-blocked def 0xFC00000000000000 1                                     -- fc00::1
        && ssrf-ipv6-is-blocked def 0xFD12345600000000 1                                     -- fd12:3456::1
        && ssrf-ipv6-is-blocked def 0xFE80000000000000 1                                     -- fe80::1
        && ssrf-ipv6-is-blocked def 0xFF02000000000000 1                                     -- ff02::1
        && ssrf-ipv6-is-blocked def 0 (bit-or-u64 0x0000FFFF00000000 (u32-to-u64 lo-v4))     -- ::ffff:127.0.0.1
        && ssrf-ipv6-is-blocked def 0 (bit-or-u64 0x0000FFFF00000000 (u32-to-u64 meta-v4))   -- ::ffff:169.254.169.254
        && not (ssrf-ipv6-is-blocked def 0 (bit-or-u64 0x0000FFFF00000000 (u32-to-u64 pub-v4)))
        && not (ssrf-ipv6-is-blocked def 0x2606470047000000 0x1111)) in

    -- 4. String host & IP literal checks (including IPv4-mapped IPv6 bypass strings!)
    let ok-hosts-def = (
      not (ssrf-check-host-ip def "127.0.0.1")
        && not (ssrf-check-host-ip def "169.254.169.254")
        && not (ssrf-check-host-ip def "10.0.0.1")
        && not (ssrf-check-host-ip def "192.168.0.1")
        && not (ssrf-check-host-ip def "::1")
        && not (ssrf-check-host-ip def "[::1]")
        && not (ssrf-check-host-ip def "[fc00::1]")
        && not (ssrf-check-host-ip def "[fe80::1%eth0]")
        && not (ssrf-check-host-ip def "::ffff:127.0.0.1")
        && not (ssrf-check-host-ip def "[::ffff:127.0.0.1]")
        && not (ssrf-check-host-ip def "::ffff:169.254.169.254")
        && not (ssrf-check-host-ip def "[::ffff:a9fe:a9fe]")
        && not (ssrf-check-host-ip def "localhost")
        && not (ssrf-check-host-ip def "LOCALHOST.")
        && not (ssrf-check-host-ip def "api.localhost")
        && not (ssrf-check-host-ip def "metadata.google.internal")
        && not (ssrf-check-host-ip def "metadata.goog")
        && not (ssrf-check-host-ip def "2130706433")
        && not (ssrf-check-host-ip def "0x7f000001")
        && not (ssrf-check-host-ip def "127.1")
        && ssrf-check-host-ip def "1.1.1.1"
        && ssrf-check-host-ip def "[::ffff:1.1.1.1]"
        && ssrf-check-host-ip def "[2606:4700:4700::1111]"
        && ssrf-check-host-ip def "example.com") in

    -- 5. Loopback-allowed & permissive presets
    let ok-presets = (
      ssrf-check-host-ip lo "127.0.0.1"
        && ssrf-check-host-ip lo "[::1]"
        && ssrf-check-host-ip lo "::ffff:127.0.0.1"
        && ssrf-check-host-ip lo "localhost"
        && not (ssrf-check-host-ip lo "169.254.169.254")
        && not (ssrf-check-host-ip lo "::ffff:169.254.169.254")
        && not (ssrf-check-host-ip lo "10.0.0.1")
        && not (ssrf-check-host-ip lo "metadata.google.internal")
        && ssrf-check-host-ip perm "127.0.0.1"
        && ssrf-check-host-ip perm "169.254.169.254"
        && ssrf-check-host-ip perm "::ffff:169.254.169.254") in

    if not ok-v4-blocked then 20
    else if not ok-v4-allowed then 21
    else if not ok-v6-raw then 22
    else if not ok-hosts-def then 23
    else if not ok-presets then 24
    else 0
"#;
    build_and_run_leak_checked("ssrf-guard", src, 0);
}

// =========================================================================
// 4. Retry Policy, Timeout Budget Clamping & Zip-Bomb Decompression Guard
// =========================================================================

#[test]
fn retry_timeouts_and_decompress_bounds() {
    let src = r#"
module Main where
  import Data.Bool
  import Data.Machine
  import Data.Option
  import Net.Http.Types
  import Net.Http.Client.Policy

  main :: Int
  main =
    let def = retry-policy-default () in
    let allow-post = retry-policy-with-allow-non-idempotent def True in

    -- 1. Method idempotency & retry safety
    let ok-idemp = (
      client-method-is-idempotent method-code-get
        && client-method-is-idempotent method-code-head
        && client-method-is-idempotent method-code-put
        && client-method-is-idempotent method-code-delete
        && client-method-is-idempotent method-code-options
        && client-method-is-idempotent method-code-trace
        && not (client-method-is-idempotent method-code-post)
        && not (client-method-is-idempotent method-code-patch)
        && not (client-method-is-idempotent method-code-connect)
        && not (client-method-is-idempotent method-code-custom)) in

    let ok-retry = (
      -- NEVER retries sent POST/PATCH under default policy
      not (client-should-retry def method-code-post 503 True 0)
        && not (client-should-retry def method-code-post 429 True 0)
        && not (client-should-retry def method-code-post 0 True 0)
        && not (client-should-retry def method-code-patch 502 True 0)
        -- Allows unsent POST transport failure (bytes-sent-on-wire == False)
        && client-should-retry def method-code-post 0 False 0
        -- Explicit opt-in allows sent POST retry
        && client-should-retry allow-post method-code-post 503 True 0
        -- Retries idempotent methods on 408/429/500/502/503/504 up to max-retries (3)
        && client-should-retry def method-code-get 408 True 0
        && client-should-retry def method-code-get 429 True 1
        && client-should-retry def method-code-put 503 True 2
        && client-should-retry def method-code-delete 504 True 0
        && not (client-should-retry def method-code-get 503 True 3)
        && not (client-should-retry def method-code-get 404 True 0)
        && not (client-should-retry def method-code-get 400 True 0)
        && not (client-should-retry (retry-policy-none ()) method-code-get 503 True 0)) in

    -- 2. Bounded exponential backoff + Retry-After parsing
    let b0 = client-retry-backoff-ns def 0 12345 in
    let b1 = client-retry-backoff-ns def 1 12345 in
    let b2 = client-retry-backoff-ns def 2 99999 in
    let b255 = client-retry-backoff-ns def 255 777 in
    let ok-backoff = (
      ge-u64 b0 50000000 && le-u64 b0 100000000
        && ge-u64 b1 100000000 && le-u64 b1 200000000
        && ge-u64 b2 200000000 && le-u64 b2 400000000
        && le-u64 b255 def.retry-max-backoff-ns
        && eq-u64 b0 (client-retry-backoff-ns def 0 12345)) in

    let ok-ra = (
      (case client-parse-retry-after-secs "0" 10000000000 of Some v -> eq-u64 v 0; None -> False)
        && (case client-parse-retry-after-secs "  5 " 10000000000 of Some v -> eq-u64 v 5000000000; None -> False)
        && (case client-parse-retry-after-secs "120" 10000000000 of Some v -> eq-u64 v 10000000000; None -> False)
        && (case client-parse-retry-after-secs "99999999999999999999999" 10000000000 of Some v -> eq-u64 v 10000000000; None -> False)
        && (case client-parse-retry-after-secs "" 10000000000 of None -> True; Some _ -> False)
        && (case client-parse-retry-after-secs "-5" 10000000000 of None -> True; Some _ -> False)
        && (case client-parse-retry-after-secs "Wed, 21 Oct 2026" 10000000000 of None -> True; Some _ -> False)) in

    -- 3. Timeout budget clamping (no underflow!)
    let tdef = client-timeouts-default () in
    let ok-timeout = (
      eq-u64 tdef.ct-total-ns 60000000000
        && eq-u64 (client-remaining-budget-ns 1000 400 300) 300
        && eq-u64 (client-remaining-budget-ns 1000 850 300) 150
        && eq-u64 (client-remaining-budget-ns 1000 1000 300) 0
        && eq-u64 (client-remaining-budget-ns 1000 1500 300) 0
        && eq-u64 (client-phase-deadline-ns 1000 850 300) 1000) in

    -- 4. Bounded decompression guard (zip-bomb defense)
    let dp = decompress-policy-default () in
    let ok-decomp = (
      client-check-decompress-bounds dp 1000 100000           -- exact 100x allowed
        && not (client-check-decompress-bounds dp 1000 100001) -- 100.001x zip bomb blocked
        && not (client-check-decompress-bounds dp 0 1)         -- non-empty from 0 compressed blocked
        && client-check-decompress-bounds dp 0 0               -- empty from empty allowed
        && client-check-decompress-bounds dp 200000 16777216   -- exact 16 MiB cap allowed
        && not (client-check-decompress-bounds dp 16777217 16777217)) in -- > 16 MiB blocked

    if not ok-idemp then 30
    else if not ok-retry then 31
    else if not ok-backoff then 32
    else if not ok-ra then 33
    else if not ok-timeout then 34
    else if not ok-decomp then 35
    else 0
"#;
    build_and_run_leak_checked("retry-timeout-decomp", src, 0);
}

// =========================================================================
// 5. Full In-Memory HTTP/2 Client <-> Server Exchange (Zero-Alloc, Zero-RC)
// =========================================================================

#[test]
fn h2_client_server_in_memory_exchange_zero_alloc_zero_atomic_rc() {
    let src = r#"
module Main where
  import Data.Bool
  import Data.Machine
  import Data.String
  import Engine.Types
  import Net.Http.Types
  import Net.Http.Hpack.Codec
  import Net.Http.V2.Frame
  import Net.Http.V2.Stream
  import Net.Http.V2.Conn
  import Prim.Atomic

  copy-str-to-dma :: String -> I64 ->{MVar} U32
  copy-str-to-dma s dst =
    let n = string-byte-length-i64 s in
    let _ = copy-str-loop s dst 0 n in
    wrapping-i64-to-u32 n

  copy-str-loop :: String -> I64 -> I64 -> I64 ->{MVar} Unit
  copy-str-loop s dst i len =
    if ge-i64 i len then ()
    else
      let _ = raw-store-u8 (wrapping-add-i64 dst i) (string-get-u8-at s i) in
      copy-str-loop s dst (wrapping-add-i64 i 1) len

  #[no-alloc]
  dma-eq :: I64 -> I64 -> U32 ->{MVar} Bool
  dma-eq a b len =
    if eq-u32 len 0 then eq-u32 0 0
    else if eq-u8 (raw-load-u8 a) (raw-load-u8 b) then
      dma-eq (wrapping-add-i64 a 1) (wrapping-add-i64 b 1) (wrapping-sub-u32 len 1)
    else eq-u32 0 1

  -- Zero-alloc steady-state loop: 100 rounds x 3 concurrent streams (1 GET w/ extra headers,
  -- 1 POST w/ multi-chunk DATA body, 1 DELETE reset by server) between real client & server H2Conns!
  #[no-alloc]
  run-h2-exchange-loop
    :: H2Conn -> H2Conn
    -> I64 -> I64 -> I64
    -> I64 -> U32 -> I64 -> U32 -> I64 -> U32 -> I64 -> U32 -> I64 -> U32
    -> I64 -> U32 -> I64
    -> I64 -> U32 -> I64 -> U32 -> I64 -> U32
    -> U32 -> U32
    ->{MVar} U32
  run-h2-exchange-loop cli srv c2s s2c ack sch-a sch-l auth-a auth-l p1-a p1-l p2-a p2-l p3-a p3-l htxt-a htxt-l hpairs-a b1-a b1-l b2-a b2-l rb-a rb-l iter limit =
    if ge-u32 iter limit then iter
    else
      -- Allocate 3 monotonic odd stream IDs
      let s1 = h2-conn-next-client-stream-id cli in
      let s3 = h2-conn-next-client-stream-id cli in
      let s5 = h2-conn-next-client-stream-id cli in
      if eq-u32 s1 0 then 0
      else if ne-u32 s3 (wrapping-add-u32 s1 2) then 0
      else if ne-u32 s5 (wrapping-add-u32 s3 2) then 0
      else
        -- Client sends multiplexed requests on s1 (GET + 2 headers), s3 (POST + 2 DATA chunks), s5 (DELETE)
        let w1 = h2-conn-send-request cli s1 method-code-get sch-a sch-l auth-a auth-l p1-a p1-l htxt-a htxt-l hpairs-a 2 (eq-u32 0 0) c2s 0 4096 in
        let w2 = h2-conn-send-request cli s3 method-code-post sch-a sch-l auth-a auth-l p2-a p2-l htxt-a htxt-l hpairs-a 0 (eq-u32 0 1) c2s w1.wr-tx-pos 4096 in
        let w3 = h2-conn-send-request-data cli s3 b1-a b1-l (eq-u32 0 1) c2s w2.wr-tx-pos 4096 in
        let w4 = h2-conn-send-request-data cli s3 b2-a b2-l (eq-u32 0 0) c2s w3.wr-tx-pos 4096 in
        let w5 = h2-conn-send-request cli s5 method-code-delete sch-a sch-l auth-a auth-l p3-a p3-l htxt-a htxt-l hpairs-a 0 (eq-u32 0 0) c2s w4.wr-tx-pos 4096 in
        if ne-u32 w1.wr-error h2-err-no-error then 0
        else if ne-u32 w2.wr-error h2-err-no-error then 0
        else if ne-u32 w3.wr-bytes-sent b1-l then 0
        else if ne-u32 w4.wr-bytes-sent b2-l then 0
        else if ne-u32 w5.wr-error h2-err-no-error then 0
        else
          let total-c2s = w5.wr-tx-pos in
          -- Server feeds all 5 client frames!
          let sf1 = h2-conn-feed srv c2s 0 total-c2s ack 0 256 in
          let o1 = sf1.fr-consumed in
          let sf2 = h2-conn-feed srv c2s o1 total-c2s ack 0 256 in
          let o2 = wrapping-add-u32 o1 sf2.fr-consumed in
          let sf3 = h2-conn-feed srv c2s o2 total-c2s ack 0 256 in
          let o3 = wrapping-add-u32 o2 sf3.fr-consumed in
          let sf4 = h2-conn-feed srv c2s o3 total-c2s ack 0 256 in
          let o4 = wrapping-add-u32 o3 sf4.fr-consumed in
          let sf5 = h2-conn-feed srv c2s o4 total-c2s ack 0 256 in
          -- Verify decoded header count on s1 (4 pseudo-headers + 2 custom headers = 6) and DATA payloads on s3
          if ne-u32 sf1.fr-status h2-feed-headers-ready then 0
          else if ne-u32 sf1.fr-stream-id s1 then 0
          else if ne-u32 sf1.fr-aux 6 then 0
          else if ne-u32 sf2.fr-status h2-feed-headers-ready then 0
          else if ne-u32 sf3.fr-status h2-feed-data-ready then 0
          else if ne-u32 sf3.fr-aux b1-l then 0
          else if ne-u32 sf4.fr-status h2-feed-data-ready then 0
          else if ne-u32 sf4.fr-aux b2-l then 0
          else if ne-u32 sf5.fr-status h2-feed-headers-ready then 0
          else if ne-u32 (h2-stream-table-active-count (h2-conn-streams srv)) 3 then 0
          else
            -- Server writes:
            --   * Interim 100 Continue HEADERS on s1 (no END_STREAM) + final 200 OK + DATA on s1
            --   * 201 Created + DATA on s3
            --   * RST_STREAM(CANCEL) on s5 (and closes s5 on server)
            let p-h100 = h2-frame-write-header-dma s2c 0 4096 (H2FrameHeader 5 h2-frame-headers h2-flag-end-headers 0 s1) in
            let p-b100 = wrapping-add-i64 s2c (u32-to-i64 p-h100) in
            let _ = raw-store-u8 p-b100 8 in -- literal :status without indexing
            let _ = raw-store-u8 (wrapping-add-i64 p-b100 1) 3 in
            let _ = raw-store-u8 (wrapping-add-i64 p-b100 2) 49 in -- '1'
            let _ = raw-store-u8 (wrapping-add-i64 p-b100 3) 48 in -- '0'
            let _ = raw-store-u8 (wrapping-add-i64 p-b100 4) 48 in -- '0'
            let sr1 = h2-conn-send-response srv s1 200 rb-a rb-l s2c (wrapping-add-u32 p-h100 5) 4096 in
            let sr3 = h2-conn-send-response srv s3 201 rb-a rb-l s2c sr1.wr-tx-pos 4096 in
            let sr5-pos = h2-write-rst-stream-dma s2c sr3.wr-tx-pos 4096 s5 h2-err-cancel in
            let _ = h2-stream-close (h2-conn-streams srv) s5 in
            if ne-u32 sr1.wr-error h2-err-no-error then 0
            else if ne-u32 sr3.wr-error h2-err-no-error then 0
            else
              -- Client feeds all server frames: 100 HEADERS(s1), 200 HEADERS(s1), DATA(s1), 201 HEADERS(s3), DATA(s3), RST_STREAM(s5)
              let cf1 = h2-conn-feed cli s2c 0 sr5-pos ack 0 256 in
              let co1 = cf1.fr-consumed in
              let cf2 = h2-conn-feed cli s2c co1 sr5-pos ack 0 256 in
              let co2 = wrapping-add-u32 co1 cf2.fr-consumed in
              let cf3 = h2-conn-feed cli s2c co2 sr5-pos ack 0 256 in
              let d1-off = h2-conn-last-data-off cli in
              let d1-len = h2-conn-last-data-len cli in
              let d1-es = h2-conn-last-end-stream cli in
              let d1-ok = dma-eq (wrapping-add-i64 s2c (u32-to-i64 d1-off)) rb-a d1-len in
              let co3 = wrapping-add-u32 co2 cf3.fr-consumed in
              let cf4 = h2-conn-feed cli s2c co3 sr5-pos ack 0 256 in
              let co4 = wrapping-add-u32 co3 cf4.fr-consumed in
              let cf5 = h2-conn-feed cli s2c co4 sr5-pos ack 0 256 in
              let d3-es = h2-conn-last-end-stream cli in
              let co5 = wrapping-add-u32 co4 cf5.fr-consumed in
              let cf6 = h2-conn-feed cli s2c co5 sr5-pos ack 0 256 in
              -- Refill client RST & server/client ctrl budgets + replenish send windows for 100 rounds
              let _ = h2-conn-refill-budgets cli 1 2 in
              let _ = h2-conn-refill-budgets srv 1 2 in
              if ne-u32 cf1.fr-status h2-feed-headers-ready then 0
              else if ne-u32 cf2.fr-status h2-feed-headers-ready then 0
              else if ne-u32 cf3.fr-status h2-feed-data-ready then 0
              else if ne-u32 d1-len rb-l then 0
              else if not d1-ok then 0
              else if not d1-es then 0
              else if ne-u32 cf4.fr-status h2-feed-headers-ready then 0
              else if ne-u32 cf5.fr-status h2-feed-data-ready then 0
              else if not d3-es then 0
              else if ne-u32 cf6.fr-status h2-feed-stream-reset then 0
              else if ne-u32 cf6.fr-stream-id s5 then 0
              else if ne-u32 cf6.fr-error h2-err-cancel then 0
              else if ne-u32 (h2-stream-table-active-count (h2-conn-streams cli)) 0 then 0
              else if ne-u32 (h2-stream-table-active-count (h2-conn-streams srv)) 0 then 0
              else
                run-h2-exchange-loop cli srv c2s s2c ack sch-a sch-l auth-a auth-l p1-a p1-l p2-a p2-l p3-a p3-l htxt-a htxt-l hpairs-a b1-a b1-l b2-a b2-l rb-a rb-l (wrapping-add-u32 iter 1) limit

  main :: Unit ->{IO, MVar} Int
  main _ =
    let cli = h2-conn-new h2-role-client 32 in
    let srv = h2-conn-new h2-role-server 32 in
    let dma = engine-dma-alloc 32768 4096 in
    if not (h2-conn-valid cli) || not (h2-conn-valid srv) || eq-u64 dma 0 then 99
    else
      let c2s = wrapping-u64-to-i64 dma in
      let s2c = wrapping-add-i64 c2s 8192 in
      let ack = wrapping-add-i64 s2c 8192 in
      let str-pool = wrapping-add-i64 ack 1024 in
      let sch-a = str-pool in
      let sch-l = copy-str-to-dma "https" sch-a in
      let auth-a = wrapping-add-i64 str-pool 64 in
      let auth-l = copy-str-to-dma "api.cinch.dev" auth-a in
      let p1-a = wrapping-add-i64 str-pool 128 in
      let p1-l = copy-str-to-dma "/hello" p1-a in
      let p2-a = wrapping-add-i64 str-pool 192 in
      let p2-l = copy-str-to-dma "/upload" p2-a in
      let p3-a = wrapping-add-i64 str-pool 256 in
      let p3-l = copy-str-to-dma "/item/5" p3-a in
      let b1-a = wrapping-add-i64 str-pool 320 in
      let b1-l = copy-str-to-dma "chunk-one-" b1-a in
      let b2-a = wrapping-add-i64 str-pool 384 in
      let b2-l = copy-str-to-dma "chunk-two" b2-a in
      let rb-a = wrapping-add-i64 str-pool 448 in
      let rb-l = copy-str-to-dma "ok-from-h2-server" rb-a in

      -- Extra headers text buffer & 2 contiguous 20-byte HeaderPairs:
      --   0: `x-client: cinch`
      --   1: `authorization: Bearer secret` (encoded Never-Indexed by HPACK auto mode!)
      let htxt-a = wrapping-add-i64 str-pool 512 in
      let htxt-l = copy-str-to-dma "x-clientcinchauthorizationBearer secret" htxt-a in
      let hpairs-a = wrapping-add-i64 str-pool 1024 in
      let _ = hpack-header-write-at hpairs-a 0 (HpackHeader hdr-unknown 0 0 0 8 8 5) in
      let _ = hpack-header-write-at hpairs-a 1 (HpackHeader hdr-authorization 0 0 13 13 26 13) in

      -- 1. Handshake: Client emits 24-byte preface + 4-entry SETTINGS (57 bytes)
      let pw = h2-conn-write-client-preface cli c2s 0 4096 in
      let sh0 = h2-conn-feed srv c2s 0 pw.wr-tx-pos s2c 0 4096 in
      let sh1 = h2-conn-feed srv c2s sh0.fr-consumed pw.wr-tx-pos s2c 0 4096 in
      let sp1 = h2-conn-write-initial-settings srv s2c sh1.fr-tx-pos 4096 in
      let ch0 = h2-conn-feed cli s2c 0 sp1 ack 0 512 in
      let ch1 = h2-conn-feed cli s2c ch0.fr-consumed sp1 ack 0 512 in
      let sh2 = h2-conn-feed srv ack 0 ch1.fr-tx-pos s2c 0 512 in
      let ok-hs = (
        eq-u32 pw.wr-error h2-err-no-error
          && eq-u32 pw.wr-bytes-sent 57
          && eq-u32 sh0.fr-status h2-feed-ok && eq-u32 sh0.fr-consumed 24
          && eq-u32 sh1.fr-status h2-feed-ok
          && eq-u32 ch0.fr-status h2-feed-ok
          && eq-u32 ch1.fr-status h2-feed-ok
          && eq-u32 sh2.fr-status h2-feed-ok
          && eq-u8 (h2-conn-state cli) h2-conn-open
          && eq-u8 (h2-conn-state srv) h2-conn-open) in

      -- 2. Steady-state zero-alloc, zero-atomic-RC multiplexed exchange (100 rounds = 300 streams!)
      let _ = engine-thread-counters-reset () in
      let rounds = run-h2-exchange-loop cli srv c2s s2c ack sch-a sch-l auth-a auth-l p1-a p1-l p2-a p2-l p3-a p3-l htxt-a htxt-l hpairs-a b1-a b1-l b2-a b2-l rb-a rb-l 0 100 in
      let allocs = engine-thread-alloc-count () in
      let atomic-rcs = engine-thread-atomic-rc-count () in

      -- 3. Server sends GOAWAY -> client transitions to GOAWAY and refuses all new stream IDs & requests!
      let go-len = h2-write-goaway-dma s2c 0 256 599 h2-err-no-error in
      let cg = h2-conn-feed cli s2c 0 go-len ack 0 256 in
      let refused-sid = h2-conn-next-client-stream-id cli in
      let refused-req = h2-conn-send-request cli 601 method-code-get sch-a sch-l auth-a auth-l p1-a p1-l htxt-a htxt-l hpairs-a 0 True c2s 0 4096 in
      let ok-goaway = (
        eq-u32 cg.fr-status h2-feed-goaway
          && eq-u32 cg.fr-stream-id 599
          && eq-u32 (h2-conn-peer-goaway-sid cli) 599
          && eq-u32 refused-sid 0
          && eq-u32 refused-req.wr-error h2-err-refused-stream) in

      let _ = engine-dma-free dma 32768 in
      let _ = h2-conn-destroy cli in
      let _ = h2-conn-destroy srv in

      if not ok-hs then 40
      else if ne-u32 rounds 100 then 41
      else if ne-u64 allocs 0 then 42
      else if ne-u64 atomic-rcs 0 then 43
      else if not ok-goaway then 44
      else 0
"#;
    build_and_run_leak_checked("h2-client-server-zero-alloc", src, 0);
}
