//! Text.XxHash (XXH32 SIMD, XXH64, XXH3-64, XXH3-128) and Text.Murmur
//! (MurmurHash2, MurmurHash64A, MurmurHash3 x86_32 & x64_128) verification
//! against official Cyan4973, Apache Kafka JVM, and SMHasher vectors.
mod common;

#[test]
fn xxhash_and_murmur_match_official_vectors() {
    let dir = common::project(
        "xxhash_murmur",
        &[
            ("data/bytes/build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
            ("text/xx-hash.cinch", include_str!("../prelude/text/xx-hash.cinch")),
            ("text/murmur.cinch", include_str!("../prelude/text/murmur.cinch")),
            ("Main.cinch", include_str!("fixtures/xxhash-murmur-consumer.cinch")),
        ],
    );
    assert_eq!(common::run(&dir, "Main.cinch"), 0);
    common::cleanup(&dir);
}
