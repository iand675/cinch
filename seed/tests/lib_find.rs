//! `Effect.Find` consumer semantics over a real tree on disk (P40, the
//! Ruby `Find` port): pre-order traversal of a tree two levels deep
//! (with an empty directory among its leaves), the root-first
//! property, `Prune` (the pruned subtree's entries absent while its
//! siblings still appear, and pruning a file a no-op), `Stop` (the
//! reported prefix ending at the stopping entry), the
//! `find-files`/`find-dirs` filters, and the named error path for a
//! root that does not exist.
//!
//! The tree's directory skeleton comes from Rust because `Effect.Fs`
//! has no directory creation (`fs-list`/`fs-metadata` are the whole
//! filesystem surface the walk may use, and the walk adds no externs);
//! the probe then writes one file per subtree through `Fs` itself, so
//! the walk is asserted over paths the capability created. The walk
//! itself runs as a real program through the same `driver` the CLI
//! uses.
//!
//! Each check is a top-level `check-*` function returning 0 or its bit
//! and `main` sums them, so a nonzero exit code is a bitmask naming the
//! failed checks: bit 1 is the `Fs` setup write, bit 2 the root-first
//! property, bit 4 the full pre-order sequence, bit 8 pruning, bit 16
//! stopping, bit 32 pruning at the root, bit 64 the filters, and in the
//! second probe bit 1 the missing root and bit 2 the empty root. The
//! checks are one shallow definition each (the checker's
//! per-expression recursion budget on the default test thread is why).

mod common;

use cinch::driver::Mode;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

const FIND: &str = include_str!("../prelude/effect/find.cinch");

/// Compile and run a two-module project (the module under test beside
/// `Main.cinch`) in a fresh temp directory, returning the exit code.
fn run_main(name: &str, main_src: &str) -> i32 {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "cinch_findtest_{}_{}_{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst),
        name
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project dir");
    for (file, src) in [("Find.cinch", FIND), ("Main.cinch", main_src)] {
        std::fs::write(dir.join(file), src).expect("write module");
    }
    match common::drive(Mode::Run, &dir, "Main.cinch", None) {
        Ok(code) => code,
        Err(e) => panic!("{name}: compilation failed: {e}"),
    }
}

/// A fresh empty scratch directory (each probe owns its tree).
fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cinch_find_{tag}_{}", std::process::id()));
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

/// The probe tree (the walk's expectations read off its shape):
///
///   root/
///     a/
///       f1.txt      a file
///       nested/
///         deep.txt
///         deep2.txt
///       z.txt
///     b/            (f2.txt is written through `Fs` by the probe)
///     empty/        an empty directory
///
/// `fs-list` sorts names ascending (D335), so the pre-order walk of
/// this tree is root, a, a/f1.txt, a/nested, a/nested/deep.txt,
/// a/nested/deep2.txt, a/z.txt, b, b/f2.txt, empty.
fn tree(tag: &str) -> PathBuf {
    let root = scratch(tag);
    for d in ["a", "a/nested", "b", "empty"] {
        std::fs::create_dir_all(root.join(d)).expect("tree dir");
    }
    for (rel, body) in [
        ("a/f1.txt", "f1"),
        ("a/nested/deep.txt", "deep"),
        ("a/nested/deep2.txt", "deep2"),
        ("a/z.txt", "z"),
    ] {
        std::fs::write(root.join(rel), body).expect("tree file");
    }
    root
}

fn walk_main_src() -> &'static str {
    common::cinch_corpus::source("lib_find", "walk_main")
}

fn edges_main_src() -> &'static str {
    common::cinch_corpus::source("lib_find", "edges_main")
}

#[test]
fn find_walks_pre_order_with_prune_stop_and_filters() {
    let root = tree("walk");
    let src = walk_main_src().replace("__DIR__", &lit(&root));
    let code = run_main("find-walk", &src);
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(
        code, 0,
        "find-walk: bitmask {code} (1 seed write, 2 root first, 4 pre-order, \
         8 prune, 16 stop, 32 root prune, 64 filters)"
    );
}

#[test]
fn find_reports_a_missing_root_and_an_empty_root_as_itself() {
    let root = scratch("empty_root");
    let src = edges_main_src().replace("__DIR__", &lit(&root));
    let code = run_main("find-edges", &src);
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(
        code, 0,
        "find-edges: bitmask {code} (1 missing root, 2 empty root)"
    );
}
