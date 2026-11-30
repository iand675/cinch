//! Integration tests for `Image.Geometry`, `Image.Decode`, `Image.Png` ancillary
//! chunks/compression options, and `Image.Gif` quantization/dithering.
mod common;

#[test]
fn image_wave_declarations_have_canonical_documentation() {
    common::assert_documented("Image.Geometry", include_str!("../prelude/Image/Geometry.cinch"));
    common::assert_documented("Image.Decode", include_str!("../prelude/Image/Decode.cinch"));
    common::assert_documented("Image.Png", include_str!("../prelude/Image/Png.cinch"));
    common::assert_documented("Image.Gif", include_str!("../prelude/Image/Gif.cinch"));
}

#[test]
fn image_geometry_decode_png_meta_and_gif_quantize_work() {
    let dir = common::project(
        "image_wave",
        &[
            ("Image.Raster.cinch", include_str!("../prelude/Image/Raster.cinch")),
            ("Image.Geometry.cinch", include_str!("../prelude/Image/Geometry.cinch")),
            ("Image.Png.cinch", include_str!("../prelude/Image/Png.cinch")),
            ("Image.Gif.cinch", include_str!("../prelude/Image/Gif.cinch")),
            ("Image.Jpeg.cinch", include_str!("../prelude/Image/Jpeg.cinch")),
            ("Image.Decode.cinch", include_str!("../prelude/Image/Decode.cinch")),
            ("Text.Flate.cinch", include_str!("../prelude/Text/Flate.cinch")),
            ("Text.Zlib.cinch", include_str!("../prelude/Text/Zlib.cinch")),
            ("Text.Lzw.cinch", include_str!("../prelude/Text/Lzw.cinch")),
            ("Text.Checksum.cinch", include_str!("../prelude/Text/Checksum.cinch")),
            ("Text.Adler32.cinch", include_str!("../prelude/Text/Adler32.cinch")),
            ("Text.Crc64.cinch", include_str!("../prelude/Text/Crc64.cinch")),
            ("Text.Binary.cinch", include_str!("../prelude/Text/Binary.cinch")),
            ("Data.Bytes.Build.cinch", include_str!("../prelude/Data/Bytes/Build.cinch")),
            ("Data.Bytes.Word.cinch", include_str!("../prelude/Data/Bytes/Word.cinch")),
            ("Main.cinch", MAIN_SRC),
        ],
    );
    assert_eq!(common::run(&dir, "Main.cinch"), 200);
    common::cleanup(&dir);
}

const MAIN_SRC: &str = r#"-- | End-to-end checks for Image.Geometry, Image.Decode, PNG metadata/compression, and GIF quantization.
module Main where
  import Data.Bool
  import Data.Bytes
  import Data.Int
  import Data.List
  import Data.Nat
  import Data.Option
  import Data.Result
  import Data.String
  import Image.Decode
  import Image.Geometry
  import Image.Gif
  import Image.Jpeg
  import Image.Png
  import Image.Raster

  -- | Build a tiny 4x4 RGBA8 gradient raster.
  sample-rgba :: Raster
  sample-rgba =
    let px = bytes-new 64 in
    let done = fill-rgba px 0 0 in
    case raster Rgba8 4 4 px (bytes-new 0) of
      Some r -> r
      None -> raster-new Rgba8 4 4

  -- | Fill 4x4 RGBA8 pixels with distinct colors and varying alpha.
  fill-rgba :: Bytes -> Nat -> Nat -> Unit
  fill-rgba b x y =
    if y >= 4 then ()
    else if x >= 4 then fill-rgba b 0 (y + 1)
    else
      let o = (y * 4 + x) * 4 in
      if o + 3 < bytes-len b then
        let w0 = bytes-set b o (x * 70) in
        let w1 = bytes-set b (o + 1) (y * 70) in
        let w2 = bytes-set b (o + 2) ((x + y) * 35) in
        let w3 = bytes-set b (o + 3) (if x == 3 && y == 3 then 128 else 255) in
        fill-rgba b (x + 1) y
      else ()

  -- | Check Point and Rectangle geometry laws.
  check-geometry :: Bool
  check-geometry =
    let p1 = pt 3 4 in
    let p2 = pt (0 - 1) 2 in
    let r1 = rect 10 20 0 5 in
    let r2 = rect 5 10 15 25 in
    let inter = rect-intersect r1 r2 in
    let uni = rect-union r1 r2 in
    let ins = rect-inset (rect 0 0 10 10) 2 in
    let collapsed = rect-inset (rect 0 0 3 3) 5 in
    let wrapped = point-mod (pt (0 - 1) 12) (rect 2 4 7 9) in
    point-add p1 p2 == pt 2 6
      && point-sub p1 p2 == pt 4 2
      && point-mul p1 3 == pt 9 12
      && point-div (pt (0 - 7) 9) 2 == pt (0 - 3) 4
      && point-string p1 == "(3,4)"
      && rect-string r1 == "(0,5)-(10,20)"
      && rect-dx r1 == 10 && rect-dy r1 == 15
      && inter == rect 5 10 10 20
      && uni == rect 0 5 15 25
      && ins == rect 2 2 8 8
      && rect-empty collapsed
      && rect-overlaps r1 r2
      && rect-in inter r1 && rect-in inter r2
      && point-in (pt 5 10) inter && not (point-in (pt 10 20) inter)
      && wrapped == pt 4 7

  -- | Check SubRaster clipping, pixel sampling, materialization, and alpha extraction.
  check-subraster :: Bool
  check-subraster =
    let img = sample-rgba in
    let sr = sub-raster img (rect 1 1 5 3) in
    let mat = sub-raster-to-raster sr in
    let a8 = alpha8-from-raster img in
    let a16 = alpha16-from-raster img in
    sub-raster-bounds sr == rect 1 1 4 3
      && raster-width mat == 3 && raster-height mat == 2
      && (case (sub-raster-pixel sr 2 1, raster-pixel mat 1 0) of
        (Some (r1, g1, b1, a1), Some (r2, g2, b2, a2)) -> r1 == r2 && g1 == g2 && b1 == b2 && a1 == a2
        other -> False)
      && (case sub-raster-pixel sr 0 0 of None -> True; Some _ -> False)
      && raster-width a8 == 4 && raster-height a8 == 4
      && raster-width a16 == 4 && raster-height a16 == 4
      && raster-alpha-at img 3 3 == 128 * 257
      && 15 < bytes-len (raster-pixels a8) && bytes-get (raster-pixels a8) 15 == 128

  -- | Check PNG ancillary metadata (gAMA, pHYs, tEXt) and compression levels.
  check-png-meta :: Bool
  check-png-meta =
    let img = sample-rgba in
    let meta0 = png-meta-with-gamma png-meta-empty 45455 in
    let meta1 = png-meta-with-phys meta0 (png-phys 2835 2835 1) in
    let meta2 = png-meta-with-text (png-meta-with-text meta1 "Author" "Cinch") "Title" "Wave" in
    let opts = png-encode-options-with-meta (png-encode-options PngNoCompression) meta2 in
    let encoded = png-encode-with-options opts img in
    let encoded-best = png-encode-with-options (png-encode-options PngBestCompression) img in
    case (png-decode-with-meta encoded, png-decode encoded-best) of
      (Ok (dec, m), Ok dec2) ->
        raster-width dec == 4 && raster-height dec == 4
          && raster-width dec2 == 4 && raster-height dec2 == 4
          && (case png-meta-gamma m of Some g -> g == 45455; None -> False)
          && (case png-meta-phys m of Some p -> png-phys-x p == 2835 && png-phys-y p == 2835 && png-phys-unit p == 1; None -> False)
          && (case png-meta-texts m of
            Cons (k1, v1) (Cons (k2, v2) Nil) -> k1 == "Author" && v1 == "Cinch" && k2 == "Title" && v2 == "Wave"
            other -> False)
      other -> False

  -- | Check GIF quantization and dithering from non-indexed RGBA8 rasters.
  check-gif-quantize :: Bool
  check-gif-quantize =
    let img = sample-rgba in
    case (gif-encode-raster (gif-encode-options 64 True) img, gif-encode-raster (gif-encode-options 216 False) img) of
      (Ok g1, Ok g2) ->
        case (gif-decode g1, gif-decode g2) of
          (Ok r1, Ok r2) -> raster-width r1 == 4 && raster-height r1 == 4 && raster-width r2 == 4 && raster-height r2 == 4
          other -> False
      other -> False

  -- | Check Image.Decode magic sniffing and dispatching across PNG, JPEG, GIF, and custom formats.
  check-image-decode :: Bool
  check-image-decode =
    let img = sample-rgba in
    let png-bytes = png-encode img in
    let jpeg-bytes = case jpeg-encode 85 img of Ok b -> b; Err _ -> bytes-new 0 in
    let gif-bytes = case gif-encode-raster (gif-encode-options 216 False) img of Ok b -> b; Err _ -> bytes-new 0 in
    let png-ok = (case (image-decode png-bytes, image-decode-config png-bytes) of (Ok (r, fmt), Ok cfg) -> fmt == "png" && raster-width r == 4 && image-config-format cfg == "png" && image-config-width cfg == 4; other -> False) in
    let jpeg-ok = (case (image-decode jpeg-bytes, image-decode-config jpeg-bytes) of (Ok (r, fmt), Ok cfg) -> fmt == "jpeg" && raster-width r == 4 && image-config-format cfg == "jpeg" && image-config-height cfg == 4; other -> False) in
    let gif-ok = (case (image-decode gif-bytes, image-decode-config gif-bytes) of (Ok (r, fmt), Ok cfg) -> fmt == "gif" && raster-width r == 4 && image-config-format cfg == "gif"; other -> False) in
    let unknown-ok = (case image-decode (string-to-bytes "not an image") of Err ImageUnknownFormat -> True; other -> False) in
    let custom-reg = register-image-format default-image-registry "raw1" (string-to-bytes "R?W1") (\b -> Ok (raster-new Gray8 1 1)) (\b -> Ok (image-config 1 1 Gray8 "raw1")) in
    let custom-ok = (case image-sniff-with custom-reg (string-to-bytes "RXW1data") of Some name -> name == "raw1"; None -> False) in
    png-ok && jpeg-ok && gif-ok && unknown-ok && custom-ok

  -- | Run all checks; return 200 on success or 1-based index of first failing check.
  main :: Int
  main =
    if not check-geometry then 1
    else if not check-subraster then 2
    else if not check-png-meta then 3
    else if not check-gif-quantize then 4
    else if not check-image-decode then 5
    else 200
"#;
