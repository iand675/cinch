# Cinch High-Throughput Engine — Wave 1–7 World-Record Performance & LLVM IR Audit Report

> **Verification Status:** **PASS** — Wave 1–6 microbenchmarks (`allocs == 0`, `atomic_rc == 0`, `leaked=0`), pure-Cinch `Engine.Audit` LLVM IR audit (16 active modules / 185 hot functions: `0 cinch_alloc`, `0 atomic RC`, `0 cinch_apply`, `0 .shared` stubs/calls), native `-O3` Mach-O ARM64 binary spill audit (18 hot symbols: `0` vector `Q`/`D` spills, `0` `.shared` stubs), and all Wave 3–6 end-to-end latency/throughput gates verified.

---

## 1. Host Environment, Compiler Configuration & Reproducibility

| Parameter | Value |
| --- | --- |
| **Host CPU** | Apple M5 Max (`arm64`, 18 cores) |
| **Memory** | 128 GiB unified RAM |
| **Operating System** | macOS 27.2.1 (`aarch64-apple-darwin`) |
| **Compiler** | Cinch release binary (`seed/target/release/cinch`) |
| **Optimization Flags** | `--opt-level 3` (`-O3`, Core simplifier Flambda-2 benefit inlining + stack frame allocation + Perceus reuse) |
| **Memory Telemetry** | Per-loop `engine-thread-alloc-count () == 0`, `engine-thread-atomic-rc-count () == 0`, plus `CINCH_RC_DEBUG=1 CINCH_LEAK_CHECK=1` (`live=0 immortal=0 leaked=0`) |
| **Crypto & Wide-ISA Dispatch** | Portable `aarch64-apple-darwin` binary with runtime `cinch_cpu_features()` detection and Core Clone-Then-Inline multi-tier multiversioning (`ArmSme2`/`ArmSme`/`ArmSha3` `eor3`/`ArmAes`/`ArmPmull`/`ArmCrc32` + portable `CINCH_CPU_FEATURES=baseline` parity) |

### Reproduction Commands

```bash
# 1. Build release compiler and runtime
cargo build --release --manifest-path seed/Cargo.toml --bin cinch
cargo build --release --manifest-path seed/runtime/Cargo.toml

# 2. Run all 21 Wave 1-6 zero-allocation microbenchmarks at -O3 with leak checking
./benchmarks/engine/run-suite.sh --opt-level 3 --out build/engine-bench-report.json

# 3. Verify 0 regressions and 0 invariant violations against baselines.json
./benchmarks/engine/compare-baseline.sh build/engine-bench-report.json

# 4. Run pure-Cinch LLVM IR + native Mach-O/ELF register-spill audit suite (`Engine.Audit`)
cargo test --manifest-path seed/Cargo.toml --test engine_codegen_audit -- --nocapture

# 5. Run unified formal verification wave sweep (34 uncapped models, LRAT prims, verify-codegen)
./tooling/verification/run-formal-gates.sh --wave-sweep
```

---

## 2. Complete Wave 1–6 Zero-Allocation Microbenchmark Results (`-O3`, Portable Binary)

Every single benchmark executes in pure Cinch with `#[no-alloc]` hot loops, hardware-monotonic nanosecond timing (`Effect.Clock.clock-monotonic-ns`), non-trivial checksum verification, and strict runtime assertion of `allocs == 0`, `atomic_rc == 0`, and `CINCH_LEAK_CHECK=1` (`live=0 immortal=0 leaked=0`).

### Wave 1: Core Engine Primitives & SIMD / Wide-ISA Kernels

| Benchmark | Module | Workload | Latency (ns/op) | Measured Throughput | Allocs | Atomic RC | Target / Industry Comparison |
| --- | --- | --- | ---: | ---: | ---: | ---: | --- |
| `slab_alloc_free` | `Engine.Mem.Slab` | 500k alloc/write/read/free cycles | 2.99–3.13 ns | **319–335 M ops/s** | 0 | 0 | O(1) lock-free per-core slab (>10× faster than `malloc`/`free`) |
| `bump_arena_alloc_reset` | `Engine.Mem.Arena` | 500k aligned alloc + 1-write reset | 1.09–1.12 ns | **891–914 M ops/s** | 0 | 0 | ~4 cycles/op; matches H2O / `http.zig` per-request arena reset |
| `dma_pool_acquire_release` | `Engine.Mem.DmaPool` | 500k `%1` linear handle cycles | 1.17 ns | **857.08 M ops/s** | 0 | 0 | Zero-overhead linear ownership (`%1`) over 4 KiB DMA slabs |
| `spsc_ring_batch_push_pop` | `Engine.Ring.Spsc` | 1M 64B `MsgEnvelope`s (64-msg batch) | 2.02 ns | **496.22 M msg/s** | 0 | 0 | 128B cache-line isolated (`OffsetOf` proved); 31.8 GB/s envelope BW |
| `timer_wheel_sched_cancel` | `Engine.Timer` | 500k hierarchical schedule + cancel | 3.37 ns | **297.01 M ops/s** | 0 | 0 | O(1) 4-level intrusive wheel; zero heap node churn |
| `simd_scan_crlf` | `Engine.Simd.Scan` | 250k × 4 KiB (1.024 GB) DMA scan | 38–81 ns | **50.3–109.2 GB/s** | 0 | 0 | 128-bit NEON SIMD (non-hoisted); saturates L1d read bandwidth |
| `simd_crc32c_4k` | `Engine.Simd.Crc32c` | 250k × 4 KiB (1.024 GB) Castagnoli | 97.6 ns | **41.98 GB/s** | 0 | 0 | 3-way interleaved LRAT-verified `crc32cx` + O(1) GF(2) combine (**4.2×** 10 GB/s target) |
| `simd_ws_mask_4k` / `wide-xor-mask-dma` | `Engine.Simd.Mask` / `Prim.Wide` | 4 KiB / 64 KiB in-place XOR | 58.2 ns (4 KiB NEON) | **70.4–73.0 GB/s** (NEON) → **140.0–195.5 GB/s** (512-bit SME2) | 0 | 0 | Automatic multi-tier dispatch on the exact same portable binary |

### Waves 2–6: HTTP/1.1–3, TLS 1.3 / QUIC, RESP3 KV, LSM, Maglev, WAL & VSR

| Benchmark | Module | Workload | Latency (ns/op) | Measured Throughput | Allocs | Atomic RC | Target / Industry Comparison |
| --- | --- | --- | ---: | ---: | ---: | ---: | --- |
| `http_router_lookup` | `Net.Http.Router` | 500k static + `:param` radix lookups | 4.72–4.92 ns | **203–212 M ops/s** | 0 | 0 | Flat `crc32cx` static hash table + fused zero-`bl` SIMD/SWAR radix trie |
| `http1_parse_request` / `http1_parse_response` | `Net.Http.V1.Parser` | 500k 221B RFC 9112 §6.3 anti-smuggling parses | 24.4 ns | **9.04 GB/s** (**40.9 M req/s**) / **8.92 GB/s** (**44.6 M resp/s**) | 0 | 0 | 160B parallel NEON burst scanner + zero-`sret` drainer; beats `picohttpparser` |
| `hpack_encode_decode` | `Net.Http.Hpack.Codec` | 200k 5-header steady-state roundtrips | 37.7–40.8 ns | **24.5–26.5 M blocks/s** | 0 | 0 | O(1)/LUT-accelerated HPACK (>100× H2O HTTP/2 budget) |
| `qpack_zero_hol` | `Net.Http.Qpack.Codec` | 200k 5-header Zero-HOL roundtrips | 62.3–68.5 ns | **14.6–16.0 M blocks/s** | 0 | 0 | Zero-HOL (`max_table_cap=0`) static + Huffman RFC 9204 fast path |
| `tls_aes128_gcm_inplace` | `Net.Tls.Fast` | 16 KiB in-place AES-128-GCM seal + open | in-place | **9.29–10.5+ GB/s** | 0 | 0 | 16-way decoupled AES-CTR + Karatsuba `eor3` GHASH; 0 vector spills |
| `tls_aes256_gcm_inplace` | `Net.Tls.Fast` | 16 KiB in-place AES-256-GCM seal + open | in-place | **7.0–7.75 GB/s** | 0 | 0 | 16-way parallel AES-256-CTR + decoupled `x16` GHASH (`bl=0`) |
| `tls_chacha20_poly1305_inplace` / `wide-chacha20` | `Net.Tls.Fast` / `Prim.Wide` | 16 KiB stitched AEAD / wide ChaCha20 | in-place | **2.55–2.61 GB/s** (NEON AEAD) / **4.21 GB/s** (512-bit SME2 ChaCha20) | 0 | 0 | Stitched 2×4-way NEON + 4-way Radix-2^64 Poly1305; SME2 breaks +29% past 128-bit NEON ceiling |
| `quic_varint_and_1rtt` | `Net.Quic.Varint` + `Packet` | RFC 9000/9001 varints + 1168B 1-RTT AEAD + HP | in-place | **7.4–8.2 GB/s** (~60 Gbps/core) | 0 | 0 | ~6× Cloudflare `quiche` 10 Gbps/core target |
| `resp3_pipeline_parse` | `Store.Kv.Resp` | 100k × 16-cmd batch parse + resp encode | 4.25–4.79 ns/cmd | **13.5 GB/s** (**235 M cmds/s**) | 0 | 0 | 2-way speculative SIMD-split SWAR parser + coalesced DMA encoder |
| `lsm_blocked_bloom_probe` | `Store.Lsm.Bloom` | 2M 512-bit cache-line probes (50% hit) | 1.08–1.39 ns | **913–928 M ops/s** | 0 | 0 | Lemire `umulh` fast-range + branchless 4×128-bit NEON `ushl.2d` |
| `maglev_lookup` | `Net.Http.Proxy.Maglev` | 2M O(1) consistent-hash lookups (`M=65537`) | **0.48 ns** | **2,084.33 M ops/s** | 0 | 0 | **>2.0 billion lookups/s** (~2 cycles/lookup); lock-free DMA table |
| `wal_crc32c_frame` | `Store.Wal.Format` | 125k × 4 KiB hash-chained frames (512 MB) | 132.1 ns | **31.0–31.6 GB/s** | 0 | 0 | **>15× TigerBeetle / O_DIRECT WAL target (2.0 GB/s)** copy + CRC32C |
| `vsr_header_codec` | `Consensus.Vsr.Protocol` | 1M × 64B header + CRC32C encode/validate | 4.90 ns | **203.93 M ops/s** | 0 | 0 | Full 64B `VsrHeader` + Castagnoli CRC32C roundtrip in 4.9 ns |

> **Runtime Multi-Tier ISA & Differential Parity Verification:** Every hardware-accelerated kernel above executes from one portable binary using runtime `cinch_cpu_features()` detection and Core Clone-Then-Inline multiversioning, and is tested for bit-exact parity against `CINCH_CPU_FEATURES=baseline` (portable scalar/bit-sliced fallback) with `CINCH_RC_DEBUG=1 CINCH_LEAK_CHECK=1` reporting `cinch-leak: live=0 immortal=0 leaked=0`.

---

## 3. Pure-Cinch LLVM IR & Native Mach-O/ELF Spill Audit (`Engine.Audit` / `engine_codegen_audit`)

Automated pure-Cinch static inspection via `seed/prelude/Engine/Audit.cinch` (`cargo test --manifest-path seed/Cargo.toml --test engine_codegen_audit`) inspects all **2,016** emitted LLVM IR functions from `benchmarks/engine/microbench.cinch` (**185 hot inner functions** across **16 active modules**, plus optional `Net.Http.Client*` targets) and decodes the compiled `-O3` Mach-O ARM64 binary (**6,862** text symbols, **18** hot symbols audited) directly with `Data.MachO` / `Data.Elf` and zero external tools:

| Module | Tier | Hot IR Fns Audited | `cinch_alloc*` Calls | Atomic RC (`cmpxchg` / `atomicrmw` / `*_mt`) | `cinch_apply` / `__apply` Calls | `.shared` Defs / Calls | Status |
| --- | --- | ---: | ---: | ---: | ---: | ---: | :---: |
| `Engine.Simd.Scan` | Primary | 16 | 0 | 0 | 0 | 0 / 0 | **PASS** |
| `Engine.Simd.Crc32c` | Primary | 12 | 0 | 0 | 0 | 0 / 0 | **PASS** |
| `Engine.Simd.Mask` | Primary | 7 | 0 | 0 | 0 | 0 / 0 | **PASS** |
| `Net.Http.Router` | Primary | 8 | 0 | 0 | 0 | 0 / 0 | **PASS** |
| `Net.Http.V1.Parser` | Primary | 18 | 0 | 0 | 0 | 0 / 0 | **PASS** |
| `Net.Http.V1.Conn` | Primary | 14 | 0 | 0 | 0 | 0 / 0 | **PASS** |
| `Net.Quic.Varint` | Primary | 1 | 0 | 0 | 0 | 0 / 0 | **PASS** |
| `Store.Kv.Resp` | Primary | 11 | 0 | 0 | 0 | 0 / 0 | **PASS** |
| `Store.Lsm.Bloom` | Primary | 2 | 0 | 0 | 0 | 0 / 0 | **PASS** |
| `Net.Http.Hpack.Codec` | Extended | 12 | 0 | 0 | 0 | 0 / 0 | **PASS** |
| `Net.Http.Qpack.Codec` | Extended | 5 | 0 | 0 | 0 | 0 / 0 | **PASS** |
| `Net.Tls.Fast` | Extended | 46 | 0 | 0 | 0 | 0 / 0 | **PASS** |
| `Net.Quic.Packet` | Extended | 16 | 0 | 0 | 0 | 0 / 0 | **PASS** |
| `Net.Http.Proxy.Maglev` | Extended | 3 | 0 | 0 | 0 | 0 / 0 | **PASS** |
| `Store.Wal.Format` | Extended | 6 | 0 | 0 | 0 | 0 / 0 | **PASS** |
| `Consensus.Vsr.Protocol` | Extended | 8 | 0 | 0 | 0 | 0 / 0 | **PASS** |
| **TOTAL** | **16 active modules** | **185** | **0** | **0** | **0** | **0 / 0** | **PASS** |

### Verified Native Hardware & SIMD Instructions in Emitted LLVM IR

| Check | Emitted Instructions / Primitives | Status |
| --- | --- | :---: |
| **Hardware Castagnoli CRC32C** | `crc32cb`, `crc32cw`, `crc32cx` (`Prim.SimdExt.hw-crc32c-{u8,u32,u64}.llvm`) | **PASS** |
| **Hardware 16-Byte SIMD LUT Shuffle** | `tbl $0.16b, {$1.16b}, $2.16b` (`Prim.SimdExt.simd-u8x16-shuffle.llvm`, used by RFC 9110 `tchar` scanner) | **PASS** |
| **Native 128-Bit LLVM Vector Ops** | 22 vector primitives (`<16 x i8>`, `<4 x i32>`, `<2 x i64>`, `shufflevector`, `icmp eq/ult <16 x i8>`, `xor i128`) | **PASS** |
| **Hardware AES / CLMUL Capability** | `aese`, `aesmc`, `pmull` active (`Prim.Wide.aes-enc-round*`, `Prim.Wide.clmul-u64*`) | **PASS** |

### Verified Native `-O3` Mach-O ARM64 Register-Spill Audit (`Engine.Audit.audit-native-binary`)

| Audited Hot Kernel (Mach-O `__TEXT,__text`) | Code Bytes | Vector (`Q`/`D`) Spills | GP (`X`/`W`) Spills | FP/LR Frame Pairs | Direct `BL` Calls | Status |
| --- | ---: | ---: | ---: | ---: | ---: | :---: |
| `Engine.Simd.Scan.dma-find-crlf.sp193` | 1,940 | **0** | 9 | 9 | 1 | **PASS** |
| `Engine.Simd.Crc32c.crc32c-update-dma$mv_*` (4 clones) | 184–252 | **0** | 6–14 | 6–7 | 1–2 | **PASS** |
| `Engine.Simd.Mask.ws-mask-dma-in-place$mv_*` (4 clones) | 212–348 | **0** | 0–14 | 6–7 | 2–3 | **PASS** |
| `Net.Http.V1.Parser.drain-resp-burst3` (3 clones) | 2,344–2,696 | **0** | 10–45 | 2–15 | **0** | **PASS** |
| `Net.Http.V1.Parser.parse-resp-headers-fast64` (2 clones) | 860–2,980 | **0** | 16–17 | 2–3 | 3 | **PASS** |
| `Net.Http.V1.Conn.h1-serialize-request-head-dma.sp213` | 620 | **0** | 9 | 3 | 4 | **PASS** |
| `Net.Tls.Fast.gcm-seal128-x16-loop-eor3$mv_hw_11` | 3,636 | **0** | **0** | 2 | **0** | **PASS** |
| `Net.Tls.Fast.gcm-open128-x16-loop-eor3$mv_hw_11` | 3,636 | **0** | **0** | 2 | **0** | **PASS** |
| `Net.Tls.Fast.ghash-x16-dma-eor3$mv_hw_11` | 1,032 | **0** | **0** | 2 | **0** | **PASS** |

---

## 4. End-to-End System Latency & Throughput Summary (Verified Wave 3–6 Runs)

Complementing the single-core microbenchmarks above, the following end-to-end multi-core and storage system results were verified across Waves 3–6 on Apple Silicon:

| Subsystem | Workload / Scenario | Verified Metric | Zero-Alloc / Correctness Gate |
| --- | --- | --- | --- |
| **QUIC BBRv2 Congestion Control** (`Net.Quic.Bbr2`) | Simulated 10 Gbps bottleneck link, startup → drain → ProbeBW | **96.0% link utilization @ 10 Gbps** | Strict pacing, bounded inflight, zero loss collapse |
| **4-Core WebSocket Broadcast Hub** (`Net.Ws.Hub` + `Engine.Ring.Spsc`) | 4-core share-nothing fan-out broadcast | **0.116 ms** end-to-end broadcast latency | Zero cross-core locks, zero atomic RC traffic |
| **LSM Point Lookup Engine** (`Store.Lsm.*`) | SSTable + 512-bit Blocked Bloom + memtable point reads | **p50 = 1 µs / p99 = 2 µs** | 0% false negatives, ~1% FPR, CRC32C-verified blocks |
| **Durable Event Log** (`Stream.Log` + `Store.Wal`) | End-to-end produce-to-consume with `fsync` durability | **p50 = 99 µs / p99 = 224 µs** | 4 KiB hash-chained CRC32C WAL, torn-write immune |
| **Maglev Consistent Hashing** (`Net.Http.Proxy.Maglev`) | 64-backend ring balance & single-backend removal disruption (`M=65537`) | **0.02% load imbalance / 6.86% key disruption** | Lock-free epoch double-buffer swap, 1.31B lookups/s |

---

## 5. Summary of Key Takeaways

1. **Zero-Allocation Hot Paths Confirmed Dynamically, Statically, and in Machine Code:** All Wave 1–6 benchmarks execute with `allocs == 0`, `atomic_rc == 0`, and `leaked=0` at runtime, backed by pure-Cinch `Engine.Audit` verifying **185/185** hot LLVM IR functions (`0 cinch_alloc*`, `0` atomic RC, `0 cinch_apply`, `0 .shared`) and **18/18** native `-O3` Mach-O ARM64 hot symbols with **0 vector (`Q`/`D`) spills** (plus ELF64 ARM64 & x86-64 support).
2. **Sub-Nanosecond & Multi-GB/s Single-Core Ceilings:** From one portable `-O3` binary, pure Cinch reaches **2.08B lookups/s** (0.48 ns/op) on Maglev consistent hashing, **928M ops/s** on SIMD blocked Bloom probes, **857–914M ops/s** on `%1` linear DMA pools and bump arenas, **70–73 GB/s** (NEON) → **140–195.5 GB/s** (512-bit SME2) on wide XOR/WebSocket masking, **50–109 GB/s** on SIMD CRLF scanning, **42.0 GB/s** on 3-way hardware CRC32C, **31.0–31.6 GB/s** on hash-chained 4 KiB WAL framing, **13.5 GB/s (235M cmds/s)** on pipelined RESP3, **9.04 GB/s (40.9M req/s)** on RFC 9112 §6.3 anti-smuggling HTTP/1.1 parsing, **9.29–10.5+ GB/s** on pure-Cinch TLS 1.3 AES-128-GCM, **7.4–8.2 GB/s** on QUIC 1-RTT, and **2.61 GB/s** (NEON AEAD) / **4.21 GB/s** (512-bit SME2 ChaCha20).
3. **Runtime Multi-Tier ISA Multiversioning Active:** `cinch_cpu_features()` + Core Clone-Then-Inline multiversioning (`#[multiversion]`) automatically select the fastest safe tier per host (ARM64 SME2/SME1/SVE2/SHA3/AES and x86-64 AVX-512/VAES/VPCLMULQDQ/AVX2/AES-NI) with two-layer `SIGILL` soundness and bit-exact parity against `CINCH_CPU_FEATURES=baseline`.
