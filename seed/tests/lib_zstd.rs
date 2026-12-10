//! Text.Zstd: full RFC 8878 Zstandard encoder and decoder (Raw/RLE/Compressed blocks,
//! LZ77 + repeat offsets, 1-stream & 4-stream canonical Huffman, Treeless literals,
//! Predefined/RLE/FSE_Compressed/Repeat FSE sequence tables, multi-frame, XXH64 checksum).
mod common;

#[test]
fn zstd_rfc8878_roundtrip_huffman_fse_and_vectors() {
    let dir = common::project(
        "zstd_rfc8878",
        &[
            ("data/bytes/build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
            ("text/xx-hash.cinch", include_str!("../prelude/text/xx-hash.cinch")),
            ("text/zstd.cinch", include_str!("../prelude/text/zstd.cinch")),
            ("Main.cinch", include_str!("fixtures/zstd-consumer.cinch")),
        ],
    );
    assert_eq!(common::run(&dir, "Main.cinch"), 0);
    common::cleanup(&dir);
}
