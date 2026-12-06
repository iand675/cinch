//! Safe-subset TLS 1.2, futureproof version/algorithm/feature policy, RFC 8446 §4.1.3
//! MITM downgrade refutation, and hardware `Net.Tls.Fast` TLS 1.2 record parity test suite.
//!
//! Routed through `common::drive_with_profile_opts` with `CINCH_RC_DEBUG=1 CINCH_LEAK_CHECK=1`
//! (`leaked=0`) so every test runs identically on both the Rust seed and the Stage 3 compiler.

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::{DriverOptions, Mode};
use serde_json::Value;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

fn fixture() -> Value {
    serde_json::from_str(include_str!("fixtures/tls-vectors.json")).unwrap()
}

fn lit(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\r' => out.push_str("\\r"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn fresh_dir(tag: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "cinch-lib-tls-v12-{tag}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn build_and_run_leak_checked(tag: &str, src: &str, expected_code: i32) {
    let dir = fresh_dir(tag);
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    let exe = dir.join(format!("tls12-{tag}"));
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
}

fn cert_preamble() -> String {
    let f = fixture();
    let certs = f["certs"].as_array().unwrap();
    let ed = &certs[0];
    let ec = &certs[1];
    let rsa = &certs[2];
    format!(
        r#"  ed-root :: Bytes
  ed-root = string-to-bytes {ed_root}
  ed-chain :: Bytes
  ed-chain = string-to-bytes {ed_chain}
  ed-key :: Bytes
  ed-key = string-to-bytes {ed_key}

  ec-root :: Bytes
  ec-root = string-to-bytes {ec_root}
  ec-chain :: Bytes
  ec-chain = string-to-bytes {ec_chain}
  ec-key :: Bytes
  ec-key = string-to-bytes {ec_key}

  rsa-root :: Bytes
  rsa-root = string-to-bytes {rsa_root}
  rsa-chain :: Bytes
  rsa-chain = string-to-bytes {rsa_chain}
  rsa-key :: Bytes
  rsa-key = string-to-bytes {rsa_key}

  valid-now :: I64
  valid-now = 1700003600

  pool-from-pem :: Bytes -> CertPool
  pool-from-pem pem = case cert-pool-append-pem cert-pool-new pem of (p, _) -> p

  drive-hs :: TlsClient -> TlsServer -> Bytes -> Nat -> Result TlsError (TlsClient, TlsServer)
  drive-hs cli srv to-srv fuel =
    if fuel == 0 then Err (TlsProtocolError AlertInternalError "handshake loop exceeded fuel")
    else case tls-server-feed srv to-srv of
      Err e -> Err e
      Ok s-out ->
        let srv1 = tls-out-state s-out in
        let to-cli = tls-out-wire s-out in
        if tls-client-handshake-complete cli && tls-server-handshake-complete srv1 then Ok (cli, srv1)
        else case tls-client-feed cli to-cli of
          Err e -> Err e
          Ok c-out ->
            let cli1 = tls-out-state c-out in
            let next-to-srv = tls-out-wire c-out in
            if tls-client-handshake-complete cli1 && tls-server-handshake-complete srv1 then Ok (cli1, srv1)
            else drive-hs cli1 srv1 next-to-srv (if fuel > 0 then fuel - 1 else 0)

  first-fail :: List Bool -> Int -> Int
  first-fail xs i = case xs of
    Nil -> 200
    Cons b rest -> if b then first-fail rest (i + 1) else i
"#,
        ed_root = lit(ed["root_pem"].as_str().unwrap()),
        ed_chain = lit(ed["chain_pem"].as_str().unwrap()),
        ed_key = lit(ed["key_pem"].as_str().unwrap()),
        ec_root = lit(ec["root_pem"].as_str().unwrap()),
        ec_chain = lit(ec["chain_pem"].as_str().unwrap()),
        ec_key = lit(ec["key_pem"].as_str().unwrap()),
        rsa_root = lit(rsa["root_pem"].as_str().unwrap()),
        rsa_chain = lit(rsa["chain_pem"].as_str().unwrap()),
        rsa_key = lit(rsa["key_pem"].as_str().unwrap()),
    )
}

/// 1. Role defaults (`tls-config-client-default`, `tls-config-server-default`, `Net.Http.Server`),
///    TLS 1.3 preference, safe-subset TLS 1.2 fallback matrix across all 3 AEAD cipher families,
///    both curves (X25519, P-256), ECDSA/RSA/Ed25519 certs, multi-record data, and DOWNGRD\x01 canary emission.
#[test]
fn tls12_role_defaults_and_handshake_matrix() {
    let preamble = cert_preamble();
    let src = format!(
        r#"module Main where
  import Crypto.Tls
  import Crypto.X509
  import Data.Bool
  import Data.Bytes
  import Data.Bytes.Build
  import Data.Int
  import Data.List
  import Data.Machine
  import Data.Nat
  import Data.Option
  import Data.Result
  import Data.String
  import Net.Http.Server
  import Text.Sha256

{preamble}

  ver-list-eq :: List TlsVersion -> List TlsVersion -> Bool
  ver-list-eq a b = case (a, b) of
    (Nil, Nil) -> True
    (Cons x xs, Cons y ys) -> tls-version-equal x y && ver-list-eq xs ys
    _ -> False

  bytes-eq :: Bytes -> Bytes -> Bool
  bytes-eq a b = eq-i64 (bytes-compare a b) 0

  make-big-payload :: U64 -> Bytes
  make-big-payload n =
    let unit = string-to-bytes "0123456789abcdef" in
    bytes-repeat n unit

  check-role-defaults :: Bool
  check-role-defaults =
    let http-def = http-server-config-default () in
    let http-dual = http-server-config-with-tls-versions [Tls13, Tls12] http-def in
    ver-list-eq (tls-config-versions tls-config-client-default) [Tls13, Tls12]
      && ver-list-eq (tls-config-versions tls-config-server-default) [Tls13]
      && ver-list-eq (tls-config-versions tls-config-default) [Tls13]
      && ver-list-eq (tls-config-versions tls-config-strict) [Tls13]
      && (tls-config-feature-policy tls-config-strict).fp-min-rsa-bits == 3072
      && (tls-config-feature-policy tls-config-default).fp-min-rsa-bits == 2048
      && ver-list-eq (http-server-config-tls-versions http-def) [Tls13]
      && ver-list-eq (http-server-config-tls-versions http-dual) [Tls13, Tls12]
      && (case tls-version-from-id 771 of Some v -> tls-version-equal v Tls12; None -> False)
      && (case tls-version-from-id 772 of Some v -> tls-version-equal v Tls13; None -> False)
      && (case tls-version-from-id 770 of None -> True; Some _ -> False)

  -- Default client ([Tls13, Tls12]) <-> Default server ([Tls13]) negotiates TLS 1.3!
  check-default-client-vs-default-server-is-tls13 :: Bool
  check-default-client-vs-default-server-is-tls13 =
    case tls-load-x509-key-pair ec-chain ec-key of
      Err _ -> False
      Ok cert ->
        let cli-cfg = tls-config-with-now valid-now (tls-config-with-roots (pool-from-pem ec-root) (tls-config-with-server-name "ecdsa.test" tls-config-client-default)) in
        let srv-cfg = tls-config-with-certificate cert tls-config-server-default in
        case (tls-client-start cli-cfg (sha256-sum (string-to-bytes "c-def-13")), tls-server-new srv-cfg (sha256-sum (string-to-bytes "s-def-13"))) of
          (Ok (cli0, ch), Ok srv0) ->
            case drive-hs cli0 srv0 ch 12 of
              Ok (cli1, srv1) ->
                tls-version-equal (tls-state-version (tls-client-state cli1)) Tls13
                  && tls-version-equal (tls-state-version (tls-server-state srv1)) Tls13
              Err _ -> False
          _ -> False

  -- TLS 1.2-only client <-> Default server ([Tls13]) MUST BE REJECTED with TlsUnsupportedVersion!
  check-tls12-client-vs-default-server-rejected :: Bool
  check-tls12-client-vs-default-server-rejected =
    case tls-load-x509-key-pair ec-chain ec-key of
      Err _ -> False
      Ok cert ->
        let cli-cfg = tls-config-with-versions [Tls12] (tls-config-with-now valid-now (tls-config-with-roots (pool-from-pem ec-root) (tls-config-with-server-name "ecdsa.test" tls-config-client-default))) in
        let srv-cfg = tls-config-with-certificate cert tls-config-server-default in
        case (tls-client-start cli-cfg (sha256-sum (string-to-bytes "c-12-rej")), tls-server-new srv-cfg (sha256-sum (string-to-bytes "s-13-def"))) of
          (Ok (_, ch), Ok srv0) ->
            case tls-server-feed srv0 ch of
              Err TlsUnsupportedVersion -> tls-alert-code (tls-error-alert TlsUnsupportedVersion) == 70
              _ -> False
          _ -> False

  -- Run a full TLS 1.2 handshake + bidirectional multi-record (> 16 KiB) exchange + exporter + close_notify!
  run-tls12-scenario :: Bytes -> Bytes -> Bytes -> String -> TlsCipherSuite -> TlsCurve -> List TlsSignatureScheme -> String -> Bool
  run-tls12-scenario root-pem chain-pem key-pem sni want-suite curve cli-sigs alpn-proto =
    case tls-load-x509-key-pair chain-pem key-pem of
      Err _ -> False
      Ok cert ->
        let cli-cfg = tls-config-with-alpn [alpn-proto] (tls-config-with-signature-schemes cli-sigs (tls-config-with-curves [curve] (tls-config-with-now valid-now (tls-config-with-roots (pool-from-pem root-pem) (tls-config-with-server-name sni tls-config-client-default))))) in
        let srv-cfg = tls-config-with-alpn [alpn-proto] (tls-config-with-curves [curve] (tls-config-with-cipher-suites [want-suite] (tls-config-with-versions [Tls12] (tls-config-with-certificate cert tls-config-server-default)))) in
        case (tls-client-start cli-cfg (sha256-sum (string-to-bytes (string-concat "c12-" (tls-cipher-suite-name want-suite)))), tls-server-new srv-cfg (sha256-sum (string-to-bytes (string-concat "s12-" (tls-cipher-suite-name want-suite))))) of
          (Ok (cli0, ch), Ok srv0) ->
            case drive-hs cli0 srv0 ch 12 of
              Err _ -> False
              Ok (cli1, srv1) ->
                let cs = tls-client-state cli1 in
                let ss = tls-server-state srv1 in
                let meta-ok = tls-version-equal (tls-state-version cs) Tls12
                      && tls-version-equal (tls-state-version ss) Tls12
                      && tls-cipher-suite-equal (tls-state-cipher-suite cs) want-suite
                      && tls-cipher-suite-equal (tls-state-cipher-suite ss) want-suite
                      && tls-state-negotiated-protocol cs == alpn-proto
                      && tls-state-negotiated-protocol ss == alpn-proto in
                let big = make-big-payload 1200 in
                case tls-client-send cli1 big of
                  Err _ -> False
                  Ok (cli2, c-wire) -> case tls-server-feed srv1 c-wire of
                    Err _ -> False
                    Ok s-out ->
                      let srv2 = tls-out-state s-out in
                      let s-got = tls-out-data s-out in
                      case tls-server-send srv2 (string-to-bytes "pong-from-tls12-server") of
                        Err _ -> False
                        Ok (srv3, s-wire) -> case tls-client-feed cli2 s-wire of
                          Err _ -> False
                          Ok c-out ->
                            let cli3 = tls-out-state c-out in
                            let c-got = tls-out-data c-out in
                            case (tls-client-export-keying-material cli3 "EXPORTER-test" (string-to-bytes "ctx") 32, tls-server-export-keying-material srv3 "EXPORTER-test" (string-to-bytes "ctx") 32) of
                              (Ok e1, Ok e2) ->
                                case tls-client-close cli3 of
                                  Err _ -> False
                                  Ok (_, close-w) -> case tls-server-feed srv3 close-w of
                                    Err _ -> False
                                    Ok s-end ->
                                      meta-ok
                                        && bytes-eq s-got big
                                        && bytes-eq c-got (string-to-bytes "pong-from-tls12-server")
                                        && bytes-eq e1 e2
                                        && tls-out-eof s-end
                              _ -> False
          _ -> False

  -- TLS 1.2-only client <-> dual-version server ([Tls13, Tls12]) negotiates TLS 1.2 AND server emits "DOWNGRD\x01" canary!
  check-tls12-client-vs-dual-server-sets-canary :: Bool
  check-tls12-client-vs-dual-server-sets-canary =
    case tls-load-x509-key-pair ec-chain ec-key of
      Err _ -> False
      Ok cert ->
        let cli-cfg = tls-config-with-versions [Tls12] (tls-config-with-now valid-now (tls-config-with-roots (pool-from-pem ec-root) (tls-config-with-server-name "ecdsa.test" tls-config-client-default))) in
        let srv-cfg = tls-config-with-versions [Tls13, Tls12] (tls-config-with-certificate cert tls-config-server-default) in
        case (tls-client-start cli-cfg (sha256-sum (string-to-bytes "c-12-only")), tls-server-new srv-cfg (sha256-sum (string-to-bytes "s-dual-13-12"))) of
          (Ok (cli0, ch), Ok srv0) ->
            case tls-server-feed srv0 ch of
              Err _ -> False
              Ok s-out ->
                let sh-wire = tls-out-wire s-out in
                -- Record header (5B) + HS header (4B) + server_version (2B) + random (32B): canary at bytes 5+4+2+24 = 35..43!
                let canary-ok = bytes-len sh-wire >= 43
                      && bytes-get sh-wire 35 == 0x44
                      && bytes-get sh-wire 36 == 0x4f
                      && bytes-get sh-wire 37 == 0x57
                      && bytes-get sh-wire 38 == 0x4e
                      && bytes-get sh-wire 39 == 0x47
                      && bytes-get sh-wire 40 == 0x52
                      && bytes-get sh-wire 41 == 0x44
                      && bytes-get sh-wire 42 == 0x01 in
                case drive-hs cli0 srv0 ch 12 of
                  Ok (cli1, srv1) ->
                    canary-ok
                      && tls-version-equal (tls-state-version (tls-client-state cli1)) Tls12
                      && tls-version-equal (tls-state-version (tls-server-state srv1)) Tls12
                  Err _ -> False
          _ -> False

  main :: Int
  main = first-fail [
    check-role-defaults,
    check-default-client-vs-default-server-is-tls13,
    check-tls12-client-vs-default-server-rejected,
    -- ECDSA P-256 + AES-128-GCM + X25519
    run-tls12-scenario ec-root ec-chain ec-key "ecdsa.test" TlsEcdheEcdsaWithAes128GcmSha256 CurveX25519 [SigEcdsaSecp256r1Sha256] "http/1.1",
    -- ECDSA P-256 + AES-256-GCM + P-256
    run-tls12-scenario ec-root ec-chain ec-key "ecdsa.test" TlsEcdheEcdsaWithAes256GcmSha384 CurveP256 [SigEcdsaSecp256r1Sha256] "h2",
    -- Ed25519 + ChaCha20-Poly1305 + X25519
    run-tls12-scenario ed-root ed-chain ed-key "ed25519.test" TlsEcdheEcdsaWithChacha20Poly1305Sha256 CurveX25519 [SigEd25519] "http/1.1",
    -- RSA + AES-128-GCM + X25519 (RSA-PKCS1-SHA256!)
    run-tls12-scenario rsa-root rsa-chain rsa-key "rsa.test" TlsEcdheRsaWithAes128GcmSha256 CurveX25519 [SigEd25519, SigRsaPkcs1Sha256] "http/1.1",
    -- RSA + AES-256-GCM + P-256 (RSA-PSS-SHA384!)
    run-tls12-scenario rsa-root rsa-chain rsa-key "rsa.test" TlsEcdheRsaWithAes256GcmSha384 CurveP256 [SigRsaPssRsaeSha384] "h2",
    -- RSA + ChaCha20-Poly1305 + X25519 (RSA-PKCS1-SHA512!)
    run-tls12-scenario rsa-root rsa-chain rsa-key "rsa.test" TlsEcdheRsaWithChacha20Poly1305Sha256 CurveX25519 [SigEd25519, SigRsaPkcs1Sha512] "http/1.1",
    check-tls12-client-vs-dual-server-sets-canary
  ] 0
"#
    );
    build_and_run_leak_checked("matrix", &src, 200);
}

/// 2. RFC 8446 §4.1.3 MITM downgrade attack refutation (`DOWNGRD\x01` & `DOWNGRD\x00`),
///    futureproof subtractive kill-switches, fail-closed startup validation, missing EMS/reneg_info,
///    min-RSA-bits enforcement, and mid-session TLS 1.2 HelloRequest renegotiation rejection.
#[test]
fn tls12_downgrade_refutation_kill_switches_and_fail_closed_policies() {
    let preamble = cert_preamble();
    let src = format!(
        r#"module Main where
  import Crypto.Tls
  import Crypto.Tls.Kernel
  import Crypto.X509
  import Data.Bool
  import Data.Bytes
  import Data.Bytes.Build
  import Data.Int
  import Data.List
  import Data.Machine
  import Data.Nat
  import Data.Option
  import Data.Result
  import Data.String
  import Text.Sha256

{preamble}

  empty-bytes :: Bytes
  empty-bytes = bytes-new 0

  u8-mod :: Nat -> U8
  u8-mod n = wrapping-i64-to-u8 (nat-to-i64 (nat-rem n 256))

  -- Build a synthetic TLS 1.2 ServerHello wire record with explicit 8-byte random tail and optional EMS/reneg_info extensions.
  make-synth-tls12-sh :: Bytes -> Bool -> Bool -> Bytes
  make-synth-tls12-sh tail8 with-ems with-reneg =
    let rand = bytes-concat [bytes-repeat 24 (bytes-from-u8s [0x42]), tail8] in
    let ext-ems = if with-ems then bytes-from-u8s [0x00, 0x17, 0x00, 0x00] else empty-bytes in
    let ext-reneg = if with-reneg then bytes-from-u8s [0xff, 0x01, 0x00, 0x01, 0x00] else empty-bytes in
    let exts = bytes-concat [ext-ems, ext-reneg] in
    let elen = bytes-len exts in
    let ext-block = if elen == 0 then empty-bytes else bytes-concat [bytes-from-u8s [u8-mod (nat-div elen 256), u8-mod elen], exts] in
    let body = bytes-concat [
      bytes-from-u8s [3, 3],
      rand,
      bytes-from-u8s [0],
      bytes-from-u8s [0xc0, 0x2b],
      bytes-from-u8s [0],
      ext-block
    ] in
    let blen = bytes-len body in
    let hs = bytes-concat [bytes-from-u8s [2, 0, u8-mod (nat-div blen 256), u8-mod blen], body] in
    let rlen = bytes-len hs in
    bytes-concat [bytes-from-u8s [22, 3, 3, u8-mod (nat-div rlen 256), u8-mod rlen], hs]

  check-kernel-canary :: Bool
  check-kernel-canary =
    tls-check-downgrade-canary tls-downgrade-canary-tls12
      && tls-check-downgrade-canary tls-downgrade-canary-tls11
      && not (tls-check-downgrade-canary 0x444F574E47524402)
      && not (tls-check-downgrade-canary 0)

  -- MITM intercepts ClientHello, strips TLS 1.3 so dual-version server sends TLS 1.2 SH with DOWNGRD\x01 -> client MUST abort with TlsDowngradeDetected (AlertIllegalParameter)!
  check-mitm-downgrade-tls12-canary :: Bool
  check-mitm-downgrade-tls12-canary =
    let cli-cfg = tls-config-with-now valid-now (tls-config-with-roots (pool-from-pem ec-root) (tls-config-with-server-name "ecdsa.test" tls-config-client-default)) in
    case tls-client-start cli-cfg (sha256-sum (string-to-bytes "mitm-c1")) of
      Err _ -> False
      Ok (cli0, _) ->
        let sh-downgrd1 = make-synth-tls12-sh (bytes-from-u8s [0x44, 0x4f, 0x57, 0x4e, 0x47, 0x52, 0x44, 0x01]) True True in
        case tls-client-feed cli0 sh-downgrd1 of
          Err TlsDowngradeDetected -> tls-alert-code (tls-error-alert TlsDowngradeDetected) == 47
          _ -> False

  -- MITM injects DOWNGRD\x00 canary -> client MUST abort with TlsDowngradeDetected (AlertIllegalParameter)!
  check-mitm-downgrade-tls11-canary :: Bool
  check-mitm-downgrade-tls11-canary =
    let cli-cfg = tls-config-with-now valid-now (tls-config-with-roots (pool-from-pem ec-root) (tls-config-with-server-name "ecdsa.test" tls-config-client-default)) in
    case tls-client-start cli-cfg (sha256-sum (string-to-bytes "mitm-c0")) of
      Err _ -> False
      Ok (cli0, _) ->
        let sh-downgrd0 = make-synth-tls12-sh (bytes-from-u8s [0x44, 0x4f, 0x57, 0x4e, 0x47, 0x52, 0x44, 0x00]) True True in
        case tls-client-feed cli0 sh-downgrd0 of
          Err TlsDowngradeDetected -> tls-alert-code (tls-error-alert TlsDowngradeDetected) == 47
          _ -> False

  -- Missing extended_master_secret in TLS 1.2 ServerHello MUST be rejected!
  check-missing-ems-rejected :: Bool
  check-missing-ems-rejected =
    let cli-cfg = tls-config-with-now valid-now (tls-config-with-roots (pool-from-pem ec-root) (tls-config-with-server-name "ecdsa.test" tls-config-client-default)) in
    case tls-client-start cli-cfg (sha256-sum (string-to-bytes "no-ems")) of
      Err _ -> False
      Ok (cli0, _) ->
        let sh = make-synth-tls12-sh (bytes-from-u8s [1, 2, 3, 4, 5, 6, 7, 8]) False True in
        case tls-client-feed cli0 sh of
          Err (TlsProtocolError AlertHandshakeFailure _) -> True
          _ -> False

  -- Missing renegotiation_info in TLS 1.2 ServerHello MUST be rejected!
  check-missing-reneg-info-rejected :: Bool
  check-missing-reneg-info-rejected =
    let cli-cfg = tls-config-with-now valid-now (tls-config-with-roots (pool-from-pem ec-root) (tls-config-with-server-name "ecdsa.test" tls-config-client-default)) in
    case tls-client-start cli-cfg (sha256-sum (string-to-bytes "no-reneg")) of
      Err _ -> False
      Ok (cli0, _) ->
        let sh = make-synth-tls12-sh (bytes-from-u8s [1, 2, 3, 4, 5, 6, 7, 8]) True False in
        case tls-client-feed cli0 sh of
          Err (TlsProtocolError AlertHandshakeFailure _) -> True
          _ -> False

  -- Mid-session TLS 1.2 HelloRequest (encrypted handshake msg type 0) MUST be rejected with AlertNoRenegotiation!
  check-tls12-renegotiation-rejected :: Bool
  check-tls12-renegotiation-rejected =
    case tls-load-x509-key-pair ec-chain ec-key of
      Err _ -> False
      Ok cert ->
        let cli-cfg = tls-config-with-now valid-now (tls-config-with-roots (pool-from-pem ec-root) (tls-config-with-server-name "ecdsa.test" tls-config-client-default)) in
        let srv-cfg = tls-config-with-versions [Tls12] (tls-config-with-certificate cert tls-config-server-default) in
        case (tls-client-start cli-cfg (sha256-sum (string-to-bytes "c-reneg")), tls-server-new srv-cfg (sha256-sum (string-to-bytes "s-reneg"))) of
          (Ok (cli0, ch), Ok srv0) ->
            case drive-hs cli0 srv0 ch 12 of
              Err _ -> False
              Ok (cli1, srv1) ->
                case tls-server-traffic-keys srv1 of
                  Err _ -> False
                  Ok tkm ->
                    let hello-req = bytes-from-u8s [0, 0, 0, 0] in
                    case tls12-record-seal (tls-tkm-suite tkm) (tls-tkm-tx-key tkm) (tls-tkm-tx-iv tkm) (tls-tkm-tx-seq tkm) 22 hello-req of
                      Err _ -> False
                      Ok bad-wire -> case tls-client-feed cli1 bad-wire of
                        Err (TlsProtocolError AlertNoRenegotiation _) -> True
                        _ -> False
          _ -> False

  -- Fail-closed startup validation tests
  check-fail-closed-validation :: Bool
  check-fail-closed-validation =
    let empty-vers = case tls-config-validate (tls-config-with-versions Nil tls-config-default) of Err (TlsInvalidConfig _) -> True; _ -> False in
    let no-matching-suites = case tls-config-validate (tls-config-with-versions [Tls12] (tls-config-with-cipher-suites [TlsAes128GcmSha256] tls-config-default)) of Err (TlsInvalidConfig _) -> True; _ -> False in
    let empty-curves = case tls-config-validate (tls-config-with-curves Nil tls-config-default) of Err (TlsInvalidConfig _) -> True; _ -> False in
    let empty-sigs = case tls-config-validate (tls-config-with-signature-schemes Nil tls-config-default) of Err (TlsInvalidConfig _) -> True; _ -> False in
    let start-empty-vers = case tls-client-start (tls-config-with-versions Nil tls-config-client-default) (sha256-sum (string-to-bytes "bad")) of Err (TlsInvalidConfig _) -> True; _ -> False in
    empty-vers && no-matching-suites && empty-curves && empty-sigs && start-empty-vers

  -- Subtractive kill-switches: disable-version, disable-rsa, disable-aes128, disable-chacha20, disable-curve, disable-signature-scheme, disable-feature, strict RSA 3072
  check-kill-switches :: Bool
  check-kill-switches =
    case (tls-load-x509-key-pair ec-chain ec-key, tls-load-x509-key-pair rsa-chain rsa-key) of
      (Ok ec-cert, Ok rsa-cert) ->
        let cli-ec-base = tls-config-with-now valid-now (tls-config-with-roots (pool-from-pem ec-root) (tls-config-with-server-name "ecdsa.test" tls-config-client-default)) in
        let cli-rsa-base = tls-config-with-now valid-now (tls-config-with-roots (pool-from-pem rsa-root) (tls-config-with-server-name "rsa.test" tls-config-client-default)) in
        -- 1. disable-version Tls12 rejects TLS 1.2-only server
        let ks-v12 = (
          let c = tls-config-disable-version Tls12 cli-ec-base in
          let s = tls-config-with-versions [Tls12] (tls-config-with-certificate ec-cert tls-config-server-default) in
          case (tls-client-start c (sha256-sum (string-to-bytes "ks1")), tls-server-new s (sha256-sum (string-to-bytes "ks1s"))) of
            (Ok (_, ch), Ok srv0) -> (case tls-server-feed srv0 ch of Err TlsUnsupportedVersion -> True; _ -> False)
            _ -> False) in
        -- 2. disable-rsa rejects RSA server in TLS 1.2
        let ks-rsa = (
          let c = tls-config-disable-rsa cli-rsa-base in
          let s = tls-config-with-versions [Tls12] (tls-config-with-certificate rsa-cert tls-config-server-default) in
          case (tls-client-start c (sha256-sum (string-to-bytes "ks2")), tls-server-new s (sha256-sum (string-to-bytes "ks2s"))) of
            (Ok (_, ch), Ok srv0) -> (case tls-server-feed srv0 ch of Err TlsNoCommonCipherSuite -> True; _ -> False)
            _ -> False) in
        -- 3. disable-aes128 rejects AES-128-GCM-only TLS 1.2 server
        let ks-aes128 = (
          let c = tls-config-disable-aes128 cli-ec-base in
          let s = tls-config-with-cipher-suites [TlsEcdheEcdsaWithAes128GcmSha256] (tls-config-with-versions [Tls12] (tls-config-with-certificate ec-cert tls-config-server-default)) in
          case (tls-client-start c (sha256-sum (string-to-bytes "ks3")), tls-server-new s (sha256-sum (string-to-bytes "ks3s"))) of
            (Ok (_, ch), Ok srv0) -> (case tls-server-feed srv0 ch of Err TlsNoCommonCipherSuite -> True; _ -> False)
            _ -> False) in
        -- 4. disable-chacha20 rejects ChaCha20-only TLS 1.2 server
        let ks-chacha = (
          let c = tls-config-disable-chacha20 cli-ec-base in
          let s = tls-config-with-cipher-suites [TlsEcdheEcdsaWithChacha20Poly1305Sha256] (tls-config-with-versions [Tls12] (tls-config-with-certificate ec-cert tls-config-server-default)) in
          case (tls-client-start c (sha256-sum (string-to-bytes "ks4")), tls-server-new s (sha256-sum (string-to-bytes "ks4s"))) of
            (Ok (_, ch), Ok srv0) -> (case tls-server-feed srv0 ch of Err TlsNoCommonCipherSuite -> True; _ -> False)
            _ -> False) in
        -- 5. disable-curve CurveP256 rejects P-256-only TLS 1.2 server
        let ks-curve = (
          let c = tls-config-disable-curve CurveP256 cli-ec-base in
          let s = tls-config-with-curves [CurveP256] (tls-config-with-versions [Tls12] (tls-config-with-certificate ec-cert tls-config-server-default)) in
          case (tls-client-start c (sha256-sum (string-to-bytes "ks5")), tls-server-new s (sha256-sum (string-to-bytes "ks5s"))) of
            (Ok (_, ch), Ok srv0) -> (case tls-server-feed srv0 ch of Err TlsNoCommonCurve -> True; _ -> False)
            _ -> False) in
        -- 6. disable-signature-scheme SigEcdsaSecp256r1Sha256 rejects ECDSA-P256 TLS 1.2 server
        let ks-sig = (
          let c = tls-config-disable-signature-scheme SigEcdsaSecp256r1Sha256 cli-ec-base in
          let s = tls-config-with-versions [Tls12] (tls-config-with-certificate ec-cert tls-config-server-default) in
          case (tls-client-start c (sha256-sum (string-to-bytes "ks6")), tls-server-new s (sha256-sum (string-to-bytes "ks6s"))) of
            (Ok (_, ch), Ok srv0) -> (case tls-server-feed srv0 ch of Err TlsNoCommonSignatureScheme -> True; _ -> False)
            _ -> False) in
        -- 7. disable-feature FeatureKeyUpdate blocks TLS 1.3 KeyUpdate
        let ks-feat-ku = (
          let c = tls-config-disable-feature FeatureKeyUpdate (tls-config-with-now valid-now (tls-config-with-roots (pool-from-pem ec-root) (tls-config-with-server-name "ecdsa.test" tls-config-default))) in
          let s = tls-config-with-certificate ec-cert tls-config-server-default in
          case (tls-client-start c (sha256-sum (string-to-bytes "ks7")), tls-server-new s (sha256-sum (string-to-bytes "ks7s"))) of
            (Ok (cli0, ch), Ok srv0) -> (case drive-hs cli0 srv0 ch 12 of
              Ok (cli1, _) -> (case tls-client-key-update cli1 True of Err (TlsProtocolError AlertUnexpectedMessage _) -> True; _ -> False)
              Err _ -> False)
            _ -> False) in
        -- 8. tls-config-strict rejects 2048-bit RSA certificate (min-rsa-bits = 3072)
        let ks-strict-rsa = (
          let c = tls-config-with-now valid-now (tls-config-with-roots (pool-from-pem rsa-root) (tls-config-with-server-name "rsa.test" tls-config-strict)) in
          let s = tls-config-with-certificate rsa-cert tls-config-server-default in
          case (tls-client-start c (sha256-sum (string-to-bytes "ks8")), tls-server-new s (sha256-sum (string-to-bytes "ks8s"))) of
            (Ok (cli0, ch), Ok srv0) -> (case drive-hs cli0 srv0 ch 12 of
              Err (TlsProtocolError AlertInsufficientSecurity _) -> True
              _ -> False)
            _ -> False) in
        ks-v12 && ks-rsa && ks-aes128 && ks-chacha && ks-curve && ks-sig && ks-feat-ku && ks-strict-rsa
      _ -> False

  main :: Int
  main = first-fail [
    check-kernel-canary,
    check-mitm-downgrade-tls12-canary,
    check-mitm-downgrade-tls11-canary,
    check-missing-ems-rejected,
    check-missing-reneg-info-rejected,
    check-tls12-renegotiation-rejected,
    check-fail-closed-validation,
    check-kill-switches
  ] 0
"#
    );
    build_and_run_leak_checked("security-policy", &src, 200);
}

/// 3. Hardware `Net.Tls.Fast` TLS 1.2 Record Parity:
///    byte-for-byte differential parity between `Crypto.Tls.tls12-record-{seal,open}` and
///    `Net.Tls.Fast.tls-fast-record-{seal,open}-in-place-tls12` across AES-128-GCM, AES-256-GCM,
///    and ChaCha20-Poly1305, plus live `Crypto.Tls` <-> `Net.Tls.Fast` TLS 1.2 handoff & tamper rejection.
#[test]
fn tls12_fast_hardware_offload_parity_and_handoff() {
    let preamble = cert_preamble();
    let src = format!(
        r#"module Main where
  import Crypto.Tls
  import Crypto.X509
  import Data.Bool
  import Data.Bytes
  import Data.Bytes.Build
  import Data.Int
  import Data.List
  import Data.Machine
  import Data.Nat
  import Data.Option
  import Data.Result
  import Data.String
  import Engine.Types
  import Net.Http.Server
  import Net.Tls.Fast
  import Prim.Atomic
  import Text.Sha256

{preamble}

  bytes-eq :: Bytes -> Bytes -> Bool
  bytes-eq a b = eq-i64 (bytes-compare a b) 0

  copy-bytes-to-dma :: Bytes -> Nat -> I64 -> Nat ->{{MVar}} Unit
  copy-bytes-to-dma src i dst n =
    if i >= n then ()
    else if i < bytes-len src then
      let _ = raw-store-u8 (wrapping-add-i64 dst (nat-to-i64 i)) (bytes-get-u8 src i) in
      copy-bytes-to-dma src (i + 1) dst n
    else ()

  copy-dma-to-bytes :: I64 -> Bytes -> Nat -> Nat ->{{MVar}} Unit
  copy-dma-to-bytes src dst i n =
    if i >= n then ()
    else if i < bytes-len dst then
      let _ = bytes-set-u8 dst i (raw-load-u8 (wrapping-add-i64 src (nat-to-i64 i))) in
      copy-dma-to-bytes src dst (i + 1) n
    else ()

  check-parity-case :: TlsCipherSuite -> Bytes -> Bytes -> Nat -> U64 -> Bytes ->{{IO, MVar}} Bool
  check-parity-case suite key iv seq-n seq-u payload =
    case tls12-record-seal suite key iv seq-n 23 payload of
      Err _ -> False
      Ok ref-wire ->
        let k = tls-aead-key-new suite key iv in
        if not (tls-aead-key-is-valid k) then False
        else
          let buf-dma = engine-dma-alloc 32768 4096 in
          if eq-u64 buf-dma 0 then
            let _ = tls-aead-key-destroy k in
            False
          else
            let rec-addr = wrapping-u64-to-i64 buf-dma in
            let hdr-len = tls-fast-tls12-header-len k in
            let plen = bytes-len payload in
            let plen-u32 = wrapping-i64-to-u32 (bytes-len-i64 payload) in
            let _cp = copy-bytes-to-dma payload 0 (wrapping-add-i64 rec-addr (u32-to-i64 hdr-len)) plen in
            let wire-len = tls-fast-record-seal-in-place-tls12 k seq-u rec-addr plen-u32 23 in
            let wire-nat = u32-to-nat wire-len in
            let fast-wire = bytes-new wire-nat in
            let _c1 = copy-dma-to-bytes rec-addr fast-wire 0 wire-nat in
            let seal-match = wire-nat == bytes-len ref-wire && bytes-eq fast-wire ref-wire in
            -- Open the exact wire record back in-place via Fast
            let opened = tls-fast-record-open-in-place-tls12 k seq-u rec-addr wire-len in
            let open-ok = tls-fast-record-ok opened
                  && eq-u8 (tls-fast-record-type opened) 23
                  && eq-u32 (tls-fast-record-len opened) plen-u32 in
            let out-pt = bytes-new plen in
            let _c2 = copy-dma-to-bytes (tls-fast-record-addr opened) out-pt 0 plen in
            let pt-match = bytes-eq out-pt payload in
            -- Cross-open Fast wire using Crypto.Tls reference decoder
            let ref-open-ok = (case tls12-record-open suite key iv seq-n fast-wire of
              Ok (ct, pt) -> ct == 23 && bytes-eq pt payload
              Err _ -> False) in
            -- Flip last tag byte and verify Fast open rejects with rec-ok == 0!
            let _cp2 = copy-bytes-to-dma fast-wire 0 rec-addr wire-nat in
            let last-off = u32-to-i64 (if gt-u32 wire-len 0 then wrapping-sub-u32 wire-len 1 else 0) in
            let last-addr = wrapping-add-i64 rec-addr last-off in
            let _flip = raw-store-u8 last-addr (bit-xor-u8 (raw-load-u8 last-addr) 1) in
            let tamper-rej = not (tls-fast-record-ok (tls-fast-record-open-in-place-tls12 k seq-u rec-addr wire-len)) in
            let _f1 = engine-dma-free buf-dma 32768 in
            let _f2 = tls-aead-key-destroy k in
            seal-match && open-ok && pt-match && ref-open-ok && tamper-rej

  -- Live TLS 1.2 handshake -> tls-client-traffic-keys / tls-server-traffic-keys -> tls-fast-conn-from-tkm -> Fast seal/open <-> Crypto.Tls!
  check-live-tls12-handoff :: TlsCipherSuite ->{{IO, MVar}} Bool
  check-live-tls12-handoff want-suite =
    case tls-load-x509-key-pair ec-chain ec-key of
      Err _ -> False
      Ok cert ->
        let cli-cfg = tls-config-with-now valid-now (tls-config-with-roots (pool-from-pem ec-root) (tls-config-with-server-name "ecdsa.test" tls-config-client-default)) in
        let srv-cfg = tls-config-with-cipher-suites [want-suite] (tls-config-with-versions [Tls12] (tls-config-with-certificate cert tls-config-server-default)) in
        case (tls-client-start cli-cfg (sha256-sum (string-to-bytes "ho-c12")), tls-server-new srv-cfg (sha256-sum (string-to-bytes "ho-s12"))) of
          (Ok (cli0, ch), Ok srv0) ->
            case drive-hs cli0 srv0 ch 12 of
              Err _ -> False
              Ok (cli1, srv1) ->
                case (tls-client-traffic-keys cli1, tls-server-traffic-keys srv1) of
                  (Ok ctkm, Ok stkm) ->
                    let ver-ok = tls-version-equal (tls-tkm-version ctkm) Tls12 && tls-version-equal (tls-tkm-version stkm) Tls12 in
                    let fcli = tls-fast-conn-from-tkm ctkm in
                    let fsrv = tls-fast-conn-from-tkm stkm in
                    if not (tls-fast-conn-is-valid fcli && tls-fast-conn-is-valid fsrv) then
                      let _1 = tls-fast-conn-destroy fcli in
                      let _2 = tls-fast-conn-destroy fsrv in
                      False
                    else
                      let fver-ok = eq-u8 (tls-fast-conn-tls-version fcli) 1 && eq-u8 (tls-fast-conn-tls-version fsrv) 1 in
                      let buf-dma = engine-dma-alloc 32768 4096 in
                      let rec-addr = wrapping-u64-to-i64 buf-dma in
                      let msg = bytes-repeat 64 (string-to-bytes "TLS12-FAST-0SPILL!") in
                      let mlen = bytes-len msg in
                      let hdr-len = tls-fast-tls12-header-len (tls-fast-conn-tx-key fcli) in
                      let _cp = copy-bytes-to-dma msg 0 (wrapping-add-i64 rec-addr (u32-to-i64 hdr-len)) mlen in
                      let wlen = http-server-tls-seal-record fcli rec-addr (wrapping-i64-to-u32 (bytes-len-i64 msg)) 23 in
                      -- Exercise public server adapters in both directions over TLS 1.2.
                      let rec = http-server-tls-open-record fsrv rec-addr wlen in
                      let got = bytes-new (u32-to-nat (tls-fast-record-len rec)) in
                      let _cg = copy-dma-to-bytes (tls-fast-record-addr rec) got 0 (u32-to-nat (tls-fast-record-len rec)) in
                      let ok = ver-ok && fver-ok && tls-fast-record-ok rec && bytes-eq got msg in
                      let _fb = engine-dma-free buf-dma 32768 in
                      let _d1 = tls-fast-conn-destroy fcli in
                      let _d2 = tls-fast-conn-destroy fsrv in
                      ok
                  _ -> False
          _ -> False

  main :: Unit ->{{IO, MVar}} Int
  main _ =
    let k16 = bytes-from-u8s [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16] in
    let k32 = bytes-concat [k16, k16] in
    let iv4 = bytes-from-u8s [0xaa, 0xbb, 0xcc, 0xdd] in
    let iv12 = bytes-from-u8s [0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x1b] in
    let p0 = bytes-new 0 in
    let p1 = string-to-bytes "A" in
    let p13 = string-to-bytes "hello-tls-1.2" in
    let p257 = bytes-concat [bytes-repeat 16 (string-to-bytes "0123456789abcdef"), string-to-bytes "!"] in
    let p4096 = bytes-repeat 256 (string-to-bytes "0123456789abcdef") in
    let r0 = check-parity-case TlsEcdheEcdsaWithAes128GcmSha256 k16 iv4 0 0 p0 in
    let r1 = check-parity-case TlsEcdheEcdsaWithAes128GcmSha256 k16 iv4 1 1 p1 in
    let r2 = check-parity-case TlsEcdheEcdsaWithAes128GcmSha256 k16 iv4 7 7 p257 in
    let r3 = check-parity-case TlsEcdheEcdsaWithAes128GcmSha256 k16 iv4 42 42 p4096 in
    let r4 = check-parity-case TlsEcdheEcdsaWithAes256GcmSha384 k32 iv4 0 0 p13 in
    let r5 = check-parity-case TlsEcdheEcdsaWithAes256GcmSha384 k32 iv4 9 9 p4096 in
    let r6 = check-parity-case TlsEcdheEcdsaWithChacha20Poly1305Sha256 k32 iv12 0 0 p0 in
    let r7 = check-parity-case TlsEcdheEcdsaWithChacha20Poly1305Sha256 k32 iv12 5 5 p257 in
    let r8 = check-parity-case TlsEcdheEcdsaWithChacha20Poly1305Sha256 k32 iv12 99 99 p4096 in
    let r9 = check-live-tls12-handoff TlsEcdheEcdsaWithAes128GcmSha256 in
    let r10 = check-live-tls12-handoff TlsEcdheEcdsaWithAes256GcmSha384 in
    let r11 = check-live-tls12-handoff TlsEcdheEcdsaWithChacha20Poly1305Sha256 in
    first-fail [r0, r1, r2, r3, r4, r5, r6, r7, r8, r9, r10, r11] 0
"#
    );
    build_and_run_leak_checked("fast-parity", &src, 200);
}
