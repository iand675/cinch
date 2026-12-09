//! Text.Snappy (raw block, official sNaPpY framing with masked CRC-32C, Xerial framing)
//! and Text.Lz4 (fast block, accel, HC, preset dict, complete LZ4 Frame v1.6.4).
mod common;

#[test]
fn snappy_and_lz4_roundtrip_framing_and_error_cases() {
    let dir = common::project(
        "snappy_lz4",
        &[
            ("Data.Bytes.Build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
            ("Data.Bytes.Word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
            ("Text.Binary.cinch", include_str!("../prelude/text/binary.cinch")),
            ("Text.Crc32.cinch", include_str!("../prelude/text/crc32.cinch")),
            ("Text.XxHash.cinch", include_str!("../prelude/text/xx-hash.cinch")),
            ("Text.Snappy.cinch", include_str!("../prelude/text/snappy.cinch")),
            ("Text.Lz4.cinch", include_str!("../prelude/text/lz4.cinch")),
            ("Main.cinch", include_str!("fixtures/snappy-lz4-consumer.cinch")),
        ],
    );
    assert_eq!(common::run(&dir, "Main.cinch"), 0);
    common::cleanup(&dir);
}
