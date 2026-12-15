//! Keyed 64-bit streaming and comparable hashing (`Data.MapHash` and `Effect.MapHash`) verified
//! against Go 1.24 `hash/maphash` contract fixtures (`tooling/maphash_vectors.go`): determinism,
//! cross-seed independence, exhaustive streaming split invariance across 0..=257 bytes,
//! avalanche and collision resistance, all 21 `MapHashable` instances (including `-0.0 == +0.0`
//! normalization and prefix-free composite framing), OS-entropy seeding via `Effect.MapHash`,
//! zero inline LLVM, and canonical documentation.
mod common;

use serde_json::Value;

/// Shared source modules needed alongside the embedded prelude.
fn maphash_sources() -> Vec<(&'static str, &'static str)> {
    vec![
        ("data/float.cinch", include_str!("../prelude/data/float.cinch")),
        ("data/map-hash.cinch", include_str!("../prelude/data/map-hash.cinch")),
        ("effect/map-hash.cinch", include_str!("../prelude/effect/map-hash.cinch")),
        ("effect/random.cinch", include_str!("../prelude/effect/random.cinch")),
        ("text/hex.cinch", include_str!("../prelude/text/hex.cinch")),
    ]
}

/// Escape a UTF-8 string as a Cinch string literal using only supported escapes.
fn cinch_string_literal(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\0' => out.push_str("\\0"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Verify all Go 1.24 `hash/maphash` contract vectors, seed operations, and `MapHashable` instances.
#[test]
fn maphash_matches_reference_contracts() {
    let f: Value = serde_json::from_str(include_str!("fixtures/maphash-vectors.json")).unwrap();
    assert!(
        f["go_checks_verified"].as_u64().unwrap() >= 5000,
        "fixture must come from verified Go 1.24 contract run"
    );

    let mut rows = Vec::new();

    // Constants.
    let want_size = f["constants"]["size"].as_u64().unwrap();
    let want_block = f["constants"]["block_size"].as_u64().unwrap();
    rows.push(format!("maphash-size == {want_size} && maphash-block-size == {want_block}"));

    // Seed round-trip and Eq checks.
    let u64_seeds: Vec<u64> = f["u64_seeds"].as_array().unwrap().iter().map(|v| v.as_u64().unwrap()).collect();
    for s in &u64_seeds {
        rows.push(format!("check-u64-seed {s}"));
    }
    for pair in u64_seeds.windows(2) {
        rows.push(format!("maphash-seed-from-u64 {} /= maphash-seed-from-u64 {}", pair[0], pair[1]));
    }
    let u128_seeds: Vec<(u64, u64)> = f["u128_seeds"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| (v["hi"].as_u64().unwrap(), v["lo"].as_u64().unwrap()))
        .collect();
    for (hi, lo) in &u128_seeds {
        rows.push(format!("check-u128-seed {hi} {lo}"));
    }
    for pair in u128_seeds.windows(2) {
        rows.push(format!(
            "mk-seed128 {} {} /= mk-seed128 {} {}",
            pair[0].0, pair[0].1, pair[1].0, pair[1].1
        ));
    }
    rows.push("check-seed-bytes-refusals ()".to_string());

    // Byte contract vectors (lengths 0..=1024).
    for h in f["byte_cases_hex"].as_array().unwrap() {
        let hex_str = h.as_str().unwrap();
        rows.push(format!("check-byte-case {:?}", hex_str));
    }

    // Distinctness groups (0 collisions).
    for group_key in ["all_zeros_distinct", "trailing_zeros_group", "single_bit_flips"] {
        let items = f[group_key]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| format!("{:?}", v.as_str().unwrap()))
            .collect::<Vec<_>>()
            .join(", ");
        rows.push(format!("check-distinct-hex [{items}]"));
    }

    // String contract vectors (ASCII, UTF-8, NUL, multi-block).
    for s in f["string_cases"].as_array().unwrap() {
        let raw = s.as_str().unwrap();
        if raw.contains('\0') {
            // Represent strings with embedded NUL via hex -> string-from-bytes to avoid string literal escaping ambiguities.
            let hex_bytes = raw.as_bytes().iter().map(|b| format!("{b:02x}")).collect::<String>();
            rows.push(format!("check-string-hex {:?}", hex_bytes));
        } else {
            rows.push(format!("check-string-case {}", cinch_string_literal(raw)));
        }
    }

    // Multi-chunk split cases.
    for sc in f["split_cases"].as_array().unwrap() {
        let full_hex = sc["input_hex"].as_str().unwrap();
        let chunks = sc["chunks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| format!("{:?}", c.as_str().unwrap()))
            .collect::<Vec<_>>()
            .join(", ");
        rows.push(format!("check-split-case {:?} [{chunks}]", full_hex));
    }

    // Comparable vectors from Go 1.24 fixture.
    let cmp = &f["comparable"];
    let f64_zeros = cmp["f64_zero_bits"].as_array().unwrap();
    rows.push(format!(
        "check-f64-equal-bits {} {}",
        f64_zeros[0].as_u64().unwrap(),
        f64_zeros[1].as_u64().unwrap()
    ));
    let f32_zeros = cmp["f32_zero_bits"].as_array().unwrap();
    rows.push(format!(
        "check-f32-equal-bits {} {}",
        f32_zeros[0].as_u64().unwrap(),
        f32_zeros[1].as_u64().unwrap()
    ));
    let f64_distinct = cmp["f64_distinct_bits"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_u64().unwrap().to_string())
        .collect::<Vec<_>>()
        .join(", ");
    rows.push(format!("check-f64-distinct [{f64_distinct}]"));

    let f32_distinct = cmp["f32_distinct_bits"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_u64().unwrap().to_string())
        .collect::<Vec<_>>()
        .join(", ");
    rows.push(format!("check-f32-distinct [{f32_distinct}]"));

    let i64_distinct = cmp["i64_distinct"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| {
            let n = v.as_i64().unwrap();
            if n == i64::MIN {
                "min-bound-i64".to_string()
            } else if n < 0 {
                format!("(wrapping-neg-i64 {})", n.unsigned_abs())
            } else {
                n.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(", ");
    rows.push(format!("check-i64-distinct [{i64_distinct}]"));

    let u64_distinct = cmp["u64_distinct"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_u64().unwrap().to_string())
        .collect::<Vec<_>>()
        .join(", ");
    rows.push(format!("check-u64-distinct [{u64_distinct}]"));

    let pairs = cmp["string_pair_distinct"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            format!(
                "({}, {})",
                cinch_string_literal(p["first"].as_str().unwrap()),
                cinch_string_literal(p["second"].as_str().unwrap())
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    rows.push(format!("check-string-pairs-distinct [{pairs}]"));

    // All remaining MapHashable instances + persistent snapshot cloning + non-commuting WriteComparable + unaligned scalar writes.
    rows.push("check-all-comparable-instances ()".to_string());
    rows.push("check-persistent-branching ()".to_string());
    rows.push("check-write-comparable-non-commuting ()".to_string());
    rows.push("check-scalar-alignments 0".to_string());

    let main_src = format!(
        "{CONTRACT_HELPERS}\n  -- | Run all contract checks; 200 means every row passed.\n  main: Int\n  main = first [\n    {}\n  ] 0\n",
        rows.join(",\n    ")
    , CONTRACT_HELPERS = contract_helpers_src());

    let mut files = maphash_sources();
    files.push(("Main.cinch", &main_src));
    let dir = common::project("maphash_contracts", &files);
    assert_eq!(
        common::run(&dir, "Main.cinch"),
        200,
        "exit status is the first failing contract row; 200 means all passed"
    );
    common::cleanup(&dir);
}

/// Exhaustively verify streaming split invariance across ALL lengths 0..=257 and EVERY 2-way split,
/// byte-by-byte writes, 3-way mixed writes, and 1024-byte one-shot vs chunked writes.
#[test]
fn maphash_exhaustive_streaming_splits_0_to_257() {
    let main_src = common::cinch_corpus::source("lib_maphash", "maphash_exhaustive_streaming_splits_0_to_257");

    let mut files = maphash_sources();
    files.push(("Main.cinch", main_src));
    let dir = common::project("maphash_splits", &files);
    assert_eq!(common::run(&dir, "Main.cinch"), 200, "all 0..=257 exhaustive splits and 1024-byte chunking must pass");
    common::cleanup(&dir);
}

/// Verify strong bit avalanche across input and seed bits, plus collision resistance over 2,000+ keys.
#[test]
fn maphash_avalanche_and_collision_resistance() {
    let main_src = common::cinch_corpus::source("lib_maphash", "maphash_avalanche_and_collision_resistance");

    let mut files = maphash_sources();
    files.push(("Main.cinch", main_src));
    let dir = common::project("maphash_avalanche", &files);
    assert_eq!(common::run(&dir, "Main.cinch"), 200, "avalanche and collision resistance must pass");
    common::cleanup(&dir);
}

/// Verify `Effect.MapHash.maphash-make-seed` draws distinct 128-bit OS-entropy seeds that yield distinct hashes.
#[test]
fn maphash_effect_make_seed_distinct() {
    let main_src = common::cinch_corpus::source("lib_maphash", "maphash_effect_make_seed_distinct");

    let mut files = maphash_sources();
    files.push(("Main.cinch", main_src));
    let dir = common::project("maphash_effect", &files);
    assert_eq!(common::run(&dir, "Main.cinch"), 200, "OS-entropy seeds must be distinct");
    common::cleanup(&dir);
}

/// Every declaration in `Data.MapHash` and `Effect.MapHash` has canonical documentation and ZERO inline LLVM.
#[test]
fn maphash_declarations_have_canonical_documentation() {
    let data_src = include_str!("../prelude/data/map-hash.cinch");
    let effect_src = include_str!("../prelude/effect/map-hash.cinch");
    common::assert_documented("Data.MapHash", data_src);
    common::assert_documented("Effect.MapHash", effect_src);
    assert!(!data_src.contains("llvm {"), "Data.MapHash must contain ZERO inline LLVM");
    assert!(!effect_src.contains("llvm {"), "Effect.MapHash must contain ZERO inline LLVM");
    assert!(!data_src.contains("prim "), "Data.MapHash must contain ZERO prim declarations");
    assert!(!effect_src.contains("prim "), "Effect.MapHash must contain ZERO prim declarations");
}

/// Cinch helper module used by `maphash_matches_reference_contracts`.
fn contract_helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_maphash", "contract_helpers")
}
