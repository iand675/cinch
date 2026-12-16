//! Data.Map / Data.Set / Data.HashMap consumer semantics: the door
//! families the collection homes now ship, checked by compiling and
//! RUNNING real programs through the same driver the CLI uses.
//!
//! What each family pins (the observable behaviour, never the source
//! text):
//!   Data.Map       the empty name, delete of a present and an absent
//!                  key, both unions (left side wins a shared key; the
//!                  combining union sees left first), the ascending
//!                  views (`map-to-list`/`map-keys`/`map-values`), the
//!                  size and emptiness, the value map, the key-visible
//!                  filter, and the right fold (folding with `Cons`
//!                  rebuilds `map-to-list`; the empty map is the
//!                  identity).
//!   Data.HashMap   the same families in the buckets' order: keys,
//!                  values and entries are checked through a Set (the
//!                  order is an implementation detail and is never
//!                  pinned), the fold agrees with `hash-map-to-list`,
//!                  and deleting every key returns the empty map.
//!   Data.Set       delete of a present and an absent element (the
//!                  height-augmented tree tolerates both), the union,
//!                  intersection and difference over disjoint,
//!                  overlapping and empty inputs, subsethood true and
//!                  false, the image under a function (collisions keep
//!                  one copy), the filter, and the right fold with the
//!                  empty set as the identity.
//!
//! Each program is a `Main` whose top-level `check-k` returns 0 or its
//! bit; `main` sums them, so a nonzero exit code is a bitmask naming
//! the failed check (check k contributes bit 2^(k-1), keeping the
//! total inside the 8-bit exit status). The checks are top-level
//! because a `case` in a `let` binder's right-hand side must indent
//! past the binder's column under the layout rules.

mod common;
use cinch::driver::Mode;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Compile and run one `Main` program (the embedded prelude family is
/// compiled in, so only the entry file is written).
fn run_main(name: &str, main_src: &str) -> i32 {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "cinch_mapset_{}_{}_{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst),
        name
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project dir");
    std::fs::write(dir.join("Main.cinch"), main_src).expect("write module");
    match common::drive(Mode::Run, &dir, "Main.cinch", None) {
        Ok(code) => code,
        Err(e) => panic!("{name}: compilation failed: {e}"),
    }
}

fn expect_ok(name: &str, main_src: &str) {
    let code = run_main(name, main_src);
    assert_eq!(code, 0, "{name}: check bitmask {code}");
}

/// Structural equality on `List Nat` (no `Eq` instance for containers
/// ships, so every program carries its own observer).
fn eq_list_nat_src() -> &'static str {
    common::cinch_corpus::source("lib_map_set_ops", "eq_list_nat")
}

/// Structural equality on `List (Nat, Nat)`.
fn eq_entries_src() -> &'static str {
    common::cinch_corpus::source("lib_map_set_ops", "eq_entries")
}

/// The keys of an entry list, in the list's own order: this is how a
/// program observes `map-to-list`'s order without pinning a whole
/// (key, value) listing.
fn entry_keys_src() -> &'static str {
    common::cinch_corpus::source("lib_map_set_ops", "entry_keys")
}

/// Order-independent comparison for the hash map's views: collect a
/// `List Nat` into a `Set Nat` and read it back ascending. Valid only
/// for lists of DISTINCT values, which is how the hash checks use it.
fn nat_set_list_src() -> &'static str {
    common::cinch_corpus::source("lib_map_set_ops", "nat_set_list")
}

// ----------------------------------------------------------------
// Data.Map
// ----------------------------------------------------------------

#[test]
fn map_views_and_delete() {
    let src = common::cinch_corpus::fill(&common::cinch_corpus::source("lib_map_set_ops", "map_views_and_delete"), &[("_n_EQ_LIST_NAT", &(eq_list_nat_src()).to_string()), ("_n_EQ_ENTRIES", &(eq_entries_src()).to_string()), ("_n_ENTRY_KEYS", &(entry_keys_src()).to_string())]);
    expect_ok("map-views-delete", &src);
}

#[test]
fn map_union_and_transforms() {
    let src = common::cinch_corpus::fill(&common::cinch_corpus::source("lib_map_set_ops", "map_union_and_transforms"), &[("_n_EQ_LIST_NAT", &(eq_list_nat_src()).to_string()), ("_n_EQ_ENTRIES", &(eq_entries_src()).to_string())]);
    expect_ok("map-union-transforms", &src);
}

// ----------------------------------------------------------------
// Data.HashMap
// ----------------------------------------------------------------

#[test]
fn hash_map_views_and_delete() {
    let src = common::cinch_corpus::fill(&common::cinch_corpus::source("lib_map_set_ops", "hash_map_views_and_delete"), &[("_n_EQ_LIST_NAT", &(eq_list_nat_src()).to_string()), ("_n_NAT_SET_LIST", &(nat_set_list_src()).to_string())]);
    expect_ok("hash-map-views-delete", &src);
}

#[test]
fn hash_map_union_and_transforms() {
    let src = common::cinch_corpus::fill(&common::cinch_corpus::source("lib_map_set_ops", "hash_map_union_and_transforms"), &[("_n_EQ_LIST_NAT", &(eq_list_nat_src()).to_string()), ("_n_EQ_ENTRIES", &(eq_entries_src()).to_string()), ("_n_NAT_SET_LIST", &(nat_set_list_src()).to_string())]);
    expect_ok("hash-map-union-transforms", &src);
}

// ----------------------------------------------------------------
// Data.Set
// ----------------------------------------------------------------

#[test]
fn set_views_delete_and_subset() {
    let src = common::cinch_corpus::fill(&common::cinch_corpus::source("lib_map_set_ops", "set_views_delete_and_subset"), &[("_n_EQ_LIST_NAT", &(eq_list_nat_src()).to_string())]);
    expect_ok("set-views-delete-subset", &src);
}

#[test]
fn set_union_intersection_difference() {
    let src = common::cinch_corpus::fill(&common::cinch_corpus::source("lib_map_set_ops", "set_union_intersection_difference"), &[("_n_EQ_LIST_NAT", &(eq_list_nat_src()).to_string())]);
    expect_ok("set-union-intersection-difference", &src);
}

#[test]
fn set_map_filter_fold() {
    let src = common::cinch_corpus::fill(&common::cinch_corpus::source("lib_map_set_ops", "set_map_filter_fold"), &[("_n_EQ_LIST_NAT", &(eq_list_nat_src()).to_string())]);
    expect_ok("set-map-filter-fold", &src);
}

#[test]
fn set_ascending_inserts_maintain_avl_balance() {
    let src = common::cinch_corpus::source("lib_map_set_ops", "set_ascending_inserts_maintain_avl_balance");
    expect_ok("set-ascending-avl-balance", src);
}
