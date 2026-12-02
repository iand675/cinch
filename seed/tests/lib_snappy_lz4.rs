//! Text.Snappy (raw block, official sNaPpY framing with masked CRC-32C, Xerial framing)
//! and Text.Lz4 (fast block, accel, HC, preset dict, complete LZ4 Frame v1.6.4).
mod common;

#[test]
fn snappy_and_lz4_roundtrip_framing_and_error_cases() {
    let dir = common::project(
        "snappy_lz4",
        &[
            ("Data.Bytes.Build.cinch", include_str!("../prelude/Data/Bytes/Build.cinch")),
            ("Data.Bytes.Word.cinch", include_str!("../prelude/Data/Bytes/Word.cinch")),
            ("Text.Binary.cinch", include_str!("../prelude/Text/Binary.cinch")),
            ("Text.Crc32.cinch", include_str!("../prelude/Text/Crc32.cinch")),
            ("Text.XxHash.cinch", include_str!("../prelude/Text/XxHash.cinch")),
            ("Text.Snappy.cinch", include_str!("../prelude/Text/Snappy.cinch")),
            ("Text.Lz4.cinch", include_str!("../prelude/Text/Lz4.cinch")),
            ("Main.cinch", include_str!("fixtures/snappy-lz4-consumer.cinch")),
        ],
    );
    assert_eq!(common::run(&dir, "Main.cinch"), 0);
    common::cleanup(&dir);
}
