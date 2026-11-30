//! FFI Preconditions & Trusted Postconditions (`#[trust-contract]`) tests:
//!
//! - Refined parameter types and erased `using (...) =>` preconditions on
//!   `foreign import` (zero new syntax, zero trust cost).
//! - Trusted return refinements via `#[trust-contract]` / `#[trust-contract("reason")]`
//!   (and `#[trust-contract="reason"]` / `#[trust-contract "reason"]`),
//!   recorded transitively in `assumptions.declared` in `.cinchif` and `.manifest.json`.
//! - Strict `#[profile("jpl")]` enforcement and invalid placement rejections.
//! - Symmetric `foreign export` behavior (proved refined results allowed,
//!   unchecked refined/preconditioned parameters rejected).

mod common;

use cinch::driver::Mode;
use common::source_frontend::{check_source_interfaces, check_sources, run_source_objects};

/// Compile a C fixture to an object file and return its path.
fn c_fixture(name: &str, src: &str) -> String {
    let dir = std::env::temp_dir().join(format!("slffi-contracts-{}-{}", name, std::process::id()));
    std::fs::create_dir_all(&dir).expect("scratch dir");
    let c_path = dir.join(format!("{name}.c"));
    let o_path = dir.join(format!("{name}.o"));
    std::fs::write(&c_path, src).expect("write fixture");
    let clang = std::env::var("CINCH_CLANG").unwrap_or_else(|_| "clang".to_string());
    let status = std::process::Command::new(&clang)
        .arg("-c")
        .arg(&c_path)
        .arg("-o")
        .arg(&o_path)
        .status()
        .expect("run clang");
    assert!(status.success(), "{name}: clang failed to compile the C fixture");
    o_path.to_string_lossy().into_owned()
}

fn expect_ok(name: &str, src: &str, objects: &[&str], expected: i32) {
    match run_source_objects(src, objects) {
        Ok(code) => assert_eq!(code, expected, "{name}: expected exit {expected}, got {code}"),
        Err(e) => panic!("{name}: compilation/run failed: {e}"),
    }
}

fn expect_err(name: &str, src: &str, needle: &str) {
    match check_sources(src, "<test>") {
        Ok(_) => panic!("{name}: expected an error containing {needle:?}, but the program checked"),
        Err(e) => {
            let msg = e.to_string();
            assert!(
                msg.contains(needle),
                "{name}: error {msg:?} does not contain {needle:?}"
            );
        }
    }
}

// ----------------------------------------- 1. Preconditions on foreign import

#[test]
fn refined_params_on_foreign_import_compile_and_run_with_zero_trust_cost() {
    let o = c_fixture(
        "refined_params",
        r#"
#include <stdint.h>
int64_t fix_div_i64(int64_t a, int64_t b) { return a / b; }
uint32_t fix_port_double(uint32_t p) { return p * 2u; }
int64_t fix_pos_inc(int64_t x) { return x + 1; }
"#,
    );
    let src = r#"
module Main where
  foreign import ccall "fix_div_i64" c-div
    :: I64 -> NonZero I64 ->{Foreign Fix, Diverge} I64

  foreign import ccall "fix_port_double" c-port
    :: InRange 1 65535 U32 ->{Foreign Fix, Diverge} U32

  foreign import ccall "fix_pos_inc" c-pos
    :: refined (x > 0) I64 ->{Foreign Fix, Diverge} I64

  safe-div :: I64 -> I64 ->{Foreign Fix, Diverge} I64
  safe-div a b = case decide (NonZero b) of
    Yes w -> c-div a (NonZero b w)
    No _ -> 0

  main :: Unit ->{Foreign Fix, Diverge} Int
  main _ =
    let q = safe-div 84 2 in
    let p = c-port 80 in
    let r = c-pos 9 in
    if q == 42 && p == 160 && r == 10 then 0 else 1
"#;
    expect_ok("refined-params-run", src, &[&o], 0);

    // Preconditions are proved by Cinch callers: zero entries in assumptions.declared.
    let ifaces = check_source_interfaces(src, "Main.cinch").expect("interfaces");
    let main_iface = ifaces.iter().find(|i| i.module == "Main").expect("Main iface");
    assert!(
        main_iface.assumptions.declared.is_empty(),
        "parameter preconditions must have zero trust cost, got: {:?}",
        main_iface.assumptions.declared
    );
}

#[test]
fn refined_params_on_foreign_import_reject_invalid_calls_and_non_c_abi() {
    // Statically disproved refined parameter call is rejected.
    expect_err(
        "disproved-nonzero-param",
        r#"
module Main where
  foreign import ccall "fix_div_i64" c-div
    :: I64 -> NonZero I64 ->{Foreign Fix, Diverge} I64

  main :: Unit ->{Foreign Fix, Diverge} Int
  main _ = if c-div 10 (NonZero (0 :: I64) (decide (NonZero (0 :: I64)))) == 0 then 0 else 1
"#,
        "NonZero 0",
    );

    // Unchecked refined parameter call is rejected.
    expect_err(
        "unchecked-refined-param",
        r#"
module Main where
  foreign import ccall "fix_pos_inc" c-pos
    :: refined (x > 0) I64 ->{Foreign Fix, Diverge} I64

  bad :: I64 ->{Foreign Fix, Diverge} I64
  bad x = c-pos x
"#,
        "x > 0",
    );

    // Non-C-ABI base type inside a refinement must still be rejected.
    expect_err(
        "non-c-abi-refined-nat",
        r#"
module Main where
  foreign import ccall "fix_bad_nat" c-bad
    :: NonZero Nat ->{Foreign Fix, Diverge} I64
"#,
        "no C representation",
    );
}

#[test]
fn using_preconditions_on_foreign_import_check_and_erase_cleanly() {
    let o = c_fixture(
        "using_preconds",
        r#"
#include <stdint.h>
int64_t fix_div_using(int64_t a, int64_t b) { return a / b; }
int64_t fix_span(int64_t lo, int64_t hi) { return hi - lo; }
"#,
    );
    let src = r#"
module Main where
  foreign import ccall "fix_div_using" c-div
    :: using (d /= 0) => (n :: I64) -> (d :: I64) ->{Foreign Fix, Diverge} I64

  foreign import ccall "fix_span" c-span
    :: using (lo <= hi) => (lo :: I64) -> (hi :: I64) ->{Foreign Fix, Diverge} I64

  guarded-div :: I64 -> I64 ->{Foreign Fix, Diverge} I64
  guarded-div a b = if b /= 0 then c-div a b else 0

  main :: Unit ->{Foreign Fix, Diverge} Int
  main _ =
    let q = guarded-div 84 2 in
    let s = c-span 10 52 in
    if q == 42 && s == 42 then 0 else 1
"#;
    expect_ok("using-preconds-run", src, &[&o], 0);

    // Zero trust cost in assumptions.declared.
    let ifaces = check_source_interfaces(src, "Main.cinch").expect("interfaces");
    let main_iface = ifaces.iter().find(|i| i.module == "Main").expect("Main iface");
    assert!(
        main_iface.assumptions.declared.is_empty(),
        "using preconditions must have zero trust cost, got: {:?}",
        main_iface.assumptions.declared
    );

    // Violated `using` precondition is statically rejected.
    expect_err(
        "using-precond-violated",
        r#"
module Main where
  foreign import ccall "fix_div_using" c-div
    :: using (d /= 0) => (n :: I64) -> (d :: I64) ->{Foreign Fix, Diverge} I64

  main :: Unit ->{Foreign Fix, Diverge} Int
  main _ = if c-div 10 0 == 0 then 0 else 1
"#,
        "/= 0",
    );

    // Unproved `using` precondition on variable is statically rejected.
    expect_err(
        "using-precond-unproved",
        r#"
module Main where
  foreign import ccall "fix_span" c-span
    :: using (lo <= hi) => (lo :: I64) -> (hi :: I64) ->{Foreign Fix, Diverge} I64

  bad :: I64 -> I64 ->{Foreign Fix, Diverge} I64
  bad a b = c-span a b
"#,
        "<=",
    );
}

// -------------------------------------- 2. Trusted postconditions & manifest

#[test]
fn trust_contract_enables_refined_foreign_results_and_records_assumptions() {
    let o = c_fixture(
        "trust_postconds",
        r#"
#include <stdint.h>
int64_t fix_make_nz(int64_t x) { return x == 0 ? 1 : x; }
int64_t fix_make_port(int64_t x) { return (x >= 1 && x <= 65535) ? x : 8080; }
int64_t fix_clamp_at(int64_t n) { return n > 0 ? n - 1 : n; }
int64_t fix_nonneg(int64_t x) { return x < 0 ? -x : x; }
"#,
    );
    let src = r#"
module Main where
  #[trust-contract]
  foreign import ccall "fix_make_nz" c-make-nz
    :: I64 ->{Foreign Fix, Diverge} NonZero I64

  #[trust-contract("returns valid TCP port 1..=65535")]
  foreign import ccall "fix_make_port" c-make-port
    :: I64 ->{Foreign Fix, Diverge} InRange 1 65535 I64

  #[trust-contract="clamps result to at most n"]
  foreign import ccall "fix_clamp_at" c-clamp-at
    :: (n :: I64) ->{Foreign Fix, Diverge} refined (r <= n) I64

  #[trust-contract "returns non-negative I64"]
  foreign import ccall "fix_nonneg" c-nonneg
    :: I64 ->{Foreign Fix, Diverge} refined (r >= 0) I64

  consume-nz :: NonZero I64 -> I64
  consume-nz x = unrefine x

  consume-port :: using (1 <= p, p <= 65535) => (p :: I64) -> I64
  consume-port p = p

  consume-le :: using (r <= n) => (n :: I64) -> (r :: I64) -> I64
  consume-le n r = n

  consume-nonneg :: using (x >= 0) => (x :: I64) -> I64
  consume-nonneg x = x

  main :: Unit ->{Foreign Fix, Diverge} Int
  main _ =
    let a = consume-nz (c-make-nz 7) in
    let b = consume-port (c-make-port 443) in
    let c = consume-le 10 (c-clamp-at 10) in
    let d = consume-nonneg (c-nonneg (-5)) in
    if a == 7 && b == 443 && c == 10 && d == 5 then 0 else 1
"#;
    expect_ok("trust-contract-all-spellings-run", src, &[&o], 0);

    let ifaces = check_source_interfaces(src, "Main.cinch").expect("interfaces");
    let main_iface = ifaces.iter().find(|i| i.module == "Main").expect("Main iface");
    let declared = &main_iface.assumptions.declared;
    assert_eq!(declared.len(), 4, "expected 4 trusted contract entries, got: {declared:?}");
    assert!(
        declared.iter().any(|e| e.starts_with("foreign-contract:fix_make_nz:") && !e.contains("reason:")),
        "bare #[trust-contract] entry missing: {declared:?}"
    );
    assert!(
        declared.iter().any(|e| e.starts_with("foreign-contract:fix_make_port:")
            && e.contains("(reason: returns valid TCP port 1..=65535)")),
        "parenthesized reason entry missing: {declared:?}"
    );
    assert!(
        declared.iter().any(|e| e.starts_with("foreign-contract:fix_clamp_at:")
            && e.contains("(reason: clamps result to at most n)")),
        "equals reason entry missing: {declared:?}"
    );
    assert!(
        declared.iter().any(|e| e.starts_with("foreign-contract:fix_nonneg:")
            && e.contains("(reason: returns non-negative I64)")),
        "space-quoted reason entry missing: {declared:?}"
    );
}

#[test]
fn trust_contract_is_recorded_transitively_in_manifest() {
    let dir = common::project(
        "ffi-trust-transitive",
        &[
            (
                "NativeLib.cinch",
                r#"
module NativeLib where
  export read-count

  #[trust-contract("POSIX read returns -1..=count")]
  foreign import ccall "fix_read_count" read-count
    :: (count :: I64) ->{Foreign Posix, Diverge} refined (r <= count) I64
"#,
            ),
            (
                "Main.cinch",
                r#"
module Main where
  import NativeLib (read-count)

  check-bound :: using (got <= limit) => (limit :: I64) -> (got :: I64) -> I64
  check-bound limit got = got

  main :: Unit ->{Foreign Posix, Diverge} Int
  main _ = if check-bound 64 (read-count 64) == 0 then 0 else 1
"#,
            ),
        ],
    );
    let status = common::drive(Mode::Check, &dir, "Main.cinch", None);
    assert!(status.is_ok(), "multi-module check failed: {status:?}");

    let manifest_path = dir.join("build/Main.manifest.json");
    let manifest_text = std::fs::read_to_string(&manifest_path)
        .unwrap_or_else(|e| panic!("read {}: {e}", manifest_path.display()));
    assert!(
        manifest_text.contains("foreign-contract:fix_read_count:"),
        "manifest must transitively record foreign-contract in assumptions.declared:\n{manifest_text}"
    );
    assert!(
        manifest_text.contains("(reason: POSIX read returns -1..=count)"),
        "manifest must preserve the audit reason:\n{manifest_text}"
    );
    common::cleanup(&dir);
}

// ----------------------------------------- 3. Rejections & JPL profile rules

#[test]
fn refined_foreign_result_without_trust_contract_is_rejected_helpfully() {
    expect_err(
        "missing-trust-contract",
        r#"
module Main where
  foreign import ccall "external_port" ext-port
    :: I64 ->{Foreign Lib, Diverge} InRange 1 65535 I64
"#,
        "#[trust-contract]",
    );

    // Existing Cinch runtime `cinch_*` externs remain allowed without `#[trust-contract]`.
    let runtime_ok = r#"
module Main where
  foreign import ccall "cinch_clock_monotonic_ns" mono-ns
    :: () ->{Foreign Lib, Diverge} InRange 0 9223372036854775807 I64

  main :: Unit ->{Foreign Lib, Diverge} Int
  main _ = if unrefine (mono-ns ()) >= 0 then 0 else 1
"#;
    check_sources(runtime_ok, "<test>").expect("cinch_* runtime extern with refined result must keep working");
}

#[test]
fn trust_contract_invalid_placements_and_arguments_are_rejected() {
    // Non-refined return type on foreign import.
    expect_err(
        "trust-contract-plain-return",
        r#"
module Main where
  #[trust-contract]
  foreign import ccall "fix_plain" c-plain
    :: NonZero I64 ->{Foreign Fix, Diverge} I64
"#,
        "requires a refined return type",
    );

    // Non-C-ABI refined return type even with #[trust-contract].
    expect_err(
        "trust-contract-non-c-abi-return",
        r#"
module Main where
  #[trust-contract]
  foreign import ccall "fix_nat" c-nat
    :: I64 ->{Foreign Fix, Diverge} NonZero Nat
"#,
        "no C representation",
    );

    // Ordinary function declaration.
    expect_err(
        "trust-contract-on-fn",
        r#"
module Main where
  #[trust-contract]
  f :: I64 -> I64
  f x = x
"#,
        "foreign import",
    );

    // Data declaration.
    expect_err(
        "trust-contract-on-data",
        r#"
module Main where
  #[trust-contract]
  data Foo where
    MkFoo :: Foo
"#,
        "foreign import",
    );

    // Foreign export.
    expect_err(
        "trust-contract-on-export",
        r#"
module Main where
  f :: I64 -> NonZero I64
  f x = NonZero (1 :: I64) (decide (NonZero (1 :: I64)))

  #[trust-contract]
  foreign export ccall "fix_f" f :: I64 -> NonZero I64
"#,
        "foreign export",
    );

    // Compiler intrinsic.
    expect_err(
        "trust-contract-on-intrinsic",
        r#"
module Main where
  #[trust-contract]
  foreign import ccall "cinch.prim.eqBool" my-eq :: Bool -> Bool -> Bool
"#,
        "compiler intrinsic",
    );

    // Duplicate #[trust-contract].
    expect_err(
        "trust-contract-duplicate",
        r#"
module Main where
  #[trust-contract]
  #[trust-contract("second")]
  foreign import ccall "fix_dup" c-dup
    :: I64 ->{Foreign Fix, Diverge} NonZero I64
"#,
        "two `trust-contract` attributes",
    );

    // Empty / non-string argument.
    expect_err(
        "trust-contract-empty-reason",
        r#"
module Main where
  #[trust-contract("")]
  foreign import ccall "fix_empty" c-empty
    :: I64 ->{Foreign Fix, Diverge} NonZero I64
"#,
        "non-empty quoted audit reason",
    );
    expect_err(
        "trust-contract-unquoted-reason",
        r#"
module Main where
  #[trust-contract(123)]
  foreign import ccall "fix_num" c-num
    :: I64 ->{Foreign Fix, Diverge} NonZero I64
"#,
        "non-empty quoted audit reason",
    );
}

#[test]
fn jpl_profile_rejects_trust_contract_but_allows_checked_preconditions() {
    // Under #[profile("jpl")], #[trust-contract] is rejected.
    expect_err(
        "jpl-rejects-trust-contract",
        r#"
#[profile("jpl")]
module Main where
  #[trust-contract("external promise")]
  foreign import ccall "fix_nz" c-nz
    :: I64 ->{Foreign Fix, Diverge} NonZero I64

  main :: Unit ->{Foreign Fix, Diverge} Int
  main _ = if unrefine (c-nz 1) == 1 then 0 else 1
"#,
        "jpl",
    );

    // Under #[profile("jpl")], a foreign import with ONLY parameter preconditions
    // has zero trust cost and checks cleanly!
    let jpl_precond_ok = r#"
#[profile("jpl")]
module Main where
  export c-div

  foreign import ccall "fix_div_i64" c-div
    :: I64 -> NonZero I64 ->{Foreign Fix, Diverge} I64
"#;
    check_sources(jpl_precond_ok, "<test>")
        .expect("parameter-only preconditions on foreign import should check under #[profile(\"jpl\")]");
}

// ----------------------------------------- 4. Symmetric foreign export rules

#[test]
fn foreign_export_allows_proved_refined_result_and_rejects_refined_params() {
    let o = c_fixture(
        "export_refined",
        r#"
#include <stdint.h>
extern int64_t cinch_exit_check(int64_t);
extern int64_t fix_export_nz(int64_t);
int main(void) {
    int code = 0;
    if (fix_export_nz(0) != 1) code = 1;
    else if (fix_export_nz(41) != 41) code = 2;
    return (int)cinch_exit_check(code);
}
"#,
    );
    let src = r#"
module Main where
  export-nz :: I64 -> NonZero I64
  export-nz x = case decide (NonZero x) of
    Yes w -> NonZero x w
    No _ -> NonZero (1 :: I64) (decide (NonZero (1 :: I64)))

  foreign export ccall "fix_export_nz" export-nz :: I64 -> NonZero I64
"#;
    expect_ok("export-refined-result-run", src, &[&o], 0);

    // Refined parameter on foreign export must be rejected.
    expect_err(
        "export-refined-param-rejected",
        r#"
module Main where
  take-nz :: NonZero I64 -> I64
  take-nz x = unrefine x

  foreign export ccall "fix_take_nz" take-nz :: NonZero I64 -> I64
"#,
        "foreign export cannot have a refined parameter",
    );

    // `using` precondition on foreign export must be rejected.
    expect_err(
        "export-using-precond-rejected",
        r#"
module Main where
  take-pos :: using (x > 0) => (x :: I64) -> I64
  take-pos x = x

  foreign export ccall "fix_take_pos" take-pos :: using (x > 0) => (x :: I64) -> I64
"#,
        "foreign export cannot have a `using` precondition",
    );
}
