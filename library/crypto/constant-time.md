# crypto/constant-time

Branch-free scalar comparison and selection, full-input byte equality, conditional copying and in-place XOR with public bounds and atomic length errors.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import crypto/constant-time</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/crypto/constant-time/source/">View source</a><a href="/packages/search/?q=%2Bcrypto/constant-time">Search module</a><a href="/reference-sources/crypto/constant-time.cinch" download="crypto/constant-time.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [algebra/arithmetic](algebra/arithmetic.md), [algebra/bits](algebra/bits.md), [data/bool](data/bool.md), [data/bytes](data/bytes.md), [data/machine](data/machine.md), [data/nat](data/nat.md), [data/wide](data/wide.md).

<details class="doc-notes"><summary>Module notes</summary>

Branch-free scalar selection and byte operations with public-length traversal. Byte equality returns early only for unequal lengths. Conditional copies visit every destination byte for either selection value. Buffers must not be mutated concurrently. Whole Bytes handles may alias exactly; partial raw-pointer aliases are outside this interface. Data-independent instruction timing is a separate processor/runtime capability and is not enabled by these operations.

</details>

<details class="doc-synopsis" open><summary>Synopsis (15 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-ConstantTimeError">ConstantTimeError</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">ConstantTimeError</strong></code></li><li><a class="syn-name" href="#v-constant-byte-equal">constant-byte-equal</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">constant-byte-equal</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-constant-bytes-equal">constant-bytes-equal</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">constant-bytes-equal</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-constant-copy">constant-copy</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">constant-copy</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/constant-time.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/constant-time/#t-ConstantTimeError" title="ConstantTimeError">ConstantTimeError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))))</code></li><li><a class="syn-name" href="#v-constant-i32-equal">constant-i32-equal</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">constant-i32-equal</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-constant-less-or-equal">constant-less-or-equal</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">constant-less-or-equal</strong> :: { r: I64 | (0 &lt;= r &amp;&amp; r &lt;= 2147483647) } <span class="tok-operator">-&gt;</span> { r: I64 | (0 &lt;= r &amp;&amp; r &lt;= 2147483647) } <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-constant-select">constant-select</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">constant-select</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code></li><li><a class="syn-name" href="#v-constant-select-mask">constant-select-mask</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">constant-select-mask</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code></li><li><a class="syn-name" href="#v-select-byte-all-ones">select-byte-all-ones</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">select-byte-all-ones</strong> :: ((l: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a>) -&gt; ((r: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a>) -&gt; (crypto/constant-time.select-byte (prim/machine.wrapping-sub-u8 0 1) l r) == l))</code></li><li><a class="syn-name" href="#v-select-byte-same">select-byte-same</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">select-byte-same</strong> :: ((m: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a>) -&gt; ((x: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a>) -&gt; (crypto/constant-time.select-byte m x x) == x))</code></li><li><a class="syn-name" href="#v-select-byte-zero">select-byte-zero</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">select-byte-zero</strong> :: ((l: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a>) -&gt; ((r: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a>) -&gt; (crypto/constant-time.select-byte 0 l r) == r))</code></li><li><a class="syn-name" href="#v-select-word-all-ones">select-word-all-ones</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">select-word-all-ones</strong> :: ((l: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>) -&gt; ((r: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>) -&gt; (crypto/constant-time.select-word (prim/machine.wrapping-sub-u64 0 1) l r) == l))</code></li><li><a class="syn-name" href="#v-select-word-same">select-word-same</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">select-word-same</strong> :: ((m: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>) -&gt; ((x: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>) -&gt; (crypto/constant-time.select-word m x x) == x))</code></li><li><a class="syn-name" href="#v-select-word-zero">select-word-zero</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">select-word-zero</strong> :: ((l: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>) -&gt; ((r: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>) -&gt; (crypto/constant-time.select-word 0 l r) == r))</code></li><li><a class="syn-name" href="#v-xor-bytes">xor-bytes</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">xor-bytes</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/constant-time.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/constant-time/#t-ConstantTimeError" title="ConstantTimeError">ConstantTimeError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>))))</code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-ConstantTimeError">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">ConstantTimeError</strong></code><span class="doc-sig-links"><a href="#t-ConstantTimeError" title="Permalink">#</a><a href="/packages/stdlib/crypto/constant-time/source/#L21" title="View source at line 21">Source</a></span></div>
<div class="doc-body">

Public buffer dimensions cannot satisfy a complete operation.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-ConstantTimeLengthMismatch"><code><strong class="tok-constructor">ConstantTimeLengthMismatch</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; crypto/constant-time.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/constant-time/#t-ConstantTimeError" title="ConstantTimeError">ConstantTimeError</a>))</code></li><li id="k-ConstantTimeShortDestination"><code><strong class="tok-constructor">ConstantTimeShortDestination</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; crypto/constant-time.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/constant-time/#t-ConstantTimeError" title="ConstantTimeError">ConstantTimeError</a>))</code></li></ul></div>
</div>
</article>

# Values

<article class="doc-entry" id="v-constant-byte-equal">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">constant-byte-equal</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-constant-byte-equal" title="Permalink">#</a><a href="/packages/stdlib/crypto/constant-time/source/#L28" title="View source at line 28">Source</a></span></div>
<div class="doc-body">

Compare two bytes without branching on their contents.

</div>
</article>

<article class="doc-entry" id="v-constant-bytes-equal">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">constant-bytes-equal</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-constant-bytes-equal" title="Permalink">#</a><a href="/packages/stdlib/crypto/constant-time/source/#L67" title="View source at line 67">Source</a></span></div>
<div class="doc-body">

Compare equal-length buffers using complete 16-byte blocks and an exact scalar tail.
Every byte is read even when an earlier byte differs; lengths are public.

</div>
</article>

<article class="doc-entry" id="v-constant-copy">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">constant-copy</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/constant-time.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/constant-time/#t-ConstantTimeError" title="ConstantTimeError">ConstantTimeError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))))</code><span class="doc-sig-links"><a href="#v-constant-copy" title="Permalink">#</a><a href="/packages/stdlib/crypto/constant-time/source/#L75" title="View source at line 75">Source</a></span></div>
<div class="doc-body">

Conditionally copy a complete source, preserving the destination for False.
A length mismatch is returned before any byte is written.

</div>
</article>

<article class="doc-entry" id="v-constant-i32-equal">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">constant-i32-equal</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-constant-i32-equal" title="Permalink">#</a><a href="/packages/stdlib/crypto/constant-time/source/#L32" title="View source at line 32">Source</a></span></div>
<div class="doc-body">

Compare signed 32-bit words without a content-dependent branch.

</div>
</article>

<article class="doc-entry" id="v-constant-less-or-equal">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">constant-less-or-equal</strong> :: { r: I64 | (0 &lt;= r &amp;&amp; r &lt;= 2147483647) } <span class="tok-operator">-&gt;</span> { r: I64 | (0 &lt;= r &amp;&amp; r &lt;= 2147483647) } <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-constant-less-or-equal" title="Permalink">#</a><a href="/packages/stdlib/crypto/constant-time/source/#L36" title="View source at line 36">Source</a></span></div>
<div class="doc-body">

Compare nonnegative 31-bit values; invalid mathematical inputs are excluded by their types.

</div>
</article>

<article class="doc-entry" id="v-constant-select">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">constant-select</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code><span class="doc-sig-links"><a href="#v-constant-select" title="Permalink">#</a><a href="/packages/stdlib/crypto/constant-time/source/#L61" title="View source at line 61">Source</a></span></div>
<div class="doc-body">

Select the first word for True and the second for False without branching on the flag.

</div>
</article>

<article class="doc-entry" id="v-constant-select-mask">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">constant-select-mask</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code><span class="doc-sig-links"><a href="#v-constant-select-mask" title="Permalink">#</a><a href="/packages/stdlib/crypto/constant-time/source/#L56" title="View source at line 56">Source</a></span></div>
<div class="doc-body">

Select a signed 64-bit word with an all-ones or all-zeros bitmask.

</div>
</article>

<article class="doc-entry" id="v-select-byte-all-ones">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">select-byte-all-ones</strong> :: ((l: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a>) -&gt; ((r: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a>) -&gt; (crypto/constant-time.select-byte (prim/machine.wrapping-sub-u8 0 1) l r) == l))</code><span class="doc-sig-links"><a href="#v-select-byte-all-ones" title="Permalink">#</a><a href="/packages/stdlib/crypto/constant-time/source/#L231" title="View source at line 231">Source</a></span></div>
</article>

<article class="doc-entry" id="v-select-byte-same">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">select-byte-same</strong> :: ((m: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a>) -&gt; ((x: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a>) -&gt; (crypto/constant-time.select-byte m x x) == x))</code><span class="doc-sig-links"><a href="#v-select-byte-same" title="Permalink">#</a><a href="/packages/stdlib/crypto/constant-time/source/#L237" title="View source at line 237">Source</a></span></div>
</article>

<article class="doc-entry" id="v-select-byte-zero">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">select-byte-zero</strong> :: ((l: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a>) -&gt; ((r: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a>) -&gt; (crypto/constant-time.select-byte 0 l r) == r))</code><span class="doc-sig-links"><a href="#v-select-byte-zero" title="Permalink">#</a><a href="/packages/stdlib/crypto/constant-time/source/#L234" title="View source at line 234">Source</a></span></div>
</article>

<article class="doc-entry" id="v-select-word-all-ones">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">select-word-all-ones</strong> :: ((l: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>) -&gt; ((r: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>) -&gt; (crypto/constant-time.select-word (prim/machine.wrapping-sub-u64 0 1) l r) == l))</code><span class="doc-sig-links"><a href="#v-select-word-all-ones" title="Permalink">#</a><a href="/packages/stdlib/crypto/constant-time/source/#L222" title="View source at line 222">Source</a></span></div>
<div class="doc-body">

Machine-checked bit-level correctness proofs directly over the
shipped constant-time selection primitives (`by bv_decide`).

</div>
</article>

<article class="doc-entry" id="v-select-word-same">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">select-word-same</strong> :: ((m: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>) -&gt; ((x: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>) -&gt; (crypto/constant-time.select-word m x x) == x))</code><span class="doc-sig-links"><a href="#v-select-word-same" title="Permalink">#</a><a href="/packages/stdlib/crypto/constant-time/source/#L228" title="View source at line 228">Source</a></span></div>
</article>

<article class="doc-entry" id="v-select-word-zero">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">select-word-zero</strong> :: ((l: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>) -&gt; ((r: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>) -&gt; (crypto/constant-time.select-word 0 l r) == r))</code><span class="doc-sig-links"><a href="#v-select-word-zero" title="Permalink">#</a><a href="/packages/stdlib/crypto/constant-time/source/#L225" title="View source at line 225">Source</a></span></div>
</article>

<article class="doc-entry" id="v-xor-bytes">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">xor-bytes</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/constant-time.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/constant-time/#t-ConstantTimeError" title="ConstantTimeError">ConstantTimeError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>))))</code><span class="doc-sig-links"><a href="#v-xor-bytes" title="Permalink">#</a><a href="/packages/stdlib/crypto/constant-time/source/#L90" title="View source at line 90">Source</a></span></div>
<div class="doc-body">

XOR the shorter input into the destination, returning the complete written length.
A short destination is returned before any write; untouched trailing bytes remain unchanged.

</div>
</article>
