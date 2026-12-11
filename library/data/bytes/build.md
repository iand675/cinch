# data/bytes/build

Fresh byte cloning, doubling repetition, concatenation and separator-aware joining.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import data/bytes/build</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/data/bytes/build/source/">View source</a><a href="/packages/search/?q=%2Bdata/bytes/build">Search module</a><a href="/reference-sources/data/bytes/build.cinch" download="data/bytes/build.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [data/bool](data/bool.md), [data/bytes](data/bytes.md), [data/list](data/list.md), [data/machine](data/machine.md), [data/nat](data/nat.md), [data/option](data/option.md).

<details class="doc-notes"><summary>Module notes</summary>

Bulk construction of owned mutable byte buffers with exact single-allocation results. Clone, repetition, concatenation and joining never retain caller input aliases. Complete copies use the runtime's accelerated checked range-copy operation; list traversal and repeated-prefix expansion use ordinary bounded-stack loops.

</details>

<details class="doc-synopsis" open><summary>Synopsis (4 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#v-bytes-clone">bytes-clone</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-clone</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a></code></li><li><a class="syn-name" href="#v-bytes-concat">bytes-concat</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-concat</strong> :: ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)</code></li><li><a class="syn-name" href="#v-bytes-join">bytes-join</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-join</strong> :: ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))</code></li><li><a class="syn-name" href="#v-bytes-repeat">bytes-repeat</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-repeat</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a></code></li></ul>
</details>

# Values

<article class="doc-entry" id="v-bytes-clone">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-clone</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a></code><span class="doc-sig-links"><a href="#v-bytes-clone" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/build/source/#L53" title="View source at line 53">Source</a></span></div>
<div class="doc-body">

Copy every source byte into independent mutable storage, including empty input.

</div>
</article>

<article class="doc-entry" id="v-bytes-concat">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-concat</strong> :: ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)</code><span class="doc-sig-links"><a href="#v-bytes-concat" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/build/source/#L141" title="View source at line 141">Source</a></span></div>
<div class="doc-body">

Concatenate raw byte pieces into one fresh buffer without recursive return frames.

</div>
</article>

<article class="doc-entry" id="v-bytes-join">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-join</strong> :: ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))</code><span class="doc-sig-links"><a href="#v-bytes-join" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/build/source/#L149" title="View source at line 149">Source</a></span></div>
<div class="doc-body">

Join raw byte pieces in list order with separators, into one fresh exact-size buffer.
Empty pieces still contribute their adjacent separators; caller buffers remain unchanged.

</div>
</article>

<article class="doc-entry" id="v-bytes-repeat">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-repeat</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a></code><span class="doc-sig-links"><a href="#v-bytes-repeat" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/build/source/#L74" title="View source at line 74">Source</a></span></div>
<div class="doc-body">

Repeat raw bytes the requested unsigned count into one independent buffer.
Empty inputs and zero counts need no fill traversal; byte values are never decoded.

</div>
</article>
