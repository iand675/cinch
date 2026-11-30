use cinch_gates_bench::tcb;
use cinch_gates_bench::util::find_repo_root;
use std::env;
use std::path::{Path, PathBuf};
use std::process;

fn print_help(default_allowlist: &Path) {
    println!(
        "Usage: cinch-tcb-allowlist [OPTIONS] <MANIFEST>...\n\n\
         Validate Cinch build manifest(s) against the TCB Assumed-prim allowlist.\n\n\
         Options:\n  \
         --manifest <PATH>   Path to build/<Entry>.manifest.json (repeatable)\n  \
         --allowlist <PATH>  Path to tcb_allowlist.json (default: {})\n  \
         --strict-jpl        Require every non-allowlisted prim receipt to be kernel-proof or kernel-cert\n  \
         --json              Emit JSON report\n  \
         -h, --help          Show this help message",
        default_allowlist.display()
    );
}

fn take_arg(args: &[String], idx: &mut usize, flag: &str) -> String {
    if let Some((_, val)) = args[*idx].split_once('=') {
        return val.to_string();
    }
    if *idx + 1 >= args.len() {
        eprintln!("cinch-tcb-allowlist: missing value for {flag}");
        process::exit(2);
    }
    *idx += 1;
    args[*idx].clone()
}

fn main() {
    let repo_root = find_repo_root();
    let default_allowlist = repo_root.join("tooling/verification/tcb_allowlist.json");

    let args: Vec<String> = env::args().skip(1).collect();
    let mut manifests: Vec<PathBuf> = Vec::new();
    let mut allowlist = default_allowlist.clone();
    let mut strict_jpl = false;
    let mut json_mode = false;

    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "-h" || a == "--help" {
            print_help(&default_allowlist);
            process::exit(0);
        } else if a == "--strict-jpl" {
            strict_jpl = true;
        } else if a == "--json" {
            json_mode = true;
        } else if a == "--allowlist" || a.starts_with("--allowlist=") {
            allowlist = PathBuf::from(take_arg(&args, &mut i, "--allowlist"));
        } else if a == "--manifest" || a.starts_with("--manifest=") {
            manifests.push(PathBuf::from(take_arg(&args, &mut i, "--manifest")));
        } else if a.starts_with('-') {
            eprintln!("cinch-tcb-allowlist: unknown option `{a}`");
            process::exit(2);
        } else {
            manifests.push(PathBuf::from(a));
        }
        i += 1;
    }

    if manifests.is_empty() {
        eprintln!("cinch-tcb-allowlist: at least one manifest path is required");
        process::exit(2);
    }

    let refs: Vec<&Path> = manifests.iter().map(|p| p.as_path()).collect();
    match tcb::audit_manifests(&refs, &allowlist, strict_jpl) {
        Ok((all_passed, payload)) => {
            if json_mode {
                println!("{}", payload.to_string_pretty());
            } else {
                tcb::print_human_reports(&payload);
            }
            process::exit(if all_passed { 0 } else { 1 });
        }
        Err((rc, msg)) => {
            eprintln!("{msg}");
            process::exit(rc);
        }
    }
}
