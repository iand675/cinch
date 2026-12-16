//! Binding boundaries shared by native quotations and library syntax objects.
mod common;

use cinch::driver::StagingCx;
use common::source_frontend::{check_sources, run_source};
use cinch::syntax::{CapturedTerm, SyntaxScope, TermTemplate};
use cinch::{ast, layout, lexer, parser};

fn parse(source: &str) -> ast::Term {
    let tokens = layout::layout(lexer::lex(source).unwrap()).unwrap();
    let tokens: Vec<_> = tokens
        .into_iter()
        .filter(|t| !matches!(t.tok, lexer::Tok::Eof))
        .collect();
    parser::parse_term_tokens(&tokens, &parser::FixityTable::new()).unwrap()
}

fn check_syntax_tree(body: CapturedTerm) -> cinch::Result<cinch::core::Program> {
    check_syntax_tree_in(body, "")
}

fn check_syntax_tree_in(
    body: CapturedTerm,
    declarations: &str,
) -> cinch::Result<cinch::core::Program> {
    let prelude = cinch::driver::parse_prelude(&[])?;
    let parsed = cinch::driver::parse_source(
        &common::cinch_corpus::fill(&common::cinch_corpus::source("syntax_objects", "check_syntax_tree_in"), &[("_n_declarations", &(declarations).to_string())]),
        "scoped-syntax.cinch",
        &prelude.base,
        &prelude.exported_fixities,
    )?;
    let mut module = parsed.modules.into_iter().next().unwrap();
    let eq = module
        .decls
        .iter_mut()
        .find_map(|d| match d {
            ast::Decl::Equation { eq, .. } if eq.name.text == "main" => Some(eq),
            _ => None,
        })
        .unwrap();
    std::sync::Arc::make_mut(eq).body = body.into_datum();
    let cx = StagingCx {
        entry_modules: vec!["Main".into()],
        ..Default::default()
    };
    Ok(cinch::check::check_program_multi(&prelude.modules, &[module], &Default::default(), &cx)?.0)
}

fn scoped_parse(source: &str, scope: &SyntaxScope) -> CapturedTerm {
    let tokens = layout::layout(lexer::lex(source).unwrap()).unwrap();
    let tokens: Vec<_> = tokens
        .into_iter()
        .filter(|t| !matches!(t.tok, lexer::Tok::Eof))
        .collect();
    let prelude = cinch::driver::parse_prelude(&[]).unwrap();
    CapturedTerm::parse(&tokens, scope.clone(), &prelude.base).unwrap()
}

fn syntax_int(value: i32) -> CapturedTerm {
    CapturedTerm::new(parse(&value.to_string()), SyntaxScope::new("Main"))
}

#[test]
fn scoped_syntax_capture_keeps_outer_binding_under_same_spelled_inner_binder() {
    let span = ast::Span::new(7, 3);
    let root = SyntaxScope::new("Main");
    let (outer_scope, outer) = root.bind_value("x", span);
    let captured = outer_scope.reference("x", span).unwrap();
    let (_, inner) = outer_scope.bind_value("x", span);
    assert_ne!(outer.name().local_binding(), inner.name().local_binding());
    let body = outer.let_in(syntax_int(40), inner.let_in(syntax_int(2), captured));
    let program = check_syntax_tree(body).unwrap();
    assert_eq!(
        cinch::driver::run_program(&program, &cinch::core::TargetProfile::native()).unwrap(),
        40
    );
}

#[test]
fn scoped_syntax_deliberate_binding_uses_the_new_scope() {
    let span = ast::Span::new(8, 3);
    let root = SyntaxScope::new("Main");
    let (outer_scope, outer) = root.bind_value("x", span);
    let (inner_scope, inner) = outer_scope.bind_value("x", span);
    let body = scoped_parse("x", &inner_scope);
    let body = outer.let_in(syntax_int(40), inner.let_in(syntax_int(2), body));
    let program = check_syntax_tree(body).unwrap();
    assert_eq!(
        cinch::driver::run_program(&program, &cinch::core::TargetProfile::native()).unwrap(),
        2
    );
}

#[test]
fn scoped_syntax_out_of_scope_handle_cannot_fall_back_to_a_spelling() {
    let span = ast::Span::new(9, 3);
    let root = SyntaxScope::new("Main");
    let (gone, _) = root.bind_value("x", span);
    let captured = gone.reference("x", span).unwrap();
    let (_, other) = root.bind_value("x", span);
    let error = check_syntax_tree(other.let_in(syntax_int(2), captured))
        .err()
        .expect("an expired handle must be refused");
    assert!(
        error.message.contains("captured local `x` is not in scope"),
        "{error}"
    );
    assert!(SyntaxScope::new("Main").reference("x", span).is_err());
}

#[test]
fn scoped_syntax_parsing_respects_lexical_binders_and_sibling_scopes() {
    let root = SyntaxScope::new("Main");
    let (scope, outer) = root.bind_value("x", ast::Span::new(7, 3));
    for (source, expected) in [
        ("x", 40),
        ("let x = x + 2 in x", 42),
        ("(\\x -> x) 2 + x", 42),
        ("(case 2 of { x -> x }) + x", 42),
        ("let f x = x in f 2 + x", 42),
        ("letrec f n = if n == 0 then x else f (n - 1) in f 2", 40),
    ] {
        let body = outer.let_in(syntax_int(40), scoped_parse(source, &scope));
        let program = check_syntax_tree(body).unwrap_or_else(|e| panic!("{source}: {e}"));
        assert_eq!(
            cinch::driver::run_program(&program, &cinch::core::TargetProfile::native()).unwrap(),
            expected,
            "{source}"
        );
    }
}

#[test]
fn scoped_syntax_template_preparation_remaps_owned_binders_and_preserves_free_handles() {
    let root = SyntaxScope::new("Main");
    let span = ast::Span::new(7, 3);
    let (outer_scope, outer) = root.bind_value("x", span);
    let (_, inner) = outer_scope.bind_value("x", span);
    let captured = outer_scope.reference("x", span).unwrap();
    let tree = inner.let_in(syntax_int(2), captured);
    let template = TermTemplate::new(tree.into_datum(), 0, root).unwrap();
    let resolve = |_: &ast::RefSite| None;
    let mut serial = 0;
    let mut fresh = |name: &str| {
        serial += 1;
        format!("{name}${serial}")
    };
    let mut cx = ast::HygCx {
        resolve: &resolve,
        fresh: &mut fresh,
        own_values: vec![],
        own_types: vec![],
        owned_declarations: Vec::new(),
    };
    let output = template.prepare(&mut cx).unwrap().substitute(&[]).unwrap();
    let ast::Term::Let(decls, body, _) = output.datum() else {
        panic!("let")
    };
    let ast::LocalDecl::Bind {
        pat: ast::Pat::Var(binder, _),
        ..
    } = &decls[0]
    else {
        panic!("binder")
    };
    assert_ne!(binder.local_binding(), inner.name().local_binding());
    let ast::Term::Var(free) = &**body else {
        panic!("free capture")
    };
    assert_eq!(free.name.local_binding(), outer.name().local_binding());
    let program = check_syntax_tree(outer.let_in(syntax_int(40), output)).unwrap();
    assert_eq!(
        cinch::driver::run_program(&program, &cinch::core::TargetProfile::native()).unwrap(),
        40
    );
}

#[test]
fn scoped_syntax_parsed_linear_captures_keep_usage_obligations() {
    let root = SyntaxScope::new("Main");
    let declarations = common::cinch_corpus::source("syntax_objects", "scoped_syntax_parsed_linear_captures_keep_usage_obligations");
    let good =
        "((\\token -> case token of { Token value -> value }) :: Token %1 -> Int) (Token 42)";
    let ordinary = check_syntax_tree_in(CapturedTerm::new(parse(good), root.clone()), declarations);
    assert!(
        ordinary.is_ok(),
        "ordinary linear lambda: {}",
        ordinary.err().map_or("accepted".into(), |e| e.message)
    );
    let body = scoped_parse(good, &root);
    let program = check_syntax_tree_in(body, declarations).unwrap();
    assert_eq!(
        cinch::driver::run_program(&program, &cinch::core::TargetProfile::native()).unwrap(),
        42
    );
    for replacement in [
        "let first = token in let second = token in case first of { Token a -> case second of { Token b -> a + b } }",
        "let thunk u = case token of { Token value -> value } in thunk ()",
    ] {
        let bad = good.replace("case token of { Token value -> value }", replacement);
        let error = check_syntax_tree_in(scoped_parse(&bad, &root), declarations).err().expect("linear duplication or deferred capture is refused");
        assert!(error.message.contains("multiplicity %1"), "{error}");
    }
}

#[test]
fn scoped_syntax_captured_index_does_not_use_an_inner_values_facts() {
    let root = SyntaxScope::new("Main");
    let span = ast::Span::new(9, 3);
    let (outer_scope, outer) = root.bind_value("x", span);
    let (_, inner) = outer_scope.bind_value("x", span);
    for (wanted, accepted) in [(40, true), (0, false)] {
        let captured = outer_scope.reference("x", span).unwrap();
        let call = CapturedTerm::new(
            ast::Term::App(Box::new(parse("need")), vec![captured.into_datum()], span),
            root.clone(),
        );
        let then = inner.let_in(scoped_parse("(0 :: Nat)", &root), call);
        let branch = CapturedTerm::new(
            ast::Term::If {
                cond: Box::new(scoped_parse("x == 40", &outer_scope).into_datum()),
                then: Box::new(then.into_datum()),
                els: Box::new(parse("1")),
                span,
                cond_attrs: vec![].into(),
                then_attrs: vec![].into(),
                else_attrs: vec![].into(),
            },
            outer_scope.clone(),
        );
        let body = outer.let_in(scoped_parse("(40 :: Nat)", &root), branch);
        let declarations =
            format!("  need: (n == {wanted}) => (n: Nat) -> Int\n  need n = 42\n");
        let result = check_syntax_tree_in(body, &declarations);
        if let Ok(program) = &result {
            assert_eq!(
                cinch::driver::run_program(program, &cinch::core::TargetProfile::native()).unwrap(),
                42
            );
        }
        assert_eq!(
            result.is_ok(),
            accepted,
            "wanted {wanted}: {}",
            result.err().map_or("accepted".into(), |e| e.message)
        );
    }
}

#[test]
fn scoped_syntax_value_handles_are_not_reinterpreted_as_type_variables() {
    let root = SyntaxScope::new("Main");
    let (scope, outer) = root.bind_value("x", ast::Span::new(9, 3));
    let body = scoped_parse("(0 :: x)", &scope);
    let error = check_syntax_tree(outer.let_in(syntax_int(40), body))
        .err()
        .expect("value handles are not type-variable handles");
    assert!(
        error
            .message
            .contains("a captured lexical value is not a type variable"),
        "{error}"
    );
}

#[test]
fn scoped_type_indices_keep_their_value_binding_after_shadowing() {
    let root = SyntaxScope::new("Main");
    let span = ast::Span::new(9, 3);
    let (outer_scope, outer) = root.bind_value("x", span);
    let (inner_scope, inner) = outer_scope.bind_value("x", span);
    let declarations = common::cinch_corpus::source("syntax_objects", "scoped_type_indices_keep_their_value_binding_after_shadowing");
    let annotated = scoped_parse("(Tag 42 :: Tagged x)", &outer_scope);
    for (scope, accepted) in [(&outer_scope, true), (&inner_scope, false)] {
        let call = CapturedTerm::new(
            ast::Term::App(
                Box::new(parse("read")),
                vec![
                    scope.reference("x", span).unwrap().into_datum(),
                    annotated.datum().clone(),
                ],
                span,
            ),
            root.clone(),
        );
        let body = outer.let_in(
            scoped_parse("(40 :: Nat)", &root),
            inner.let_in(scoped_parse("(2 :: Nat)", &root), call),
        );
        let result = check_syntax_tree_in(body, declarations);
        assert_eq!(
            result.is_ok(),
            accepted,
            "captured index: {}",
            result
                .as_ref()
                .err()
                .map_or("accepted".into(), |e| e.message.clone())
        );
        if let Ok(program) = result {
            assert_eq!(
                cinch::driver::run_program(&program, &cinch::core::TargetProfile::native())
                    .unwrap(),
                42
            );
        }
    }
}

#[test]
fn native_macro_arguments_retain_caller_values_in_type_annotations() {
    let source = common::cinch_corpus::source("syntax_objects", "native_macro_arguments_retain_caller_values_in_type_annotations");
    for body in [
        "wrap!(read n (Tag 42 :: Tagged n))",
        "let k = n in wrap!(read k (Tag 42 :: Tagged k))",
        "(\\k -> wrap!(read k (Tag 42 :: Tagged k))) n",
        "case n of { k -> wrap!(read k (Tag 42 :: Tagged k)) }",
        "letrec f k = wrap!(read k (Tag 42 :: Tagged k)) in f n",
        "f n\\n    where\\n      f k = wrap!(read k (Tag 42: Tagged k))",
    ] {
        let program = source.replace("wrap!(read n (Tag 42 :: Tagged n))", body);
        assert_eq!(
            run_source(&program)
                .unwrap_or_else(|e| panic!("{body}: {e}")),
            42
        );
    }
    let wrong = source.replace("wrap!(read n", "wrap!(read 2");
    assert!(check_sources(&wrong, "captured-index-mismatch.cinch").is_err());
}

#[test]
fn scoped_type_indices_check_kinds_and_expired_handles() {
    let root = SyntaxScope::new("Main");
    let span = ast::Span::new(9, 3);
    let (scope, binder) = root.bind_value("x", span);
    let declarations = common::cinch_corpus::source("syntax_objects", "scoped_type_indices_check_kinds_and_expired_handles");
    let expression = scoped_parse("consume (Tag 42 :: Tagged x)", &scope);
    let wrong_kind = check_syntax_tree_in(
        binder.let_in(syntax_int(40), expression.clone()),
        declarations,
    )
    .err()
    .expect("Int cannot be used as a Nat index");
    assert!(
        wrong_kind
            .message
            .contains("captured index `x` has kind Int, expected Nat"),
        "{wrong_kind}"
    );
    let (_, unrelated) = root.bind_value("x", span);
    let expired = check_syntax_tree_in(
        unrelated.let_in(scoped_parse("(40 :: Nat)", &root), expression),
        declarations,
    )
    .err()
    .expect("a same-spelled binder is not the captured index");
    assert!(
        expired
            .message
            .contains("captured local `x` is not in scope"),
        "{expired}"
    );
}

#[test]
fn scoped_type_indices_require_the_declared_refined_kind() {
    let root = SyntaxScope::new("Main");
    let (scope, binder) = root.bind_value("x", ast::Span::new(9, 3));
    for kind in ["Fin 5", "InRange 0 5 Nat"] {
        let declarations = common::cinch_corpus::fill(&common::cinch_corpus::source("syntax_objects", "scoped_type_indices_require_the_declared_refined_kind"), &[("_n_kind", &(kind).to_string())]);
        let body = scoped_parse("consume (Bound 42 :: Bounded x)", &scope);
        let result = check_syntax_tree_in(
            binder.let_in(scoped_parse("(40 :: Nat)", &root), body.clone()),
            &declarations,
        );
        let error = result
            .err()
            .expect("a raw Nat does not establish a refined kind");
        assert!(error.message.contains("captured index"), "{kind}: {error}");
        let ast::Term::Ann(_, function_type, _) = parse(&format!("(0 :: ({kind}) -> Int)")) else {
            panic!("function type")
        };
        let span = binder.name().span;
        let function = ast::Term::Ann(
            Box::new(ast::Term::Lam(
                vec![ast::Pat::Var(binder.name().clone(), span)],
                Box::new(body.into_datum()),
                span,
            )),
            function_type,
            span,
        );
        let body = CapturedTerm::new(
            ast::Term::Let(
                vec![ast::LocalDecl::Bind {
                    pat: ast::Pat::Wild(span),
                    body: function,
                    span,
                }],
                Box::new(parse("42")),
                span,
            ),
            root.clone(),
        );
        let valid =
            check_syntax_tree_in(body, &declarations).unwrap_or_else(|e| panic!("{kind}: {e}"));
        assert_eq!(
            cinch::driver::run_program(&valid, &cinch::core::TargetProfile::native()).unwrap(),
            42
        );
    }
}

#[test]
fn scoped_syntax_reintroducing_one_handle_as_two_binders_is_refused() {
    let root = SyntaxScope::new("Main");
    let span = ast::Span::new(9, 3);
    let (scope, binder) = root.bind_value("x", span);
    let body = scope.reference("x", span).unwrap();
    let error =
        check_syntax_tree(binder.let_in(syntax_int(40), binder.let_in(syntax_int(2), body)))
            .err()
            .expect("distinct introductions require distinct handles");
    assert!(error.message.contains("introduced twice"), "{error}");
}

#[test]
fn native_token_capture_keeps_private_source_global_under_caller_shadowing() {
    let source = common::cinch_corpus::source("syntax_objects", "native_token_capture_keeps_private_source_global_under_caller_shadowing");
    assert_eq!(
        run_source(source).unwrap(),
        42
    );
}

#[test]
fn native_token_capture_does_not_bind_an_unbound_name_at_insertion() {
    let source = common::cinch_corpus::source("syntax_objects", "native_token_capture_does_not_bind_an_unbound_name_at_insertion");
    let error = check_sources(source, "unbound-source-token.cinch")
        .unwrap_err()
        .to_string();
    assert!(error.contains("captured source scope Library"), "{error}");
}

#[test]
fn native_token_capture_keeps_imported_member_and_module_aliases() {
    let source = common::cinch_corpus::source("syntax_objects", "native_token_capture_keeps_imported_member_and_module_aliases");
    assert_eq!(
        run_source(source).unwrap(),
        42
    );
    let qualified = source
        .replace(common::cinch_corpus::source("syntax_objects", "native_token_capture_keeps_imported_member_and_module_aliases_2"), common::cinch_corpus::source("syntax_objects", "native_token_capture_keeps_imported_member_and_module_aliases_3"))
        .replace("inner!(chosen)", "inner!(F.exposed)");
    assert_eq!(
        run_source(&qualified).unwrap(),
        42
    );
}

#[test]
fn native_token_capture_keeps_nested_macro_names_and_argument_scopes() {
    let source = common::cinch_corpus::source("syntax_objects", "native_token_capture_keeps_nested_macro_names_and_argument_scopes");
    assert_eq!(
        run_source(source).unwrap(),
        42
    );
    let caller_source = common::cinch_corpus::source("syntax_objects", "native_token_capture_keeps_nested_macro_names_and_argument_scopes_2");
    assert_eq!(
        run_source(caller_source).unwrap(),
        42
    );
}

#[test]
fn native_token_capture_builtin_forms_ignore_insertion_site_shadowing() {
    let source = common::cinch_corpus::source("syntax_objects", "native_token_capture_builtin_forms_ignore_insertion_site_shadowing");
    assert_eq!(
        run_source(source).unwrap(),
        42
    );
}

#[test]
fn native_token_capture_provider_pure_ignores_insertion_site_shadowing() {
    let source = common::cinch_corpus::source("syntax_objects", "native_token_capture_provider_pure_ignores_insertion_site_shadowing");
    assert_eq!(
        run_source(source).unwrap(),
        42
    );
}

#[test]
fn native_token_capture_keeps_private_type_and_constructor_authority() {
    let source = common::cinch_corpus::source("syntax_objects", "native_token_capture_keeps_private_type_and_constructor_authority");
    assert_eq!(
        run_source(source).unwrap(),
        42
    );
    let forged = common::cinch_corpus::source("syntax_objects", "native_token_capture_keeps_private_type_and_constructor_authority_2");
    let error = check_sources(forged, "captured-private-constructor.cinch")
        .unwrap_err()
        .to_string();
    assert!(error.contains("captured source scope Main"), "{error}");
}

#[test]
fn native_token_capture_retains_type_directed_constructor_alternatives() {
    let source = common::cinch_corpus::source("syntax_objects", "native_token_capture_retains_type_directed_constructor_alternatives");
    assert_eq!(
        run_source(source).unwrap(),
        42
    );
}

#[test]
fn native_token_capture_nested_arguments_keep_the_sources_imported_fixity() {
    let source = common::cinch_corpus::source("syntax_objects", "native_token_capture_nested_arguments_keep_the_sources_imported_fixity");
    assert_eq!(
        run_source(source).unwrap(),
        33
    );
}

#[test]
fn native_captured_index_keeps_its_global_definition() {
    let source = common::cinch_corpus::source("syntax_objects", "native_captured_index_keeps_its_global_definition");
    assert_eq!(
        run_source(source).unwrap(),
        42
    );
    let qualified = source.replace("Tagged limit))", "Tagged Library.limit))");
    assert_eq!(
        run_source(&qualified).unwrap(),
        42
    );
}

#[test]
fn native_captured_index_quantified_value_shadows_same_named_global() {
    let source = common::cinch_corpus::source("syntax_objects", "native_captured_index_quantified_value_shadows_same_named_global");
    assert_eq!(
        run_source(source).unwrap(),
        42
    );
}

#[test]
fn native_captured_index_unbound_name_cannot_acquire_caller_definition() {
    let source = common::cinch_corpus::source("syntax_objects", "native_captured_index_unbound_name_cannot_acquire_caller_definition");
    let error = check_sources(source, "unbound-captured-index.cinch")
        .err()
        .expect("the captured index was unbound at its source")
        .to_string();
    assert!(error.contains("captured source scope Library"), "{error}");
}

#[test]
fn native_captured_index_uses_the_named_functions_argument_carrier() {
    let source = common::cinch_corpus::source("syntax_objects", "native_captured_index_uses_the_named_functions_argument_carrier");
    assert_eq!(
        run_source(source).unwrap(),
        42
    );
}

#[test]
fn native_captured_index_builtin_observations_keep_their_argument_carriers() {
    let source = common::cinch_corpus::source("syntax_objects", "native_captured_index_builtin_observations_keep_their_argument_carriers");
    assert_eq!(
        run_source(source).unwrap(),
        42
    );
    let word = source
        .replace("Bytes", "U32")
        .replace("length", "toNat")
        .replace(
            "let payload = bytes-new 3 in use payload (Tag 42)",
            "use 3 (Tag 42)",
        );
    assert_eq!(
        run_source(&word).unwrap(),
        42
    );
}

#[test]
fn native_captured_index_does_not_freeze_owned_dependent_binders_as_globals() {
    let source = common::cinch_corpus::source("syntax_objects", "native_captured_index_does_not_freeze_owned_dependent_binders_as_globals");
    assert_eq!(
        run_source(source).unwrap(),
        42
    );
}

#[test]
fn native_captured_index_function_values_retain_their_binding_when_applied() {
    let source = common::cinch_corpus::source("syntax_objects", "native_captured_index_function_values_retain_their_binding_when_applied");
    assert_eq!(
        run_source(source).unwrap(),
        42
    );
    let wrong = source
        .replace(
            "(n :: Nat) -> Tagged (f n)",
            "(g :: Nat -> Nat) -> (n :: Nat) -> Tagged (f n)",
        )
        .replace("use f n tag", "use f g n tag")
        .replace("tag: Tagged (f n)", "tag: Tagged (g n)")
        .replace("use bump 40", "use bump bump 40");
    let error = check_sources(&wrong, "distinct-captured-index-functions.cinch")
        .err()
        .expect("a different function cannot establish the tag's index")
        .to_string();
    assert!(error.contains("index mismatch"), "{error}");
    let effectful = source.replace(
        common::cinch_corpus::source("syntax_objects", "native_captured_index_function_values_retain_their_binding_when_applied_2"),
        common::cinch_corpus::source("syntax_objects", "native_captured_index_function_values_retain_their_binding_when_applied_3"),
    );
    let error = check_sources(&effectful, "effectful-captured-index-function.cinch")
        .err()
        .expect("a pure generated helper cannot conceal the captured function's effects")
        .to_string();
    assert!(
        error.contains("index function application must be pure"),
        "{error}"
    );
}

#[test]
fn native_captured_index_global_carrier_cannot_use_the_callers_kind() {
    let source = common::cinch_corpus::source("syntax_objects", "native_captured_index_global_carrier_cannot_use_the_callers_kind");
    let caller = source.replace(
        "main = outer!(0)",
        "main = inner!((case (Tag 42 :: Tagged limit) of { Tag value -> value }))",
    );
    assert_eq!(
        run_source(&caller).unwrap(),
        42
    );
    let error = check_sources(source, "captured-global-index-kind.cinch")
        .err()
        .expect("the captured Int definition cannot be used as a Nat index")
        .to_string();
    assert!(error.contains("index") && error.contains("kind"), "{error}");
}

#[test]
fn native_captured_index_polymorphic_function_keeps_argument_carriers() {
    let source = common::cinch_corpus::source("syntax_objects", "native_captured_index_polymorphic_function_keeps_argument_carriers");
    assert_eq!(
        run_source(source).unwrap(),
        42
    );
    let bytes = source
        .replace("(payload :: Int)", "(payload :: Bytes)")
        .replace(
            "main = use 7 (Tag 42)",
            "main = let payload = bytes-new 3 in use payload (Tag 42)",
        );
    assert_eq!(
        run_source(&bytes).unwrap(),
        42
    );
    let nested = source
        .replace(
            "  measure:",
            common::cinch_corpus::source("syntax_objects", "native_captured_index_polymorphic_function_keeps_argument_carriers_3"),
        )
        .replace("measure payload", "measure (identity payload)");
    assert_eq!(
        run_source(&nested).unwrap(),
        42
    );
    let shadow = source.replace(
        "macro wrap arg = [| $(arg) |]",
        "macro wrap arg = [| let payload :: Nat; payload = 0 in $(arg) |]",
    );
    assert_eq!(
        run_source(&shadow).unwrap(),
        42
    );
    let independent = source
        .replace(
            common::cinch_corpus::source("syntax_objects", "native_captured_index_polymorphic_function_keeps_argument_carriers_4"),
            common::cinch_corpus::source("syntax_objects", "native_captured_index_polymorphic_function_keeps_argument_carriers_2"),
        )
        .replace(
            "main = use 7 (Tag 42)",
            "main = let bytes = bytes-new 3 in use 7 (Tag 20) + use-bytes bytes (Tag 22)",
        );
    assert_eq!(
        run_source(&independent).unwrap(),
        42
    );
}

#[test]
fn native_captured_index_polymorphic_arguments_share_their_type_parameter() {
    let source = common::cinch_corpus::source("syntax_objects", "native_captured_index_polymorphic_arguments_share_their_type_parameter");
    assert_eq!(
        run_source(source).unwrap(),
        42
    );
    let wrong = source.replace(
        "tag: Tagged (measure payload payload)",
        "tag: Tagged (measure payload other)",
    );
    let error = check_sources(&wrong, "inconsistent-generic-index-carriers.cinch")
        .err()
        .expect("one generic parameter cannot take both Int and Bytes")
        .to_string();
    assert!(error.contains("index function argument carrier"), "{error}");
    let numeric = source
        .replace("(payload :: Int)", "(payload :: Bytes)")
        .replace("use 7 other", "use other other")
        .replace(
            "tag: Tagged (measure payload payload)",
            "tag: Tagged (measure payload 3)",
        );
    let error = check_sources(&numeric, "non-numeric-generic-index-operand.cinch")
        .err()
        .expect("a numeric literal cannot acquire a Bytes carrier")
        .to_string();
    assert!(
        error.contains("index literal needs a numeric carrier"),
        "{error}"
    );
}

#[test]
fn nullary_native_macros_keep_definition_scope_and_unary_empty_input() {
    let source = common::cinch_corpus::source("syntax_objects", "nullary_native_macros_keep_definition_scope_and_unary_empty_input");
    assert_eq!(run_source(source).unwrap(), 42);
    let wrong = source.replace("number!()", "number!(hidden)");
    let error = check_sources(&wrong, "nullary-macro-with-an-argument.cinch")
        .err().expect("a nullary macro cannot silently discard input").to_string();
    assert!(error.contains("takes 0 token-tree argument(s)"), "{error}");
}

#[test]
fn native_syntax_api_once_preserves_rhs_and_intentional_body_binding() {
    let source = common::cinch_corpus::source("syntax_objects", "native_syntax_api_once_preserves_rhs_and_intentional_body_binding");
    assert_eq!(
        run_source(source).unwrap(),
        42
    );
}

#[test]
fn native_syntax_api_generic_once_supports_nested_calls_and_distinct_types() {
    let source = common::cinch_corpus::source("syntax_objects", "native_syntax_api_generic_once_supports_nested_calls_and_distinct_types");
    assert_eq!(
        run_source(source).unwrap(),
        42
    );
}

#[test]
fn native_syntax_api_capture_keeps_outer_binding_and_reference_uses_the_handle() {
    let source = common::cinch_corpus::source("syntax_objects", "native_syntax_api_capture_keeps_outer_binding_and_reference_uses_the_handle");
    assert_eq!(
        run_source(source).unwrap(),
        42
    );
}

#[test]
fn native_syntax_api_scope_extension_retains_source_private_authority() {
    let source = common::cinch_corpus::source("syntax_objects", "native_syntax_api_scope_extension_retains_source_private_authority");
    assert_eq!(
        run_source(source).unwrap(),
        42
    );
}

#[test]
fn native_syntax_api_escaped_or_reintroduced_handles_are_refused() {
    let source = common::cinch_corpus::source("syntax_objects", "native_syntax_api_escaped_or_reintroduced_handles_are_refused");
    let error = check_sources(source, "escaped-native-syntax-binding.cinch")
        .err()
        .expect("a textual global cannot supply a missing lexical handle")
        .to_string();
    assert!(
        error.contains("captured local `x` is not in scope"),
        "{error}"
    );
    let duplicate = source.replace("Syntax.reference (Syntax.newBinding name)",
        "let binding = Syntax.newBinding name in Syntax.letIn binding [| 40 |] (Syntax.letIn binding [| 2 |] (Syntax.reference binding))");
    let error = check_sources(&duplicate, "reintroduced-native-syntax-binding.cinch")
        .err()
        .expect("one lexical handle cannot bind two nested variables")
        .to_string();
    assert!(error.contains("introduced twice"), "{error}");
    let recursive = source.replace("Syntax.reference (Syntax.newBinding name)",
        "let binding = Syntax.newBinding name in Syntax.letIn binding (Syntax.reference binding) [| 42 |]");
    let error = check_sources(&recursive, "native-syntax-binding-in-rhs.cinch")
        .err()
        .expect("the binding is not in scope in its own RHS")
        .to_string();
    assert!(
        error.contains("captured local `x` is not in scope"),
        "{error}"
    );
    let splice = source.replace(
        "Syntax.reference (Syntax.newBinding name)",
        "let binding = Syntax.newBinding name in [| $(binding) |]",
    );
    let error = check_sources(&splice, "native-syntax-binding-is-not-code.cinch")
        .err()
        .expect("a binding cannot be reified as ordinary code")
        .to_string();
    assert!(error.contains("SyntaxBinding"), "{error}");
}

#[test]
fn native_syntax_api_once_preserves_linear_use_and_rejects_duplication_and_drop() {
    let source = common::cinch_corpus::source("syntax_objects", "native_syntax_api_once_preserves_linear_use_and_rejects_duplication_and_drop");
    assert_eq!(
        run_source(source).unwrap(),
        42
    );
    for body in [
        "(case item of { Resource value -> value }) + (case item of { Resource value -> value })",
        "42",
    ] {
        let wrong = source.replace("case item of { Resource value -> value }", body);
        let error = check_sources(&wrong, "native-syntax-linear-refusal.cinch")
            .err()
            .expect("structural syntax must retain linear restrictions")
            .to_string();
        assert!(
            error.contains("%1") || error.contains("exactly once"),
            "{error}"
        );
    }
}

#[test]
fn native_syntax_api_once_evaluates_allocating_rhs_once() {
    let source = common::cinch_corpus::source("syntax_objects", "native_syntax_api_once_evaluates_allocating_rhs_once");
    assert_eq!(
        run_source(source).unwrap(),
        42
    );
    let out_of_bounds = source.replace("bytes-new 1", "bytes-new 0");
    let error = check_sources(&out_of_bounds, "native-syntax-empty-buffer.cinch")
        .err()
        .expect("preserving a real length fact must not invent one for an empty buffer")
        .to_string();
    assert!(error.contains("0 <") && error.contains("evidence"), "{error}");
}

#[test]
fn native_syntax_api_operates_through_stage_values_and_declaration_splices() {
    let source = common::cinch_corpus::source("syntax_objects", "native_syntax_api_operates_through_stage_values_and_declaration_splices");
    assert_eq!(
        run_source(source).unwrap(),
        42
    );
}

#[test]
fn native_syntax_api_cannot_escape_staging_or_bypass_generated_typechecking() {
    let runtime = common::cinch_corpus::source("syntax_objects", "native_syntax_api_cannot_escape_staging_or_bypass_generated_typechecking");
    let error = check_sources(runtime, "runtime-syntax-api.cinch")
        .err()
        .expect("scoped syntax operations exist only at compile time")
        .to_string();
    assert!(error.contains("compile-time only"), "{error}");
    let wrong = common::cinch_corpus::source("syntax_objects", "native_syntax_api_cannot_escape_staging_or_bypass_generated_typechecking_2");
    assert!(check_sources(wrong, "ill-typed-native-syntax.cinch").is_err());
    let forged = common::cinch_corpus::source("syntax_objects", "native_syntax_api_cannot_escape_staging_or_bypass_generated_typechecking_3");
    assert!(check_sources(forged, "forged-syntax-binding.cinch").is_err());
}

#[test]
fn native_syntax_api_capture_preserves_nested_imported_fixities() {
    let source = common::cinch_corpus::source("syntax_objects", "native_syntax_api_capture_preserves_nested_imported_fixities");
    assert_eq!(
        run_source(source).unwrap(),
        33
    );
}

#[test]
fn native_syntax_apply_resolves_overloaded_helpers_after_operand_capture() {
    let source = common::cinch_corpus::source("syntax_objects", "native_syntax_apply_resolves_overloaded_helpers_after_operand_capture");
    let direct = source
        .lines()
        .filter(|line| !line.trim_start().starts_with("macro "))
        .collect::<Vec<_>>()
        .join("\n")
        .replace("applyCount!(True)", "count True")
        .replace("applyCount!((21 :: Int))", "count (21 :: Int)");
    assert_eq!(
        run_source(&direct).unwrap(),
        42
    );
    assert_eq!(
        run_source(source).unwrap(),
        42
    );
}

#[test]
fn native_syntax_apply_keeps_private_definition_helpers_and_caller_locals() {
    let source = common::cinch_corpus::source("syntax_objects", "native_syntax_apply_keeps_private_definition_helpers_and_caller_locals");
    assert_eq!(
        run_source(source).unwrap(),
        42
    );
}

#[test]
fn native_syntax_apply_does_not_retarget_captured_code_under_a_generated_binder() {
    let source = common::cinch_corpus::source("syntax_objects", "native_syntax_apply_does_not_retarget_captured_code_under_a_generated_binder");
    assert_eq!(
        run_source(source).unwrap(),
        42
    );
}

#[test]
fn native_syntax_apply_accepts_typed_linear_arrows_and_preserves_linear_use() {
    let source = common::cinch_corpus::source("syntax_objects", "native_syntax_apply_accepts_typed_linear_arrows_and_preserves_linear_use");
    assert_eq!(
        run_source(source).unwrap(),
        42
    );
    let duplicate = source.replace(
        "macro invoke function value = Syntax.apply (Syntax.capture function) (Syntax.capture value)",
        "macro invoke function value = let applied = Syntax.apply (Syntax.capture function) (Syntax.capture value) in [| $(applied) + $(applied) |]",
    );
    let error = check_sources(&duplicate, "duplicate-syntax-application.cinch")
        .err()
        .expect("assembled applications must not duplicate a linear capture")
        .to_string();
    assert!(
        error.contains("%1") || error.contains("exactly once"),
        "{error}"
    );
}

#[test]
fn native_syntax_apply_preserves_latent_effects_and_requires_handlers() {
    let source = common::cinch_corpus::source("syntax_objects", "native_syntax_apply_preserves_latent_effects_and_requires_handlers");
    assert_eq!(
        run_source(source).unwrap(),
        42
    );
    let unhandled = source.replace(
        "handle $(apply (operation!(answer)) [| () |]) with (handler Answer where\n        return value -> value\n        answer unit resume next -> next 42)",
        "$(apply (operation!(answer)) [| () |])",
    );
    let error = check_sources(&unhandled, "unhandled-syntax-application.cinch")
        .err()
        .expect("syntax construction must not hide a performed effect")
        .to_string();
    assert!(
        error.contains("pure") || error.contains(common::cinch_corpus::source("syntax_objects", "native_syntax_apply_preserves_latent_effects_and_requires_handlers_2")),
        "{error}"
    );
    let erased_carrier = source.replace("Code ( [Answer] Int)", "Code (Unit -> Int)");
    let error = check_sources(&erased_carrier, "false-pure-operation-code.cinch")
        .err()
        .expect("a surrounding handler does not make a falsely pure Code carrier valid")
        .to_string();
    assert!(error.contains("pure") || error.contains(common::cinch_corpus::source("syntax_objects", "native_syntax_apply_preserves_latent_effects_and_requires_handlers_3")), "{error}");
}

#[test]
fn native_syntax_apply_cannot_escape_staging_or_apply_ill_typed_code() {
    let runtime = common::cinch_corpus::source("syntax_objects", "native_syntax_apply_cannot_escape_staging_or_apply_ill_typed_code");
    let error = check_sources(runtime, "runtime-syntax-application.cinch")
        .err()
        .expect("syntax assembly is compile-time only")
        .to_string();
    assert!(error.contains("compile-time only"), "{error}");
    let wrong = common::cinch_corpus::source("syntax_objects", "native_syntax_apply_cannot_escape_staging_or_apply_ill_typed_code_2");
    let error = check_sources(wrong, "ill-typed-syntax-application.cinch")
        .err()
        .expect("the assembled AST must still pass ordinary checking")
        .to_string();
    assert!(error.contains("Int") && error.contains("Bool"), "{error}");
}
#[test]
fn native_syntax_record_keeps_definition_constructor_and_source_fields() {
    let source = common::cinch_corpus::source("syntax_objects", "native_syntax_record_keeps_definition_constructor_and_source_fields");
    assert_eq!(
        run_source(source).unwrap(),
        42
    );
    let unknown_field = source.replace("{ value = inc!", "{ absent = inc!");
    let error = check_sources(&unknown_field, "unknown-native-record-field.cinch")
        .err()
        .expect("the native record must retain its field schema")
        .to_string();
    assert!(error.contains("unknown record field absent"), "{error}");
    let wrong_field = source.replace("payload + (10 <#> 3 <#> 2)", "True");
    let error = check_sources(&wrong_field, "wrong-native-record-field-type.cinch")
        .err()
        .expect("the native record must retain its field type")
        .to_string();
    assert!(error.contains("Bool") && error.contains("Int"), "{error}");
}

#[test]
fn native_syntax_definition_uses_actual_macro_scope_without_private_name_forgery() {
    let source = common::cinch_corpus::source("syntax_objects", "native_syntax_definition_uses_actual_macro_scope_without_private_name_forgery");
    assert_eq!(
        run_source(source).unwrap(),
        42
    );
    let forbidden = source.replace("main = read!(public)", "main = read!(hiddenValue)");
    let error = check_sources(&forbidden, "forged-definition-name.cinch")
        .err()
        .expect("descriptive Names cannot acquire private imports or caller bindings")
        .to_string();
    assert!(
        error.contains("hiddenValue")
            && error.contains("not bound in captured source scope Factory"),
        "{error}"
    );
}
fn prepare(source: &str) -> cinch::syntax::PreparedTerm {
    let mut datum = parse(source);
    let mut holes = Vec::new();
    ast::collect_template_holes(&mut datum, &mut holes);
    let template = TermTemplate::new(datum, holes.len(), SyntaxScope::new("Library")).unwrap();
    let resolve = |site: &ast::RefSite| {
        (site.name == "helper").then(|| ("Library".into(), site.name.clone()))
    };
    let mut serial = 0;
    let mut fresh = |name: &str| {
        serial += 1;
        format!("{name}${serial}")
    };
    let mut cx = ast::HygCx {
        resolve: &resolve,
        fresh: &mut fresh,
        own_values: vec![],
        own_types: vec![],
        owned_declarations: Vec::new(),
    };
    template.prepare(&mut cx).unwrap()
}

#[test]
fn syntax_objects_splice_captured_trees_after_template_binders_are_fresh() {
    let captured = CapturedTerm::new(parse("helper"), SyntaxScope::new("Caller"));
    let span = captured.datum().span();
    let output = prepare("let helper = 2 in ($(captured), helper)")
        .substitute(&[captured.clone()])
        .unwrap();
    let ast::Term::Let(decls, body, _) = output.datum() else {
        panic!("a let tree")
    };
    let name = match &decls[0] {
        ast::LocalDecl::Eq { name, .. }
        | ast::LocalDecl::Bind {
            pat: ast::Pat::Var(name, _),
            ..
        } => name,
        _ => panic!("a fresh binder"),
    };
    let ast::Term::Tuple(items, _) = &**body else {
        panic!("a pair")
    };
    let ast::Term::Var(caller) = &items[0] else {
        panic!("captured caller reference")
    };
    let ast::Term::Var(generated) = &items[1] else {
        panic!("generated reference")
    };
    assert_eq!(caller.name.text, "helper");
    assert_eq!(caller.name.span, span);
    assert_eq!(generated.name.text, name.text);
    assert_ne!(name.text, caller.name.text);
    assert_eq!(captured.scope().module(), "Caller");
}

#[test]
fn syntax_objects_keep_definition_site_helpers_separate_from_captures() {
    let output = prepare("(helper, $(captured))")
        .substitute(&[CapturedTerm::new(
            parse("helper"),
            SyntaxScope::new("Caller"),
        )])
        .unwrap();
    let ast::Term::Tuple(items, _) = output.datum() else {
        panic!("a pair")
    };
    let ast::Term::Var(helper) = &items[0] else {
        panic!("definition-site helper")
    };
    let ast::Term::Var(captured) = &items[1] else {
        panic!("call-site capture")
    };
    assert_eq!(helper.quals[0].text, "Library");
    assert!(captured.quals.is_empty());
}

#[test]
fn syntax_objects_refuse_out_of_range_slots_and_wrong_capture_counts() {
    let datum = ast::Term::SpliceHole {
        kind: ast::SpliceKind::Term,
        idx: 1,
        span: ast::Span::new(4, 9),
    };
    let error = TermTemplate::new(datum, 1, SyntaxScope::new("Library")).unwrap_err();
    assert!(error.message.contains("outside 1 capture slots"));
    assert_eq!(error.span.unwrap().line(), 4);
    assert!(prepare("$(value)")
        .substitute(&[])
        .unwrap_err()
        .message
        .contains("expects 1 captures"));
    let captured = CapturedTerm::new(parse("helper"), SyntaxScope::new("Caller"));
    assert!(prepare("helper")
        .substitute(&[captured])
        .unwrap_err()
        .message
        .contains("expects 0 captures"));
}

#[test]
fn failed_template_walk_restores_its_lexical_scope() {
    let resolve = |site: &ast::RefSite| {
        (site.name == "helper").then(|| ("Library".into(), site.name.clone()))
    };
    let mut serial = 0;
    let mut fresh = |name: &str| {
        serial += 1;
        format!("{name}${serial}")
    };
    let mut cx = ast::HygCx {
        resolve: &resolve,
        fresh: &mut fresh,
        own_values: vec![],
        own_types: vec![],
        owned_declarations: Vec::new(),
    };
    let mut scope = ast::HygScope::new();
    assert!(ast::hyg_term(&parse("let helper = 2 in missing"), &mut cx, &mut scope).is_err());
    let ast::Term::Var(helper) = ast::hyg_term(&parse("helper"), &mut cx, &mut scope).unwrap()
    else {
        panic!("definition-site helper")
    };
    assert_eq!(helper.quals[0].text, "Library");
    assert_eq!(helper.name.text, "helper");
}

fn run_quote(expression: &str, expected: i32) {
    let source = common::cinch_corpus::fill(&common::cinch_corpus::source("syntax_objects", "run_quote"), &[("expression", &(expression).to_string())]);
    let code = run_source(&source)
        .unwrap_or_else(|e| panic!("quotation {expression:?}: {e}"));
    assert_eq!(code, expected, "quotation {expression:?}");
}

/// A quotation bound to a stage declaration and spliced by name evaluates
/// end to end: `$(quoted)` resolves the declaration anywhere in the module,
/// fills the template, and the filled code is checked where it lands. It is
/// the only form that proves the lookup sees the module rather than the
/// walk's remaining suffix.
#[test]
fn named_quotation_declaration_splices_into_generated_declarations() {
    let source = common::cinch_corpus::source("syntax_objects", "named_quotation_declaration_splices_into_generated_declarations");
    assert_eq!(run_source(source).unwrap(), 42);
}

#[test]
fn child_terms_do_not_export_bindings_to_siblings() {
    for child in [
        "let helper = 2 in helper",
        "(\\helper -> helper) 2",
        "let f helper = helper in f 2",
    ] {
        run_quote(
            &format!("case ({child}, helper) of {{ (a, b) -> a + b }}"),
            42,
        );
    }
}

#[test]
fn branches_and_case_alternatives_have_separate_scopes() {
    run_quote("if False then let helper = 2 in helper else helper", 40);
    run_quote(
        "case True of { True -> let helper = 2 in helper; False -> helper }",
        2,
    );
}

#[test]
fn local_signatures_and_definitions_share_one_binding() {
    run_quote("let value :: Int; value = 2 in value + helper", 42);
    run_quote("let helper :: Int; helper = helper + 2 in helper", 42);
    run_quote("let f :: Int -> Int; f helper = helper in f 2 + helper", 42);
}

#[test]
fn recursive_groups_prebind_all_names_and_pair_their_annotations() {
    run_quote(
        r#"letrec even: Nat -> Bool; odd: Nat -> Bool; even = \n -> if n == 0 then True else odd (n - 1); odd = \n -> if n == 0 then False else even (n - 1) in if even 4 then helper + 2 else 1"#,
        42,
    );
}

#[test]
fn local_function_parameters_do_not_capture_later_local_bindings() {
    run_quote("let f helper = helper; result = helper + 2 in result", 42);
}

#[test]
fn captured_call_site_parameters_survive_generated_binders() {
    let source = common::cinch_corpus::source("syntax_objects", "captured_call_site_parameters_survive_generated_binders");
    assert_eq!(
        run_source(source).unwrap(),
        42
    );
}

#[test]
fn declaration_parameters_do_not_leak_between_generated_equations() {
    let source = common::cinch_corpus::source("syntax_objects", "declaration_parameters_do_not_leak_between_generated_equations");
    assert_eq!(
        run_source(source).unwrap(),
        42
    );
}

#[test]
fn spliced_syntax_keeps_native_linear_usage_checks() {
    let source = common::cinch_corpus::source("syntax_objects", "spliced_syntax_keeps_native_linear_usage_checks");
    assert_eq!(
        run_source(source).unwrap(),
        42
    );
    let duplicated = source.replace("case ($(arg) :: Token) of { Token value -> value }",
        "let first = ($(arg) :: Token) in let second = ($(arg) :: Token) in case first of { Token a -> case second of { Token b -> a + b } }");
    let error = run_source(&duplicated)
        .unwrap_err()
        .to_string();
    assert!(error.contains("multiplicity %1"), "{error}");
}

#[test]
fn quoted_handler_return_patterns_bind_their_own_bodies() {
    for (body, expected) in [("2", 2), ("ask ()", 40)] {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("syntax_objects", "quoted_handler_return_patterns_bind_their_own_bodies"), &[("body", &(body).to_string())]);
        assert_eq!(
            run_source(&source).unwrap(),
            expected
        );
    }
}

#[test]
fn qualified_effect_helpers_ignore_unrelated_caller_bindings() {
    let source = common::cinch_corpus::source("syntax_objects", "qualified_effect_helpers_ignore_unrelated_caller_bindings");
    assert_eq!(
        run_source(source).unwrap(),
        42
    );
    let unhandled = common::cinch_corpus::source("syntax_objects", "qualified_effect_helpers_ignore_unrelated_caller_bindings_2");
    let error = run_source(unhandled)
        .unwrap_err()
        .to_string();
    assert!(error.contains("must be pure"), "{error}");
}

#[test]
fn qualified_comparison_facts_follow_the_resolved_method_after_renaming() {
    let source = common::cinch_corpus::source("syntax_objects", "qualified_comparison_facts_follow_the_resolved_method_after_renaming");
    assert_eq!(
        run_source(source).unwrap(),
        0
    );
    let forged = source.replace("then 5 - n", "then n - 5");
    let error = check_sources(&forged, "renamed-comparison.cinch")
        .unwrap_err()
        .to_string();
    assert!(error.contains("obligation"), "{error}");
}

#[test]
fn same_spelled_qualified_user_operators_do_not_grant_arithmetic_facts() {
    let source = common::cinch_corpus::source("syntax_objects", "same_spelled_qualified_user_operators_do_not_grant_arithmetic_facts");
    check_sources(
        &source.replace("n - i", "(0 :: Nat)"),
        "user-comparison.cinch",
    )
    .unwrap();
    let error = check_sources(source, "user-comparison.cinch")
        .unwrap_err()
        .to_string();
    assert!(error.contains("obligation"), "{error}");
}

#[test]
fn definition_site_private_helpers_survive_without_becoming_caller_names() {
    let source = common::cinch_corpus::source("syntax_objects", "definition_site_private_helpers_survive_without_becoming_caller_names");
    assert_eq!(
        run_source(source).unwrap(),
        42
    );
    let direct = source.replace("main = wrap!(secret)", "main = Library.secret");
    let error = check_sources(&direct, "private-helper.cinch")
        .unwrap_err()
        .to_string();
    assert!(error.contains("unknown name Library.secret"), "{error}");
}

#[test]
fn helper_member_and_module_aliases_resolve_where_the_template_is_defined() {
    let source = common::cinch_corpus::source("syntax_objects", "helper_member_and_module_aliases_resolve_where_the_template_is_defined");
    assert_eq!(
        run_source(source).unwrap(),
        42
    );
    let qualified = source
        .replace(common::cinch_corpus::source("syntax_objects", "helper_member_and_module_aliases_resolve_where_the_template_is_defined_2"), common::cinch_corpus::source("syntax_objects", "helper_member_and_module_aliases_resolve_where_the_template_is_defined_3"))
        .replace("$(arg) + renamed", "$(arg) + H.helper");
    assert_eq!(
        run_source(&qualified).unwrap(),
        42
    );
}

#[test]
fn captured_source_does_not_acquire_a_templates_private_binding_authority() {
    let source = common::cinch_corpus::source("syntax_objects", "captured_source_does_not_acquire_a_templates_private_binding_authority");
    let error = check_sources(source, "captured-private-helper.cinch")
        .unwrap_err()
        .to_string();
    assert!(error.contains("unknown name Library.secret"), "{error}");
}

#[test]
fn binding_identity_scheduling_keeps_ordinary_recursive_components() {
    let source = common::cinch_corpus::source("syntax_objects", "binding_identity_scheduling_keeps_ordinary_recursive_components");
    assert_eq!(
        run_source(source).unwrap(),
        42
    );
}

#[test]
fn ordinary_recursive_components_cannot_hide_a_staging_cycle() {
    let source = common::cinch_corpus::source("syntax_objects", "ordinary_recursive_components_cannot_hide_a_staging_cycle");
    let error = check_sources(source, "mixed-staging-cycle.cinch")
        .unwrap_err()
        .to_string();
    assert!(error.contains("stage dependency cycle"), "{error}");
    assert!(
        error.contains("generate block") && error.contains("staged"),
        "{error}"
    );
}

#[test]
fn checked_quotations_retain_type_directed_constructor_identity() {
    let source = common::cinch_corpus::source("syntax_objects", "checked_quotations_retain_type_directed_constructor_identity");
    assert_eq!(
        run_source(source).unwrap(),
        42
    );
    // Checking this quote as a List must not let later emission choose the
    // same-spelled Vec constructor instead.
    let changed = source.replace(common::cinch_corpus::source("syntax_objects", "checked_quotations_retain_type_directed_constructor_identity_2"), common::cinch_corpus::source("syntax_objects", "checked_quotations_retain_type_directed_constructor_identity_3"));
    let error = check_sources(&changed, "constructor-identity.cinch")
        .unwrap_err()
        .to_string();
    assert!(error.contains("List") && error.contains("Vec"), "{error}");
}

#[test]
fn quoted_private_constructors_work_in_terms_and_patterns() {
    let source = common::cinch_corpus::source("syntax_objects", "quoted_private_constructors_work_in_terms_and_patterns");
    assert_eq!(
        run_source(source).unwrap(),
        42
    );
    let forged = source.replace("inspect!(make!(()))", "inspect!(Library.Hide 42)");
    let error = check_sources(&forged, "captured-private-constructor.cinch")
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("Hide") && (error.contains("unknown") || error.contains("not exported")),
        "{error}"
    );
}

#[test]
fn private_type_annotations_stay_with_their_defining_module() {
    let source = common::cinch_corpus::source("syntax_objects", "private_type_annotations_stay_with_their_defining_module");
    assert_eq!(
        run_source(source).unwrap(),
        42
    );
    let forged = source.replace(
        "main = value!(())",
        "main = let x :: Library.Hidden; x = Library.Hide 42 in 0",
    );
    let error = check_sources(&forged, "private-type.cinch")
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("Hidden") || error.contains("Hide"),
        "{error}"
    );
}

#[test]
fn sharing_a_source_file_does_not_grant_macro_private_access() {
    let source = common::cinch_corpus::source("syntax_objects", "sharing_a_source_file_does_not_grant_macro_private_access");
    let error = check_sources(source, "same-file-private.cinch")
        .unwrap_err()
        .to_string();
    assert!(error.contains("unknown name Library.secret"), "{error}");
}

#[test]
fn checked_helper_identity_cannot_be_captured_by_a_caller_parameter() {
    let source = common::cinch_corpus::source("syntax_objects", "checked_helper_identity_cannot_be_captured_by_a_caller_parameter");
    assert_eq!(
        run_source(source).unwrap(),
        42
    );
}
