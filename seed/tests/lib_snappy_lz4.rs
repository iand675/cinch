//! Text.Snappy (raw block, official sNaPpY framing with masked CRC-32C, Xerial framing)
//! and Text.Lz4 (fast block, accel, HC, preset dict, complete LZ4 Frame v1.6.4).
mod common;

#[test]
fn snappy_and_lz4_roundtrip_framing_and_error_cases() {
    let dir = common::project(
        "snappy_lz4",
        &[
            ("data/bytes/build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
            ("data/bytes/word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
            ("text/binary.cinch", include_str!("../prelude/text/binary.cinch")),
            ("text/crc32.cinch", include_str!("../prelude/text/crc32.cinch")),
            ("text/xx-hash.cinch", include_str!("../prelude/text/xx-hash.cinch")),
            ("text/snappy.cinch", include_str!("../prelude/text/snappy.cinch")),
            ("text/lz4.cinch", include_str!("../prelude/text/lz4.cinch")),
            ("Main.cinch", include_str!("fixtures/snappy-lz4-consumer.cinch")),
        ],
    );
    assert_eq!(common::run(&dir, "Main.cinch"), 0);
    common::cleanup(&dir);
}
