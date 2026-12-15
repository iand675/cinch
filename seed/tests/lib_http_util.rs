//! Integration and unit verification for:
//! - `Effect.Http` TLS 1.3 HTTPS client (`http-request-tls`, `http-request-tls-max`, `http-get-tls`)
//! - `Effect.Http.Server` TCP listener serving (`http-serve-listener-n`, `http-listen-and-serve-with`),
//!   TLS 1.3 HTTPS server (`http-serve-tls`, `http-serve-tls-with`, `http-serve-tls-listener-n`),
//!   and TLS-aware `HttpClient` (`http-client-with-tls`, `http-client-do-tls`, `http-client-get-tls`,
//!   `http-client-post-tls`)
//! - `Effect.Http.Util` (`dump-request`, `dump-response`, `chunked-encode`, `chunked-decode`,
//!   `strip-hop-by-hop-headers`, and HTTP/HTTPS `ReverseProxy`)
//! - `Effect.Smtp` TLS 1.3 implicit SMTPS (`smtp-dial-tls`, `smtp-send-mail-tls`) and RFC 3207
//!   `STARTTLS` (`smtp-starttls`, `smtp-send-mail-starttls`, `smtp-tls-*`)
mod common;

use serde_json::Value;
use std::io::{Read, Write};
use std::net::TcpListener;

/// All source-distributed prelude modules transitively required by `Effect.Http`,
/// `Effect.Http.Server`, `Effect.Http.Util`, `Effect.Smtp`, and `Effect.Tls`.
const DEPS: &[(&str, &str)] = &[
    ("data/bytes/build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
    ("data/bytes/utf8.cinch", include_str!("../prelude/data/bytes/utf8.cinch")),
    ("data/bytes/word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
    ("data/unicode/tables.cinch", include_str!("../prelude/data/unicode/tables.cinch")),
    ("data/unicode/kernel.cinch", include_str!("../prelude/data/unicode/kernel.cinch")),
    ("data/ip-addr.cinch", include_str!("../prelude/data/ip-addr.cinch")),
    ("data/net-ip.cinch", include_str!("../prelude/data/net-ip.cinch")),
    ("data/cookie-jar.cinch", include_str!("../prelude/data/cookie-jar.cinch")),
    ("effect/stream.cinch", include_str!("../prelude/effect/stream.cinch")),
    ("effect/net.cinch", include_str!("../prelude/effect/net.cinch")),
    ("effect/random.cinch", include_str!("../prelude/effect/random.cinch")),
    ("text/asn1.cinch", include_str!("../prelude/text/asn1.cinch")),
    ("text/base64.cinch", include_str!("../prelude/text/base64.cinch")),
    ("text/base64/encoding.cinch", include_str!("../prelude/text/base64/encoding.cinch")),
    ("text/binary.cinch", include_str!("../prelude/text/binary.cinch")),
    ("text/cookie.cinch", include_str!("../prelude/text/cookie.cinch")),
    ("text/digest.cinch", include_str!("../prelude/text/digest.cinch")),
    ("text/hex.cinch", include_str!("../prelude/text/hex.cinch")),
    ("text/md5.cinch", include_str!("../prelude/text/md5.cinch")),
    ("text/pem.cinch", include_str!("../prelude/text/pem.cinch")),
    ("text/punycode.cinch", include_str!("../prelude/text/punycode.cinch")),
    ("text/sha1.cinch", include_str!("../prelude/text/sha1.cinch")),
    ("text/sha256.cinch", include_str!("../prelude/text/sha256.cinch")),
    ("text/sha512.cinch", include_str!("../prelude/text/sha512.cinch")),
    ("text/text-proto.cinch", include_str!("../prelude/text/text-proto.cinch")),
    ("text/uri.cinch", include_str!("../prelude/text/uri.cinch")),
    ("text/url.cinch", include_str!("../prelude/text/url.cinch")),
    ("text/url/codec.cinch", include_str!("../prelude/text/url/codec.cinch")),
    ("text/url/error.cinch", include_str!("../prelude/text/url/error.cinch")),
    ("text/url/ip.cinch", include_str!("../prelude/text/url/ip.cinch")),
    ("text/url/model.cinch", include_str!("../prelude/text/url/model.cinch")),
    ("text/url/parser.cinch", include_str!("../prelude/text/url/parser.cinch")),
    ("text/url/query.cinch", include_str!("../prelude/text/url/query.cinch")),
    ("text/url/resolve.cinch", include_str!("../prelude/text/url/resolve.cinch")),
    ("text/url/scan.cinch", include_str!("../prelude/text/url/scan.cinch")),
    ("text/url/userinfo.cinch", include_str!("../prelude/text/url/userinfo.cinch")),
    ("text/http.cinch", include_str!("../prelude/text/http.cinch")),
    ("text/smtp.cinch", include_str!("../prelude/text/smtp.cinch")),
    ("text/sha3.cinch", include_str!("../prelude/text/sha3.cinch")),
    ("crypto/constant-time.cinch", include_str!("../prelude/crypto/constant-time.cinch")),
    ("crypto/hmac.cinch", include_str!("../prelude/crypto/hmac.cinch")),
    ("crypto/kdf.cinch", include_str!("../prelude/crypto/kdf.cinch")),
    ("crypto/cipher.cinch", include_str!("../prelude/crypto/cipher.cinch")),
    ("crypto/aes.cinch", include_str!("../prelude/crypto/aes.cinch")),
    ("crypto/chacha20-poly1305.cinch", include_str!("../prelude/crypto/chacha20-poly1305.cinch")),
    ("crypto/p256.cinch", include_str!("../prelude/crypto/p256.cinch")),
    ("crypto/p384.cinch", include_str!("../prelude/crypto/p384.cinch")),
    ("crypto/ecdsa.cinch", include_str!("../prelude/crypto/ecdsa.cinch")),
    ("crypto/field25519.cinch", include_str!("../prelude/crypto/field25519.cinch")),
    ("crypto/ed25519.cinch", include_str!("../prelude/crypto/ed25519.cinch")),
    ("crypto/x25519.cinch", include_str!("../prelude/crypto/x25519.cinch")),
    ("crypto/ml-kem.cinch", include_str!("../prelude/crypto/ml-kem.cinch")),
    ("crypto/ml-dsa.cinch", include_str!("../prelude/crypto/ml-dsa.cinch")),
    ("crypto/rsa.cinch", include_str!("../prelude/crypto/rsa.cinch")),
    ("crypto/pkix.cinch", include_str!("../prelude/crypto/pkix.cinch")),
    ("crypto/x509.cinch", include_str!("../prelude/crypto/x509.cinch")),
    ("crypto/tls.cinch", include_str!("../prelude/crypto/tls.cinch")),
    ("effect/tls.cinch", include_str!("../prelude/effect/tls.cinch")),
    ("effect/http.cinch", include_str!("../prelude/effect/http.cinch")),
    ("effect/http/server.cinch", include_str!("../prelude/effect/http/server.cinch")),
    ("effect/http/util.cinch", include_str!("../prelude/effect/http/util.cinch")),
    ("effect/smtp.cinch", include_str!("../prelude/effect/smtp.cinch")),
];

fn run_cinch(tag: &str, main_src: &str) -> i32 {
    let mut files: Vec<(&str, &str)> = DEPS.to_vec();
    files.push(("Main.cinch", main_src));
    let dir = common::project(tag, &files);
    let code = common::run(&dir, "Main.cinch");
    common::cleanup(&dir);
    code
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

fn ecdsa_fixture_pems() -> (String, String, String) {
    let f: Value = serde_json::from_str(include_str!("fixtures/tls-vectors.json")).unwrap();
    let ec = &f["certs"][1];
    (
        ec["root_pem"].as_str().unwrap().to_string(),
        ec["chain_pem"].as_str().unwrap().to_string(),
        ec["key_pem"].as_str().unwrap().to_string(),
    )
}

/// Canonical documentation checks on `Effect.Http.Util`, `Effect.Http.Server`, and `Effect.Smtp`.
#[test]
fn http_util_and_tls_modules_have_canonical_documentation() {
    common::assert_documented(
        "Effect.Http.Util",
        include_str!("../prelude/effect/http/util.cinch"),
    );
    common::assert_documented(
        "Effect.Http.Server",
        include_str!("../prelude/effect/http/server.cinch"),
    );
    common::assert_documented(
        "Effect.Smtp",
        include_str!("../prelude/effect/smtp.cinch"),
    );
}

/// Pure `Effect.Http.Util` verification: `dump-request`, `dump-response`, `chunked-encode`,
/// `chunked-decode`, and `strip-hop-by-hop-headers`.
#[test]
fn http_util_pure_dump_chunked_and_hop_by_hop() {
    let main = common::cinch_corpus::source("lib_http_util", "http_util_pure_dump_chunked_and_hop_by_hop");
    let code = run_cinch("http_util_pure", main);
    assert_eq!(code, 200, "http_util_pure failed with code {code}");
}

/// Live loopback TCP tests for standalone Cinch `http-serve-listener-n` / `http-listen-and-serve-with`,
/// `http-get "https://..."` returning `Err HttpNoTls`, and full 3-hop `ReverseProxy` (Cinch client ->
/// Cinch `http-serve-listener-n` with `reverse-proxy-handler` -> Rust loopback backend) plus 502 error handling.
#[test]
fn http_listener_and_reverse_proxy_live_loopback() {
    let backend = TcpListener::bind("127.0.0.1:0").expect("bind backend");
    let back_port = backend.local_addr().unwrap().port();

    std::thread::spawn(move || {
        if let Ok((mut s, _)) = backend.accept() {
            let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(10)));
            let mut raw = Vec::new();
            let mut buf = [0u8; 4096];
            let mut head_end = None;
            let mut content_len = 0usize;
            loop {
                match s.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        raw.extend_from_slice(&buf[..n]);
                        if head_end.is_none() {
                            if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                                head_end = Some(pos + 4);
                                let head_str = String::from_utf8_lossy(&raw[..pos]);
                                for line in head_str.lines().skip(1) {
                                    if let Some((k, v)) = line.split_once(':') {
                                        if k.eq_ignore_ascii_case("content-length") {
                                            content_len = v.trim().parse().unwrap_or(0);
                                        }
                                    }
                                }
                            }
                        }
                        if let Some(he) = head_end {
                            if raw.len() >= he + content_len {
                                break;
                            }
                        }
                    }
                }
            }
            let req_str = String::from_utf8_lossy(&raw);
            let mut lines = req_str.split("\r\n");
            let req_line = lines.next().unwrap_or("");
            let req_path = req_line.split_whitespace().nth(1).unwrap_or("");
            let mut host = String::new();
            let mut xff = String::new();
            let mut xfh = String::new();
            let mut xfp = String::new();
            let mut xrw = String::new();
            let mut hop_leaked = false;
            for line in lines {
                if line.is_empty() {
                    break;
                }
                if let Some((k, v)) = line.split_once(':') {
                    let val = v.trim();
                    if k.eq_ignore_ascii_case("host") {
                        host = val.to_string();
                    } else if k.eq_ignore_ascii_case("x-forwarded-for") {
                        xff = val.to_string();
                    } else if k.eq_ignore_ascii_case("x-forwarded-host") {
                        xfh = val.to_string();
                    } else if k.eq_ignore_ascii_case("x-forwarded-proto") {
                        xfp = val.to_string();
                    } else if k.eq_ignore_ascii_case("x-rewritten") {
                        xrw = val.to_string();
                    } else if k.eq_ignore_ascii_case("x-drop-req")
                        || k.eq_ignore_ascii_case("keep-alive")
                    {
                        hop_leaked = true;
                    }
                }
            }
            let body_slice = head_end.map(|he| &raw[he..]).unwrap_or(&[]);
            let body_text = String::from_utf8_lossy(body_slice);
            let resp_body = format!(
                "{req_path}|host={host}|xff={xff}|xfh={xfh}|xfp={xfp}|xrw={xrw}|hop={}|body={body_text}",
                if hop_leaked { "leaked" } else { "gone" }
            );
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nConnection: X-Drop-Resp, close\r\nX-Drop-Resp: secret-hop\r\nKeep-Alive: timeout=9\r\nX-Backend: alive\r\nContent-Length: {}\r\n\r\n{resp_body}",
                resp_body.len()
            );
            let _ = s.write_all(resp.as_bytes());
            let _ = s.flush();
            let _ = s.shutdown(std::net::Shutdown::Both);
        }
    });

    let main = common::cinch_corpus::fill(&common::cinch_corpus::source("lib_http_util", "http_listener_and_reverse_proxy_live_loopback"), &[("back_port", &(back_port).to_string())]);

    let code = run_cinch("http_listener_proxy", &main);
    assert_eq!(code, 200, "http_listener_proxy failed with code {code}");
}

/// Live HTTPS server, Effect.Http, cookie/redirect client, and ReverseProxy.
/// Run TLS 1.3 and a TLS 1.2-only server against the default dual-version client.
#[test]
fn https_tls13_server_client_and_reverse_proxy_live_loopback() {
    for version in ["Tls13", "Tls12"] {
        https_server_client_and_reverse_proxy(version);
    }
}

fn https_server_client_and_reverse_proxy(version: &str) {
    let (ec_root, ec_chain, ec_key) = ecdsa_fixture_pems();

    let main = common::cinch_corpus::fill(&common::cinch_corpus::source("lib_http_util", "https_server_client_and_reverse_proxy"), &[("ec_root", &(lit(&ec_root)).to_string()), ("ec_chain", &(lit(&ec_chain)).to_string()), ("ec_key", &(lit(&ec_key)).to_string()), ("version", &(version).to_string())]);

    let code = run_cinch(&format!("https_{version}_e2e"), &main);
    assert_eq!(code, 200, "https_{version}_e2e failed with code {code}");
}

/// Real TLS 1.3 SMTP verification:
/// - Implicit SMTPS (`smtp-send-mail-tls` + `smtp-tls-auth` with `PLAIN` auth over non-localhost `127.0.0.2`)
/// - RFC 3207 `STARTTLS` upgrade (`smtp-dial` + `smtp-starttls` resetting greeting state -> encrypted `EHLO`
///   -> `smtp-tls-extension` / `smtp-tls-auth-offered` / `smtp-tls-auth` / `smtp-tls-noop` / `smtp-tls-reset`
///   -> `smtp-send-mail-starttls`)
#[test]
fn smtp_tls_and_starttls_live_loopback() {
    let (ec_root, ec_chain, ec_key) = ecdsa_fixture_pems();

    let main = common::cinch_corpus::fill(&common::cinch_corpus::source("lib_http_util", "smtp_tls_and_starttls_live_loopback"), &[("ec_root", &(lit(&ec_root)).to_string()), ("ec_chain", &(lit(&ec_chain)).to_string()), ("ec_key", &(lit(&ec_key)).to_string())]);

    let code = run_cinch("smtp_tls_starttls", &main);
    assert_eq!(code, 200, "smtp_tls_starttls failed with code {code}");
}
