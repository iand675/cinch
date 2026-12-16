//! The wide scalars `I128` and `U128` (`design/wide-scalars.md`): the
//! `Wide` representation class, 128-bit literals, and the operations of
//! `Data.Wide`. Phase 1 lands in increments: what the emitter lowers runs
//! here against real hardware, and every position it does not lower yet
//! is refused by name rather than miscompiled, which these tests pin too.

mod common;

use common::source_frontend::{check_sources, run_source, run_source_objects};

fn run_ok(name: &str, src: &str) {
    match run_source(src) {
        Ok(code) => assert_eq!(code, 0, "{name}: expected exit 0, got {code}"),
        Err(e) => panic!("{name}: compilation failed: {e}"),
    }
}

/// Code generation refuses `src` with a message containing `needle`.
fn expect_refused(name: &str, src: &str, needle: &str) {
    let program = cinch::driver::check_sources(src, "<test>").unwrap_or_else(|e| panic!("{name}: check failed: {e}"));
    match cinch::codegen::emit(&program) {
        Ok(_) => panic!("{name}: expected code generation to refuse it"),
        Err(e) => {
            let msg = e.to_string();
            assert!(msg.contains(needle) && msg.contains("design/wide-scalars.md"), "{name}: unexpected refusal: {msg}");
        }
    }
}

fn program(ty: &str, literal: &str) -> String {
    common::cinch_corpus::fill(&common::cinch_corpus::source("wide", "program"), &[("_n_ty", &(ty).to_string()), ("_n_literal", &(literal).to_string())])
}

fn expect_checks(ty: &str, literal: &str) {
    if let Err(e) = check_sources(&program(ty, literal), "wide") {
        panic!("{ty} literal {literal} must check: {e}");
    }
}

fn expect_out_of_range(ty: &str, literal: &str) {
    match check_sources(&program(ty, literal), "wide") {
        Ok(_) => panic!("{ty} literal {literal} must be out of range"),
        Err(e) => {
            let msg = e.to_string();
            assert!(
                msg.contains(&format!("integer literal {literal} is out of range for {ty}")),
                "{ty} literal {literal}: unexpected error {msg}"
            );
        }
    }
}

#[test]
fn i128_literals_are_range_checked_exactly() {
    // The bounds are -2^127 and 2^127 - 1; the checker's word path
    // computes in `i128` and cannot state them, so the wide path checks
    // a sign and a `u128` magnitude.
    expect_checks("I128", "170141183460469231731687303715884105727");
    expect_checks("I128", "-170141183460469231731687303715884105728");
    expect_checks("I128", "0");
    expect_checks("I128", "-1");
    expect_out_of_range("I128", "170141183460469231731687303715884105728");
    expect_out_of_range("I128", "-170141183460469231731687303715884105729");
}

#[test]
fn u128_literals_are_range_checked_exactly() {
    // `U128`'s maximum, 2^128 - 1, is beyond every `i128`.
    expect_checks("U128", "340282366920938463463374607431768211455");
    expect_checks("U128", "0");
    expect_out_of_range("U128", "340282366920938463463374607431768211456");
    expect_out_of_range("U128", "-1");
}

#[test]
fn wide_arithmetic_runs_at_128_bits() {
    // Every operand and result is an `i128`: products past 2^64, the wrap
    // at 2^128, the bounds' wrap, saturation in each direction, signed and
    // unsigned order, and the bitwise complement. Each check exits with
    // its own code, so a failure names the operation.
    run_ok(
        "wide-arithmetic",
        common::cinch_corpus::source("wide", "wide_arithmetic_runs_at_128_bits"),
    );
}

#[test]
fn wide_values_flow_through_loops_joins_and_tail_groups() {
    // A self tail call over wide parameters is a loop that stores `i128`
    // slots; a value-position `if` delivers a wide value through a typed
    // destination; and a mutually recursive pair with wide parameters
    // (kept apart from the inliner) is one tail group, kept out of the
    // word-typed worker widening and still `musttail` between identical
    // `i128` prototypes, so 100001 levels of it run in constant stack.
    run_ok(
        "wide-control",
        common::cinch_corpus::source("wide", "wide_values_flow_through_loops_joins_and_tail_groups"),
    );
}

#[test]
fn wide_fields_take_two_words_in_records_tuples_and_generic_copies() {
    // A record mixing word and wide fields lays out 1 + 2 + 1 + 2 words,
    // so every field after a wide one is projected at its word offset; a
    // tuple component and a generic constructor reached at `I128` (the
    // collector's `@W` copy) hold an `i128`; and the checked families
    // answer `Option` through `Some@W`, a two-word field.
    run_ok("wide-fields", common::cinch_corpus::source("wide", "wide_fields_take_two_words_in_records_tuples_and_generic_copies"));
}

#[test]
fn a_counted_field_after_a_wide_one_is_found_by_its_map() {
    // The pointer map describes words: the wide field is two raw words,
    // so the `String` after it is word 2, and reclamation counts it
    // there. A map that put it at word 1 would read half the `i128` as a
    // pointer.
    run_ok(
        "wide-map",
        common::cinch_corpus::source("wide", "a_counted_field_after_a_wide_one_is_found_by_its_map"),
    );
}

#[test]
fn wide_values_cross_the_apply_frame_boxed() {
    // Every word position holds a wide value boxed: a wide function used
    // as a value is saturated by its apply stub, which unboxes the frame's
    // argument and boxes the result; a lambda's wide parameter, a wide
    // value it captures (a closure's saved word), a partial application of
    // a wide primitive, and a generic `mapL` reached at `@WW` all cross
    // the frame through the edge pass's boxes.
    run_ok("wide-closures", common::cinch_corpus::source("wide", "wide_values_cross_the_apply_frame_boxed"));
}

#[test]
fn eq_and_ord_instances_work_directly_and_through_dictionaries() {
    // `==` and `<` at `I128`/`U128` (signed and unsigned order), and the
    // same methods reached through `Ord a`/`Eq a` dictionaries from
    // generic code, whose method calls go through the apply frame.
    run_ok("wide-classes", common::cinch_corpus::source("wide", "eq_and_ord_instances_work_directly_and_through_dictionaries"));
}

#[test]
fn shifts_rotates_bit_scans_and_bits_work_at_128_bits() {
    // A wrapping shift reduces its `U32` count modulo 128 and a checked
    // one answers `None` at 128; `shr` is arithmetic on `I128` and logical
    // on `U128`; rotates are total; the bit scans count to 128 (the zero
    // value's leading and trailing zeros are the width); `reverse-bits` and
    // `swap-bytes` act on all 16 bytes; and the `Bits` methods reach the
    // same primitives.
    run_ok("wide-bits", common::cinch_corpus::source("wide", "shifts_rotates_bit_scans_and_bits_work_at_128_bits"));
}

#[test]
fn conversions_with_every_numeric_type_respect_their_families() {
    // Widening from signed and unsigned words, checked narrowing at both
    // ends of `I64`, saturation from `U128`'s maximum, wrapping to `U8`,
    // `I128`/`U128` in each direction (the upper half of `U128` is above
    // every `I128`; a negative `I128` is below every `U128`), and floats:
    // an exact round trip at 2^100, NaN refused by `checked` and zero
    // under `saturating`, and 2^128 and a negative `F32` saturating.
    run_ok("wide-conversions", common::cinch_corpus::source("wide", "conversions_with_every_numeric_type_respect_their_families"));
}

#[test]
fn int_nat_conversions_and_show_cross_the_runtime_at_128_bits() {
    // The bignum runtime takes and gives `__int128`: `I128`'s minimum and
    // `U128`'s maximum become the `Int` and `Nat` of the same value, the
    // checked forms answer `None` one past each bound (and for a negative
    // `Int` at `U128`), and `Show` prints the decimal through `Int`.
    run_ok("wide-bignum", common::cinch_corpus::source("wide", "int_nat_conversions_and_show_cross_the_runtime_at_128_bits"));
}

#[test]
fn int128_crosses_the_c_boundary_both_ways() {
    // `I128`/`U128` are C's `__int128`/`unsigned __int128`, crossing as
    // LLVM `i128` (clang's own spelling): an import's wrapper takes and
    // gives the `i128` it holds, and an export's entry is called from C
    // with one, including mixed with a word argument.
    let dir = std::env::temp_dir().join(format!("cinch-wide-ffi-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("scratch dir");
    let c_path = dir.join("w.c");
    let o_path = dir.join("w.o");
    std::fs::write(&c_path, r#"
__int128 dbl(__int128 x) { return x * 2; }
unsigned __int128 top(void) { return ~(unsigned __int128)0; }
extern __int128 cinch_neg(__int128 x);
extern unsigned __int128 cinch_hi(unsigned __int128 x, long shift);
long long back(void) {
  __int128 big = ((__int128)1) << 100;
  if (cinch_neg(big) != -big) return 1;
  if (cinch_hi(~(unsigned __int128)0, 64) != (unsigned __int128)0xFFFFFFFFFFFFFFFFull) return 2;
  return 0;
}
"#).expect("write fixture");
    let clang = std::env::var("CINCH_CLANG").unwrap_or_else(|_| "clang".to_string());
    let status = std::process::Command::new(&clang).arg("-c").arg(&c_path).arg("-o").arg(&o_path).status().expect("run clang");
    assert!(status.success(), "clang failed to compile the C fixture");
    let o = o_path.to_string_lossy().into_owned();
    match run_source_objects(common::cinch_corpus::source("wide", "int128_crosses_the_c_boundary_both_ways"), &[&o]) {
        Ok(code) => assert_eq!(code, 0, "wide FFI: expected exit 0, got {code}"),
        Err(e) => panic!("wide FFI: compilation failed: {e}"),
    }
}

#[test]
fn unlowered_wide_positions_are_refused_by_name() {
    // A `repr(C)` record's wide field is a C `__int128` at its recorded
    // offset, which is the foreign boundary's increment: refused, naming
    // the unit, rather than laid out as two Cinch words.
    expect_refused(
        "wide-repr-c",
        common::cinch_corpus::source("wide", "unlowered_wide_positions_are_refused_by_name"),
        "boundary-layout",
    );
}

/// Compile a wide-value consumer with poisoned frees and verify every allocation is released.
fn run_counted_wide_case(source: &str) -> String {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("Main.cinch"), source).unwrap();
    let executable = directory.path().join("consumer");
    let profile = cinch::core::TargetProfile {
        reclaim: true,
        rc_debug: true,
        ..cinch::core::TargetProfile::native()
    };
    common::drive_with_profile(
        cinch::driver::Mode::Build,
        cinch::check::StageMode::Refresh,
        directory.path(),
        "Main.cinch",
        Some(executable.clone()),
        &profile,
    )
    .unwrap();
    let output = std::process::Command::new(&executable)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "16M")
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stderr).contains("leaked=0"));
    std::fs::read_to_string(executable.with_extension("ll")).unwrap()
}

/// Borrowed arguments die after their call, while its return retains the full i128 carrier.
#[test]
fn borrowed_wide_results_release_temporary_buffers_without_boxing() {
    run_counted_wide_case(
        common::cinch_corpus::source("wide", "borrowed_wide_results_release_temporary_buffers_without_boxing"),
    );
}

/// Shared wide-returning subterms retain tail calls through loops deeper than the native stack.
#[test]
fn extracted_wide_returns_keep_a_constant_stack() {
    let steps = (1..=20)
        .map(|i| format!("      let x{i} = wrapping-add-u128 x{} 1 in\n", i - 1))
        .collect::<String>();
    let source = common::cinch_corpus::fill(&common::cinch_corpus::source("wide", "extracted_wide_returns_keep_a_constant_stack"), &[("steps", &(steps).to_string())]);
    let ir = run_counted_wide_case(&source);
    assert!(
        ir.lines().any(|line| line.starts_with("define ")
            && line.contains("i128 @")
            && line.contains(".shared")),
        "the repeated wide body must actually reach a shared helper"
    );
    assert!(
        !ir.contains("<builtin>.WideBox"),
        "direct wide returns must stay unboxed"
    );
}

#[test]
fn u128_and_i128_work_as_numeric_index_carriers() {
    run_ok(
        "wide-numeric-index",
        common::cinch_corpus::source("wide", "u128_and_i128_work_as_numeric_index_carriers"),
    );
}

#[test]
fn u128_refinement_rejects_unproved_divisor_and_zero_literal() {
    let bad_zero = common::cinch_corpus::source("wide", "u128_refinement_rejects_unproved_divisor_and_zero_literal");
    assert!(
        check_sources(bad_zero, "wide-div-zero").is_err(),
        "div-u128 by literal 0 must be rejected"
    );

    let bad_unguarded = common::cinch_corpus::source("wide", "u128_refinement_rejects_unproved_divisor_and_zero_literal_2");
    assert!(
        check_sources(bad_unguarded, "wide-div-unguarded").is_err(),
        "div-u128 with unproved divisor must be rejected"
    );
}
