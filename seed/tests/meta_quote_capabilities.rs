//! What the retired Draft 0.2 structural builders (`Syntax.addConstructor`,
//! `Syntax.applyType`, `Syntax.tupleType`, `Syntax.specializeType`,
//! `Syntax.signatureType`, `Syntax.functionCode`, `Syntax.tupleCode`,
//! `Name.join`, ...) were for, written with their replacements: typed
//! quotations (`quote-type`, `quote-value`), typed `$( )` splices and
//! reflection (relational metaprogramming specification sections 2.4 and
//! 14.1). Each case generates declarations from a rule and runs or checks
//! the program that uses them.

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

fn scratch_dir(tag: &str) -> PathBuf {
    static CTR: AtomicU64 = AtomicU64::new(0);
    let n = CTR.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("cinch_meta_quote_{}_{tag}_{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create scratch dir");
    dir
}

/// Build `files` (the entry is `Main.cinch`) and run the program: its exit
/// code, or the build's output when it does not build.
fn build_and_run(tag: &str, files: &[(&str, &str)]) -> Result<i32, String> {
    let base = BASE.as_path();
    let dir = scratch_dir(tag);
    for (name, src) in files {
        std::fs::write(dir.join(name), src).unwrap();
    }
    let exe = dir.join("app");
    let build = std::process::Command::new(env!("CARGO_BIN_EXE_cinch"))
        .current_dir(&dir)
        .env("CINCH_BASE", base)
        .env("CINCH_STDLIB", base)
        .args(["build", "Main.cinch", "-o", exe.to_str().unwrap()])
        .output()
        .unwrap();
    if !build.status.success() {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(format!("{}{}", String::from_utf8_lossy(&build.stdout), String::from_utf8_lossy(&build.stderr)));
    }
    let code = std::process::Command::new(&exe).output().expect("run").status.code().expect("exit code");
    let _ = std::fs::remove_dir_all(&dir);
    Ok(code)
}

#[track_caller]
fn refuses(src: &str, needle: &str) {
    let _ = BASE.as_path();
    let err = check_sources_full_report(src, "Main.cinch").err().expect("must refuse").to_string();
    assert!(err.contains(needle), "{err}");
}

const DATA_SRC: &str = "\
import meta/compiler (decl)

data Payload = { item: List Int, count: Int }

meta box-type: TypeExpr -> TypeExpr -> TypeDeclAst
meta box-type a b = quote-type
  data Holder
    | Holder $(a) ($(a), $(b))

meta first-of: TypeExpr -> ValueDeclAst
meta first-of item = quote-value
  first: $(item) -> Int
  first xs = case xs of
    Cons x _ -> x
    Nil -> 0

meta rule emit-type = do
  m <- meta/modules { path = module-path \"Main\" }
  insert compiler/TypeDecl (decl/here (box-type (quote-type { List Int }) (quote-type { Int })))

meta rule emit-value = do
  item <- meta/fields { name = \"item\" }
  insert compiler/ValueDecl (decl/here (first-of item.field_type))

main: Int
main = case Holder [20] ([1], 22) of
  Holder xs (_, right) -> first xs + right
";

/// A constructor whose field types are spliced, one of them inside a
/// tuple type built around it (`Syntax.addConstructor`,
/// `Syntax.captureType`, `Syntax.tupleType`, `Syntax.specializeType`), and
/// a function whose signature takes a field's type from reflection
/// (`Syntax.signatureType`, `Syntax.declarationType`): the generated
/// declarations check their uses against the types they were given. A
/// type declaration cannot read `meta/fields`, which its own output
/// grows, so its types come from quotations.
#[test]
fn a_generated_constructor_takes_its_field_types_from_reflection() {
    assert_eq!(build_and_run("data", &[("Main.cinch", DATA_SRC)]), Ok(42));
    refuses(&DATA_SRC.replace("Holder [20] ([1], 22)", "Holder [20] ([1], True)"), "type mismatch");
}

const NAMES_SRC: &str = "\
import meta/compiler (decl, kebab-case)

starter-name: String -> String -> Symbol
starter-name protocol role =
  intern (string-concat \"start-\" (string-concat (kebab-case protocol) (string-concat \"-\" (kebab-case role))))

meta starter: String -> String -> ValueDeclAst
meta starter protocol role = quote-value
  $(starter-name protocol role): Int -> Int
  $(starter-name protocol role) value = value + 2

meta rule emit = do
  m <- meta/modules { path = module-path \"Main\" }
  insert compiler/ValueDecl (decl/here (starter \"Checkout\" \"Buyer\"))

main: Int
main = start-checkout-buyer 40
";

/// A declaration name computed from strings (`Name.join`, `Name.suffix`,
/// `Syntax.renameDeclarations`): the generated function is called by the
/// name the rule built.
#[test]
fn a_generated_declaration_is_named_by_the_rule() {
    assert_eq!(build_and_run("names", &[("Main.cinch", NAMES_SRC)]), Ok(42));
}

const FUNCTION_SRC: &str = "\
import meta/compiler (decl)

meta total-decl: ValueDeclAst
meta total-decl = quote-value
  total: List Int -> Int
  total Nil = 0
  total (Cons x rest) = x + total rest

meta rule emit = do
  m <- meta/modules { path = module-path \"Main\" }
  insert compiler/ValueDecl (decl/here total-decl)

main: Int
main = total [20, 22]
";

/// A generated recursive function with several clauses
/// (`Syntax.functionCode`) runs, and a clause whose body disagrees with the
/// signature is a type error.
#[test]
fn a_generated_recursive_function_runs_and_checks_its_clauses() {
    assert_eq!(build_and_run("function", &[("Main.cinch", FUNCTION_SRC)]), Ok(42));
    refuses(&FUNCTION_SRC.replace("total Nil = 0", "total Nil = True"), "type mismatch");
}

const TUPLE_SRC: &str = "\
import meta/compiler (decl)

meta triple: Code Int -> Code Bool -> Code Int -> ValueDeclAst
meta triple a b c = quote-value
  parts: (Int, Bool, Int)
  parts = ($(a), $(b), $(c))

meta rule emit = do
  m <- meta/modules { path = module-path \"Main\" }
  insert compiler/ValueDecl (decl/here (triple [| 20 |] [| True |] [| 22 |]))

main: Int
main = case parts of
  (left, flag, right) -> if flag then left + right else 0
";

/// Code of different types spliced into one tuple (`Syntax.packCode`,
/// `Syntax.tupleCode`): each splice keeps its type, so code of the wrong
/// type in a slot is a type error.
#[test]
fn spliced_code_of_different_types_forms_a_tuple() {
    assert_eq!(build_and_run("tuple", &[("Main.cinch", TUPLE_SRC)]), Ok(42));
    refuses(&TUPLE_SRC.replace("[| True |] [| 22 |]", "[| True |] [| False |]"), "type mismatch");
}

const LIB_SRC: &str = "\
import meta/compiler (decl)
export answer-decl

signature Private a
  mark: a -> Int

named instance Word: Private Int
  mark value = value + 2

hidden: Int
hidden = 20

meta answer-decl: ValueDeclAst
meta answer-decl = quote-value
  answer: Int
  answer = hidden + (with (dict = Word) in mark 20)
";

const MAIN_SRC: &str = "\
import meta/compiler (decl)
import Lib (answer-decl)

signature Private a
  mark: a -> Int

named instance Word: Private Int
  mark value = 0

hidden: Bool
hidden = False

meta rule emit = do
  m <- meta/modules { path = module-path \"Main\" }
  insert compiler/ValueDecl (decl/here answer-decl)

main: Int
main = answer
";

/// A quoted declaration keeps the names of the module that wrote it
/// (`syntax_signature_scope`, and `Syntax.declarationReference`'s
/// definition-site check): emitted into a module that declares its own
/// `hidden`, `Private` and `Word`, it still reads its own.
#[test]
fn a_quoted_declaration_keeps_its_definition_site_names() {
    assert_eq!(build_and_run("scope", &[("Lib.cinch", LIB_SRC), ("Main.cinch", MAIN_SRC)]), Ok(42));
}

/// A `meta` function of the rule's module called inside a quotation hole
/// runs at compile time, directly or through a `let`: its code is kept for
/// every evaluation that needs it, not only the one that compiled it first.
#[test]
fn a_meta_function_runs_inside_a_quotation_hole() {
    let src = "\
import meta/compiler (decl)

signature Labeled a
  to-label: a -> Int

data Color
  | Red
  | Green

meta both-alts: Int -> Int -> ExprAst
meta both-alts r g = quote-value
  case Red of
    Red -> $(quoteInt r)
    Green -> $(quoteInt g)

meta rule direct = do
  insert compiler/InstanceDecl (decl/here (quote-instance
    instance Labeled Color
      to-label v = case v of
        $(#alts [both-alts 3 4])))

main: Int
main = to-label Green
";
    assert_eq!(build_and_run("meta_fn_hole", &[("Main.cinch", src)]), Ok(4));
    let bound = src.replace(
        "meta rule direct = do\n",
        "meta rule direct = do\n  let alts = [both-alts 3 4]\n",
    )
    .replace("$(#alts [both-alts 3 4])", "$(#alts alts)");
    assert_eq!(build_and_run("meta_fn_hole_let", &[("Main.cinch", &bound)]), Ok(4));
}
