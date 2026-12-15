//! Integration tests for `Image.Geometry`, `Image.Decode`, `Image.Png` ancillary
//! chunks/compression options, and `Image.Gif` quantization/dithering.
mod common;

#[test]
fn image_wave_declarations_have_canonical_documentation() {
    common::assert_documented("Image.Geometry", include_str!("../prelude/image/geometry.cinch"));
    common::assert_documented("Image.Decode", include_str!("../prelude/image/decode.cinch"));
    common::assert_documented("Image.Png", include_str!("../prelude/image/png.cinch"));
    common::assert_documented("Image.Gif", include_str!("../prelude/image/gif.cinch"));
}

#[test]
fn image_geometry_decode_png_meta_and_gif_quantize_work() {
    let dir = common::project(
        "image_wave",
        &[
            ("image/raster.cinch", include_str!("../prelude/image/raster.cinch")),
            ("image/geometry.cinch", include_str!("../prelude/image/geometry.cinch")),
            ("image/png.cinch", include_str!("../prelude/image/png.cinch")),
            ("image/gif.cinch", include_str!("../prelude/image/gif.cinch")),
            ("image/jpeg.cinch", include_str!("../prelude/image/jpeg.cinch")),
            ("image/decode.cinch", include_str!("../prelude/image/decode.cinch")),
            ("text/flate.cinch", include_str!("../prelude/text/flate.cinch")),
            ("text/zlib.cinch", include_str!("../prelude/text/zlib.cinch")),
            ("text/lzw.cinch", include_str!("../prelude/text/lzw.cinch")),
            ("text/checksum.cinch", include_str!("../prelude/text/checksum.cinch")),
            ("text/adler32.cinch", include_str!("../prelude/text/adler32.cinch")),
            ("text/crc64.cinch", include_str!("../prelude/text/crc64.cinch")),
            ("text/binary.cinch", include_str!("../prelude/text/binary.cinch")),
            ("data/bytes/build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
            ("data/bytes/word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
            ("Main.cinch", main_src_src()),
        ],
    );
    assert_eq!(common::run(&dir, "Main.cinch"), 200);
    common::cleanup(&dir);
}

fn main_src_src() -> &'static str {
    common::cinch_corpus::source("lib_image_wave", "main_src")
}
