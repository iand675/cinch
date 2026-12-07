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
            | Core::BoxClear(value, _) | Core::RefSet(_, value, _) => {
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
    let choose = program.fns.iter().find(|unit| unit.id.0 == "Main.choose")
        .expect("the actual checked Main.choose unit exists");
    Shape::of(&choose.body)
}

fn boolean_matrix(arity: usize) -> String {
    let names: Vec<_> = (0..arity).map(|i| format!("x{i}")).collect();
    let mut source = format!(
        "module Main where\n  choose :: {}Int\n  choose gate {} = case ({}) of\n",
        "Bool -> ".repeat(arity + 1), names.join(" "), names.join(", "),
    );
    for row in 0..arity {
        let patterns: Vec<_> = (0..arity)
            .map(|column| if column == row { "True" } else { "_" }).collect();
        source.push_str(&format!("    ({}) | gate -> {row}\n", patterns.join(", ")));
    }
    source.push_str(&format!("    _ -> {arity}\n  main :: Int\n  main = 0\n"));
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
    let mut source = String::from(r#"
module Main where
  import Data.String
  choose :: String -> Bool -> Bool -> Bool -> Bool -> Bool -> Bool -> String
  choose payload ga gb gc a b c = case (a, b, c) of
    (True, _, _) | ga -> string-concat payload ":0"
    (_, True, _) | gb -> string-concat payload ":1"
    (_, _, True) | gc -> string-concat payload ":2"
    _ -> string-concat payload ":3"
  agrees :: String -> Bool -> Bool -> Bool -> Bool -> Bool -> Bool -> Bool
  agrees payload ga gb gc a b c =
    let expected = if a && ga then string-concat payload ":0" else if b && gb then string-concat payload ":1" else if c && gc then string-concat payload ":2" else string-concat payload ":3" in
    choose payload ga gb gc a b c == expected
  check-flags :: Bool -> Bool -> Bool -> Bool
  check-flags a b c =
    let payload = string-concat "owned" "-capture" in
"#);
    let triples: Vec<_> = (0..8).map(|bits| {
        (0..3).map(|bit| if bits & (1 << bit) != 0 { "True" } else { "False" })
            .collect::<Vec<_>>().join(" ")
    }).collect();
    source.push_str("    ");
    source.push_str(&triples.iter().map(|gates| format!("agrees payload {gates} a b c"))
        .collect::<Vec<_>>().join(" && "));
    source.push_str("\n  main :: Int\n  main = if ");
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
    let source = r#"
module Main where
  small :: using (x < 5) => (x :: Nat) -> Nat
  small x = x
  choose :: Bool -> Bool -> Bool -> Nat -> Nat
  choose gate a b x = case (a, b) of
    (True, _) | gate -> 10
    (_, True) | gate -> 11
    _ | x >= 5 -> 12
    _ -> small x
  main :: Int
  main = if choose False True True 3 == 3 && choose False True False 7 == 12 && choose False False True 4 == 4 && choose False False False 8 == 12 && choose True True True 9 == 10 && choose True False True 9 == 11 && choose True False False 2 == 2 then 0 else 1
"#;
    // Evidence-bearing guards may conservatively retain the old path. This
    // tests their consumer, not whether an ineligible path acquired a join.
    assert_eq!(run_source(source).expect("numeric false facts reach the actual fallback obligation"), 0);
}

#[test]
fn shared_suffix_cannot_export_an_earlier_rows_pattern_alias() {
    let source = r#"
module Main where
  choose :: Bool -> Bool -> Bool -> Bool -> Int
  choose gate a b c = case (a, b, c) of
    (True, rowOnlyPatternAlias, _) | gate -> if rowOnlyPatternAlias then 0 else 1
    (_, True, _) | gate -> 2
    (_, _, True) -> if rowOnlyPatternAlias then 3 else 4
    _ -> 5
"#;
    let error = check_sources(source, "<shared-fallback-alias>")
        .expect_err("a shared later suffix has no earlier row's alias in scope");
    assert!(error.contains("unknown name rowOnlyPatternAlias"),
        "must reject the escaped alias during name checking: {error}");
}

#[test]
fn shared_suffix_does_not_launder_linear_capture_use_counts() {
    let valid = r#"
module Main where
  choose :: Bool -> Bool -> Bool -> Bool -> Nat %1 -> Nat
  choose gate a b c value = case (a, b, c) of
    (True, _, _) | gate -> value
    (_, True, _) | gate -> value
    (_, _, True) -> value
    _ -> value
"#;
    check_sources(valid, "<shared-fallback-linear>")
        .expect("exclusive incoming edges may each transfer the owned value once");
    let invalid = r#"
module Main where
  choose :: Bool -> Bool -> Bool -> Bool -> Nat %1 -> Nat
  choose gate a b c value = case (a, b, c) of
    (True, _, _) | gate -> value
    (_, True, _) | gate -> value
    (_, _, True) -> value + value
    _ -> value
"#;
    let error = check_sources(invalid, "<shared-fallback-linear-duplicate>")
        .expect_err("the shared suffix still consumes its captured linear value twice");
    assert!(error.contains("multiplicity %1") && error.contains("1 to 2 time"),
        "must reject the actual linear-use boundary: {error}");
}

#[test]
fn effectful_suffix_preserves_old_scrutinee_but_invalidates_mutable_evidence() {
    let snapshot = r#"
module Main where
  write-false :: forall r. Mut r Nat -> Bool
  write-false cell = let written = refSet cell 9 in False
  choose :: forall r. Mut r Nat -> Bool -> Bool -> Bool -> Bool -> Int
  choose cell gate a b c = case (a, b, c, copyOut cell) of
    (True, _, _, _) | gate -> 0
    (_, True, _, _) | gate -> 1
    (_, _, True, _) | write-false cell -> 2
    (_, _, _, 0) -> 3
    _ -> 4
  exercise :: forall r. Mut r Nat -> Int
  exercise cell = let result = choose cell False True True True in if result == 3 && copyOut cell == 9 then 0 else 1
  main :: Int
  main = exercise (mutBorrow 0)
"#;
    assert_eq!(run_source(snapshot).expect("the shared suffix matches the strict pre-guard snapshot"), 0);
    let stale = r#"
module Main where
  small :: using (x < 5) => (x :: Nat) -> Nat
  small x = x
  write-false :: forall r. Mut r Nat -> Bool
  write-false cell = let written = refSet cell 9 in False
  choose :: forall r. Mut r Nat -> Bool -> Bool -> Bool -> Bool -> Nat
  choose cell gate a b c =
    if copyOut cell < 5 then
      (case (a, b, c) of
        (True, _, _) | gate -> 0
        (_, True, _) | gate -> 1
        (_, _, True) | write-false cell -> 2
        _ -> small (copyOut cell))
    else 0
"#;
    let error = check_sources(stale, "<shared-fallback-stale>")
        .expect_err("sharing cannot resurrect evidence invalidated by a guard write");
    assert!(error.contains("stale evidence") && error.contains("invalidated by the write"),
        "must reject mutable evidence, not syntax or scope: {error}");
}

#[test]
fn suffix_column_elimination_still_rejects_duplicate_source_binders() {
    let source = "module Main where\n  choose :: Bool -> Bool -> Bool -> Int\n  choose gate a b = case (a, b) of\n    (True, _) | gate -> 1\n    (alias, alias) -> 2\n";
    let error = check_sources(source, "<shared-suffix-duplicate-binder>")
        .expect_err("factoring the first column must not hide a duplicate binder");
    assert!(error.contains("alias") && error.contains("bound twice"), "{error}");
}

fn constructor_pair_matrix(constructors: usize) -> String {
    let variants: Vec<_> = (0..constructors)
        .map(|index| format!("    Variant{index} :: Bool -> Bool -> Shape")).collect();
    let mut source = format!(
        "module Main where\n  data Shape where\n{}\n  choose :: Shape -> Shape -> Int\n  choose left right = case (left, right) of\n",
        variants.join("\n"),
    );
    for row in 0..constructors {
        source.push_str(&format!("    (Variant{row} _ _, Variant{row} _ _) -> {row}\n"));
    }
    source.push_str(&format!("    _ -> {constructors}\n"));
    let checks: Vec<_> = (0..constructors).flat_map(|left| {
        (0..constructors).map(move |right| format!(
            "choose (Variant{left} True False) (Variant{right} False True) == {}",
            if left == right { left } else { constructors },
        ))
    }).collect();
    source.push_str(&format!("  main :: Int\n  main = if {} then 0 else 1\n", checks.join(" && ")));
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
    let source = "module Main where\n  choose :: Bool -> Bool -> Int\n  choose left right = case (left, right) of\n    (True, _) -> 0\n    (_, UnknownMatrixConstructor) -> 1\n    _ -> 2\n";
    let error = check_sources(source, "<unguarded-suffix-pattern-validation>")
        .expect_err("sharing a suffix must preserve actual constructor validation");
    assert!(error.contains("UnknownMatrixConstructor"), "{error}");
}

#[test]
fn actual_package_body_scope_keeps_owned_fallback_captures_alive() {
    let source = format!("{}\n{}", include_str!("../../compiler/Cinch.BodyScope.cinch"), r#"
module Main where
  import Cinch.BodyScope (body-scope-from-list, body-slot)
  main :: Int
  main =
    let first = string-concat "first" "-owned" in
    let scope = body-scope-from-list [first, "second", "third", "fourth"] in
    case (body-slot 0 scope, body-slot 1 scope, body-slot 2 scope, body-slot 3 scope, body-slot 4 scope) of
      (Some a, Some b, Some c, Some d, None) ->
        if a == first && b == "second" && c == "third" && d == "fourth" then 0 else 1
      other -> 2
"#);
    assert_eq!(run_source(&source).expect("actual package lexical scope reader with owned captures"), 0);
}
