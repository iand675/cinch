//! The Core simplifier's rules (design/compilation-speed.md section 10):
//! case-merge, known-constructor reduction, direct static dictionary
//! calls, the tick budget, and the refusal conditions each rule states.
//!
//! The programs here are built as Core directly, so a rule's precondition
//! is exact rather than whatever the frontend happens to produce.

use cinch::core::{
    CAlt, CBranch, CPat, Class, Core, FnDef, FnHints, FnMeta, GlobalId, InstanceDef, LocalId, Program,
    SimplifyReport, TargetProfile, UnitRepr,
};
use cinch::simplify::{simplify, InlineModel, SimplifyOptions};

fn gid(name: &str) -> GlobalId {
    GlobalId(name.into())
}

fn unit(name: &str, params: Vec<Class>, body: Core) -> FnDef {
    FnDef {
        id: gid(name),
        params: (0..params.len()).map(|i| format!("p{i}")).collect(),
        body,
        prim: None,
        ctor: None,
        hints: FnHints::default(),
        meta: FnMeta::default(),
        repr: UnitRepr { params, ..UnitRepr::default() },
    }
}

fn ctor_unit(name: &str, tag: usize, fields: usize) -> FnDef {
    let mut f = unit(name, vec![Class::Obj; fields], Core::Unit);
    f.ctor = Some((tag, fields));
    f
}

fn program(fns: Vec<FnDef>) -> Program {
    Program::from_functions(fns)
}

fn con(pattern_tag: usize, fields: &[usize]) -> CPat {
    CPat::Con { tag: pattern_tag, fields: fields.iter().map(|i| LocalId(*i)).collect(), classes: vec![].into() }
}

/// `case x of Red -> 1; _ -> case x of Blue -> 2; Green -> 3` becomes one
/// decision with the three constructors, and the default alternative goes.
#[test]
fn case_merge_folds_the_shared_default_decision() {
    let outer_alts = vec![
        CAlt::new(con(0, &[]), Core::Int(1)),
        CAlt::new(con(1, &[]), Core::Case { scrut: Box::new(Core::Var(LocalId(0))), alts: vec![
            CAlt::new(con(1, &[]), Core::Int(2)),
            CAlt::new(con(2, &[]), Core::Int(3)),
        ] }),
    ];
    let body = Core::Case { scrut: Box::new(Core::Var(LocalId(0))), alts: outer_alts };
    let mut p = program(vec![
        ctor_unit("Red", 0, 0),
        ctor_unit("Blue", 1, 0),
        ctor_unit("Green", 2, 0),
        unit("Main.f", vec![Class::Obj], body),
    ]);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &SimplifyOptions::default(), &mut report);
    let Core::Case { alts, .. } = &p.fns[3].body else { panic!("the decision stays") };
    let tags: Vec<usize> =
        alts.iter().map(|a| match &a.pat { CPat::Con { tag, .. } => *tag, _ => panic!("constructor") }).collect();
    assert_eq!(tags, [0, 1, 2]);
    let bodies: Vec<String> =
        alts.iter().map(|a| match &*a.body { Core::Int(n) => n.to_string(), _ => "other".into() }).collect();
    assert_eq!(bodies, ["1", "2", "3"]);
    assert_eq!(report.case_merge, 1);
    assert_eq!(report.ticks, 1);
}

/// The inner decision's alternative for a tag the outer decision already
/// names is dead under the default and is dropped, not duplicated.
#[test]
fn case_merge_drops_the_defaults_alternative_for_a_covered_tag() {
    let outer_alts = vec![
        CAlt::new(con(0, &[]), Core::Int(1)),
        CAlt::new(con(1, &[]), Core::Case { scrut: Box::new(Core::Var(LocalId(0))), alts: vec![
            CAlt::new(con(0, &[]), Core::Int(9)),
            CAlt::new(con(2, &[]), Core::Int(3)),
        ] }),
    ];
    let body = Core::Case { scrut: Box::new(Core::Var(LocalId(0))), alts: outer_alts };
    let mut p = program(vec![
        ctor_unit("Red", 0, 0),
        ctor_unit("Blue", 1, 0),
        ctor_unit("Green", 2, 0),
        unit("Main.f", vec![Class::Obj], body),
    ]);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &SimplifyOptions::default(), &mut report);
    let Core::Case { alts, .. } = &p.fns[3].body else { panic!("the decision stays") };
    let tags: Vec<usize> =
        alts.iter().map(|a| match &a.pat { CPat::Con { tag, .. } => *tag, _ => panic!("constructor") }).collect();
    assert_eq!(tags, [0, 2]);
    assert_eq!(report.case_merge, 1);
}

/// The shape the match compiler produces for a source wildcard: one
/// explicit alternative, then a wildcard whose body decides the same local
/// again. The wildcard and the inner alternatives' dead branches go.
#[test]
fn case_merge_folds_a_wildcard_default() {
    let body = Core::Case {
        scrut: Box::new(Core::Var(LocalId(0))),
        alts: vec![
            CAlt::new(con(0, &[]), Core::Int(1)),
            CAlt::new(CPat::Wild, Core::Case {
                scrut: Box::new(Core::Var(LocalId(0))),
                alts: vec![
                    CAlt::new(con(0, &[]), Core::Int(2)),
                    CAlt::new(con(1, &[]), Core::Int(4)),
                    CAlt::new(con(2, &[]), Core::Int(3)),
                ],
            }),
        ],
    };
    let mut p = program(vec![
        ctor_unit("Red", 0, 0),
        ctor_unit("Blue", 1, 0),
        ctor_unit("Green", 2, 0),
        unit("Main.f", vec![Class::Obj], body),
    ]);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &SimplifyOptions::default(), &mut report);
    let Core::Case { alts, .. } = &p.fns[3].body else { panic!("the decision stays") };
    let rows: Vec<(usize, i64)> = alts
        .iter()
        .map(|a| match (&a.pat, &*a.body) {
            (CPat::Con { tag, .. }, Core::Int(n)) => (*tag, *n),
            (pat, body) => panic!("unexpected alternative {pat:?} {body:?}"),
        })
        .collect();
    assert_eq!(rows, [(0, 1), (1, 4), (2, 3)]);
    assert_eq!(report.case_merge, 1);
}

/// A variable default binds the scrutinee under a name its body may use;
/// the merged alternatives name the outer local instead.
#[test]
fn case_merge_substitutes_a_variable_defaults_binder() {
    let body = Core::Case {
        scrut: Box::new(Core::Var(LocalId(0))),
        alts: vec![
            CAlt::new(con(0, &[]), Core::Int(1)),
            CAlt::new(CPat::Var(LocalId(1), Class::Obj), Core::Case {
                scrut: Box::new(Core::Var(LocalId(1))),
                alts: vec![
                    CAlt::new(con(1, &[]), Core::Var(LocalId(1))),
                    CAlt::new(con(2, &[]), Core::Int(3)),
                ],
            }),
        ],
    };
    let mut p = program(vec![
        ctor_unit("Red", 0, 0),
        ctor_unit("Blue", 1, 0),
        ctor_unit("Green", 2, 0),
        unit("Main.f", vec![Class::Obj], body),
    ]);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &SimplifyOptions::default(), &mut report);
    let Core::Case { alts, .. } = &p.fns[3].body else { panic!("the decision stays") };
    assert!(matches!(&*alts[1].body, Core::Var(LocalId(0))));
    assert!(matches!(alts[1].pat, CPat::Con { tag: 1, .. }));
    assert_eq!(report.case_merge, 1);
}

/// An explicit alternative after the wildcard was unreachable, and moving
/// it ahead of the inner decision would make it match: the merge refuses.
#[test]
fn case_merge_refuses_an_explicit_alternative_after_the_default() {
    let body = Core::Case {
        scrut: Box::new(Core::Var(LocalId(0))),
        alts: vec![
            CAlt::new(CPat::Wild, Core::Case {
                scrut: Box::new(Core::Var(LocalId(0))),
                alts: vec![
                    CAlt::new(con(1, &[]), Core::Int(4)),
                    CAlt::new(con(2, &[]), Core::Int(3)),
                ],
            }),
            CAlt::new(con(0, &[]), Core::Int(1)),
        ],
    };
    let mut p = program(vec![
        ctor_unit("Red", 0, 0),
        ctor_unit("Blue", 1, 0),
        ctor_unit("Green", 2, 0),
        unit("Main.f", vec![Class::Obj], body),
    ]);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &SimplifyOptions::default(), &mut report);
    assert_eq!(report.case_merge, 0);
}

/// A weighted decision does not merge: the weight spaces would need
/// rescaling, which the driving pass owns.
#[test]
fn case_merge_refuses_a_weighted_decision() {
    let outer_alts = vec![
        CAlt::weighted(con(0, &[]), Some(1), Core::Int(1)),
        CAlt::weighted(con(1, &[]), Some(1), Core::Case { scrut: Box::new(Core::Var(LocalId(0))), alts: vec![
            CAlt::weighted(con(2, &[]), Some(1), Core::Int(3)),
        ] }),
    ];
    let body = Core::Case { scrut: Box::new(Core::Var(LocalId(0))), alts: outer_alts };
    let mut p = program(vec![
        ctor_unit("Red", 0, 0),
        ctor_unit("Blue", 1, 0),
        ctor_unit("Green", 2, 0),
        unit("Main.f", vec![Class::Obj], body),
    ]);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &SimplifyOptions::default(), &mut report);
    assert_eq!(report.case_merge, 0);
    assert!(matches!(&p.fns[3].body, Core::Case { alts, .. } if alts.len() == 2));
}

/// `let t = Some v; case t of None -> 0; Some x -> x` is `v`.
#[test]
fn known_constructor_reduces_a_let_bound_application() {
    let body = Core::Let(
        LocalId(1),
        Class::Obj,
        Box::new(Core::App(Box::new(Core::Ctor(gid("Some"), vec![])), vec![Core::Var(LocalId(0))])),
        Box::new(Core::Case {
            scrut: Box::new(Core::Var(LocalId(1))),
            alts: vec![
                CAlt::new(con(0, &[]), Core::Int(0)),
                CAlt::new(con(1, &[2]), Core::Var(LocalId(2))),
            ],
        }),
    );
    let mut p = program(vec![
        ctor_unit("None", 0, 0),
        ctor_unit("Some", 1, 1),
        unit("Main.f", vec![Class::Obj], body),
    ]);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &SimplifyOptions::default(), &mut report);
    assert!(matches!(&p.fns[2].body, Core::Var(LocalId(0))), "{:?}", p.fns[2].body);
    assert_eq!(report.known_ctor, 1);
}

/// A constructor whose argument is a call keeps its decision: the argument
/// would move past the branch's effects.
#[test]
fn known_constructor_refuses_a_computed_argument() {
    let call = Core::App(
        Box::new(Core::Global(gid("Main.g"), vec![])),
        vec![Core::Var(LocalId(0))],
    );
    let body = Core::Let(
        LocalId(1),
        Class::Obj,
        Box::new(Core::App(Box::new(Core::Ctor(gid("Some"), vec![])), vec![call])),
        Box::new(Core::Case {
            scrut: Box::new(Core::Var(LocalId(1))),
            alts: vec![CAlt::new(con(1, &[2]), Core::Var(LocalId(2)))],
        }),
    );
    let mut p = program(vec![
        ctor_unit("None", 0, 0),
        ctor_unit("Some", 1, 1),
        unit("Main.g", vec![Class::Raw], Core::Var(LocalId(0))),
        unit("Main.f", vec![Class::Obj], body),
    ]);
    let mut report = SimplifyReport::default();
    // Same: the one-shot binder is the occurrence rule's business, and the
    // known-constructor refusal is this test's.
    simplify(&mut p, &SimplifyOptions { inline: false, inline_small: 0, occurrence: false, ..SimplifyOptions::default() }, &mut report);
    assert_eq!(report.known_ctor, 0);
    assert!(matches!(&p.fns[3].body, Core::Let(..)));
}

/// `dictproj (instdict I) 0` applied at the method's arity is a direct
/// call to the method unit; any other arity keeps the projection.
#[test]
fn direct_dict_call_needs_the_method_arity() {
    let instance = InstanceDef {
        id: gid("Main.Add_Int"),
        method_count: 1,
        subdict_count: 0,
        methods: vec![gid("Main.Add_Int.add")],
        class: "Add".to_string(),
        tparams: 0,
        own: vec![0],
    };
    let add = unit("Main.Add_Int.add", vec![Class::Raw, Class::Raw], Core::Var(LocalId(0)));
    let site = |args: Vec<Core>| {
        Core::App(
            Box::new(Core::DictProj(
                Box::new(Core::InstDict(gid("Main.Add_Int"), vec![].into(), vec![].into())),
                0,
                None,
                Class::Obj,
            )),
            args,
        )
    };
    let body = site(vec![Core::Int(1), Core::Int(2)]);
    let mut p = program(vec![add.clone(), unit("Main.f", vec![], body)]);
    p.instances.push(instance.clone());
    let mut report = SimplifyReport::default();
    simplify(&mut p, &SimplifyOptions { inline: false, inline_small: 0, ..SimplifyOptions::default() }, &mut report);
    assert!(matches!(
        &p.fns[1].body,
        Core::App(head, args) if matches!(&**head, Core::Global(id, _) if id.0 == "Main.Add_Int.add") && args.len() == 2
    ));
    assert_eq!(report.dict_call, 1);

    // The switch keeps the projection.
    let body = site(vec![Core::Int(1), Core::Int(2)]);
    let mut p = program(vec![add.clone(), unit("Main.f", vec![], body)]);
    p.instances.push(instance.clone());
    let mut report = SimplifyReport::default();
    simplify(
        &mut p,
        &SimplifyOptions { direct_dict_calls: false, ..SimplifyOptions::default() },
        &mut report,
    );
    assert_eq!(report.dict_call, 0);
    assert!(matches!(&p.fns[1].body, Core::App(head, _) if matches!(&**head, Core::DictProj(..))));

    // An under-applied projection keeps it too.
    let body = site(vec![Core::Int(1)]);
    let mut p = program(vec![add, unit("Main.f", vec![], body)]);
    p.instances.push(instance);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &SimplifyOptions { inline: false, inline_small: 0, ..SimplifyOptions::default() }, &mut report);
    assert_eq!(report.dict_call, 0);
}

/// Zero passes disable the simplifier and cost no ticks.
#[test]
fn the_iteration_cap_bounds_the_passes() {
    let body = Core::Case {
        scrut: Box::new(Core::Var(LocalId(0))),
        alts: vec![CAlt::new(CPat::Wild, Core::Int(1))],
    };
    let mut p = program(vec![unit("Main.f", vec![Class::Obj], body)]);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &SimplifyOptions::with_iterations(0), &mut report);
    assert_eq!(report.iterations, 0);
    assert_eq!(report.ticks, 0);

    // A program with nothing to rewrite stops after one pass.
    let body = Core::Case {
        scrut: Box::new(Core::Var(LocalId(0))),
        alts: vec![CAlt::new(CPat::Wild, Core::Int(1))],
    };
    let mut p = program(vec![unit("Main.f", vec![Class::Obj], body)]);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &SimplifyOptions::default(), &mut report);
    assert_eq!(report.iterations, 1);
    assert_eq!(report.ticks, 0);
}

/// A binder's only use may be an application's head (`let f = prim in
/// f x`); the dead-let rule must see that reader and keep the binding.
/// `child_slots` leaves an application's head out, so the mention test
/// walks it separately, and dropping the let would leave an unbound local
/// for code generation.
#[test]
fn an_application_head_is_a_reader() {
    // The head of an application is a reader of its binder, so the `let` is not
    // dead. The binder holds a constructor application rather than a trivial
    // word or a unit name: those are substituted (that is the local inliner's
    // job) and would prove nothing about the reader analysis.
    let body = Core::Let(
        LocalId(1),
        Class::Obj,
        Box::new(Core::App(Box::new(Core::Ctor(gid("None"), vec![])), vec![])),
        Box::new(Core::App(Box::new(Core::Var(LocalId(1))), vec![Core::Var(LocalId(0))])),
    );
    let mut p = program(vec![ctor_unit("None", 0, 0), unit("Main.f", vec![Class::Raw], body)]);
    let mut report = SimplifyReport::default();
    // The occurrence rules are a different rule and would substitute the
    // one-shot binder; this test pins the reader analysis, so they are off.
    simplify(&mut p, &SimplifyOptions { inline: false, inline_small: 0, occurrence: false, ..SimplifyOptions::default() }, &mut report);
    assert_eq!(report.ticks, 0, "{:?}", p.fns[1].body);
    assert!(matches!(&p.fns[1].body, Core::Let(..)), "{:?}", p.fns[1].body);
}

/// A `let` whose binder no rewrite reads is dropped when its value is a
/// value, and kept when it is a call.
#[test]
fn a_dead_let_over_a_value_is_dropped() {
    let body = Core::Let(LocalId(0), Class::Raw, Box::new(Core::Int(1)), Box::new(Core::Int(2)));
    let mut p = program(vec![unit("Main.f", vec![], body)]);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &SimplifyOptions { inline: false, inline_small: 0, ..SimplifyOptions::default() }, &mut report);
    assert!(matches!(p.fns[0].body, Core::Int(2)));

    let body = Core::Let(
        LocalId(0),
        Class::Raw,
        Box::new(Core::App(Box::new(Core::Global(gid("Main.g"), vec![])), vec![])),
        Box::new(Core::Int(2)),
    );
    let mut p = program(vec![unit("Main.g", vec![], Core::Int(0)), unit("Main.f", vec![], body)]);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &SimplifyOptions { inline: false, inline_small: 0, ..SimplifyOptions::default() }, &mut report);
    assert!(matches!(p.fns[1].body, Core::Let(..)), "a call's effects stay");
}

/// A reduction that exposes a second reduction in the same pass: the
/// outer decision sees the inner one's result because children go first.
#[test]
fn rewrites_compose_within_one_pass() {
    let some = Core::App(Box::new(Core::Ctor(gid("Some"), vec![])), vec![Core::Int(7)]);
    let inner = Core::Case {
        scrut: Box::new(Core::Var(LocalId(1))),
        alts: vec![CAlt::new(con(1, &[2]), Core::Var(LocalId(2)))],
    };
    // `let t = Some 7 in case t of Some x -> x`
    let body = Core::Let(LocalId(1), Class::Obj, Box::new(some), Box::new(inner));
    let mut p = program(vec![ctor_unit("None", 0, 0), ctor_unit("Some", 1, 1), unit("Main.f", vec![], body)]);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &SimplifyOptions::default(), &mut report);
    assert!(matches!(p.fns[2].body, Core::Int(7)));
    assert_eq!(report.known_ctor, 1);
    assert_eq!(report.iterations, 2, "the dead let goes on the second pass");

    // The `If`-shaped prologue of a compiled guard is untouched.
    let body = Core::If(
        Box::new(Core::Bool(true)),
        CBranch::new(Core::Int(1)),
        CBranch::new(Core::Int(2)),
    );
    let mut p = program(vec![unit("Main.h", vec![], body)]);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &SimplifyOptions::default(), &mut report);
    assert_eq!(report.ticks, 0);
}

/// The dead-let rule is what the second pass does after a
/// known-constructor reduction leaves the constructor with no reader.
#[test]
fn dead_let_follows_the_reduction_that_orphaned_it() {
    let body = Core::Let(
        LocalId(3),
        Class::Obj,
        Box::new(Core::App(Box::new(Core::Ctor(gid("Some"), vec![])), vec![Core::Var(LocalId(0))])),
        Box::new(Core::Case {
            scrut: Box::new(Core::Var(LocalId(3))),
            alts: vec![CAlt::new(con(1, &[4]), Core::Var(LocalId(0)))],
        }),
    );
    let mut p = program(vec![ctor_unit("Some", 1, 1), unit("Main.f", vec![Class::Obj], body)]);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &SimplifyOptions::default(), &mut report);
    assert!(matches!(p.fns[1].body, Core::Var(LocalId(0))));
    let _ = TargetProfile::native();
}

fn benefit_options() -> SimplifyOptions {
    SimplifyOptions { inline_model: InlineModel::Benefit, ..SimplifyOptions::default() }
}

fn threshold_options() -> SimplifyOptions {
    SimplifyOptions { inline_model: InlineModel::Threshold, ..SimplifyOptions::default() }
}

// ------------------------------------------------- the unfoldable class
//
// A declaration exposes its body when the body is cheap by construction: a
// primop application, a projection, a literal, a shallow decision over a
// known constructor, or a call to another such declaration. These tests pin
// the class, the recursive rule, and the two site conditions
// (design/inline-unfolding-policy.md).

fn call(name: &str, args: Vec<Core>) -> Core {
    Core::App(Box::new(Core::Global(gid(name), vec![])), args)
}

fn prim(op: cinch::core::PrimOp, args: Vec<Core>) -> Core {
    Core::App(Box::new(Core::Prim(op)), args)
}

/// `Eq_I64.== a b = prim-eq a b`: a dictionary method that is one primop.
/// Both sites take the copy, so no `Global` naming it survives.
#[test]
fn a_primop_method_is_copied_to_every_site() {
    use cinch::core::PrimOp;
    let method = unit(
        "Data.Machine.Eq_I64.==",
        vec![Class::Raw, Class::Raw],
        prim(PrimOp::EqBool, vec![Core::Var(LocalId(0)), Core::Var(LocalId(1))]),
    );
    let body = prim(
        PrimOp::AndBool,
        vec![
            call("Data.Machine.Eq_I64.==", vec![Core::Var(LocalId(0)), Core::Var(LocalId(1))]),
            call("Data.Machine.Eq_I64.==", vec![Core::Var(LocalId(1)), Core::Var(LocalId(0))]),
        ],
    );
    let mut p = program(vec![method, unit("Main.f", vec![Class::Raw, Class::Raw], body)]);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &SimplifyOptions::default(), &mut report);
    assert_eq!(report.inlined, 2, "both sites take the primop body");
    let text = format!("{:?}", p.fns[1].body);
    assert!(!text.contains("Data.Machine.Eq_I64.=="), "a call survived: {text}");
}

/// `A.== a b = B.== a b` and `B.== a b = prim a b`: the copy of `A` carries
/// a call to `B`, and the recursive rule closes the chain in the same
/// sweep.
#[test]
fn a_delegating_method_closes_its_chain() {
    use cinch::core::PrimOp;
    let outer = unit(
        "Data.Machine.Eq_I64.=2=",
        vec![Class::Raw, Class::Raw],
        call("Data.Machine.Eq_I64.==", vec![Core::Var(LocalId(0)), Core::Var(LocalId(1))]),
    );
    let inner = unit(
        "Data.Machine.Eq_I64.==",
        vec![Class::Raw, Class::Raw],
        prim(PrimOp::EqBool, vec![Core::Var(LocalId(0)), Core::Var(LocalId(1))]),
    );
    let body = prim(
        PrimOp::OrBool,
        vec![
            call("Data.Machine.Eq_I64.=2=", vec![Core::Var(LocalId(0)), Core::Var(LocalId(1))]),
            call("Data.Machine.Eq_I64.=2=", vec![Core::Var(LocalId(1)), Core::Var(LocalId(0))]),
        ],
    );
    let mut p = program(vec![outer, inner, unit("Main.f", vec![Class::Raw, Class::Raw], body)]);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &SimplifyOptions::default(), &mut report);
    // Two sites, two links each, plus the sweep over `outer`'s own body.
    assert_eq!(report.inlined, 5, "two sites, two links each");
    let text = format!("{:?}", p.fns[2].body);
    assert!(!text.contains("Eq_I64.=2="), "the outer call survived: {text}");
    assert!(!text.contains("Eq_I64.=="), "the inner call survived: {text}");
}

/// A unit in a recursive group is refused, so nothing unfolds a body that
/// can reach itself.
#[test]
fn a_recursive_method_is_refused() {
    use cinch::core::PrimOp;
    let mut again = unit("Main.again", vec![Class::Raw], Core::Unit);
    again.body = call("Main.again", vec![prim(PrimOp::NotBool, vec![Core::Var(LocalId(0))])]);
    let body = call("Main.again", vec![Core::Bool(true)]);
    let mut p = program(vec![again, unit("Main.f", vec![Class::Raw], body)]);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &SimplifyOptions::default(), &mut report);
    assert_eq!(report.inlined, 0);
}

/// A decision-bearing body over `inline_unfold_small` nodes is copied only
/// where the scrutinee argument is a constructor application, which the
/// known-constructor rule then folds.
#[test]
fn a_decision_is_copied_only_where_it_folds() {
    use cinch::core::PrimOp;
    // case p of Path s -> not s; Path s -> not s; Path s -> not s
    let alternative = |field: usize| {
        CAlt::new(
            con(0, &[field]),
            prim(PrimOp::AndBool, vec![Core::Var(LocalId(field)), Core::Var(LocalId(field))]),
        )
    };
    let method = unit(
        "Data.Path.unpath",
        vec![Class::Obj],
        Core::Case {
            scrut: Box::new(Core::Var(LocalId(0))),
            alts: vec![alternative(1), alternative(2), alternative(3)],
        },
    );
    let known = Core::App(Box::new(Core::Ctor(gid("Path"), vec![])), vec![Core::Var(LocalId(0))]);
    let body = prim(
        PrimOp::AndBool,
        vec![
            call("Data.Path.unpath", vec![known]),
            call("Data.Path.unpath", vec![Core::Var(LocalId(0))]),
            call("Data.Path.unpath", vec![Core::Var(LocalId(0))]),
        ],
    );
    let mut p = program(vec![
        ctor_unit("Path", 0, 1),
        method,
        unit("Main.f", vec![Class::Obj], body),
    ]);
    let mut report = SimplifyReport::default();
    // The threshold model's fold rule, pinned here; the benefit model never
    // copies a decision it cannot fold and would refuse all three sites.
    simplify(&mut p, &threshold_options(), &mut report);
    assert_eq!(report.inlined, 1, "only the known-constructor site takes the decision");
}

// -------------------------------------------------- saturate-partial
//
// `let f = g a b in f c`, with `g`'s arity exactly the combined count,
// becomes `g a b c`. Each test pins one condition the rule states.

/// A three-argument unit whose body reads all three.
fn g3() -> FnDef {
    unit(
        "Main.g",
        vec![Class::Obj, Class::Obj, Class::Obj],
        Core::App(
            Box::new(Core::App(
                Box::new(Core::Global(gid("Main.h"), vec![])),
                vec![Core::Var(LocalId(0)), Core::Var(LocalId(1))],
            )),
            vec![Core::Var(LocalId(2))],
        ),
    )
}

fn options() -> SimplifyOptions {
    // The rule under test is the only one that may fire: no inlining and no
    // dictionary or decision rewrites. The occurrence analysis stays on,
    // because `saturate-partial` reads its count; the two occurrence rules
    // cannot fire on these shapes, since the value of every binder here is a
    // call and a call is not speculatable.
    SimplifyOptions {
        inline: false,
        direct_dict_calls: false,
        case_of_case: false,
        ..SimplifyOptions::default()
    }
}

/// `let f = g x y in f z` becomes `g x y z`: one saturated call, no
/// closure and no application.
#[test]
fn saturate_partial_merges_a_one_shot_partial_application() {
    let body = Core::Let(
        LocalId(3),
        Class::Obj,
        Box::new(Core::App(
            Box::new(Core::Global(gid("Main.g"), vec![])),
            vec![Core::Var(LocalId(0)), Core::Var(LocalId(1))],
        )),
        Box::new(Core::App(Box::new(Core::Var(LocalId(3))), vec![Core::Var(LocalId(2))])),
    );
    let mut p = program(vec![
        unit("Main.h", vec![Class::Obj, Class::Obj], Core::Var(LocalId(0))),
        g3(),
        unit("Main.f", vec![Class::Obj, Class::Obj, Class::Obj], body),
    ]);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &options(), &mut report);
    assert_eq!(report.saturate, 1, "the rule fires once");
    let Core::App(head, args) = &p.fns[2].body else { panic!("{:?}", p.fns[2].body) };
    assert!(matches!(&**head, Core::Global(id, _) if id.0 == "Main.g"), "{head:?}");
    assert_eq!(args.len(), 3, "the call is saturated");
}

/// Saved computations of different classes remain bound, left to right,
/// before an intervening call; the eventual application is still direct.
#[test]
fn saturate_partial_retains_computed_prefixes_in_original_order() {
    let computed = |name: &str| Core::App(Box::new(Core::Global(gid(name), vec![])), vec![Core::Var(LocalId(0))]);
    let body = Core::Let(LocalId(3), Class::Obj,
        Box::new(Core::App(Box::new(Core::Global(gid("Main.g"), vec![])),
            vec![computed("Main.readNat"), computed("Main.readWord")])),
        Box::new(Core::Let(LocalId(4), Class::Raw, Box::new(computed("Main.write")),
            Box::new(Core::App(Box::new(Core::Var(LocalId(3))), vec![Core::Var(LocalId(2))])))));
    let mut p = program(vec![
        unit("Main.g", vec![Class::TObj, Class::Raw, Class::Obj], Core::Var(LocalId(2))),
        unit("Main.f", vec![Class::Obj, Class::Obj, Class::Obj], body),
    ]);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &options(), &mut report);
    assert_eq!(report.saturate, 1, "fusion must still eliminate the partial closure");
    let Core::Let(first, Class::TObj, read_nat, rest) = &p.fns[1].body else { panic!("{:?}", p.fns[1].body) };
    assert!(matches!(&**read_nat, Core::App(head, _) if matches!(&**head, Core::Global(id, _) if id.0 == "Main.readNat")));
    let Core::Let(second, Class::Raw, read_word, rest) = &**rest else { panic!("{rest:?}") };
    assert!(matches!(&**read_word, Core::App(head, _) if matches!(&**head, Core::Global(id, _) if id.0 == "Main.readWord")));
    let Core::Let(_, _, write, call) = &**rest else { panic!("{rest:?}") };
    assert!(matches!(&**write, Core::App(head, _) if matches!(&**head, Core::Global(id, _) if id.0 == "Main.write")));
    let Core::App(head, args) = &**call else { panic!("{call:?}") };
    assert!(matches!(&**head, Core::Global(id, _) if id.0 == "Main.g"));
    assert!(matches!(args.as_slice(), [Core::Var(a), Core::Var(b), Core::Var(LocalId(2))] if a == first && b == second));
}

/// Primitive heads retain their identity while computed saved arguments
/// use the primitive signature's parameter class.
#[test]
fn saturate_partial_preserves_primitive_head_and_saved_class() {
    let body = Core::Let(LocalId(1), Class::Obj,
        Box::new(Core::App(Box::new(Core::Prim(cinch::core::PrimOp::EqBool)),
            vec![Core::App(Box::new(Core::Global(gid("Main.read"), vec![])), vec![Core::Var(LocalId(0))])])),
        Box::new(Core::App(Box::new(Core::Var(LocalId(1))), vec![Core::Bool(true)])));
    let mut p = program(vec![unit("Main.f", vec![Class::Obj], body)]);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &options(), &mut report);
    assert_eq!(report.saturate, 1);
    let Core::Let(saved, Class::Raw, _, call) = &p.fns[0].body else { panic!("{:?}", p.fns[0].body) };
    let Core::App(head, args) = &**call else { panic!("{call:?}") };
    assert!(matches!(&**head, Core::Prim(cinch::core::PrimOp::EqBool)));
    assert!(matches!(args.as_slice(), [Core::Var(value), Core::Bool(true)] if value == saved));
}

/// A polymorphic callee's class vector types saved temporaries and remains
/// attached to the fused direct call.
#[test]
fn saturate_partial_retains_instantiation_and_substitutes_saved_class() {
    let mut callee = unit("Main.g", vec![Class::Param(0), Class::Obj], Core::Var(LocalId(0)));
    callee.repr.tparams = 1;
    let body = Core::Let(LocalId(1), Class::Obj,
        Box::new(Core::App(Box::new(Core::Global(gid("Main.g"), vec![Class::Raw])),
            vec![Core::App(Box::new(Core::Global(gid("Main.read"), vec![])), vec![Core::Var(LocalId(0))])])),
        Box::new(Core::App(Box::new(Core::Var(LocalId(1))), vec![Core::Var(LocalId(0))])));
    let mut p = program(vec![callee, unit("Main.f", vec![Class::Obj], body)]);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &options(), &mut report);
    assert_eq!(report.saturate, 1);
    let Core::Let(_, Class::Raw, _, call) = &p.fns[1].body else { panic!("{:?}", p.fns[1].body) };
    let Core::App(head, _) = &**call else { panic!("{call:?}") };
    assert!(matches!(&**head, Core::Global(id, classes) if id.0 == "Main.g" && classes == &[Class::Raw]));
}

/// A nullary unit reference executes work; it cannot move into a later
/// application merely because its Core form is a global reference.
#[test]
fn saturate_partial_keeps_nullary_saved_argument_before_intervening_call() {
    let body = Core::Let(LocalId(1), Class::Obj,
        Box::new(Core::App(Box::new(Core::Global(gid("Main.g"), vec![])), vec![Core::Global(gid("Main.read"), vec![])])),
        Box::new(Core::Let(LocalId(2), Class::Raw,
            Box::new(Core::App(Box::new(Core::Global(gid("Main.write"), vec![])), vec![Core::Unit])),
            Box::new(Core::App(Box::new(Core::Var(LocalId(1))), vec![Core::Var(LocalId(0))])))));
    let mut p = program(vec![
        unit("Main.g", vec![Class::TObj, Class::Obj], Core::Var(LocalId(1))),
        unit("Main.read", vec![], Core::Unit),
        unit("Main.f", vec![Class::Obj], body),
    ]);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &options(), &mut report);
    assert_eq!(report.saturate, 1);
    let Core::Let(_, Class::TObj, value, rest) = &p.fns[2].body else { panic!("{:?}", p.fns[2].body) };
    assert!(matches!(&**value, Core::Global(id, _) if id.0 == "Main.read"));
    assert!(matches!(&**rest, Core::Let(_, _, _, _)));
}

/// A binder read twice keeps its binding: two applications of one closure
/// are two applications, and merging them would duplicate the value.
#[test]
fn saturate_partial_refuses_a_binder_read_twice() {
    let call = Core::App(
        Box::new(Core::Global(gid("Main.g"), vec![])),
        vec![Core::Var(LocalId(0)), Core::Var(LocalId(1))],
    );
    let body = Core::Let(
        LocalId(3),
        Class::Obj,
        Box::new(call),
        Box::new(Core::App(
            Box::new(Core::App(
                Box::new(Core::Global(gid("Main.h"), vec![])),
                vec![Core::App(Box::new(Core::Var(LocalId(3))), vec![Core::Var(LocalId(2))])],
            )),
            vec![Core::App(Box::new(Core::Var(LocalId(3))), vec![Core::Var(LocalId(2))])],
        )),
    );
    let mut p = program(vec![
        unit("Main.h", vec![Class::Obj, Class::Obj], Core::Var(LocalId(0))),
        g3(),
        unit("Main.f", vec![Class::Obj, Class::Obj, Class::Obj], body),
    ]);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &options(), &mut report);
    assert_eq!(report.saturate, 0);
    assert!(matches!(&p.fns[2].body, Core::Let(..)));
}

/// A read under a decision keeps its binding: substituting moves the call
/// to the read, and a branch that may not be taken would drop it.
#[test]
fn saturate_partial_refuses_a_read_under_a_decision() {
    let body = Core::Let(
        LocalId(3),
        Class::Obj,
        Box::new(Core::App(
            Box::new(Core::Global(gid("Main.g"), vec![])),
            vec![Core::Var(LocalId(0)), Core::Var(LocalId(1))],
        )),
        Box::new(Core::Case {
            scrut: Box::new(Core::Var(LocalId(0))),
            alts: vec![CAlt::new(
                con(0, &[]),
                Core::App(Box::new(Core::Var(LocalId(3))), vec![Core::Var(LocalId(2))]),
            )],
        }),
    );
    let mut p = program(vec![
        ctor_unit("None", 0, 0),
        g3(),
        unit("Main.f", vec![Class::Obj, Class::Obj, Class::Obj], body),
    ]);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &options(), &mut report);
    assert_eq!(report.saturate, 0);
    assert!(matches!(&p.fns[2].body, Core::Let(..)));
}

/// A read that is not an application's head keeps its binding: the value is
/// wanted, not the call, so the closure has to exist.
#[test]
fn saturate_partial_refuses_a_use_that_is_not_the_call_head() {
    let body = Core::Let(
        LocalId(3),
        Class::Obj,
        Box::new(Core::App(
            Box::new(Core::Global(gid("Main.g"), vec![])),
            vec![Core::Var(LocalId(0)), Core::Var(LocalId(1))],
        )),
        Box::new(Core::App(
            Box::new(Core::Global(gid("Main.take"), vec![])),
            vec![Core::Var(LocalId(3))],
        )),
    );
    let mut p = program(vec![
        g3(),
        unit("Main.take", vec![Class::Obj], Core::Unit),
        unit("Main.f", vec![Class::Obj, Class::Obj, Class::Obj], body),
    ]);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &options(), &mut report);
    assert_eq!(report.saturate, 0);
    assert!(matches!(&p.fns[2].body, Core::Let(..)));
}

/// An over-application stops at saturation: `let f = g x in f y z` with
/// arity 2 becomes `(g x y) z`, so the closure and its application go and
/// the excess stays applied to the result.
#[test]
fn saturate_partial_stops_at_saturation_and_keeps_the_excess() {
    let g2 = unit(
        "Main.g",
        vec![Class::Obj, Class::Obj],
        Core::App(
            Box::new(Core::Global(gid("Main.h"), vec![])),
            vec![Core::Var(LocalId(0)), Core::Var(LocalId(1))],
        ),
    );
    let body = Core::Let(
        LocalId(3),
        Class::Obj,
        Box::new(Core::App(
            Box::new(Core::Global(gid("Main.g"), vec![])),
            vec![Core::Var(LocalId(0))],
        )),
        Box::new(Core::App(
            Box::new(Core::Var(LocalId(3))),
            vec![Core::Var(LocalId(1)), Core::Var(LocalId(2))],
        )),
    );
    let mut p = program(vec![
        unit("Main.h", vec![Class::Obj, Class::Obj], Core::Var(LocalId(0))),
        g2,
        unit("Main.f", vec![Class::Obj, Class::Obj, Class::Obj], body),
    ]);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &options(), &mut report);
    assert_eq!(report.saturate, 1);
    let Core::App(outer, excess) = &p.fns[2].body else { panic!("{:?}", p.fns[2].body) };
    assert_eq!(excess.len(), 1, "one argument stays applied to the result");
    let Core::App(inner, args) = &**outer else { panic!("{outer:?}" ) };
    assert!(matches!(&**inner, Core::Global(id, _) if id.0 == "Main.g"), "{inner:?}");
    assert_eq!(args.len(), 2, "the inner call is exactly saturated");
}

/// A merge that would not reach the arity is still a partial application,
/// so it keeps its closure.
#[test]
fn saturate_partial_refuses_a_merge_that_stays_partial() {
    let body = Core::Let(
        LocalId(4),
        Class::Obj,
        Box::new(Core::App(
            Box::new(Core::Global(gid("Main.g"), vec![])),
            vec![Core::Var(LocalId(0))],
        )),
        Box::new(Core::App(Box::new(Core::Var(LocalId(4))), vec![Core::Var(LocalId(1))])),
    );
    let mut p = program(vec![
        g3(),
        unit("Main.f", vec![Class::Obj, Class::Obj, Class::Obj], body),
    ]);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &options(), &mut report);
    assert_eq!(report.saturate, 0);
    assert!(matches!(&p.fns[1].body, Core::Let(..)));
}

/// A dynamic head has no arity to saturate to.
#[test]
fn saturate_partial_refuses_a_value_with_no_known_arity() {
    let body = Core::Let(
        LocalId(3),
        Class::Obj,
        Box::new(Core::App(
            Box::new(Core::Var(LocalId(0))),
            vec![Core::Var(LocalId(1))],
        )),
        Box::new(Core::App(Box::new(Core::Var(LocalId(3))), vec![Core::Var(LocalId(2))])),
    );
    let mut p = program(vec![unit("Main.f", vec![Class::Obj, Class::Obj, Class::Obj], body)]);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &options(), &mut report);
    assert_eq!(report.saturate, 0);
    assert!(matches!(&p.fns[0].body, Core::Let(..)));
}

/// A value already saturated is a direct call; there is nothing to merge.
#[test]
fn saturate_partial_refuses_an_already_saturated_value() {
    let body = Core::Let(
        LocalId(3),
        Class::Obj,
        Box::new(Core::App(
            Box::new(Core::Global(gid("Main.g"), vec![])),
            vec![Core::Var(LocalId(0)), Core::Var(LocalId(1)), Core::Var(LocalId(2))],
        )),
        Box::new(Core::App(Box::new(Core::Var(LocalId(3))), vec![Core::Var(LocalId(0))])),
    );
    let mut p = program(vec![
        g3(),
        unit("Main.f", vec![Class::Obj, Class::Obj, Class::Obj], body),
    ]);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &options(), &mut report);
    assert_eq!(report.saturate, 0);
    assert!(matches!(&p.fns[1].body, Core::Let(..)));
}

// ------------------------------------------ the benefit-and-size model
//
// The second inlining decision (`InlineModel::Benefit`,
// `crate::simplify`): a site test compares the code size a copy adds against
// the work it removes, rather than a body's weighted size against a fixed
// threshold. These tests pin the four properties the model states, each with
// the threshold model's answer beside it where the two differ.

/// The small-function floor: a body at or below `small_function_size` is
/// inlined at every site with no site test, whatever its site count. This is
/// Flambda 2's `Always_inline`, and it is what removes a four-node primop
/// wrapper that the threshold model also admits.
#[test]
fn benefit_inlines_a_small_body_at_every_site() {
    use cinch::core::PrimOp;
    let method = unit(
        "Data.Machine.Eq_I64.==",
        vec![Class::Raw, Class::Raw],
        prim(PrimOp::EqBool, vec![Core::Var(LocalId(0)), Core::Var(LocalId(1))]),
    );
    let body = prim(
        PrimOp::AndBool,
        vec![
            call("Data.Machine.Eq_I64.==", vec![Core::Var(LocalId(0)), Core::Var(LocalId(1))]),
            call("Data.Machine.Eq_I64.==", vec![Core::Var(LocalId(1)), Core::Var(LocalId(0))]),
        ],
    );
    let mut p = program(vec![method, unit("Main.f", vec![Class::Raw, Class::Raw], body)]);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &benefit_options(), &mut report);
    assert_eq!(report.inline_model, "benefit");
    assert_eq!(report.benefit.inlined, 2, "both sites take the primop body");
    let text = format!("{:?}", p.fns[1].body);
    assert!(!text.contains("Data.Machine.Eq_I64.=="), "a call survived: {text}");
}

/// A getter with real alternatives still needs a known constructor at
/// duplicated sites, even when its body meets the small-function floor.
#[test]
fn benefit_field_projector_exception_keeps_multi_alternative_fold_gate() {
    let getter = unit("Main.pick", vec![Class::Obj], Core::Case {
        scrut: Box::new(Core::Var(LocalId(0))),
        alts: vec![
            CAlt::new(con(0, &[1]), Core::Var(LocalId(1))),
            CAlt::new(con(1, &[2]), Core::Var(LocalId(2))),
        ],
    });
    let body = Core::Let(LocalId(2), Class::Obj,
        Box::new(call("Main.pick", vec![Core::Var(LocalId(0))])),
        Box::new(call("Main.pick", vec![Core::Var(LocalId(1))])));
    let mut p = program(vec![ctor_unit("A", 0, 1), ctor_unit("B", 1, 1), getter,
        unit("Main.f", vec![Class::Obj, Class::Obj], body)]);
    let opts = SimplifyOptions { max_iterations: 1, ..benefit_options() };
    let mut report = SimplifyReport::default();
    simplify(&mut p, &opts, &mut report);
    assert_eq!(report.benefit.refused_fold, 2);
    assert_eq!(report.inlined, 0);
}

/// A one-arm case that computes with its field is not the pure field-read
/// exception; it retains the existing unknown-constructor refusal.
#[test]
fn benefit_field_projector_exception_refuses_computed_body() {
    let mut constructor = ctor_unit("Flag", 0, 1);
    constructor.repr.params = vec![Class::Raw];
    let getter = unit("Main.invert", vec![Class::Obj], Core::Case {
        scrut: Box::new(Core::Var(LocalId(0))),
        alts: vec![CAlt::new(
            CPat::Con { tag: 0, fields: vec![LocalId(1)].into(), classes: vec![Class::Raw].into() },
            prim(cinch::core::PrimOp::NotBool, vec![Core::Var(LocalId(1))]),
        )],
    });
    let body = prim(cinch::core::PrimOp::AndBool, vec![
        call("Main.invert", vec![Core::Var(LocalId(0))]),
        call("Main.invert", vec![Core::Var(LocalId(1))]),
    ]);
    let mut p = program(vec![constructor, getter, unit("Main.f", vec![Class::Obj, Class::Obj], body)]);
    let opts = SimplifyOptions { max_iterations: 1, ..benefit_options() };
    let mut report = SimplifyReport::default();
    simplify(&mut p, &opts, &mut report);
    assert_eq!(report.benefit.refused_fold, 2);
    assert_eq!(report.inlined, 0);
}

/// Projector admission bypasses only the fold precondition: a configured
/// size allowance can still refuse the same otherwise eligible getter.
#[test]
fn benefit_field_projector_exception_keeps_size_gate() {
    let getter = unit("Main.pick", vec![Class::Obj], Core::Case {
        scrut: Box::new(Core::Var(LocalId(0))),
        alts: vec![CAlt::new(con(0, &[1]), Core::Var(LocalId(1)))],
    });
    let body = Core::Let(LocalId(2), Class::Obj,
        Box::new(call("Main.pick", vec![Core::Var(LocalId(0))])),
        Box::new(call("Main.pick", vec![Core::Var(LocalId(1))])));
    let mut p = program(vec![ctor_unit("Box", 0, 1), getter,
        unit("Main.f", vec![Class::Obj, Class::Obj], body)]);
    let opts = SimplifyOptions { max_iterations: 1, inline_small_size: 0, inline_size_threshold: 0,
        ..benefit_options() };
    let mut report = SimplifyReport::default();
    simplify(&mut p, &opts, &mut report);
    assert_eq!(report.benefit.refused_fold, 0);
    assert_eq!(report.benefit.refused_size, 2);
    assert_eq!(report.inlined, 0);
}

/// A body whose duplication removes only the call and adds more instructions
/// than the call was worth is refused: the model's size test, which the
/// threshold model also refuses but for a different reason.
#[test]
fn benefit_refuses_a_body_that_removes_only_the_call() {
    use cinch::core::PrimOp;
    // Ten primops in sequence, none of them removable: `size` is ten, the
    // benefit is one call, so a site whose growth exceeds the allowance is
    // refused.
    let mut value = Core::Var(LocalId(0));
    for _ in 0..10 {
        value = prim(PrimOp::NotBool, vec![value]);
    }
    let big = unit("Main.big", vec![Class::Raw], value);
    let body = call("Main.big", vec![Core::Bool(true)]);
    let mut p = program(vec![big, unit("Main.f", vec![Class::Raw], body)]);
    let mut report = SimplifyReport::default();
    let opts = SimplifyOptions {
        inline_large_size: 100,
        inline_small_size: 0,
        inline_size_threshold: 1,
        ..benefit_options()
    };
    simplify(&mut p, &opts, &mut report);
    assert_eq!(report.benefit.inlined, 0, "the size test refuses it");
    assert_eq!(report.benefit.refused_size, 1);
    assert!(matches!(&p.fns[1].body, Core::App(..)), "the call stays");
}

/// The same body is admitted once the allowance covers its growth, which is
/// what makes the threshold a knob rather than a shape rule.
#[test]
fn benefit_admits_the_same_body_at_a_wider_allowance() {
    use cinch::core::PrimOp;
    let mut value = Core::Var(LocalId(0));
    for _ in 0..10 {
        value = prim(PrimOp::NotBool, vec![value]);
    }
    let big = unit("Main.big", vec![Class::Raw], value);
    let body = call("Main.big", vec![Core::Bool(true)]);
    let mut p = program(vec![big, unit("Main.f", vec![Class::Raw], body)]);
    let mut report = SimplifyReport::default();
    let opts = SimplifyOptions {
        inline_large_size: 100,
        inline_small_size: 0,
        inline_size_threshold: 20,
        ..benefit_options()
    };
    simplify(&mut p, &opts, &mut report);
    assert_eq!(report.benefit.inlined, 1);
}

/// A body over `large_function_size` is refused before any site test, and
/// the refusal is counted as `large` rather than `size`.
#[test]
fn benefit_refuses_a_body_over_the_large_cutoff() {
    use cinch::core::PrimOp;
    let mut value = Core::Var(LocalId(0));
    for _ in 0..20 {
        value = prim(PrimOp::NotBool, vec![value]);
    }
    let big = unit("Main.big", vec![Class::Raw], value);
    let body = call("Main.big", vec![Core::Bool(true)]);
    let mut p = program(vec![big, unit("Main.f", vec![Class::Raw], body)]);
    let mut report = SimplifyReport::default();
    let opts = SimplifyOptions { inline_large_size: 5, ..benefit_options() };
    simplify(&mut p, &opts, &mut report);
    assert_eq!(report.benefit.inlined, 0);
    assert_eq!(report.benefit.refused_large, 0, "admission refuses it, so no site is considered");
}

/// A recursive callee is refused at every site and counted as such, which is
/// the refusal that makes the benefit model's admission safe.
#[test]
fn benefit_refuses_a_recursive_callee_at_the_site() {
    use cinch::core::PrimOp;
    let mut again = unit("Main.again", vec![Class::Raw], Core::Unit);
    again.body = call("Main.again", vec![prim(PrimOp::NotBool, vec![Core::Var(LocalId(0))])]);
    let body = call("Main.again", vec![Core::Bool(true)]);
    let mut p = program(vec![again, unit("Main.f", vec![Class::Raw], body)]);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &benefit_options(), &mut report);
    assert_eq!(report.benefit.inlined, 0);
    assert!(report.benefit.refused_recursive + report.benefit.refused_large > 0);
}

/// A call inside a loop body divides the allowance: the same body that a
/// straight-line site admits is refused in a tail worker. Each arm has its
/// own callee, so both have one site and the growth term is the body's own
/// size.
#[test]
fn benefit_discounts_a_site_inside_a_loop_body() {
    use cinch::core::PrimOp;
    let chain = |count: usize| {
        let mut value = Core::Var(LocalId(0));
        for _ in 0..count {
            value = prim(PrimOp::NotBool, vec![value]);
        }
        value
    };
    // Six primops: code size 6, and a copy removes one call (benefit 5), so
    // the growth is 1. An allowance of 2 admits a straight-line site and,
    // divided by 4, leaves a loop site 0.
    let mut p = program(vec![
        unit("Main.big", vec![Class::Raw], chain(6)),
        unit("Main.other", vec![Class::Raw], chain(6)),
        // The tail worker is the shape every source loop lowers to.
        unit("Main.loop#tail", vec![Class::Raw], call("Main.big", vec![Core::Bool(true)])),
        unit("Main.straight", vec![Class::Raw], call("Main.other", vec![Core::Bool(true)])),
    ]);
    let mut report = SimplifyReport::default();
    let opts = SimplifyOptions {
        inline_large_size: 100,
        inline_small_size: 0,
        inline_size_threshold: 2,
        inline_loop_discount: 4,
        ..benefit_options()
    };
    simplify(&mut p, &opts, &mut report);
    // An inlined copy of a primop chain is itself a `Core::App`, so the test
    // is whether the callee is still named, not what shape the body has.
    let loop_inlined = !format!("{:?}", p.fns[2].body).contains("Main.big");
    let straight_inlined = !format!("{:?}", p.fns[3].body).contains("Main.other");
    assert!(straight_inlined, "the straight-line site takes the copy: {:?}", p.fns[3].body);
    assert!(!loop_inlined, "the loop site's allowance is divided: {:?}", p.fns[2].body);
}

/// The threshold model is still reachable and still reports itself, so the
/// two arms of a calibration run are the same pass under two decisions.
#[test]
fn the_threshold_model_is_selectable_and_reports_itself() {
    use cinch::core::PrimOp;
    let method = unit(
        "Data.Machine.Eq_I64.==",
        vec![Class::Raw, Class::Raw],
        prim(PrimOp::EqBool, vec![Core::Var(LocalId(0)), Core::Var(LocalId(1))]),
    );
    let body = call("Data.Machine.Eq_I64.==", vec![Core::Var(LocalId(0)), Core::Var(LocalId(1))]);
    let mut p = program(vec![method, unit("Main.f", vec![Class::Raw, Class::Raw], body)]);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &threshold_options(), &mut report);
    assert_eq!(report.inline_model, "threshold");
    assert_eq!(report.inlined, 1);
}

// ------------------------------------------------ computed-argument fold
//
// `known-constructor`'s read-order half (design/compilation-speed.md section
// 10.2): a decision on a constructor application whose arguments are computed
// is folded by rebinding the arguments where the construction stood, so the
// evaluation order is preserved by construction and no single-use condition is
// needed. The rule ships off by default because of a measured interaction with
// the inliner (see its documentation), so every test here turns it on.

fn computed_options() -> SimplifyOptions {
    SimplifyOptions {
        known_constructor_computed: true,
        inline: false,
        occurrence: false,
        ..SimplifyOptions::default()
    }
}

/// `let t = Some (g x) in case t of Some y -> h y` becomes
/// `let y = g x in h y`: the block and the decision are gone, the call is
/// evaluated once, in the position the constructor's argument occupied.
#[test]
fn computed_constructor_fold_rebinds_the_argument_where_it_stood() {
    let call = Core::App(
        Box::new(Core::Global(gid("Main.g"), vec![])),
        vec![Core::Var(LocalId(0))],
    );
    let body = Core::Let(
        LocalId(1),
        Class::Obj,
        Box::new(Core::App(Box::new(Core::Ctor(gid("Some"), vec![])), vec![call])),
        Box::new(Core::Case {
            scrut: Box::new(Core::Var(LocalId(1))),
            alts: vec![CAlt::new(con(1, &[2]), Core::Var(LocalId(2)))],
        }),
    );
    let mut p = program(vec![
        ctor_unit("None", 0, 0),
        ctor_unit("Some", 1, 1),
        unit("Main.g", vec![Class::Raw], Core::Var(LocalId(0))),
        unit("Main.f", vec![Class::Obj], body),
    ]);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &computed_options(), &mut report);
    assert_eq!(report.known_ctor_once, 1, "{:?}", p.fns[3].body);
    // The result is a `let` of the call over a body that reads the fresh
    // binder: the constructor application and the decision are both gone.
    let Core::Let(_, _, value, rest) = &p.fns[3].body else {
        panic!("expected a let, got {:?}", p.fns[3].body);
    };
    assert!(matches!(&**value, Core::App(head, _) if matches!(&**head, Core::Global(g, _) if g.0 == "Main.g")));
    assert!(!format!("{:?}", rest).contains("Case"));
}

/// A decision the tag does not select keeps the fold away: the constructor
/// built for another tag cannot reach the alternative.
#[test]
fn computed_constructor_fold_needs_a_matching_alternative() {
    let call = Core::App(
        Box::new(Core::Global(gid("Main.g"), vec![])),
        vec![Core::Var(LocalId(0))],
    );
    let body = Core::Let(
        LocalId(1),
        Class::Obj,
        Box::new(Core::App(Box::new(Core::Ctor(gid("Some"), vec![])), vec![call])),
        Box::new(Core::Case {
            scrut: Box::new(Core::Var(LocalId(1))),
            alts: vec![CAlt::new(con(0, &[]), Core::Int(7))],
        }),
    );
    let mut p = program(vec![
        ctor_unit("None", 0, 0),
        ctor_unit("Some", 1, 1),
        unit("Main.g", vec![Class::Raw], Core::Var(LocalId(0))),
        unit("Main.f", vec![Class::Obj], body),
    ]);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &computed_options(), &mut report);
    assert_eq!(report.known_ctor_once, 0);
    assert!(matches!(&p.fns[3].body, Core::Let(..)));
}

/// The block has a second reader, so the fold refuses: deleting the decision
/// would leave the other read naming a block nothing built.
#[test]
fn computed_constructor_fold_refuses_a_shared_block() {
    let call = Core::App(
        Box::new(Core::Global(gid("Main.g"), vec![])),
        vec![Core::Var(LocalId(0))],
    );
    // The block is read twice: at the decision's scrutinee, and again inside
    // the alternative the decision selects.
    let body = Core::Let(
        LocalId(1),
        Class::Obj,
        Box::new(Core::App(Box::new(Core::Ctor(gid("Some"), vec![])), vec![call])),
        Box::new(Core::Case {
            scrut: Box::new(Core::Var(LocalId(1))),
            alts: vec![CAlt::new(
                con(1, &[2]),
                Core::App(Box::new(Core::Global(gid("Main.g"), vec![])), vec![Core::Var(LocalId(1))]),
            )],
        }),
    );
    let mut p = program(vec![
        ctor_unit("None", 0, 0),
        ctor_unit("Some", 1, 1),
        unit("Main.g", vec![Class::Raw], Core::Var(LocalId(0))),
        unit("Main.f", vec![Class::Obj], body),
    ]);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &computed_options(), &mut report);
    assert_eq!(report.known_ctor_once, 0);
}

/// The value-only fold's own shape is not this rule's population, and the
/// counter must not claim it: a constructor whose arguments are all values
/// folds under `known-constructor` and reports there.
#[test]
fn computed_constructor_fold_leaves_the_value_only_shape_alone() {
    let body = Core::Let(
        LocalId(1),
        Class::Obj,
        Box::new(Core::App(Box::new(Core::Ctor(gid("Some"), vec![])), vec![Core::Var(LocalId(0))])),
        Box::new(Core::Case {
            scrut: Box::new(Core::Var(LocalId(1))),
            alts: vec![CAlt::new(con(1, &[2]), Core::Var(LocalId(2)))],
        }),
    );
    let mut p = program(vec![
        ctor_unit("None", 0, 0),
        ctor_unit("Some", 1, 1),
        unit("Main.f", vec![Class::Obj], body),
    ]);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &computed_options(), &mut report);
    assert_eq!(report.known_ctor_once, 0);
    assert_eq!(report.known_ctor, 1);
}

/// The rule ships off: the defaults must not run it, whatever the flags say.
#[test]
fn the_computed_constructor_fold_is_off_by_default() {
    assert!(!SimplifyOptions::default().known_constructor_computed);
}

// ------------------------------------------------------- projection fold

/// `proj (Some x) 0` is `x`.
#[test]
fn projection_of_a_constructor_application_is_the_field() {
    let body = Core::Proj(
        Box::new(Core::App(
            Box::new(Core::Ctor(gid("Some"), vec![])),
            vec![Core::Var(LocalId(0))],
        )),
        Box::new(cinch::core::ProjField::slot(0, Class::Obj)),
    );
    let mut p = program(vec![
        ctor_unit("Some", 1, 1),
        unit("Main.f", vec![Class::Obj], body),
    ]);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &SimplifyOptions::default(), &mut report);
    assert!(matches!(&p.fns[1].body, Core::Var(LocalId(0))), "{:?}", p.fns[1].body);
    assert_eq!(report.projection, 1);
}

/// A slot the constructor does not have keeps the projection: the block has
/// no such word, and reading it would be out of bounds.
#[test]
fn projection_refuses_a_slot_past_the_last_field() {
    let body = Core::Proj(
        Box::new(Core::App(
            Box::new(Core::Ctor(gid("Some"), vec![])),
            vec![Core::Var(LocalId(0))],
        )),
        Box::new(cinch::core::ProjField::slot(3, Class::Obj)),
    );
    let mut p = program(vec![
        ctor_unit("Some", 1, 1),
        unit("Main.f", vec![Class::Obj], body),
    ]);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &SimplifyOptions::default(), &mut report);
    assert!(matches!(&p.fns[1].body, Core::Proj(..)));
    assert_eq!(report.projection, 0);
}

/// A computed field keeps the projection: substituting it would move its work
/// to the read, which is the reason the value-only fold states too.
#[test]
fn projection_refuses_a_computed_field() {
    let body = Core::Proj(
        Box::new(Core::App(
            Box::new(Core::Ctor(gid("Some"), vec![])),
            vec![Core::App(Box::new(Core::Global(gid("Main.g"), vec![])), vec![Core::Var(LocalId(0))])],
        )),
        Box::new(cinch::core::ProjField::slot(0, Class::Obj)),
    );
    let mut p = program(vec![
        ctor_unit("Some", 1, 1),
        unit("Main.g", vec![Class::Raw], Core::Var(LocalId(0))),
        unit("Main.f", vec![Class::Obj], body),
    ]);
    let mut report = SimplifyReport::default();
    // The inliner is off so the callee stays a call: what this test pins is
    // the projection's own refusal, not the inliner's admission.
    simplify(&mut p, &SimplifyOptions { inline: false, ..SimplifyOptions::default() }, &mut report);
    assert!(matches!(&p.fns[2].body, Core::Proj(..)));
    assert_eq!(report.projection, 0);
}

// ----------------------------------------- Tier 1 online PE & batched apply

#[test]
fn pe_specialises_static_bool_polyvariantly_and_folds_if() {
    // `worker flag x = if flag then x else 0`; called with both True and False.
    let worker_body = Core::If(
        Box::new(Core::Var(LocalId(0))),
        CBranch::new(Core::Var(LocalId(1))),
        CBranch::new(Core::Int(0)),
    );
    let caller_body = Core::Let(
        LocalId(1),
        Class::Raw,
        Box::new(Core::App(
            Box::new(Core::Global(gid("Main.worker"), vec![])),
            vec![Core::Bool(true), Core::Var(LocalId(0))],
        )),
        Box::new(Core::App(
            Box::new(Core::Global(gid("Main.worker"), vec![])),
            vec![Core::Bool(false), Core::Var(LocalId(1))],
        )),
    );
    let mut p = program(vec![
        unit("Main.worker", vec![Class::Raw, Class::Raw], worker_body),
        unit("Main.caller", vec![Class::Raw], caller_body),
    ]);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &SimplifyOptions { inline: false, ..SimplifyOptions::default() }, &mut report);
    assert!(report.specialised >= 2, "expected 2 polyvariant Bool clones, got {}", report.specialised);
    let sp_fns: Vec<&FnDef> = p.fns.iter().filter(|f| f.id.0.starts_with("Main.worker.sp")).collect();
    assert_eq!(sp_fns.len(), 2, "expected 2 specialized clones for True and False");
    for f in sp_fns {
        assert!(!matches!(f.body, Core::If(..)), "static If should have folded in {}: {:?}", f.id.0, f.body);
    }
}

#[test]
fn pe_specialises_static_ctor_without_functions_and_folds_case() {
    // `unwrap opt = case opt of None -> 0; Some v -> v`, called with `Some x` and `None`.
    let unwrap_body = Core::Case {
        scrut: Box::new(Core::Var(LocalId(0))),
        alts: vec![
            CAlt::new(con(0, &[]), Core::Int(0)),
            CAlt::new(con(1, &[1]), Core::Var(LocalId(1))),
        ],
    };
    let caller_body = Core::Let(
        LocalId(1),
        Class::Raw,
        Box::new(Core::App(
            Box::new(Core::Global(gid("Main.unwrap"), vec![])),
            vec![Core::App(Box::new(Core::Ctor(gid("Some"), vec![])), vec![Core::Var(LocalId(0))])],
        )),
        Box::new(Core::App(
            Box::new(Core::Global(gid("Main.unwrap"), vec![])),
            vec![Core::Ctor(gid("None"), vec![])],
        )),
    );
    let mut p = program(vec![
        ctor_unit("None", 0, 0),
        ctor_unit("Some", 1, 1),
        unit("Main.unwrap", vec![Class::Obj], unwrap_body),
        unit("Main.caller", vec![Class::Obj], caller_body),
    ]);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &SimplifyOptions { inline: false, ..SimplifyOptions::default() }, &mut report);
    let sp_fns: Vec<&FnDef> = p.fns.iter().filter(|f| f.id.0.starts_with("Main.unwrap.sp")).collect();
    assert_eq!(sp_fns.len(), 2, "expected 2 specialized clones for Some and None");
    for f in sp_fns {
        assert!(!matches!(f.body, Core::Case { .. }), "static Case should have folded in {}: {:?}", f.id.0, f.body);
    }
}

#[test]
fn pe_anti_unroll_guard_stops_recursive_int_growth() {
    use cinch::core::{ArithMode, ArithOp, CmpOp, PrimOp};
    use cinch::types::Scalar;
    // `go n = if n == 0 then 0 else go (n - 1)`, called externally as `go 5`.
    let go_body = Core::If(
        Box::new(Core::App(
            Box::new(Core::Prim(PrimOp::Cmp { ty: Scalar::I64, op: CmpOp::Eq })),
            vec![Core::Var(LocalId(0)), Core::Int(0)],
        )),
        CBranch::new(Core::Int(0)),
        CBranch::new(Core::App(
            Box::new(Core::Global(gid("Main.go"), vec![])),
            vec![Core::App(
                Box::new(Core::Prim(PrimOp::Arith { ty: Scalar::I64, op: ArithOp::Sub, mode: ArithMode::Wrapping })),
                vec![Core::Var(LocalId(0)), Core::Int(1)],
            )],
        )),
    );
    let caller_body = Core::App(Box::new(Core::Global(gid("Main.go"), vec![])), vec![Core::Int(5)]);
    let mut p = program(vec![
        unit("Main.go", vec![Class::Raw], go_body),
        unit("Main.caller", vec![], caller_body),
    ]);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &SimplifyOptions { inline: false, max_iterations: 4, ..SimplifyOptions::default() }, &mut report);
    let sp_count = p.fns.iter().filter(|f| f.id.0.starts_with("Main.go.sp")).count();
    assert_eq!(sp_count, 1, "anti-unrolling guard must allow the external call clone without unrolling go(n-1)");
}

#[test]
fn saturate_partial_batches_chained_indirect_calls() {
    // `((f a) b) c` -> `f a b c`
    let body = Core::App(
        Box::new(Core::App(
            Box::new(Core::App(Box::new(Core::Var(LocalId(0))), vec![Core::Var(LocalId(1))])),
            vec![Core::Var(LocalId(2))],
        )),
        vec![Core::Var(LocalId(3))],
    );
    let mut p = program(vec![unit(
        "Main.apply3",
        vec![Class::Obj, Class::Raw, Class::Raw, Class::Raw],
        body,
    )]);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &SimplifyOptions::default(), &mut report);
    let Core::App(head, args) = &p.fns[0].body else {
        panic!("expected single batched App, got {:?}", p.fns[0].body);
    };
    assert!(matches!(&**head, Core::Var(LocalId(0))));
    assert_eq!(args.len(), 3, "expected 3 batched arguments");
}

#[test]
fn saturate_partial_unfolds_point_free_static_wrapper() {
    // `add_ten = add_pair 10`; `caller x = add_ten x` -> `add_pair 10 x`.
    let mut p = program(vec![
        unit("Main.add_pair", vec![Class::Raw, Class::Raw], Core::Var(LocalId(0))),
        unit(
            "Main.add_ten",
            vec![],
            Core::App(Box::new(Core::Global(gid("Main.add_pair"), vec![])), vec![Core::Int(10)]),
        ),
        unit(
            "Main.caller",
            vec![Class::Raw],
            Core::App(
                Box::new(Core::App(Box::new(Core::Global(gid("Main.add_ten"), vec![])), vec![])),
                vec![Core::Var(LocalId(0))],
            ),
        ),
    ]);
    let mut report = SimplifyReport::default();
    simplify(&mut p, &SimplifyOptions { inline: false, ..SimplifyOptions::default() }, &mut report);
    let Core::App(head, args) = &p.fns[2].body else {
        panic!("expected direct saturated call to add_pair, got {:?}", p.fns[2].body);
    };
    assert!(matches!(&**head, Core::Global(g, _) if g.0 == "Main.add_pair"));
    assert_eq!(args.len(), 2);
}
