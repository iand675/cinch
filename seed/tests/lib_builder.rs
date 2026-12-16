//! Text.Builder consumer semantics: an append-cheap text and byte builder whose pieces are a spine, flattened once. Every claim is observed through a real program compiled and run by `cinch::driver`, never source text: each check is a top-level declaration returning 0 or its bit, and `main` sums them, so a nonzero exit code is a bitmask naming the failed checks (check k contributes bit 2^(k-1)). Because the driver returns the compiled program's process exit status, which is 8 BITS WIDE, every program keeps its checks to at most 8 (bits 1..128) and a program that needs more is split, so no failing check is ever masked off. `Text.Builder` is a NEW module, not yet in `package.toml`, so each program writes it beside the `Main` that imports it, exactly as `lib_text_ops.rs` ships `Text.Scan`; `Data.String`/`Text.Show`/`Data.Bytes` ARE embedded, so no copy of them is written. The checks are top-level because a `case` in a `let` binder's right-hand side must indent past the binder's column under the layout rules.
//!
//! The four tests are the four acceptance aspects: a differential oracle against `string-concat` over a large document (empty pieces, embedded newlines, large numbers and non-ASCII through `Data.Char`); the structural claim that N appends leave N chunks and the flattened byte length equals `builder-size`; a few-thousand-line scale case asserted on content properties (newline count, total length, a known line), never on wall-clock time; and an LLVM-module-shaped emission whose exact text is pinned for a small N.

mod common;

use cinch::driver::Mode;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

const BUILDER: &str = include_str!("../prelude/text/builder.cinch");

fn run_main(name: &str, main_src: &str) -> i32 {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "cinch_builder_{}_{}_{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst),
        name
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project dir");
    for (file, src) in [("text/builder.cinch", BUILDER), ("Main.cinch", main_src)] {
        std::fs::write(dir.join(file), src).expect("write module");
    }
    match common::drive(Mode::Run, &dir, "Main.cinch", None) {
        Ok(code) => code,
        Err(e) => panic!("{name}: compilation failed: {e}"),
    }
}

fn expect_ok(name: &str, body: &str) {
    let code = run_main(name, &program(body));
    assert_eq!(code, 0, "{name}: check bitmask {code}");
}

/// The shared declarations every program uses: string equality, the document generators (a 400-piece list exercised by the oracle, a 3000-line scale builder, the LLVM-shaped module), and the little walkers the content properties need (a `Char` counter and a prefix comparison). All top-level so a `case` never sits in a `let` binder's right-hand side.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_builder", "helpers")
}

fn program(body: &str) -> String {
    common::cinch_corpus::fill(&common::cinch_corpus::source("lib_builder", "program"), &[("_n_HELPERS", &(helpers_src()).to_string()), ("_n_body", &(body).to_string())])
}

/// The differential oracle: a 400-piece document (empty pieces, embedded
/// newlines, large `Nat` and negative `Int` numbers, and non-ASCII text built
/// through `Data.Char`) built with the builder equals the same document built
/// with `string-concat-all` over the same pieces, as strings and as bytes. The
/// document is asserted to actually contain the shapes it claims to.
#[test]
fn differential_oracle_matches_string_concat() {
    expect_ok(
        "oracle",
        common::cinch_corpus::source("lib_builder", "differential_oracle_matches_string_concat"),
    );
}

/// The structural claim: after N appends the chunk count is N (one append, one
/// piece), the flattened byte length equals `builder-size`, and the edge cases
/// hold (a builder that was never appended to, appended empty pieces,
/// `builder-add-line`'s newline, the `Text.Show` renders, and a raw byte chunk).
#[test]
fn structural_chunk_count_and_size() {
    // Size and chunk count on the small and large documents.
    expect_ok(
        "structural-size",
        common::cinch_corpus::source("lib_builder", "structural_chunk_count_and_size"),
    );
    // A builder that was never appended to, and `builder-add-line` semantics.
    expect_ok(
        "structural-empty-lines",
        common::cinch_corpus::source("lib_builder", "structural_chunk_count_and_size_2"),
    );
    // The `Text.Show` renders (Nat and Int, including a negative) and a raw
    // byte chunk, in append order.
    expect_ok(
        "structural-renders-bytes",
        common::cinch_corpus::source("lib_builder", "structural_chunk_count_and_size_3"),
    );
}

/// A few-thousand-line document flattens correctly: 3000 line appends leave
/// 3000 chunks, `builder-size` equals the hand-summed byte length, the
/// flattened length agrees with that, the newline count is exactly 3000, and
/// the first line's seven characters are `line-1\n`. No timing assertion.
#[test]
fn scale_few_thousand_lines() {
    expect_ok(
        "scale",
        common::cinch_corpus::source("lib_builder", "scale_few_thousand_lines"),
    );
}

/// The codegen shape: an LLVM-module-shaped emission (a header line, two
/// `define`-ish functions each built from several pieces with `builder-add-line`
/// for the newlines, a trailing newline) matches the exact expected text, its
/// flattened length equals `builder-size`, and it holds exactly seven newlines.
#[test]
fn llvm_module_shape_exact_text() {
    expect_ok(
        "llvm",
        common::cinch_corpus::source("lib_builder", "llvm_module_shape_exact_text"),
    );
}

/// A valid document must not reserve one native call frame per appended piece.
#[test]
fn many_chunks_flatten_on_a_small_stack() {
    let dir = std::env::temp_dir().join(format!("cinch_builder_small_stack_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("text/builder.cinch"), BUILDER).unwrap();
    std::fs::write(dir.join("Main.cinch"), common::cinch_corpus::source("lib_builder", "many_chunks_flatten_on_a_small_stack")).unwrap();
    let exe = dir.join("builder");
    let compiled = common::drive(Mode::Build, &dir, "Main.cinch", Some(exe.clone())).unwrap();
    assert_eq!(compiled, 0);
    let result = std::process::Command::new(&exe).env("CINCH_STACK_SIZE", "2M")
        .env("CINCH_HEAP_LIMIT", "64M").env("CINCH_LEAK_CHECK", "1").output().unwrap();
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
    assert!(String::from_utf8_lossy(&result.stderr).split_whitespace().any(|word| word == "leaked=0"));
    std::fs::remove_dir_all(dir).unwrap();
}
