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

#[test]
fn reflection_includes_base_exports_and_instances_but_not_private_helpers() {
    let _ = BASE.as_path();
    let (_, _, report) = check_sources_full_report(r#"
import meta/compiler (package, world, local)
import meta/derive (has-instance, ctors-of)

meta table BaseSeen = { ctors: Nat, local-ctors: Nat, written: Nat, has: Bool, public-count: Nat, private-count: Nat }

meta rule inspect-base = do
  t <- package/meta/types { symbol = 'data/core/List }
  insert BaseSeen {
    ctors = count (ctors-of world t.symbol),
    local-ctors = count (ctors-of local t.symbol),
    written = count (world/meta/source-instances { symbol = 'data/list/Eq_List }),
    has = has-instance package 'relation/eq/Eq t.symbol,
    public-count = count (world/meta/functions { symbol = 'data/list/reverse }),
    private-count = count (world/meta/functions { symbol = 'data/list/reverse-into }),
  }

main: Int
main = 0
"#, "main.cinch").unwrap();
    assert_eq!(table_rows(&report, "/BaseSeen"),
        vec![vec![V::Nat(2), V::Nat(0), V::Nat(1), V::Bool(true), V::Nat(1), V::Nat(0)]]);
}

#[test]
fn a_lint_on_a_base_row_reports_its_module_without_granting_write_access() {
    let dir = scratch_dir("base-lint");
    let src = r#"import meta/compiler (diag, world)

meta lint see-base = do
  t <- world/meta/types { symbol = 'data/core/List }
  insert compiler/Diagnostic (diag/warning "W-SEE" t.span t.name)

main: Int
main = 0
"#;
    let file = dir.join("Main.cinch");
    std::fs::write(&file, src).unwrap();
    let run = || cinch_cmd(&dir).args(["check", "Main.cinch"]).output().unwrap();
    let check = run();
    let text = String::from_utf8_lossy(&check.stderr);
    assert!(check.status.success() && text.lines().any(|line|
        line.contains("data/core:") && line.contains("warning [W-SEE]: List")), "{text}");
    std::fs::write(&file, src.replace("t.name)", "t.name |> diag/for-symbol t.symbol)")).unwrap();
    let denied = run();
    let text = String::from_utf8_lossy(&denied.stderr);
    assert!(!denied.status.success() && text.contains("E-META-CAPABILITY"), "{text}");
    std::fs::remove_dir_all(dir).unwrap();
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

-- One template for every derived instance: the head is the type applied
-- to its own parameters (`ty.applied_type`: `Main.Point`, `Main.Box a`),
-- and the context is the list `derived-constraints` computed, spliced
-- with `$(#constraints ...)` (`Size a` for `Box a`, nothing for the
-- phantom `Tag a` or a type without parameters).
meta size-inst: TypeExpr -> List DerivedConstraint -> Int -> InstanceDeclAst
meta size-inst head ctx n = quote-instance
  instance $(#constraints ctx) => Size $(head)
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
  insert compiler/InstanceDecl (decl/in req.target_module req.span (size-inst ty.applied_type ctx n))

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

/// A rule's generated declarations read names through the rule module's
/// aliased imports, in a target module that imports neither module:
/// `Main` names no `data/generic` and no `text/show`, yet the declarations
/// `Plug` adds to it use `G/Proxy` and `S/show`, and `data/generic`, which
/// is outside the prelude, loads because `Plug` imports it.
#[test]
fn generated_declarations_use_the_rule_modules_aliased_imports() {
    let dir = scratch_dir("alias");
    std::fs::write(
        dir.join("Plug.cinch"),
        "\
import meta/compiler (decl, package)
import data/generic as G
import text/show as S
export marker

marker: Int
marker = 0

meta rule emit = do
  m <- package/meta/modules { path = module-path \"Main\" }
  insert compiler/ValueDecl (decl/in m.path m.span (quote-value
    tagged: G/Proxy Int
    tagged = G/Proxy))
  insert compiler/ValueDecl (decl/in m.path m.span (quote-value
    shown: String
    shown = S/show 42))
",
    )
    .unwrap();
    std::fs::write(
        dir.join("Main.cinch"),
        "\
import Plug

main: Int
main = case tagged of
  _ -> if shown == \"42\" then 7 + marker else 1
",
    )
    .unwrap();
    let run = cinch_cmd(&dir).args(["run", "Main.cinch"]).output().unwrap();
    assert_eq!(run.status.code(), Some(7), "run: {}", String::from_utf8_lossy(&run.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}

/// `#[json(...)]` reaches a relational deriver: the type's options as the
/// request's `options`, and each field's attribute, as an `Attr`, in the
/// field's `attrs`. `Outer` carries options and two flattened fields, so
/// its derived `flat-code` is 1102; `Bare` carries neither and gets 0.
#[test]
fn json_attributes_reach_a_relational_deriver() {
    let dir = scratch_dir("json_attrs");
    std::fs::write(dir.join("Plug.cinch"), "\
import meta/compiler (decl, package)
import meta/derive (fields-of)
export Flat, flat-code

signature Flat a
  flat-code: a -> Nat

-- The derived `flat-code` records what the deriver read: one per field
-- `#[json(flatten)]` marks, plus 100 when the type's `#[json(...)]`
-- options reached the request, plus 1000 when they are the ones written.
meta flat-inst: TypeExpr -> Nat -> InstanceDeclAst
meta flat-inst head n = quote-instance
  instance Flat $(head)
    flat-code _ = $(quoteNat n)

options-code: Option MetaDyn -> Nat
options-code o = case o of
  Some (DynString s) -> if s == \"field_label = \\\"snake_case\\\"\" then 1100 else 100
  Some _ -> 100
  None -> 0

meta flattened-fields: Symbol -> Query MetaFields
meta flattened-fields owner = do
  f <- fields-of package owner
  guard (has-attr-in f.attrs \"json-flatten\")
  pure f

scoped meta rule derive-flat = do
  req <- compiler/DeriveRequest
  guard (req.signature == 'Plug/Flat)
  ty <- meta/types { symbol = req.target }
  let flattened = count (flattened-fields ty.symbol)
  insert compiler/InstanceDecl (decl/in req.target_module req.span (flat-inst ty.applied_type (flattened + options-code req.options)))

").unwrap();
    std::fs::write(dir.join("Main.cinch"), "\
import Plug
use meta Plug

data Inner = { a: Int }

#[json(field_label = \"snake_case\")]
data Outer deriving (Flat) = {
  #[json(flatten)]
  inner: Inner,
  #[json(flatten)]
  more: Inner,
  plain: Int,
}

data Bare deriving (Flat) = { x: Int }

main: Int
main =
  let outer = Outer { inner = Inner { a = 1 }, more = Inner { a = 2 }, plain = 3 } in
  if flat-code outer /= 1102 then 1
  else if flat-code (Bare { x = 0 }) /= 0 then 2
  else 0
").unwrap();
    let run = cinch_cmd(&dir).args(["run", "Main.cinch"]).output().unwrap();
    assert_eq!(run.status.code(), Some(0), "run: {}", String::from_utf8_lossy(&run.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A program's records share field names with the prelude's `Attr` and
/// `RuleSite` and with each other: `Person` and `Pet` both have `name`,
/// `Person` has `span`, and every access, `\p -> p.name` passed to `map`
/// included, reads the record its operand's type names while a rule in
/// the same module reads `Attr` values.
#[test]
fn records_share_field_names_with_attr() {
    let dir = scratch_dir("shared_fields");
    let main = "\
import data/string (string-join)

data Person = {
  name: String,
  #[json(flatten)]
  span: Int,
}

data Pet = { name: String }

meta table Seen = { who: String, flagged: Bool }

meta rule flags = do
  f <- meta/fields { owner = 'Main/Person }
  insert Seen { who = f.name, flagged = has-attr-in f.attrs \"json-flatten\" }

names: List Person -> String
names ps = string-join (map (\\p -> p.name) ps) \",\"

spans: List Person -> List Int
spans ps = map (\\p -> p.span) ps

main: Int
main =
  let ps = [Person { name = \"a\", span = 1 }, Person { name = \"b\", span = 2 }] in
  if names ps /= \"a,b\" then 1
  else if spans ps /= [1, 2] then 2
  else if (Pet { name = \"rex\" }).name /= \"rex\" then 3
  else 0
";
    std::fs::write(dir.join("Main.cinch"), main).unwrap();
    let run = cinch_cmd(&dir).args(["run", "Main.cinch"]).output().unwrap();
    assert_eq!(run.status.code(), Some(0), "run: {}", String::from_utf8_lossy(&run.stderr));
    let seen = cinch_cmd(&dir).args(["meta", "inspect", "Seen", "Main.cinch"]).output().unwrap();
    let seen = String::from_utf8_lossy(&seen.stdout);
    let flagged = |field: &str| {
        seen.lines()
            .find(|l| l.starts_with(&format!("\"{field}\"")))
            .unwrap_or_else(|| panic!("no row for {field}:\n{seen}"))
            .contains("True")
    };
    assert!(flagged("span") && !flagged("name"), "{seen}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A value of a type whose constructors carry no fields is a word at
/// compile time; drawn into a rule, alone or inside a record, it crosses
/// back into a `meta fn` as the same constructor, so matching on it finds
/// its alternative.
#[test]
fn constructors_without_fields_cross_a_rule_draw() {
    let dir = scratch_dir("enum_draw");
    let main = "\
import data/string (string-concat)

data Color
  | Red: Color
  | Green: Color

data Swatch = { color: Color, size: Nat }

meta table Seen = { what: String }

name: Color -> String
name c = case c of
  Red -> \"red\"
  Green -> \"green\"

meta rule colors = do
  c <- [Red, Green]
  insert Seen { what = name c }

meta rule swatches = do
  s <- [Swatch { color = Green, size = 1 }]
  insert Seen { what = string-concat \"swatch-\" (name s.color) }

main: Int
main = 0
";
    std::fs::write(dir.join("Main.cinch"), main).unwrap();
    let out = cinch_cmd(&dir).args(["meta", "inspect", "Seen", "Main.cinch"]).output().unwrap();
    let seen = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{seen}{}", String::from_utf8_lossy(&out.stderr));
    for what in ["\"red\"", "\"green\"", "\"swatch-green\""] {
        assert!(seen.lines().any(|l| l.trim() == what), "no row {what}:\n{seen}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A reflection read sees the rows of the scope it names (specification
/// section 3.3): `local` the rule's module, `package` the modules of the
/// rule's package and of the packages it imports directly, `world` every
/// package. `App` holds `Main` and `Other` and imports `Lib`, which
/// imports `Base0`; the queries of `meta/derive` read at the scope their
/// caller passes.
#[test]
fn reflection_reads_see_the_rows_of_their_scope() {
    let dir = scratch_dir("scopes");
    std::fs::create_dir_all(dir.join("lib")).unwrap();
    std::fs::create_dir_all(dir.join("app")).unwrap();
    std::fs::create_dir_all(dir.join("base0")).unwrap();
    std::fs::write(dir.join("packages.toml"), "[workspace]\nmembers = [\"app\", \"lib\", \"base0\"]\n").unwrap();
    std::fs::write(
        dir.join("base0/package.toml"),
        "schema = 2\nname = \"acme/base0\"\nversion = \"0.1.0\"\n\n[[modules]]\npath = \"Base0.cinch\"\nname = \"Base0\"\nexposed = true\n",
    )
    .unwrap();
    std::fs::write(dir.join("base0/Base0.cinch"), "export BaseType, base-val\n\ndata BaseType\n  | BaseType\n\nbase-val: Int\nbase-val = 1\n").unwrap();
    std::fs::write(
        dir.join("lib/package.toml"),
        "schema = 2\nname = \"acme/lib\"\nversion = \"0.1.0\"\n\n[[modules]]\npath = \"Lib.cinch\"\nname = \"Lib\"\nexposed = true\n\n[dependencies]\n\"acme/base0\" = { path = \"../base0\" }\n",
    )
    .unwrap();
    std::fs::write(dir.join("lib/Lib.cinch"), "import Base0\nexport LibType, lib-val\n\ndata LibType\n  | LibType\n\nlib-val: Int\nlib-val = base-val\n").unwrap();
    std::fs::write(
        dir.join("app/package.toml"),
        "schema = 2\nname = \"acme/app\"\nversion = \"0.1.0\"\n\n[[modules]]\npath = \"Main.cinch\"\nname = \"Main\"\nexposed = true\n\n[[modules]]\npath = \"Other.cinch\"\nname = \"Other\"\nexposed = true\n\n[dependencies]\n\"acme/lib\" = { path = \"../lib\" }\n",
    )
    .unwrap();
    std::fs::write(dir.join("app/Other.cinch"), "export OtherType\n\ndata OtherType\n  | OtherType\n").unwrap();
    std::fs::write(
        dir.join("app/Main.cinch"),
        "\
import Lib
import Other
import meta/compiler (local, package, world)
import meta/derive (ctors-of)

meta table Seen = { scope: String, ty: Symbol }
meta table Ctors = { scope: String, ty: Symbol, n: Nat }

data MainType
  | MainType

meta rule see-local = do
  t <- local/meta/types
  guard (t.name == \"MainType\" || t.name == \"OtherType\" || t.name == \"LibType\" || t.name == \"BaseType\")
  insert Seen { scope = \"local\", ty = t.symbol }

meta rule see-package = do
  t <- package/meta/types
  guard (t.name == \"MainType\" || t.name == \"OtherType\" || t.name == \"LibType\" || t.name == \"BaseType\")
  insert Seen { scope = \"package\", ty = t.symbol }

meta rule see-world = do
  t <- world/meta/types
  guard (t.name == \"MainType\" || t.name == \"OtherType\" || t.name == \"LibType\" || t.name == \"BaseType\")
  insert Seen { scope = \"world\", ty = t.symbol }

meta rule ctors-local = do
  c <- ctors-of local 'Other/OtherType
  insert Ctors { scope = \"local\", ty = c.owner, n = c.index }

meta rule ctors-package = do
  c <- ctors-of package 'Other/OtherType
  insert Ctors { scope = \"package\", ty = c.owner, n = c.index }

main: Int
main = lib-val
",
    )
    .unwrap();
    let inspect = |table: &str| {
        let out = cinch_cmd(&dir).args(["meta", "inspect", table, "app/Main.cinch"]).output().unwrap();
        assert!(out.status.success(), "inspect {table}: {}", String::from_utf8_lossy(&out.stderr));
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        let mut rows: Vec<String> = text
            .lines()
            .filter(|l| l.starts_with('"'))
            .map(|l| l.split('|').map(str::trim).collect::<Vec<_>>().join(" "))
            .collect();
        rows.sort();
        rows
    };
    assert_eq!(
        inspect("package/Main/Seen"),
        vec![
            "\"local\" 'Main/MainType",
            "\"package\" 'Lib/LibType",
            "\"package\" 'Main/MainType",
            "\"package\" 'Other/OtherType",
            "\"world\" 'Base0/BaseType",
            "\"world\" 'Lib/LibType",
            "\"world\" 'Main/MainType",
            "\"world\" 'Other/OtherType",
        ]
    );
    assert_eq!(inspect("package/Main/Ctors"), vec!["\"package\" 'Other/OtherType 0"], "Other's constructor is in the package, not in Main");
    let _ = std::fs::remove_dir_all(&dir);
}

const VISIBILITY_LIB: &str = r#"import meta/compiler (local, package, world)

export Describe, describe, Pub, Abs, Rec, lib-pub

signature Describe a
  describe: a -> Int

data Pub
  | Pub

data Abs
  | MkAbs Int

data Rec = { ra: Int, rb: Int }

data Hidden = { sa: Int }

lib-pub: Int
lib-pub = 1

lib-priv: Int
lib-priv = 2

instance Describe Hidden
  describe _ = 3

named instance Twin: Describe Pub
  describe _ = 1

meta table LibSees = { what: String, sym: Symbol, exported: Bool }

meta rule lib-types = do
  t <- package/meta/types
  guard (t.name == "Hidden" || t.name == "Pub")
  insert LibSees { what = "type", sym = t.symbol, exported = t.is_exported }

meta rule lib-fields = do
  f <- package/meta/fields
  guard (f.owner == 'Lib/Hidden)
  insert LibSees { what = f.name, sym = f.owner, exported = False }

meta rule lib-fns = do
  f <- package/meta/functions
  guard (f.name == "lib-priv")
  insert LibSees { what = "fn", sym = f.symbol, exported = f.is_exported }
"#;

const VISIBILITY_MAIN: &str = r#"import Lib
import crypto/des
import meta/compiler (local, package, world)
import meta/derive (has-instance)

meta table Types = { scope: String, sym: Symbol, exported: Bool }
meta table Fns = { scope: String, sym: Symbol }
meta table Members = { scope: String, owner: Symbol, name: String }
meta table Insts = { scope: String, sym: Symbol, head: Symbol }
meta table Has = { ty: Symbol, has: Bool }

data MainType
  | MainType

named instance Twin: Describe MainType
  describe _ = 4

meta rule types-package = do
  t <- package/meta/types
  guard (t.name == "Pub" || t.name == "Abs" || t.name == "Rec" || t.name == "Hidden" || t.name == "DesCipher" || t.name == "DesSchedule")
  insert Types { scope = "package", sym = t.symbol, exported = t.is_exported }

meta rule types-world = do
  t <- world/meta/types
  guard (t.name == "Pub" || t.name == "Abs" || t.name == "Rec" || t.name == "Hidden" || t.name == "DesCipher" || t.name == "DesSchedule")
  insert Types { scope = "world", sym = t.symbol, exported = t.is_exported }

meta rule fns-package = do
  f <- package/meta/functions
  guard (f.name == "lib-pub" || f.name == "lib-priv")
  insert Fns { scope = "package", sym = f.symbol }

meta rule fns-world = do
  f <- world/meta/functions
  guard (f.name == "lib-pub" || f.name == "lib-priv")
  insert Fns { scope = "world", sym = f.symbol }

meta rule fields-package = do
  f <- package/meta/fields
  guard (f.owner == 'Lib/Rec || f.owner == 'Lib/Hidden)
  insert Members { scope = "package", owner = f.owner, name = f.name }

meta rule fields-world = do
  f <- world/meta/fields
  guard (f.owner == 'Lib/Rec || f.owner == 'Lib/Hidden)
  insert Members { scope = "world", owner = f.owner, name = f.name }

meta rule ctors-package = do
  c <- package/meta/ctors
  guard (c.owner == 'Lib/Pub || c.owner == 'Lib/Abs)
  insert Members { scope = "package", owner = c.owner, name = c.name }

meta rule insts-package = do
  i <- package/meta/instances
  guard (i.signature == 'Lib/Describe)
  insert Insts { scope = "package", sym = i.symbol, head = i.head_ctor }

meta rule insts-world = do
  i <- world/meta/source-instances
  guard (i.signature == 'Lib/Describe)
  insert Insts { scope = "world", sym = i.symbol, head = i.head_ctor }

meta rule has = do
  t <- local/meta/types
  insert Has { ty = 'Lib/Hidden, has = has-instance package 'Lib/Describe 'Lib/Hidden }

main: Int
main = lib-pub
"#;

/// Of another package, a `package` or `world` reflection read sees only
/// what its modules export (specification section 3.3), while the
/// package's own rules see all of it. `App` imports `Lib`, which exports
/// `Pub`, `Abs` (without its constructor), `Rec` and `lib-pub`, and keeps
/// `Hidden` and `lib-priv` private; `App` imports the base's `crypto/des`
/// too, which exports `DesCipher` and keeps `DesSchedule`. Instances are
/// global: an instance on the private `Hidden` is visible, and the named
/// instances `Twin` of `Lib` and `Main` are two rows, each qualified by its
/// module.
#[test]
fn reflection_reads_see_only_another_packages_exports() {
    let dir = scratch_dir("exports");
    std::fs::create_dir_all(dir.join("lib")).unwrap();
    std::fs::create_dir_all(dir.join("app")).unwrap();
    std::fs::write(dir.join("packages.toml"), "[workspace]\nmembers = [\"app\", \"lib\"]\n").unwrap();
    std::fs::write(
        dir.join("lib/package.toml"),
        "schema = 2\nname = \"acme/lib\"\nversion = \"0.1.0\"\n\n[[modules]]\npath = \"Lib.cinch\"\nname = \"Lib\"\nexposed = true\n",
    )
    .unwrap();
    std::fs::write(dir.join("lib/Lib.cinch"), VISIBILITY_LIB).unwrap();
    std::fs::write(
        dir.join("app/package.toml"),
        "schema = 2\nname = \"acme/app\"\nversion = \"0.1.0\"\n\n[[modules]]\npath = \"Main.cinch\"\nname = \"Main\"\nexposed = true\n\n[dependencies]\n\"acme/lib\" = { path = \"../lib\" }\n",
    )
    .unwrap();
    std::fs::write(dir.join("app/Main.cinch"), VISIBILITY_MAIN).unwrap();
    let inspect = |table: &str| {
        let out = cinch_cmd(&dir).args(["meta", "inspect", table, "app/Main.cinch"]).output().unwrap();
        assert!(out.status.success(), "inspect {table}: {}", String::from_utf8_lossy(&out.stderr));
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        let mut rows: Vec<String> = text
            .lines()
            .filter(|l| l.starts_with('"') || l.starts_with('\''))
            .map(|l| l.split('|').map(str::trim).collect::<Vec<_>>().join(" "))
            .collect();
        rows.sort();
        rows
    };
    let exported_types = [
        "'Lib/Abs True",
        "'Lib/Pub True",
        "'Lib/Rec True",
        "'crypto/des/DesCipher True",
    ];
    let expected: Vec<String> =
        ["package", "world"].iter().flat_map(|scope| exported_types.iter().map(move |row| format!("\"{scope}\" {row}"))).collect();
    assert_eq!(inspect("package/Main/Types"), expected, "neither Lib's Hidden nor the base's DesSchedule is exported");
    assert_eq!(inspect("package/Main/Fns"), vec!["\"package\" 'Lib/lib-pub", "\"world\" 'Lib/lib-pub"]);
    assert_eq!(
        inspect("package/Main/Members"),
        vec![
            "\"package\" 'Lib/Pub \"Pub\"",
            "\"package\" 'Lib/Rec \"ra\"",
            "\"package\" 'Lib/Rec \"rb\"",
            "\"world\" 'Lib/Rec \"ra\"",
            "\"world\" 'Lib/Rec \"rb\"",
        ],
        "Abs is exported without its constructor, Hidden not at all"
    );
    let instances = ["'Lib/Twin 'Lib/Pub", "'Lib/_inst_24_1 'Lib/Hidden", "'Main/Twin 'Main/MainType"];
    let expected: Vec<String> =
        ["package", "world"].iter().flat_map(|scope| instances.iter().map(move |row| format!("\"{scope}\" {row}"))).collect();
    assert_eq!(inspect("package/Main/Insts"), expected);
    assert_eq!(inspect("package/Main/Has"), vec!["'Lib/Hidden True"]);
    assert_eq!(
        inspect("package/Lib/LibSees"),
        vec![
            "\"fn\" 'Lib/lib-priv False",
            "\"sa\" 'Lib/Hidden False",
            "\"type\" 'Lib/Hidden False",
            "\"type\" 'Lib/Pub True",
        ],
        "Lib's own rules see its private declarations"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A module with an export list derives for a type it keeps private: the
/// deriving clause activates the base's deriver for the module's
/// package, so the deriver reads the private type's rows whole.
#[test]
fn a_private_type_derives_through_the_base_derivers() {
    let dir = scratch_dir("private");
    std::fs::write(
        dir.join("Main.cinch"),
        "\
import relation/eq ((==))
import text/show (show)

export main

data Hidden = { a: Int } deriving (Eq, Show)

main: Int
main = if Hidden { a = 1 } == Hidden { a = 1 } && show (Hidden { a = 2 }) == \"Hidden { a = 2 }\" then 7 else 1
",
    )
    .unwrap();
    let exe = dir.join("app");
    let build = cinch_cmd(&dir).args(["build", "Main.cinch", "-o", exe.to_str().unwrap()]).output().unwrap();
    assert!(build.status.success(), "build: {}", String::from_utf8_lossy(&build.stderr));
    let run = std::process::Command::new(&exe).output().expect("run");
    assert_eq!(run.status.code(), Some(7));
    let _ = std::fs::remove_dir_all(&dir);
}
