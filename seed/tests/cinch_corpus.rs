//! Runs every standalone Cinch case under `tests/cinch/<suite>/<case>.cinch`
//! that declares an expectation, through the selected frontend.
//!
//! The seed runs them by default. With `CINCH_TEST_COMPILER` and
//! `CINCH_TEST_INTERFACES` set, the same cases run against a bootstrapped
//! compiler, with no fallback to the Rust frontend:
//!
//! ```text
//! CINCH_TEST_COMPILER=build/bootstrap/stage3/cinch \
//! CINCH_TEST_INTERFACES=build/bootstrap/stage3/base.cpk \
//!   cargo test --test cinch_corpus
//! ```
//!
//! A case declares its expectation on one line, as a Cinch comment:
//!
//! - `-- expect: check` must check;
//! - `-- expect: refuse "needle" "needle"` must fail to check, with every
//!   quoted fragment in its diagnostics;
//! - `-- expect: run 3` must build and run to exit code 3.
//!
//! Files without the directive are fragments that Rust tests load as modules.
//!
//! Each case runs in a child process of this test binary. A compiler abort
//! (a panic inside a destructor aborts the process) then ends only that case,
//! and the run reports every case's outcome.

mod common;

use common::source_frontend::{check_sources, run_source};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

/// Names the one case a child process runs.
const CASE_ENV: &str = "CINCH_CORPUS_CASE";

#[derive(Debug, PartialEq)]
enum Expect {
    Check,
    Refuse(Vec<String>),
    Run(i32),
}

fn parse_expect(text: &str) -> Result<Option<Expect>, String> {
    let directives: Vec<&str> = text
        .lines()
        .filter_map(|line| line.trim_start().strip_prefix("-- expect:"))
        .collect();
    let line = match directives.as_slice() {
        [] => return Ok(None),
        [one] => one.trim(),
        _ => return Err("more than one `-- expect:` directive".into()),
    };
    if line == "check" {
        return Ok(Some(Expect::Check));
    }
    if let Some(rest) = line.strip_prefix("run ") {
        let code = rest.trim().parse().map_err(|e| format!("run exit code {rest:?}: {e}"))?;
        return Ok(Some(Expect::Run(code)));
    }
    if let Some(rest) = line.strip_prefix("refuse") {
        let needles: Vec<String> = rest
            .split('"')
            .enumerate()
            .filter(|(i, _)| i % 2 == 1)
            .map(|(_, needle)| needle.to_owned())
            .collect();
        if needles.is_empty() {
            return Err("refuse needs at least one quoted fragment".into());
        }
        return Ok(Some(Expect::Refuse(needles)));
    }
    Err(format!("unknown expectation {line:?}"))
}

/// Every `tests/cinch/<suite>/<case>.cinch`, sorted.
fn cases(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for suite in std::fs::read_dir(root).expect("tests/cinch").flatten() {
        if !suite.path().is_dir() {
            continue;
        }
        for case in std::fs::read_dir(suite.path()).expect("suite directory").flatten() {
            let path = case.path();
            if path.extension().is_some_and(|ext| ext == "cinch") {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

fn judge(expect: &Expect, text: &str) -> Result<(), String> {
    match expect {
        Expect::Check => check_sources(text, "Main.cinch")
            .map_err(|e| format!("expected to check: {e}")),
        Expect::Refuse(needles) => match check_sources(text, "Main.cinch") {
            Ok(()) => Err("expected a refusal, but it checked".into()),
            Err(message) => match needles.iter().find(|n| !message.contains(n.as_str())) {
                Some(missing) => Err(format!("diagnostics {message:?} lack {missing:?}")),
                None => Ok(()),
            },
        },
        Expect::Run(code) => match run_source(text) {
            Ok(got) if got == *code => Ok(()),
            Ok(got) => Err(format!("exit {got}, expected {code}")),
            Err(e) => Err(format!("expected to run: {e}")),
        },
    }
}

/// Run one case in a child process and describe its outcome, `None` on success.
fn run_isolated(exe: &Path, case: &Path) -> Option<String> {
    let output = Command::new(exe)
        .args(["--exact", "one_corpus_case", "--ignored", "--nocapture", "--test-threads=1"])
        .env(CASE_ENV, case)
        .stdin(Stdio::null())
        .output()
        .unwrap_or_else(|e| panic!("spawn corpus case {}: {e}", case.display()));
    if output.status.success() {
        return None;
    }
    let Some(code) = output.status.code() else {
        return Some(format!("aborted: {}", output.status));
    };
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let reason = stdout
        .lines()
        .chain(stderr.lines())
        .rev()
        .find(|line| !line.trim().is_empty() && !line.contains("note: run with"))
        .unwrap_or("no output");
    Some(format!("exit {code}: {reason}"))
}

#[test]
fn corpus_cases_hold_under_the_selected_frontend() {
    let root = common::cinch_corpus::root();
    let mut selected = Vec::new();
    for path in cases(&root) {
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
        match parse_expect(&text) {
            Ok(Some(_)) => selected.push(path),
            Ok(None) => {}
            Err(e) => panic!("{}: {e}", path.display()),
        }
    }
    assert!(!selected.is_empty(), "no `-- expect:` cases under {}", root.display());

    let exe = std::env::current_exe().expect("corpus test binary");
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get()).min(8);
    let next = Mutex::new(selected.iter());
    let failures = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| loop {
                let Some(path) = next.lock().expect("case queue").next() else { break };
                if let Some(outcome) = run_isolated(&exe, path) {
                    let name = path.strip_prefix(&root).unwrap_or(path).display().to_string();
                    failures.lock().expect("failures").push(format!("{name}: {outcome}"));
                }
            });
        }
    });
    let mut failures = failures.into_inner().expect("failures");
    failures.sort();
    assert!(
        failures.is_empty(),
        "{} of {} corpus cases failed:\n{}",
        failures.len(),
        selected.len(),
        failures.join("\n")
    );
}

/// The body of one isolated case, run only by `corpus_cases_hold_under_the_selected_frontend`.
#[test]
#[ignore = "run in a child process by corpus_cases_hold_under_the_selected_frontend"]
fn one_corpus_case() {
    let path = std::env::var_os(CASE_ENV).expect("set by corpus_cases_hold_under_the_selected_frontend");
    let path = PathBuf::from(path);
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let expect = parse_expect(&text)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .expect("selected case has a directive");
    if let Err(e) = judge(&expect, &text) {
        panic!("{e}");
    }
}

#[test]
fn expectation_directives_parse() {
    assert_eq!(parse_expect("main = 0\n").unwrap(), None);
    assert_eq!(parse_expect("-- expect: check\n").unwrap(), Some(Expect::Check));
    assert_eq!(parse_expect("-- expect: run 3\n").unwrap(), Some(Expect::Run(3)));
    assert_eq!(
        parse_expect("-- expect: refuse \"a b\" \"c\"\n").unwrap(),
        Some(Expect::Refuse(vec!["a b".into(), "c".into()]))
    );
    assert!(parse_expect("-- expect: run x\n").is_err());
    assert!(parse_expect("-- expect: refuse\n").is_err());
    assert!(parse_expect("-- expect: check\n-- expect: run 0\n").is_err());
}
