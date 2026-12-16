//! HTTP/1.1 protocol framing, Go 1.22 ServeMux routing, Effect.Http.Server over Effect.Net,
//! cookie-jar client integration, and Effect.HttpTest ResponseRecorder verified against Go 1.24
//! reference vectors (`tooling/http_server_vectors.go`) and live loopback TCP roundtrips.
mod common;

use serde_json::Value;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::mpsc;

/// All source-distributed modules required by Text.Http, Effect.Http.Server, Effect.Tls, and Effect.HttpTest.
fn http_modules<'a>(main: &'a str) -> Vec<(&'a str, &'a str)> {
    vec![
        ("data/bytes/build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
        ("data/bytes/utf8.cinch", include_str!("../prelude/data/bytes/utf8.cinch")),
        ("data/bytes/word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
        ("data/unicode/tables.cinch", include_str!("../prelude/data/unicode/tables.cinch")),
        ("data/unicode/kernel.cinch", include_str!("../prelude/data/unicode/kernel.cinch")),
        ("data/ip-addr.cinch", include_str!("../prelude/data/ip-addr.cinch")),
        ("data/net-ip.cinch", include_str!("../prelude/data/net-ip.cinch")),
        ("effect/stream.cinch", include_str!("../prelude/effect/stream.cinch")),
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
        ("text/uri.cinch", include_str!("../prelude/text/uri.cinch")),
        ("text/punycode.cinch", include_str!("../prelude/text/punycode.cinch")),
        ("text/cookie.cinch", include_str!("../prelude/text/cookie.cinch")),
        ("text/flate.cinch", include_str!("../prelude/text/flate.cinch")),
        ("text/zlib.cinch", include_str!("../prelude/text/zlib.cinch")),
        ("text/gzip.cinch", include_str!("../prelude/text/gzip.cinch")),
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
        ("crypto/tls/kernel.cinch", include_str!("../prelude/crypto/tls/kernel.cinch")),
        ("crypto/tls.cinch", include_str!("../prelude/crypto/tls.cinch")),
        ("effect/tls.cinch", include_str!("../prelude/effect/tls.cinch")),
        ("data/cookie-jar.cinch", include_str!("../prelude/data/cookie-jar.cinch")),
        ("effect/net.cinch", include_str!("../prelude/effect/net.cinch")),
        ("prim/atomic.cinch", include_str!("../prelude/prim/atomic.cinch")),
        ("net/http/types.cinch", include_str!("../prelude/net/http/types.cinch")),
        ("net/http/client/policy.cinch", include_str!("../prelude/net/http/client/policy.cinch")),
        ("effect/http.cinch", include_str!("../prelude/effect/http.cinch")),
        ("text/http.cinch", include_str!("../prelude/text/http.cinch")),
        ("effect/http/server.cinch", include_str!("../prelude/effect/http/server.cinch")),
        ("effect/http-test.cinch", include_str!("../prelude/effect/http-test.cinch")),
        ("Main.cinch", main),
    ]
}

/// Escape a Rust string into a Cinch string literal.
fn lit(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\r' => out.push_str("\\r"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                out.push_str(&format!("\\u{{{:x}}}", c as u32))
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Format a Cinch List String literal.
fn str_list(items: &[String]) -> String {
    format!(
        "[{}]",
        items.iter().map(|s| lit(s)).collect::<Vec<_>>().join(", ")
    )
}

/// Format a Cinch List (String, String) literal sorted by key.
fn kv_list(pairs: &[(String, String)]) -> String {
    format!(
        "[{}]",
        pairs
            .iter()
            .map(|(k, v)| format!("({}, {})", lit(k), lit(v)))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

/// Format a Cinch Int literal.
fn cinch_int(v: i64) -> String {
    if v < 0 {
        format!("(0 - {})", -v)
    } else {
        v.to_string()
    }
}

/// Every declaration in Text.Http, Effect.Http.Server, and Effect.HttpTest carries canonical documentation.
#[test]
fn http_server_modules_have_canonical_documentation() {
    common::assert_documented("Text.Http", include_str!("../prelude/text/http.cinch"));
    common::assert_documented(
        "Effect.Http.Server",
        include_str!("../prelude/effect/http/server.cinch"),
    );
    common::assert_documented(
        "Effect.HttpTest",
        include_str!("../prelude/effect/http-test.cinch"),
    );
}

/// Verify all Go 1.24 reference vectors: StatusText, CanonicalHeaderKey, ServeMux registration &
/// conflicts, ServeMux routing/precedence/path-values/405-Allow/redirects, HTTP/1.1 wire request
/// and response parsing + chunked encoding, ResponseRecorder, and httptest-new-request.
#[test]
fn http_server_matches_go_reference_vectors() {
    let f: Value = serde_json::from_str(include_str!("fixtures/http-server-vectors.json")).unwrap();
    let mut rows: Vec<String> = Vec::new();

    // 1. Status texts (68 vectors)
    for sv in f["status_texts"].as_array().unwrap() {
        let code = sv["code"].as_u64().unwrap();
        let text = sv["text"].as_str().unwrap();
        rows.push(format!("check-status {code} {}", lit(text)));
    }

    // 2. Canonical header keys (10 vectors)
    for cv in f["canonical_headers"].as_array().unwrap() {
        rows.push(format!(
            "check-canon {} {}",
            lit(cv["in"].as_str().unwrap()),
            lit(cv["out"].as_str().unwrap())
        ));
    }

    // 3. Pattern registration & conflict detection (36 vectors)
    for pr in f["pattern_register"].as_array().unwrap() {
        let pats: Vec<String> = pr["patterns"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();
        let valid = if pr["valid"].as_bool().unwrap() { "True" } else { "False" };
        rows.push(format!("check-reg {} {valid}", str_list(&pats)));
    }

    // 4. ServeMux routing, precedence, path values, 405 Allow, redirects (36 vectors across 3 scenarios)
    for sc in f["mux_scenarios"].as_array().unwrap() {
        let routes: Vec<String> = sc["routes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();
        let queries = sc["queries"].as_array().unwrap();
        let expected = sc["expected"].as_array().unwrap();
        for (q, e) in queries.iter().zip(expected.iter()) {
            let mut pvs: Vec<(String, String)> = e["path_values"]
                .as_object()
                .unwrap()
                .iter()
                .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string()))
                .collect();
            pvs.sort();
            rows.push(format!(
                "check-mux {} {} {} {} {} {} {} {} {}",
                str_list(&routes),
                lit(q["method"].as_str().unwrap()),
                lit(q["host"].as_str().unwrap()),
                lit(q["target"].as_str().unwrap()),
                e["status"].as_u64().unwrap(),
                lit(e["handler"].as_str().unwrap()),
                lit(e["location"].as_str().unwrap()),
                lit(e["allow"].as_str().unwrap()),
                kv_list(&pvs)
            ));
        }
    }

    // 5. Wire HTTP/1.1 request parsing + query/form params (8 vectors)
    for wr in f["wire_requests"].as_array().unwrap() {
        let valid = wr["valid"].as_bool().unwrap();
        if !valid {
            rows.push(format!("check-wire-req-bad {}", lit(wr["raw"].as_str().unwrap())));
        } else {
            let mut hdrs: Vec<(String, String)> = Vec::new();
            if let Some(arr) = wr["headers"].as_array() {
                for item in arr {
                    let a = item.as_array().unwrap();
                    hdrs.push((
                        a[0].as_str().unwrap().to_string(),
                        a[1].as_str().unwrap().to_string(),
                    ));
                }
            }
            let mut qp: Vec<(String, String)> = wr["query_params"]
                .as_object()
                .unwrap()
                .iter()
                .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string()))
                .collect();
            qp.sort();
            let mut fp: Vec<(String, String)> = wr["form_params"]
                .as_object()
                .unwrap()
                .iter()
                .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string()))
                .collect();
            fp.sort();
            let clz = if wr["close"].as_bool().unwrap() { "True" } else { "False" };
            rows.push(format!(
                "check-wire-req {} {} {} {} {} {} {} {} {} {} {} {} {} {}",
                lit(wr["raw"].as_str().unwrap()),
                lit(wr["method"].as_str().unwrap()),
                lit(wr["target"].as_str().unwrap()),
                lit(wr["path"].as_str().unwrap()),
                lit(wr["raw_query"].as_str().unwrap()),
                lit(wr["host"].as_str().unwrap()),
                wr["proto_major"].as_u64().unwrap(),
                wr["proto_minor"].as_u64().unwrap(),
                kv_list(&hdrs),
                lit(wr["body_hex"].as_str().unwrap()),
                clz,
                cinch_int(wr["content_length"].as_i64().unwrap()),
                kv_list(&qp),
                kv_list(&fp)
            ));
        }
    }

    // 6. Wire HTTP/1.1 response parsing (7 vectors)
    for wr in f["wire_responses"].as_array().unwrap() {
        let valid = wr["valid"].as_bool().unwrap();
        if !valid {
            rows.push(format!(
                "check-wire-resp-bad {} {}",
                lit(wr["req_method"].as_str().unwrap()),
                lit(wr["raw"].as_str().unwrap())
            ));
        } else {
            let mut hdrs: Vec<(String, String)> = Vec::new();
            if let Some(arr) = wr["headers"].as_array() {
                for item in arr {
                    let a = item.as_array().unwrap();
                    hdrs.push((
                        a[0].as_str().unwrap().to_string(),
                        a[1].as_str().unwrap().to_string(),
                    ));
                }
            }
            rows.push(format!(
                "check-wire-resp {} {} {} {} {} {} {}",
                lit(wr["req_method"].as_str().unwrap()),
                lit(wr["raw"].as_str().unwrap()),
                wr["status"].as_u64().unwrap(),
                wr["proto_major"].as_u64().unwrap(),
                wr["proto_minor"].as_u64().unwrap(),
                kv_list(&hdrs),
                lit(wr["body_hex"].as_str().unwrap())
            ));
        }
    }

    // 7. ResponseRecorder scenarios (4 vectors)
    for rv in f["recorders"].as_array().unwrap() {
        let mut hdrs: Vec<(String, String)> = Vec::new();
        if let Some(arr) = rv["headers"].as_array() {
            for item in arr {
                let a = item.as_array().unwrap();
                hdrs.push((
                    a[0].as_str().unwrap().to_string(),
                    a[1].as_str().unwrap().to_string(),
                ));
            }
        }
        let fl = if rv["flushed"].as_bool().unwrap() { "True" } else { "False" };
        rows.push(format!(
            "check-recorder {} {} {} {} {} {}",
            lit(rv["name"].as_str().unwrap()),
            rv["status"].as_u64().unwrap(),
            lit(rv["body"].as_str().unwrap()),
            lit(rv["content_type"].as_str().unwrap()),
            kv_list(&hdrs),
            fl
        ));
    }

    // 8. httptest-new-request scenarios (3 vectors)
    for nr in f["new_requests"].as_array().unwrap() {
        rows.push(format!(
            "check-new-req {} {} {} {} {} {} {} {} {} {} {}",
            lit(nr["method"].as_str().unwrap()),
            lit(nr["target"].as_str().unwrap()),
            lit(nr["body"].as_str().unwrap()),
            lit(nr["got_method"].as_str().unwrap()),
            lit(nr["got_host"].as_str().unwrap()),
            lit(nr["got_path"].as_str().unwrap()),
            lit(nr["got_query"].as_str().unwrap()),
            lit(nr["got_uri"].as_str().unwrap()),
            nr["proto_major"].as_u64().unwrap(),
            nr["proto_minor"].as_u64().unwrap(),
            lit(nr["remote_addr"].as_str().unwrap())
        ));
    }

    // 9. Extra wire roundtrip & chunked codec checks (3 vectors)
    rows.push("check-chunk-roundtrip".to_string());
    rows.push("check-wire-roundtrip".to_string());
    rows.push("check-conflicting-cl".to_string());

    println!("Total Go reference + protocol vectors: {}", rows.len());
    assert!(rows.len() < 200, "exit code names failing row; got {}", rows.len());

    let main = common::cinch_corpus::fill(&common::cinch_corpus::source("lib_http_server", "http_server_matches_go_reference_vectors"), &[("_n_VECTOR_HELPERS", &(vector_helpers_src()).to_string()), ("_p0", &(rows.join(",\n    ")).to_string())]);

    let dir = common::project("http_vectors", &http_modules(&main));
    let code = common::run(&dir, "Main.cinch");
    common::cleanup(&dir);
    assert_eq!(
        code, 200,
        "reference vector row {code} failed (row: {})",
        rows.get(code as usize).map(String::as_str).unwrap_or("?")
    );
}

/// Live loopback HTTP/1.1 server over Effect.Net: keep-alive multi-request connection,
/// ServeMux routing + path params, chunked request body, 405 Allow, 301 trailing-slash redirect,
/// HEAD without body, and 413/400 error enforcement.
#[test]
fn http_server_live_loopback_tcp_roundtrip() {
    // Peer 1: Real TCP HTTP/1.1 client exercising 5 requests on a single keep-alive connection.
    let listener1 = TcpListener::bind("127.0.0.1:0").expect("bind loopback 1");
    let port1 = listener1.local_addr().unwrap().port();
    let (tx1, rx1) = mpsc::channel::<Vec<String>>();

    std::thread::spawn(move || {
        let mut results = Vec::new();
        if let Ok((mut s, _)) = listener1.accept() {
            let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(10)));
            let requests: &[&[u8]] = &[
                // 1. GET with path param + query param (keep-alive)
                b"GET /items/42?lang=cinch HTTP/1.1\r\nHost: example.com\r\n\r\n",
                // 2. POST with chunked transfer encoding
                b"POST /echo HTTP/1.1\r\nHost: example.com\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nHello\r\n7\r\n, Cinch\r\n0\r\n\r\n",
                // 3. Disallowed method -> 405 with Allow header
                b"PUT /items/42 HTTP/1.1\r\nHost: example.com\r\n\r\n",
                // 4. Subtree without trailing slash -> 301 redirect
                b"GET /docs HTTP/1.1\r\nHost: example.com\r\n\r\n",
                // 5. HEAD with Connection: close -> 200 with Content-Length and empty wire body
                b"HEAD /items/42 HTTP/1.1\r\nHost: example.com\r\nConnection: close\r\n\r\n",
            ];
            for (idx, req) in requests.iter().enumerate() {
                s.write_all(req).expect("write req");
                s.flush().expect("flush req");
                let resp = read_one_http_response(&mut s, idx == 4);
                results.push(resp);
            }
        }
        let _ = tx1.send(results);
    });

    // Peer 2: Oversized body -> 413 Request Entity Too Large
    let listener2 = TcpListener::bind("127.0.0.1:0").expect("bind loopback 2");
    let port2 = listener2.local_addr().unwrap().port();
    let (tx2, rx2) = mpsc::channel::<String>();

    std::thread::spawn(move || {
        let mut out = String::new();
        if let Ok((mut s, _)) = listener2.accept() {
            let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(10)));
            let req = b"POST /echo HTTP/1.1\r\nHost: example.com\r\nContent-Length: 100\r\n\r\n";
            let _ = s.write_all(req);
            let _ = s.flush();
            let mut buf = Vec::new();
            let _ = s.read_to_end(&mut buf);
            out = String::from_utf8_lossy(&buf).into_owned();
        }
        let _ = tx2.send(out);
    });

    // Peer 3: Malformed request line -> 400 Bad Request
    let listener3 = TcpListener::bind("127.0.0.1:0").expect("bind loopback 3");
    let port3 = listener3.local_addr().unwrap().port();
    let (tx3, rx3) = mpsc::channel::<String>();

    std::thread::spawn(move || {
        let mut out = String::new();
        if let Ok((mut s, _)) = listener3.accept() {
            let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(10)));
            let _ = s.write_all(b"GARBAGE\r\n\r\n");
            let _ = s.flush();
            let mut buf = Vec::new();
            let _ = s.read_to_end(&mut buf);
            out = String::from_utf8_lossy(&buf).into_owned();
        }
        let _ = tx3.send(out);
    });

    let main = common::cinch_corpus::fill(&common::cinch_corpus::source("lib_http_server", "http_server_live_loopback_tcp_roundtrip"), &[("port1", &(port1).to_string()), ("port2", &(port2).to_string()), ("port3", &(port3).to_string())]);

    let dir = common::project("http_live_server", &http_modules(&main));
    let code = common::run(&dir, "Main.cinch");
    common::cleanup(&dir);
    assert_eq!(code, 200, "live loopback server test failed with code {code}");

    let responses = rx1
        .recv_timeout(std::time::Duration::from_secs(10))
        .expect("peer 1 responses");
    assert_eq!(responses.len(), 5, "expected 5 keep-alive responses");
    assert!(responses[0].starts_with("HTTP/1.1 200 OK\r\n"), "resp 0: {}", responses[0]);
    assert!(responses[0].ends_with("\r\n\r\nitem=42&lang=cinch"), "resp 0 body: {}", responses[0]);
    assert!(responses[1].starts_with("HTTP/1.1 200 OK\r\n"), "resp 1: {}", responses[1]);
    assert!(responses[1].ends_with("\r\n\r\necho:Hello, Cinch"), "resp 1 body: {}", responses[1]);
    assert!(
        responses[2].starts_with("HTTP/1.1 405 Method Not Allowed\r\n"),
        "resp 2: {}",
        responses[2]
    );
    assert!(
        responses[2].contains("Allow: DELETE, GET, HEAD\r\n"),
        "resp 2 allow: {}",
        responses[2]
    );
    assert!(
        responses[3].starts_with("HTTP/1.1 301 Moved Permanently\r\n"),
        "resp 3: {}",
        responses[3]
    );
    assert!(
        responses[3].contains("Location: /docs/\r\n"),
        "resp 3 location: {}",
        responses[3]
    );
    assert!(responses[4].starts_with("HTTP/1.1 200 OK\r\n"), "resp 4: {}", responses[4]);
    assert!(
        responses[4].contains("Connection: close\r\n"),
        "resp 4 close: {}",
        responses[4]
    );
    assert!(
        responses[4].ends_with("\r\n\r\n"),
        "HEAD response must have empty wire body: {:?}",
        responses[4]
    );

    let r413 = rx2.recv_timeout(std::time::Duration::from_secs(10)).expect("peer 2");
    assert!(
        r413.starts_with("HTTP/1.1 413 Request Entity Too Large\r\n"),
        "expected 413, got: {r413:?}"
    );

    let r400 = rx3.recv_timeout(std::time::Duration::from_secs(10)).expect("peer 3");
    assert!(
        r400.starts_with("HTTP/1.1 400 Bad Request\r\n"),
        "expected 400, got: {r400:?}"
    );
}

/// Read a single HTTP/1.1 response from a persistent TCP stream (respecting Content-Length and HEAD).
fn read_one_http_response(stream: &mut std::net::TcpStream, is_head: bool) -> String {
    let mut buf = Vec::new();
    let mut byte = [0u8; 1];
    let head_end;
    loop {
        match stream.read(&mut byte) {
            Ok(0) | Err(_) => return String::from_utf8_lossy(&buf).into_owned(),
            Ok(_) => {
                buf.push(byte[0]);
                if buf.len() >= 4 && &buf[buf.len() - 4..] == b"\r\n\r\n" {
                    head_end = buf.len();
                    break;
                }
            }
        }
    }
    if is_head {
        return String::from_utf8_lossy(&buf).into_owned();
    }
    let head = String::from_utf8_lossy(&buf[..head_end]);
    let mut cl: usize = 0;
    for line in head.lines() {
        if let Some((k, v)) = line.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") {
                cl = v.trim().parse().unwrap_or(0);
            }
        }
    }
    let mut body = vec![0u8; cl];
    if cl > 0 {
        stream.read_exact(&mut body).expect("read exact body");
    }
    buf.extend_from_slice(&body);
    String::from_utf8_lossy(&buf).into_owned()
}

/// Test HttpClient with Data.CookieJar & Redirects over live loopback TCP (and Cinch server-to-client
/// roundtrip via loopback bridge!).
#[test]
fn http_client_cookie_jar_and_redirects_loopback() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind cookie test server");
    let port = listener.local_addr().unwrap().port();

    // Multi-connection loopback HTTP server handling /login -> 302 + Set-Cookie -> /me,
    // POST /update -> 303 -> /done, and /loop -> 302 -> /loop.
    std::thread::spawn(move || {
        for _ in 0..8 {
            let Ok((mut s, _)) = listener.accept() else { break };
            let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(5)));
            let mut req_buf = vec![0u8; 4096];
            let n = s.read(&mut req_buf).unwrap_or(0);
            let req = String::from_utf8_lossy(&req_buf[..n]);
            let first_line = req.lines().next().unwrap_or("");
            let mut parts = first_line.split_whitespace();
            let method = parts.next().unwrap_or("");
            let path = parts.next().unwrap_or("/");
            let mut cookie = String::new();
            for line in req.lines().skip(1) {
                if let Some((k, v)) = line.split_once(':') {
                    if k.eq_ignore_ascii_case("cookie") {
                        cookie = v.trim().to_string();
                    }
                }
            }
            let resp = match (method, path) {
                ("GET", "/login") => {
                    "HTTP/1.1 302 Found\r\nSet-Cookie: sid=abc789; Path=/; HttpOnly\r\nLocation: /me\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string()
                }
                ("GET", "/me") => {
                    let body = format!("me:{cookie}");
                    format!("HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
                }
                ("POST", "/update") => {
                    "HTTP/1.1 303 See Other\r\nSet-Cookie: updated=yes; Path=/\r\nLocation: /done\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string()
                }
                ("GET", "/done") => {
                    let body = format!("done:{cookie}");
                    format!("HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
                }
                ("GET", "/loop") => {
                    "HTTP/1.1 302 Found\r\nLocation: /loop\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string()
                }
                _ => {
                    "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string()
                }
            };
            let _ = s.write_all(resp.as_bytes());
            let _ = s.flush();
            let _ = s.shutdown(std::net::Shutdown::Both);
        }
    });

    // Also run a Cinch-server <-> Cinch-client live loopback TCP bridge!
    let srv_listener = TcpListener::bind("127.0.0.1:0").expect("bind bridge srv");
    let srv_port = srv_listener.local_addr().unwrap().port();
    let cli_listener = TcpListener::bind("127.0.0.1:0").expect("bind bridge cli");
    let cli_port = cli_listener.local_addr().unwrap().port();

    std::thread::spawn(move || {
        if let (Ok((mut s_sock, _)), Ok((mut c_sock, _))) =
            (srv_listener.accept(), cli_listener.accept())
        {
            let mut s_read = s_sock.try_clone().unwrap();
            let mut c_write = c_sock.try_clone().unwrap();
            let t1 = std::thread::spawn(move || {
                let _ = std::io::copy(&mut c_sock, &mut s_sock);
                let _ = s_sock.shutdown(std::net::Shutdown::Write);
            });
            let _ = std::io::copy(&mut s_read, &mut c_write);
            let _ = c_write.shutdown(std::net::Shutdown::Write);
            let _ = t1.join();
        }
    });

    let main = common::cinch_corpus::fill(&common::cinch_corpus::source("lib_http_server", "http_client_cookie_jar_and_redirects_loopback"), &[("port", &(port).to_string()), ("srv_port", &(srv_port).to_string()), ("cli_port", &(cli_port).to_string())]);

    let dir = common::project("http_cookie_client", &http_modules(&main));
    let code = common::run(&dir, "Main.cinch");
    common::cleanup(&dir);
    assert_eq!(code, 200, "cookie-jar client / Cinch-to-Cinch loopback test failed with code {code}");
}

/// Exercise Effect.HttpTest in-memory helpers (httptest-record, httptest-record-mux,
/// httptest-record-writer), pipelined http-serve-bytes, and Text.Http cookie helpers.
#[test]
fn http_test_recorders_cookies_and_pipelining() {
    let main = common::cinch_corpus::source("lib_http_server", "http_test_recorders_cookies_and_pipelining");

    let dir = common::project("http_recorders", &http_modules(main));
    let code = common::run(&dir, "Main.cinch");
    common::cleanup(&dir);
    assert_eq!(code, 200, "recorders/cookies/pipelining test failed with code {code}");
}

/// Cinch helpers compiled into Main for Go reference vector verification.
fn vector_helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_http_server", "vector_helpers")
}
