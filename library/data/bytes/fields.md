# data/bytes/fields

Nonempty raw-byte field views with Unicode whitespace, ordered scalar predicates, persistent producers and replayable effect-preserving iteration.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import data/bytes/fields</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/data/bytes/fields/source/">View source</a><a href="/packages/search/?q=%2Bdata/bytes/fields">Search module</a><a href="/reference-sources/data/bytes/fields.cinch" download="data/bytes/fields.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [data/bool](data/bool.md), [data/bytes](data/bytes.md), [data/bytes/utf8](data/bytes/utf8.md), [data/bytes/view](data/bytes/view.md), [data/char](data/char.md), [data/list](data/list.md), [data/machine](data/machine.md), [data/nat](data/nat.md), [data/option](data/option.md), [data/producer](data/producer.md), [data/unicode/kernel](data/unicode/kernel.md).

<details class="doc-notes"><summary>Module notes</summary>

Retained raw-byte fields with Unicode whitespace and effect-preserving scalar predicates. Fields are nonempty fixed views into the original owner. Malformed UTF8 bytes each present U+FFFD to a predicate and remain unchanged in returned aliases. Predicate callbacks run once per decoded scalar from left to right. Sequence factories do no scanning at construction and start afresh on every invocation.

</details>

<details class="doc-synopsis"><summary>Synopsis (21 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-ByteFieldsState">ByteFieldsState</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">ByteFieldsState</strong></code></li><li><a class="syn-name" href="#v-byte-fields-next">byte-fields-next</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">byte-fields-next</strong> :: (data/bytes/fields.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/fields/#t-ByteFieldsState" title="ByteFieldsState">ByteFieldsState</a> -&gt; (data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-Step" title="Step">Step</a> data/bytes/fields.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/fields/#t-ByteFieldsState" title="ByteFieldsState">ByteFieldsState</a> data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a>))</code></li><li><a class="syn-name" href="#v-byte-fields-next-with">byte-fields-next-with</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">byte-fields-next-with</strong> :: forall (e: <span class="tok-constructor">Row</span>). ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bytes/fields.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/fields/#t-ByteFieldsState" title="ByteFieldsState">ByteFieldsState</a> -&gt; [..e] (data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-Step" title="Step">Step</a> data/bytes/fields.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/fields/#t-ByteFieldsState" title="ByteFieldsState">ByteFieldsState</a> data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a>)))</code></li><li><a class="syn-name" href="#v-byte-view-fields">byte-view-fields</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">byte-view-fields</strong> :: (data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a>))</code></li><li><a class="syn-name" href="#v-byte-view-fields-each">byte-view-fields-each</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">byte-view-fields-each</strong> :: forall (e: <span class="tok-constructor">Row</span>). (data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a> -&gt; ((data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a> -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; [..e] <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code></li><li><a class="syn-name" href="#v-byte-view-fields-func">byte-view-fields-func</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">byte-view-fields-func</strong> :: forall (e: <span class="tok-constructor">Row</span>). ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a> -&gt; [..e] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a>)))</code></li><li><a class="syn-name" href="#v-byte-view-fields-func-each">byte-view-fields-func-each</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">byte-view-fields-func-each</strong> :: forall (e: <span class="tok-constructor">Row</span>). ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a> -&gt; ((data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a> -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; [..e] <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code></li><li><a class="syn-name" href="#v-byte-view-fields-func-producer">byte-view-fields-func-producer</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">byte-view-fields-func-producer</strong> :: ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a> -&gt; (data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-Producer" title="Producer">Producer</a> data/bytes/fields.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/fields/#t-ByteFieldsState" title="ByteFieldsState">ByteFieldsState</a> data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a>)))</code></li><li><a class="syn-name" href="#v-byte-view-fields-func-sequence">byte-view-fields-func-sequence</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">byte-view-fields-func-sequence</strong> :: forall (e: <span class="tok-constructor">Row</span>). ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a> -&gt; ((data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a> -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; [..e] <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code></li><li><a class="syn-name" href="#v-byte-view-fields-producer">byte-view-fields-producer</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">byte-view-fields-producer</strong> :: (data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a> -&gt; (data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-Producer" title="Producer">Producer</a> data/bytes/fields.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/fields/#t-ByteFieldsState" title="ByteFieldsState">ByteFieldsState</a> data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a>))</code></li><li><a class="syn-name" href="#v-byte-view-fields-sequence">byte-view-fields-sequence</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">byte-view-fields-sequence</strong> :: forall (e: <span class="tok-constructor">Row</span>). (data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a> -&gt; ((data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a> -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; [..e] <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code></li><li><a class="syn-name" href="#v-byte-view-fields-start">byte-view-fields-start</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">byte-view-fields-start</strong> :: (data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a> -&gt; data/bytes/fields.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/fields/#t-ByteFieldsState" title="ByteFieldsState">ByteFieldsState</a>)</code></li><li><a class="syn-name" href="#v-bytes-fields">bytes-fields</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-fields</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a>))</code></li><li><a class="syn-name" href="#v-bytes-fields-each">bytes-fields-each</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-fields-each</strong> :: forall (e: <span class="tok-constructor">Row</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; ((data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a> -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; [..e] <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code></li><li><a class="syn-name" href="#v-bytes-fields-func">bytes-fields-func</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-fields-func</strong> :: forall (e: <span class="tok-constructor">Row</span>). ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; [..e] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a>)))</code></li><li><a class="syn-name" href="#v-bytes-fields-func-each">bytes-fields-func-each</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-fields-func-each</strong> :: forall (e: <span class="tok-constructor">Row</span>). ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; ((data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a> -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; [..e] <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code></li><li><a class="syn-name" href="#v-bytes-fields-func-producer">bytes-fields-func-producer</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-fields-func-producer</strong> :: ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-Producer" title="Producer">Producer</a> data/bytes/fields.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/fields/#t-ByteFieldsState" title="ByteFieldsState">ByteFieldsState</a> data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a>)))</code></li><li><a class="syn-name" href="#v-bytes-fields-func-sequence">bytes-fields-func-sequence</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-fields-func-sequence</strong> :: forall (e: <span class="tok-constructor">Row</span>). ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; ((data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a> -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; [..e] <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code></li><li><a class="syn-name" href="#v-bytes-fields-producer">bytes-fields-producer</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-fields-producer</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-Producer" title="Producer">Producer</a> data/bytes/fields.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/fields/#t-ByteFieldsState" title="ByteFieldsState">ByteFieldsState</a> data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a>))</code></li><li><a class="syn-name" href="#v-bytes-fields-sequence">bytes-fields-sequence</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-fields-sequence</strong> :: forall (e: <span class="tok-constructor">Row</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; ((data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a> -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; [..e] <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code></li><li><a class="syn-name" href="#v-bytes-fields-start">bytes-fields-start</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bytes-fields-start</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; data/bytes/fields.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/fields/#t-ByteFieldsState" title="ByteFieldsState">ByteFieldsState</a>)</code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-ByteFieldsState">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">ByteFieldsState</strong></code><span class="doc-sig-links"><a href="#t-ByteFieldsState" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/fields/source/#L26" title="View source at line 26">Source</a></span></div>
<div class="doc-body">

Immutable explicit progress retaining a complete fixed input owner.
Reusing a state replays its scan against current aliases; it does not share a hidden mutable cursor.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-FieldsState"><code><strong class="tok-constructor">FieldsState</strong> :: (data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> -&gt; data/bytes/fields.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/fields/#t-ByteFieldsState" title="ByteFieldsState">ByteFieldsState</a>)))</code><div class="doc-child-prose">Store a sealed input view, the next byte position and whether the final field was returned.</div></li></ul></div>
</div>
</article>

# Values

<article class="doc-entry" id="v-byte-fields-next">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">byte-fields-next</strong> :: (data/bytes/fields.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/fields/#t-ByteFieldsState" title="ByteFieldsState">ByteFieldsState</a> -&gt; (data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-Step" title="Step">Step</a> data/bytes/fields.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/fields/#t-ByteFieldsState" title="ByteFieldsState">ByteFieldsState</a> data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a>))</code><span class="doc-sig-links"><a href="#v-byte-fields-next" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/fields/source/#L122" title="View source at line 122">Source</a></span></div>
<div class="doc-body">

Advance one default Unicode-whitespace field without copying its bytes.

</div>
</article>

<article class="doc-entry" id="v-byte-fields-next-with">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">byte-fields-next-with</strong> :: forall (e: <span class="tok-constructor">Row</span>). ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bytes/fields.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/fields/#t-ByteFieldsState" title="ByteFieldsState">ByteFieldsState</a> -&gt; [..e] (data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-Step" title="Step">Step</a> data/bytes/fields.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/fields/#t-ByteFieldsState" title="ByteFieldsState">ByteFieldsState</a> data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a>)))</code><span class="doc-sig-links"><a href="#v-byte-fields-next-with" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/fields/source/#L73" title="View source at line 73">Source</a></span></div>
<div class="doc-body">

Advance one field using a genuinely effectful scalar predicate and return explicit next progress.
Current input mutations remain observable. Each malformed byte is one replacement-scalar predicate call.

</div>
</article>

<article class="doc-entry" id="v-byte-view-fields">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">byte-view-fields</strong> :: (data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a>))</code><span class="doc-sig-links"><a href="#v-byte-view-fields" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/fields/source/#L142" title="View source at line 142">Source</a></span></div>
<div class="doc-body">

Split a sealed range around Unicode whitespace; discard empty leading, trailing and intermediate runs.

</div>
</article>

<article class="doc-entry" id="v-byte-view-fields-each">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">byte-view-fields-each</strong> :: forall (e: <span class="tok-constructor">Row</span>). (data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a> -&gt; ((data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a> -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; [..e] <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code><span class="doc-sig-links"><a href="#v-byte-view-fields-each" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/fields/source/#L189" title="View source at line 189">Source</a></span></div>
<div class="doc-body">

Traverse default fields with an effectful yield callback and no materialized outer list.

</div>
</article>

<article class="doc-entry" id="v-byte-view-fields-func">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">byte-view-fields-func</strong> :: forall (e: <span class="tok-constructor">Row</span>). ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a> -&gt; [..e] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a>)))</code><span class="doc-sig-links"><a href="#v-byte-view-fields-func" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/fields/source/#L150" title="View source at line 150">Source</a></span></div>
<div class="doc-body">

Eagerly collect fields using once-per-scalar left-to-right predicate calls, including all trailing delimiters.

</div>
</article>

<article class="doc-entry" id="v-byte-view-fields-func-each">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">byte-view-fields-func-each</strong> :: forall (e: <span class="tok-constructor">Row</span>). ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a> -&gt; ((data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a> -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; [..e] <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code><span class="doc-sig-links"><a href="#v-byte-view-fields-func-each" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/fields/source/#L198" title="View source at line 198">Source</a></span></div>
<div class="doc-body">

Traverse predicate fields with a shared effect row containing every predicate and yield capability.
Use explicit effect weakening wrappers when distinct callback rows need a combined row.

</div>
</article>

<article class="doc-entry" id="v-byte-view-fields-func-producer">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">byte-view-fields-func-producer</strong> :: ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a> -&gt; (data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-Producer" title="Producer">Producer</a> data/bytes/fields.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/fields/#t-ByteFieldsState" title="ByteFieldsState">ByteFieldsState</a> data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a>)))</code><span class="doc-sig-links"><a href="#v-byte-view-fields-func-producer" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/fields/source/#L167" title="View source at line 167">Source</a></span></div>
<div class="doc-body">

Adapt a pure-row predicate to the existing pure Producer abstraction.
Effectful predicates use the next-with or callback sequence operations instead.

</div>
</article>

<article class="doc-entry" id="v-byte-view-fields-func-sequence">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">byte-view-fields-func-sequence</strong> :: forall (e: <span class="tok-constructor">Row</span>). ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a> -&gt; ((data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a> -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; [..e] <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code><span class="doc-sig-links"><a href="#v-byte-view-fields-func-sequence" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/fields/source/#L216" title="View source at line 216">Source</a></span></div>
<div class="doc-body">

Capture an effectful predicate and fixed input range without invoking any callback.
Every traversal is fresh; callback state and mutable input aliases remain shared and observable.
Its row includes the intended yield capabilities too; apply explicit effect weakening before construction when needed.

</div>
</article>

<article class="doc-entry" id="v-byte-view-fields-producer">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">byte-view-fields-producer</strong> :: (data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a> -&gt; (data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-Producer" title="Producer">Producer</a> data/bytes/fields.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/fields/#t-ByteFieldsState" title="ByteFieldsState">ByteFieldsState</a> data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a>))</code><span class="doc-sig-links"><a href="#v-byte-view-fields-producer" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/fields/source/#L158" title="View source at line 158">Source</a></span></div>
<div class="doc-body">

Build a persistent default producer; fresh folds observe current input from the beginning.

</div>
</article>

<article class="doc-entry" id="v-byte-view-fields-sequence">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">byte-view-fields-sequence</strong> :: forall (e: <span class="tok-constructor">Row</span>). (data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a> -&gt; ((data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a> -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; [..e] <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code><span class="doc-sig-links"><a href="#v-byte-view-fields-sequence" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/fields/source/#L206" title="View source at line 206">Source</a></span></div>
<div class="doc-body">

Construct a reusable default sequence without scanning; each invocation starts at the beginning.

</div>
</article>

<article class="doc-entry" id="v-byte-view-fields-start">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">byte-view-fields-start</strong> :: (data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a> -&gt; data/bytes/fields.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/fields/#t-ByteFieldsState" title="ByteFieldsState">ByteFieldsState</a>)</code><span class="doc-sig-links"><a href="#v-byte-view-fields-start" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/fields/source/#L31" title="View source at line 31">Source</a></span></div>
<div class="doc-body">

Start independent explicit progress without reading input contents or invoking callbacks.

</div>
</article>

<article class="doc-entry" id="v-bytes-fields">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-fields</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a>))</code><span class="doc-sig-links"><a href="#v-bytes-fields" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/fields/source/#L146" title="View source at line 146">Source</a></span></div>
<div class="doc-body">

Split complete raw bytes around Unicode whitespace into retained mutable aliases.

</div>
</article>

<article class="doc-entry" id="v-bytes-fields-each">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-fields-each</strong> :: forall (e: <span class="tok-constructor">Row</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; ((data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a> -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; [..e] <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code><span class="doc-sig-links"><a href="#v-bytes-fields-each" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/fields/source/#L193" title="View source at line 193">Source</a></span></div>
<div class="doc-body">

Traverse complete-buffer default fields while preserving yield effects and early stop.

</div>
</article>

<article class="doc-entry" id="v-bytes-fields-func">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-fields-func</strong> :: forall (e: <span class="tok-constructor">Row</span>). ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; [..e] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a>)))</code><span class="doc-sig-links"><a href="#v-bytes-fields-func" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/fields/source/#L154" title="View source at line 154">Source</a></span></div>
<div class="doc-body">

Eagerly collect complete-buffer aliases while preserving the predicate's effects.

</div>
</article>

<article class="doc-entry" id="v-bytes-fields-func-each">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-fields-func-each</strong> :: forall (e: <span class="tok-constructor">Row</span>). ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; ((data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a> -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; [..e] <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code><span class="doc-sig-links"><a href="#v-bytes-fields-func-each" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/fields/source/#L202" title="View source at line 202">Source</a></span></div>
<div class="doc-body">

Traverse complete-buffer predicate fields without restricting either callback to a pure or IO-only row.

</div>
</article>

<article class="doc-entry" id="v-bytes-fields-func-producer">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-fields-func-producer</strong> :: ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-Producer" title="Producer">Producer</a> data/bytes/fields.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/fields/#t-ByteFieldsState" title="ByteFieldsState">ByteFieldsState</a> data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a>)))</code><span class="doc-sig-links"><a href="#v-bytes-fields-func-producer" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/fields/source/#L171" title="View source at line 171">Source</a></span></div>
<div class="doc-body">

Build the pure-row predicate Producer convenience adapter over complete raw bytes.

</div>
</article>

<article class="doc-entry" id="v-bytes-fields-func-sequence">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-fields-func-sequence</strong> :: forall (e: <span class="tok-constructor">Row</span>). ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; ((data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a> -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; [..e] <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code><span class="doc-sig-links"><a href="#v-bytes-fields-func-sequence" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/fields/source/#L220" title="View source at line 220">Source</a></span></div>
<div class="doc-body">

Construct a reusable predicate/yield sequence over a retained complete byte buffer.

</div>
</article>

<article class="doc-entry" id="v-bytes-fields-producer">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-fields-producer</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-Producer" title="Producer">Producer</a> data/bytes/fields.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/fields/#t-ByteFieldsState" title="ByteFieldsState">ByteFieldsState</a> data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a>))</code><span class="doc-sig-links"><a href="#v-bytes-fields-producer" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/fields/source/#L162" title="View source at line 162">Source</a></span></div>
<div class="doc-body">

Build a persistent default producer over a complete buffer without copying it.

</div>
</article>

<article class="doc-entry" id="v-bytes-fields-sequence">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-fields-sequence</strong> :: forall (e: <span class="tok-constructor">Row</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; ((data/bytes/view.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/view/#t-ByteView" title="ByteView">ByteView</a> -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; [..e] <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code><span class="doc-sig-links"><a href="#v-bytes-fields-sequence" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/fields/source/#L210" title="View source at line 210">Source</a></span></div>
<div class="doc-body">

Retain complete raw bytes in a reusable effectful-yield sequence factory.

</div>
</article>

<article class="doc-entry" id="v-bytes-fields-start">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bytes-fields-start</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; data/bytes/fields.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/fields/#t-ByteFieldsState" title="ByteFieldsState">ByteFieldsState</a>)</code><span class="doc-sig-links"><a href="#v-bytes-fields-start" title="Permalink">#</a><a href="/packages/stdlib/data/bytes/fields/source/#L35" title="View source at line 35">Source</a></span></div>
<div class="doc-body">

Retain a whole fixed buffer in fresh explicit progress without copying it.

</div>
</article>
