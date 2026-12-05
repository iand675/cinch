//! Pure-std replacement for tooling/run_stage_targets.py and tooling/verify_stage3.py.
use std::env;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use cinch_bootstrap::bootstrap::BootstrapContext;
use cinch_bootstrap::stage_targets::{self, RunTargetsArgs};
use cinch_bootstrap::sys;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("__frontend") {
        return run_frontend(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("verify")
        || args.iter().any(|a| a == "--evidence" || a.starts_with("--evidence="))
    {
        let slice = if args.first().map(String::as_str) == Some("verify") {
            &args[1..]
        } else {
            &args[..]
        };
        return match run_verify(slice) {
            Ok(code) => ExitCode::from((code & 0xff) as u8),
            Err(e) => {
                eprintln!("Stage3 verification: {e}");
                ExitCode::from(2)
            }
        };
    }
    match run_targets_cli(&args) {
        Ok(code) => ExitCode::from((code & 0xff) as u8),
        Err(e) => {
            eprintln!("cinch-stage-targets: {e}");
            ExitCode::from(2)
        }
    }
}

fn run_frontend(args: &[String]) -> ExitCode {
    let mut compiler = String::new();
    let mut objects = String::new();
    let mut runtime = String::new();
    let mut ir_only = false;
    let mut wrapper_dir = PathBuf::from(".");
    let mut stage_receipt: Option<PathBuf> = None;
    let mut library_artifact: Option<PathBuf> = None;
    let mut passthrough = Vec::new();

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--" => {
                passthrough.extend_from_slice(&args[i + 1..]);
                break;
            }
            "--compiler" => {
                i += 1;
                compiler = args.get(i).cloned().unwrap_or_default();
            }
            "--objects" => {
                i += 1;
                objects = args.get(i).cloned().unwrap_or_default();
            }
            "--runtime" => {
                i += 1;
                runtime = args.get(i).cloned().unwrap_or_default();
            }
            "--ir-only" => {
                i += 1;
                ir_only = args.get(i).map(String::as_str) == Some("true");
            }
            "--wrapper-dir" => {
                i += 1;
                wrapper_dir = PathBuf::from(args.get(i).cloned().unwrap_or_else(|| ".".into()));
            }
            "--library-artifact" => {
                i += 1;
                library_artifact = args.get(i).map(PathBuf::from);
            }
            "--stage-receipt" => {
                i += 1;
                stage_receipt = args.get(i).map(PathBuf::from);
            }
            _ => {}
        }
        i += 1;
    }

    if passthrough.first().map(String::as_str) == Some("--test-target-inputs")
        && passthrough.len() >= 2
        && (passthrough.len() == 2
            || (passthrough.len() == 3 && passthrough[2] == "--no-reclaim"))
    {
        let mut ctx = BootstrapContext::from_env();
        ctx.library_artifact = library_artifact.as_deref().map(sys::resolve_path);
        let reclaim = passthrough.len() == 2;
        return match stage_targets::test_target_inputs(
            &ctx,
            &wrapper_dir,
            Path::new(&objects),
            &passthrough[1],
            reclaim,
            stage_receipt.as_deref(),
        ) {
            Ok(code) => ExitCode::from((code & 0xff) as u8),
            Err(e) => {
                eprintln!("test_target_inputs: {e}");
                ExitCode::from(1)
            }
        };
    }

    match stage_targets::compile_client(&compiler, &objects, &runtime, &passthrough, ir_only) {
        Ok(code) => ExitCode::from((code & 0xff) as u8),
        Err(e) => {
            eprintln!("compile_client: {e}");
            ExitCode::from(1)
        }
    }
}

fn run_verify(args: &[String]) -> Result<i32, String> {
    let mut jobs: usize = sys::cpu_count().min(4).max(1);
    let mut evidence: Option<PathBuf> = None;
    let mut cargo_target: Option<PathBuf> = None;
    let mut library_artifact: Option<PathBuf> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-j" | "--jobs" => {
                i += 1;
                jobs = args
                    .get(i)
                    .ok_or("--jobs requires a value")?
                    .parse()
                    .map_err(|_| "--jobs must be an integer")?;
            }
            "--evidence" => {
                i += 1;
                evidence = Some(PathBuf::from(
                    args.get(i).ok_or("--evidence requires a path")?,
                ));
            }
            "--cargo-target" => {
                i += 1;
                cargo_target = Some(PathBuf::from(
                    args.get(i).ok_or("--cargo-target requires a path")?,
                ));
            }
            "--library-artifact" => {
                i += 1;
                library_artifact = Some(PathBuf::from(
                    args.get(i).ok_or("--library-artifact requires a path")?,
                ));
            }
            s if s.starts_with("--evidence=") => {
                evidence = Some(PathBuf::from(&s["--evidence=".len()..]));
            }
            s if s.starts_with("--cargo-target=") => {
                cargo_target = Some(PathBuf::from(&s["--cargo-target=".len()..]));
            }
            s if s.starts_with("--library-artifact=") => {
                library_artifact = Some(PathBuf::from(&s["--library-artifact=".len()..]));
            }
            s if s.starts_with("--jobs=") => {
                jobs = s["--jobs=".len()..]
                    .parse()
                    .map_err(|_| "--jobs must be an integer")?;
            }
            other => return Err(format!("unrecognized option: {other}")),
        }
        i += 1;
    }

    let evidence = evidence.ok_or("--evidence is required")?;
    let cargo_target = cargo_target.ok_or("--cargo-target is required")?;
    let mut ctx = BootstrapContext::from_env();
    ctx.library_artifact = library_artifact.as_deref().map(sys::resolve_path);
    stage_targets::verify_stage3(
        &ctx,
        &sys::resolve_path(&evidence),
        &sys::resolve_path(&cargo_target),
        jobs,
    )
}

fn run_targets_cli(args: &[String]) -> Result<i32, String> {
    let mut stage: u32 = 3;
    let mut out: Option<PathBuf> = None;
    let mut jobs: usize = 4;
    let mut cargo_target: Option<PathBuf> = None;
    let mut tree: PathBuf = sys::find_repo_root();
    let mut compiler: Option<PathBuf> = None;
    let mut all = false;
    let mut all_integration = false;
    let mut allow_dirty = false;
    let mut library_artifact: Option<PathBuf> = None;
    let mut targets = Vec::new();
    let mut test_filter = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                println!(
                    "usage: cinch-stage-targets --stage N --out DIR [--jobs 4] [--filter TEST] [--library-artifact PATH] [--all | --all-integration | target...]\n       \
                     cinch-stage-targets verify --evidence DIR --cargo-target DIR [-j N]"
                );
                return Ok(0);
            }
            "--stage" => {
                i += 1;
                stage = args
                    .get(i)
                    .ok_or("--stage requires a value")?
                    .parse()
                    .map_err(|_| "--stage must be an integer")?;
            }
            "--out" => {
                i += 1;
                out = Some(PathBuf::from(args.get(i).ok_or("--out requires a dir")?));
            }
            "-j" | "--jobs" => {
                i += 1;
                jobs = args
                    .get(i)
                    .ok_or("--jobs requires a value")?
                    .parse()
                    .map_err(|_| "--jobs must be an integer")?;
            }
            "--cargo-target" => {
                i += 1;
                cargo_target = Some(PathBuf::from(
                    args.get(i).ok_or("--cargo-target requires a path")?,
                ));
            }
            "--tree" => {
                i += 1;
                tree = PathBuf::from(args.get(i).ok_or("--tree requires a path")?);
            }
            "--compiler" => {
                i += 1;
                compiler = Some(PathBuf::from(
                    args.get(i).ok_or("--compiler requires a path")?,
                ));
            }
            "--filter" => {
                i += 1;
                let filter = args.get(i).ok_or("--filter requires a test name")?;
                if filter.is_empty() {
                    return Err("--filter must not be empty".into());
                }
                test_filter = Some(filter.clone());
            }
            "--all" => all = true,
            "--all-integration" => all_integration = true,
            "--allow-dirty" => allow_dirty = true,
            "--library-artifact" => {
                i += 1;
                library_artifact = Some(PathBuf::from(
                    args.get(i).ok_or("--library-artifact requires a path")?,
                ));
            }
            s if s.starts_with("--stage=") => {
                stage = s["--stage=".len()..]
                    .parse()
                    .map_err(|_| "--stage must be an integer")?;
            }
            s if s.starts_with("--out=") => {
                out = Some(PathBuf::from(&s["--out=".len()..]));
            }
            s if s.starts_with("--jobs=") => {
                jobs = s["--jobs=".len()..]
                    .parse()
                    .map_err(|_| "--jobs must be an integer")?;
            }
            s if s.starts_with("--cargo-target=") => {
                cargo_target = Some(PathBuf::from(&s["--cargo-target=".len()..]));
            }
            s if s.starts_with("--tree=") => {
                tree = PathBuf::from(&s["--tree=".len()..]);
            }
            s if s.starts_with("--compiler=") => {
                compiler = Some(PathBuf::from(&s["--compiler=".len()..]));
            }
            s if s.starts_with("--library-artifact=") => {
                library_artifact = Some(PathBuf::from(&s["--library-artifact=".len()..]));
            }
            s if s.starts_with('-') => return Err(format!("unrecognized option: {s}")),
            target => targets.push(target.to_string()),
        }
        i += 1;
    }

    if all && all_integration {
        return Err("--all and --all-integration are mutually exclusive".into());
    }
    let out = out.ok_or("--out is required")?;
    let mut ctx = BootstrapContext::from_env();
    ctx.library_artifact = library_artifact.as_deref().map(sys::resolve_path);
    stage_targets::run_targets(
        &ctx,
        RunTargetsArgs {
            stage,
            out,
            jobs,
            cargo_target,
            tree,
            compiler,
            all,
            all_integration,
            allow_dirty,
            targets,
            test_filter,
        },
    )
}
