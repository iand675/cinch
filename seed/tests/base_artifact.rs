//! The base library artifact (`seed/src/base_artifact.rs`): the base built
//! once into package-object form, found again by its content key, rebuilt
//! when the base or the artifact changes, and linked into native builds.
//! A program built against the artifact behaves exactly as one that emits
//! the base units itself (`CINCH_BASE_ARTIFACT=0`), and its own IR defines
//! none of the units the artifact's object provides. Every test runs
//! `cinch` with its own cache root.

mod common;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::LazyLock;

const NOTE: &str = "cinch: base artifact: ";

use common::compiler_executable as exe;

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

/// A staged quotation over base arithmetic (reference/20 block 6): the
/// reified body holds the static closure of `data/int.Add_Int.mk`, a base
/// dictionary factory, so this program must define a private copy of it.
const QUOTED_DICTIONARY: &str = "\
proof p: Eq 3 3
p = refl
main: Int
main = case toNat (3: U32) of
  n -> if n == 3 then
         eval [| 41 + 1 |]
       else 1
";

/// A staged quotation naming base functions directly: their static
/// closures are in the quotation's constant data.
const QUOTED_FUNCTIONS: &str = "\
import data/list

main: Int
main = eval [| length (reverse [1, 2, 3]) + 39 |]
";

/// The program-side kinds of base code: specialisations of generic base
/// functions at program closures (`data/list.map@TT.sp*`), lambda-set
/// constructors (`#Defunc$*`), zero-field constructor blocks, base
/// representation variants (`data/core.Cons@T`) and a base instance with a
/// context (`Eq (List Int)`).
const PROGRAM_KINDS: &str = "\
import data/list
import text/show

data Op
  | Inc: Int -> Op
  | Dbl

run: Op -> Int -> Int
run op x = case op of
  Inc n -> x + n
  Dbl -> x * 2

pipeline: List (Int -> Int)
pipeline = [\\x -> x + 1, \\x -> x * 3, run (Inc 4), run Dbl]

apply-all: List (Int -> Int) -> Int -> Int
apply-all fs x = foldr (\\f acc -> f acc) x fs

total: List Int -> Int
total xs = foldr (\\a acc -> a + acc) 0 (map (\\v -> v * 2) xs)

main: Int
main =
  let s = show (length (reverse ([1, 2, 3]: List Int))) in
  if s == \"3\" && ([1, 2]: List Int) == [1, 2] then apply-all pipeline 1 + total [1, 2, 3] - 12 else 1
";

/// A base function (`effect/fs.fs-list`, which reaches foreign import
/// `effect/fs.buf-new`) taken as a value: the program reaches its closure
/// through the accessor the base object publishes for it, and `base.o`
/// publishes the foreign import's accessor too.
const FOREIGN_VALUE: &str = "\
import data/path
import data/list
import effect/fs

apply-path: List (Path -> [IO r] Result FsError (List String)) -> Path -> [IO r] Int
apply-path fs p = case fs of
  Nil -> 1
  Cons f _ -> case f p of
    Ok _ -> 0
    Err _ -> 1

main: [IO r] Int
main = apply-path (reverse [fs-list]) (path-from-string \".\")
";

/// Base `prim` units and a base constructor taken as values and passed
/// through base list code, so they stay values after optimisation.
const PRIM_AND_CONSTRUCTOR_VALUES: &str = "\
import prim/machine
import data/list
import data/option

pick: List (I64 -> I64) -> I64 -> I64
pick fs x = case fs of
  Nil -> x
  Cons f rest -> pick rest (f x)

firsts: List (Int -> Option Int) -> Int
firsts fs = case fs of
  Nil -> 0
  Cons f rest -> case f 5 of
    Some n -> n
    None -> 1

main: Int
main =
  let bits = pick (reverse [reverse-bits-i64, swap-bytes-i64, reverse-bits-i64, swap-bytes-i64]) 5 in
  if bits == 5 then firsts (reverse [Some, \\x -> None]) + length (map Some [1, 2]) else 99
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

/// Static storage an LLVM module names but does not define: closure and
/// constructor block storage (`#h`) and static dictionaries (`.dict`).
/// That storage is `internal` in whichever object defines it, so a module
/// may only name the storage it defines itself.
fn foreign_storage(ir: &str) -> BTreeSet<String> {
    let mut defined = BTreeSet::new();
    let mut named = BTreeSet::new();
    for line in ir.lines() {
        if let Some(rest) = line.strip_prefix("@\"") {
            if let Some(end) = rest.find('"') {
                defined.insert(rest[..end].to_string());
            }
        }
        let mut from = 0;
        while let Some(at) = line[from..].find("@\"") {
            let start = from + at + 2;
            let Some(len) = line[start..].find('"') else { break };
            let symbol = &line[start..start + len];
            if symbol.ends_with("#h") || symbol.contains(".dict") {
                named.insert(symbol.to_string());
            }
            from = start + len + 1;
        }
    }
    named.difference(&defined).cloned().collect()
}

/// The `object-closure` accessors an LLVM module calls that neither it,
/// the base object, nor any linked instantiation object defines. Every unit
/// kind an object exports (function, `prim`, foreign import, dictionary
/// factory, constructor) publishes its closure through that accessor.
fn unresolved_accessors(ir: &str, base_ir: &str, cache: &Path) -> BTreeSet<String> {
    let defined_in = |text: &str| -> BTreeSet<String> {
        text.lines()
            .filter(|l| l.starts_with("define "))
            .filter_map(|l| {
                let at = l.find("@\"")? + 2;
                let end = l[at..].find('"')?;
                Some(l[at..at + end].to_string())
            })
            .filter(|s| s.ends_with(".object-closure"))
            .collect()
    };
    let mut defined: BTreeSet<String> = defined_in(ir).union(&defined_in(base_ir)).cloned().collect();
    if let Ok(entries) = std::fs::read_dir(cache.join("instantiation")) {
        for entry in entries.flatten() {
            let inst_ll = entry.path().join("instantiation.ll");
            if let Ok(text) = std::fs::read_to_string(inst_ll) {
                defined.extend(defined_in(&text));
            }
        }
    }
    let mut called = BTreeSet::new();
    for line in ir.lines().filter(|l| !l.starts_with("declare ") && !l.starts_with("define ")) {
        let mut from = 0;
        while let Some(at) = line[from..].find("@\"") {
            let start = from + at + 2;
            let Some(len) = line[start..].find('"') else { break };
            let symbol = &line[start..start + len];
            if symbol.ends_with(".object-closure") {
                called.insert(symbol.to_string());
            }
            from = start + len + 1;
        }
    }
    called.difference(&defined).cloned().collect()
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
fn agrees_with_the_closed_program(source: &str) -> (Outcome, String) {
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
        return (closed, String::new());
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
    let foreign = foreign_storage(&ir);
    assert!(foreign.is_empty(), "the linked module names storage it does not define: {foreign:?}");
    let base_ir = std::fs::read_to_string(dir.join("base.ll")).unwrap();
    let unresolved = unresolved_accessors(&ir, &base_ir, cache);
    assert!(unresolved.is_empty(), "accessors neither the module, base.o, nor instantiations define: {unresolved:?}");
    for exe in ["closed", "linked"] {
        let status = Command::new(project.path().join(exe)).status().unwrap();
        assert_eq!(status.code(), closed.code, "{exe}");
    }
    (closed, ir)
}

#[test]
fn relocated_base_checks_and_links_without_sources_or_snapshots() {
    let (built, _) = artifact(shared_cache(), &base_dir());
    let install = tempfile::tempdir().unwrap();
    let base = install.path();
    std::fs::create_dir(base.join("build")).unwrap();
    for file in ["base.o", "build/package.cpk"] {
        std::fs::copy(built.join(file), base.join(file)).unwrap();
    }
    let project = Project::new(LISTS);
    let cache = tempfile::tempdir().unwrap();
    let invoke = |args: &[&str]| {
        let mut cmd = cinch(project.path(), cache.path(), base, args);
        cmd.env_remove("CINCH_STDLIB")
            .env_remove("CINCH_NO_QUERY_CACHE").env("CINCH_DEBUG_QUERY_CACHE", "1")
            .env("CINCH_STORE", cache.path().join("store"));
        outcome(cmd.output().expect("run consumer"))
    };
    for args in [&["check", "Main.cinch"][..], &["build", "Main.cinch", "-o", "app"]] {
        let (result, notes) = invoke(args);
        assert_eq!(result.code, Some(0), "{}", result.stderr);
        assert!(notes.iter().any(|line| line.starts_with("imported ") && line.contains("package.cpk")), "{notes:?}");
    }
    let provided = ir_definitions(&std::fs::read_to_string(built.join("base.ll")).unwrap());
    let consumer = ir_definitions(&std::fs::read_to_string(project.path().join("app.ll")).unwrap());
    let duplicates = consumer.intersection(&provided).collect::<Vec<_>>();
    assert!(duplicates.is_empty(), "base entries emitted again: {duplicates:?}");
    let app = project.path().join("app");
    assert_eq!(Command::new(&app).status().unwrap().code(), Some(27));
    let build = ["build", "Main.cinch", "-o", "app"];
    for hit in ["up-to-date", "ir-only"] {
        if hit == "ir-only" {
            std::fs::remove_file(&app).unwrap();
        }
        let (result, _) = invoke(&build);
        assert_eq!(result.code, Some(0), "{}", result.stderr);
        assert!(result.stderr.contains(&format!("query-cache hit ({hit})")), "{}", result.stderr);
        assert_eq!(Command::new(&app).status().unwrap().code(), Some(27));
    }

    for args in [&["base-artifact"][..], &["base-artifact", "--out", "duplicate"]] {
        let (result, _) = invoke(args);
        assert_eq!(result.code, Some(1), "{result:?}");
        assert!(result.stderr.contains("requires a source package"), "{}", result.stderr);
    }
    assert!(!project.path().join("duplicate").exists());

    // A previously linked executable cannot excuse a damaged install.
    std::fs::write(base.join("base.o"), b"wrong object").unwrap();
    for args in [&build[..], &["check", "Main.cinch"], &["pkg", "info", "stdlib"]] {
        let (result, _) = invoke(args);
        assert_eq!(result.code, Some(1), "{result:?}");
        assert!(result.stderr.contains("object content hash"), "{}", result.stderr);
        assert!(!result.stderr.contains("query-cache hit"), "{}", result.stderr);
    }
}

#[test]
fn base_instances_and_meta_reflection_run_against_the_artifact() {
    assert_eq!(agrees_with_the_closed_program(RICH).0.code, Some(42));
}

#[test]
fn generic_base_functions_and_refinements_run_against_the_artifact() {
    assert_eq!(agrees_with_the_closed_program(LISTS).0.code, Some(27));
}

/// A program that value-specialises base functions the artifact defines
/// (a known function passed to `map` and `foldr`): the specialisations are
/// the program's own units, defined privately with every entry point its
/// calls use, and the program links and runs.
const SPECIALISED: &str = "\
import data/list

step: List Int -> Int
step xs = foldr (\\a acc -> a + acc) 0 (map (\\x -> x * 2) xs)

main: Int
main = step [1, 2, 3, 4, 5, 6, 7, 8, 9, 10] - 80
";

#[test]
fn a_program_s_specialisations_of_artifact_units_are_its_own() {
    let (ran, ir) = agrees_with_the_closed_program(SPECIALISED);
    assert_eq!(ran.code, Some(30));
    assert!(ir.contains("@\"data/list.map@") && !defines_privately(&ir, "data/list.map@TT"),
        "generic base functions are instantiated from templates rather than copied into the program");
}

#[test]
fn diagnostics_do_not_depend_on_the_artifact() {
    let (refused, _) = agrees_with_the_closed_program(BROKEN);
    assert_eq!(refused.code, Some(1));
    assert!(refused.stderr.contains("type mismatch") || refused.stderr.contains("expected"), "{}", refused.stderr);
}

/// Whether `ir` defines `symbol` with internal linkage (a private copy).
fn defines_privately(ir: &str, symbol: &str) -> bool {
    let quoted = format!("@\"{symbol}\"(");
    ir.lines().any(|l| l.starts_with("define internal") && l.contains(&quoted))
}

#[test]
fn a_quoted_base_dictionary_links_through_its_accessor() {
    let (ran, ir) = agrees_with_the_closed_program(QUOTED_DICTIONARY);
    assert_eq!(ran.code, Some(42), "{}", ran.stderr);
    assert!(calls_accessor(&ir, "data/int.Add_Int.mk"), "the quoted factory links through its accessor");
}

#[test]
fn quoted_base_functions_link_through_their_accessors() {
    let (ran, ir) = agrees_with_the_closed_program(QUOTED_FUNCTIONS);
    assert_eq!(ran.code, Some(42), "{}", ran.stderr);
    assert!(
        calls_accessor(&ir, "data/list.length@T") && calls_accessor(&ir, "data/list.reverse@T"),
        "quoted base functions link through their object-closure accessors"
    );
}

#[test]
fn program_specialisations_and_lambda_set_constructors_link_against_the_artifact() {
    let (ran, ir) = agrees_with_the_closed_program(PROGRAM_KINDS);
    assert_eq!(ran.code, Some(19), "{}", ran.stderr);
    assert!(
        ir.contains("@\"data/list.foldr@") && ir.contains("@\"data/list.map@") && ir.contains("@\"data/list.Eq_List"),
        "polymorphic base functions and base instance dictionaries link against the artifact"
    );
}

/// Whether `ir` calls the `object-closure` accessor of `unit`.
fn calls_accessor(ir: &str, unit: &str) -> bool {
    ir.contains(&format!("call i64 @\"{unit}.object-closure\"()"))
}

#[test]
fn a_base_foreign_import_taken_as_a_value_links_through_its_accessor() {
    let (ran, ir) = agrees_with_the_closed_program(FOREIGN_VALUE);
    assert_eq!(ran.code, Some(0), "{}", ran.stderr);
    assert!(calls_accessor(&ir, "effect/fs.fs-list"), "the base wrapper is reached as a value");
    let (dir, _) = artifact(shared_cache(), &base_dir());
    let base_ir = std::fs::read_to_string(dir.join("base.ll")).unwrap();
    assert!(base_ir.contains("define i64 @\"effect/fs.buf-new.object-closure\"()"),
        "base.o defines the foreign import's object-closure accessor");
}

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
fn a_proof_reaching_base_primitives_agrees_with_the_closed_program() {
    assert_eq!(agrees_with_the_closed_program(PRIM_PROOF).0.code, Some(42));
    let refuted = PRIM_PROOF.replace("  Eq (bump x) 255\n", "  Eq (bump x) 0\n");
    assert_ne!(refuted, PRIM_PROOF);
    let cache = shared_cache();
    let _ = artifact(cache, &base_dir());
    let project = Project::new(&refuted);
    let (closed, _) = outcome(
        cinch(project.path(), cache, &base_dir(), &["run", "Main.cinch"])
            .env("CINCH_BASE_ARTIFACT", "0")
            .output()
            .unwrap(),
    );
    let (linked, _) = outcome(
        cinch(project.path(), cache, &base_dir(), &["run", "Main.cinch"])
            .output()
            .unwrap(),
    );
    assert_eq!(closed.code, Some(1), "{}", closed.stderr);
    assert_eq!(linked.code, Some(1), "{}", linked.stderr);
    for (label, err) in [("closed", &closed.stderr), ("linked", &linked.stderr)] {
        assert!(
            err.contains("Disproved")
                && err.contains("255 (0xff : u64)")
                && err.contains("falsified (evaluator confirmed: true)"),
            "{label}: {err}"
        );
    }
}

#[test]
fn a_module_named_like_a_base_module_agrees_with_the_closed_program() {
    let cache = shared_cache();
    let _ = artifact(cache, &base_dir());
    let project = tempfile::tempdir().expect("project dir");
    std::fs::create_dir_all(project.path().join("app")).unwrap();
    std::fs::write(
        project.path().join("package.toml"),
        "schema = 2\nname = \"acme/shadow-name\"\nversion = \"0.1.0\"\n\n\
         modules = [{ path = \"app/show.cinch\" }, { path = \"main.cinch\" }]\n",
    )
    .unwrap();
    std::fs::write(
        project.path().join("app/show.cinch"),
        "import text/show (Show, show)\nexport loud\nloud: Int -> String\nloud n = show (n + 1)\n",
    )
    .unwrap();
    std::fs::write(
        project.path().join("main.cinch"),
        "import data/wide\nimport text/show (Show, show)\nimport app/show (loud)\nmain: Int\nmain = if loud 7 == \"8\" && show 8 == \"8\" then 42 else 1\n",
    )
    .unwrap();
    let (closed, _) = outcome(cinch(project.path(), cache, &base_dir(), &["run", "main.cinch"]).env("CINCH_BASE_ARTIFACT", "0").output().unwrap());
    let (linked, notes) = outcome(cinch(project.path(), cache, &base_dir(), &["run", "main.cinch"]).output().unwrap());
    assert_eq!(linked.code, Some(42), "{}", linked.stderr);
    assert_eq!(linked, closed);
    assert!(notes.iter().any(|n| n.starts_with("hit ")), "{notes:?}");
}

#[test]
fn base_prims_and_constructors_taken_as_values_link_through_their_accessors() {
    let (ran, ir) = agrees_with_the_closed_program(PRIM_AND_CONSTRUCTOR_VALUES);
    assert_eq!(ran.code, Some(3), "{}", ran.stderr);
    assert!(calls_accessor(&ir, "prim/machine.reverse-bits-i64"), "a base prim is reached as a value");
    assert!(
        ir.lines().any(|l| l.contains("call i64 @\"data/core.Some") && l.contains(".object-closure\"()")),
        "a base constructor is reached as a value"
    );
}
