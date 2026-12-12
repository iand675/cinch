//! The row builders of `meta/compiler` (relational metaprogramming
//! specification section 2.4). Each case runs a builder through a real rule
//! into its `compiler/*` sink on the real base, and asserts what the sink
//! does with the row: the diagnostic reported, the declaration usable, the
//! symbol refused, the artifact written, the test run, the wrapper applied.
//! The builders are ordinary Cinch, so a builder whose row the sink rejects
//! or misreads fails here.

use cinch::driver::check_sources_full_report;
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
    let dir = std::env::temp_dir().join(format!("cinch_meta_builders_{}_{tag}_{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create scratch dir");
    dir
}

/// Write `files` into a fresh directory and run `cinch check Main.cinch`:
/// whether it succeeded, and its output.
fn check_files(tag: &str, files: &[(&str, &str)]) -> (PathBuf, bool, String) {
    let dir = scratch_dir(tag);
    for (name, src) in files {
        std::fs::write(dir.join(name), src).unwrap();
    }
    let out = cinch_cmd(&dir).args(["check", "Main.cinch"]).output().expect("run cinch check");
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    (dir, out.status.success(), text)
}

/// The converged rows of the table `name`.
fn table_rows(rep: &cinch::check::StageReport, name: &str) -> Vec<Vec<cinch::meta_tables::MetaValue>> {
    rep.meta_tables.iter().find(|(n, _)| n.ends_with(name)).map(|(_, rows)| rows.clone()).unwrap_or_default()
}

/// The 1-based line of the first source line containing `needle`.
fn line_of(src: &str, needle: &str) -> u32 {
    src.lines().position(|l| l.contains(needle)).expect("needle in source") as u32 + 1
}

const DIAG_SRC: &str = "\
import meta/compiler (diag)

helper: Int -> Int
helper x = x

meta lint report = do
  f <- meta/functions { name = \"helper\" }
  insert compiler/Diagnostic (
    diag/warning \"W-ALL\" f.span \"warned\"
      |> diag/note f.span \"a note\"
      |> diag/notes [(f.span, \"second note\")]
      |> diag/path [(f.span, \"defined here\")]
      |> diag/for-symbol f.symbol
      |> diag/fix f.span \"helper2\" \"rename it\")
  insert compiler/Diagnostic (diag/warn \"W-SHORT\" f.span \"short\")
  insert compiler/Diagnostic (diag/hint \"H-ONE\" f.span \"hinted\")
  insert compiler/Diagnostic (diag/info \"I-ONE\" f.span \"informed\")

main: Int
main = helper 0
";

/// Each severity builder reaches `compiler/Diagnostic` with its code, span
/// and message, and the modifiers thread their fields onto the row.
#[test]
fn diag_builders_and_modifiers_reach_the_diagnostic_sink() {
    let _ = BASE.as_path();
    let (_, _, rep) = check_sources_full_report(DIAG_SRC, "Main.cinch").expect("warnings do not fail the check");
    let find = |code: &str| {
        rep.meta_diagnostics
            .iter()
            .find(|d| d.code == code)
            .unwrap_or_else(|| panic!("{code} missing: {:?}", rep.meta_diagnostics))
    };
    let all = find("W-ALL");
    assert_eq!(all.severity, "Warning");
    assert_eq!(all.message, "warned");
    let span = all.span;
    assert!(span.line() > 0, "the diagnostic carries the helper's span");
    assert_eq!(all.notes, vec![(span, "a note".to_string()), (span, "second note".to_string())]);
    assert_eq!(all.code_flow, vec![(span, "defined here".to_string())]);
    assert_eq!(all.target.as_deref(), Some("Main/helper"));
    let edit = all.suggest_edit.as_ref().expect("diag/fix sets the suggested edit");
    assert_eq!((edit.span, edit.replacement.as_str(), edit.description.as_str()), (span, "helper2", "rename it"));
    assert_eq!(find("W-SHORT").severity, "Warning");
    assert_eq!(find("H-ONE").severity, "Hint");
    assert_eq!(find("I-ONE").severity, "Info");
    assert!(find("H-ONE").notes.is_empty() && find("H-ONE").target.is_none());
}

/// `diag/error` builds an `Error` row, which fails the build at its span.
#[test]
fn diag_error_fails_the_check_with_its_code_and_message() {
    let src = "\
import meta/compiler (diag)

helper: Int -> Int
helper x = x

meta lint report = do
  f <- meta/functions { name = \"helper\" }
  insert compiler/Diagnostic (diag/error \"E-HELPER\" f.span \"no helpers\")

main: Int
main = helper 0
";
    let (dir, ok, out) = check_files("diag_error", &[("Main.cinch", src)]);
    assert!(!ok, "an Error diagnostic fails the check:\n{out}");
    assert!(out.contains("E-HELPER") && out.contains("no helpers"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// `decl/here` builds a row of whichever declaration sink the `insert`
/// names, and each generated declaration is usable from `main`; the row's
/// origin is the span of the builder call.
#[test]
fn decl_here_emits_usable_type_instance_and_value_declarations() {
    let src = "\
import meta/compiler (decl)

meta gen-type: TypeDeclAst
meta gen-type = quote-type
  data Color | Red | Green

signature Count a
  count-of: a -> Int

meta gen-inst: InstanceDeclAst
meta gen-inst = quote-instance
  instance Count Bool
    count-of _ = 7

meta gen-answer: Symbol -> ValueDeclAst
meta gen-answer name = quote-value
  $(name): Int
  $(name) = 35

meta rule emit-type = do
  insert compiler/TypeDecl (decl/here gen-type)

meta rule emit-inst = do
  insert compiler/InstanceDecl (decl/here gen-inst)

meta rule emit-value = do
  insert compiler/ValueDecl (decl/here (gen-answer 'answer))

pick: Color -> Int
pick c = case c of
  Red -> 1
  Green -> 0

main: Int
main = pick Green + count-of True + answer
";
    let _ = BASE.as_path();
    let (_, _, rep) = check_sources_full_report(src, "Main.cinch").expect("generated declarations check");
    let rows = table_rows(&rep, "compiler/ValueDecl");
    let call = line_of(src, "insert compiler/ValueDecl");
    assert!(
        rows.iter().any(|row| matches!(
            row.as_slice(),
            [cinch::meta_tables::MetaValue::ModulePath(m), _, cinch::meta_tables::MetaValue::Span(line, _)]
                if m == "Main" && *line == call
        )),
        "the row names the rule's module and the call's span: {rows:?}"
    );
    let dir = scratch_dir("decl_run");
    std::fs::write(dir.join("Main.cinch"), src).unwrap();
    let exe = dir.join("app");
    let build = cinch_cmd(&dir).args(["build", "Main.cinch", "-o", exe.to_str().unwrap()]).output().unwrap();
    assert!(build.status.success(), "build: {}", String::from_utf8_lossy(&build.stderr));
    let run = std::process::Command::new(&exe).output().expect("run");
    assert_eq!(run.status.code(), Some(42), "Green is 0, the instance gives 7, answer is 35");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A declaration of the wrong kind for its sink is a type error when the
/// rule is checked, before any rule runs.
#[test]
fn decl_here_refuses_a_declaration_of_the_wrong_kind() {
    let src = "\
import meta/compiler (decl)

meta gen-val: ValueDeclAst
meta gen-val = quote-value
  v: Int
  v = 1

meta rule wrong = do
  insert compiler/TypeDecl (decl/here gen-val)

main: Int
main = 0
";
    let (dir, ok, out) = check_files("decl_wrong", &[("Main.cinch", src)]);
    assert!(!ok && out.contains("no instance for DeclRow CompilerTypeDecl ValueDeclAst"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// `hide/symbol` removes the symbol from the module's scope; a reference is
/// refused with the rule's reason.
#[test]
fn hide_symbol_refuses_a_hidden_reference() {
    let src = "\
import meta/compiler (hide)

secret-api: Int -> Int
secret-api x = x

meta rule hide-secret = do
  m <- meta/modules { path = module-path \"Main\" }
  insert compiler/HideSymbol (hide/symbol m.path 'Main/secret-api \"internal only\")

main: Int
main = secret-api 5
";
    let _ = BASE.as_path();
    let err = check_sources_full_report(src, "Main.cinch").map(|_| ()).expect_err("the reference is hidden");
    let msg = err.to_string();
    assert!(msg.contains("E-META-HIDDEN-SYMBOL") && msg.contains("internal only"), "{msg}");
}

/// `lint/allow` on a symbol suppresses that symbol's warning; `lint/deny`
/// everywhere turns a warning into an error.
#[test]
fn lint_allow_suppresses_and_lint_deny_upgrades() {
    let allow = "\
import meta/compiler (diag, lint, OnSymbol)

quiet: Int -> Int
quiet x = x

loud: Int -> Int
loud x = x

meta rule allow-quiet = do
  f <- meta/functions { name = \"quiet\" }
  insert compiler/AllowLint (lint/allow (OnSymbol f.symbol) \"W-NOISE\" \"known\")

meta lint noise = do
  f <- meta/functions
  guard (f.name == \"quiet\" || f.name == \"loud\")
  insert compiler/Diagnostic (diag/warning \"W-NOISE\" f.span f.name |> diag/for-symbol f.symbol)

main: Int
main = quiet (loud 0)
";
    let (dir, ok, out) = check_files("lint_allow", &[("Main.cinch", allow)]);
    assert!(ok, "{out}");
    assert!(out.contains("W-NOISE") && out.contains("loud"), "the unallowed warning stays:\n{out}");
    assert!(!out.contains("quiet"), "the allowed warning is suppressed:\n{out}");
    let _ = std::fs::remove_dir_all(&dir);

    let deny = "\
import meta/compiler (diag, lint, Everywhere)

loud: Int -> Int
loud x = x

meta rule deny-loud = do
  m <- meta/modules { path = module-path \"Main\" }
  insert compiler/DenyLint (lint/deny Everywhere \"W-LOUD\")

meta lint warn-loud = do
  f <- meta/functions { name = \"loud\" }
  insert compiler/Diagnostic (diag/warning \"W-LOUD\" f.span \"loud warns\")

main: Int
main = loud 0
";
    let (dir, ok, out) = check_files("lint_deny", &[("Main.cinch", deny)]);
    assert!(!ok && out.contains("W-LOUD") && out.contains("loud warns"), "a denied warning fails:\n{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// `artifact/text` writes its content under `build/artifacts/`.
#[test]
fn artifact_text_is_written() {
    let src = "\
import meta/compiler (artifact)

meta rule write = do
  m <- meta/modules { path = module-path \"Main\" }
  insert compiler/Artifact (artifact/text \"notes/out.txt\" (\"written by \" <> module-path-name m.path))

main: Int
main = 0
";
    let src = format!("import algebra/semigroup ((<>))\n{src}");
    let (dir, ok, out) = check_files("artifact", &[("Main.cinch", &src)]);
    assert!(ok, "{out}");
    let written = std::fs::read_to_string(dir.join("build/artifacts/notes/out.txt")).expect("artifact file");
    assert_eq!(written, "written by Main");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A `test/guard-mutation` row is discovered and run by the meta test
/// runner, which fails it when the guard is not load-bearing; a `test/unit`
/// row reaches the sink, which names it when it
/// refuses the kind it cannot run yet.
#[test]
fn test_builders_reach_the_test_runner() {
    let _ = BASE.as_path();
    let dir = scratch_dir("tests");
    std::fs::write(
        dir.join("package.toml"),
        "schema = 2\nname = \"acme/guard\"\nversion = \"0.1.0\"\nprelude = \"none\"\n\n[[modules]]\npath = \"Main.cinch\"\nname = \"Main\"\nexposed = true\n",
    )
    .unwrap();
    let src = "\
module Main
  import meta/compiler (test)
  data Option a | None | Some a
  data State = { guarded: Bool, bad: Bool }

  not-b: Bool -> Bool
  not-b b = if b then False else True

  apply-kernel: State -> State
  apply-kernel s =
    if s.guarded
    then State { guarded = True, bad = False }
    else State { guarded = True, bad = True }

  step: State -> Option State
  step s = Some (apply-kernel s)

  machine SafeM
    state = State
    init = State { guarded = True, bad = False }
    max_states = 16
    actions = [step]

  #[invariant(SafeM)]
  notBad: State -> Bool
  notBad s = not-b s.bad

  meta rule emit-guard-test = do
    f <- meta/functions { name = \"apply-kernel\" }
    insert compiler/Test (test/guard-mutation \"guard_check\" f.symbol f.span |> test/tags [\"kernel\"] |> test/timeout-ms 500)

  main: Int
  main = 0
";
    std::fs::write(dir.join("Main.cinch"), src).unwrap();
    cinch::driver::run_meta_tests_for_file(&dir.join("Main.cinch"), None).expect("the guard is load-bearing");
    // With an invariant that holds whatever the guard does, removing the
    // guard breaks nothing, and the discovered test fails.
    std::fs::write(dir.join("Main.cinch"), src.replace("notBad s = not-b s.bad", "notBad _ = True")).unwrap();
    let err = cinch::driver::run_meta_tests_for_file(&dir.join("Main.cinch"), None)
        .expect_err("a vacuous invariant lets the mutated guard survive")
        .to_string();
    assert!(err.contains("E-META-TEST-FAILED"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);

    let unit = "\
import meta/compiler (test)

meta rule register = do
  f <- meta/functions { name = \"main\" }
  insert compiler/Test (test/unit \"unit_check\" f.symbol f.span)

main: Int
main = 0
";
    let (dir, ok, out) = check_files("unit_test", &[("Main.cinch", unit)]);
    assert!(!ok && out.contains("E-META-UNSUPPORTED-SINK") && out.contains("unit_check"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// `wrap/around` with `wrap/priority` installs the middleware, which
/// changes the result.
#[test]
fn wrap_around_is_applied() {
    let src = "\
import meta/compiler (wrap)

with-bump: Symbol -> (Int -> Int) -> Int -> Int
with-bump m proceed x = case proceed x of
  41 -> 42
  _ -> 0

compute: Int -> Int
compute x = x

meta rule wrap-compute = do
  f <- package/meta/functions
  guard (f.symbol == 'Main/compute)
  insert compiler/WrapFn (wrap/around f.symbol 'Main/with-bump |> wrap/priority 20 |> wrap/exclusive)

main: Unit -> Int
main u = compute 41
";
    let dir = scratch_dir("wrap");
    std::fs::write(dir.join("Main.cinch"), src).unwrap();
    let exe = dir.join("app");
    let build = cinch_cmd(&dir).args(["build", "Main.cinch", "-o", exe.to_str().unwrap()]).output().unwrap();
    assert!(build.status.success(), "build: {}", String::from_utf8_lossy(&build.stderr));
    let run = std::process::Command::new(&exe).output().expect("run");
    assert_eq!(run.status.code(), Some(42), "the Around wrapper runs");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A builder defined in another module reads the calling rule's module and
/// the span of the call through `RuleSite`.
#[test]
fn rule_site_reaches_a_builder_in_another_module() {
    let helper = "\
import meta/compiler (diag)
export site-warning

site-warning: (site: RuleSite) => String -> CompilerDiagnostic
site-warning code = diag/warn code current-span (module-path-name current-module)
";
    let main = "\
import helper

meta lint report = do
  f <- meta/functions { name = \"main\" }
  insert compiler/Diagnostic (site-warning \"W-SITE\")

main: Int
main = 0
";
    let (dir, ok, out) = check_files("site", &[("helper.cinch", helper), ("Main.cinch", main)]);
    assert!(ok, "{out}");
    let line = line_of(main, "(site-warning");
    assert!(out.contains(&format!("Main:{line}: warning [W-SITE]: Main")), "module and span of the rule's call:\n{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// `decl/in` adds a declaration to the module and at the origin the rule
/// names; the member is declared as `(in)` in `meta/compiler`.
#[test]
fn decl_in_targets_the_named_module_and_origin() {
    let src = "\
import meta/compiler (decl)

meta gen-val: ValueDeclAst
meta gen-val = quote-value
  injected: Int
  injected = 5

helper: Int -> Int
helper x = x

meta rule inject = do
  f <- meta/functions { name = \"helper\" }
  m <- meta/modules { path = module-path \"Main\" }
  insert compiler/ValueDecl (decl/in m.path f.span gen-val)

main: Int
main = helper injected
";
    let _ = BASE.as_path();
    let (_, _, rep) = check_sources_full_report(src, "Main.cinch").expect("the injected value checks");
    let rows = table_rows(&rep, "compiler/ValueDecl");
    let helper = line_of(src, "helper: Int -> Int");
    assert!(
        rows.iter().any(|row| matches!(
            row.as_slice(),
            [cinch::meta_tables::MetaValue::ModulePath(m), _, cinch::meta_tables::MetaValue::Span(line, _)]
                if m == "Main" && *line == helper
        )),
        "the row's origin is the span the rule gave: {rows:?}"
    );
}

/// `wrap/meta` sets the static metadata the wrapper receives; the member is
/// declared as `(meta)`.
#[test]
fn wrap_meta_sets_the_static_metadata() {
    let src = "\
import meta/compiler (wrap)

observe-call: Symbol -> Unit
observe-call _ = ()

compute: Int -> Int
compute x = x

meta rule trace = do
  f <- package/meta/functions
  guard (f.symbol == 'Main/compute)
  insert compiler/WrapFn (wrap/observe f.symbol 'Main/observe-call |> wrap/meta (DynSymbol 'Main/span-name))

main: Int
main = compute 0
";
    let _ = BASE.as_path();
    let (_, _, rep) = check_sources_full_report(src, "Main.cinch").expect("the wrap checks");
    let rows = table_rows(&rep, "compiler/WrapFn");
    assert!(
        rows.iter().any(|row| matches!(row.get(6), Some(cinch::meta_tables::MetaValue::Symbol(s)) if s == "Main/span-name")),
        "static_meta is the value wrap/meta gave: {rows:?}"
    );
}

/// A keyword is a member name only when escaped: `(in)` declares and
/// exports `decl/in`, and the bare keyword at a definition site is refused
/// with a diagnostic that says how to write it.
#[test]
fn keyword_member_names_are_written_in_parentheses() {
    let escaped = "\
module decl
  export (in), (meta)
  (in): Int -> Int
  (in) x = x + 1
  (meta): Int -> Int
  (meta) x = x + 2

main: Int
main = decl/in (decl/meta 0)
";
    let (dir, ok, out) = check_files("kw_escaped", &[("Main.cinch", escaped)]);
    assert!(ok, "{out}");
    let _ = std::fs::remove_dir_all(&dir);
    for (tag, src, hint) in [
        ("kw_in", "module decl\n  export in\n  in: Int -> Int\n  in x = x\n\nmain: Int\nmain = 0\n", "`(in)`"),
        ("kw_meta_export", "module wrap\n  export meta\n\nmain: Int\nmain = 0\n", "`(meta)`"),
        ("kw_meta_decl", "meta: Int -> Int\nmeta x = x\n\nmain: Int\nmain = 0\n", "`(meta)`"),
    ] {
        let (dir, ok, out) = check_files(tag, &[("Main.cinch", src)]);
        assert!(!ok && out.contains(hint), "{tag}: {out}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Build `src` as `Main.cinch` and run it: its exit code.
fn build_and_run(tag: &str, src: &str) -> i32 {
    let dir = scratch_dir(tag);
    std::fs::write(dir.join("Main.cinch"), src).unwrap();
    let exe = dir.join("app");
    let build = cinch_cmd(&dir).args(["build", "Main.cinch", "-o", exe.to_str().unwrap()]).output().unwrap();
    assert!(
        build.status.success(),
        "{tag}: build failed\n{}{}",
        String::from_utf8_lossy(&build.stdout),
        String::from_utf8_lossy(&build.stderr)
    );
    let run = std::process::Command::new(&exe).output().expect("run");
    let _ = std::fs::remove_dir_all(&dir);
    run.status.code().expect("exit code")
}

/// An enum built from data: the type name and its constructors are
/// spliced (`$(#ctors ...)`), and the label maps match the constructors by
/// spliced constructor patterns and the labels by string literal patterns
/// (`quoteString` code in a pattern position).
#[test]
fn spliced_constructors_and_patterns_build_an_enum_from_data() {
    let src = "\
import meta/compiler (decl)
import data/list
import data/option
import relation/eq ((==))

signature Labeled e
  to-label: e -> String
  from-label: String -> Option e

meta table Label = { name: String, ctor: Symbol }

fact Label { name = \"red\", ctor = 'Red }
fact Label { name = \"dark green\", ctor = 'DarkGreen }

meta ctor: Symbol -> TypeDeclAst
meta ctor c = quote-type
  data Slot
    | $(c)

meta to-alt: Label -> ExprAst
meta to-alt l = quote-value { case () of $(l.ctor) -> $(quoteString l.name) }

meta from-alt: Label -> ExprAst
meta from-alt l = quote-value { case () of $(quoteString l.name) -> Some $(sym-to-name l.ctor) }

meta rule gen = do
  ls <- sort-by (.name) Label
  let ctors = map (\\l -> ctor l.ctor) ls
  let tos = map to-alt ls
  let froms = map from-alt ls
  insert compiler/TypeDecl (decl/here (quote-type
    data $('Color)
      | $(#ctors ctors)))
  insert compiler/InstanceDecl (decl/here (quote-instance
    instance Labeled $('Color)
      to-label c = case c of
        $(#alts tos)
      from-label s = case s of
        $(#alts froms)
        _ -> None))

main: Int
main = case (from-label \"dark green\", from-label \"blue\": Option Color) of
  (Some DarkGreen, None) -> if to-label Red == \"red\" then 42 else 1
  _ -> 2
";
    let _ = BASE.as_path();
    assert_eq!(build_and_run("splice_enum", src), 42);
}

/// Record fields built from data: each spliced declaration contributes a
/// field named by a splice, its own type parameter read as the receiving
/// record's, and a quoted type may name a promoted constructor.
#[test]
fn spliced_fields_take_their_names_and_the_receivers_parameters() {
    let src = "\
import meta/compiler (decl)
import data/option

data Mode | Fast | Slow

data Tag (m: Mode) a = { payload: a }

meta field: Symbol -> TypeExpr -> TypeDeclAst
meta field name t = quote-type
  data Slot ctx = { $(name): Tag $(t) ctx }

meta rule gen = do
  let left = field 'left (quote-type { Fast })
  let right = field 'right (quote-type { Slow })
  insert compiler/TypeDecl (decl/here (quote-type
    data Pair ctx = {
      $(#fields [left, right])
    }))

pair: Pair Int
pair = Pair (Tag 40) (Tag 2)

main: Int
main = pair.left.payload + pair.right.payload
";
    let _ = BASE.as_path();
    assert_eq!(build_and_run("splice_fields", src), 42);
}

/// Every row a `snapshot` fills records the declaring module in its
/// `snapshot_module` column, whatever the payload says.
#[test]
fn snapshot_rows_record_the_declaring_module() {
    let src = "\
import data/reflect (ModulePath)

meta table Item = { snapshot_module: ModulePath, name: String }

snapshot items into Item = \"[{\\\"name\\\": \\\"a\\\", \\\"snapshot_module\\\": \\\"elsewhere\\\"}, {\\\"name\\\": \\\"b\\\"}]\"

main: Int
main = 0
";
    let _ = BASE.as_path();
    let (_, _, rep) = check_sources_full_report(src, "Main.cinch").expect("the snapshot checks");
    let rows = table_rows(&rep, "/Item");
    assert_eq!(rows.len(), 2, "{rows:?}");
    for row in &rows {
        assert!(
            matches!(row.first(), Some(cinch::meta_tables::MetaValue::ModulePath(m)) if m == "Main"),
            "{rows:?}"
        );
    }
}

/// An aggregate after a draw reads that draw's row: `to-list` of a keyed
/// query on `o.id` collects each owner's own items.
#[test]
fn an_aggregate_reads_the_rows_drawn_before_it() {
    let src = "\
import data/list

meta table Owner = { id: Int }
meta table Owned = { owner: Int, item: String }
meta table Holding = { owner: Int, items: Nat }

fact Owner { id = 1 }
fact Owner { id = 2 }
fact Owned { owner = 1, item = \"a\" }
fact Owned { owner = 1, item = \"b\" }
fact Owned { owner = 2, item = \"c\" }

meta rule tally = do
  o <- Owner
  items <- to-list (Owned { owner = o.id })
  insert Holding { owner = o.id, items = list-length items }

main: Int
main = 0
";
    let _ = BASE.as_path();
    let (_, _, rep) = check_sources_full_report(src, "Main.cinch").expect("the rule checks");
    let mut rows: Vec<String> = table_rows(&rep, "/Holding").iter().map(|r| format!("{r:?}")).collect();
    rows.sort();
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert!(rows[0].contains("Int(1)") && rows[0].contains("Nat(2)"), "{rows:?}");
    assert!(rows[1].contains("Int(2)") && rows[1].contains("Nat(1)"), "{rows:?}");
}

/// Write `files` into a fresh directory, build `Main.cinch` and run it:
/// the exit status, or the build's output when it fails.
fn run_files(tag: &str, files: &[(&str, &str)]) -> Result<i32, String> {
    let dir = scratch_dir(tag);
    for (name, src) in files {
        std::fs::write(dir.join(name), src).unwrap();
    }
    let exe = dir.join("app");
    let build = cinch_cmd(&dir).args(["build", "Main.cinch", "-o", exe.to_str().unwrap()]).output().unwrap();
    let result = if build.status.success() {
        let run = std::process::Command::new(&exe).output().expect("run");
        Ok(run.status.code().expect("exit status"))
    } else {
        Err(format!("{}{}", String::from_utf8_lossy(&build.stdout), String::from_utf8_lossy(&build.stderr)))
    };
    let _ = std::fs::remove_dir_all(&dir);
    result
}

const LEAF: &str = "\
export seven

seven: Int
seven = 7
";

/// `Mid` imports `Leaf`; `Main` imports only `Mid`.
const MID: &str = "\
import Leaf
export ready

ready: Int
ready = 0
";

/// `quoteRef` turns a symbol into code referring to that declaration,
/// whatever the module the code lands in imports: `Main` never imports
/// `Leaf`.
#[test]
fn quote_ref_reaches_a_declaration_the_target_does_not_import() {
    let main = "\
import Mid
import meta/compiler (decl)

meta rule emit = do
  insert compiler/ValueDecl (decl/here (quote-value
    answer: Int
    answer = $(quoteRef 'Leaf/seven) * 6))

main: Int
main = answer
";
    let _ = BASE.as_path();
    assert_eq!(run_files("ref_far", &[("Leaf.cinch", LEAF), ("Mid.cinch", MID), ("Main.cinch", main)]), Ok(42));
}

/// A rule in a library module may refer to a private declaration of the
/// module its code lands in: the code sees what that module sees.
#[test]
fn quote_ref_reaches_the_landing_modules_own_private_declaration() {
    let leaf = "\
export seven

secret: Int
secret = 6

seven: Int
seven = from-secret
";
    let rules = "\
import meta/compiler (decl, package)
export marker

marker: Int
marker = 0

meta rule emit = do
  m <- package/meta/modules { path = module-path \"Leaf\" }
  insert compiler/ValueDecl (decl/in m.path m.span (quote-value
    from-secret: Int
    from-secret = $(quoteRef 'Leaf/secret) + 1))
";
    let main = "\
import Leaf
import Rules

main: Int
main = seven * 6 + marker
";
    let _ = BASE.as_path();
    assert_eq!(run_files("ref_own", &[("Leaf.cinch", leaf), ("Rules.cinch", rules), ("Main.cinch", main)]), Ok(42));
}

/// A rule cannot hand another module a reference to its own private
/// declaration: the code lands in `Main`, which could not name it.
#[test]
fn quote_ref_refuses_a_private_declaration_of_another_module() {
    let rules = "\
import meta/compiler (decl, package)
export marker

marker: Int
marker = 0

hidden: Int
hidden = 1

meta rule emit = do
  m <- package/meta/modules { path = module-path \"Main\" }
  insert compiler/ValueDecl (decl/in m.path m.span (quote-value
    leaked: Int
    leaked = $(quoteRef 'Rules/hidden)))
";
    let main = "\
import Rules

main: Int
main = leaked + marker
";
    let (dir, ok, out) = check_files("ref_private", &[("Rules.cinch", rules), ("Main.cinch", main)]);
    assert!(!ok, "the reference must be refused:\n{out}");
    assert!(out.contains("'Rules/hidden") && out.contains("not exported from `Rules`") && out.contains("`Main`"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A symbol naming no declaration is an error where it is spliced.
#[test]
fn quote_ref_of_an_unknown_symbol_is_an_error() {
    let main = "\
import Leaf
import meta/compiler (decl)

meta rule emit = do
  insert compiler/ValueDecl (decl/here (quote-value
    answer: Int
    answer = $(quoteRef 'Leaf/eight)))

main: Int
main = answer + seven
";
    let (dir, ok, out) = check_files("ref_unknown", &[("Leaf.cinch", LEAF), ("Main.cinch", main)]);
    assert!(!ok, "{out}");
    assert!(out.contains("no value or constructor `eight` is declared in module `Leaf`"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A reference `quoteRef` makes still obeys `compiler/HideSymbol` where it
/// lands.
#[test]
fn quote_ref_of_a_hidden_symbol_is_refused() {
    let main = "\
import Leaf
import meta/compiler (decl, hide)

meta rule hide-seven = do
  m <- meta/modules { path = module-path \"Main\" }
  insert compiler/HideSymbol (hide/symbol m.path 'Leaf/seven \"use eight\")

meta rule emit = do
  insert compiler/ValueDecl (decl/here (quote-value
    answer: Int
    answer = $(quoteRef 'Leaf/seven)))

main: Int
main = answer
";
    let (dir, ok, out) = check_files("ref_hidden", &[("Leaf.cinch", LEAF), ("Main.cinch", main)]);
    assert!(!ok, "{out}");
    assert!(out.contains("E-META-HIDDEN-SYMBOL") && out.contains("use eight"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A record field's attributes reach the typed `attr/<name>` table (the
/// owning type as target, the field in `field`) and `meta/fields.attrs`;
/// a declaration's attribute has no field.
#[test]
fn field_attributes_reach_the_attribute_tables() {
    let src = "\
meta attr help (text: String) on Field
meta attr note (text: String) on Function

data Opts = {
  #[help(\"who to greet\")]
  name: String,
  loud: Bool,
}

#[note(\"entry\")]
main: Int
main = 0

meta table Seen = { what: String }

meta rule read-them = do
  h <- attr/help
  n <- attr/note
  f <- meta/fields { owner = 'Main/Opts }
  insert Seen { what = f.name }
";
    use cinch::meta_tables::MetaValue::{List, Option as Opt, String as Str, Symbol};
    let _ = BASE.as_path();
    let (_, _, rep) = check_sources_full_report(src, "Main.cinch").expect("field attributes check");
    let help = table_rows(&rep, "attr/help");
    assert_eq!(help.len(), 1, "{help:?}");
    assert!(
        matches!(help[0].as_slice(), [Symbol(t), _, _, Opt(Some(f)), Str(text)]
            if t == "Main/Opts" && **f == Str("name".into()) && text == "who to greet"),
        "{help:?}"
    );
    let note = table_rows(&rep, "attr/note");
    assert!(matches!(note[0].as_slice(), [Symbol(t), _, _, Opt(None), Str(text)] if t == "Main/main" && text == "entry"), "{note:?}");
    let fields = table_rows(&rep, "meta/fields");
    let attrs_of = |name: &str| {
        fields
            .iter()
            .find(|row| matches!(&row[0], Symbol(o) if o == "Main/Opts") && row[2] == Str(name.into()))
            .map(|row| row[8].clone())
            .unwrap_or_else(|| panic!("field {name}: {fields:?}"))
    };
    let help_attr = cinch::meta_tables::MetaValue::Record {
        fields: vec![
            ("name".into(), Str("help".into())),
            (
                "args".into(),
                List(vec![cinch::meta_tables::MetaValue::Adt {
                    ctor: "data/reflect.AttrString".into(),
                    tag: 2,
                    fields: vec![Str("who to greet".into())],
                }]),
            ),
        ],
    };
    assert_eq!(attrs_of("name"), List(vec![help_attr]));
    assert_eq!(attrs_of("loud"), List(Vec::new()));
}

/// `quoteString` takes a string an ordinary function computed at compile
/// time, empty or not ASCII, as well as one written in the rule.
#[test]
fn quote_string_takes_a_computed_string() {
    let main = "\
import meta/compiler (decl)

pick: Bool -> String
pick b = if b then \"\" else \"h\u{e9}llo \u{2713}\"

meta rule emit = do
  insert compiler/ValueDecl (decl/here (quote-value
    empty: String
    empty = $(quoteString (pick True))))
  insert compiler/ValueDecl (decl/here (quote-value
    greeting: String
    greeting = $(quoteString (pick False))))

main: Int
main = if empty == \"\" && greeting == \"h\u{e9}llo \u{2713}\" then 0 else 1
";
    let _ = BASE.as_path();
    assert_eq!(run_files("computed_string", &[("Main.cinch", main)]), Ok(0));
}

/// A module header carries an attribute a `meta attr ... on Module`
/// declares: it is checked against that declaration, a rule reads it from
/// `meta/modules.attrs`, and its typed `attr/<name>` row names the module.
/// A name no declaration allows on a module is refused.
#[test]
fn a_module_header_carries_a_declared_meta_attr() {
    let main = "\
#![safe]

meta attr safe on Module

meta table SafeModule = { path: ModulePath }

meta rule safe-modules = do
  m <- meta/modules
  guard (has-attr-in m.attrs \"safe\")
  insert SafeModule { path = m.path }

main: Int
main = 0
";
    let (dir, ok, out) = check_files("module_attr", &[("Main.cinch", main)]);
    assert!(ok, "{out}");
    let inspect = |table: &str| {
        let out = cinch_cmd(&dir).args(["meta", "inspect", table, "Main.cinch"]).output().unwrap();
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    let safe = inspect("SafeModule");
    assert!(safe.contains("(1 rows)") && safe.lines().any(|l| l.trim() == "Main"), "{safe}");
    let rows = inspect("attr/safe");
    assert!(rows.contains("(1 rows)") && rows.contains("'Main"), "{rows}");
    let _ = std::fs::remove_dir_all(&dir);

    for (tag, src, expected) in [
        ("module_attr_unknown", "#![bogus]\n\nmain: Int\nmain = 0\n", "unknown module attribute `bogus`"),
        (
            "module_attr_misplaced",
            "#![tagged]\n\nmeta attr tagged on Type\n\nmain: Int\nmain = 0\n",
            "`#[tagged]` attaches to a `data` or `record` declaration",
        ),
        (
            "module_attr_arguments",
            "#![safe(3)]\n\nmeta attr safe on Module\n\nmain: Int\nmain = 0\n",
            "`#[safe]` takes no arguments",
        ),
    ] {
        let (dir, ok, out) = check_files(tag, &[("Main.cinch", src)]);
        assert!(!ok && out.contains(expected), "{tag}: expected `{expected}` in:\n{out}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// A lattice probe `v <- L[k]` reads the cell at the key an earlier draw
/// bound, row by row, and yields no row where that cell is `bottom`.
#[test]
fn a_lattice_probe_reads_each_rows_cell_and_skips_bottom() {
    let src = "\
meta lattice Seen (fn: Symbol): BoolOr
meta lattice Copied (fn: Symbol): BoolOr

meta rule seed-seen = do
  f <- meta/functions { name = \"leaf\" }
  join-cell Seen f.symbol True

meta rule copy = do
  c <- meta/calls
  v <- Seen[c.callee]
  join-cell Copied c.caller v

#[noinline]
leaf: Int -> Int
leaf x = x

#[noinline]
mid: Int -> Int
mid x = leaf x

main: Int
main = mid 1
";
    let (_, _, rep) = check_sources_full_report(src, "Main.cinch").expect("the probe rules check");
    let rows: Vec<(String, bool)> = table_rows(&rep, "Copied")
        .iter()
        .map(|row| {
            let caller = row[0].as_str_like().expect("a caller symbol").to_string();
            (caller, matches!(row[1], cinch::meta_tables::MetaValue::Bool(true)))
        })
        .collect();
    assert_eq!(rows, vec![("Main/mid".to_string(), true)], "{rows:?}");
}

/// Design walkthrough 7 ("Safe Cinch"), its code read verbatim from the
/// specification: in a `#![safe]` module every function that reaches a
/// `prim`, a `foreign import` or an `#[unsafe]` function without passing
/// a `#[trustworthy]` one is hidden, and in a `#![no-alloc]` module every
/// function that allocates on the heap is. The attributes it reads are
/// declared beside it.
#[test]
fn walkthrough_safe_and_no_alloc_modules_hide_what_they_forbid() {
    let spec = include_str!("../../design/relational-metaprogramming-proposal.md");
    let start = spec.find("-- meta/safe.cinch\n").expect("walkthrough 7's code in the specification");
    let walkthrough = &spec[start..start + spec[start..].find("```").expect("the end of walkthrough 7's code")];
    let safe = format!(
        "meta attr safe on Module\nmeta attr no-alloc on Module\nmeta attr unsafe on Fn\nmeta attr trustworthy on Fn\n\n{walkthrough}"
    );
    let lib = "\
export poke, wrapped, vetted, total, singleton, rc-probe

#[unsafe]
poke: Int -> Int
poke x = x

wrapped: Int -> Int
wrapped x = poke x

#[trustworthy]
vetted: Int -> Int
vetted x = poke x

total: Int -> Int
total x = x

singleton: Int -> List Int
singleton x = [x]

foreign import ccall \"rc_probe\" rc-probe: I64 -> [IO] I64
";
    let main = |header: &str, body: &str| format!("#![{header}]\nimport Safe\nimport Lib\n\nmain: Int\nmain = 0\n\n{body}\n");
    for (tag, header, body, refused) in [
        ("safe_unsafe", "safe", "use: Int -> Int\nuse x = poke x", Some("references hidden symbol `Lib/poke` in `Main`: transitively uses unsafe/prim/FFI code")),
        ("safe_spread", "safe", "use: Int -> Int\nuse x = wrapped x", Some("references hidden symbol `Lib/wrapped` in `Main`: transitively uses unsafe/prim/FFI code")),
        ("safe_trustworthy", "safe", "use: Int -> Int\nuse x = vetted x", None),
        ("safe_foreign", "safe", "use: I64 -> [IO] I64\nuse n = rc-probe n", Some("references hidden symbol `Lib/rc-probe` in `Main`")),
        ("safe_total", "safe", "use: Int -> Int\nuse x = total x", None),
        (
            "no_alloc_allocating",
            "no-alloc",
            "use: Int -> Int\nuse x = case singleton x of\n  Nil -> 0\n  _ -> 1",
            Some("references hidden symbol `Lib/singleton` in `Main`: allocates heap memory (forbidden in #![no-alloc] module)"),
        ),
        ("no_alloc_total", "no-alloc", "use: Int -> Int\nuse x = total x", None),
    ] {
        let src = main(header, body);
        let (dir, ok, out) =
            check_files(tag, &[("Safe.cinch", safe.as_str()), ("Lib.cinch", lib), ("Main.cinch", src.as_str())]);
        match refused {
            Some(expected) => assert!(!ok && out.contains("E-META-HIDDEN-SYMBOL") && out.contains(expected), "{tag}: expected `{expected}` in:\n{out}"),
            None => assert!(ok, "{tag}: {out}"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
