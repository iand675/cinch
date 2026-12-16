//! The SMTP client against transcripts of the reference SDK's client (`tooling/smtp_vectors.go`): for each
//! scenario a loopback server replays the recorded replies, and the Cinch client must write exactly the bytes
//! the reference client wrote and report the same result for every operation: EHLO and the HELO fallback,
//! extensions, BODY=8BITMIME and SMTPUTF8, PLAIN and CRAM-MD5 exchanges and their refusals, rejected
//! recipients and data, multi-line and malformed replies, lines carrying CR or LF, late Hello, and the body's
//! dot-stuffing and line-end repair. Pure reply parsing and body encoding are checked directly as well.
mod common;

use serde_json::Value;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::mpsc;

/// A server that sends the greeting, then one reply per client line (a DATA body counts as one line, ending at
/// "." CR LF), and reports everything the client wrote.
fn replay(replies: Vec<String>) -> (u16, mpsc::Receiver<Vec<u8>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let port = listener.local_addr().unwrap().port();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut record = Vec::new();
        if let Ok((stream, _)) = listener.accept() {
            let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(20)));
            let mut writer = stream.try_clone().unwrap();
            let mut reader = BufReader::new(stream);
            let mut next = 0;
            let mut send = |next: &mut usize| -> bool {
                if *next >= replies.len() {
                    return false;
                }
                let _ = writer.write_all(replies[*next].as_bytes());
                let _ = writer.flush();
                *next += 1;
                true
            };
            send(&mut next);
            let mut in_data = false;
            loop {
                let mut line = Vec::new();
                match reader.read_until(b'\n', &mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {}
                }
                record.extend_from_slice(&line);
                if in_data {
                    if line == b".\r\n" {
                        in_data = false;
                        send(&mut next);
                    }
                    continue;
                }
                let pending = &replies[next.min(replies.len() - 1)];
                if pending.starts_with("354") && line.to_ascii_uppercase().starts_with(b"DATA") {
                    in_data = true;
                }
                if !send(&mut next) {
                    break;
                }
            }
        }
        let _ = tx.send(record);
    });
    (port, rx)
}

/// A Cinch string literal.
fn lit(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\r' => out.push_str("\\r"),
            '\n' => out.push_str("\\n"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Every scenario writes the reference client's bytes and reports its results.
#[test]
fn smtp_client_matches_reference_transcripts() {
    let rows: Value = serde_json::from_str(include_str!("fixtures/smtp-vectors.json")).unwrap();
    let rows = rows.as_array().unwrap();
    let mut servers = Vec::new();
    let mut calls = Vec::new();
    for r in rows {
        let replies = r["replies"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect::<Vec<_>>();
        let (port, rx) = replay(replies);
        servers.push(rx);
        let steps = r["steps"].as_array().unwrap().iter().map(|v| {
            let s = v.as_str().unwrap();
            let (op, arg) = s.split_once(' ').unwrap_or((s, ""));
            let arg = if op == "data" { arg.replace("\\r", "\r").replace("\\n", "\n") } else { arg.to_string() };
            format!("({}, {})", lit(op), lit(&arg))
        }).collect::<Vec<_>>().join(", ");
        let results = r["results"].as_array().unwrap().iter().map(|v| lit(v.as_str().unwrap())).collect::<Vec<_>>().join(", ");
        calls.push(format!("scenario {port} [{steps}] [{results}]"));
    }
    let main = common::cinch_corpus::fill(&common::cinch_corpus::source("lib_smtp", "smtp_client_matches_reference_transcripts"), &[("_n_HELPERS", &(helpers_src()).to_string()), ("_p0", &(calls.join(",\n    ")).to_string())]);
    let dir = common::project("smtp", &[
        ("data/bytes/build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
        ("data/bytes/utf8.cinch", include_str!("../prelude/data/bytes/utf8.cinch")),
        ("data/bytes/word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
        ("data/unicode/tables.cinch", include_str!("../prelude/data/unicode/tables.cinch")),
        ("data/unicode/kernel.cinch", include_str!("../prelude/data/unicode/kernel.cinch")),
        ("data/ip-addr.cinch", include_str!("../prelude/data/ip-addr.cinch")),
        ("data/net-ip.cinch", include_str!("../prelude/data/net-ip.cinch")),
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
        ("text/smtp.cinch", include_str!("../prelude/text/smtp.cinch")),
        ("effect/smtp.cinch", include_str!("../prelude/effect/smtp.cinch")),
        ("Main.cinch", &main),
    ]);
    assert_eq!(common::run(&dir, "Main.cinch"), 200, "the exit status is the first failing scenario; 200 means all passed");
    common::cleanup(&dir);
    for (r, rx) in rows.iter().zip(servers) {
        let got = rx.recv_timeout(std::time::Duration::from_secs(30)).expect("server finished");
        assert_eq!(String::from_utf8_lossy(&got), r["client"].as_str().unwrap(), "client bytes of {}", r["name"]);
    }
}

/// Reply parsing and body encoding without a connection.
#[test]
fn smtp_replies_and_bodies_parse_and_encode() {
    let dir = common::project("smtp_pure", &[
        ("text/smtp.cinch", include_str!("../prelude/text/smtp.cinch")),
        ("text/base64.cinch", include_str!("../prelude/text/base64.cinch")),
        ("text/hex.cinch", include_str!("../prelude/text/hex.cinch")),
        ("text/md5.cinch", include_str!("../prelude/text/md5.cinch")),
        ("text/binary.cinch", include_str!("../prelude/text/binary.cinch")),
        ("data/bytes/build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
        ("data/bytes/word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
        ("Main.cinch", pure_src()),
    ]);
    assert_eq!(common::run(&dir, "Main.cinch"), 0);
    common::cleanup(&dir);
}

/// Every public and private declaration has canonical module-owned documentation.
#[test]
fn smtp_declarations_have_canonical_documentation() {
    common::assert_documented("Text.Smtp", include_str!("../prelude/text/smtp.cinch"));
    common::assert_documented("Effect.Smtp", include_str!("../prelude/effect/smtp.cinch"));
}

/// Pure checks.
fn pure_src() -> &'static str {
    common::cinch_corpus::source("lib_smtp", "pure")
}

/// Scenario helpers.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_smtp", "helpers")
}
