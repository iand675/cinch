//! Runs every program in `tests/cinch/` that has an `-- expect:` line:
//!
//! - `-- expect: check` must check.
//! - `-- expect: refuse "a" "b"` must be refused, with each quoted string in
//!   the diagnostics.
//! - `-- expect: run 3` must build, run and exit with 3. To import other files
//!   of its suite, list a path for each: `-- modules: data/a.cinch b.cinch`
//!   provides the suite's `a.cinch` as module `data/a`, and `b.cinch` as `b`.
//!
//! Every declared expectation is mandatory on both compilers.
//! The Rust seed is the default. For Stage 3, use
//! `tooling/run-stage-targets.sh --stage 3 --out DIR cinch_corpus`, which
//! writes the results to `DIR/cinch_corpus.log`. To run a single case, set
//! `CORPUS_CASE` to its absolute path.

mod common;

use common::external_frontend;
use common::source_frontend::{check_sources, run_source};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

/// With a `CINCH_` prefix, it would become part of the seed's cache key, and
/// each case would rebuild the base library.
const CASE_ENV: &str = "CORPUS_CASE";
const CORPUS_TEST: &str = "corpus_cases_hold_under_the_selected_frontend";

#[derive(Debug, PartialEq)]
enum Expect {
    Check,
    Refuse(Vec<String>),
    Run(i32),
}

fn parse_case(text: &str) -> Result<Option<Expect>, String> {
    if !directives(text, "expect-broken:").is_empty() {
        return Err("corpus expectations cannot be disabled with `-- expect-broken:`".into());
    }
    match directives(text, "expect:").as_slice() {
        [] => Ok(None),
        [one] => parse_expect(one).map(Some),
        _ => Err("more than one `-- expect:` line".into()),
    }
}

fn directives<'a>(text: &'a str, name: &str) -> Vec<&'a str> {
    text.lines()
        .filter_map(|line| line.trim_start().strip_prefix("--")?.trim_start().strip_prefix(name))
        .map(str::trim)
        .collect()
}

fn parse_expect(line: &str) -> Result<Expect, String> {
    match line.split_once(' ').unwrap_or((line, "")) {
        ("check", "") => Ok(Expect::Check),
        ("refuse", needles) => Ok(Expect::Refuse(quoted(needles)?)),
        ("run", code) => {
            Ok(Expect::Run(code.trim().parse().map_err(|e| format!("run exit code {code:?}: {e}"))?))
        }
        _ => Err(format!("unknown expectation {line:?}")),
    }
}

/// Parses one or more non-empty quoted strings.
fn quoted(text: &str) -> Result<Vec<String>, String> {
    let mut strings = Vec::new();
    let mut rest = text.trim();
    while !rest.is_empty() || strings.is_empty() {
        let parsed = rest.strip_prefix('"').and_then(|text| text.split_once('"'));
        let Some((string, tail)) = parsed.filter(|(string, _)| !string.is_empty()) else {
            return Err(format!("expected non-empty quoted strings, found {rest:?}"));
        };
        strings.push(string.to_owned());
        rest = tail.trim_start();
    }
    Ok(strings)
}

fn cases(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for suite in std::fs::read_dir(root).expect("corpus root").map(|entry| entry.expect("read suite entry")) {
        if !suite.path().is_dir() {
            continue;
        }
        for case in std::fs::read_dir(suite.path()).expect("suite directory").map(|entry| entry.expect("read case entry")) {
            let path = case.path();
            if path.extension().is_some_and(|ext| ext == "cinch") {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

fn judge(expect: &Expect, text: &str, suite: &str) -> Result<(), String> {
    match expect {
        Expect::Check => check_sources(text, "Main.cinch").map_err(|e| format!("refused: {e}")),
        Expect::Refuse(needles) => match check_sources(text, "Main.cinch") {
            Ok(()) => Err("checked instead of being refused".into()),
            Err(message) => match needles.iter().find(|n| !message.contains(n.as_str())) {
                Some(missing) => Err(format!("diagnostics lack {missing:?}: {message}")),
                None => Ok(()),
            },
        },
        Expect::Run(code) => match run_case(suite, text) {
            Ok(got) if got == *code => Ok(()),
            Ok(got) => Err(format!("ran and exited with {got}")),
            Err(e) => Err(format!("did not run: {e}")),
        },
    }
}

fn run_case(suite: &str, text: &str) -> Result<i32, String> {
    let files = common::cinch_corpus::project_files(suite, text);
    if files.len() == 1 {
        return run_source(text);
    }
    common::source_frontend::run_project_ir_at_scope(&files, true).map(|(exit, _, _)| exit)
}

/// Runs a case in a child process, so that a stack overflow of the seed ends
/// only that case. Returns what went wrong, if anything.
fn run_isolated(exe: &Path, path: &Path) -> Option<String> {
    let output = Command::new(exe)
        .args(["--exact", CORPUS_TEST, "--nocapture", "--test-threads=1"])
        .env(CASE_ENV, path)
        .stdin(Stdio::null())
        .output()
        .unwrap_or_else(|e| panic!("spawn corpus case {}: {e}", path.display()));
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    // If no test is named `CORPUS_TEST`, the child runs nothing and succeeds.
    if output.status.success() && stdout.contains("1 passed") {
        return None;
    }
    if output.status.code().is_none() {
        return Some(format!("ended by {}: {}", output.status, stderr.trim()));
    }
    // The child panics with the reason.
    let reason = stderr
        .rsplit_once(" panicked at ")
        .and_then(|(_, panic)| panic.split_once('\n'))
        .map(|(_, message)| message.split("\nnote: run with").next().unwrap_or(message))
        .unwrap_or(&stderr);
    Some(reason.trim().replace('\n', "\n    "))
}

#[test]
fn corpus_cases_hold_under_the_selected_frontend() {
    if let Some(case) = std::env::var_os(CASE_ENV) {
        return run_one_case(Path::new(&case));
    }
    let compiler = match external_frontend::configured().expect("selected compiler") {
        Some(_) => "stage3",
        None => "seed",
    };
    let root = common::cinch_corpus::root();
    let failures = Mutex::new(Vec::new());
    let report = |path: &Path, reason: String| {
        let failure = format!("{}: {reason}", case_name(&root, path));
        // Not `eprintln!`: the test harness holds that back until the test
        // ends, and a run that hits a time limit would lose it.
        writeln!(std::io::stderr(), "corpus case failed: {failure}").expect("report corpus failure");
        failures.lock().expect("failures").push(failure);
    };
    let mut selected = Vec::new();
    for path in cases(&root) {
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
        match parse_case(&text) {
            Ok(Some(_)) => selected.push(path),
            Ok(None) => {}
            Err(e) => report(&path, e),
        }
    }
    let total = selected.len() + failures.lock().expect("failures").len();
    assert!(!selected.is_empty(), "no `-- expect:` cases under {}", root.display());

    let exe = std::env::current_exe().expect("corpus test binary");
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get()).min(8);
    let next = Mutex::new(selected.iter());
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| loop {
                let Some(path) = next.lock().expect("case queue").next() else { break };
                if let Some(reason) = run_isolated(&exe, path) {
                    report(path, reason);
                }
            });
        }
    });

    let mut failures = failures.into_inner().expect("failures");
    failures.sort();
    writeln!(std::io::stderr(), "{total} corpus cases on {compiler}, {} failed", failures.len())
        .expect("report corpus totals");
    assert!(failures.is_empty(), "{} of {total} corpus cases failed on {compiler}:\n{}", failures.len(), failures.join("\n"));
}

fn case_name(root: &Path, path: &Path) -> String {
    path.strip_prefix(root).unwrap_or(path).display().to_string()
}

fn run_one_case(path: &Path) {
    let text = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let case = parse_case(&text)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .unwrap_or_else(|| panic!("{}: no `-- expect:` line", path.display()));
    let suite = path.parent().unwrap().file_name().unwrap().to_str().unwrap();
    if let Err(e) = judge(&case, &text, suite) {
        panic!("{e}");
    }
}

fn expect(text: &str) -> Option<Expect> {
    parse_case(text).unwrap()
}

#[test]
fn expectations_parse() {
    assert_eq!(expect("main = 0\n"), None);
    assert_eq!(expect("-- expect: check\n"), Some(Expect::Check));
    assert_eq!(expect("-- expect: run 3\n"), Some(Expect::Run(3)));
    assert_eq!(
        expect("-- expect: refuse \"a b\" \"c\"\n"),
        Some(Expect::Refuse(vec!["a b".into(), "c".into()]))
    );
    for line in ["skip", "run x", "check 1", "refuse", "refuse \"\"", "refuse \"a", "refuse a", "refused \"a\""] {
        assert!(parse_case(&format!("-- expect: {line}\n")).is_err(), "{line}");
    }
    assert!(parse_case("--expect: skip\n").is_err());
    assert!(parse_case("-- expect: check\n-- expect: run 0\n").is_err());
}

#[test]
fn exemptions_are_rejected() {
    for line in ["", "stage2", "seed", "stage3", "stage3 run 1"] {
        assert!(parse_case(&format!("-- expect: run 0\n-- expect-broken: {line}\n")).is_err(), "{line}");
    }
    assert!(parse_case("-- expect-broken: stage3\n").is_err());
}
