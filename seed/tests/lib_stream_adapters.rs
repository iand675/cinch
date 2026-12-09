//! Integration tests for streaming adapters over `Effect.Stream`:
//! `Effect.Tar`, `Effect.Zip`, `Effect.Json`, and `Effect.TextProto`.
mod common;

#[test]
fn stream_adapters_have_canonical_documentation() {
    common::assert_documented("Effect.Tar", include_str!("../prelude/effect/tar.cinch"));
    common::assert_documented("Effect.Zip", include_str!("../prelude/effect/zip.cinch"));
    common::assert_documented("Effect.Json", include_str!("../prelude/effect/json.cinch"));
    common::assert_documented("Effect.TextProto", include_str!("../prelude/effect/text-proto.cinch"));
}

#[test]
fn tar_zip_json_and_textproto_stream_adapters_work() {
    let dir = common::project(
        "stream_adapters",
        &[
            ("Effect.Stream.cinch", include_str!("../prelude/effect/stream.cinch")),
            ("Effect.Stream.Section.cinch", include_str!("../prelude/effect/stream/section.cinch")),
            ("Effect.Net.cinch", include_str!("../prelude/effect/net.cinch")),
            ("Data.Bytes.Build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
            ("Data.Bytes.Word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
            ("Text.Binary.cinch", include_str!("../prelude/text/binary.cinch")),
            ("Text.Adler32.cinch", include_str!("../prelude/text/adler32.cinch")),
            ("Text.Crc64.cinch", include_str!("../prelude/text/crc64.cinch")),
            ("Text.Checksum.cinch", include_str!("../prelude/text/checksum.cinch")),
            ("Text.Flate.cinch", include_str!("../prelude/text/flate.cinch")),
            ("Text.Zlib.cinch", include_str!("../prelude/text/zlib.cinch")),
            ("Text.Tar.cinch", include_str!("../prelude/text/tar.cinch")),
            ("Effect.Tar.cinch", include_str!("../prelude/effect/tar.cinch")),
            ("Text.Zip.cinch", include_str!("../prelude/text/zip.cinch")),
            ("Effect.Zip.cinch", include_str!("../prelude/effect/zip.cinch")),
            ("Text.Json.Binary32.cinch", include_str!("../prelude/text/json/binary32.cinch")),
            ("Text.Json.Value.cinch", include_str!("../prelude/text/json/value.cinch")),
            ("Effect.Json.cinch", include_str!("../prelude/effect/json.cinch")),
            ("Text.TextProto.cinch", include_str!("../prelude/text/text-proto.cinch")),
            ("Effect.TextProto.cinch", include_str!("../prelude/effect/text-proto.cinch")),
            ("Main.cinch", MAIN_SRC),
        ],
    );
    assert_eq!(common::run(&dir, "Main.cinch"), 200);
    common::cleanup(&dir);
}

const MAIN_SRC: &str = r#"-- | End-to-end checks for Effect.Tar, Effect.Zip, Effect.Json, and Effect.TextProto.
module Main where
  import Data.Bool
  import Data.Bytes
  import Data.Int
  import Data.List
  import Data.Machine
  import Data.Nat
  import Data.Option
  import Data.Result
  import Data.String
  import Effect.Json
  import Effect.Stream
  import Effect.Stream.Section
  import Effect.Tar
  import Effect.TextProto
  import Effect.Zip
  import Text.Json.Value
  import Text.Tar
  import Text.TextProto
  import Text.Zip

  -- | Compare Bytes to a UTF-8 String.
  bytes-eq-str :: Bytes -> String -> Bool
  bytes-eq-str b s = eq-i64 (bytes-compare b (string-to-bytes s)) 0

  -- | Extract flattened Bytes from a buffered ByteWriter.
  sink-bytes :: forall r. ByteWriter r -> Bytes
  sink-bytes w = case writer-bytes w of
    Some b -> b
    None -> bytes-new 0

  -- | Test Effect.Tar incremental write (chunked body) and incremental read (skipping unread body).
  check-tar-stream :: forall r. using (io :: Io r) => Unit ->{IO r} Bool
  check-tar-stream _ =
    let tw0 = tar-stream-writer (writer-buffer) in
    let h1 = tar-header tar-regular (string-to-bytes "dir/hello.txt") in
    let h2 = tar-header tar-regular (string-to-bytes "second/data.bin") in
    case tar-stream-write-header tw0 h1 11 of
      (Ok _, tw1) -> case tar-stream-write tw1 (string-to-bytes "hello ") of
        (Ok 6, tw2) -> case tar-stream-write tw2 (string-to-bytes "world") of
          (Ok 5, tw3) -> case tar-stream-write-entry tw3 h2 (string-to-bytes "PAYLOAD-2") of
            (Ok _, tw4) -> case tar-stream-close tw4 of
              (Ok _, tw5) ->
                let archive = sink-bytes (tar-stream-writer-sink tw5) in
                let tr0 = tar-stream-reader (reader-from-bytes archive) in
                case tar-stream-next tr0 of
                  (Ok (Some rh1), tr1) ->
                    -- Read only first 5 bytes of entry 1, let tar-stream-next skip the rest + padding.
                    case tar-stream-read tr1 5 of
                      (Ok part1, tr2) -> case tar-stream-next tr2 of
                        (Ok (Some rh2), tr3) -> case tar-stream-read-all tr3 of
                          (Ok body2, tr4) -> case tar-stream-next tr4 of
                            (Ok None, _) ->
                              bytes-eq-str (tar-name rh1) "dir/hello.txt"
                                && bytes-eq-str part1 "hello"
                                && bytes-eq-str (tar-name rh2) "second/data.bin"
                                && bytes-eq-str body2 "PAYLOAD-2"
                            other -> False
                          other -> False
                        other -> False
                      other -> False
                  other -> False
              other -> False
            other -> False
          other -> False
        other -> False
      other -> False

  -- | Test Effect.Zip streaming writer and random-access ByteReaderAt reader.
  check-zip-stream :: forall r. using (io :: Io r) => Unit ->{IO r} Bool
  check-zip-stream _ =
    let zw0 = zip-stream-set-comment (zip-stream-writer (writer-buffer)) (string-to-bytes "cinch-zip") in
    let f1 = zip-file (string-to-bytes "a.txt") zip-store (string-to-bytes "alpha") in
    let f2 = zip-file (string-to-bytes "sub/b.txt") zip-deflate (string-to-bytes "beta beta beta beta beta!") in
    case zip-stream-write-file zw0 f1 of
      (Ok _, zw1) -> case zip-stream-write-file zw1 f2 of
        (Ok _, zw2) -> case zip-stream-close zw2 of
          (Ok _, zw3) ->
            let archive = sink-bytes (zip-stream-writer-sink zw3) in
            let ra = reader-at-bytes archive in
            case zip-stream-open ra (bytes-len archive) of
              Err _ -> False
              Ok zr ->
                let comment-ok = bytes-eq-str (zip-stream-comment zr) "cinch-zip" in
                case zip-stream-entries zr of
                  Cons e1 (Cons e2 Nil) ->
                    case (zip-stream-open-entry zr e1, zip-stream-open-entry zr e2) of
                      (Ok b1, Ok b2) ->
                        comment-ok
                          && bytes-eq-str (zip-entry-name e1) "a.txt"
                          && bytes-eq-str b1 "alpha"
                          && bytes-eq-str (zip-entry-name e2) "sub/b.txt"
                          && bytes-eq-str b2 "beta beta beta beta beta!"
                      other -> False
                  other -> False
          other -> False
        other -> False
      other -> False

  -- | Test Effect.Json streaming NDJSON/concatenated decoder with tiny chunk size and encoder.
  check-json-stream :: forall r. using (io :: Io r) => Unit ->{IO r} Bool
  check-json-stream _ =
    let enc0 = json-stream-encoder-escape-html (json-stream-encoder (writer-buffer)) False in
    case json-stream-encode-bytes enc0 (string-to-bytes "  {\"a\": 1, \"b\": \"hi\"} ") of
      (Ok _, enc1) -> case json-stream-encode-bytes enc1 (string-to-bytes "[true, 42]") of
        (Ok _, enc2) -> case json-stream-encode-bytes enc2 (string-to-bytes "\"done\"") of
          (Ok _, enc3) ->
            let wire = sink-bytes (json-stream-encoder-writer enc3) in
            let dec0 = json-stream-decoder-chunk-size (reader-from-bytes wire) 7 in
            case json-stream-next dec0 of
              (Ok (Some d1), dec1) -> case json-stream-more dec1 of
                (Ok True, dec2) -> case json-stream-next dec2 of
                  (Ok (Some d2), dec3) -> case json-stream-next dec3 of
                    (Ok (Some d3), dec4) -> case json-stream-next dec4 of
                      (Ok None, dec5) ->
                        bytes-eq-str (json-document-input d1) "{\"a\":1,\"b\":\"hi\"}"
                          && bytes-eq-str (json-document-input d2) "[true,42]"
                          && bytes-eq-str (json-document-input d3) "\"done\""
                          && json-stream-offset dec5 == bytes-len wire
                      other -> False
                    other -> False
                  other -> False
                other -> False
              other -> False
          other -> False
        other -> False
      other -> False

  -- | Test Effect.TextProto streaming lines, continued lines, MIME headers, multi-line responses, and dot blocks.
  check-textproto-stream :: forall r. using (io :: Io r) => Unit ->{IO r} Bool
  check-textproto-stream _ =
    let tw0 = tp-writer (writer-buffer) in
    case tp-write-line tw0 "250-first line" of
      (Ok _, tw1) -> case tp-write-line tw1 "250 ok done" of
        (Ok _, tw2) -> case tp-write-line tw2 "Subject: hello" of
          (Ok _, tw3) -> case tp-write-line tw3 " world" of
            (Ok _, tw4) -> case tp-write-line tw4 "" of
              (Ok _, tw5) -> case tp-write-dot-bytes tw5 (string-to-bytes ".leading dot\nplain\n") of
                (Ok _, tw6) ->
                  let wire = sink-bytes (tp-writer-sink tw6) in
                  let tr0 = tp-reader (reader-from-bytes wire) in
                  case tp-read-response tr0 250 of
                    (Ok (250, rmsg), tr1) -> case tp-read-mime-header tr1 of
                      (Ok hdr, tr2) -> case tp-read-dot-bytes tr2 of
                        (Ok body, _) ->
                          bytes-eq-str rmsg "first line\nok done"
                            && (case header-get hdr (string-to-bytes "subject") of Some v -> bytes-eq-str v "hello world"; None -> False)
                            && bytes-eq-str body ".leading dot\nplain\n"
                        other -> False
                      other -> False
                    other -> False
                other -> False
              other -> False
            other -> False
          other -> False
        other -> False
      other -> False

  -- | Entry point running all 4 streaming adapter suites.
  main :: forall (r :: Region). Unit ->{IO r} Int
  main _ = with (io = newIO ()) in
    if not (check-tar-stream ()) then 1
    else if not (check-zip-stream ()) then 2
    else if not (check-json-stream ()) then 3
    else if not (check-textproto-stream ()) then 4
    else 200
"#;
