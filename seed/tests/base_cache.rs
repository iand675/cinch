//! The checked base library cache (`seed/src/base_cache.rs`): a check that
//! starts from a cached base behaves exactly like one that checks the base
//! from source, an entry is reused only under the key it was written for,
//! a damaged entry is a miss that gets rewritten, and parallel cold checks
//! agree. Every test runs `cinch` with its own cache root.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const NOTE: &str = "cinch: base cache: ";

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

/// A program the checker refuses, for comparing diagnostics.
const BROKEN: &str = "\
main: Int
main = if True then \"text\" else 0
";

const PLAIN: &str = "\
main: Int
main = 0
";

struct Project {
    dir: tempfile::TempDir,
}

impl Project {
    fn new(source: &str) -> Project {
        let dir = tempfile::tempdir().expect("project dir");
        std::fs::write(
            dir.path().join("package.toml"),
            "schema = 2\nname = \"acme/base-cache\"\nversion = \"0.1.0\"\n\n\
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

/// One `cinch` invocation against `base`, with the cache under `cache`.
fn cinch(exe: &Path, project: &Path, cache: &Path, base: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new(exe);
    cmd.current_dir(project)
        .args(args)
        .env("CINCH_SHARED_CACHE", cache)
        .env("CINCH_BASE", base)
        .env("CINCH_STDLIB", base)
        .env("CINCH_DEBUG_BASE_CACHE", "1")
        .env("CINCH_NO_QUERY_CACHE", "1")
        .env_remove("CINCH_BASE_CACHE");
    cmd
}

fn exe() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_cinch"))
}

/// What a check produced, with the cache's own log lines split out.
#[derive(Debug, PartialEq)]
struct Outcome {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

fn outcome(out: Output) -> (Outcome, Vec<String>) {
    let stderr = String::from_utf8_lossy(&out.stderr);
    let notes = stderr
        .lines()
        .filter_map(|l| l.strip_prefix(NOTE))
        .map(str::to_string)
        .collect();
    let rest: String = stderr
        .lines()
        .filter(|l| !l.starts_with(NOTE))
        .map(|l| format!("{l}\n"))
        .collect();
    (
        Outcome {
            code: out.status.code(),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: rest,
        },
        notes,
    )
}

fn run(cmd: &mut Command) -> (Outcome, Vec<String>) {
    outcome(cmd.output().expect("run cinch"))
}

fn has(notes: &[String], word: &str) -> bool {
    notes.iter().any(|n| n.starts_with(word))
}

fn entries(cache: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(cache.join("base-check"))
        .map(|it| it.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    out.sort();
    out
}

#[test]
fn a_cached_base_checks_runs_and_emits_exactly_like_a_cold_one() {
    let exe = exe();
    let base = base_dir();
    let cache = tempfile::tempdir().unwrap();
    let project = Project::new(RICH);
    let p = project.path();

    let (cold_check, notes) = run(&mut cinch(&exe, p, cache.path(), &base, &["check", "Main.cinch"]));
    assert!(has(&notes, "stored"), "a cold check writes an entry: {notes:?}");
    assert_eq!(cold_check.code, Some(0), "{cold_check:?}");
    let (warm_check, notes) = run(&mut cinch(&exe, p, cache.path(), &base, &["check", "Main.cinch"]));
    assert!(has(&notes, "hit"), "a second check reads the entry: {notes:?}");
    assert_eq!(warm_check, cold_check);

    let off = |args: &[&str]| {
        let mut cmd = cinch(&exe, p, cache.path(), &base, args);
        cmd.env("CINCH_BASE_CACHE", "0");
        run(&mut cmd)
    };
    let (source_run, notes) = off(&["run", "Main.cinch"]);
    assert!(notes.is_empty(), "the switch turns the cache off: {notes:?}");
    assert_eq!(source_run.code, Some(42), "{source_run:?}");
    let (warm_run, notes) = run(&mut cinch(&exe, p, cache.path(), &base, &["run", "Main.cinch"]));
    assert!(has(&notes, "hit"), "{notes:?}");
    assert_eq!(warm_run, source_run);

    // The emitted IR, and the interface package the build writes for every
    // module (base modules included), are byte-identical to the ones a
    // check without the cache produces.
    let ir = |name: &str, cache_on: bool| -> Vec<u8> {
        let out = p.join(name);
        let mut cmd = cinch(&exe, p, cache.path(), &base, &["emit-ir", "Main.cinch", "-o", out.to_str().unwrap()]);
        if !cache_on {
            cmd.env("CINCH_BASE_CACHE", "0");
        }
        let (o, _) = run(&mut cmd);
        assert_eq!(o.code, Some(0), "{o:?}");
        std::fs::read(out).unwrap()
    };
    assert_eq!(ir("warm.ll", true), ir("source.ll", false));
    let cpk = |cache_on: bool| -> Vec<u8> {
        let _ = std::fs::remove_dir_all(p.join("build"));
        let bin = p.join("bin");
        let mut cmd = cinch(&exe, p, cache.path(), &base, &["build", "Main.cinch", "-o", bin.to_str().unwrap()]);
        if !cache_on {
            cmd.env("CINCH_BASE_CACHE", "0");
        }
        let (o, _) = run(&mut cmd);
        assert_eq!(o.code, Some(0), "{o:?}");
        std::fs::read(p.join("build/Main.cpk")).unwrap()
    };
    assert_eq!(cpk(true), cpk(false));

    // A refused program reports the same diagnostic from a cold cache, a
    // warm one, and without the cache. It has no meta rule, so its base
    // check is keyed apart from the program above.
    let broken = Project::new(BROKEN);
    let b = broken.path();
    let (cold_err, notes) = run(&mut cinch(&exe, b, cache.path(), &base, &["check", "Main.cinch"]));
    assert!(has(&notes, "stored"), "{notes:?}");
    assert_ne!(cold_err.code, Some(0));
    let (warm_err, notes) = run(&mut cinch(&exe, b, cache.path(), &base, &["check", "Main.cinch"]));
    assert!(has(&notes, "hit"), "{notes:?}");
    assert_eq!(warm_err, cold_err);
    let mut source = cinch(&exe, b, cache.path(), &base, &["check", "Main.cinch"]);
    source.env("CINCH_BASE_CACHE", "0");
    let (source_err, _) = run(&mut source);
    assert_eq!(cold_err, source_err);
}

#[test]
fn an_entry_is_reused_only_for_the_same_base_bytes_and_compiler() {
    let exe = exe();
    let cache = tempfile::tempdir().unwrap();
    let project = Project::new(PLAIN);
    let p = project.path();

    // A private copy of the base, so one of its bytes can change.
    let copy = tempfile::tempdir().unwrap();
    let base = copy.path().join("prelude");
    copy_dir(&base_dir(), &base);

    let (first, notes) = run(&mut cinch(&exe, p, cache.path(), &base, &["check", "Main.cinch"]));
    assert!(has(&notes, "stored"), "{notes:?}");
    let (again, notes) = run(&mut cinch(&exe, p, cache.path(), &base, &["check", "Main.cinch"]));
    assert!(has(&notes, "hit"), "{notes:?}");
    assert_eq!(again, first);

    // One more byte in a base module (a trailing newline) is a new key.
    let module = base.join("data/list.cinch");
    let mut text = std::fs::read(&module).unwrap();
    text.push(b'\n');
    std::fs::write(&module, text).unwrap();
    let (edited, notes) = run(&mut cinch(&exe, p, cache.path(), &base, &["check", "Main.cinch"]));
    assert!(has(&notes, "miss") && has(&notes, "stored"), "{notes:?}");
    assert_eq!(edited, first);
    assert_eq!(entries(cache.path()).len(), 2);

    // The same sources under another compiler identity (a copy of the
    // executable elsewhere) do not read the entry either.
    let bin = tempfile::tempdir().unwrap();
    let other = bin.path().join("cinch");
    std::fs::copy(&exe, &other).unwrap();
    let (moved, notes) = run(&mut cinch(&other, p, cache.path(), &base, &["check", "Main.cinch"]));
    assert!(has(&notes, "miss"), "{notes:?}");
    assert_eq!(moved, first);
}

#[test]
fn a_truncated_or_corrupt_entry_is_a_miss_and_is_rewritten() {
    let exe = exe();
    let base = base_dir();
    let cache = tempfile::tempdir().unwrap();
    let project = Project::new(PLAIN);
    let p = project.path();

    let (first, _) = run(&mut cinch(&exe, p, cache.path(), &base, &["check", "Main.cinch"]));
    let entry = entries(cache.path()).pop().expect("an entry");
    let whole = std::fs::read(&entry).unwrap();

    std::fs::write(&entry, &whole[..whole.len() / 2]).unwrap();
    let (after_cut, notes) = run(&mut cinch(&exe, p, cache.path(), &base, &["check", "Main.cinch"]));
    assert!(notes.iter().any(|n| n.contains("truncated")), "{notes:?}");
    assert!(has(&notes, "stored"), "the damaged entry is replaced: {notes:?}");
    assert_eq!(after_cut, first);
    assert_eq!(std::fs::read(&entry).unwrap().len(), whole.len());

    let mut flipped = whole.clone();
    let middle = flipped.len() / 2;
    flipped[middle] ^= 0xff;
    std::fs::write(&entry, &flipped).unwrap();
    let (after_flip, notes) = run(&mut cinch(&exe, p, cache.path(), &base, &["check", "Main.cinch"]));
    assert!(notes.iter().any(|n| n.contains("corrupt")), "{notes:?}");
    assert_eq!(after_flip, first);

    let (healed, notes) = run(&mut cinch(&exe, p, cache.path(), &base, &["check", "Main.cinch"]));
    assert!(has(&notes, "hit"), "the rewritten entry is read: {notes:?}");
    assert_eq!(healed, first);
}

#[test]
fn parallel_cold_checks_all_succeed_with_one_output() {
    let exe = exe();
    let base = base_dir();
    let cache = tempfile::tempdir().unwrap();
    let project = Project::new(RICH);
    let p = project.path();

    let children: Vec<_> = (0..4)
        .map(|_| {
            cinch(&exe, p, cache.path(), &base, &["check", "Main.cinch"])
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .expect("spawn cinch")
        })
        .collect();
    let outcomes: Vec<Outcome> = children
        .into_iter()
        .map(|child| outcome(child.wait_with_output().expect("wait for cinch")).0)
        .collect();
    assert_eq!(outcomes[0].code, Some(0), "{:?}", outcomes[0]);
    for o in &outcomes[1..] {
        assert_eq!(o, &outcomes[0]);
    }
    let files = entries(cache.path());
    assert_eq!(files.len(), 1, "one whole entry and no leftovers: {files:?}");
    let (after, notes) = run(&mut cinch(&exe, p, cache.path(), &base, &["check", "Main.cinch"]));
    assert!(has(&notes, "hit"), "{notes:?}");
    assert_eq!(after, outcomes[0]);
}

/// How many process pairs the determinism tests compare. Hash containers
/// are seeded per process, so an order that leaks into an output differs
/// between two runs only some of the time.
const DETERMINISM_RUNS: usize = 5;

/// A program whose instances, deriving, lambdas and meta rule all reach the
/// emitted code.
const VARIED: &str = "\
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

data Shape
  | Circle: Int -> Shape
  | Square: Int -> Int -> Shape
deriving (Eq)

apply: (Int -> Int) -> Int -> Int
apply f x = f x

main: Int
main =
  let k = 3 in
  let add = \\n -> n + k in
  let mul = \\n -> n * k in
  if show Green == \"green\" && Circle 1 == Circle 1 && Square 1 2 /= Square 2 1 && apply add 1 == 4 && apply mul 2 == 6
  then twice 21 else 9
";

/// An eager cycle that `a` closes through three bindings: the refusal names
/// the first one `a` references.
const CYCLE: &str = "\
a: Int
a = b + c + d

b: Int
b = a + 1

c: Int
c = a + 2

d: Int
d = c + 3

main: Int
main = a
";

#[test]
fn cold_entries_from_separate_processes_are_byte_identical() {
    let exe = exe();
    let base = base_dir();
    let project = Project::new(PLAIN);
    let entry = || -> Vec<u8> {
        let cache = tempfile::tempdir().unwrap();
        let (o, notes) = run(&mut cinch(&exe, project.path(), cache.path(), &base, &["check", "Main.cinch"]));
        assert_eq!(o.code, Some(0), "{o:?}");
        assert!(has(&notes, "stored"), "{notes:?}");
        let files = entries(cache.path());
        assert_eq!(files.len(), 1, "{files:?}");
        std::fs::read(&files[0]).unwrap()
    };
    let first = entry();
    for _ in 1..DETERMINISM_RUNS {
        assert!(entry() == first, "two cold base-cache entries differ");
    }
}

#[test]
fn separate_processes_emit_identical_ir_interfaces_and_diagnostics() {
    let exe = exe();
    let base = base_dir();
    let cache = tempfile::tempdir().unwrap();
    let project = Project::new(VARIED);
    let p = project.path();
    let cycle = Project::new(CYCLE);
    let uncached = |dir: &Path, args: &[&str]| {
        let mut cmd = cinch(&exe, dir, cache.path(), &base, args);
        cmd.env("CINCH_BASE_CACHE", "0");
        let (o, _) = run(&mut cmd);
        o
    };
    let outputs = || -> (Vec<u8>, Vec<u8>, Outcome) {
        let ir = p.join("out.ll");
        let o = uncached(p, &["emit-ir", "Main.cinch", "-o", ir.to_str().unwrap()]);
        assert_eq!(o.code, Some(0), "{o:?}");
        let _ = std::fs::remove_dir_all(p.join("build"));
        let bin = p.join("bin");
        let o = uncached(p, &["build", "Main.cinch", "-o", bin.to_str().unwrap()]);
        assert_eq!(o.code, Some(0), "{o:?}");
        let refused = uncached(cycle.path(), &["check", "Main.cinch"]);
        assert_ne!(refused.code, Some(0), "{refused:?}");
        (std::fs::read(ir).unwrap(), std::fs::read(p.join("build/Main.cpk")).unwrap(), refused)
    };
    let (ir, cpk, refused) = outputs();
    assert!(
        refused.stderr.contains("top-level value b is part of an eager reference cycle"),
        "{refused:?}"
    );
    for _ in 1..DETERMINISM_RUNS {
        let (ir2, cpk2, refused2) = outputs();
        assert!(ir2 == ir, "emitted IR differs between processes");
        assert!(cpk2 == cpk, "Main.cpk differs between processes");
        assert_eq!(refused2, refused);
    }
}

/// A project of several modules: each `(path, source)` is a module named by
/// its path without the `.cinch` extension.
fn modules_project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("project dir");
    let mut manifest = String::from("schema = 2\nname = \"acme/base-cache\"\nversion = \"0.1.0\"\n");
    for (path, source) in files {
        let name = path.strip_suffix(".cinch").unwrap();
        manifest.push_str(&format!("\n[[modules]]\npath = \"{path}\"\nname = \"{name}\"\nexposed = true\n"));
        let file = dir.path().join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, source).unwrap();
    }
    std::fs::write(dir.path().join("package.toml"), manifest).unwrap();
    dir
}

/// Check, and when it checks emit IR and build, `Main.cinch` in `p` three
/// ways: without the cache, from a cold cache, and from the warm entry.
/// The cold and warm checks must use the entry rather than check the base
/// inline, and every output must be byte-identical across the three.
fn same_with_and_without_the_cache(p: &Path, expect_ok: bool) {
    let exe = exe();
    let base = base_dir();
    let cache = tempfile::tempdir().unwrap();
    let go = |args: &[&str], cache_on: bool| -> (Outcome, Vec<String>) {
        let mut cmd = cinch(&exe, p, cache.path(), &base, args);
        if !cache_on {
            cmd.env("CINCH_BASE_CACHE", "0");
        }
        run(&mut cmd)
    };
    let (source, _) = go(&["check", "Main.cinch"], false);
    let (cold, notes) = go(&["check", "Main.cinch"], true);
    assert!(has(&notes, "stored") && !has(&notes, "checking"), "{notes:?}");
    let (warm, notes) = go(&["check", "Main.cinch"], true);
    assert!(has(&notes, "hit") && !has(&notes, "checking"), "{notes:?}");
    assert_eq!(cold, source);
    assert_eq!(warm, source);
    assert_eq!(source.code == Some(0), expect_ok, "{source:?}");
    if !expect_ok {
        return;
    }
    let ir = |cache_on: bool| -> Vec<u8> {
        let out = p.join("out.ll");
        let (o, _) = go(&["emit-ir", "Main.cinch", "-o", out.to_str().unwrap()], cache_on);
        assert_eq!(o.code, Some(0), "{o:?}");
        std::fs::read(out).unwrap()
    };
    assert!(ir(true) == ir(false), "IR differs with the cache");
    let cpk = |cache_on: bool| -> Vec<u8> {
        let _ = std::fs::remove_dir_all(p.join("build"));
        let bin = p.join("bin");
        let (o, _) = go(&["build", "Main.cinch", "-o", bin.to_str().unwrap()], cache_on);
        assert_eq!(o.code, Some(0), "{o:?}");
        std::fs::read(p.join("build/Main.cpk")).unwrap()
    };
    assert!(cpk(true) == cpk(false), "Main.cpk differs with the cache");
    let (run_off, _) = go(&["run", "Main.cinch"], false);
    let (run_on, _) = go(&["run", "Main.cinch"], true);
    assert_eq!(run_off.code, Some(42), "{run_off:?}");
    assert_eq!(run_on, run_off);
}

/// A proof over a program function that unfolds the base's machine
/// primitives, which brings them into the program's proof cohort.
const PRIM_PROOF: &str = "\
import data/machine
import relation/eq (Eq, (==))

bump: U8 -> U8
bump x = if lt-u8 x 255 then wrapping-add-u8 x 1 else x

proof bump-saturates:
  (x: U8) ->
  (h: Eq x 255) ->
  Eq (bump x) 255
bump-saturates x h = by bv_decide

main: Int
main = if bump 3 == 4 then 42 else 1
";

#[test]
fn a_proof_reaching_base_primitives_uses_the_entry() {
    let good = modules_project(&[("Main.cinch", PRIM_PROOF)]);
    same_with_and_without_the_cache(good.path(), true);
    let refuted = PRIM_PROOF.replace("  Eq (bump x) 255\n", "  Eq (bump x) 0\n");
    assert_ne!(refuted, PRIM_PROOF);
    let bad = modules_project(&[("Main.cinch", &refuted)]);
    same_with_and_without_the_cache(bad.path(), false);
}

/// `app/show` ends like the base's `text/show`, and importing `data/wide`
/// brings base class instances at base types (`Eq I128`, `Show U128`) into
/// the program.
#[test]
fn a_module_named_like_a_base_module_uses_the_entry() {
    let project = modules_project(&[
        (
            "Main.cinch",
            "\
import data/wide
import text/show (Show, show)
import app/show (loud)

main: Int
main = if loud 7 == \"8\" && show 8 == \"8\" then 42 else 1
",
        ),
        (
            "app/show.cinch",
            "\
import text/show (Show, show)

export loud

loud: Int -> String
loud n = show (n + 1)
",
        ),
    ]);
    same_with_and_without_the_cache(project.path(), true);
}

/// A base module outside the prelude's closure (`data/wide`, loaded when a
/// program imports it) is checked into an entry of its own, keyed by its
/// source: editing it misses that entry and the program sees the edit,
/// and the edited module's entry serves the next check.
#[test]
fn an_edited_module_outside_the_prelude_is_keyed_by_its_source() {
    let exe = exe();
    let cache = tempfile::tempdir().unwrap();
    let copy = tempfile::tempdir().unwrap();
    let base = copy.path().join("prelude");
    copy_dir(&base_dir(), &base);
    let module = base.join("data/wide.cinch");
    let original = std::fs::read_to_string(&module).unwrap();
    let with_probe = |value: i32| {
        let text = original.replacen("export ArmAes\n", "export ArmAes\nexport cache-probe\n", 1);
        assert_ne!(text, original);
        std::fs::write(&module, format!("{text}\ncache-probe: Int\ncache-probe = {value}\n")).unwrap();
    };
    let project = Project::new("import data/wide (cache-probe)\n\nmain: Int\nmain = cache-probe + 41\n");
    let p = project.path();

    with_probe(1);
    let (cold, notes) = run(&mut cinch(&exe, p, cache.path(), &base, &["run", "Main.cinch"]));
    assert!(has(&notes, "stored") && !has(&notes, "checking"), "{notes:?}");
    assert_eq!(cold.code, Some(42), "{cold:?}");
    with_probe(2);
    let (edited, notes) = run(&mut cinch(&exe, p, cache.path(), &base, &["run", "Main.cinch"]));
    assert!(has(&notes, "stored") && !has(&notes, "hit"), "{notes:?}");
    assert_eq!(edited.code, Some(43), "the edit is seen: {edited:?}");
    let (warm, notes) = run(&mut cinch(&exe, p, cache.path(), &base, &["run", "Main.cinch"]));
    assert!(has(&notes, "hit"), "{notes:?}");
    assert_eq!(warm.code, Some(43), "{warm:?}");
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}
