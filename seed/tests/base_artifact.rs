//! The base library artifact (`seed/src/base_artifact.rs`): the base built
//! once into package-object form, found again by its content key, rebuilt
//! when the base or the artifact changes, and linked into native builds.
//! A program built against the artifact behaves exactly as one that emits
//! the base units itself (`CINCH_BASE_ARTIFACT=0`), and its own IR defines
//! none of the units the artifact's object provides. Every test runs
//! `cinch` with its own cache root.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::LazyLock;

const NOTE: &str = "cinch: base artifact: ";

fn exe() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_cinch"))
}

fn base_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("prelude")
}

/// A program that uses base instances and a class, a meta rule that builds
/// a declaration through `data/reflect`'s `module-path`, and runs.
const RICH: &str = "\
import text/show

meta rule inject-twice = do
  m <- meta/modules
  insert (compiler/ValueDecl {
    module = module-path \"Main\",
    decl = quote-decls { twice: Int -> Int; twice n = n + n },
    origin = m.span
  })

data Color
  | Red
  | Green

instance Show_Color: Show Color
  show c = case c of
    Red -> \"red\"
    Green -> \"green\"

main: Int
main = if show Green == \"green\" && show 7 == \"7\" then twice 21 else 9
";

/// Generic base list functions at a program type, strings, and a refined
/// literal the checker proves against the base's `InRange`.
const LISTS: &str = "\
import data/list
import data/string
import text/show

data Shape
  | Circle: Int -> Shape
  | Rect: Int -> Int -> Shape

area: Shape -> Int
area s = case s of
  Circle r -> 3 * r * r
  Rect w h -> w * h

total: List Shape -> Int
total shapes = foldr (\\a acc -> a + acc) 0 (map area (reverse shapes))

small: List (InRange 1 4 Nat)
small = [2, 3]

main: Int
main =
  let shapes = [Circle 2, Rect 3 4, Circle 1] in
  if string-concat (show (total shapes)) (show (length small)) == \"272\" then total shapes else 1
";

/// A program the checker refuses, for comparing diagnostics.
const BROKEN: &str = "\
main: Int
main = if True then \"text\" else 0
";

struct Project {
    dir: tempfile::TempDir,
}

impl Project {
    fn new(source: &str) -> Project {
        let dir = tempfile::tempdir().expect("project dir");
        std::fs::write(
            dir.path().join("package.toml"),
            "schema = 2\nname = \"acme/base-artifact\"\nversion = \"0.1.0\"\n\n\
             [[modules]]\npath = \"Main.cinch\"\nname = \"Main\"\nexposed = true\n",
        )
        .unwrap();
        std::fs::write(dir.path().join("Main.cinch"), source).unwrap();
        Project { dir }
    }

    fn path(&self) -> &Path {
        self.dir.path()
    }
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

/// One cache shared by the tests that only consume the artifact, so the
/// binary builds it once.
fn shared_cache() -> &'static Path {
    static CACHE: LazyLock<tempfile::TempDir> = LazyLock::new(|| tempfile::tempdir().expect("cache"));
    CACHE.path()
}

/// The units an LLVM module defines with strong external linkage, by
/// symbol: not `internal`, `private`, `linkonce` or `weak`, whose copies may
/// meet another object's.
fn ir_definitions(ir: &str) -> BTreeSet<String> {
    ir.lines()
        .filter(|l| l.starts_with("define "))
        .filter(|l| {
            let head = &l[..l.find(" @").unwrap_or(l.len())];
            !["internal", "private", "linkonce", "weak"].iter().any(|k| head.split_whitespace().any(|w| w.starts_with(k)))
        })
        .filter_map(|l| {
            let at = l.find(" @")? + 2;
            let rest = &l[at..];
            Some(match rest.strip_prefix('"') {
                Some(quoted) => quoted[..quoted.find('"')?].to_string(),
                None => rest[..rest.find('(')?].to_string(),
            })
        })
        .collect()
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

/// Run and build `source` with and without the artifact. Exit status,
/// output and diagnostics agree, the project's interface package is the
/// same bytes, and the artifact build's IR defines no unit the artifact's
/// object defines.
fn agrees_with_the_closed_program(source: &str) -> Outcome {
    let cache = shared_cache();
    let (dir, _) = artifact(cache, &base_dir());
    let provided = ir_definitions(&std::fs::read_to_string(dir.join("base.ll")).unwrap());
    let project = Project::new(source);
    let run = |artifact: bool, args: &[&str]| {
        let mut cmd = cinch(project.path(), cache, &base_dir(), args);
        if !artifact {
            cmd.env("CINCH_BASE_ARTIFACT", "0");
        }
        outcome(cmd.output().expect("run cinch"))
    };
    let (closed, _) = run(false, &["run", "Main.cinch"]);
    let (linked, notes) = run(true, &["run", "Main.cinch"]);
    assert_eq!(linked, closed, "run against the artifact");
    if closed.code == Some(1) && !closed.stderr.is_empty() {
        return closed;
    }
    assert!(notes.iter().any(|n| n.starts_with("hit ")), "{notes:?}");

    let (built, _) = run(false, &["build", "Main.cinch", "-o", "closed"]);
    assert_eq!(built.code, Some(0), "{}", built.stderr);
    let closed_cpk = std::fs::read(project.path().join("build/Main.cpk")).unwrap();
    let (built, _) = run(true, &["build", "Main.cinch", "-o", "linked"]);
    assert_eq!(built.code, Some(0), "{}", built.stderr);
    let linked_cpk = std::fs::read(project.path().join("build/Main.cpk")).unwrap();
    assert!(linked_cpk == closed_cpk, "the project's interface package does not depend on linking");

    let ir = std::fs::read_to_string(project.path().join("linked.ll")).unwrap();
    let emitted_again: Vec<_> = ir_definitions(&ir).into_iter().filter(|u| provided.contains(u)).collect();
    assert!(emitted_again.is_empty(), "units the artifact defines were emitted again: {emitted_again:?}");
    for exe in ["closed", "linked"] {
        let status = Command::new(project.path().join(exe)).status().unwrap();
        assert_eq!(status.code(), closed.code, "{exe}");
    }
    closed
}

#[test]
fn base_instances_and_meta_reflection_run_against_the_artifact() {
    assert_eq!(agrees_with_the_closed_program(RICH).code, Some(42));
}

#[test]
fn generic_base_functions_and_refinements_run_against_the_artifact() {
    assert_eq!(agrees_with_the_closed_program(LISTS).code, Some(27));
}

#[test]
fn diagnostics_do_not_depend_on_the_artifact() {
    let refused = agrees_with_the_closed_program(BROKEN);
    assert_eq!(refused.code, Some(1));
    assert!(refused.stderr.contains("type mismatch") || refused.stderr.contains("expected"), "{}", refused.stderr);
}
