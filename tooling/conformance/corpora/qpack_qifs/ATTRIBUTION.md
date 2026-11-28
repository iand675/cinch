# QPACK Offline Interop Corpus (QIFS)

Source: <https://github.com/qpackers/qifs>
License: MIT (see `LICENSE.md` in this directory)

Vendored subset includes:
- Source QIFs: `qifs/netbsd.qif` (18 streams, 217 headers), `qifs/fb-req.qif` (383 streams, 4,534 headers), `qifs/draft-examples.qif`
- Encoded offline interop streams (`encoded/qpack-05/`) across 6 real-world QPACK implementations (`nghttp3`, `ls-qpack`, `proxygen`, `quinn`, `f5`, `qthingey`) plus `examples/examples.out.220.100.1`, covering Zero-HOL (`0.0.0`), small eviction-heavy dynamic tables (`256.0.0`, `256.100.0`), and full dynamic tables with blocked streams (`4096.0.0`, `4096.100.0`).
- Malformed error vectors (`encoded/errors/err1`..`err12`).
