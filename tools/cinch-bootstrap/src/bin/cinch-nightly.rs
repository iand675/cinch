//! Pure-std replacement for tooling/package-nightly.py and tooling/publish_nightly.py.
use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

use cinch_bootstrap::nightly::{self, RealGh};

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let Some(sub) = args.first().map(String::as_str) else {
        eprintln!(
            "usage: cinch-nightly package --ladder DIR --system SYS --revision REV [--out DIR]\n       \
             cinch-nightly publish [--repo OWNER/NAME] [--run-id ID] [--out DIR] [--publish]"
        );
        return ExitCode::from(2);
    };
    match sub {
        "package" => match run_package(&args[1..]) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("nightly packaging: {e}");
                ExitCode::from(1)
            }
        },
        "publish" => match run_publish(&args[1..]) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("nightly publication: {e}");
                ExitCode::from(1)
            }
        },
        "-h" | "--help" => {
            println!(
                "usage: cinch-nightly package --ladder DIR --system SYS --revision REV [--out DIR]\n       \
                 cinch-nightly publish [--repo OWNER/NAME] [--run-id ID] [--out DIR] [--publish]"
            );
            ExitCode::SUCCESS
        }
        other => {
            eprintln!("cinch-nightly: unknown subcommand {other:?} (expected 'package' or 'publish')");
            ExitCode::from(2)
        }
    }
}

fn run_package(args: &[String]) -> Result<(), String> {
    let mut ladder: Option<PathBuf> = None;
    let mut system: Option<String> = None;
    let mut revision: Option<String> = None;
    let mut out = PathBuf::from("dist");

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--ladder" => {
                i += 1;
                ladder = Some(PathBuf::from(args.get(i).ok_or("--ladder requires a path")?));
            }
            "--system" => {
                i += 1;
                system = Some(args.get(i).ok_or("--system requires a value")?.clone());
            }
            "--revision" => {
                i += 1;
                revision = Some(args.get(i).ok_or("--revision requires a value")?.clone());
            }
            "--out" => {
                i += 1;
                out = PathBuf::from(args.get(i).ok_or("--out requires a path")?);
            }
            s if s.starts_with("--ladder=") => ladder = Some(PathBuf::from(&s["--ladder=".len()..])),
            s if s.starts_with("--system=") => system = Some(s["--system=".len()..].to_string()),
            s if s.starts_with("--revision=") => {
                revision = Some(s["--revision=".len()..].to_string())
            }
            s if s.starts_with("--out=") => out = PathBuf::from(&s["--out=".len()..]),
            other => return Err(format!("unrecognized option: {other}")),
        }
        i += 1;
    }

    let ladder = ladder.ok_or("--ladder is required")?;
    let system = system.ok_or("--system is required")?;
    let revision = revision.ok_or("--revision is required")?;
    nightly::package_nightly(&ladder, &system, &revision, &out)
}

fn run_publish(args: &[String]) -> Result<(), String> {
    let mut repo = env::var("GH_REPO").ok().filter(|s| !s.is_empty());
    let mut run_id: Option<i64> = None;
    let mut out = PathBuf::from("build/nightly-publication");
    let mut do_publish = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--repo" => {
                i += 1;
                repo = Some(args.get(i).ok_or("--repo requires owner/name")?.clone());
            }
            "--run-id" => {
                i += 1;
                let raw = args.get(i).ok_or("--run-id requires a positive integer")?;
                run_id = Some(parse_positive_id(raw)?);
            }
            "--out" => {
                i += 1;
                out = PathBuf::from(args.get(i).ok_or("--out requires a path")?);
            }
            "--publish" => do_publish = true,
            s if s.starts_with("--repo=") => repo = Some(s["--repo=".len()..].to_string()),
            s if s.starts_with("--run-id=") => {
                run_id = Some(parse_positive_id(&s["--run-id=".len()..])?);
            }
            s if s.starts_with("--out=") => out = PathBuf::from(&s["--out=".len()..]),
            other => return Err(format!("unrecognized option: {other}")),
        }
        i += 1;
    }

    let repo = repo.ok_or("--repo (or GH_REPO) is required")?;
    if !nightly::validate_repo_slug(&repo) {
        return Err("repository must be owner/name".into());
    }
    let mut client = RealGh;
    let run = nightly::select_run(&mut client, &repo, run_id)?;
    let identity = nightly::prepare(&mut client, &repo, &run, &out)?;
    println!(
        "Verified build {}: {}",
        run.get_i64("id").unwrap_or(0),
        identity.get_str("tag").unwrap_or("")
    );
    if do_publish {
        nightly::publish(&mut client, &repo, &out, &identity)?;
    }
    Ok(())
}

fn parse_positive_id(raw: &str) -> Result<i64, String> {
    if raw.is_empty()
        || raw.starts_with('0')
        || !raw.bytes().all(|b| b.is_ascii_digit())
    {
        return Err("build run ID must be a positive integer".into());
    }
    raw.parse::<i64>()
        .ok()
        .filter(|&n| n > 0)
        .ok_or_else(|| "build run ID must be a positive integer".into())
}
