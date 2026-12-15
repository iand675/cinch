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

    let src = common::cinch_corpus::source("public_corpus_h2_ws_sec", "public_corpus_h2_cves_and_h2spec_live");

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

    let src = common::cinch_corpus::source("public_corpus_h2_ws_sec", "public_corpus_autobahn_ws_utf8_and_close_live");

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

    let src = common::cinch_corpus::source("public_corpus_h2_ws_sec", "public_corpus_owasp_path_traversal_cves_live");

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

    let src = common::cinch_corpus::source("public_corpus_h2_ws_sec", "public_corpus_wycheproof_aead_quic_resp_live");

    build_and_run_with_blob("wycheproof-aead-quic-resp", src, &blob, 0);
}
