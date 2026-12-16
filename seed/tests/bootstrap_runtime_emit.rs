//! The real compiler CLI exposes checked typed IR without linking or running.
mod common;
use std::process::Command;

#[test]
fn compiler_emit_mode_uses_the_typed_runtime_backend_and_preserves_refusals() {
    let dir = common::project("runtime_emit", &[
        ("cinch/check.cinch", include_str!("../../compiler/cinch/check.cinch")),
        ("cinch/resolve.cinch", include_str!("../../compiler/cinch/resolve.cinch")),
        ("cinch/expand.cinch", include_str!("../../compiler/cinch/expand.cinch")),
        ("cinch/contracts.cinch", include_str!("../../compiler/cinch/contracts.cinch")),
        ("cinch/load.cinch", include_str!("../../compiler/cinch/load.cinch")),
        ("cinch/inputs.cinch", include_str!("../../compiler/cinch/inputs.cinch")),
        ("cinch/interface.cinch", include_str!("../../compiler/cinch/interface.cinch")),
        ("cinch/ir.cinch", include_str!("../../compiler/cinch/ir.cinch")),
        ("cinch/driver.cinch", include_str!("../../compiler/cinch/driver.cinch")),
        ("cinch/pipeline.cinch", include_str!("../../compiler/cinch/pipeline.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.Pipeline.cinch")),
    ]);
    let compiler = common::build(&dir, "Main.cinch", "compiler").expect("build the actual CLI compiler");
    let invoke = |args: &[&str]| Command::new(&compiler).args(args).current_dir(&dir).output().unwrap();
    std::fs::write(dir.join("input.source"), common::cinch_corpus::source("bootstrap_runtime_emit", "compiler_emit_mode_uses_the_typed_runtime_backend_and_preserves_refusals_2")).unwrap();
    std::fs::write(dir.join("interfaces.json"), "{\"schema\":1,\"interfaces\":[]}").unwrap();
    for args in [
        vec!["--emit-ir", "input.source", "output.ll"],
        vec!["--emit-ir", "--interfaces", "interfaces.json", "input.source", "output.ll"],
        vec!["--interfaces", "interfaces.json", "--emit-ir", "input.source", "output.ll"],
    ] {
        let output = invoke(&args);
        assert_eq!(output.status.code(), Some(0), "{} {}", common::read_output(&dir, "output.ll.diagnostics"), String::from_utf8_lossy(&output.stderr));
        assert!(common::read_output(&dir, "output.ll").contains("@cinch_int_add"));
        assert!(common::read_output(&dir, "output.ll.diagnostics").is_empty());
    }
    let runtime = common::host_runtime_archive();
    let output = Command::new(std::env::var("CINCH_CLANG").unwrap_or_else(|_| "clang".into()))
        .arg(dir.join("output.ll")).arg(&runtime).args(["-lpthread", "-ldl", "-lm", "-o"]).arg(dir.join("artifact")).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let output = Command::new(dir.join("artifact")).env("CINCH_LEAK_CHECK", "1").env("CINCH_RC_DEBUG", "1").output().unwrap();
    assert_eq!(output.status.code(), Some(67), "{}", String::from_utf8_lossy(&output.stderr));
    assert!(String::from_utf8_lossy(&output.stderr).split_whitespace().any(|word| word == "leaked=0"));
    // Use the public Native apply ABI from C. This checks the real heap
    // header, prefix, partial-copy ownership and bulk overapplication.
    std::fs::write(dir.join("input.source"), common::cinch_corpus::source("bootstrap_runtime_emit", "compiler_emit_mode_uses_the_typed_runtime_backend_and_preserves_refusals_3")).unwrap();
    assert_eq!(invoke(&["--emit-ir", "input.source", "output.ll"]).status.code(), Some(0), "{}", common::read_output(&dir, "output.ll.diagnostics"));
    let mut ir = common::read_output(&dir, "output.ll").replace("define i32 @main(i32 %argc, ptr %argv)", "define i32 @cinch_program_main(i32 %argc, ptr %argv)");
    for (source, bridge) in [("getPartial", "cinch_abi_partial"), ("getOver", "cinch_abi_over")] {
        let symbol = format!("cinch.typed.{}", cinch::interface::module_global("Main", source));
        ir.push_str(&format!("\ndefine i64 @{bridge}() {{\nentry:\n  %value = call i64 @\"{symbol}\"()\n  ret i64 %value\n}}\n"));
    }
    std::fs::write(dir.join("closures.ll"), ir).unwrap();
    std::fs::write(dir.join("closures.c"), r#"
#include <stdint.h>
extern uint64_t cinch_abi_partial(void);
extern uint64_t cinch_abi_over(void);
extern uint64_t __apply(uint64_t, uint64_t, uint64_t *);
extern void cinch_reclaim_enable(void);
extern void cinch_dup(uint64_t);
extern void cinch_drop(uint64_t);
extern uint64_t cinch_int_from_decimal(const char *, uint64_t);
extern int64_t cinch_int_cmp(uint64_t, uint64_t);
extern int64_t cinch_exit_check(int64_t);
static int closure(uint64_t word, uint64_t arity, uint64_t filled) {
  uint64_t *p = (uint64_t *)(uintptr_t)word;
  // Self-describing header: kind at bit 35, then tag 0 and the counted
  // mask of the parameter classes (both Int parameters are counted).
  uint64_t header = p[-1], layout = header >> 40;
  uint64_t mask = arity == 2 ? 3 : 1;
  return ((header >> 35) & 31) == 2 && p[0] != 0 && p[1] == arity && p[2] == filled
    && (layout & 255) == 0 && (layout >> 8) == mask;
}
int main(void) {
  cinch_reclaim_enable();
  uint64_t original = cinch_abi_partial();
  int good = closure(original, 2, 1);
  uint64_t saved = ((uint64_t *)(uintptr_t)original)[3];
  cinch_dup(original);
  uint64_t empty = 0;
  uint64_t cloned = __apply(original, 0, &empty);
  good = good && closure(cloned, 2, 1) && ((uint64_t *)(uintptr_t)cloned)[3] == saved;
  cinch_drop(original);
  uint64_t arg = cinch_int_from_decimal("2", 1);
  uint64_t result = __apply(cloned, 1, &arg);
  uint64_t expected = cinch_int_from_decimal("18446744073709551618", 20);
  good = good && cinch_int_cmp(result, expected) == 0;
  cinch_drop(result);
  cinch_drop(expected);
  uint64_t over = cinch_abi_over();
  good = good && closure(over, 1, 0);
  uint64_t args[2] = { cinch_int_from_decimal("18446744073709551616", 20), cinch_int_from_decimal("3", 1) };
  result = __apply(over, 2, args);
  expected = cinch_int_from_decimal("18446744073709551619", 20);
  good = good && cinch_int_cmp(result, expected) == 0;
  cinch_drop(result);
  cinch_drop(expected);
  return (int)cinch_exit_check(good ? 0 : 237);
}
"#).unwrap();
    let output = Command::new(std::env::var("CINCH_CLANG").unwrap_or_else(|_| "clang".into()))
        .arg(dir.join("closures.ll")).arg(dir.join("closures.c")).arg(&runtime).args(["-lpthread", "-ldl", "-lm", "-o"]).arg(dir.join("closure-abi")).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let output = Command::new(dir.join("closure-abi")).env("CINCH_LEAK_CHECK", "1").env("CINCH_RC_DEBUG", "1").output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stderr));
    assert!(String::from_utf8_lossy(&output.stderr).split_whitespace().any(|word| word == "leaked=0"));
    println!("C closure ABI: kind2, exact prefix/maps, shared PAP clone and bulk overapplication; {}", String::from_utf8_lossy(&output.stderr).trim());
    std::fs::write(dir.join("input.source"), common::cinch_corpus::source("bootstrap_runtime_emit", "compiler_emit_mode_uses_the_typed_runtime_backend_and_preserves_refusals_4")).unwrap();
    assert_eq!(invoke(&["--emit-ir", "input.source", "output.ll"]).status.code(), Some(0), "{}", common::read_output(&dir, "output.ll.diagnostics"));
    let output = Command::new(std::env::var("CINCH_CLANG").unwrap_or_else(|_| "clang".into()))
        .arg(dir.join("output.ll")).arg(&runtime).args(["-lpthread", "-ldl", "-lm", "-o"]).arg(dir.join("adt-artifact")).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let output = Command::new(dir.join("adt-artifact")).env("CINCH_LEAK_CHECK", "1").env("CINCH_RC_DEBUG", "1").output().unwrap();
    assert_eq!(output.status.code(), Some(139), "{}", String::from_utf8_lossy(&output.stderr));
    assert!(String::from_utf8_lossy(&output.stderr).split_whitespace().any(|word| word == "leaked=0"));
    // Literal True alone completes coverage; computed or false guards do not.
    for (guard, expected) in [("True", 0), ("False", 4), ("if True then True else True", 4)] {
        std::fs::write(dir.join("input.source"), common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_runtime_emit", "compiler_emit_mode_uses_the_typed_runtime_backend_and_preserves_refusals_5"), &[("_n_guard", &(guard).to_string())])).unwrap();
        let output = invoke(&["--check", "input.source", "guard-coverage"]);
        assert_eq!(output.status.code(), Some(expected), "{guard}: {} {}", common::read_output(&dir, "guard-coverage.diagnostics"), String::from_utf8_lossy(&output.stderr));
    }
    let guarded_precondition = common::cinch_corpus::source("bootstrap_runtime_emit", "compiler_emit_mode_uses_the_typed_runtime_backend_and_preserves_refusals");
    std::fs::write(dir.join("input.source"), guarded_precondition).unwrap();
    assert_eq!(invoke(&["--emit-ir", "input.source", "output.ll"]).status.code(), Some(0), "{}", common::read_output(&dir, "output.ll.diagnostics"));
    let output = Command::new(std::env::var("CINCH_CLANG").unwrap_or_else(|_| "clang".into()))
        .arg(dir.join("output.ll")).arg(&runtime).args(["-lpthread", "-ldl", "-lm", "-o"]).arg(dir.join("guard-artifact")).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let output = Command::new(dir.join("guard-artifact")).env("CINCH_LEAK_CHECK", "1").env("CINCH_RC_DEBUG", "1").output().unwrap();
    assert_eq!(output.status.code(), Some(149), "{}", String::from_utf8_lossy(&output.stderr));
    assert!(String::from_utf8_lossy(&output.stderr).split_whitespace().any(|word| word == "leaked=0"));
    std::fs::write(dir.join("input.source"), guarded_precondition.replace("guarded 1 == 2", "guarded 0 == 2")).unwrap();
    let output = invoke(&["--emit-ir", "input.source", "output.ll"]);
    assert_eq!(output.status.code(), Some(4), "{}", common::read_output(&dir, "output.ll.diagnostics"));
    assert!(common::read_output(&dir, "output.ll.diagnostics").contains("precondition is not established"));
    assert!(common::read_output(&dir, "output.ll").is_empty());
    // Constructor field carriers are resolved by their enclosing type;
    // literals must not default before that relationship is known.
    for (carrier, literal, expected) in [("Nat", "0", 0), ("I8", "127", 0), ("Bool", "0", 4), ("I8", "128", 4)] {
        std::fs::write(dir.join("input.source"), common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_runtime_emit", "compiler_emit_mode_uses_the_typed_runtime_backend_and_preserves_refusals_6"), &[("_n_carrier", &(carrier).to_string()), ("_n_literal", &(literal).to_string())])).unwrap();
        let output = invoke(&["--check", "input.source", "pattern-literal"]);
        assert_eq!(output.status.code(), Some(expected), "{carrier}/{literal}: {} {}", common::read_output(&dir, "pattern-literal.diagnostics"), String::from_utf8_lossy(&output.stderr));
    }
    std::fs::write(dir.join("input.source"), common::cinch_corpus::source("bootstrap_runtime_emit", "compiler_emit_mode_uses_the_typed_runtime_backend_and_preserves_refusals_7")).unwrap();
    assert_eq!(invoke(&["--check", "input.source", "checked"]).status.code(), Some(0));
    assert_eq!(invoke(&["--emit-ir", "input.source", "output.ll"]).status.code(), Some(0), "{}", common::read_output(&dir, "output.ll.diagnostics"));
    let output = Command::new(std::env::var("CINCH_CLANG").unwrap_or_else(|_| "clang".into()))
        .arg(dir.join("output.ll")).arg(&runtime).args(["-lpthread", "-ldl", "-lm", "-o"]).arg(dir.join("higher-kind-artifact")).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let output = Command::new(dir.join("higher-kind-artifact")).env("CINCH_LEAK_CHECK", "1").env("CINCH_RC_DEBUG", "1").output().unwrap();
    assert_eq!(output.status.code(), Some(1), "{}", String::from_utf8_lossy(&output.stderr));
    assert!(String::from_utf8_lossy(&output.stderr).split_whitespace().any(|word| word == "leaked=0"));
    std::fs::write(dir.join("input.source"), common::cinch_corpus::source("bootstrap_runtime_emit", "compiler_emit_mode_uses_the_typed_runtime_backend_and_preserves_refusals_8")).unwrap();
    assert_eq!(invoke(&["--check", "input.source", "checked"]).status.code(), Some(0));
    assert_eq!(invoke(&["--emit-ir", "input.source", "output.ll"]).status.code(), Some(5));
    assert!(common::read_output(&dir, "output.ll").is_empty(), "failed emission retained stale IR");
    assert!(common::read_output(&dir, "output.ll.diagnostics").contains("tuple fields need an extended or polymorphic runtime layout"));
    assert_eq!(invoke(&["--check", "--emit-ir", "input.source", "output.ll"]).status.code(), Some(1));
    let provider = common::project("cli_object_library", &[("Library.cinch", common::cinch_corpus::source("bootstrap_runtime_emit", "compiler_emit_mode_uses_the_typed_runtime_backend_and_preserves_refusals_9"))]);
    let object = provider.join("provider.o");
    cinch::driver::driver(cinch::driver::Mode::EmitObject, &provider.join("Library.cinch"), Some(&object)).unwrap();
    let metadata = object.with_extension("cpk");
    let interfaces = metadata.to_str().unwrap();
    let digest = |path: &std::path::Path| {
        use sha2::{Digest, Sha256};
        format!("{:x}", Sha256::digest(std::fs::read(path).unwrap()))
    };
    let configuration = format!("{{\"schema\":1,\"target\":\"{}\",\"object\":\"{}\",\"metadata\":\"{}\",\"object_sha256\":\"{}\",\"metadata_sha256\":\"{}\"}}", cinch::core::TargetProfile::native().triple, object.display(), metadata.display(), digest(&object), digest(&metadata));
    std::fs::write(dir.join("objects.json"), &configuration).unwrap();
    std::fs::write(dir.join("input.source"), common::cinch_corpus::source("bootstrap_runtime_emit", "compiler_emit_mode_uses_the_typed_runtime_backend_and_preserves_refusals_10")).unwrap();
    let emitted = invoke(&["--emit-ir", "--interfaces", interfaces, "--objects", "objects.json", "input.source", "object.ll"]);
    assert_eq!(emitted.status.code(), Some(0), "{} {}", common::read_output(&dir,"object.ll.diagnostics"), String::from_utf8_lossy(&emitted.stderr));
    let linked = Command::new(std::env::var("CINCH_CLANG").unwrap_or_else(|_| "clang".into())).arg(dir.join("object.ll")).arg(&object).arg(&runtime).arg("-o").arg(dir.join("object-program")).output().unwrap();
    assert!(linked.status.success(), "{}", String::from_utf8_lossy(&linked.stderr));
    let ran = Command::new(dir.join("object-program")).env("CINCH_LEAK_CHECK", "1").env("CINCH_HEAP_LIMIT", "32M").output().unwrap();
    assert_eq!(ran.status.code(), Some(237), "{}", String::from_utf8_lossy(&ran.stderr));
    assert!(String::from_utf8_lossy(&ran.stderr).split_whitespace().any(|s| s == "leaked=0"));
    println!("object CLI: exit237; {}", String::from_utf8_lossy(&ran.stderr).trim());
    std::fs::write(dir.join("objects.json"), configuration.replace(&digest(&metadata), &"0".repeat(64))).unwrap();
    assert_eq!(invoke(&["--emit-ir", "--objects", "objects.json", "--interfaces", interfaces, "input.source", "object.ll"]).status.code(), Some(7));
    assert!(common::read_output(&dir,"object.ll").is_empty());
    assert!(common::read_output(&dir,"object.ll.diagnostics").contains("artifact digest mismatch"));
    common::cleanup(&provider);
    common::cleanup(&dir);
}
