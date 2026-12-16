//! What the retired Draft 0.2 structural builders (`Syntax.addConstructor`,
//! `Syntax.applyType`, `Syntax.tupleType`, `Syntax.specializeType`,
//! `Syntax.signatureType`, `Syntax.functionCode`, `Syntax.tupleCode`,
//! `Name.join`, ...) were for, written with their replacements: typed
//! quotations (`quote-type`, `quote-value`), typed `$( )` splices and
//! reflection (relational metaprogramming specification sections 2.4 and
//! 14.1). Each case generates declarations from a rule and runs or checks
//! the program that uses them.

mod common;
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
    let _ = BASE.as_path();
    let dir = scratch_dir(tag);
    for (name, src) in files {
        std::fs::write(dir.join(name), src).unwrap();
    }
    let exe = match common::build_executable(&dir, "Main.cinch", "app") {
        Ok(path) => path,
        Err(error) => {
            let _ = std::fs::remove_dir_all(&dir);
            return Err(error);
        }
    };
    let code = std::process::Command::new(&exe).output().expect("run").status.code().expect("exit code");
    let _ = std::fs::remove_dir_all(&dir);
    Ok(code)
}

#[track_caller]
fn refuses(src: &str, needle: &str) {
    let _ = BASE.as_path();
    let err = common::source_frontend::check_sources(src, "Main.cinch").expect_err("must refuse");
    assert!(err.contains(needle), "{err}");
}

fn data_src_src() -> &'static str {
    common::cinch_corpus::source("meta_quote_capabilities", "data_src")
}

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
    assert_eq!(build_and_run("data", &[("Main.cinch", data_src_src())]), Ok(42));
    refuses(&data_src_src().replace("Holder [20] ([1], 22)", "Holder [20] ([1], True)"), common::cinch_corpus::source("meta_quote_capabilities", "a_generated_constructor_takes_its_field_types_from_reflection"));
}

fn names_src_src() -> &'static str {
    common::cinch_corpus::source("meta_quote_capabilities", "names_src")
}

/// A declaration name computed from strings (`Name.join`, `Name.suffix`,
/// `Syntax.renameDeclarations`): the generated function is called by the
/// name the rule built.
#[test]
fn a_generated_declaration_is_named_by_the_rule() {
    assert_eq!(build_and_run("names", &[("Main.cinch", names_src_src())]), Ok(42));
}

fn function_src_src() -> &'static str {
    common::cinch_corpus::source("meta_quote_capabilities", "function_src")
}

/// A generated recursive function with several clauses
/// (`Syntax.functionCode`) runs, and a clause whose body disagrees with the
/// signature is a type error.
#[test]
fn a_generated_recursive_function_runs_and_checks_its_clauses() {
    assert_eq!(build_and_run("function", &[("Main.cinch", function_src_src())]), Ok(42));
    refuses(&function_src_src().replace("total Nil = 0", "total Nil = True"), common::cinch_corpus::source("meta_quote_capabilities", "a_generated_recursive_function_runs_and_checks_its_clauses"));
}

fn tuple_src_src() -> &'static str {
    common::cinch_corpus::source("meta_quote_capabilities", "tuple_src")
}

/// Code of different types spliced into one tuple (`Syntax.packCode`,
/// `Syntax.tupleCode`): each splice keeps its type, so code of the wrong
/// type in a slot is a type error.
#[test]
fn spliced_code_of_different_types_forms_a_tuple() {
    assert_eq!(build_and_run("tuple", &[("Main.cinch", tuple_src_src())]), Ok(42));
    refuses(&tuple_src_src().replace("[| True |] [| 22 |]", "[| True |] [| False |]"), common::cinch_corpus::source("meta_quote_capabilities", "spliced_code_of_different_types_forms_a_tuple"));
}

fn lib_src_src() -> &'static str {
    common::cinch_corpus::source("meta_quote_capabilities", "lib_src")
}

fn main_src_src() -> &'static str {
    common::cinch_corpus::source("meta_quote_capabilities", "main_src")
}

/// A quoted declaration keeps the names of the module that wrote it
/// (`syntax_signature_scope`, and `Syntax.declarationReference`'s
/// definition-site check): emitted into a module that declares its own
/// `hidden`, `Private` and `Word`, it still reads its own.
#[test]
fn a_quoted_declaration_keeps_its_definition_site_names() {
    assert_eq!(build_and_run("scope", &[("Lib.cinch", lib_src_src()), ("Main.cinch", main_src_src())]), Ok(42));
}

/// A `meta` function of the rule's module called inside a quotation hole
/// runs at compile time, directly or through a `let`: its code is kept for
/// every evaluation that needs it, not only the one that compiled it first.
#[test]
fn a_meta_function_runs_inside_a_quotation_hole() {
    let src = common::cinch_corpus::source("meta_quote_capabilities", "a_meta_function_runs_inside_a_quotation_hole");
    assert_eq!(build_and_run("meta_fn_hole", &[("Main.cinch", src)]), Ok(4));
    let bound = src.replace(
        "meta rule direct = do\n",
        "meta rule direct = do\n  let alts = [both-alts 3 4]\n",
    )
    .replace("$(#alts [both-alts 3 4])", "$(#alts alts)");
    assert_eq!(build_and_run("meta_fn_hole_let", &[("Main.cinch", &bound)]), Ok(4));
}

fn args_src_src() -> &'static str {
    common::cinch_corpus::source("meta_quote_capabilities", "args_src")
}

/// A deriver built from `meta/ast` (section 2.4): constructor patterns
/// whose arguments are a `$(#args ...)` list, in a tuple pattern of an
/// alternative quoted apart from any scrutinee, a pattern written as
/// nested applications, and a flat applied constructor. Every derived
/// instance tells its constructors and their fields apart.
#[test]
fn an_args_splice_builds_constructor_patterns_and_applications() {
    assert_eq!(build_and_run("args", &[("Main.cinch", args_src_src())]), Ok(0));
}

/// A quoted alternative is checked where it lands, against the
/// scrutinee it lands under: a `Box` pattern in a `case` over `Shape`
/// is a type error there.
#[test]
fn a_quoted_alternative_is_checked_where_it_lands() {
    let src = args_src_src().replace(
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
        common::cinch_corpus::source("meta_quote_capabilities", "an_args_splice_is_refused_in_typed_code"),
        "`$(#args ...)` splices a list of syntax as arguments",
    );
}

/// A quoted instance's name is a splice (D46): the derived instances of
/// `args_src_src()`, named `Same_` and the type's name, are the units the Core
/// dump holds under those names.
#[test]
fn a_quoted_instance_is_named_by_a_splice() {
    let _ = BASE.as_path();
    let src = args_src_src()
        .replace(common::cinch_corpus::source("meta_quote_capabilities", "a_quoted_instance_is_named_by_a_splice"), common::cinch_corpus::source("meta_quote_capabilities", "a_quoted_instance_is_named_by_a_splice_2"))
        .replace(
            "    instance $(#constraints ctx) => Same $(ty.applied_type)",
            "    instance $(intern (string-concat \"Same_\" ty.name)): $(#constraints ctx) => Same $(ty.applied_type)",
        );
    let dir = scratch_dir("inst_name");
    std::fs::write(dir.join("Main.cinch"), src).unwrap();
    let core = common::emit_core(&dir, "Main.cinch", "elaborated").unwrap();
    for unit in ["unit Main.Same_Shape :: Main.Same", "unit Main.Same_Box :: Main.Same", "unit Main.Same_Shape.copy ::"] {
        assert!(core.contains(unit), "no `{unit}` in:\n{core}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

fn lambda_quote_src_src() -> &'static str {
    common::cinch_corpus::source("meta_quote_capabilities", "lambda_quote_src")
}

/// A lambda that builds a quotation from its parameters, passed to a
/// combinator: the parameters' types come from the call after the
/// lambda's body is elaborated, so its splices are checked once they are
/// known, and the quotation takes its kind (untyped `ExprAst` or typed
/// `Code Bool`) from the call's expected result. A typed splice of the
/// wrong type is still refused.
#[test]
fn a_lambda_builds_a_quotation_from_its_parameters() {
    assert_eq!(build_and_run("lambda_quote", &[("Main.cinch", lambda_quote_src_src())]), Ok(0));
    let wrong = lambda_quote_src_src()
        .replace("meta all-typed: List (Code Bool)", "meta all-typed: List (Code Int)")
        .replace("Cons [| True |] (Cons [| 2 == 3 |] Nil)", "Cons [| 1 |] Nil");
    match build_and_run("lambda_quote_wrong", &[("Main.cinch", &wrong)]) {
        Err(out) => assert!(out.contains("expected Bool, got Int") || out.contains("cannot have type Bool"), "{out}"),
        Ok(code) => panic!("an Int splice in a Bool position built and exited {code}"),
    }
}

fn let_quote_src_src() -> &'static str {
    common::cinch_corpus::source("meta_quote_capabilities", "let_quote_src")
}

/// A quotation bound by a `let` without a signature takes its kind from
/// its uses: spliced into syntax it is untyped `ExprAst`, spliced into
/// typed code it is `Code Int`, and checked as such.
#[test]
fn a_let_bound_quotation_takes_its_kind_from_its_uses() {
    assert_eq!(build_and_run("let_quote", &[("Main.cinch", let_quote_src_src())]), Ok(44));
    let wrong = let_quote_src_src().replace("let two = quote-value { 2 } in", "let two = quote-value { True } in");
    match build_and_run("let_quote_wrong", &[("Main.cinch", &wrong)]) {
        Err(out) => assert!(out.contains(common::cinch_corpus::source("meta_quote_capabilities", "a_let_bound_quotation_takes_its_kind_from_its_uses")), "{out}"),
        Ok(code) => panic!("a Bool added to an Int built and exited {code}"),
    }
}

fn list_elem_quote_src_src() -> &'static str {
    common::cinch_corpus::source("meta_quote_capabilities", "list_elem_quote_src")
}

/// A bare `quote-value` inside a list literal takes its kind from the
/// list's expected element type: at `List ExprAst` each element is untyped
/// syntax, spliced into a template as `$(#args ...)` supplies arguments.
#[test]
fn a_bare_quote_in_a_list_takes_the_element_type_from_context() {
    assert_eq!(build_and_run("list_elem_quote", &[("Main.cinch", list_elem_quote_src_src())]), Ok(3));
}

fn list_elem_quote_neg_src_src() -> &'static str {
    common::cinch_corpus::source("meta_quote_capabilities", "list_elem_quote_neg_src")
}

/// The element type the context gives a list literal's quotations is
/// enforced where they land: a `True` argument at an `Int` position is a
/// type error, not a silently untyped piece of syntax.
#[test]
fn a_list_element_quote_is_checked_where_it_lands() {
    match build_and_run("list_elem_quote_neg", &[("Main.cinch", list_elem_quote_neg_src_src())]) {
        Err(out) => assert!(out.contains(common::cinch_corpus::source("meta_quote_capabilities", "a_list_element_quote_is_checked_where_it_lands")), "{out}"),
        Ok(code) => panic!("a Bool argument at an Int position built and exited {code}"),
    }
}

fn deferred_typed_src_src() -> &'static str {
    common::cinch_corpus::source("meta_quote_capabilities", "deferred_typed_src")
}

/// The runtime evaluator executes the hole's program, not the syntax
/// template a declaration splice would recheck.
#[test]
fn eval_executes_the_deferred_hole_body() {
    let source = common::cinch_corpus::source("meta_quote_capabilities", "eval_executes_the_deferred_hole_body");
    assert_eq!(build_and_run("eval_deferred_hole", &[("Main.cinch", source)]), Ok(42));
}

/// A `let`-bound quotation in a meta definition takes its type from use.
#[test]
fn a_deferred_typed_quotation_keeps_its_reified_body() {
    assert_eq!(build_and_run("deferred_typed", &[("Main.cinch", deferred_typed_src_src())]), Ok(42));
}

fn deferred_typed_neg_src_src() -> &'static str {
    common::cinch_corpus::source("meta_quote_capabilities", "deferred_typed_neg_src")
}

/// The reified body is the checked template, so a deferred quotation whose
/// body is not its `Code` type's payload is still refused where the code
/// lands.
#[test]
fn a_deferred_typed_quotation_body_is_checked_as_its_code_type() {
    match build_and_run("deferred_typed_neg", &[("Main.cinch", deferred_typed_neg_src_src())]) {
        Err(out) => assert!(out.contains(common::cinch_corpus::source("meta_quote_capabilities", "a_deferred_typed_quotation_body_is_checked_as_its_code_type")), "{out}"),
        Ok(code) => panic!("a Bool deferred quotation built and exited {code}"),
    }
}

fn deferred_untyped_src_src() -> &'static str {
    common::cinch_corpus::source("meta_quote_capabilities", "deferred_untyped_src")
}

/// A quotation whose uses decide it untyped syntax (`ExprAst`) keeps no
/// reified body and is checked where it lands: the whole-definition path
/// clears its decision marker even when no pending quotation was decided
/// typed, so it reaches lowering and runs (2), rather than tripping the
/// lowering assertion.
#[test]
fn a_deferred_untyped_quotation_is_checked_where_it_lands() {
    assert_eq!(build_and_run("deferred_untyped", &[("Main.cinch", deferred_untyped_src_src())]), Ok(2));
}

fn deferred_untyped_neg_src_src() -> &'static str {
    common::cinch_corpus::source("meta_quote_capabilities", "deferred_untyped_neg_src")
}

/// The untyped syntax a quotation becomes is still checked where it lands:
/// a `True` spliced at an `Int` position is a type error, not accepted
/// because its kind was undecided.
#[test]
fn a_deferred_untyped_quotation_is_type_checked_where_it_lands() {
    match build_and_run("deferred_untyped_neg", &[("Main.cinch", deferred_untyped_neg_src_src())]) {
        Err(out) => assert!(out.contains("cannot have type Bool") || out.contains("expected Int, found Bool"), "{out}"),
        Ok(code) => panic!("a Bool untyped quotation built and exited {code}"),
    }
}
