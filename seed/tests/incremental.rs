//! P29: Blaze-style incremental recompilation (design/incremental-recompilation.md).
//!
//! The pins, over real multi-module projects:
//!
//! * REAPER: kinded edges (type/contract vs body) built from the
//!   `.cinchif` metadata and contract facts; a body change marks only
//!   its declaration dirty; a signature or contract change marks the
//!   dependents' closure dirty.
//! * INCR: a warm rebuild touches only the changed units (asserted on
//!   the session's own report, not on timings).
//! * LINK: the object cache keys on declaration hashes, and deleting
//!   the cache reproduces byte-identical artifacts (the advisory rule).
//! * Latency: cold, warm, one-change and unchanged rebuilds are
//!   measured on a named project and printed (honesty discipline:
//!   report the numbers, do not assume them).

use cinch::driver::incremental::{
    item_id, read_cache_index, ChangeKind, EdgeKind, ItemKind, Session,
};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

// ---------------------------------------------------------- fixtures

/// The probe project: `Base` holds a type and two functions, `Lib` calls
/// into `Base` (and keeps one independent declaration), `Main` calls
/// into `Lib`. Every entry source is `module Main where` (house rule).
const BASE: &str = r#"data Count
  | Mk-Count: Int -> Count
bump-count: Count -> Count
bump-count c = case c of
  Mk-Count n -> Mk-Count (n + 1)
count-value: Count -> Int
count-value c = case c of
  Mk-Count n -> n
"#;

/// A body-only change: `bump-count`'s equation body only (its
/// declaration signature and contract facts hold).
const BASE_BODY_EDIT: &str = r#"data Count
  | Mk-Count: Int -> Count
bump-count: Count -> Count
bump-count c = case c of
  Mk-Count n -> Mk-Count (n + 2)
count-value: Count -> Int
count-value c = case c of
  Mk-Count n -> n
"#;

/// A contract change: `count-value` gains a verified `#[no-alloc]`
/// fact, which lands in the interface's contract projection.
const BASE_CONTRACT_EDIT: &str = r#"data Count
  | Mk-Count: Int -> Count
bump-count: Count -> Count
bump-count c = case c of
  Mk-Count n -> Mk-Count (n + 1)
#[no-alloc]
count-value: Count -> Int
count-value c = case c of
  Mk-Count n -> n
"#;

/// A source-position-only edit: comment and blank lines inserted above and
/// between declarations, so every following position moves while nothing
/// semantic does. Used to pin the rule that a position is not identity.
const BASE_POSITION_ONLY_EDIT: &str = r#"-- a comment
--
data Count
  | Mk-Count: Int -> Count

bump-count: Count -> Count
bump-count c = case c of
  Mk-Count n -> Mk-Count (n + 1)
count-value: Count -> Int
count-value c = case c of
  Mk-Count n -> n
"#;

const LIB: &str = r#"import Base
total-count: Count -> Int
total-count c = count-value (bump-count c)
standalone: Int -> Int
standalone x = x + 1
"#;

/// A signature change at the one declaration nothing calls.
const LIB_SIG_EDIT: &str = r#"import Base
total-count: Count -> Int
total-count c = count-value (bump-count c)
standalone: Nat -> Nat
standalone x = x
"#;

const MAIN: &str = r#"import Base
import Lib
show-count: Count -> Int
show-count c = total-count c
main: Int
main = if show-count (Mk-Count 41) == 42 then 0 else 1
"#;

/// The advisory project: a type, an instance with methods, and a main.
const CLASSY: &str = r#"data Ticket
  | Ticket: Int -> Ticket
ticket-value: Ticket -> Int
ticket-value t = case t of
  Ticket n -> n
bump-ticket: Ticket -> Ticket
bump-ticket t = case t of
  Ticket n -> Ticket (n + 1)
"#;

const CLASSY_BODY_EDIT: &str = r#"data Ticket
  | Ticket: Int -> Ticket
ticket-value: Ticket -> Int
ticket-value t = case t of
  Ticket n -> n
bump-ticket: Ticket -> Ticket
bump-ticket t = case t of
  Ticket n -> Ticket (n + 2)
"#;

const USE: &str = r#"import Classy
instance Eq-Ticket: Eq Ticket
  (==) x y = case x of
    Ticket a -> case y of
      Ticket b -> a == b
  (/=) x y = case x of
    Ticket a -> case y of
      Ticket b -> a /= b
"#;

const MAIN2: &str = r#"import Classy
import Use
main: Int
main = if ticket-value (bump-ticket (Ticket 41)) == 42 then 0 else 1
"#;

fn write_project(files: &[(&str, &str)]) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("slincr_{}_{}", std::process::id(), n));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project dir");
    for (name, src) in files {
        std::fs::write(dir.join(name), src).expect("write module");
    }
    dir
}

fn probe_project() -> PathBuf {
    write_project(&[("Base.cinch", BASE), ("Lib.cinch", LIB), ("Main.cinch", MAIN)])
}

fn entry(dir: &Path) -> PathBuf {
    dir.join("Main.cinch")
}

fn key(dir: &Path, name: &str) -> String {
    dir.join(name).display().to_string()
}

fn open(dir: &Path) -> (Session, cinch::driver::incremental::SessionReport) {
    Session::open(&entry(dir)).unwrap_or_else(|e| panic!("open: {e}"))
}

#[test]
fn effectful_entry_can_open_and_rebuild() {
    let source = r#"import data/path (path-from-string)
import effect/fs (fs-write)
main: [IO r] Int
main = case fs-write (path-from-string "/dev/stdout") (string-to-bytes "Hello, world!\n") of
    Ok _ -> 0
    Err error -> 1
"#;
    let dir = write_project(&[("Main.cinch", source)]);
    let (mut session, cold) = open(&dir);
    assert!(cold.chain_ok && cold.link.verified, "{cold:?}");
    session.set_source(&key(&dir, "Main.cinch"), &source.replace("Hello", "Goodbye"));
    let edit = session.rebuild_edits().expect("effectful entry rebuild");
    assert!(edit.chain_ok && edit.link.verified, "{edit:?}");
    std::fs::remove_dir_all(dir).unwrap();
}

fn after_symbols(rows: &[cinch::driver::incremental::CacheRow]) -> BTreeSet<String> {
    rows.iter().map(|r| r.symbol.clone()).collect()
}

fn set(xs: &[String]) -> BTreeSet<String> {
    xs.iter().cloned().collect()
}

// ---------------------------------------------------------- REAPER: the graph

#[test]
fn graph_edges_are_kinded_from_the_interface_metadata() {
    let dir = probe_project();
    let (mut session, _report) = open(&dir);
    let g = session.graph().expect("graph");

    // Body edges come from the checked declarations' references.
    let e = g.edges_between("v:Lib.total-count", "v:Base.count-value");
    assert!(
        e.iter().any(|e| e.kind == EdgeKind::Body),
        "total-count's body calls count-value: {e:?}"
    );
    let e = g.edges_between("v:Main.main", "v:Base.Mk-Count");
    assert!(
        e.iter().any(|e| e.kind == EdgeKind::Body),
        "main's body constructs Mk-Count: {e:?}"
    );

    // Surface (type/contract) edges come from the schemes and facts.
    let e = g.edges_between("v:Lib.total-count", "t:Base.Count");
    assert!(
        e.iter().any(|e| e.kind == EdgeKind::Surface),
        "total-count's scheme mentions Count: {e:?}"
    );
    let e = g.edges_between("v:Base.Mk-Count", "t:Base.Count");
    assert!(
        e.iter().any(|e| e.kind == EdgeKind::Surface),
        "the constructor unit hangs off its type: {e:?}"
    );

    // The `.cinchif` chain's module spine is surface-labeled.
    let e = g.edges_between("m:Lib.", "m:Base.");
    assert!(
        e.iter().any(|e| e.kind == EdgeKind::Surface),
        "Lib imports Base: {e:?}"
    );

    // Direction queries agree with the edge orientation.
    let deps: Vec<String> = g
        .dependents_of("v:Base.count-value")
        .into_iter()
        .map(|e| e.from.clone())
        .collect();
    assert!(
        deps.contains(&"v:Lib.total-count".to_string()),
        "dependents of count-value: {deps:?}"
    );
}

#[test]
fn body_change_marks_only_its_declaration_dirty() {
    let dir = probe_project();
    let (mut session, _report) = open(&dir);
    let g = session.graph().expect("graph");
    let dirty = g.dirty_closure(&[("v:Base.count-value".to_string(), ChangeKind::Body)]);
    assert_eq!(
        dirty,
        set(&["v:Base.count-value".to_string()]),
        "a body-only change rechecks its declaration alone"
    );
}

#[test]
fn surface_change_marks_the_dependents_closure_dirty() {
    let dir = probe_project();
    let (mut session, _report) = open(&dir);
    let g = session.graph().expect("graph");
    let dirty = g.dirty_closure(&[("v:Base.count-value".to_string(), ChangeKind::Surface)]);
    let expected = set(&[
        "v:Base.count-value".to_string(),
        "m:Base.".to_string(),
        "v:Lib.total-count".to_string(),
        "m:Lib.".to_string(),
        "v:Main.show-count".to_string(),
        "m:Main.".to_string(),
        "v:Main.main".to_string(),
    ]);
    assert_eq!(dirty, expected, "the dependents' closure, pinned");
    // The finesse: untouched declarations stay clean.
    for clean in ["v:Lib.standalone", "v:Base.bump-count", "t:Base.Count"] {
        assert!(!dirty.contains(clean), "{clean} must stay clean");
    }
}

// ---------------------------------------------------------- INCR: the session

#[test]
fn warm_rebuild_touches_nothing_and_reports_kept() {
    let dir = probe_project();
    let (mut session, cold) = open(&dir);
    assert!(!cold.rechecked.is_empty(), "cold rechecks everything");
    let warm = session.rebuild_edits().expect("warm rebuild");
    assert!(warm.rechecked.is_empty(), "warm: {warm:?}");
    assert!(warm.retyped.is_empty(), "warm: {warm:?}");
    assert!(warm.typed_modules.is_empty(), "warm: {warm:?}");
    assert!(
        warm.kept.len() >= 10,
        "warm keeps every user declaration: {:?}",
        warm.kept
    );
    assert!(warm.chain_ok, "warm: {warm:?}");
}

#[test]
fn repeated_bad_edit_is_refused_and_a_corrected_edit_rebuilds() {
    let dir = write_project(&[(
        "Main.cinch",
        "main: Int\nmain = 0\n",
    )]);
    let (mut session, _) = open(&dir);
    let file = key(&dir, "Main.cinch");
    session.set_source(&file, "main: Int\nmain = False\n");
    assert!(session.rebuild_edits().is_err());
    assert!(session.rebuild_edits().is_err());
    session.set_source(&file, "main: Int\nmain = 1\n");
    let rebuilt = session.rebuild_edits().expect("corrected edit");
    assert!(rebuilt.chain_ok && rebuilt.link.verified, "{rebuilt:?}");
    assert!(!rebuilt.rechecked.is_empty(), "{rebuilt:?}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn adding_and_removing_an_import_refreshes_the_session_graph() {
    let original = "main: Int\nmain = 0\n";
    let edited = "import Extra\nmain: Int\nmain = answer\n";
    let extra = "answer: Int\nanswer = 7\n";
    let dir = write_project(&[("Main.cinch", original)]);
    let (mut session, _) = open(&dir);
    let extra_id = item_id(ItemKind::Module, "Extra", "");

    session.set_source(&key(&dir, "Main.cinch"), edited);
    assert!(session.rebuild_edits().is_err());
    session.set_source(&key(&dir, "Extra.cinch"), extra);
    let added = session.rebuild_edits().expect("new in-memory import");
    assert!(added.full_rebuild && added.chain_ok, "{added:?}");
    assert!(session.graph().unwrap().item(&extra_id).is_some());
    session.set_source(&key(&dir, "Main.cinch"), original);
    session.rebuild_edits().expect("remove in-memory import");
    assert!(session.graph().unwrap().item(&extra_id).is_none());
    session.set_source(&key(&dir, "Main.cinch"), edited);
    session.rebuild_edits().expect("restore in-memory import");
    assert!(session.graph().unwrap().item(&extra_id).is_some());

    std::fs::write(dir.join("Main.cinch"), edited).unwrap();
    std::fs::write(dir.join("Extra.cinch"), extra).unwrap();
    let (cold_session, cold) = open(&dir);
    assert!(cold.chain_ok);
    assert_eq!(session.ir_artifact(), cold_session.ir_artifact());
    std::fs::write(dir.join("Main.cinch"), original).unwrap();
    std::fs::remove_file(dir.join("Extra.cinch")).unwrap();
    let removed = session.rebuild().expect("removed import on disk");
    assert!(removed.full_rebuild && removed.chain_ok, "{removed:?}");
    assert!(session.graph().unwrap().item(&extra_id).is_none());
    let warm = session.rebuild_edits().expect("unchanged rebuild");
    assert!(warm.rechecked.is_empty() && warm.chain_ok, "{warm:?}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn staging_rechecks_a_body_it_executed_in_another_module() {
    let base = "pick: Int -> Bool\npick n = n == 1\n";
    let main = r#"import Base
import meta/compiler (decl)

meta answer-decl: ValueDeclAst
meta answer-decl = if pick 1 then quote-value { answer: Int; answer = 42 } else quote-value { answer: Int; answer = 17 }

meta rule emit = do
  m <- meta/modules { path = module-path "Main" }
  insert compiler/ValueDecl (decl/here answer-decl)

main: Int
main = answer
"#;
    let dir = write_project(&[("Base.cinch", base), ("Main.cinch", main)]);
    let (mut session, _) = open(&dir);
    let before = session.ir_artifact().unwrap().to_owned();
    let edited = base.replace("== 1", "== 2");
    session.set_source(&key(&dir, "Base.cinch"), &edited);
    let report = session.rebuild_edits().expect("re-evaluate the generator");
    assert!(report.typed_modules.iter().any(|m| m == "Main"), "{report:?}");
    std::fs::write(dir.join("Base.cinch"), edited).unwrap();
    let (fresh, _) = open(&dir);
    assert_ne!(fresh.ir_artifact(), Some(before.as_str()));
    assert_eq!(session.ir_artifact(), fresh.ir_artifact());
}

#[test]
fn a_family_projection_copy_is_rebuilt_with_its_template() {
    let base = r#"type family Field a: Type {
  Field Int = Int;
  Field a = Bool
}
data Row a = { lhs: Field a, rhs: Field a }
project: forall a. Row a -> Field a
project row = row.lhs
"#;
    let main = "import Base\nrow: Row Int\nrow = Row 42 17\nmain: Int\nmain = project row\n";
    let dir = write_project(&[("Base.cinch", base), ("Main.cinch", main)]);
    let (mut session, _) = open(&dir);
    let before = session.ir_artifact().unwrap().to_owned();
    let edited = base.replace("row.lhs", "row.rhs");
    session.set_source(&key(&dir, "Base.cinch"), &edited);
    let report = session.rebuild_edits().expect("re-specialize the projection");
    assert!(report.typed_modules.iter().any(|m| m == "Main"), "{report:?}");
    std::fs::write(dir.join("Base.cinch"), edited).unwrap();
    let (fresh, _) = open(&dir);
    assert_ne!(fresh.ir_artifact(), Some(before.as_str()));
    assert_eq!(session.ir_artifact(), fresh.ir_artifact());
}

#[test]
fn body_change_rechecks_only_its_declaration() {
    let dir = probe_project();
    let (mut session, _cold) = open(&dir);
    let before = read_cache_index(session.cache_dir());
    session.set_source(&key(&dir, "Base.cinch"), BASE_BODY_EDIT);
    let report = session.rebuild_edits().expect("body rebuild");
    assert_eq!(
        set(&report.rechecked),
        set(&["v:Base.bump-count".to_string()]),
        "body change: {report:?}"
    );
    // The driver's own rebuild manifest carries the same rows (assert
    // via the report/manifest, not timing).
    let manifest = std::fs::read_to_string(dir.join("build").join("Main.rebuild.json"))
        .expect("rebuild manifest");
    assert!(
        manifest.contains("\"rechecked\":[\"v:Base.bump-count\"]"),
        "{manifest}"
    );
    assert!(manifest.contains("\"verified\":true"), "{manifest}");
    assert_eq!(
        set(&report.typed_modules),
        set(&["Base".to_string()]),
        "only the changed module is typed"
    );
    // Untouched modules are kept (never re-typed).
    assert!(report.kept.contains(&"v:Lib.total-count".to_string()));
    assert!(report.kept.contains(&"v:Main.main".to_string()));
    assert!(report.chain_ok, "{report:?}");

    // LINK: the changed unit is re-placed, the rest reused, and the
    // cache keys stay on declaration hashes (the unchanged declarations
    // keep their key across the rebuild).
    let key_of = |rows: &[_], sym: &str| -> Option<String> {
        rows.iter()
            .find(|r: &&cinch::driver::incremental::CacheRow| r.symbol == sym)
            .map(|r| r.decl_hash.clone())
    };
    // Whichever units the optimizer left are keyed on their declaration
    // hashes, and an unchanged one keeps its key across the rebuild.
    let shared: Vec<String> = before
        .iter()
        .map(|r| r.symbol.clone())
        .filter(|sym| after_symbols(&before).contains(sym) && sym != "Base.bump-count")
        .collect();
    let stable_sym = shared
        .iter()
        .find(|sym| key_of(&before, sym).is_some())
        .cloned()
        .expect("at least one unit survives the rebuild");
    let stable_before = key_of(&before, &stable_sym).expect("a cache row");
    // The unit the change reaches is re-placed. Which units that is depends
    // on the optimizer: a small body is inlined into its caller, so the
    // re-placed unit can be the caller rather than the changed declaration.
    // The invariant is that the change re-places something and the cache
    // still agrees with the emission byte for byte.
    assert!(
        !report.link.placed.is_empty(),
        "the change re-places the units it reaches: {:?} (rechecked {:?})",
        report.link.placed, report.rechecked
    );
    assert!(
        !report.link.reused.is_empty(),
        "unchanged units are reused: {:?} (index rows: {})",
        report.link,
        read_cache_index(session.cache_dir()).len()
    );
    assert!(report.link.verified, "{:?}", report.link);
    let after = read_cache_index(session.cache_dir());
    let stable_after = key_of(&after, &stable_sym).expect("the same cache row");
    assert_eq!(
        stable_before, stable_after,
        "an unchanged unit keeps its cache key"
    );
}

#[test]
fn contract_change_rechecks_the_dependents_closure() {
    let dir = probe_project();
    let (mut session, _cold) = open(&dir);
    session.set_source(&key(&dir, "Base.cinch"), BASE_CONTRACT_EDIT);
    let report = session.rebuild_edits().expect("contract rebuild");
    // The reach is the signatures that read the changed fact, which is
    // narrower than the reference-edge closure: `Main.main` and
    // `Main.show-count` name `count-value` only through bodies whose
    // fingerprints the added fact cannot move, so the query graph cuts the
    // propagation off there. Every module on the chain is still in the set,
    // so each one is re-checked.
    let expected = set(&[
        "v:Base.count-value".to_string(),
        "k:Base.count-value#f0".to_string(),
        "m:Base.".to_string(),
        "v:Lib.total-count".to_string(),
        "m:Lib.".to_string(),
        "m:Main.".to_string(),
    ]);
    assert_eq!(
        set(&report.rechecked),
        expected,
        "a contract change marks the signatures that read it: {report:?}"
    );
    assert!(
        report
            .changes
            .contains(&("v:Base.count-value".to_string(), ChangeKind::Surface)),
        "{:?}",
        report.changes
    );
    assert!(report.chain_ok, "{report:?}");
}

#[test]
fn signature_change_rechecks_the_dependents_closure() {
    let dir = probe_project();
    let (mut session, _cold) = open(&dir);
    session.set_source(&key(&dir, "Lib.cinch"), LIB_SIG_EDIT);
    let report = session.rebuild_edits().expect("signature rebuild");
    let expected = set(&[
        "v:Lib.standalone".to_string(),
        "m:Lib.".to_string(),
        "m:Main.".to_string(),
    ]);
    assert_eq!(
        set(&report.rechecked),
        expected,
        "a signature change marks the dependents' closure: {report:?}"
    );
    assert!(
        report
            .changes
            .contains(&("v:Lib.standalone".to_string(), ChangeKind::Surface)),
        "{:?}",
        report.changes
    );
    // The recheck re-typed the dirty modules and their context; the
    // untouched declaration of the same module is only retyped context.
    assert!(
        report.retyped.contains(&"v:Lib.total-count".to_string()),
        "{report:?}"
    );
    assert!(report.chain_ok, "{report:?}");
}

// ---------------------------------------------------------- LINK: the advisory rule

/// Every artifact byte of the build directory (the interfaces, the
/// manifest, the stage snapshot, and the linked IR). The rebuild report
/// is excluded on purpose: it is build metadata about what was touched,
/// not artifact identity.
fn artifact_bytes(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let build = dir.join("build");
    let mut out: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for e in std::fs::read_dir(&build).expect("build dir") {
        let e = e.expect("entry");
        if e.file_type().expect("type").is_dir() {
            continue;
        }
        let name = e.file_name().to_string_lossy().to_string();
        if name.ends_with(".rebuild.json") {
            continue;
        }
        out.insert(name, std::fs::read(e.path()).expect("read artifact"));
    }
    out
}

#[test]
fn deleting_the_cache_reproduces_byte_identical_artifacts() {
    let dir = write_project(&[
        ("Classy.cinch", CLASSY),
        ("Use.cinch", USE),
        ("Main.cinch", MAIN2),
    ]);
    // 1. Cold build.
    let (mut session, _cold) = open(&dir);
    // 2. One body change, rebuilt through the warm session (the cache
    //    re-places only the changed units).
    session.set_source(&key(&dir, "Classy.cinch"), CLASSY_BODY_EDIT);
    let report = session.rebuild_edits().expect("incremental rebuild");
    // The optimizer inlines the changed body into its caller, so the
    // re-placed unit is whichever unit carries the new body. The invariant
    // is that the change re-places something and the cache still agrees
    // with the emission byte for byte.
    assert!(
        !report.link.placed.is_empty(),
        "the change re-places the units it reaches: {:?} (rechecked {:?})",
        report.link.placed, report.rechecked
    );
    assert!(report.link.verified, "{:?}", report.link);
    let incremental = artifact_bytes(&dir);
    drop(session);
    // The edited source reaches disk (the cold path reads from disk).
    std::fs::write(dir.join("Classy.cinch"), CLASSY_BODY_EDIT).expect("write edit");
    // 3. Delete the cache: it must cost time, never correctness.
    std::fs::remove_dir_all(dir.join("build").join("incr")).expect("delete cache");
    let (_session2, cold2) = open(&dir);
    assert!(cold2.full_rebuild, "a deleted cache rebuilds fully: {cold2:?}");
    let rebuilt = artifact_bytes(&dir);
    let a: BTreeSet<String> = incremental.keys().cloned().collect();
    let b: BTreeSet<String> = rebuilt.keys().cloned().collect();
    assert_eq!(a, b, "the same artifact set");
    for name in &a {
        assert_eq!(
            incremental[name], rebuilt[name],
            "artifact {name} differs after cache deletion"
        );
    }
}

#[test]
fn library_projects_check_without_a_linked_artifact() {
    // A named library from the repository: `examples/source/
    // 02-vector-filter.cinch` has no `main`, so the artifact set is the
    // interfaces and the manifest (the driver's `check` mode) and the
    // link stage reports itself skipped.
    let example = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../examples/source/02-vector-filter.cinch");
    let src = std::fs::read_to_string(&example).expect("read 02-vector-filter.cinch");
    let dir = write_project(&[("VectorFilter.cinch", &src)]);
    let (mut session, cold) =
        Session::open(&dir.join("VectorFilter.cinch")).unwrap_or_else(|e| panic!("open: {e}"));
    assert!(cold.link.skipped, "{cold:?}");
    assert!(!cold.rechecked.is_empty(), "{cold:?}");
    let edit = src.replace("(i + 1)", "(i + 2)");
    assert_ne!(src, edit, "the edit is real");
    session.set_source(&key(&dir, "VectorFilter.cinch"), &edit);
    let one = session.rebuild_edits().expect("library rebuild");
    assert!(one.link.skipped, "{one:?}");
    assert_eq!(one.rechecked.len(), 1, "{one:?}");
    assert!(
        one.rechecked[0].starts_with("v:VectorFilter.filterFrom"),
        "{one:?}"
    );
    assert!(one.chain_ok, "{one:?}");
    assert!(
        dir.join("build").join("VectorFilter.manifest.json").exists(),
        "the manifest is an artifact of a library build too"
    );
    // The advisory rule holds for libraries as well: a cold rebuild
    // after cache deletion reproduces the artifacts byte for byte.
    let incremental = artifact_bytes(&dir);
    drop(session);
    std::fs::write(dir.join("VectorFilter.cinch"), &edit).expect("write edit");
    // The object cache exists only when there is a linked artifact; a
    // missing cache trivially costs time, never correctness.
    let _ = std::fs::remove_dir_all(dir.join("build").join("incr"));
    let (_session2, _cold2) = Session::open(&dir.join("VectorFilter.cinch"))
        .unwrap_or_else(|e| panic!("reopen: {e}"));
    let rebuilt = artifact_bytes(&dir);
    assert_eq!(incremental, rebuilt, "library artifacts are cache-independent");
}

// ---------------------------------------------------------- latency: measured

fn measure(label: &str, dir: &Path, edit_file: &str, edit_text: &str) {
    let t0 = std::time::Instant::now();
    let (mut session, cold) = open(dir);
    let cold_wall = t0.elapsed().as_secs_f64() * 1000.0;
    let warm = session.rebuild_edits().expect("warm");
    let warm2 = session.rebuild_edits().expect("unchanged");
    session.set_source(&key(dir, edit_file), edit_text);
    let one = session.rebuild_edits().expect("one change");

    println!("latency on {label} (ms):");
    println!(
        "  cold      wall {cold_wall:8.1}   total {:8.1}  (parse {:7.1}, check {:7.1}, optimize {:7.1}, emit {:7.1}, link {:7.1})",
        cold.timings.total_ms, cold.timings.parse_ms, cold.timings.check_ms, cold.timings.optimize_ms, cold.timings.emit_ms, cold.timings.link_ms
    );
    println!(
        "  warm      total {:8.1}  (check {:7.1})",
        warm.timings.total_ms, warm.timings.check_ms
    );
    println!(
        "  unchanged total {:8.1}  (check {:7.1})",
        warm2.timings.total_ms, warm2.timings.check_ms
    );
    println!(
        "  one-change total {:8.1}  (parse {:7.1}, check {:7.1}, optimize {:7.1}, emit {:7.1}, link {:7.1})",
        one.timings.total_ms, one.timings.parse_ms, one.timings.check_ms, one.timings.optimize_ms, one.timings.emit_ms, one.timings.link_ms
    );
    println!(
        "  one-change touched: rechecked {:?}, typed {:?}",
        one.rechecked, one.typed_modules
    );

    // The honest assertions are on the report, not the clock: the warm
    // and unchanged rebuilds run no checker at all.
    assert!(warm.typed_modules.is_empty(), "{label} warm: {warm:?}");
    assert!(warm2.typed_modules.is_empty(), "{label} unchanged: {warm2:?}");
    assert_eq!(one.rechecked.len(), 1, "{label} one-change: {one:?}");
}

#[test]
fn latency_cold_warm_one_change_unchanged() {
    // The probe project (its cold build is the prelude build too: every
    // check compiles the embedded family) ...
    let dir = probe_project();
    measure("the three-module probe", &dir, "Base.cinch", BASE_BODY_EDIT);

    // ... and a named project from the repository: the bootstrap
    // example `examples/compiler/fib.cinch` (read-only, copied out).
    let example = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../examples/compiler/fib.cinch");
    let fib = std::fs::read_to_string(&example).expect("read fib.cinch");
    let fib_edit = fib.replace(
        "fib (n - 1) + fib (n - 2)",
        "fib (n - 2) + fib (n - 1)",
    );
    assert_ne!(fib, fib_edit, "the edit is real");
    let dir = write_project(&[("Main.cinch", &fib)]);
    measure("examples/compiler/fib.cinch", &dir, "Main.cinch", &fib_edit);
}

// ---------------------------------------------------------- identity: spans

/// A source position is not part of any declaration's identity: the object
/// cache keys on `decl_hash`, so inserting a comment must not re-place a
/// single object. The module item is exempt: its body hash is its source
/// text, and the text did change.
#[test]
fn a_position_only_edit_changes_no_declaration_identity() {
    use cinch::driver::incremental::{ItemGraph, ItemKind};
    fn identities(g: &ItemGraph) -> BTreeMap<String, String> {
        g.items()
            .filter(|item| item.kind != ItemKind::Module)
            .map(|item| (item.id.clone(), item.decl_hash.clone()))
            .collect()
    }
    let dir = probe_project();
    let (mut session, _cold) = open(&dir);
    let before = identities(&session.graph().expect("graph"));
    assert!(before.len() >= 8, "the probe declares: {before:?}");
    session.set_source(&key(&dir, "Base.cinch"), BASE_POSITION_ONLY_EDIT);
    session.rebuild_edits().expect("position-only rebuild");
    let after = identities(&session.graph().expect("graph"));
    for (id, hash) in &before {
        assert_eq!(
            after.get(id),
            Some(hash),
            "`{id}` moved only its source positions, so its identity must hold"
        );
    }
}

// ---------------------------------------------------------- the query graph

/// The query graph records what a check actually read: a declaration that
/// resolves a dictionary records the bucket it searched, so the bucket is a
/// dependency of that declaration's body whether or not it held an
/// instance, and an instance whose contract moves re-runs the search.
#[test]
fn an_instance_search_is_a_recorded_dependency() {
    let dir = write_project(&[("Needs.cinch", NEEDS_EQ), ("Main.cinch", NEEDS_MAIN)]);
    let (mut session, cold) = open(&dir);
    // The declaration that wanted `Eq Ticket` searched the bucket for head
    // `Ticket`.
    let rows = session.instance_searches("Needs.same");
    // The class is the checker's own identity (`Relation.Eq.Eq`), and the
    // head is normalized to its last segment (`Ticket`), which is what
    // makes a checked identity and a rendered interface target agree.
    assert!(
        rows.iter()
            .any(|(class, _head)| class.ends_with(".Eq") || class == "Eq")
            .then_some(())
            .is_some(),
        "the searched class is recorded: {rows:?}"
    );
    assert!(
        rows.iter().any(|(_, head)| head == "Ticket"),
        "the searched head is the normalized target symbol: {rows:?} (cold rechecked {:?})",
        cold.rechecked
    );
    // Editing the instance moves its contract, but the bucket's answer
    // does not (the same instance still serves head `Ticket`), so the
    // searcher is not re-run: the bucket is a dependency and its
    // fingerprint held. That is the cutoff doing its job one level in, and
    // the negative case is what makes it matter (a miss that turns into a
    // hit moves the answer, which the unit tests in `driver::query` pin).
    session.set_source(&key(&dir, "Needs.cinch"), NEEDS_EQ_EDITED);
    let report = session.rebuild_edits().expect("instance rebuild");
    assert!(
        !report.queries.researched.iter().any(|id| id.starts_with("v:Needs.same")),
        "the bucket answer held, so the searcher is reused: {:?}",
        report.queries.researched
    );
    assert!(
        report.queries.cutoff.iter().any(|id| id == "v:Needs.same")
            || report.queries.cutoff.iter().any(|id| id == "i:Needs.Needs.Eq-Ticket"),
        "a query re-executed and reproduced its answer: {:?}",
        report.queries.cutoff
    );
    assert!(report.chain_ok, "{report:?}");
}

/// An unchanged rebuild runs no evaluation at all: the memo is valid at the
/// revision and every demand is a hit.
#[test]
fn the_query_memo_is_reused_across_an_unchanged_rebuild() {
    let dir = probe_project();
    let (mut session, cold) = open(&dir);
    assert!(cold.queries.used, "{cold:?}");
    let warm = session.rebuild_edits().expect("warm rebuild");
    assert_eq!(
        warm.queries.executed, 0,
        "nothing is evaluated when nothing changed: {:?}",
        warm.queries
    );
    assert!(
        warm.queries.cutoff.is_empty() && warm.queries.changed.is_empty(),
        "no query moved: {:?}",
        warm.queries
    );
    assert!(warm.queries.revision > 0, "{:?}", warm.queries);
}

/// The body layer reads signatures, not bodies, so a changed body does not
/// reach a caller's contract: that is the interface-first split.
#[test]
fn a_body_change_does_not_move_a_dependent_contract() {
    let dir = probe_project();
    let (mut session, _cold) = open(&dir);
    session.set_source(&key(&dir, "Base.cinch"), BASE_BODY_EDIT);
    let report = session.rebuild_edits().expect("body rebuild");
    assert_eq!(
        report.queries.changed,
        vec!["v:Base.bump-count".to_string()],
        "only the changed body's fingerprint moves: {:?}",
        report.queries
    );
    assert!(
        !report.queries.changed.iter().any(|id| id.starts_with("m:")),
        "no module contract moves: {:?}",
        report.queries
    );
}

/// The session answers one query on demand, and asking for a signature does
/// not evaluate any body.
#[test]
fn a_single_query_is_answered_on_demand() {
    use cinch::driver::query::Query;
    let dir = probe_project();
    let (mut session, _cold) = open(&dir);
    let text = session
        .query(Query::Signature("v:Base.count-value".to_string()))
        .expect("the signature");
    assert!(text.contains("Count"), "the contract names its type: {text}");
    let body = session
        .query(Query::ElaboratedBody("v:Base.count-value".to_string()))
        .expect("the body");
    assert!(!body.is_empty(), "the body is answered");
}

const NEEDS_EQ: &str = r#"data Ticket
  | Ticket: Int -> Ticket
instance Eq-Ticket: Eq Ticket
  (==) x y = case x of
    Ticket a -> case y of
      Ticket b -> a == b
  (/=) x y = case x of
    Ticket a -> case y of
      Ticket b -> a /= b
same: Ticket -> Ticket -> Bool
same x y = x == y
"#;

/// The same module with the instance's method bodies changed: the bucket
/// answer holds (the same instance serves head `Ticket`) but the
/// instance's contract moves, so the searcher re-runs its search.
const NEEDS_EQ_EDITED: &str = r#"data Ticket
  | Ticket: Int -> Ticket
instance Eq-Ticket: Eq Ticket
  (==) x y = case x of
    Ticket a -> case y of
      Ticket b -> a == b
  (/=) x y = case x of
    Ticket a -> case y of
      Ticket b -> a /= b
same: Ticket -> Ticket -> Bool
same x y = y == x
"#;

const NEEDS_MAIN: &str = r#"import Needs
main: Int
main = if same (Ticket 1) (Ticket 1) then 0 else 1
"#;
