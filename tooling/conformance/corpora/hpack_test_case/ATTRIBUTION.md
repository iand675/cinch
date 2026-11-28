# HPACK Cross-Implementation Interop Corpus

Source: <https://github.com/http2jp/hpack-test-case>
License: MIT (see `LICENSE` in this directory)

Vendored subset covers 9 real-world HPACK encoder outputs across 128 stories:
- `nghttp2` (`story_00`..`story_15`)
- `nghttp2-change-table-size` (`story_00`..`story_15`, dynamic table size updates shrinking & growing)
- `nghttp2-16384-4096` (`story_00`..`story_07`, 16 KiB dynamic table size)
- `go-hpack` (`story_00`..`story_15`)
- `haskell-http2-linear-huffman` (`story_00`..`story_15`)
- `node-http2-hpack` (`story_00`..`story_15`)
- `python-hpack` (`story_00`..`story_15`)
- `swift-nio-hpack-huffman` (`story_00`..`story_15`)
- `swift-nio-hpack-plain-text` (`story_00`..`story_07`)
