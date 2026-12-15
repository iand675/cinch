//! The stage compiler's own lowering of the wide scalars (I128 and U128):
//! class Wide, an LLVM `i128` at every call, join and field, two raw words
//! in a payload, and a named refusal at every word position
//! (design/wide-scalars.md). `Data.Wide` is not reachable from stage
//! programs while the library provider pin stays where it is, so these
//! programs name the checked wide intrinsics themselves.
mod common;
use std::process::Command;

fn prims_src() -> &'static str {
    common::cinch_corpus::source("bootstrap_wide", "prims")
}

/// (name, body after the intrinsics, expected exit code)
fn wide_runs() -> [(&'static str, &'static str, i32); 5] {
    [
    ("signed-wrapping", common::cinch_corpus::source("bootstrap_wide", "case"), 201),
    // Above 2^127 a U128 literal is written in two's complement.
    ("unsigned-wrapping", common::cinch_corpus::source("bootstrap_wide", "case_2"), 202),
    ("workers-joins-literal-patterns", common::cinch_corpus::source("bootstrap_wide", "case_3"), 203),
    // A wide field sits before a counted field, so the pointer map must
    // name the Nat at payload word 2, or the leak check fails.
    ("fields-maps-and-tuples", common::cinch_corpus::source("bootstrap_wide", "case_4"), 204),
    // A wide specialization of a tail-group member is an ordinary worker;
    // a monomorphic wide loop never joins a group.
    ("generic-and-recursive", common::cinch_corpus::source("bootstrap_wide", "case_5"), 205),
    ]
}

/// Programs the stage must refuse by name rather than emit.
fn wide_refusals() -> [(&'static str, &'static str); 3] {
    [
    ("closure-argument", common::cinch_corpus::source("bootstrap_wide", "case_6")),
    ("lambda-result", common::cinch_corpus::source("bootstrap_wide", "case_7")),
    ("partial-wide-builtin", common::cinch_corpus::source("bootstrap_wide", "case_8")),
    ]
}

#[test]
fn stage_lowers_wide_scalars_at_i128_and_refuses_word_positions() {
    let dir = common::project("bootstrap_wide", &[
        ("cinch/check.cinch", include_str!("../../compiler/cinch/check.cinch")),
        ("cinch/runtime-ir.cinch", include_str!("../../compiler/cinch/runtime-ir.cinch")),
        ("cinch/resolve.cinch", include_str!("../../compiler/cinch/resolve.cinch")),
        ("cinch/contracts.cinch", include_str!("../../compiler/cinch/contracts.cinch")),
        ("cinch/load.cinch", include_str!("../../compiler/cinch/load.cinch")),
        ("cinch/inputs.cinch", include_str!("../../compiler/cinch/inputs.cinch")),
        ("cinch/interface.cinch", include_str!("../../compiler/cinch/interface.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.RuntimeIr.cinch")),
    ]);
    std::fs::write(dir.join("interfaces.json"), "{\"schema\":1,\"interfaces\":[]}").unwrap();
    let emitter = common::build_executable(&dir, "Main.cinch", "runtime-ir").expect("build the Cinch runtime emitter");
    let runtime = common::host_runtime_archive();
    assert!(runtime.is_file(), "the Native-built emitter must have built its shared runtime");
    let clang = std::env::var("CINCH_CLANG").unwrap_or_else(|_| "clang".into());

    // The C boundary passes the wide scalars as `__int128`.
    let foreign = ("foreign-int128", common::cinch_corpus::source("bootstrap_wide", "stage_lowers_wide_scalars_at_i128_and_refuses_word_positions"), 206);
    let runs: Vec<(&str, &str, i32)> = wide_runs().into_iter().chain([foreign]).collect();
    let mut index = 0;
    for (_, body, _) in &runs {
        std::fs::write(dir.join(format!("input-{index}.source")), format!("{PRIMS}{body}", PRIMS = prims_src())).unwrap();
        index += 1;
    }
    for (_, body) in wide_refusals() {
        std::fs::write(dir.join(format!("input-{index}.source")), format!("{PRIMS}{body}", PRIMS = prims_src())).unwrap();
        index += 1;
    }
    std::fs::write(dir.join("batch.count"), vec![b'x'; index]).unwrap();
    let output = Command::new(&emitter).current_dir(&dir).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "batch input/output: {}", String::from_utf8_lossy(&output.stderr));

    let helper = dir.join("wide_helper.c");
    std::fs::write(&helper, "__int128 cinch_test_wide_mix(__int128 a, unsigned __int128 b) { return a * 3 + (__int128)(b >> 64); }\n").unwrap();
    for (index, (name, _, expected)) in runs.iter().enumerate() {
        let status = common::read_output(&dir, &format!("output-{index}.status"));
        assert_eq!(status, "0", "{name}: {}", common::read_output(&dir, &format!("output-{index}.diagnostics")));
        let ir = common::read_output(&dir, &format!("output-{index}.ll"));
        assert!(ir.contains("i128"), "{name}: wide values must travel as i128");
        assert!(!ir.contains("@cinch.typed.rc.dup(i128") && !ir.contains("@cinch.typed.rc.drop(i128"), "{name}: a wide value is never counted");
        match *name {
            "signed-wrapping" => {
                assert!(ir.contains(" = add i128 %0, %1") && ir.contains(" = sub i128 %0, %1"), "wrapping i128 workers");
                assert!(!ir.contains(" nsw ") && !ir.contains(" nuw "), "wrapping operations must preserve overflow");
            }
            "unsigned-wrapping" => assert!(ir.contains("-170141183460469231731687303715884105728"), "2^127 as a U128 is written in two's complement"),
            "workers-joins-literal-patterns" => {
                assert!(ir.lines().any(|line| line.starts_with("define ") && line.contains("i128 @") && line.contains("m.Main.double") && line.contains("(i128 %arg0)")), "a typed worker header:\n{ir}");
                assert!(ir.contains("phi i128") || ir.contains("select i1") || ir.contains("alloca i128"), "a typed join");
                assert!(ir.contains("icmp eq i128"), "a typed literal test");
            }
            "fields-maps-and-tuples" => {
                assert!(ir.contains("store i128") && ir.contains(", align 8") && ir.contains("load i128"), "an 8-aligned wide field");
                assert!(ir.lines().any(|line| line.starts_with("define ") && line.contains("m.Main.unbox.r3")), "a Wide specialization of a generic worker");
            }
            "generic-and-recursive" => {
                assert!(ir.lines().any(|line| line.starts_with("define ") && line.contains("m.Main.repeat$2dkeep.r3") && line.contains("(i128 %arg0, i64 %arg1)")), "the Wide specialization is an ordinary typed worker:\n{ir}");
            }
            "foreign-int128" => {
                // The object symbol spells every byte of the C name as an escape.
                let symbol: String = "cinch_test_wide_mix".bytes().map(|b| format!("\\{b:02X}")).collect();
                assert!(ir.contains(&format!("declare i128 @\"{symbol}\"(i128, i128)")), "the C boundary is __int128:\n{ir}");
            }
            _ => {}
        }
        std::fs::write(dir.join("output.ll"), &ir).unwrap();
        let exe = dir.join(format!("emitted-{name}"));
        let mut link = Command::new(&clang);
        link.arg(dir.join("output.ll"));
        if *name == "foreign-int128" { link.arg(&helper); }
        let linked = link.arg(&runtime).args(["-lpthread", "-ldl", "-lm", "-o"]).arg(&exe).output().unwrap();
        assert!(linked.status.success(), "{name}: {}", String::from_utf8_lossy(&linked.stderr));
        let ran = Command::new(&exe).env("CINCH_RC_DEBUG", "1").env("CINCH_LEAK_CHECK", "1").env("CINCH_HEAP_LIMIT", "32M").output().unwrap();
        assert_eq!(ran.status.code(), Some(*expected), "{name}: {}", String::from_utf8_lossy(&ran.stderr));
        let stderr = String::from_utf8_lossy(&ran.stderr);
        let leak = stderr.lines().find(|line| line.starts_with("cinch-leak:")).expect("runtime leak report");
        assert!(leak.split_whitespace().any(|word| word == "leaked=0"), "{name}: {stderr}");
        println!("{name}: exit {expected}; {leak}");
    }
    for (offset, (name, _)) in wide_refusals().iter().enumerate() {
        let index = runs.len() + offset;
        assert_eq!(common::read_output(&dir, &format!("output-{index}.status")), "5", "{name} must be refused");
        assert!(common::read_output(&dir, &format!("output-{index}.ll")).is_empty(), "{name}: a refusal emits nothing");
        let diagnostics = common::read_output(&dir, &format!("output-{index}.diagnostics"));
        assert!(diagnostics.contains("its class is Wide"), "{name}: {diagnostics}");
    }
    common::cleanup(&dir);
}
