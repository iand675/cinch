use cinch_gates_bench::http_conformance::{run_conformance, ConformanceConfig};
use cinch_gates_bench::util::find_repo_root;
use std::env;
use std::path::PathBuf;
use std::process;

fn print_help() {
    println!(
        "Usage: cinch-http-conformance [OPTIONS]\n\n\
         Run Wave 7 protocol conformance, security corpus, chaos, and interop suites.\n\n\
         Options:\n  \
         --repo-root <PATH>   Repository root (default: auto-detected)\n  \
         --suite <TARGET>     Run only specified suite target(s) (repeatable)\n  \
         --release            Run cargo test with --release\n  \
         --timeout <SECS>     Per-suite timeout in seconds (default: 600)\n  \
         --cinch <PATH>       Optional explicit path to cinch binary (alias: --compiler)\n  \
         --skip-curl-probe    Skip compiling/running the live external curl probe\n  \
         --only-curl-probe    Run only external tool detection and the live curl interop probe\n  \
         --json               Emit pure JSON summary to stdout\n  \
         --json-out <PATH>    Write JSON summary to file (alias: --out)\n  \
         -h, --help           Show this help message"
    );
}

fn take_arg(args: &[String], idx: &mut usize, flag: &str) -> String {
    if let Some((_, val)) = args[*idx].split_once('=') {
        return val.to_string();
    }
    if *idx + 1 >= args.len() {
        eprintln!("cinch-http-conformance: missing value for {flag}");
        process::exit(2);
    }
    *idx += 1;
    args[*idx].clone()
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut repo_root = find_repo_root();
    let mut suites: Vec<String> = Vec::new();
    let mut release = false;
    let mut timeout_secs: u64 = 600;
    let mut cinch: Option<String> = None;
    let mut skip_curl_probe = false;
    let mut only_curl_probe = false;
    let mut json_mode = false;
    let mut json_out: Option<PathBuf> = None;

    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "-h" || a == "--help" {
            print_help();
            process::exit(0);
        } else if a == "--release" {
            release = true;
        } else if a == "--skip-curl-probe" {
            skip_curl_probe = true;
        } else if a == "--only-curl-probe" {
            only_curl_probe = true;
        } else if a == "--json" {
            json_mode = true;
        } else if a == "--repo-root" || a.starts_with("--repo-root=") {
            repo_root = PathBuf::from(take_arg(&args, &mut i, "--repo-root"));
        } else if a == "--suite" || a.starts_with("--suite=") {
            suites.push(take_arg(&args, &mut i, "--suite"));
        } else if a == "--timeout" || a.starts_with("--timeout=") {
            let v = take_arg(&args, &mut i, "--timeout");
            timeout_secs = v.parse::<u64>().unwrap_or_else(|_| {
                eprintln!("cinch-http-conformance: invalid --timeout `{v}`");
                process::exit(2);
            });
        } else if a == "--cinch"
            || a.starts_with("--cinch=")
            || a == "--compiler"
            || a.starts_with("--compiler=")
        {
            cinch = Some(take_arg(&args, &mut i, "--cinch"));
        } else if a == "--json-out"
            || a.starts_with("--json-out=")
            || a == "--out"
            || a.starts_with("--out=")
        {
            json_out = Some(PathBuf::from(take_arg(&args, &mut i, "--json-out")));
        } else {
            eprintln!("cinch-http-conformance: unknown argument `{a}`");
            process::exit(2);
        }
        i += 1;
    }

    let cfg = ConformanceConfig {
        repo_root,
        suites,
        release,
        timeout_secs,
        cinch,
        skip_curl_probe,
        only_curl_probe,
        json_mode,
        json_out,
    };

    process::exit(run_conformance(&cfg));
}
