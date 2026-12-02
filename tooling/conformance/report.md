# Wave 7 Protocol Tests and Partial External Interoperability

**Historical in-tree result:** 19/19 suites (83/83 tests) and 4/4 live curl
checks passed in the recorded 2026-11-28 run, with clean leak checks. This is
not a complete external conformance certification or a current-revision rerun.
The full h2spec, Autobahn, and external QUIC/HTTP3 interoperability suites
were not run. Imported vectors and in-tree simulations do not replace them.

---

## 1. Execution Environment & Reproducibility

| Field | Value |
| :--- | :--- |
| **Lane / Wave** | `w7-conformance` (`W7-conformance`) |
| **Base Commit (`@-`)** | `b9ebd9ec160499e2c2a4c4557067fa3708d1831c` |
| **Working Change (`jj`)** | `kpmxxzlkswvpspklutxslvuzvptuvrzv` |
| **Timestamp (UTC)** | `2026-11-28T19:25:38Z` |
| **Host OS / Kernel** | `macOS-27.2.1-arm64-arm-64bit` (`Darwin 27.2.0`) |
| **CPU / Memory** | `Apple M5 Max` (18 logical cores, 128.0 GiB RAM) |
| **Python** | `3.9.6` |
| **Compiler Binary (Live Probe)** | `seed/target/release/cinch` |
| **Leak & RC Enforcement** | `CINCH_RC_DEBUG=1 CINCH_LEAK_CHECK=1` (`cinch-leak: live=0 immortal=0 leaked=0`) |
| **Total Wall-Clock Time** | `983.14s` (`16m 23s`, including first-time test-target compilation in fresh lane) |

### Reproduce Locally

```bash
# Optional: build release cinch binary so the live curl probe compiles in ~3s
cargo build --release --manifest-path seed/Cargo.toml --bin cinch

# Run the in-tree checks and available curl interoperability probes
tooling/conformance/run-http-conformance.sh

# Machine-readable JSON output
tooling/conformance/run-http-conformance.sh --json
```

---

## 2. Historical In-Tree Test Matrix (19/19 PASS)

Every suite below ran via `cargo test --manifest-path seed/Cargo.toml --test <target>` inside `seed/` (honoring `seed/.cargo/config.toml`) with `CINCH_RC_DEBUG=1 CINCH_LEAK_CHECK=1`, asserting `cinch-leak: live=0 immortal=0 leaked=0`, zero faults, and zero `exit 73` aborts on every compiled Cinch test binary.

| # | Suite Target | Domain | RFC / Formal Scope | Attack Vectors, Fuzzing & Chaos Verified | Tests | Wall (s) | Harness (s) | Leaks | Faults / `exit 73` | Status |
| :-: | :--- | :--- | :--- | :--- | :-: | :-: | :-: | :-: | :-: | :-: |
| 1 | `net_http_v1` | HTTP/1.1 Smuggling & Fuzzing | RFC 9112, M5 `Http1Machine` | 35 smuggling/malformed attack vectors, 1,000-trial Property differential fuzz, loopback pipelining, 50k zero-alloc | 5/5 | 147.20 | 32.02 | 0 | 0 | **PASS** |
| 2 | `net_http_hpack` | HPACK Header Compression | RFC 7541 Appendix A/B/C | Exact wire vectors C.1–C.6, 256-byte Huffman, padding/overflow DoS rejection, Never-Indexed, 50k zero-alloc | 4/4 | 32.85 | 30.02 | 0 | 0 | **PASS** |
| 3 | `net_http_qpack` | QPACK Header Compression | RFC 9204 Appendix A/B | All 99 static entries, exact wire vectors B.1–B.5, 4-bit nibble DFA, malformed/attack rejection, 50k zero-alloc | 5/5 | 39.64 | 36.77 | 0 | 0 | **PASS** |
| 4 | `net_http_v2` | HTTP/2 & Rapid-Reset Defense | RFC 9113, RFC 9218, CVE-2023-44487, M7 `Http2Machine` | Preface, CONTINUATION lock, flow control, Rapid-Reset `ENHANCE_YOUR_CALM`, 1,000-trial Property torture, 25k multiplexed zero-alloc | 5/5 | 37.59 | 34.74 | 0 | 0 | **PASS** |
| 5 | `net_quic_crypto` | QUIC Crypto & Wire Framing | RFC 9000, RFC 9001 Appendix A | Appendix A.2–A.5 bit-for-bit vectors, varint boundaries, all QUIC frames, core CID steering, 50k 1-RTT zero-alloc | 5/5 | 51.39 | 48.48 | 0 | 0 | **PASS** |
| 6 | `net_quic_recovery` | QUIC Recovery, BBRv2 & CUBIC | RFC 9002 | Sliding ACK map, PTO backoff, persistent congestion, 10 Gbps / 20 ms BBRv2 + CUBIC + pacer sim, 50k zero-alloc | 5/5 | 31.51 | 28.72 | 0 | 0 | **PASS** |
| 7 | `net_quic_conn` | QUIC Connection & Migration Chaos | RFC 9000 §9, RFC 9221, M8 `QuicMachine` | Handshake, Retry, 3x anti-amplification, 0-RTT, KeyUpdate, DATAGRAM, GSO, **1,000-seed 5%-loss + NAT migration chaos**, 20k zero-alloc | 5/5 | 75.69 | 72.93 | 0 | 0 | **PASS** |
| 8 | `net_http_v3` | HTTP/3 & RFC 9297 Datagrams | RFC 9114, RFC 9218, RFC 9297, M9 `Http3Machine` | Critical streams, SETTINGS-first, forbidden H2 frame/setting rejection, GREASE, end-to-end encrypted QUIC H3 + datagrams, 25k zero-alloc | 4/4 | 56.21 | 53.27 | 0 | 0 | **PASS** |
| 9 | `net_http_ws` | WebSockets & Autobahn Corpus | RFC 6455, RFC 8441, Autobahn | RFC 6455 handshake vector, UTF-8 `1007` & protocol `1002` Autobahn corpus, 4-core pinned SPSC Pub/Sub fanout, 50k zero-alloc | 4/4 | 27.76 | 24.30 | 0 | 0 | **PASS** |
| 10 | `net_http_static` | Static Traversal & `sendfile` | RFC 9110 Range/ETag, `sendfile(2)` | 29 path-traversal attack vectors, MIME, `.zst`/`.br`/`.gz`, `304`/`206`/`416`, `HEAD`, LRU/TTL, 256 KiB loopback `sendfile`, 25k zero-alloc | 4/4 | 28.45 | 25.63 | 0 | 0 | **PASS** |
| 11 | `net_http_grpc` | gRPC over HTTP/2 (4 Modes) | gRPC over HTTP/2 Spec | 5-byte framing, 6 timeout units, percent codec, Unary + Server/Client/Bidi streaming + Trailers-Only over `Net.Http.V2.Conn`, 50k zero-alloc | 4/4 | 27.27 | 23.95 | 0 | 0 | **PASS** |
| 12 | `net_http_unified` | Unified Single-Port Server | H1+H2+H3+WS+Static+gRPC+Compat | Single-port multi-protocol loopback, `examples/http-world-record/Main.cinch` build+run, Tier-2 `Net.Http.Compat`, 25k Tier-1 zero-alloc | 3/3 | 111.31 | 108.43 | 0 | 0 | **PASS** |
| 13 | `store_wal` | Storage WAL Chaos | M10 `WalMachine`, `F_NOCACHE` | Format tamper checks, **10,000-seed power-loss & 512B torn-sector chaos**, segment rotation, Darwin `F_NOCACHE` recovery, 50k zero-alloc | 4/4 | 41.38 | 38.55 | 0 | 0 | **PASS** |
| 14 | `store_kv_resp` | KV RESP2/RESP3 Security & Fuzz | RESP2 / RESP3 | 36 DoS/malformed attack vectors, **1,000-trial Property differential fuzz** + split boundaries, 100k pipelined zero-alloc | 4/4 | 27.38 | 24.65 | 0 | 0 | **PASS** |
| 15 | `store_kv_engine` | KV Multi-Core Linearizability | M11 `KvMeshMachine` | SwissTable + tombstone + `INCR`/`DECR` + active/passive TTL + WAL recovery, pinned-core linearizability + live loopback RESP, 100k zero-alloc | 5/5 | 51.94 | 49.13 | 0 | 0 | **PASS** |
| 16 | `store_lsm_engine` | LSM Crash & Compaction Chaos | LSM L0–L2, Bloom, S3-FIFO, CRC32C | Full compaction/scan/Bloom/S3-FIFO/tamper lifecycle, **5,000-seed crash + torn-WAL + compaction chaos** vs linear KV model, 50k zero-alloc | 4/4 | 53.83 | 51.07 | 0 | 0 | **PASS** |
| 17 | `stream_log` | Stream Log Broker & `sendfile` | Partitioned Log, `sendfile(2)` | Group-commit, sparse index, torn-tail crash recovery, multi-core broker + live loopback `sendfile` fetch, 50k zero-alloc | 4/4 | 41.94 | 39.17 | 0 | 0 | **PASS** |
| 18 | `net_aeron` | Aeron Reliable UDP Chaos | Aeron `DATA`/`SM`/`NAK`/`SETUP`, CRC32C | Fragmentation, 3-partition rotation, CRC32C tamper, flow control, Disruptor IPC, **2,000-msg 5%-loss / 10%-reorder / 5%-dup UDP sim**, live UDP, 50k zero-alloc | 4/4 | 36.45 | 33.63 | 0 | 0 | **PASS** |
| 19 | `consensus_vsr` | Consensus VSR 10M-Tick Chaos | M12 `VsrMachine`, JPL Profile | 64B POD ABI, JPL cleanliness, 3/5-node view-change torture + tamper + WAL recovery, **10,000,000-tick VSR chaos**, 50k zero-alloc | 5/5 | 53.33 | 50.54 | 0 | 0 | **PASS** |
| — | **TOTAL** | **19/19 Suites** | **All Engine Protocols & Stores** | **100+ security vectors, 3,000 Property trials, 16,000 chaos seeds, 10M VSR ticks, 7 uncapped formal models** | **83/83** | **983.14** | **815.90** | **0** | **0** | **PASS** |

*Note: `net_http_v1` wall time (`147.20s` vs `32.02s` harness time) includes compiling the `seed` test dependency crate on the first invocation in the fresh lane; subsequent suites reuse the compiled `seed` artifacts (`~2.8s` Cargo overhead per target).*

---

## 3. Aggregate Verification Totals

- **Protocol & Security Attack Vectors Rejected:**
  - HTTP/1.1 RFC 9112 smuggling & malformed corpus: **35 vectors** (`net_http_v1`)
  - Static file path-traversal & encoding/null-byte/symlink corpus: **29 vectors** (`net_http_static`)
  - KV RESP2/RESP3 DoS & malformed frame corpus: **36 vectors** (`store_kv_resp`)
  - Plus HPACK padding/overflow/Huffman DoS (`net_http_hpack`), QPACK dynamic-table/section attacks (`net_http_qpack`), HTTP/2 CVE-2023-44487 Rapid-Reset `ENHANCE_YOUR_CALM` & CONTINUATION-lock (`net_http_v2`), HTTP/3 forbidden H2 frame/setting & critical-stream violations (`net_http_v3`), WebSocket Autobahn UTF-8 `1007` & protocol `1002` rules (`net_http_ws`), and CRC32C tamper injection across WAL/LSM/Aeron/VSR.
- **Property-Based Differential Fuzzing (`Effect.Test.Property`):** **3,000 trials** (1,000 HTTP/1.1 + 1,000 HTTP/2 + 1,000 RESP2/RESP3) with 0 counterexamples.
- **Deterministic Chaos Engineering (`Engine.Sim`):**
  - **10,000 seeds** WAL power-loss & 512-byte torn-sector recovery (`store_wal`)
  - **5,000 seeds** LSM crash, torn WAL tail & L0–L2 compaction vs reference linear KV model (`store_lsm_engine`)
  - **1,000 seeds** QUIC 5%-loss + NAT connection migration (`net_quic_conn`)
  - **2,000 variable-size messages** under 5%-loss / 10%-reordering / 5%-duplication UDP simulation (`net_aeron`)
  - **10,000,000 ticks** Viewstamped Replication cluster chaos simulation (`consensus_vsr`)
- **Exhaustive Uncapped Formal Model Checks (`capped == false`, `0 violations`):**
  - M5 `Http1Machine`, M7 `Http2Machine`, M8 `QuicMachine`, M9 `Http3Machine`, M10 `WalMachine`, M11 `KvMeshMachine`, M12 `VsrMachine`.
- **Zero-Allocation / Zero-Atomic-RC / Zero-Leak Hot Loops:** **870,000+ steady-state protocol/storage cycles** verified across the 19 suites with `CINCH_RC_DEBUG=1 CINCH_LEAK_CHECK=1` (`cinch-leak: live=0 immortal=0 leaked=0`) and compile-time `#[no-alloc]` audits.

---

## 4. External Interop Tool Availability & Live `curl` Verification

### Detected External Tools on Host

| Tool | Status | Path | Version / Notes |
| :--- | :---: | :--- | :--- |
| `curl` | **FOUND** | `/usr/bin/curl` | `curl 8.7.1 (x86_64-apple-darwin26.0) libcurl/8.7.1 (SecureTransport) LibreSSL/3.3.6 zlib/1.2.12 nghttp2/1.69.0` (features include `HTTP2`, `alt-svc`) |
| `h2spec` | **MISSING** | — | Not installed in `PATH` on this host (RFC 9113 framing, CONTINUATION lock, window accounting, Rapid-Reset `ENHANCE_YOUR_CALM`, and 1,000-trial Property torture are verified in-tree via `net_http_v2`, plus live `nghttp2` interop via `curl --http2-prior-knowledge` below). |
| `h2load` | **MISSING** | — | Not installed in `PATH` on this host. |
| `wrk` | **MISSING** | — | Not installed in `PATH` on this host. |
| `redis-benchmark` | **MISSING** | — | Not installed in `PATH` on this host (RESP2/RESP3 pipelining, 36 DoS vectors, 1,000-trial Property fuzzing, and live loopback RESP server tests are verified in-tree via `store_kv_resp` and `store_kv_engine`). |

### Live External `curl` Interop Probe (`Net.Http.Server`)

Because `curl 8.7.1` (linked with `nghttp2/1.69.0`) is installed, `run_http_conformance.py` compiled a short-lived Cinch `Net.Http.Server` binary on an ephemeral loopback port under `CINCH_RC_DEBUG=1 CINCH_LEAK_CHECK=1` and executed live external `curl` requests over TCP:

| Check | Protocol | Endpoint | Verified Assertions | Result |
| :--- | :--- | :--- | :--- | :-: |
| `curl_http1_1_plaintext` | HTTP/1.1 (`--http1.1`) | `GET /plaintext` | `HTTP/1.1 200 OK`, `Hello, World!`, `Alt-Svc: h3=`, `Date: ` | **PASS** |
| `curl_http1_1_json` | HTTP/1.1 (`--http1.1`) | `GET /json` | `HTTP/1.1 200 OK`, `application/json`, `{"message":"Hello, World!"}` | **PASS** |
| `curl_http1_1_radix_param` | HTTP/1.1 (`--http1.1`) | `GET /users/42` | `HTTP/1.1 200 OK`, radix `:id` param extraction `user:42` | **PASS** |
| `curl_http2_prior_knowledge_plaintext` | HTTP/2 h2c (`--http2-prior-knowledge`, `nghttp2`) | `GET /plaintext` | `HTTP/2 200`, `Hello, World!` | **PASS** |

- **Probe Server Teardown:** `exit=0`, `stderr="cinch-leak: live=0 immortal=0 leaked=0"`, `exit_73=false`, total build + live interop + teardown wall time **`9.70s`**.

## 5. Missing External Acceptance

- Full h2spec coverage remains unverified; the h2c curl request above covers
  one interoperability scenario, not the HTTP/2 conformance matrix.
- The complete Autobahn Testsuite was not executed. The imported UTF-8 and
  close-code corpus is a subset, not an Autobahn certification.
- No complete external QUIC/HTTP3 interop matrix is recorded here. In-tree
  encrypted packet exchanges and model checks have a different scope.
- Neither this report nor its PASS rows establish sustained server throughput
  or a world-record performance claim. Linux performance remains deferred.
