//! Machine values retain their exact carrier, range and opaque arithmetic.
mod common;
#[test]
fn type_and_core_recheck_machine_ranges_and_actual_typed_scope() {
    let dir = common::project("machine_value_kernel", &[
        ("cinch/type.cinch", include_str!("../../compiler/cinch/type.cinch")),
        ("cinch/core.cinch", include_str!("../../compiler/cinch/core.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.MachineValues.cinch")),
    ]);
    let exe = common::build_executable(&dir, "Main.cinch", "machine-values").expect("build real machine-value Type/Core checker");
    for size in [0, 1, 17, 129, 4096] {
        std::fs::write(dir.join("nonce.txt"), vec![b'x'; size]).unwrap();
        let result = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        assert_eq!(result.status.code(), Some(0), "machine-value kernel check {size}; project {}\n{}", dir.display(), String::from_utf8_lossy(&result.stderr));
    }
    common::cleanup(&dir);
}
#[test]
fn source_machine_literals_and_refinements_keep_range_and_carrier() {
    let dir = common::project("machine_value_source", &[
        ("cinch/check.cinch", include_str!("../../compiler/cinch/check.cinch")),
        ("cinch/resolve.cinch", include_str!("../../compiler/cinch/resolve.cinch")),
        ("cinch/inputs.cinch", include_str!("../../compiler/cinch/inputs.cinch")),
        ("cinch/contracts.cinch", include_str!("../../compiler/cinch/contracts.cinch")),
        ("cinch/load.cinch", include_str!("../../compiler/cinch/load.cinch")),
        ("cinch/interface.cinch", include_str!("../../compiler/cinch/interface.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.SourceRefinements.cinch")),
    ]);
    let exe = common::build_refinement_checker(&dir, "machine-source").expect("build actual Cinch machine-value source checker");
    for (carrier, low, high, below, above) in [
        ("I8", "-128", "127", "-129", "128"),
        ("I16", "-32768", "32767", "-32769", "32768"),
        ("I32", "-2147483648", "2147483647", "-2147483649", "2147483648"),
        ("I64", "-9223372036854775808", "9223372036854775807", "-9223372036854775809", "9223372036854775808"),
        ("U8", "0", "255", "-1", "256"),
        ("U16", "0", "65535", "-1", "65536"),
        ("U32", "0", "4294967295", "-1", "4294967296"),
        ("U64", "0", "18446744073709551615", "-1", "18446744073709551616"),
    ] {
        for (literal, status) in [(low, 0), (high, 0), (below, 4), (above, 4)] {
            let source = common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_machine_values", "source_machine_literals_and_refinements_keep_range_and_carrier"), &[("_n_carrier", &(carrier).to_string()), ("_n_literal", &(literal).to_string())]);
            std::fs::write(dir.join("source.cinch"), &source).unwrap();
            let result = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
            assert_eq!(result.status.code(), Some(status), "{carrier} literal {literal}; project {}\n{}", dir.display(), common::read_output(&dir, "refinement-report.txt"));
        }
    }
    for (name, body, status) in [
        ("machine literal refinement", "value: { out: I64 | out >= 0 }\n  value = 0", 0),
        ("machine negative literal refinement", "value: { out: I8 | out < 0 }\n  value = -128", 0),
        ("false literal refinement", "value: { out: I64 | out > 0 }\n  value = 0", 4),
        ("project machine refinement", "keep: { n: I64 | n >= 0 } -> I64\n  keep n = n", 0),
        ("weaken machine refinement", "keep: { n: I64 | n >= 1 } -> { out: I64 | out >= 0 }\n  keep n = n", 0),
        ("machine value needs refinement evidence", common::cinch_corpus::source("bootstrap_machine_values", "source_machine_literals_and_refinements_keep_range_and_carrier_2"), 4),
        ("unsigned carrier supplies nonnegative bound", common::cinch_corpus::source("bootstrap_machine_values", "source_machine_literals_and_refinements_keep_range_and_carrier_3"), 0),
        ("signed carrier supplies upper bound", common::cinch_corpus::source("bootstrap_machine_values", "source_machine_literals_and_refinements_keep_range_and_carrier_4"), 0),
        ("carrier bound cannot strengthen", common::cinch_corpus::source("bootstrap_machine_values", "source_machine_literals_and_refinements_keep_range_and_carrier_5"), 4),
        ("case keeps expected machine carrier", common::cinch_corpus::source("bootstrap_machine_values", "source_machine_literals_and_refinements_keep_range_and_carrier_6"), 0),
        ("case checks machine literal range", common::cinch_corpus::source("bootstrap_machine_values", "source_machine_literals_and_refinements_keep_range_and_carrier_7"), 4),
        ("bounded literal pattern", common::cinch_corpus::source("bootstrap_machine_values", "source_machine_literals_and_refinements_keep_range_and_carrier_8"), 0),
        ("out of range literal pattern", common::cinch_corpus::source("bootstrap_machine_values", "source_machine_literals_and_refinements_keep_range_and_carrier_9"), 4),
        ("machine arithmetic stays opaque", common::cinch_corpus::source("bootstrap_machine_values", "source_machine_literals_and_refinements_keep_range_and_carrier_10"), 4),
    ] {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_machine_values", "source_machine_literals_and_refinements_keep_range_and_carrier_11"), &[("_n_body", &(body).to_string())]);
        std::fs::write(dir.join("source.cinch"), &source).unwrap();
        let result = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        assert_eq!(result.status.code(), Some(status), "{name}; project {}\n{source}\n{}", dir.display(), common::read_output(&dir, "refinement-report.txt"));
    }
    common::cleanup(&dir);
}
