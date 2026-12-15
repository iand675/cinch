//! Runtime networking and piped-process primitives (`seed/runtime/src/net.rs`
//! and the piped section of `seed/runtime/src/platform.rs`), driven
//! through the real compiler pipeline: the module under test
//! (`prelude/effect/net.cinch`, joined with `Effect.Process`, whose
//! `foreign import ccall` declarations bind the `cinch.runtime.net*` and
//! `cinch.runtime.process*` units to the `cinch_net_*`/`cinch_process_*`
//! externs) plus a `Main`, written into a fresh temp project directory
//! beside the entry and compiled and run by `cinch::driver::{driver,
//! Mode}` like the CLI does.
//!
//! Nothing here touches the public internet. The TCP peer is a loopback
//! listener this file stands up (`std::net::TcpListener` plus a thread
//! that echoes one line and closes its side, so the client can reach the
//! end of the stream), a refused connection is aimed at a loopback port
//! nothing listens on, and the process half drives `/bin/sh` over the
//! piped ABI.
//!
//! Each Cinch check is a top-level `check-*` function returning 0 or its
//! bit; `main` sums them, so a nonzero exit code is a bitmask naming the
//! failed checks (check k contributes bit 2^(k-1)) and the total stays
//! inside the 8-bit exit status. The checks are consumer-visible
//! semantics, never wiring: the socket round trip and its end of stream,
//! the named error of a refused connection, a closed or invented handle
//! and a `which` outside the two output pipes, the resolved-address
//! lines, and the piped child's three streams, exit code and close.

mod common;
use cinch::driver::Mode;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// The module under test: the `Effect.Net` home (the socket and
/// name-resolution capability) with its intrinsic declarations.
const NET: &str = include_str!("../prelude/effect/net.cinch");

fn write_project(name: &str, main_src: &str) -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "cinch_netprims_{}_{}_{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst),
        name
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project dir");
    for (file, src) in [("Net.cinch", NET), ("Main.cinch", main_src)] {
        std::fs::write(dir.join(file), src).expect("write module");
    }
    dir
}

/// Compile and run the project's entry on a wide-stack thread (the
/// checker recurses per nested expression, so a project of this size
/// needs more than the default test thread has; the `lib_*` harnesses in
/// this directory do the same).
fn run_main(name: &str, main_src: &str) -> i32 {
    let dir = write_project(name, main_src);
    match common::drive(Mode::Run, &dir, "Main.cinch", None) {
        Ok(code) => code,
        Err(e) => panic!("{name}: compilation failed: {e}"),
    }
}

fn expect_ok(name: &str, main_src: &str) {
    let code = run_main(name, main_src);
    assert_eq!(code, 0, "{name}: check bitmask {code}");
}

/// A loopback listener with a peer thread that echoes one line back and
/// then closes its side (the client's next read is the end of the
/// stream). The port answers.
fn echoing_peer() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let port = listener.local_addr().expect("local addr").port();
    std::thread::spawn(move || {
        if let Ok((mut s, _)) = listener.accept() {
            let mut line = Vec::new();
            let mut one = [0u8; 1];
            while std::io::Read::read(&mut s, &mut one).unwrap_or(0) == 1 {
                line.push(one[0]);
                if one[0] == b'\n' {
                    break;
                }
            }
            let mut reply = b"echo:".to_vec();
            reply.extend_from_slice(&line);
            let _ = std::io::Write::write_all(&mut s, &reply);
            let _ = std::io::Write::flush(&mut s);
        }
    });
    port
}

/// A loopback port nothing listens on (bound, then dropped): the
/// connection is refused rather than answered. The port is verified
/// free again after the drop, because the OS can re-hand a freed port
/// to another process (the only way this probe goes wrong, and it was
/// observed once under load).
fn dead_port() -> u16 {
    for _ in 0..16 {
        let l = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let port = l.local_addr().expect("local addr").port();
        drop(l);
        if std::net::TcpStream::connect(("127.0.0.1", port)).is_err() {
            return port;
        }
    }
    panic!("no free loopback port after 16 attempts");
}

/// A path as a Cinch string literal (the probes splice their scratch
/// directory into the program text).
fn lit(p: &Path) -> String {
    let mut out = String::from("\"");
    for ch in p.to_string_lossy().chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[test]
fn socket_round_trip_eof_refusal_and_resolution() {
    // The socket probes: connect to a real loopback peer, write a line,
    // read the peer's echo back whole, read the end of the stream as an
    // EMPTY buffer (not an error), see the closed handle rejected, aim a
    // connection at a port nothing listens on (the documented error, no
    // hang and no panic), see an invented handle rejected, and resolve
    // the local name into at least one newline-terminated address line.
    let port = echoing_peer();
    let dead = dead_port();
    let src = common::cinch_corpus::source("runtime_net_prims", "socket_round_trip_eof_refusal_and_resolution")
    .replace("__PORT__", &port.to_string())
    .replace("__DEAD__", &dead.to_string());
    expect_ok("net-sockets", &src);
}

#[test]
fn piped_child_streams_cwd_env_exit_code_and_named_errors() {
    // The piped-process probes: spawn `/bin/sh` behind three pipes, feed
    // its stdin, read stdout and stderr APART (each to its own end), see
    // the environment addition arrive and the child's working directory
    // take effect (it writes a file beside its cwd), observe the exit
    // code through the wait, and see the closed handle and the two
    // malformed-argument cases rejected by name.
    let dir = std::env::temp_dir().join(format!("cinch_netprims_pipe_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch dir");
    let src = common::cinch_corpus::source("runtime_net_prims", "piped_child_streams_cwd_env_exit_code_and_named_errors")
    .replace("__DIR__", &lit(&dir));
    expect_ok("net-pipes", &src);
    // The child ran in the directory it was given.
    assert_eq!(
        std::fs::read_to_string(dir.join("cwd-check.txt")).expect("the child's file"),
        "here\n"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
