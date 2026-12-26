//! The internal calling convention (design/cps-optimisation.md, "The
//! internal convention" and "Multi-word results").
//!
//! On a 64-bit native target the two ends of every guaranteed tail call run
//! under LLVM's `tailcc` as `<unit>#cc`, behind a C wrapper under the unit's
//! own symbol. Calls inside the module go to the body, an unknown tail call
//! passes its first words in registers to the callee's apply twin, and a
//! unit whose every return path builds one small constructor returns its
//! fields in registers instead of a block.
//!
//! Every run is leak-checked: a vanished block whose fields were counted
//! wrongly shows up as a nonzero live count or a trap.

mod common;
use cinch::driver::{DriverOptions, Mode};
use std::path::{Path, PathBuf};
use std::process::Command;

fn compile(tag: &str, source: &str, mode: Mode, opts: &DriverOptions) -> (PathBuf, PathBuf) {
    let dir = common::project(tag, &[("Main.cinch", source)]);
    let out = dir.join(if matches!(mode, Mode::EmitIr) { "main.ll" } else { "main" });
    let code = common::drive_opts(mode, &dir, "Main.cinch", Some(out.clone()), opts).unwrap_or_else(|e| panic!("{tag}: {e}"));
    assert_eq!(code, 0, "{tag}: compile");
    (dir, out)
}

fn ir(tag: &str, source: &str) -> String {
    ir_opts(tag, source, &DriverOptions::default())
}

fn ir_opts(tag: &str, source: &str, opts: &DriverOptions) -> String {
    let (dir, out) = compile(tag, source, Mode::EmitIr, opts);
    let text = std::fs::read_to_string(&out).expect("read the emitted IR");
    common::cleanup(&dir);
    text
}

/// Run `exe` leak-checked with allocation statistics; answer the number of
/// blocks it allocated.
fn run_checked(exe: &Path, tag: &str) -> u64 {
    let out = Command::new(exe)
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_ALLOC_STATS", "1")
        .env("CINCH_HEAP_LIMIT", "2G")
        .output()
        .expect("run the built program");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(42), "{tag}: exit status; stderr:\n{stderr}");
    assert!(
        stderr.contains("cinch-leak: live=0 immortal=0 leaked=0"),
        "{tag}: every block must be released exactly once; stderr:\n{stderr}"
    );
    let blocks = stderr
        .split_whitespace()
        .find_map(|w| w.strip_prefix("blocks="))
        .unwrap_or_else(|| panic!("{tag}: no allocation statistics; stderr:\n{stderr}"));
    blocks.parse().expect("a block count")
}

fn build_and_run(tag: &str, source: &str, level: u8) -> u64 {
    build_and_run_opts(tag, source, &DriverOptions { opt_level: Some(level), ..DriverOptions::default() })
}

fn build_and_run_opts(tag: &str, source: &str, opts: &DriverOptions) -> u64 {
    let (dir, exe) = compile(tag, source, Mode::Build, opts);
    let blocks = run_checked(&exe, tag);
    common::cleanup(&dir);
    blocks
}

fn native_64() -> bool {
    cfg!(target_pointer_width = "64") && cfg!(any(target_arch = "x86_64", target_arch = "aarch64"))
}

/// A continuation of six parameters, tail-called a million deep through
/// an unknown closure. Six words is more than either target passes in
/// registers to the apply twin, so the last ones travel in the
/// thread-local buffer; `-O0` keeps no sibling-call rescue.
fn wide_k_src() -> &'static str {
    common::cinch_corpus::source("calling_convention", "wide_k")
}

#[test]
fn an_unknown_tail_call_wider_than_the_registers_is_guaranteed() {
    build_and_run("cc-wide-k-o0", wide_k_src(), 0);
    build_and_run("cc-wide-k-o2", wide_k_src(), 2);
    if native_64() {
        let text = ir("cc-wide-k-ir", wide_k_src());
        // One twin signature for every count: the closure, the count and
        // the register words.
        assert!(text.contains(".tapp\"(ptr %self, i64 %argc, i64 %a0"), "{text}");
        assert!(text.contains("musttail call tailcc i64 %"), "the unknown tail call is a musttail call");
    }
}

/// An apply stub holds the distance to its twin, so loading a program never
/// writes to its code. Systems that forbid that can run it.
#[test]
fn apply_twins_need_no_relocation_in_the_code() {
    let source = common::cinch_corpus::source("calling_convention", "unknown_tail_call");
    let (dir, exe) = compile("cc-textrel", source, Mode::Build, &DriverOptions::default());
    run_checked(&exe, "cc-textrel");
    if cfg!(target_os = "linux") {
        let dynamic = Command::new("readelf").arg("-d").arg(&exe).output().expect("run readelf");
        let dynamic = String::from_utf8_lossy(&dynamic.stdout);
        assert!(!dynamic.contains("TEXTREL"), "{dynamic}");
    }
    common::cleanup(&dir);
}

/// Every return path of `split` builds a pair, so its body returns the
/// pair's two words, and the recursive call and `main` take it apart
/// without a block.
fn split_src() -> &'static str {
    common::cinch_corpus::source("calling_convention", "split")
}

#[test]
fn a_product_result_taken_apart_allocates_no_block() {
    for level in [0, 2] {
        let blocks = build_and_run(&format!("cc-split-o{level}"), split_src(), level);
        if native_64() {
            // 1000 list cells and 1000 split cells; boxed pairs would add
            // another 1001.
            assert!(blocks < 2100, "-O{level}: the pairs are never built ({blocks} blocks)");
        }
    }
    if native_64() {
        let text = ir("cc-split-ir", split_src());
        // `split` makes no tail call, so its body keeps the C convention
        // and only its result changes.
        assert!(text.contains("define { i64, i64 } @\"Main.split#cc\"(i64 %p0)"), "{text}");
        // The C symbol is unchanged and boxes the result.
        assert!(text.contains("define i64 @\"Main.split\"(i64 %p0)"), "{text}");
    }
}

/// Products that escape: a triple stored in a list (boxed by the direct
/// call's wrapper), one reached through a closure (boxed by the apply
/// stub), one built by reusing its argument's cell, and a product result
/// tail-calling another. Each field is counted, so a lost or doubled
/// count shows up in the leak check.
fn escapes_src() -> &'static str {
    common::cinch_corpus::source("calling_convention", "escapes")
}

#[test]
fn an_escaping_product_result_is_boxed_and_counted_once() {
    build_and_run("cc-escapes-o0", escapes_src(), 0);
    build_and_run("cc-escapes-o2", escapes_src(), 2);
    // Without inlining and argument specialisation `apply-all` reaches
    // `spread` through its closure, whose apply stub boxes the result.
    let plain = DriverOptions { no_inline: true, no_specialise_arguments: true, ..DriverOptions::default() };
    for level in [0, 2] {
        build_and_run_opts(&format!("cc-escapes-plain-o{level}"), escapes_src(), &DriverOptions { opt_level: Some(level), ..plain.clone() });
    }
    if native_64() {
        let text = ir("cc-escapes-ir", escapes_src());
        assert!(text.contains("{ i64, i64, i64 } @\"Main.spread#cc\"("), "{text}");
        assert!(text.contains("{ i64, i64, i64 } @\"Main.twice#cc\"("), "{text}");
        let text = ir_opts("cc-escapes-plain-ir", escapes_src(), &plain);
        assert!(text.contains("define i64 @\"Main.spread.app\""), "{text}");
    }
}

/// Two product results tail-calling each other a million deep (the
/// group runs as one loop), and `start`, a product result whose one leaf
/// tail-calls another. No pair is built until `main` takes the last one
/// apart.
fn product_tails_src() -> &'static str {
    common::cinch_corpus::source("calling_convention", "product_tails")
}

#[test]
fn product_results_tail_call_in_constant_stack() {
    for level in [0, 2] {
        let blocks = build_and_run(&format!("cc-product-tails-o{level}"), product_tails_src(), level);
        if native_64() {
            assert!(blocks < 16, "-O{level}: no pair is ever built ({blocks} blocks)");
        }
    }
    if native_64() {
        let text = ir("cc-product-tails-ir", product_tails_src());
        assert!(text.contains("{ i64, i64 } @\"Main.count-down#cc\"("), "{text}");
        assert!(text.contains("{ i64, i64 } @\"Main.ping#cc\"("), "{text}");
    }
    // The cross-unit `musttail` of the aggregate is pinned on hand-built
    // Core (`codegen::tests::a_product_result_tail_call_passes_the_aggregate_on`):
    // the elaborator folds a one-call wrapper such as `start` into its
    // caller and a mutual group into one loop, so a surface program does
    // not keep that edge.
}
