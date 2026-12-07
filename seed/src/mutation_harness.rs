//! Native mutation-test entry points, checked through the ordinary source pipeline.
//!
//! Source declarations, including their `main`, are left intact. The caller must
//! compile `modules` with `entry_module` as its sole staging entry module, then
//! run each non-ignored case in a separate bounded process. Expected failure and
//! diagnostic matching belong to that parent, not to the child entry point.

use std::collections::HashMap;

use crate::ast::*;
use crate::lexer::Span;
use crate::types::{ClassApp, EffLabel, EffRow, Mult, RowTail, Scheme, Ty};
use crate::{Error, Result};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MutationTestCase {
    pub index: usize,
    pub name: String,
    pub ignored: bool,
    pub should_fail: bool,
    pub fail_expected: Option<String>,
    pub timeout_ms: Option<u64>,
    pub serial: bool,
}

pub struct MutationHarness {
    pub modules: Vec<Module>,
    pub cases: Vec<MutationTestCase>,
    pub entry_module: String,
}

#[derive(Default)]
struct Discovery {
    is_test: bool,
    attrs: Vec<Attribute>,
    has_body: bool,
    span: Option<Span>,
}

#[derive(Clone, Copy)]
enum ReturnKind { Int, Bool, Unit, Result(bool), Check, CheckList }

/// Extract real `#[test]` cases, or one source-main case if none exist.
///
/// `scheme_of` must return the already ordinarily checked scheme, including for
/// private and inferred definitions. It must not evaluate a test. `test_only`
/// and `cfg(test)` declarations remain available as helpers but are not cases,
/// matching the self-hosted RuntimeIr discovery semantics.
pub fn prepare(
    source: &[Module],
    mut scheme_of: impl FnMut(&str, &str) -> Result<Scheme>,
) -> Result<MutationHarness> {
    let mut discovered = Vec::new();
    for (module_index, module) in source.iter().enumerate() {
        let mut names = Vec::new();
        let mut declarations = HashMap::<String, Discovery>::new();
        for decl in &module.decls {
            collect(decl, &[], &mut names, &mut declarations);
        }
        for name in names {
            let info = declarations.remove(&name).expect("collected declaration");
            if info.is_test {
                if !info.has_body {
                    return Err(Error::at(info.span.unwrap_or(module.span), format!("#[test] target `{name}` has no definition")));
                }
                discovered.push((module_index, name, info));
            }
        }
    }
    if discovered.is_empty() {
        // The source entry is the last input module, as in the mutation CLI.
        let (module_index, module) = source.iter().enumerate().next_back()
            .ok_or_else(|| Error::plain("mutation test harness requires a source module"))?;
        discovered.push((module_index, "main".into(), Discovery { has_body: true, span: Some(module.span), ..Discovery::default() }));
    }

    let mut modules = source.to_vec();
    let entry_module = fresh_module_name(source);
    let span = source[0].span;
    let selector = "mutation-test-index";
    let mut harness = Module {
        attrs: Vec::new(), name: name(&entry_module, span), params: Vec::new(),
        imports: Vec::new(), decls: vec![Decl::Foreign(ForeignDecl {
            is_import: true, abi: "ccall".into(), symbol: "cinch_active_mutation_test_index".into(),
            name: name(selector, span), ty: Type::Fun {
                arg: Box::new(Type::Unit(span)), mult: None, eff: None,
                res: Box::new(type_con("I64", span)), span,
            }, span,
        })], span,
    };
    let mut cases = Vec::with_capacity(discovered.len());
    let mut main_effect = EffRow::pure();
    let mut branches = Vec::with_capacity(discovered.len());
    for (index, (module_index, test_name, discovery)) in discovered.into_iter().enumerate() {
        let module = &mut modules[module_index];
        let test_span = discovery.span.unwrap_or(module.span);
        let scheme = scheme_of(&module.name.text, &test_name)?;
        let (takes_unit, kind) = entry_shape(&scheme).ok_or_else(|| Error::at(test_span, format!(
            "mutation test `{}` must return Int, Bool, Unit, Result e a, Effect.Test.Check, or List Effect.Test.Check, directly or from one Unit argument (optionally using Io)", test_name
        )))?;
        let mut case = MutationTestCase { index, name: format!("{}.{}", module.name.text, test_name), ignored: false, should_fail: false, fail_expected: None, timeout_ms: None, serial: false };
        parse_metadata(&discovery.attrs, &mut case)?;
        let adapter = fresh_value_name(module, &format!("mutation-case-{index}"));
        // Use private local access rather than exporting the original test.
        let mut value = var(&test_name, test_span);
        if takes_unit { value = apply(value, vec![Term::Unit(test_span)], test_span); }
        let string_alias = fresh_alias(module, &format!("MutationString{index}"));
        let check_alias = fresh_alias(module, &format!("MutationCheck{index}"));
        let core_alias = fresh_alias(module, &format!("MutationCore{index}"));
        let mut needed_strings = false;
        let mut needed_checks = false;
        let mut needed_core = false;
        let reporting = matches!(kind, ReturnKind::Result(true) | ReturnKind::Check | ReturnKind::CheckList);
        let effect = adapter_effect(&scheme, reporting);
        for label in &effect.labels {
            if !main_effect.labels.contains(label) { main_effect.labels.push(label.clone()); }
        }
        module.decls.push(signature(&adapter, exit_scheme(effect, false), test_span));
        let converted = match kind {
            ReturnKind::Int => value,
            ReturnKind::Bool => boolean_exit(value, test_span),
            ReturnKind::Unit => strict_then(value, int(0, test_span), test_span),
            ReturnKind::Result(print_error) => {
                needed_core = true;
                needed_strings = print_error;
                let err = if print_error { print_then(var("mutation-error", test_span), &string_alias, int(1, test_span), test_span) } else { int(1, test_span) };
                Term::Case(Box::new(value), vec![
                    alt(con_pat(&core_alias, "Ok", vec![Pat::Wild(test_span)], test_span), int(0, test_span), test_span),
                    alt(con_pat(&core_alias, "Err", vec![if print_error { Pat::Var(name("mutation-error", test_span), test_span) } else { Pat::Wild(test_span) }], test_span), err, test_span),
                ], test_span)
            }
            ReturnKind::Check | ReturnKind::CheckList => {
                needed_checks = true;
                needed_strings = true;
                let check_one = fresh_value_name(module, &format!("mutation-check-{index}"));
                module.decls.push(signature(&check_one, check_scheme(false), test_span));
                module.decls.push(equation(&check_one, vec![Pat::Var(name("mutation-check-value", test_span), test_span)], check_body(var("mutation-check-value", test_span), &check_alias, &string_alias, test_span), test_span));
                if matches!(kind, ReturnKind::CheckList) {
                    let check_list = fresh_value_name(module, &format!("mutation-check-list-{index}"));
                    module.decls.push(signature(&check_list, check_scheme(true), test_span));
                    let head_code = apply(var(&check_one, test_span), vec![var("mutation-head", test_span)], test_span);
                    let rest = apply(var(&check_list, test_span), vec![var("mutation-tail", test_span)], test_span);
                    let next = Term::Case(Box::new(head_code), vec![alt(Pat::Int("0".into(), test_span), rest, test_span), alt(Pat::Wild(test_span), int(1, test_span), test_span)], test_span);
                    let body = Term::Case(Box::new(var("mutation-checks", test_span)), vec![
                        alt(Pat::List(Vec::new(), test_span), int(0, test_span), test_span),
                        alt(Pat::Cons(Box::new(Pat::Var(name("mutation-head", test_span), test_span)), Box::new(Pat::Var(name("mutation-tail", test_span), test_span)), test_span), next, test_span),
                    ], test_span);
                    module.decls.push(equation(&check_list, vec![Pat::Var(name("mutation-checks", test_span), test_span)], body, test_span));
                    apply(var(&check_list, test_span), vec![value], test_span)
                } else { apply(var(&check_one, test_span), vec![value], test_span) }
            }
        };
        if needed_strings { add_import(module, import("Data.String", &string_alias, test_span)); }
        if needed_checks { add_import(module, import("Effect.Test", &check_alias, test_span)); }
        if needed_core { add_import(module, import("Data.Core", &core_alias, test_span)); }
        // Keep the checked source row in the explicit adapter signature;
        // reporting adds IO, with its capability supplied lexically below.
        let body = Term::With { name: name("mutation-io", test_span), value: Box::new(apply(var("newIO", test_span), vec![Term::Unit(test_span)], test_span)), body: Box::new(converted), span: test_span };
        module.decls.push(equation(&adapter, vec![Pat::Unit(test_span)], body, test_span));
        export_generated(module, &adapter, test_span);
        let alias = format!("MutationSource{index}");
        add_import(&mut harness, import(&module.name.text, &alias, test_span));
        branches.push(alt(Pat::Int(index.to_string(), test_span), apply(qualified_var(&alias, &adapter, test_span), vec![Term::Unit(test_span)], test_span), test_span));
        cases.push(case);
    }
    branches.push(alt(Pat::Wild(span), int(2, span), span));
    let dispatch = Term::Case(Box::new(apply(var(selector, span), vec![Term::Unit(span)], span)), branches, span);
    harness.decls.push(signature("main", exit_scheme(main_effect, false), span));
    harness.decls.push(equation("main", vec![Pat::Unit(span)], dispatch, span));
    modules.push(harness);
    Ok(MutationHarness { modules, cases, entry_module })
}

fn entry_shape(scheme: &Scheme) -> Option<(bool, ReturnKind)> {
    if !scheme.row_params.is_empty() { return None; }
    if !scheme.params.is_empty() || !scheme.con_params.is_empty() || !scheme.idx_params.is_empty()
        || !scheme.val_params.is_empty() || !scheme.obligs.is_empty()
        || scheme.ctx.iter().any(|(_, class)| class.class != "Io" || class.args.len() != 1) { return None; }
    let (takes_unit, result) = match &scheme.ty {
        Ty::Fun(domain, _, _, result) if matches!(domain.as_ref(), Ty::Unit) => (true, result.as_ref()),
        Ty::Pi { dom, cod, .. } if matches!(dom.as_ref(), Ty::Unit) => (true, cod.as_ref()),
        ty => (false, ty),
    };
    let kind = match result {
        Ty::Int => ReturnKind::Int,
        Ty::Bool => ReturnKind::Bool,
        Ty::Unit => ReturnKind::Unit,
        Ty::Adt(head, args) if head.as_str() == crate::known::RESULT && args.len() == 2 => ReturnKind::Result(matches!(&args[0], Ty::Adt(head, args) if head.as_str() == crate::known::STRING && args.is_empty())),
        Ty::Adt(head, args) if head.as_str() == "Effect.Test.Check" && args.is_empty() => ReturnKind::Check,
        Ty::Adt(head, args) if head.as_str() == crate::known::LIST && matches!(args.as_slice(), [Ty::Adt(head, args)] if head.as_str() == "Effect.Test.Check" && args.is_empty()) => ReturnKind::CheckList,
        _ => return None,
    };
    Some((takes_unit, kind))
}

fn collect(decl: &Decl, inherited: &[Attribute], order: &mut Vec<String>, declarations: &mut HashMap<String, Discovery>) {
    match decl {
        Decl::Attributed { attrs, inner } => {
            let mut all = inherited.to_vec(); all.extend_from_slice(attrs);
            collect(inner, &all, order, declarations);
        }
        Decl::Conditional { inner, .. } => collect(inner, inherited, order, declarations),
        Decl::ValueSig { name, .. } => {
            let info = declarations.entry(name.text.clone()).or_insert_with(|| { order.push(name.text.clone()); Discovery::default() });
            info.span = Some(name.span);
            info.attrs.extend_from_slice(inherited);
            info.is_test = info.attrs.iter().any(|a| a.name() == "test");
        }
        Decl::Equation { eq, .. } => {
            let name = &eq.name;
            let info = declarations.entry(name.text.clone()).or_insert_with(|| { order.push(name.text.clone()); Discovery::default() });
            info.span = Some(name.span);
            info.attrs.extend_from_slice(inherited);
            info.has_body = true;
            info.attrs.extend_from_slice(&eq.attrs);
            info.is_test = info.attrs.iter().any(|a| a.name() == "test");
        }
        _ => {}
    }
}

fn parse_metadata(attrs: &[Attribute], case: &mut MutationTestCase) -> Result<()> {
    for attr in attrs {
        let raw = attr.args.as_deref().unwrap_or("").trim().trim_start_matches('=').trim();
        match attr.name().as_str() {
            "test" => for option in split_options(raw) { metadata_option(option, case, attr.span)?; },
            "ignore" => { case.ignored = true; if !raw.is_empty() { quoted(raw, attr.span)?; } }
            "should_fail" => {
                case.should_fail = true;
                if !raw.is_empty() {
                    case.fail_expected = Some(quoted(raw.strip_prefix("expected").and_then(|s| s.trim().strip_prefix('=')).unwrap_or(raw).trim(), attr.span)?);
                }
            }
            "timeout" => case.timeout_ms = Some(timeout(raw, attr.span)?),
            "serial" => {
                if !raw.is_empty() { return Err(Error::at(attr.span, "#[serial] takes no arguments")); }
                case.serial = true;
            }
            _ => {}
        }
    }
    Ok(())
}

fn metadata_option(raw: &str, case: &mut MutationTestCase, span: Span) -> Result<()> {
    let (key, value) = raw.split_once('=').map_or((raw.trim(), None), |(k, v)| (k.trim(), Some(v.trim())));
    match (key, value) {
        ("", None) => {}
        ("serial", None) => case.serial = true,
        ("ignore", value) => { case.ignored = true; if let Some(v) = value { quoted(v, span)?; } }
        ("should_fail", value) | ("expected", value) => { case.should_fail = true; if let Some(v) = value { case.fail_expected = Some(quoted(v, span)?); } }
        ("timeout", Some(v)) => case.timeout_ms = Some(timeout(v, span)?),
        ("retries", Some(v)) => { v.parse::<u64>().map_err(|_| Error::at(span, "test retries must be a natural number"))?; }
        ("tag" | "group", Some(v)) => { quoted(v, span)?; }
        _ => return Err(Error::at(span, format!("unsupported #[test] option `{raw}`"))),
    }
    Ok(())
}

fn timeout(raw: &str, span: Span) -> Result<u64> {
    raw.parse::<u64>().ok().filter(|&n| n > 0).ok_or_else(|| Error::at(span, "test timeout must be a positive millisecond count"))
}

fn quoted(raw: &str, span: Span) -> Result<String> {
    let text = raw.strip_prefix('"').and_then(|s| s.strip_suffix('"')).ok_or_else(|| Error::at(span, "test metadata expects a quoted string"))?;
    let mut result = String::new();
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' { result.push(ch); continue; }
        result.push(match chars.next() {
            Some('n') => '\n', Some('r') => '\r', Some('t') => '\t', Some('"') => '"', Some('\\') => '\\',
            _ => return Err(Error::at(span, "invalid test metadata string escape")),
        });
    }
    Ok(result)
}

fn split_options(raw: &str) -> Vec<&str> {
    let mut result = Vec::new(); let mut start = 0; let mut quoted = false; let mut escaped = false;
    for (index, ch) in raw.char_indices() {
        if escaped { escaped = false; continue; }
        if ch == '\\' && quoted { escaped = true; }
        else if ch == '"' { quoted = !quoted; }
        else if ch == ',' && !quoted { result.push(raw[start..index].trim()); start = index + 1; }
    }
    result.push(raw[start..].trim()); result
}

fn name(text: &str, span: Span) -> Name { Name::new(text, span) }
fn path(text: &str, span: Span) -> ConPath { ConPath { segments: text.split('.').map(|s| name(s, span)).collect() } }
fn type_con(text: &str, span: Span) -> Type { Type::Con(path(text, span), span) }
fn var(text: &str, span: Span) -> Term { qualified_var("", text, span) }
fn qualified_var(owner: &str, text: &str, span: Span) -> Term { Term::Var(VarPath { quals: if owner.is_empty() { Vec::new() } else { owner.split('.').map(|s| name(s, span)).collect() }, name: name(text, span) }) }
fn apply(head: Term, args: Vec<Term>, span: Span) -> Term { Term::App(Box::new(head), args, span) }
fn int(value: i64, span: Span) -> Term { Term::Ann(Box::new(Term::Int(value.to_string(), span)), Box::new(type_con("Int", span)), span) }
fn alt(pat: Pat, body: Term, span: Span) -> Alt { Alt { attrs: Vec::new(), pat, guard: None, guard_attrs: Vec::new(), body, span } }
fn con_pat(alias: &str, constructor: &str, args: Vec<Pat>, span: Span) -> Pat { Pat::Con(path(&format!("{alias}.{constructor}"), span), args, span) }
fn equation(text: &str, pats: Vec<Pat>, body: Term, span: Span) -> Decl { Decl::Equation { modifier: None, eq: std::sync::Arc::new(Equation { attrs: Vec::new(), name: name(text, span), pats, guard: None, body, locals: Vec::new(), span }) } }
fn signature(text: &str, scheme: Scheme, span: Span) -> Decl {
    let mut ty = Type::Elaborated(Box::new(Scheme::mono(scheme.ty)), span);
    if !scheme.ctx.is_empty() {
        let obligations = scheme.ctx.into_iter().map(|(binder, class)| Oblig::Class(Constraint {
            name: name(&binder, span), class: path(&class.class, span),
            args: class.args.into_iter().map(|arg| Type::Elaborated(Box::new(Scheme::mono(arg)), span)).collect(), span,
        })).collect();
        ty = Type::Using(obligations, Box::new(ty), span);
    }
    if !scheme.region_params.is_empty() {
        ty = Type::Forall(scheme.region_params.iter().map(|region| TypeBinder { name: name(region, span), ann: Some(type_con("Region", span)), implicit: false }).collect(), Box::new(ty), span);
    }
    Decl::ValueSig { name: name(text, span), modifier: None, owned_attrs: Vec::new(), ty, span }
}
fn adapter_effect(scheme: &Scheme, reporting: bool) -> EffRow {
    let row = match &scheme.ty {
        Ty::Fun(_, _, row, _) | Ty::Pi { eff: row, .. } => row.clone(),
        _ => EffRow::pure(),
    };
    let renaming = scheme.region_params.iter().map(|r| (r.clone(), "mutation-r".to_string())).collect();
    let mut row = row.rename(&renaming);
    if reporting {
        let io = EffLabel::with_arg("IO", "mutation-r");
        if !row.labels.contains(&io) { row.labels.push(io); }
    }
    row
}
fn exit_scheme(effect: EffRow, needs_io: bool) -> Scheme {
    let mut scheme = Scheme::mono(Ty::fun_mult(Ty::Unit, Mult::Many, effect, Ty::Int));
    scheme.region_params = vec!["mutation-r".into()];
    if needs_io {
        scheme.ctx.push(("mutation-io".into(), ClassApp { class: "Io".into(), args: vec![Ty::Region("mutation-r".into())] }));
    }
    scheme
}
fn check_scheme(list: bool) -> Scheme {
    let check = Ty::Adt("Effect.Test.Check".into(), Vec::new());
    let domain = if list { Ty::Adt(crate::known::LIST.into(), vec![check]) } else { check };
    let mut scheme = exit_scheme(EffRow { labels: vec![EffLabel::with_arg("IO", "mutation-r")], tail: RowTail::Closed }, true);
    scheme.ty = Ty::fun_mult(domain, Mult::Many, EffRow::closed(vec![EffLabel::with_arg("IO", "mutation-r")]), Ty::Int);
    scheme
}
fn import(owner: &str, alias: &str, span: Span) -> Import { Import { path: path(owner, span), alias: Some(name(alias, span)), stage: false, args: Vec::new(), members: Vec::new(), hidden: Vec::new(), when: Vec::new(), span } }
fn add_import(module: &mut Module, import: Import) {
    module.decls.push(Decl::Import(import.clone()));
    module.imports.push(import);
}
fn strict_then(value: Term, next: Term, span: Span) -> Term { Term::Case(Box::new(value), vec![alt(Pat::Wild(span), next, span)], span) }
fn boolean_exit(value: Term, span: Span) -> Term { Term::If { cond: Box::new(value), then: Box::new(int(0, span)), els: Box::new(int(1, span)), cond_attrs: crate::core::CompactVec::new(), then_attrs: crate::core::CompactVec::new(), else_attrs: crate::core::CompactVec::new(), span } }
fn print_then(message: Term, strings: &str, next: Term, span: Span) -> Term {
    let bytes = apply(qualified_var(strings, "string-to-bytes", span), vec![message], span);
    let write = apply(var("ioWrite", span), vec![bytes], span);
    let newline = apply(var("ioWrite", span), vec![apply(qualified_var(strings, "string-to-bytes", span), vec![Term::Str("\n".into(), span)], span)], span);
    strict_then(write, strict_then(newline, next, span), span)
}
fn check_body(value: Term, checks: &str, strings: &str, span: Span) -> Term {
    let concat = |a, b| apply(qualified_var(strings, "string-concat", span), vec![a, b], span);
    let msg = concat(Term::Str("FAIL [".into(), span), concat(var("mutation-label", span), concat(Term::Str("]: ".into(), span), var("mutation-message", span))));
    Term::Case(Box::new(value), vec![
        alt(con_pat(checks, "Pass", vec![Pat::Wild(span)], span), int(0, span), span),
        alt(con_pat(checks, "Fail", vec![Pat::Var(name("mutation-label", span), span), Pat::Var(name("mutation-message", span), span)], span), print_then(msg, strings, int(1, span), span), span),
    ], span)
}
fn export_generated(module: &mut Module, generated: &str, span: Span) {
    if let Some(Decl::Export(export)) = module.decls.iter_mut().find(|d| matches!(d, Decl::Export(_))) { export.items.push(ExportItem::Name(name(generated, span))); }
}
fn fresh_module_name(modules: &[Module]) -> String {
    let mut candidate = "MutationHarness".to_string();
    while modules.iter().any(|m| m.name.text == candidate) { candidate.push('X'); }
    candidate
}
fn fresh_value_name(module: &Module, base: &str) -> String {
    let mut order = Vec::new(); let mut declarations = HashMap::new();
    for decl in &module.decls { collect(decl, &[], &mut order, &mut declarations); }
    let mut candidate = base.to_owned();
    while declarations.contains_key(&candidate) { candidate.push('x'); }
    candidate
}
fn fresh_alias(module: &Module, base: &str) -> String {
    let mut candidate = base.to_owned();
    while module.imports.iter().any(|i| i.alias.as_ref().is_some_and(|n| n.text == candidate) || i.path.segments.first().is_some_and(|n| n.text == candidate)) { candidate.push('X'); }
    candidate
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(source: &str) -> Vec<Module> {
        let prelude = crate::driver::parse_prelude(&[]).unwrap();
        crate::driver::parse_source(source, "<mutation-harness-test>", &prelude.base, &HashMap::new()).unwrap().modules
    }

    #[test]
    fn real_tests_replace_main_as_cases_without_changing_source_bodies() {
        let source = parsed("module Main where\n  main :: Unit -> Int\n  main () = 1\n  #[test]\n  passing :: Unit -> Bool\n  passing () = True\n");
        let harness = prepare(&source, |_, test| {
            assert_eq!(test, "passing");
            Ok(Scheme::mono(Ty::fun(Ty::Unit, Ty::Bool)))
        }).unwrap();
        assert_eq!(harness.cases.len(), 1);
        assert_eq!(harness.cases[0].name, "Main.passing");
        assert_ne!(harness.entry_module, "Main");
        let original = source[0].decls.iter().find(|d| matches!(d, Decl::Equation { eq, .. } if eq.name.text == "main")).unwrap();
        let preserved = harness.modules[0].decls.iter().find(|d| matches!(d, Decl::Equation { eq, .. } if eq.name.text == "main")).unwrap();
        assert_eq!(format!("{original:?}"), format!("{preserved:?}"));
    }

    #[test]
    fn main_is_only_a_fallback_and_test_only_declarations_are_helpers() {
        let source = parsed("module Main where\n  #[test_only]\n  helper :: Bool\n  helper = True\n  #[cfg(test)]\n  other :: Bool\n  other = True\n  main :: Int\n  main = 0\n");
        let harness = prepare(&source, |_, test| {
            assert_eq!(test, "main");
            Ok(Scheme::mono(Ty::Int))
        }).unwrap();
        assert_eq!(harness.cases[0].name, "Main.main");
    }

    #[test]
    fn preserves_expected_failure_ignore_and_timeout_metadata() {
        let source = parsed("module Main where\n  #[test(ignore, timeout = 23)]\n  #[should_fail(\"needle, with comma\")]\n  expected :: Unit -> Bool\n  expected () = False\n");
        let harness = prepare(&source, |_, _| Ok(Scheme::mono(Ty::fun(Ty::Unit, Ty::Bool)))).unwrap();
        let case = &harness.cases[0];
        assert!(case.ignored);
        assert!(case.should_fail);
        assert_eq!(case.fail_expected.as_deref(), Some("needle, with comma"));
        assert_eq!(case.timeout_ms, Some(23));
        assert!(!case.serial);

        for attribute in ["#[serial]", "#[test(serial)]"] {
            let source = parsed(&format!("module Main where\n  #[test]\n  {attribute}\n  serial-case :: Unit -> Bool\n  serial-case () = True\n"));
            let harness = prepare(&source, |_, _| Ok(Scheme::mono(Ty::fun(Ty::Unit, Ty::Bool)))).unwrap();
            assert!(harness.cases[0].serial);
        }
    }

    #[test]
    fn generated_adapters_are_checked_with_the_original_test_effects() {
        let prelude = crate::driver::parse_prelude(&[]).unwrap();
        let mut source = crate::driver::parse_source(
            include_str!("../prelude/Effect/Test.cinch"),
            "<effect-test-library>", &prelude.base, &HashMap::new(),
        ).unwrap().modules;
        source.extend(crate::driver::parse_source(
            "module Main where\n  import Effect.Test\n  import Data.String\n  import Data.Result\n  main :: Int\n  main = 9\n  #[test]\n  boolean :: Unit -> Bool\n  boolean () = True\n  #[test]\n  integer :: Int\n  integer = 0\n  #[test]\n  unit :: Unit -> Unit\n  unit () = ()\n  #[test]\n  result :: Unit -> Result String Int\n  result () = Err \"needle\"\n  #[test]\n  check :: Unit -> Check\n  check () = Fail \"label\" \"needle\"\n  #[test]\n  checks :: Unit -> List Check\n  checks () = [Pass \"first\", Fail \"second\" \"needle\"]\n  #[test]\n  output :: forall r. using (io :: Io r) => Unit ->{IO r} Bool\n  output () = case ioWrite (string-to-bytes \"hello\") of _ -> True\n",
            "<mutation-harness-test>", &prelude.base, &HashMap::new(),
        ).unwrap().modules);
        let harness = prepare(&source, |_, test| {
            let check = Ty::Adt("Effect.Test.Check".into(), Vec::new());
            let result = match test {
                "boolean" => Ty::Bool,
                "output" => {
                    let mut scheme = exit_scheme(EffRow::closed(vec![EffLabel::with_arg("IO", "mutation-r")]), true);
                    scheme.ty = Ty::fun_mult(Ty::Unit, Mult::Many, EffRow::closed(vec![EffLabel::with_arg("IO", "mutation-r")]), Ty::Bool);
                    return Ok(scheme);
                }
                "integer" => return Ok(Scheme::mono(Ty::Int)),
                "unit" => Ty::Unit,
                "result" => Ty::Adt(crate::known::RESULT.into(), vec![Ty::Adt(crate::known::STRING.into(), Vec::new()), Ty::Int]),
                "check" => check,
                "checks" => Ty::Adt(crate::known::LIST.into(), vec![check]),
                _ => unreachable!(),
            };
            Ok(Scheme::mono(Ty::fun(Ty::Unit, result)))
        }).unwrap();
        let mut scx = crate::check::StagingCx::default();
        scx.entry_modules = vec![harness.entry_module];
        crate::check::check_program_multi_diag(&prelude.modules, &harness.modules, &HashMap::new(), &scx).unwrap();
    }

    #[test]
    fn generated_native_tests_run_in_isolated_processes_with_real_failure_semantics() {
        use crate::mutation_runtime::{run_mutation_tests, MutationTestCase as ExecutionCase, MutationTestRun};
        use std::time::Duration;
        let prelude = crate::driver::parse_prelude(&[]).unwrap();
        let mut modules = crate::driver::parse_source(
            include_str!("../prelude/Effect/Test.cinch"),
            "<test-library>", &prelude.base, &HashMap::new(),
        ).unwrap().modules;
        modules.extend(crate::driver::parse_source(r#"
module Main where
  import Data.Bytes
  import Effect.Test
  main :: Int
  main = 9
  #[test]
  positive :: Unit -> Bool
  positive _ = True
  #[test]
  #[should_fail("needle")]
  expected-negative :: Unit -> Check
  expected-negative _ = Fail "label" "needle"
  #[test]
  #[should_fail("absent")]
  wrong-negative :: Unit -> Check
  wrong-negative _ = Fail "label" "needle"
  #[test]
  actual-failure :: Unit -> Bool
  actual-failure _ = False
  #[test(timeout = 25)]
  hangs :: Unit ->{Diverge} Int
  hangs _ = hangs ()
  #[test(ignore)]
  #[should_fail("needle")]
  oversized-negative :: forall r. using (io :: Io r) => Unit ->{IO r} Check
  oversized-negative _ = case ioWrite (bytes-new 4194305) of
    _ -> Fail "label" "needle"
"#, "<native-harness-tests>", &prelude.base, &HashMap::new()).unwrap().modules);
        let profile = crate::core::TargetProfile::native();
        let mut staging = crate::check::StagingCx::default();
        staging.entry_modules = vec!["Main".into()];
        let (mut checked, _, _, _, _) = crate::check::check_program_multi_full_prepared(
            &prelude.modules, &modules, &HashMap::new(), &staging, &[], &profile, None, &mut Vec::new(),
        ).unwrap();
        let harness = prepare(&modules, |module, function| checked.mutation_test_scheme(module, function)).unwrap();
        staging.entry_modules = vec![harness.entry_module.clone()];
        let (program, _, _, _) = crate::check::check_program_multi_full(
            &prelude.modules, &harness.modules, &HashMap::new(), &staging, &[], &profile,
        ).unwrap();
        let (mut program, _) = crate::specialize::optimize(&program, &profile).unwrap();
        crate::ad::lower_program(&mut program).unwrap();
        let program = crate::rc::insert_closed(program, &profile).unwrap();
        let temporary = tempfile::tempdir().unwrap();
        let ir = temporary.path().join("tests.ll");
        let executable = temporary.path().join("tests");
        std::fs::write(&ir, crate::codegen::emit_for(&profile, &program).unwrap()).unwrap();
        let runtime = crate::driver::ensure_runtime().unwrap();
        let clang = std::env::var("CINCH_CLANG").unwrap_or_else(|_| "clang".to_string());
        let link = std::process::Command::new(clang)
            .args(["-O0", "-Wno-override-module"]).arg(&ir).arg(runtime)
            .arg("-o").arg(&executable).args(["-lpthread", "-lm"]).output().unwrap();
        assert!(link.status.success(), "{}", String::from_utf8_lossy(&link.stderr));
        let execution_case = |case: &super::MutationTestCase| ExecutionCase {
            mutant_id: 0, test_index: case.index, should_fail: case.should_fail,
            fail_expected: case.fail_expected.clone(),
            timeout: Duration::from_millis(case.timeout_ms.unwrap_or(2000)),
        };
        let runnable: Vec<_> = harness.cases.iter().filter(|case| !case.ignored).map(execution_case).collect();
        let outcomes = run_mutation_tests(&executable, &runnable, 2).unwrap();
        assert_eq!(outcomes.len(), 5);
        assert!(matches!(outcomes[0], MutationTestRun::Passed), "{outcomes:?}");
        assert!(matches!(outcomes[1], MutationTestRun::Passed), "{outcomes:?}");
        assert!(matches!(outcomes[2], MutationTestRun::Failed(_)), "{outcomes:?}");
        assert!(matches!(outcomes[3], MutationTestRun::Failed(_)), "{outcomes:?}");
        assert!(matches!(outcomes[4], MutationTestRun::TimedOut), "{outcomes:?}");
        let overflow = harness.cases.iter().find(|case| case.name.ends_with("oversized-negative")).unwrap();
        let error = run_mutation_tests(&executable, &[execution_case(overflow)], 1).unwrap_err();
        assert!(error.contains("capture limit"), "{error}");
        assert!(run_mutation_tests(&temporary.path().join("absent"), &runnable[..1], 1).is_err());
    }

    #[test]
    fn unsupported_results_are_errors_even_for_ignored_tests() {
        let source = parsed("module Main where\n  #[test]\n  #[ignore]\n  unsupported :: Unit -> Nat\n  unsupported () = 0\n");
        let error = prepare(&source, |_, _| Ok(Scheme::mono(Ty::fun(Ty::Unit, Ty::Nat)))).err().unwrap();
        assert!(error.message.contains("must return"));
    }
}
