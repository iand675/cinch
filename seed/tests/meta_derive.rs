//! The queries of `meta/derive` (relational metaprogramming specification
//! sections 2.6 and 6.3): `fields-of`, `ctors-of`, `source-instance`,
//! `has-instance` and `derived-constraints`. Each runs through a real rule
//! on the real base, and a deriver shaped like the specification's
//! `derive-to-json` builds instances from all of them that the program
//! then runs.

use cinch::driver::check_sources_full_report;
use cinch::meta_tables::MetaValue as V;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::LazyLock;

/// The real base package, set before the in-process driver loads its base.
static BASE: LazyLock<PathBuf> = LazyLock::new(|| {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("prelude");
    unsafe {
        std::env::set_var("CINCH_BASE", &p);
        std::env::set_var("CINCH_STDLIB", &p);
    }
    p
});

fn cinch_cmd(cwd: &Path) -> std::process::Command {
    let base = BASE.as_path();
    let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_cinch"));
    cmd.current_dir(cwd).env("CINCH_BASE", base).env("CINCH_STDLIB", base);
    cmd
}

fn scratch_dir(tag: &str) -> PathBuf {
    static CTR: AtomicU64 = AtomicU64::new(0);
    let n = CTR.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("cinch_meta_derive_{}_{tag}_{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create scratch dir");
    dir
}

/// The converged rows of the table `name`, sorted.
fn table_rows(rep: &cinch::check::StageReport, name: &str) -> Vec<Vec<V>> {
    let mut rows =
        rep.meta_tables.iter().find(|(n, _)| n.ends_with(name)).map(|(_, rows)| rows.clone()).unwrap_or_default();
    rows.sort_by(|a, b| format!("{a:?}").cmp(&format!("{b:?}")));
    rows
}

fn s(text: &str) -> V {
    V::String(text.to_string())
}

fn strings(items: &[&str]) -> V {
    V::List(items.iter().map(|t| s(t)).collect())
}

const QUERIES_SRC: &str = "\
import meta/compiler (local, package, world)
import meta/derive (fields-of, ctors-of, source-instance, has-instance)

signature Describe a
  describe: a -> Int

data Point = { x: Int, y: Int }

data Shape
  | Circle Int
  | Square Int Int

data Plain
  | Plain

instance Describe Point
  describe _ = 1

meta table Fields = { owner: String, name: String, index: Nat }
meta table Ctors = { owner: String, names: List String }
meta table Counts = { ty: String, local-n: Nat, package-n: Nat, world-n: Nat, written: Nat, has: Bool }

meta rule fields = do
  t <- meta/types
  guard (t.name == \"Point\" || t.name == \"Shape\")
  f <- fields-of package t.symbol
  insert Fields { owner = t.name, name = f.name, index = f.index }

meta rule ctors = do
  t <- meta/types
  guard (t.name == \"Point\" || t.name == \"Shape\")
  cs <- sort-by (.index) (ctors-of world t.symbol)
  insert Ctors { owner = t.name, names = map (.name) cs }

meta rule counts = do
  t <- meta/types
  guard (t.name == \"Point\" || t.name == \"Plain\")
  insert Counts {
    ty = t.name,
    local-n = count (fields-of local t.symbol),
    package-n = count (fields-of package t.symbol),
    world-n = count (fields-of world t.symbol),
    written = count (source-instance 'Main/Describe t.symbol),
    has = has-instance package 'Main/Describe t.symbol,
  }

main: Int
main = describe (Point 1 2)
";

/// Each query reads its table for the type it is given, at the scope its
/// caller names: a record's fields with their positions, a sum type's
/// constructors in order, and a written instance both as a source
/// instance and through `has-instance`.
#[test]
fn queries_read_the_reflection_tables_for_the_given_type() {
    let _ = BASE.as_path();
    let (_, _, rep) = check_sources_full_report(QUERIES_SRC, "Main.cinch").expect("the query rules check");
    assert_eq!(
        table_rows(&rep, "/Fields"),
        vec![vec![s("Point"), s("x"), V::Nat(0)], vec![s("Point"), s("y"), V::Nat(1)]],
        "a record has one field row per field and a positional sum type has none"
    );
    assert_eq!(
        table_rows(&rep, "/Ctors"),
        vec![vec![s("Point"), strings(&["Point"])], vec![s("Shape"), strings(&["Circle", "Square"])]],
    );
    assert_eq!(
        table_rows(&rep, "/Counts"),
        vec![
            vec![s("Plain"), V::Nat(0), V::Nat(0), V::Nat(0), V::Nat(0), V::Bool(false)],
            vec![s("Point"), V::Nat(2), V::Nat(2), V::Nat(2), V::Nat(1), V::Bool(true)],
        ],
        "every scope sees Point's two fields; only Point has a written Describe instance"
    );
}

const PLUG_SRC: &str = "\
import meta/compiler (decl, package)
import meta/derive (DerivedConstraint, fields-of, ctors-of, source-instance, has-instance, derived-constraints)
export Size, size

signature Size a
  size: a -> Int

instance Size Int
  size _ = 1

meta table Seen = { ty: Symbol, fields: List String, ctors: List String, ctx: List String }
meta table Has = { ty: Symbol, has: Bool }

-- The context is the list `derived-constraints` computed, spliced with
-- `$(#constraints ...)`: `Size a` for `Box a`, nothing for the phantom
-- `Tag a`. The templates differ only in the head's arity (the derived
-- types here take at most one parameter, `a`).
meta size-inst: Symbol -> List DerivedConstraint -> Int -> InstanceDeclAst
meta size-inst t ctx n = quote-instance
  instance $(#constraints ctx) => Size $(t)
    size _ = $(quoteInt n)

meta size-inst-param: Symbol -> List DerivedConstraint -> Int -> InstanceDeclAst
meta size-inst-param t ctx n = quote-instance
  instance $(#constraints ctx) => Size ($(t) a)
    size _ = $(quoteInt n)

-- The value each derived `size` returns records what the deriver read:
-- ten per field, three per constructor, one per context constraint.
scoped meta rule derive-size = do
  req <- compiler/DeriveRequest
  guard (req.signature == 'Plug/Size)
  ty <- meta/types { symbol = req.target }
  guard (none? (source-instance req.signature ty.symbol))
  fields <- sort-by (.index) (fields-of package ty.symbol)
  ctors <- sort-by (.index) (ctors-of package ty.symbol)
  ctx <- derived-constraints req.signature ty.symbol
  let n = 10 * length fields + 3 * length ctors + length ctx
  insert Seen { ty = ty.symbol, fields = map (.name) fields, ctors = map (.name) ctors, ctx = map (.constraint) ctx }
  insert compiler/InstanceDecl (decl/in req.target_module req.span (
    if length ty.params > 0 then size-inst-param ty.symbol ctx n else size-inst ty.symbol ctx n))

scoped meta rule report-has = do
  t <- meta/types
  guard (t.name == \"Point\" || t.name == \"Manual\" || t.name == \"Plain\")
  insert Has { ty = t.symbol, has = has-instance package 'Plug/Size t.symbol }
";

const APP_SRC: &str = "\
import Plug
use meta Plug

data Point deriving (Size) = { x: Int, y: Int }

data Shape deriving (Size)
  | Circle Int
  | Square Int Int

data Box a deriving (Size)
  | Box a

data Tag a deriving (Size)
  | Tag Int

data Manual deriving (Size)
  | Manual

data Plain
  | Plain

instance Size Manual
  size _ = 100

tag: Tag Bool
tag = Tag 4

main: Int
main = size (Point 1 2) + size (Circle 1) + size (Box 3) + size tag + size Manual
";

/// A deriver in the specification's shape: it skips a type with a written
/// instance (`source-instance`), reads the fields and constructors, takes
/// the context `derived-constraints` computes (a constraint for `Box a`,
/// whose field is `a`; none for the phantom `Tag a`), and emits an
/// instance whose `size` encodes what it read. The program runs every
/// derived instance and the written one.
#[test]
fn a_deriver_builds_running_instances_from_every_query() {
    let dir = scratch_dir("derive");
    std::fs::write(dir.join("Plug.cinch"), PLUG_SRC).unwrap();
    std::fs::write(dir.join("Main.cinch"), APP_SRC).unwrap();
    let exe = dir.join("app");
    let build = cinch_cmd(&dir).args(["build", "Main.cinch", "-o", exe.to_str().unwrap()]).output().unwrap();
    assert!(build.status.success(), "build: {}", String::from_utf8_lossy(&build.stderr));
    let run = std::process::Command::new(&exe).output().expect("run");
    // Point 2 fields, 1 constructor: 23. Shape 2 constructors: 6. Box 1
    // constructor and the context `Size a`: 4. Tag 1 constructor: 3.
    // Manual's written instance: 100.
    assert_eq!(run.status.code(), Some(136));

    let inspect = |table: &str| {
        let out = cinch_cmd(&dir).args(["meta", "inspect", table, "Main.cinch"]).output().unwrap();
        assert!(out.status.success(), "inspect {table}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    let seen = inspect("package/Plug/Seen");
    let row = |ty: &str| {
        seen.lines()
            .find(|l| l.starts_with(&format!("'Main/{ty} ")))
            .unwrap_or_else(|| panic!("no row for {ty}:\n{seen}"))
            .split('|')
            .map(str::trim)
            .collect::<Vec<_>>()
    };
    assert_eq!(row("Point"), vec!["'Main/Point", "[\"x\", \"y\"]", "[\"Point\"]", "[]"]);
    assert_eq!(row("Shape"), vec!["'Main/Shape", "[]", "[\"Circle\", \"Square\"]", "[]"]);
    assert_eq!(row("Box"), vec!["'Main/Box", "[]", "[\"Box\"]", "[\"Size a\"]"]);
    assert_eq!(row("Tag"), vec!["'Main/Tag", "[]", "[\"Tag\"]", "[]"]);
    assert!(!seen.contains("'Main/Manual"), "the written instance stops the deriver:\n{seen}");

    let has = inspect("package/Plug/Has");
    let has_rows = |ty: &str| {
        has.lines().filter(|l| l.starts_with(&format!("'Main/{ty} "))).map(|l| l.contains("True")).collect::<Vec<_>>()
    };
    assert!(has_rows("Point").contains(&true), "Point's derived instance is an instance:\n{has}");
    assert!(has_rows("Manual").contains(&true), "Manual's written instance is an instance:\n{has}");
    assert_eq!(has_rows("Plain"), vec![false], "Plain has no instance:\n{has}");
    let _ = std::fs::remove_dir_all(&dir);
}

const CTX_PLUG_SRC: &str = "\
import meta/compiler (decl, package)
import meta/derive (DerivedConstraint, derived-constraints)
export Size, size

signature Size a
  size: a -> Int

instance Size Int
  size _ = 1

meta size-inst: Symbol -> List DerivedConstraint -> InstanceDeclAst
meta size-inst t ctx = quote-instance
  instance $(#constraints ctx) => Size ($(t) a)
    size _ = 7

scoped meta rule derive-size = do
  req <- compiler/DeriveRequest
  guard (req.signature == 'Plug/Size)
  ctx <- derived-constraints req.signature req.target
  insert compiler/InstanceDecl (decl/in req.target_module req.span (size-inst req.target ctx))
";

/// The context a `$(#constraints ...)` splice writes is the instance's
/// context: `Box a` needs `Size a`, so `Box Int` has an instance and
/// `Box Bool` does not.
#[test]
fn a_constraints_splice_is_the_instance_context() {
    let dir = scratch_dir("ctx");
    std::fs::write(dir.join("Plug.cinch"), CTX_PLUG_SRC).unwrap();
    let app = |arg: &str| {
        format!("import Plug\nuse meta Plug\n\ndata Box a deriving (Size)\n  | Box a\n\nmain: Int\nmain = size (Box {arg})\n")
    };
    let exe = dir.join("app");
    std::fs::write(dir.join("Main.cinch"), app("3")).unwrap();
    let build = cinch_cmd(&dir).args(["build", "Main.cinch", "-o", exe.to_str().unwrap()]).output().unwrap();
    assert!(build.status.success(), "build: {}", String::from_utf8_lossy(&build.stderr));
    let run = std::process::Command::new(&exe).output().expect("run");
    assert_eq!(run.status.code(), Some(7));

    std::fs::write(dir.join("Main.cinch"), app("True")).unwrap();
    let check = cinch_cmd(&dir).args(["check", "Main.cinch"]).output().unwrap();
    let text = String::from_utf8_lossy(&check.stderr);
    assert!(!check.status.success() && text.contains("no instance for Size Bool"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A `$(#constraints ...)` value that is not a list of constraints is
/// refused with what the splice takes, not dropped.
#[test]
fn a_constraints_splice_refuses_a_list_of_symbols() {
    let dir = scratch_dir("ctx_bad");
    let plug = CTX_PLUG_SRC
        .replace("List DerivedConstraint -> InstanceDeclAst", "List Symbol -> InstanceDeclAst")
        .replace("(size-inst req.target ctx)", "(size-inst req.target ['Plug/Size])")
        .replace("  ctx <- derived-constraints req.signature req.target\n", "");
    std::fs::write(dir.join("Plug.cinch"), plug).unwrap();
    std::fs::write(
        dir.join("Main.cinch"),
        "import Plug\nuse meta Plug\n\ndata Box a deriving (Size)\n  | Box a\n\nmain: Int\nmain = size (Box 3)\n",
    )
    .unwrap();
    let check = cinch_cmd(&dir).args(["check", "Main.cinch"]).output().unwrap();
    let text = String::from_utf8_lossy(&check.stderr);
    assert!(!check.status.success() && text.contains("DerivedConstraint"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A type a `compiler/TypeDecl` row generates derives like a source type:
/// its `deriving (Eq)` runs the built-in deriver, and its `deriving (Size)`
/// is a `compiler/DeriveRequest` row that `Plug`'s rule derives from,
/// context included.
#[test]
fn a_generated_type_derives_like_a_source_type() {
    let dir = scratch_dir("generated");
    std::fs::write(dir.join("Plug.cinch"), CTX_PLUG_SRC).unwrap();
    std::fs::write(
        dir.join("Main.cinch"),
        "\
import Plug
import meta/compiler (decl)
import relation/eq ((==))
use meta Plug

meta rule gen = do
  insert compiler/TypeDecl (decl/here (quote-type
    data Color2
      | A
      | B
      deriving (Eq)))
  insert compiler/TypeDecl (decl/here (quote-type
    data Box2 a
      | Box2 a
      deriving (Size)))

main: Int
main = if A == B then 1 else size (Box2 3)
",
    )
    .unwrap();
    let exe = dir.join("app");
    let build = cinch_cmd(&dir).args(["build", "Main.cinch", "-o", exe.to_str().unwrap()]).output().unwrap();
    assert!(build.status.success(), "build: {}", String::from_utf8_lossy(&build.stderr));
    let run = std::process::Command::new(&exe).output().expect("run");
    assert_eq!(run.status.code(), Some(7), "Eq Color2 tells A from B, and Size (Box2 a) is derived");

    let out = cinch_cmd(&dir).args(["meta", "inspect", "compiler/DeriveRequest", "Main.cinch"]).output().unwrap();
    let rows = String::from_utf8_lossy(&out.stdout);
    assert!(
        rows.lines().any(|l| l.starts_with("'Main/Box2 ") && l.contains("'Plug/Size")),
        "the generated type's deriving clause is a request row:\n{rows}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
