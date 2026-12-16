//! Named refinements expand their defining templates with actual typed arguments.
mod common;
use cinch::interface::Iface;

fn quote(text: &str) -> String {
    let mut out = String::from("\"");
    for ch in text.chars() {
        match ch { '"' => out.push_str("\\\""), '\\' => out.push_str("\\\\"), c if c <= '\u{1f}' => out.push_str(&format!("\\u{:04x}", c as u32)), c => out.push(c) }
    }
    out.push('"'); out
}

#[test]
fn named_refinements_preserve_scope_bounds_and_proof_obligations() {
    let dir = common::project("named_refinements", &[
        ("cinch/check.cinch", include_str!("../../compiler/cinch/check.cinch")),
        ("cinch/resolve.cinch", include_str!("../../compiler/cinch/resolve.cinch")),
        ("cinch/contracts.cinch", include_str!("../../compiler/cinch/contracts.cinch")),
        ("cinch/load.cinch", include_str!("../../compiler/cinch/load.cinch")),
        ("cinch/interface.cinch", include_str!("../../compiler/cinch/interface.cinch")),
        ("cinch/inputs.cinch", include_str!("../../compiler/cinch/inputs.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.NamedRefinements.cinch")),
    ]);
    let exe = common::build_executable(&dir, "Main.cinch", "named-refinements").expect("build the named refinement checker");
    std::fs::write(dir.join("interfaces.json"), "{\"schema\":1,\"interfaces\":[]}").unwrap();
    let cases = [
        ("generic structural direct result keeps NonZero", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations"), 0, ""),
        ("generic structural nested direct result keeps NonZero", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_2"), 0, ""),
        ("generic structural direct result cannot forge NonZero", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_3"), 4, ""),
        ("generic structural extracted result keeps NonZero", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_4"), 0, ""),
        ("generic structural direct result keeps mixed predicate", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_5"), 0, ""),
        ("generic numeric direct result still projects to Int", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_6"), 0, ""),
        ("generic structural list keeps NonZero", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_7"), 0, ""),
        ("generic structural identity keeps NonZero", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_8"), 0, ""),
        ("generic structural list needs explicit projection", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_9"), 4, ""),
        ("generic structural list accepts explicit projection", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_10"), 0, ""),
        ("generic structural result needs explicit projection", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_11"), 4, ""),
        ("generic structural list cannot forge NonZero", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_12"), 4, ""),
        ("generic structural identity cannot forge NonZero", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_13"), 4, ""),
        ("generic numeric range still widens an inferred list", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_14"), 0, ""),
        ("generic numeric range still widens an open identity", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_15"), 0, ""),
        ("generic numeric inferred list cannot claim its former range", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_16"), 4, ""),
        ("generic mixed structural predicate keeps its point", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_17"), 0, ""),
        ("zero parameter alias", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_18"), 0, ""),
        ("alias rejects zero", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_19"), 4, "refinement predicate is not established"),
        ("generic range over Nat", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_20"), 0, ""),
        ("generic range over Int", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_21"), 0, ""),
        ("invalid interval", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_22"), 4, "refinement predicate is not established"),
        ("out of bounds", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_23"), 4, "refinement predicate is not established"),
        ("numeric alias projection", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_24"), 0, ""),
        ("alias weakening", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_25"), 0, ""),
        ("alias cannot strengthen", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_26"), 4, "does not flow to the target"),
        ("bounds use actual source identities", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_45"), 0, ""),
        ("another variable cannot supply membership", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_27"), 4, "refinement predicate is not established"),
        ("duplicate binder", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_28"), 4, "duplicate refinement binder"),
        ("duplicate parameter", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_29"), 4, "duplicate quantified parameter"),
        ("unbound predicate variable", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_30"), 4, "named refinement predicate needs checked scope"),
        ("unused alias still checks scope", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_31"), 4, "named refinement predicate needs checked scope"),
        ("binder must occur", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_32"), 4, "predicate must mention its binder"),
        ("unknown operator remains opaque", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_33"), 4, "named refinement predicate needs checked scope"),
        ("unsaturated alias refused", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_46"), 4, "unsaturated refinement alias"),
        ("recursive alias refused", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_34"), 4, "recursive refinement alias expansion"),
        ("mutual alias cycle refused", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_35"), 4, "recursive refinement alias expansion"),
        ("float comparison is opaque", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_36"), 4, "proof predicate needs checked mathematical carriers"),
        ("ignored invalid alias ascription stays strict", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_37"), 4, "refinement predicate is not established"),
        ("generic range checks actual carrier", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_38"), 4, "proof predicate needs checked mathematical carriers"),
        ("template parameters do not capture globals", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_39"), 0, ""),
    ];
    for (name, body, wanted, diagnostic) in cases {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_40"), &[("_n_body", &(body).to_string())]);
        if name.starts_with("generic ") {
            let oracle = cinch::driver::check_sources(&source, "generic-refinement-oracle.cinch");
            assert_eq!(oracle.is_ok(), wanted == 0, "Native generic refinement oracle: {name}\n{oracle:?}");
        }
        std::fs::write(dir.join("source.cinch"), &source).unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report = common::read_output(&dir, "refinement-report.txt");
        assert_eq!(output.status.code(), Some(wanted), "{name}; project {}\n{source}\n{report}\n{}", dir.display(), String::from_utf8_lossy(&output.stderr));
        if wanted == 0 { assert!(report.is_empty(), "{name}: {report}"); }
        else { assert!(report.contains(diagnostic) || (diagnostic == "refinement predicate is not established" && report.contains("does not flow to the target")), "{name}: expected {diagnostic}: {report}"); }
    }
    // The same executable now consumes actual native-produced contracts,
    // including a facade whose public name differs from the definition.
    let producer = common::project("named_refinement_producer", &[
        ("Bounds.cinch", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_41")),
        ("Facade.cinch", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_47")),
        ("Main.cinch", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_42")),
    ]);
    common::check_library_fixture_native(&producer, "Main.cinch").expect("emit checked defining refinement contracts");
    let mut rows = Vec::new();
    for file in std::fs::read_dir(producer.join("build")).unwrap() {
        let path = file.unwrap().path();
        if path.extension().is_some_and(|s| s == "cinchif") {
            let iface = Iface::from_json(&std::fs::read_to_string(&path).unwrap()).unwrap();
            if iface.module != "Main" {
                rows.push(format!("[{},{},{}]", quote(&iface.module), quote(&iface.iface_hash()), quote(&path.display().to_string())));
            }
        }
    }
    rows.sort();
    std::fs::write(dir.join("interfaces.json"), format!("{{\"schema\":1,\"interfaces\":[{}]}}", rows.join(","))).unwrap();
    for (name, body, wanted) in [
        ("facade alias keeps defining predicate", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_48"), 0),
        ("facade alias refuses zero", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_49"), 4),
        ("qualified facade alias", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_50"), 0),
        ("imported generic range", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_51"), 0),
        ("imported range refuses bad value", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_52"), 4),
        ("imported range weakens with evidence", common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_43"), 0),
    ] {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_named_refinements", "named_refinements_preserve_scope_bounds_and_proof_obligations_44"), &[("_n_body", &(body).to_string())]);
        std::fs::write(dir.join("source.cinch"), &source).unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report = common::read_output(&dir, "refinement-report.txt");
        assert_eq!(output.status.code(), Some(wanted), "{name}\n{source}\n{report}");
        if wanted == 0 { assert!(report.is_empty(), "{name}: {report}"); }
        else { assert!(report.contains("refinement predicate is not established"), "{name}: {report}"); }
    }
    common::cleanup(&producer);
    common::cleanup(&dir);
}
