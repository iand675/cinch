//! Reclamation (design/reclamation.md slice S6): compiled programs built
//! with reference counting (`TargetProfile::reclaim`) free what they
//! allocate. Each program runs under `CINCH_LEAK_CHECK=1`, which reports
//! `cinch-leak: live= immortal= leaked=` at exit and exits 74 when a
//! non-immortal block is still live, and again from a `rc_debug` build
//! under `CINCH_RC_DEBUG=1`, where a count operation on a freed block
//! traps (exit 71).

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::Mode;

mod common;
use common::drive_with_profile;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

fn project(tag: &str, src: &str) -> PathBuf {
    static N: AtomicU64 = AtomicU64::new(0);
    let n = N.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("cinch_rc_{tag}_{}_{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("project directory");
    std::fs::write(dir.join("Main.cinch"), src).expect("write source");
    dir
}

fn build(dir: &Path, debug: bool) -> PathBuf {
    let exe = dir.join(if debug { "prog_dbg" } else { "prog" });
    let profile = TargetProfile { reclaim: true, rc_debug: debug, ..TargetProfile::native() };
    drive_with_profile(Mode::Build, StageMode::Refresh, dir, "Main.cinch", Some(exe.clone()), &profile)
        .unwrap_or_else(|e| panic!("build failed: {e}"));
    exe
}

fn run(exe: &Path, env: &[(&str, &str)]) -> Output {
    let mut cmd = Command::new(exe);
    cmd.env("CINCH_HEAP_LIMIT", "512M").env_remove("CINCH_ALLOC_STATS");
    for (k, v) in env {
        cmd.env(k, v);
    }
    cmd.output().expect("spawn program")
}

fn field(out: &Output, prefix: &str, name: &str) -> u64 {
    let err = String::from_utf8_lossy(&out.stderr);
    let line = err.lines().find(|l| l.starts_with(prefix)).unwrap_or_else(|| panic!("no {prefix} line: {err}"));
    line.split_whitespace()
        .find_map(|w| w.strip_prefix(&format!("{name}=")))
        .and_then(|v| v.parse().ok())
        .unwrap_or_else(|| panic!("no {name} in {line}"))
}

/// Build `src` both ways, check the program exits `code` with
/// `leaked` blocks left, plainly and under the debug checks.
fn expect_leaked(tag: &str, src: &str, code: i32, leaked: u64) {
    expect_leaked_project(tag, src, &[], code, leaked);
}

/// `expect_leaked` for a project with `extra` modules beside `Main`.
/// `__DIR__` in `src` becomes the project directory, so a program doing
/// file IO keeps its files inside its own scratch directory.
fn expect_leaked_project(tag: &str, src: &str, extra: &[(&str, &str)], code: i32, leaked: u64) {
    let dir = project(tag, src);
    let main = src.replace("__DIR__", &dir.display().to_string());
    std::fs::write(dir.join("Main.cinch"), main).expect("write source");
    for (file, text) in extra {
        std::fs::write(dir.join(file), text).expect("write module");
    }
    for debug in [false, true] {
        let exe = build(&dir, debug);
        let mut env = vec![("CINCH_LEAK_CHECK", "1")];
        if debug {
            env.push(("CINCH_RC_DEBUG", "1"));
        }
        let out = run(&exe, &env);
        let n = field(&out, "cinch-leak:", "leaked");
        assert_eq!(n, leaked, "{tag} (debug {debug}): {out:?}");
        let want = if leaked == 0 { code } else { 74 };
        assert_eq!(out.status.code(), Some(want), "{tag} (debug {debug}): {out:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn large_constructor_reclaims_fields_in_multiple_mask_words() {
    // The two references straddle the descriptor's 64-bit mask boundary.
    let mut fields = vec!["I64"; 66];
    fields[16] = "Int";
    fields[65] = "Int";
    let mut values = vec!["0"; fields.len()];
    values[16] = "value";
    values[65] = "value";
    let mut patterns = vec!["_"; fields.len()];
    patterns[16] = "a";
    patterns[65] = "b";
    let source = format!(
        "data Packet\n  | Empty: Packet\n  | Full: {} -> Packet\nmake: Int -> Packet\nmake value = Full {}\ninspect: Packet -> Int\ninspect Empty = 0\ninspect (Full {}) = if a + b == 36893488147419103232 then 42 else 1\nmain: Int\nmain = inspect (make 18446744073709551616)\n",
        fields.join(" -> "), values.join(" "), patterns.join(" "),
    );
    expect_leaked("large-constructor", &source, 42, 0);
}

fn lists_src() -> &'static str {
    common::cinch_corpus::source("reclamation", "lists")
}

#[test]
fn lists_built_mapped_filtered_and_folded_are_freed() {
    expect_leaked("lists", lists_src(), 0, 0);
}

/// The other arm of the same switch: a profile that does not reclaim
/// (`--no-reclaim`, or `CINCH_RECLAIM=0`) emits no ownership operation at
/// all, so the very list the counted build frees stays live. Built through
/// `drive_with_profile`, which means the external frontend receives
/// `--no-reclaim` from `profile_request` and the Native driver reads the
/// profile field, so this test covers both translations of the one choice.
#[test]
fn a_profile_that_does_not_reclaim_emits_no_ownership_and_leaks() {
    let dir = project("leaky", lists_src());
    let exe = dir.join("prog_leaky");
    let profile = TargetProfile { reclaim: false, ..TargetProfile::native() };
    drive_with_profile(Mode::Build, StageMode::Refresh, &dir, "Main.cinch", Some(exe.clone()), &profile)
        .unwrap_or_else(|e| panic!("build failed: {e}"));
    let out = run(&exe, &[("CINCH_LEAK_CHECK", "1")]);
    // The program's own answer is still 0: nothing about its meaning
    // changed, only what it releases.
    let leaked = field(&out, "cinch-leak:", "leaked");
    assert!(leaked > 0, "a build that counts nothing must leave blocks live: {out:?}");
    assert_eq!(out.status.code(), Some(74), "the leak check must fail the exit: {out:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Every name a count operation can be spelled with, because the two
/// emitters behind `drive_with_profile` name their helpers differently:
/// `seed/src/codegen.rs` (the Native seed) defines
/// `cinch.rc.{dup,drop}.{obj,tobj}` plus the `cinch.rc.unique` test a drop
/// specialisation asks, while `compiler/Cinch.RuntimeIr.cinch`
/// (`count-helpers`) defines the two alwaysinline helpers
/// `cinch.typed.rc.{dup,drop}`. Both are the same decision from the same
/// `reclaim` flag, so the assertion names the whole set: a spelling that
/// is neither listed nor gated fails here instead of matching nothing.
const COUNT_HELPERS: &[&str] = &[
    "cinch.rc.dup.obj",
    "cinch.rc.dup.tobj",
    "cinch.rc.drop.obj",
    "cinch.rc.drop.tobj",
    "cinch.rc.unique",
    "cinch.typed.rc.dup",
    "cinch.typed.rc.drop",
];

/// The callee a call line names, or `None`. A call is `call void @f(...)`
/// or `%v = call i1 @f(...)`, so the form is the `call` keyword, not the
/// start of the line; a `define` names its callee too and is counted apart.
fn callee(line: &str) -> Option<&str> {
    let at = line.find(" @")?;
    let rest = &line[at + 2..];
    Some(&rest[..rest.find('(')?])
}

/// Whether `line` calls a helper named in [`COUNT_HELPERS`], whatever
/// result it binds.
fn calls_count_helper(line: &str) -> bool {
    let is_call = line.trim_start().starts_with("call ") || line.contains(" call ");
    is_call && callee(line).is_some_and(|name| COUNT_HELPERS.contains(&name))
}

/// Whether `line` defines one: the definition carries the same decision as
/// the call, because an emitter that does not count emits no body to call.
fn defines_count_helper(line: &str) -> bool {
    line.starts_with("define ") && callee(line).is_some_and(|name| COUNT_HELPERS.contains(&name))
}

/// The same switch one level down, where it is cheapest to see: the emitted
/// module itself. A counted build of this program both defines the count
/// helpers and calls them; the leak baseline does neither, and says so at
/// the runtime by leaving `cinch_reclaim_enable` out of its constructor
/// too. Both halves are asserted, so a flag that silently did nothing fails
/// here.
#[test]
fn the_leak_baseline_emits_no_count_call_and_does_not_enable_reclaiming() {
    let dir = project("leakyir", lists_src());
    let emit = |name: &str, reclaim: bool| {
        let out = dir.join(name);
        let profile = TargetProfile { reclaim, ..TargetProfile::native() };
        drive_with_profile(Mode::EmitIr, StageMode::Refresh, &dir, "Main.cinch", Some(out.clone()), &profile)
            .unwrap_or_else(|e| panic!("{name}: emit failed: {e}"));
        std::fs::read_to_string(&out).expect("emitted IR")
    };
    let counted = emit("counted.ll", true);
    let leaky = emit("leaky.ll", false);
    // A call, not a declaration: both emitters declare every runtime symbol
    // they may use whether or not this module reaches it, so a declaration
    // carries no decision. The counted module calls and defines the
    // helpers; the baseline does neither.
    let calls = |text: &str| text.lines().filter(|l| calls_count_helper(l)).count();
    let defines = |text: &str| text.lines().filter(|l| defines_count_helper(l)).count();
    assert!(calls(&counted) > 0, "a counted build must count: {counted}");
    assert!(defines(&counted) > 0, "a counted build must define the helpers it calls: {counted}");
    assert_eq!(calls(&leaky), 0, "the leak baseline emitted a count operation");
    assert_eq!(defines(&leaky), 0, "the leak baseline defined a count helper no body may call");
    // The failure this assertion exists to prevent is not a wrong count, it
    // is a marker that matches nothing: `@cinch.rc.` matched no line of a
    // self-hosted module for as long as the typed emitter spelled its
    // helpers `@cinch.typed.rc.`, and both arms read zero. So the counted
    // module must also name no helper-shaped symbol outside COUNT_HELPERS,
    // which is what a renamed or newly spelled helper would look like.
    let unrecognised: Vec<&str> = counted
        .lines()
        .filter(|l| l.trim_start().starts_with("call "))
        .filter_map(|l| callee(l))
        .filter(|name| name.contains(".rc.") && !COUNT_HELPERS.contains(name))
        .collect();
    assert!(unrecognised.is_empty(),
        "count helpers outside COUNT_HELPERS: {unrecognised:?}; re-pin the list rather than let the arms read zero");
    assert!(counted.contains("call void @cinch_reclaim_enable()"),
        "a counted build tells the runtime it reclaims");
    assert!(!leaky.contains("call void @cinch_reclaim_enable()"),
        "the leak baseline must not tell the runtime it reclaims");
    let _ = std::fs::remove_dir_all(&dir);
}

fn trees_src() -> &'static str {
    common::cinch_corpus::source("reclamation", "trees")
}

#[test]
fn trees_rebuilt_by_insertion_are_freed() {
    expect_leaked("trees", trees_src(), 0, 0);
}

fn closures_src() -> &'static str {
    common::cinch_corpus::source("reclamation", "closures")
}

#[test]
fn closures_and_partial_applications_are_freed() {
    expect_leaked("closures", closures_src(), 0, 0);
}

fn dicts_src() -> &'static str {
    common::cinch_corpus::source("reclamation", "dicts")
}

#[test]
fn dictionaries_are_freed() {
    expect_leaked("dicts", dicts_src(), 0, 0);
}

fn bignums_src() -> &'static str {
    common::cinch_corpus::source("reclamation", "bignums")
}

#[test]
fn bignum_temporaries_are_freed() {
    expect_leaked("bignums", bignums_src(), 0, 0);
}

/// A `letrec` value knot is torn down when its scope returns (D396): the
/// box's slot is cleared, which drops the tuple, its closure and so the
/// closure's reference to the box. The cycle of box, tuple and closure
/// leaves nothing behind.
fn knot_src() -> &'static str {
    common::cinch_corpus::source("reclamation", "knot")
}

#[test]
fn a_letrec_knot_is_torn_down_with_its_scope() {
    expect_leaked("knot", knot_src(), 0, 0);
}

fn loop_program(n: usize, rounds: usize) -> String {
    common::cinch_corpus::fill(&common::cinch_corpus::source("reclamation", "loop_program"), &[("n", &(n).to_string()), ("rounds", &(rounds).to_string()), ("total", &(n * rounds).to_string())])
}

#[test]
fn building_and_dropping_a_list_repeatedly_peaks_near_one_list() {
    let dir = project("peak", &loop_program(1000, 1000));
    let exe = build(&dir, false);
    let out = run(&exe, &[("CINCH_ALLOC_STATS", "1"), ("CINCH_LEAK_CHECK", "1")]);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let peak = field(&out, "cinch-alloc:", "peak");
    let bytes = field(&out, "cinch-alloc:", "bytes");
    // One list of 1000 cells is 24 KB with headers; a thousand of them
    // would be 24 MB. (The dictionaries the loop uses are static blocks,
    // so the cells are all it allocates.)
    assert!(peak < 1_000_000, "peak {peak} of {bytes} allocated: {out:?}");
    assert!(bytes >= 24_000_000, "{out:?}");
    assert_eq!(field(&out, "cinch-leak:", "leaked"), 0, "{out:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_million_cell_list_drops_without_stack_growth() {
    let dir = project("million", &loop_program(1_000_000, 1));
    let exe = build(&dir, false);
    let out = run(&exe, &[("CINCH_LEAK_CHECK", "1")]);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert_eq!(field(&out, "cinch-leak:", "leaked"), 0, "{out:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

// Coverage programs: each `main` checks its own results and exits with one
// bit per failed check, so a nonzero exit names the check and a leak or a
// debug trap is a reclamation fault rather than a wrong answer.

const BUILDER: &str = include_str!("../prelude/text/builder.cinch");

fn strings_src() -> &'static str {
    common::cinch_corpus::source("reclamation", "strings")
}

#[test]
fn strings_builders_and_bytes_are_freed() {
    expect_leaked_project("strings", strings_src(), &[("text/builder.cinch", BUILDER)], 0, 0);
}

fn effects_src() -> &'static str {
    common::cinch_corpus::source("reclamation", "effects")
}

#[test]
fn console_file_io_and_handled_effects_are_freed() {
    expect_leaked("effects", effects_src(), 0, 0);
}

/// A file written and read back by path, `__DIR__` being the project
/// directory. The path reaches the kernel as the address of a C-string
/// buffer (`bytes-data`), which `Prim.Sys`'s `sys-held` keeps alive
/// across the call.
fn held_src() -> &'static str {
    common::cinch_corpus::source("reclamation", "held")
}

/// The buffer behind a `bytes-data` address outlives the system call
/// that uses it, and is freed afterwards. Were it freed first, the
/// allocator would reuse its first word and the kernel would see another
/// name: the write and the read would agree on that wrong name, so the
/// file is checked where the program asked for it.
#[test]
fn a_buffer_handed_to_a_system_call_outlives_the_call() {
    let dir = project("held", "");
    std::fs::write(dir.join("Main.cinch"), held_src().replace("__DIR__", &dir.display().to_string())).expect("write source");
    for debug in [false, true] {
        let exe = build(&dir, debug);
        let mut env = vec![("CINCH_LEAK_CHECK", "1")];
        if debug {
            env.push(("CINCH_RC_DEBUG", "1"));
        }
        let out = run(&exe, &env);
        assert_eq!(out.status.code(), Some(0), "held (debug {debug}): {out:?}");
        assert_eq!(field(&out, "cinch-leak:", "leaked"), 0, "held (debug {debug}): {out:?}");
        let held = dir.join("held.txt");
        assert_eq!(std::fs::read(&held).ok().as_deref(), Some(&b"held across the call"[..]), "held (debug {debug}): {out:?}");
        std::fs::remove_file(held).expect("remove the written file");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

fn results_src() -> &'static str {
    common::cinch_corpus::source("reclamation", "results")
}

#[test]
fn result_and_option_chains_are_freed() {
    expect_leaked("results", results_src(), 0, 0);
}

/// Units whose `Raw` parameter is unused, with `string-concat` unfolded
/// into the body: the unfolded binders must get ids past every parameter.
/// A binder that reused the unused parameter's id took over its class,
/// so the parameter was dropped as an object (a segfault).
fn raw_params_src() -> &'static str {
    common::cinch_corpus::source("reclamation", "raw_params")
}

#[test]
fn unused_raw_parameters_are_never_counted() {
    expect_leaked("rawparams", raw_params_src(), 0, 0);
}

fn records_src() -> &'static str {
    common::cinch_corpus::source("reclamation", "records")
}

#[test]
fn records_built_projected_and_rebuilt_are_freed() {
    expect_leaked("records", records_src(), 0, 0);
}

fn classes_src() -> &'static str {
    common::cinch_corpus::source("reclamation", "classes")
}

#[test]
fn functor_and_traversable_methods_over_heap_elements_are_freed() {
    expect_leaked("classes", classes_src(), 0, 0);
}

fn poly_src() -> &'static str {
    common::cinch_corpus::source("reclamation", "poly")
}

#[test]
fn one_polymorphic_function_at_raw_obj_and_tobj_types_is_freed() {
    expect_leaked("poly", poly_src(), 0, 0);
}

fn let_poly_src() -> &'static str {
    common::cinch_corpus::source("reclamation", "let_poly")
}

#[test]
fn let_generalized_local_functions_are_freed() {
    expect_leaked("letpoly", let_poly_src(), 0, 0);
}

/// Let-generalized locals used at a raw type and at a counted one: each
/// use runs its own copy of the definition, so the copies count their
/// words by their own representation. Covered: a plain local, a local
/// used inside another (and a generalized local nested in a
/// definition), a recursive `letrec` group (mutual, capturing an outer
/// local), and the components of a destructured tuple.
fn let_poly_mixed_src() -> &'static str {
    common::cinch_corpus::source("reclamation", "let_poly_mixed")
}

#[test]
fn let_generalized_locals_at_raw_and_counted_types_are_freed() {
    expect_leaked("letpolymixed", let_poly_mixed_src(), 0, 0);
}

fn quotes_src() -> &'static str {
    common::cinch_corpus::source("reclamation", "quotes")
}

#[test]
fn evaluated_quotations_with_heap_holes_are_freed() {
    expect_leaked("quotes", quotes_src(), 0, 0);
}

#[test]
fn unpacked_counted_fields_survive_projection_and_drop() {
    expect_leaked("unpacked", common::cinch_corpus::source("reclamation", "unpacked_counted_fields_survive_projection_and_drop"), 37, 0);
}

#[test]
fn returning_a_matched_parameter_keeps_its_aliases_live() {
    expect_leaked("returned-parameter", common::cinch_corpus::source("reclamation", "returning_a_matched_parameter_keeps_its_aliases_live"), 0, 0);
}

#[test]
fn rebuilding_a_shared_list_preserves_the_original_fields() {
    expect_leaked("shared-rebuild", common::cinch_corpus::source("reclamation", "rebuilding_a_shared_list_preserves_the_original_fields"), 0, 0);
}
