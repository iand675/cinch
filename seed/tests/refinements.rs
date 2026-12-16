//! Refinement types (P28; decision D151, `design/refinement-types.md`):
//! decidable-predicate refinements whose witness is `Prop`-erased, so
//! the runtime representation IS the container. The acceptance matrix:
//! the surface spelling (exercised positively and negatively), the
//! erased representation (an IR observation: no wrapper allocation, the
//! projection is the identity), discharge in the `Dec`/`decide` world
//! (the total constructor's `Option`, direct construction with an
//! erased `Dec` argument, no forged and no stale witness),
//! preservation-checked instance transfer through the P18 law layer
//! (checked samples, rejections naming the preservation law, and the
//! honest `not checked` boundary), and the four refinements with their
//! constructors (`NonEmpty` replacing the bespoke type, `Sorted`,
//! `NonZero`, `Ascii`).

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::Mode;
mod common;
use common::source_frontend::run_source;
use std::path::PathBuf;

#[test]
fn signature_preconditions_keep_quantified_value_parameters_in_scope() {
    for (name, declaration) in [
        ("quantified-value", common::cinch_corpus::source("refinements", "signature_preconditions_keep_quantified_value_parameters_in_scope")),
        ("display-name-collision", common::cinch_corpus::source("refinements", "signature_preconditions_keep_quantified_value_parameters_in_scope_2")),
        ("quantified-only-context", common::cinch_corpus::source("refinements", "signature_preconditions_keep_quantified_value_parameters_in_scope_3")),
        ("quantified-result-proof", common::cinch_corpus::source("refinements", "signature_preconditions_keep_quantified_value_parameters_in_scope_4")),
        ("quantified-refined-argument", common::cinch_corpus::source("refinements", "signature_preconditions_keep_quantified_value_parameters_in_scope_5")),
        ("quantified-refined-argument-alias", common::cinch_corpus::source("refinements", "signature_preconditions_keep_quantified_value_parameters_in_scope_6")),
        ("quantified-refined-argument-shadow", common::cinch_corpus::source("refinements", "signature_preconditions_keep_quantified_value_parameters_in_scope_7")),
    ] {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("refinements", "signature_preconditions_keep_quantified_value_parameters_in_scope_8"), &[("_n_declaration", &(declaration).to_string())]);
        expect_checks(name, &source);
    }
    expect_err("unbound-precondition-value", common::cinch_corpus::source("refinements", "signature_preconditions_keep_quantified_value_parameters_in_scope_9"), &["missing"]);
    expect_err("wrong-quantified-kind", common::cinch_corpus::source("refinements", "signature_preconditions_keep_quantified_value_parameters_in_scope_10"), &["kind"]);
    expect_err("quantified-premise-cannot-strengthen", common::cinch_corpus::source("refinements", "signature_preconditions_keep_quantified_value_parameters_in_scope_11"), &["x < limit", "needs `Dec` evidence"]);
    expect_err("quantified-refined-argument-cannot-strengthen", common::cinch_corpus::source("refinements", "signature_preconditions_keep_quantified_value_parameters_in_scope_12"), &["needs `Dec` evidence"]);
    expect_err("quantified-result-cannot-be-captured-by-pattern", common::cinch_corpus::source("refinements", "signature_preconditions_keep_quantified_value_parameters_in_scope_13"), &["needs `Dec` evidence"]);
}

#[test]
fn decision_reads_byte_length_through_a_refinement_projection() {
    expect_run("refined-buffer-length", common::cinch_corpus::source("refinements", "decision_reads_byte_length_through_a_refinement_projection"), 42);
}

/// Assert that checking the program fails with errors containing every
/// `needle`.
fn expect_err(name: &str, src: &str, needles: &[&str]) {
    match common::source_frontend::check_sources(src, name) {
        Ok(_) => panic!("{name}: expected an error, but the program checked"),
        Err(e) => {
            let msg = e.to_string();
            for n in needles {
                assert!(
                    msg.contains(n),
                    "{name}: error {msg:?} does not contain {n:?}"
                );
            }
        }
    }
}

/// Assert that the program checks.
fn expect_checks(name: &str, src: &str) {
    if let Err(e) = common::source_frontend::check_sources(src, name) {
        panic!("{name}: compilation failed: {e}");
    }
}

/// A program that must compile and run to `expected`.
fn expect_run(name: &str, src: &str, expected: i32) {
    match run_source(src) {
        Ok(code) => assert_eq!(code, expected, "{name}: expected exit {expected}, got {code}"),
        Err(e) => panic!("{name}: compilation failed: {e}"),
    }
}

/// The emitted LLVM IR of one checked source (every IR test carries a
/// `main`, which code generation requires).
fn ir_of(name: &str, src: &str) -> String {
    common::source_frontend::emit_ir(src).unwrap_or_else(|e| panic!("{name}: emit failed: {e}"))
}

/// The body of one unit's define (its lines between `{` and `}`).
fn body_of(ir: &str, unit: &str) -> String {
    let worker = format!("cinch.typed.m.{unit}");
    let specialized = format!("{worker}.r");
    let mut lines = ir.lines();
    while let Some(line) = lines.next() {
        let Some(signature) = line.strip_prefix("define ") else { continue };
        let Some((head, _)) = signature.split_once('(') else { continue };
        let Some((_, name)) = head.rsplit_once('@') else { continue };
        let name = name.trim_matches('"');
        if name == unit || name == worker || name.strip_prefix(&specialized)
            .is_some_and(|suffix| !suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit()))
        {
            return lines.by_ref().take_while(|line| *line != "}").collect::<Vec<_>>().join("\n");
        }
    }
    panic!("no LLVM definition for {unit}")
}

/// Number LLVM locals by first appearance so distinct SSA numbering leaves
/// instructions, constants, globals and operand relationships comparable.
fn canonical_locals(body: &str) -> String {
    let locals = regex::Regex::new(r"(?m)%([a-zA-Z0-9_.$-]+)|^([a-zA-Z0-9_.$-]+):").unwrap();
    let mut names = std::collections::HashMap::new();
    locals.replace_all(body, |caps: &regex::Captures<'_>| {
        let token = caps.get(1).or_else(|| caps.get(2)).unwrap().as_str();
        let next = names.len();
        let id = names.entry(token.to_string()).or_insert(next);
        if caps.get(1).is_some() { format!("%v{id}") } else { format!("v{id}:") }
    }).into_owned()
}

/// Write one source (and any extra `(file, source)` modules beside it)
/// to a fresh temporary project and return its directory.
fn write_project_files(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "cinch-refinements-{}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project");
    for (file, src) in files {
        std::fs::write(dir.join(file), src).expect("write module");
    }
    dir
}

/// Write one source to a fresh temporary project and return its
/// directory.
fn write_project(name: &str, src: &str) -> PathBuf {
    write_project_files(name, &[("Main.cinch", src)])
}

/// The artifact manifest of one checked source (the law rows and their
/// honest statuses).
fn manifest_of(name: &str, src: &str) -> String {
    let dir = write_project(name, src);
    common::drive_with_profile(
        Mode::Check,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        None,
        &TargetProfile::native(),
    )
    .unwrap_or_else(|e| panic!("{name}: check run failed: {e}"));
    std::fs::read_to_string(dir.join("build/Main.manifest.json"))
        .unwrap_or_else(|e| panic!("{name}: manifest missing: {e}"))
}

// ------------------------------------------------------ the surface spelling

#[test]
fn surface_spelling_declares_the_refinement() {
    // The headline spelling (`design/refinement-types.md`): `type R p =
    // refine (x :: T) with P`, the dependent binder taking `::` or `:`.
    expect_run(
        "spelling",
        common::cinch_corpus::source("refinements", "surface_spelling_declares_the_refinement"),
        0,
    );
}

#[test]
fn surface_spelling_refuses_a_wrong_predicate_naming_it() {
    // A predicate over the wrong container is refused naming the
    // predicate and its admissible operand.
    expect_err(
        "wrong-pred-operand",
        common::cinch_corpus::source("refinements", "surface_spelling_refuses_a_wrong_predicate_naming_it"),
        &["`NonZero` decides numeric values", "List Nat"],
    );
    // A comparison over a non-numeric container is refused naming the
    // form.
    expect_err(
        "wrong-pred-form",
        common::cinch_corpus::source("refinements", "surface_spelling_refuses_a_wrong_predicate_naming_it_2"),
        &["comparison or index equality"],
    );
    // A predicate that does not speak about the refined binder is
    // refused naming the binder.
    expect_err(
        "wrong-pred-binder",
        common::cinch_corpus::source("refinements", "surface_spelling_refuses_a_wrong_predicate_naming_it_3"),
        &["must mention the refined binder"],
    );
    // A predicate that never names the refined binder states nothing about
    // the refined value, so it is refused rather than read through
    // `pred_binder`'s first-free-name fallback (which let a *parameter*
    // stand in as the refined value and made a callee's own check prove the
    // substituted constant).
    expect_err(
        "binder-free-constant",
        common::cinch_corpus::source("refinements", "surface_spelling_refuses_a_wrong_predicate_naming_it_4"),
        &["must mention the refined binder"],
    );
    // The same hole through a result refinement that names a parameter
    // instead of its own binder: `f i = 0` was accepted because the checker
    // read `i` as the refined value.
    expect_err(
        "binder-free-parameter",
        common::cinch_corpus::source("refinements", "surface_spelling_refuses_a_wrong_predicate_naming_it_5"),
        &["must mention the refined binder"],
    );
    // A `type` alias is not a refinement: refused naming the form.
    expect_err(
        "type-alias",
        common::cinch_corpus::source("refinements", "surface_spelling_refuses_a_wrong_predicate_naming_it_6"),
        &["a `type` declaration is a refinement"],
    );
}

#[test]
fn unprovable_discharge_rejects_naming_it() {
    // A disproved discharge names the discharge (no refined value can be
    // constructed here).
    expect_err(
        "disproved-discharge",
        common::cinch_corpus::source("refinements", "unprovable_discharge_rejects_naming_it"),
        &["the discharge `9 < 5` is disproved"],
    );
    // A witness of the wrong proposition names both propositions.
    expect_err(
        "wrong-witness",
        common::cinch_corpus::source("refinements", "unprovable_discharge_rejects_naming_it_2"),
        &["is evidence of `3 < 9`, not of `k < 5`"],
    );
    // A discharge that only a runtime decision can settle is refused at
    // a construction that erases its witness, naming the discharge and
    // the way to discharge it.
    expect_err(
        "unresolved-discharge",
        common::cinch_corpus::source("refinements", "unprovable_discharge_rejects_naming_it_3"),
        &["the discharge `k < 5` is not decided at this construction"],
    );
}

// -------------------------------------------------- the erased representation

#[test]
fn erased_representation_is_the_container() {
    // The projection is the identity function at runtime (no wrapper
    // allocation, no load: the container IS the value), and the
    // transparent constructor's unit is its container's own
    // construction, byte for byte.
    let ir = ir_of(
        "erasure",
        common::cinch_corpus::source("refinements", "erased_representation_is_the_container"),
    );
    let proj = body_of(&ir, "Main.proj");
    assert!(
        !proj.contains("cinch_alloc") && !proj.contains("call") && !proj.contains("inttoptr"),
        "the projection runs at zero cost, got:\n{proj}"
    );
    assert!(
        proj.contains("ret "),
        "the projection returns its argument, got:\n{proj}"
    );
    let ne1 = body_of(&ir, "Main.ne1");
    let list1 = body_of(&ir, "Main.list1");
    assert!(
        ne1.matches("@cinch_alloc").count() <= 1 && !ne1.contains("NonEmpty"),
        "a refined value's construction allocates no wrapper, got:\n{ne1}"
    );
    assert_eq!(
        canonical_locals(&ne1), canonical_locals(&list1),
        "the refined construction IS the container's construction (the witness erases)"
    );
}

// ------------------------------------------------------------- the discharge

#[test]
fn total_constructor_returns_option() {
    // The total API: `non-empty` discharges at runtime and returns
    // `Option` (refinement types design: `from-list : List a -> Option
    // (NonEmpty a)`). The checks are top-level because a `case` in a
    // `let` binder's right-hand side must indent past the binder's
    // column under the layout rules.
    expect_run(
        "total-ctor",
        common::cinch_corpus::source("refinements", "total_constructor_returns_option"),
        0,
    );
}

#[test]
fn direct_construction_checks_and_erases() {
    // Direct construction with the `Dec` discharge: checked at the
    // construction, erased from the runtime form.
    expect_run(
        "direct",
        common::cinch_corpus::source("refinements", "direct_construction_checks_and_erases"),
        0,
    );
}

#[test]
fn forged_witness_cannot_be_constructed() {
    // `Fin 7 refl` for `Fin 3` is refused (dependent.rs); the refinement
    // constructor refuses a forged witness exactly so.
    expect_err(
        "forged-refl",
        common::cinch_corpus::source("refinements", "forged_witness_cannot_be_constructed"),
        &["9 < 5"],
    );
    // A `Dec` argument that does not decide its discharge cannot forge
    // the construction either: the discharge itself is refuted.
    expect_err(
        "forged-dec",
        common::cinch_corpus::source("refinements", "forged_witness_cannot_be_constructed_2"),
        &["`9 < 5` is false"],
    );
}

#[test]
fn stale_witness_cannot_be_constructed() {
    // The evidence-invalidation interplay (decisions D192-D197): a
    // witness about mutable state dies on the write, so a refined
    // construction cannot consume it afterward.
    expect_err(
        "stale-witness",
        common::cinch_corpus::source("refinements", "stale_witness_cannot_be_constructed"),
        &["stale evidence", "invalidated by the write"],
    );
    // The same witness used before the write constructs the refinement.
    expect_checks(
        "witness-before-write",
        common::cinch_corpus::source("refinements", "stale_witness_cannot_be_constructed_2"),
    );
}

// -------------------------------------------- preservation-checked transfer

#[test]
fn semigroup_nonempty_passes_its_law_samples() {
    // `Semigroup (NonEmpty a)` transfers (the container's own `<>`): the
    // class law AND the preservation law decide over samples, and the
    // manifest reports both honestly.
    let m = manifest_of(
        "semigroup-nonempty",
        common::cinch_corpus::source("refinements", "semigroup_nonempty_passes_its_law_samples"),
    );
    let assoc = m
        .find("Semigroup.assoc")
        .or_else(|| m.find("\"assoc\""))
        .unwrap_or_else(|| panic!("the assoc law row is in the manifest: {m}"));
    let row = &m[assoc.saturating_sub(200)..((assoc + 300).min(m.len()))];
    assert!(
        row.contains("Semigroup") && row.contains("checked ("),
        "{row}"
    );
    let pres = m
        .find("NonEmpty.preserve-<>")
        .unwrap_or_else(|| panic!("the preservation row is in the manifest: {m}"));
    let row = &m[pres.saturating_sub(200)..((pres + 300).min(m.len()))];
    assert!(
        row.contains("Data.NonEmpty.Semigroup_NonEmpty") && row.contains("checked ("),
        "{row}"
    );
}

#[test]
fn monoid_over_nonempty_is_rejected_naming_the_preservation_law() {
    // `Monoid` cannot transfer to `NonEmpty`: `mempty` is empty, so the
    // preservation law rejects the instance naming it (the design
    // note's `Semigroup` yes / `Monoid` no).
    expect_err(
        "monoid-nonempty",
        common::cinch_corpus::source("refinements", "monoid_over_nonempty_is_rejected_naming_the_preservation_law"),
        &["preservation law `Data.NonEmpty.NonEmpty.preserve-mempty`"],
    );
}

#[test]
fn sorted_reverse_append_is_rejected_naming_the_preservation_law() {
    // A deliberately non-preserving method: reverse-append produces
    // unsorted outputs from sorted inputs, so the preservation law
    // rejects the instance naming it (its associativity holds: only
    // preservation refutes it). The prelude's own `Semigroup Sorted`
    // (the merge) is shadowed out of the project so the reverse
    // instance is the only one over the carrier (the coherence rule).
    let sorted = include_str!("../prelude/data/sorted.cinch");
    let sorted_no_instance: String = sorted
        .lines()
        .filter(|l| {
            !l.contains("Semigroup_Sorted") && !l.contains("(<>) p q = merge p q")
        })
        .collect::<Vec<_>>()
        .join("\n");
    let dir = write_project_files(
        "sorted-reverse",
        &[
            ("Sorted.cinch", &sorted_no_instance),
            (
                "Main.cinch",
                common::cinch_corpus::source("refinements", "sorted_reverse_append_is_rejected_naming_the_preservation_law"),
            ),
        ],
    );
    match common::drive(Mode::Check, &dir, "Main.cinch", None) {
        Ok(_) => panic!("sorted-reverse: expected a preservation rejection, but the program checked"),
        Err(e) => {
            let msg = e.to_string();
            assert!(
                msg.contains("preservation law `Data.Sorted.Sorted.preserve-<>`"),
                "sorted-reverse: error {msg:?} does not name the preservation law"
            );
        }
    }
}

#[test]
fn unprovable_transfers_report_not_checked_honestly() {
    // The honest boundary (the P18 law tier): a refined result inside
    // another type former is not decided at samples (`Traversable`'s
    // `traverse : ... -> f (NonEmpty b)`), so it reports `not checked`,
    // never a false pass.
    let m = manifest_of(
        "not-checked",
        common::cinch_corpus::source("refinements", "unprovable_transfers_report_not_checked_honestly"),
    );
    let pres = m
        .find("NonEmpty.preserve-traverse")
        .unwrap_or_else(|| panic!("the nested preservation row is in the manifest: {m}"));
    let row = &m[pres.saturating_sub(200)..((pres + 300).min(m.len()))];
    assert!(
        row.contains("Traversable_NonEmpty") && row.contains("not checked"),
        "{row}"
    );
    // A unit law names `<>`, Algebra.Semigroup's method, which a class
    // constraint does not entail; the law's own context supplies the
    // `Semigroup (NonZero Int)` dictionary, so the check reads that
    // instance's product and identity and is decided at samples (the
    // same resolution `laws.rs` asserts for its own `Monoid_Ticket`,
    // where a wrong identity is a counterexample).
    assert!(
        m.contains(
            "{\"class\":\"Algebra.Monoid.Monoid\",\"instance\":\"Data.NonZero.Monoid_NonZero\",\"law\":\"left-unit\",\"status\":\"checked ("
        ),
        "the unit law over `<>` resolves the instance's Semigroup sibling and is decided at samples: {m}"
    );
}

#[test]
fn nonzero_multiplicative_transfer_checks() {
    // `NonZero`'s multiplicative transfer: the product of non-zeros is
    // non-zero and 1 is non-zero, so both the `Semigroup` and the
    // `Monoid` preservation laws decide `checked` (the contrast with
    // `Monoid (NonEmpty a)`, whose identity violates its predicate).
    let m = manifest_of(
        "nonzero-transfer",
        common::cinch_corpus::source("refinements", "nonzero_multiplicative_transfer_checks"),
    );
    for law in ["NonZero.preserve-<>", "NonZero.preserve-mempty"] {
        let at = m
            .find(law)
            .unwrap_or_else(|| panic!("the {law} row is in the manifest: {m}"));
        let row = &m[at.saturating_sub(200)..((at + 300).min(m.len()))];
        assert!(row.contains("checked ("), "{row}");
    }
}

// --------------------------------------------------- the four refinements

#[test]
fn the_four_refinements_exist_with_their_constructors() {
    // `NonEmpty` (over `List`), `Sorted` (over `List Nat`), `NonZero`
    // (over `Int`), `Ascii` (over `String`): each with its total
    // constructor discharging at runtime and its transparent
    // constructor discharging statically.
    expect_run(
        "four",
        common::cinch_corpus::source("refinements", "the_four_refinements_exist_with_their_constructors"),
        0,
    );
    // The negative half: each total constructor refuses its non-values.
    expect_run(
        "four-negative",
        common::cinch_corpus::source("refinements", "the_four_refinements_exist_with_their_constructors_2"),
        0,
    );
}

#[test]
fn the_bespoke_nonempty_type_is_gone() {
    // The old data type's constructor shape (a head and a tail) does
    // not type: the refinement's constructor takes the list and its
    // witness.
    expect_err(
        "bespoke-ctor",
        common::cinch_corpus::source("refinements", "the_bespoke_nonempty_type_is_gone"),
        &[common::cinch_corpus::source("refinements", "the_bespoke_nonempty_type_is_gone_3"), "List"],
    );
    // And it has no constructor patterns: matching goes through
    // `unrefine` to the container's constructors.
    expect_err(
        "bespoke-pattern",
        common::cinch_corpus::source("refinements", "the_bespoke_nonempty_type_is_gone_2"),
        &["transparent constructor", "no constructor patterns"],
    );
}

#[test]
fn refined_values_project_explicitly() {
    // No silent subtyping (the design note's conservative first answer):
    // a refined value is not its base type; the projection is explicit.
    expect_err(
        "no-silent-subtyping",
        common::cinch_corpus::source("refinements", "refined_values_project_explicitly"),
        &["NonEmpty"],
    );
    // With the explicit projection the same program checks and runs.
    expect_run(
        "explicit-projection",
        common::cinch_corpus::source("refinements", "refined_values_project_explicitly_2"),
        0,
    );
}


#[test]
fn anonymous_byte_refinement_keeps_outer_telescope_values() {
    expect_checks("outer-before-refined-byte-value", common::cinch_corpus::source("refinements", "anonymous_byte_refinement_keeps_outer_telescope_values"));
    expect_err("byte-contract-cannot-strengthen-outer-bound", common::cinch_corpus::source("refinements", "anonymous_byte_refinement_keeps_outer_telescope_values_2"), &["refinement"]);
    expect_err("outer-nat-is-not-a-byte-carrier", common::cinch_corpus::source("refinements", "anonymous_byte_refinement_keeps_outer_telescope_values_3"), &["byte-length"]);
}


#[test]
fn anonymous_refinement_display_does_not_capture_an_outer_r() {
    use cinch::types::{IdxCmp, ITerm, PTerm, Ty};
    let predicate = PTerm::Cmp(IdxCmp::Le, Box::new(ITerm::Var("r".into())), Box::new(ITerm::Var("$it".into())));
    let refined = Ty::Adt("refined".into(), vec![Ty::Prp(Box::new(predicate)), Ty::Nat]);
    let text = refined.to_string();
    assert_eq!(text, "{{ r: Nat | r <= r-r }}");
    expect_checks("roundtrip-capture-free-refinement", &common::cinch_corpus::fill(&common::cinch_corpus::source("refinements", "anonymous_refinement_display_does_not_capture_an_outer_r"), &[("text", &(text).to_string())]));
    expect_err("roundtrip-preserves-outer-bound", &common::cinch_corpus::fill(&common::cinch_corpus::source("refinements", "anonymous_refinement_display_does_not_capture_an_outer_r_2"), &[("text", &(text).to_string())]), &["refinement"]);
}

#[test]
fn inline_effectful_refined_arguments_keep_the_checked_value() {
    let prefix = common::cinch_corpus::source("refinements", "inline_effectful_refined_arguments_keep_the_checked_value");
    let signature = common::cinch_corpus::source("refinements", "inline_effectful_refined_arguments_keep_the_checked_value_2");
    let body = common::cinch_corpus::source("refinements", "inline_effectful_refined_arguments_keep_the_checked_value_3");
    let source = format!("{prefix}{signature}{body}");
    expect_checks("inline checked IO result", &source);
    expect_checks("explicit strict binding", &source.replace("accept-end b (provider b u)", "let value = provider b u in accept-end b value"));
    expect_err("IO cannot disappear", &source.replace("-> [IO r] Bytes", "-> Unit -> Bytes"), &[]);
    expect_err("wrong buffer bound", &source.replace("p <= bytes-len source", "p <= bytes-len source + 1"), &[]);
}

#[test]
fn separate_effectful_refined_arguments_do_not_share_a_value_identity() {
    let source = common::cinch_corpus::source("refinements", "separate_effectful_refined_arguments_do_not_share_a_value_identity");
    expect_err("separate effectful readings", source, &[]);
}

#[test]
fn inline_refined_argument_evaluates_after_the_function_prefix_once() {
    expect_run("strict refined argument order", common::cinch_corpus::source("refinements", "inline_refined_argument_evaluates_after_the_function_prefix_once"), 7);
}

#[test]
fn later_argument_write_invalidates_an_inline_result_contract() {
    let source = common::cinch_corpus::source("refinements", "later_argument_write_invalidates_an_inline_result_contract");
    expect_checks("fresh inline result contract", &source.replace("(writer u)", "()"));
    expect_err("inline contract staleness", source, &["stale evidence"]);
}

#[test]
fn anonymous_numeric_literals_use_the_checked_refinement_binder() {
    expect_checks("anonymous-numerals", common::cinch_corpus::source("refinements", "anonymous_numeric_literals_use_the_checked_refinement_binder"));
    expect_err("anonymous-zero", common::cinch_corpus::source("refinements", "anonymous_numeric_literals_use_the_checked_refinement_binder_3"), &["predicate", "false"]);
    expect_err("anonymous-capture", common::cinch_corpus::source("refinements", "anonymous_numeric_literals_use_the_checked_refinement_binder_2"), &["predicate", "false"]);
    expect_err("anonymous-wrong-carrier", common::cinch_corpus::source("refinements", "anonymous_numeric_literals_use_the_checked_refinement_binder_4"), &["NonZero", "Bool"]);
    expect_err("anonymous-negative-natural", common::cinch_corpus::source("refinements", "anonymous_numeric_literals_use_the_checked_refinement_binder_5"), &["out of range", "Nat"]);
    expect_err("anonymous-machine-overflow", "bad: { n: U8 | NonZero n }\nbad = 256\n", &["out of range", "U8"]);
}

#[test]
fn numeric_literals_use_actual_scoped_refinement_facts() {
    expect_checks("scoped-numeral-facts", common::cinch_corpus::source("refinements", "numeric_literals_use_actual_scoped_refinement_facts"));
    expect_err("unproved-strict-numeral", common::cinch_corpus::source("refinements", "numeric_literals_use_actual_scoped_refinement_facts_2"), &["predicate", "cannot be decided"]);
    expect_err("ignored-unproved-numeral", common::cinch_corpus::source("refinements", "numeric_literals_use_actual_scoped_refinement_facts_3"), &["predicate", "cannot be decided"]);
    expect_err("scoped-negative-natural", common::cinch_corpus::source("refinements", "numeric_literals_use_actual_scoped_refinement_facts_4"), &["out of range", "Nat"]);
    expect_err("scoped-machine-overflow", common::cinch_corpus::source("refinements", "numeric_literals_use_actual_scoped_refinement_facts_5"), &["out of range", "U8"]);
}

#[test]
fn logical_literal_preconditions_are_propositions_without_runtime_boolean_coercions() {
    for (name, body, accepted) in [
        ("closed truth", common::cinch_corpus::source("refinements", "logical_literal_preconditions_are_propositions_without_runtime_boolean_coercions_10"), true),
        ("unused false precondition", "never: (False) => Int\n  never = 7", true),
        ("false precondition cannot be discharged", common::cinch_corpus::source("refinements", "logical_literal_preconditions_are_propositions_without_runtime_boolean_coercions_11"), false),
        ("actual false hypothesis discharges a nullary premise", common::cinch_corpus::source("refinements", "logical_literal_preconditions_are_propositions_without_runtime_boolean_coercions"), true),
        ("unrelated true hypothesis cannot discharge false", common::cinch_corpus::source("refinements", "logical_literal_preconditions_are_propositions_without_runtime_boolean_coercions_2"), false),
        ("quantified nullary declaration is valid", common::cinch_corpus::source("refinements", "logical_literal_preconditions_are_propositions_without_runtime_boolean_coercions_3"), true),
        ("unresolved quantified index is not assumed", common::cinch_corpus::source("refinements", "logical_literal_preconditions_are_propositions_without_runtime_boolean_coercions_4"), false),
        ("obligation-bearing functions retain direct-call rule", common::cinch_corpus::source("refinements", "logical_literal_preconditions_are_propositions_without_runtime_boolean_coercions_5"), false),
        ("logical context and erased proof", "wrap: (True) => True -> Dec True\n  wrap h = Yes h", true),
        ("compound truth", common::cinch_corpus::source("refinements", "logical_literal_preconditions_are_propositions_without_runtime_boolean_coercions_12"), true),
        (common::cinch_corpus::source("refinements", "logical_literal_preconditions_are_propositions_without_runtime_boolean_coercions_6"), common::cinch_corpus::source("refinements", "logical_literal_preconditions_are_propositions_without_runtime_boolean_coercions_7"), true),
        ("runtime Boolean parameter is not a proposition", common::cinch_corpus::source("refinements", "logical_literal_preconditions_are_propositions_without_runtime_boolean_coercions_8"), false),
        ("runtime Boolean binding is not a proposition", common::cinch_corpus::source("refinements", "logical_literal_preconditions_are_propositions_without_runtime_boolean_coercions_13"), false),
        ("refinement-former shorthand is unchanged", common::cinch_corpus::source("refinements", "logical_literal_preconditions_are_propositions_without_runtime_boolean_coercions_14"), false),
    ] {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("refinements", "logical_literal_preconditions_are_propositions_without_runtime_boolean_coercions_9"), &[("_n_body", &(body).to_string())]);
        let result = common::source_frontend::check_sources(&source, "literal-precondition.cinch");
        assert_eq!(result.is_ok(), accepted, "{name}: {result:?}\n{source}");
    }
}


#[test]
fn signature_predicates_keep_checked_index_carrier_kinds() {
    for (name, body, accepted) in [
        ("numeric argument", "good: (n > 0) => (n: Nat) -> Nat\n  good n = 0", true),
        ("proof remains usable as proof", common::cinch_corpus::source("refinements", "signature_predicates_keep_checked_index_carrier_kinds"), true),
        ("numeric argument after erased proof", "good: (n > 0) => (h: True) -> (n: Nat) -> Nat\n  good h n = 0", true),
        ("numeric argument before erased proof", "good: (n > 0) => (n: Nat) -> (h: True) -> Nat\n  good n h = 0", true),
        ("checked byte-length measure", "good: (j <= bytes-len b) => (b: Bytes) -> (j: Nat) -> Nat\n  good b j = j", true),
        ("checked mutable numeric place", common::cinch_corpus::source("refinements", "signature_predicates_keep_checked_index_carrier_kinds_2"), true),
        ("erased proof is not a number", "bad: (h > 0) => (h: True) -> Nat\n  bad h = 0", false),
        ("function is not a number", "bad: (f > 0) => (f: Unit -> Nat) -> Nat\n  bad f = 0", false),
        ("Boolean is not a number", "bad: (flag > 0) => (flag: Bool) -> Nat\n  bad flag = 0", false),
        ("Bytes needs an actual numeric measure", "bad: (b > 0) => (b: Bytes) -> Nat\n  bad b = 0", false),
        ("proof ordering without literals is invalid", "bad: (h > h) => (h: True) -> Nat\n  bad h = 0", false),
        ("proof arithmetic is invalid", "bad: (h + h > 0) => (h: True) -> Nat\n  bad h = 0", false),
    ] {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("refinements", "signature_predicates_keep_checked_index_carrier_kinds_3"), &[("_n_body", &(body).to_string())]);
        let result = common::source_frontend::check_sources(&source, "signature-index-carriers.cinch");
        assert_eq!(result.is_ok(), accepted, "{name}: {}\n{source}",
            result.as_ref().err().map(ToString::to_string).unwrap_or_else(|| "accepted".into()));
    }
}

#[test]
fn the_refined_former_needs_a_free_refined_binder() {
    // The `refined P T` former has no stated binder: its refined value is
    // the predicate's free name absent from the enclosing scope. A predicate
    // with no free name states nothing about the refined value.
    expect_err(
        "former-binder-free-constant",
        common::cinch_corpus::source("refinements", "the_refined_former_needs_a_free_refined_binder"),
        &["must mention the refined binder"],
    );
    // The same through a signature: `i` is already a parameter, so it cannot
    // be the former's refined value either.
    expect_err(
        "former-binder-free-parameter",
        common::cinch_corpus::source("refinements", "the_refined_former_needs_a_free_refined_binder_2"),
        &["must mention the refined binder"],
    );
    // And through an alias whose own parameter is the only free name.
    expect_err(
        "former-alias-parameter",
        common::cinch_corpus::source("refinements", "the_refined_former_needs_a_free_refined_binder_3"),
        &["must mention the refined binder"],
    );
    // The former still takes a free name absent from the enclosing scope, and
    // a predicate that names both the refined value and a parameter is fine
    // (`out` is the refined value, `n` the parameter).
    expect_checks(
        "former-free-binder",
        common::cinch_corpus::source("refinements", "the_refined_former_needs_a_free_refined_binder_4"),
    );
}

#[test]
fn a_nested_refined_former_in_an_alias_also_needs_a_free_binder() {
    // The alias check must recurse through every type former, not just the
    // right-hand side's own application spine: a former nested inside
    // `Option`, a tuple or a function arrow has no stated binder either, so a
    // predicate whose only free value name is an alias parameter would make
    // that parameter the refined value.
    for (name, declaration) in [
        (
            "nested-option-former",
            common::cinch_corpus::source("refinements", "a_nested_refined_former_in_an_alias_also_needs_a_free_binder_2"),
        ),
        (
            "nested-tuple-former",
            common::cinch_corpus::source("refinements", "a_nested_refined_former_in_an_alias_also_needs_a_free_binder_3"),
        ),
        (
            "nested-single-parameter",
            common::cinch_corpus::source("refinements", "a_nested_refined_former_in_an_alias_also_needs_a_free_binder_4"),
        ),
        (
            "nested-arrow-former",
            common::cinch_corpus::source("refinements", "a_nested_refined_former_in_an_alias_also_needs_a_free_binder_5"),
        ),
    ] {
        expect_err(
            name,
            &common::cinch_corpus::fill(&common::cinch_corpus::source("refinements", "a_nested_refined_former_in_an_alias_also_needs_a_free_binder_6"), &[("_n_declaration", &(declaration).to_string())]),
            &["must mention the refined binder"],
        );
    }
    // A former under a constraint is inspected too: the constraint's clauses
    // and its body are both recursed.
    for (name, declaration) in [
        (
            "constraint-former",
            common::cinch_corpus::source("refinements", "a_nested_refined_former_in_an_alias_also_needs_a_free_binder_7"),
        ),
        (
            "constraint-nested-former",
            common::cinch_corpus::source("refinements", "a_nested_refined_former_in_an_alias_also_needs_a_free_binder_8"),
        ),
    ] {
        expect_err(
            name,
            &common::cinch_corpus::fill(&common::cinch_corpus::source("refinements", "a_nested_refined_former_in_an_alias_also_needs_a_free_binder_9"), &[("_n_declaration", &(declaration).to_string())]),
            &["must mention the refined binder"],
        );
    }
    // A binder the alias's own right-hand side scopes (a dependent arrow's
    // parameter) is not free for the former either: `k` is bound by the
    // arrow, `i` is an alias parameter, so the former has no free name.
    for (name, declaration) in [
        (
            "rhs-bound-arrow-former",
            common::cinch_corpus::source("refinements", "a_nested_refined_former_in_an_alias_also_needs_a_free_binder_10"),
        ),
        (
            "rhs-bound-nested-former",
            common::cinch_corpus::source("refinements", "a_nested_refined_former_in_an_alias_also_needs_a_free_binder_11"),
        ),
    ] {
        expect_err(
            name,
            &common::cinch_corpus::fill(&common::cinch_corpus::source("refinements", "a_nested_refined_former_in_an_alias_also_needs_a_free_binder_12"), &[("_n_declaration", &(declaration).to_string())]),
            &["must mention the refined binder"],
        );
    }
    // A nested former whose predicate keeps a free name for itself is fine:
    // `out` is the refined value and `n` stays a parameter, whether the
    // former sits under a constraint, a tuple or a dependent arrow.
    expect_checks(
        "nested-former-free-binder",
        common::cinch_corpus::source("refinements", "a_nested_refined_former_in_an_alias_also_needs_a_free_binder"),
    );
}
