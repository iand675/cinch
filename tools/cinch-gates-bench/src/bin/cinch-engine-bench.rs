use cinch_gates_bench::engine_bench::{run_engine_suite, BenchConfig};
use cinch_gates_bench::util::find_repo_root;
use std::env;
use std::path::PathBuf;
use std::process;

fn print_help() {
    println!(
        "Usage: cinch-engine-bench [OPTIONS]\n\n\
         Run Cinch Engine Wave 1-7 benchmarks.\n\n\
         Options:\n  \
         --compiler <PATH>    Path to cinch compiler binary\n  \
         --source <PATH>      Path to microbench.cinch\n  \
         --opt-level <0-3>    Optimization level (default: 3)\n  \
         --out <PATH>         Write structured JSON report to this path\n  \
         --no-leak-check      Disable CINCH_RC_DEBUG=1 CINCH_LEAK_CHECK=1\n  \
         --perf               Capture Linux `perf stat` hardware counters\n  \
         --external           Run optional external load generators (wrk, wrk2, h2load, redis-benchmark)\n  \
         --http1-url <URL>    Target HTTP/1.1 URL for wrk/wrk2\n  \
         --http2-url <URL>    Target HTTP/2 URL for h2load\n  \
         --kv-host <HOST>     Target KV host for redis-benchmark\n  \
         --kv-port <PORT>     Target KV port for redis-benchmark (default: 6379)\n  \
         --threads <N>        External load-generator thread count (default: 4)\n  \
         --connections <N>    External load-generator connection count (default: 64)\n  \
         --duration <N>       External load-generator duration in seconds (default: 10)\n  \
         --wrk2-rate <N>      Target RPS for wrk2 (default: 50000)\n  \
         --json               Print JSON report to stdout instead of summary table\n  \
         -h, --help           Show this help message"
    );
}

fn take_arg(args: &[String], idx: &mut usize, flag: &str) -> String {
    if let Some((_, val)) = args[*idx].split_once('=') {
        return val.to_string();
    }
    if *idx + 1 >= args.len() {
        eprintln!("cinch-engine-bench: missing value for {flag}");
        process::exit(2);
    }
    *idx += 1;
    args[*idx].clone()
}

fn main() {
    let repo_root = find_repo_root();
    let args: Vec<String> = env::args().skip(1).collect();

    let mut compiler: Option<String> = None;
    let mut source = repo_root.join("benchmarks/engine/microbench.cinch");
    let mut opt_level: u8 = 3;
    let mut out: Option<PathBuf> = None;
    let mut no_leak_check = false;
    let mut perf = false;
    let mut external = false;
    let mut http1_url: Option<String> = None;
    let mut http2_url: Option<String> = None;
    let mut kv_host: Option<String> = None;
    let mut kv_port: u16 = 6379;
    let mut threads: usize = 4;
    let mut connections: usize = 64;
    let mut duration: usize = 10;
    let mut wrk2_rate: usize = 50000;
    let mut json_mode = false;

    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "-h" || a == "--help" {
            print_help();
            process::exit(0);
        } else if a == "--no-leak-check" {
            no_leak_check = true;
        } else if a == "--perf" {
            perf = true;
        } else if a == "--external" {
            external = true;
        } else if a == "--json" {
            json_mode = true;
        } else if a == "--compiler" || a.starts_with("--compiler=") {
            compiler = Some(take_arg(&args, &mut i, "--compiler"));
        } else if a == "--source" || a.starts_with("--source=") {
            source = PathBuf::from(take_arg(&args, &mut i, "--source"));
        } else if a == "--opt-level" || a.starts_with("--opt-level=") {
            let v = take_arg(&args, &mut i, "--opt-level");
            opt_level = match v.parse::<u8>() {
                Ok(n) if n <= 3 => n,
                _ => {
                    eprintln!("cinch-engine-bench: --opt-level must be 0, 1, 2, or 3");
                    process::exit(2);
                }
            };
        } else if a == "--out" || a.starts_with("--out=") {
            out = Some(PathBuf::from(take_arg(&args, &mut i, "--out")));
        } else if a == "--http1-url" || a.starts_with("--http1-url=") {
            http1_url = Some(take_arg(&args, &mut i, "--http1-url"));
        } else if a == "--http2-url" || a.starts_with("--http2-url=") {
            http2_url = Some(take_arg(&args, &mut i, "--http2-url"));
        } else if a == "--kv-host" || a.starts_with("--kv-host=") {
            kv_host = Some(take_arg(&args, &mut i, "--kv-host"));
        } else if a == "--kv-port" || a.starts_with("--kv-port=") {
            let v = take_arg(&args, &mut i, "--kv-port");
            kv_port = v.parse().unwrap_or_else(|_| {
                eprintln!("cinch-engine-bench: invalid --kv-port `{v}`");
                process::exit(2);
            });
        } else if a == "--threads" || a.starts_with("--threads=") {
            let v = take_arg(&args, &mut i, "--threads");
            threads = v.parse().unwrap_or_else(|_| {
                eprintln!("cinch-engine-bench: invalid --threads `{v}`");
                process::exit(2);
            });
        } else if a == "--connections" || a.starts_with("--connections=") {
            let v = take_arg(&args, &mut i, "--connections");
            connections = v.parse().unwrap_or_else(|_| {
                eprintln!("cinch-engine-bench: invalid --connections `{v}`");
                process::exit(2);
            });
        } else if a == "--duration" || a.starts_with("--duration=") {
            let v = take_arg(&args, &mut i, "--duration");
            duration = v.parse().unwrap_or_else(|_| {
                eprintln!("cinch-engine-bench: invalid --duration `{v}`");
                process::exit(2);
            });
        } else if a == "--wrk2-rate" || a.starts_with("--wrk2-rate=") {
            let v = take_arg(&args, &mut i, "--wrk2-rate");
            wrk2_rate = v.parse().unwrap_or_else(|_| {
                eprintln!("cinch-engine-bench: invalid --wrk2-rate `{v}`");
                process::exit(2);
            });
        } else {
            eprintln!("cinch-engine-bench: unknown argument `{a}`");
            process::exit(2);
        }
        i += 1;
    }

    let cfg = BenchConfig {
        repo_root,
        compiler,
        source,
        opt_level,
        out,
        no_leak_check,
        perf,
        external,
        http1_url,
        http2_url,
        kv_host,
        kv_port,
        threads,
        connections,
        duration,
        wrk2_rate,
        json_mode,
    };

    process::exit(run_engine_suite(&cfg));
}
