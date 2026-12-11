# Standard library (`cinch/stdlib`)

Standard library API reference extracted from checked `.cinchif` compiler interfaces across **119 modules** and **4,201 indexed declarations**. Published under [`/packages/stdlib/`](/packages/stdlib/) alongside the [package catalogue](/packages/).

<form class="doc-hoogle-box" action="/packages/search/" method="get" role="search">
<label for="lib-index-search">Search by symbol name or type signature</label>
<div class="doc-hoogle-row">
<input id="lib-index-search" name="q" type="search" placeholder="e.g. (a -> b) -> List a -> List b, Result e a -> Option a, or +Data.Map" autocomplete="off" />
<button type="submit">Search API</button>
</div>
<div class="doc-hoogle-chips">
<a href="/packages/search/?q=%28a+-%3E+b%29+-%3E+List+a+-%3E+List+b">(a -&gt; b) -&gt; List a -&gt; List b</a>
<a href="/packages/search/?q=Result+e+a+-%3E+Option+a">Result e a -&gt; Option a</a>
<a href="/packages/search/?q=Ord+a+%3D%3E+List+a+-%3E+List+a">Ord a =&gt; List a -&gt; List a</a>
<a href="/packages/search/?q=Bytes+-%3E+Result">Bytes -&gt; Result</a>
<a href="/packages/search/?q=is%3Aclass">is:class</a>
</div>
</form>

# Using `cinch/stdlib`

- Every module in `cinch/stdlib` resolves directly through the toolchain package manifest (`import data/rational`, `import text/json`, `import crypto/aes`) and checks against its `.cpk` interface closure.
- The `prelude` facade is implicitly in scope unless a package sets `prelude = "none"` or names a custom prelude in `package.toml`. Compiler-installed special forms live in [compiler vocabulary](../reference/20-compiler-vocabulary.md).
- Inspect the resolved target surface with `cinch pkg info cinch/stdlib`, or link precompiled package objects via `cinch emit-object` and `--package-object` (see [packages, manifests, and the registry](../reference/29-package-management.md)).
- A page that a retired dotted name used to own still resolves: `/packages/stdlib/Data.List/` redirects to `/packages/stdlib/data/list/`, and so on for every module the rename moved.

# Module directory

## prelude

| Module | Exports | Purpose |
| --- | --- | --- |
| [prelude](prelude.md) | 1343 | The implicit, curated base surface available in every program. This facade re-exports selected defining modules; it is not the whole library. |

## algebra

| Module | Exports | Purpose |
| --- | --- | --- |
| [algebra/arithmetic](algebra/arithmetic.md) | 6 | Arithmetic operation signatures and their fixities, including NonZero divisors and InRange refinements. |
| [algebra/bits](algebra/bits.md) | 20 | Bit operations, shifts, and the corresponding operator/fixity vocabulary. |
| [algebra/semigroup](algebra/semigroup.md) | 4 | Associative combination vocabulary and its law. Reported finite checks are distinct from universal proofs. |
| [algebra/commutative](algebra/commutative.md) | 2 | Commutativity and idempotence law witnesses on semigroups. |
| [algebra/group](algebra/group.md) | 1 | Group-style inverse/subtraction vocabulary over admitted carrier instances. |
| [algebra/semiring](algebra/semiring.md) | 4 | Zero/one and additive/multiplicative structure, with its law vocabulary. |
| [algebra/monoid](algebra/monoid.md) | 10 | Identity plus combination vocabulary, default folding, and unit laws with explicit checking status. |

## category

| Module | Exports | Purpose |
| --- | --- | --- |
| [category/functor](category/functor.md) | 2 | Higher-kinded mapping vocabulary, distinct from the lexical do-sequencing provider mechanism. |
| [category/applicative](category/applicative.md) | 8 | Container application and value lifting for independent structure-preserving composition. |
| [category/monad](category/monad.md) | 4 | Container-dependent composition through the admitted higher-kinded class vocabulary. |
| [category/alternative](category/alternative.md) | 2 | Empty and choice operations for admitted higher-kinded containers. |
| [category/foldable](category/foldable.md) | 26 | Generic folds, conversion to lists, size/emptiness, and related operations over container instances. |
| [category/traversable](category/traversable.md) | 6 | Generic effect/container-aware traversal and sequencing while retaining the input shape. |

## relation

| Module | Exports | Purpose |
| --- | --- | --- |
| [relation/eq](relation/eq.md) | 2 | Equality/inequality class vocabulary. Instances live with their types. |
| [relation/ord](relation/ord.md) | 6 | Ordering vocabulary and comparison helpers. State all required dictionaries explicitly; superclass entailment is not implicit. |

## function

| Module | Exports | Purpose |
| --- | --- | --- |
| [function/combinators](function/combinators.md) | 15 | Small reusable function operations such as identity, composition, argument manipulation, and application. |

## crypto

| Module | Exports | Purpose |
| --- | --- | --- |
| [crypto/cipher](crypto/cipher.md) | 35 | CTR, OFB, CFB, CBC and GCM over any 128-bit block cipher, with constant-time or carry-less-instruction GHASH and constant-time tag checks. |
| [crypto/aes](crypto/aes.md) | 13 | AES-128/192/256 with AES-NI or ARMv8 instructions after detection and a constant-time, table-free SIMD fallback. |
| [crypto/constant-time](crypto/constant-time.md) | 15 | Branch-free scalar comparison and selection, full-input byte equality, conditional copying and in-place XOR with public bounds and atomic length errors. |
| [crypto/chacha20-poly1305](crypto/chacha20-poly1305.md) | 15 | ChaCha20 and XChaCha20 streams, Poly1305 and the ChaCha20-Poly1305 and XChaCha20-Poly1305 AEADs with vector row kernels. |
| [crypto/des](crypto/des.md) | 13 | DES and Triple DES block ciphers with ECB, CBC and CTR for legacy interoperation, from a generated straight-line round kernel. |
| [crypto/hmac](crypto/hmac.md) | 13 | Prepared HMAC-SHA-256/SHA-512 keys, persistent messages and full-tag verification. |
| [crypto/p256](crypto/p256.md) | 28 | Constant-time NIST P-256 keys, SEC 1 point encodings, ECDH and scalar/point arithmetic over generated Montgomery kernels. |
| [crypto/p384](crypto/p384.md) | 31 | Constant-time field, scalar and point arithmetic, keys and ECDH. |
| [crypto/ecdsa](crypto/ecdsa.md) | 16 | Deterministic (RFC 6979) and hedged P-256 ECDSA signatures in raw and DER form with strict verification. |
| [crypto/field25519](crypto/field25519.md) | 20 | Constant-time arithmetic modulo 2^255 - 19 with 128-bit column products, shared by X25519 and Ed25519. |
| [crypto/ed25519](crypto/ed25519.md) | 11 | Deterministic Ed25519 signatures with constant-time signing and strict verification. |
| [crypto/kdf](crypto/kdf.md) | 8 | HKDF and PBKDF2 key derivation with checked lengths, binary inputs and HMAC-SHA-256. |
| [crypto/x25519](crypto/x25519.md) | 10 | Constant-time X25519 Diffie-Hellman key agreement with low-order peer rejection. |
| [crypto/ml-kem](crypto/ml-kem.md) | 18 | ML-KEM-768 and ML-KEM-1024 key encapsulation (FIPS 203) with branch-free SIMD lane kernels. |
| [crypto/hpke](crypto/hpke.md) | 32 | Hybrid public key encryption (RFC 9180) over DHKEM X25519 and P-256, HKDF and AES-GCM or ChaCha20-Poly1305, in all four modes. |
| [crypto/rc4](crypto/rc4.md) | 5 | The RC4 stream cipher as a persistent keystream state, for legacy data only. |

## data

| Module | Exports | Purpose |
| --- | --- | --- |
| [data/core](data/core.md) | 3 | Shared declarations for List, Option, and Result. Their public homes add operations and instances; this module breaks declaration-order cycles. |
| [data/ordering](data/ordering.md) | 1 | The LT, EQ, and GT comparison result vocabulary and its instances. |
| [data/nat](data/nat.md) | 31 | Mathematical nonnegative integers, exact arithmetic, checked preconditions, and admitted machine conversions. |
| [data/int](data/int.md) | 28 | Mathematical signed integers, arithmetic, division/remainder, formatting support, and explicit conversions. |
| [data/option](data/option.md) | 16 | Optional values with None and Some, plus combinators for propagating or consuming absence. |
| [data/upgrade](data/upgrade.md) | 4 | Checked schema migrations between the state records of two code revisions, with the field mapping, rollback and activation strategy recorded as interface evidence. |
| [data/result](data/result.md) | 17 | Success and named failure values, error-aware transformations, partitioning, and sequencing instances. |
| [data/list](data/list.md) | 52 | Finite strict lists: construction, transformation, filtering, splitting, searching, folds, and collection instances. |
| [data/enum](data/enum.md) | 6 | Finite enumeration and the class behind inclusive range literals, including an explicit next element for a step. |
| [data/char](data/char.md) | 21 | Unicode scalar values and checked character/code conversions, with range information for safe use. |
| [data/bool](data/bool.md) | 30 | Boolean operations and their comparison instances. |
| [data/machine](data/machine.md) | 891 | Fixed-width and target-sized scalar operations. Names make checked, wrapping, or saturating overflow policy explicit. |
| [data/bytes](data/bytes.md) | 31 | Mutable byte buffers with length, construction, copy, and bounds/range-aware access operations. |
| [data/map](data/map.md) | 16 | Ordered maps with comparison constraints, lookup, insertion, removal, traversal, and collection-literal support. |
| [data/string](data/string.md) | 85 | Immutable UTF-8 text with bounded-stack construction and joining, scalar/span decoding, SIMD scalar counting, slicing and comparison. Byte conversions preserve immutability. |
| [data/json](data/json.md) | 1 | The JSON value representation shared by parsers, renderers, codecs, and structured observability. |
| [data/producer](data/producer.md) | 10 | Partial producer vocabulary, distinct from codata whose next observation is guaranteed productive. |
| [data/target](data/target.md) | 9 | Target/platform and worker vocabulary used by the compiler-supported runtime and target examples. |
| [data/path](data/path.md) | 11 | Platform path values and composition/conversion operations used by filesystem and process APIs. |
| [data/from-list](data/from-list.md) | 1 | The opt-in collection-literal vocabulary used to interpret [elements] at the expected container type. |
| [data/from-map](data/from-map.md) | 1 | The opt-in map-literal vocabulary used to interpret {key => value} at the expected container type. |
| [data/symbol](data/symbol.md) | 2 | Interned symbols: one word per name cell, identity equality, lexicographic spelling order, and String conversions. |
| [data/reflect](data/reflect.md) | 22 | Reflection handles for relational metaprogramming: module paths, source spans and the rule-site capability a `meta table` column or `meta fn` parameter names. |
| [data/identity](data/identity.md) | 8 | The identity container and its generic abstraction instances. |
| [data/const](data/const.md) | 3 | A constant container that retains its first parameter while ignoring the mapped value parameter. |
| [data/compose](data/compose.md) | 2 | Composition of higher-kinded containers with the admitted generic instances. |
| [data/non-empty](data/non-empty.md) | 1 | Lists refined by nonemptiness. The total constructor returns Option; transferred operations must preserve the predicate. |
| [data/sorted](data/sorted.md) | 2 | Lists refined by sortedness, with construction and combination that preserve ordering. |
| [data/non-zero](data/non-zero.md) | 4 | Total nonzero-number constructors. The NonZero type is also available through the arithmetic vocabulary for safe divisors. |
| [data/ascii](data/ascii.md) | 1 | ASCII-refined values and checked construction at text boundaries. |
| [data/set](data/set.md) | 16 | Ordered sets and their membership, combination, difference, and conversion operations. |
| [data/wide](data/wide.md) | 295 | Unboxed 128-bit integers with checked, wrapping and saturating arithmetic, bit operations, numeric conversions and explicit overflow policies. |
| [data/hash](data/hash.md) | 1 | Hashing vocabulary and admitted hash implementations for keys. |
| [data/hash-map](data/hash-map.md) | 22 | Hash maps with explicit key constraints, lookup/update, and map-style combination operations. |
| [data/bytes/word](data/bytes/word.md) | 6 | Bounds-proved unaligned little-endian machine-word reads and writes for SIMD and SWAR processing. |
| [data/bytes/build](data/bytes/build.md) | 4 | Fresh byte cloning, doubling repetition, concatenation and separator-aware joining. |
| [data/array](data/array.md) | 18 | Immutable contiguous arrays with optional failed reads, updates, slices, and ranges, plus list conversions. |
| [data/array/edit](data/array/edit.md) | 9 | Checked immutable array range edits, predicate deletion, adjacent compaction, reversal and concatenation. |
| [data/array/packed](data/array/packed.md) | 13 | Packed scalar constructors for Array. The element format travels with the buffer, so generic reads and updates keep it. |
| [data/compare](data/compare.md) | 10 | Explicit scalar comparison policies, NaN-aware floating orders, and first non-default selection. |
| [data/search](data/search.md) | 2 | Indexed binary search with monotone predicates, insertion positions and effectful three-way comparisons. |
| [data/array/search](data/array/search.md) | 22 | Immutable array comparison, indexed lookups, binary search and sortedness with explicit callback policies. |
| [data/big-decimal](data/big-decimal.md) | 19 | Decimal arithmetic with explicit precision/scale and rounding/error behaviour in the exported API. |
| [data/bytes/utf8](data/bytes/utf8.md) | 30 | Raw UTF-8 validation, forward and reverse decoding, scalar counting, fresh repair and atomic encoding. |
| [data/bytes/view](data/bytes/view.md) | 53 | Owner-retaining checked byte views, relative UTF-8 observations, stable compiled substring patterns and bounded search, cut and comparison operations. |
| [data/unicode/tables](data/unicode/tables.md) | 16 | Generated Unicode property, case and folding data with a pinned version and source provenance. |
| [data/unicode/kernel](data/unicode/kernel.md) | 74 | Unicode scalar and numeric classification, simple case mappings, fold cycles and checked locale overrides. |
| [data/bytes/fields](data/bytes/fields.md) | 21 | Nonempty raw-byte field views with Unicode whitespace, ordered scalar predicates, persistent producers and replayable effect-preserving iteration. |
| [data/columnar](data/columnar.md) | 8 | Columnar leaves over typed arrays, zipped into nested pairs that share their buffers. A length mismatch is None. |
| [data/mutable/var](data/mutable/var.md) | 6 | A single mutable cell, written in place; not synchronized (TVar is the shared cell). |
| [data/mutable/internal/vec](data/mutable/internal/vec.md) | 1 | Internal storage header shared between `data/mutable/vec` and `data/array-list`'s zero-copy scoped `with-mut`. |
| [data/bytes-builder](data/bytes-builder.md) | 61 | `%1`-linear growable two-ended byte buffer (`BytesBuilder`), streaming buffered sink (`BytesSink`), and composable linear-CPS builder (`BytesDoc`). |

## text

| Module | Exports | Purpose |
| --- | --- | --- |
| [text/show](text/show.md) | 7 | Rendering values as String. The concrete formatting helpers are re-exported by Prelude; import this module for Show itself. |
| [text/codec](text/codec.md) | 6 | Encoding/decoding signatures and codec helpers with explicit failure results. |
| [text/hex](text/hex.md) | 14 | SIMD hexadecimal text/byte codecs, prefix-preserving decoding, append and destination operations, and formatted byte dumps. |
| [text/digest](text/digest.md) | 8 | Digest and HMAC operations over bytes. Availability of a legacy digest is not a recommendation for a security protocol. |
| [text/binary](text/binary.md) | 15 | Little- and big-endian integer encoding, checked buffer access, and signed/unsigned varints. |
| [text/sha512](text/sha512.md) | 25 | Portable SHA-384, SHA-512, SHA-512/224 and SHA-512/256 with two-lane SIMD schedules, native rotates, persistent states and checked binary checkpoints. |
| [text/sha3](text/sha3.md) | 37 | SHA3-224/256/384/512, SHAKE128/256 and cSHAKE128/256 over a register-resident Keccak permutation, with persistent sponges, output readers and checkpoints. |
| [text/url/error](text/url/error.md) | 18 | Structured URL failures with original byte offsets, context, diagnostics and explicit causes. |

## effect

| Module | Exports | Purpose |
| --- | --- | --- |
| [effect/sequencing](effect/sequencing.md) | 6 | The direct, Result, and Option do providers. One lexical provider/container is selected per definition. |
| [effect/concurrent](effect/concurrent.md) | 6 | Shipped task/worker vocabulary supplementing the compiler-installed structured scope and join operations. |
| [effect/concurrent/mvar](effect/concurrent/mvar.md) | 15 | Native single-place shared variables with FIFO handoff, blocking take/put/read/swap, nonblocking operations, and cancellable waits through the task scheduler. |
| [effect/channel](effect/channel.md) | 69 | Typed bounded channels (`effect/channel`), atomic multi-channel `select`, and structured task `race` combinators. |
| [effect/clock](effect/clock.md) | 8 | Runtime monotonic and wall-clock readings under an I/O capability. Clocks are not ambient compile-time inputs. |
| [effect/fs](effect/fs.md) | 10 | Filesystem reads/writes, directory and metadata operations, with Path values and named Result errors. |
| [effect/process](effect/process.md) | 17 | One-shot and live subprocesses, command arguments/environment additions, pipes, exit codes, and this process's arguments. |
| [effect/io](effect/io.md) | 5 | A worked configuration-reading API over real filesystem bytes; parse-config treats a nonempty payload as configuration. |
| [effect/reader](effect/reader.md) | 12 | Zero-overhead lexical reader capabilities (Read and TaggedRead), with ask, asks, local, and type-changing with-reader scoping that preserve purity. |
| [effect/arena](effect/arena.md) | 5 | Region-delimited bump arenas with O(1) fast escape (with-arena, arena-abort) and typed byte-budget boundaries (with-arena-budget, BudgetError). |
| [effect/throw](effect/throw.md) | 4 | Typed short-circuiting algebraic error effect (Throw e) with cross-call cooperative bubbling, throw, catch, and try-throw. |
| [effect/stm](effect/stm.md) | 18 | Software transactional memory: TVar cells, composable STM transactions run by atomically, retry and or-else for blocking and choice, and the STM do provider. The transaction algorithm is Cinch source over inline target IR. |
| [effect/stm/tmvar](effect/stm/tmvar.md) | 13 | A transactional variable that is either empty or full: take waits while empty, put waits while full. The building block for handoff and mutual exclusion inside transactions. |
| [effect/stm/tqueue](effect/stm/tqueue.md) | 10 | An unbounded first-in first-out queue for transactions, as two lists so that writers and readers touch different variables. |
| [effect/stm/tbqueue](effect/stm/tbqueue.md) | 11 | A bounded first-in first-out queue for transactions: a write waits while the queue is at capacity, a read waits while it is empty. |
| [effect/stm/tsem](effect/stm/tsem.md) | 8 | A counting semaphore for transactions: wait takes a permit or retries, signal returns one. |

## meta

| Module | Exports | Purpose |
| --- | --- | --- |
| [meta/compiler](meta/compiler.md) | 9 | Row builders for the writable `compiler/*` sinks, so a rule writes `diag/warning` instead of spelling the eight columns of a diagnostic row. |

## prim

| Module | Exports | Purpose |
| --- | --- | --- |
| [prim/machine](prim/machine.md) | 356 | Leaf inline-LLVM scalar machine primitives (fixed-width wrapping/saturating/overflow/bitwise/shift/rotate/bitscan/comparison/conversion operations and word-size bridges), re-exported through Data.Machine and shared directly by Data.Char, Data.Bytes, and Data.String. |
| [prim/wide](prim/wide.md) | 81 | Leaf inline-LLVM 128-bit SIMD lane primitives and target-guarded hardware AES/CLMUL instructions (AES-NI, ARMv8 AES, PCLMULQDQ, PMULL) with portable fallbacks, re-exported through Data.Wide and shared directly by Data.String. |
| [prim/sys/darwin](prim/sys/darwin.md) | 19 | The Darwin half of the syscall layer: libSystem calls bound with foreign import ccall (open, read, write, close, lseek, fstat, mkdir, unlink, rename, fsync, getpid), with the -1 result mapped to a named error read from the thread error slot. |
| [prim/sys/linux](prim/sys/linux.md) | 18 | The Linux half of the syscall layer: prim bodies that issue syscall with the pinned number per architecture (x86_64 and aarch64), with the kernel negative result mapped to the same named errors as the Darwin module. |
| [prim/sys/portable](prim/sys/portable.md) | 10 | The floor under Prim.Sys: the same entry names and the same named errors as the real backends, with every entry point answering Err SysIoError. It is what a target with no backend yet gets, and it keeps the prelude surface from being empty there. |
| [prim/sys](prim/sys.md) | 19 | The syscall layer for the compile target under one name: conditional imports and re-exports select Prim.Sys.Darwin on a Darwin target, Prim.Sys.Linux on a Linux target, and the portable floor everywhere else, so a caller imports one module and never names an operating system. |
| [prim/sys/bsd](prim/sys/bsd.md) | 18 | Direct inline-assembly syscalls for FreeBSD, NetBSD, and DragonFlyBSD (`freebsd`, `netbsd`, `dragonfly`). |
| [prim/sys/posix](prim/sys/posix.md) | 19 | POSIX libc filesystem calls for BSDs, illumos, Solaris, and AIX. |
| [prim/sys/windows](prim/sys/windows.md) | 19 | Windows UCRT/MSVCRT filesystem calls, in Cinch. |

# Regeneration and verification

Every module page is generated from checked `.cinchif` interfaces and source comments, with clickable type links, cross-module instance indices, and line-numbered source views. Regenerate after changing `seed/prelude/` with `node website/scripts/generate-library-reference.mjs --compiler /path/to/cinch` and check for drift with `--check`.
