//! Engine benchmark harness (`cinch-engine-bench`) and baseline comparison (`cinch-compare-baseline`).

use crate::json::{self, JsonValue};
use crate::util::{
    canonicalize_or_self, format_with_commas, host_kernel_release, host_machine_name,
    host_system_name, logical_cores, round_digits, run_cmd, utc_timestamp_iso8601, which, TempDir,
};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const PERF_EVENTS: &[&str] = &[
    "cycles",
    "instructions",
    "L1-dcache-load-misses",
    "LLC-load-misses",
    "branch-misses",
    "cs",
];

pub const WAVE1_METRICS: &[&str] = &[
    "slab_alloc_free",
    "bump_arena_alloc_reset",
    "dma_pool_acquire_release",
    "spsc_ring_batch_push_pop",
    "timer_wheel_sched_cancel",
    "simd_scan_crlf",
    "simd_crc32c_4k",
    "simd_ws_mask_4k",
];

#[derive(Debug, Clone)]
pub struct BenchConfig {
    pub repo_root: PathBuf,
    pub compiler: Option<String>,
    pub source: PathBuf,
    pub opt_level: u8,
    pub out: Option<PathBuf>,
    pub no_leak_check: bool,
    pub perf: bool,
    pub external: bool,
    pub http1_url: Option<String>,
    pub http2_url: Option<String>,
    pub kv_host: Option<String>,
    pub kv_port: u16,
    pub threads: usize,
    pub connections: usize,
    pub duration: usize,
    pub wrk2_rate: usize,
    pub json_mode: bool,
}

pub fn resolve_compiler(explicit: Option<&str>, repo_root: &Path) -> Result<PathBuf, String> {
    if let Some(exp) = explicit {
        let p = Path::new(exp);
        if p.is_file() {
            return Ok(canonicalize_or_self(p));
        }
        if let Some(found) = which(exp) {
            return Ok(canonicalize_or_self(&found));
        }
        return Err(format!("specified compiler not found: {exp}"));
    }
    let candidates = [
        repo_root.join("seed/target/release/cinch"),
        repo_root.join("build/bootstrap/stage3/cinch"),
        repo_root.join("seed/target/debug/cinch"),
    ];
    for c in candidates {
        if c.is_file() {
            return Ok(canonicalize_or_self(&c));
        }
    }
    if let Some(on_path) = which("cinch") {
        return Ok(canonicalize_or_self(&on_path));
    }
    Err("could not locate Cinch compiler; tried seed/target/release/cinch, build/bootstrap/stage3/cinch, seed/target/debug/cinch, and PATH".to_string())
}

pub fn collect_host_info(compiler: &Path, opt_level: u8, repo_root: &Path) -> JsonValue {
    let sys_name = host_system_name();
    let machine = host_machine_name();
    let release = host_kernel_release();
    let mut cpu = machine.clone();
    let mut ram_gb = JsonValue::from("unknown");
    let mut os_desc = format!("{sys_name} {release} ({machine})");

    if sys_name == "Darwin" {
        if let Ok(r) = run_cmd(
            "sysctl",
            &["-n".to_string(), "machdep.cpu.brand_string".to_string()],
            None,
            &[],
        ) {
            if r.returncode == 0 && !r.stdout.trim().is_empty() {
                cpu = r.stdout.trim().to_string();
            }
        }
        if let Ok(r) = run_cmd(
            "sysctl",
            &["-n".to_string(), "hw.memsize".to_string()],
            None,
            &[],
        ) {
            if r.returncode == 0 {
                if let Ok(bytes) = r.stdout.trim().parse::<u64>() {
                    ram_gb = JsonValue::from((bytes as f64 / (1024.0 * 1024.0 * 1024.0)).round() as i64);
                }
            }
        }
        if let Ok(r) = run_cmd("sw_vers", &["-productVersion".to_string()], None, &[]) {
            if r.returncode == 0 && !r.stdout.trim().is_empty() {
                os_desc = format!("macOS {} ({machine})", r.stdout.trim());
            }
        }
    } else if sys_name == "Linux" {
        if let Ok(txt) = fs::read_to_string("/proc/cpuinfo") {
            for line in txt.lines() {
                if line.to_lowercase().starts_with("model name") {
                    if let Some((_, rhs)) = line.split_once(':') {
                        cpu = rhs.trim().to_string();
                        break;
                    }
                }
            }
        }
        if let Ok(txt) = fs::read_to_string("/proc/meminfo") {
            for line in txt.lines() {
                if line.starts_with("MemTotal:") {
                    let parts: Vec<&str> = line.split_whitespace().collect();
                    if parts.len() >= 2 {
                        if let Ok(kb) = parts[1].parse::<u64>() {
                            ram_gb = JsonValue::from((kb as f64 / (1024.0 * 1024.0)).round() as i64);
                        }
                    }
                    break;
                }
            }
        }
    }

    let mut rev = "working-copy".to_string();
    if let Ok(jj) = run_cmd(
        "jj",
        &[
            "log".to_string(),
            "-r".to_string(),
            "@".to_string(),
            "--no-graph".to_string(),
            "-T".to_string(),
            "change_id ++ \" \" ++ commit_id".to_string(),
        ],
        Some(repo_root),
        &[],
    ) {
        if jj.returncode == 0 && !jj.stdout.trim().is_empty() {
            rev = jj.stdout.trim().to_string();
        }
    }
    if rev == "working-copy" {
        if let Ok(git) = run_cmd(
            "git",
            &[
                "rev-parse".to_string(),
                "--short".to_string(),
                "HEAD".to_string(),
            ],
            Some(repo_root),
            &[],
        ) {
            if git.returncode == 0 && !git.stdout.trim().is_empty() {
                rev = git.stdout.trim().to_string();
            }
        }
    }

    JsonValue::object(vec![
        ("timestamp_utc", JsonValue::from(utc_timestamp_iso8601())),
        ("os", JsonValue::from(os_desc)),
        ("arch", JsonValue::from(machine)),
        ("cpu", JsonValue::from(cpu)),
        ("cpu_cores", JsonValue::from(logical_cores())),
        ("ram_gb", ram_gb),
        ("compiler", JsonValue::from(compiler.to_string_lossy().into_owned())),
        ("opt_level", JsonValue::from(opt_level as i64)),
        ("revision", JsonValue::from(rev)),
    ])
}

pub fn build_microbench(
    compiler: &Path,
    source: &Path,
    out_bin: &Path,
    opt_level: u8,
    repo_root: &Path,
) -> JsonValue {
    let args = vec![
        "build".to_string(),
        "--opt-level".to_string(),
        opt_level.to_string(),
        "-o".to_string(),
        out_bin.to_string_lossy().into_owned(),
        source.to_string_lossy().into_owned(),
    ];
    let mut full_cmd = vec![compiler.to_string_lossy().into_owned()];
    full_cmd.extend(args.iter().cloned());

    match run_cmd(&compiler.to_string_lossy(), &args, Some(repo_root), &[]) {
        Ok(proc) => {
            let passed = proc.returncode == 0 && out_bin.is_file();
            JsonValue::object(vec![
                (
                    "command",
                    JsonValue::Array(full_cmd.into_iter().map(JsonValue::from).collect()),
                ),
                ("returncode", JsonValue::from(proc.returncode)),
                ("stdout", JsonValue::from(proc.stdout.trim())),
                ("stderr", JsonValue::from(proc.stderr.trim())),
                ("passed", JsonValue::Bool(passed)),
            ])
        }
        Err(e) => JsonValue::object(vec![
            (
                "command",
                JsonValue::Array(full_cmd.into_iter().map(JsonValue::from).collect()),
            ),
            ("returncode", JsonValue::from(-1)),
            ("stdout", JsonValue::from("")),
            ("stderr", JsonValue::from(e)),
            ("passed", JsonValue::Bool(false)),
        ]),
    }
}

pub fn parse_microbench_output(stdout: &str) -> Result<Vec<JsonValue>, String> {
    let mut rows = Vec::new();
    for raw in stdout.lines() {
        let line = raw.trim();
        if !line.starts_with('{') {
            continue;
        }
        let mut item = json::parse(line).map_err(|e| format!("invalid microbench JSON line: {e}"))?;
        let ops = item.get("ops").and_then(|v| v.as_i64()).unwrap_or(0);
        let elapsed_ns = item.get("elapsed_ns").and_then(|v| v.as_i64()).unwrap_or(0);
        let denom = if elapsed_ns > 0 { elapsed_ns } else { 1 } as f64;
        let ns_per_op = if ops > 0 {
            round_digits(elapsed_ns as f64 / ops as f64, 3)
        } else {
            0.0
        };
        let ops_per_sec = round_digits((ops as f64 * 1_000_000_000.0) / denom, 2);
        item.set_field("ns_per_op", JsonValue::Float(ns_per_op));
        item.set_field("ops_per_sec", JsonValue::Float(ops_per_sec));
        if let Some(total_bytes) = item.get("bytes").and_then(|v| v.as_i64()) {
            let gb_per_sec = round_digits(total_bytes as f64 / denom, 3);
            item.set_field("gb_per_sec", JsonValue::Float(gb_per_sec));
        }
        rows.push(item);
    }
    Ok(rows)
}

pub fn run_microbench(bin_path: &Path, leak_check: bool) -> Result<JsonValue, String> {
    let env_vars: Vec<(&str, &str)> = if leak_check {
        vec![("CINCH_RC_DEBUG", "1"), ("CINCH_LEAK_CHECK", "1")]
    } else {
        vec![]
    };
    let proc = run_cmd(&bin_path.to_string_lossy(), &[], None, &env_vars)?;
    let rows = parse_microbench_output(&proc.stdout)?;

    let leak_clean = if leak_check {
        let stderr_l = proc.stderr.to_lowercase();
        stderr_l.contains("leaked=0") || (!stderr_l.contains("leak") && proc.returncode == 0)
    } else {
        true
    };

    let mut zero_alloc_violations: Vec<JsonValue> = Vec::new();
    for r in &rows {
        let allocs = r.get("allocs").and_then(|v| v.as_i64()).unwrap_or(1);
        let atomic_rc = r.get("atomic_rc").and_then(|v| v.as_i64()).unwrap_or(1);
        if allocs != 0 || atomic_rc != 0 {
            let mname = r.get("metric").and_then(|v| v.as_str()).unwrap_or("");
            zero_alloc_violations.push(JsonValue::from(mname));
        }
    }

    let passed = proc.returncode == 0
        && !rows.is_empty()
        && zero_alloc_violations.is_empty()
        && leak_clean;

    Ok(JsonValue::object(vec![
        ("passed", JsonValue::Bool(passed)),
        ("returncode", JsonValue::from(proc.returncode)),
        ("leak_check", JsonValue::Bool(leak_check)),
        ("leak_clean", JsonValue::Bool(leak_clean)),
        (
            "zero_alloc_violations",
            JsonValue::Array(zero_alloc_violations),
        ),
        ("metrics", JsonValue::Array(rows)),
        ("stderr", JsonValue::from(proc.stderr.trim())),
    ]))
}

pub fn run_perf_stat(bin_path: &Path, requested: bool) -> JsonValue {
    if !requested {
        return JsonValue::object(vec![
            ("status", JsonValue::from("skipped")),
            (
                "reason",
                JsonValue::from("not requested (pass --perf on Linux)"),
            ),
        ]);
    }
    let sys_name = host_system_name();
    if sys_name != "Linux" {
        return JsonValue::object(vec![
            ("status", JsonValue::from("skipped")),
            (
                "reason",
                JsonValue::from(format!("perf stat requires Linux (host is {sys_name})")),
            ),
        ]);
    }
    let Some(perf_bin) = which("perf") else {
        return JsonValue::object(vec![
            ("status", JsonValue::from("skipped")),
            ("reason", JsonValue::from("tool not installed: perf")),
        ]);
    };

    let events_arg = PERF_EVENTS.join(",");
    let args = vec![
        "stat".to_string(),
        "-x,".to_string(),
        "-e".to_string(),
        events_arg,
        "--".to_string(),
        bin_path.to_string_lossy().into_owned(),
    ];
    let proc = match run_cmd(&perf_bin.to_string_lossy(), &args, None, &[]) {
        Ok(p) => p,
        Err(e) => {
            return JsonValue::object(vec![
                ("status", JsonValue::from("skipped")),
                ("reason", JsonValue::from(e)),
            ])
        }
    };
    if proc.returncode != 0 {
        return JsonValue::object(vec![
            ("status", JsonValue::from("skipped")),
            (
                "reason",
                JsonValue::from(format!(
                    "perf stat failed (returncode={}); check perf_event_paranoid",
                    proc.returncode
                )),
            ),
            ("stderr", JsonValue::from(proc.stderr.trim())),
        ]);
    }

    let mut counters: Vec<(String, JsonValue)> = Vec::new();
    let mut cycles_val: Option<f64> = None;
    let mut instr_val: Option<f64> = None;
    for line in proc.stderr.lines() {
        let parts: Vec<&str> = line.split(',').map(|p| p.trim()).collect();
        if parts.len() < 3 {
            continue;
        }
        let val_raw = parts[0];
        let event_name = parts[2];
        if event_name.is_empty() {
            continue;
        }
        let val = if val_raw == "<not supported>" || val_raw == "<not counted>" || val_raw.is_empty()
        {
            JsonValue::from(if val_raw.is_empty() {
                "unavailable"
            } else {
                val_raw
            })
        } else if val_raw.bytes().all(|b| b.is_ascii_digit()) {
            if let Ok(iv) = val_raw.parse::<i64>() {
                if event_name == "cycles" {
                    cycles_val = Some(iv as f64);
                } else if event_name == "instructions" {
                    instr_val = Some(iv as f64);
                }
                JsonValue::Int(iv)
            } else {
                JsonValue::from(val_raw)
            }
        } else if let Ok(fv) = val_raw.parse::<f64>() {
            if event_name == "cycles" {
                cycles_val = Some(fv);
            } else if event_name == "instructions" {
                instr_val = Some(fv);
            }
            JsonValue::Float(fv)
        } else {
            JsonValue::from(val_raw)
        };
        counters.push((event_name.to_string(), val));
    }

    let ipc = match (cycles_val, instr_val) {
        (Some(c), Some(i)) if c > 0.0 => JsonValue::Float(round_digits(i / c, 3)),
        _ => JsonValue::Null,
    };

    JsonValue::object(vec![
        ("status", JsonValue::from("ok")),
        (
            "events",
            JsonValue::Array(PERF_EVENTS.iter().map(|s| JsonValue::from(*s)).collect()),
        ),
        ("counters", JsonValue::Object(counters)),
        ("ipc", ipc),
    ])
}

fn parse_float_after(haystack: &str, prefix: &str) -> Option<f64> {
    let idx = haystack.find(prefix)?;
    let rest = haystack[idx + prefix.len()..].trim_start();
    let end = rest
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(rest.len());
    rest[..end].parse::<f64>().ok()
}

fn parse_h2load_rps(stdout: &str) -> Option<f64> {
    let idx = stdout.find("finished in ")?;
    let rest = &stdout[idx..];
    let comma = rest.find(',')?;
    let after = rest[comma + 1..].trim_start();
    let end = after
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(after.len());
    let num_str = &after[..end];
    if after[end..].trim_start().starts_with("req/s") {
        num_str.parse::<f64>().ok()
    } else {
        None
    }
}

pub fn run_external_benchmarks(cfg: &BenchConfig) -> JsonValue {
    if !cfg.external {
        return JsonValue::object(vec![
            ("status", JsonValue::from("skipped")),
            ("reason", JsonValue::from("not requested (pass --external)")),
            ("tools", JsonValue::Object(vec![])),
        ]);
    }
    let mut results: Vec<(String, JsonValue)> = Vec::new();

    // 1. wrk
    match (which("wrk"), &cfg.http1_url) {
        (None, _) => results.push((
            "wrk".to_string(),
            JsonValue::object(vec![
                ("status", JsonValue::from("skipped")),
                ("reason", JsonValue::from("tool not installed")),
            ]),
        )),
        (Some(_), None) => results.push((
            "wrk".to_string(),
            JsonValue::object(vec![
                ("status", JsonValue::from("skipped")),
                ("reason", JsonValue::from("no --http1-url target specified")),
            ]),
        )),
        (Some(wrk), Some(url)) => {
            let args = vec![
                format!("-t{}", cfg.threads),
                format!("-c{}", cfg.connections),
                format!("-d{}s", cfg.duration),
                "--latency".to_string(),
                url.clone(),
            ];
            let mut full = vec![wrk.to_string_lossy().into_owned()];
            full.extend(args.iter().cloned());
            let proc = run_cmd(&wrk.to_string_lossy(), &args, None, &[]);
            let entry = match proc {
                Ok(p) => JsonValue::object(vec![
                    ("status", JsonValue::from(if p.returncode == 0 { "ok" } else { "error" })),
                    ("command", JsonValue::Array(full.into_iter().map(JsonValue::from).collect())),
                    ("returncode", JsonValue::from(p.returncode)),
                    (
                        "requests_per_sec",
                        parse_float_after(&p.stdout, "Requests/sec:")
                            .map(JsonValue::Float)
                            .unwrap_or(JsonValue::Null),
                    ),
                    ("stdout", JsonValue::from(p.stdout.trim())),
                    ("stderr", JsonValue::from(p.stderr.trim())),
                ]),
                Err(e) => JsonValue::object(vec![
                    ("status", JsonValue::from("error")),
                    ("stderr", JsonValue::from(e)),
                ]),
            };
            results.push(("wrk".to_string(), entry));
        }
    }

    // 2. wrk2
    match (which("wrk2"), &cfg.http1_url) {
        (None, _) => results.push((
            "wrk2".to_string(),
            JsonValue::object(vec![
                ("status", JsonValue::from("skipped")),
                ("reason", JsonValue::from("tool not installed")),
            ]),
        )),
        (Some(_), None) => results.push((
            "wrk2".to_string(),
            JsonValue::object(vec![
                ("status", JsonValue::from("skipped")),
                ("reason", JsonValue::from("no --http1-url target specified")),
            ]),
        )),
        (Some(wrk2), Some(url)) => {
            let args = vec![
                format!("-t{}", cfg.threads),
                format!("-c{}", cfg.connections),
                format!("-d{}s", cfg.duration),
                format!("-R{}", cfg.wrk2_rate),
                "--latency".to_string(),
                url.clone(),
            ];
            let mut full = vec![wrk2.to_string_lossy().into_owned()];
            full.extend(args.iter().cloned());
            let proc = run_cmd(&wrk2.to_string_lossy(), &args, None, &[]);
            let entry = match proc {
                Ok(p) => JsonValue::object(vec![
                    ("status", JsonValue::from(if p.returncode == 0 { "ok" } else { "error" })),
                    ("command", JsonValue::Array(full.into_iter().map(JsonValue::from).collect())),
                    ("returncode", JsonValue::from(p.returncode)),
                    (
                        "requests_per_sec",
                        parse_float_after(&p.stdout, "Requests/sec:")
                            .map(JsonValue::Float)
                            .unwrap_or(JsonValue::Null),
                    ),
                    ("stdout", JsonValue::from(p.stdout.trim())),
                    ("stderr", JsonValue::from(p.stderr.trim())),
                ]),
                Err(e) => JsonValue::object(vec![
                    ("status", JsonValue::from("error")),
                    ("stderr", JsonValue::from(e)),
                ]),
            };
            results.push(("wrk2".to_string(), entry));
        }
    }

    // 3. h2load
    match (which("h2load"), &cfg.http2_url) {
        (None, _) => results.push((
            "h2load".to_string(),
            JsonValue::object(vec![
                ("status", JsonValue::from("skipped")),
                ("reason", JsonValue::from("tool not installed")),
            ]),
        )),
        (Some(_), None) => results.push((
            "h2load".to_string(),
            JsonValue::object(vec![
                ("status", JsonValue::from("skipped")),
                ("reason", JsonValue::from("no --http2-url target specified")),
            ]),
        )),
        (Some(h2load), Some(url)) => {
            let args = vec![
                format!("-t{}", cfg.threads),
                format!("-c{}", cfg.connections),
                "-m64".to_string(),
                format!("-D{}", cfg.duration),
                url.clone(),
            ];
            let mut full = vec![h2load.to_string_lossy().into_owned()];
            full.extend(args.iter().cloned());
            let proc = run_cmd(&h2load.to_string_lossy(), &args, None, &[]);
            let entry = match proc {
                Ok(p) => JsonValue::object(vec![
                    ("status", JsonValue::from(if p.returncode == 0 { "ok" } else { "error" })),
                    ("command", JsonValue::Array(full.into_iter().map(JsonValue::from).collect())),
                    ("returncode", JsonValue::from(p.returncode)),
                    (
                        "requests_per_sec",
                        parse_h2load_rps(&p.stdout)
                            .map(JsonValue::Float)
                            .unwrap_or(JsonValue::Null),
                    ),
                    ("stdout", JsonValue::from(p.stdout.trim())),
                    ("stderr", JsonValue::from(p.stderr.trim())),
                ]),
                Err(e) => JsonValue::object(vec![
                    ("status", JsonValue::from("error")),
                    ("stderr", JsonValue::from(e)),
                ]),
            };
            results.push(("h2load".to_string(), entry));
        }
    }

    // 4. redis-benchmark
    match (which("redis-benchmark"), &cfg.kv_host) {
        (None, _) => results.push((
            "redis-benchmark".to_string(),
            JsonValue::object(vec![
                ("status", JsonValue::from("skipped")),
                ("reason", JsonValue::from("tool not installed")),
            ]),
        )),
        (Some(_), None) => results.push((
            "redis-benchmark".to_string(),
            JsonValue::object(vec![
                ("status", JsonValue::from("skipped")),
                ("reason", JsonValue::from("no --kv-host target specified")),
            ]),
        )),
        (Some(rb), Some(host)) => {
            let args = vec![
                "-h".to_string(),
                host.clone(),
                "-p".to_string(),
                cfg.kv_port.to_string(),
                "-c".to_string(),
                cfg.connections.to_string(),
                "-n".to_string(),
                "200000".to_string(),
                "-P".to_string(),
                "16".to_string(),
                "-t".to_string(),
                "get,set".to_string(),
                "--csv".to_string(),
            ];
            let mut full = vec![rb.to_string_lossy().into_owned()];
            full.extend(args.iter().cloned());
            let proc = run_cmd(&rb.to_string_lossy(), &args, None, &[]);
            let entry = match proc {
                Ok(p) => JsonValue::object(vec![
                    ("status", JsonValue::from(if p.returncode == 0 { "ok" } else { "error" })),
                    ("command", JsonValue::Array(full.into_iter().map(JsonValue::from).collect())),
                    ("returncode", JsonValue::from(p.returncode)),
                    ("stdout", JsonValue::from(p.stdout.trim())),
                    ("stderr", JsonValue::from(p.stderr.trim())),
                ]),
                Err(e) => JsonValue::object(vec![
                    ("status", JsonValue::from("error")),
                    ("stderr", JsonValue::from(e)),
                ]),
            };
            results.push(("redis-benchmark".to_string(), entry));
        }
    }

    JsonValue::object(vec![
        ("status", JsonValue::from("completed")),
        ("tools", JsonValue::Object(results)),
    ])
}

pub fn print_suite_summary_table(report: &JsonValue) {
    let host = report.get("host");
    let cpu = host
        .and_then(|h| h.get("cpu"))
        .and_then(|v| v.as_str())
        .unwrap_or("unknown");
    let os = host
        .and_then(|h| h.get("os"))
        .and_then(|v| v.as_str())
        .unwrap_or("unknown");
    let opt = host
        .and_then(|h| h.get("opt_level"))
        .and_then(|v| v.as_i64())
        .unwrap_or(3);
    println!("Cinch Engine Wave 1-6 Microbenchmarks ({cpu}, {os}, opt=-O{opt})");
    println!("{}", "-".repeat(116));
    println!(
        "{:<28} {:>10} {:>13} {:>10} {:>31} {:>7} {:>7}",
        "Metric", "Ops", "Elapsed (ms)", "ns/op", "Throughput", "Allocs", "AtomRC"
    );
    println!("{}", "-".repeat(116));
    if let Some(metrics) = report
        .get("microbenchmarks")
        .and_then(|m| m.get("metrics"))
        .and_then(|v| v.as_array())
    {
        for m in metrics {
            let metric = m.get("metric").and_then(|v| v.as_str()).unwrap_or("");
            let ops = m.get("ops").and_then(|v| v.as_i64()).unwrap_or(0);
            let elapsed_ns = m.get("elapsed_ns").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let elapsed_ms = elapsed_ns / 1_000_000.0;
            let ns_per_op = m.get("ns_per_op").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let ops_per_sec = m.get("ops_per_sec").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let allocs = m.get("allocs").and_then(|v| v.as_i64()).unwrap_or(0);
            let atomic_rc = m.get("atomic_rc").and_then(|v| v.as_i64()).unwrap_or(0);
            let tput = if let Some(gb) = m.get("gb_per_sec").and_then(|v| v.as_f64()) {
                let ops_m = ops_per_sec / 1_000_000.0;
                format!("{gb:>6.2} GB/s ({ops_m:>6.2} M/s)")
            } else {
                format!("{:>7.2} M ops/s", ops_per_sec / 1_000_000.0)
            };
            println!(
                "{:<28} {:>10} {:>13.2} {:>10.2} {:>31} {:>7} {:>7}",
                metric,
                format_with_commas(ops),
                elapsed_ms,
                ns_per_op,
                tput,
                allocs,
                atomic_rc
            );
        }
    }
    println!("{}", "-".repeat(116));
    let mb = report.get("microbenchmarks");
    let zero_ok = mb
        .and_then(|x| x.get("zero_alloc_violations"))
        .and_then(|v| v.as_array())
        .map(|a| a.is_empty())
        .unwrap_or(false);
    let leak_ok = mb
        .and_then(|x| x.get("leak_clean"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let leak_enabled = mb
        .and_then(|x| x.get("leak_check"))
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    println!(
        "Zero-alloc gate: {} | Leak check: {} (enabled={})",
        if zero_ok { "PASS" } else { "FAIL" },
        if leak_ok { "PASS" } else { "FAIL" },
        if leak_enabled { "True" } else { "False" }
    );
    if let Some(perf) = report.get("perf_stat") {
        let status = perf.get("status").and_then(|v| v.as_str()).unwrap_or("");
        if status == "ok" {
            println!(
                "Linux perf stat: IPC={} counters={}",
                perf.get("ipc")
                    .map(|v| v.to_string_compact())
                    .unwrap_or_else(|| "null".to_string()),
                perf.get("counters")
                    .map(|v| v.to_string_compact())
                    .unwrap_or_else(|| "{}".to_string())
            );
        } else if let Some(reason) = perf.get("reason").and_then(|v| v.as_str()) {
            println!("Linux perf stat: skipped ({reason})");
        }
    }
    if let Some(ext) = report.get("external") {
        if ext.get("status").and_then(|v| v.as_str()) == Some("completed") {
            if let Some(tools) = ext.get("tools").and_then(|v| v.as_object()) {
                for (tool, info) in tools {
                    let st = info.get("status").and_then(|v| v.as_str()).unwrap_or("");
                    let detail = if let Some(r) = info.get("reason").and_then(|v| v.as_str()) {
                        r.to_string()
                    } else if let Some(rps) = info.get("requests_per_sec").and_then(|v| v.as_f64())
                    {
                        format!("{rps} req/s")
                    } else {
                        st.to_string()
                    };
                    println!("External [{tool}]: {st} ({detail})");
                }
            }
        }
    }
}

pub fn run_engine_suite(cfg: &BenchConfig) -> i32 {
    let compiler = match resolve_compiler(cfg.compiler.as_deref(), &cfg.repo_root) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("run_suite: {e}");
            return 2;
        }
    };

    let host = collect_host_info(&compiler, cfg.opt_level, &cfg.repo_root);
    let tmp = match TempDir::new("cinch_engine_bench_") {
        Ok(t) => t,
        Err(e) => {
            eprintln!("run_suite: {e}");
            return 2;
        }
    };
    let src_resolved = canonicalize_or_self(&cfg.source);
    let src_name = src_resolved
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "microbench.cinch".to_string());
    let staged_src = tmp.path().join(src_name);
    if let Err(e) = fs::copy(&src_resolved, &staged_src) {
        eprintln!("run_suite: failed to stage {}: {e}", src_resolved.display());
        return 2;
    }
    let bin_path = tmp.path().join("microbench");
    let build_res = build_microbench(
        &compiler,
        &staged_src,
        &bin_path,
        cfg.opt_level,
        &cfg.repo_root,
    );
    let build_ok = build_res
        .get("passed")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if !build_ok {
        let stderr = build_res
            .get("stderr")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let report = JsonValue::object(vec![
            ("schema_version", JsonValue::from(1)),
            ("host", host),
            ("build", build_res),
            (
                "microbenchmarks",
                JsonValue::object(vec![
                    ("passed", JsonValue::Bool(false)),
                    ("metrics", JsonValue::Array(vec![])),
                ]),
            ),
        ]);
        if let Some(ref out_path) = cfg.out {
            if let Some(parent) = out_path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::write(out_path, format!("{}\n", report.to_string_pretty()));
        }
        eprintln!(
            "run_suite: failed to build {}:\n{stderr}",
            cfg.source.display()
        );
        return 1;
    }

    let mb_res = match run_microbench(&bin_path, !cfg.no_leak_check) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("run_suite: {e}");
            return 1;
        }
    };
    let perf_res = run_perf_stat(&bin_path, cfg.perf);
    let ext_res = run_external_benchmarks(cfg);

    let mb_passed = mb_res
        .get("passed")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let report = JsonValue::object(vec![
        ("schema_version", JsonValue::from(1)),
        ("host", host),
        (
            "build",
            JsonValue::object(vec![
                ("passed", JsonValue::Bool(build_ok)),
                ("opt_level", JsonValue::from(cfg.opt_level as i64)),
            ]),
        ),
        ("microbenchmarks", mb_res),
        ("perf_stat", perf_res),
        ("external", ext_res),
    ]);

    if let Some(ref out_path) = cfg.out {
        if let Some(parent) = out_path.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = fs::create_dir_all(parent);
            }
        }
        if let Err(e) = fs::write(out_path, format!("{}\n", report.to_string_pretty())) {
            eprintln!("run_suite: failed writing {}: {e}", out_path.display());
            return 2;
        }
    }

    if cfg.json_mode {
        println!("{}", report.to_string_pretty());
    } else {
        print_suite_summary_table(&report);
        if let Some(ref out_path) = cfg.out {
            println!("Report written to {}", out_path.display());
        }
    }

    if mb_passed {
        0
    } else {
        1
    }
}

// =========================================================================
// Baseline Comparison (`cinch-compare-baseline`)
// =========================================================================

pub fn load_baseline_metrics(baseline: &JsonValue) -> Vec<(String, JsonValue)> {
    let mut merged: Vec<(String, JsonValue)> = Vec::new();
    for section in ["wave1_microbenchmarks", "wave2_6_microbenchmarks"] {
        if let Some(entries) = baseline.get(section).and_then(|v| v.as_object()) {
            for (k, v) in entries {
                if let Some(existing) = merged.iter_mut().find(|(ek, _)| ek == k) {
                    existing.1 = v.clone();
                } else {
                    merged.push((k.clone(), v.clone()));
                }
            }
        }
    }
    merged
}

pub fn compare_reports(
    current: &JsonValue,
    baseline: &JsonValue,
    default_threshold_pct: f64,
) -> JsonValue {
    let base_metrics = load_baseline_metrics(baseline);
    let cur_list = current
        .get("microbenchmarks")
        .and_then(|m| m.get("metrics"))
        .and_then(|v| v.as_array())
        .unwrap_or(&[]);

    let mut cur_by_name: BTreeMap<String, &JsonValue> = BTreeMap::new();
    let mut cur_order: Vec<String> = Vec::new();
    for m in cur_list {
        if let Some(name) = m.get("metric").and_then(|v| v.as_str()) {
            if !cur_by_name.contains_key(name) {
                cur_order.push(name.to_string());
            }
            cur_by_name.insert(name.to_string(), m);
        }
    }

    let mut all_names: Vec<String> = base_metrics.iter().map(|(k, _)| k.clone()).collect();
    for n in cur_order {
        if !all_names.contains(&n) {
            all_names.push(n);
        }
    }

    let mut comparisons: Vec<JsonValue> = Vec::new();
    let mut invariant_failures: Vec<JsonValue> = Vec::new();
    let mut throughput_regressions: Vec<JsonValue> = Vec::new();
    let mut missing_metrics: Vec<JsonValue> = Vec::new();

    for name in &all_names {
        let cur = cur_by_name.get(name).copied();
        let base = base_metrics
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v);

        let Some(cur) = cur else {
            missing_metrics.push(JsonValue::from(name.as_str()));
            comparisons.push(JsonValue::object(vec![
                ("metric", JsonValue::from(name.as_str())),
                ("status", JsonValue::from("MISSING")),
            ]));
            continue;
        };

        let allocs = cur.get("allocs").and_then(|v| v.as_i64()).unwrap_or(0);
        let atomic_rc = cur.get("atomic_rc").and_then(|v| v.as_i64()).unwrap_or(0);
        let inv_ok = allocs == 0 && atomic_rc == 0;
        if !inv_ok {
            invariant_failures.push(JsonValue::object(vec![
                ("metric", JsonValue::from(name.as_str())),
                ("allocs", JsonValue::from(allocs)),
                ("atomic_rc", JsonValue::from(atomic_rc)),
                (
                    "reason",
                    JsonValue::from("zero-allocation / zero-atomic-RC invariant violated"),
                ),
            ]));
        }

        let is_byte_metric = cur.contains_key("gb_per_sec")
            || base.map(|b| b.contains_key("gb_per_sec")).unwrap_or(false);
        let unit = if is_byte_metric { "GB/s" } else { "ops/s" };
        let val_key = if is_byte_metric {
            "gb_per_sec"
        } else {
            "ops_per_sec"
        };
        let cur_val = cur.get(val_key).and_then(|v| v.as_f64()).unwrap_or(0.0);

        let Some(base) = base else {
            comparisons.push(JsonValue::object(vec![
                ("metric", JsonValue::from(name.as_str())),
                ("unit", JsonValue::from(unit)),
                ("current", JsonValue::Float(cur_val)),
                ("baseline", JsonValue::Null),
                ("delta_pct", JsonValue::Null),
                ("allocs", JsonValue::from(allocs)),
                ("atomic_rc", JsonValue::from(atomic_rc)),
                (
                    "status",
                    JsonValue::from(if inv_ok { "NEW" } else { "FAIL_INVARIANT" }),
                ),
            ]));
            continue;
        };

        let base_val = base.get(val_key).and_then(|v| v.as_f64()).unwrap_or(0.0);
        let threshold = base
            .get("max_regression_pct")
            .and_then(|v| v.as_f64())
            .unwrap_or(default_threshold_pct);
        let delta_pct = if base_val > 0.0 {
            (cur_val - base_val) / base_val * 100.0
        } else {
            0.0
        };
        let regressed = delta_pct < -threshold;
        let delta_rounded = round_digits(delta_pct, 2);

        if regressed {
            throughput_regressions.push(JsonValue::object(vec![
                ("metric", JsonValue::from(name.as_str())),
                ("unit", JsonValue::from(unit)),
                ("baseline", JsonValue::Float(base_val)),
                ("current", JsonValue::Float(cur_val)),
                ("delta_pct", JsonValue::Float(delta_rounded)),
                ("threshold_pct", JsonValue::Float(threshold)),
            ]));
        }

        let status = if !inv_ok {
            "FAIL_INVARIANT"
        } else if regressed {
            "FAIL_REGRESSION"
        } else {
            "PASS"
        };

        comparisons.push(JsonValue::object(vec![
            ("metric", JsonValue::from(name.as_str())),
            ("unit", JsonValue::from(unit)),
            ("baseline", JsonValue::Float(base_val)),
            ("current", JsonValue::Float(cur_val)),
            ("delta_pct", JsonValue::Float(delta_rounded)),
            ("threshold_pct", JsonValue::Float(threshold)),
            ("allocs", JsonValue::from(allocs)),
            ("atomic_rc", JsonValue::from(atomic_rc)),
            ("status", JsonValue::from(status)),
        ]));
    }

    let passed = invariant_failures.is_empty()
        && throughput_regressions.is_empty()
        && missing_metrics.is_empty();

    JsonValue::object(vec![
        ("passed", JsonValue::Bool(passed)),
        ("threshold_pct", JsonValue::Float(default_threshold_pct)),
        ("comparisons", JsonValue::Array(comparisons)),
        ("invariant_failures", JsonValue::Array(invariant_failures)),
        (
            "throughput_regressions",
            JsonValue::Array(throughput_regressions),
        ),
        ("missing_metrics", JsonValue::Array(missing_metrics)),
    ])
}

pub fn update_baseline_from_report(
    baseline: &JsonValue,
    current: &JsonValue,
    threshold_pct: f64,
) -> JsonValue {
    let mut updated = baseline.clone();
    updated.set_field(
        "description",
        JsonValue::from(
            "Reference industry targets and live measured Wave 1-6 host baselines for the Cinch Engine.",
        ),
    );
    if let Some(host) = current.get("host") {
        updated.set_field("host", host.clone());
    }
    let prev_all = load_baseline_metrics(baseline);
    let mut wave1: Vec<(String, JsonValue)> = Vec::new();
    let mut wave2_6: Vec<(String, JsonValue)> = Vec::new();

    if let Some(metrics) = current
        .get("microbenchmarks")
        .and_then(|m| m.get("metrics"))
        .and_then(|v| v.as_array())
    {
        for m in metrics {
            let name = m.get("metric").and_then(|v| v.as_str()).unwrap_or("");
            let prev_thresh = prev_all
                .iter()
                .find(|(k, _)| k == name)
                .and_then(|(_, v)| v.get("max_regression_pct"))
                .and_then(|v| v.as_f64())
                .unwrap_or(threshold_pct);
            let mut fields = vec![
                (
                    "ops".to_string(),
                    m.get("ops").cloned().unwrap_or(JsonValue::Int(0)),
                ),
                (
                    "elapsed_ns".to_string(),
                    m.get("elapsed_ns").cloned().unwrap_or(JsonValue::Int(0)),
                ),
                (
                    "ns_per_op".to_string(),
                    m.get("ns_per_op").cloned().unwrap_or(JsonValue::Float(0.0)),
                ),
                (
                    "ops_per_sec".to_string(),
                    m.get("ops_per_sec")
                        .cloned()
                        .unwrap_or(JsonValue::Float(0.0)),
                ),
                (
                    "allocs".to_string(),
                    m.get("allocs").cloned().unwrap_or(JsonValue::Int(0)),
                ),
                (
                    "atomic_rc".to_string(),
                    m.get("atomic_rc").cloned().unwrap_or(JsonValue::Int(0)),
                ),
                (
                    "max_regression_pct".to_string(),
                    JsonValue::Float(prev_thresh),
                ),
            ];
            if let Some(b) = m.get("bytes") {
                fields.push(("bytes".to_string(), b.clone()));
            }
            if let Some(gb) = m.get("gb_per_sec") {
                fields.push(("gb_per_sec".to_string(), gb.clone()));
            }
            let entry = JsonValue::Object(fields);
            if WAVE1_METRICS.contains(&name) {
                wave1.push((name.to_string(), entry));
            } else {
                wave2_6.push((name.to_string(), entry));
            }
        }
    }
    updated.set_field("wave1_microbenchmarks", JsonValue::Object(wave1));
    updated.set_field("wave2_6_microbenchmarks", JsonValue::Object(wave2_6));
    updated
}

fn format_val(val: Option<f64>, unit: &str) -> String {
    let Some(v) = val else {
        return "n/a".to_string();
    };
    if unit == "GB/s" {
        format!("{v:.2} GB/s")
    } else {
        format!("{:.2} M/s", v / 1_000_000.0)
    }
}

pub fn print_comparison_table(res: &JsonValue) {
    println!("Cinch Engine Baseline Comparison");
    println!("{}", "-".repeat(100));
    println!(
        "{:<28} {:>14} {:>14} {:>10} {:>7} {:>7} {:>14}",
        "Metric", "Baseline", "Current", "Delta", "Allocs", "AtomRC", "Status"
    );
    println!("{}", "-".repeat(100));
    if let Some(rows) = res.get("comparisons").and_then(|v| v.as_array()) {
        for row in rows {
            let metric = row.get("metric").and_then(|v| v.as_str()).unwrap_or("");
            let status = row.get("status").and_then(|v| v.as_str()).unwrap_or("");
            if status == "MISSING" {
                println!(
                    "{:<28} {:>14} {:>14} {:>10} {:>7} {:>7} {:>14}",
                    metric, "-", "MISSING", "-", "-", "-", "FAIL_MISSING"
                );
                continue;
            }
            let unit = row.get("unit").and_then(|v| v.as_str()).unwrap_or("ops/s");
            let base = row.get("baseline").and_then(|v| v.as_f64());
            let cur = row.get("current").and_then(|v| v.as_f64());
            let delta_s = match row.get("delta_pct").and_then(|v| v.as_f64()) {
                Some(d) => format!("{d:+.2}%"),
                None => "n/a".to_string(),
            };
            let allocs = row.get("allocs").and_then(|v| v.as_i64()).unwrap_or(0);
            let atomic_rc = row.get("atomic_rc").and_then(|v| v.as_i64()).unwrap_or(0);
            println!(
                "{:<28} {:>14} {:>14} {:>10} {:>7} {:>7} {:>14}",
                metric,
                format_val(base, unit),
                format_val(cur, unit),
                delta_s,
                allocs,
                atomic_rc,
                status
            );
        }
    }
    println!("{}", "-".repeat(100));
    let passed = res.get("passed").and_then(|v| v.as_bool()).unwrap_or(false);
    let inv_fail = res
        .get("invariant_failures")
        .and_then(|v| v.as_array())
        .map(|a| a.len())
        .unwrap_or(0);
    let reg_fail = res
        .get("throughput_regressions")
        .and_then(|v| v.as_array())
        .map(|a| a.len())
        .unwrap_or(0);
    let missing = res
        .get("missing_metrics")
        .and_then(|v| v.as_array())
        .map(|a| a.len())
        .unwrap_or(0);
    println!(
        "Result: {} | invariant_failures={inv_fail} | throughput_regressions={reg_fail} | missing={missing}",
        if passed { "PASS" } else { "FAIL" }
    );
}
