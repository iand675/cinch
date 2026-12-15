//! Comprehensive verification suite for `Text.Rpc` and `Effect.Rpc`:
//! 1. Canonical module-owned documentation on `Text.Rpc` and `Effect.Rpc`.
//! 2. Pure codec and framing tests: JSON-RPC 1.0 & 2.0 (single, notifications, id:null,
//!    auto-detection, all standard error codes, custom error data, batch arrays, empty batch,
//!    all-notification batch), 4-byte BE length-prefixed framing (multi-frame, incomplete,
//!    size limits), gob-RPC framing & typed value/error round-trips, server registry
//!    introspection, and `rpc-http-handler` (200 JSON, 204 notification, 405 non-POST).
//! 3. Live loopback TCP round-trips with `CINCH_LEAK_CHECK=1` (`leaked=0`):
//!    - Cinch JSON-RPC 2.0 + 1.0 server (`rpc-serve-jsonrpc-listener`) <-> Cinch clients
//!      (`rpc-dial-jsonrpc`, `rpc-dial-jsonrpc1`, `rpc-call-json`, `rpc-notify-json`,
//!      `rpc-call-json-batch`, `rpc-close`).
//!    - Independent Rust TCP client <-> Cinch JSON-RPC server verifying exact wire JSON for
//!      JSON-RPC 2.0 single/notification/batch/parse-error and JSON-RPC 1.0 calls/errors.
//!    - Cinch gob-RPC server (`rpc-serve-gob-listener`) <-> Cinch gob-RPC client
//!      (`rpc-dial`, `rpc-call-gob` with structs, slices, maps, errors with data, `rpc-close`).
mod common;

use serde_json::Value;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::process::{Command, Stdio};

/// All non-embedded source-distributed prelude modules transitively required by `Text.Rpc` and `Effect.Rpc`.
fn rpc_modules<'a>(main: &'a str) -> Vec<(&'a str, &'a str)> {
    vec![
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
        ("text/digest.cinch", include_str!("../prelude/text/digest.cinch")),
        ("text/hex.cinch", include_str!("../prelude/text/hex.cinch")),
        ("text/md5.cinch", include_str!("../prelude/text/md5.cinch")),
        ("text/pem.cinch", include_str!("../prelude/text/pem.cinch")),
        ("text/sha1.cinch", include_str!("../prelude/text/sha1.cinch")),
        ("text/sha256.cinch", include_str!("../prelude/text/sha256.cinch")),
        ("text/sha512.cinch", include_str!("../prelude/text/sha512.cinch")),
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
        ("text/uri.cinch", include_str!("../prelude/text/uri.cinch")),
        ("text/punycode.cinch", include_str!("../prelude/text/punycode.cinch")),
        ("text/cookie.cinch", include_str!("../prelude/text/cookie.cinch")),
        ("text/text-proto.cinch", include_str!("../prelude/text/text-proto.cinch")),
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
        ("effect/http.cinch", include_str!("../prelude/effect/http.cinch")),
        ("text/http.cinch", include_str!("../prelude/text/http.cinch")),
        ("effect/http/server.cinch", include_str!("../prelude/effect/http/server.cinch")),
        ("text/gob.cinch", include_str!("../prelude/text/gob.cinch")),
        ("text/rpc.cinch", include_str!("../prelude/text/rpc.cinch")),
        ("effect/rpc.cinch", include_str!("../prelude/effect/rpc.cinch")),
        ("Main.cinch", main),
    ]
}

/// Every declaration in `Text.Rpc` and `Effect.Rpc` carries canonical documentation.
#[test]
fn rpc_modules_have_canonical_documentation() {
    common::assert_documented("Text.Rpc", include_str!("../prelude/text/rpc.cinch"));
    common::assert_documented("Effect.Rpc", include_str!("../prelude/effect/rpc.cinch"));
}

/// Multi-mode Cinch harness exercising codecs, framing, HTTP JSON-RPC handler, and live loopback TCP.
fn rpc_harness_src() -> &'static str {
    common::cinch_corpus::source("lib_rpc", "rpc_harness")
}

fn assert_no_leaks(label: &str, stderr: &[u8]) {
    let text = String::from_utf8_lossy(stderr);
    assert!(
        text.contains("leaked=0"),
        "{label}: expected leaked=0 in stderr, got: {text}"
    );
}

fn spawn_server_and_read_addr(exe: &std::path::Path, mode: &str) -> (std::process::Child, String) {
    let mut child = Command::new(exe)
        .arg(mode)
        .env("CINCH_LEAK_CHECK", "1")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| panic!("spawn {mode}: {e}"));
    let stdout = child.stdout.take().expect("server stdout");
    let mut reader = BufReader::new(stdout);
    let mut addr = String::new();
    reader.read_line(&mut addr).expect("read bound addr");
    let addr = addr.trim().to_string();
    assert!(addr.contains(':'), "{mode}: expected host:port, got {addr:?}");
    (child, addr)
}

/// Exercise pure codecs, framing, HTTP JSON-RPC handler, live Cinch-to-Cinch loopback TCP
/// (JSON-RPC 2.0, JSON-RPC 1.0, gob-RPC), and Rust wire-level interop against the Cinch server.
#[test]
fn rpc_codecs_framing_http_and_loopback_roundtrips() {
    let dir = common::project("rpc_suite", &rpc_modules(rpc_harness_src()));
    let exe = common::build_executable(&dir, "Main.cinch", "rpc_harness")
        .expect("build rpc harness");

    // 1. Pure unit tests + HTTP JSON-RPC 2.0 handler
    let unit = Command::new(&exe)
        .arg("unit")
        .env("CINCH_LEAK_CHECK", "1")
        .output()
        .expect("run unit");
    assert_eq!(unit.status.code(), Some(200), "unit failed: {:?}", unit.status);
    assert_no_leaks("unit", &unit.stderr);

    // 2. Live loopback TCP JSON-RPC 2.0 + 1.0 (Cinch server <-> Cinch clients)
    let (srv, addr) = spawn_server_and_read_addr(&exe, "json-server");
    let port = addr.rsplit(':').next().expect("port");
    let cli = Command::new(&exe)
        .args(["json-client", port])
        .env("CINCH_LEAK_CHECK", "1")
        .output()
        .expect("run json-client");
    let srv_out = srv.wait_with_output().expect("wait json-server");
    assert_eq!(cli.status.code(), Some(200), "json-client failed: {:?}", cli.status);
    assert_eq!(srv_out.status.code(), Some(200), "json-server failed: {:?}", srv_out.status);
    assert_no_leaks("json-client", &cli.stderr);
    assert_no_leaks("json-server", &srv_out.stderr);

    // 3. Live loopback TCP gob-RPC (Cinch server <-> Cinch client)
    let (srv, addr) = spawn_server_and_read_addr(&exe, "gob-server");
    let port = addr.rsplit(':').next().expect("port");
    let cli = Command::new(&exe)
        .args(["gob-client", port])
        .env("CINCH_LEAK_CHECK", "1")
        .output()
        .expect("run gob-client");
    let srv_out = srv.wait_with_output().expect("wait gob-server");
    assert_eq!(cli.status.code(), Some(200), "gob-client failed: {:?}", cli.status);
    assert_eq!(srv_out.status.code(), Some(200), "gob-server failed: {:?}", srv_out.status);
    assert_no_leaks("gob-client", &cli.stderr);
    assert_no_leaks("gob-server", &srv_out.stderr);

    // 4. Independent Rust TCP peer verifying exact wire JSON-RPC 2.0 and 1.0 framing
    let (srv, addr) = spawn_server_and_read_addr(&exe, "json-server");
    {
        let mut stream = TcpStream::connect(&addr).expect("connect v2");
        let mut reader = BufReader::new(stream.try_clone().expect("clone stream"));

        stream
            .write_all(b"{\"jsonrpc\":\"2.0\",\"method\":\"Arith.Add\",\"params\":[15,27],\"id\":1}\n")
            .unwrap();
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let v: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(v["jsonrpc"], "2.0");
        assert_eq!(v["result"], 42);
        assert_eq!(v["id"], 1);

        stream
            .write_all(b"{\"jsonrpc\":\"2.0\",\"method\":\"Ping\",\"params\":[]}\n")
            .unwrap();
        stream
            .write_all(b"[{\"jsonrpc\":\"2.0\",\"method\":\"Arith.Sub\",\"params\":[20,5],\"id\":\"k\"},{\"jsonrpc\":\"2.0\",\"method\":\"Ping\"},{\"bad\":1}]\n")
            .unwrap();
        line.clear();
        reader.read_line(&mut line).unwrap();
        let batch: Value = serde_json::from_str(&line).unwrap();
        let arr = batch.as_array().expect("batch array");
        assert_eq!(arr.len(), 2);
        assert_eq!(arr[0]["result"], 15);
        assert_eq!(arr[0]["id"], "k");
        assert!(arr[1]["id"].is_null());
        assert_eq!(arr[1]["error"]["code"], -32600);

        stream.write_all(b"{not valid json\n").unwrap();
        line.clear();
        reader.read_line(&mut line).unwrap();
        let pe: Value = serde_json::from_str(&line).unwrap();
        assert!(pe["id"].is_null());
        assert_eq!(pe["error"]["code"], -32700);
    }
    {
        let mut stream = TcpStream::connect(&addr).expect("connect v1");
        let mut reader = BufReader::new(stream.try_clone().expect("clone stream"));

        stream
            .write_all(b"{\"method\":\"Arith.Add\",\"params\":[3,4],\"id\":7}\n")
            .unwrap();
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let v: Value = serde_json::from_str(&line).unwrap();
        assert!(v.get("jsonrpc").is_none());
        assert_eq!(v["id"], 7);
        assert_eq!(v["result"], 7);
        assert!(v["error"].is_null());

        stream
            .write_all(b"{\"method\":\"Ping\",\"params\":[],\"id\":null}\n")
            .unwrap();
        stream
            .write_all(b"{\"method\":\"Unknown\",\"params\":[],\"id\":8}\n")
            .unwrap();
        line.clear();
        reader.read_line(&mut line).unwrap();
        let ve: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(ve["id"], 8);
        assert!(ve["result"].is_null());
        assert_eq!(ve["error"]["code"], -32601);
    }
    let srv_out = srv.wait_with_output().expect("wait rust-peer json-server");
    assert_eq!(srv_out.status.code(), Some(200), "rust-peer json-server failed: {:?}", srv_out.status);
    assert_no_leaks("rust-peer json-server", &srv_out.stderr);

    common::cleanup(&dir);
}
