use cinch_gates_bench::json::JsonValue;
use cinch_gates_bench::kernel_abi;
use cinch_gates_bench::util::which;
use std::collections::BTreeMap;
use std::env;
use std::path::PathBuf;
use std::process;

fn print_help() {
    println!(
        "Usage: cinch-kernel-abi [OPTIONS] <CINCHIF>...\n\n\
         Compare `.cinchif` `abi.layouts` for `#[repr(C)]` kernel structs against `clang`.\n\n\
         Options:\n  \
         --cinchif <PATH>      Path to `.cinchif` interface file (repeatable)\n  \
         --clang <PATH>        Path to clang binary\n  \
         --target <TRIPLE>     Optional clang --target triple for cross-header verification\n  \
         --sysroot <DIR>       Optional clang --sysroot directory\n  \
         -I, --include <DIR>   Extra include directory for clang (repeatable)\n  \
         --spec <PATH>         Optional JSON file mapping Cinch type names to C struct specs\n  \
         --require-all-repr-c  Fail if any #[repr(C)] struct lacks a C spec\n  \
         --json                Emit JSON output\n  \
         -h, --help            Show this help message"
    );
}

fn take_arg(args: &[String], idx: &mut usize, flag: &str) -> String {
    if let Some((_, val)) = args[*idx].split_once('=') {
        return val.to_string();
    }
    if *idx + 1 >= args.len() {
        eprintln!("cinch-kernel-abi: missing value for {flag}");
        process::exit(2);
    }
    *idx += 1;
    args[*idx].clone()
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut cinchifs: Vec<PathBuf> = Vec::new();
    let mut clang_bin = which("clang")
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| "clang".to_string());
    let mut target: Option<String> = None;
    let mut sysroot: Option<String> = None;
    let mut include_dirs: Vec<String> = Vec::new();
    let mut spec_path: Option<PathBuf> = None;
    let mut require_all_repr_c = false;
    let mut json_mode = false;

    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "-h" || a == "--help" {
            print_help();
            process::exit(0);
        } else if a == "--require-all-repr-c" {
            require_all_repr_c = true;
        } else if a == "--json" {
            json_mode = true;
        } else if a == "--cinchif" || a.starts_with("--cinchif=") {
            cinchifs.push(PathBuf::from(take_arg(&args, &mut i, "--cinchif")));
        } else if a == "--clang" || a.starts_with("--clang=") {
            clang_bin = take_arg(&args, &mut i, "--clang");
        } else if a == "--target" || a.starts_with("--target=") {
            target = Some(take_arg(&args, &mut i, "--target"));
        } else if a == "--sysroot" || a.starts_with("--sysroot=") {
            sysroot = Some(take_arg(&args, &mut i, "--sysroot"));
        } else if a == "-I" || a == "--include" || a.starts_with("--include=") {
            include_dirs.push(take_arg(&args, &mut i, "--include"));
        } else if let Some(rest) = a.strip_prefix("-I") {
            include_dirs.push(rest.to_string());
        } else if a == "--spec" || a.starts_with("--spec=") {
            spec_path = Some(PathBuf::from(take_arg(&args, &mut i, "--spec")));
        } else if a.starts_with('-') {
            eprintln!("cinch-kernel-abi: unknown option `{a}`");
            process::exit(2);
        } else {
            cinchifs.push(PathBuf::from(a));
        }
        i += 1;
    }

    if cinchifs.is_empty() {
        eprintln!("cinch-kernel-abi: at least one .cinchif path is required");
        process::exit(2);
    }

    let custom_specs = match spec_path {
        Some(ref sp) => match kernel_abi::load_custom_specs(sp) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("verify_kernel_abi: error loading spec {}: {e}", sp.display());
                process::exit(2);
            }
        },
        None => BTreeMap::new(),
    };

    let mut reports: Vec<JsonValue> = Vec::with_capacity(cinchifs.len());
    let mut all_passed = true;
    for cp in &cinchifs {
        match kernel_abi::verify_cinchif(
            cp,
            &clang_bin,
            &custom_specs,
            target.as_deref(),
            sysroot.as_deref(),
            &include_dirs,
            require_all_repr_c,
        ) {
            Ok(rep) => {
                if !rep.get("passed").and_then(|v| v.as_bool()).unwrap_or(false) {
                    all_passed = false;
                }
                reports.push(rep);
            }
            Err(e) => {
                eprintln!("verify_kernel_abi: error checking {}: {e}", cp.display());
                process::exit(2);
            }
        }
    }

    let payload = JsonValue::object(vec![
        ("passed", JsonValue::Bool(all_passed)),
        ("reports", JsonValue::Array(reports)),
    ]);

    if json_mode {
        println!("{}", payload.to_string_pretty());
    } else {
        kernel_abi::print_human_reports(&payload);
    }

    process::exit(if all_passed { 0 } else { 1 });
}
