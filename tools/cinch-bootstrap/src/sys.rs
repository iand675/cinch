//! OS/Unix utilities (flock, host identity, shlex, executable checks, temp dirs) in pure std.
use std::collections::BTreeMap;
use std::env;
use std::fs::{self, File};
use std::io::{self, Read};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::io::AsRawFd;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use crate::json::Json;

pub const LOCK_SH: i32 = 1;
pub const LOCK_EX: i32 = 2;
pub const LOCK_NB: i32 = 4;
pub const LOCK_UN: i32 = 8;

extern "C" {
    fn flock(fd: i32, operation: i32) -> i32;
    fn access(path: *const std::ffi::c_char, mode: i32) -> i32;
    fn wait4(pid: i32, status: *mut i32, options: i32, rusage: *mut Rusage) -> i32;
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Timeval {
    tv_sec: std::os::raw::c_long,
    #[cfg(any(target_os = "macos", target_os = "freebsd"))]
    tv_usec: i32,
    #[cfg(any(target_os = "macos", target_os = "freebsd"))]
    _pad: i32,
    #[cfg(not(any(target_os = "macos", target_os = "freebsd")))]
    tv_usec: std::os::raw::c_long,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Rusage {
    ru_utime: Timeval,
    ru_stime: Timeval,
    ru_maxrss: std::os::raw::c_long,
    _rest: [std::os::raw::c_long; 13],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProcUsage {
    pub exit_code: i32,
    pub wall_ms: u64,
    pub user_cpu_ms: u64,
    pub sys_cpu_ms: u64,
    pub max_rss_bytes: u64,
}

fn timeval_ms(tv: Timeval) -> u64 {
    let sec = (tv.tv_sec.max(0)) as u64;
    let usec = (tv.tv_usec.max(0)) as u64;
    sec.saturating_mul(1000).saturating_add(usec / 1000)
}

fn maxrss_bytes(ru_maxrss: std::os::raw::c_long) -> u64 {
    let raw = (ru_maxrss.max(0)) as u64;
    #[cfg(target_os = "macos")]
    {
        raw
    }
    #[cfg(not(target_os = "macos"))]
    {
        raw.saturating_mul(1024)
    }
}

/// Reap a spawned child process using `wait4` to capture exact CPU and peak RSS.
pub fn wait_child_measured(child: Child, started: Instant) -> io::Result<ProcUsage> {
    let pid = child.id() as i32;
    let mut status: i32 = 0;
    let mut usage = Rusage::default();
    loop {
        let rc = unsafe { wait4(pid, &mut status, 0, &mut usage) };
        if rc >= 0 {
            break;
        }
        let err = io::Error::last_os_error();
        if err.kind() == io::ErrorKind::Interrupted {
            continue;
        }
        return Err(err);
    }
    // `wait4` has already reaped `pid`; prevent Rust's Child from doing anything on drop.
    std::mem::forget(child);
    let wall_ms = started.elapsed().as_millis() as u64;
    let exit_status = ExitStatus::from_raw(status);
    Ok(ProcUsage {
        exit_code: exit_status.code().unwrap_or(1),
        wall_ms,
        user_cpu_ms: timeval_ms(usage.ru_utime),
        sys_cpu_ms: timeval_ms(usage.ru_stime),
        max_rss_bytes: maxrss_bytes(usage.ru_maxrss),
    })
}

/// Spawn `cmd` and reap it with `wait4`.
pub fn run_command_measured(cmd: &mut Command) -> io::Result<ProcUsage> {
    let started = Instant::now();
    let child = cmd.spawn()?;
    wait_child_measured(child, started)
}

/// Spawn `cmd` with piped stdout/stderr, drain them concurrently, and reap via `wait4`.
pub fn run_command_output_measured(cmd: &mut Command) -> io::Result<(ProcUsage, Vec<u8>, Vec<u8>)> {
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let started = Instant::now();
    let mut child = cmd.spawn()?;
    let mut out_pipe = child.stdout.take();
    let mut err_pipe = child.stderr.take();
    let (out_res, err_res) = std::thread::scope(|scope| {
        let err_handle = scope.spawn(move || -> io::Result<Vec<u8>> {
            let mut buf = Vec::new();
            if let Some(ref mut pipe) = err_pipe {
                pipe.read_to_end(&mut buf)?;
            }
            Ok(buf)
        });
        let mut out_buf = Vec::new();
        let out_res = if let Some(ref mut pipe) = out_pipe {
            pipe.read_to_end(&mut out_buf).map(|_| out_buf)
        } else {
            Ok(out_buf)
        };
        let err_res = err_handle
            .join()
            .unwrap_or_else(|_| Err(io::Error::new(io::ErrorKind::Other, "stderr reader panicked")));
        (out_res, err_res)
    });
    let usage = wait_child_measured(child, started)?;
    Ok((usage, out_res?, err_res?))
}

/// Format current UTC timestamp as ISO-8601 `YYYY-MM-DDTHH:MM:SSZ` without external crates.
pub fn utc_timestamp_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format_utc_epoch(secs)
}

pub fn format_utc_epoch(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3600;
    let min = (rem % 3600) / 60;
    let sec = rem % 60;
    // Howard Hinnant's civil_from_days algorithm (days since 1970-01-01).
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    format!("{year:04}-{m:02}-{d:02}T{hour:02}:{min:02}:{sec:02}Z")
}

const W_OK: i32 = 2;
const X_OK: i32 = 1;

pub fn flock_file(file: &File, op: i32) -> io::Result<()> {
    let rc = unsafe { flock(file.as_raw_fd(), op) };
    if rc == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

pub fn is_executable(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    let Ok(cstr) = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()) else {
        return (meta.permissions().mode() & 0o111) != 0;
    };
    unsafe { access(cstr.as_ptr(), X_OK) == 0 }
}

pub fn is_writable(path: &Path) -> bool {
    let Ok(cstr) = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()) else {
        return false;
    };
    unsafe { access(cstr.as_ptr(), W_OK) == 0 }
}

pub fn set_mode(path: &Path, mode: u32) -> io::Result<()> {
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
}

pub fn host_system() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "Darwin"
    }
    #[cfg(target_os = "linux")]
    {
        "Linux"
    }
    #[cfg(target_os = "freebsd")]
    {
        "FreeBSD"
    }
    #[cfg(target_os = "windows")]
    {
        "Windows"
    }
    #[cfg(not(any(
        target_os = "macos",
        target_os = "linux",
        target_os = "freebsd",
        target_os = "windows"
    )))]
    {
        std::env::consts::OS
    }
}

pub fn host_machine() -> &'static str {
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        "arm64"
    }
    #[cfg(all(not(target_os = "macos"), target_arch = "aarch64"))]
    {
        "aarch64"
    }
    #[cfg(target_arch = "x86_64")]
    {
        "x86_64"
    }
    #[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
    {
        std::env::consts::ARCH
    }
}

pub fn host_json() -> Json {
    let mut map = BTreeMap::new();
    map.insert("machine".into(), Json::Str(host_machine().into()));
    map.insert("system".into(), Json::Str(host_system().into()));
    Json::Object(map)
}

pub fn cpu_count() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(2)
}

pub fn which(name: &str) -> Option<PathBuf> {
    let p = Path::new(name);
    if name.contains('/') {
        return if is_executable(p) {
            Some(p.to_path_buf())
        } else {
            None
        };
    }
    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        let cand = dir.join(name);
        if is_executable(&cand) {
            return Some(cand);
        }
    }
    None
}

/// Find the repository root: CINCH_ROOT env, or walk up from cwd/exe looking for `compiler/pins/stage0.lock.json`.
pub fn find_repo_root() -> PathBuf {
    if let Ok(val) = env::var("CINCH_ROOT") {
        if !val.is_empty() {
            return PathBuf::from(val);
        }
    }
    if let Ok(cwd) = env::current_dir() {
        for anc in cwd.ancestors() {
            if anc.join("compiler/pins/stage0.lock.json").is_file() {
                return anc.to_path_buf();
            }
        }
    }
    if let Ok(exe) = env::current_exe() {
        for anc in exe.ancestors() {
            if anc.join("compiler/pins/stage0.lock.json").is_file() {
                return anc.to_path_buf();
            }
        }
    }
    env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

/// Find a sibling binary next to the current executable (e.g. `cinch-shard-ir`).
pub fn find_sibling_bin(name: &str) -> Option<PathBuf> {
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            let cand = dir.join(name);
            if is_executable(&cand) {
                return Some(cand);
            }
        }
    }
    which(name)
}

/// Canonicalize a path even if its leaf doesn't exist yet (like Python's `Path.resolve()`).
pub fn resolve_path(path: &Path) -> PathBuf {
    if let Ok(canon) = fs::canonicalize(path) {
        return canon;
    }
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(path)
    };
    let mut existing = abs.as_path();
    let mut suffix = Vec::new();
    while !existing.exists() {
        if let Some(name) = existing.file_name() {
            suffix.push(name.to_os_string());
        } else {
            break;
        }
        match existing.parent() {
            Some(parent) => existing = parent,
            None => break,
        }
    }
    let mut base = fs::canonicalize(existing).unwrap_or_else(|_| existing.to_path_buf());
    for part in suffix.into_iter().rev() {
        base.push(part);
    }
    normalize_lexically(&base)
}

pub fn normalize_lexically(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Minimal POSIX shlex.split equivalent.
pub fn shlex_split(input: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut in_token = false;
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            ' ' | '\t' | '\n' | '\r' => {
                if in_token {
                    out.push(std::mem::take(&mut current));
                    in_token = false;
                }
            }
            '\'' => {
                in_token = true;
                let mut closed = false;
                for c in chars.by_ref() {
                    if c == '\'' {
                        closed = true;
                        break;
                    }
                    current.push(c);
                }
                if !closed {
                    return Err("unterminated single quote".into());
                }
            }
            '"' => {
                in_token = true;
                let mut closed = false;
                while let Some(c) = chars.next() {
                    if c == '"' {
                        closed = true;
                        break;
                    }
                    if c == '\\' {
                        match chars.peek().copied() {
                            Some(n @ ('"' | '\\' | '$' | '`' | '\n')) => {
                                chars.next();
                                if n != '\n' {
                                    current.push(n);
                                }
                            }
                            _ => current.push('\\'),
                        }
                    } else {
                        current.push(c);
                    }
                }
                if !closed {
                    return Err("unterminated double quote".into());
                }
            }
            '\\' => {
                in_token = true;
                if let Some(next) = chars.next() {
                    current.push(next);
                } else {
                    return Err("trailing backslash".into());
                }
            }
            c => {
                in_token = true;
                current.push(c);
            }
        }
    }
    if in_token {
        out.push(current);
    }
    Ok(out)
}

/// Minimal POSIX shlex.quote equivalent.
pub fn shlex_quote(word: &str) -> String {
    if word.is_empty() {
        return "''".into();
    }
    let safe = word.bytes().all(|b| {
        b.is_ascii_alphanumeric() || matches!(b, b'_' | b'@' | b'%' | b'+' | b'=' | b':' | b',' | b'.' | b'/' | b'-')
    });
    if safe {
        word.to_string()
    } else {
        format!("'{}'", word.replace('\'', "'\"'\"'"))
    }
}

pub fn shlex_join<S: AsRef<str>>(words: &[S]) -> String {
    words
        .iter()
        .map(|w| shlex_quote(w.as_ref()))
        .collect::<Vec<_>>()
        .join(" ")
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Simple RAII temporary directory (pure std).
pub struct TempDir {
    path: PathBuf,
}

impl TempDir {
    pub fn new(prefix: &str) -> io::Result<Self> {
        Self::new_in(&env::temp_dir(), prefix)
    }

    pub fn new_in(parent: &Path, prefix: &str) -> io::Result<Self> {
        fs::create_dir_all(parent)?;
        let pid = std::process::id();
        for _ in 0..1024 {
            let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
            let ts = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let name = format!("{prefix}{pid}-{n}-{:x}", ts & 0xffff_ffff);
            let path = parent.join(name);
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path }),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "could not allocate temporary directory",
        ))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// Copy a file preserving its permissions and modification time (like Python `shutil.copy2`).
pub fn copy_preserving_meta(src: &Path, dst: &Path) -> io::Result<()> {
    let meta = fs::metadata(src)?;
    fs::copy(src, dst)?;
    let _ = fs::set_permissions(dst, meta.permissions());
    if let Ok(mtime) = meta.modified() {
        if let Ok(f) = fs::OpenOptions::new().write(true).open(dst) {
            let _ = f.set_modified(mtime);
        }
    }
    Ok(())
}

/// Recursively copy a directory preserving symlinks, permissions, and mtimes.
pub fn copy_tree(src: &Path, dst: &Path) -> io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if file_type.is_symlink() {
            let target = fs::read_link(&from)?;
            std::os::unix::fs::symlink(target, &to)?;
        } else if file_type.is_dir() {
            copy_tree(&from, &to)?;
        } else {
            copy_preserving_meta(&from, &to)?;
        }
    }
    if let Ok(meta) = fs::metadata(src) {
        let _ = fs::set_permissions(dst, meta.permissions());
    }
    Ok(())
}

/// Walk directory recursively, returning all files (not following symlinks unless requested).
pub fn walk_files(root: &Path) -> io::Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    walk_files_rec(root, &mut out)?;
    out.sort();
    Ok(out)
}

fn walk_files_rec(dir: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
    if !dir.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let ft = entry.file_type()?;
        if ft.is_dir() {
            walk_files_rec(&path, out)?;
        } else if ft.is_file() || (ft.is_symlink() && path.is_file()) {
            out.push(path);
        }
    }
    Ok(())
}

/// Check if string is exact lowercase hex of length `len`.
pub fn is_hex_len(s: &str, len: usize) -> bool {
    s.len() == len && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}
