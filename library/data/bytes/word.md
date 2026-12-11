# data/bytes/word

Bounds-proved unaligned little-endian machine-word reads and writes for SIMD and SWAR processing.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import data/bytes/word</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/data/bytes/word/source/">View source</a><a href="/packages/search/?q=%2Bdata/bytes/word">Search module</a><a href="/reference-sources/data/bytes/word.cinch" download="data/bytes/word.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [data/bytes](data/bytes.md), [data/machine](data/machine.md).

<details class="doc-notes"><summary>Module notes</summary>

Unaligned little-endian machine-word access to byte buffers. Bounds are explicit preconditions in the public signatures. Reads and writes access exactly the proved byte range via Data.Bytes word intrinsics; raw pointers never enter the public interface. The packed words feed SIMD and SWAR kernels. Wire order is independent of host endianness. Concurrent mutation follows the same rules as Data.Bytes.

</details>

<details class="doc-synopsis" open><summary>Synopsis (6 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#v-bytes-read-le128">bytes-read-le128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-read-le128</strong> :: (0 &lt;= arg1, (arg1 + 16) &lt;= (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>))</code></li><li><a class="syn-name" href="#v-bytes-read-le32">bytes-read-le32</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-read-le32</strong> :: (0 &lt;= arg1, (arg1 + 4) &lt;= (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a>))</code></li><li><a class="syn-name" href="#v-bytes-read-le64">bytes-read-le64</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-read-le64</strong> :: (0 &lt;= arg1, (arg1 + 8) &lt;= (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>))</code></li><li><a class="syn-name" href="#v-bytes-write-le128">bytes-write-le128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-write-le128</strong> :: (0 &lt;= arg1, (arg1 + 16) &lt;= (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>) -&gt; ((arg2: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>) -&gt; <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code></li><li><a class="syn-name" href="#v-bytes-write-le32">bytes-write-le32</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-write-le32</strong> :: (0 &lt;= arg1, (arg1 + 4) &lt;= (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>) -&gt; ((arg2: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a>) -&gt; <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code></li><li><a class="syn-name" href="#v-bytes-write-le64">bytes-write-le64</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-write-le64</strong> :: (0 &lt;= arg1, (arg1 + 8) &lt;= (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>) -&gt; ((arg2: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>) -&gt; <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code></li></ul>
</details>

# Values

<article class="doc-entry" id="v-bytes-read-le128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-read-le128</strong> :: (0 &lt;= arg1, (arg1 + 16) &lt;= (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>))</code><span class="doc-sig-links"><a href="#v-bytes-read-le128" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/word/source/#L30" title="View source at line 30">Source</a></span></div>
<div class="doc-body">

Read exactly 16 bytes as a little-endian U128. Alignment is unrestricted. The caller must prove 0 <= pos and pos + 16 <= bytes-len-i64 b; no tail bytes are read.

</div>
</article>

<article class="doc-entry" id="v-bytes-read-le32">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-read-le32</strong> :: (0 &lt;= arg1, (arg1 + 4) &lt;= (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a>))</code><span class="doc-sig-links"><a href="#v-bytes-read-le32" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/word/source/#L14" title="View source at line 14">Source</a></span></div>
<div class="doc-body">

Read exactly 4 bytes as a little-endian U32. Alignment is unrestricted. The caller must prove 0 <= pos and pos + 4 <= bytes-len-i64 b; no tail bytes are read.

</div>
</article>

<article class="doc-entry" id="v-bytes-read-le64">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-read-le64</strong> :: (0 &lt;= arg1, (arg1 + 8) &lt;= (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>))</code><span class="doc-sig-links"><a href="#v-bytes-read-le64" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/word/source/#L22" title="View source at line 22">Source</a></span></div>
<div class="doc-body">

Read exactly 8 bytes as a little-endian U64. Alignment is unrestricted. The caller must prove 0 <= pos and pos + 8 <= bytes-len-i64 b; no tail bytes are read.

</div>
</article>

<article class="doc-entry" id="v-bytes-write-le128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-write-le128</strong> :: (0 &lt;= arg1, (arg1 + 16) &lt;= (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>) -&gt; ((arg2: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>) -&gt; <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code><span class="doc-sig-links"><a href="#v-bytes-write-le128" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/word/source/#L34" title="View source at line 34">Source</a></span></div>
<div class="doc-body">

Write exactly 16 low-to-high bytes of a U128. The caller must prove 0 <= pos and pos + 16 <= bytes-len-i64 b; bytes outside that range are preserved.

</div>
</article>

<article class="doc-entry" id="v-bytes-write-le32">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-write-le32</strong> :: (0 &lt;= arg1, (arg1 + 4) &lt;= (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>) -&gt; ((arg2: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a>) -&gt; <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code><span class="doc-sig-links"><a href="#v-bytes-write-le32" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/word/source/#L18" title="View source at line 18">Source</a></span></div>
<div class="doc-body">

Write exactly 4 low-to-high bytes of a U32. The caller must prove 0 <= pos and pos + 4 <= bytes-len-i64 b; bytes outside that range are preserved.

</div>
</article>

<article class="doc-entry" id="v-bytes-write-le64">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-write-le64</strong> :: (0 &lt;= arg1, (arg1 + 8) &lt;= (data/bytes.bytes-len arg0)) =&gt; ((arg0: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; ((arg1: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>) -&gt; ((arg2: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>) -&gt; <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code><span class="doc-sig-links"><a href="#v-bytes-write-le64" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/word/source/#L26" title="View source at line 26">Source</a></span></div>
<div class="doc-body">

Write exactly 8 low-to-high bytes of a U64. The caller must prove 0 <= pos and pos + 8 <= bytes-len-i64 b; bytes outside that range are preserved.

</div>
</article>
