//! Runtime platform and crypto externs (P34 + the content-integrity
//! family): the mutating filesystem operations, OS entropy and signal
//! delivery wired through `cinch.runtime.*` intrinsics, and the SHA-512
//! / SHA-1 / MD5 / HMAC-SHA-256 digests.
//!
//! Every program is a real project: a small `Prims` module carries the
//! `foreign import ccall "cinch.runtime.…"` declarations the prelude
//! will wrap, and a `Main` module drives each extern and reports a
//! bitmask (check k contributes bit 2^(k-1), `main` sums them), so a
//! nonzero exit code names the failed check. The digest checks compare
//! against the published vectors (FIPS 180-4, FIPS 180-1, RFC 1321 and
//! RFC 4231).

mod common;

use cinch::driver::Mode;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// The intrinsics under test, as the prelude will declare them.
fn prims_src() -> &'static str {
    common::cinch_corpus::source("runtime_prims", "prims")
}

fn run_project(name: &str, main_src: &str) -> i32 {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "cinch_prims_{}_{}_{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst),
        name
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project dir");
    std::fs::write(dir.join("Prims.cinch"), prims_src()).expect("write Prims");
    std::fs::write(dir.join("Main.cinch"), main_src).expect("write Main");
    // The checker's elaboration recursion runs near the default
    // test-thread stack at the whole-prelude baseline, and the digest
    // checks carry deep list literals; compile on a thread with a
    // generous stack so the slice is not sensitive to the harness
    // default (as `tests/lib_base64.rs` does).
    match common::drive(Mode::Run, &dir, "Main.cinch", None) {
        Ok(code) => code,
        Err(e) => panic!("{name}: compilation failed: {e}"),
    }
}

fn expect_ok(name: &str, main_src: &str) {
    let code = run_project(name, main_src);
    assert_eq!(code, 0, "{name}: check bitmask {code}");
}

/// A fresh scratch directory for one probe.
fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cinch_prims_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch dir");
    dir
}

/// A path as a Cinch string literal.
fn lit(p: &Path) -> String {
    let mut out = String::from("\"");
    for ch in p.to_string_lossy().chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[test]
fn crypto_digests_match_published_vectors() {
    expect_ok(
        "crypto",
        common::cinch_corpus::source("runtime_prims", "crypto_digests_match_published_vectors"),
    );
}

#[test]
fn random_bytes_have_the_requested_length_and_differ() {
    expect_ok(
        "random",
        common::cinch_corpus::source("runtime_prims", "random_bytes_have_the_requested_length_and_differ"),
    );
}

#[test]
fn temp_dir_is_a_nonempty_existing_path() {
    expect_ok(
        "tempdir",
        common::cinch_corpus::source("runtime_prims", "temp_dir_is_a_nonempty_existing_path"),
    );
}

#[test]
fn fs_mkdir_creates_a_directory_and_a_nested_chain() {
    let dir = scratch("mkdir");
    let src = common::cinch_corpus::source("runtime_prims", "fs_mkdir_creates_a_directory_and_a_nested_chain");
    expect_ok("mkdir", src.replace("__DIR__", &lit(&dir)).as_str());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn fs_remove_deletes_a_file_and_subtree_and_missing_is_notfound() {
    let dir = scratch("remove");
    let src = common::cinch_corpus::source("runtime_prims", "fs_remove_deletes_a_file_and_subtree_and_missing_is_notfound");
    expect_ok("remove", src.replace("__DIR__", &lit(&dir)).as_str());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn signal_zero_to_the_current_process_succeeds() {
    expect_ok(
        "signal",
        common::cinch_corpus::source("runtime_prims", "signal_zero_to_the_current_process_succeeds"),
    );
}
