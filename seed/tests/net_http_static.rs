//! Integration, path-traversal security corpus, MIME / pre-compressed variant
//! negotiation, ETag / `If-None-Match` (`304`), RFC 9110 `Range` (`206`/`416`),
//! `HEAD`, LRU eviction + TTL refresh, live macOS loopback 256 KiB `sendfile`,
//! and 25,000-iteration cache-hit zero-allocation tests for `Net.Http.Static`.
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

const STDLIB_PKG: &str = include_str!("../prelude/package.toml");

fn fresh_dir(tag: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "cinch-net-http-static-{tag}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn escape_cinch_str(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn build_and_run_leak_checked(tag: &str, src: &str, expected_code: i32) -> (String, String) {
    let dir = fresh_dir(tag);
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    let exe = dir.join(format!("http-static-{tag}"));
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
// 1. Manifest registration & compile-time #[no-alloc] hot-path audit
// =========================================================================

#[test]
fn net_http_static_manifest_registration_and_no_alloc_check() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/package.toml");
    let entry = pkg
        .modules
        .iter()
        .find(|m| m.name == "Net.Http.Static")
        .expect("Net.Http.Static missing from seed/prelude/package.toml modules");
    assert_eq!(entry.path, "Net/Http/Static.cinch");

    let dir = fresh_dir("no-alloc-check");
    std::fs::write(
        dir.join("Main.cinch"),
        common::cinch_corpus::source("net_http_static", "net_http_static_manifest_registration_and_no_alloc_check"),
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
    .expect("Net.Http.Static #[no-alloc] hot-path audit must check cleanly");
    let _ = std::fs::remove_dir_all(&dir);
}

// =========================================================================
// 2. Path-traversal security corpus (28 attack vectors + clean normalization)
// =========================================================================

#[test]
fn net_http_static_path_traversal_security_corpus() {
    let src = common::cinch_corpus::source("net_http_static", "net_http_static_path_traversal_security_corpus");
    build_and_run_leak_checked("path-traversal-corpus", src, 0);
}

// =========================================================================
// 3. MIME, Pre-Compressed Variants, ETag/304, Range 206/416, HEAD, LRU & TTL
// =========================================================================

#[cfg(target_os = "macos")]
#[test]
fn net_http_static_mime_variants_etag_range_head_lru_ttl() {
    let root = fresh_dir("www-root");
    std::fs::write(root.join("index.html"), b"<h1>hello</h1>").unwrap();
    std::fs::write(root.join("app.js"), b"console.log('identity-payload-1234567890');").unwrap();
    std::fs::write(root.join("app.js.gz"), b"GZIP_COMPRESSED_DATA_12345").unwrap();
    std::fs::write(root.join("app.js.br"), b"BROTLI_COMPRESSED_1234").unwrap();
    std::fs::write(root.join("app.js.zst"), b"ZSTD_COMPRESSED_12").unwrap();
    std::fs::write(root.join("style.css"), b"body { color: black; margin: 0; }").unwrap();
    std::fs::write(root.join("style.css.gz"), b"CSS_GZIP_BYTES").unwrap();
    std::fs::write(root.join("a.txt"), b"alpha").unwrap();
    std::fs::write(root.join("b.txt"), b"bravo-6").unwrap();
    std::fs::write(root.join("c.txt"), b"charlie-9").unwrap();
    std::fs::create_dir_all(root.join("sub")).unwrap();
    std::fs::write(root.join("sub").join("index.html"), b"<p>sub</p>").unwrap();

    let root_esc = escape_cinch_str(&root.to_string_lossy());
    let a_path_esc = escape_cinch_str(&root.join("a.txt").to_string_lossy());

    let src = common::cinch_corpus::source("net_http_static", "net_http_static_mime_variants_etag_range_head_lru_ttl")
    .replace("__ROOT_DIR__", &root_esc)
    .replace("__A_FILE_PATH__", &a_path_esc);

    build_and_run_leak_checked("mime-variants-etag-range-lru-ttl", &src, 0);
    let _ = std::fs::remove_dir_all(&root);
}

// =========================================================================
// 4. Live macOS loopback 256 KiB `sendfile` + 206 range + 304 conditional +
//    25,000 cache-hit header-formatting zero-alloc hot loop
// =========================================================================

#[cfg(target_os = "macos")]
#[test]
fn live_macos_loopback_sendfile_256kib_and_25000_cache_hit_zero_alloc() {
    let root = fresh_dir("sendfile-www");
    // Deterministic 256 KiB binary payload: byte[i] = ((i * 73 + 19) & 0xFF)
    let mut payload = vec![0u8; 262_144];
    for (i, b) in payload.iter_mut().enumerate() {
        *b = ((i.wrapping_mul(73).wrapping_add(19)) & 0xFF) as u8;
    }
    std::fs::write(root.join("payload.bin"), &payload).expect("write 256 KiB payload.bin");
    let root_esc = escape_cinch_str(&root.to_string_lossy());

    let src = common::cinch_corpus::source("net_http_static", "live_macos_loopback_sendfile_256kib_and_25000_cache_hit_zero_alloc")
    .replace("__ROOT_DIR__", &root_esc);

    build_and_run_leak_checked("live-sendfile-256kib-25k-hot", &src, 0);
    let _ = std::fs::remove_dir_all(&root);
}
