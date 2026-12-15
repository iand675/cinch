//! Hardening, RFC 9112 §6.3 anti-smuggling, CRLF/NUL/CTL injection defense,
//! framing-aware keep-alive reading, RFC 9110 §15.4 redirect/SSRF/retry/gzip
//! policy enforcement, and `Net.Http.Client.Compat` zero-copy DMA roundtrip
//! verification suite (`CINCH_LEAK_CHECK=1`, `leaked == 0`).
//!
//! Routed through `common::drive_with_profile_opts` so the exact same suite
//! runs against both the Rust seed and the Stage 3 self-hosted compiler.

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::{DriverOptions, Mode, Package};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const STDLIB_PKG: &str = include_str!("../prelude/package.toml");

fn fresh_dir(tag: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "cinch-http-client-hardening-{tag}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn build_and_run_leak_checked(tag: &str, src: &str, expected_code: i32) -> (String, String) {
    let dir = fresh_dir(tag);
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    let exe = dir.join(format!("hc-harden-{tag}"));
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

/// Spawn a one-shot loopback peer that drains the request, writes `resp`, and closes.
fn canned_peer(resp: Vec<u8>) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let port = listener.local_addr().expect("local addr").port();
    std::thread::spawn(move || {
        if let Ok((mut s, _)) = listener.accept() {
            let _ = s.set_read_timeout(Some(Duration::from_millis(300)));
            let mut buf = [0u8; 4096];
            let _ = s.read(&mut buf);
            let _ = s.write_all(&resp);
            let _ = s.flush();
            let _ = s.shutdown(std::net::Shutdown::Write);
            let _ = s.read(&mut buf);
        }
    });
    port
}

/// Spawn a keep-alive loopback peer that writes `resp` and intentionally holds the
/// socket open until the client closes it (or 5s timeout) so any client waiting for
/// peer EOF would stall. Returns `(port, captured_request_rx)`.
fn keepalive_peer(resp: Vec<u8>) -> (u16, std::sync::mpsc::Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let port = listener.local_addr().expect("local addr").port();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        if let Ok((mut s, _)) = listener.accept() {
            let _ = s.set_read_timeout(Some(Duration::from_millis(500)));
            let mut buf = [0u8; 4096];
            let n = s.read(&mut buf).unwrap_or(0);
            let _ = tx.send(String::from_utf8_lossy(&buf[..n]).into_owned());
            let _ = s.write_all(&resp);
            let _ = s.flush();
            // Do NOT shutdown(Write): keep socket open until client closes!
            let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
            loop {
                match s.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {}
                }
            }
        }
    });
    (port, rx)
}

/// Spawn a multi-connection handler server that serves `max_conns` requests.
fn multi_peer<F>(max_conns: usize, handler: F) -> u16
where
    F: Fn(usize, String) -> Vec<u8> + Send + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let port = listener.local_addr().expect("local addr").port();
    std::thread::spawn(move || {
        for idx in 0..max_conns {
            if let Ok((mut s, _)) = listener.accept() {
                let _ = s.set_read_timeout(Some(Duration::from_millis(400)));
                let mut req_buf = Vec::new();
                let mut tmp = [0u8; 4096];
                loop {
                    match s.read(&mut tmp) {
                        Ok(0) => break,
                        Ok(n) => {
                            req_buf.extend_from_slice(&tmp[..n]);
                            if let Some(pos) = req_buf.windows(4).position(|w| w == b"\r\n\r\n") {
                                // Check if Content-Length requires reading body bytes
                                let head = String::from_utf8_lossy(&req_buf[..pos]);
                                let cl: usize = head
                                    .lines()
                                    .find_map(|l| {
                                        let (k, v) = l.split_once(':')?;
                                        if k.eq_ignore_ascii_case("content-length") {
                                            v.trim().parse().ok()
                                        } else {
                                            None
                                        }
                                    })
                                    .unwrap_or(0);
                                if req_buf.len() >= pos + 4 + cl {
                                    break;
                                }
                            }
                        }
                        Err(_) => break,
                    }
                }
                let req_str = String::from_utf8_lossy(&req_buf).into_owned();
                let resp = handler(idx, req_str);
                let _ = s.write_all(&resp);
                let _ = s.flush();
                let _ = s.shutdown(std::net::Shutdown::Write);
                let _ = s.read(&mut tmp);
            }
        }
    });
    port
}

// =========================================================================
// 1. Manifest registration & canonical CinchDoc verification
// =========================================================================

#[test]
fn http_client_manifest_and_docs() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/package.toml");
    for (name, rel_path) in [
        ("Effect.Http", "Effect/Http.cinch"),
        ("Net.Http.Client.Compat", "Net/Http/Client/Compat.cinch"),
    ] {
        let entry = pkg
            .modules
            .iter()
            .find(|m| m.name == name)
            .unwrap_or_else(|| panic!("{name} missing from seed/prelude/package.toml modules"));
        assert_eq!(entry.path, rel_path);
    }

    for (name, src) in [
        ("Effect.Http", include_str!("../prelude/effect/http.cinch")),
        (
            "Net.Http.Client.Compat",
            include_str!("../prelude/net/http/client/compat.cinch"),
        ),
    ] {
        let parsed = cinch::cinchdoc::parse_source(src, Some(name), name, None, false).unwrap();
        assert!(
            parsed.orphans.is_empty(),
            "{name}: orphaned docs: {:?}",
            parsed.orphans
        );
        common::assert_documented(name, src);
    }
}

// =========================================================================
// 2. Injection defense & RFC 9112 §6.3 anti-smuggling rejection
// =========================================================================

#[test]
fn effect_http_injection_and_anti_smuggling() {
    // Listener that should NEVER receive any connection from injected requests.
    let zero_hits = Arc::new(AtomicUsize::new(0));
    let zero_hits_bg = zero_hits.clone();
    let l_inj = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let p_inj = l_inj.local_addr().unwrap().port();
    let _ = l_inj.set_nonblocking(true);
    std::thread::spawn(move || {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(10) {
            if let Ok((_s, _)) = l_inj.accept() {
                zero_hits_bg.fetch_add(1, Ordering::SeqCst);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    });

    // Anti-smuggling malformed responses
    let p_te_cl = canned_peer(
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nContent-Length: 5\r\n\r\n5\r\nhello\r\n0\r\n\r\n".to_vec(),
    );
    let p_dup_cl = canned_peer(
        b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nContent-Length: 10\r\n\r\nhello".to_vec(),
    );
    let p_dup_cl_same = canned_peer(
        b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nContent-Length: 5\r\n\r\nhello".to_vec(),
    );
    let p_obs_fold = canned_peer(
        b"HTTP/1.1 200 OK\r\nX-Fold: a\r\n b\r\nContent-Length: 0\r\n\r\n".to_vec(),
    );
    let p_sp_colon = canned_peer(
        b"HTTP/1.1 200 OK\r\nX-Bad : val\r\nContent-Length: 0\r\n\r\n".to_vec(),
    );
    let p_bare_lf = canned_peer(b"HTTP/1.1 200 OK\nContent-Length: 0\n\n".to_vec());
    let p_bad_code = canned_peer(b"HTTP/1.1 999 Weird\r\nContent-Length: 0\r\n\r\n".to_vec());
    let p_bad_chunk_crlf = canned_peer(
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhelloXX0\r\n\r\n".to_vec(),
    );
    let p_trunc_chunk = canned_peer(
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhel".to_vec(),
    );

    let src = common::cinch_corpus::source("lib_http_client_hardening", "effect_http_injection_and_anti_smuggling")
    .replace("__PINJ__", &p_inj.to_string())
    .replace("__PTECL__", &p_te_cl.to_string())
    .replace("__PDUPCL__", &p_dup_cl.to_string())
    .replace("__PDUPCL2__", &p_dup_cl_same.to_string())
    .replace("__POBS__", &p_obs_fold.to_string())
    .replace("__PSPC__", &p_sp_colon.to_string())
    .replace("__PBLF__", &p_bare_lf.to_string())
    .replace("__PBADCODE__", &p_bad_code.to_string())
    .replace("__PCHUNKCRLF__", &p_bad_chunk_crlf.to_string())
    .replace("__PTRUNC__", &p_trunc_chunk.to_string());

    build_and_run_leak_checked("inj-smuggle", &src, 0);
    assert_eq!(
        zero_hits.load(Ordering::SeqCst),
        0,
        "injected requests MUST be rejected before opening any TCP connection"
    );
}

// =========================================================================
// 3. HEAD, 204, 304, 1xx interim chains, Host: host:port, and keep-alive
// =========================================================================

#[test]
fn effect_http_bodyless_interim_and_keepalive() {
    // HEAD with large Content-Length and open keep-alive socket: MUST return immediately with empty body!
    let (p_head, rx_head) = keepalive_peer(
        b"HTTP/1.1 200 OK\r\nContent-Length: 999999\r\nConnection: keep-alive\r\n\r\n".to_vec(),
    );
    // 204 No Content on keep-alive socket
    let (p_204, _rx_204) = keepalive_peer(
        b"HTTP/1.1 204 No Content\r\nConnection: keep-alive\r\n\r\n".to_vec(),
    );
    // 304 Not Modified on keep-alive socket
    let (p_304, _rx_304) = keepalive_peer(
        b"HTTP/1.1 304 Not Modified\r\nETag: \"v1\"\r\nConnection: keep-alive\r\n\r\n".to_vec(),
    );
    // 103 Early Hints + 100 Continue + 200 OK on keep-alive socket
    let (p_1xx, _rx_1xx) = keepalive_peer(
        b"HTTP/1.1 103 Early Hints\r\nLink: </app.css>; rel=preload\r\n\r\nHTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 200 OK\r\nContent-Length: 7\r\nConnection: keep-alive\r\n\r\nfinally".to_vec(),
    );
    // Fixed Content-Length on keep-alive socket (never closes until client disconnects!)
    let (p_ka_cl, rx_ka_cl) = keepalive_peer(
        b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: keep-alive\r\n\r\nfast".to_vec(),
    );
    // Chunked with trailer on keep-alive socket (never closes until client disconnects!)
    let (p_ka_chk, _rx_ka_chk) = keepalive_peer(
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: keep-alive\r\n\r\n4\r\nzero\r\n5\r\nstall\r\n0\r\nX-Trailer: ok\r\n\r\n".to_vec(),
    );

    let src = common::cinch_corpus::source("lib_http_client_hardening", "effect_http_bodyless_interim_and_keepalive")
    .replace("__PHEAD__", &p_head.to_string())
    .replace("__P204__", &p_204.to_string())
    .replace("__P304__", &p_304.to_string())
    .replace("__P1XX__", &p_1xx.to_string())
    .replace("__PKACL__", &p_ka_cl.to_string())
    .replace("__PKACHK__", &p_ka_chk.to_string());

    let t0 = Instant::now();
    build_and_run_leak_checked("framing-ka", &src, 0);
    // Must complete promptly without waiting for any 5s server keep-alive timeout!
    let head_req = rx_head.recv_timeout(Duration::from_secs(1)).expect("head req captured");
    let ka_req = rx_ka_cl.recv_timeout(Duration::from_secs(1)).expect("ka req captured");
    assert!(
        head_req.contains(&format!("Host: 127.0.0.1:{p_head}\r\n")),
        "expected RFC 9110 Host: host:port header, got:\n{head_req}"
    );
    assert!(
        ka_req.contains(&format!("Host: 127.0.0.1:{p_ka_cl}\r\n")),
        "expected RFC 9110 Host: host:port header, got:\n{ka_req}"
    );
    assert!(
        t0.elapsed() < Duration::from_secs(45),
        "keep-alive requests stalled waiting for peer EOF!"
    );
}

// =========================================================================
// 4. Safe Redirects (301/302/303/307/308, cross-origin credential strip,
//    max-hops, SSRF block, https->http downgrade), Idempotent Retry, and
//    Bounded Gzip Decompression
// =========================================================================

#[test]
fn effect_http_redirects_ssrf_retry_and_gzip() {
    // --- Redirect target (Origin B: port B, different origin from port A!) ---
    let target_reqs = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let target_reqs_bg = target_reqs.clone();
    let p_dest = multi_peer(4, move |_idx, req| {
        target_reqs_bg.lock().unwrap().push(req.clone());
        let first_line = req.lines().next().unwrap_or("");
        let has_auth = req.to_ascii_lowercase().contains("\r\nauthorization:");
        let has_cookie = req.to_ascii_lowercase().contains("\r\ncookie:");
        let has_proxy_auth = req.to_ascii_lowercase().contains("\r\nproxy-authorization:");
        let has_keep = req.contains("X-Keep: yes");
        let body_part = req.split_once("\r\n\r\n").map(|(_, b)| b).unwrap_or("");
        let out = format!(
            "line={first_line}|auth={has_auth}|cookie={has_cookie}|pauth={has_proxy_auth}|keep={has_keep}|body={body_part}"
        );
        format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{out}",
            out.len()
        )
        .into_bytes()
    });

    // --- Origin A redirector: 301 POST->GET, 303 PUT->GET, 307 POST preserve, 302 cross-origin strip, SSRF redirect, loop ---
    let p_redir = multi_peer(8, move |_idx, req| {
        let first_line = req.lines().next().unwrap_or("");
        if first_line.contains(" /r301 ") {
            format!("HTTP/1.1 301 Moved Permanently\r\nLocation: http://127.0.0.1:{p_dest}/from301\r\nContent-Length: 0\r\n\r\n").into_bytes()
        } else if first_line.contains(" /r303 ") {
            format!("HTTP/1.1 303 See Other\r\nLocation: http://127.0.0.1:{p_dest}/from303\r\nContent-Length: 0\r\n\r\n").into_bytes()
        } else if first_line.contains(" /r307 ") {
            format!("HTTP/1.1 307 Temporary Redirect\r\nLocation: http://127.0.0.1:{p_dest}/from307\r\nContent-Length: 0\r\n\r\n").into_bytes()
        } else if first_line.contains(" /r308 ") {
            format!("HTTP/1.1 308 Permanent Redirect\r\nLocation: http://127.0.0.1:{p_dest}/from308\r\nContent-Length: 0\r\n\r\n").into_bytes()
        } else if first_line.contains(" /rssrf ") {
            b"HTTP/1.1 302 Found\r\nLocation: http://169.254.169.254/latest/meta-data/\r\nContent-Length: 0\r\n\r\n".to_vec()
        } else {
            // Self-redirect loop (triggers max hops!)
            b"HTTP/1.1 302 Found\r\nLocation: /loop\r\nContent-Length: 0\r\n\r\n".to_vec()
        }
    });

    // --- Retry server: GET gets 503 twice then 200; POST gets 503 and MUST NOT retry! ---
    let get_hits = Arc::new(AtomicUsize::new(0));
    let get_hits_bg = get_hits.clone();
    let p_retry_get = multi_peer(4, move |idx, _req| {
        get_hits_bg.fetch_add(1, Ordering::SeqCst);
        if idx < 2 {
            b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 4\r\n\r\nbusy".to_vec()
        } else {
            b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nrecovered".to_vec()
        }
    });

    let post_hits = Arc::new(AtomicUsize::new(0));
    let post_hits_bg = post_hits.clone();
    let p_retry_post = multi_peer(3, move |_idx, _req| {
        post_hits_bg.fetch_add(1, Ordering::SeqCst);
        b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 4\r\n\r\nbusy".to_vec()
    });

    // --- Gzip response server (valid gzip + zip-bomb expansion ratio check) ---
    // Pre-encoded valid RFC 1952 gzip of "hello gzip world" (verified stored-block gzip)
    // Generated cleanly inside Cinch itself via a tiny loopback? Even better: serve raw gzip bytes!
    // Standard RFC 1952 gzip of b"hello gzip world" (16 bytes):
    // Header: 1f 8b 08 00 00 00 00 00 00 ff
    // Stored DEFLATE block (BFINAL=1, BTYPE=00): 01 10 00 ef ff + b"hello gzip world"
    // CRC32("hello gzip world") + ISIZE(16): compute right here in Rust!
    fn make_stored_gzip(payload: &[u8]) -> Vec<u8> {
        let mut crc: u32 = 0xFFFF_FFFF;
        for &b in payload {
            crc ^= b as u32;
            for _ in 0..8 {
                if crc & 1 != 0 {
                    crc = (crc >> 1) ^ 0xEDB8_8320;
                } else {
                    crc >>= 1;
                }
            }
        }
        crc ^= 0xFFFF_FFFF;
        let len = payload.len() as u16;
        let nlen = !len;
        let mut out = vec![0x1f, 0x8b, 0x08, 0x00, 0, 0, 0, 0, 0x00, 0xff];
        out.push(0x01); // BFINAL=1, BTYPE=00 (stored)
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&nlen.to_le_bytes());
        out.extend_from_slice(payload);
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        out
    }

    let gz_ok = make_stored_gzip(b"hello gzip world");
    let mut gz_ok_resp = format!(
        "HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Length: {}\r\n\r\n",
        gz_ok.len()
    )
    .into_bytes();
    gz_ok_resp.extend_from_slice(&gz_ok);
    let p_gzip_ok = canned_peer(gz_ok_resp);

    // Same gzipped payload tested against a tiny DecompressPolicy(max=8 bytes) -> MUST reject as HttpBodyTooLarge!
    let mut gz_big_resp = format!(
        "HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Length: {}\r\n\r\n",
        gz_ok.len()
    )
    .into_bytes();
    gz_big_resp.extend_from_slice(&gz_ok);
    let p_gzip_cap = canned_peer(gz_big_resp);

    // TLS 1.3 HTTPS server redirecting https:// -> http:// to verify live HttpRedirectDowngrade!
    let tls_vectors: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/tls-vectors.json")).expect("tls vectors");
    let ec = &tls_vectors["certs"][1];
    let root_pem = ec["root_pem"].as_str().unwrap();
    let chain_pem = ec["chain_pem"].as_str().unwrap();
    let key_pem = ec["key_pem"].as_str().unwrap();
    let escape = |s: &str| {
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
    };

    let src = common::cinch_corpus::source("lib_http_client_hardening", "make_stored_gzip")
    .replace("__PREDIR__", &p_redir.to_string())
    .replace("__PRGET__", &p_retry_get.to_string())
    .replace("__PRPOST__", &p_retry_post.to_string())
    .replace("__PGZOK__", &p_gzip_ok.to_string())
    .replace("__PGZCAP__", &p_gzip_cap.to_string())
    .replace("__ROOT_PEM__", &escape(root_pem))
    .replace("__CHAIN_PEM__", &escape(chain_pem))
    .replace("__KEY_PEM__", &escape(key_pem));

    build_and_run_leak_checked("policy-redirect-retry-gzip", &src, 0);
    assert_eq!(
        get_hits.load(Ordering::SeqCst),
        3,
        "idempotent GET should be attempted 3 times (2x 503 + 1x 200)"
    );
    assert_eq!(
        post_hits.load(Ordering::SeqCst),
        1,
        "non-idempotent POST MUST NOT be retried after bytes hit the wire"
    );
}

// =========================================================================
// 5. `Net.Http.Client.Compat` zero-copy DMA roundtrip (leaked == 0)
// =========================================================================

#[test]
fn net_http_client_compat_dma_roundtrip() {
    let src = common::cinch_corpus::source("lib_http_client_hardening", "net_http_client_compat_dma_roundtrip");

    build_and_run_leak_checked("client-compat-dma", src, 0);
}
