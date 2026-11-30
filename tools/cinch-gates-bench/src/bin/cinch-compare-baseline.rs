use cinch_gates_bench::engine_bench::{
    compare_reports, print_comparison_table, update_baseline_from_report,
};
use cinch_gates_bench::json;
use cinch_gates_bench::util::find_repo_root;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process;

fn print_help(default_baseline: &Path) {
    println!(
        "Usage: cinch-compare-baseline [OPTIONS] [<REPORT>]\n\n\
         Compare engine microbench report against baselines.json.\n\n\
         Options:\n  \
         --current <PATH>        Path to JSON report emitted by cinch-engine-bench\n  \
         --baseline <PATH>       Path to baselines.json (default: {})\n  \
         --threshold <PCT>       Default max allowed regression %% (alias: --max-regression, default: 20.0)\n  \
         --update-baseline       Write measured Wave 1-6 numbers from report into baselines.json\n  \
         --json                  Emit JSON output\n  \
         -h, --help              Show this help message",
        default_baseline.display()
    );
}

fn take_arg(args: &[String], idx: &mut usize, flag: &str) -> String {
    if let Some((_, val)) = args[*idx].split_once('=') {
        return val.to_string();
    }
    if *idx + 1 >= args.len() {
        eprintln!("cinch-compare-baseline: missing value for {flag}");
        process::exit(2);
    }
    *idx += 1;
    args[*idx].clone()
}

fn main() {
    let repo_root = find_repo_root();
    let default_baseline = repo_root.join("benchmarks/engine/baselines.json");

    let args: Vec<String> = env::args().skip(1).collect();
    let mut report_path: Option<PathBuf> = None;
    let mut baseline_path = default_baseline.clone();
    let mut threshold: f64 = 20.0;
    let mut update_baseline = false;
    let mut json_mode = false;

    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "-h" || a == "--help" {
            print_help(&default_baseline);
            process::exit(0);
        } else if a == "--update-baseline" {
            update_baseline = true;
        } else if a == "--json" {
            json_mode = true;
        } else if a == "--current" || a.starts_with("--current=") {
            report_path = Some(PathBuf::from(take_arg(&args, &mut i, "--current")));
        } else if a == "--baseline" || a.starts_with("--baseline=") {
            baseline_path = PathBuf::from(take_arg(&args, &mut i, "--baseline"));
        } else if a == "--threshold"
            || a.starts_with("--threshold=")
            || a == "--max-regression"
            || a.starts_with("--max-regression=")
        {
            let v = take_arg(&args, &mut i, "--threshold");
            threshold = v.parse::<f64>().unwrap_or_else(|_| {
                eprintln!("cinch-compare-baseline: invalid threshold `{v}`");
                process::exit(2);
            });
        } else if a.starts_with('-') {
            eprintln!("cinch-compare-baseline: unknown option `{a}`");
            process::exit(2);
        } else if report_path.is_none() {
            report_path = Some(PathBuf::from(a));
        } else {
            eprintln!("cinch-compare-baseline: unexpected positional argument `{a}`");
            process::exit(2);
        }
        i += 1;
    }

    let Some(report_path) = report_path else {
        eprintln!("cinch-compare-baseline: report path is required (positional or --current)");
        process::exit(2);
    };

    let current_raw = fs::read_to_string(&report_path).unwrap_or_else(|e| {
        eprintln!(
            "compare_baseline: failed reading {}: {e}",
            report_path.display()
        );
        process::exit(2);
    });
    let current = json::parse(&current_raw).unwrap_or_else(|e| {
        eprintln!(
            "compare_baseline: failed parsing {}: {e}",
            report_path.display()
        );
        process::exit(2);
    });

    let baseline_raw = fs::read_to_string(&baseline_path).unwrap_or_else(|e| {
        eprintln!(
            "compare_baseline: failed reading {}: {e}",
            baseline_path.display()
        );
        process::exit(2);
    });
    let mut baseline = json::parse(&baseline_raw).unwrap_or_else(|e| {
        eprintln!(
            "compare_baseline: failed parsing {}: {e}",
            baseline_path.display()
        );
        process::exit(2);
    });

    if update_baseline {
        let mb_ok = current
            .get("microbenchmarks")
            .and_then(|m| m.get("passed"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if !mb_ok {
            eprintln!("compare_baseline: refusing --update-baseline because microbench report failed");
            process::exit(1);
        }
        let updated = update_baseline_from_report(&baseline, &current, threshold);
        if let Err(e) = fs::write(&baseline_path, format!("{}\n", updated.to_string_pretty())) {
            eprintln!(
                "compare_baseline: failed writing {}: {e}",
                baseline_path.display()
            );
            process::exit(2);
        }
        println!("Updated Wave 1-6 baselines in {}", baseline_path.display());
        baseline = updated;
    }

    let result = compare_reports(&current, &baseline, threshold);
    if json_mode {
        println!("{}", result.to_string_pretty());
    } else {
        print_comparison_table(&result);
    }
    let passed = result
        .get("passed")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    process::exit(if passed { 0 } else { 1 });
}
