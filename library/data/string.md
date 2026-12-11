# data/string

Immutable UTF-8 text with bounded-stack construction and joining, scalar/span decoding, SIMD scalar counting, slicing and comparison. Byte conversions preserve immutability.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import data/string</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/data/string/source/">View source</a><a href="/packages/search/?q=%2Bdata/string">Search module</a><a href="/reference-sources/data/string.cinch" download="data/string.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [algebra/arithmetic](algebra/arithmetic.md), [algebra/monoid](algebra/monoid.md), [algebra/semigroup](algebra/semigroup.md), [data/bytes](data/bytes.md), [data/bytes-builder](data/bytes-builder.md), [data/char](data/char.md), [data/hash](data/hash.md), [data/list](data/list.md), [data/nat](data/nat.md), [data/option](data/option.md), [prim/machine](prim/machine.md), [prim/wide](prim/wide.md).

<details class="doc-notes"><summary>Module notes</summary>

Data.String: runtime strings, UTF-8 over Bytes.

`String` is the runtime text type (decision D88). It is distinct
from the staging interpreter's compile-time string values, which
are the same type observed at compile time (D43's deferral
resolved). A `"..."` literal in a term is a runtime `String`: the
lexer's decoded bytes in one shared read-only data-section constant
(immutability makes the sharing semantics-transparent: every
evaluation references the same object and nothing allocates).

THE IMMUTABILITY CONTRACT: a `String` never changes and no API ever
exposes its backing mutably. Conversions copy on the way in
(`string-from-bytes`) and on the way out (`string-to-bytes`);
mutation exists only on plain `Bytes`. The representation
constructor and the backing reader are module-private, so once a
buffer is wrapped no alias can mutate it, and a literal's backing
(the read-only data-section constant itself) never reaches a write:
outside this module it cannot be named, and in it every use of a
backing is a read or the source of a copy.

The functions here are the REFERENCE SEMANTICS for UTF-8. The
runtime provides SIMD-accelerated implementations of the same rules
(`cinch_utf8_*` in `seed/runtime/src/string.rs`), tested to agree
with this code; the acceleration is a representation detail behind
the primitive operations chapter's justified bodies (D89).

Module scheme (design/base-library.md): the type's home carries its
instance family (the parked-instance deviation of D159 is over).

import algebra/arithmetic
import data/nat
import data/option
import data/list
import data/bytes
import data/bytes-builder
import prim/machine (wrapping-add-i64, wrapping-sub-i64, eq-i64, ge-i64, lt-i64, bit-and-u8, ne-u8, eq-u64, bit-and-u64, bit-or-u64, bit-not-u64, wrapping-shl-u64, count-ones-u64, count-ones-u32, u32-to-i64, wrapping-u32-to-u8, lt-u32, wrapping-i64-to-u8)
import prim/wide
import data/char
import data/hash
import algebra/semigroup
import algebra/monoid

export String, compare-bytes-from, copy-bytes-into, empty-string, pack, string-byte-index-from, string-byte-length, string-byte-length-i64, string-char-at, string-char-at-from, string-clone, string-compare, string-concat, string-concat-all, string-from-bytes, string-from-i64, string-from-u64, string-from-hex-u64, string-get-u8-at, string-join, string-length, string-length-from, string-load-le64-at, string-repeat, string-slice, string-to-bytes, string-utf8-first, string-utf8-last, unpack, utf8-at, utf8-char, utf8-cont, utf8-encode-into, utf8-encode-width, utf8-lead-payload, utf8-min, utf8-valid-from, utf8-width
export string-from-nat, string-from-int
export string-substring-index, string-has-substring, string-scalar-index, string-has-prefix, string-has-suffix
export StringBuilder, StringSink
export sb-new, sb-with-capacity, sb-with-headroom, sb-len, sb-is-empty, sb-reserve, sb-clear
export sb-push-str, sb-push-line, sb-push-strs, sb-push-line-strs, sb-push-char, sb-push-ascii
export sb-push-i64, sb-push-u64, sb-push-hex-u64, sb-push-repeat-ascii, sb-prepend-str, sb-push-builder
export sb-finish, sb-finish-bytes, sb-flush-span, with-string-builder
export sb-sink-new, sb-sink-span-new, sb-sink-flush, sb-sink-finish
export sb-sink-push-str, sb-sink-push-line, sb-sink-push-strs, sb-sink-push-line-strs
export sb-sink-push-char, sb-sink-push-ascii, sb-sink-push-i64, sb-sink-push-u64, sb-sink-push-hex-u64
export with-string-sink, with-string-span-sink


---------------------------------------------------------------------------
Runtime strings: UTF-8 over Bytes.

`String` is the runtime text type (decision D88). It is distinct
from the staging interpreter's compile-time string values, which are
the same type observed at compile time (D43's deferral resolved).
A `"..."` literal in a term is a runtime `String`: the lexer's
decoded bytes in one shared read-only data-section constant (the
sharing is semantics-transparent: every evaluation references the
same object and nothing allocates).

THE IMMUTABILITY CONTRACT (the rules below implement it): a
`String` never changes and no API ever exposes its backing mutably.
Conversions copy on the way in (`string-from-bytes`) and on the way
out (`string-to-bytes`); mutation exists only on plain `Bytes`.

The functions here are the REFERENCE SEMANTICS for UTF-8. The
runtime provides SIMD-accelerated implementations of the same rules
(`cinch_utf8_*` in `seed/runtime/src/string.rs`), tested to agree
with this code; the acceleration is a representation detail behind
the primitive operations chapter's justified bodies (D89).

The representation constructor: module-private (the immutability
contract: no API hands out a string's backing). A `StrBuf` wraps a
buffer that is either fresh (`bytes-new` filled here) or a copy,
never one a caller retains.
data String
  | StrBuf: Bytes -> String

The backing buffer, for read-only internal use only (NOT
exported): the functions below read it in place and never hand it
out.
string-bytes-raw: String -> Bytes
string-bytes-raw s = case s of
  StrBuf b -> b

A private copy of a buffer (the wrap/copy discipline).
bytes-copy: Bytes -> Bytes
bytes-copy b =
  let out = bytes-new (bytes-len b) in
  let u = copy-bytes-into out b 0 0 (bytes-len b) in
  out

| Copy a string into independent immutable UTF-8 storage, including empty input.
The mutable backing remains private and cannot alias any caller-owned byte buffer.
string-clone: String -> String
string-clone text = StrBuf (bytes-copy (string-bytes-raw text))

A copy of the backing (the conversion out copies: the caller may
mutate its copy freely and the `String` never changes).
string-to-bytes: String -> Bytes
string-to-bytes s = bytes-copy (string-bytes-raw s)

UTF-8 decoding rules: a lead byte gives the width; continuation
bytes are 10xxxxxx; overlong encodings, surrogates, and values above
0x10FFFF are malformed.
utf8-width: Nat -> Nat
utf8-width x =
  if x < 128 then 1
  else if x < 192 then 0
  else if x < 224 then 2
  else if x < 240 then 3
  else if x < 248 then 4
  else 0

utf8-min: Nat -> Nat
utf8-min w =
  if w == 2 then 128
  else if w == 3 then 2048
  else if w == 4 then 65536
  else 0

The `k` continuation bytes from `i`: the caller has checked that
they lie inside the buffer (`i + k <= bytes-len b`), so each read
is in bounds and the obligation steps with the index.
utf8-cont: (i + k <= bytes-len b) => (b: Bytes) -> (i: Nat) -> (k: Nat) -> Nat -> Option Nat
utf8-cont b i k cp =
  if k == 0 then Some cp
  else
    let y = bytes-get b i in
    if y < 128 then None
    else if y >= 192 then None
    else utf8-cont b (i + 1) (k - 1) (cp * 64 + (y - 128))

The lead byte's payload bits: `x - 192`, `x - 224`, `x - 240` for
the lead byte of a two-, three- and four-byte sequence, written as
the low bits, which is the same number for every lead byte
`utf8-width` admits and needs no `x >= 192` evidence.
utf8-lead-payload: Nat -> Nat -> Nat
utf8-lead-payload x w =
  if w == 2 then x % 32
  else if w == 3 then x % 16
  else x % 8

utf8-at: Bytes -> Nat -> Option (Char, Nat)
utf8-at b i =
  if i >= bytes-len b then None
  else
    let x = bytes-get b i in
    let w = utf8-width x in
    if w == 0 then None
    else if w == 1 then utf8-char x 1
    else if i + w > bytes-len b then None
    else case utf8-cont b (i + 1) (w - 1) (utf8-lead-payload x w) of
      None -> None
      Some cp -> if cp < utf8-min w then None else utf8-char cp w

utf8-char: Nat -> Nat -> Option (Char, Nat)
utf8-char cp w =
  case char-from-code cp of
    None -> None
    Some c -> Some (c, w)

Runtime SIMD UTF-8 validator (`seed/runtime/src/string.rs`, Keiser-Lemire lookup4).
Private to Data.String so callers observe only the pure reference API.
foreign import ccall "cinch.runtime.utf8Validate" utf8-validate-bytes: Bytes -> Bool

| Validate UTF-8 from a byte boundary. Full-buffer validation (i == 0)
dispatches to the runtime's SIMD validator; non-zero offsets use 8-byte
SWAR for ASCII runs and scalar validation for non-ASCII sequences and tails.
`i` advances by the sequence width `utf8-at` reports, which is at
least one, so the walk is bounded by `bytes-len b - i`. The measure
cannot be proved as written: the `i + w` step needs `1 <= w`, a fact
about `utf8-at`'s result the measure prover does not see, so the
bootstrap admits the walk with the explicit marker.
#[diverges]
utf8-valid-from: Bytes -> Nat -> Bool
utf8-valid-from b i =
  if i == 0 then utf8-validate-bytes b
  else if i >= bytes-len b then True
  else if i + 8 <= bytes-len b && ascii-block b i then utf8-valid-from b (i + 8)
  else case utf8-at b i of
    None -> False
    Some p -> case p of
      (c, w) -> utf8-valid-from b (i + w)

string-from-bytes: Bytes -> Option String
string-from-bytes b =
  -- The conversion in copies (the wrap/copy discipline): after
  -- wrapping, no alias of the caller's buffer can mutate the string.
  if utf8-validate-bytes b then Some (StrBuf (bytes-copy b)) else None

empty-string: String
empty-string = StrBuf (bytes-new 0)

string-byte-length: String -> Nat
string-byte-length s = bytes-len (string-bytes-raw s)

| Byte length of a `String` as a non-negative `I64`, read in place without copying.
string-byte-length-i64: String -> { r: I64 | 0 <= r }
string-byte-length-i64 s = bytes-len-i64 (string-bytes-raw s)

| Read one UTF-8 byte at `i` in place without copying or exposing the backing buffer.
Returns `0` if `i` is out of bounds.
string-get-u8-at: String -> I64 -> U8
string-get-u8-at s i =
  let raw = string-bytes-raw s in
  if 0 <= i && i < bytes-len-i64 raw then bytes-get-u8-at raw i else 0

| Read eight little-endian UTF-8 bytes at `i` in place without copying or exposing the backing.
Returns `0` if `[i, i + 8)` does not lie within the string.
string-load-le64-at: String -> I64 -> U64
string-load-le64-at s i =
  let raw = string-bytes-raw s in
  let n = bytes-len raw in
  if 8 <= n && 0 <= i && nat-from-i64 i <= n - 8 then bytes-load-le64-at raw i else 0

| Format an unsigned 64-bit integer as decimal ASCII directly into an immutable `String`
with one exact-length allocation, zero extra copy, and zero UTF-8 re-validation.
string-from-u64: U64 -> String
string-from-u64 v = StrBuf (format-u64-dec-bytes v)

| Format a signed 64-bit integer as decimal ASCII directly into an immutable `String`
with one exact-length allocation, zero extra copy, and zero UTF-8 re-validation.
string-from-i64: I64 -> String
string-from-i64 x = StrBuf (format-i64-dec-bytes x)

foreign import ccall "cinch.runtime.textNatToDecimal" nat-decimal-bytes: Nat -> Bytes
foreign import ccall "cinch.runtime.textIntToDecimal" int-decimal-bytes: Int -> Bytes

These primitives return fresh ASCII buffers, so sealing them needs no
UTF-8 scan or copy.
string-from-nat: Nat -> String
string-from-nat n = StrBuf (nat-decimal-bytes n)

string-from-int: Int -> String
string-from-int n = StrBuf (int-decimal-bytes n)

| Format an unsigned 64-bit integer as lowercase hex ASCII directly into an immutable `String`
with one exact-length allocation, zero extra copy, and zero UTF-8 re-validation.
string-from-hex-u64: U64 -> String
string-from-hex-u64 v = StrBuf (format-u64-hex-bytes v)

| Observe the first scalar and its encoded byte width without copying private backing.
Empty text has no scalar; every present width is between one and four bytes.
string-utf8-first: String -> Option (Char, Nat)
string-utf8-first text = utf8-at (string-bytes-raw text) 0

| Find the final scalar by checking at most four preceding bytes of valid UTF-8.
string-last-scalar-from: Bytes -> Nat -> Nat -> Option (Char, Nat)
string-last-scalar-from raw pos left = if pos > 0 && left > 0 then
  let previous = pos - 1 in
  if previous < bytes-len raw then
    let byte = bytes-get raw previous in
    if byte < 128 || byte >= 192 then utf8-at raw previous else
      let remaining = left - 1 in string-last-scalar-from raw previous remaining
  else None
  else None

| Observe the final scalar and its encoded byte width without scanning or copying the prefix.
Empty text has no scalar; reverse lookup reads at most four bytes before decoding it.
string-utf8-last: String -> Option (Char, Nat)
string-utf8-last text = let raw = string-bytes-raw text in
  string-last-scalar-from raw (bytes-len raw) 4

Length in Unicode scalar values (O(n) scan).
#[diverges]
string-length-from: Bytes -> Nat -> Nat -> Nat
string-length-from b i n =
  if i >= bytes-len b then n
  else case utf8-at b i of
    None -> n
    Some p -> case p of
      (c, w) -> string-length-from b (i + w) (n + 1)

| Count Unicode scalars in sealed-valid UTF-8 using packed leading-byte classification.
Private SIMD/SWAR blocks count non-continuation bytes; exact scalar fringes never overread.
string-length: String -> Nat
string-length text =
  let raw = string-bytes-raw text in
  let end = bytes-len-i64 raw in
  let count = string-count-from raw 0 end 0 in
  if 0 <= count then nat-from-i64 count else 0

Like memchr's searches on borrowed UTF-8 slices, these queries scan the
backing in place. Only answers cross the module boundary.
https://github.com/BurntSushi/memchr#why-is-the-standard-librarys-substring-search-so-much-slower
string-substring-index: String -> String -> Option Nat
string-substring-index needle text =
  let raw = string-bytes-raw text in
  scalar-index-at raw (bytes-find-substring-from raw 0 (string-bytes-raw needle))

string-has-substring: String -> String -> Bool
string-has-substring needle text =
  ge-i64 (bytes-find-substring-from (string-bytes-raw text) 0 (string-bytes-raw needle)) 0

string-scalar-index: Char -> String -> Option Nat
string-scalar-index c text =
  let raw = string-bytes-raw text in
  let len = bytes-len-i64 raw in
  if eq-i64 len 0 then None
  else
    let code = char-to-u32 c in
    if lt-u32 code 128 then
      scalar-index-at raw (bytes-find-byte-from raw 0 len (wrapping-u32-to-u8 code))
    else
      let cp = char-code c in
      let width = utf8-encode-width cp in
      if width <= bytes-len raw then
        let needle = bytes-new width in
        if 0 + utf8-encode-width cp <= bytes-len needle then
          let encoded = utf8-encode-into needle 0 cp in
          scalar-index-at raw (bytes-find-substring-from raw 0 needle)
        else None
      else None

scalar-index-at: Bytes -> I64 -> Option Nat
scalar-index-at raw pos =
  if eq-i64 pos 0 then Some 0
  else if 0 < pos then
    let count = string-count-from raw 0 pos 0 in
    if 0 <= count then Some (nat-from-i64 count) else None
  else None

string-has-prefix: String -> String -> Bool
string-has-prefix pre text =
  let needle = string-bytes-raw pre in
  bytes-match-range (string-bytes-raw text) 0 needle 0 (bytes-len-i64 needle)

string-has-suffix: String -> String -> Bool
string-has-suffix suf text =
  let raw = string-bytes-raw text in
  let needle = string-bytes-raw suf in
  let len = bytes-len-i64 needle in
  bytes-match-range raw (wrapping-sub-i64 (bytes-len-i64 raw) len) needle 0 len

The scalar value at code point index `n`, by scan (O(n)).
string-char-at-from: Bytes -> Nat -> Nat -> Option Char
string-char-at-from b i n =
  if i >= bytes-len b then None
  else case utf8-at b i of
    None -> None
    Some p -> case p of
      (c, w) -> if n == 0 then Some c else string-char-at-from b (i + w) (n - 1)

string-char-at: String -> Nat -> Option Char
string-char-at s n = string-char-at-from (string-bytes-raw s) 0 n

utf8-encode-width: Nat -> InRange 1 4 Nat
utf8-encode-width cp =
  if cp < 128 then 1
  else if cp < 2048 then 2
  else if cp < 65536 then 3
  else 4

Encode one scalar value at `pos` (bytes are raw values; division is
the `nat-div`/`nat-rem` function family). The caller proves the
encoding fits (`pos + utf8-encode-width cp <= bytes-len b`, a
buffer sized with `utf8-encode-width`), and the branches test that
same width, so each one knows how many bytes it may write. Every
byte is taken modulo its field width, which is the same number for
every value its width admits (`cp < 128` in the first branch, `cp /
64 < 32` in the second, `cp / 4096 < 16` in the third, and `cp <
2^22` in the last, past which the unmasked lead byte did not fit a
byte at all).
utf8-encode-into: (pos + utf8-encode-width cp <= bytes-len b) => (b: Bytes) -> (pos: Nat) -> (cp: Nat) -> Nat
utf8-encode-into b pos cp =
  if utf8-encode-width cp <= 1 then
    let u = bytes-set b pos (nat-rem cp 128) in 0
  else if utf8-encode-width cp <= 2 then
    let u = bytes-set b pos (192 + nat-rem (nat-div cp 64) 32) in
    let v = bytes-set b (pos + 1) (128 + nat-rem cp 64) in 0
  else if utf8-encode-width cp <= 3 then
    let u = bytes-set b pos (224 + nat-rem (nat-div cp 4096) 16) in
    let v = bytes-set b (pos + 1) (128 + nat-rem (nat-div cp 64) 64) in
    let w = bytes-set b (pos + 2) (128 + nat-rem cp 64) in 0
  else
    let u = bytes-set b pos (240 + nat-rem (nat-div cp 262144) 16) in
    let v = bytes-set b (pos + 1) (128 + nat-rem (nat-div cp 4096) 64) in
    let w = bytes-set b (pos + 2) (128 + nat-rem (nat-div cp 64) 64) in
    let x = bytes-set b (pos + 3) (128 + nat-rem cp 64) in 0

Concatenation (O(n + m) copies). The range copy is the runtime's
`memmove` (`bytes-copy-range`, with its two range obligations): a
loop here boxed a `Nat` for every index step.
copy-bytes-into: (di + n <= bytes-len dst, si + n <= bytes-len src) => (dst: Bytes) -> (src: Bytes) -> (di: Nat) -> (si: Nat) -> (n: Nat) -> Unit
copy-bytes-into dst src di si n = bytes-copy-range dst src di si n

string-concat: String -> String -> String
string-concat a b =
  let x = string-bytes-raw a in
  let y = string-bytes-raw b in
  let out = bytes-new (bytes-len x + bytes-len y) in
  let u = copy-bytes-into out x 0 0 (bytes-len x) in
  let v = copy-bytes-into out y (bytes-len x) 0 (bytes-len y) in
  StrBuf out

| Concatenate every string in list order into one fresh immutable backing.
A tail-recursive size pass and a checked bulk-copy pass use bounded traversal
stack, including lists of empty strings. Concatenation preserves valid UTF-8.
string-concat-all: List String -> String
string-concat-all xs =
  let size = concat-size xs 0 in
  let out = bytes-new size in
  let copied = concat-copy out 0 xs in
  StrBuf out

| Count exact UTF-8 backing bytes without retaining recursive return frames.
concat-size: List String -> Nat -> Nat
concat-size xs total = case xs of
  Nil -> total
  Cons s rest ->
    let size = bytes-len (string-bytes-raw s) in
    let next = total + size in
    concat-size rest next

| Copy each immutable piece once into the pre-sized private result buffer.
Every write stays inside an explicit complete-interval check; no backing escapes.
concat-copy: Bytes -> Nat -> List String -> Unit
concat-copy out pos xs = case xs of
  Nil -> ()
  Cons s rest ->
    let source = string-bytes-raw s in
    let size = bytes-len source in
    if pos + size <= bytes-len out then
      let copied = copy-bytes-into out source pos 0 size in
      let next = pos + size in
      concat-copy out next rest
    else ()

| Count exact UTF-8 bytes and separators before allocating a joined result.
join-size: List String -> Nat -> Nat -> Bool -> Nat
join-size pieces gap total first = case pieces of
  Nil -> total
  Cons text rest ->
    let width = bytes-len (string-bytes-raw text) in
    let next = total + width + (if first then 0 else gap) in
    join-size rest gap next False

| Copy each immutable piece and its adjacent separator into checked output intervals.
join-copy: Bytes -> Bytes -> Nat -> List String -> Unit
join-copy out separator pos pieces = case pieces of
  Nil -> ()
  Cons text rest ->
    let source = string-bytes-raw text in let width = bytes-len source in
    if pos + width <= bytes-len out then
      let copied = copy-bytes-into out source pos 0 width in let following = pos + width in
      case rest of
        Nil -> ()
        Cons _ _ -> let gap = bytes-len separator in
          if following + gap <= bytes-len out then
            let separated = copy-bytes-into out separator following 0 gap in
            let next = following + gap in join-copy out separator next rest
          else ()
    else ()

| Join valid UTF-8 pieces with separators into one fresh immutable backing.
Empty pieces contribute adjacent separators; an empty list produces empty text.
string-join: List String -> String -> String
string-join pieces separator =
  let gap = string-bytes-raw separator in
  if bytes-len gap == 0 then string-concat-all pieces else
    let size = join-size pieces (bytes-len gap) 0 True in let out = bytes-new size in
    let copied = join-copy out gap 0 pieces in StrBuf out

| Repeat a string the requested natural count into one fresh immutable backing.
A complete first copy seeds checked prefix doubling, giving logarithmically
many bulk-copy steps and linear copied bytes. Empty results need no fill loop.
string-repeat: Nat -> String -> String
string-repeat n s =
  let source = string-bytes-raw s in
  let size = bytes-len source in
  let out = bytes-new (n * size) in
  if size > 0 && size <= bytes-len out then
    let seeded = copy-bytes-into out source 0 0 size in
    let copied = repeat-double out size in
    StrBuf out
  else StrBuf out

| Double the initialized repetition prefix, copying only the final remaining fringe.
The private result is both source and destination of the checked bulk copy;
its initialized prefix remains immutable until each non-overlapping copy ends.
#[diverges]
repeat-double: Bytes -> Nat -> Unit
repeat-double out filled =
  if filled > 0 && filled < bytes-len out then
    let remaining = bytes-len out - filled in
    let count = if filled < remaining then filled else remaining in
    if filled + count <= bytes-len out && count <= bytes-len out then
      let copied = copy-bytes-into out out filled 0 count in
      let next = filled + count in
      repeat-double out next
    else ()
  else ()

Byte offset of code point `n` from offset `i`; the byte length when
`n` reaches past the end. The offset never moves backwards and never
passes the end, and the result says so. A sequence whose width runs
past the end is malformed, as `utf8-at` decides; the step restates
that end test, so it answers `i` as a malformed sequence does.
string-byte-index-from: (i <= bytes-len b) => (b: Bytes) -> (i: Nat) -> Nat -> { r: Nat | i <= r && r <= bytes-len b }
string-byte-index-from b i n =
  if i >= bytes-len b then i
  else if n == 0 then i
  else case utf8-at b i of
    None -> i
    Some p -> case p of
      (c, w) -> if i + w <= bytes-len b then string-byte-index-from b (i + w) (n - 1) else i

The code point range [start, end); indices past the end clamp and a
reversed range yields the empty string (the span's subtraction
takes its `start < end` evidence from the test).
string-slice: String -> Nat -> Nat -> String
string-slice s start end =
  let b = string-bytes-raw s in
  let i0 = string-byte-index-from b 0 start in
  let span = if end > start then end - start else 0 in
  let i1 = string-byte-index-from b i0 span in
  let out = bytes-new (i1 - i0) in
  let u = copy-bytes-into out b 0 i0 (i1 - i0) in
  StrBuf out

| Encode a list of Unicode scalar values into one fresh immutable UTF-8 backing.
A tail size pass and a checked tail encoding pass keep traversal stack bounded.
pack: List Char -> String
pack cs =
  let size = pack-size cs 0 in
  let out = bytes-new size in
  let encoded = pack-copy out 0 cs in
  StrBuf out

| Count exact scalar encoding widths before allocating the complete result.
pack-size: List Char -> Nat -> Nat
pack-size cs total = case cs of
  Nil -> total
  Cons c rest ->
    let width = utf8-encode-width (char-code c) in
    let next = total + width in
    pack-size rest next

| Encode each scalar directly into its checked interval in the private output.
pack-copy: Bytes -> Nat -> List Char -> Unit
pack-copy out pos cs = case cs of
  Nil -> ()
  Cons c rest ->
    let cp = char-code c in
    let width = utf8-encode-width cp in
    if pos + utf8-encode-width cp <= bytes-len out then
      let encoded = utf8-encode-into out pos cp in
      let next = pos + width in
      pack-copy out next rest
    else ()

unpack: String -> List Char
unpack s = unpack-from (string-bytes-raw s) 0 Nil

The scalar value of a character (the encoding family above).
char-code: Char -> Nat
char-code c = nat-from-i64 (u32-to-i64 (char-to-u32 c))

Advance by the decoded byte width so each scalar is decoded once.

The walk is bounded by `bytes-len b - i`, but the `i + width` step
needs `1 <= width`, a fact about `utf8-at`'s result the measure
prover does not see, so the bootstrap admits it with the marker.
#[diverges]
unpack-from: Bytes -> Nat -> List Char -> List Char
unpack-from b i acc = case utf8-at b i of
  None -> reverse acc
  Some (c, width) -> unpack-from b (i + width) (Cons c acc)

Byte-wise comparison; UTF-8 preserves scalar value order under
byte-wise lexicographic order, so this is also code point order.
#[decreases(bytes-len a - i)]
compare-bytes-from: Bytes -> Bytes -> Nat -> I64
compare-bytes-from a b i =
  if i >= bytes-len a then
    (if i >= bytes-len b then 0 else -1)
  else if i >= bytes-len b then 1
  else case nat-cmp (bytes-get a i) (bytes-get b i) of
    0 -> compare-bytes-from a b (i + 1)
    c -> c

Compares the two backings in place: `string-to-bytes` would copy
both operands first, and the lexer's keyword table compares every
identifier against dozens of literals.
string-compare: String -> String -> I64
string-compare a b = bytes-compare (string-bytes-raw a) (string-bytes-raw b)

instance Eq_String: Eq String
  (==) x y = eq-i64 (string-compare x y) 0
  (/=) x y = ne-i64 (string-compare x y) 0

instance Ord_String: Ord String
  (<) x y = lt-i64 (string-compare x y) 0
  (<=) x y = le-i64 (string-compare x y) 0
  (>) x y = gt-i64 (string-compare x y) 0
  (>=) x y = ge-i64 (string-compare x y) 0

Strings under concatenation over the UTF-8 Bytes backing (moved
from Algebra.Semigroup at the prelude split; the instance lives
with its type).
instance Semigroup_String: Semigroup String
  (<>) x y = string-concat x y

`empty-string` is the identity (moved from Algebra.Monoid); `mconcat`
overrides the class's balanced fold with the one-pass concatenation.
instance Monoid_String: Monoid String
  mempty = empty-string
  mconcat xs = string-concat-all xs

The digest of the UTF-8 backing through the `Bytes` instance
(Data.Bytes owns the byte fold, so the two instances agree by
construction instead of keeping two copies of one algorithm).
`string-bytes-raw` reads the backing in place: hashing copies
nothing.
instance Hash_String: Hash String
  hash s = hash (string-bytes-raw s)

| Validate exactly eight available ASCII bytes using one unaligned word load.
No byte beyond the proved range is touched; the high-bit mask works in either host byte order.
ascii-block: (i + 8 <= bytes-len b) => (b: Bytes) -> (i: Nat) -> Bool
ascii-block b i = eq-u64 (bit-and-u64 (bytes-load-le64 b i) 9259542123273814144) 0

| Add bounded private machine counters without imported object calls inside scans.
string-count-add: I64 -> I64 -> I64
string-count-add a b = wrapping-add-i64 a b

| Check a remaining complete-block width using private signed machine offsets.
string-count-wide: I64 -> I64 -> I64 -> Bool
string-count-wide at end width = ge-i64 (wrapping-sub-i64 end at) width

| Check whether an exact scalar fringe still has an available byte.
string-count-more: I64 -> I64 -> Bool
string-count-more at end = lt-i64 at end

| Count exact leading bytes in sixteen proved available sealed-valid UTF-8 bytes.
SIMD byte-lane comparisons identify continuation bytes and popcount subtracts them from sixteen.
The reduction counts bytes in either host order and never returns a backing address.
string-count-sixteen: (0 <= at, at + 16 <= bytes-len-i64 raw) => (raw: Bytes) -> (at: I64) -> I64
string-count-sixteen raw at =
  let chunk = bytes-load-u128-at raw at in
  let top = bit-and-u128 chunk (simd-u8x16-splat 192) in
  let cont = simd-u8x16-cmpeq top (simd-u8x16-splat 128) in
  let mask = simd-u8x16-movemask cont in
  wrapping-sub-i64 16 (u32-to-i64 (count-ones-u32 mask))

| Count exact leading bytes in eight proved available bytes with order-independent SWAR.
string-count-eight: (0 <= at, at + 8 <= bytes-len-i64 raw) => (raw: Bytes) -> (at: I64) -> I64
string-count-eight raw at =
  let word = bytes-load-le64-at raw at in
  let noncont = bit-and-u64 (bit-or-u64 (bit-not-u64 word) (wrapping-shl-u64 word 1)) 9259542123273814144 in
  u32-to-i64 (count-ones-u64 noncont)

| Classify exactly one proved available fringe byte without a wide speculative load.
string-count-one: (0 <= at, at < bytes-len-i64 raw) => (raw: Bytes) -> (at: I64) -> I64
string-count-one raw at =
  if ne-u8 (bit-and-u8 (bytes-get-u8-at raw at) 192) 128 then 1 else 0

| Traverse complete SIMD/SWAR blocks with unboxed counters and proved bounds.
string-count-from: Bytes -> I64 -> I64 -> I64 -> I64
string-count-from raw at end total =
  let n = bytes-len raw in
  if 16 <= n then
    let lim = n - 16 in
    string-count-loop16 raw at end lim total
  else string-count-eight-or-tail raw at end total

| Tight 16-byte SIMD loop once the 16-byte upper bound is established.
The walk is bounded by `lim - at`, but the guard that states it is
`nat-from-i64 at <= lim` through a `let` alias, which the measure
prover does not normalize here, so the bootstrap admits it with the
marker.
#[diverges]
string-count-loop16: (lim + 16 <= bytes-len raw) => (raw: Bytes) -> (at: I64) -> (end: I64) -> (lim: Nat) -> I64 -> I64
string-count-loop16 raw at end lim total =
  if 0 <= at then
    let na = nat-from-i64 at in
    if na <= lim && string-count-wide at end 16 then
      let count = string-count-sixteen raw at in
      let next-total = string-count-add total count in
      string-count-loop16 raw (string-count-add at 16) end lim next-total
    else string-count-eight-or-tail raw at end total
  else total

| Consume one 8-byte SWAR block if available, then count the remaining scalar fringe.
string-count-eight-or-tail: Bytes -> I64 -> I64 -> I64 -> I64
string-count-eight-or-tail raw at end total =
  let n = bytes-len raw in
  if 8 <= n && 0 <= at then
    let lim8 = n - 8 in
    let na = nat-from-i64 at in
    if na <= lim8 && string-count-wide at end 8 then
      let count = string-count-eight raw at in
      let next-total = string-count-add total count in
      let next = string-count-add at 8 in
      string-count-tail raw next end next-total
    else string-count-tail raw at end total
  else string-count-tail raw at end total

| Count only the final available bytes after all complete packed blocks.
#[diverges]
string-count-tail: Bytes -> I64 -> I64 -> I64 -> I64
string-count-tail raw at end total =
  if 0 <= at && at < bytes-len-i64 raw && string-count-more at end then
    let count = string-count-one raw at in
    let next-total = string-count-add total count in
    let next = string-count-add at 1 in
    string-count-tail raw next end next-total
  else total

---------------------------------------------------------------------------
Sealed `%1`-linear `StringBuilder` and streaming `StringSink`.

Defined inside `Data.String` so `StrBuf` and `string-bytes-raw` remain
strictly module-private: every push preserves UTF-8 by construction, so
`sb-push-str` reads `String` backings zero-copy and `sb-finish` wraps the
finished `Bytes` in `StrBuf` with zero UTF-8 re-validation and zero extra
full-buffer copy.
---------------------------------------------------------------------------

data StringBuilder
  | MkStringBuilder: BytesBuilder -> StringBuilder

data StringSink (r: Region)
  | MkStringSink: BytesSink r -> StringSink r

sb-new: Unit -> StringBuilder
sb-new _ = MkStringBuilder (bb-new ())

sb-with-capacity: I64 -> StringBuilder
sb-with-capacity cap = MkStringBuilder (bb-with-capacity cap)

sb-with-headroom: I64 -> I64 -> StringBuilder
sb-with-headroom front back = MkStringBuilder (bb-with-headroom front back)

sb-len: StringBuilder %1 -> (I64, StringBuilder)
sb-len sb = case sb of
  MkStringBuilder bb -> case bb-len bb of
    (n, bb1) -> (n, MkStringBuilder bb1)

sb-is-empty: StringBuilder %1 -> (Bool, StringBuilder)
sb-is-empty sb = case sb of
  MkStringBuilder bb -> case bb-is-empty bb of
    (e, bb1) -> (e, MkStringBuilder bb1)

sb-reserve: StringBuilder %1 -> I64 -> StringBuilder
sb-reserve sb extra = case sb of
  MkStringBuilder bb -> MkStringBuilder (bb-reserve bb extra)

sb-clear: StringBuilder %1 -> StringBuilder
sb-clear sb = case sb of
  MkStringBuilder bb -> MkStringBuilder (bb-clear bb)

sb-push-str: StringBuilder %1 -> String -> StringBuilder
sb-push-str sb s = case sb of
  MkStringBuilder bb -> MkStringBuilder (bb-push-bytes bb (string-bytes-raw s))

sb-push-line: StringBuilder %1 -> String -> StringBuilder
sb-push-line sb s = case sb of
  MkStringBuilder bb ->
    let bb1 = bb-push-bytes bb (string-bytes-raw s) in
    MkStringBuilder (bb-push-u8 bb1 10)

sb-push-strs: StringBuilder %1 -> List String -> StringBuilder
sb-push-strs sb xs = case xs of
  Nil -> sb
  Cons s rest -> sb-push-strs (sb-push-str sb s) rest

sb-push-line-strs: StringBuilder %1 -> List String -> StringBuilder
sb-push-line-strs sb xs = case sb-push-strs sb xs of
  MkStringBuilder bb -> MkStringBuilder (bb-push-u8 bb 10)

sb-push-char: StringBuilder %1 -> Char -> StringBuilder
sb-push-char sb c = case sb of
  MkStringBuilder bb -> MkStringBuilder (bb-push-utf8-char bb c)

sb-push-ascii: StringBuilder %1 -> InRange 0 127 Nat -> StringBuilder
sb-push-ascii sb b = case sb of
  MkStringBuilder bb -> MkStringBuilder (bb-push-u8 bb (wrapping-i64-to-u8 (nat-to-i64 b)))

sb-push-repeat-ascii: StringBuilder %1 -> InRange 0 127 Nat -> I64 -> StringBuilder
sb-push-repeat-ascii sb b count = case sb of
  MkStringBuilder bb -> MkStringBuilder (bb-push-repeat bb (wrapping-i64-to-u8 (nat-to-i64 b)) count)

sb-push-i64: StringBuilder %1 -> I64 -> StringBuilder
sb-push-i64 sb x = case sb of
  MkStringBuilder bb -> MkStringBuilder (bb-push-i64-dec bb x)

sb-push-u64: StringBuilder %1 -> U64 -> StringBuilder
sb-push-u64 sb x = case sb of
  MkStringBuilder bb -> MkStringBuilder (bb-push-u64-dec bb x)

sb-push-hex-u64: StringBuilder %1 -> U64 -> StringBuilder
sb-push-hex-u64 sb x = case sb of
  MkStringBuilder bb -> MkStringBuilder (bb-push-hex-u64 bb x)

sb-prepend-str: StringBuilder %1 -> String -> StringBuilder
sb-prepend-str sb s = case sb of
  MkStringBuilder bb -> MkStringBuilder (bb-prepend-bytes bb (string-bytes-raw s))

sb-push-builder: StringBuilder %1 -> StringBuilder %1 -> StringBuilder
sb-push-builder dst src = case dst of
  MkStringBuilder bbd -> case src of
    MkStringBuilder bbs -> MkStringBuilder (bb-push-builder bbd bbs)

UTF-8 validity is maintained by every `StringBuilder` operation, so
finishing transfers the `Bytes` directly into `StrBuf` without rescanning.
sb-finish: StringBuilder %1 -> String
sb-finish sb = case sb of
  MkStringBuilder bb -> StrBuf (bb-finish bb)

sb-finish-bytes: StringBuilder %1 -> Bytes
sb-finish-bytes sb = case sb of
  MkStringBuilder bb -> bb-finish bb

sb-flush-span: forall (e: Row). StringBuilder %1 -> (Bytes -> I64 -> I64 -> [..e] Unit) -> [..e] StringBuilder
sb-flush-span sb emit = case sb of
  MkStringBuilder bb -> MkStringBuilder (bb-flush-span bb emit)

with-string-builder: I64 -> (StringBuilder %1 -> StringBuilder) -> String
with-string-builder cap f = sb-finish (f (sb-with-capacity cap))

Streaming linear `StringSink` (chunks flush directly to callback/handle).

sb-sink-new: forall (r: Region). I64 -> (Bytes -> [IO r] Unit) -> StringSink r
sb-sink-new chunk emit = MkStringSink (bb-sink-new chunk emit)

sb-sink-span-new: forall (r: Region). I64 -> (Bytes -> I64 -> I64 -> [IO r] Unit) -> StringSink r
sb-sink-span-new chunk emit = MkStringSink (bb-sink-span-new chunk emit)

sb-sink-flush: forall (r: Region). StringSink r %1 -> [IO r] StringSink r
sb-sink-flush sink = case sink of
  MkStringSink bs -> MkStringSink (bb-sink-flush bs)

sb-sink-finish: forall (r: Region). StringSink r %1 -> [IO r] Unit
sb-sink-finish sink = case sink of
  MkStringSink bs -> bb-sink-finish bs

sb-sink-push-str: forall (r: Region). StringSink r %1 -> String -> [IO r] StringSink r
sb-sink-push-str sink s = case sink of
  MkStringSink bs -> MkStringSink (bb-sink-push-bytes bs (string-bytes-raw s))

sb-sink-push-line: forall (r: Region). StringSink r %1 -> String -> [IO r] StringSink r
sb-sink-push-line sink s = case sink of
  MkStringSink bs ->
    let bs1 = bb-sink-push-bytes bs (string-bytes-raw s) in
    MkStringSink (bb-sink-push-u8 bs1 10)

sb-sink-push-strs: forall (r: Region). StringSink r %1 -> List String -> [IO r] StringSink r
sb-sink-push-strs sink xs = case xs of
  Nil -> sink
  Cons s rest -> sb-sink-push-strs (sb-sink-push-str sink s) rest

sb-sink-push-line-strs: forall (r: Region). StringSink r %1 -> List String -> [IO r] StringSink r
sb-sink-push-line-strs sink xs = case sb-sink-push-strs sink xs of
  MkStringSink bs -> MkStringSink (bb-sink-push-u8 bs 10)

sb-sink-push-char: forall (r: Region). StringSink r %1 -> Char -> [IO r] StringSink r
sb-sink-push-char sink c = case sink of
  MkStringSink bs -> MkStringSink (bb-sink-push-utf8-char bs c)

sb-sink-push-ascii: forall (r: Region). StringSink r %1 -> InRange 0 127 Nat -> [IO r] StringSink r
sb-sink-push-ascii sink b = case sink of
  MkStringSink bs -> MkStringSink (bb-sink-push-u8 bs (wrapping-i64-to-u8 (nat-to-i64 b)))

sb-sink-push-i64: forall (r: Region). StringSink r %1 -> I64 -> [IO r] StringSink r
sb-sink-push-i64 sink x = case sink of
  MkStringSink bs -> MkStringSink (bb-sink-push-i64-dec bs x)

sb-sink-push-u64: forall (r: Region). StringSink r %1 -> U64 -> [IO r] StringSink r
sb-sink-push-u64 sink x = case sink of
  MkStringSink bs -> MkStringSink (bb-sink-push-u64-dec bs x)

sb-sink-push-hex-u64: forall (r: Region). StringSink r %1 -> U64 -> [IO r] StringSink r
sb-sink-push-hex-u64 sink x = case sink of
  MkStringSink bs -> MkStringSink (bb-sink-push-hex-u64 bs x)

with-string-sink: forall (r: Region). I64 -> (Bytes -> [IO r] Unit) -> (StringSink r %1 -> [IO r] StringSink r) -> [IO r] Unit
with-string-sink chunk emit body =
  sb-sink-finish (body (sb-sink-new chunk emit))

with-string-span-sink: forall (r: Region). I64 -> (Bytes -> I64 -> I64 -> [IO r] Unit) -> (StringSink r %1 -> [IO r] StringSink r) -> [IO r] Unit
with-string-span-sink chunk emit body =
  sb-sink-finish (body (sb-sink-span-new chunk emit))

</details>

<details class="doc-synopsis"><summary>Synopsis (85 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-String">String</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">String</strong></code></li><li><a class="syn-name" href="#t-StringBuilder">StringBuilder</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">StringBuilder</strong></code></li><li><a class="syn-name" href="#t-StringSink">StringSink</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">StringSink</strong> (<span class="tok-variable">r</span> :: <span class="tok-constructor">Region</span>)</code></li><li><a class="syn-name" href="#v-compare-bytes-from">compare-bytes-from</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">compare-bytes-from</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code></li><li><a class="syn-name" href="#v-copy-bytes-into">copy-bytes-into</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">copy-bytes-into</strong> :: ((arg2 + arg4) &lt;= (data/bytes.bytes-len arg0), (arg3 + arg4) &lt;= (data/bytes.bytes-len arg1)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg2: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; ((arg3: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; ((arg4: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))))</code></li><li><a class="syn-name" href="#v-empty-string">empty-string</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">empty-string</strong> :: data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a></code></li><li><a class="syn-name" href="#v-pack">pack</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">pack</strong> :: ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a>) -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code></li><li><a class="syn-name" href="#v-sb-clear">sb-clear</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sb-clear</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a> %1 -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>)</code></li><li><a class="syn-name" href="#v-sb-finish">sb-finish</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sb-finish</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a> %1 -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code></li><li><a class="syn-name" href="#v-sb-finish-bytes">sb-finish-bytes</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sb-finish-bytes</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a> %1 -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)</code></li><li><a class="syn-name" href="#v-sb-flush-span">sb-flush-span</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sb-flush-span</strong> :: forall (e: <span class="tok-constructor">Row</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a> %1 -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [..e] <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))) -&gt; [..e] data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>))</code></li><li><a class="syn-name" href="#v-sb-is-empty">sb-is-empty</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sb-is-empty</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a> %1 -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>, data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>))</code></li><li><a class="syn-name" href="#v-sb-len">sb-len</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sb-len</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a> %1 -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>, data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>))</code></li><li><a class="syn-name" href="#v-sb-new">sb-new</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sb-new</strong> :: (<a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>)</code></li><li><a class="syn-name" href="#v-sb-prepend-str">sb-prepend-str</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sb-prepend-str</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a> %1 -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>))</code></li><li><a class="syn-name" href="#v-sb-push-ascii">sb-push-ascii</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sb-push-ascii</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a> %1 -&gt; ({ r: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> | (0 &lt;= r &amp;&amp; r &lt;= 127) } -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>))</code></li><li><a class="syn-name" href="#v-sb-push-builder">sb-push-builder</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sb-push-builder</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a> %1 -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a> %1 -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>))</code></li><li><a class="syn-name" href="#v-sb-push-char">sb-push-char</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sb-push-char</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a> %1 -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>))</code></li><li><a class="syn-name" href="#v-sb-push-hex-u64">sb-push-hex-u64</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sb-push-hex-u64</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a> %1 -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>))</code></li><li><a class="syn-name" href="#v-sb-push-i64">sb-push-i64</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sb-push-i64</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a> %1 -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>))</code></li><li><a class="syn-name" href="#v-sb-push-line">sb-push-line</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sb-push-line</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a> %1 -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>))</code></li><li><a class="syn-name" href="#v-sb-push-line-strs">sb-push-line-strs</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sb-push-line-strs</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a> %1 -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>) -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>))</code></li><li><a class="syn-name" href="#v-sb-push-repeat-ascii">sb-push-repeat-ascii</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sb-push-repeat-ascii</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a> %1 -&gt; ({ r: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> | (0 &lt;= r &amp;&amp; r &lt;= 127) } -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>)))</code></li><li><a class="syn-name" href="#v-sb-push-str">sb-push-str</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sb-push-str</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a> %1 -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>))</code></li><li><a class="syn-name" href="#v-sb-push-strs">sb-push-strs</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sb-push-strs</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a> %1 -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>) -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>))</code></li><li><a class="syn-name" href="#v-sb-push-u64">sb-push-u64</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sb-push-u64</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a> %1 -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>))</code></li><li><a class="syn-name" href="#v-sb-reserve">sb-reserve</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sb-reserve</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a> %1 -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>))</code></li><li><a class="syn-name" href="#v-sb-sink-finish">sb-sink-finish</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sb-sink-finish</strong> :: forall (r: <span class="tok-constructor">Region</span>). ((data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r) %1 -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)</code></li><li><a class="syn-name" href="#v-sb-sink-flush">sb-sink-flush</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sb-sink-flush</strong> :: forall (r: <span class="tok-constructor">Region</span>). ((data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r) %1 -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r))</code></li><li><a class="syn-name" href="#v-sb-sink-new">sb-sink-new</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sb-sink-new</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>) -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r)))</code></li><li><a class="syn-name" href="#v-sb-sink-push-ascii">sb-sink-push-ascii</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sb-sink-push-ascii</strong> :: forall r. (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r %1 -&gt; ({ r: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> | (0 &lt;= r &amp;&amp; r &lt;= 127) } -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r))</code></li><li><a class="syn-name" href="#v-sb-sink-push-char">sb-sink-push-char</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sb-sink-push-char</strong> :: forall (r: <span class="tok-constructor">Region</span>). ((data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r) %1 -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r)))</code></li><li><a class="syn-name" href="#v-sb-sink-push-hex-u64">sb-sink-push-hex-u64</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sb-sink-push-hex-u64</strong> :: forall (r: <span class="tok-constructor">Region</span>). ((data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r) %1 -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r)))</code></li><li><a class="syn-name" href="#v-sb-sink-push-i64">sb-sink-push-i64</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sb-sink-push-i64</strong> :: forall (r: <span class="tok-constructor">Region</span>). ((data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r) %1 -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r)))</code></li><li><a class="syn-name" href="#v-sb-sink-push-line">sb-sink-push-line</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sb-sink-push-line</strong> :: forall (r: <span class="tok-constructor">Region</span>). ((data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r) %1 -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r)))</code></li><li><a class="syn-name" href="#v-sb-sink-push-line-strs">sb-sink-push-line-strs</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sb-sink-push-line-strs</strong> :: forall (r: <span class="tok-constructor">Region</span>). ((data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r) %1 -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>) -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r)))</code></li><li><a class="syn-name" href="#v-sb-sink-push-str">sb-sink-push-str</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sb-sink-push-str</strong> :: forall (r: <span class="tok-constructor">Region</span>). ((data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r) %1 -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r)))</code></li><li><a class="syn-name" href="#v-sb-sink-push-strs">sb-sink-push-strs</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sb-sink-push-strs</strong> :: forall (r: <span class="tok-constructor">Region</span>). ((data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r) %1 -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>) -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r)))</code></li><li><a class="syn-name" href="#v-sb-sink-push-u64">sb-sink-push-u64</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sb-sink-push-u64</strong> :: forall (r: <span class="tok-constructor">Region</span>). ((data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r) %1 -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r)))</code></li><li><a class="syn-name" href="#v-sb-sink-span-new">sb-sink-span-new</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sb-sink-span-new</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))) -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r)))</code></li><li><a class="syn-name" href="#v-sb-with-capacity">sb-with-capacity</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sb-with-capacity</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>)</code></li><li><a class="syn-name" href="#v-sb-with-headroom">sb-with-headroom</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sb-with-headroom</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>))</code></li><li><a class="syn-name" href="#v-string-byte-index-from">string-byte-index-from</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">string-byte-index-from</strong> :: (arg1 &lt;= (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; ((arg2: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; { r: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> | (arg1 &lt;= r &amp;&amp; r &lt;= (data/bytes.bytes-len arg0)) })))</code></li><li><a class="syn-name" href="#v-string-byte-length">string-byte-length</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">string-byte-length</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)</code></li><li><a class="syn-name" href="#v-string-byte-length-i64">string-byte-length-i64</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">string-byte-length-i64</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; { cinch-result: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> | 0 &lt;= cinch-result })</code></li><li><a class="syn-name" href="#v-string-char-at">string-char-at</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">string-char-at</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a>)))</code></li><li><a class="syn-name" href="#v-string-char-at-from">string-char-at-from</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">string-char-at-from</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a>))))</code></li><li><a class="syn-name" href="#v-string-clone">string-clone</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">string-clone</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code></li><li><a class="syn-name" href="#v-string-compare">string-compare</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">string-compare</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))</code></li><li><a class="syn-name" href="#v-string-concat">string-concat</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">string-concat</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>))</code></li><li><a class="syn-name" href="#v-string-concat-all">string-concat-all</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">string-concat-all</strong> :: ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>) -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code></li><li><a class="syn-name" href="#v-string-from-bytes">string-from-bytes</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">string-from-bytes</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>))</code></li><li><a class="syn-name" href="#v-string-from-hex-u64">string-from-hex-u64</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">string-from-hex-u64</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code></li><li><a class="syn-name" href="#v-string-from-i64">string-from-i64</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">string-from-i64</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code></li><li><a class="syn-name" href="#v-string-from-int">string-from-int</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">string-from-int</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code></li><li><a class="syn-name" href="#v-string-from-nat">string-from-nat</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">string-from-nat</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code></li><li><a class="syn-name" href="#v-string-from-u64">string-from-u64</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">string-from-u64</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code></li><li><a class="syn-name" href="#v-string-get-u8-at">string-get-u8-at</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">string-get-u8-at</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a>))</code></li><li><a class="syn-name" href="#v-string-has-prefix">string-has-prefix</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">string-has-prefix</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code></li><li><a class="syn-name" href="#v-string-has-substring">string-has-substring</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">string-has-substring</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code></li><li><a class="syn-name" href="#v-string-has-suffix">string-has-suffix</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">string-has-suffix</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code></li><li><a class="syn-name" href="#v-string-join">string-join</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">string-join</strong> :: ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>) -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>))</code></li><li><a class="syn-name" href="#v-string-length">string-length</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">string-length</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)</code></li><li><a class="syn-name" href="#v-string-length-from">string-length-from</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">string-length-from</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code></li><li><a class="syn-name" href="#v-string-load-le64-at">string-load-le64-at</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">string-load-le64-at</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>))</code></li><li><a class="syn-name" href="#v-string-repeat">string-repeat</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">string-repeat</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>))</code></li><li><a class="syn-name" href="#v-string-scalar-index">string-scalar-index</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">string-scalar-index</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)))</code></li><li><a class="syn-name" href="#v-string-slice">string-slice</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">string-slice</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)))</code></li><li><a class="syn-name" href="#v-string-substring-index">string-substring-index</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">string-substring-index</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)))</code></li><li><a class="syn-name" href="#v-string-to-bytes">string-to-bytes</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">string-to-bytes</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)</code></li><li><a class="syn-name" href="#v-string-utf8-first">string-utf8-first</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">string-utf8-first</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a>, <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)))</code></li><li><a class="syn-name" href="#v-string-utf8-last">string-utf8-last</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">string-utf8-last</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a>, <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)))</code></li><li><a class="syn-name" href="#v-unpack">unpack</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">unpack</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a>))</code></li><li><a class="syn-name" href="#v-utf8-at">utf8-at</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">utf8-at</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a>, <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>))))</code></li><li><a class="syn-name" href="#v-utf8-char">utf8-char</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">utf8-char</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a>, <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>))))</code></li><li><a class="syn-name" href="#v-utf8-cont">utf8-cont</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">utf8-cont</strong> :: ((arg1 + arg2) &lt;= (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; ((arg2: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; ((arg3: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>))))</code></li><li><a class="syn-name" href="#v-utf8-encode-into">utf8-encode-into</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">utf8-encode-into</strong> :: ((arg1 + (data/string.utf8-encode-width arg2)) &lt;= (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; ((arg2: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)))</code></li><li><a class="syn-name" href="#v-utf8-encode-width">utf8-encode-width</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">utf8-encode-width</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> { r: Nat | (1 &lt;= r &amp;&amp; r &lt;= 4) }</code></li><li><a class="syn-name" href="#v-utf8-lead-payload">utf8-lead-payload</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">utf8-lead-payload</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code></li><li><a class="syn-name" href="#v-utf8-min">utf8-min</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">utf8-min</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code></li><li><a class="syn-name" href="#v-utf8-valid-from">utf8-valid-from</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">utf8-valid-from</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-utf8-width">utf8-width</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">utf8-width</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code></li><li><a class="syn-name" href="#v-with-string-builder">with-string-builder</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">with-string-builder</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; ((data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a> %1 -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>) -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>))</code></li><li><a class="syn-name" href="#v-with-string-sink">with-string-sink</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">with-string-sink</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>) -&gt; (((data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r) %1 -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r)) -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code></li><li><a class="syn-name" href="#v-with-string-span-sink">with-string-span-sink</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">with-string-span-sink</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))) -&gt; (((data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r) %1 -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r)) -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-String">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">String</strong></code><span class="doc-sig-links"><a href="#t-String" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L83" title="View source at line 83">Source</a></span></div>
<div class="doc-body">

The representation constructor: module-private (the immutability
contract: no API hands out a string's backing). A `StrBuf` wraps a
buffer that is either fresh (`bytes-new` filled here) or a copy,
never one a caller retains.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-StrBuf"><code><strong class="tok-constructor">StrBuf</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code></li></ul></div>
<details class="doc-instances"><summary>Instances (9)</summary><ul><li><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> ({ r: data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> | <span class="tok-constructor">Ascii</span> r })</code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/ascii/#instances">data/ascii</a></span></li><li><code>data/compare.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/compare/#c-Compare" title="Compare">Compare</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/compare/#instances">data/compare</a></span></li><li><code>data/compare.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/compare/#c-Default" title="Default">Default</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/compare/#instances">data/compare</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/string/#instances">data/string</a></span></li><li><code>data/hash.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash/#c-Hash" title="Hash">Hash</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/string/#instances">data/string</a></span></li><li><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/string/#instances">data/string</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/string/#instances">data/string</a></span></li><li><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/string/#instances">data/string</a></span></li><li><code>text/show.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/show/#c-Show" title="Show">Show</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/text/show/#instances">text/show</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="t-StringBuilder">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">StringBuilder</strong></code><span class="doc-sig-links"><a href="#t-StringBuilder" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L728" title="View source at line 728">Source</a></span></div>
<div class="doc-body">

Sealed `%1`-linear `StringBuilder` and streaming `StringSink`.

Defined inside `Data.String` so `StrBuf` and `string-bytes-raw` remain
strictly module-private: every push preserves UTF-8 by construction, so
`sb-push-str` reads `String` backings zero-copy and `sb-finish` wraps the
finished `Bytes` in `StrBuf` with zero UTF-8 re-validation and zero extra
full-buffer copy.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-MkStringBuilder"><code><strong class="tok-constructor">MkStringBuilder</strong> :: (data/bytes-builder.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes-builder/#t-BytesBuilder" title="BytesBuilder">BytesBuilder</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>)</code></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-StringSink">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">StringSink</strong> (<span class="tok-variable">r</span> :: <span class="tok-constructor">Region</span>)</code><span class="doc-sig-links"><a href="#t-StringSink" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L731" title="View source at line 731">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Constructors</h4><ul><li id="k-MkStringSink"><code><strong class="tok-constructor">MkStringSink</strong> :: forall r. (data/bytes-builder.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes-builder/#t-BytesSink" title="BytesSink">BytesSink</a> r -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r)</code></li></ul></div>
</div>
</article>

# Values

<article class="doc-entry" id="v-compare-bytes-from">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">compare-bytes-from</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code><span class="doc-sig-links"><a href="#v-compare-bytes-from" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L581" title="View source at line 581">Source</a></span></div>
<div class="doc-body">

Byte-wise comparison; UTF-8 preserves scalar value order under
byte-wise lexicographic order, so this is also code point order.

</div>
</article>

<article class="doc-entry" id="v-copy-bytes-into">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">copy-bytes-into</strong> :: ((arg2 + arg4) &lt;= (data/bytes.bytes-len arg0), (arg3 + arg4) &lt;= (data/bytes.bytes-len arg1)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg2: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; ((arg3: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; ((arg4: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))))</code><span class="doc-sig-links"><a href="#v-copy-bytes-into" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L392" title="View source at line 392">Source</a></span></div>
<div class="doc-body">

Concatenation (O(n + m) copies). The range copy is the runtime's
`memmove` (`bytes-copy-range`, with its two range obligations): a
loop here boxed a `Nat` for every index step.

</div>
</article>

<article class="doc-entry" id="v-empty-string">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">empty-string</strong> :: data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a></code><span class="doc-sig-links"><a href="#v-empty-string" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L199" title="View source at line 199">Source</a></span></div>
</article>

<article class="doc-entry" id="v-pack">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">pack</strong> :: ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a>) -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code><span class="doc-sig-links"><a href="#v-pack" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L531" title="View source at line 531">Source</a></span></div>
<div class="doc-body">

Encode a list of Unicode scalar values into one fresh immutable UTF-8 backing.
A tail size pass and a checked tail encoding pass keep traversal stack bounded.

</div>
</article>

<article class="doc-entry" id="v-sb-clear">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sb-clear</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a> %1 -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>)</code><span class="doc-sig-links"><a href="#v-sb-clear" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L757" title="View source at line 757">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sb-finish">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sb-finish</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a> %1 -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code><span class="doc-sig-links"><a href="#v-sb-finish" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L815" title="View source at line 815">Source</a></span></div>
<div class="doc-body">

UTF-8 validity is maintained by every `StringBuilder` operation, so
finishing transfers the `Bytes` directly into `StrBuf` without rescanning.

</div>
</article>

<article class="doc-entry" id="v-sb-finish-bytes">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sb-finish-bytes</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a> %1 -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)</code><span class="doc-sig-links"><a href="#v-sb-finish-bytes" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L819" title="View source at line 819">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sb-flush-span">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sb-flush-span</strong> :: forall (e: <span class="tok-constructor">Row</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a> %1 -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [..e] <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))) -&gt; [..e] data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>))</code><span class="doc-sig-links"><a href="#v-sb-flush-span" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L823" title="View source at line 823">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sb-is-empty">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sb-is-empty</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a> %1 -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>, data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>))</code><span class="doc-sig-links"><a href="#v-sb-is-empty" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L748" title="View source at line 748">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sb-len">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sb-len</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a> %1 -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>, data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>))</code><span class="doc-sig-links"><a href="#v-sb-len" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L743" title="View source at line 743">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sb-new">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sb-new</strong> :: (<a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>)</code><span class="doc-sig-links"><a href="#v-sb-new" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L734" title="View source at line 734">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sb-prepend-str">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sb-prepend-str</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a> %1 -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>))</code><span class="doc-sig-links"><a href="#v-sb-prepend-str" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L804" title="View source at line 804">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sb-push-ascii">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sb-push-ascii</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a> %1 -&gt; ({ r: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> | (0 &lt;= r &amp;&amp; r &lt;= 127) } -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>))</code><span class="doc-sig-links"><a href="#v-sb-push-ascii" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L784" title="View source at line 784">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sb-push-builder">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sb-push-builder</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a> %1 -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a> %1 -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>))</code><span class="doc-sig-links"><a href="#v-sb-push-builder" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L808" title="View source at line 808">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sb-push-char">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sb-push-char</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a> %1 -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>))</code><span class="doc-sig-links"><a href="#v-sb-push-char" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L780" title="View source at line 780">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sb-push-hex-u64">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sb-push-hex-u64</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a> %1 -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>))</code><span class="doc-sig-links"><a href="#v-sb-push-hex-u64" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L800" title="View source at line 800">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sb-push-i64">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sb-push-i64</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a> %1 -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>))</code><span class="doc-sig-links"><a href="#v-sb-push-i64" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L792" title="View source at line 792">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sb-push-line">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sb-push-line</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a> %1 -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>))</code><span class="doc-sig-links"><a href="#v-sb-push-line" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L765" title="View source at line 765">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sb-push-line-strs">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sb-push-line-strs</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a> %1 -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>) -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>))</code><span class="doc-sig-links"><a href="#v-sb-push-line-strs" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L776" title="View source at line 776">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sb-push-repeat-ascii">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sb-push-repeat-ascii</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a> %1 -&gt; ({ r: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> | (0 &lt;= r &amp;&amp; r &lt;= 127) } -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>)))</code><span class="doc-sig-links"><a href="#v-sb-push-repeat-ascii" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L788" title="View source at line 788">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sb-push-str">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sb-push-str</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a> %1 -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>))</code><span class="doc-sig-links"><a href="#v-sb-push-str" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L761" title="View source at line 761">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sb-push-strs">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sb-push-strs</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a> %1 -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>) -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>))</code><span class="doc-sig-links"><a href="#v-sb-push-strs" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L771" title="View source at line 771">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sb-push-u64">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sb-push-u64</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a> %1 -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>))</code><span class="doc-sig-links"><a href="#v-sb-push-u64" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L796" title="View source at line 796">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sb-reserve">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sb-reserve</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a> %1 -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>))</code><span class="doc-sig-links"><a href="#v-sb-reserve" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L753" title="View source at line 753">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sb-sink-finish">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sb-sink-finish</strong> :: forall (r: <span class="tok-constructor">Region</span>). ((data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r) %1 -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)</code><span class="doc-sig-links"><a href="#v-sb-sink-finish" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L842" title="View source at line 842">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sb-sink-flush">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sb-sink-flush</strong> :: forall (r: <span class="tok-constructor">Region</span>). ((data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r) %1 -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r))</code><span class="doc-sig-links"><a href="#v-sb-sink-flush" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L838" title="View source at line 838">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sb-sink-new">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sb-sink-new</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>) -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r)))</code><span class="doc-sig-links"><a href="#v-sb-sink-new" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L832" title="View source at line 832">Source</a></span></div>
<div class="doc-body">

Streaming linear `StringSink` (chunks flush directly to callback/handle).

</div>
</article>

<article class="doc-entry" id="v-sb-sink-push-ascii">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sb-sink-push-ascii</strong> :: forall r. (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r %1 -&gt; ({ r: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> | (0 &lt;= r &amp;&amp; r &lt;= 127) } -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r))</code><span class="doc-sig-links"><a href="#v-sb-sink-push-ascii" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L869" title="View source at line 869">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sb-sink-push-char">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sb-sink-push-char</strong> :: forall (r: <span class="tok-constructor">Region</span>). ((data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r) %1 -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r)))</code><span class="doc-sig-links"><a href="#v-sb-sink-push-char" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L865" title="View source at line 865">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sb-sink-push-hex-u64">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sb-sink-push-hex-u64</strong> :: forall (r: <span class="tok-constructor">Region</span>). ((data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r) %1 -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r)))</code><span class="doc-sig-links"><a href="#v-sb-sink-push-hex-u64" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L881" title="View source at line 881">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sb-sink-push-i64">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sb-sink-push-i64</strong> :: forall (r: <span class="tok-constructor">Region</span>). ((data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r) %1 -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r)))</code><span class="doc-sig-links"><a href="#v-sb-sink-push-i64" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L873" title="View source at line 873">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sb-sink-push-line">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sb-sink-push-line</strong> :: forall (r: <span class="tok-constructor">Region</span>). ((data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r) %1 -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r)))</code><span class="doc-sig-links"><a href="#v-sb-sink-push-line" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L850" title="View source at line 850">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sb-sink-push-line-strs">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sb-sink-push-line-strs</strong> :: forall (r: <span class="tok-constructor">Region</span>). ((data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r) %1 -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>) -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r)))</code><span class="doc-sig-links"><a href="#v-sb-sink-push-line-strs" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L861" title="View source at line 861">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sb-sink-push-str">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sb-sink-push-str</strong> :: forall (r: <span class="tok-constructor">Region</span>). ((data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r) %1 -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r)))</code><span class="doc-sig-links"><a href="#v-sb-sink-push-str" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L846" title="View source at line 846">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sb-sink-push-strs">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sb-sink-push-strs</strong> :: forall (r: <span class="tok-constructor">Region</span>). ((data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r) %1 -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>) -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r)))</code><span class="doc-sig-links"><a href="#v-sb-sink-push-strs" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L856" title="View source at line 856">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sb-sink-push-u64">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sb-sink-push-u64</strong> :: forall (r: <span class="tok-constructor">Region</span>). ((data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r) %1 -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r)))</code><span class="doc-sig-links"><a href="#v-sb-sink-push-u64" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L877" title="View source at line 877">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sb-sink-span-new">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sb-sink-span-new</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))) -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r)))</code><span class="doc-sig-links"><a href="#v-sb-sink-span-new" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L835" title="View source at line 835">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sb-with-capacity">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sb-with-capacity</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>)</code><span class="doc-sig-links"><a href="#v-sb-with-capacity" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L737" title="View source at line 737">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sb-with-headroom">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sb-with-headroom</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>))</code><span class="doc-sig-links"><a href="#v-sb-with-headroom" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L740" title="View source at line 740">Source</a></span></div>
</article>

<article class="doc-entry" id="v-string-byte-index-from">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">string-byte-index-from</strong> :: (arg1 &lt;= (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; ((arg2: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; { r: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> | (arg1 &lt;= r &amp;&amp; r &lt;= (data/bytes.bytes-len arg0)) })))</code><span class="doc-sig-links"><a href="#v-string-byte-index-from" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L507" title="View source at line 507">Source</a></span></div>
<div class="doc-body">

Byte offset of code point `n` from offset `i`; the byte length when
`n` reaches past the end. The offset never moves backwards and never
passes the end, and the result says so. A sequence whose width runs
past the end is malformed, as `utf8-at` decides; the step restates
that end test, so it answers `i` as a malformed sequence does.

</div>
</article>

<article class="doc-entry" id="v-string-byte-length">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">string-byte-length</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)</code><span class="doc-sig-links"><a href="#v-string-byte-length" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L202" title="View source at line 202">Source</a></span></div>
</article>

<article class="doc-entry" id="v-string-byte-length-i64">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">string-byte-length-i64</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; { cinch-result: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> | 0 &lt;= cinch-result })</code><span class="doc-sig-links"><a href="#v-string-byte-length-i64" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L206" title="View source at line 206">Source</a></span></div>
<div class="doc-body">

Byte length of a `String` as a non-negative `I64`, read in place without copying.

</div>
</article>

<article class="doc-entry" id="v-string-char-at">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">string-char-at</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a>)))</code><span class="doc-sig-links"><a href="#v-string-char-at" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L352" title="View source at line 352">Source</a></span></div>
</article>

<article class="doc-entry" id="v-string-char-at-from">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">string-char-at-from</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a>))))</code><span class="doc-sig-links"><a href="#v-string-char-at-from" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L344" title="View source at line 344">Source</a></span></div>
<div class="doc-body">

The scalar value at code point index `n`, by scan (O(n)).

</div>
</article>

<article class="doc-entry" id="v-string-clone">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">string-clone</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code><span class="doc-sig-links"><a href="#v-string-clone" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L102" title="View source at line 102">Source</a></span></div>
<div class="doc-body">

Copy a string into independent immutable UTF-8 storage, including empty input.
The mutable backing remains private and cannot alias any caller-owned byte buffer.

</div>
</article>

<article class="doc-entry" id="v-string-compare">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">string-compare</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))</code><span class="doc-sig-links"><a href="#v-string-compare" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L593" title="View source at line 593">Source</a></span></div>
<div class="doc-body">

Compares the two backings in place: `string-to-bytes` would copy
both operands first, and the lexer's keyword table compares every
identifier against dozens of literals.

</div>
</article>

<article class="doc-entry" id="v-string-concat">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">string-concat</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>))</code><span class="doc-sig-links"><a href="#v-string-concat" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L395" title="View source at line 395">Source</a></span></div>
</article>

<article class="doc-entry" id="v-string-concat-all">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">string-concat-all</strong> :: ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>) -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code><span class="doc-sig-links"><a href="#v-string-concat-all" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L407" title="View source at line 407">Source</a></span></div>
<div class="doc-body">

Concatenate every string in list order into one fresh immutable backing.
A tail-recursive size pass and a checked bulk-copy pass use bounded traversal
stack, including lists of empty strings. Concatenation preserves valid UTF-8.

</div>
</article>

<article class="doc-entry" id="v-string-from-bytes">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">string-from-bytes</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>))</code><span class="doc-sig-links"><a href="#v-string-from-bytes" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L193" title="View source at line 193">Source</a></span></div>
</article>

<article class="doc-entry" id="v-string-from-hex-u64">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">string-from-hex-u64</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code><span class="doc-sig-links"><a href="#v-string-from-hex-u64" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L247" title="View source at line 247">Source</a></span></div>
<div class="doc-body">

Format an unsigned 64-bit integer as lowercase hex ASCII directly into an immutable `String`
with one exact-length allocation, zero extra copy, and zero UTF-8 re-validation.

</div>
</article>

<article class="doc-entry" id="v-string-from-i64">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">string-from-i64</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code><span class="doc-sig-links"><a href="#v-string-from-i64" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L231" title="View source at line 231">Source</a></span></div>
<div class="doc-body">

Format a signed 64-bit integer as decimal ASCII directly into an immutable `String`
with one exact-length allocation, zero extra copy, and zero UTF-8 re-validation.

</div>
</article>

<article class="doc-entry" id="v-string-from-int">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">string-from-int</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code><span class="doc-sig-links"><a href="#v-string-from-int" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L242" title="View source at line 242">Source</a></span></div>
</article>

<article class="doc-entry" id="v-string-from-nat">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">string-from-nat</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code><span class="doc-sig-links"><a href="#v-string-from-nat" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L239" title="View source at line 239">Source</a></span></div>
<div class="doc-body">

These primitives return fresh ASCII buffers, so sealing them needs no
UTF-8 scan or copy.

</div>
</article>

<article class="doc-entry" id="v-string-from-u64">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">string-from-u64</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code><span class="doc-sig-links"><a href="#v-string-from-u64" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L226" title="View source at line 226">Source</a></span></div>
<div class="doc-body">

Format an unsigned 64-bit integer as decimal ASCII directly into an immutable `String`
with one exact-length allocation, zero extra copy, and zero UTF-8 re-validation.

</div>
</article>

<article class="doc-entry" id="v-string-get-u8-at">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">string-get-u8-at</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a>))</code><span class="doc-sig-links"><a href="#v-string-get-u8-at" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L211" title="View source at line 211">Source</a></span></div>
<div class="doc-body">

Read one UTF-8 byte at `i` in place without copying or exposing the backing buffer.
Returns `0` if `i` is out of bounds.

</div>
</article>

<article class="doc-entry" id="v-string-has-prefix">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">string-has-prefix</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code><span class="doc-sig-links"><a href="#v-string-has-prefix" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L331" title="View source at line 331">Source</a></span></div>
</article>

<article class="doc-entry" id="v-string-has-substring">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">string-has-substring</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code><span class="doc-sig-links"><a href="#v-string-has-substring" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L299" title="View source at line 299">Source</a></span></div>
</article>

<article class="doc-entry" id="v-string-has-suffix">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">string-has-suffix</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code><span class="doc-sig-links"><a href="#v-string-has-suffix" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L336" title="View source at line 336">Source</a></span></div>
</article>

<article class="doc-entry" id="v-string-join">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">string-join</strong> :: ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>) -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>))</code><span class="doc-sig-links"><a href="#v-string-join" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L465" title="View source at line 465">Source</a></span></div>
<div class="doc-body">

Join valid UTF-8 pieces with separators into one fresh immutable backing.
Empty pieces contribute adjacent separators; an empty list produces empty text.

</div>
</article>

<article class="doc-entry" id="v-string-length">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">string-length</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)</code><span class="doc-sig-links"><a href="#v-string-length" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L284" title="View source at line 284">Source</a></span></div>
<div class="doc-body">

Count Unicode scalars in sealed-valid UTF-8 using packed leading-byte classification.
Private SIMD/SWAR blocks count non-continuation bytes; exact scalar fringes never overread.

</div>
</article>

<article class="doc-entry" id="v-string-length-from">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">string-length-from</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code><span class="doc-sig-links"><a href="#v-string-length-from" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L274" title="View source at line 274">Source</a></span></div>
<div class="doc-body">

Length in Unicode scalar values (O(n) scan).

</div>
</article>

<article class="doc-entry" id="v-string-load-le64-at">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">string-load-le64-at</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>))</code><span class="doc-sig-links"><a href="#v-string-load-le64-at" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L218" title="View source at line 218">Source</a></span></div>
<div class="doc-body">

Read eight little-endian UTF-8 bytes at `i` in place without copying or exposing the backing.
Returns `0` if `[i, i + 8)` does not lie within the string.

</div>
</article>

<article class="doc-entry" id="v-string-repeat">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">string-repeat</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>))</code><span class="doc-sig-links"><a href="#v-string-repeat" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L475" title="View source at line 475">Source</a></span></div>
<div class="doc-body">

Repeat a string the requested natural count into one fresh immutable backing.
A complete first copy seeds checked prefix doubling, giving logarithmically
many bulk-copy steps and linear copied bytes. Empty results need no fill loop.

</div>
</article>

<article class="doc-entry" id="v-string-scalar-index">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">string-scalar-index</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)))</code><span class="doc-sig-links"><a href="#v-string-scalar-index" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L303" title="View source at line 303">Source</a></span></div>
</article>

<article class="doc-entry" id="v-string-slice">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">string-slice</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)))</code><span class="doc-sig-links"><a href="#v-string-slice" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L519" title="View source at line 519">Source</a></span></div>
<div class="doc-body">

The code point range [start, end); indices past the end clamp and a
reversed range yields the empty string (the span's subtraction
takes its `start < end` evidence from the test).

</div>
</article>

<article class="doc-entry" id="v-string-substring-index">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">string-substring-index</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)))</code><span class="doc-sig-links"><a href="#v-string-substring-index" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L294" title="View source at line 294">Source</a></span></div>
<div class="doc-body">

Like memchr's searches on borrowed UTF-8 slices, these queries scan the
backing in place. Only answers cross the module boundary.
https://github.com/BurntSushi/memchr#why-is-the-standard-librarys-substring-search-so-much-slower

</div>
</article>

<article class="doc-entry" id="v-string-to-bytes">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">string-to-bytes</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)</code><span class="doc-sig-links"><a href="#v-string-to-bytes" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L107" title="View source at line 107">Source</a></span></div>
<div class="doc-body">

A copy of the backing (the conversion out copies: the caller may
mutate its copy freely and the `String` never changes).

</div>
</article>

<article class="doc-entry" id="v-string-utf8-first">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">string-utf8-first</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a>, <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)))</code><span class="doc-sig-links"><a href="#v-string-utf8-first" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L252" title="View source at line 252">Source</a></span></div>
<div class="doc-body">

Observe the first scalar and its encoded byte width without copying private backing.
Empty text has no scalar; every present width is between one and four bytes.

</div>
</article>

<article class="doc-entry" id="v-string-utf8-last">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">string-utf8-last</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a>, <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)))</code><span class="doc-sig-links"><a href="#v-string-utf8-last" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L268" title="View source at line 268">Source</a></span></div>
<div class="doc-body">

Observe the final scalar and its encoded byte width without scanning or copying the prefix.
Empty text has no scalar; reverse lookup reads at most four bytes before decoding it.

</div>
</article>

<article class="doc-entry" id="v-unpack">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">unpack</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a>))</code><span class="doc-sig-links"><a href="#v-unpack" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L560" title="View source at line 560">Source</a></span></div>
</article>

<article class="doc-entry" id="v-utf8-at">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">utf8-at</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a>, <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>))))</code><span class="doc-sig-links"><a href="#v-utf8-at" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L151" title="View source at line 151">Source</a></span></div>
</article>

<article class="doc-entry" id="v-utf8-char">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">utf8-char</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a>, <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>))))</code><span class="doc-sig-links"><a href="#v-utf8-char" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L164" title="View source at line 164">Source</a></span></div>
</article>

<article class="doc-entry" id="v-utf8-cont">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">utf8-cont</strong> :: ((arg1 + arg2) &lt;= (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; ((arg2: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; ((arg3: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>))))</code><span class="doc-sig-links"><a href="#v-utf8-cont" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L132" title="View source at line 132">Source</a></span></div>
<div class="doc-body">

The `k` continuation bytes from `i`: the caller has checked that
they lie inside the buffer (`i + k <= bytes-len b`), so each read
is in bounds and the obligation steps with the index.

</div>
</article>

<article class="doc-entry" id="v-utf8-encode-into">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">utf8-encode-into</strong> :: ((arg1 + (data/string.utf8-encode-width arg2)) &lt;= (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; ((arg2: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)))</code><span class="doc-sig-links"><a href="#v-utf8-encode-into" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L372" title="View source at line 372">Source</a></span></div>
<div class="doc-body">

Encode one scalar value at `pos` (bytes are raw values; division is
the `nat-div`/`nat-rem` function family). The caller proves the
encoding fits (`pos + utf8-encode-width cp <= bytes-len b`, a
buffer sized with `utf8-encode-width`), and the branches test that
same width, so each one knows how many bytes it may write. Every
byte is taken modulo its field width, which is the same number for
every value its width admits (`cp < 128` in the first branch, `cp /
64 < 32` in the second, `cp / 4096 < 16` in the third, and `cp <
2^22` in the last, past which the unmasked lead byte did not fit a
byte at all).

</div>
</article>

<article class="doc-entry" id="v-utf8-encode-width">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">utf8-encode-width</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> { r: Nat | (1 &lt;= r &amp;&amp; r &lt;= 4) }</code><span class="doc-sig-links"><a href="#v-utf8-encode-width" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L355" title="View source at line 355">Source</a></span></div>
</article>

<article class="doc-entry" id="v-utf8-lead-payload">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">utf8-lead-payload</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code><span class="doc-sig-links"><a href="#v-utf8-lead-payload" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L145" title="View source at line 145">Source</a></span></div>
<div class="doc-body">

The lead byte's payload bits: `x - 192`, `x - 224`, `x - 240` for
the lead byte of a two-, three- and four-byte sequence, written as
the low bits, which is the same number for every lead byte
`utf8-width` admits and needs no `x >= 192` evidence.

</div>
</article>

<article class="doc-entry" id="v-utf8-min">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">utf8-min</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code><span class="doc-sig-links"><a href="#v-utf8-min" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L122" title="View source at line 122">Source</a></span></div>
</article>

<article class="doc-entry" id="v-utf8-valid-from">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">utf8-valid-from</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-utf8-valid-from" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L183" title="View source at line 183">Source</a></span></div>
<div class="doc-body">

Validate UTF-8 from a byte boundary. Full-buffer validation (i == 0)
dispatches to the runtime's SIMD validator; non-zero offsets use 8-byte
SWAR for ASCII runs and scalar validation for non-ASCII sequences and tails.
`i` advances by the sequence width `utf8-at` reports, which is at
least one, so the walk is bounded by `bytes-len b - i`. The measure
cannot be proved as written: the `i + w` step needs `1 <= w`, a fact
about `utf8-at`'s result the measure prover does not see, so the
bootstrap admits the walk with the explicit marker.

</div>
</article>

<article class="doc-entry" id="v-utf8-width">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">utf8-width</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code><span class="doc-sig-links"><a href="#v-utf8-width" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L113" title="View source at line 113">Source</a></span></div>
<div class="doc-body">

UTF-8 decoding rules: a lead byte gives the width; continuation
bytes are 10xxxxxx; overlong encodings, surrogates, and values above
0x10FFFF are malformed.

</div>
</article>

<article class="doc-entry" id="v-with-string-builder">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">with-string-builder</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; ((data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a> %1 -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>) -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>))</code><span class="doc-sig-links"><a href="#v-with-string-builder" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L827" title="View source at line 827">Source</a></span></div>
</article>

<article class="doc-entry" id="v-with-string-sink">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">with-string-sink</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>) -&gt; (((data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r) %1 -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r)) -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code><span class="doc-sig-links"><a href="#v-with-string-sink" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L885" title="View source at line 885">Source</a></span></div>
</article>

<article class="doc-entry" id="v-with-string-span-sink">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">with-string-span-sink</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))) -&gt; (((data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r) %1 -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r)) -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code><span class="doc-sig-links"><a href="#v-with-string-span-sink" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L889" title="View source at line 889">Source</a></span></div>
</article>

# Instances

Exported checked instances declared in this module. For law checking, see [rewrites and optimization](../reference/12-rewrites-and-optimization.md).

<ul class="doc-module-instances">
<li id="i-Eq_String"><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a></code> <span class="doc-inst-meta">Implicit · <code>data/string.Eq_String</code></span></li>
<li id="i-Hash_String"><code>data/hash.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash/#c-Hash" title="Hash">Hash</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a></code> <span class="doc-inst-meta">Implicit · <code>data/string.Hash_String</code></span><div class="doc-child-prose">The digest of the UTF-8 backing through the Bytes instance (Data.Bytes owns the byte fold, so the two instances agree by construction instead of keeping two copies of one algorithm).</div></li>
<li id="i-Monoid_String"><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a></code> <span class="doc-inst-meta">Implicit · <code>data/string.Monoid_String</code></span><div class="doc-child-prose">empty-string is the identity (moved from Algebra.Monoid); mconcat overrides the class's balanced fold with the one-pass concatenation.</div></li>
<li id="i-Ord_String"><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a></code> <span class="doc-inst-meta">Implicit · <code>data/string.Ord_String</code></span></li>
<li id="i-Semigroup_String"><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a></code> <span class="doc-inst-meta">Implicit · <code>data/string.Semigroup_String</code></span><div class="doc-child-prose">Strings under concatenation over the UTF-8 Bytes backing (moved from Algebra.Semigroup at the prelude split; the instance lives with its type).</div></li>
</ul>
