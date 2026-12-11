//! Record fields are overloaded across records (surface syntax v2
//! section 4.6): `.field` reads the record its operand's type names, and
//! when that type is not yet known the access is a compiler-solved
//! `HasField "field" r a` obligation, solved once the binding fixes `r`.
//! No record is chosen by its field name, so any number of records in
//! scope (the program's, another module's, the prelude's) may share one.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

fn cinch(cwd: &Path) -> std::process::Command {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("prelude");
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

const PETS: &str = "\
export Pet, Owner

data Pet = { name: String, legs: Int }

data Owner = { pet: Pet, name: String }
";

/// `Person` (this module), `Pet` and `Owner` (another module) all have
/// `name`, and `Person`'s `span` shares a name with the prelude's
/// `RuleSite.span`. Each access below finds its record by its operand's
/// type: a concrete value, a lambda parameter `map` fixes from its list,
/// a nested `.pet.name` through a parameter, a record update, a
/// `HasField`-constrained helper at three record types, and a
/// let-bound `\x -> x.name` used at two record types.
#[test]
fn fields_shared_by_many_records_resolve_by_the_operand_type() {
    let main = "\
import Pets
import data/string (string-join)

data Person = { name: String, span: Int }

name-of: forall r. HasField \"name\" r String => r -> String
name-of x = x.name

people: List Person
people = [Person { name = \"ada\", span = 1 }, Person { name = \"bo\", span = 2 }]

main: Int
main =
  let p = Person { name = \"cy\", span = 3 } in
  let pet = Pet { name = \"rex\", legs = 4 } in
  let owner = Owner { pet = pet, name = \"di\" } in
  let renamed = Pet { ..pet, name = \"max\" } in
  if p.name /= \"cy\" || pet.name /= \"rex\" then 1
  else if string-join (map (\\x -> x.name) people) \",\" /= \"ada,bo\" then 2
  else if string-join (map (\\o -> o.pet.name) [owner]) \",\" /= \"rex\" then 3
  else if renamed.name /= \"max\" || renamed.legs /= 4 then 4
  else if name-of p /= \"cy\" || name-of pet /= \"rex\" || name-of owner /= \"di\" then 5
  else
    let get = \\x -> x.name in
    if get p /= \"cy\" || get pet /= \"rex\" then 6
    else if map (\\x -> x.span) people /= [1, 2] then 7
    else 0
";
    let dir = project("shared", &[("Pets.cinch", PETS), ("Main.cinch", main)]);
    let run = cinch(&dir).args(["run", "Main.cinch"]).output().unwrap();
    assert_eq!(run.status.code(), Some(0), "run: {}", String::from_utf8_lossy(&run.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A function constrained by `HasField "name" r String` reads `.name` of
/// its type parameter through the constraint; at each concrete call the
/// compiler supplies the field, so the lowered caller projects directly:
/// no dictionary, no closure.
#[test]
fn a_has_field_helper_projects_directly_at_concrete_calls() {
    let main = "\
data Person = { name: String, span: Int }
data Pet = { name: String, legs: Int }

name-of: forall r. HasField \"name\" r String => r -> String
name-of x = x.name

pick: Bool -> String
pick b = if b then name-of (Person { name = \"ada\", span = 1 }) else name-of (Pet { name = \"rex\", legs = 4 })

main: Int
main = if pick True == \"ada\" then 0 else 1
";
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
    let unfixed = "\
data Person = { name: String }

which: Int
which = case (\\x -> x.name) of
  _ -> 0

main: Int
main = which
";
    let dir = project("unfixed", &[("Main.cinch", unfixed)]);
    let check = cinch(&dir).args(["check", "Main.cinch"]).output().unwrap();
    let text = String::from_utf8_lossy(&check.stderr);
    assert!(
        !check.status.success()
            && text.contains("cannot tell which record `.name` reads: annotate the operand's type, or give the definition a signature with a `HasField \"name\" r a` constraint"),
        "{text}"
    );
    let _ = std::fs::remove_dir_all(&dir);

    let unconstrained = "\
get: forall r. r -> String
get x = x.name

main: Int
main = 0
";
    let dir = project("unconstrained", &[("Main.cinch", unconstrained)]);
    let check = cinch(&dir).args(["check", "Main.cinch"]).output().unwrap();
    let text = String::from_utf8_lossy(&check.stderr);
    assert!(
        !check.status.success() && text.contains("r has no field name here") && text.contains("`HasField \"name\" r a` constraint"),
        "{text}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
