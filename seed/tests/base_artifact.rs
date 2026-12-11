//! The base library artifact (`seed/src/base_artifact.rs`): the base built
//! once into package-object form, found again by its content key, and
//! rebuilt when the base or the artifact changes. Every test runs `cinch`
//! with its own cache root.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const NOTE: &str = "cinch: base artifact: ";

fn exe() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_cinch"))
}

fn base_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("prelude")
}

/// One `cinch` invocation against `base`, with the shared cache at `cache`.
fn cinch(cwd: &Path, cache: &Path, base: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new(exe());
    cmd.current_dir(cwd)
        .args(args)
        .env("CINCH_SHARED_CACHE", cache)
        .env("CINCH_BASE", base)
        .env("CINCH_STDLIB", base)
        .env("CINCH_DEBUG_BASE_ARTIFACT", "1")
        .env("CINCH_NO_QUERY_CACHE", "1")
        .env_remove("CINCH_BASE_ARTIFACT");
    cmd
}

/// What an invocation produced, with the artifact's own log lines split out.
#[derive(Debug, PartialEq)]
struct Outcome {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

fn outcome(out: Output) -> (Outcome, Vec<String>) {
    let stderr = String::from_utf8_lossy(&out.stderr);
    let notes = stderr.lines().filter_map(|l| l.strip_prefix(NOTE)).map(str::to_string).collect();
    let rest = stderr
        .lines()
        .filter(|l| !l.starts_with(NOTE))
        .map(|l| format!("{l}\n"))
        .collect();
    (
        Outcome { code: out.status.code(), stdout: String::from_utf8_lossy(&out.stdout).into_owned(), stderr: rest },
        notes,
    )
}

/// `cinch base-artifact`: the artifact directory and the log.
fn artifact(cache: &Path, base: &Path) -> (PathBuf, Vec<String>) {
    let out = cinch(&std::env::temp_dir(), cache, base, &["base-artifact"]).output().expect("run cinch");
    let (outcome, notes) = outcome(out);
    assert_eq!(outcome.code, Some(0), "base-artifact failed: {}", outcome.stderr);
    (PathBuf::from(outcome.stdout.trim()), notes)
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

#[test]
fn an_artifact_is_found_by_its_content_and_rebuilt_when_the_base_changes() {
    let cache = tempfile::tempdir().unwrap();
    let copy = tempfile::tempdir().unwrap();
    let base = copy.path().join("prelude");
    copy_tree(&base_dir(), &base);

    let (first, notes) = artifact(cache.path(), &base);
    assert!(notes.iter().any(|n| n.starts_with("miss ")), "{notes:?}");
    assert!(notes.iter().any(|n| n.starts_with("stored ")), "{notes:?}");
    assert!(first.join("base.o").is_file() && first.join("build/package.cpk").is_file());

    // The key is the base's bytes, not its location: the source tree's own
    // base names the same artifact.
    let (again, notes) = artifact(cache.path(), &base_dir());
    assert_eq!(again, first);
    assert!(notes.iter().any(|n| n.starts_with("hit ")), "{notes:?}");

    // An edited base module names another artifact.
    let list = base.join("data/list.cinch");
    let mut text = std::fs::read_to_string(&list).unwrap();
    text.push_str("\n-- an edit the artifact key must see\n");
    std::fs::write(&list, text).unwrap();
    let (edited, notes) = artifact(cache.path(), &base);
    assert_ne!(edited, first);
    assert!(notes.iter().any(|n| n.starts_with("stored ")), "{notes:?}");
    assert!(first.is_dir(), "the unedited base's artifact stays");
}

#[test]
fn a_damaged_artifact_is_rebuilt_not_served() {
    let cache = tempfile::tempdir().unwrap();
    let (dir, _) = artifact(cache.path(), &base_dir());
    let object = dir.join("base.o");
    let bytes = std::fs::read(&object).unwrap();
    std::fs::write(&object, &bytes[..bytes.len() / 2]).unwrap();
    let (again, notes) = artifact(cache.path(), &base_dir());
    assert_eq!(again, dir);
    assert!(notes.iter().any(|n| n.contains("does not verify")), "{notes:?}");
    assert_eq!(std::fs::read(&object).unwrap().len(), bytes.len(), "a whole object again");
}

#[test]
fn parallel_cold_builds_publish_one_whole_artifact() {
    let cache = tempfile::tempdir().unwrap();
    let children: Vec<_> = (0..2)
        .map(|_| {
            cinch(&std::env::temp_dir(), cache.path(), &base_dir(), &["base-artifact"])
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .expect("spawn cinch")
        })
        .collect();
    let dirs: BTreeSet<String> = children
        .into_iter()
        .map(|child| {
            let (outcome, _) = outcome(child.wait_with_output().unwrap());
            assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
            outcome.stdout.trim().to_string()
        })
        .collect();
    assert_eq!(dirs.len(), 1, "{dirs:?}");
    let bucket: Vec<_> = std::fs::read_dir(cache.path().join("base-artifact"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(bucket.len(), 1, "no partial artifact left behind: {bucket:?}");
}

