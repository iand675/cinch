//! Actual source factories, strict dictionary values, scoped evidence and IO.
mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::{driver_with_profile, Mode};
use std::process::Command;

// The external frontend records the invoking test's thread name on each receipt.
fn test_worker() -> std::thread::Builder {
    let builder = std::thread::Builder::new().stack_size(64 * 1024 * 1024);
    match std::thread::current().name() {
        Some(name) => builder.name(name.to_owned()),
        None => builder,
    }
}

#[test]
fn dictionaries_use_actual_factories_and_reclaim_value_slots() {
    test_worker().spawn(|| {
        let cases = [
            ("selected-dictionary", common::cinch_corpus::source("native_dictionary_checks", "dictionaries_use_actual_factories_and_reclaim_value_slots"), 101),
            ("dictionary-slot-order", common::cinch_corpus::source("native_dictionary_checks", "dictionaries_use_actual_factories_and_reclaim_value_slots_2"), 103),
            ("dictionary-value", common::cinch_corpus::source("native_dictionary_checks", "dictionaries_use_actual_factories_and_reclaim_value_slots_3"), 107),
            ("dictionary-object-value", common::cinch_corpus::source("native_dictionary_checks", "dictionaries_use_actual_factories_and_reclaim_value_slots_4"), 109),
            ("dictionary-factory-context", common::cinch_corpus::source("native_dictionary_checks", "dictionaries_use_actual_factories_and_reclaim_value_slots_5"), 113),
            ("dictionary-self-method", common::cinch_corpus::source("native_dictionary_checks", "dictionaries_use_actual_factories_and_reclaim_value_slots_6"), 127),
            ("dictionary-self-escaping", common::cinch_corpus::source("native_dictionary_checks", "dictionaries_use_actual_factories_and_reclaim_value_slots_7"), 131),
            ("dictionary-evidence-capture", common::cinch_corpus::source("native_dictionary_checks", "dictionaries_use_actual_factories_and_reclaim_value_slots_8"), 137),
            ("dictionary-extra-evidence", common::cinch_corpus::source("native_dictionary_checks", "dictionaries_use_actual_factories_and_reclaim_value_slots_9"), 139),
            ("dictionary-raw-value", common::cinch_corpus::source("native_dictionary_checks", "dictionaries_use_actual_factories_and_reclaim_value_slots_10"), 149),
            ("dictionary-shared-evidence", common::cinch_corpus::source("native_dictionary_checks", "dictionaries_use_actual_factories_and_reclaim_value_slots_11"), 151),
            ("erased-region-identity", common::cinch_corpus::source("native_dictionary_checks", "dictionaries_use_actual_factories_and_reclaim_value_slots_12"), 157),
            ("io-unit-entry", common::cinch_corpus::source("native_dictionary_checks", "dictionaries_use_actual_factories_and_reclaim_value_slots_13"), 163),
            ("io-cancellation", common::cinch_corpus::source("native_dictionary_checks", "dictionaries_use_actual_factories_and_reclaim_value_slots_14"), 167),
            ("io-evidence-capture", common::cinch_corpus::source("native_dictionary_checks", "dictionaries_use_actual_factories_and_reclaim_value_slots_15"), 173),
            ("io-observable-bytes", common::cinch_corpus::source("native_dictionary_checks", "dictionaries_use_actual_factories_and_reclaim_value_slots_16"), 179),
            ("generic-value-maps", common::cinch_corpus::source("native_dictionary_checks", "dictionaries_use_actual_factories_and_reclaim_value_slots_17"), 181),
            ("generic-self-values", common::cinch_corpus::source("native_dictionary_checks", "dictionaries_use_actual_factories_and_reclaim_value_slots_18"), 199),
            ("self-method-own-representations", common::cinch_corpus::source("native_dictionary_checks", "dictionaries_use_actual_factories_and_reclaim_value_slots_19"), 211),
        ];
        for (index, (name, source, expected)) in cases.iter().enumerate() {
            let dir = std::env::temp_dir().join(format!("cinch_native_dictionary_{}_{}", std::process::id(), index));
            std::fs::create_dir_all(&dir).unwrap();
            let input = dir.join("Main.cinch");
            std::fs::write(&input, source).unwrap();
            let output = dir.join("artifact");
            let profile = TargetProfile { reclaim: true, rc_debug: true, ..TargetProfile::native() };
            common::build_executable_with_profile(&dir, "Main.cinch", &output, &profile)
                .unwrap_or_else(|error| panic!("{name}: {error}"));
            let ran = Command::new(&output).env("CINCH_HEAP_LIMIT", "32M").env("CINCH_LEAK_CHECK", "1").env("CINCH_RC_DEBUG", "1").output().unwrap();
            let stderr = String::from_utf8_lossy(&ran.stderr);
            assert_eq!(ran.status.code(), Some(*expected), "{name}: {stderr}");
            assert!(stderr.split_whitespace().any(|word| word == "leaked=0"), "{name}: {stderr}");
            if *name == "io-observable-bytes" { assert_eq!(ran.stdout, vec![0u8; 4]); }
            else { assert!(ran.stdout.is_empty(), "{name}: unexpected stdout"); }
            println!("{name}: exit{expected}; {stderr}");
        }
        let dir = std::env::temp_dir().join(format!("cinch_native_dictionary_scope_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("A.cinch"), common::cinch_corpus::source("native_dictionary_checks", "dictionaries_use_actual_factories_and_reclaim_value_slots_20")).unwrap();
        let input = dir.join("Main.cinch");
        let scoped = common::cinch_corpus::source("native_dictionary_checks", "dictionaries_use_actual_factories_and_reclaim_value_slots_21");
        std::fs::write(&input, scoped).unwrap();
        let output = dir.join("artifact");
        let profile = TargetProfile { reclaim: true, rc_debug: true, ..TargetProfile::native() };
        common::build_executable_with_profile(&dir, "Main.cinch", &output, &profile).expect("renamed exported instance");
        let ran = Command::new(&output).env("CINCH_LEAK_CHECK", "1").env("CINCH_RC_DEBUG", "1").output().unwrap();
        assert_eq!(ran.status.code(), Some(191), "{}", String::from_utf8_lossy(&ran.stderr));
        assert!(String::from_utf8_lossy(&ran.stderr).split_whitespace().any(|w| w == "leaked=0"));
        for unavailable in ["Explicit", "A.Explicit"] {
            std::fs::write(&input, scoped.replace("e = Selected", &format!("e = {unavailable}"))).unwrap();
            assert!(common::drive_with_profile(Mode::Check, StageMode::Refresh, &dir, "Main.cinch", None, &profile).is_err(), "original instance spelling escaped import rename: {unavailable}");
        }
        let invalid = [
            common::cinch_corpus::source("native_dictionary_checks", "dictionaries_use_actual_factories_and_reclaim_value_slots_22"),
            common::cinch_corpus::source("native_dictionary_checks", "dictionaries_use_actual_factories_and_reclaim_value_slots_23"),
            common::cinch_corpus::source("native_dictionary_checks", "dictionaries_use_actual_factories_and_reclaim_value_slots_24"),
        ];
        for (index, source) in invalid.iter().enumerate() {
            let dir = std::env::temp_dir().join(format!("cinch_native_dictionary_invalid_{}_{}", std::process::id(), index));
            std::fs::create_dir_all(&dir).unwrap();
            let input = dir.join("Main.cinch"); std::fs::write(&input, source).unwrap();
            assert!(common::check_diagnostics(&dir, "Main.cinch").is_err(), "invalid dictionary case {index} accepted");
        }
    }).unwrap().join().unwrap();
}

#[test]
fn self_values_initialize_once_and_survive_escaping_methods() {
    test_worker().spawn(|| {
        let dir = std::env::temp_dir().join(format!("cinch_native_dictionary_values_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("Main.cinch");
        std::fs::write(&source, common::cinch_corpus::source("native_dictionary_checks", "self_values_initialize_once_and_survive_escaping_methods")).unwrap();
        let profile = TargetProfile { reclaim: true, rc_debug: true, ..TargetProfile::native() };
        let artifact = dir.join("program");
        common::build_executable_with_profile(&dir, "Main.cinch", &artifact, &profile).expect("build shared strict values");
        let output = Command::new(&artifact).env("CINCH_LEAK_CHECK", "1").env("CINCH_RC_DEBUG", "1").env("CINCH_HEAP_LIMIT", "32M").output().unwrap();
        assert_eq!(output.status.code(), Some(197), "{}", String::from_utf8_lossy(&output.stderr));
        assert!(String::from_utf8_lossy(&output.stderr).split_whitespace().any(|w| w == "leaked=0"));
        let llvm = dir.join("program.ll");
        common::drive_with_profile(Mode::EmitIr, StageMode::Refresh, &dir, "Main.cinch", Some(llvm.clone()), &profile).expect("emit shared value ABI probe");
        let mut ir = std::fs::read_to_string(&llvm).unwrap().replace("define i32 @main(", "define i32 @cinch_program_main(");
        let staged = common::external_frontend::configured().expect("valid frontend selector").is_some();
        let worker = if staged { "cinch.typed.m.Main.pair" } else { "Main.pair" };
        ir.push_str(&format!("\ndefine i64 @cinch_abi_shared_pair() {{\nentry:\n  %value = call i64 @\"{worker}\"()\n  ret i64 %value\n}}\n"));
        std::fs::write(&llvm, ir).unwrap();
        std::fs::write(dir.join("probe.c"), r#"#include <stdint.h>
extern uint64_t cinch_abi_shared_pair(void);
extern void cinch_reclaim_enable(void), cinch_dup(uint64_t), cinch_drop(uint64_t);
extern uint64_t __apply(uint64_t, uint64_t, uint64_t *), cinch_int_from_decimal(const char *, uint64_t);
extern int64_t cinch_int_cmp(uint64_t, uint64_t), cinch_exit_check(int64_t);
int main(void) {
  cinch_reclaim_enable();
  uint64_t pair = cinch_abi_shared_pair(), *p = (uint64_t *)(uintptr_t)pair;
  uint64_t box = p[0], escaped = p[2], unit = 0;
  int good = p[0] == p[1];
  cinch_dup(escaped);
  cinch_drop(pair);
  uint64_t observed = __apply(escaped, 1, &unit);
  good = good && observed == box;
  uint64_t expected = cinch_int_from_decimal("18446744073709551616", 20);
  good = good && cinch_int_cmp(((uint64_t *)(uintptr_t)observed)[0], expected) == 0;
  cinch_drop(observed); cinch_drop(expected);
  return (int)cinch_exit_check(good ? 0 : 239);
}
"#).unwrap();
        let mut link = Command::new(std::env::var("CINCH_CLANG").unwrap_or_else(|_| "clang".into()));
        link.arg(&llvm).arg(dir.join("probe.c"));
        if staged {
            link.arg(std::env::var_os("CINCH_TEST_LIBRARY_OBJECT").expect("selected dictionary probe needs its library object"));
        }
        let linked = link.arg(common::host_runtime_archive()).args(["-lpthread", "-ldl", "-lm", "-o"])
            .arg(dir.join("probe")).output().unwrap();
        assert!(linked.status.success(), "{}", String::from_utf8_lossy(&linked.stderr));
        let output = Command::new(dir.join("probe")).env("CINCH_LEAK_CHECK", "1").env("CINCH_RC_DEBUG", "1").env("CINCH_HEAP_LIMIT", "32M").output().unwrap();
        assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stderr));
        assert!(String::from_utf8_lossy(&output.stderr).split_whitespace().any(|w| w == "leaked=0"));
        println!("Native self value ABI: shared pointers and escaped closure lifetime; {}", String::from_utf8_lossy(&output.stderr));
    }).unwrap().join().unwrap();
}

#[test]
fn incremental_sessions_keep_captured_dictionary_values_current() {
    test_worker().spawn(|| {
        let dir = std::env::temp_dir().join(format!("cinch_dictionary_values_incremental_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let library = common::cinch_corpus::source("native_dictionary_checks", "incremental_sessions_keep_captured_dictionary_values_current");
        std::fs::write(dir.join("A.cinch"), library).unwrap();
        std::fs::write(dir.join("Main.cinch"), common::cinch_corpus::source("native_dictionary_checks", "incremental_sessions_keep_captured_dictionary_values_current_2")).unwrap();
        // Session emits IR without linking. Use the public build path to
        // prepare the matching runtime even when this test runs on its own.
        driver_with_profile(Mode::Build, StageMode::Refresh, &dir.join("Main.cinch"), Some(&dir.join("reference")), &TargetProfile::native()).expect("prepare dictionary runtime");
        let (mut session, cold) = cinch::driver::incremental::Session::open(&dir.join("Main.cinch")).expect("cold dictionary session");
        assert!(cold.chain_ok && cold.link.verified);
        let execute = |session: &cinch::driver::incremental::Session, name: &str, expected: i32| {
            let ir = dir.join(format!("{name}.ll"));
            std::fs::write(&ir, session.ir_artifact().expect("linked dictionary IR")).unwrap();
            let runtime = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("runtime/target/release/libcinchruntime.a");
            let artifact = dir.join(name);
            let linked = Command::new(std::env::var("CINCH_CLANG").unwrap_or_else(|_| "clang".into())).arg(&ir).arg(runtime).args(["-lpthread", "-ldl", "-lm", "-o"]).arg(&artifact).output().unwrap();
            assert!(linked.status.success(), "{}", String::from_utf8_lossy(&linked.stderr));
            let ran = Command::new(&artifact).env("CINCH_LEAK_CHECK", "1").env("CINCH_HEAP_LIMIT", "32M").output().unwrap();
            assert_eq!(ran.status.code(), Some(expected), "{name}: {}", String::from_utf8_lossy(&ran.stderr));
            assert!(String::from_utf8_lossy(&ran.stderr).split_whitespace().any(|w| w == "leaked=0"));
        };
        execute(&session, "cold", 197);
        let cold_ir = session.ir_artifact().unwrap().to_owned();
        let warm = session.rebuild_edits().expect("warm dictionary session");
        assert!(warm.chain_ok && warm.rechecked.is_empty(), "{warm:?}");
        assert_eq!(session.ir_artifact().unwrap(), cold_ir);
        execute(&session, "warm", 197);
        session.set_source(&dir.join("A.cinch").display().to_string(), &library.replace("18446744073709551616", "18446744073709551618"));
        let edit = session.rebuild_edits().expect("changed dictionary value");
        assert!(edit.chain_ok && edit.link.verified);
        execute(&session, "edited", 199);
        println!("Native incremental dictionary values: cold197/warm197/edited199; zero leaks");
    }).unwrap().join().unwrap();
}
