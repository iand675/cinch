//! Integration tests for Lean/Verus-grade proof features in Cinch:
//! - Open propositions (`prop`), quantifiers (`forall`, `exists`, `==>`, `<->`),
//!   and inductive `Prop` (`data ... :: Prop`).
//! - Structured tactics (`intro`, `intros`, `constructor`, `left`, `right`,
//!   `use`, `unfold`, `cases`, `contradiction`, `exfalso`, `by_contra`, `congr`,
//!   `exact`, `apply`).
//! - Math decision tactics (`ring`, `ring_nf`, `positivity`, `linarith`,
//!   `nlinarith`, `norm_num`).
//!
//! Routed through `common::source_frontend::check_sources` so every test runs
//! against both the Rust seed and the Stage 3 self-hosted compiler.
mod common;

use common::source_frontend::check_sources;

fn checks(body: &str) {
    let src = common::cinch_corpus::fill(&common::cinch_corpus::source("proof_lean_verus", "checks"), &[("_n_body", &(body).to_string())]);
    if let Err(e) = check_sources(&src, "<proof-lean-verus-test>") {
        panic!("expected acceptance:\n{e}");
    }
}

fn refuses(body: &str, needle: &str) {
    let src = common::cinch_corpus::fill(&common::cinch_corpus::source("proof_lean_verus", "refuses"), &[("_n_body", &(body).to_string())]);
    let err = match check_sources(&src, "<proof-lean-verus-test>") {
        Ok(_) => panic!("expected rejection containing {needle:?}"),
        Err(e) => e.to_string(),
    };
    assert!(
        err.contains(needle),
        "expected error containing {needle:?}, got:\n{err}"
    );
}

#[test]
fn ring_positivity_nlinarith_and_norm_num() {
    checks(common::cinch_corpus::source("proof_lean_verus", "ring_positivity_nlinarith_and_norm_num"));

    // Negative: false polynomial identity must be rejected!
    refuses(
        common::cinch_corpus::source("proof_lean_verus", "ring_positivity_nlinarith_and_norm_num_2"),
        "could not prove",
    );

    // Negative: `x > 0` for arbitrary `Int` is false and must be rejected!
    refuses(
        common::cinch_corpus::source("proof_lean_verus", "ring_positivity_nlinarith_and_norm_num_3"),
        "could not prove",
    );
}

#[test]
fn open_props_quantifiers_implication_iff_and_tactics() {
    checks(common::cinch_corpus::source("proof_lean_verus", "open_props_quantifiers_implication_iff_and_tactics"));

    // Negative: `use (-1)` for `exists (k :: Nat)` must be rejected!
    refuses(
        common::cinch_corpus::source("proof_lean_verus", "open_props_quantifiers_implication_iff_and_tactics_2"),
        "could not prove",
    );
}

#[test]
fn calc_blocks_assert_by_and_have_by() {
    checks(common::cinch_corpus::source("proof_lean_verus", "calc_blocks_assert_by_and_have_by"));

    // Negative: a false intermediate step in `calc` must be rejected!
    refuses(
        common::cinch_corpus::source("proof_lean_verus", "calc_blocks_assert_by_and_have_by_2"),
        "could not prove",
    );

    // Negative: a false `assert ... by` in executable code must be rejected!
    refuses(
        common::cinch_corpus::source("proof_lean_verus", "calc_blocks_assert_by_and_have_by_3"),
        "could not prove",
    );
}

#[test]
fn axioms_are_disclosed_in_the_defining_interface() {
    let source = common::cinch_corpus::source("proof_lean_verus", "axioms_are_disclosed_in_the_defining_interface");
    let interfaces = common::source_frontend::check_source_interfaces(source, "main.cinch").unwrap();
    let main = interfaces.iter().find(|i| i.module == "main").unwrap();
    assert!(main.assumptions.declared.iter().any(|a| a.contains("axiom named-assumption")),
        "the axiom must be disclosed in the contract: {:?}", main.assumptions);
}

#[test]
fn explicit_axiom_citations_do_not_become_checked_seals() {
    let source = common::cinch_corpus::source("proof_lean_verus", "explicit_axiom_citations_do_not_become_checked_seals");
    let interfaces = common::source_frontend::check_source_interfaces(source, "main.cinch").unwrap();
    let main = interfaces.iter().find(|i| i.module == "main").unwrap();
    for id in ["main.collapse", "main.cited", "main.forwarded"] {
        let fact = main.sealed.iter().find(|f| f.name == id).unwrap();
        assert!(!fact.sealed, "{id} depends on an assumption");
    }
    refuses(common::cinch_corpus::source("proof_lean_verus", "explicit_axiom_citations_do_not_become_checked_seals"), "declare the assumed lemma first");
}

#[test]
fn axioms_and_grind_quantifier_ematching() {
    checks(common::cinch_corpus::source("proof_lean_verus", "axioms_and_grind_quantifier_ematching"));

    // Negative: `axiom` cannot declare a non-Prop runtime value!
    refuses(
        r#"
  axiom bogus-int: Int
"#,
        "proposition",
    );
}

#[test]
fn showcase_proof_libraries_verify() {
    let manifest_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir.parent().expect("seed/ parent is repo root");
    for rel in [
        "examples/proofs/MathAlgebra.cinch",
        "examples/proofs/PhysicsMechanics.cinch",
        "examples/proofs/SystemsVerifiedLease.cinch",
        "examples/proofs/VerifiedMutableBuffer.cinch",
    ] {
        let path = repo_root.join(rel);
        let src = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("failed to read {}: {}", path.display(), e));
        if let Err(err) = common::source_frontend::check_sources(&src, rel) {
            panic!("showcase library {} failed verification:\n{}", rel, err);
        }
    }
}

#[test]
fn unicode_aliases_math_operators_and_long_tactic_plans() {
    checks(common::cinch_corpus::source("proof_lean_verus", "unicode_aliases_math_operators_and_long_tactic_plans"));
}

#[test]
fn semicolon_free_layout_by_calc_have_assert() {
    checks(common::cinch_corpus::source("proof_lean_verus", "semicolon_free_layout_by_calc_have_assert"));
}

#[test]
fn stdlib_and_crypto_verified_laws() {
    // When running against live `seed/prelude/` (before `main` bumps
    // `library-provider.lock.json`), verify callers can directly invoke the
    // newly exported stdlib proofs and `saturating-sub` return refinement.
    if common::external_frontend::configured().ok().flatten().is_none() {
        checks(common::cinch_corpus::source("proof_lean_verus", "stdlib_and_crypto_verified_laws"));
    }

    // Verify `Crypto.ConstantTime` bit-level `bv_decide` proofs directly over
    // shipped code on both Rust seed and Stage 3 (renaming the module so Stage 3
    // checks the live working-tree definitions rather than the pinned `base.cpk`).
    let ct_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("prelude/crypto/constant-time.cinch");
    let ct_src = std::fs::read_to_string(&ct_path)
        .expect("read Crypto/ConstantTime.cinch")
        .replacen("", "", 1);
    if let Err(e) = check_sources(&ct_src, "seed/prelude/crypto/constant-time.cinch") {
        panic!("Crypto.ConstantTime failed verification:\n{e}");
    }

    // Negative mutation test: breaking the constant-time bitmask inversion guard
    // (`right & mask` instead of `right & bit-not mask`) MUST fail `by bv_decide`.
    refuses(common::cinch_corpus::source("proof_lean_verus", "stdlib_and_crypto_verified_laws_2"), "");
}

#[test]
fn carrying_proofs_through_mutations() {
    // 1. Direct post-write equality, read-modify-write, disjoint region framing,
    //    erased `Prop` invariant in a `record`, and linear typestate.
    checks(common::cinch_corpus::source("proof_lean_verus", "carrying_proofs_through_mutations"));

    // 2. Negative soundness test: a second write to the same region invalidates
    //    the first write's post-condition (`copyOut m == 3` is overwritten by `99`).
    refuses(common::cinch_corpus::source("proof_lean_verus", "carrying_proofs_through_mutations_2"), "");

    // 3. Negative soundness test: self-referential `refSet m (copyOut m + 1)`
    //    must NEVER derive `copyOut m == copyOut m + 1` (which would prove anything).
    refuses(common::cinch_corpus::source("proof_lean_verus", "carrying_proofs_through_mutations_3"), "");
}

#[test]
fn counterexamples_and_gradual_verification_ladder() {
    // 1. Bug-vs-proof: false arithmetic goal reports a concrete counterexample.
    refuses(common::cinch_corpus::source("proof_lean_verus", "counterexamples_and_gradual_verification_ladder"), "counterexample:");

    // 2. Bug-vs-proof: true nonlinear goal with a linear tactic reports no small counterexample found.
    refuses(common::cinch_corpus::source("proof_lean_verus", "counterexamples_and_gradual_verification_ladder_2"), "no small counterexample found");

    // 3. Gradual verification ladder: `by fuzz` and `by bounded` accept true properties
    //    (after checking small-domain samples).
    checks(common::cinch_corpus::source("proof_lean_verus", "counterexamples_and_gradual_verification_ladder_3"));

    // 4. `by fuzz` hard-fails compilation with a concrete counterexample on false goals.
    refuses(common::cinch_corpus::source("proof_lean_verus", "counterexamples_and_gradual_verification_ladder_4"), "counterexample:");

    // 5. `by bounded` hard-fails compilation with a concrete counterexample on false goals.
    refuses(common::cinch_corpus::source("proof_lean_verus", "counterexamples_and_gradual_verification_ladder_5"), "counterexample:");
}

#[test]
fn auto_simp_in_refinements_and_memoization() {
    // `#[simp]` lemma propagates automatically into normal refinement discharge,
    // and repeated identical tactic obligations hit the per-definition memo cache.
    checks(common::cinch_corpus::source("proof_lean_verus", "auto_simp_in_refinements_and_memoization"));
}

#[test]
fn simplify_alias_and_comprehensive_rules() {
    checks(common::cinch_corpus::source("proof_lean_verus", "simplify_alias_and_comprehensive_rules"));
}

#[test]
fn state_of_the_art_simplify() {
    checks(common::cinch_corpus::source("proof_lean_verus", "state_of_the_art_simplify"));

    // Negative soundness test 1: conditional #[simplify] lemma MUST NOT fire when precondition is unprovable.
    refuses(common::cinch_corpus::source("proof_lean_verus", "state_of_the_art_simplify_2"), "could not");

    // Negative soundness test 2: `by simplify only []` MUST NOT use ambient #[simplify] lemmas.
    refuses(common::cinch_corpus::source("proof_lean_verus", "state_of_the_art_simplify_3"), "could not");
}

#[test]
fn ematch_congruence_multibinder_conditional_and_nat_soundness() {
    checks(common::cinch_corpus::source("proof_lean_verus", "ematch_congruence_multibinder_conditional_and_nat_soundness"));

    // Negative soundness test 1: `forall (x: Nat). x >= 0` MUST NOT instantiate with negative Int k.
    refuses(common::cinch_corpus::source("proof_lean_verus", "ematch_congruence_multibinder_conditional_and_nat_soundness_2"), "could not");

    // Negative soundness test 2: unchecked Int k = -1 MUST NOT instantiate `forall (x: Nat). x * x * x >= 0`.
    refuses(common::cinch_corpus::source("proof_lean_verus", "ematch_congruence_multibinder_conditional_and_nat_soundness_3"), "could not");
}
