# Cinch Native TLS 1.3 & Networking — Implementation-Attached Formal Proof, LRAT `KernelCert`, Translation Validation & Stage 3 Fixed-Point Audit Report

- **Current verdict:** **Incomplete acceptance. Do not interpret historical passes as completion of the four accepted goals.**
- **Evidence provenance:** The tables below preserve the earlier Antigravity report, not a fresh run against the recovered source. Its fixed point and limited Stage 3 targets do not establish full networking parity.
- **Implementation Language:** 100% pure native Cinch (`seed/prelude/crypto/tls.cinch`, `seed/prelude/Net/**/*.cinch`, `seed/prelude/effect/net.cinch`) — zero Rust TLS implementation

---

## 1. Evidence Summary and Historical Commands

Verification has several distinct attachment boundaries. Models in `Spec.cinch` establish the modeled transition systems, not equivalence of every runtime implementation. ABI laws use actual compiler layouts; cryptographic bitvector proofs must unfold actual live functions; translation validation covers only functions reported verified. Historical skipped functions are not proved.

### Recovery evidence (2026-11-30)

- The isolated induction slice `443851d6ab9bac2bed5fe7808b6ad05f32b69664` passed six focused seed tests. Its checked structural evaluator and portable codec were integrated from `accf800e7c70b35ee2e364d5503ed96a02ebce41`; comparison-only alpha normalization and a fourteen-case native regression were integrated from `43d15e37d3b3f406fc92d77b69dfa7ca623d99ee`. These checks do not supply implementation authority.
- Source registration of those structural bodies, reconstruction from final runtime Core, independent proof replay and the shared F64 identity-call query remain unwired. In particular, a metadata graph is not authority to reduce a declaration; dependent `UPi`/`URequire` signatures still need guard-preserving admission.
- The minimized dependent I64 ordering failure was repaired without weakening identity or sort checks: reconstructed indices and complete function telescopes consistently discard representation levels, not value IDs. A freshly compiled native Cinch checker accepted dependent forwarding and rejected missing bounds and a different dependent value, in 2.17 seconds. This is not a complete ChaCha module or Stage3 run.
- A separate seed bug alpha-renamed distinct free caller values during refinement subsumption. Aligning only the refinement binder and using scoped predicate entailment fixed the new positive/two-negative regression (one test passed, 7.10 seconds); the existing dependent Bytes bounds caller also passed (6.80 seconds).
- Previously emitted `mask-i64` exports had `resolved: null` despite genuine nominal declarations elsewhere in the provider. Producer capture and selfhost primitive export were repaired. Fresh Native producer/facade checks passed (5.03 seconds), and real imported signed addition wrapped max-I64 to min-I64 at runtime (5.69 seconds). Mathematical predicate arithmetic remains portable; it is not runtime machine arithmetic.
- Six narrow consumer probes used that actual emitted provider and a retained native Cinch checker with the repaired Core but the earlier pre-alpha `Type` module. Five matched their expected result in 3.78 seconds: mathematical predicates and bounded Nat increment/narrowing accepted, wrapping-result claims and missing primitive input evidence rejected. The primitive's positive output-refinement forwarding case still failed at `#refinement-result`; this is not a missing nominal or stale-provider diagnosis. The complete independently compiled consumer target timed out after 360 seconds before reporting a consumer case, so it is not accepted.
- The HKDF framing descriptor theorem proves length-field injectivity only. It does not prove distinct same-length labels have distinct complete encoded `HkdfLabel` bytes. Span arithmetic is not a Bytes-content theorem.
- Full networking seed/Stage3 parity, the final combined-source fixed point, measured scaled SAT improvement, complete actual-root POD/enum/DMA coverage, and the complete implementation-mutation matrix remain unverified. No historical PASS below closes these gates.

### Frozen continuation evidence and remaining boundaries

The root continuation uses an independent copy of coherent source `d2eb6ff6f4afa211c4d76bca4719835d3ac10f4f`. Exact source manifests and retained failure provenance are in `local://proof-crypto-final-handoff.md` and `local://proof-recovery-continuation.md`. Component evidence is not final integrated acceptance.

| Accepted goal | Fresh bounded evidence | Still unverified or unsupported |
| :--- | :--- | :--- |
| Actual Core-to-LLVM validation | TV child `6e025524` reports seven actual-root positives and six rejected/disproved mutants; actual TLS kernel step and HTTP/2 header have strict LRAT evidence. | Complete named POD/enum/TLS-record roots, full symbolic DMA, authenticated Bytes backing and physically live writable spans. A total modular memory law is not LLVM defined-memory evidence. |
| Implementation crypto and wire proofs | Separate frozen codec child verifies all QUIC widths and universal WebSocket header partitions; all eighteen codec body mutants are disproved. CT child has seven native tests and a repaired seed-compiled selfhost runner. The actual HKDF caller emits the expected RFC8446 sample bytes with zero leaks. | Full AES inverse composition, current-source SIMD/scalar bridge, whole arbitrary-length WebSocket masking, actual emitted crypto-root CT and complete encoded HKDF content injectivity. The old Bool/BV panic, concat-clamp counterexample and timeouts are not passing evidence. |
| Composition, structural data and guards | The seed now moves its original Scheme/local-type/unifier tables with the same checked Program and captures actual renumbered ABI slots. Three real-prelude source consumers pass, including nominal impostor rejection and erased-argument closure-stage identity. Three float-literal tests distinguish physical Eq from numeric comparison. | This typed context is not a Bytes body interpreter or allocation/lifetime certificate. The independent selfhost frame/world source gate does not supply the missing general compare-zero observer laws or HKDF scalar/bitvector bridge. Full structural and proof-case parity still requires integrated kernel execution. |
| Selfhost performance and networking parity | Focused seed and isolated seed-compiled selfhost component observations are retained separately. | No final full networking seed/Stage3 matrix, combined-source fixed point or measured scaled SAT improvement has been established by this continuation. |

The live `tls-hkdf-expand-label` now calls the extracted inline `tls-hkdf-label-encode`, preserving its original byte order, allocations and copy behavior. Its full-content goals use actual `bytes-compare encoded1 encoded2 == 0`, not pointer equality of mutable Bytes. The standalone persistent byte-content domain has alias-sensitive epochs and memmove prestate tests, but remains unregistered and unattached to source proof execution.

The sealed native source context exposes no mutable Program. Consuming it drops the context before returning a mutable Program; query types borrow the same checked tables rather than a copied interface or diagnostic parameter name. It retains the actual target profile and selected primitive payload. This does not yet authenticate a runtime ABI artifact, live allocation or writable permission. Runtime Bytes includes readonly static, mapped and view variants; only an owned mutable allocation is accepted by the actual mutation ABI.

### Concrete read-only input counterexample (2026-12-01)

The frozen producer lane `a05a88b139fd88916bcaca9793ed8185446eac38` executed `actual_typed_source_original_full_mask_rejects_mapped_mutation` successfully in 10.36 seconds. The actual public mapper accepted a stable one-byte file descriptor; the complete unchanged private `wire-mask-bytes-claim buffer 0 1 1 0 0` then reached the runtime's defined read-only mutation fault (exit 71), before returning a Boolean. The original implementation prefix SHA256 is `90aaa3395b95db1f7125ccccd2c8add1af47ce20a9578ee4b15878f1a66ac908`.

This is a valid typed Source-input counterexample to an unconditional no-fault or writable-Bytes premise, not a proof of the masking claim. Neither the implementation body nor its input domain was rewritten to obtain acceptance. Actual command, prerequisites and runtime provenance are retained in `local://owned-bytes-domain-original-mask-successor-manifest.json`; execution evidence is `local://792.log`. Source Stage3, general physical protocol closure and the arbitrary-length masking law remain unaccepted.


### Historical gate observations

| Gate | Scope | Key Result | Violations | Status |
| :--- | :--- | :--- | :---: | :---: |
| **Gate 1 — Exhaustive TLA+ Model Checking & Stuttering Refinement** | M1–M15 + M6b (15 `Spec.cinch` files, 32 machines) | **32/32 `capped: false`**, **71/71 temporal contracts passed**, **16/16 concrete refinements passed with `has_measure: true`** (100% strictly decreasing stuttering measures) | **0** | **PASS** |
| **Gate 2 — Strict JPL LRAT `KernelCert` Primitives** | `Prim.SimdExt`, `Prim.Wide`, `Text.Crc64` | **139/139 `TrustTier::KernelCert`** (`Prim.SimdExt` 27/27, `Prim.Wide` 104/104, `Text.Crc64` 8/8; `Prim.Wide.clmul-u64` & `Text.Crc64.crc64-clmul` removed from `tcb_allowlist.json`) | **0** | **PASS** |
| **Gate 3 — Implementation-Attached ABI (`SizeOf`/`AlignOf`/`OffsetOf`), Function-Unfolding LRAT Rewrites, & Phase-Indexed GADTs** | `Engine.Ring.Spsc`, `Net.Tls.Ktls`, `Net.Tls.Fast`, `Net.Aeron.Protocol`, `Net.Quic.Varint`, `Net.Http.V2.Frame`, `Net.Http.WebSocket.Frame`, `Effect.Net` | **8/8 real prelude modules PASS** (`SizeOf`/`AlignOf`/`OffsetOf` reduced directly from compiler ABI layouts; 15 universal $2^8/2^{16}/2^{32}/2^{64}/2^{96}$ LRAT `KernelCert` laws unfolded directly from real function bodies; integrated `TlsTypedChannel` & `TypedSocket` GADTs) | **0** | **PASS** |
| **Gate 4 — Real-Module LLVM Translation Validation (`cinch verify-codegen --module=<Mod>`)** | `Net.Aeron.Protocol`, `Net.Quic.Varint`, `Net.Http.V2.Frame`, `Net.Http.WebSocket.Frame`, `Net.Tls.Fast` | **175 real prelude networking functions `[VERIFIED]`** (`SemGraph(Core) ⊑ SemGraph(LLVM)` via LRAT `KernelCert` + Perceus RC safety), **0 disproved** across all 5 modules | **0** | **PASS** |
| **Gate 5 — 128B Cache-Line Separation (`--audit-cache-line`)** | `Engine.Ring.Spsc` | `structs=2`, `cursor_pairs=1` (128-byte producer/consumer cursor isolation, independently confirmed via native `OffsetOf SpscRingHeader` proof) | **0** | **PASS** |
| **Gate 6 — `mem_contract` v2 Unsafe Boundary Audit** | `Prim.Atomic` (30), `Prim.Sys.Io.Linux` (72 / 71 syscalls), `Prim.Sys.Io.Darwin` (1) | **0 violations**; 0 `unsafe llvm` primitives anywhere in `Engine.*`/`Net.*`/`Store.*`/`Stream.*`/`Consensus.*` | **0** | **PASS** |
| **Gate 7 — Self-Hosted Compiler Parity & Stage 3 Fixed Point** | `compiler/` (`./tooling/bootstrap.sh check` + `run_stage_targets.py --stage 3`) | **Stage 2 == Stage 3 verified fixed point** (all smokes, interface self-check, changed-source probe PASS); Stage 3 passes `goal_tactics` (15/15 including native `SizeOf`/`AlignOf`/`OffsetOf`, function-unfolding LRAT `rewrite`, 10 proof combinators, 7 tactics), rigid-index GADT refinement (`dependent`), and temporal stuttering refinement measures (`temporal_machine`) | **0** | **PASS** |

### Historical Reproduction Commands (Not Current Acceptance)

```bash
# 0. Build the release compiler binary
cargo build --release --manifest-path seed/Cargo.toml --bin cinch

# 1. Full formal verification sweep (M1-M16+M6b, 128B cache-line, JPL LRAT prims,
#    8 implementation-attached proof modules, 5 real-module verify-codegen suites, unsafe audits)
./tooling/verification/run-formal-gates.sh \
  --wave-sweep \
  --cinch seed/target/release/cinch

# 2. Implementation-attached formal proof & TLS/networking integration tests
cargo test --release --manifest-path seed/Cargo.toml \
  --test net_formal_proofs --test net_tls_fast --test goal_tactics \
  --test dependent --test temporal_machine --test prim_verify_diff --test prim_verify_engine_ext

# 3. Rebuild Stages 1-3 and verify Stage 2 == Stage 3 fixed point
./tooling/bootstrap.sh check

# 4. Stage 3 self-hosted test parity
python3 tooling/run_stage_targets.py --stage 3 --out /tmp/stage3-parity \
  goal_tactics dependent temporal_machine
```

---

## 2. Gate 1 — Complete M1–M15 + M6b Formal Model Matrix (32 Machines, 100% `has_measure: true`)

All 15 `Spec.cinch` specifications (32 state machines) were exhaustively model-checked with `CINCH_MODEL_FAIL_ON_CAPPED=1` and `cinch model inspect --model-fail-on-capped --json`. Every machine terminated with `capped: false`, **71/71 temporal contracts passed**, and **16/16 concrete refinements passed with explicit strictly decreasing stuttering measures (`has_measure: true`)**:

| ID | Module | Concrete Machine | Abstract Machine | States | Edges | `capped` | Contracts | Refinement & Measure |
| :-: | :--- | :--- | :--- | ---: | ---: | :---: | :---: | :--- |
| **M1** | `Engine.Mem.Slab.Spec` | `SlabMachine` | `AbstractSlabMap` | 1,728 | 4,536 | `false` | 3 / 3 | PASS (`has_measure: true`) |
| **M2** | `Engine.Ring.Spec` | `RingSyncMachine` | `AbstractFifoQueue` | 344 | 616 | `false` | 4 / 4 | PASS (`has_measure: true`) |
| **M3** | `Engine.Reactor.Spec` | `ReactorBufMachine` | `AbstractLinearPool` | 125 | 525 | `false` | 4 / 4 | PASS (`has_measure: true`) |
| **M4** | `Engine.Timer.Spec` | `TimerWheelMachine` | `AbstractTimerSet` | 1,773 | 5,737 | `false` | 4 / 4 | PASS (`has_measure: true`) |
| **M5** | `Net.Http.V1.Spec` | `Http1Machine` | `AbstractReqResPipe` | 64 | 116 | `false` | 6 / 6 | PASS (`has_measure: true`) |
| **M6** | `Net.Tls.Fast.Spec` | `Tls13Machine` | `AbstractSecureChannel` | 128 | 336 | `false` | 5 / 5 | PASS (`has_measure: true`) |
| **M6b** | `Net.Tls.Fast.Spec` | `Tls13ProtocolMachine` | `AbstractBidirectionalTls` | 64 | 109 | `false` | 4 / 4 | PASS (`has_measure: true`) |
| **M7** | `Net.Http.V2.Spec` | `Http2Machine` | `AbstractMultiplexedHttp` | 71 | 149 | `false` | 5 / 5 | PASS (`has_measure: true`) |
| **M8** | `Net.Quic.Spec` | `QuicMachine` | `AbstractOrderedByteStream` | 171 | 308 | `false` | 5 / 5 | PASS (`has_measure: true`) |
| **M9** | `Net.Http.V3.Spec` | `Http3Machine` | `AbstractMultiplexedHttp` | 92 | 298 | `false` | 6 / 6 | PASS (`has_measure: true`) |
| **M10** | `Store.Wal.Spec` | `WalMachine` | `AbstractDurableLog` | 74 | 177 | `false` | 4 / 4 | PASS (`has_measure: true`) |
| **M11** | `Store.Kv.Spec` | `KvMeshMachine` | `AbstractAtomicKv` | 178 | 436 | `false` | 4 / 4 | PASS (`has_measure: true`) |
| **M12** | `Consensus.Vsr.Spec` | `VsrMachine` | `AbstractReplicatedLog` | 362 | 547 | `false` | 6 / 6 | PASS (`has_measure: true`) |
| **M13** | `Net.Aeron.Spec` | `AeronTransportMachine` | `AbstractReliableLog` | 60 | 111 | `false` | 4 / 4 | PASS (`has_measure: true`) |
| **M14** | `Net.Http.WebSocket.Spec` | `WebSocketMachine` | `AbstractWsChannel` | 8 | 19 | `false` | 4 / 4 | PASS (`has_measure: true`) |
| **M15** | `Net.Http.Proxy.Spec` | `ProxyPoolMachine` | `AbstractBreaker` | 21 | 48 | `false` | 3 / 3 | PASS (`has_measure: true`) |
| **Total** | **16 Concrete + 16 Abstract** | — | — | **7,113** | **20,031** | **0 / 32 capped** | **71 / 71** | **16 / 16 PASS (`has_measure: true`)** |

---

## 3. Gate 2 — Strict JPL LRAT `KernelCert` Hardware Crypto & SIMD Primitives

| Module | `obligations_total` | `verified` | `disproved` | `rejected_by_policy` | `unverified` | Trust Tier |
| :--- | ---: | ---: | ---: | ---: | ---: | :--- |
| `Prim.SimdExt` | **27** | **27** | 0 | 0 | 0 | **100% `TrustTier::KernelCert` (LRAT)** |
| `Prim.Wide` | **104** | **104** | 0 | 0 | 0 | **100% `TrustTier::KernelCert` (LRAT)** |
| `Text.Crc64` | **8** | **8** | 0 | 0 | 0 | **100% `TrustTier::KernelCert` (LRAT)** |
| **Total** | **139** | **139** | **0** | **0** | **0** | **100% `TrustTier::KernelCert`** |

`Prim.Wide.clmul-u64` and `Text.Crc64.crc64-clmul` were upgraded from `assumed` to `justify verify` (cross-target x86_64 PCLMULQDQ / aarch64 NEON PMULL / portable equivalence) and removed from `tooling/verification/tcb_allowlist.json`.

---

## 4. Historical Gate 3: Implementation Attachment Boundaries

The earlier report placed the following declarations in real implementation modules. Their presence does not establish every live computation: ABI layout laws, function-unfolding bitvector laws, descriptor arithmetic and modeled phase invariants have different attachment boundaries. Full codec and HKDF byte-content claims require their own actual-implementation evidence.

1. **Native Compiler `SizeOf T`, `AlignOf T`, `OffsetOf T field` (in BOTH `seed/` and `compiler/`):**
   - `Engine.Ring.Spsc`: `spsc-ring-header-cache-line-proof` (`SizeOf SpscRingHeader == 384`, `AlignOf == 128`, `OffsetOf head + 128 <= OffsetOf tail`, `OffsetOf tail + 128 <= OffsetOf ring-mask`).
   - `Net.Tls.Ktls`: `ktls-aes128-abi-verified`, `ktls-aes256-abi-verified`, `ktls-chacha20-abi-verified` against all three `<linux/tls.h>` `#[repr(C)]` kernel structs.
   - `Net.Tls.Fast`: `tls-fast-pod-abi` (`TlsAeadKey` & `TlsFastRecord` sizes, alignments, and field offsets).
   - `Net.Aeron.Protocol`: `aeron-headers-abi-verified` (`AeronDataHeader` 32B, `AeronStatusHeader` 36B, `AeronNakHeader` 28B, `AeronSetupHeader` 32B + exact offsets).
   - `Net.Quic.Varint`: `quic-varint-decoded-abi` (`VarintDecoded` 16B, align 8, offsets).
   - `Net.Http.V2.Frame`: `h2-frame-header-abi` (12B), `h2-payload-bounds-abi` (16B).
   - `Net.Http.WebSocket.Frame`: `ws-sha1-state-abi` (20B).
2. **Function-Unfolding LRAT `KernelCert` `rewrite ... justify verify` (in BOTH `seed/` and `compiler/`):**
   - `Net.Tls.Fast`: `ghash-length-block-aad-bits` & `ghash-length-block-ct-bits` (universal over all $2^{64}$ `(aad, ct)` pairs against `ghash-length-block` — NIST SP 800-38D §7.1).
   - `Net.Aeron.Protocol`: `aeron-align32-idempotent`, `aeron-align32-aligned`, `aeron-align32-i32-aligned`, `aeron-pow2-rejects-zero`, `aeron-position-roundtrip-term-id`, `aeron-position-roundtrip-term-offset` (universal over $2^{32}$ / $2^{96}$ inputs).
   - `Net.Quic.Varint`: `quic-varint-len-valid-values`, `quic-varint-len-nonzero-within-max`, `quic-varint-len-overflow-returns-zero` (universal over $2^{64}$ `U64` values).
   - `Net.Http.V2.Frame`: `h2-stream-id-mask-clears-rbit` (universal over $2^{32}$).
   - `Net.Http.WebSocket.Frame`: `ws-opcode-control-data-disjoint`, `ws-opcode-valid-partition`, `ws-close-code-rejects-rfc6455-forbidden` (universal over $2^8$ opcodes and $2^{16}$ RFC 6455 close codes).
3. **Integrated Rigid-Index Phase GADTs:**
   - `Net.Tls.Fast.TlsTypedChannel (phase :: Nat)` wrapping real `TlsFastClientHandshake` / `TlsFastConn` so 1-RTT sealing/opening/rekeying on a handshaking or closed channel is a compile-time type error.
   - `Effect.Net.TypedSocket (phase :: Nat)` wrapping real `Listener` / `Socket` so reading/writing/accepting on a closed or wrong-phase socket is a compile-time type error.

---

## 5. Gate 4 — Real-Module LLVM Translation Validation (`cinch verify-codegen --module=<Mod>`)

The historical run reported the following partial translation-validation coverage. A zero disproved count does not turn unsupported or skipped functions into proofs.

| Prelude Module | Functions Audited | Verified | Skipped | Disproved |
| :--- | ---: | ---: | ---: | ---: |
| `Net.Aeron.Protocol` | 72 | 32 | 40 | 0 |
| `Net.Quic.Varint` | 13 | 1 | 12 | 0 |
| `Net.Http.V2.Frame` | 84 | 54 | 30 | 0 |
| `Net.Http.WebSocket.Frame` | 105 | 51 | 54 | 0 |
| `Net.Tls.Fast` | 136 | 37 | 99 | 0 |
| **Total** | **410** | **175** | **235** | **0** |

---

## 6. SHA-256 Reproducibility Digest

```text
7eb32107fb0d8dcb4c534e8c0faff88b9bc15cc970c281680fad7623c99e43c3  seed/prelude/consensus/vsr/spec.cinch
d9289e36fb4bdb7961efe35728a0611038f0a66a108a306ee9675821832b99fc  seed/prelude/engine/mem/slab/spec.cinch
d922de704126321a04f54ed09adcdce4b51032b69c16a3deec83bb3e8c14fb29  seed/prelude/engine/reactor/spec.cinch
89bd4c6f670635d6ae4d7a393bbadabf92d86d1c2f877aa2ba9f826cfbfcb532  seed/prelude/engine/ring/spec.cinch
3795b2ba002e532093372c75683cf6692056ce921a8c9e390b982d7a1d380c79  seed/prelude/engine/timer/spec.cinch
854f3c1b058c7a874bdd5ba5c28cf73466bda0d5e6d5defab0ca15655cd0ffc4  seed/prelude/net/aeron/spec.cinch
ba486db5c98110b6d6bb51a3c411c90423cc83c38e2eba0ac788146691a613bc  seed/prelude/net/http/proxy/spec.cinch
a43eacc9076aa44fbf691e1f1898b0212e1edb3b41fc2bda5d12e4a3b8443942  seed/prelude/net/http/v1/spec.cinch
fd1c28d1197d09223d91659ee67989332a2b92c5eefcb1472e2910de82d8d1c7  seed/prelude/net/http/v2/spec.cinch
8fc348246d1a1a20a9e5b641194a21ed7dd9cdea085f38a08453f53f8027cd41  seed/prelude/net/http/v3/spec.cinch
18d974fedde1fe302af030abe9ae80e8eeff5fe0adf8f82216aa90172c0c92d6  seed/prelude/net/http/web-socket/spec.cinch
cbc4d7ad643f329e94bc214046e6543678d6fa0d9a3f715c36f5340b8fa64196  seed/prelude/net/quic/spec.cinch
6687573a033e6fd67ca6bb3f9fa701dc813ac17a0af0e2575f625abef3273a94  seed/prelude/net/tls/fast/spec.cinch
645c42545853b57513130de62e92def95f33790f7fb5bbee68d757e7f1d456f1  seed/prelude/store/kv/spec.cinch
65bfc8a46fc43ee9b5684df5d6e14dedbe0f5248df819a71b4b467cf7c415358  seed/prelude/store/wal/spec.cinch
c663bcfbfaf9b14a055bcdee3df4d7299e5d6e6a5326abfbef43f8c568eaa576  tooling/verification/tcb_allowlist.json
867d262955bb0ab854ce592622d77ed1a90484373516d932651f3ed5ae40a436  seed/prelude/.cinchpkg
f80a9240eb4730e509a45fdebe9973dc5bdb545ed7f89a5e689865347289eb90  compiler/pins/stage0.lock.json
```
