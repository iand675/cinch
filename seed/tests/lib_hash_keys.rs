//! The `Hash` instances a compiler's symbol tables need, and the keyed maps they make usable: a `HashMap Bytes v`, a `HashMap String v` and a `HashMap Symbol v` built and queried in real programs through the shared harness (`seed/tests/common/mod.rs`), plus the `Hash` law as a property over supplied pairs and the name-to-index table a compiler builds from one list and queries by name.  The `Hash` instance for `Bytes` and its `Eq` partner are what make a byte-keyed table possible at all (every `Data.HashMap` operation states both constraints), and the `Symbol` instance makes an interned identifier a key.
//
// What each test pins (the observable behaviour, never the source text):
//   bytes keys     a table of 16 keys, arranged as 8 pairs that share a
//                  two-byte prefix and differ only in the last byte, is
//                  built and every key queried; the 16 digests are
//                  pairwise distinct (the index is not one bucket); two
//                  slices that hash alike are proven to collide and both
//                  survive in one bucket, through a key type this program
//                  declares whose `Hash` is the constant 0 (the shipped
//                  byte digest is FNV-1a, a 64-bit fold with no pair a
//                  program can make collide);
//                  insert replaces in place and leaves the size fixed;
//                  a never-inserted key (and the empty slice) is absent;
//                  delete removes the key and keeps its collision
//                  partner.
//   string keys    the same story over 16 names, including 'lambda',
//                  'lambda1', 'lambda2' (a three-way shared prefix), a
//                  digest collision built from the bytes above through
//                  `string-from-bytes` and a declared key type with a
//                  constant `Hash`, absence, in-place replacement, and
//                  delete; and the string digest agrees with the digest
//                  of its own UTF-8 bytes, so the two instances agree by
//                  construction.
//   the law        `x == y implies hash x == hash y` holds over pairs
//                  the test supplies for `String`, `Bytes` and `Symbol`
//                  (equal values built by different routes), checked by
//                  one generic function over a list of pairs.
//   name to index  a symbol table: a name-to-index map built from a list
//                  and queried for present and absent names, the absent
//                  case answering -1 (the shape `Cinch.Check` needs),
//                  the same table keyed by the names' bytes answering
//                  identically, and an overwrite visible through the key.
//   home reach     one minimal program per key type: Bytes keys with only
//                  `Data.Bytes` imported beside the class and map homes,
//                  String keys with only `Data.String`, and Symbol keys with
//                  only `Data.Symbol`, so no other carrier's home is in the
//                  import list.  The declarations themselves are asserted
//                  to live in the carriers' home sources (and not in the
//                  class home), which is the ownership rule the class
//                  header states.
//
// Each program is a `Main` whose top-level `check-k` returns 0 or its
// bit; `main` sums them, so a nonzero exit code is a bitmask naming the
// failed check (check k contributes bit 2^(k-1)), keeping the total
// inside the 8-bit exit status.  The checks are top-level because a
// `case` in a `let` binder's right-hand side must indent past the
// binder's column under the layout rules.
//
// On instance visibility, stated precisely: an implicit instance is a
// module-owned fact, and resolution walks every collected module, so
// "reachable from the type's home" here means the program's explicit
// imports are only the key type's own home plus the class and map homes,
// and the declaration lives in that home (asserted on the sources).  A
// carrier whose home is missing from the compiled family is the case
// that fails: nothing else supplies the instance.

mod common;

use common::{cleanup, project, run};

/// Compile and run one `Main` program in a fresh harness project; return
/// the program's exit code.  The project is removed before the assertion
/// so a failure does not leak a directory.
fn run_main(tag: &str, main_src: &str) -> i32 {
    let dir = project(tag, &[("Main.cinch", main_src)]);
    let code = run(&dir, "Main.cinch");
    cleanup(&dir);
    code
}

fn expect_ok(tag: &str, main_src: &str) {
    let code = run_main(tag, main_src);
    assert_eq!(code, 0, "{tag}: check bitmask {code}");
}

/// The table of 16 keys sharing short prefixes, the proven digest
/// collision, the in-place replacement, absence and delete, all over
/// byte keys.
fn bytes_keys_src() -> &'static str {
    common::cinch_corpus::source("lib_hash_keys", "bytes_keys")
}

/// The same story over string keys: a 16-name table (with a three-way
/// shared prefix), the digest collision built through
/// `string-from-bytes`, absence, replacement, delete, and agreement with
/// the digest of the name's own UTF-8 bytes.
fn string_keys_src() -> &'static str {
    common::cinch_corpus::source("lib_hash_keys", "string_keys")
}

/// The `Hash` law over pairs the test supplies: one generic function
/// over a list of pairs, applied to `String`, `Bytes` and `Symbol` pairs
/// whose two sides are equal by construction but built differently.
fn law_pairs_src() -> &'static str {
    common::cinch_corpus::source("lib_hash_keys", "law_pairs")
}

/// The symbol table a compiler builds: a name-to-index map from one list,
/// queried for present and absent names, with the byte-keyed table
/// answering identically and an overwrite visible through the key.
fn name_index_src() -> &'static str {
    common::cinch_corpus::source("lib_hash_keys", "name_index")
}

/// Bytes keys with only the key type's home imported beside the class
/// and map homes: no other carrier's home is in the list.
fn reach_bytes_src() -> &'static str {
    common::cinch_corpus::source("lib_hash_keys", "reach_bytes")
}

/// String keys with only the string home imported beside the class and
/// map homes; the second check pins that the string digest is the byte
/// digest of the same text, so the instances agree by construction.
fn reach_string_src() -> &'static str {
    common::cinch_corpus::source("lib_hash_keys", "reach_string")
}

/// Symbol keys with only the interned-symbol home imported beside the class
/// and map homes; `Symbol` is not a builtin type name, so this program never
/// names `String` (the `intern` argument is a literal, which needs no
/// import).
fn reach_sym_src() -> &'static str {
    common::cinch_corpus::source("lib_hash_keys", "reach_sym")
}

#[test]
fn bytes_keys_build_query_overwrite_and_absence() {
    expect_ok("hash-bytes-keys", bytes_keys_src());
}

#[test]
fn string_keys_build_query_overwrite_and_absence() {
    expect_ok("hash-string-keys", string_keys_src());
}

#[test]
fn hash_law_holds_over_supplied_pairs() {
    expect_ok("hash-law-pairs", law_pairs_src());
}

#[test]
fn name_index_table_answers_present_and_absent_names() {
    expect_ok("hash-name-index", name_index_src());
}

#[test]
fn instances_are_declared_in_their_types_home() {
    // The ownership rule the class header states, read off the sources:
    // each instance is declared in its carrier's home, and the class
    // home declares none of them.
    const BYTES: &str = include_str!("../prelude/data/bytes.cinch");
    const STRING: &str = include_str!("../prelude/data/string.cinch");
    const SYM: &str = include_str!("../prelude/data/symbol.cinch");
    const HASH: &str = include_str!("../prelude/data/hash.cinch");

    assert!(
        BYTES.contains("implicit instance Hash_Bytes :: Hash Bytes"),
        "Data.Bytes must declare Hash_Bytes"
    );
    assert!(
        BYTES.contains("implicit instance Eq_Bytes :: Eq Bytes"),
        "Data.Bytes must declare Eq_Bytes (every HashMap operation states both)"
    );
    assert!(
        STRING.contains("implicit instance Hash_String :: Hash String"),
        "Data.String must declare Hash_String"
    );
    assert!(
        SYM.contains("implicit instance Hash_Symbol :: Hash Symbol"),
        "Data.Symbol must declare Hash_Symbol"
    );
    assert!(
        !HASH.contains("implicit instance Hash_"),
        "the class home must not carry a carrier's instance"
    );
    assert!(
        STRING.contains("hash (string-bytes-raw s)"),
        "the string digest must delegate to the bytes instance (one algorithm)"
    );

    // And each home is enough to use its instance: one minimal program
    // per key type, importing that home and nothing else but the class
    // and map homes.
    expect_ok("hash-home-bytes", reach_bytes_src());
    expect_ok("hash-home-string", reach_string_src());
    expect_ok("hash-home-sym", reach_sym_src());
}
