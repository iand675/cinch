# Standard library architecture

Cinch's standard library lives under `seed/prelude/` (331 `.cinch` modules across `Algebra`, `Category`, `Crypto`, `Data`, `Effect`, `Function`, `Image`, `Prim`, `Relation`, and `Text`). Checked API documentation is generated from compiled `.cinchif` interfaces into [`library/`](../library/00-index.md) and published with Hoogle-style type search at `/packages/stdlib/`.

---

## 1. Organization and embedded boundary

- **Embedded base (`seed/prelude/cinch-base.cinchpkg`):** 70 foundational modules embedded directly into the compiler (`Prelude`, core data types, algebraic/category classes, basic text/bytes/effects, and platform facades `Prim.Sys.*`).
- **Extended standard library (`seed/prelude/`):** 261 additional modules compiled on demand when imported by consumer projects or packaged into library objects, covering cryptography (`Crypto.*`, including AES, ChaCha20-Poly1305, Ed25519, P-256/ECDSA, X25519, HPKE, RSA, TLS 1.3, X.509, ML-KEM, ML-DSA), networking and protocols (`Effect.Http`, `Effect.Net`, `Effect.Tls`, `Effect.Smtp`, `Effect.Rpc`), formats (`Text.Json`, `Text.Toml`, `Text.Yaml`, `Text.Xml`, `Text.Csv`, `Text.Html`, `Text.Template`, `Text.Url`, `Text.Regex`), compression (`Text.Flate`, `Text.Gzip`, `Text.Zlib`, `Text.Bzip2`, `Text.Tar`, `Text.Zip`), image codecs (`Image.Png`, `Image.Jpeg`, `Image.Gif`, `Image.Draw`), datetime, and mutable containers.
- **Pure Cinch first:** cryptographic primitives, parsers, compression, and codecs are written in pure Cinch wherever possible, reserving inline LLVM `prim`s strictly for SIMD/atomic/hardware kernels that cannot be expressed portably.
- **HTML:** `Text.Html.Tokenizer` scans byte spans with SIMD. `Text.Html.Document` parses HTML5 documents and fragments into a node tree and serializes them using Wireform's encoding rules. `Text.Html.Selector` queries the tree with CSS selectors, and `Text.Html.Rewriter` applies element and token edits to incremental byte streams. [Wireform source](https://github.com/iand675/wireform-/tree/2c6998b937360882ecd4cd666b693f145a08b79c/wireform-html)
- For XML, `Text.Xml` supplies SAX events, chunk-fed parsing, and bounded expansion of internal text entities. `Text.Xml.Stream` adds effectful SAX folds and bounded concurrent delivery. `Text.Xml.FastDOM` retains byte spans in the original input and materializes them with the same namespace and entity rules. `Text.Xml.Value`, `Text.Xml.Path`, `Text.Xml.DSL`, and `Text.Xml.XSLT` expose the value tree, queries, and transforms. `Text.Xml.Schema` and `Text.Xml.CodeGen` generate Cinch types and codecs from XSD. `Text.Xml.Derive` builds record codecs from constructors and field projections, and `Text.Xml.Literal` emits parsed XML as Cinch declarations. `Text.Xml.Binary` uses the prelude Base64 codec for `xs:base64Binary`. [Wireform source](https://github.com/iand675/wireform-/tree/2c6998b937360882ecd4cd666b693f145a08b79c/wireform-xml)

---

## 2. Arrays, copy-on-write sequences, and mutable containers

### Choosing a sequence type (asymptotic complexity)

Cinch provides two first-class pure copy-on-write (COW) sequence types alongside linked `List`, fixed `Array`, and region-scoped mutable containers. Both COW types use Perceus reference counting (`cinch_slots_ensure_unique`'s 4-instruction inline uniqueness fast path and counted-hole `slots-take`) to mutate in place when uniquely owned (`rc == 1`) and copy cleanly when shared (`rc > 1`):

| Operation | `Data.List` | `Data.Array` | `Data.ArrayList` (Unique / Shared) | `Data.Vector` (Unique / Shared) | `Data.Mutable.Vec` (`{Mut r}`) |
| --- | --- | --- | --- | --- | --- |
| `length` | $O(n)$ | $O(1)$ | $O(1)$ / $O(1)$ | $O(1)$ / $O(1)$ | $O(1)$ |
| Index (`get`) | $O(i)$ | $O(1)$ | $O(1)$ / $O(1)$ | $O(1)$ ends & $\le 32$; $O(\log_{32} n)$ | $O(1)$ |
| Point update (`set` / `update-at`) | $O(i)$ | $O(1)$ / $O(n)$ | $O(1)$ / $O(n)$ | $O(1)$ ends; $O(\log_{32} n)$ in-place / path-copy | $O(1)$ |
| Back `push` / `pop` | $O(n)$ | $O(n)$ | Amort. $O(1)$ / $O(n)$ | Amort. $O(1)$ / Amort. $O(1)$ + $O(\log_{32} n)$ flush | Amort. $O(1)$ |
| Front `prepend` / `pop-front` | $O(1)$ | $O(n)$ | $O(n)$ | Amort. $O(1)$ / Amort. $O(1)$ + $O(\log_{32} n)$ flush | $O(n)$ |
| `slice` / `take` / `drop` / `split-at` | $O(k)$ | $O(k)$ | $O(1)$ zero-copy slice | $O(\log_{32} n)$ | $O(k)$ |
| `append` (`<>`) | $O(n)$ | $O(n + m)$ | $O(m)$ amort. / $O(n + m)$ | $O(\log_{32} \min(n, m))$ (RRB) | $O(m)$ amort. |
| `foldl` / `foldr` | $O(n)$ (pointer chase) | $O(n)$ contiguous | $O(n)$ contiguous | $O(n)$ chunked 32-elem leaves | $O(n)$ contiguous |
| `map-in-place` / `reverse` | $O(n)$ alloc | $O(n)$ alloc | $O(n)$, $O(1)$ extra / $O(n)$ | $O(n)$, $O(1)$ extra / $O(n)$ | $O(n)$, $O(1)$ extra |
| `sort` | $O(n \log n)$ | — | $O(n \log n)$ in-place / $O(n)$ copy | — | $O(n \log n)$ in-place |
| Scoped batch mutation (`with-mut`) | — | — | $O(1)$ thaw+freeze / $O(n)$ entry | — | Native `{Mut r}` |

- **`Data.ArrayList`:** contiguous COW dynamic array (`store`, `offset`, `len`, `cap`) with $O(1)$ zero-copy slicing, zero-RC-traffic move-growth when unique, hole-based `arraylist-update-at` for nested containers, and zero-copy Rank-2 `arraylist-with-mut` thawing into `Data.Mutable.Vec r a`. Best for linear / uniquely owned workloads, tight numeric loops, sorting, and $O(1)$ slicing.
- **`Data.Vector` + `Data.Vector.Kernel`:** RC-native Root-is-Leaf 32-way persistent RRB-Vector with amortized $O(1)$ double-ended nullable buffers:
  - `Empty` is an immortal 0-field singleton (`0` bytes allocated).
  - `SmallLeaf` (`1 <= len <= 32`) is a single flat slab leaf (`4 -> 8 -> 16 -> 32`, 1 deref).
  - `Tree` (`len > 32`) is a 64-byte root with `#[repr(niche)]` `OptBuf a` (`NoBuf` = literal NULL `i64 0` until an end is used, freed back to NULL on drain), right-aligned `head` (`[32 - hlen .. 32)` for shift-free `push-front`/`pop-front` and zero-copy leaf flushes), left-aligned `tail`, and 280B 32-way nodes served by `small.rs`'s lock-free `MAX_SMALL = 512` slab pages. Radix, balance, and double-ended partition invariants in `Data.Vector.Kernel` are proved via `by bv_decide`.
  - Best for persistent snapshots, double-ended queues, structural sharing, and $O(\log_{32} n)$ concat/split.

### Immutable arrays, tensors, and columnar tables
- **`Data.Array` / `Data.Array.Packed`:** native contiguous arrays backed by runtime array blocks, supporting bounds-checked indexing, COW `array-set` ($O(1)$ unique, $O(n)$ shared), hole-based `array-update-at` (`Data.Array.Edit`), binary search (`Data.Array.Search`), and range edits.
- **`Data.Tensor` / `Data.Array.Compute`:** multi-dimensional tensors and zero-copy shape-indexed views (`View1`, `View2`, `View3`) powering parallel CPU and Metal GPU pipelines (see [`effects-and-concurrency.md`](effects-and-concurrency.md)).
- **`Data.Columnar`:** structure-of-arrays (SoA) columnar storage for cache-friendly bulk processing.

### Scoped mutable containers (`Data.Mutable.*`) and Rank-2 `run-mut`
Mutable data structures are built over a small trusted region-scoped slot core (`Data.Mutable.Var`, `Data.Mutable.Array`) so mutation is lexically scoped, cannot escape its region, and respects reference-counting mark-on-publish invariants. `Data.Mutable.run-mut :: forall a. (forall (r :: Region). Unit ->{Mut r} a) -> a` encapsulates local `{Mut r}` mutation into a pure value in $O(1)$ without leaking region handles, and `Data.Mutable.Bytes` (`bytes-with-mut`) / `Data.ArrayList` (`arraylist-with-mut`) expose zero-copy COW thaw/freeze on top of `run-mut`:
- Sequence & buffer structures: `Data.Mutable.Vec`, `Data.Mutable.Bytes`, `Data.Mutable.Deque`, `Data.Mutable.Ring`, `Data.Mutable.LinkedList`, `Data.Mutable.BitSet`.
- Associative & priority structures: `Data.Mutable.Map`, `Data.Mutable.HashTable`, `Data.Mutable.HashSet`, `Data.Mutable.IndexMap`, `Data.Mutable.BTree`, `Data.Mutable.BTreeSet`, `Data.Mutable.Heap`, `Data.Mutable.HeapView`, `Data.Mutable.LruCache`, `Data.Mutable.UnionFind`.

---

## 3. Datetime (`Data.Time.*`, `Text.Time.*`, `Effect.Time.*`)

Cinch separates machine time from civil calendar time in four clean layers:
1. **Machine time:** `Data.Time.Duration`, `Data.Time.Monotonic`, `Data.Time.Timestamp` (instant on a continuous timeline).
2. **Civil time & spans:** `Data.Time.Date`, `Data.Time.TimeOfDay`, `Data.Time.DateTime`, `Data.Time.Weekday`, `Data.Time.Unit`, `Data.Time.Span`, `Data.Time.Offset`.
3. **Time zones & zoned arithmetic:** `Data.Time.Zone`, `Data.Time.Zone.Tzif` (TZif binary database reader), `Data.Time.Zone.Posix`, `Data.Time.Zoned`, `Data.Time.Zoned.Arithmetic`, and `Effect.Time` / `Effect.Time.Zone` for system clock and local zone lookup.
4. **Formatting & parsing:** `Text.Time.Iso`, `Text.Time.Rfc2822`, `Text.Time.Rfc9557`, `Text.Time.Duration`, `Text.Time.Strtime`, `Text.Time.Zoned`, `Text.Time.Scan`.

---

## 4. JSON representation (`Text.Json.*`)

JSON parsing and encoding are layered so callers only pay for the fidelity they need:
- **`Text.Json.Value` / `Text.Json.Dynamic`:** low-allocation parsed value trees and dynamic accessors.
- **`Text.Json.Codec`:** typed encoding/decoding codecs.
- **`Text.Json.Binary32`:** compact binary/indexed representation for fast loading of large JSON documents (such as compiled interfaces and manifests).

---

## 5. Standard library parity tracking

Cinch uses Go's standard library (180 public packages) as a systematic coverage checklist rather than an ad-hoc wish list. Machine-readable coverage status is maintained in [`design/stdlib-surface.json`](stdlib-surface.json) and audited with:

```sh
tooling/audit-stdlib-surface.sh --go /path/to/go --check
tooling/audit-stdlib-surface.sh --go /path/to/go --package io
```

Every package entry distinguishes `complete`, `partial`, and `unreviewed` coverage along with remaining gaps. Performance regressions across codecs, hashes, byte search, and streaming pipelines are tracked via `tooling/bench_stdlib.py` (see [`benchmarks/stdlib/README.md`](../benchmarks/stdlib/README.md)).
