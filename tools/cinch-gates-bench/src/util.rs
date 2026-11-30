//! Shared std-only process, filesystem, path, and formatting utilities.

use std::env;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone)]
pub struct CmdOutput {
    pub returncode: i32,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
    pub elapsed_secs: f64,
}

pub fn run_cmd(
    program: &str,
    args: &[String],
    cwd: Option<&Path>,
    extra_env: &[(&str, &str)],
) -> Result<CmdOutput, String> {
    run_cmd_timeout(program, args, cwd, extra_env, None)
}

pub fn run_cmd_timeout(
    program: &str,
    args: &[String],
    cwd: Option<&Path>,
    extra_env: &[(&str, &str)],
    timeout: Option<Duration>,
) -> Result<CmdOutput, String> {
    let t0 = Instant::now();
    let mut cmd = Command::new(program);
    cmd.args(args).stdout(Stdio::piped()).stderr(Stdio::piped());
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    for (k, v) in extra_env {
        cmd.env(k, v);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("failed to spawn `{program}`: {e}"))?;

    let mut out_pipe = child.stdout.take().ok_or("missing stdout pipe")?;
    let mut err_pipe = child.stderr.take().ok_or("missing stderr pipe")?;

    let out_handle = thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = out_pipe.read_to_end(&mut buf);
        String::from_utf8_lossy(&buf).into_owned()
    });
    let err_handle = thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = err_pipe.read_to_end(&mut buf);
        String::from_utf8_lossy(&buf).into_owned()
    });

    let mut timed_out = false;
    let status = match timeout {
        None => child
            .wait()
            .map_err(|e| format!("failed waiting for `{program}`: {e}"))?,
        Some(limit) => loop {
            match child.try_wait() {
                Ok(Some(st)) => break st,
                Ok(None) => {
                    if t0.elapsed() >= limit {
                        timed_out = true;
                        let _ = child.kill();
                        break child
                            .wait()
                            .map_err(|e| format!("failed reaping `{program}`: {e}"))?;
                    }
                    thread::sleep(Duration::from_millis(20));
                }
                Err(e) => return Err(format!("failed polling `{program}`: {e}")),
            }
        },
    };

    let stdout = out_handle.join().unwrap_or_default();
    let stderr = err_handle.join().unwrap_or_default();
    let elapsed_secs = t0.elapsed().as_secs_f64();

    let returncode = if timed_out {
        -1
    } else {
        exit_code_from_status(&status)
    };

    Ok(CmdOutput {
        returncode,
        stdout,
        stderr,
        timed_out,
        elapsed_secs,
    })
}

#[cfg(unix)]
pub fn exit_code_from_status(status: &std::process::ExitStatus) -> i32 {
    use std::os::unix::process::ExitStatusExt;
    if let Some(code) = status.code() {
        code
    } else if let Some(sig) = status.signal() {
        -sig
    } else {
        1
    }
}

#[cfg(not(unix))]
pub fn exit_code_from_status(status: &std::process::ExitStatus) -> i32 {
    status.code().unwrap_or(1)
}

pub fn which(bin: &str) -> Option<PathBuf> {
    let p = Path::new(bin);
    if bin.contains(std::path::MAIN_SEPARATOR) || bin.contains('/') {
        if is_executable_file(p) {
            return Some(p.to_path_buf());
        }
        return None;
    }
    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        let cand = dir.join(bin);
        if is_executable_file(&cand) {
            return Some(cand);
        }
    }
    None
}

#[cfg(unix)]
fn is_executable_file(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    match fs::metadata(path) {
        Ok(m) => m.is_file() && (m.permissions().mode() & 0o111 != 0),
        Err(_) => false,
    }
}

#[cfg(not(unix))]
fn is_executable_file(path: &Path) -> bool {
    path.is_file()
}

pub fn find_repo_root() -> PathBuf {
    let is_root = |d: &Path| {
        d.join("tooling/verification/tcb_allowlist.json").is_file()
            || (d.join("seed/Cargo.toml").is_file() && d.join("benchmarks/engine").is_dir())
    };
    if let Ok(cwd) = env::current_dir() {
        for anc in cwd.ancestors() {
            if is_root(anc) {
                return anc.to_path_buf();
            }
        }
    }
    if let Ok(exe) = env::current_exe() {
        for anc in exe.ancestors() {
            if is_root(anc) {
                return anc.to_path_buf();
            }
        }
    }
    env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn resolve_cinch_bin(requested: Option<&str>, repo_root: &Path) -> String {
    if let Some(req) = requested {
        if req != "cinch" {
            return req.to_string();
        }
        if which("cinch").is_some() {
            return "cinch".to_string();
        }
    }
    for cand in [
        repo_root.join("seed/target/release/cinch"),
        repo_root.join("build/bootstrap/stage3/cinch"),
        repo_root.join("seed/target/debug/cinch"),
    ] {
        if cand.is_file() {
            return cand.to_string_lossy().into_owned();
        }
    }
    requested.unwrap_or("cinch").to_string()
}

pub fn resolve_cinch_bin_optional(requested: Option<&str>, repo_root: &Path) -> Option<String> {
    if let Some(req) = requested {
        let p = Path::new(req);
        if p.is_file() {
            return Some(p.to_string_lossy().into_owned());
        }
        if let Some(w) = which(req) {
            return Some(w.to_string_lossy().into_owned());
        }
    }
    for cand in [
        repo_root.join("seed/target/release/cinch"),
        repo_root.join("build/bootstrap/stage3/cinch"),
        repo_root.join("seed/target/debug/cinch"),
    ] {
        if cand.is_file() {
            return Some(cand.to_string_lossy().into_owned());
        }
    }
    which("cinch").map(|p| p.to_string_lossy().into_owned())
}

pub struct TempDir {
    path: PathBuf,
}

impl TempDir {
    pub fn new(prefix: &str) -> Result<Self, String> {
        let base = env::temp_dir();
        let pid = std::process::id();
        for _ in 0..64 {
            let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.subsec_nanos())
                .unwrap_or(0);
            let dir = base.join(format!("{prefix}{pid}_{n}_{nanos}"));
            match fs::create_dir(&dir) {
                Ok(()) => return Ok(Self { path: dir }),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(format!("failed creating temp dir {}: {e}", dir.display())),
            }
        }
        Err(format!("failed creating unique temp dir with prefix `{prefix}`"))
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

pub fn round_digits(val: f64, digits: u32) -> f64 {
    let factor = 10f64.powi(digits as i32);
    (val * factor).round() / factor
}

pub fn format_with_commas(n: i64) -> String {
    let neg = n < 0;
    let s = n.unsigned_abs().to_string();
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len() + s.len() / 3 + 1);
    if neg {
        out.push('-');
    }
    for (i, &b) in bytes.iter().enumerate() {
        if i > 0 && (bytes.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(b as char);
    }
    out
}

pub fn host_system_name() -> String {
    match env::consts::OS {
        "macos" => "Darwin".to_string(),
        "linux" => "Linux".to_string(),
        "windows" => "Windows".to_string(),
        other => other.to_string(),
    }
}

pub fn host_machine_name() -> String {
    if let Ok(out) = run_cmd("uname", &["-m".to_string()], None, &[]) {
        let trimmed = out.stdout.trim();
        if out.returncode == 0 && !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    match env::consts::ARCH {
        "aarch64" => "arm64".to_string(),
        other => other.to_string(),
    }
}

pub fn host_kernel_release() -> String {
    if let Ok(out) = run_cmd("uname", &["-r".to_string()], None, &[]) {
        let trimmed = out.stdout.trim();
        if out.returncode == 0 && !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    "unknown".to_string()
}

pub fn logical_cores() -> usize {
    thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
}

/// Convert Unix epoch seconds to (year, month, day, hour, minute, second) in UTC.
/// Uses Howard Hinnant's civil-from-days algorithm.
pub fn utc_components_now() -> (i64, u32, u32, u32, u32, u32, u32) {
    let dur = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let secs = dur.as_secs() as i64;
    let micros = dur.subsec_micros();
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400) as u32;
    let hour = rem / 3600;
    let minute = (rem % 3600) / 60;
    let second = rem % 60;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    (year, m as u32, d as u32, hour, minute, second, micros)
}

pub fn utc_timestamp_z() -> String {
    let (y, m, d, hh, mm, ss, _) = utc_components_now();
    format!("{y:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}Z")
}

pub fn utc_timestamp_iso8601() -> String {
    let (y, m, d, hh, mm, ss, us) = utc_components_now();
    format!("{y:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}.{us:06}+00:00")
}

pub fn canonicalize_or_self(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}
