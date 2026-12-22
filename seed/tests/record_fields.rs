//! Record fields are overloaded across records (surface syntax v2
//! section 4.6): `.field` reads the record its operand's type names, and
//! when that type is not yet known the access is a compiler-solved
//! `HasField "field" r a` obligation, solved once the binding fixes `r`.
//! No record is chosen by its field name, so any number of records in
//! scope (the program's, another module's, the prelude's) may share one.

mod common;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

fn cinch(cwd: &Path) -> std::process::Command {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../packages/stdlib");
    let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_cinch"));
    cmd.current_dir(cwd).env("CINCH_BASE", &base).env("CINCH_STDLIB", &base);
    cmd
}

fn project(tag: &str, files: &[(&str, &str)]) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("cinch_record_fields_{}_{tag}_{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("project dir");
    for (name, source) in files {
        std::fs::write(dir.join(name), source).expect("write source");
    }
    dir
}

fn pets_src() -> &'static str { common::cinch_corpus::source("record_fields", "pets") }

/// `Person` (this module), `Pet` and `Owner` (another module) all have
/// `name`, and `Person`'s `span` shares a name with the prelude's
/// `RuleSite.span`. Each access below finds its record by its operand's
/// type: a concrete value, a lambda parameter `map` fixes from its list,
/// a nested `.pet.name` through a parameter, a record update, a
/// `HasField`-constrained helper at three record types, and a
/// let-bound `\x -> x.name` used at two record types.
#[test]
fn fields_shared_by_many_records_resolve_by_the_operand_type() {
    let main = common::cinch_corpus::source("record_fields", "fields_shared_by_many_records_resolve_by_the_operand_type");
    let dir = project("shared", &[("Pets.cinch", pets_src()), ("Main.cinch", main)]);
    let run = cinch(&dir).args(["run", "Main.cinch"]).output().unwrap();
    assert_eq!(run.status.code(), Some(0), "run: {}", String::from_utf8_lossy(&run.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A lambda passed to a combinator projects a field its parameter's type
/// only gets from a later argument: a function parameter, a let-bound
/// local or a case-bound variable. `name` is shared by two records, so
/// the field alone cannot choose one. Routed through the configured
/// frontend so the self-hosted compiler is held to the same answer.
#[test]
fn a_lambda_parameter_takes_its_record_from_a_later_argument() {
    let main = common::cinch_corpus::source("record_fields", "a_lambda_parameter_takes_its_record_from_a_later_argument");
    assert_eq!(common::source_frontend::run_source(main), Ok(0));
}

/// A function constrained by `HasField "name" r String` reads `.name` of
/// its type parameter through the constraint; at each concrete call the
/// compiler supplies the field, so the lowered caller projects directly:
/// no dictionary, no closure.
#[test]
fn a_has_field_helper_projects_directly_at_concrete_calls() {
    let main = common::cinch_corpus::source("record_fields", "a_has_field_helper_projects_directly_at_concrete_calls");
    let dir = project("helper", &[("Main.cinch", main)]);
    let run = cinch(&dir).args(["run", "Main.cinch"]).output().unwrap();
    assert_eq!(run.status.code(), Some(0), "run: {}", String::from_utf8_lossy(&run.stderr));
    let emit = cinch(&dir).args(["core", "emit", "Main.cinch", "-o", "main.core"]).output().unwrap();
    assert!(emit.status.success(), "core emit: {}", String::from_utf8_lossy(&emit.stderr));
    let core = std::fs::read_to_string(dir.join("main.core")).unwrap();
    let caller = core
        .split("\nunit ")
        .find(|unit| unit.starts_with("Main.main ::"))
        .unwrap_or_else(|| panic!("no Main.main unit:\n{core}"));
    assert!(caller.contains("(proj"), "the field is projected:\n{caller}");
    for dispatch in ["(instdict", "(dictproj", "(lam", "(closure", "(mkclos"] {
        assert!(!caller.contains(dispatch), "`{dispatch}` at a concrete call:\n{caller}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// An access whose operand's type nothing fixes names the field and the
/// two remedies, and a type parameter's field needs the constraint.
#[test]
fn an_undetermined_field_access_is_reported_by_its_field() {
    let unfixed = common::cinch_corpus::source("record_fields", "an_undetermined_field_access_is_reported_by_its_field");
    let dir = project("unfixed", &[("Main.cinch", unfixed)]);
    let check = cinch(&dir).args(["check", "Main.cinch"]).output().unwrap();
    let text = String::from_utf8_lossy(&check.stderr);
    assert!(
        !check.status.success()
            && text.contains("cannot tell which record `.name` reads: annotate the operand's type, or give the definition a signature with a `HasField \"name\" r a` constraint"),
        "{text}"
    );
    let _ = std::fs::remove_dir_all(&dir);

    let unconstrained = common::cinch_corpus::source("record_fields", "an_undetermined_field_access_is_reported_by_its_field_2");
    let dir = project("unconstrained", &[("Main.cinch", unconstrained)]);
    let check = cinch(&dir).args(["check", "Main.cinch"]).output().unwrap();
    let text = String::from_utf8_lossy(&check.stderr);
    assert!(
        !check.status.success() && text.contains("r has no field name here") && text.contains("`HasField \"name\" r a` constraint"),
        "{text}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn construction_suggests_up_to_three_unwritten_fields_one_edit_away() {
    let source = |case| common::cinch_corpus::source("record_fields", case);
    for (case, expected) in [
        ("field_typo_transpose", Some("did you mean `first-name`?")),
        ("field_typo_insert", Some("did you mean `first-name`?")),
        ("field_typo_delete", Some("did you mean `first-name`?")),
        ("field_typo_substitute", Some("did you mean `first-name`?")),
        ("field_typo_suffix", Some("did you mean `first-name`?")),
        ("field_typo_ambiguous", Some("did you mean one of `code`, `cone`?")),
        ("field_typo_many_matches", Some("did you mean one of `core`, `code`, `cone`?")),
        ("field_typo_already_written", Some("did you mean `cone`?")),
        ("field_typo_no_match", None),
        ("field_typo_short", None),
    ] {
        let diagnostic =
            common::source_frontend::check_sources(source(case), "Main.cinch").unwrap_err();
        assert!(diagnostic.contains("unknown record field"), "{case}: {diagnostic}");
        match expected {
            Some(hint) => assert!(diagnostic.contains(hint), "{case}: {diagnostic}"),
            None => assert!(!diagnostic.contains("did you mean"), "{case}: {diagnostic}"),
        }
    }
    assert_eq!(common::source_frontend::run_source(source("field_typo_corrected")), Ok(0));
}

#[test]
fn construction_reports_omissions_together() {
    let source = |case| common::cinch_corpus::source("record_fields", case);
    for (case, expected) in [
        ("missing_initializers", "record construction is missing fields: zoned, active, category"),
        ("missing_initializers_2", "record construction is missing field active"),
        ("missing_initializers_3", "duplicate record field"),
        ("missing_initializers_4", "did you mean `count`?"),
    ] {
        let diagnostic =
            common::source_frontend::check_sources(source(case), "Main.cinch").unwrap_err();
        assert!(diagnostic.contains(expected), "{case}: {diagnostic}");
        if case == "missing_initializers_3" || case == "missing_initializers_4" {
            assert!(!diagnostic.contains("missing field"), "{case}: {diagnostic}");
        }
    }
    assert_eq!(common::source_frontend::run_source(source("field_typo_corrected")), Ok(0));
}
