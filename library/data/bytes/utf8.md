# data/bytes/utf8

Raw UTF-8 validation, forward and reverse decoding, scalar counting, fresh repair and atomic encoding.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import data/bytes/utf8</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/data/bytes/utf8/source/">View source</a><a href="/packages/search/?q=%2Bdata/bytes/utf8">Search module</a><a href="/reference-sources/data/bytes/utf8.cinch" download="data/bytes/utf8.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [data/bool](data/bool.md), [data/bytes](data/bytes.md), [data/char](data/char.md), [data/machine](data/machine.md), [data/nat](data/nat.md), [data/option](data/option.md), [data/string](data/string.md), [data/wide](data/wide.md), [prim/machine](prim/machine.md).

<details class="doc-notes"><summary>Module notes</summary>

UTF-8 decoding, validation, scalar encoding and fresh byte repair. Invalid or truncated encodings consume exactly one byte as U+FFFD. End and out-of-bounds positions consume zero bytes and have distinct statuses. Numeric rune operations accept scalar values only; encoding invalid values emits U+FFFD. Repair groups consecutive malformed bytes by default; repair-each replaces each malformed byte. Replacements are arbitrary bytes and every returned buffer is fresh, including empty or already valid input. On 64-bit targets, large-buffer validity checks share the runtime UTF-8 validator with Data.String. Counting and the exact error scan skip ASCII blocks with portable SIMD and SWAR.

</details>

<details class="doc-synopsis"><summary>Synopsis (30 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-Utf8Status">Utf8Status</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Utf8Status</strong></code></li><li><a class="syn-name" href="#t-Utf8Step">Utf8Step</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Utf8Step</strong></code></li><li><a class="syn-name" href="#v-utf8-append-rune">utf8-append-rune</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">utf8-append-rune</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a></code></li><li><a class="syn-name" href="#v-utf8-count">utf8-count</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">utf8-count</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code></li><li><a class="syn-name" href="#v-utf8-count-between">utf8-count-between</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">utf8-count-between</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>))))</code></li><li><a class="syn-name" href="#v-utf8-decode-at">utf8-decode-at</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">utf8-decode-at</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; data/bytes/utf8.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/utf8/#t-Utf8Step" title="Utf8Step">Utf8Step</a>))</code></li><li><a class="syn-name" href="#v-utf8-decode-between">utf8-decode-between</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">utf8-decode-between</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; data/bytes/utf8.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/utf8/#t-Utf8Step" title="Utf8Step">Utf8Step</a>))))</code></li><li><a class="syn-name" href="#v-utf8-encode-into">utf8-encode-into</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">utf8-encode-into</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>))))</code></li><li><a class="syn-name" href="#v-utf8-encode-rune">utf8-encode-rune</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">utf8-encode-rune</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a></code></li><li><a class="syn-name" href="#v-utf8-end-step">utf8-end-step</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">utf8-end-step</strong> :: (<a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a> -&gt; data/bytes/utf8.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/utf8/#t-Utf8Step" title="Utf8Step">Utf8Step</a>)</code></li><li><a class="syn-name" href="#v-utf8-first">utf8-first</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">utf8-first</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; data/bytes/utf8.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/utf8/#t-Utf8Step" title="Utf8Step">Utf8Step</a>)</code></li><li><a class="syn-name" href="#v-utf8-first-invalid">utf8-first-invalid</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">utf8-first-invalid</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>))</code></li><li><a class="syn-name" href="#v-utf8-full-rune">utf8-full-rune</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">utf8-full-rune</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-utf8-last">utf8-last</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">utf8-last</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; data/bytes/utf8.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/utf8/#t-Utf8Step" title="Utf8Step">Utf8Step</a>)</code></li><li><a class="syn-name" href="#v-utf8-last-before">utf8-last-before</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">utf8-last-before</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; data/bytes/utf8.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/utf8/#t-Utf8Step" title="Utf8Step">Utf8Step</a>))</code></li><li><a class="syn-name" href="#v-utf8-max-rune">utf8-max-rune</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">utf8-max-rune</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a></code></li><li><a class="syn-name" href="#v-utf8-max-width">utf8-max-width</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">utf8-max-width</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code></li><li><a class="syn-name" href="#v-utf8-repair">utf8-repair</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">utf8-repair</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a></code></li><li><a class="syn-name" href="#v-utf8-repair-each">utf8-repair-each</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">utf8-repair-each</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a></code></li><li><a class="syn-name" href="#v-utf8-replace-invalid">utf8-replace-invalid</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">utf8-replace-invalid</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a></code></li><li><a class="syn-name" href="#v-utf8-rune-error">utf8-rune-error</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">utf8-rune-error</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a></code></li><li><a class="syn-name" href="#v-utf8-rune-length">utf8-rune-length</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">utf8-rune-length</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>))</code></li><li><a class="syn-name" href="#v-utf8-rune-self">utf8-rune-self</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">utf8-rune-self</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a></code></li><li><a class="syn-name" href="#v-utf8-rune-start">utf8-rune-start</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">utf8-rune-start</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-utf8-scalar-step">utf8-scalar-step</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">utf8-scalar-step</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> -&gt; data/bytes/utf8.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/utf8/#t-Utf8Step" title="Utf8Step">Utf8Step</a>)</code></li><li><a class="syn-name" href="#v-utf8-step-char">utf8-step-char</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">utf8-step-char</strong> :: (data/bytes/utf8.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/utf8/#t-Utf8Step" title="Utf8Step">Utf8Step</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a>)</code></li><li><a class="syn-name" href="#v-utf8-step-status">utf8-step-status</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">utf8-step-status</strong> :: (data/bytes/utf8.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/utf8/#t-Utf8Step" title="Utf8Step">Utf8Step</a> -&gt; data/bytes/utf8.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/utf8/#t-Utf8Status" title="Utf8Status">Utf8Status</a>)</code></li><li><a class="syn-name" href="#v-utf8-step-width">utf8-step-width</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">utf8-step-width</strong> :: (data/bytes/utf8.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/utf8/#t-Utf8Step" title="Utf8Step">Utf8Step</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)</code></li><li><a class="syn-name" href="#v-utf8-valid">utf8-valid</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">utf8-valid</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-utf8-valid-rune">utf8-valid-rune</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">utf8-valid-rune</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-Utf8Status">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Utf8Status</strong></code><span class="doc-sig-links"><a href="#t-Utf8Status" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/utf8/source/#L29" title="View source at line 29">Source</a></span></div>
<div class="doc-body">

Whether a decoding position is valid, malformed, exactly at the end, or beyond the buffer.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Utf8End"><code><strong class="tok-constructor">Utf8End</strong> :: data/bytes/utf8.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/utf8/#t-Utf8Status" title="Utf8Status">Utf8Status</a></code></li><li id="k-Utf8Valid"><code><strong class="tok-constructor">Utf8Valid</strong> :: data/bytes/utf8.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/utf8/#t-Utf8Status" title="Utf8Status">Utf8Status</a></code></li><li id="k-Utf8Invalid"><code><strong class="tok-constructor">Utf8Invalid</strong> :: data/bytes/utf8.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/utf8/#t-Utf8Status" title="Utf8Status">Utf8Status</a></code></li><li id="k-Utf8OutOfBounds"><code><strong class="tok-constructor">Utf8OutOfBounds</strong> :: data/bytes/utf8.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/utf8/#t-Utf8Status" title="Utf8Status">Utf8Status</a></code></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-Utf8Step">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Utf8Step</strong></code><span class="doc-sig-links"><a href="#t-Utf8Step" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/utf8/source/#L40" title="View source at line 40">Source</a></span></div>
<div class="doc-body">

A decoded scalar, exact consumed byte width and explicit position status.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-DecodedStep"><code><strong class="tok-constructor">DecodedStep</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (data/bytes/utf8.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/utf8/#t-Utf8Status" title="Utf8Status">Utf8Status</a> -&gt; data/bytes/utf8.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/utf8/#t-Utf8Step" title="Utf8Step">Utf8Step</a>)))</code><div class="doc-child-prose">Private immutable observations; non-valid statuses carry the replacement scalar.</div></li></ul></div>
</div>
</article>

# Values

<article class="doc-entry" id="v-utf8-append-rune">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">utf8-append-rune</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a></code><span class="doc-sig-links"><a href="#v-utf8-append-rune" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/utf8/source/#L523" title="View source at line 523">Source</a></span></div>
<div class="doc-body">

Append one encoded numeric rune to a fresh copy of arbitrary source bytes.

</div>
</article>

<article class="doc-entry" id="v-utf8-count">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">utf8-count</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code><span class="doc-sig-links"><a href="#v-utf8-count" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/utf8/source/#L443" title="View source at line 443">Source</a></span></div>
<div class="doc-body">

Count scalars with exact one-byte progress on all malformed input and 16-byte SIMD ASCII blocks.

</div>
</article>

<article class="doc-entry" id="v-utf8-count-between">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">utf8-count-between</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>))))</code><span class="doc-sig-links"><a href="#v-utf8-count-between" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/utf8/source/#L453" title="View source at line 453">Source</a></span></div>
<div class="doc-body">

Count decoded scalars in the half-open byte span [start,end), without copying.
Bounds are absolute owner offsets. Return None if start > end or end exceeds
buffer length; valid empty spans return Some 0. Each malformed or truncated
byte counts as one replacement scalar, including a continuation at start.
SIMD/SWAR ASCII blocks and exact scalar fringes never read outside the span.

</div>
</article>

<article class="doc-entry" id="v-utf8-decode-at">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">utf8-decode-at</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; data/bytes/utf8.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/utf8/#t-Utf8Step" title="Utf8Step">Utf8Step</a>))</code><span class="doc-sig-links"><a href="#v-utf8-decode-at" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/utf8/source/#L251" title="View source at line 251">Source</a></span></div>
<div class="doc-body">

Decode at a byte offset; a malformed nonempty suffix always consumes exactly one byte.

</div>
</article>

<article class="doc-entry" id="v-utf8-decode-between">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">utf8-decode-between</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; data/bytes/utf8.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/utf8/#t-Utf8Step" title="Utf8Step">Utf8Step</a>))))</code><span class="doc-sig-links"><a href="#v-utf8-decode-between" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/utf8/source/#L263" title="View source at line 263">Source</a></span></div>
<div class="doc-body">

Decode at an absolute owner offset within the half-open byte span [start,end).
Invalid bounds (start > end or end > buffer length), positions before start,
and positions beyond end return Utf8OutOfBounds with zero width and U+FFFD.
A valid at == end returns Utf8End, including an empty span. The span is decoded
independently: a leading continuation or encoding truncated by end consumes
exactly one byte as Utf8Invalid. No byte outside the span is read or copied.

</div>
</article>

<article class="doc-entry" id="v-utf8-encode-into">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">utf8-encode-into</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>))))</code><span class="doc-sig-links"><a href="#v-utf8-encode-into" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/utf8/source/#L513" title="View source at line 513">Source</a></span></div>
<div class="doc-body">

Encode into an existing buffer, returning written width; insufficient capacity or an invalid offset writes nothing.

</div>
</article>

<article class="doc-entry" id="v-utf8-encode-rune">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">utf8-encode-rune</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a></code><span class="doc-sig-links"><a href="#v-utf8-encode-rune" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/utf8/source/#L518" title="View source at line 518">Source</a></span></div>
<div class="doc-body">

Encode a numeric rune into fresh bytes, replacing invalid scalar inputs with U+FFFD.

</div>
</article>

<article class="doc-entry" id="v-utf8-end-step">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">utf8-end-step</strong> :: (<a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a> -&gt; data/bytes/utf8.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/utf8/#t-Utf8Step" title="Utf8Step">Utf8Step</a>)</code><span class="doc-sig-links"><a href="#v-utf8-end-step" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/utf8/source/#L599" title="View source at line 599">Source</a></span></div>
<div class="doc-body">

Construct the empty-suffix observation without allocating or exposing a byte buffer.

</div>
</article>

<article class="doc-entry" id="v-utf8-first">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">utf8-first</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; data/bytes/utf8.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/utf8/#t-Utf8Step" title="Utf8Step">Utf8Step</a>)</code><span class="doc-sig-links"><a href="#v-utf8-first" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/utf8/source/#L271" title="View source at line 271">Source</a></span></div>
<div class="doc-body">

Decode the first scalar or one malformed byte; an empty buffer has Utf8End status.

</div>
</article>

<article class="doc-entry" id="v-utf8-first-invalid">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">utf8-first-invalid</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>))</code><span class="doc-sig-links"><a href="#v-utf8-first-invalid" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/utf8/source/#L361" title="View source at line 361">Source</a></span></div>
<div class="doc-body">

Locate the first malformed byte, preserving end as None and never copying input.

</div>
</article>

<article class="doc-entry" id="v-utf8-full-rune">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">utf8-full-rune</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-utf8-full-rune" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/utf8/source/#L462" title="View source at line 462">Source</a></span></div>
<div class="doc-body">

Whether a nonempty prefix already determines a decoding step, valid or malformed.
A potentially valid but incomplete sequence is false; an already invalid prefix is true.

</div>
</article>

<article class="doc-entry" id="v-utf8-last">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">utf8-last</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; data/bytes/utf8.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/utf8/#t-Utf8Step" title="Utf8Step">Utf8Step</a>)</code><span class="doc-sig-links"><a href="#v-utf8-last" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/utf8/source/#L302" title="View source at line 302">Source</a></span></div>
<div class="doc-body">

Decode the final scalar or one final malformed byte; empty input has Utf8End status.

</div>
</article>

<article class="doc-entry" id="v-utf8-last-before">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">utf8-last-before</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; data/bytes/utf8.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/utf8/#t-Utf8Step" title="Utf8Step">Utf8Step</a>))</code><span class="doc-sig-links"><a href="#v-utf8-last-before" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/utf8/source/#L288" title="View source at line 288">Source</a></span></div>
<div class="doc-body">

Decode immediately before a byte offset; malformed endings consume exactly the final byte.

</div>
</article>

<article class="doc-entry" id="v-utf8-max-rune">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">utf8-max-rune</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a></code><span class="doc-sig-links"><a href="#v-utf8-max-rune" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/utf8/source/#L65" title="View source at line 65">Source</a></span></div>
<div class="doc-body">

The greatest Unicode code point, which is a valid scalar.

</div>
</article>

<article class="doc-entry" id="v-utf8-max-width">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">utf8-max-width</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code><span class="doc-sig-links"><a href="#v-utf8-max-width" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/utf8/source/#L69" title="View source at line 69">Source</a></span></div>
<div class="doc-body">

Maximum bytes in a scalar's shortest UTF-8 encoding.

</div>
</article>

<article class="doc-entry" id="v-utf8-repair">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">utf8-repair</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a></code><span class="doc-sig-links"><a href="#v-utf8-repair" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/utf8/source/#L580" title="View source at line 580">Source</a></span></div>
<div class="doc-body">

Replace each maximal run of malformed bytes with one arbitrary byte replacement; output is always fresh.

</div>
</article>

<article class="doc-entry" id="v-utf8-repair-each">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">utf8-repair-each</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a></code><span class="doc-sig-links"><a href="#v-utf8-repair-each" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/utf8/source/#L584" title="View source at line 584">Source</a></span></div>
<div class="doc-body">

Replace every malformed byte separately, retaining exact one-byte decoding progress; output is always fresh.

</div>
</article>

<article class="doc-entry" id="v-utf8-replace-invalid">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">utf8-replace-invalid</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a></code><span class="doc-sig-links"><a href="#v-utf8-replace-invalid" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/utf8/source/#L588" title="View source at line 588">Source</a></span></div>
<div class="doc-body">

Repair every malformed byte as U+FFFD, producing fresh valid UTF-8 bytes.

</div>
</article>

<article class="doc-entry" id="v-utf8-rune-error">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">utf8-rune-error</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a></code><span class="doc-sig-links"><a href="#v-utf8-rune-error" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/utf8/source/#L57" title="View source at line 57">Source</a></span></div>
<div class="doc-body">

The scalar emitted for a malformed byte or invalid numeric encoding input.

</div>
</article>

<article class="doc-entry" id="v-utf8-rune-length">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">utf8-rune-length</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>))</code><span class="doc-sig-links"><a href="#v-utf8-rune-length" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/utf8/source/#L474" title="View source at line 474">Source</a></span></div>
<div class="doc-body">

Return the exact encoded byte width, or None for an invalid numeric rune.

</div>
</article>

<article class="doc-entry" id="v-utf8-rune-self">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">utf8-rune-self</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a></code><span class="doc-sig-links"><a href="#v-utf8-rune-self" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/utf8/source/#L61" title="View source at line 61">Source</a></span></div>
<div class="doc-body">

The first byte requiring a multibyte encoding.

</div>
</article>

<article class="doc-entry" id="v-utf8-rune-start">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">utf8-rune-start</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-utf8-rune-start" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/utf8/source/#L275" title="View source at line 275">Source</a></span></div>
<div class="doc-body">

Test whether a byte can start an encoding, including malformed leading bytes.

</div>
</article>

<article class="doc-entry" id="v-utf8-scalar-step">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">utf8-scalar-step</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> -&gt; data/bytes/utf8.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/utf8/#t-Utf8Step" title="Utf8Step">Utf8Step</a>)</code><span class="doc-sig-links"><a href="#v-utf8-scalar-step" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/utf8/source/#L593" title="View source at line 593">Source</a></span></div>
<div class="doc-body">

Construct a valid decoding observation for one scalar, deriving its unique encoded width.
Callers cannot provide inconsistent status or width metadata.

</div>
</article>

<article class="doc-entry" id="v-utf8-step-char">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">utf8-step-char</strong> :: (data/bytes/utf8.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/utf8/#t-Utf8Step" title="Utf8Step">Utf8Step</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a>)</code><span class="doc-sig-links"><a href="#v-utf8-step-char" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/utf8/source/#L45" title="View source at line 45">Source</a></span></div>
<div class="doc-body">

Observe the decoded scalar, or U+FFFD for an invalid/end/out-of-bounds step.

</div>
</article>

<article class="doc-entry" id="v-utf8-step-status">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">utf8-step-status</strong> :: (data/bytes/utf8.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/utf8/#t-Utf8Step" title="Utf8Step">Utf8Step</a> -&gt; data/bytes/utf8.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/utf8/#t-Utf8Status" title="Utf8Status">Utf8Status</a>)</code><span class="doc-sig-links"><a href="#v-utf8-step-status" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/utf8/source/#L53" title="View source at line 53">Source</a></span></div>
<div class="doc-body">

Observe whether the position represents valid input, a malformed byte, end, or an invalid offset.

</div>
</article>

<article class="doc-entry" id="v-utf8-step-width">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">utf8-step-width</strong> :: (data/bytes/utf8.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/utf8/#t-Utf8Step" title="Utf8Step">Utf8Step</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)</code><span class="doc-sig-links"><a href="#v-utf8-step-width" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/utf8/source/#L49" title="View source at line 49">Source</a></span></div>
<div class="doc-body">

Observe consumed bytes: one through four for valid input, one for malformed input, zero at end or beyond.

</div>
</article>

<article class="doc-entry" id="v-utf8-valid">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">utf8-valid</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-utf8-valid" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/utf8/source/#L382" title="View source at line 382">Source</a></span></div>
<div class="doc-body">

Whether every byte participates in a shortest-form scalar encoding; empty input is valid.
Use Keiser–Lemire bulk validation (https://arxiv.org/abs/2010.03090)
for long buffers on 64-bit targets. The native UTF-8 ABI takes a 64-bit
pointer word; 32-bit code uses the portable scanner.

</div>
</article>

<article class="doc-entry" id="v-utf8-valid-rune">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">utf8-valid-rune</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-utf8-valid-rune" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/utf8/source/#L470" title="View source at line 470">Source</a></span></div>
<div class="doc-body">

Whether a numeric rune is a Unicode scalar; negatives, surrogates and values above U+10FFFF are false.

</div>
</article>
