//! Base64 consumer semantics: the RFC 4648 vectors in both directions, the padding law per input length, the round trip over every byte value, the URL-safe alphabet, and the three named decoder refusals (invalid character, invalid length, misplaced or excessive pad). The lenient decoder is exercised against whitespace-containing input (Ruby's `decode64` shape, which `base64-decode-lenient` ports: every non-alphabet scalar ignored, never a failure).
//!
//! Each test compiles a real two-module project (the module under test plus a `Main` that informs the checks) through the CLI pipeline's driver, exactly as lib_foldable.rs does. Checks are top-level `check-*` style functions returning 0 or their bit; `main` sums them, so a nonzero exit code is a bitmask naming the failed checks (check k contributes bit 2^(k-1)) and any failure mode of one check shares that bit. The checks are top-level because a `case` in a `let` binder's right-hand side must indent past the binder's column under the layout rules.

mod common;
use cinch::driver::Mode;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

const BASE64: &str = include_str!("../prelude/text/base64.cinch");

/// The shared helpers every `Main` uses: structural byte equality (there
/// is no `Eq Bytes`), a bounded counter for the all-bytes buffer, the
/// error tag (a `Nat` naming which named variant a decode reported, 0
/// for `Ok`), and the two decode predicates. Kept top-level so a `case`
/// never sits in a `let` binder's right-hand side.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_base64", "helpers")
}

/// The `Main` module: the standard imports around the shared helpers and
/// the test body.
fn main_module(body: &str) -> String {
    let mut src = String::from(
        common::cinch_corpus::source("lib_base64", "main_module"),
    );
    src.push_str(helpers_src());
    src.push('\n');
    src.push_str(body);
    src.push('\n');
    src
}

fn run_main(name: &str, main_src: &str) -> i32 {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "cinch_b64test_{}_{}_{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst),
        name
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project dir");
    for (file, src) in [("Base64.cinch", BASE64), ("Main.cinch", main_src)] {
        std::fs::write(dir.join(file), src).expect("write module");
    }
    let compiled = common::drive(Mode::Run, &dir, "Main.cinch", None);
    match compiled {
        Ok(code) => code,
        Err(e) => panic!("{name}: compilation failed: {e}"),
    }
}

fn expect_ok(name: &str, body: &str) {
    let code = run_main(name, &main_module(body));
    assert_eq!(code, 0, "{name}: check bitmask {code}");
}

/// The seven RFC 4648 section 10 vectors: `""`, `f`, `fo`, `foo`, `foob`,
/// `fooba`, `foobar`. Encoding asserts the exact text (so each length mod
/// 3's padding is pinned: 0 and 3 mod 3 unpadded, 2 mod 3 one pad, 1 mod 3
/// two), and decoding asserts the original bytes back.
#[test]
fn rfc4648_vectors_both_directions() {
    expect_ok(
        "rfc-vectors",
        common::cinch_corpus::source("lib_base64", "rfc4648_vectors_both_directions"),
    );
}

/// The URL-safe alphabet: the bytes `0xFB 0xF0` and `0xFF 0xFF 0xFF`
/// produce `+` and `/` under the standard alphabet (asserted), and `-`
/// and `_` under the URL-safe one (asserted), and the URL-safe decoder
/// round-trips them and, like Ruby's `urlsafe_decode64`, also accepts
/// the standard `+`/`/` spellings.
#[test]
fn urlsafe_alphabet() {
    expect_ok(
        "urlsafe",
        common::cinch_corpus::source("lib_base64", "urlsafe_alphabet"),
    );
}

/// The round trip over every byte value 0..255: a 256-byte buffer (length
/// 1 mod 3, so a two-pad tail) encodes and decodes back byte for byte.
#[test]
fn round_trip_all_byte_values() {
    expect_ok(
        "round-trip",
        common::cinch_corpus::source("lib_base64", "round_trip_all_byte_values"),
    );
}

/// The invalid-character refusal: a scalar outside the decoded alphabet
/// (the standard decoder refuses the URL-safe `-`/`_` and whitespace) is
/// `InvalidBase64Character` (tag 1), and a valid input is `Ok` (tag 0).
#[test]
fn invalid_character_is_refused() {
    expect_ok(
        "invalid-character",
        common::cinch_corpus::source("lib_base64", "invalid_character_is_refused"),
    );
}

/// The invalid-length refusal: a scalar count that is not a multiple of 4
/// is `InvalidBase64Length` (tag 2), checked before any character or pad
/// validation.
#[test]
fn invalid_length_is_refused() {
    expect_ok(
        "invalid-length",
        common::cinch_corpus::source("lib_base64", "invalid_length_is_refused"),
    );
}

/// The padding refusal: `=` before the last group or as a third pad is
/// `InvalidBase64Padding` (tag 3), while the legal 1-pad and 2-pad tails
/// decode to `Ok` (tag 0).
#[test]
fn invalid_padding_is_refused() {
    expect_ok(
        "invalid-padding",
        common::cinch_corpus::source("lib_base64", "invalid_padding_is_refused"),
    );
}

/// The lenient decoder (Ruby's `decode64` shape): line breaks, spaces,
/// and stray non-alphabet scalars are all ignored, and the result is the
/// bytes; it never reports an error.
#[test]
fn lenient_decode_ignores_whitespace_and_junk() {
    expect_ok(
        "lenient",
        common::cinch_corpus::source("lib_base64", "lenient_decode_ignores_whitespace_and_junk"),
    );
}
