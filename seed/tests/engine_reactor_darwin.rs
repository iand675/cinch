//! Live macOS integration tests for `Engine.Reactor.Darwin`:
//! - Stdlib package manifest registration, canonical documentation, and interface checks
//! - Live macOS loopback TCP echo test exchanging 1,000 ping-pong messages over
//!   `darwin-tcp-listen-reuseport` + `darwin-tcp-connect-nonblock` + `darwin-reactor-poll`
//!   + `darwin-writev-dma` scatter-gather + `darwin-recv-dma`, asserting exact payload
//!   integrity, **0 heap allocations** and **0 atomic RC ops** in the steady-state loop
//!   (`engine-thread-alloc-count () == 0`), and `CINCH_RC_DEBUG=1 CINCH_LEAK_CHECK=1` (`leaked=0`)
//! - Live macOS UDP `SO_REUSEPORT` loopback datagram round-trip test (including shared-port
//!   `SO_REUSEPORT` bind and zero-alloc DMA `sendto`/`recvfrom`)
//! - Live macOS `F_NOCACHE` direct disk `pwrite` + `fsync` + `pread` + zero-copy `sendfile`
//!   loopback file transfer test, plus `ReactorOps` / `ClockOps` capability bridge check.
//!
//! Routed through `common::drive_with_profile` / `common::build_executable` so the exact same
//! suite runs against both the Rust seed and the Stage 3 self-hosted compiler.

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::{Mode, Package};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

const ENGINE_REACTOR_DARWIN: &str = include_str!("../prelude/engine/reactor/darwin.cinch");
const STDLIB_PKG: &str = include_str!("../prelude/package.toml");

fn fresh_dir(tag: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "cinch-engine-reactor-darwin-{tag}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[cfg(target_os = "macos")]
fn build_and_run_leak_checked(tag: &str, src: &str, expected_code: i32) {
    let dir = fresh_dir(tag);
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    let exe = common::build_executable(&dir, "Main.cinch", &format!("reactor-darwin-{tag}"))
        .unwrap_or_else(|e| panic!("{tag}: build failed:\n{e}"));

    let out = Command::new(&exe)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "64M")
        .output()
        .expect("run built binary");
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let _ = std::fs::remove_dir_all(&dir);

    assert_eq!(
        out.status.code(),
        Some(expected_code),
        "{tag}: expected exit {expected_code}, got {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        out.status.code()
    );
    assert!(
        stderr.contains("cinch-leak: live=0 immortal=0 leaked=0"),
        "{tag}: expected clean leak report (`leaked=0`), got stderr:\n{stderr}"
    );
}

#[test]
fn engine_reactor_darwin_registered_documented_and_checks() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/package.toml");
    let entry = pkg
        .modules
        .iter()
        .find(|m| m.name == "Engine.Reactor.Darwin")
        .expect("Engine.Reactor.Darwin listed in seed/prelude/package.toml modules");
    assert_eq!(entry.path, "Engine/Reactor/Darwin.cinch");

    common::assert_documented("Engine.Reactor.Darwin", ENGINE_REACTOR_DARWIN);

    let dir = fresh_dir("check-iface");
    std::fs::write(
        dir.join("Main.cinch"),
        common::cinch_corpus::source("engine_reactor_darwin", "engine_reactor_darwin_registered_documented_and_checks"),
    )
    .expect("write Main.cinch");
    common::drive_with_profile(
        Mode::Check,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        None,
        &TargetProfile::native(),
    )
    .expect("Engine.Reactor.Darwin typechecks cleanly");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(target_os = "macos")]
#[test]
fn darwin_live_tcp_1000_ping_pong_writev_zero_alloc_and_zero_leak() {
    let src = common::cinch_corpus::source("engine_reactor_darwin", "darwin_live_tcp_1000_ping_pong_writev_zero_alloc_and_zero_leak");

    build_and_run_leak_checked("tcp-1000-ping-pong", src, 0);
}

#[cfg(target_os = "macos")]
#[test]
fn darwin_live_udp_reuseport_loopback_roundtrip() {
    let src = common::cinch_corpus::source("engine_reactor_darwin", "darwin_live_udp_reuseport_loopback_roundtrip");

    build_and_run_leak_checked("udp-reuseport-roundtrip", src, 0);
}

#[cfg(target_os = "macos")]
#[test]
fn darwin_live_f_nocache_direct_disk_sendfile_and_reactor_ops_bridge() {
    let tmp_dir = fresh_dir("direct-disk-file");
    let file_path = tmp_dir.join("cinch_f_nocache_test.bin");
    let path_escaped = file_path
        .to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"");

    let src = common::cinch_corpus::source("engine_reactor_darwin", "darwin_live_f_nocache_direct_disk_sendfile_and_reactor_ops_bridge")
    .replace("__DIRECT_FILE_PATH__", &path_escaped);

    build_and_run_leak_checked("f-nocache-sendfile-cap", &src, 0);
    let _ = std::fs::remove_dir_all(&tmp_dir);
}
