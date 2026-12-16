//! Interface types are printed by Cinch and consumed as source by Native.
mod common;
#[test]
fn checked_schemes_have_portable_definition_owned_syntax() {
    let dir = common::project("export_types", &[
        ("cinch/export-type.cinch", include_str!("../../compiler/cinch/export-type.cinch")),
        ("cinch/type.cinch", include_str!("../../compiler/cinch/type.cinch")),
        ("cinch/nominal.cinch", include_str!("../../compiler/cinch/nominal.cinch")),
        ("cinch/ast.cinch", include_str!("../../compiler/cinch/ast.cinch")),
        ("cinch/report.cinch", include_str!("../../compiler/cinch/report.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.ExportType.cinch")),
    ]);
    let exe = common::build(&dir, "Main.cinch", "export-types").expect("compile actual Cinch type exporter");
    let run = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
    assert_eq!(run.status.code(), Some(0), "{}", String::from_utf8_lossy(&run.stderr));
    let report = common::read_output(&dir, "export-types.txt");
    for line in report.lines() {
        let (name, scheme) = line.split_once('\t').expect("named type export");
        let body = match name {
            "source-quantifier" => { assert!(scheme.starts_with("forall (a :: Type)."), "{scheme}"); "probe x = x" }
            "source-application" => { assert!(scheme.contains("A.Vec 0 a"), "{scheme}"); "probe x = x" }
            "nested-source-application" => { assert!(scheme.contains("A.Wrap (A.Vec 0 a)"), "{scheme}"); "probe x = x" }
            "argument-positions" => { assert!(scheme.contains("0 <= arg0") && scheme.contains("arg0 < arg1"), "{scheme}"); "probe x y = x" }
            "display-binder-collision" => { assert!(scheme.contains("arg0-r <= arg0"), "{scheme}"); "probe x = x" }
            "result-collision" => { assert!(scheme.contains("cinch-result-r == cinch-result"), "{scheme}"); "probe x = x" }
            "argument-name" => { assert!(scheme.contains("cinch-result <= limit"), "{scheme}"); "probe x = x" }
            "nat" | "polymorphic" | "dependent" | "refinement" | "nominal" => "probe x = x",
            "literal-proof" | "generic-proof" => "probe h = Yes h",
            "proof-effects" => "probe h = 0",
            "region" => "probe u = 0",
            "scope" => "probe x = x",
            "task" => "probe u = probe u",
            "source-identity" => { assert_eq!(scheme, "A.Token"); continue; }
            "escaped-identity" => { assert_eq!(scheme, "Cinch.Infer.Cinch.Infer.add-error"); continue; }
            "spelling" => { assert_eq!(scheme, "i.Bootstrap$2eInfer$2eBootstrap$2eInfer$2eadd$2derror"); continue; }
            "escaped-spelling" => { assert_eq!(scheme, "i.Data$2eSym$2e$24"); continue; }
            "scalar-spelling" => { assert_eq!(scheme, "i.Data$2eSym$2e$e2$86$92"); continue; }
            "empty-spelling" => { assert_eq!(scheme, "i."); continue; }
            "byte-spelling" => {
                let mut expected = String::from("i.");
                for byte in (0u8..128).chain("é→𐍈".bytes()) {
                    if byte.is_ascii_alphanumeric() || byte == b'_' {
                        expected.push(char::from(byte));
                    } else {
                        use std::fmt::Write;
                        write!(&mut expected, "${byte:02x}").unwrap();
                    }
                }
                assert_eq!(scheme, expected);
                continue;
            }
            // `!` and `?` are not plain identity characters, so the
            // spelling is the lowercase hex of each byte: `$21` and `$3f`.
            "bang-spelling" => { assert_eq!(scheme, "Main.print!"); continue; }
            "question-spelling" => { assert_eq!(scheme, "i.Main$2eempty$3f"); continue; }
            "alpha-stable" => { assert_eq!(scheme, "yes"); continue; }
            "unsolved" | "escaped" | "malformed-identity" | "independent-row-tails" | "proof-domain-not-proposition" | "proof-row-not-effects" | "early-proof-precondition" => {
                assert!(scheme.starts_with("ERROR:"), "{name}: {scheme}"); continue;
            }
            _ => panic!("unexpected exporter result {line}"),
        };
        assert!(!scheme.starts_with("ERROR:"), "{name}: {scheme}");
        if matches!(name, "region" | "scope" | "task" | "proof-effects") {
            // Region kind annotations are part of resolved interface syntax.
            // Compare with Native's own checked interface production rather
            // than interpreting that internal spelling as a source kind.
            let (_, interfaces) = cinch::driver::check_sources_ifaces(
                match name {
                    "region" => common::cinch_corpus::source("bootstrap_export_types", "checked_schemes_have_portable_definition_owned_syntax"),
                    "proof-effects" => common::cinch_corpus::source("bootstrap_export_types", "checked_schemes_have_portable_definition_owned_syntax_2"),
                    "scope" => common::cinch_corpus::source("bootstrap_export_types", "checked_schemes_have_portable_definition_owned_syntax_3"),
                    "task" => common::cinch_corpus::source("bootstrap_export_types", "checked_schemes_have_portable_definition_owned_syntax_4"),
                    _ => unreachable!(),
                },
                "native-region-interface-oracle.cinch",
            ).unwrap();
            let main = interfaces.iter().find(|i| i.module == "Main").unwrap();
            let reference = main.exports.values.iter().find(|v| v.name == "probe").unwrap()
                .resolved.as_ref().unwrap();
            let compact = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
            assert_eq!(compact(scheme), compact(&reference.scheme), "region interface contract");
            continue;
        }
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_export_types", "checked_schemes_have_portable_definition_owned_syntax_5"), &[("_n_scheme", &(scheme).to_string()), ("_n_body", &(body).to_string())]);
        let checked = cinch::driver::check_sources(&source, "cinch-exported-type.cinch");
        assert!(checked.is_ok(), "Native readback {name}: {scheme}\n{checked:?}\nProject: {}", dir.display());
    }
    // Every row `Run.ExportType.cinch` writes, including the identity
    // escapes and the sigil identifiers.
    assert_eq!(report.lines().count(), 35, "{report}");
    common::cleanup(&dir);
}
