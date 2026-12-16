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
fn structural_nonzero_source_preserves_value_identity_and_contracts() {
    let dir = common::project("nonzero_source", &[
        ("cinch/check.cinch", include_str!("../../compiler/cinch/check.cinch")),
        ("cinch/resolve.cinch", include_str!("../../compiler/cinch/resolve.cinch")),
        ("cinch/contracts.cinch", include_str!("../../compiler/cinch/contracts.cinch")),
        ("cinch/load.cinch", include_str!("../../compiler/cinch/load.cinch")),
        ("cinch/interface.cinch", include_str!("../../compiler/cinch/interface.cinch")),
        ("cinch/inputs.cinch", include_str!("../../compiler/cinch/inputs.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.NonZeroSource.cinch")),
    ]);
    let exe = common::build_executable(&dir, "Main.cinch", "nonzero-source").expect("build the named refinement checker");
    std::fs::write(dir.join("interfaces.json"), "{\"schema\":1,\"interfaces\":[]}").unwrap();
    let cases = [
        ("structural predicate ignores same-spelled refinement template", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts"), 0, ""),
        ("carrier application retains same-spelled defining template", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_2"), 4, "refinement predicate is not established"),
        ("fixed integer predicate keeps actual carrier", "need: (NonZero n) => (n: I64) -> I64\n  need n = n", 0, ""),
        ("float argument supplies NonZero structural premise", "need: (NonZero n) => (n: F64) -> F64\n  need n = n", 0, ""),
        ("structural named alias Nat", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_3"), 0, ""),
        ("structural named alias Int", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_4"), 0, ""),
        ("structural alias refuses zero", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_5"), 4, "refinement predicate is not established"),
        ("anonymous NonZero", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_49"), 0, ""),
        ("anonymous refuses zero", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_50"), 4, "refinement predicate is not established"),
        ("NonZero result binder avoids alias recursion", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_6"), 0, ""),
        ("NonZero contract discharges literal", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_7"), 0, ""),
        ("NonZero contract rejects zero", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_8"), 4, "function precondition is not established"),
        ("numeric guard proves structural obligation", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_9"), 0, ""),
        ("guard on other identity refuses obligation", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_10"), 4, "function precondition is not established"),
        ("structural premise proves numeric result", "positive: (NonZero n) => (n: Nat) -> { r: Nat | r > 0 }\n  positive n = n", 0, ""),
        ("NonZero carrier projection", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_11"), 0, ""),
        ("implicit NonZero carrier projection is refused", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_12"), 4, common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_13")),
        ("comparison evidence introduces structural alias", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_14"), 0, ""),
        ("structural alias weakens to comparison", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_15"), 0, ""),
        ("comparison refines to structural alias", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_16"), 0, ""),
        ("NonZero Int does not imply positive", "positive: (NonZero n) => (n: Int) -> { r: Int | r > 0 }\n  positive n = n", 4, "refinement predicate is not established"),
        ("float structural NonZero predicate accepted", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_17"), 0, ""),
        ("Boolean structural predicate refused", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_18"), 4, "`NonZero` decides numeric values (`Nat`, `Int`, machine integers, `F32`, `F64`), not `Bool`"),
        ("NonZero argument cannot be a type", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_51"), 4, "source index has no checked local binding"),
        ("unbound structural argument refused", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_19"), 4, "predicate must mention its binder"),
        ("unchecked call stays opaque", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_20"), 4, "named refinement predicate needs checked scope"),
        ("ignored structural refinement remains strict", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_52"), 4, "refinement predicate is not established"),
        ("NonZero conjunction", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_53"), 0, ""),
        ("NonZero conjunction retains bounds", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_54"), 4, "refinement predicate is not established"),
        ("zero parameter alias", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_21"), 0, ""),
        ("alias rejects zero", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_22"), 4, "refinement predicate is not established"),
        ("generic range over Nat", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_23"), 0, ""),
        ("generic range over Int", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_24"), 0, ""),
        ("invalid interval", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_25"), 4, "refinement predicate is not established"),
        ("out of bounds", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_26"), 4, "refinement predicate is not established"),
        ("numeric alias projection", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_27"), 0, ""),
        ("alias weakening", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_28"), 0, ""),
        ("alias cannot strengthen", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_29"), 4, "does not flow to the target"),
        ("bounds use actual source identities", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_55"), 0, ""),
        ("another variable cannot supply membership", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_30"), 4, "refinement predicate is not established"),
        ("duplicate binder", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_31"), 4, "duplicate refinement binder"),
        ("duplicate parameter", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_32"), 4, "duplicate quantified parameter"),
        ("unbound predicate variable", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_33"), 4, "named refinement predicate needs checked scope"),
        ("unused alias still checks scope", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_34"), 4, "named refinement predicate needs checked scope"),
        ("binder must occur", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_35"), 4, "predicate must mention its binder"),
        ("unknown operator remains opaque", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_36"), 4, "named refinement predicate needs checked scope"),
        ("unsaturated alias refused", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_56"), 4, "unsaturated refinement alias"),
        ("recursive alias refused", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_37"), 4, "recursive refinement alias expansion"),
        ("mutual alias cycle refused", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_38"), 4, "recursive refinement alias expansion"),
        ("float comparison refinement accepted", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_39"), 0, ""),
        ("ignored invalid alias ascription stays strict", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_40"), 4, "refinement predicate is not established"),
        ("generic range checks actual carrier", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_41"), 4, "proof predicate needs checked mathematical carriers"),
        ("template parameters do not capture globals", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_42"), 0, ""),
    ];
    for (name, body, wanted, diagnostic) in cases {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_43"), &[("_n_body", &(body).to_string())]);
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
        ("Bounds.cinch", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_44")),
        ("Facade.cinch", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_57")),
        ("Main.cinch", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_45")),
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
        ("renamed structural import", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_58"), 0),
        ("renamed import refuses zero", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_59"), 4),
        ("qualified structural import", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_60"), 0),
        ("imported structural evidence projects", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_46"), 0),
        ("facade alias keeps defining predicate", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_61"), 0),
        ("facade alias refuses zero", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_62"), 4),
        ("qualified facade alias", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_63"), 0),
        ("imported generic range", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_64"), 0),
        ("imported range refuses bad value", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_65"), 4),
        ("imported range weakens with evidence", common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_47"), 0),
    ] {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_nonzero_source", "structural_nonzero_source_preserves_value_identity_and_contracts_48"), &[("_n_body", &(body).to_string())]);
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
