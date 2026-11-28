//! Wave 7B live public-corpus security & conformance suite (`public_corpus_h2_ws_sec`):
//!
//! Executes ALL FOUR vendored real-world public corpuses LIVE through compiled
//! Cinch native binaries under `CINCH_RC_DEBUG=1 CINCH_LEAK_CHECK=1` (`leaked=0`),
//! routed via `common::drive_with_profile_opts` for Stage 3 self-hosted parity:
//!   1. `tooling/conformance/corpora/h2_cves_h2spec.json` — `summerwind/h2spec`
//!      RFC 9113 Section 3–8 wire-level violations + `CVE-2023-44487`,
//!      `CVE-2024-27316`, and Netflix `CVE-2019-9512..9518` against `Net.Http.V2.Conn`.
//!   2. `tooling/conformance/corpora/autobahn_ws_utf8_close.json` — real
//!      `crossbario/autobahn-testsuite` Section 6 (Markus Kuhn UTF-8 + fragmented
//!      UTF-8 + SIMD boundary) & Section 7 (Close codes & 7.5.1 Close reason UTF-8)
//!      against `Net.Http.WebSocket.Frame`.
//!   3. `tooling/conformance/corpora/owasp_traversal_cves.json` — real OWASP /
//!      Apache `CVE-2021-41773` & `CVE-2021-42013` / IIS & Nginx overlong UTF-8 /
//!      Tomcat `..;` / Windows drive / CRLF & NUL smuggling against `Net.Http.Static`.
//!   4. `tooling/conformance/corpora/wycheproof_aead_quic_resp.json` — real Google
//!      Project Wycheproof (`C2SP/wycheproof`) AES-128/256-GCM & ChaCha20-Poly1305
//!      vectors + malformed QUIC varint/frame/packet + Redis/Valkey RESP2/RESP3
//!      DoS/fuzz vectors against `Net.Tls.Fast`, `Net.Quic.*`, and `Store.Kv.Resp`.

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::{DriverOptions, Mode};
use serde_json::Value;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

const H2_CORPUS_JSON: &str = include_str!("../../tooling/conformance/corpora/h2_cves_h2spec.json");
const AUTOBAHN_CORPUS_JSON: &str =
    include_str!("../../tooling/conformance/corpora/autobahn_ws_utf8_close.json");
const OWASP_CORPUS_JSON: &str =
    include_str!("../../tooling/conformance/corpora/owasp_traversal_cves.json");
const WYCHEPROOF_CORPUS_JSON: &str =
    include_str!("../../tooling/conformance/corpora/wycheproof_aead_quic_resp.json");

fn fresh_dir(tag: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "cinch-w7b-corpus-{tag}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn hex_decode(s: &str) -> Vec<u8> {
    assert!(s.len() % 2 == 0, "odd hex length: {s}");
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).expect("valid hex byte"))
        .collect()
}

fn push_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn push_u64(out: &mut Vec<u8>, v: u64) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn push_bytes(out: &mut Vec<u8>, b: &[u8]) {
    push_u32(out, b.len() as u32);
    out.extend_from_slice(b);
}

fn escape_cinch_str(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn build_and_run_with_blob(
    tag: &str,
    src_template: &str,
    blob: &[u8],
    expected_code: i32,
) -> (String, String) {
    let dir = fresh_dir(tag);
    let blob_path = dir.join("corpus.bin");
    std::fs::write(&blob_path, blob).expect("write corpus.bin");
    let src = src_template.replace(
        "__CORPUS_PATH__",
        &escape_cinch_str(&blob_path.to_string_lossy()),
    );
    std::fs::write(dir.join("Main.cinch"), &src).expect("write Main.cinch");
    let exe = dir.join(format!("corpus-{tag}"));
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
// 1. HTTP/2 h2spec RFC 9113 + CVE-2023-44487 + CVE-2024-27316 + CVE-2019-9512..9518
// =========================================================================

#[test]
fn public_corpus_h2_cves_and_h2spec_live() {
    let doc: Value = serde_json::from_str(H2_CORPUS_JSON).expect("parse h2_cves_h2spec.json");
    let cases = doc["cases"].as_array().expect("cases array");
    assert!(cases.len() >= 55, "expected >= 55 H2 corpus cases, got {}", cases.len());

    let mut blob = Vec::new();
    push_u32(&mut blob, cases.len() as u32);
    for c in cases {
        let need_preface = if c["need_preface"].as_bool().unwrap() { 1u32 } else { 0u32 };
        let rst_budget = c["rst_budget"].as_u64().unwrap() as u32;
        let ctrl_budget = c["ctrl_budget"].as_u64().unwrap() as u32;
        let expect_err = c["expect_goaway_error"].as_u64().unwrap() as u32;
        let frames = c["frames_hex"].as_array().unwrap();
        push_u32(&mut blob, need_preface);
        push_u32(&mut blob, rst_budget);
        push_u32(&mut blob, ctrl_budget);
        push_u32(&mut blob, expect_err);
        push_u32(&mut blob, frames.len() as u32);
        for fh in frames {
            push_bytes(&mut blob, &hex_decode(fh.as_str().unwrap()));
        }
    }

    let src = r#"
module Main where
  import Data.Bool
  import Data.Bytes
  import Data.Int
  import Data.Machine
  import Data.Nat
  import Data.String
  import Engine.Types
  import Net.Http.V2.Frame
  import Net.Http.V2.Conn
  import Prim.Atomic

  foreign import ccall "open" c-open :: I64 -> I32 ->{IO} I32
  foreign import ccall "read" c-read :: I32 -> I64 -> U64 ->{IO} I64
  foreign import ccall "close" c-close :: I32 ->{IO} I32

  read-u32-le :: I64 -> U32 ->{MVar} U32
  read-u32-le base off = raw-load-u32 (wrapping-add-i64 base (u32-to-i64 off))

  dma-copy-raw :: I64 -> I64 -> U32 ->{MVar} Unit
  dma-copy-raw dst src rem =
    if eq-u32 rem 0 then ()
    else
      let _ = raw-store-u8 dst (raw-load-u8 src) in
      dma-copy-raw (wrapping-add-i64 dst 1) (wrapping-add-i64 src 1) (wrapping-sub-u32 rem 1)

  copy-path-dma :: Bytes -> I64 -> Nat -> Nat ->{MVar} Unit
  copy-path-dma src dst i n =
    if i >= n then ()
    else if i < bytes-len src then
      let _ = raw-store-u8 (wrapping-add-i64 dst (nat-to-i64 i)) (bytes-get-u8 src i) in
      copy-path-dma src dst (i + 1) n
    else ()

  load-blob :: String -> I64 -> U64 ->{IO, MVar} I64
  load-blob path dst cap =
    let pb = string-to-bytes path in
    let n = bytes-len pb in
    let _c = copy-path-dma pb dst 0 n in
    let _z = raw-store-u8 (wrapping-add-i64 dst (nat-to-i64 n)) 0 in
    let fd = c-open dst 0 in
    if lt-i32 fd 0 then -1
    else
      let got = read-all fd dst 0 cap in
      let _cl = c-close fd in
      got

  read-all :: I32 -> I64 -> I64 -> U64 ->{IO} I64
  read-all fd dst pos cap =
    if ge-u64 (wrapping-i64-to-u64 pos) cap then pos
    else
      let rem = wrapping-sub-u64 cap (wrapping-i64-to-u64 pos) in
      let n = c-read fd (wrapping-add-i64 dst pos) rem in
      if le-i64 n 0 then pos
      else read-all fd dst (wrapping-add-i64 pos n) cap

  -- Feed `n-frames` frames from blob starting at `pos` into `conn`.
  -- Returns `(next-pos, got-goaway-flag, goaway-err)`.
  run-frames :: H2Conn -> I64 -> U32 -> U32 -> I64 -> I64 -> Bool -> U32 ->{MVar} (U32, Bool, U32)
  run-frames conn blob pos rem rx tx hit-ga ga-err =
    if eq-u32 rem 0 then (pos, hit-ga, ga-err)
    else
      let flen = read-u32-le blob pos in
      let fdata = wrapping-add-u32 pos 4 in
      let next-pos = wrapping-add-u32 fdata flen in
      if hit-ga then
        run-frames conn blob next-pos (wrapping-sub-u32 rem 1) rx tx True ga-err
      else
        let _cp = dma-copy-raw rx (wrapping-add-i64 blob (u32-to-i64 fdata)) flen in
        let fr = h2-conn-feed conn rx 0 flen tx 0 4096 in
        if eq-u32 fr.fr-status h2-feed-goaway then
          run-frames conn blob next-pos (wrapping-sub-u32 rem 1) rx tx True fr.fr-error
        else
          run-frames conn blob next-pos (wrapping-sub-u32 rem 1) rx tx False 0

  run-cases :: I64 -> U32 -> U32 -> U32 -> I64 -> I64 ->{IO, MVar} Int
  run-cases blob pos idx total rx tx =
    if ge-u32 idx total then 0
    else
      let need-pref = read-u32-le blob pos in
      let rst-bud = read-u32-le blob (wrapping-add-u32 pos 4) in
      let ctrl-bud = read-u32-le blob (wrapping-add-u32 pos 8) in
      let exp-err = read-u32-le blob (wrapping-add-u32 pos 12) in
      let n-frames = read-u32-le blob (wrapping-add-u32 pos 16) in
      let fpos = wrapping-add-u32 pos 20 in
      let conn = h2-conn-new h2-role-server 32 in
      if not (h2-conn-valid conn) then 900
      else
        let _fl = h2-conn-set-flood-limits conn rst-bud ctrl-bud in
        let pref-ok = (
          if ne-u32 need-pref 0 then
            let pn = h2-preface-write-dma rx 0 256 in
            let fp = h2-conn-feed conn rx 0 pn tx 0 4096 in
            eq-u32 fp.fr-status h2-feed-ok
          else True) in
        case run-frames conn blob fpos n-frames rx tx False 0 of
          (next-pos, hit-ga, got-err) ->
            let state-ga = eq-u8 (h2-conn-state conn) h2-conn-goaway in
            let _d = h2-conn-destroy conn in
            if not pref-ok then 800
            else if not hit-ga then wrapping-i32-to-int (wrapping-u32-to-i32 (wrapping-add-u32 idx 1))
            else if not state-ga then wrapping-i32-to-int (wrapping-u32-to-i32 (wrapping-add-u32 idx 101))
            else if ne-u32 got-err exp-err then wrapping-i32-to-int (wrapping-u32-to-i32 (wrapping-add-u32 idx 201))
            else run-cases blob next-pos (wrapping-add-u32 idx 1) total rx tx

  wrapping-i32-to-int :: I32 -> Int
  wrapping-i32-to-int x = int-from-i64 (i32-to-i64 x)

  main :: Unit ->{IO, MVar} Int
  main _ =
    let dma = engine-dma-alloc 262144 4096 in
    if eq-u64 dma 0 then 999
    else
      let blob = wrapping-u64-to-i64 dma in
      let rx = wrapping-add-i64 blob 196608 in
      let tx = wrapping-add-i64 rx 32768 in
      let got = load-blob "__CORPUS_PATH__" blob 196608 in
      if le-i64 got 4 then
        let _ = engine-dma-free dma 262144 in 998
      else
        let total = read-u32-le blob 0 in
        let rc = run-cases blob 4 0 total rx tx in
        let _ = engine-dma-free dma 262144 in
        rc
"#;

    build_and_run_with_blob("h2-cves-h2spec", src, &blob, 0);
}

// =========================================================================
// 2. Autobahn WebSocket Section 6 (UTF-8 Torture) & Section 7 (Close Codes/Reason)
// =========================================================================

#[test]
fn public_corpus_autobahn_ws_utf8_and_close_live() {
    let doc: Value =
        serde_json::from_str(AUTOBAHN_CORPUS_JSON).expect("parse autobahn_ws_utf8_close.json");
    let utf8_cases = doc["utf8_cases"].as_array().unwrap();
    let frag_cases = doc["fragmented_cases"].as_array().unwrap();
    let close_cases = doc["close_cases"].as_array().unwrap();
    assert!(utf8_cases.len() >= 130);
    assert!(frag_cases.len() >= 7);
    assert!(close_cases.len() >= 30);

    let mut blob = Vec::new();
    // Section A: single-frame UTF-8 cases
    push_u32(&mut blob, utf8_cases.len() as u32);
    for c in utf8_cases {
        let valid = if c["valid"].as_bool().unwrap() { 1u32 } else { 0u32 };
        push_u32(&mut blob, valid);
        push_bytes(&mut blob, &hex_decode(c["payload_hex"].as_str().unwrap()));
    }
    // Section B: fragmented UTF-8 cases
    push_u32(&mut blob, frag_cases.len() as u32);
    for c in frag_cases {
        let expect_ok = if c["expect_ok"].as_bool().unwrap() { 1u32 } else { 0u32 };
        let frags = c["fragments"].as_array().unwrap();
        push_u32(&mut blob, expect_ok);
        push_u32(&mut blob, frags.len() as u32);
        for fr in frags {
            push_u32(&mut blob, fr["opcode"].as_u64().unwrap() as u32);
            push_u32(&mut blob, fr["fin"].as_u64().unwrap() as u32);
            push_bytes(&mut blob, &hex_decode(fr["payload_hex"].as_str().unwrap()));
        }
    }
    // Section C: Close frame cases
    push_u32(&mut blob, close_cases.len() as u32);
    for c in close_cases {
        let fin = c["fin"].as_u64().unwrap() as u32;
        let exp_st = match c["expect_status"].as_str().unwrap() {
            "ok" => 0u32,
            "protocol_error" => 2u32,
            "invalid_utf8" => 3u32,
            other => panic!("unknown status {other}"),
        };
        let exp_code = c["expect_close_code"].as_u64().unwrap() as u32;
        push_u32(&mut blob, fin);
        push_u32(&mut blob, exp_st);
        push_u32(&mut blob, exp_code);
        push_bytes(&mut blob, &hex_decode(c["payload_hex"].as_str().unwrap()));
    }

    let src = r#"
module Main where
  import Data.Bool
  import Data.Bytes
  import Data.Int
  import Data.Machine
  import Data.Nat
  import Data.String
  import Engine.Types
  import Net.Http.WebSocket.Frame
  import Prim.Atomic

  foreign import ccall "open" c-open :: I64 -> I32 ->{IO} I32
  foreign import ccall "read" c-read :: I32 -> I64 -> U64 ->{IO} I64
  foreign import ccall "close" c-close :: I32 ->{IO} I32

  read-u32-le :: I64 -> U32 ->{MVar} U32
  read-u32-le base off = raw-load-u32 (wrapping-add-i64 base (u32-to-i64 off))

  copy-path-dma :: Bytes -> I64 -> Nat -> Nat ->{MVar} Unit
  copy-path-dma src dst i n =
    if i >= n then ()
    else if i < bytes-len src then
      let _ = raw-store-u8 (wrapping-add-i64 dst (nat-to-i64 i)) (bytes-get-u8 src i) in
      copy-path-dma src dst (i + 1) n
    else ()

  read-all :: I32 -> I64 -> I64 -> U64 ->{IO} I64
  read-all fd dst pos cap =
    if ge-u64 (wrapping-i64-to-u64 pos) cap then pos
    else
      let rem = wrapping-sub-u64 cap (wrapping-i64-to-u64 pos) in
      let n = c-read fd (wrapping-add-i64 dst pos) rem in
      if le-i64 n 0 then pos
      else read-all fd dst (wrapping-add-i64 pos n) cap

  load-blob :: String -> I64 -> U64 ->{IO, MVar} I64
  load-blob path dst cap =
    let pb = string-to-bytes path in
    let n = bytes-len pb in
    let _c = copy-path-dma pb dst 0 n in
    let _z = raw-store-u8 (wrapping-add-i64 dst (nat-to-i64 n)) 0 in
    let fd = c-open dst 0 in
    if lt-i32 fd 0 then -1
    else
      let got = read-all fd dst 0 cap in
      let _cl = c-close fd in
      got

  pack-res :: U32 -> U32 -> U64
  pack-res pos rc = bit-or-u64 (wrapping-shl-u64 (u32-to-u64 pos) 32) (u32-to-u64 rc)

  res-pos :: U64 -> U32
  res-pos r = wrapping-u64-to-u32 (wrapping-shr-u64 r 32)

  res-rc :: U64 -> U32
  res-rc r = wrapping-u64-to-u32 r

  run-utf8-cases :: I64 -> U32 -> U32 -> U32 -> I64 ->{MVar} U64
  run-utf8-cases blob pos idx total wire =
    if ge-u32 idx total then pack-res pos 0
    else
      let valid = read-u32-le blob pos in
      let plen = read-u32-le blob (wrapping-add-u32 pos 4) in
      let paddr = wrapping-add-i64 blob (u32-to-i64 (wrapping-add-u32 pos 8)) in
      let next-pos = wrapping-add-u32 (wrapping-add-u32 pos 8) plen in
      let mask-key = wrapping-add-u32 0x13579BDF (wrapping-mul-u32 idx 2654435761) in
      let wlen = ws-frame-encode-masked-raw wire 8192 True ws-op-text mask-key paddr plen in
      if eq-u32 wlen 0 then pack-res next-pos 100
      else
        let ps = ws-parser-init-server ws-default-max-frame-size in
        let fr = ws-parse-frame-dma ps wire 0 wlen in
        let ok = (
          if ne-u32 valid 0 then
            eq-u8 fr.wfr-status ws-parse-ok && eq-u32 fr.wfr-payload-len plen
          else
            eq-u8 fr.wfr-status ws-parse-err-invalid-utf8 && eq-u16 fr.wfr-close-code ws-close-invalid-payload) in
        if not ok then pack-res next-pos (wrapping-add-u32 idx 1)
        else run-utf8-cases blob next-pos (wrapping-add-u32 idx 1) total wire

  run-frag-seq :: I64 -> U32 -> U32 -> U8 -> U8 -> U8 -> I64 -> U32 ->{MVar} U64
  run-frag-seq blob pos rem frag-op utf8-st closed wire failed =
    if eq-u32 rem 0 then pack-res pos (if eq-u32 failed 0 then 1 else 0)
    else
      let op = wrapping-u32-to-u8 (read-u32-le blob pos) in
      let fin-u = read-u32-le blob (wrapping-add-u32 pos 4) in
      let plen = read-u32-le blob (wrapping-add-u32 pos 8) in
      let paddr = wrapping-add-i64 blob (u32-to-i64 (wrapping-add-u32 pos 12)) in
      let next-pos = wrapping-add-u32 (wrapping-add-u32 pos 12) plen in
      if ne-u32 failed 0 then
        run-frag-seq blob next-pos (wrapping-sub-u32 rem 1) frag-op utf8-st closed wire 1
      else
        let fin = ne-u32 fin-u 0 in
        let wlen = ws-frame-encode-masked-raw wire 8192 fin op 0x2468ACE1 paddr plen in
        let ps = WsParserState frag-op utf8-st 1 0 closed 0 0 ws-default-max-frame-size in
        let fr = ws-parse-frame-dma ps wire 0 wlen in
        if eq-u8 fr.wfr-status ws-parse-ok then
          run-frag-seq blob next-pos (wrapping-sub-u32 rem 1) fr.wfr-next-frag-opcode fr.wfr-next-utf8-state fr.wfr-next-closed wire 0
        else
          run-frag-seq blob next-pos (wrapping-sub-u32 rem 1) frag-op utf8-st closed wire 1

  run-frag-cases :: I64 -> U32 -> U32 -> U32 -> I64 ->{MVar} U64
  run-frag-cases blob pos idx total wire =
    if ge-u32 idx total then pack-res pos 0
    else
      let exp-ok = read-u32-le blob pos in
      let n-frags = read-u32-le blob (wrapping-add-u32 pos 4) in
      let sr = run-frag-seq blob (wrapping-add-u32 pos 8) n-frags 0 0 0 wire 0 in
      let next-pos = res-pos sr in
      let got-ok = res-rc sr in
      if ne-u32 got-ok exp-ok then pack-res next-pos (wrapping-add-u32 idx 150)
      else run-frag-cases blob next-pos (wrapping-add-u32 idx 1) total wire

  run-close-cases :: I64 -> U32 -> U32 -> U32 -> I64 ->{MVar} U64
  run-close-cases blob pos idx total wire =
    if ge-u32 idx total then pack-res pos 0
    else
      let fin = ne-u32 (read-u32-le blob pos) 0 in
      let exp-st = wrapping-u32-to-u8 (read-u32-le blob (wrapping-add-u32 pos 4)) in
      let exp-code = wrapping-u32-to-u16 (read-u32-le blob (wrapping-add-u32 pos 8)) in
      let plen = read-u32-le blob (wrapping-add-u32 pos 12) in
      let paddr = wrapping-add-i64 blob (u32-to-i64 (wrapping-add-u32 pos 16)) in
      let next-pos = wrapping-add-u32 (wrapping-add-u32 pos 16) plen in
      let wlen = ws-frame-encode-masked-raw wire 8192 fin ws-op-close 0xCAFEBABE paddr plen in
      if eq-u32 wlen 0 then pack-res next-pos 240
      else
        let ps = ws-parser-init-server ws-default-max-frame-size in
        let fr = ws-parse-frame-dma ps wire 0 wlen in
        if ne-u8 fr.wfr-status exp-st || ne-u16 fr.wfr-close-code exp-code then
          pack-res next-pos (wrapping-add-u32 idx 180)
        else
          run-close-cases blob next-pos (wrapping-add-u32 idx 1) total wire

  main :: Unit ->{IO, MVar} Int
  main _ =
    let dma = engine-dma-alloc 131072 4096 in
    if eq-u64 dma 0 then 250
    else
      let blob = wrapping-u64-to-i64 dma in
      let wire = wrapping-add-i64 blob 98304 in
      let got = load-blob "__CORPUS_PATH__" blob 98304 in
      if le-i64 got 4 then
        let _ = engine-dma-free dma 131072 in 249
      else
        let n-utf8 = read-u32-le blob 0 in
        let r1 = run-utf8-cases blob 4 0 n-utf8 wire in
        if ne-u32 (res-rc r1) 0 then
          let _ = engine-dma-free dma 131072 in int-from-i64 (u32-to-i64 (res-rc r1))
        else
          let p1 = res-pos r1 in
          let n-frag = read-u32-le blob p1 in
          let r2 = run-frag-cases blob (wrapping-add-u32 p1 4) 0 n-frag wire in
          if ne-u32 (res-rc r2) 0 then
            let _ = engine-dma-free dma 131072 in int-from-i64 (u32-to-i64 (res-rc r2))
          else
            let p2 = res-pos r2 in
            let n-close = read-u32-le blob p2 in
            let r3 = run-close-cases blob (wrapping-add-u32 p2 4) 0 n-close wire in
            let _ = engine-dma-free dma 131072 in
            int-from-i64 (u32-to-i64 (res-rc r3))
"#;

    build_and_run_with_blob("autobahn-ws-utf8-close", src, &blob, 0);
}

// =========================================================================
// 3. OWASP / Apache CVE-2021-41773 & CVE-2021-42013 & Overlong UTF-8 Traversal
// =========================================================================

#[test]
fn public_corpus_owasp_path_traversal_cves_live() {
    let doc: Value =
        serde_json::from_str(OWASP_CORPUS_JSON).expect("parse owasp_traversal_cves.json");
    let vecs = doc["vectors"].as_array().unwrap();
    assert!(vecs.len() >= 70, "expected >= 70 OWASP vectors, got {}", vecs.len());

    let mut blob = Vec::new();
    push_u32(&mut blob, vecs.len() as u32);
    for v in vecs {
        let expect_ok = if v["expect"].as_str().unwrap() == "ok" { 1u32 } else { 0u32 };
        push_u32(&mut blob, expect_ok);
        push_bytes(&mut blob, &hex_decode(v["path_hex"].as_str().unwrap()));
        let exp_rel = v
            .get("expected_rel_hex")
            .and_then(|s| s.as_str())
            .map(hex_decode)
            .unwrap_or_default();
        push_bytes(&mut blob, &exp_rel);
    }

    let src = r#"
module Main where
  import Data.Bool
  import Data.Bytes
  import Data.Int
  import Data.Machine
  import Data.Nat
  import Data.String
  import Engine.Types
  import Net.Http.Static
  import Prim.Atomic

  foreign import ccall "open" c-open :: I64 -> I32 ->{IO} I32
  foreign import ccall "read" c-read :: I32 -> I64 -> U64 ->{IO} I64
  foreign import ccall "close" c-close :: I32 ->{IO} I32

  read-u32-le :: I64 -> U32 ->{MVar} U32
  read-u32-le base off = raw-load-u32 (wrapping-add-i64 base (u32-to-i64 off))

  copy-path-dma :: Bytes -> I64 -> Nat -> Nat ->{MVar} Unit
  copy-path-dma src dst i n =
    if i >= n then ()
    else if i < bytes-len src then
      let _ = raw-store-u8 (wrapping-add-i64 dst (nat-to-i64 i)) (bytes-get-u8 src i) in
      copy-path-dma src dst (i + 1) n
    else ()

  read-all :: I32 -> I64 -> I64 -> U64 ->{IO} I64
  read-all fd dst pos cap =
    if ge-u64 (wrapping-i64-to-u64 pos) cap then pos
    else
      let rem = wrapping-sub-u64 cap (wrapping-i64-to-u64 pos) in
      let n = c-read fd (wrapping-add-i64 dst pos) rem in
      if le-i64 n 0 then pos
      else read-all fd dst (wrapping-add-i64 pos n) cap

  load-blob :: String -> I64 -> U64 ->{IO, MVar} I64
  load-blob path dst cap =
    let pb = string-to-bytes path in
    let n = bytes-len pb in
    let _c = copy-path-dma pb dst 0 n in
    let _z = raw-store-u8 (wrapping-add-i64 dst (nat-to-i64 n)) 0 in
    let fd = c-open dst 0 in
    if lt-i32 fd 0 then -1
    else
      let got = read-all fd dst 0 cap in
      let _cl = c-close fd in
      got

  mem-eq :: I64 -> I64 -> U32 ->{MVar} Bool
  mem-eq a b rem =
    if eq-u32 rem 0 then True
    else if ne-u8 (raw-load-u8 a) (raw-load-u8 b) then False
    else mem-eq (wrapping-add-i64 a 1) (wrapping-add-i64 b 1) (wrapping-sub-u32 rem 1)

  run-vecs :: I64 -> U32 -> U32 -> U32 -> I64 -> I64 -> I64 -> U32 ->{MVar} Int
  run-vecs blob pos idx total out-rel out-full root-addr root-len =
    if ge-u32 idx total then 0
    else
      let exp-ok = ne-u32 (read-u32-le blob pos) 0 in
      let plen = read-u32-le blob (wrapping-add-u32 pos 4) in
      let paddr = wrapping-add-i64 blob (u32-to-i64 (wrapping-add-u32 pos 8)) in
      let p2 = wrapping-add-u32 (wrapping-add-u32 pos 8) plen in
      let elen = read-u32-le blob p2 in
      let eaddr = wrapping-add-i64 blob (u32-to-i64 (wrapping-add-u32 p2 4)) in
      let next-pos = wrapping-add-u32 (wrapping-add-u32 p2 4) elen in
      let r1 = static-resolve-path-dma paddr plen 0 0 out-rel 2048 in
      let r2 = static-resolve-full-path-dma root-addr root-len paddr plen 0 0 out-full 2048 in
      if exp-ok then
        if ne-u8 r1.sp-status static-path-ok || ne-u8 r2.sp-status static-path-ok then
          int-from-i64 (u32-to-i64 (wrapping-add-u32 idx 201))
        else if ne-u32 r1.sp-len elen || not (mem-eq out-rel eaddr elen) then
          int-from-i64 (u32-to-i64 (wrapping-add-u32 idx 401))
        else
          -- Verify full path starts strictly with "/srv/www/"
          if not (mem-eq out-full root-addr root-len) || ne-u8 (raw-load-u8 (wrapping-add-i64 out-full (u32-to-i64 root-len))) 47 then
            int-from-i64 (u32-to-i64 (wrapping-add-u32 idx 601))
          else
            run-vecs blob next-pos (wrapping-add-u32 idx 1) total out-rel out-full root-addr root-len
      else
        if eq-u8 r1.sp-status static-path-ok || eq-u8 r2.sp-status static-path-ok then
          int-from-i64 (u32-to-i64 (wrapping-add-u32 idx 1))
        else
          run-vecs blob next-pos (wrapping-add-u32 idx 1) total out-rel out-full root-addr root-len

  main :: Unit ->{IO, MVar} Int
  main _ =
    let dma = engine-dma-alloc 65536 4096 in
    if eq-u64 dma 0 then 999
    else
      let blob = wrapping-u64-to-i64 dma in
      let out-rel = wrapping-add-i64 blob 49152 in
      let out-full = wrapping-add-i64 out-rel 4096 in
      let root-addr = wrapping-add-i64 out-full 4096 in
      -- "/srv/www" (8 bytes)
      let _0 = raw-store-u8 root-addr 47 in
      let _1 = raw-store-u8 (wrapping-add-i64 root-addr 1) 115 in
      let _2 = raw-store-u8 (wrapping-add-i64 root-addr 2) 114 in
      let _3 = raw-store-u8 (wrapping-add-i64 root-addr 3) 118 in
      let _4 = raw-store-u8 (wrapping-add-i64 root-addr 4) 47 in
      let _5 = raw-store-u8 (wrapping-add-i64 root-addr 5) 119 in
      let _6 = raw-store-u8 (wrapping-add-i64 root-addr 6) 119 in
      let _7 = raw-store-u8 (wrapping-add-i64 root-addr 7) 119 in
      let got = load-blob "__CORPUS_PATH__" blob 49152 in
      if le-i64 got 4 then
        let _ = engine-dma-free dma 65536 in 998
      else
        let total = read-u32-le blob 0 in
        let rc = run-vecs blob 4 0 total out-rel out-full root-addr 8 in
        let _ = engine-dma-free dma 65536 in
        rc
"#;

    build_and_run_with_blob("owasp-traversal-cves", src, &blob, 0);
}

// =========================================================================
// 4. Google Project Wycheproof AES-GCM & ChaCha20-Poly1305 + QUIC & RESP
// =========================================================================

#[test]
fn public_corpus_wycheproof_aead_quic_resp_live() {
    let doc: Value = serde_json::from_str(WYCHEPROOF_CORPUS_JSON)
        .expect("parse wycheproof_aead_quic_resp.json");
    let aes_vecs = doc["wycheproof_aes_gcm"].as_array().unwrap();
    let chacha_vecs = doc["wycheproof_chacha20_poly1305"].as_array().unwrap();
    let qvi_vecs = doc["quic_varint_cases"].as_array().unwrap();
    let qfr_vecs = doc["quic_frame_cases"].as_array().unwrap();
    let qpk_vecs = doc["quic_packet_cases"].as_array().unwrap();
    let rval_vecs = doc["resp_value_cases"].as_array().unwrap();
    let rcmd_vecs = doc["resp_command_cases"].as_array().unwrap();

    assert!(aes_vecs.len() >= 80);
    assert!(chacha_vecs.len() >= 40);
    assert!(qvi_vecs.len() >= 10);
    assert!(qfr_vecs.len() >= 20);
    assert!(qpk_vecs.len() >= 10);
    assert!(rval_vecs.len() >= 30);
    assert!(rcmd_vecs.len() >= 10);

    let mut blob = Vec::new();
    // Group 1: All Wycheproof AEAD vectors (suite: 1=AES-128-GCM, 2=AES-256-GCM, 3=ChaCha20-Poly1305)
    let total_aead = aes_vecs.len() + chacha_vecs.len();
    push_u32(&mut blob, total_aead as u32);
    for v in aes_vecs.iter().chain(chacha_vecs.iter()) {
        let key = hex_decode(v["key"].as_str().unwrap());
        let iv = hex_decode(v["iv"].as_str().unwrap());
        let aad = hex_decode(v["aad"].as_str().unwrap());
        let msg = hex_decode(v["msg"].as_str().unwrap());
        let ct = hex_decode(v["ct"].as_str().unwrap());
        let tag = hex_decode(v["tag"].as_str().unwrap());
        let is_chacha = std::ptr::eq(v, chacha_vecs.first().unwrap_or(v))
            || chacha_vecs.iter().any(|cv| std::ptr::eq(cv, v));
        let suite: u32 = if is_chacha {
            3
        } else if key.len() == 16 {
            1
        } else {
            2
        };
        let valid: u32 = if v["result"].as_str().unwrap() == "valid" { 1 } else { 0 };
        push_u32(&mut blob, suite);
        push_u32(&mut blob, valid);
        push_bytes(&mut blob, &key);
        push_bytes(&mut blob, &iv);
        push_bytes(&mut blob, &aad);
        push_bytes(&mut blob, &msg);
        push_bytes(&mut blob, &ct);
        push_bytes(&mut blob, &tag);
    }

    // Group 2: QUIC varint cases
    push_u32(&mut blob, qvi_vecs.len() as u32);
    for c in qvi_vecs {
        let ok = if c["expect_ok"].as_bool().unwrap() { 1u32 } else { 0u32 };
        let val = c.get("expect_val").and_then(|x| x.as_u64()).unwrap_or(0);
        let clen = c.get("expect_len").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
        push_u32(&mut blob, ok);
        push_u32(&mut blob, clen);
        push_u64(&mut blob, val);
        push_bytes(&mut blob, &hex_decode(c["hex"].as_str().unwrap()));
    }

    // Group 3: QUIC frame cases
    push_u32(&mut blob, qfr_vecs.len() as u32);
    for c in qfr_vecs {
        let ok = if c["expect_ok"].as_bool().unwrap() { 1u32 } else { 0u32 };
        push_u32(&mut blob, ok);
        push_bytes(&mut blob, &hex_decode(c["hex"].as_str().unwrap()));
    }

    // Group 4: QUIC packet cases
    push_u32(&mut blob, qpk_vecs.len() as u32);
    for c in qpk_vecs {
        let ok = if c["expect_ok"].as_bool().unwrap() { 1u32 } else { 0u32 };
        let dcid_len = c["short_dcid_len"].as_u64().unwrap() as u32;
        push_u32(&mut blob, ok);
        push_u32(&mut blob, dcid_len);
        push_bytes(&mut blob, &hex_decode(c["hex"].as_str().unwrap()));
    }

    // Group 5: RESP2/RESP3 value cases
    push_u32(&mut blob, rval_vecs.len() as u32);
    for c in rval_vecs {
        let ok = if c["expect"].as_str().unwrap() == "ok" { 1u32 } else { 0u32 };
        push_u32(&mut blob, ok);
        push_bytes(&mut blob, &hex_decode(c["hex"].as_str().unwrap()));
    }

    // Group 6: RESP command cases
    push_u32(&mut blob, rcmd_vecs.len() as u32);
    for c in rcmd_vecs {
        let ok = if c["expect"].as_str().unwrap() == "ok" { 1u32 } else { 0u32 };
        push_u32(&mut blob, ok);
        push_bytes(&mut blob, &hex_decode(c["hex"].as_str().unwrap()));
    }

    let src = r#"
module Main where
  import Crypto.Tls
  import Data.Bool
  import Data.Bytes
  import Data.Int
  import Data.Machine
  import Data.Nat
  import Data.String
  import Engine.Types
  import Net.Tls.Fast
  import Net.Quic.Types
  import Net.Quic.Varint
  import Net.Quic.Frame
  import Net.Quic.Packet
  import Prim.Atomic
  import Store.Kv.Resp

  foreign import ccall "open" c-open :: I64 -> I32 ->{IO} I32
  foreign import ccall "read" c-read :: I32 -> I64 -> U64 ->{IO} I64
  foreign import ccall "close" c-close :: I32 ->{IO} I32

  read-u32-le :: I64 -> U32 ->{MVar} U32
  read-u32-le base off = raw-load-u32 (wrapping-add-i64 base (u32-to-i64 off))

  read-u64-le :: I64 -> U32 ->{MVar} U64
  read-u64-le base off = raw-load-u64 (wrapping-add-i64 base (u32-to-i64 off))

  copy-path-dma :: Bytes -> I64 -> Nat -> Nat ->{MVar} Unit
  copy-path-dma src dst i n =
    if i >= n then ()
    else if i < bytes-len src then
      let _ = raw-store-u8 (wrapping-add-i64 dst (nat-to-i64 i)) (bytes-get-u8 src i) in
      copy-path-dma src dst (i + 1) n
    else ()

  read-all :: I32 -> I64 -> I64 -> U64 ->{IO} I64
  read-all fd dst pos cap =
    if ge-u64 (wrapping-i64-to-u64 pos) cap then pos
    else
      let rem = wrapping-sub-u64 cap (wrapping-i64-to-u64 pos) in
      let n = c-read fd (wrapping-add-i64 dst pos) rem in
      if le-i64 n 0 then pos
      else read-all fd dst (wrapping-add-i64 pos n) cap

  load-blob :: String -> I64 -> U64 ->{IO, MVar} I64
  load-blob path dst cap =
    let pb = string-to-bytes path in
    let n = bytes-len pb in
    let _c = copy-path-dma pb dst 0 n in
    let _z = raw-store-u8 (wrapping-add-i64 dst (nat-to-i64 n)) 0 in
    let fd = c-open dst 0 in
    if lt-i32 fd 0 then -1
    else
      let got = read-all fd dst 0 cap in
      let _cl = c-close fd in
      got

  dma-copy-raw :: I64 -> I64 -> U32 ->{MVar} Unit
  dma-copy-raw dst src rem =
    if eq-u32 rem 0 then ()
    else
      let _ = raw-store-u8 dst (raw-load-u8 src) in
      dma-copy-raw (wrapping-add-i64 dst 1) (wrapping-add-i64 src 1) (wrapping-sub-u32 rem 1)

  mem-eq :: I64 -> I64 -> U32 ->{MVar} Bool
  mem-eq a b rem =
    if eq-u32 rem 0 then True
    else if ne-u8 (raw-load-u8 a) (raw-load-u8 b) then False
    else mem-eq (wrapping-add-i64 a 1) (wrapping-add-i64 b 1) (wrapping-sub-u32 rem 1)

  mem-all-zero :: I64 -> U32 ->{MVar} Bool
  mem-all-zero a rem =
    if eq-u32 rem 0 then True
    else if ne-u8 (raw-load-u8 a) 0 then False
    else mem-all-zero (wrapping-add-i64 a 1) (wrapping-sub-u32 rem 1)

  dma-to-bytes-loop :: I64 -> Bytes -> Nat -> Nat ->{MVar} Unit
  dma-to-bytes-loop src dst i n =
    if i >= n then ()
    else if i < bytes-len dst then
      let _ = bytes-set-u8 dst i (raw-load-u8 (wrapping-add-i64 src (nat-to-i64 i))) in
      dma-to-bytes-loop src dst (i + 1) n
    else ()

  dma-to-bytes :: I64 -> U32 ->{MVar} Bytes
  dma-to-bytes src len =
    let n = u32-to-nat len in
    let b = bytes-new n in
    let _ = dma-to-bytes-loop src b 0 n in
    b

  suite-from-u32 :: U32 -> TlsCipherSuite
  suite-from-u32 s =
    if eq-u32 s 1 then TlsAes128GcmSha256
    else if eq-u32 s 2 then TlsAes256GcmSha384
    else TlsChacha20Poly1305Sha256

  pack-res :: U32 -> U32 -> U64
  pack-res pos rc = bit-or-u64 (wrapping-shl-u64 (u32-to-u64 pos) 32) (u32-to-u64 rc)

  res-pos :: U64 -> U32
  res-pos r = wrapping-u64-to-u32 (wrapping-shr-u64 r 32)

  res-rc :: U64 -> U32
  res-rc r = wrapping-u64-to-u32 r

  -- Group 1: Wycheproof AES-128-GCM, AES-256-GCM, ChaCha20-Poly1305 live seal & open
  run-wycheproof :: I64 -> U32 -> U32 -> U32 -> I64 ->{IO, MVar} U64
  run-wycheproof blob pos idx total work =
    if ge-u32 idx total then pack-res pos 0
    else
      let suite-u = read-u32-le blob pos in
      let valid = ne-u32 (read-u32-le blob (wrapping-add-u32 pos 4)) 0 in
      let klen = read-u32-le blob (wrapping-add-u32 pos 8) in
      let kaddr = wrapping-add-i64 blob (u32-to-i64 (wrapping-add-u32 pos 12)) in
      let p1 = wrapping-add-u32 (wrapping-add-u32 pos 12) klen in
      let ivlen = read-u32-le blob p1 in
      let ivaddr = wrapping-add-i64 blob (u32-to-i64 (wrapping-add-u32 p1 4)) in
      let p2 = wrapping-add-u32 (wrapping-add-u32 p1 4) ivlen in
      let aadlen = read-u32-le blob p2 in
      let aadaddr = wrapping-add-i64 blob (u32-to-i64 (wrapping-add-u32 p2 4)) in
      let p3 = wrapping-add-u32 (wrapping-add-u32 p2 4) aadlen in
      let msglen = read-u32-le blob p3 in
      let msgaddr = wrapping-add-i64 blob (u32-to-i64 (wrapping-add-u32 p3 4)) in
      let p4 = wrapping-add-u32 (wrapping-add-u32 p3 4) msglen in
      let ctlen = read-u32-le blob p4 in
      let ctaddr = wrapping-add-i64 blob (u32-to-i64 (wrapping-add-u32 p4 4)) in
      let p5 = wrapping-add-u32 (wrapping-add-u32 p4 4) ctlen in
      let taglen = read-u32-le blob p5 in
      let tagaddr = wrapping-add-i64 blob (u32-to-i64 (wrapping-add-u32 p5 4)) in
      let next-pos = wrapping-add-u32 (wrapping-add-u32 p5 4) taglen in
      let key-b = dma-to-bytes kaddr klen in
      let iv-b = dma-to-bytes ivaddr ivlen in
      let akey = tls-aead-key-new (suite-from-u32 suite-u) key-b iv-b in
      if not (tls-aead-key-is-valid akey) then pack-res next-pos 240
      else if valid then
        let _c1 = dma-copy-raw work msgaddr msglen in
        let sealed = tls-fast-aead-seal-in-place akey 0 work msglen aadaddr aadlen in
        let ct-ok = sealed && eq-u32 msglen ctlen && mem-eq work ctaddr ctlen in
        let tag-ok = eq-u32 taglen 16 && mem-eq (wrapping-add-i64 work (u32-to-i64 ctlen)) tagaddr 16 in
        let opened = if ct-ok && tag-ok then tls-fast-aead-open-in-place akey 0 work ctlen aadaddr aadlen else False in
        let pt-ok = opened && mem-eq work msgaddr msglen in
        let _d = tls-aead-key-destroy akey in
        if not (ct-ok && tag-ok && pt-ok) then
          pack-res next-pos (wrapping-add-u32 idx 1)
        else
          run-wycheproof blob next-pos (wrapping-add-u32 idx 1) total work
      else
        let _c1 = dma-copy-raw work ctaddr ctlen in
        let _c2 = dma-copy-raw (wrapping-add-i64 work (u32-to-i64 ctlen)) tagaddr taglen in
        let opened = tls-fast-aead-open-in-place akey 0 work ctlen aadaddr aadlen in
        let zeroed = mem-all-zero work ctlen in
        let _d = tls-aead-key-destroy akey in
        if opened || not zeroed then
          pack-res next-pos (wrapping-add-u32 idx 101)
        else
          run-wycheproof blob next-pos (wrapping-add-u32 idx 1) total work

  -- Group 2: QUIC Varint cases
  run-qvi :: I64 -> U32 -> U32 -> U32 ->{MVar} U64
  run-qvi blob pos idx total =
    if ge-u32 idx total then pack-res pos 0
    else
      let exp-ok = ne-u32 (read-u32-le blob pos) 0 in
      let exp-len = read-u32-le blob (wrapping-add-u32 pos 4) in
      let exp-val = read-u64-le blob (wrapping-add-u32 pos 8) in
      let dlen = read-u32-le blob (wrapping-add-u32 pos 16) in
      let daddr = wrapping-add-i64 blob (u32-to-i64 (wrapping-add-u32 pos 20)) in
      let next-pos = wrapping-add-u32 (wrapping-add-u32 pos 20) dlen in
      let r = quic-varint-decode-raw daddr 0 dlen in
      let ok = (
        if exp-ok then varint-decoded-ok r && eq-u32 r.consumed exp-len && eq-u64 r.val exp-val
        else not (varint-decoded-ok r)) in
      if not ok then pack-res next-pos (wrapping-add-u32 idx 150)
      else run-qvi blob next-pos (wrapping-add-u32 idx 1) total

  -- Group 3: QUIC Frame cases
  run-qfr :: I64 -> U32 -> U32 -> U32 ->{MVar} U64
  run-qfr blob pos idx total =
    if ge-u32 idx total then pack-res pos 0
    else
      let exp-ok = ne-u32 (read-u32-le blob pos) 0 in
      let dlen = read-u32-le blob (wrapping-add-u32 pos 4) in
      let daddr = wrapping-add-i64 blob (u32-to-i64 (wrapping-add-u32 pos 8)) in
      let next-pos = wrapping-add-u32 (wrapping-add-u32 pos 8) dlen in
      let fr = quic-frame-decode-raw daddr 0 dlen in
      if quic-frame-ok fr /= exp-ok then
        pack-res next-pos (wrapping-add-u32 idx 165)
      else run-qfr blob next-pos (wrapping-add-u32 idx 1) total

  -- Group 4: QUIC Packet unprotect cases (using a real derived Initial key)
  run-qpk :: QuicCryptoKey -> I64 -> U32 -> U32 -> U32 -> I64 ->{MVar} U64
  run-qpk qkey blob pos idx total work =
    if ge-u32 idx total then pack-res pos 0
    else
      let exp-ok = ne-u32 (read-u32-le blob pos) 0 in
      let dcid-len = read-u32-le blob (wrapping-add-u32 pos 4) in
      let dlen = read-u32-le blob (wrapping-add-u32 pos 8) in
      let daddr = wrapping-add-i64 blob (u32-to-i64 (wrapping-add-u32 pos 12)) in
      let next-pos = wrapping-add-u32 (wrapping-add-u32 pos 12) dlen in
      let _cp = dma-copy-raw work daddr dlen in
      let hdr = quic-packet-unprotect-in-place qkey work dlen dcid-len quic-pn-none in
      if quic-packet-header-ok hdr /= exp-ok then
        pack-res next-pos (wrapping-add-u32 idx 195)
      else run-qpk qkey blob next-pos (wrapping-add-u32 idx 1) total work

  -- Group 5: RESP2/RESP3 Value cases
  run-rval :: I64 -> U32 -> U32 -> U32 ->{MVar} U64
  run-rval blob pos idx total =
    if ge-u32 idx total then pack-res pos 0
    else
      let exp-ok = ne-u32 (read-u32-le blob pos) 0 in
      let dlen = read-u32-le blob (wrapping-add-u32 pos 4) in
      let daddr = wrapping-add-i64 blob (u32-to-i64 (wrapping-add-u32 pos 8)) in
      let next-pos = wrapping-add-u32 (wrapping-add-u32 pos 8) dlen in
      let rv = resp-parse-value daddr 0 dlen 1 in
      let ok = (if exp-ok then resp-status-is-ok rv.rv-status else resp-status-is-err rv.rv-status) in
      if not ok then pack-res next-pos (wrapping-add-u32 idx 210)
      else run-rval blob next-pos (wrapping-add-u32 idx 1) total

  -- Group 6: RESP Command cases
  run-rcmd :: I64 -> U32 -> U32 -> U32 -> I64 ->{MVar} U64
  run-rcmd blob pos idx total args-out =
    if ge-u32 idx total then pack-res pos 0
    else
      let exp-ok = ne-u32 (read-u32-le blob pos) 0 in
      let dlen = read-u32-le blob (wrapping-add-u32 pos 4) in
      let daddr = wrapping-add-i64 blob (u32-to-i64 (wrapping-add-u32 pos 8)) in
      let next-pos = wrapping-add-u32 (wrapping-add-u32 pos 8) dlen in
      let cv = resp-parse-command daddr 0 dlen 1 args-out 0 16 in
      let ok = (if exp-ok then resp-status-is-ok cv.rc-status else resp-status-is-err cv.rc-status) in
      if not ok then pack-res next-pos (wrapping-add-u32 idx 245)
      else run-rcmd blob next-pos (wrapping-add-u32 idx 1) total args-out

  main :: Unit ->{IO, MVar} Int
  main _ =
    let dma = engine-dma-alloc 262144 4096 in
    if eq-u64 dma 0 then 254
    else
      let blob = wrapping-u64-to-i64 dma in
      let work = wrapping-add-i64 blob 229376 in
      let args-out = wrapping-add-i64 work 16384 in
      let got = load-blob "__CORPUS_PATH__" blob 229376 in
      if le-i64 got 4 then
        let _ = engine-dma-free dma 262144 in 253
      else
        let n-aead = read-u32-le blob 0 in
        let r1 = run-wycheproof blob 4 0 n-aead work in
        if ne-u32 (res-rc r1) 0 then
          let _ = engine-dma-free dma 262144 in int-from-i64 (u32-to-i64 (res-rc r1))
        else
          let p1 = res-pos r1 in
          let n-qvi = read-u32-le blob p1 in
          let r2 = run-qvi blob (wrapping-add-u32 p1 4) 0 n-qvi in
          if ne-u32 (res-rc r2) 0 then
            let _ = engine-dma-free dma 262144 in int-from-i64 (u32-to-i64 (res-rc r2))
          else
            let p2 = res-pos r2 in
            let n-qfr = read-u32-le blob p2 in
            let r3 = run-qfr blob (wrapping-add-u32 p2 4) 0 n-qfr in
            if ne-u32 (res-rc r3) 0 then
              let _ = engine-dma-free dma 262144 in int-from-i64 (u32-to-i64 (res-rc r3))
            else
              let p3 = res-pos r3 in
              let dcid = conn-id-make 0x0807060504030201 0 0 8 in
              case quic-initial-crypto-keys-new dcid of
                (ck, sk) ->
                  let n-qpk = read-u32-le blob p3 in
                  let r4 = run-qpk ck blob (wrapping-add-u32 p3 4) 0 n-qpk work in
                  let _d1 = quic-crypto-key-destroy ck in
                  let _d2 = quic-crypto-key-destroy sk in
                  if ne-u32 (res-rc r4) 0 then
                    let _ = engine-dma-free dma 262144 in int-from-i64 (u32-to-i64 (res-rc r4))
                  else
                    let p4 = res-pos r4 in
                    let n-rval = read-u32-le blob p4 in
                    let r5 = run-rval blob (wrapping-add-u32 p4 4) 0 n-rval in
                    if ne-u32 (res-rc r5) 0 then
                      let _ = engine-dma-free dma 262144 in int-from-i64 (u32-to-i64 (res-rc r5))
                    else
                      let p5 = res-pos r5 in
                      let n-rcmd = read-u32-le blob p5 in
                      let r6 = run-rcmd blob (wrapping-add-u32 p5 4) 0 n-rcmd args-out in
                      let _ = engine-dma-free dma 262144 in
                      int-from-i64 (u32-to-i64 (res-rc r6))
"#;

    build_and_run_with_blob("wycheproof-aead-quic-resp", src, &blob, 0);
}
