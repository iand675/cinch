mod common;

use common::{cinch_corpus, external_frontend, source_frontend};

#[test]
fn nested_instance_reaches_the_back_edge_of_a_long_cycle() {
    let source = cinch_corpus::source("dict_specialization", "cycle");
    let (code, _, ir) = source_frontend::run_project_with_ir(source).unwrap();
    assert_eq!(code, 42);
    if external_frontend::configured().unwrap().is_none() {
        return;
    }
    let names = [
        "alpha", "beta", "gamma", "delta", "epsilon", "zeta", "eta", "theta",
    ];
    for (name, next) in names.iter().zip(names.iter().cycle().skip(1)) {
        let marker = format!(".{name}$dict");
        let workers: Vec<_> = ir
            .split("\ndefine ")
            .filter(|definition| {
                definition
                    .lines()
                    .next()
                    .is_some_and(|line| line.contains(&marker))
            })
            .map(|definition| definition.split("\n}").next().unwrap())
            .collect();
        // Inspect both the entry wrapper and its private tail worker.
        let edge = format!(".{next}$dict");
        assert!(
            workers.iter().any(|body| body.contains(&edge)),
            "missing specialized edge from {name} to {next}"
        );
        for body in workers {
            assert!(!body.contains("@__apply"), "indirect dispatch in {body}");
        }
    }
}

fn numbered(case: &str, indices: impl Iterator<Item = usize>) -> String {
    let template = cinch_corpus::source("dict_specialization", case);
    indices
        .map(|i| cinch_corpus::fill(template, &[("i", &i.to_string())]))
        .collect::<Vec<_>>()
        .join("\n")
}

fn run_demand(instances: &str, before: &str, entry: &str, after: &str) -> Option<String> {
    let source = cinch_corpus::fill(
        cinch_corpus::source("dict_specialization", "demand"),
        &[
            ("instances", instances),
            ("before", before),
            ("entry", entry),
            ("after", after),
        ],
    );
    let (code, _, ir) = source_frontend::run_release_with_ir(&source).unwrap();
    assert_eq!(code, 42);
    external_frontend::configured().unwrap().map(|_| ir)
}

fn assert_specialized_loop(ir: &str) {
    let calls: Vec<_> = ir
        .lines()
        .filter(|line| line.contains("call ") && line.contains(".loop"))
        .collect();
    assert!(!calls.is_empty(), "missing loop call");
    assert!(
        calls.iter().all(|line| line.contains(".loop$dict")),
        "unspecialized loop edge in {calls:?}"
    );
}

#[test]
fn unused_callers_cannot_starve_a_live_dictionary_worker() {
    // More distinct keys than both old eight-worker budgets combined.
    let instances = numbered("demand_2", 0..=16);
    let unused = numbered("demand_3", 0..16);
    let entry = cinch_corpus::source("dict_specialization", "demand_6");
    for (before, after) in [(unused.as_str(), ""), ("", unused.as_str())] {
        if let Some(ir) = run_demand(&instances, before, entry, after) {
            assert_specialized_loop(&ir);
        }
    }
}

#[test]
fn a_live_method_in_a_new_worker_precedes_unused_dictionary_fields() {
    // The only path to loop is main -> live -> forward$dict -> run-loop.
    // Merely moving main to the front of the initial queue still loses it.
    let instances = numbered("demand_2", 0..=16);
    let template = cinch_corpus::source("dict_specialization", "demand_4");
    for methods in [
        numbered("demand_5", 0..=16),
        numbered("demand_5", (0..=16).rev()),
    ] {
        let entry = cinch_corpus::fill(template, &[("methods", &methods)]);
        if let Some(ir) = run_demand(&instances, "", &entry, "") {
            assert!(ir
                .lines()
                .any(|line| line.contains("call ") && line.contains(".forward$dict")));
            assert_specialized_loop(&ir);
        }
    }
}

#[test]
fn unused_methods_cannot_exhaust_the_program_budget_on_unrelated_callees() {
    // Eight keys for each of twelve other functions fill all 96 slots.
    // None of these methods calls loop, so its per-callee budget is free.
    let instances = numbered("demand_2", 0..=16);
    let background = cinch_corpus::fill(
        cinch_corpus::source("dict_specialization", "demand_10"),
        &[
            ("callees", &numbered("demand_8", 0..12)),
            ("methods", &numbered("demand_9", 0..8)),
        ],
    );
    let entry = cinch_corpus::source("dict_specialization", "demand_6");
    if let Some(ir) = run_demand(&instances, &background, entry, "") {
        assert_specialized_loop(&ir);
    }
}

#[test]
fn a_full_budget_still_reuses_existing_workers_and_falls_back_for_new_keys() {
    let instances = numbered("demand_2", 0..9);
    let entry = cinch_corpus::source("dict_specialization", "demand_7");
    let Some(ir) = run_demand(&instances, "", entry, "") else {
        return;
    };
    let live = ir
        .split("\ndefine ")
        .find(|f| {
            f.lines()
                .next()
                .is_some_and(|line| line.contains(".live\"("))
        })
        .expect("noinline live caller")
        .split("\n}")
        .next()
        .unwrap();
    let calls: Vec<_> = live
        .lines()
        .filter(|line| line.contains("call ") && line.contains(".loop"))
        .collect();
    assert_eq!(calls.len(), 10, "{calls:?}");
    // Online PE may append its own suffix. Count dictionary workers only.
    let workers: Vec<_> = calls
        .iter()
        .filter_map(|line| {
            let (_, suffix) = line.split_once(".loop$dict")?;
            Some(suffix.split(|c: char| !c.is_ascii_digit()).next().unwrap())
        })
        .collect();
    assert_eq!(workers.len(), 9, "{calls:?}");
    assert_eq!(
        workers
            .iter()
            .collect::<std::collections::HashSet<_>>()
            .len(),
        8
    );
    assert_eq!(workers.first(), workers.last());
    assert!(
        calls[8].contains(".loop.r"),
        "missing generic fallback: {calls:?}"
    );
}

#[path = "common/separate_provider.rs"]
mod separate_provider;

fn run_import(case: &str, provider: &str, release: bool) -> Option<String> {
    let entry = cinch_corpus::source("dict_specialization", case);
    let files = cinch_corpus::project_files("dict_specialization", entry);
    let dir = common::project(case, &files);
    if release {
        separate_provider::build_with_client_flags(&dir, provider, &["--release"]);
    } else {
        separate_provider::build(&dir, provider);
    }
    let output = std::process::Command::new(dir.join("program"))
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_RC_DEBUG", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(42), "{case}: {stderr}");
    assert!(stderr.contains("leaked=0"), "{case}: {stderr}");
    let ir = external_frontend::configured()
        .unwrap()
        .map(|_| std::fs::read_to_string(dir.join("program.ll")).unwrap());
    common::cleanup(&dir);
    ir
}

#[test]
fn nested_client_instances_specialize_an_imported_recursive_worker() {
    if let Some(ir) = run_import("imported_stepper", "Stepper.cinch", true) {
        let marker = "run$2dsteps$dict";
        assert!(ir
            .lines()
            .any(|line| line.contains("call ") && line.contains(marker)));
        let body = ir
            .split("\ndefine ")
            .find(|f| f.lines().next().is_some_and(|line| line.contains(marker)))
            .expect("client-local specialized worker");
        assert!(!body.contains("@__apply"), "indirect dispatch in {body}");
    }
}

#[test]
fn scoped_self_call_owns_the_fresh_tail_argument_after_fusion() {
    // Module lowering keeps the elaborated call prefix until RuntimeIr.
    // In whole-program lowering PE can expose the edge before ANF instead.
    run_import("scoped_tail", "Queue.cinch", false);
}
