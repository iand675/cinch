# data/bytes

Mutable byte buffers with length, construction, copy, and bounds/range-aware access operations.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import data/bytes</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/data/bytes/source/">View source</a><a href="/packages/search/?q=%2Bdata/bytes">Search module</a><a href="/reference-sources/data/bytes.cinch" download="data/bytes.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [algebra/arithmetic](algebra/arithmetic.md), [data/hash](data/hash.md), [data/list](data/list.md), [data/nat](data/nat.md), [prim/machine](prim/machine.md), [prim/wide](prim/wide.md).

<details class="doc-notes"><summary>Module notes</summary>

Data.Bytes: boxed byte buffers.

`Bytes` is a core runtime type: indices and lengths are `Nat`, and a
byte is an `InRange 0 255 Nat`. Every operation is total by
construction (design/no-faults.md): a read or write takes evidence
that its index is below `bytes-len b`, a range copy evidence that both
ranges end inside their buffers, a read's result carries its range and
a write's value must prove it. A buffer's length is fixed when it is
made, so a fact over `bytes-len b` survives writes to `b`, and
`bytes-new n` gives `bytes-len out == n` to the name it is bound to.
A length no allocation can hold is the heap `Exhausted` exit.

Module scheme (design/base-library.md): the type's home carries its
instance family: `FromList` (`[1, 2, 3]` at `Bytes` fills a buffer)
over `U8` elements, so a literal's numerals are range-checked as
bytes at compile time, and the key pair `Eq`/`Hash` (a byte slice is
a plausible key: a compiler's names arrive as the lexer's bytes).

import prim/machine (u8-to-i64, u8-to-u64, u32-to-u64, wrapping-add-i64, wrapping-sub-i64, eq-i64, ne-i64, lt-i64, le-i64, wrapping-i64-to-u8, wrapping-i64-to-u64, wrapping-u64-to-i64, mask-i64, bit-xor-u64, bit-or-u64, wrapping-shl-u64, ge-i64, gt-i64, eq-u8, eq-u32, eq-u64, u32-to-i64, trailing-zeros-u32, bit-and-u32, wrapping-sub-u32)
import prim/wide (bit-and-u128, simd-u8x16-splat, simd-u8x16-cmpeq, simd-u8x16-movemask)
import algebra/arithmetic
import data/hash
import data/list
import data/nat

export bytes-new, bytes-len, bytes-len-i64, bytes-get, bytes-set, bytes-get-u8, bytes-set-u8, bytes-get-u8-at, bytes-set-u8-at
export bytes-load-le32, bytes-store-le32, bytes-load-le32-at, bytes-store-le32-at
export bytes-load-le64, bytes-store-le64, bytes-load-le64-at, bytes-store-le64-at
export bytes-load-u128, bytes-store-u128, bytes-load-u128-at, bytes-store-u128-at
export bytes-find-byte-from, bytes-find-substring-from, bytes-match-range
export bytes-data, bytes-copy-range, bytes-compare, bytes-from-list, bytes-from-u8s, sha256-bytes
export bytes-split-spans


`nat-cmp`/`int-cmp` return the raw -1/0/1 immediate at `I64`, so
equality is `eq-i64 (int-cmp a b) 0`.

`Bytes`: boxed byte buffers. `bytes-len` comes first: the other
signatures name it. A length is an `i64` in the runtime, so it is at
most `2^63 - 1` and every index below it converts to `I64`. The
index obligation is `nat-sub`'s shape: a loop's own guard (`if i <
bytes-len b`), a fresh buffer's length or an enclosing `using (i <=
bytes-len b)` supplies it. A string literal's read-only backing is
never one of these buffers: it lives inside a `String`, and every
conversion out of a `String` copies.
foreign import ccall "cinch.runtime.bytesLen" bytes-len: Bytes -> InRange 0 9223372036854775807 Nat
foreign import ccall "cinch.runtime.bytesLenI64" bytes-len-i64: (b: Bytes) -> { r: I64 | 0 <= r && r == bytes-len b }
foreign import ccall "cinch.runtime.bytesNew" bytes-new: (n: Nat) -> { out: Bytes | bytes-len out == n }
foreign import ccall "cinch.runtime.bytesGet" bytes-get: (i < bytes-len b) => (b: Bytes) -> (i: Nat) -> InRange 0 255 Nat
foreign import ccall "cinch.runtime.bytesSet" bytes-set: (i < bytes-len b) => (b: Bytes) -> (i: Nat) -> InRange 0 255 Nat -> Unit
foreign import ccall "cinch.runtime.bytesGetU8" bytes-get-u8: (i < bytes-len b) => (b: Bytes) -> (i: Nat) -> U8
foreign import ccall "cinch.runtime.bytesSetU8" bytes-set-u8: (i < bytes-len b) => (b: Bytes) -> (i: Nat) -> U8 -> Unit
foreign import ccall "cinch.runtime.bytesGetU8At" bytes-get-u8-at: (0 <= i, i < bytes-len-i64 b) => (b: Bytes) -> (i: I64) -> U8
foreign import ccall "cinch.runtime.bytesSetU8At" bytes-set-u8-at: (0 <= i, i < bytes-len-i64 b) => (b: Bytes) -> (i: I64) -> U8 -> Unit
foreign import ccall "cinch.runtime.bytesLoadLe32" bytes-load-le32: (i + 4 <= bytes-len b) => (b: Bytes) -> (i: Nat) -> U32
foreign import ccall "cinch.runtime.bytesStoreLe32" bytes-store-le32: (i + 4 <= bytes-len b) => (b: Bytes) -> (i: Nat) -> U32 -> Unit
foreign import ccall "cinch.runtime.bytesLoadLe32At" bytes-load-le32-at: (0 <= i, i + 4 <= bytes-len-i64 b) => (b: Bytes) -> (i: I64) -> U32
foreign import ccall "cinch.runtime.bytesStoreLe32At" bytes-store-le32-at: (0 <= i, i + 4 <= bytes-len-i64 b) => (b: Bytes) -> (i: I64) -> U32 -> Unit
foreign import ccall "cinch.runtime.bytesLoadLe64" bytes-load-le64: (i + 8 <= bytes-len b) => (b: Bytes) -> (i: Nat) -> U64
foreign import ccall "cinch.runtime.bytesStoreLe64" bytes-store-le64: (i + 8 <= bytes-len b) => (b: Bytes) -> (i: Nat) -> U64 -> Unit
foreign import ccall "cinch.runtime.bytesLoadLe64At" bytes-load-le64-at: (0 <= i, i + 8 <= bytes-len-i64 b) => (b: Bytes) -> (i: I64) -> U64
foreign import ccall "cinch.runtime.bytesStoreLe64At" bytes-store-le64-at: (0 <= i, i + 8 <= bytes-len-i64 b) => (b: Bytes) -> (i: I64) -> U64 -> Unit
foreign import ccall "cinch.runtime.bytesLoadU128" bytes-load-u128: (i + 16 <= bytes-len b) => (b: Bytes) -> (i: Nat) -> U128
foreign import ccall "cinch.runtime.bytesStoreU128" bytes-store-u128: (i + 16 <= bytes-len b) => (b: Bytes) -> (i: Nat) -> U128 -> Unit
foreign import ccall "cinch.runtime.bytesLoadU128At" bytes-load-u128-at: (0 <= i, i + 16 <= bytes-len-i64 b) => (b: Bytes) -> (i: I64) -> U128
foreign import ccall "cinch.runtime.bytesStoreU128At" bytes-store-u128-at: (0 <= i, i + 16 <= bytes-len-i64 b) => (b: Bytes) -> (i: I64) -> U128 -> Unit

`bytes-data b`: the address of the buffer's payload as a machine
word. This is how a buffer reaches the operating system: a `prim`
body or a `foreign import ccall` takes the address and the length
separately, exactly as the C interface does. The buffer never moves
and the address is valid while the handle is live, so a caller that
wants a C string NUL-terminates it itself (a fresh buffer one byte
longer, the bytes copied in, the last byte zeroed).
foreign import ccall "cinch.runtime.bytesData" bytes-data: Bytes -> I64

`bytes-copy-range dst src di si n`: the `n` bytes of `src` from `si`
into `dst` at `di`, as one runtime `memmove` (the two may be the
same buffer and overlap). A copy loop written here would box a `Nat`
for every index step, so every bulk copy goes through this.
foreign import ccall "cinch.runtime.bytesCopy" bytes-copy-range: (di + n <= bytes-len dst, si + n <= bytes-len src) => (dst: Bytes) -> (src: Bytes) -> (di: Nat) -> (si: Nat) -> (n: Nat) -> Unit

Every runtime buffer, of any length, admits these complementary copy
spans at a checked cut. This certifies range arithmetic, not equality
of copied byte contents or injectivity of an encoded message.
proof bytes-split-spans: (input: Bytes) -> (cut: Nat) ->
  (inside: cut <= bytes-len input) ->
  Eq (cut + (bytes-len input - cut)) (bytes-len input) &&
  (bytes-len input - cut <= bytes-len input)
bytes-split-spans input cut inside = by omega

The lexicographic order of two buffers' contents as the raw -1/0/1
immediate (the `nat-cmp` convention), read in place: no copy and
no allocation.
foreign import ccall "cinch.runtime.bytesCompare" bytes-compare: Bytes -> Bytes -> I64

SHA-256 (FIPS 180-4) at content-addressing strength over a
buffer (the P31 content identity; `seed/runtime/src/text.rs`,
the `cinch.runtime.textSha256` intrinsic, nm-verified there): the
digest as a fresh 32-byte buffer.
foreign import ccall "cinch.runtime.textSha256" sha256-bytes: Bytes -> Bytes

-----------------------------------------------------------------
Private safe machine primitives for zero-allocation indexing & wyhash.
-----------------------------------------------------------------

| 64x64->128-bit widening multiply-XOR mix (wyhash / rapidhash core).
prim wymix-u64: U64 -> U64 -> U64
  llvm {
    %a = zext i64 %0 to i128
    %b = zext i64 %1 to i128
    %p = mul i128 %a, %b
    %lo = trunc i128 %p to i64
    %hi128 = lshr i128 %p, 64
    %hi = trunc i128 %hi128 to i64
    %r = xor i64 %lo, %hi
    ret i64 %r
  } justify verify

| Extract the low 64-bit little-endian lane of a U128 word.
prim u128-lo-u64: U128 -> U64
  llvm {
    %r = trunc i128 %0 to i64
    ret i64 %r
  } justify verify

| Extract the high 64-bit little-endian lane of a U128 word.
prim u128-hi-u64: U128 -> U64
  llvm {
    %s = lshr i128 %0, 64
    %r = trunc i128 %s to i64
    ret i64 %r
  } justify verify

-----------------------------------------------------------------
Private `%1`-linear buffer write boundary for list constructors.
-----------------------------------------------------------------

| Private raw single-byte store returning its uniquely owned buffer.
put-u8-raw: Bytes -> I64 -> U8 -> Bytes
put-u8-raw b pos v =
  if 0 <= pos && pos < bytes-len-i64 b then
    let w = bytes-set-u8-at b pos v in b
  else b

| Linearly store one U8 byte at an unboxed I64 offset.
put-u8-lin: Bytes %1 -> I64 -> U8 -> Bytes
put-u8-lin b pos v = put-u8-raw b pos v

| Private raw range-checked Nat byte store returning its buffer.
put-nat-byte-raw: Bytes -> I64 -> InRange 0 255 Nat -> Bytes
put-nat-byte-raw b pos v =
  if 0 <= pos && pos < bytes-len-i64 b then
    let w = bytes-set-u8-at b pos (wrapping-i64-to-u8 (nat-to-i64 v)) in b
  else b

| Linearly store one range-checked Nat byte at an unboxed I64 offset.
put-nat-byte-lin: Bytes %1 -> I64 -> InRange 0 255 Nat -> Bytes
put-nat-byte-lin b pos v = put-nat-byte-raw b pos v

| Count any typed element list using an unboxed I64 accumulator.
byte-list-size-i64: forall a. List a -> I64 -> I64
byte-list-size-i64 xs total = case xs of
  Nil -> total
  Cons _ rest -> byte-list-size-i64 rest (wrapping-add-i64 total 1)

| Copy typed byte values in list order into one fresh `%1`-linear buffer.
A tail unboxed count pass and `%1`-linear tail stores keep stack O(1).
bytes-from-list: List (InRange 0 255 Nat) -> Bytes
bytes-from-list xs =
  let n = byte-list-size-i64 xs 0 in
  if 0 <= n then bytes-fill-lin (bytes-new (nat-from-i64 n)) 0 xs
  else bytes-new 0

| Linearly store range-checked Nat bytes into a uniquely owned buffer.
bytes-fill-lin: Bytes %1 -> I64 -> List (InRange 0 255 Nat) -> Bytes
bytes-fill-lin out i xs = case xs of
  Nil -> out
  Cons value rest ->
    let out1 = put-nat-byte-lin out i value in
    bytes-fill-lin out1 (wrapping-add-i64 i 1) rest

| Copy machine byte values into one fresh `%1`-linear buffer without boxing.
bytes-from-u8s: List U8 -> Bytes
bytes-from-u8s xs =
  let n = byte-list-size-i64 xs 0 in
  if 0 <= n then u8s-fill-lin (bytes-new (nat-from-i64 n)) 0 xs
  else bytes-new 0

| Linearly store machine U8 bytes directly into a uniquely owned buffer.
u8s-fill-lin: Bytes %1 -> I64 -> List U8 -> Bytes
u8s-fill-lin out i xs = case xs of
  Nil -> out
  Cons value rest ->
    let out1 = put-u8-lin out i value in
    u8s-fill-lin out1 (wrapping-add-i64 i 1) rest

instance FromList_Bytes: FromList Bytes U8
  from-list xs = bytes-from-u8s xs

Byte-for-byte equality over the backing: the in-place compare answers
equal when the lengths agree and every byte agrees, reading the common
prefix a word at a time. The keyed structures need `Eq` beside `Hash`
(Data.HashMap's header): hashing alone cannot decide a digest
collision, so an instance that hashes without comparing is not a
key.
instance Eq_Bytes: Eq Bytes
  (==) x y = eq-i64 (bytes-compare x y) 0
  (/=) x y = ne-i64 (bytes-compare x y) 0

-----------------------------------------------------------------
Word-at-a-time wyhash / rapidhash-style hashing (Wang Yi / De Carli).

Fast paths for lengths 0, 1..3, 4..7 (two overlapping LE32 loads),
8..16 (two overlapping LE64 loads — zero loop for compiler identifiers),
and a 3-lane 48-byte unrolled loop + 16-byte loop + overlapping 16-byte
tail for longer buffers. All intermediate arithmetic is unboxed
I64/U64/U128; the only boxed Nat allocated is the final bucket digest.

The digest is a bucket key, so the class law is the only obligation
(Data.Hash): equal slices hash alike because the fold reads content
only, the result is a pure function of the bytes (no address, no time,
so it is reproducible across runs), and distinct slices may still
share a digest (the bucket scan's job).
-----------------------------------------------------------------

wy-p0: U64
wy-p0 = 11562461410679940143

wy-p1: U64
wy-p1 = 16646288086500911323

wy-p2: U64
wy-p2 = 10285213230658275043

wy-p3: U64
wy-p3 = 6384245875588680899

wy-seed0: U64
wy-seed0 = 14953955755779583847

A 64-bit word as the `Nat` of the same value with its top bit
cleared. INVARIANT: the result is in `0 .. 2^63 - 1`, which is what
`nat-from-i64` requires; `mask-i64` carries that refinement, and the
mask is a constant, so the cost is the single boxed `Nat` every
digest returns. Clearing one bit of a 64-bit digest changes nothing
about the law.
u64-to-nat: U64 -> Nat
u64-to-nat w = nat-from-i64 (mask-i64 (wrapping-u64-to-i64 w) 9223372036854775807)

wy-finalize: U64 -> U64 -> U64 -> U64 -> Nat
wy-finalize a b-hi seed ulen =
  let m1 = wymix-u64 (bit-xor-u64 a wy-p1) (bit-xor-u64 b-hi seed) in
  let h = wymix-u64 (bit-xor-u64 wy-p1 ulen) m1 in
  u64-to-nat h

| 3-lane 48-byte unrolled loop for buffers > 48 bytes; hands off directly
to the 16-byte loop and final overlapping 16-byte tail without allocating.
#[diverges]
wy-loop48: (lim16-n + 16 <= bytes-len b) => (b: Bytes) -> (i: I64) -> (lim16-n: Nat) -> (lim16: I64) -> U64 -> U64 -> U64 -> U64 -> Nat
wy-loop48 b i lim16-n lim16 ulen s0 s1 s2 =
  let i16 = wrapping-add-i64 i 16 in
  let i32 = wrapping-add-i64 i 32 in
  if 0 <= i && 0 <= i16 && 0 <= i32 && nat-from-i64 i <= lim16-n && nat-from-i64 i16 <= lim16-n && nat-from-i64 i32 <= lim16-n then
    let v0 = bytes-load-u128-at b i in
    let v1 = bytes-load-u128-at b i16 in
    let v2 = bytes-load-u128-at b i32 in
    let ns0 = wymix-u64 (bit-xor-u64 (u128-lo-u64 v0) wy-p1) (bit-xor-u64 (u128-hi-u64 v0) s0) in
    let ns1 = wymix-u64 (bit-xor-u64 (u128-lo-u64 v1) wy-p2) (bit-xor-u64 (u128-hi-u64 v1) s1) in
    let ns2 = wymix-u64 (bit-xor-u64 (u128-lo-u64 v2) wy-p3) (bit-xor-u64 (u128-hi-u64 v2) s2) in
    wy-loop48 b (wrapping-add-i64 i 48) lim16-n lim16 ulen ns0 ns1 ns2
  else
    let seed = bit-xor-u64 s0 (bit-xor-u64 s1 s2) in
    wy-loop16 b i lim16-n lim16 ulen seed

| 16-byte stride loop finishing with one overlapping 16-byte tail read.
#[diverges]
wy-loop16: (lim16-n + 16 <= bytes-len b) => (b: Bytes) -> (i: I64) -> (lim16-n: Nat) -> (lim16: I64) -> U64 -> U64 -> Nat
wy-loop16 b i lim16-n lim16 ulen seed =
  if 0 <= i && nat-from-i64 i < lim16-n then
    let v = bytes-load-u128-at b i in
    let nseed = wymix-u64 (bit-xor-u64 (u128-lo-u64 v) wy-p1) (bit-xor-u64 (u128-hi-u64 v) seed) in
    wy-loop16 b (wrapping-add-i64 i 16) lim16-n lim16 ulen nseed
  else if 0 <= lim16 && nat-from-i64 lim16 <= lim16-n then
    let vlast = bytes-load-u128-at b lim16 in
    wy-finalize (u128-lo-u64 vlast) (u128-hi-u64 vlast) seed ulen
  else 0

hash-bytes: Bytes -> Nat
hash-bytes b =
  let len = bytes-len-i64 b in
  let n = bytes-len b in
  let ulen = wrapping-i64-to-u64 len in
  if len <= 16 then
    if 8 <= len && 8 <= n then
      let off8 = wrapping-sub-i64 len 8 in
      let a = bytes-load-le64-at b 0 in
      let b-hi = if 0 <= off8 && nat-from-i64 off8 <= n - 8 then bytes-load-le64-at b off8 else 0 in
      wy-finalize a b-hi wy-seed0 ulen
    else if 4 <= len && 4 <= n then
      let off4 = wrapping-sub-i64 len 4 in
      let a = u32-to-u64 (bytes-load-le32-at b 0) in
      let b-hi = if 0 <= off4 && nat-from-i64 off4 <= n - 4 then u32-to-u64 (bytes-load-le32-at b off4) else 0 in
      wy-finalize a b-hi wy-seed0 ulen
    else if 1 <= len && 1 <= n then
      let off1 = wrapping-sub-i64 len 1 in
      let b0 = u8-to-u64 (bytes-get-u8-at b 0) in
      let b1 = if 2 <= len then u8-to-u64 (bytes-get-u8-at b 1) else b0 in
      let b2 = if 0 <= off1 && nat-from-i64 off1 < n then u8-to-u64 (bytes-get-u8-at b off1) else b0 in
      let a = bit-or-u64 (wrapping-shl-u64 b0 16) (bit-or-u64 (wrapping-shl-u64 b1 8) b2) in
      wy-finalize a 0 wy-seed0 ulen
    else
      wy-finalize 0 0 wy-seed0 0
  else if 16 <= n then
    let lim16 = wrapping-sub-i64 len 16 in
    let lim16-n = n - 16 in
    if 48 < len then
      wy-loop48 b 0 lim16-n lim16 ulen wy-seed0 wy-seed0 wy-seed0
    else
      wy-loop16 b 0 lim16-n lim16 ulen wy-seed0
  else wy-finalize 0 0 wy-seed0 0

The buffer's digest (instances live with their type). `Data.String`
hashes its UTF-8 backing through THIS instance, so a string and the
bytes it converts to agree by construction rather than by two
copies of one algorithm.
instance Hash_Bytes: Hash Bytes
  hash b = hash-bytes b

prim equal-block: U128 -> U128 -> Bool
  llvm {
    %match = icmp eq i128 %0, %1
    %result = zext i1 %match to i8
    ret i8 %result
  } justify verify

prim no-block-matches: U128 -> U128 -> U128 -> U128 -> Bool
  llvm {
    %first = or i128 %0, %1
    %last = or i128 %2, %3
    %any = or i128 %first, %last
    %empty = icmp eq i128 %any, 0
    %result = zext i1 %empty to i8
    ret i8 %result
  } justify verify

| Compare equal-length byte ranges, returning False for an invalid range.
bytes-match-range: Bytes -> I64 -> Bytes -> I64 -> I64 -> Bool
bytes-match-range a oa b ob len =
  0 <= oa && oa <= bytes-len-i64 a && 0 <= ob && ob <= bytes-len-i64 b
  && 0 <= len && le-i64 len (wrapping-sub-i64 (bytes-len-i64 a) oa)
  && le-i64 len (wrapping-sub-i64 (bytes-len-i64 b) ob)
  && bytes-eq-at a oa b ob len

| Compare `len` bytes at `a[oa..]` and `b[ob..]` using 16-byte U128 + 8-byte LE64 + tail.
bytes-eq-at: Bytes -> I64 -> Bytes -> I64 -> I64 -> Bool
bytes-eq-at a oa b ob len =
  let na = bytes-len a in
  let nb = bytes-len b in
  if ge-i64 len 16 && 16 <= na && 16 <= nb then
    let lima-n = na - 16 in
    let limb-n = nb - 16 in
    bytes-eq-loop16 a lima-n (nat-to-i64 lima-n) b limb-n (nat-to-i64 limb-n) oa ob len
  else if 8 <= na && 8 <= nb then
    let lima-n = na - 8 in
    let limb-n = nb - 8 in
    bytes-eq-loop8 a lima-n (nat-to-i64 lima-n) b limb-n (nat-to-i64 limb-n) oa ob len
  else bytes-eq-tail a oa b ob len

#[diverges]
bytes-eq-loop16: (lima-n + 16 <= bytes-len a, limb-n + 16 <= bytes-len b) => (a: Bytes) -> (lima-n: Nat) -> (lima: { r: I64 | r == lima-n }) -> (b: Bytes) -> (limb-n: Nat) -> (limb: { r: I64 | r == limb-n }) -> I64 -> I64 -> I64 -> Bool
bytes-eq-loop16 a lima-n lima b limb-n limb oa ob rem =
  if ge-i64 rem 16 && 0 <= oa && oa <= lima && 0 <= ob && ob <= limb then
    if equal-block (bytes-load-u128-at a oa) (bytes-load-u128-at b ob) then
      bytes-eq-loop16 a lima-n lima b limb-n limb (wrapping-add-i64 oa 16) (wrapping-add-i64 ob 16) (wrapping-sub-i64 rem 16)
    else False
  else bytes-eq-tail a oa b ob rem

#[diverges]
bytes-eq-loop8: (lima-n + 8 <= bytes-len a, limb-n + 8 <= bytes-len b) => (a: Bytes) -> (lima-n: Nat) -> (lima: { r: I64 | r == lima-n }) -> (b: Bytes) -> (limb-n: Nat) -> (limb: { r: I64 | r == limb-n }) -> I64 -> I64 -> I64 -> Bool
bytes-eq-loop8 a lima-n lima b limb-n limb oa ob rem =
  if ge-i64 rem 8 && 0 <= oa && oa <= lima && 0 <= ob && ob <= limb then
    if eq-u64 (bytes-load-le64-at a oa) (bytes-load-le64-at b ob) then
      bytes-eq-loop8 a lima-n lima b limb-n limb (wrapping-add-i64 oa 8) (wrapping-add-i64 ob 8) (wrapping-sub-i64 rem 8)
    else False
  else bytes-eq-tail a oa b ob rem

#[inline(never)]
#[diverges]
bytes-eq-tail: Bytes -> I64 -> Bytes -> I64 -> I64 -> Bool
bytes-eq-tail a oa b ob rem =
  if le-i64 rem 0 then True
  else if 0 <= oa && oa < bytes-len-i64 a && 0 <= ob && ob < bytes-len-i64 b then
    if eq-u8 (bytes-get-u8-at a oa) (bytes-get-u8-at b ob) then
      bytes-eq-tail a (wrapping-add-i64 oa 1) b (wrapping-add-i64 ob 1) (wrapping-sub-i64 rem 1)
    else False
  else False

| SIMD 64-byte + 16-byte single-byte scan over `buf[start..end)`; returns byte offset or `-1`.
bytes-find-byte-from: Bytes -> I64 -> I64 -> U8 -> I64
bytes-find-byte-from buf start end needle =
  let n = bytes-len-i64 buf in
  let hi = if lt-i64 end n then end else n in
  if le-i64 hi start || lt-i64 start 0 then -1
  else if 16 <= hi then
    let hi-n = nat-from-i64 hi in
    if 16 <= hi-n && hi-n <= bytes-len buf then
      let lim16-n = hi-n - 16 in
      let lim16 = nat-to-i64 lim16-n in
      find-byte-loop64 buf lim16-n lim16 start hi needle
    else find-byte-tail buf start hi needle
  else find-byte-tail buf start hi needle

#[diverges]
find-byte-loop64: (lim16-n + 16 <= bytes-len buf) => (buf: Bytes) -> (lim16-n: Nat) -> (lim16: { r: I64 | r == lim16-n }) -> I64 -> I64 -> U8 -> I64
find-byte-loop64 buf lim16-n lim16 i end needle =
  let i1 = wrapping-add-i64 i 16 in
  let i2 = wrapping-add-i64 i 32 in
  let i3 = wrapping-add-i64 i 48 in
  if 0 <= i && i <= lim16 && 0 <= i1 && i1 <= lim16 && 0 <= i2 && i2 <= lim16 && 0 <= i3 && i3 <= lim16 then
    let nv = simd-u8x16-splat needle in
    let m0 = simd-u8x16-cmpeq (bytes-load-u128-at buf i) nv in
    let m1 = simd-u8x16-cmpeq (bytes-load-u128-at buf i1) nv in
    let m2 = simd-u8x16-cmpeq (bytes-load-u128-at buf i2) nv in
    let m3 = simd-u8x16-cmpeq (bytes-load-u128-at buf i3) nv in
    if no-block-matches m0 m1 m2 m3 then
      find-byte-loop64 buf lim16-n lim16 (wrapping-add-i64 i 64) end needle
    else
      find-byte-loop16 buf lim16-n lim16 i end needle
  else find-byte-loop16 buf lim16-n lim16 i end needle

#[inline(never)]
find-byte-hit: I64 -> U128 -> I64
find-byte-hit i eq =
  let mask = simd-u8x16-movemask eq in
  wrapping-add-i64 i (u32-to-i64 (trailing-zeros-u32 mask))

#[diverges]
find-byte-loop16: (lim16-n + 16 <= bytes-len buf) => (buf: Bytes) -> (lim16-n: Nat) -> (lim16: { r: I64 | r == lim16-n }) -> I64 -> I64 -> U8 -> I64
find-byte-loop16 buf lim16-n lim16 i end needle =
  if 0 <= i && i <= lim16 then
    let chunk = bytes-load-u128-at buf i in
    let eq = simd-u8x16-cmpeq chunk (simd-u8x16-splat needle) in
    if equal-block eq 0 then
      find-byte-loop16 buf lim16-n lim16 (wrapping-add-i64 i 16) end needle
    else find-byte-hit i eq
  else find-byte-tail buf i end needle

#[inline(never)]
#[diverges]
find-byte-tail: Bytes -> I64 -> I64 -> U8 -> I64
find-byte-tail buf i end needle =
  if 0 <= i && i < bytes-len-i64 buf && lt-i64 i end then
    if eq-u8 (bytes-get-u8-at buf i) needle then i
    else find-byte-tail buf (wrapping-add-i64 i 1) end needle
  else -1

| Muła's SIMD first+last byte filter over the candidate positions.
https://0x80.pl/articles/simd-strfind.html#algorithm-1-generic-simd
Returns the first matching byte offset, or `-1` if absent.
bytes-find-substring-from: Bytes -> I64 -> Bytes -> I64
bytes-find-substring-from hay start needle =
  let hlen = bytes-len-i64 hay in
  let nlen = bytes-len-i64 needle in
  if lt-i64 start 0 || gt-i64 start hlen then -1
  else if eq-i64 nlen 0 then start
  else if eq-i64 nlen 1 && 0 < bytes-len-i64 needle then
    bytes-find-byte-from hay start hlen (bytes-get-u8-at needle 0)
  else if 2 <= bytes-len-i64 needle && le-i64 nlen (wrapping-sub-i64 hlen start) then
    let last-off = wrapping-sub-i64 nlen 1 in
    let mid-len = wrapping-sub-i64 nlen 2 in
    if 0 <= last-off && last-off < bytes-len-i64 needle then
      let first = bytes-get-u8-at needle 0 in
      let last = bytes-get-u8-at needle last-off in
      let max-pos = wrapping-sub-i64 hlen nlen in
      let simd-end = wrapping-sub-i64 max-pos 15 in
      if le-i64 start simd-end && 16 <= bytes-len hay then
        let lim16-n = bytes-len hay - 16 in
        mula-loop16 hay lim16-n (nat-to-i64 lim16-n) start simd-end max-pos needle last-off mid-len first last
      else
        mula-tail hay start max-pos needle last-off mid-len first last
    else -1
  else -1

#[diverges]
mula-loop16: (lim16-n + 16 <= bytes-len hay) => (hay: Bytes) -> (lim16-n: Nat) -> (lim16: { r: I64 | r == lim16-n }) -> I64 -> I64 -> I64 -> Bytes -> I64 -> I64 -> U8 -> U8 -> I64
mula-loop16 hay lim16-n lim16 i simd-end max-pos needle last-off mid-len first last =
  let j = wrapping-add-i64 i last-off in
  if 0 <= i && i <= simd-end && i <= lim16 && 0 <= j && j <= lim16 then
    let c0 = bytes-load-u128-at hay i in
    let c1 = bytes-load-u128-at hay j in
    let eq = bit-and-u128 (simd-u8x16-cmpeq c0 (simd-u8x16-splat first)) (simd-u8x16-cmpeq c1 (simd-u8x16-splat last)) in
    if equal-block eq 0 then
      mula-loop16 hay lim16-n lim16 (wrapping-add-i64 i 16) simd-end max-pos needle last-off mid-len first last
    else
      mula-verify-hit hay lim16-n lim16 i simd-end max-pos needle last-off mid-len first last eq
  else mula-tail hay i max-pos needle last-off mid-len first last

#[inline(never)]
mula-verify-hit: (lim16-n + 16 <= bytes-len hay) => (hay: Bytes) -> (lim16-n: Nat) -> (lim16: { r: I64 | r == lim16-n }) -> I64 -> I64 -> I64 -> Bytes -> I64 -> I64 -> U8 -> U8 -> U128 -> I64
mula-verify-hit hay lim16-n lim16 i simd-end max-pos needle last-off mid-len first last eq =
  let mask = simd-u8x16-movemask eq in
  let hit = mula-check-mask hay i mask needle mid-len in
  if ge-i64 hit 0 then hit
  else mula-loop16 hay lim16-n lim16 (wrapping-add-i64 i 16) simd-end max-pos needle last-off mid-len first last

#[diverges]
mula-check-mask: Bytes -> I64 -> U32 -> Bytes -> I64 -> I64
mula-check-mask hay base mask needle mid-len =
  if eq-u32 mask 0 then -1
  else
    let bit = u32-to-i64 (trailing-zeros-u32 mask) in
    let cand = wrapping-add-i64 base bit in
    if eq-i64 mid-len 0 || bytes-eq-at hay (wrapping-add-i64 cand 1) needle 1 mid-len then cand
    else
      let next-mask = bit-and-u32 mask (wrapping-sub-u32 mask 1) in
      mula-check-mask hay base next-mask needle mid-len

#[inline(never)]
#[diverges]
mula-tail: Bytes -> I64 -> I64 -> Bytes -> I64 -> I64 -> U8 -> U8 -> I64
mula-tail hay i max-pos needle last-off mid-len first last =
  if le-i64 i max-pos && 0 <= i && i < bytes-len-i64 hay then
    let j = wrapping-add-i64 i last-off in
    if 0 <= j && j < bytes-len-i64 hay then
      if eq-u8 (bytes-get-u8-at hay i) first && eq-u8 (bytes-get-u8-at hay j) last then
        if eq-i64 mid-len 0 || bytes-eq-at hay (wrapping-add-i64 i 1) needle 1 mid-len then i
        else mula-tail hay (wrapping-add-i64 i 1) max-pos needle last-off mid-len first last
      else mula-tail hay (wrapping-add-i64 i 1) max-pos needle last-off mid-len first last
    else -1
  else -1

</details>

<details class="doc-synopsis"><summary>Synopsis (31 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#v-bytes-compare">bytes-compare</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-compare</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code></li><li><a class="syn-name" href="#v-bytes-copy-range">bytes-copy-range</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-copy-range</strong> :: ((arg2 + arg4) &lt;= (data/bytes.bytes-len arg0), (arg3 + arg4) &lt;= (data/bytes.bytes-len arg1)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg2: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; ((arg3: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; ((arg4: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))))</code></li><li><a class="syn-name" href="#v-bytes-data">bytes-data</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-data</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code></li><li><a class="syn-name" href="#v-bytes-find-byte-from">bytes-find-byte-from</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-find-byte-from</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code></li><li><a class="syn-name" href="#v-bytes-find-substring-from">bytes-find-substring-from</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-find-substring-from</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code></li><li><a class="syn-name" href="#v-bytes-from-list">bytes-from-list</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-from-list</strong> :: (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> ({ r: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> | (0 &lt;= r &amp;&amp; r &lt;= 255) }) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)</code></li><li><a class="syn-name" href="#v-bytes-from-u8s">bytes-from-u8s</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-from-u8s</strong> :: ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a>) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)</code></li><li><a class="syn-name" href="#v-bytes-get">bytes-get</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-get</strong> :: (arg1 &lt; (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; { r: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> | (0 &lt;= r &amp;&amp; r &lt;= 255) }))</code></li><li><a class="syn-name" href="#v-bytes-get-u8">bytes-get-u8</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-get-u8</strong> :: (arg1 &lt; (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a>))</code></li><li><a class="syn-name" href="#v-bytes-get-u8-at">bytes-get-u8-at</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-get-u8-at</strong> :: (0 &lt;= arg1, arg1 &lt; (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a>))</code></li><li><a class="syn-name" href="#v-bytes-len">bytes-len</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-len</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> { r: Nat | (0 &lt;= r &amp;&amp; r &lt;= 9223372036854775807) }</code></li><li><a class="syn-name" href="#v-bytes-len-i64">bytes-len-i64</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-len-i64</strong> :: <span class="tok-variable">b</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> { cinch-result: I64 | (0 &lt;= cinch-result &amp;&amp; cinch-result == (b.bytesLen b)) }</code></li><li><a class="syn-name" href="#v-bytes-load-le32">bytes-load-le32</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-load-le32</strong> :: ((arg1 + 4) &lt;= (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a>))</code></li><li><a class="syn-name" href="#v-bytes-load-le32-at">bytes-load-le32-at</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-load-le32-at</strong> :: (0 &lt;= arg1, (arg1 + 4) &lt;= (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a>))</code></li><li><a class="syn-name" href="#v-bytes-load-le64">bytes-load-le64</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-load-le64</strong> :: ((arg1 + 8) &lt;= (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>))</code></li><li><a class="syn-name" href="#v-bytes-load-le64-at">bytes-load-le64-at</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-load-le64-at</strong> :: (0 &lt;= arg1, (arg1 + 8) &lt;= (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>))</code></li><li><a class="syn-name" href="#v-bytes-load-u128">bytes-load-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-load-u128</strong> :: ((arg1 + 16) &lt;= (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>))</code></li><li><a class="syn-name" href="#v-bytes-load-u128-at">bytes-load-u128-at</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-load-u128-at</strong> :: (0 &lt;= arg1, (arg1 + 16) &lt;= (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>))</code></li><li><a class="syn-name" href="#v-bytes-match-range">bytes-match-range</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-match-range</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-bytes-new">bytes-new</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-new</strong> :: <span class="tok-variable">n</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> { cinch-result: Bytes | (b.bytesLen cinch-result) == n }</code></li><li><a class="syn-name" href="#v-bytes-set">bytes-set</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-set</strong> :: (arg1 &lt; (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; ((arg2: { r: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> | (0 &lt;= r &amp;&amp; r &lt;= 255) }) -&gt; <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code></li><li><a class="syn-name" href="#v-bytes-set-u8">bytes-set-u8</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-set-u8</strong> :: (arg1 &lt; (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; ((arg2: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a>) -&gt; <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code></li><li><a class="syn-name" href="#v-bytes-set-u8-at">bytes-set-u8-at</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-set-u8-at</strong> :: (0 &lt;= arg1, arg1 &lt; (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>) -&gt; ((arg2: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a>) -&gt; <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code></li><li><a class="syn-name" href="#v-bytes-split-spans">bytes-split-spans</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-split-spans</strong> :: ((input: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((cut: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; ((inside: cut &lt;= (b.bytesLen input)) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> (cut + ((b.bytesLen input) - cut)) (b.bytesLen input) &amp;&amp; ((b.bytesLen input) - cut) &lt;= (b.bytesLen input)))))</code></li><li><a class="syn-name" href="#v-bytes-store-le32">bytes-store-le32</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-store-le32</strong> :: ((arg1 + 4) &lt;= (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; ((arg2: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a>) -&gt; <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code></li><li><a class="syn-name" href="#v-bytes-store-le32-at">bytes-store-le32-at</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-store-le32-at</strong> :: (0 &lt;= arg1, (arg1 + 4) &lt;= (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>) -&gt; ((arg2: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a>) -&gt; <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code></li><li><a class="syn-name" href="#v-bytes-store-le64">bytes-store-le64</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-store-le64</strong> :: ((arg1 + 8) &lt;= (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; ((arg2: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>) -&gt; <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code></li><li><a class="syn-name" href="#v-bytes-store-le64-at">bytes-store-le64-at</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-store-le64-at</strong> :: (0 &lt;= arg1, (arg1 + 8) &lt;= (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>) -&gt; ((arg2: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>) -&gt; <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code></li><li><a class="syn-name" href="#v-bytes-store-u128">bytes-store-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-store-u128</strong> :: ((arg1 + 16) &lt;= (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; ((arg2: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>) -&gt; <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code></li><li><a class="syn-name" href="#v-bytes-store-u128-at">bytes-store-u128-at</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-store-u128-at</strong> :: (0 &lt;= arg1, (arg1 + 16) &lt;= (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>) -&gt; ((arg2: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>) -&gt; <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code></li><li><a class="syn-name" href="#v-sha256-bytes">sha256-bytes</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sha256-bytes</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a></code></li></ul>
</details>

# Values

<article class="doc-entry" id="v-bytes-compare">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-compare</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code><span class="doc-sig-links"><a href="#v-bytes-compare" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/source/#L95" title="View source at line 95">Source</a></span></div>
<div class="doc-body">

The lexicographic order of two buffers' contents as the raw -1/0/1
immediate (the `nat-cmp` convention), read in place: no copy and
no allocation.

</div>
</article>

<article class="doc-entry" id="v-bytes-copy-range">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-copy-range</strong> :: ((arg2 + arg4) &lt;= (data/bytes.bytes-len arg0), (arg3 + arg4) &lt;= (data/bytes.bytes-len arg1)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg2: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; ((arg3: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; ((arg4: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))))</code><span class="doc-sig-links"><a href="#v-bytes-copy-range" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/source/#L81" title="View source at line 81">Source</a></span></div>
<div class="doc-body">

`bytes-copy-range dst src di si n`: the `n` bytes of `src` from `si`
into `dst` at `di`, as one runtime `memmove` (the two may be the
same buffer and overlap). A copy loop written here would box a `Nat`
for every index step, so every bulk copy goes through this.

</div>
</article>

<article class="doc-entry" id="v-bytes-data">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-data</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code><span class="doc-sig-links"><a href="#v-bytes-data" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/source/#L75" title="View source at line 75">Source</a></span></div>
<div class="doc-body">

`bytes-data b`: the address of the buffer's payload as a machine
word. This is how a buffer reaches the operating system: a `prim`
body or a `foreign import ccall` takes the address and the length
separately, exactly as the C interface does. The buffer never moves
and the address is valid while the handle is live, so a caller that
wants a C string NUL-terminates it itself (a fresh buffer one byte
longer, the bytes copied in, the last byte zeroed).

</div>
</article>

<article class="doc-entry" id="v-bytes-find-byte-from">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-find-byte-from</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code><span class="doc-sig-links"><a href="#v-bytes-find-byte-from" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/source/#L400" title="View source at line 400">Source</a></span></div>
<div class="doc-body">

SIMD 64-byte + 16-byte single-byte scan over `buf[start..end)`; returns byte offset or `-1`.

</div>
</article>

<article class="doc-entry" id="v-bytes-find-substring-from">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-find-substring-from</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code><span class="doc-sig-links"><a href="#v-bytes-find-substring-from" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/source/#L461" title="View source at line 461">Source</a></span></div>
<div class="doc-body">

Muła's SIMD first+last byte filter over the candidate positions.
https://0x80.pl/articles/simd-strfind.html#algorithm-1-generic-simd
Returns the first matching byte offset, or `-1` if absent.

</div>
</article>

<article class="doc-entry" id="v-bytes-from-list">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-from-list</strong> :: (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> ({ r: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> | (0 &lt;= r &amp;&amp; r &lt;= 255) }) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)</code><span class="doc-sig-links"><a href="#v-bytes-from-list" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/source/#L169" title="View source at line 169">Source</a></span></div>
<div class="doc-body">

Copy typed byte values in list order into one fresh `%1`-linear buffer.
A tail unboxed count pass and `%1`-linear tail stores keep stack O(1).

</div>
</article>

<article class="doc-entry" id="v-bytes-from-u8s">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-from-u8s</strong> :: ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a>) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)</code><span class="doc-sig-links"><a href="#v-bytes-from-u8s" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/source/#L184" title="View source at line 184">Source</a></span></div>
<div class="doc-body">

Copy machine byte values into one fresh `%1`-linear buffer without boxing.

</div>
</article>

<article class="doc-entry" id="v-bytes-get">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-get</strong> :: (arg1 &lt; (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; { r: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> | (0 &lt;= r &amp;&amp; r &lt;= 255) }))</code><span class="doc-sig-links"><a href="#v-bytes-get" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/source/#L49" title="View source at line 49">Source</a></span></div>
</article>

<article class="doc-entry" id="v-bytes-get-u8">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-get-u8</strong> :: (arg1 &lt; (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a>))</code><span class="doc-sig-links"><a href="#v-bytes-get-u8" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/source/#L51" title="View source at line 51">Source</a></span></div>
</article>

<article class="doc-entry" id="v-bytes-get-u8-at">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-get-u8-at</strong> :: (0 &lt;= arg1, arg1 &lt; (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a>))</code><span class="doc-sig-links"><a href="#v-bytes-get-u8-at" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/source/#L53" title="View source at line 53">Source</a></span></div>
</article>

<article class="doc-entry" id="v-bytes-len">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-len</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> { r: Nat | (0 &lt;= r &amp;&amp; r &lt;= 9223372036854775807) }</code><span class="doc-sig-links"><a href="#v-bytes-len" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/source/#L46" title="View source at line 46">Source</a></span></div>
<div class="doc-body">

`Bytes`: boxed byte buffers. `bytes-len` comes first: the other
signatures name it. A length is an `i64` in the runtime, so it is at
most `2^63 - 1` and every index below it converts to `I64`. The
index obligation is `nat-sub`'s shape: a loop's own guard (`if i <
bytes-len b`), a fresh buffer's length or an enclosing `using (i <=
bytes-len b)` supplies it. A string literal's read-only backing is
never one of these buffers: it lives inside a `String`, and every
conversion out of a `String` copies.

</div>
</article>

<article class="doc-entry" id="v-bytes-len-i64">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-len-i64</strong> :: <span class="tok-variable">b</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> { cinch-result: I64 | (0 &lt;= cinch-result &amp;&amp; cinch-result == (b.bytesLen b)) }</code><span class="doc-sig-links"><a href="#v-bytes-len-i64" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/source/#L47" title="View source at line 47">Source</a></span></div>
</article>

<article class="doc-entry" id="v-bytes-load-le32">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-load-le32</strong> :: ((arg1 + 4) &lt;= (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a>))</code><span class="doc-sig-links"><a href="#v-bytes-load-le32" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/source/#L55" title="View source at line 55">Source</a></span></div>
</article>

<article class="doc-entry" id="v-bytes-load-le32-at">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-load-le32-at</strong> :: (0 &lt;= arg1, (arg1 + 4) &lt;= (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a>))</code><span class="doc-sig-links"><a href="#v-bytes-load-le32-at" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/source/#L57" title="View source at line 57">Source</a></span></div>
</article>

<article class="doc-entry" id="v-bytes-load-le64">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-load-le64</strong> :: ((arg1 + 8) &lt;= (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>))</code><span class="doc-sig-links"><a href="#v-bytes-load-le64" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/source/#L59" title="View source at line 59">Source</a></span></div>
</article>

<article class="doc-entry" id="v-bytes-load-le64-at">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-load-le64-at</strong> :: (0 &lt;= arg1, (arg1 + 8) &lt;= (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>))</code><span class="doc-sig-links"><a href="#v-bytes-load-le64-at" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/source/#L61" title="View source at line 61">Source</a></span></div>
</article>

<article class="doc-entry" id="v-bytes-load-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-load-u128</strong> :: ((arg1 + 16) &lt;= (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>))</code><span class="doc-sig-links"><a href="#v-bytes-load-u128" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/source/#L63" title="View source at line 63">Source</a></span></div>
</article>

<article class="doc-entry" id="v-bytes-load-u128-at">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-load-u128-at</strong> :: (0 &lt;= arg1, (arg1 + 16) &lt;= (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>))</code><span class="doc-sig-links"><a href="#v-bytes-load-u128-at" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/source/#L65" title="View source at line 65">Source</a></span></div>
</article>

<article class="doc-entry" id="v-bytes-match-range">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-match-range</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-bytes-match-range" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/source/#L348" title="View source at line 348">Source</a></span></div>
<div class="doc-body">

Compare equal-length byte ranges, returning False for an invalid range.

</div>
</article>

<article class="doc-entry" id="v-bytes-new">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-new</strong> :: <span class="tok-variable">n</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> { cinch-result: Bytes | (b.bytesLen cinch-result) == n }</code><span class="doc-sig-links"><a href="#v-bytes-new" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/source/#L48" title="View source at line 48">Source</a></span></div>
</article>

<article class="doc-entry" id="v-bytes-set">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-set</strong> :: (arg1 &lt; (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; ((arg2: { r: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> | (0 &lt;= r &amp;&amp; r &lt;= 255) }) -&gt; <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code><span class="doc-sig-links"><a href="#v-bytes-set" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/source/#L50" title="View source at line 50">Source</a></span></div>
</article>

<article class="doc-entry" id="v-bytes-set-u8">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-set-u8</strong> :: (arg1 &lt; (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; ((arg2: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a>) -&gt; <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code><span class="doc-sig-links"><a href="#v-bytes-set-u8" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/source/#L52" title="View source at line 52">Source</a></span></div>
</article>

<article class="doc-entry" id="v-bytes-set-u8-at">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-set-u8-at</strong> :: (0 &lt;= arg1, arg1 &lt; (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>) -&gt; ((arg2: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a>) -&gt; <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code><span class="doc-sig-links"><a href="#v-bytes-set-u8-at" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/source/#L54" title="View source at line 54">Source</a></span></div>
</article>

<article class="doc-entry" id="v-bytes-split-spans">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-split-spans</strong> :: ((input: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((cut: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; ((inside: cut &lt;= (b.bytesLen input)) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> (cut + ((b.bytesLen input) - cut)) (b.bytesLen input) &amp;&amp; ((b.bytesLen input) - cut) &lt;= (b.bytesLen input)))))</code><span class="doc-sig-links"><a href="#v-bytes-split-spans" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/source/#L86" title="View source at line 86">Source</a></span></div>
<div class="doc-body">

Every runtime buffer, of any length, admits these complementary copy
spans at a checked cut. This certifies range arithmetic, not equality
of copied byte contents or injectivity of an encoded message.

</div>
</article>

<article class="doc-entry" id="v-bytes-store-le32">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-store-le32</strong> :: ((arg1 + 4) &lt;= (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; ((arg2: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a>) -&gt; <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code><span class="doc-sig-links"><a href="#v-bytes-store-le32" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/source/#L56" title="View source at line 56">Source</a></span></div>
</article>

<article class="doc-entry" id="v-bytes-store-le32-at">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-store-le32-at</strong> :: (0 &lt;= arg1, (arg1 + 4) &lt;= (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>) -&gt; ((arg2: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a>) -&gt; <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code><span class="doc-sig-links"><a href="#v-bytes-store-le32-at" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/source/#L58" title="View source at line 58">Source</a></span></div>
</article>

<article class="doc-entry" id="v-bytes-store-le64">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-store-le64</strong> :: ((arg1 + 8) &lt;= (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; ((arg2: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>) -&gt; <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code><span class="doc-sig-links"><a href="#v-bytes-store-le64" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/source/#L60" title="View source at line 60">Source</a></span></div>
</article>

<article class="doc-entry" id="v-bytes-store-le64-at">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-store-le64-at</strong> :: (0 &lt;= arg1, (arg1 + 8) &lt;= (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>) -&gt; ((arg2: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>) -&gt; <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code><span class="doc-sig-links"><a href="#v-bytes-store-le64-at" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/source/#L62" title="View source at line 62">Source</a></span></div>
</article>

<article class="doc-entry" id="v-bytes-store-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-store-u128</strong> :: ((arg1 + 16) &lt;= (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; ((arg2: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>) -&gt; <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code><span class="doc-sig-links"><a href="#v-bytes-store-u128" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/source/#L64" title="View source at line 64">Source</a></span></div>
</article>

<article class="doc-entry" id="v-bytes-store-u128-at">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-store-u128-at</strong> :: (0 &lt;= arg1, (arg1 + 16) &lt;= (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>) -&gt; ((arg2: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>) -&gt; <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code><span class="doc-sig-links"><a href="#v-bytes-store-u128-at" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/source/#L66" title="View source at line 66">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sha256-bytes">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sha256-bytes</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a></code><span class="doc-sig-links"><a href="#v-sha256-bytes" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/source/#L101" title="View source at line 101">Source</a></span></div>
<div class="doc-body">

SHA-256 (FIPS 180-4) at content-addressing strength over a
buffer (the P31 content identity; `seed/runtime/src/text.rs`,
the `cinch.runtime.textSha256` intrinsic, nm-verified there): the
digest as a fresh 32-byte buffer.

</div>
</article>

# Instances

Exported checked instances declared in this module. For law checking, see [rewrites and optimization](../reference/12-rewrites-and-optimization.md).

<ul class="doc-module-instances">
<li id="i-Eq_Bytes"><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a></code> <span class="doc-inst-meta">Implicit · <code>data/bytes.Eq_Bytes</code></span><div class="doc-child-prose">Byte-for-byte equality over the backing: the in-place compare answers equal when the lengths agree and every byte agrees, reading the common prefix a word at a time.</div></li>
<li id="i-FromList_Bytes"><code>data/from-list.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/from-list/#c-FromList" title="FromList">FromList</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a></code> <span class="doc-inst-meta">Implicit · <code>data/bytes.FromList_Bytes</code></span></li>
<li id="i-Hash_Bytes"><code>data/hash.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash/#c-Hash" title="Hash">Hash</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a></code> <span class="doc-inst-meta">Implicit · <code>data/bytes.Hash_Bytes</code></span><div class="doc-child-prose">The buffer's digest (instances live with their type).</div></li>
</ul>
