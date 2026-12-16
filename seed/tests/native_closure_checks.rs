//! Returned functions and lambda patterns use ordinary checked result types
//! and the same exhaustive pattern compiler as case/function equations.
use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::Mode;
use std::process::Command;

mod common;

#[test]
fn returned_functions_and_lambda_patterns_check_execute_and_reclaim() {
    std::thread::Builder::new().stack_size(64 * 1024 * 1024).spawn(|| {
        let cases = [
            ("lambda-argument", common::cinch_corpus::source("native_closure_checks", "returned_functions_and_lambda_patterns_check_execute_and_reclaim"), 199),
            ("escaping-capture", common::cinch_corpus::source("native_closure_checks", "returned_functions_and_lambda_patterns_check_execute_and_reclaim_2"), 201),
            ("shared-closure", common::cinch_corpus::source("native_closure_checks", "returned_functions_and_lambda_patterns_check_execute_and_reclaim_3"), 203),
            ("global-function-value", common::cinch_corpus::source("native_closure_checks", "returned_functions_and_lambda_patterns_check_execute_and_reclaim_4"), 205),
            ("partial-function", common::cinch_corpus::source("native_closure_checks", "returned_functions_and_lambda_patterns_check_execute_and_reclaim_5"), 207),
            ("dynamic-partial-application", common::cinch_corpus::source("native_closure_checks", "returned_functions_and_lambda_patterns_check_execute_and_reclaim_6"), 209),
            ("partial-constructor", common::cinch_corpus::source("native_closure_checks", "returned_functions_and_lambda_patterns_check_execute_and_reclaim_7"), 211),
            ("nested-escaping-closures", common::cinch_corpus::source("native_closure_checks", "returned_functions_and_lambda_patterns_check_execute_and_reclaim_8"), 213),
            ("unused-capture", common::cinch_corpus::source("native_closure_checks", "returned_functions_and_lambda_patterns_check_execute_and_reclaim_9"), 215),
            ("shadowed-capture", common::cinch_corpus::source("native_closure_checks", "returned_functions_and_lambda_patterns_check_execute_and_reclaim_10"), 217),
            ("generic-capture-classes", common::cinch_corpus::source("native_closure_checks", "returned_functions_and_lambda_patterns_check_execute_and_reclaim_11"), 219),
            ("higher-order-generic-map", common::cinch_corpus::source("native_closure_checks", "returned_functions_and_lambda_patterns_check_execute_and_reclaim_12"), 221),
            ("borrowed-field-capture", common::cinch_corpus::source("native_closure_checks", "returned_functions_and_lambda_patterns_check_execute_and_reclaim_13"), 223),
            ("closure-constructor-field", common::cinch_corpus::source("native_closure_checks", "returned_functions_and_lambda_patterns_check_execute_and_reclaim_14"), 225),
            ("branch-returned-closure", common::cinch_corpus::source("native_closure_checks", "returned_functions_and_lambda_patterns_check_execute_and_reclaim_15"), 227),
            ("generic-object-capture", common::cinch_corpus::source("native_closure_checks", "returned_functions_and_lambda_patterns_check_execute_and_reclaim_16"), 229),
            ("lambda-tuple-pattern", common::cinch_corpus::source("native_closure_checks", "returned_functions_and_lambda_patterns_check_execute_and_reclaim_17"), 231),
            ("function-captures", common::cinch_corpus::source("native_closure_checks", "returned_functions_and_lambda_patterns_check_execute_and_reclaim_18"), 233),
        ];
        for (index, (name, source, expected)) in cases.iter().enumerate() {
            let dir = std::env::temp_dir().join(format!("cinch_native_closure_{}_{}", std::process::id(), index));
            std::fs::create_dir_all(&dir).unwrap();
            let input = dir.join("Main.cinch");
            std::fs::write(&input, source).unwrap();
            let output = dir.join("artifact");
            let profile = TargetProfile { reclaim: true, rc_debug: true, ..TargetProfile::native() };
            common::drive_with_profile(Mode::Build, StageMode::Refresh, &dir, "Main.cinch", Some(output.clone()), &profile)
                .unwrap_or_else(|error| panic!("{name}: {error}"));
            let ran = Command::new(&output).env("CINCH_HEAP_LIMIT", "32M").env("CINCH_LEAK_CHECK", "1").env("CINCH_RC_DEBUG", "1").output().unwrap();
            let stderr = String::from_utf8_lossy(&ran.stderr);
            assert_eq!(ran.status.code(), Some(*expected), "{name}: {stderr}");
            assert!(stderr.split_whitespace().any(|word| word == "leaked=0"), "{name}: {stderr}");
            println!("{name}: exit{expected}; {stderr}");
        }
        let negatives = [
            common::cinch_corpus::source("native_closure_checks", "returned_functions_and_lambda_patterns_check_execute_and_reclaim_19"),
            common::cinch_corpus::source("native_closure_checks", "returned_functions_and_lambda_patterns_check_execute_and_reclaim_20"),
            common::cinch_corpus::source("native_closure_checks", "returned_functions_and_lambda_patterns_check_execute_and_reclaim_21"),
            common::cinch_corpus::source("native_closure_checks", "returned_functions_and_lambda_patterns_check_execute_and_reclaim_22"),
        ];
        for (index, source) in negatives.iter().enumerate() {
            let dir = std::env::temp_dir().join(format!("cinch_native_closure_negative_{}_{}", std::process::id(), index));
            std::fs::create_dir_all(&dir).unwrap();
            let input = dir.join("Main.cinch");
            std::fs::write(&input, source).unwrap();
            let profile = TargetProfile::native();
            assert!(common::drive_with_profile(Mode::Check, StageMode::Refresh, &dir, "Main.cinch", None, &profile).is_err(), "negative{index} accepted");
        }
    }).unwrap().join().unwrap();
}
