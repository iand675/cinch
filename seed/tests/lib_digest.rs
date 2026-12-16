//! Text.Digest consumer semantics: the published digest vectors for every algorithm the selector names (SHA-256, SHA-512, SHA-1, MD5 of `"abc"`), the distinct empty-input digests of SHA-256 and SHA-512, that two different algorithms disagree on one input (so the selector is live), the lower-case, 2N-character shape of `digest-hex` with the `digest-length`/`digest-name` accessors, the encode-then-digest law of `digest-string`, and the RFC 4231 case 2 HMAC-SHA-256 vector (`5bdcc146...`) through `hmac-sha256-hex`.
//!
//! Each test compiles a real two-module project (Text/Digest.cinch beside a `Main` that informs the checks) through the CLI pipeline's driver, exactly as lib_base64.rs does. Checks are top-level `check-*` style functions returning 0 or their bit; `main` sums them, so a nonzero exit code is a bitmask naming the failed checks (check k contributes bit 2^(k-1)). The checks are top-level because a `case` in a `let` binder's right-hand side must indent past the binder's column under the layout rules; and the compiler runs on a generously stacked thread because the elaboration recursion sits near the default test-thread stack at the whole-prelude baseline.

mod common;
use cinch::driver::Mode;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

const DIGEST: &str = include_str!("../prelude/text/digest.cinch");

/// The shared helpers every `Main` uses: structural byte equality (there is no `Eq Bytes`), the lower-case hex predicate over the rendered text, and the scalar-code reader for it. Kept top-level so a `case` never sits in a `let` binder's right-hand side.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_digest", "helpers")
}

/// The `Main` module: the standard imports around the shared helpers and the test body.
fn main_module(body: &str) -> String {
    let mut src = String::from(
        common::cinch_corpus::source("lib_digest", "main_module"),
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
        "cinch_digesttest_{}_{}_{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst),
        name
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project dir");
    for (file, src) in [("Digest.cinch", DIGEST), ("Main.cinch", main_src)] {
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

/// The published vectors, one check per algorithm (`"abc"`), the two distinct empty-input digests, the `digest-hex` shape (lower case, 2N characters) with the accessors, the selector being live (SHA-256 and SHA-1 disagree on `"abc"`), and the RFC 4231 case 2 HMAC-SHA-256 tag.
#[test]
fn digest_vectors_shapes_and_hmac() {
    expect_ok(
        "vectors",
        common::cinch_corpus::source("lib_digest", "digest_vectors_shapes_and_hmac"),
    );
}
