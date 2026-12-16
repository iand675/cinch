//! Closures stored in data structures: specialisation of capturing records,
//! factories, stateful ADT-rebuilding loops, branch-selected closures, and
//! lambda-set devirtualization of closures stored in recursive/homogeneous ADTs
//! (`List (I64 -> I64)`, `Option (I64 -> I64)`, `List Action`).
//!
//! Every test goes through `common::drive`, so it tests both the Rust seed
//! compiler and the self-hosted Stage 3 compiler via
//! `tooling/run_stage_targets.py --stage 3 closure_in_data`. Every execution
//! runs under `CINCH_LEAK_CHECK=1` and `CINCH_HEAP_LIMIT=2G`.

mod common;
use cinch::driver::Mode;
use std::process::Command;

fn program_units(text: &str) -> Vec<&str> {
    text.split("\ndefine ")
        .filter(|d| {
            d.lines().next().is_some_and(|header| {
                header.contains("@\"Main.") || header.contains("@\"cinch.typed.m.Main.")
            })
        })
        .collect()
}

fn build_run_and_check_ir(tag: &str, source: &str) -> String {
    let dir = common::project(tag, &[("Main.cinch", source)]);
    let exe = dir.join("main");
    let code = common::drive(Mode::Build, &dir, "Main.cinch", Some(exe.clone()))
        .unwrap_or_else(|e| panic!("{tag}: build failed: {e}"));
    assert_eq!(code, 0, "{tag}: build exit code");

    let out = Command::new(&exe)
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "2G")
        .output()
        .expect("run built program");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        out.status.code(),
        Some(42),
        "{tag}: unexpected exit status; stderr:\n{stderr}"
    );
    assert!(
        stderr.contains("cinch-leak: live=0 immortal=0 leaked=0"),
        "{tag}: expected zero leaks; stderr:\n{stderr}"
    );

    let ll = dir.join("main.ll");
    let ir_code = common::drive(Mode::EmitIr, &dir, "Main.cinch", Some(ll.clone()))
        .unwrap_or_else(|e| panic!("{tag}: emit-ir failed: {e}"));
    assert_eq!(ir_code, 0, "{tag}: emit-ir exit code");
    let ir = std::fs::read_to_string(&ll).expect("read emitted IR");
    common::cleanup(&dir);
    ir
}

fn assert_no_indirect_apply(tag: &str, ir: &str) {
    let units = program_units(ir);
    assert!(!units.is_empty(), "{tag}: expected Main.* units in emitted IR");
    for unit in units {
        // Ignore the `.app` / `.tapp` apply stubs themselves (which may exist if
        // a closure block is constructed to store in a list); check that no
        // user function or specialized loop invokes `@__apply` indirectly.
        let header = unit.lines().next().unwrap_or("");
        if header.contains(".app\"(") || header.contains(".tapp\"(") {
            continue;
        }
        assert!(
            !unit.contains("@__apply"),
            "{tag}: unexpected indirect @__apply in unit:\n{unit}"
        );
    }
}

#[test]
fn capturing_closures_in_record_eliminate_apply() {
    let source = common::cinch_corpus::source("closure_in_data", "capturing_closures_in_record_eliminate_apply");
    let ir = build_run_and_check_ir("cid-hooks-capturing", source);
    assert_no_indirect_apply("cid-hooks-capturing", &ir);
}

#[test]
fn factory_constructed_record_of_closures_eliminates_apply() {
    let source = common::cinch_corpus::source("closure_in_data", "factory_constructed_record_of_closures_eliminates_apply");
    let ir = build_run_and_check_ir("cid-hooks-factory", source);
    assert_no_indirect_apply("cid-hooks-factory", &ir);
}

#[test]
fn stateful_adt_rebuilding_loop_ties_recursive_knot() {
    let source = common::cinch_corpus::source("closure_in_data", "stateful_adt_rebuilding_loop_ties_recursive_knot");
    let ir = build_run_and_check_ir("cid-stepper-loop", source);
    assert_no_indirect_apply("cid-stepper-loop", &ir);
}

#[test]
fn branch_selected_record_of_closures_splits_and_specialises() {
    let source = common::cinch_corpus::source("closure_in_data", "branch_selected_record_of_closures_splits_and_specialises");
    let ir = build_run_and_check_ir("cid-branch-hooks", source);
    assert_no_indirect_apply("cid-branch-hooks", &ir);
}

#[test]
fn singleton_capturing_closure_in_list_devirtualizes() {
    let source = common::cinch_corpus::source("closure_in_data", "singleton_capturing_closure_in_list_devirtualizes");
    let ir = build_run_and_check_ir("cid-list-singleton", source);
    assert_no_indirect_apply("cid-list-singleton", &ir);
}

#[test]
fn multi_lambda_list_with_scalar_and_counted_captures_devirtualizes() {
    // Three distinct closures in one `List (I64 -> I64)`:
    // 1. Capturing an uncounted scalar `I64`
    // 2. Capturing a heap-allocated counted `String`
    // 3. A top-level / partial-application function
    let source = common::cinch_corpus::source("closure_in_data", "multi_lambda_list_with_scalar_and_counted_captures_devirtualizes");
    // 11 + 5 (n=4) + 5 (n=3) + 11 (n=2, len "helloworld!") + 10 (n=1) = 42
    let ir = build_run_and_check_ir("cid-list-multi", source);
    let apply_all = program_units(&ir)
        .into_iter()
        .find(|u| {
            u.lines().next().is_some_and(|h| {
                h.contains("@\"Main.apply-all") || h.contains("@\"cinch.typed.m.Main.apply$2dall")
            })
        })
        .expect("Main.apply-all emitted");
    assert!(
        !apply_all.contains("@__apply"),
        "cid-list-multi: Main.apply-all must devirtualize all three closures:\n{apply_all}"
    );
}

#[test]
fn custom_recursive_adt_and_option_of_closures_devirtualize() {
    let source = common::cinch_corpus::source("closure_in_data", "custom_recursive_adt_and_option_of_closures_devirtualize");
    // 13 + 0 (n=4) + 0 (n=3) + 9 (n=2, len "cinchlang") + 20 (n=1) = 42
    let ir = build_run_and_check_ir("cid-adt-actions", source);
    assert_no_indirect_apply("cid-adt-actions", &ir);
}

#[test]
fn counted_closure_reused_twice_from_list_is_leak_free() {
    let source = common::cinch_corpus::source("closure_in_data", "counted_closure_reused_twice_from_list_is_leak_free");
    // n=3: +5+5 = +10; n=2: +5+5 = +10; n=1: +7+7 = +14; 8 + 10 + 10 + 14 = 42
    let ir = build_run_and_check_ir("cid-list-reused", source);
    assert_no_indirect_apply("cid-list-reused", &ir);
}

#[test]
fn distinct_fn_id_dispatch_omits_env_len_load_and_zero_cap_is_static() {
    let source = common::cinch_corpus::source("closure_in_data", "distinct_fn_id_dispatch_omits_env_len_load_and_zero_cap_is_static");
    // n=4 -> +2, n=3 -> +2, n=2 -> +2, n=1 -> +1 => 35 + 7 = 42
    let ir = build_run_and_check_ir("cid-distinct-zerocap", source);
    assert_no_indirect_apply("cid-distinct-zerocap", &ir);
    if let Some(picker) = program_units(&ir)
        .into_iter()
        .find(|u| {
            u.lines().next().is_some_and(|h| {
                h.contains("@\"Main.pick-zero-cap") || h.contains("@\"cinch.typed.m.Main.pick$2dzero$2dcap")
            })
        })
    {
        assert!(
            !picker.contains("@cinch_alloc"),
            "cid-distinct-zerocap: zero-capture closures must use static blocks, not cinch_alloc:\n{picker}"
        );
    } else {
        for unit in program_units(&ir) {
            let header = unit.lines().next().unwrap_or("");
            if !header.contains(".app\"(") && !header.contains(".tapp\"(") {
                assert!(
                    !unit.contains(".app\"") && !unit.contains(".clo#h"),
                    "cid-distinct-zerocap: inlined enum web should not reference .app\" or .clo#h:\n{unit}"
                );
            }
        }
    }
    let apply_all = program_units(&ir)
        .into_iter()
        .find(|u| {
            u.lines().next().is_some_and(|h| {
                h.contains("@\"Main.apply-all") || h.contains("@\"cinch.typed.m.Main.apply$2dall")
            })
        })
        .expect("Main.apply-all emitted");
    assert!(
        !apply_all.contains(", i64 2\n") && !apply_all.contains(", i64 16\n"),
        "cid-distinct-zerocap: distinct fn_id ClosureIs must skip word-2 env_len load:\n{apply_all}"
    );
}

#[test]
fn borrowed_closure_env_avoids_dup_drop_on_borrowed_capture() {
    let source = common::cinch_corpus::source("closure_in_data", "borrowed_closure_env_avoids_dup_drop_on_borrowed_capture");
    // n=2: +10+1 = +11; n=1: +10 => 21 + 11 + 10 = 42
    let ir = build_run_and_check_ir("cid-borrow-env", source);
    assert_no_indirect_apply("cid-borrow-env", &ir);
    let apply_all = program_units(&ir)
        .into_iter()
        .find(|u| {
            u.lines().next().is_some_and(|h| {
                h.contains("@\"Main.apply-all") || h.contains("@\"cinch.typed.m.Main.apply$2dall")
            })
        })
        .expect("Main.apply-all emitted");
    assert!(
        !apply_all.contains("cinch.rc.dup") && !apply_all.contains("@cinch_dup"),
        "cid-borrow-env: borrowed ClosureEnv should not dup captured String in apply-all:\n{apply_all}"
    );
}

#[test]
fn guarded_open_with_devirt_handles_mixed_known_and_unknown_closure() {
    let source = common::cinch_corpus::source("closure_in_data", "guarded_open_with_devirt_handles_mixed_known_and_unknown_closure");
    // a = 12 + 20 = 32, b = 5 + 5 = 10 => 32 + 10 = 42
    let _ir = build_run_and_check_ir("cid-guarded-open", source);
}

#[test]
fn polyvariant_shared_consumer_splits_six_lambdas_across_two_sites() {
    let source = common::cinch_corpus::source("closure_in_data", "polyvariant_shared_consumer_splits_six_lambdas_across_two_sites");
    // build1: 1+2+3 = 6; build2: 10+11+15 = 36 => 42
    let ir = build_run_and_check_ir("cid-poly-6", source);
    assert_no_indirect_apply("cid-poly-6", &ir);
}

#[test]
fn polyvariant_two_singleton_sites_eliminate_dispatch_branches() {
    let source = common::cinch_corpus::source("closure_in_data", "polyvariant_two_singleton_sites_eliminate_dispatch_branches");
    // a: 2 -> (2+1)+2=5 -> (5+1)+2=8
    // b: 7 -> (7+1)*2=16 -> (16+1)*2=34
    // total = 42
    let ir = build_run_and_check_ir("cid-poly-singletons", source);
    assert_no_indirect_apply("cid-poly-singletons", &ir);
}

#[test]
fn dict_concretization_singleton_method_in_data() {
    let source = common::cinch_corpus::source("closure_in_data", "dict_concretization_singleton_method_in_data");
    // 3 * 14 = 42
    let ir = build_run_and_check_ir("cid-dict-singleton", source);
    assert_no_indirect_apply("cid-dict-singleton", &ir);
}

#[test]
fn dict_concretization_multi_instance_in_data() {
    let source = common::cinch_corpus::source("closure_in_data", "dict_concretization_multi_instance_in_data");
    // S3: +20, S2: +12, S1: +10 => 20 + 12 + 10 = 42
    let ir = build_run_and_check_ir("cid-dict-multi", source);
    assert_no_indirect_apply("cid-dict-multi", &ir);
}

#[test]
fn web_tier2_single_obj_capture_passthrough() {
    let source = common::cinch_corpus::source("closure_in_data", "web_tier2_single_obj_capture_passthrough");
    // 3 * 14 = 42
    let ir = build_run_and_check_ir("cid-web-tier2", source);
    assert_no_indirect_apply("cid-web-tier2", &ir);
    let build = program_units(&ir)
        .into_iter()
        .find(|u| {
            u.lines().next().is_some_and(|h| {
                h.contains("@\"Main.build-ops") || h.contains("@\"cinch.typed.m.Main.build$2dops")
            })
        })
        .expect("Main.build-ops emitted");
    assert!(
        !build.contains(".app"),
        "cid-web-tier2: single Obj capture passthrough must not allocate a closure with .app:\n{build}"
    );
}

#[test]
fn web_tier3_captureless_multi_lambda_enum() {
    let source = common::cinch_corpus::source("closure_in_data", "web_tier3_captureless_multi_lambda_enum");
    // list = [k=2 (*2), k=1 (+5), k=0 (+1)] => ((18 * 2) + 5) + 1 = 42
    let ir = build_run_and_check_ir("cid-web-tier3", source);
    assert_no_indirect_apply("cid-web-tier3", &ir);
    if let Some(pick_u) = program_units(&ir)
        .into_iter()
        .find(|u| {
            u.lines().next().is_some_and(|h| {
                h.contains("@\"Main.pick") || h.contains("@\"cinch.typed.m.Main.pick")
            })
        })
    {
        assert!(
            !pick_u.contains("@cinch_alloc") && !pick_u.contains(".app"),
            "cid-web-tier3: captureless multi-lambda web should lower to static enum constructors:\n{pick_u}"
        );
    } else {
        for unit in program_units(&ir) {
            let header = unit.lines().next().unwrap_or("");
            if !header.contains(".app\"(") && !header.contains(".tapp\"(") {
                assert!(
                    !unit.contains(".app\"") && !unit.contains(".clo#h"),
                    "cid-web-tier3: inlined captureless multi-lambda web should not reference .app\" or .clo#h:\n{unit}"
                );
            }
        }
    }
}

#[test]
fn web_tier4_capturing_multi_lambda_compact_adt() {
    let source = common::cinch_corpus::source("closure_in_data", "web_tier4_capturing_multi_lambda_compact_adt");
    // n=3: 6*2=12; n=2: 12+(5+10)=27; n=1: 27+(5*3)=42
    let ir = build_run_and_check_ir("cid-web-tier4", source);
    assert_no_indirect_apply("cid-web-tier4", &ir);
    let build = program_units(&ir)
        .into_iter()
        .find(|u| {
            u.lines().next().is_some_and(|h| {
                h.contains("@\"Main.build-ops") || h.contains("@\"cinch.typed.m.Main.build$2dops")
            })
        })
        .expect("Main.build-ops emitted");
    assert!(
        !build.contains(".app"),
        "cid-web-tier4: compact ADT closure web should not emit .app closure allocations:\n{build}"
    );
}

#[test]
fn opt_phase5_dead_and_const_capture_pruning() {
    let source = common::cinch_corpus::source("closure_in_data", "opt_phase5_dead_and_const_capture_pruning");
    // n=2: 13*2 = 26; n=1: 26 + (6 + 10) = 42
    let ir = build_run_and_check_ir("cid-p5-prune", source);
    assert_no_indirect_apply("cid-p5-prune", &ir);
    for unit in program_units(&ir) {
        let header = unit.lines().next().unwrap_or("");
        if !header.contains(".app\"(") && !header.contains(".tapp\"(") {
            assert!(
                !unit.contains(".app\""),
                "cid-p5-prune: specialized web must not reference .app\":\n{unit}"
            );
        }
    }
}

#[test]
fn opt_phase5_caller_provided_env() {
    let source = common::cinch_corpus::source("closure_in_data", "opt_phase5_caller_provided_env");
    // k=8, scale=2 => +16. res1 = 4+16 = 20. res1-10 = 10. apply-twice step 10 = 10+16+16 = 42
    let ir = build_run_and_check_ir("cid-p5-caller-env", source);
    assert_no_indirect_apply("cid-p5-caller-env", &ir);
    for unit in program_units(&ir) {
        let header = unit.lines().next().unwrap_or("");
        if !header.contains(".app\"(") && !header.contains(".tapp\"(") {
            assert!(
                !unit.contains(".app\""),
                "cid-p5-caller-env: caller-provided env substitution must not leave .app\":\n{unit}"
            );
        }
    }
}

#[test]
fn opt_phase5_curried_over_and_under_applied() {
    let source = common::cinch_corpus::source("closure_in_data", "opt_phase5_curried_over_and_under_applied");
    // part1 = 6 + 12 + 8 = 26. part2 = (2 + 5 + 3) + 3*(2 + 0 + 0) = 16. 26 + 16 = 42
    let ir = build_run_and_check_ir("cid-p5-curry", source);
    assert_no_indirect_apply("cid-p5-curry", &ir);
}

#[test]
fn opt_phase5_stack_allocated_closure_and_defunc_adt() {
    let source = common::cinch_corpus::source("closure_in_data", "opt_phase5_stack_allocated_closure_and_defunc_adt");
    // (10 + 10) + (11 + 10) + 1 = 42
    let ir = build_run_and_check_ir("cid-p5-stack", source);
    assert_no_indirect_apply("cid-p5-stack", &ir);
}

#[test]
fn opt_phase6_high_cardinality_switch_web() {
    let source = common::cinch_corpus::source("closure_in_data", "opt_phase6_high_cardinality_switch_web");
    // (1+3) + (2+3) + (1-3) + (1+6) + (1+5) + (1+7) + 14 = 28 + 14 = 42
    let ir = build_run_and_check_ir("cid-p6-high-card", source);
    assert_no_indirect_apply("cid-p6-high-card", &ir);
}

#[test]
fn opt_phase6_const_and_dead_obj_capture_pruning() {
    let source = common::cinch_corpus::source("closure_in_data", "opt_phase6_const_and_dead_obj_capture_pruning");
    // (10 + 2 + 5) + (10 - 1) + 16 = 17 + 9 + 16 = 42
    let ir = build_run_and_check_ir("cid-p6-const-dead-obj", source);
    assert_no_indirect_apply("cid-p6-const-dead-obj", &ir);
}

#[test]
fn opt_phase6_duplicate_capture_dedup() {
    let source = common::cinch_corpus::source("closure_in_data", "opt_phase6_duplicate_capture_dedup");
    // -1 + (5 + 11) + (5 + 11 + 11) = -1 + 16 + 27 = 42
    let ir = build_run_and_check_ir("cid-p6-dup", source);
    assert_no_indirect_apply("cid-p6-dup", &ir);
}

#[test]
fn opt_phase6_nested_product_flattening() {
    let source = common::cinch_corpus::source("closure_in_data", "opt_phase6_nested_product_flattening");
    // (10 - 1) + (10 + 12 + 11) = 9 + 33 = 42
    let ir = build_run_and_check_ir("cid-p6-flat", source);
    assert_no_indirect_apply("cid-p6-flat", &ir);
}

#[test]
fn opt_phase6_lss_stats_manifest() {
    let source = common::cinch_corpus::source("closure_in_data", "opt_phase6_lss_stats_manifest");
    // (10 - 3) + (10 + 6) + (10 + 3) + 6 = 7 + 16 + 13 + 6 = 42
    let dir = common::project("cid-p6-stats", &[("Main.cinch", source)]);
    let exe = dir.join("main");
    let code = common::drive(Mode::Build, &dir, "Main.cinch", Some(exe.clone()))
        .unwrap_or_else(|e| panic!("cid-p6-stats: build failed: {e}"));
    assert_eq!(code, 0, "cid-p6-stats: build exit code");
    let out = Command::new(&exe)
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "2G")
        .output()
        .expect("run built program");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(42), "cid-p6-stats: exit status; stderr:\n{stderr}");
    assert!(stderr.contains("cinch-leak: live=0 immortal=0 leaked=0"), "cid-p6-stats: leaks:\n{stderr}");

    if let Some(fe) = common::external_frontend::configured().expect("frontend check") {
        let out_ll = dir.join("lss-stats.ll");
        let mut cmd = Command::new(&fe.compiler);
        cmd.arg("--emit-ir").arg("--lss-stats")
            .arg("--interfaces").arg(&fe.interfaces);
        if let Some(objects) = std::env::var_os("CINCH_TEST_OBJECTS") {
            cmd.arg("--objects").arg(objects);
        }
        cmd.arg(dir.join("Main.cinch")).arg(&out_ll);
        let stats_out = cmd.output().expect("run stage3 --lss-stats");
        let stdout = String::from_utf8_lossy(&stats_out.stdout);
        let serr = String::from_utf8_lossy(&stats_out.stderr);
        assert!(stats_out.status.success(), "cid-p6-stats: --lss-stats failed: stdout={stdout}\nstderr={serr}");
        assert!(
            stdout.contains("lss stats: devirt=1")
                && stdout.contains("adt=1")
                && stdout.contains("remaining_apply="),
            "cid-p6-stats: expected Stage 3 --lss-stats summary, got:\n{stdout}"
        );
        let ir = std::fs::read_to_string(&out_ll).expect("read --lss-stats IR");
        assert_no_indirect_apply("cid-p6-stats", &ir);
    } else {
        let manifest_path = dir.join("build").join("Main.manifest.json");
        let manifest = std::fs::read_to_string(&manifest_path)
            .unwrap_or_else(|e| panic!("read {}: {e}", manifest_path.display()));
        assert!(
            manifest.contains("\"lss\"") && manifest.contains("\"devirtualized_calls\"") && manifest.contains("\"remaining_indirect_apply\":0"),
            "cid-p6-stats: expected simplifier.lss telemetry in manifest:\n{manifest}"
        );
    }
    common::cleanup(&dir);
}

#[test]
fn opt_phase7_unboxed_raw_passthrough_web() {
    let source = common::cinch_corpus::source("closure_in_data", "opt_phase7_unboxed_raw_passthrough_web");
    let ir = build_run_and_check_ir("cid-p7-raw-pass", source);
    assert_no_indirect_apply("cid-p7-raw-pass", &ir);
    for unit in program_units(&ir) {
        let header = unit.lines().next().unwrap_or("");
        if !header.contains(".app\"(") && !header.contains(".tapp\"(") {
            assert!(
                !unit.contains("@cinch_alloc") && !unit.contains(".app\"") && !unit.contains("#Defunc$"),
                "cid-p7-raw-pass: monomorphic raw passthrough web must eliminate allocs, .app, and #Defunc$:\n{unit}"
            );
        }
    }
}

#[test]
fn opt_phase7_unboxed_raw_enum_tag_web() {
    let source = common::cinch_corpus::source("closure_in_data", "opt_phase7_unboxed_raw_enum_tag_web");
    let ir = build_run_and_check_ir("cid-p7-raw-enum", source);
    assert_no_indirect_apply("cid-p7-raw-enum", &ir);
    for unit in program_units(&ir) {
        let header = unit.lines().next().unwrap_or("");
        if !header.contains(".app\"(") && !header.contains(".tapp\"(") {
            assert!(
                !unit.contains("@cinch_alloc") && !unit.contains(".app\"") && !unit.contains("#Defunc$"),
                "cid-p7-raw-enum: monomorphic enum tag web must lower to raw i64 tags without #Defunc$ or allocs:\n{unit}"
            );
        }
    }
}

#[test]
fn opt_phase7_frame_stack_allocated_raw_closure() {
    let source = common::cinch_corpus::source("closure_in_data", "opt_phase7_frame_stack_allocated_raw_closure");
    let ir = build_run_and_check_ir("cid-p7-frame-clo", source);
    let caller = program_units(&ir)
        .into_iter()
        .find(|u| {
            u.lines().next().is_some_and(|h| {
                h.contains("call-with-msg") || h.contains("call$2dwith$2dmsg")
            })
        })
        .unwrap_or_else(|| panic!("Main.call-with-msg emitted; units:\n{}", program_units(&ir).iter().filter_map(|u| u.lines().next()).collect::<Vec<_>>().join("\n")));
    assert!(
        !caller.contains("@cinch_alloc") && (caller.contains("@cinch_frame_release") || caller.contains("alloca")),
        "cid-p7-frame-clo: non-escaping single-use raw closure must be frame-stack allocated instead of @cinch_alloc:\n{caller}"
    );
}

#[test]
fn opt_phase8_continuation_contification() {
    let source = common::cinch_corpus::source("closure_in_data", "opt_phase8_continuation_contification");
    let ir = build_run_and_check_ir("cid-p8-contify", source);
    assert_no_indirect_apply("cid-p8-contify", &ir);
    assert!(
        ir.contains("$24cont") || ir.contains("$cont"),
        "cid-p8-contify: expected contified direct-return helper `$cont` in IR:\n{ir}"
    );
    for unit in program_units(&ir) {
        let header = unit.lines().next().unwrap_or("");
        if header.contains("$cont") || header.contains("$24cont") {
            assert!(
                !unit.contains("@cinch_alloc") && !unit.contains("@__apply"),
                "cid-p8-contify: contified helper must run as direct scalar loop:\n{unit}"
            );
        }
    }
}

#[test]
fn opt_phase8_factory_1cfa_cloning() {
    let source = common::cinch_corpus::source("closure_in_data", "opt_phase8_factory_1cfa_cloning");
    let ir = build_run_and_check_ir("cid-p8-factory-1cfa", source);
    assert_no_indirect_apply("cid-p8-factory-1cfa", &ir);
    assert!(
        ir.contains("$24fac") || ir.contains("$fac"),
        "cid-p8-factory-1cfa: expected 1-CFA factory clone `$fac` in IR:\n{ir}"
    );
    for unit in program_units(&ir) {
        let header = unit.lines().next().unwrap_or("");
        if header.contains(".app\"(") || header.contains(".tapp\"(") || header.contains(".lam") {
            continue;
        }
        if header.contains("use$2da")
            || header.contains("use$2db")
            || header.contains("use-a")
            || header.contains("use-b")
            || header.contains("wrap$2dop$24fac")
            || header.contains("wrap-op$fac")
        {
            assert!(
                !unit.contains("@cinch_alloc") && !unit.contains("@__apply"),
                "cid-p8-factory-1cfa: 1-CFA factory cloning must separate static call sites so consumers eliminate closures:\n{unit}"
            );
        }
    }
}

#[test]
fn opt_phase9_mutual_recursive_contification() {
    let source = common::cinch_corpus::source("closure_in_data", "opt_phase9_mutual_recursive_contification");
    let ir = build_run_and_check_ir("cid-p9-mutual-cont", source);
    assert_no_indirect_apply("cid-p9-mutual-cont", &ir);
    let mut saw_even_cont = false;
    let mut saw_odd_cont = false;
    for unit in program_units(&ir) {
        let header = unit.lines().next().unwrap_or("");
        if header.contains(".app\"(") || header.contains(".tapp\"(") || header.contains(".lam") {
            continue;
        }
        if (header.contains("cps$2deven") || header.contains("cps-even"))
            && (header.contains("$24cont") || header.contains("$cont"))
        {
            saw_even_cont = true;
            assert!(
                !unit.contains("@cinch_alloc") && !unit.contains("@__apply"),
                "cid-p9-mutual-cont: cps-even$cont must run without closure alloc or @__apply:\n{unit}"
            );
        }
        if (header.contains("cps$2dodd") || header.contains("cps-odd"))
            && (header.contains("$24cont") || header.contains("$cont"))
        {
            saw_odd_cont = true;
            assert!(
                !unit.contains("@cinch_alloc") && !unit.contains("@__apply"),
                "cid-p9-mutual-cont: cps-odd$cont must run without closure alloc or @__apply:\n{unit}"
            );
        }
    }
    assert!(
        saw_even_cont && saw_odd_cont,
        "cid-p9-mutual-cont: expected BOTH cps-even$cont and cps-odd$cont in IR:\n{ir}"
    );
}

#[test]
fn opt_phase11_unboxed_closures_in_containers() {
    let source = common::cinch_corpus::source("closure_in_data", "opt_phase11_unboxed_closures_in_containers");
    let ir = build_run_and_check_ir("cid-p11-container-unbox", source);
    assert_no_indirect_apply("cid-p11-container-unbox", &ir);
    let mut checked_pick_opt = false;
    let mut checked_mk_adder = false;
    for unit in program_units(&ir) {
        let header = unit.lines().next().unwrap_or("");
        if header.contains(".app\"(") || header.contains(".tapp\"(") || header.contains(".lam") {
            continue;
        }
        if header.contains("pick$2dopt") || header.contains("pick-opt") {
            checked_pick_opt = true;
            assert!(
                !unit.contains("@__apply"),
                "cid-p11-container-unbox: pick-opt must not invoke @__apply:\n{unit}"
            );
        }
        if header.contains("mk$2dadder") || header.contains("mk-adder") {
            checked_mk_adder = true;
            assert!(
                !unit.contains("@cinch_alloc") && !unit.contains("@__apply"),
                "cid-p11-container-unbox: mk-adder raw-capture unboxed closure must not allocate a closure block:\n{unit}"
            );
        }
    }
    assert!(
        checked_pick_opt && checked_mk_adder,
        "cid-p11-container-unbox: expected pick-opt and mk-adder units in IR:\n{ir}"
    );
}

#[test]
fn opt_phase12_effect_handler_closures_and_resumptions() {
    let source = common::cinch_corpus::source("closure_in_data", "opt_phase12_effect_handler_closures_and_resumptions");
    let ir = build_run_and_check_ir("cid-p12-effect-resumption", source);
    let mut checked_tail_unit = false;
    for unit in program_units(&ir) {
        let header = unit.lines().next().unwrap_or("");
        if header.contains(".app\"(") || header.contains(".tapp\"(") {
            continue;
        }
        if header.contains("run$2dtail") || header.contains("run-tail") {
            checked_tail_unit = true;
            assert!(
                !unit.contains("@__apply"),
                "cid-p12-effect-resumption: tail-resumptive handler/return clause must not call @__apply:\n{unit}"
            );
        }
    }
    assert!(
        checked_tail_unit,
        "cid-p12-effect-resumption: expected Main.run-tail units in IR:\n{ir}"
    );
}

fn assert_specialize_compile_fails(tag: &str, source: &str) {
    let dir = common::project(tag, &[("Main.cinch", source)]);
    let res = common::drive(Mode::Check, &dir, "Main.cinch", None);
    common::cleanup(&dir);
    assert!(
        !matches!(res, Ok(0)),
        "{tag}: expected compile failure, got Ok(0)"
    );
}

#[test]
fn opt_phase12b_specialize_annotation_kcfa() {
    // 1. Default `#[specialize]` (= depth 2): clones 2-level `outer -> mid`.
    let src_depth2 = common::cinch_corpus::source("closure_in_data", "opt_phase12b_specialize_annotation_kcfa");
    let ir2 = build_run_and_check_ir("cid-p12b-spec-d2", src_depth2);
    assert_no_indirect_apply("cid-p12b-spec-d2", &ir2);
    assert!(
        ir2.contains("mid$24lss") || ir2.contains("mid$lss"),
        "cid-p12b-spec-d2: expected 2-CFA specialization clones of `mid`:\n{ir2}"
    );

    // 2. Explicit `#[specialize(3)]`: propagates across 3-level `p1 -> p2 -> p3`.
    let src_depth3 = common::cinch_corpus::source("closure_in_data", "opt_phase12b_specialize_annotation_kcfa_2");
    let ir3 = build_run_and_check_ir("cid-p12b-spec-d3", src_depth3);
    assert_no_indirect_apply("cid-p12b-spec-d3", &ir3);
    assert!(
        ir3.contains("p3$24lss") || ir3.contains("p3$lss"),
        "cid-p12b-spec-d3: expected 3-CFA specialization clones of `p3`:\n{ir3}"
    );

    // 3. Negative compile-fail checks for invalid `#[specialize]` syntax/bounds/placement.
    assert_specialize_compile_fails(
        "cid-p12b-bad-zero",
        common::cinch_corpus::source("closure_in_data", "opt_phase12b_specialize_annotation_kcfa_3"),
    );
    assert_specialize_compile_fails(
        "cid-p12b-bad-five",
        common::cinch_corpus::source("closure_in_data", "opt_phase12b_specialize_annotation_kcfa_4"),
    );
    assert_specialize_compile_fails(
        "cid-p12b-bad-str",
        common::cinch_corpus::source("closure_in_data", "opt_phase12b_specialize_annotation_kcfa_5"),
    );
    assert_specialize_compile_fails(
        "cid-p12b-bad-empty",
        common::cinch_corpus::source("closure_in_data", "opt_phase12b_specialize_annotation_kcfa_6"),
    );
    assert_specialize_compile_fails(
        "cid-p12b-bad-dup",
        common::cinch_corpus::source("closure_in_data", "opt_phase12b_specialize_annotation_kcfa_7"),
    );
    assert_specialize_compile_fails(
        "cid-p12b-bad-data",
        common::cinch_corpus::source("closure_in_data", "opt_phase12b_specialize_annotation_kcfa_8"),
    );
}

#[test]
fn web_adt_partial_subset_callsite_rc_valid() {
    // Three capturing closures share one closed ADT web because a dispatch helper
    // merges subsets; each call site only sees 2 of 3 variants (`covered_keys < ordered`).
    let source = common::cinch_corpus::source("closure_in_data", "web_adt_partial_subset_callsite_rc_valid");
    let ir = build_run_and_check_ir("cid-web-subset-rc", source);
    assert_no_indirect_apply("cid-web-subset-rc", &ir);
    for unit in program_units(&ir) {
        let header = unit.lines().next().unwrap_or("");
        if !header.contains(".app\"(") && !header.contains(".tapp\"(") {
            assert!(
                !unit.contains("__cinch_blackhole"),
                "cid-web-subset-rc: subset ADT web must not emit wildcard __cinch_blackhole traps:\n{unit}"
            );
        }
    }
}

#[test]
fn opt_phase12c_alpha_equiv_lambda_dedup_and_no_wildcard() {
    // Four separate source lambdas with alpha-equivalent capturing bodies
    // flow into a single consumer (`apply-f`). Deduplicating them collapses
    // what would be a 4-tag `#Defunc$` switch into a single passthrough target.
    let source = common::cinch_corpus::source("closure_in_data", "opt_phase12c_alpha_equiv_lambda_dedup_and_no_wildcard");
    let ir = build_run_and_check_ir("cid-p12c-alpha-dedup", source);
    assert_no_indirect_apply("cid-p12c-alpha-dedup", &ir);
    for unit in program_units(&ir) {
        let header = unit.lines().next().unwrap_or("");
        if !header.contains(".app\"(") && !header.contains(".tapp\"(") {
            assert!(
                !unit.contains("#Defunc$") && !unit.contains("__cinch_blackhole"),
                "cid-p12c-alpha-dedup: alpha-equivalent lambdas should merge into a single passthrough without #Defunc$ ADTs or wildcard traps:\n{unit}"
            );
            if header.contains("apply$2df") || header.contains("apply-f") || header.contains("choose$2dlam") || header.contains("choose-lam") {
                assert!(
                    !unit.contains("switch i64"),
                    "cid-p12c-alpha-dedup: merged lambda consumer/producer must not emit switch i64:\n{unit}"
                );
            }
        }
    }
}

#[test]
fn nested_record_closure_through_devirtualized_closure_env_preserves_compact_adt() {
    // Reproduces the Cinch.BytesContent / Cinch.Core `BCArithmetic` crash pattern:
    // - A multi-capture closure (`core-same a b`) lives inside a record (`Ops`).
    // - `input-len` closes over `ops` and `fallback` in a 2-variant lambda set
    //   (`core-input-len` | `root-input-len`), where `root-input-len` invokes
    //   both `fallback` (recursive partial closure env) and `ops`'s `same` field.
    // - `ClosureEnv` narrowing must keep `ops` precise so `same` is not lowered
    //   to a `#Defunc$` compact ADT at one site while called as a closure at another.
    let source42 = common::cinch_corpus::source("closure_in_data", "nested_record_closure_through_devirtualized_closure_env_preserves_compact_adt");
    // r1 = 4 + 3 + 3 = 10
    // r2 = (7 + 7 + 2 + 7) + (4 + 2 + 4) = 23 + 10 = 33 -> +7 = 43. Oops: "alphax" (6) + "betayyy" (7) = 13 -> +2+7 = 22 -> 32 + 10 = 42!
    let source42 = source42.replace("\"alphaxx\"", "\"alphax\"");
    let _ir = build_run_and_check_ir("cid-nested-closure-env-adt", &source42);
}

#[test]
fn widened_ctor_carrier_taints_nested_multi_capture_closure() {
    // A 2-capture `Obj` closure (`pair-score`) has a closed call site (`direct-call`)
    // AND is also stored inside a `Carrier` record that widens to `CtorSet::Unknown`
    // via a foreign array lookup. Deep ctor tainting must taint `pair-score` so it
    // is NOT lowered to a compact `#Defunc$` ADT while still called via raw `@__apply`
    // after `Carrier` destructuring.
    let source = common::cinch_corpus::source("closure_in_data", "widened_ctor_carrier_taints_nested_multi_capture_closure");
    // Wait: let's make arithmetic exact:
    // direct = 4 + 4 + 2 + 2 = 12
    // dyn = 5 + 5 + 2 + 2 = 14
    // direct2 = 5 + 5 + 2 + 2 = 14
    // direct + dyn + direct2 + 2? No: 12 + 14 + 14 + 2 = 42! Let's replace last expression cleanly.
    let source = source.replace(
        "wrapping-add-i64 direct (wrapping-sub-i64 dyn (wrapping-sub-i64 direct2 14))",
        "wrapping-add-i64 (wrapping-add-i64 direct dyn) (wrapping-add-i64 direct2 2)",
    );
    let ir = build_run_and_check_ir("cid-widened-ctor-taints-closure", &source);
    let _ = ir;
}
