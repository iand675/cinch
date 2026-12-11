# text/digest

Digest and HMAC operations over bytes. Availability of a legacy digest is not a recommendation for a security protocol.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import text/digest</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/text/digest/source/">View source</a><a href="/packages/search/?q=%2Btext/digest">Search module</a><a href="/reference-sources/text/digest.cinch" download="text/digest.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [data/bool](data/bool.md), [data/bytes](data/bytes.md), [data/machine](data/machine.md), [data/nat](data/nat.md), [data/option](data/option.md), [data/string](data/string.md).

<details class="doc-notes"><summary>Module notes</summary>

Text.Digest: content identity and message authentication over the
runtime's digest primitives.

Module scheme (design/base-library.md): `Text.*` is conversion to and
from String/Bytes; this module is the Digest half of the Ruby surface
curated in design/stdlib-parity-ruby.md (the crypto/digest bullet:
`Digest` first, then `HMAC`), the P34 platform layer's
content-integrity family.

THE BOUNDARY: this module BINDS the runtime's content-integrity
primitives, it does not implement them. The algorithms are the
runtime's responsibility, and their vectors are pinned in
`seed/runtime/src/text.rs`'s tests and in
`seed/tests/runtime_prims.rs`; nothing here re-derives a digest in
language. The four intrinsics below are the plain `foreign import
ccall "cinch.runtime.<unit>"` machinery around the `cinch.runtime.text*`
externs, exactly as `Effect.Fs` declares its own. `sha256-bytes` is
reached through the same selector as the rest (it is declared in
`Data.Bytes`, the type's home, for the P31 content-addressing use).

THE CARRIER SPLIT (decision D88): the input is a `Bytes` (or a
`String`, encoded to UTF-8 and then digested); the digest is a fresh
`Bytes` of the algorithm's own width (`digest-length` names it), and
`digest-hex` renders that buffer as lower-case hex text, a `String`,
two characters per byte. So the types carry the whole distinction and
no duplicate spellings are needed.

IDENTITY versus AUTHENTICATION (the module's central line): the plain
digests are CONTENT IDENTITY. A `digest-bytes` result says which bytes
these are and nothing else; anyone can produce the bytes that hash to
any digest, so it is not evidence that the content is authentic, nor
that a sender knows a secret. HMAC-SHA-256 is AUTHENTICATION: given a
shared key it attests that the message came from a holder of the key
(RFC 2104), and it is the only primitive here that involves a key
(`hmac-sha256`, `hmac-sha256-hex`, separate from the selector). SHA-1
and MD5 are LEGACY IDENTITY ONLY: they exist to recognize bytes that
some other system already names, never to authenticate (both have
practical collisions), so no HMAC is offered over them and a caller
reaching for one of them in a security position is at the wrong door.

LAW SHAPE (the selectors and the renderer; the algorithms themselves
are the runtime's, per the boundary above):
  digest-string d s == digest-bytes d (string-to-bytes s)
  string-byte-length (digest-hex d b) == 2 * digest-length d
  digest-hex d b == bytes-hex (digest-bytes d b)
  digest-bytes d1 b /= digest-bytes d2 b for d1 /= d2 on the same b
and every hex character is in `0`..`9`/`a`..`f` (lower case:
`digest-hex` is the canonical rendering, and two spellings of one
digest never arise here).

Named refusals (boundaries this module deliberately does not cross):
  implementing an algorithm: the module names the runtime's output,
    and a caller who needs a digest of a stream rather than a buffer
    sizes the buffer first (there is no streaming digest in the
    bootstrap slice);
  secret hygiene beyond the buffer: the key crosses as an ordinary
    `Bytes` value and nothing here zeroes it after use;
  authentication over SHA-1 or MD5: refused by omission (no
    `hmac-sha1`/`hmac-md5`), because identity-only algorithms are not
    authentication;
  uppercase or truncated hex: `digest-hex` is lower-case and the full
    width, always.

import data/bool
import data/bytes
import data/machine
import data/nat
import data/option
import data/string


export Digest, DigestSha256, DigestSha512, DigestSha1, DigestMd5
export digest-bytes, digest-string, digest-hex
export digest-name, digest-length
export hmac-sha256, hmac-sha256-hex


Which algorithm computes the digest. The selector is live: two
different values disagree on the same input (digest-bytes is the
algorithm's own output, the module does not normalize it).
data Digest
  | DigestSha256: Digest
  | DigestSha512: Digest
  | DigestSha1: Digest
  | DigestMd5: Digest

The runtime's digest words (seed/runtime/src/text.rs). SHA-256
is declared in `Data.Bytes` (its P31 content-addressing home) and
reached through the same selector below. Each returns a fresh buffer
of the algorithm's width.
foreign import ccall "cinch.runtime.textSha512" sha512-bytes: Bytes -> Bytes
foreign import ccall "cinch.runtime.textSha1" sha1-bytes: Bytes -> Bytes
foreign import ccall "cinch.runtime.textMd5" md5-bytes: Bytes -> Bytes
foreign import ccall "cinch.runtime.textHmacSha256" hmac-sha256-bytes: Bytes -> Bytes -> Bytes

The digest of `b` under the named algorithm: content identity, the
algorithm's own output width (see `digest-length`).
digest-bytes: Digest -> Bytes -> Bytes
digest-bytes d b = case d of
  DigestSha256 -> sha256-bytes b
  DigestSha512 -> sha512-bytes b
  DigestSha1 -> sha1-bytes b
  DigestMd5 -> md5-bytes b

The digest of `s`' UTF-8 encoding (the encode-then-digest law).
digest-string: Digest -> String -> Bytes
digest-string d s = digest-bytes d (string-to-bytes s)

The digest of `b` as lower-case hex, two characters per byte (2N
characters for an N-byte digest).
digest-hex: Digest -> Bytes -> String
digest-hex d b = bytes-hex (digest-bytes d b)

The algorithm's conventional name (`"sha256"` ...), the accessor a
report or filename keys on.
digest-name: Digest -> String
digest-name d = case d of
  DigestSha256 -> "sha256"
  DigestSha512 -> "sha512"
  DigestSha1 -> "sha1"
  DigestMd5 -> "md5"

The digest's width in bytes: the length of `digest-bytes`' result
(so `2 * digest-length d` is the length of `digest-hex`'s).
digest-length: Digest -> U64
digest-length d = case d of
  DigestSha256 -> 32
  DigestSha512 -> 64
  DigestSha1 -> 20
  DigestMd5 -> 16

HMAC-SHA-256 (RFC 2104) over `message` under `key`: AUTHENTICATION,
distinct from the plain digests above. The key's bytes are the
secret; the result is a 32-byte buffer.
hmac-sha256: Bytes -> Bytes -> Bytes
hmac-sha256 key message = hmac-sha256-bytes key message

The HMAC-SHA-256 tag as lower-case hex (the same rendering as
`digest-hex`, 64 characters).
hmac-sha256-hex: Bytes -> Bytes -> String
hmac-sha256-hex key message = bytes-hex (hmac-sha256 key message)

The canonical rendering: lower-case, two characters per byte
(private: `digest-hex` and `hmac-sha256-hex` are the surface).
bytes-hex: Bytes -> String
bytes-hex b =
  let
    n = bytes-len-i64 b
    out-len = case checked-mul-i64 n 2 of
      Some v -> v
      None -> 9223372036854775807
    out = if 0 <= out-len then bytes-new (nat-from-i64 out-len) else bytes-new 0
    _ = bytes-hex-loop b 0 n out (bytes-len-i64 out)
  in case string-from-bytes out of
    Some s -> s
    None -> empty-string

bytes-hex-loop: Bytes -> I64 -> I64 -> Bytes -> I64 -> Unit
bytes-hex-loop b i n out out-n =
  if 0 <= i && i < n && i < bytes-len-i64 b then
    let
      j = wrapping-mul-i64 i 2
      j1 = wrapping-add-i64 j 1
    in if 0 <= j && j < bytes-len-i64 out && 0 <= j1 && j1 < bytes-len-i64 out then
      let
        x = bytes-get-u8-at b i
        hi = hex-nibble (wrapping-shr-u8 x 4)
        lo = hex-nibble (bit-and-u8 x 15)
        _ = bytes-set-u8-at out j hi
        _ = bytes-set-u8-at out j1 lo
      in bytes-hex-loop b (wrapping-add-i64 i 1) n out out-n
    else ()
  else ()

hex-nibble: U8 -> U8
hex-nibble d =
  if le-u8 d 9 then wrapping-add-u8 48 d else wrapping-add-u8 87 d

</details>

<details class="doc-synopsis" open><summary>Synopsis (8 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-Digest">Digest</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Digest</strong></code></li><li><a class="syn-name" href="#v-digest-bytes">digest-bytes</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">digest-bytes</strong> :: (text/digest.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/digest/#t-Digest" title="Digest">Digest</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))</code></li><li><a class="syn-name" href="#v-digest-hex">digest-hex</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">digest-hex</strong> :: (text/digest.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/digest/#t-Digest" title="Digest">Digest</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>))</code></li><li><a class="syn-name" href="#v-digest-length">digest-length</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">digest-length</strong> :: (text/digest.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/digest/#t-Digest" title="Digest">Digest</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>)</code></li><li><a class="syn-name" href="#v-digest-name">digest-name</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">digest-name</strong> :: (text/digest.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/digest/#t-Digest" title="Digest">Digest</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code></li><li><a class="syn-name" href="#v-digest-string">digest-string</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">digest-string</strong> :: (text/digest.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/digest/#t-Digest" title="Digest">Digest</a> -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))</code></li><li><a class="syn-name" href="#v-hmac-sha256">hmac-sha256</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hmac-sha256</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a></code></li><li><a class="syn-name" href="#v-hmac-sha256-hex">hmac-sha256-hex</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hmac-sha256-hex</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>))</code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-Digest">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Digest</strong></code><span class="doc-sig-links"><a href="#t-Digest" title="Permalink">#</a><a href="/packages/stdlib/text/digest/source/#L81" title="View source at line 81">Source</a></span></div>
<div class="doc-body">

Which algorithm computes the digest. The selector is live: two
different values disagree on the same input (digest-bytes is the
algorithm's own output, the module does not normalize it).

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-DigestSha256"><code><strong class="tok-constructor">DigestSha256</strong> :: text/digest.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/digest/#t-Digest" title="Digest">Digest</a></code></li><li id="k-DigestSha512"><code><strong class="tok-constructor">DigestSha512</strong> :: text/digest.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/digest/#t-Digest" title="Digest">Digest</a></code></li><li id="k-DigestSha1"><code><strong class="tok-constructor">DigestSha1</strong> :: text/digest.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/digest/#t-Digest" title="Digest">Digest</a></code></li><li id="k-DigestMd5"><code><strong class="tok-constructor">DigestMd5</strong> :: text/digest.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/digest/#t-Digest" title="Digest">Digest</a></code></li></ul></div>
</div>
</article>

# Values

<article class="doc-entry" id="v-digest-bytes">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">digest-bytes</strong> :: (text/digest.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/digest/#t-Digest" title="Digest">Digest</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))</code><span class="doc-sig-links"><a href="#v-digest-bytes" title="Permalink">#</a><a href="/packages/stdlib/text/digest/source/#L98" title="View source at line 98">Source</a></span></div>
<div class="doc-body">

The digest of `b` under the named algorithm: content identity, the
algorithm's own output width (see `digest-length`).

</div>
</article>

<article class="doc-entry" id="v-digest-hex">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">digest-hex</strong> :: (text/digest.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/digest/#t-Digest" title="Digest">Digest</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>))</code><span class="doc-sig-links"><a href="#v-digest-hex" title="Permalink">#</a><a href="/packages/stdlib/text/digest/source/#L111" title="View source at line 111">Source</a></span></div>
<div class="doc-body">

The digest of `b` as lower-case hex, two characters per byte (2N
characters for an N-byte digest).

</div>
</article>

<article class="doc-entry" id="v-digest-length">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">digest-length</strong> :: (text/digest.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/digest/#t-Digest" title="Digest">Digest</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>)</code><span class="doc-sig-links"><a href="#v-digest-length" title="Permalink">#</a><a href="/packages/stdlib/text/digest/source/#L125" title="View source at line 125">Source</a></span></div>
<div class="doc-body">

The digest's width in bytes: the length of `digest-bytes`' result
(so `2 * digest-length d` is the length of `digest-hex`'s).

</div>
</article>

<article class="doc-entry" id="v-digest-name">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">digest-name</strong> :: (text/digest.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/digest/#t-Digest" title="Digest">Digest</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code><span class="doc-sig-links"><a href="#v-digest-name" title="Permalink">#</a><a href="/packages/stdlib/text/digest/source/#L116" title="View source at line 116">Source</a></span></div>
<div class="doc-body">

The algorithm's conventional name (`"sha256"` ...), the accessor a
report or filename keys on.

</div>
</article>

<article class="doc-entry" id="v-digest-string">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">digest-string</strong> :: (text/digest.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/digest/#t-Digest" title="Digest">Digest</a> -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))</code><span class="doc-sig-links"><a href="#v-digest-string" title="Permalink">#</a><a href="/packages/stdlib/text/digest/source/#L106" title="View source at line 106">Source</a></span></div>
<div class="doc-body">

The digest of `s`' UTF-8 encoding (the encode-then-digest law).

</div>
</article>

<article class="doc-entry" id="v-hmac-sha256">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hmac-sha256</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a></code><span class="doc-sig-links"><a href="#v-hmac-sha256" title="Permalink">#</a><a href="/packages/stdlib/text/digest/source/#L135" title="View source at line 135">Source</a></span></div>
<div class="doc-body">

HMAC-SHA-256 (RFC 2104) over `message` under `key`: AUTHENTICATION,
distinct from the plain digests above. The key's bytes are the
secret; the result is a 32-byte buffer.

</div>
</article>

<article class="doc-entry" id="v-hmac-sha256-hex">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hmac-sha256-hex</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>))</code><span class="doc-sig-links"><a href="#v-hmac-sha256-hex" title="Permalink">#</a><a href="/packages/stdlib/text/digest/source/#L140" title="View source at line 140">Source</a></span></div>
<div class="doc-body">

The HMAC-SHA-256 tag as lower-case hex (the same rendering as
`digest-hex`, 64 characters).

</div>
</article>
