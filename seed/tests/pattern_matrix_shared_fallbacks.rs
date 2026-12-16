//! Shared pattern-matrix suffixes are lexical control flow, not copied trees.
mod common;

use cinch::core::{Core, JoinId};
use common::source_frontend::{check_sources, run_source};
use std::collections::{BTreeMap, HashSet};

#[derive(Default, Debug)]
struct Shape {
    // Include join parameter entries as well as every expression node: moving
    // duplication into parameter lists or jump arguments must not hide its cost.
    size: usize,
    decisions: usize,
    closures: usize,
    joins: HashSet<JoinId>,
    jumps: BTreeMap<JoinId, usize>,
    results: BTreeMap<String, usize>,
}

impl Shape {
    fn of(body: &Core) -> Self {
        let mut shape = Self::default();
        shape.visit(body, true, &mut Vec::new());
        shape
    }

    fn visit(&mut self, node: &Core, tail: bool, scope: &mut Vec<(JoinId, usize)>) {
        self.size += 1;
        match node {
            Core::ConstBig { nat: false, digits } => {
                *self.results.entry(digits.clone()).or_default() += 1;
            }
            Core::Join { id, params, body, rest } => {
                assert!(self.joins.insert(*id), "join identity reused: {id:?}");
                self.size += params.len();
                // The target is visible in rest, not in its own body. Outer
                // joins remain available to a nested join's tail body.
                self.visit(body, true, scope);
                scope.push((*id, params.len()));
                self.visit(rest, tail, scope);
                scope.pop();
            }
            Core::Jump { id, args } => {
                assert!(tail, "non-tail jump to {id:?}");
                let (_, arity) = scope.iter().rev().find(|(target, _)| target == id)
                    .unwrap_or_else(|| panic!("jump escapes its lexical join: {id:?}"));
                assert_eq!(args.len(), *arity, "jump argument arity for {id:?}");
                *self.jumps.entry(*id).or_default() += 1;
                for arg in args {
                    self.visit(arg, false, scope);
                }
            }
            Core::Let(_, _, value, rest) => {
                self.visit(value, false, scope);
                self.visit(rest, tail, scope);
            }
            Core::If(test, yes, no) => {
                self.decisions += 1;
                self.visit(test, false, scope);
                self.visit(&yes.body, tail, scope);
                self.visit(&no.body, tail, scope);
            }
            Core::Case { scrut, alts } => {
                self.decisions += 1;
                self.visit(scrut, false, scope);
                for alt in alts {
                    self.visit(&alt.body, tail, scope);
                }
            }
            Core::App(head, args) => {
                self.visit(head, false, scope);
                for arg in args {
                    self.visit(arg, false, scope);
                }
            }
            Core::InstDict(_, args, _) | Core::Reuse { args, .. } => {
                for arg in args {
                    self.visit(arg, false, scope);
                }
            }
            Core::Lam { env, .. } => {
                self.closures += 1;
                for value in env {
                    self.visit(value, false, scope);
                }
            }
            Core::DictProj(value, ..) | Core::Proj(value, _)
            | Core::Demand(value, _) | Core::LazyInit(_, value)
            | Core::BoxInit(_, value, _) | Core::BoxGet(value, _)
            | Core::BoxClear(value, _) | Core::RefSet(_, value, _)
            | Core::ClosureIs { closure: value, .. } | Core::ClosureEnv { closure: value, .. } => {
                self.visit(value, false, scope);
            }
            Core::Dup(_, _, body) | Core::Drop(_, _, body) => self.visit(body, tail, scope),
            Core::Release(rel) => self.visit(&rel.body, tail, scope),
            Core::Quote { holes, body, .. } => {
                for hole in holes {
                    self.visit(hole, false, scope);
                }
                if let Some(body) = body {
                    self.visit(body, true, &mut Vec::new());
                }
            }
            Core::DeclsQuote { holes, .. } => {
                for hole in holes {
                    self.visit(hole, false, scope);
                }
            }
            Core::Int(_) | Core::Wide(_) | Core::ConstBig { nat: true, .. }
            | Core::ConstBytes(_) | Core::ConstString { .. } | Core::ConstSym(_)
            | Core::Bool(_) | Core::Unit | Core::Var(_) | Core::SpliceVal(_)
            | Core::Global(..) | Core::Ctor(..) | Core::Prim(_) | Core::Foreign(_)
            | Core::LazyAlloc | Core::BoxAlloc | Core::Fault | Core::EvAllocEntry
            | Core::Bubble | Core::Zero(_) | Core::SyntaxLit(..) | Core::StrLit(_) => {}
        }
    }

    fn assert_shared(&self) {
        assert!(!self.joins.is_empty(), "no actual Core join: {self:?}");
        assert!(self.jumps.values().any(|uses| *uses >= 2),
            "no join has multiple real incoming jumps: {self:?}");
        assert!(self.joins.iter().all(|id| self.jumps.contains_key(id)),
            "unreachable join body: {self:?}");
        assert_eq!(self.closures, 0, "fallthrough must not allocate a closure");
    }
}

fn choose_shape(source: &str) -> Shape {
    let program = cinch::driver::check_sources(source, "<shared-fallback-core>")
        .expect("the real source checker lowers the covered matrix to Core");
    let choose = program.fns.iter().find(|unit| unit.id.0 == "main.choose")
        .expect("the actual checked main.choose unit exists");
    Shape::of(&choose.body)
}

fn boolean_matrix(arity: usize) -> String {
    let names: Vec<_> = (0..arity).map(|i| format!("x{i}")).collect();
    let mut source = format!(
        "choose: {}Int\nchoose gate {} = case ({}) of\n",
        "Bool -> ".repeat(arity + 1), names.join(" "), names.join(", "),
    );
    for row in 0..arity {
        let patterns: Vec<_> = (0..arity)
            .map(|column| if column == row { "True" } else { "_" }).collect();
        source.push_str(&format!("    ({}) | gate -> {row}\n", patterns.join(", ")));
    }
    source.push_str(&common::cinch_corpus::fill(&common::cinch_corpus::source("pattern_matrix_shared_fallbacks", "boolean_matrix"), &[("_n_arity", &(arity).to_string())]));
    source
}

#[test]
fn every_guarded_row_result_occurs_once_in_linear_scoped_core() {
    let mut previous_size = None;
    for arity in 2..=5 {
        let shape = choose_shape(&boolean_matrix(arity));
        shape.assert_shared();
        assert_eq!(shape.results.len(), arity + 1, "arity {arity}: {shape:?}");
        for result in 0..=arity {
            assert_eq!(shape.results.get(&result.to_string()), Some(&1),
                "arity {arity}: row {result}'s mathematical Int result was copied: {shape:?}");
        }
        // Both guards and constructor decisions count, including those in
        // join bodies. Check all four sizes, not just an endpoint ratio.
        assert!((arity..=3 * arity + 1).contains(&shape.decisions),
            "arity {arity}: non-linear or vacuous decision tree: {shape:?}");
        assert!(shape.size <= 64 * arity, "arity {arity}: oversized Core: {shape:?}");
        if let Some(previous) = previous_size {
            assert!(shape.size <= previous + 64,
                "arity {arity}: Core growth exceeds a linear per-column allowance: {shape:?}");
        }
        previous_size = Some(shape.size);
    }
}

fn owned_capture_program() -> String {
    let mut source = String::from(common::cinch_corpus::source("pattern_matrix_shared_fallbacks", "owned_capture_program"));
    let triples: Vec<_> = (0..8).map(|bits| {
        (0..3).map(|bit| if bits & (1 << bit) != 0 { "True" } else { "False" })
            .collect::<Vec<_>>().join(" ")
    }).collect();
    source.push_str("    ");
    source.push_str(&triples.iter().map(|gates| format!("agrees payload {gates} a b c"))
        .collect::<Vec<_>>().join(" && "));
    source.push_str(common::cinch_corpus::source("pattern_matrix_shared_fallbacks", "owned_capture_program_2"));
    source.push_str(&triples.iter().map(|flags| format!("check-flags {flags}"))
        .collect::<Vec<_>>().join(" && "));
    source.push_str(" then 0 else 1\n");
    source
}

#[test]
fn shared_fallback_preserves_all_guard_and_column_truth_combinations_with_owned_capture() {
    let source = owned_capture_program();
    choose_shape(&source).assert_shared();
    assert_eq!(run_source(&source).expect("run all 64 guard/column combinations with owned String capture"), 0);
}

#[test]
fn numeric_guard_refutation_remains_available_to_later_fallback() {
    let source = common::cinch_corpus::source("pattern_matrix_shared_fallbacks", "numeric_guard_refutation_remains_available_to_later_fallback");
    // Evidence-bearing guards may conservatively retain the old path. This
    // tests their consumer, not whether an ineligible path acquired a join.
    assert_eq!(run_source(source).expect("numeric false facts reach the actual fallback obligation"), 0);
}

#[test]
fn shared_suffix_cannot_export_an_earlier_rows_pattern_alias() {
    let source = common::cinch_corpus::source("pattern_matrix_shared_fallbacks", "shared_suffix_cannot_export_an_earlier_rows_pattern_alias");
    let error = check_sources(source, "<shared-fallback-alias>")
        .expect_err("a shared later suffix has no earlier row's alias in scope");
    assert!(error.contains("unknown name rowOnlyPatternAlias"),
        "must reject the escaped alias during name checking: {error}");
}

#[test]
fn shared_suffix_does_not_launder_linear_capture_use_counts() {
    let valid = common::cinch_corpus::source("pattern_matrix_shared_fallbacks", "shared_suffix_does_not_launder_linear_capture_use_counts");
    check_sources(valid, "<shared-fallback-linear>")
        .expect("exclusive incoming edges may each transfer the owned value once");
    let invalid = common::cinch_corpus::source("pattern_matrix_shared_fallbacks", "shared_suffix_does_not_launder_linear_capture_use_counts_2");
    let error = check_sources(invalid, "<shared-fallback-linear-duplicate>")
        .expect_err("the shared suffix still consumes its captured linear value twice");
    assert!(error.contains("multiplicity %1") && error.contains("1 to 2 time"),
        "must reject the actual linear-use boundary: {error}");
}

#[test]
fn effectful_suffix_preserves_old_scrutinee_but_invalidates_mutable_evidence() {
    let snapshot = common::cinch_corpus::source("pattern_matrix_shared_fallbacks", "effectful_suffix_preserves_old_scrutinee_but_invalidates_mutable_evidence");
    assert_eq!(run_source(snapshot).expect("the shared suffix matches the strict pre-guard snapshot"), 0);
    let stale = common::cinch_corpus::source("pattern_matrix_shared_fallbacks", "effectful_suffix_preserves_old_scrutinee_but_invalidates_mutable_evidence_2");
    let error = check_sources(stale, "<shared-fallback-stale>")
        .expect_err("sharing cannot resurrect evidence invalidated by a guard write");
    assert!(error.contains("stale evidence") && error.contains("invalidated by the write"),
        "must reject mutable evidence, not syntax or scope: {error}");
}

#[test]
fn suffix_column_elimination_still_rejects_duplicate_source_binders() {
    let source = common::cinch_corpus::source("pattern_matrix_shared_fallbacks", "suffix_column_elimination_still_rejects_duplicate_source_binders");
    let error = check_sources(source, "<shared-suffix-duplicate-binder>")
        .expect_err("factoring the first column must not hide a duplicate binder");
    assert!(error.contains("alias") && error.contains("bound twice"), "{error}");
}

fn constructor_pair_matrix(constructors: usize) -> String {
    let variants: Vec<_> = (0..constructors)
        .map(|index| format!("  | Variant{index}: Bool -> Bool -> Shape")).collect();
    let mut source = common::cinch_corpus::fill(&common::cinch_corpus::source("pattern_matrix_shared_fallbacks", "constructor_pair_matrix"), &[("_p0", &(variants.join("\n")).to_string())]);
    for row in 0..constructors {
        source.push_str(&format!("  (Variant{row} _ _, Variant{row} _ _) -> {row}\n"));
    }
    source.push_str(&format!("  _ -> {constructors}\n"));
    let checks: Vec<_> = (0..constructors).flat_map(|left| {
        (0..constructors).map(move |right| format!(
            "choose (Variant{left} True False) (Variant{right} False True) == {}",
            if left == right { left } else { constructors },
        ))
    }).collect();
    source.push_str(&common::cinch_corpus::fill(&common::cinch_corpus::source("pattern_matrix_shared_fallbacks", "constructor_pair_matrix_2"), &[("_p0", &(checks.join(" && ")).to_string())]));
    source
}

#[test]
fn unguarded_constructor_pairs_share_the_real_irrefutable_suffix() {
    for constructors in 2..=5 {
        let shape = choose_shape(&constructor_pair_matrix(constructors));
        shape.assert_shared();
        assert_eq!(shape.results.get(&constructors.to_string()), Some(&1),
            "constructor matrix {constructors}: the actual default body was copied: {shape:?}");
        assert!(shape.size <= 64 * constructors * constructors,
            "constructor matrix {constructors}: excessive decision-tree growth: {shape:?}");
    }
    assert_eq!(run_source(&constructor_pair_matrix(3))
        .expect("all constructor pairs retain source-order matching"), 0);
}

#[test]
fn unguarded_prefix_cannot_hide_a_later_explicit_invalid_pattern() {
    let source = common::cinch_corpus::source("pattern_matrix_shared_fallbacks", "unguarded_prefix_cannot_hide_a_later_explicit_invalid_pattern");
    let error = check_sources(source, "<unguarded-suffix-pattern-validation>")
        .expect_err("sharing a suffix must preserve actual constructor validation");
    assert!(error.contains("UnknownMatrixConstructor"), "{error}");
}

#[test]
fn actual_package_body_scope_keeps_owned_fallback_captures_alive() {
    let source = format!("{}\n{}", include_str!("../../compiler/cinch/body-scope.cinch"), common::cinch_corpus::source("pattern_matrix_shared_fallbacks", "actual_package_body_scope_keeps_owned_fallback_captures_alive"));
    assert_eq!(run_source(&source).expect("actual package lexical scope reader with owned captures"), 0);
}
