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
            ("selected-dictionary", "signature Choose a\n  choose: a -> Int\nnamed instance First: Choose Int\n  choose x = x + 1\nnamed instance Second: Choose Int\n  choose x = x + 2\nrun: (chosen: Choose Int) => Int -> Int\nrun x = choose x\nmain: Int\nmain = if (with (d = First) in run 18446744073709551616) == 18446744073709551617 && (with (d = Second) in run 18446744073709551616) == 18446744073709551618 then 101 else 1\n", 101),
            ("dictionary-slot-order", "signature Ops a\n  z-first: a -> a\n  a-last: a -> a\ninstance OpsInt: Ops Int\n  a-last x = x + 2\n  z-first x = x + 1\nmain: Int\nmain = if z-first 18446744073709551616 == 18446744073709551617 && a-last 18446744073709551616 == 18446744073709551618 then 103 else 1\n", 103),
            ("dictionary-value", "signature Value a\n  value: a\ninstance Big: Value Int\n  value = 340282366920938463463374607431768211456\nmain: Int\nmain = if value == 340282366920938463463374607431768211456 then 107 else 1\n", 107),
            ("dictionary-object-value", "data Box\n  | Box: Int -> Box\nsignature Value a\n  value: a\ninstance Big: Value Box\n  value = Box 18446744073709551616\nmain: Int\nmain = case (value: Box) of Box x -> if x == 18446744073709551616 then 109 else 1\n", 109),
            ("dictionary-factory-context", "data Box a\n  | Box: a -> Box a\nsignature Echo a\n  echo: a -> a\ninstance EchoInt: Echo Int\n  echo x = x + 1\ninstance EchoBox a: (element: Echo a) => Echo (Box a)\n  echo xs = case xs of Box x -> Box (echo x)\nmain: Int\nmain = case echo (Box 18446744073709551616) of Box x -> if x == 18446744073709551617 then 113 else 1\n", 113),
            ("dictionary-self-method", "signature Ops a\n  first: a -> a\n  second: a -> a\ninstance OpsInt: Ops Int\n  first x = second x\n  second x = x + 1\nmain: Int\nmain = if first 18446744073709551616 == 18446744073709551617 then 127 else 1\n", 127),
            ("dictionary-self-escaping", "signature Ops a\n  first: a -> a\n  second: a -> a -> a\ninstance OpsInt: Ops Int\n  first x = x + 1\n  second x = \\y -> first (x + y)\nmain: Int\nmain = let f = second 18446744073709551616 in if f 2 == 18446744073709551619 && f 3 == 18446744073709551620 then 131 else 1\n", 131),
            ("dictionary-evidence-capture", "signature Echo a\n  echo: a -> a\ninstance EchoInt: Echo Int\n  echo x = x + 1\nmaker: (e: Echo Int) => Int -> Int -> Int\nmaker x = \\y -> echo (x + y)\nmain: Int\nmain = let f = maker 18446744073709551616 in if f 2 == 18446744073709551619 && f 3 == 18446744073709551620 then 137 else 1\n", 137),
            ("dictionary-extra-evidence", "signature Echo a\n  echo: a -> a\nsignature Use a\n  use: (extra: Echo Int) => a -> Int\ninstance EchoInt: Echo Int\n  echo x = x + 1\ninstance UseInt: Use Int\n  use x = echo x\nmain: Int\nmain = if use 18446744073709551616 == 18446744073709551617 then 139 else 1\n", 139),
            ("dictionary-raw-value", "signature Value a\n  value: a\ninstance Flag: Value Bool\n  value = True\nmain: Int\nmain = if value then 149 else 1\n", 149),
            ("dictionary-shared-evidence", "signature Echo a\n  echo: a -> a\nnamed instance EchoInt: Echo Int\n  echo x = x + 1\nrun: (e: Echo Int) => Int -> Int\nrun x = echo x + echo x\nmain: Int\nmain = with (e = EchoInt) in if run 18446744073709551616 == 36893488147419103234 then 151 else 1\n", 151),
            ("erased-region-identity", "identity: forall r a. Io r -> a -> a\nidentity token x = x\nmain: Int\nmain = if identity (newIO ()) 18446744073709551616 == 18446744073709551616 then 157 else 1\n", 157),
            ("io-unit-entry", "main: [IO r] Int\nmain = 163\n", 163),
            ("io-cancellation", "main: [IO r, Cancel r] Int\nmain = case ioSleep 0 of\n  _ -> if pollCancel () then 1 else 167\n", 167),
            ("io-evidence-capture", "make: forall r. Nat -> [IO r, Cancel r] Int\nmake n = \\u -> case ioSleep n of _ -> if pollCancel () then 1 else 173\nmain: [IO r, Cancel r] Int\nmain = let f = make 0 in f ()\n", 173),
            ("io-observable-bytes", "foreign import ccall \"cinch.runtime.bytesNew\" allocate: Nat -> Bytes\nmain: [IO r] Int\nmain = let buffer = allocate 2 in case ioWrite buffer of\n  _ -> case ioWrite buffer of _ -> 179\n", 179),
            ("generic-value-maps", "data Box a\n  | Box: a -> Box a\nsignature Source a\n  source: a\nsignature Value a\n  value: a\ninstance SourceInt: Source Int\n  source = 340282366920938463463374607431768211456\ninstance SourceBox: Source (Box Int)\n  source = Box 18446744073709551616\ninstance CopyValue a: (input: Source a) => Value a\n  value = source\nintValue: Int\nintValue = value\nboxValue: Box Int\nboxValue = value\nmain: Int\nmain = case boxValue of\n  Box x -> if x == 18446744073709551616 && intValue == 340282366920938463463374607431768211456 then 181 else 1\n", 181),
            ("generic-self-values", "data Box\n  | Box: Int -> Box\nsignature Source a\n  source: a\nsignature Shared a\n  duplicate: a\n  stored: a\n  observe: Unit -> a\ninstance SourceInt: Source Int\n  source = 340282366920938463463374607431768211456\ninstance SourceBool: Source Bool\n  source = True\ninstance SourceBox: Source Box\n  source = Box 18446744073709551616\ninstance Generic a: (input: Source a) => Shared a\n  duplicate = stored\n  stored = source\n  observe unit = duplicate\nintPair: (Int, Int)\nintPair = with (e = Generic) in (duplicate, observe ())\nboolPair: (Bool, Bool)\nboolPair = with (e = Generic) in (duplicate, stored)\nboxPair: (Box, Box)\nboxPair = with (e = Generic) in (stored, observe ())\nmain: Int\nmain = case (intPair, boolPair, boxPair) of\n  ((x, y), (flag, other), (Box a, Box b)) -> if x == y && flag && other && a == b then 199 else 1\n", 199),
            ("self-method-own-representations", "signature Poly a\n  clone: forall b. (copy: Copy b) => b -> (b, b)\n  run: a -> (a, a)\ninstance PolyInt: Poly Int\n  clone x = (x, x)\n  run x = clone x\nmain: Int\nmain = case run 340282366920938463463374607431768211456 of (x, y) -> if x == y then 211 else 1\n", 211),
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
        std::fs::write(dir.join("A.cinch"), "export Echo, echo, Explicit\nsignature Echo a\n  echo: a -> a\nnamed instance Explicit: Echo Int\n  echo x = x + 1\n").unwrap();
        let input = dir.join("Main.cinch");
        let scoped = "import A (Echo, echo, Explicit as Selected)\nmain: Int\nmain = with (e = Selected) in if echo 18446744073709551616 == 18446744073709551617 then 191 else 1\n";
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
            "main: Int\nmain = with (fake = 1) in 0\n",
            "signature Value a\n  value: a\nnamed instance Flag: Value Bool\n  value = True\nmain: Int\nmain = with (e = Flag) in value + 1\n",
            "signature Value a\n  value: a\nnamed instance Flag: Value Int\n  value = 1\nmain: Int\nmain = value\n",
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
        std::fs::write(&source, "data Box\n  | Box: Int -> Box\nsignature Shared a\n  duplicate: a\n  stored: a\n  observe: Unit -> a\n  escape-value: Unit -> Unit -> a\nnamed instance SharedBox: Shared Box\n  duplicate = stored\n  stored = Box 18446744073709551616\n  observe u = stored\n  escape-value u = \\v -> observe v\npair: (Box, Box, Unit -> Box)\npair = with (chosen = SharedBox) in (duplicate, stored, escape-value ())\nmain: Int\nmain = case pair of\n  (Box x, Box y, f) -> case f () of Box z -> if x == y && y == z then 197 else 1\n").unwrap();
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
        let library = "data Box\n  | Box: Int -> Box\nsignature Shared a\n  duplicate: a\n  stored: a\n  observe: Unit -> a\n  escape-value: Unit -> Unit -> a\nnamed instance SharedBox: Shared Box\n  duplicate = stored\n  stored = Box 18446744073709551616\n  observe u = stored\n  escape-value u = \\v -> observe v\npair: (Box, Box, Unit -> Box)\npair = with (chosen = SharedBox) in (duplicate, stored, escape-value ())\n";
        std::fs::write(dir.join("A.cinch"), library).unwrap();
        std::fs::write(dir.join("Main.cinch"), "import A\nmain: Int\nmain = case pair of\n  (Box x, Box y, f) -> case f () of\n    Box z -> if x == y && y == z then (if x == 18446744073709551616 then 197 else 199) else 1\n").unwrap();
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
