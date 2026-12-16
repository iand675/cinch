//! Resident Unix-socket frontend daemon (`cinch --serve [--socket <path>]`).
//!
//! Keeps `seed/prelude` (base library) and decoded `.cpk` package interfaces hot in RAM
//! inside one persistent process across repeated `cinch check` invocations, plus a
//! content-addressed in-RAM check result cache so unchanged files verify in <0.1 ms.
//!
//! Client auto-routing: when `CINCH_SERVE_SOCK` is set and a daemon is listening,
//! `cinch check <file>` transparently delegates over the Unix socket and falls back
//! cleanly to local in-process checking if the socket is unavailable.

use crate::driver::{driver_opts, DriverOptions, Mode};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};

pub const REQ_PING: u8 = 1;
pub const REQ_CHECK: u8 = 2;
pub const REQ_SHUTDOWN: u8 = 3;

pub const RESP_OK: u8 = 0;
pub const RESP_ERR: u8 = 1;

fn fnv1a_bytes(data: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for &b in data {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

pub fn write_frame<W: Write>(w: &mut W, tag: u8, payload: &[u8]) -> std::io::Result<()> {
    let mut hdr = [0u8; 5];
    hdr[0] = tag;
    hdr[1..5].copy_from_slice(&(payload.len() as u32).to_le_bytes());
    w.write_all(&hdr)?;
    if !payload.is_empty() {
        w.write_all(payload)?;
    }
    w.flush()
}

pub fn read_frame<R: Read>(r: &mut R) -> std::io::Result<(u8, Vec<u8>)> {
    let mut hdr = [0u8; 5];
    r.read_exact(&mut hdr)?;
    let tag = hdr[0];
    let len = u32::from_le_bytes(hdr[1..5].try_into().unwrap()) as usize;
    let mut payload = vec![0u8; len];
    if len > 0 {
        r.read_exact(&mut payload)?;
    }
    Ok((tag, payload))
}

/// Default socket path (`CINCH_SERVE_SOCK` or `~/.cache/cinch-bootstrap/cinch-serve.sock`).
pub fn default_socket_path() -> PathBuf {
    if let Ok(p) = std::env::var("CINCH_SERVE_SOCK") {
        if !p.is_empty() {
            return PathBuf::from(p);
        }
    }
    if let Some(root) = crate::base_artifact::shared_cache_root() {
        return root.join("cinch-serve.sock");
    }
    std::env::temp_dir().join("cinch-serve.sock")
}

/// Run the resident Unix-socket frontend daemon loop.
#[cfg(unix)]
pub fn run_serve_daemon(sock_path: &Path) -> Result<(), String> {
    if sock_path.exists() {
        let _ = std::fs::remove_file(sock_path);
    }
    if let Some(parent) = sock_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let listener = UnixListener::bind(sock_path)
        .map_err(|e| format!("bind {}: {e}", sock_path.display()))?;

    // Content-addressed check result cache keyed by (path_hash ^ content_hash) -> Result<i32, String>
    let mut check_cache: HashMap<u64, Result<i32, String>> = HashMap::new();

    for stream_res in listener.incoming() {
        let mut stream = match stream_res {
            Ok(s) => s,
            Err(_) => continue,
        };
        let (tag, payload) = match read_frame(&mut stream) {
            Ok(f) => f,
            Err(_) => continue,
        };
        match tag {
            REQ_PING => {
                let msg = format!(
                    "ok pid={} cached_checks={}",
                    std::process::id(),
                    check_cache.len()
                );
                let _ = write_frame(&mut stream, RESP_OK, msg.as_bytes());
            }
            REQ_SHUTDOWN => {
                let _ = write_frame(&mut stream, RESP_OK, b"bye");
                break;
            }
            REQ_CHECK => {
                let t0 = Instant::now();
                let path_str = String::from_utf8_lossy(&payload);
                let path = PathBuf::from(path_str.trim());
                let bytes = match std::fs::read(&path) {
                    Ok(b) => b,
                    Err(e) => {
                        let msg = format!("read {}: {e}", path.display());
                        let _ = write_frame(&mut stream, RESP_ERR, msg.as_bytes());
                        continue;
                    }
                };
                let key = fnv1a_bytes(path_str.as_bytes()) ^ fnv1a_bytes(&bytes);
                if let Some(cached) = check_cache.get(&key) {
                    match cached {
                        Ok(code) => {
                            let msg = format!("ok code={code} cache_hit=true");
                            let _ = write_frame(&mut stream, RESP_OK, msg.as_bytes());
                        }
                        Err(err) => {
                            let _ = write_frame(&mut stream, RESP_ERR, err.as_bytes());
                        }
                    }
                    continue;
                }
                let opts = DriverOptions::default();
                let res = driver_opts(Mode::Check, &path, None, &opts)
                    .map_err(|e| e.to_string());
                let ms = t0.elapsed().as_secs_f64() * 1000.0;
                check_cache.insert(key, res.clone());
                match res {
                    Ok(code) => {
                        let msg = format!("ok code={code} cache_hit=false ms={ms:.2}");
                        let _ = write_frame(&mut stream, RESP_OK, msg.as_bytes());
                    }
                    Err(err) => {
                        let _ = write_frame(&mut stream, RESP_ERR, err.as_bytes());
                    }
                }
            }
            _ => {
                let _ = write_frame(&mut stream, RESP_ERR, b"unknown serve request tag");
            }
        }
    }
    let _ = std::fs::remove_file(sock_path);
    Ok(())
}

#[cfg(not(unix))]
pub fn run_serve_daemon(_sock_path: &Path) -> Result<(), String> {
    Err("cinch --serve requires Unix domain sockets".into())
}

#[cfg(unix)]
pub fn ping_serve_daemon(sock: &Path) -> Result<String, String> {
    let mut stream = UnixStream::connect(sock)
        .map_err(|e| format!("connect {}: {e}", sock.display()))?;
    write_frame(&mut stream, REQ_PING, &[]).map_err(|e| format!("write ping: {e}"))?;
    let (tag, payload) = read_frame(&mut stream).map_err(|e| format!("read ping: {e}"))?;
    if tag == RESP_OK {
        Ok(String::from_utf8_lossy(&payload).into_owned())
    } else {
        Err(String::from_utf8_lossy(&payload).into_owned())
    }
}

#[cfg(unix)]
pub fn check_via_serve_daemon(sock: &Path, file: &Path) -> Result<String, String> {
    let abs = file.canonicalize().unwrap_or_else(|_| file.to_path_buf());
    let mut stream = UnixStream::connect(sock)
        .map_err(|e| format!("connect {}: {e}", sock.display()))?;
    write_frame(&mut stream, REQ_CHECK, abs.to_string_lossy().as_bytes())
        .map_err(|e| format!("write check: {e}"))?;
    let (tag, payload) = read_frame(&mut stream).map_err(|e| format!("read check: {e}"))?;
    let text = String::from_utf8_lossy(&payload).into_owned();
    if tag == RESP_OK {
        Ok(text)
    } else {
        Err(text)
    }
}

#[cfg(unix)]
pub fn shutdown_serve_daemon(sock: &Path) -> Result<(), String> {
    let mut stream = UnixStream::connect(sock)
        .map_err(|e| format!("connect {}: {e}", sock.display()))?;
    write_frame(&mut stream, REQ_SHUTDOWN, &[]).map_err(|e| format!("write shutdown: {e}"))?;
    let _ = read_frame(&mut stream);
    Ok(())
}

/// If `CINCH_SERVE_SOCK` is explicitly set and listening (and `opts` uses default check settings),
/// route `cinch check <file>` through the resident daemon. Returns `None` to fall back locally.
#[cfg(unix)]
pub fn try_check_via_configured_daemon(
    file: &Path,
    opts: &DriverOptions,
) -> Option<Result<i32, String>> {
    let sock_str = std::env::var("CINCH_SERVE_SOCK").ok()?;
    if sock_str.trim().is_empty() {
        return None;
    }
    if opts.target.is_some()
        || !opts.package_objects.is_empty()
        || opts.dump_core.is_some()
        || opts.rebuild_store
        || opts.jpl
        || opts.deny_todo
        || opts.model_fail_on_capped
        || opts.prim_verify.is_some()
    {
        return None;
    }
    let sock = PathBuf::from(sock_str.trim());
    if !sock.exists() {
        return None;
    }
    match check_via_serve_daemon(&sock, file) {
        Ok(msg) => {
            // Parse `code=N` if present; default 0
            let code = msg
                .split_whitespace()
                .find_map(|tok| tok.strip_prefix("code=").and_then(|n| n.parse::<i32>().ok()))
                .unwrap_or(0);
            Some(Ok(code))
        }
        Err(e) if e.starts_with("connect ") => None,
        Err(e) => Some(Err(e)),
    }
}

#[cfg(not(unix))]
pub fn try_check_via_configured_daemon(
    _file: &Path,
    _opts: &DriverOptions,
) -> Option<Result<i32, String>> {
    None
}

/// CLI entrypoint for `cinch --serve [--socket <path>]` / `cinch --serve ping|shutdown`.
pub fn cli(args: &[String]) -> i32 {
    let mut sock = default_socket_path();
    let mut action = "serve";
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--socket" | "-s" if i + 1 < args.len() => {
                sock = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            "ping" => {
                action = "ping";
                i += 1;
            }
            "shutdown" => {
                action = "shutdown";
                i += 1;
            }
            "-h" | "--help" => {
                println!(
                    "usage: cinch --serve [ping|shutdown] [--socket <path>]\n\
                     Keeps the base library and decoded interfaces warm in RAM over a Unix socket."
                );
                return 0;
            }
            _ => i += 1,
        }
    }
    #[cfg(unix)]
    match action {
        "ping" => match ping_serve_daemon(&sock) {
            Ok(msg) => {
                println!("{msg}");
                0
            }
            Err(e) => {
                eprintln!("cinch --serve ping: {e}");
                1
            }
        },
        "shutdown" => match shutdown_serve_daemon(&sock) {
            Ok(()) => {
                println!("ok shutdown");
                0
            }
            Err(e) => {
                eprintln!("cinch --serve shutdown: {e}");
                1
            }
        },
        _ => {
            eprintln!("cinch --serve: listening on {}", sock.display());
            match run_serve_daemon(&sock) {
                Ok(()) => 0,
                Err(e) => {
                    eprintln!("cinch --serve: {e}");
                    1
                }
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = (sock, action);
        eprintln!("cinch --serve requires Unix domain sockets");
        1
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn serve_daemon_ping_check_cache_hit_and_shutdown() {
        let tmp = std::env::temp_dir().join(format!(
            "cinch-seed-serve-daemon-test-{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&tmp);
        let src = tmp.join("ok.cinch");
        std::fs::write(&src, "main: Int\nmain = 42\n").unwrap();
        let sock = tmp.join("serve.sock");
        let sock_srv = sock.clone();
        let srv = std::thread::spawn(move || {
            let _ = run_serve_daemon(&sock_srv);
        });
        for _ in 0..80 {
            if sock.exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }

        let p = ping_serve_daemon(&sock).expect("ping serve daemon");
        assert!(p.contains("cached_checks=0"), "unexpected ping: {p}");

        let r1 = check_via_serve_daemon(&sock, &src).expect("first check via daemon");
        assert!(
            r1.contains("code=0") && r1.contains("cache_hit=false"),
            "unexpected r1: {r1}"
        );

        let r2 = check_via_serve_daemon(&sock, &src).expect("second check (RAM cache hit)");
        assert!(
            r2.contains("code=0") && r2.contains("cache_hit=true"),
            "expected cache_hit=true, got: {r2}"
        );

        shutdown_serve_daemon(&sock).expect("shutdown serve daemon");
        let _ = srv.join();
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
