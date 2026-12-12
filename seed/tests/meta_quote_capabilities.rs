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

const ARGS_SRC: &str = "\
import meta/compiler (decl, package)
import meta/derive (ctors-of, derived-constraints)
import meta/ast as ast
import data/list
import data/symbol (intern)
import relation/eq ((==))

signature Same a
  same: a -> a -> Bool
  copy: a -> a

instance Same Int
  same a b = a == b
  copy a = a

data Shape deriving (Same)
  | Dot: Shape
  | Seg: Int -> Int -> Shape

data Box a deriving (Same)
  | Box: a -> Box a

meta same-field: ExprAst -> ExprAst -> ExprAst
meta same-field a b = quote-value { same $(a) $(b) }

meta all-of: List ExprAst -> ExprAst
meta all-of es = case es of
  Nil -> quote-value { True }
  Cons e Nil -> e
  Cons e rest -> quote-value { $(e) && $(all-of rest) }

-- `f x1 ... xn` as nested single applications, `((f x1) x2) ...`.
meta apps: ExprAst -> List ExprAst -> ExprAst
meta apps f xs = case xs of
  Nil -> f
  Cons x rest -> apps (ast/app f x) rest

-- Both sides' patterns take one `$(#args ...)` list each.
meta same-alt: MetaCtors -> AltAst
meta same-alt c =
  let n = list-length c.arg_types in
  ast/alt (ast/tuple (ast/pat-ctor (intern c.name) (ast/vars \"a\" n)) (ast/pat-ctor (intern c.name) (ast/vars \"b\" n)))
    (all-of (zip-with same-field (ast/vars \"a\" n) (ast/vars \"b\" n)))

-- The pattern is a chain of nested applications, the body one flat
-- `$(#args ...)` application.
meta copy-alt: MetaCtors -> AltAst
meta copy-alt c =
  let n = list-length c.arg_types in
  ast/alt (apps (ast/con (intern c.name)) (ast/vars \"a\" n)) (ast/apply (ast/con (intern c.name)) (ast/vars \"a\" n))

meta rule derive-same = do
  req <- compiler/DeriveRequest
  guard (req.signature == 'Main/Same)
  ty <- meta/types { symbol = req.target }
  ctors <- sort-by (.index) (ctors-of package ty.symbol)
  ctx <- derived-constraints req.signature ty.symbol
  insert compiler/InstanceDecl (decl/here (quote-instance
    instance $(#constraints ctx) => Same $(ty.applied_type)
      same x y = case (x, y) of
        $(#alts (map same-alt ctors))
        _ -> False
      copy x = case x of
        $(#alts (map copy-alt ctors))))

main: Int
main =
  if same Dot (Seg 1 2) then 1
  else if same (Seg 1 2) (Seg 1 3) then 2
  else if not (same (copy (Seg 3 4)) (Seg 3 4)) then 3
  else if not (same (copy (Box 5)) (Box 5)) then 4
  else if same (Box 5) (Box 6) then 5
  else 0
";

/// A deriver built from `meta/ast` (section 2.4): constructor patterns
/// whose arguments are a `$(#args ...)` list, in a tuple pattern of an
/// alternative quoted apart from any scrutinee, a pattern written as
/// nested applications, and a flat applied constructor. Every derived
/// instance tells its constructors and their fields apart.
#[test]
fn an_args_splice_builds_constructor_patterns_and_applications() {
    assert_eq!(build_and_run("args", &[("Main.cinch", ARGS_SRC)]), Ok(0));
}

/// A quoted alternative is checked where it lands, against the
/// scrutinee it lands under: a `Box` pattern in a `case` over `Shape`
/// is a type error there.
#[test]
fn a_quoted_alternative_is_checked_where_it_lands() {
    let src = ARGS_SRC.replace(
        "        $(#alts (map copy-alt ctors))))",
        "        $(#alts (map copy-alt ctors))\n        $(#alts [ast/alt (ast/pat-ctor 'Box [ast/var \"v\"]) (ast/con 'Dot)])))",
    );
    match build_and_run("alt_lands", &[("Main.cinch", &src)]) {
        Err(out) => assert!(out.contains("Box") && out.contains("Shape"), "{out}"),
        Ok(code) => panic!("a Box pattern over Shape built and exited {code}"),
    }
}

/// `$(#args ...)` builds untyped syntax; a quotation checked as typed
/// code refuses it.
#[test]
fn an_args_splice_is_refused_in_typed_code() {
    refuses(
        "\
import meta/compiler (decl)

meta call: List (Code Int) -> Code Int
meta call xs = quote-value { add $(#args xs) }

meta rule emit = do
  insert compiler/ValueDecl (decl/here (quote-value
    answer: Int
    answer = $(call [[| 1 |], [| 2 |]])))

add: Int -> Int -> Int
add a b = a + b

main: Int
main = answer
",
        "`$(#args ...)` splices a list of syntax as arguments",
    );
}

/// A quoted instance's name is a splice (D46): the derived instances of
/// `ARGS_SRC`, named `Same_` and the type's name, are the units the Core
/// dump holds under those names.
#[test]
fn a_quoted_instance_is_named_by_a_splice() {
    let base = BASE.as_path();
    let src = ARGS_SRC
        .replace("import data/symbol (intern)\n", "import data/symbol (intern)\nimport data/string (string-concat)\n")
        .replace(
            "    instance $(#constraints ctx) => Same $(ty.applied_type)",
            "    instance $(intern (string-concat \"Same_\" ty.name)): $(#constraints ctx) => Same $(ty.applied_type)",
        );
    let dir = scratch_dir("inst_name");
    std::fs::write(dir.join("Main.cinch"), src).unwrap();
    let out = dir.join("main.core");
    let emit = std::process::Command::new(env!("CARGO_BIN_EXE_cinch"))
        .current_dir(&dir)
        .env("CINCH_BASE", base)
        .env("CINCH_STDLIB", base)
        .args(["core", "emit", "Main.cinch", "--stage=elaborated", "-o", out.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(emit.status.success(), "{}", String::from_utf8_lossy(&emit.stderr));
    let core = std::fs::read_to_string(&out).unwrap();
    for unit in ["unit Main.Same_Shape :: Main.Same", "unit Main.Same_Box :: Main.Same", "unit Main.Same_Shape.copy ::"] {
        assert!(core.contains(unit), "no `{unit}` in:\n{core}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

const LAMBDA_QUOTE_SRC: &str = "\
import meta/compiler (decl)
import data/list

meta all-true: List ExprAst -> ExprAst
meta all-true xs = foldr (\\x r -> quote-value { if $(x) then $(r) else False }) (quote-value { True }) xs

meta all-typed: List (Code Bool) -> Code Bool
meta all-typed xs = foldr (\\x r -> quote-value { if $(x) then $(r) else False }) (quote-value { True }) xs

meta rule emit = do
  insert compiler/ValueDecl (decl/here (quote-value
    untyped: Bool
    untyped = $(all-true (Cons (quote-value { True }) (Cons (quote-value { 1 == 1 }) Nil)))))
  insert compiler/ValueDecl (decl/here (quote-value
    typed: Bool
    typed = $(all-typed (Cons [| True |] (Cons [| 2 == 3 |] Nil)))))

main: Int
main = if untyped then (if typed then 2 else 0) else 1
";

/// A lambda that builds a quotation from its parameters, passed to a
/// combinator: the parameters' types come from the call after the
/// lambda's body is elaborated, so its splices are checked once they are
/// known, and the quotation takes its kind (untyped `ExprAst` or typed
/// `Code Bool`) from the call's expected result. A typed splice of the
/// wrong type is still refused.
#[test]
fn a_lambda_builds_a_quotation_from_its_parameters() {
    assert_eq!(build_and_run("lambda_quote", &[("Main.cinch", LAMBDA_QUOTE_SRC)]), Ok(0));
    let wrong = LAMBDA_QUOTE_SRC
        .replace("meta all-typed: List (Code Bool)", "meta all-typed: List (Code Int)")
        .replace("Cons [| True |] (Cons [| 2 == 3 |] Nil)", "Cons [| 1 |] Nil");
    match build_and_run("lambda_quote_wrong", &[("Main.cinch", &wrong)]) {
        Err(out) => assert!(out.contains("expected Bool, got Int"), "{out}"),
        Ok(code) => panic!("an Int splice in a Bool position built and exited {code}"),
    }
}

const LET_QUOTE_SRC: &str = "\
import meta/compiler (decl)
import meta/ast as ast

meta guarded: ExprAst -> ExprAst
meta guarded c =
  let
    yes = quote-value { 1 }
    no = quote-value { 2 }
  in quote-value { if $(c) then $(yes) else $(no) }

meta typed: Code Int
meta typed =
  let two = quote-value { 2 } in
  quote-value { $(two) + 40 }

meta rule emit = do
  insert compiler/ValueDecl (decl/here (quote-value
    picked: Int
    picked = $(guarded (ast/bool-lit False)) + $(typed)))

main: Int
main = picked
";

/// A quotation bound by a `let` without a signature takes its kind from
/// its uses: spliced into syntax it is untyped `ExprAst`, spliced into
/// typed code it is `Code Int`, and checked as such.
#[test]
fn a_let_bound_quotation_takes_its_kind_from_its_uses() {
    assert_eq!(build_and_run("let_quote", &[("Main.cinch", LET_QUOTE_SRC)]), Ok(44));
    let wrong = LET_QUOTE_SRC.replace("let two = quote-value { 2 } in", "let two = quote-value { True } in");
    match build_and_run("let_quote_wrong", &[("Main.cinch", &wrong)]) {
        Err(out) => assert!(out.contains("type mismatch"), "{out}"),
        Ok(code) => panic!("a Bool added to an Int built and exited {code}"),
    }
}

const LIST_ELEM_QUOTE_SRC: &str = "\
import meta/compiler (decl)
import data/list

meta args-for: List ExprAst
meta args-for = [quote-value { 1 }, quote-value { 2 }]

meta rule emit = do
  insert compiler/ValueDecl (decl/here (quote-value
    pair: Int
    pair = tuple-add $(#args args-for)))

tuple-add: Int -> Int -> Int
tuple-add a b = a + b

main: Int
main = pair
";

/// A bare `quote-value` inside a list literal takes its kind from the
/// list's expected element type: at `List ExprAst` each element is untyped
/// syntax, spliced into a template as `$(#args ...)` supplies arguments.
#[test]
fn a_bare_quote_in_a_list_takes_the_element_type_from_context() {
    assert_eq!(build_and_run("list_elem_quote", &[("Main.cinch", LIST_ELEM_QUOTE_SRC)]), Ok(3));
}

const LIST_ELEM_QUOTE_NEG_SRC: &str = "\
import meta/compiler (decl)
import data/list

meta args-for: List ExprAst
meta args-for = [quote-value { 1 }, quote-value { True }]

meta rule emit = do
  insert compiler/ValueDecl (decl/here (quote-value
    pair: Int
    pair = tuple-add $(#args args-for)))

tuple-add: Int -> Int -> Int
tuple-add a b = a + b

main: Int
main = pair
";

/// The element type the context gives a list literal's quotations is
/// enforced where they land: a `True` argument at an `Int` position is a
/// type error, not a silently untyped piece of syntax.
#[test]
fn a_list_element_quote_is_checked_where_it_lands() {
    match build_and_run("list_elem_quote_neg", &[("Main.cinch", LIST_ELEM_QUOTE_NEG_SRC)]) {
        Err(out) => assert!(out.contains("type mismatch"), "{out}"),
        Ok(code) => panic!("a Bool argument at an Int position built and exited {code}"),
    }
}

const DEFERRED_TYPED_SRC: &str = "\
import meta/compiler (decl)

meta idc: Code Int -> Code Int
meta idc c = c

meta mk: Code Int
meta mk = let q = quote-value { 2 } in idc q

meta rule emit = do
  insert compiler/ValueDecl (decl/here (quote-value
    got: Int
    got = $(mk) + 40))

main: Int
main = got
";

/// A `quote-value` in a meta definition, bound by a `let` and decided typed
/// by its uses, is checked as `Code Int` and keeps the reified body its
/// template describes: splicing it into a definition and running the
/// program observes 42, not a code value with no program.
#[test]
fn a_deferred_typed_quotation_keeps_its_reified_body() {
    assert_eq!(build_and_run("deferred_typed", &[("Main.cinch", DEFERRED_TYPED_SRC)]), Ok(42));
}

const DEFERRED_TYPED_NEG_SRC: &str = "\
import meta/compiler (decl)

meta idc: Code Int -> Code Int
meta idc c = c

meta mk: Code Int
meta mk = let q = quote-value { True } in idc q

meta rule emit = do
  insert compiler/ValueDecl (decl/here (quote-value
    got: Int
    got = $(mk) + 40))

main: Int
main = got
";

/// The reified body is the checked template, so a deferred quotation whose
/// body is not its `Code` type's payload is still refused where the code
/// lands.
#[test]
fn a_deferred_typed_quotation_body_is_checked_as_its_code_type() {
    match build_and_run("deferred_typed_neg", &[("Main.cinch", DEFERRED_TYPED_NEG_SRC)]) {
        Err(out) => assert!(out.contains("type mismatch"), "{out}"),
        Ok(code) => panic!("a Bool deferred quotation built and exited {code}"),
    }
}

const DEFERRED_UNTYPED_SRC: &str = "\
import meta/compiler (decl)

meta wrap: ExprAst -> ExprAst
meta wrap c = quote-value { $(c) + 0 }

meta picked-syntax: ExprAst
meta picked-syntax = let q = quote-value { 2 } in wrap q

meta rule emit = do
  insert compiler/ValueDecl (decl/here (quote-value
    picked: Int
    picked = $(picked-syntax)))

main: Int
main = picked
";

/// A quotation whose uses decide it untyped syntax (`ExprAst`) keeps no
/// reified body and is checked where it lands: the whole-definition path
/// clears its decision marker even when no pending quotation was decided
/// typed, so it reaches lowering and runs (2), rather than tripping the
/// lowering assertion.
#[test]
fn a_deferred_untyped_quotation_is_checked_where_it_lands() {
    assert_eq!(build_and_run("deferred_untyped", &[("Main.cinch", DEFERRED_UNTYPED_SRC)]), Ok(2));
}

const DEFERRED_UNTYPED_NEG_SRC: &str = "\
import meta/compiler (decl)

meta wrap: ExprAst -> ExprAst
meta wrap c = quote-value { $(c) + 0 }

meta picked-syntax: ExprAst
meta picked-syntax = let q = quote-value { True } in wrap q

meta rule emit = do
  insert compiler/ValueDecl (decl/here (quote-value
    picked: Int
    picked = $(picked-syntax)))

main: Int
main = picked
";

/// The untyped syntax a quotation becomes is still checked where it lands:
/// a `True` spliced at an `Int` position is a type error, not accepted
/// because its kind was undecided.
#[test]
fn a_deferred_untyped_quotation_is_type_checked_where_it_lands() {
    match build_and_run("deferred_untyped_neg", &[("Main.cinch", DEFERRED_UNTYPED_NEG_SRC)]) {
        Err(out) => assert!(out.contains("cannot have type Bool"), "{out}"),
        Ok(code) => panic!("a Bool untyped quotation built and exited {code}"),
    }
}
