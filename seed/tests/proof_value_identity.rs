//! Erased constructor witnesses retain lexical runtime value identity.
mod common;
use common::source_frontend::{check_sources, run_source};

#[test]
fn constructor_proofs_keep_derivation_scope_and_strict_aliases() {
    let cases = [
        ("shadowed zero", common::cinch_corpus::source("proof_value_identity", "constructor_proofs_keep_derivation_scope_and_strict_aliases"), false),
        ("shadowed different value", common::cinch_corpus::source("proof_value_identity", "constructor_proofs_keep_derivation_scope_and_strict_aliases_8"), false),
        ("strict alias", common::cinch_corpus::source("proof_value_identity", "constructor_proofs_keep_derivation_scope_and_strict_aliases_2"), true),
        ("strict alias chain", common::cinch_corpus::source("proof_value_identity", "constructor_proofs_keep_derivation_scope_and_strict_aliases_3"), true),
        ("outer value alias survives shadow", common::cinch_corpus::source("proof_value_identity", "constructor_proofs_keep_derivation_scope_and_strict_aliases_4"), true),
        ("same value shadow", common::cinch_corpus::source("proof_value_identity", "constructor_proofs_keep_derivation_scope_and_strict_aliases_5"), true),
        ("different evidence", common::cinch_corpus::source("proof_value_identity", "constructor_proofs_keep_derivation_scope_and_strict_aliases_9"), false),
        ("proof name shadows payload name", common::cinch_corpus::source("proof_value_identity", "constructor_proofs_keep_derivation_scope_and_strict_aliases_6"), true),
    ];
    for (name, body, accepted) in cases {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("proof_value_identity", "constructor_proofs_keep_derivation_scope_and_strict_aliases_7"), &[("_n_body", &(body).to_string())]);
        let actual = check_sources(&source, "proof-value-identity.cinch");
        assert_eq!(actual.is_ok(), accepted, "{name}: {}", actual.err().unwrap_or_else(|| "accepted".into()));
    }
}


#[test]
fn quantified_proposition_domains_keep_their_declared_kind() {
    let cases = [
        ("original positive proof constructor", common::cinch_corpus::source("proof_value_identity", "quantified_proposition_domains_keep_their_declared_kind"), true),
        ("unnamed proof domain", common::cinch_corpus::source("proof_value_identity", "quantified_proposition_domains_keep_their_declared_kind_2"), true),
        ("negative proof constructor", common::cinch_corpus::source("proof_value_identity", "quantified_proposition_domains_keep_their_declared_kind_3"), true),
        ("both decision alternatives", common::cinch_corpus::source("proof_value_identity", "quantified_proposition_domains_keep_their_declared_kind_4"), true),
        ("proof cannot escape into a runtime result", common::cinch_corpus::source("proof_value_identity", "quantified_proposition_domains_keep_their_declared_kind_5"), false),
        ("different propositions remain distinct", common::cinch_corpus::source("proof_value_identity", "quantified_proposition_domains_keep_their_declared_kind_6"), false),
        ("positive evidence is not negative evidence", common::cinch_corpus::source("proof_value_identity", "quantified_proposition_domains_keep_their_declared_kind_7"), false),
        ("negative evidence is not positive evidence", common::cinch_corpus::source("proof_value_identity", "quantified_proposition_domains_keep_their_declared_kind_8"), false),
        ("ordinary type cannot become a proposition", common::cinch_corpus::source("proof_value_identity", "quantified_proposition_domains_keep_their_declared_kind_9"), false),
        ("proof is not a numeric index", common::cinch_corpus::source("proof_value_identity", "quantified_proposition_domains_keep_their_declared_kind_10"), false),
        ("later signature cannot inherit an earlier proposition kind", common::cinch_corpus::source("proof_value_identity", "quantified_proposition_domains_keep_their_declared_kind_11"), true),
    ];
    for (name, body, accepted) in cases {
        let body = body.replace("\\n", "\n");
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("proof_value_identity", "quantified_proposition_domains_keep_their_declared_kind_12"), &[("_n_body", &(body).to_string())]);
        let actual = check_sources(&source, "proposition-carrier.cinch");
        assert_eq!(actual.is_ok(), accepted, "{name}: {actual:?}\n{source}");
    }
}


#[test]
fn quantified_evidence_constructors_execute_with_erased_fields() {
    let cases = [
        common::cinch_corpus::source("proof_value_identity", "quantified_evidence_constructors_execute_with_erased_fields"),
        common::cinch_corpus::source("proof_value_identity", "quantified_evidence_constructors_execute_with_erased_fields_2"),
    ];
    for source in cases {
        assert_eq!(run_source(source).expect("compile quantified erased evidence"), 0);
    }
}


#[test]
fn logical_literals_keep_proof_and_boolean_carriers_distinct() {
    let cases = [
        ("original False-domain witness", common::cinch_corpus::source("proof_value_identity", "logical_literals_keep_proof_and_boolean_carriers_distinct"), true),
        ("False witness survives strict alias", common::cinch_corpus::source("proof_value_identity", "logical_literals_keep_proof_and_boolean_carriers_distinct_2"), true),
        ("unrelated True evidence cannot prove False", common::cinch_corpus::source("proof_value_identity", "logical_literals_keep_proof_and_boolean_carriers_distinct_3"), false),
        ("True-domain witness", common::cinch_corpus::source("proof_value_identity", "logical_literals_keep_proof_and_boolean_carriers_distinct_4"), true),
        ("unnamed False-domain witness", common::cinch_corpus::source("proof_value_identity", "logical_literals_keep_proof_and_boolean_carriers_distinct_5"), true),
        ("negative literal witness", common::cinch_corpus::source("proof_value_identity", "logical_literals_keep_proof_and_boolean_carriers_distinct_6"), true),
        ("compound literal witness", common::cinch_corpus::source("proof_value_identity", "logical_literals_keep_proof_and_boolean_carriers_distinct_7"), true),
        ("different literals are distinct", common::cinch_corpus::source("proof_value_identity", "logical_literals_keep_proof_and_boolean_carriers_distinct_8"), false),
        ("integer cannot forge False", "bad: Dec False\n  bad = Yes 1", false),
        ("boolean cannot forge True", "bad: Dec True\n  bad = Yes True", false),
        ("boolean cannot forge False", "bad: Dec False\n  bad = Yes False", false),
        ("proof cannot become runtime data", common::cinch_corpus::source("proof_value_identity", "logical_literals_keep_proof_and_boolean_carriers_distinct_9"), false),
        ("False remains a Boolean value", common::cinch_corpus::source("proof_value_identity", "logical_literals_keep_proof_and_boolean_carriers_distinct_11"), true),
        ("True remains a Boolean value", common::cinch_corpus::source("proof_value_identity", "logical_literals_keep_proof_and_boolean_carriers_distinct_12"), true),
    ];
    for (name, body, accepted) in cases {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("proof_value_identity", "logical_literals_keep_proof_and_boolean_carriers_distinct_10"), &[("_n_body", &(body).to_string())]);
        let result = check_sources(&source, "logical-literal.cinch");
        assert_eq!(result.is_ok(), accepted, "{name}: {result:?}\n{source}");
    }
}

#[test]
fn literal_decisions_execute_with_erased_evidence_and_compound_truth_tables() {
    let cases = [
        common::cinch_corpus::source("proof_value_identity", "literal_decisions_execute_with_erased_evidence_and_compound_truth_tables"),
        common::cinch_corpus::source("proof_value_identity", "literal_decisions_execute_with_erased_evidence_and_compound_truth_tables_2"),
        common::cinch_corpus::source("proof_value_identity", "literal_decisions_execute_with_erased_evidence_and_compound_truth_tables_3"),
    ];
    for source in cases {
        assert_eq!(run_source(source).expect("compile logical literal decisions"), 0);
    }
}
