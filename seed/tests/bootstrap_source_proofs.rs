//! Source proof binders and applications are checked by compiled Cinch.
mod common;

#[test]
fn source_proofs_stay_erased_scoped_and_distinct_from_runtime_values() {
    let dir = common::project("source_proofs", &[
        ("cinch/parse.cinch", include_str!("../../compiler/cinch/parse.cinch")),
        ("cinch/check.cinch", include_str!("../../compiler/cinch/check.cinch")),
        ("cinch/infer.cinch", include_str!("../../compiler/cinch/infer.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.SourceProofs.cinch")),
    ]);
    let exe = common::build(&dir, "Main.cinch", "source-proofs").expect("build source proof checker");
    let take = common::cinch_corpus::source("bootstrap_source_proofs", "source_proofs_stay_erased_scoped_and_distinct_from_runtime_values");
    let cases = [
        ("named polymorphic proof", "", common::cinch_corpus::source("bootstrap_source_proofs", "source_proofs_stay_erased_scoped_and_distinct_from_runtime_values_2"), true),
        ("unnamed proof arrow", "", common::cinch_corpus::source("bootstrap_source_proofs", "source_proofs_stay_erased_scoped_and_distinct_from_runtime_values_3"), true),
        ("wildcard erased evidence", "", common::cinch_corpus::source("bootstrap_source_proofs", "source_proofs_stay_erased_scoped_and_distinct_from_runtime_values_4"), true),
        ("forward actual proof", take, common::cinch_corpus::source("bootstrap_source_proofs", "source_proofs_stay_erased_scoped_and_distinct_from_runtime_values_5"), true),
        ("proof lambda", take, common::cinch_corpus::source("bootstrap_source_proofs", "source_proofs_stay_erased_scoped_and_distinct_from_runtime_values_6"), true),
        ("explicit truth domain", "", common::cinch_corpus::source("bootstrap_source_proofs", "source_proofs_stay_erased_scoped_and_distinct_from_runtime_values_7"), true),
        ("erased call retains declared divergence", common::cinch_corpus::source("bootstrap_source_proofs", "source_proofs_stay_erased_scoped_and_distinct_from_runtime_values_8"), common::cinch_corpus::source("bootstrap_source_proofs", "source_proofs_stay_erased_scoped_and_distinct_from_runtime_values_9"), true),
        ("erased call cannot hide divergence", common::cinch_corpus::source("bootstrap_source_proofs", "source_proofs_stay_erased_scoped_and_distinct_from_runtime_values_10"), common::cinch_corpus::source("bootstrap_source_proofs", "source_proofs_stay_erased_scoped_and_distinct_from_runtime_values_11"), false),
        ("different proposition", common::cinch_corpus::source("bootstrap_source_proofs", "source_proofs_stay_erased_scoped_and_distinct_from_runtime_values_12"), common::cinch_corpus::source("bootstrap_source_proofs", "source_proofs_stay_erased_scoped_and_distinct_from_runtime_values_13"), false),
        ("literal is not proof", take, common::cinch_corpus::source("bootstrap_source_proofs", "source_proofs_stay_erased_scoped_and_distinct_from_runtime_values_24"), false),
        ("runtime local is not proof", take, common::cinch_corpus::source("bootstrap_source_proofs", "source_proofs_stay_erased_scoped_and_distinct_from_runtime_values_14"), false),
        ("computed operand cannot be erased", take, common::cinch_corpus::source("bootstrap_source_proofs", "source_proofs_stay_erased_scoped_and_distinct_from_runtime_values_15"), false),
        ("proof cannot be an integer", "", common::cinch_corpus::source("bootstrap_source_proofs", "source_proofs_stay_erased_scoped_and_distinct_from_runtime_values_16"), false),
        ("proof cannot be condition", "", common::cinch_corpus::source("bootstrap_source_proofs", "source_proofs_stay_erased_scoped_and_distinct_from_runtime_values_17"), false),
        ("proof identity cannot be inspected", "", common::cinch_corpus::source("bootstrap_source_proofs", "source_proofs_stay_erased_scoped_and_distinct_from_runtime_values_18"), false),
        ("runtime shadow removes proof access", take, common::cinch_corpus::source("bootstrap_source_proofs", "source_proofs_stay_erased_scoped_and_distinct_from_runtime_values_19"), false),
        ("proof result needs total proof language", "", common::cinch_corpus::source("bootstrap_source_proofs", "source_proofs_stay_erased_scoped_and_distinct_from_runtime_values_20"), false),
        ("proof cannot supply runtime index", common::cinch_corpus::source("bootstrap_source_proofs", "source_proofs_stay_erased_scoped_and_distinct_from_runtime_values_21"), common::cinch_corpus::source("bootstrap_source_proofs", "source_proofs_stay_erased_scoped_and_distinct_from_runtime_values_22"), false),
    ];
    for (name, prefix, body, accepted) in cases {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_source_proofs", "source_proofs_stay_erased_scoped_and_distinct_from_runtime_values_23"), &[("_n_prefix", &(prefix).to_string()), ("_n_body", &(body).to_string())]);
        std::fs::write(dir.join("source.cinch"), &source).unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report = common::read_output(&dir, "source-proofs-report.txt");
        assert_eq!(output.status.code(), Some(if accepted {0} else {4}),
            "case {name}; project {}\n{source}\n{report}\n{}", dir.display(), String::from_utf8_lossy(&output.stderr));
    }
    common::cleanup(&dir);
}

#[test]
fn byte_comparison_evidence_keeps_its_observation_world() {
    use common::source_frontend::check_sources;
    let prefix = common::cinch_corpus::source("bootstrap_source_proofs", "byte_comparison_evidence_keeps_its_observation_world");
    let cases = [
        ("current observation", common::cinch_corpus::source("bootstrap_source_proofs", "byte_comparison_evidence_keeps_its_observation_world_3"), true),
        ("current returned proof", common::cinch_corpus::source("bootstrap_source_proofs", "byte_comparison_evidence_keeps_its_observation_world_4"), true),
        ("direct store", "bad: (0 < bytes-len a) => (a: Bytes) -> (b: Bytes) -> (h: Eq (bytes-compare a b) 0) -> Int\n\
         \x20 bad a b h = let changed = bytes-set a 0 1 in keep a b h", false),
        ("possible input alias", "bad: (0 < bytes-len c) => (a: Bytes) -> (b: Bytes) -> (c: Bytes) -> (h: Eq (bytes-compare a b) 0) -> Int\n\
         \x20 bad a b c h = let changed = bytes-set c 0 1 in keep a b h", false),
        ("local alias", "bad: (0 < bytes-len a) => (a: Bytes) -> (b: Bytes) -> (h: Eq (bytes-compare a b) 0) -> Int\n\
         \x20 bad a b h = let alias = a in let changed = bytes-set alias 0 1 in keep a b h", false),
        ("unknown mutable callback", common::cinch_corpus::source("bootstrap_source_proofs", "byte_comparison_evidence_keeps_its_observation_world_5"), false),
        ("proof returned through callee", "bad: (0 < bytes-len a) => (a: Bytes) -> (b: Bytes) -> (h: Eq (bytes-compare a b) 0) -> Int\n\
         \x20 bad a b h = let changed = bytes-set a 0 1 in keep a b (relay h)", false),
        ("proof let capture", "bad: (0 < bytes-len a) => (a: Bytes) -> (b: Bytes) -> (h: Eq (bytes-compare a b) 0) -> Int\n\
         \x20 bad a b h = let prior = relay h in let changed = bytes-set a 0 1 in keep a b prior", false),
    ];
    for (name, body, accepted) in cases {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_source_proofs", "byte_comparison_evidence_keeps_its_observation_world_2"), &[("_n_prefix", &(prefix).to_string()), ("_n_body", &(body).to_string())]);
        let result = check_sources(&source, "byte-observation-world.cinch");
        assert_eq!(result.is_ok(), accepted, "{name}: {result:?}\n{source}");
    }
}
