//! Deterministic pure parallelism in the seed (`design/parallel-evaluation.md`
//! section 2): `parBoth`, `parTabulate` and `parMap` type, check their
//! callbacks' effects and captures, lower to the runtime's work-stealing
//! entries (or the cooperative backend's sequential readings), and give the
//! same answers for every `CINCH_THREADS` value.
//!
//! The tests build a program once and run the executable several times under
//! different worker counts, so the measurement is of the artifact rather than
//! of the compiler.

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const ARRAY_SOURCE: &str = include_str!("../prelude/data/array.cinch");

/// Participant configuration is a pure source hint with the ordinary Unit result.
fn workers_program_src() -> &'static str {
    common::cinch_corpus::source("parallel", "workers_program")
}

/// The Native and cooperative profiles use their matched existing runtime setter.
#[test]
fn par_workers_has_a_pure_source_contract_and_matched_runtime_entries() {
    use cinch::check::StageMode;
    use cinch::core::{ArtifactProfile, TargetProfile};
    use cinch::driver::Mode;
    let dir = project("parallel_workers_contract", workers_program_src());
    common::check(&dir, "Main.cinch").expect("Nat -> Unit participant configuration is pure source");
    for (profile, expected, forbidden) in [
        (TargetProfile::native(), "cinch_par_set_workers", "cinch_coop_par_set_workers"),
        (TargetProfile::wasm32(ArtifactProfile::CoreWasm), "cinch_coop_par_set_workers", "cinch_par_set_workers"),
    ] {
        let output = dir.join(format!("{expected}.ll"));
        common::drive_with_profile(Mode::EmitIr, StageMode::Refresh, &dir, "Main.cinch", Some(output.clone()), &profile)
            .expect("emit the selected participant configuration backend");
        let ir = std::fs::read_to_string(output).unwrap();
        assert!(ir.contains("call i64 @cinch_nat_to_len("), "count must cross the checked Nat length bridge");
        assert!(ir.contains(&format!("call i64 @{expected}(")), "missing {expected}");
        assert!(!ir.contains(&format!("call i64 @{forbidden}(")), "mixed scheduling backends");
    }
    common::cleanup(&dir);
}

/// Full application remains mandatory and the participant count keeps its Nat carrier.
#[test]
fn par_workers_refuses_wrong_arity_carrier_and_first_class_uses() {
    for (label, body, expected) in [
        ("oversaturated", common::cinch_corpus::source("parallel", "par_workers_refuses_wrong_arity_carrier_and_first_class_uses_2"), "parWorkers takes exactly one participant count"),
        ("wrong carrier", common::cinch_corpus::source("parallel", "par_workers_refuses_wrong_arity_carrier_and_first_class_uses_3"), "Nat"),
        ("first-class alias", common::cinch_corpus::source("parallel", "par_workers_refuses_wrong_arity_carrier_and_first_class_uses_4"), "parWorkers must be applied directly to its participant count"),
        ("higher-order argument", common::cinch_corpus::source("parallel", "par_workers_refuses_wrong_arity_carrier_and_first_class_uses"), "parWorkers must be applied directly to its participant count"),
    ] {
        let body = body.lines().map(|line| {
            let line = line.strip_prefix("  ").unwrap_or(line);
            if line.contains(" :: ") {
                let indentation = &line[..line.len() - line.trim_start().len()];
                format!("{indentation}-- | Exercise a participant configuration boundary.\n{line}")
            } else { line.to_owned() }
        }).collect::<Vec<_>>().join("\n");
        let body = body.lines().map(|line| format!("  {line}")).collect::<Vec<_>>().join("\n");
        let source = format!("-- | Refuse an invalid participant scheduling hint.\n{body}\n");
        let dir = project("parallel_workers_refusal", &source);
        let error = common::check(&dir, "Main.cinch").expect_err(label);
        assert!(error.contains(expected), "{label}: {error}");
        common::cleanup(&dir);
    }
}

/// A matching display name does not turn local or qualified ordinary functions into intrinsics.
#[test]
fn par_workers_shadowing_preserves_local_and_defining_bindings() {
    let source = common::cinch_corpus::source("parallel", "par_workers_shadowing_preserves_local_and_defining_bindings");
    let dir = project("parallel_workers_shadowing", source);
    common::check(&dir, "Main.cinch").expect("ordinary source names retain their arity and first-class contract");
    common::cleanup(&dir);
}

/// Counted Nat arguments follow the primitive's ordinary checked ownership convention.
#[test]
fn par_workers_runs_with_checked_count_ownership() {
    use cinch::check::StageMode;
    use cinch::core::TargetProfile;
    use cinch::driver::Mode;
    let source = common::cinch_corpus::source("parallel", "par_workers_runs_with_checked_count_ownership");
    let directory = project("parallel_workers_owned_count", source);
    let executable = directory.join("workers");
    let profile = TargetProfile { reclaim: true, rc_debug: true, ..TargetProfile::native() };
    common::drive_with_profile(Mode::Build, StageMode::Refresh, &directory, "Main.cinch", Some(executable.clone()), &profile)
        .expect("build participant configuration with checked ownership");
    for poison in [false, true] {
        let output = Command::new(&executable)
            .arg("fresh")
            .env("CINCH_HEAP_LIMIT", if poison { "256M" } else { "32M" })
            .env("CINCH_STACK_SIZE", "8M").env("CINCH_LEAK_CHECK", "1")
            .env("CINCH_RC_DEBUG", if poison { "1" } else { "0" }).output().unwrap();
        let error = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(0), "{error}");
        assert!(error.contains("cinch-leak: live=0 immortal=0 leaked=0"), "{error}");
    }
    common::cleanup(&directory);
}

/// `Data.Array` is a source module a program ships beside its entry (it is
/// not in the embedded base package), and `parMap` lowers through its two
/// conversions, so every program here carries it.
fn project(tag: &str, source: &str) -> PathBuf {
    common::project(
        tag,
        &[("data/array.cinch", ARRAY_SOURCE), ("Main.cinch", source)],
    )
}

fn build(tag: &str, source: &str) -> (PathBuf, PathBuf) {
    let dir = project(tag, source);
    let exe = common::build(&dir, "Main.cinch", "program").expect("build the parallel program");
    (dir, exe)
}

struct Run {
    code: i32,
    stdout: String,
    stderr: String,
    wall: Duration,
}

/// Run the artifact with `threads` participants (unset: the runtime's
/// default) and the reclaiming diagnostics on. The leak report is asserted
/// here, so every call site checks it: a parallel call that leaks a block at
/// any worker count fails the test that ran it.
fn run(exe: &Path, threads: Option<u32>) -> Run {
    let mut command = Command::new(exe);
    if let Some(n) = threads {
        command.env("CINCH_THREADS", n.to_string());
    }
    let started = Instant::now();
    let output = command
        // Sixteen participants each hold a working set, so the suites'
        // default 32M cap is too small for the parallel peak.
        .env("CINCH_HEAP_LIMIT", "512M")
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .expect("run the parallel program");
    let wall = started.elapsed();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert_eq!(
        stderr.matches("cinch-leak:").count(),
        1,
        "expected exactly one leak report at {threads:?} participants, got: {stderr}"
    );
    assert!(
        stderr.contains(" leaked=0"),
        "expected zero leaked blocks at {threads:?} participants, got: {stderr}"
    );
    Run {
        code: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr,
        wall,
    }
}

fn expect_ok(name: &str, source: &str, expected: i32) {
    let (dir, exe) = build(name, source);
    let out = run(&exe, None);
    assert_eq!(out.code, expected, "{name}: {}", out.stderr);
    common::cleanup(&dir);
}

fn expect_err(name: &str, source: &str, needle: &str) {
    let dir = project(name, source);
    let build = common::build(&dir, "Main.cinch", "program");
    let message = match build {
        Ok(_) => panic!("{name}: expected a refusal containing {needle:?}, but the program built"),
        Err(message) => message,
    };
    assert!(
        message.contains(needle),
        "{name}: refusal {message:?} does not contain {needle:?}"
    );
    common::cleanup(&dir);
}

/// A program whose stdout is one byte per check ('A' for agreement, 'B' on
/// disagreement) and whose exit code is 0 when every check agreed. It covers
/// all three primitives on a large input, so one run is a determinism
/// witness for the family.
fn checked_program_src() -> &'static str {
    common::cinch_corpus::source("parallel", "checked_program")
}

#[test]
fn the_checksum_is_identical_at_every_worker_count() {
    let (dir, exe) = build("parallel_determinism", checked_program_src());
    let mut seen: Option<String> = None;
    for n in [1u32, 2, 4, 8, 16] {
        let out = run(&exe, Some(n));
        assert_eq!(out.code, 0, "N = {n}: {}", out.stderr);
        // The leak report is checked per run in `run`, and the text is
        // identical at every count, so the exception below is exhaustive.
        match &seen {
            None => seen = Some(out.stdout.clone()),
            Some(first) => assert_eq!(
                first, &out.stdout,
                "N = {n} produced different output than the first count"
            ),
        }
    }
    assert_eq!(seen.as_deref(), Some("AAA"), "every check agrees");
    common::cleanup(&dir);
}

#[test]
fn par_map_over_a_hundred_thousand_elements_equals_map() {
    // The default participant count, a large input, and the sequential
    // reference computed beside it.
    expect_ok(
        "parallel_map_large",
        common::cinch_corpus::source("parallel", "par_map_over_a_hundred_thousand_elements_equals_map"),
        0,
    );
}

#[test]
fn nested_par_both_fibonacci_agrees_with_the_sequential_reading() {
    expect_ok(
        "parallel_fib",
        common::cinch_corpus::source("parallel", "nested_par_both_fibonacci_agrees_with_the_sequential_reading"),
        0,
    );
}

#[test]
fn par_tabulate_returns_its_indices_in_order() {
    expect_ok(
        "parallel_tabulate",
        common::cinch_corpus::source("parallel", "par_tabulate_returns_its_indices_in_order"),
        0,
    );
}

/// The cancelling `parBoth` branch: a diverging branch is admitted (the
/// sequential reading already permits it, and `e` carries `Diverge`), and
/// the effect row check admits the mixed total/diverging pair.
#[test]
fn a_diverging_branch_is_admitted_beside_a_total_one() {
    let dir = project(
        "parallel_diverge",
        common::cinch_corpus::source("parallel", "a_diverging_branch_is_admitted_beside_a_total_one"),
    );
    // It checks; it would not terminate, so it is never built or run.
    let checked = common::check(&dir, "Main.cinch");
    assert!(checked.is_ok(), "{checked:?}");
    common::cleanup(&dir);
}

// ------------------------------------------------------------------
// The cooperative backend (section 3.4): the Wasm artifact profile
// selects the sequential `cinch_coop_par_*` entries, and the entries
// themselves give the sequential reading (the runtime's own tests
// compare them with the native sequential loops).
// ------------------------------------------------------------------

#[test]
fn the_cooperative_profile_selects_the_sequential_entries() {
    use cinch::check::StageMode;
    use cinch::core::{ArtifactProfile, TargetProfile};
    use cinch::driver::Mode;
    let profile = TargetProfile::wasm32(ArtifactProfile::CoreWasm);
    let dir = project("parallel_coop", checked_program_src());
    let ir_path = dir.join("program.ll");
    common::drive_with_profile(
        Mode::EmitIr,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        Some(ir_path.clone()),
        &profile,
    )
    .expect("wasm32 IR emission");
    let ir = std::fs::read_to_string(&ir_path).expect("read the emitted IR");
    for entry in [
        "cinch_coop_par_both",
        "cinch_coop_par_tabulate",
        "cinch_coop_par_map_array",
    ] {
        assert!(
            ir.contains(&format!("call i64 @{entry}(")),
            "the cooperative artifact does not call {entry}"
        );
    }
    for entry in ["cinch_par_both", "cinch_par_tabulate", "cinch_par_map_array"] {
        assert!(
            !ir.contains(&format!("call i64 @{entry}(")),
            "the cooperative artifact calls the pooled entry {entry}"
        );
    }
    let object = dir.join("program.o");
    let clang = std::env::var_os("CINCH_CLANG").unwrap_or_else(|| "clang".into());
    let assembly = std::process::Command::new(clang)
        .args(["--target=wasm32-unknown-unknown", "-c"])
        .arg(&ir_path)
        .arg("-o")
        .arg(&object)
        .output()
        .expect("assemble the emitted Wasm IR");
    assert!(assembly.status.success(), "{}", String::from_utf8_lossy(&assembly.stderr));
    assert!(std::fs::read(object).expect("read Wasm object").starts_with(b"\0asm"));
    common::cleanup(&dir);
}

// ------------------------------------------------------------------
// Refusals (sections 2.2 and 2.3): each is a compile error with the
// documented rule.
// ------------------------------------------------------------------

#[test]
fn an_io_operation_in_a_callback_is_rejected() {
    expect_err(
        "parallel-io-callback",
        common::cinch_corpus::source("parallel", "an_io_operation_in_a_callback_is_rejected"),
        "a parBoth callback may perform only the parallel-safe row",
    );
}

#[test]
fn a_mut_borrow_capture_is_rejected() {
    expect_err(
        "parallel-mut-capture",
        common::cinch_corpus::source("parallel", "a_mut_borrow_capture_is_rejected"),
        "an exclusive `Mut` borrow cannot enter a parallel callback",
    );
}

#[test]
fn an_untransferred_bytes_capture_is_rejected() {
    expect_err(
        "parallel-bytes-capture",
        common::cinch_corpus::source("parallel", "an_untransferred_bytes_capture_is_rejected"),
        "a parallel capture must be Share",
    );
}

#[test]
fn a_memo_cell_capture_is_rejected() {
    expect_err(
        "parallel-memo-capture",
        common::cinch_corpus::source("parallel", "a_memo_cell_capture_is_rejected"),
        "a parBoth callback may perform only the parallel-safe row",
    );
}

#[test]
fn a_linear_capture_in_a_par_map_callback_is_rejected() {
    expect_err(
        "parallel-linear-map-capture",
        common::cinch_corpus::source("parallel", "a_linear_capture_in_a_par_map_callback_is_rejected"),
        "a parMap callback runs once per index, so b cannot move into it",
    );
}

#[test]
fn a_linear_capture_may_move_into_one_par_both_branch() {
    expect_ok(
        "parallel-linear-move",
        common::cinch_corpus::source("parallel", "a_linear_capture_may_move_into_one_par_both_branch"),
        0,
    );
}

#[test]
fn a_linear_capture_in_both_par_both_branches_is_rejected() {
    expect_err(
        "parallel-linear-both",
        common::cinch_corpus::source("parallel", "a_linear_capture_in_both_par_both_branches_is_rejected"),
        "used 2 time(s)",
    );
}

#[test]
fn a_function_parameter_callback_is_rejected() {
    expect_err(
        "parallel-function-parameter",
        common::cinch_corpus::source("parallel", "a_function_parameter_callback_is_rejected"),
        "is a function-typed binding whose captures are unknown",
    );
}

#[test]
fn the_builtins_are_not_first_class_values() {
    expect_err(
        "parallel-first-class",
        common::cinch_corpus::source("parallel", "the_builtins_are_not_first_class_values"),
        "parMap must be applied directly to check its parallel callback",
    );
}

// ------------------------------------------------------------------
// The `Share` judgement itself, pinned on both front ends.
//
// `Share` is structural (`design/parallel-evaluation.md` section 2.3,
// `design/ownership-and-usage.md` section 3, core specification section 7's
// ownership rules). The seed and the self-hosted checker disagreed in three
// places, and these tests are what keeps them agreeing:
//
// - a builtin array former (`Array`, `Tensor`, `Columnar`) has no `CoreData`
//   declaration, so a structural walk that reads only declarations refused
//   `Array Nat` as a capture even though its element is `Share`;
// - `parMap`'s element type must be `Share` (section 2.3), which the
//   self-hosted checker did not check at all;
// - `String` is `StrBuf :: Bytes -> String`, so it is not `Share`; the
//   self-hosted checker listed the printed name as a scalar.
//
// Every case here runs through `common::drive`, so the same assertion holds
// under the seed and under `CINCH_TEST_COMPILER`'s self-hosted frontend.
// ------------------------------------------------------------------

/// An immutable `Array` of a `Share` element is `Share`: the array is one
/// block read by every participant, and its element type is what decides
/// sharing (section 2.3). `Array` is a builtin former rather than a
/// declaration, so the structural walk must recurse into the argument.
#[test]
fn an_array_of_a_shareable_element_is_a_shareable_capture() {
    expect_ok(
        "parallel-share-array-capture",
        common::cinch_corpus::source("parallel", "an_array_of_a_shareable_element_is_a_shareable_capture"),
        0,
    );
}

/// The same fact one level down: a local ADT whose only field is an `Array`
/// of `Share` elements is `Share`, because the field is.
#[test]
fn a_declared_type_holding_an_array_is_a_shareable_capture() {
    expect_ok(
        "parallel-share-array-field",
        common::cinch_corpus::source("parallel", "a_declared_type_holding_an_array_is_a_shareable_capture"),
        0,
    );
}

/// `parMap`'s element type must be `Share`, because the input becomes one
/// array every participant reads (section 2.3). `Bytes` is a mutable
/// buffer, so an element of `Bytes` is refused; the seed has always refused
/// it and the self-hosted checker must too.
#[test]
fn a_par_map_over_bytes_elements_is_rejected() {
    expect_err(
        "parallel-share-element-bytes",
        common::cinch_corpus::source("parallel", "a_par_map_over_bytes_elements_is_rejected"),
        "parMap's element type must be Share",
    );
}

/// `Data.String.String` wraps a module-private immutable `Bytes` buffer
/// (`StrBuf :: Bytes -> String`), and `Symbol` is an immortal interned handle,
/// so both are `Share` (design/parallel-evaluation.md section 2.4). Both a
/// capture and a `parMap` element of `String` are therefore admitted, while
/// `Bytes` and user-defined `Bytes` wrappers (like `Sealed` below) remain
/// transfer-only.
#[test]
fn a_string_and_sym_capture_are_admitted() {
    expect_ok(
        "parallel-share-string-sym-capture",
        common::cinch_corpus::source("parallel", "a_string_and_sym_capture_are_admitted"),
        0,
    );
}

#[test]
fn a_par_map_over_string_elements_is_admitted() {
    let source = common::cinch_corpus::source("parallel", "a_par_map_over_string_elements_is_admitted");
    let (dir, exe) = build("parallel-share-element-string", source);
    for workers in [1, 2, 4] {
        let out = run(&exe, Some(workers));
        assert_eq!(out.code, 0, "workers={workers} stderr={}", out.stderr);
        assert_eq!(out.stdout, "OK", "workers={workers} stderr={}", out.stderr);
    }
    common::cleanup(&dir);
}


/// The negative control for the array cases: `Array` recurses into its
/// element, so an array of `Bytes` is still refused. Without this, teaching
/// the walk the array formers could be "any `Array` is `Share`", which would
/// be unsound for a mutable element.
#[test]
fn an_array_of_bytes_is_not_a_shareable_capture() {
    expect_err(
        "parallel-share-array-bytes",
        common::cinch_corpus::source("parallel", "an_array_of_bytes_is_not_a_shareable_capture"),
        "a parallel capture must be Share",
    );
}

#[test]
fn a_rigid_row_callback_is_rejected() {
    expect_err(
        "parallel-rigid-row",
        common::cinch_corpus::source("parallel", "a_rigid_row_callback_is_rejected"),
        "whose tail is a rigid row variable",
    );
}

// ------------------------------------------------------------------
// Scaling: 64 expensive items over one `parTabulate`.
// ------------------------------------------------------------------

#[test]
fn par_tabulate_over_sixty_four_expensive_items_scales() {
    let (dir, exe) = build(
        "parallel_scaling",
        common::cinch_corpus::source("parallel", "par_tabulate_over_sixty_four_expensive_items_scales"),
    );
    // Three repetitions per count, reported as the minimum: the host also
    // runs other work, so a single reading is noisy by a factor of two.
    let mut table: Vec<(u32, Duration)> = Vec::new();
    for n in [1u32, 2, 4, 8] {
        let mut best = Duration::MAX;
        for _ in 0..3 {
            let out = run(&exe, Some(n));
            assert_eq!(out.code, 0, "N = {n}: {}", out.stderr);
            best = best.min(out.wall);
        }
        table.push((n, best));
    }
    let baseline = table[0].1;
    let report: Vec<String> = table
        .iter()
        .map(|(n, wall)| format!("N = {n}: {:.3}s ({:.2}x)", wall.as_secs_f64(), baseline.as_secs_f64() / wall.as_secs_f64()))
        .collect();
    eprintln!("parTabulate over 64 expensive items: {}", report.join(", "));
    if baseline > Duration::from_millis(300) {
        let eight = table.last().expect("N = 8").1;
        assert!(
            eight < baseline,
            "eight participants are not faster than one: {}",
            report.join(", ")
        );
    }
    common::cleanup(&dir);
}

/// An imported ADT whose field is another module's ADT is a shareable
/// capture.
///
/// `Share` is structural, so the judgement needs the constructor fields of
/// every type a capture reaches, including a type reached only through
/// another type's field. The seed resolves such a type through the loaded
/// interface. The self-hosted compiler does not: its reference set is
/// computed once, before anything is materialized, so a type named only by a
/// materialized type's field stays unmaterialized and the walk finds no
/// declaration for it. That divergence is pinned here from the seed's side,
/// so the bootstrap has a test to converge on; the bootstrap-side assertion
/// is `an_imported_field_type_is_named_in_the_refusal` in this file's
/// companion test, which records the diagnostic it produces until the closure
/// lands.
#[test]
fn an_imported_adt_field_is_a_shareable_capture() {
    let dir = common::project(
        "parallel-imported-adt-field",
        &[
            ("data/array.cinch", ARRAY_SOURCE),
            (
                "Lib.cinch",
                common::cinch_corpus::source("parallel", "an_imported_adt_field_is_a_shareable_capture"),
            ),
            (
                "Main.cinch",
                common::cinch_corpus::source("parallel", "an_imported_adt_field_is_a_shareable_capture_2"),
            ),
        ],
    );
    let built = common::build(&dir, "Main.cinch", "program");
    assert!(
        built.is_ok(),
        "an imported shareable ADT was refused as a parallel capture: {:?}",
        built.err()
    );
    common::cleanup(&dir);
}

/// The bootstrap's refusal names the type it could not read; the seed's does
/// not, and that divergence is the point of this test.
///
/// The generic message says the rule. A reader who sees only "a parallel
/// capture must be Share" cannot tell whether the type is genuinely mutable
/// or whether the compiler simply had no declaration to read. The
/// self-hosted compiler now says which type and why
/// (`Cinch.Typing.par-blocker-clause`); the seed still says only the rule.
/// This test drives the bootstrap frontend and asserts the improved message,
/// so the seed's message is a recorded divergence rather than an untested
/// difference.
///
/// The frontend is selected by `CINCH_TEST_COMPILER`, the same selector
/// `tooling/run_stage_targets.py` sets. With no selector this test is a
/// no-op rather than a failure, because the seed cannot satisfy it by
/// construction.
#[test]
fn the_bootstrap_refusal_names_the_unreadable_type() {
    if std::env::var_os("CINCH_TEST_COMPILER").is_none() {
        eprintln!("skipping: set CINCH_TEST_COMPILER to a bootstrap frontend to assert this");
        return;
    }
    let dir = common::project(
        "parallel-capture-names-type",
        &[
            ("data/array.cinch", ARRAY_SOURCE),
            (
                "Lib.cinch",
                common::cinch_corpus::source("parallel", "the_bootstrap_refusal_names_the_unreadable_type"),
            ),
            (
                "Main.cinch",
                common::cinch_corpus::source("parallel", "the_bootstrap_refusal_names_the_unreadable_type_2"),
            ),
        ],
    );
    let message = match common::build(&dir, "Main.cinch", "program") {
        Ok(_) => panic!("a Sealed capture built, but its Bytes field is not Share"),
        Err(message) => message,
    };
    assert!(
        message.contains("a parallel capture must be Share"),
        "the refusal lost the rule: {message:?}"
    );
    assert!(
        message.contains("has no checked declaration in this module"),
        "the refusal does not say the declaration was unavailable: {message:?}"
    );
    common::cleanup(&dir);
}

// The host instance's methods are the operations that lower them, resolved at
// the call site: a dictionary field body exists once and would record the
// classes of the method's own type parameters, while `PrimOp::Par` needs the
// caller's (design/parallelism-as-a-value.md). These two programs are the
// first user-level callers of the interface.
#[test]
fn the_host_instance_sets_the_participant_budget() {
    expect_ok(
        "parallel_workers",
        common::cinch_corpus::source("parallel", "the_host_instance_sets_the_participant_budget"),
        0,
    );
}

#[test]
fn the_host_instance_runs_both_branches() {
    expect_ok(
        "parallel_host_both",
        common::cinch_corpus::source("parallel", "the_host_instance_runs_both_branches"),
        0,
    );
}

// A container walk that splits its work across `parBoth`. This is the shape
// `parTraverse`/`parFoldMap` take when they are written where the callbacks
// are: the surface's operations are call-site elaborated, so a generic
// dictionary-carried traversal is not the mechanism (design section 4). What
// it shows is that a parallel fold over a container needs no new primitive.
#[test]
fn a_parallel_fold_over_a_list_agrees_with_the_sequential_reading() {
    expect_ok(
        "parallel_list_fold",
        common::cinch_corpus::source("parallel", "a_parallel_fold_over_a_list_agrees_with_the_sequential_reading"),
        0,
    );
}

/// Repeated borrowed callbacks keep their captured owner through every consuming apply.
#[test]
fn par_tabulate_keeps_a_counted_capture_alive_for_every_invocation() {
    expect_ok(
        "parallel_repeated_counted_capture",
        common::cinch_corpus::source("parallel", "par_tabulate_keeps_a_counted_capture_alive_for_every_invocation"),
        0,
    );
}
