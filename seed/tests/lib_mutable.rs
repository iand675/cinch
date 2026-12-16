//! The mutable containers (`Data.Mutable.*`): the behaviour program
//! `fixtures/mutable_containers.cinch`, compiled and run through the
//! driver the CLI uses, plus the source-level properties the trusted core
//! rests on.
//!
//! The program's exit code is its verdict: 0 when every check passed,
//! otherwise the number of the first check that failed, in `CHECKS`
//! order. The checks cover growth and indexing (`Vec`, `Deque`), the
//! middle operations and the introsort (random, sorted, reversed and
//! constant inputs, and a `String` comparator), freezing and thawing
//! against `Data.Array`, iteration whose action mutates the container,
//! the hash table at 50,000 keys, delete churn (twenty rounds of 5,000
//! inserts and deletes must leave the capacity where it was: the F14
//! overflow counts make deletion tombstone-free), 300 keys sharing one
//! digest, `String` keys through the whole update family, the set, the
//! ring wrapping while it grows, the 4-ary heap (min, max and Floyd
//! build), the fixed array and the cell, the B-tree against a model over
//! 40,000 random inserts and deletes (with `btree-verify` checking its
//! whole structure every 2,000 steps, then floor, ceiling, range folds and
//! a draining pop-min), the ordered set, the bitset, union-find, the
//! insertion-ordered map against a model of its order under random swap-
//! and shift-removes, and the LRU cache against a list model of recency
//! and eviction.
//!
//! A container bug that reads an empty slot is not a wrong answer here but
//! a trap (`cinch_slots_fault`, exit 71), so the leak line and the exit
//! code together say the program both computed the right answers and kept
//! every reference count balanced.

mod common;

const MAIN: &str = include_str!("fixtures/mutable_containers.cinch");

/// The modules a client copies beside its entry file (the non-embedded
/// source closure: `Data.Mutable.*` and `Data.Array`).
const MODULES: &[(&str, &str)] = &[
    ("data/mutable/vec.cinch", include_str!("../prelude/data/mutable/vec.cinch")),
    ("data/mutable/hash-table.cinch", include_str!("../prelude/data/mutable/hash-table.cinch")),
    ("data/mutable/hash-set.cinch", include_str!("../prelude/data/mutable/hash-set.cinch")),
    ("data/mutable/deque.cinch", include_str!("../prelude/data/mutable/deque.cinch")),
    ("data/mutable/heap.cinch", include_str!("../prelude/data/mutable/heap.cinch")),
    ("data/mutable/array.cinch", include_str!("../prelude/data/mutable/array.cinch")),
    ("data/mutable/var.cinch", include_str!("../prelude/data/mutable/var.cinch")),
    ("data/mutable/btree.cinch", include_str!("../prelude/data/mutable/btree.cinch")),
    ("data/mutable/btree-set.cinch", include_str!("../prelude/data/mutable/btree-set.cinch")),
    ("data/mutable/bit-set.cinch", include_str!("../prelude/data/mutable/bit-set.cinch")),
    ("data/mutable/union-find.cinch", include_str!("../prelude/data/mutable/union-find.cinch")),
    ("data/mutable/index-map.cinch", include_str!("../prelude/data/mutable/index-map.cinch")),
    ("data/mutable/lru-cache.cinch", include_str!("../prelude/data/mutable/lru-cache.cinch")),
    ("data/mutable.cinch", include_str!("../prelude/data/mutable.cinch")),
    ("data/array.cinch", include_str!("../prelude/data/array.cinch")),
];

/// The checks, in the order `main` runs them (exit code k names check k).
const CHECKS: &[&str] = &[
    "vec-basics",
    "vec-middle",
    "vec-sort",
    "vec-views",
    "table-scale",
    "table-delete-churn",
    "table-collisions",
    "table-updates",
    "set",
    "deque",
    "heap",
    "array-var",
    "btree-against-a-model",
    "btree-set",
    "bitset",
    "union-find",
    "index-map-against-a-model",
    "lru-cache-against-a-model",
];

fn project(tag: &str, main: &str) -> std::path::PathBuf {
    let mut files: Vec<(&str, &str)> = MODULES.to_vec();
    files.push(("Main.cinch", main));
    common::project(tag, &files)
}

#[test]
fn every_container_check_passes() {
    let dir = project("mutable_behaviour", MAIN);
    let code = common::run(&dir, "Main.cinch");
    common::cleanup(&dir);
    assert_eq!(
        code,
        0,
        "the mutable containers' first failed check is {}",
        usize::try_from(code)
            .ok()
            .and_then(|k| k.checked_sub(1))
            .and_then(|k| CHECKS.get(k))
            .copied()
            .unwrap_or("not a check number (a trap or a crash)")
    );
}

#[test]
fn a_later_use_fixes_one_monomorphic_hash_key() {
    let source = common::cinch_corpus::source("lib_mutable", "a_later_use_fixes_one_monomorphic_hash_key");
    let dir = project("mutable_inferred_hash_key", source);
    assert_eq!(common::run(&dir, "Main.cinch"), 0);
    common::cleanup(&dir);

    let mixed = source.replace("else if hash-table-member t (3 :: Nat)", "else if hash-table-member t True");
    let dir = project("mutable_conflicting_hash_keys", &mixed);
    let error = common::check(&dir, "Main.cinch").expect_err("all uses share one hash-key type");
    common::cleanup(&dir);
    assert!(error.contains("Nat") && error.contains("Bool"), "{error}");
}

#[test]
fn the_facade_reexports_every_container() {
    // One import, `Data.Mutable`, reaches every container's vocabulary.
    let main = common::cinch_corpus::source("lib_mutable", "the_facade_reexports_every_container");
    let dir = project("mutable_facade", main);
    let code = common::run(&dir, "Main.cinch");
    common::cleanup(&dir);
    assert_eq!(code, 0);
}

#[test]
fn a_pure_function_cannot_touch_a_container() {
    // The `Mut r` row is the capability: a definition without it in its
    // row cannot call a container operation, so purity is kept by the
    // checker, not by convention.
    let main = common::cinch_corpus::source("lib_mutable", "a_pure_function_cannot_touch_a_container");
    let dir = project("mutable_purity", main);
    let checked = common::check(&dir, "Main.cinch");
    common::cleanup(&dir);
    let err = checked.expect_err("a pure definition calling a container operation must be refused");
    assert!(err.contains(common::cinch_corpus::source("lib_mutable", "a_pure_function_cannot_touch_a_container_2")), "{err}");
}

#[test]
fn the_trusted_core_never_leaves_its_modules() {
    // Every module declares the `cinch.runtime.slots*` intrinsics it uses
    // privately; none may appear in an export list, since a read of an
    // unwritten slot is only sound behind a container's own invariant.
    for (name, source) in MODULES.iter().filter(|(n, _)| n.starts_with("Data.Mutable.")) {
        let imported: Vec<&str> = source
            .lines()
            .filter_map(|l| l.trim().strip_prefix(common::cinch_corpus::source("lib_mutable", "the_trusted_core_never_leaves_its_modules")))
            .filter_map(|rest| rest.split('"').nth(1))
            .filter_map(|rest| rest.split_whitespace().next())
            .collect();
        for line in source.lines().map(str::trim).filter(|l| l.starts_with("export ")) {
            for word in line.trim_start_matches("export ").split(',').map(str::trim) {
                assert!(!imported.contains(&word), "{name} exports its trusted intrinsic {word}");
            }
        }
    }
}

fn assert_mutable_exhausts_heap(tag: &str, main: &str) {
    let dir = project(tag, main);
    let exe = common::build_executable(&dir, "Main.cinch", "mut-oversized")
        .unwrap_or_else(|e| panic!("{tag}: {e}"));
    let out = std::process::Command::new(&exe)
        .env("CINCH_HEAP_LIMIT", "256M")
        .output()
        .expect("run oversized mutable capacity probe");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        out.status.code(),
        Some(73),
        "{tag}: expected exit 73 (exhausted: heap), got {:?}; stderr:\n{stderr}",
        out.status.code()
    );
    assert!(
        stderr.contains("exhausted: heap"),
        "{tag}: expected 'exhausted: heap' in stderr:\n{stderr}"
    );
    assert!(
        !stderr.contains("corrupt"),
        "{tag}: unexpected corrupt panic in stderr:\n{stderr}"
    );
    common::cleanup(&dir);
}

#[test]
fn oversized_mutable_capacities_exhaust_heap_cleanly() {
    let noop = common::cinch_corpus::source("lib_mutable", "oversized_mutable_capacities_exhaust_heap_cleanly");
    let dir = project("mut-vec-reserve-zero", noop);
    assert_eq!(common::run(&dir, "Main.cinch"), 0);
    common::cleanup(&dir);

    assert_mutable_exhausts_heap(
        "mut-vec-reserve-empty-2p63",
        common::cinch_corpus::source("lib_mutable", "oversized_mutable_capacities_exhaust_heap_cleanly_2"),
    );

    assert_mutable_exhausts_heap(
        "mut-vec-reserve-nonempty-overflow",
        common::cinch_corpus::source("lib_mutable", "oversized_mutable_capacities_exhaust_heap_cleanly_3"),
    );

    assert_mutable_exhausts_heap(
        "mut-deque-with-capacity-2p63",
        common::cinch_corpus::source("lib_mutable", "oversized_mutable_capacities_exhaust_heap_cleanly_4"),
    );

    assert_mutable_exhausts_heap(
        "mut-heap-with-capacity-2p63",
        common::cinch_corpus::source("lib_mutable", "oversized_mutable_capacities_exhaust_heap_cleanly_5"),
    );

    assert_mutable_exhausts_heap(
        "mut-array-new-2p63",
        common::cinch_corpus::source("lib_mutable", "oversized_mutable_capacities_exhaust_heap_cleanly_6"),
    );

    assert_mutable_exhausts_heap(
        "mut-union-find-new-2p63",
        common::cinch_corpus::source("lib_mutable", "oversized_mutable_capacities_exhaust_heap_cleanly_7"),
    );
}
