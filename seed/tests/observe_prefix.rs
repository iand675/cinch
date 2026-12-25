//! Guarded observation fusion through the selected frontend.
mod common;

use common::cinch_corpus::{project_files, source};

#[test]
fn demanded_prefix() {
    for case in ["scan", "pair", "escape"] {
        let files = project_files("observe_prefix", source("observe_prefix", case));
        for renamed in [false, true] {
            let code: Vec<_> = files
                .iter()
                .map(|(path, src)| {
                    let text = if renamed {
                        src.replace("Pulse", "Tape")
                            .replace("scan", "produce")
                            .replace("drive", "reduce")
                            .replace("advance", "increment")
                            .replace("keep", "accept")
                            .replace("out", "value-now")
                            .replace("rest", "future")
                    } else {
                        src.to_string()
                    };
                    (*path, text)
                })
                .collect();
            let refs: Vec<_> = code.iter().map(|(p, s)| (*p, s.as_str())).collect();
            let (exit, output, ir) =
                common::source_frontend::run_project_files_with_ir(&refs).unwrap();
            assert_eq!(exit, 0, "{case}");
            assert_eq!(output, if case == "scan" { "!137" } else { "" });
            if common::external_frontend::configured().unwrap().is_none() {
                continue;
            }
            if case != "escape" {
                let key = if renamed { ".reduce" } else { ".drive" };
                let worker = ir
                    .split("\ndefine ")
                    .filter_map(|s| s.split_once("\n}").map(|p| p.0))
                    .find(|body| {
                        body.lines().next().unwrap().contains(key) && body.contains("self.loop:")
                    })
                    .expect("residual loop");
                assert!(!worker.contains("@__apply"), "{worker}");
                assert!(!worker.contains("cinch_alloc_shaped"), "{worker}");
                assert!(!worker.contains("alloc.ctor"), "{worker}");
                assert!(!worker.contains("@cinch_alloc_ctor"), "{worker}");
            }
        }
    }
}

#[test]
fn forcing_inside_a_delay_is_not_a_productive_back_edge() {
    let bad = source("observe_prefix", "unguarded");
    let error = common::source_frontend::check_sources(bad, "<test>").unwrap_err();
    assert!(
        error.contains("unguarded recursive call") && error.contains("spin"),
        "{error}"
    );
}

#[test]
fn tuple_state_let_observation_and_let_remainder_fuse() {
    let src = source("observe_prefix", "rich_obs");
    let (exit, output, ir) =
        common::source_frontend::run_project_files_with_ir(&[("Main.cinch", src)]).unwrap();
    assert_eq!((exit, output.as_str()), (0, ""));
    if common::external_frontend::configured().unwrap().is_none() {
        return;
    }
    let worker = ir
        .split("\ndefine ")
        .filter_map(|s| s.split_once("\n}").map(|p| p.0))
        .find(|body| body.lines().next().unwrap().contains(".drive") && body.contains("self.loop:"))
        .expect("residual drive loop");
    assert!(!worker.contains("@__apply"), "{worker}");
    assert!(!worker.contains("cinch_alloc_shaped"), "{worker}");
}

#[test]
fn guarded_corec_running_scan_moore_separate_modules_and_thunk_refusals() {
    let exit = common::source_frontend::run_source(source("observe_prefix", "running_scan_machine")).unwrap();
    assert_eq!(exit, 42);

    let moore_exit = common::source_frontend::run_source(source("observe_prefix", "corec_moore_bisim")).unwrap();
    assert_eq!(moore_exit, 0);

    common::source_frontend::check_package_client(
        source("observe_prefix", "separate_codata_producer"),
        "Mach",
        source("observe_prefix", "separate_codata_client"),
    )
    .expect("separately compiled codata + corec producer/client must check");

    for bad_case in ["ordinary_thunk_refused", "non_later_thunk_refused"] {
        let err = common::source_frontend::check_sources(source("observe_prefix", bad_case), "<test>").unwrap_err();
        assert!(err.contains("unguarded"), "{bad_case}: {err}");
    }

    let div_err = common::source_frontend::check_sources(source("observe_prefix", "diverges_on_corec_refused"), "<test>").unwrap_err();
    assert!(div_err.contains("cannot attach"), "{div_err}");
}
