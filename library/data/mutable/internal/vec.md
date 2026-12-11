# data/mutable/internal/vec

Internal storage header shared between `data/mutable/vec` and `data/array-list`'s zero-copy scoped `with-mut`.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import data/mutable/internal/vec</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/data/mutable/internal/vec/source/">View source</a><a href="/packages/search/?q=%2Bdata/mutable/internal/vec">Search module</a><a href="/reference-sources/data/mutable/internal/vec.cinch" download="data/mutable/internal/vec.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [data/machine](data/machine.md).

<details class="doc-notes"><summary>Module notes</summary>

Data.Mutable.Internal.Vec: internal storage header shared between
`Data.Mutable.Vec` and `Data.ArrayList`'s zero-copy scoped `with-mut`.
External callers should import `Data.Mutable.Vec`, which exports `Vec`
abstractly without exposing `MkVec`.

import data/machine

export Vec, MkVec

The header: one raw word (the length) and one cell holding the
current storage, replaced when the vector reallocates.
data Vec (r: Region) a
  | MkVec: Array U64 -> Array (Array a) -> Vec r a

</details>

<details class="doc-synopsis" open><summary>Synopsis (1 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-Vec">Vec</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Vec</strong> (<span class="tok-variable">r</span> :: <span class="tok-constructor">Region</span>) <span class="tok-variable">a</span></code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-Vec">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Vec</strong> (<span class="tok-variable">r</span> :: <span class="tok-constructor">Region</span>) <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#t-Vec" title="Permalink">#</a><a href="/packages/stdlib/data/mutable/internal/vec/source/#L12" title="View source at line 12">Source</a></span></div>
<div class="doc-body">

The header: one raw word (the length) and one cell holding the
current storage, replaced when the vector reallocates.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-MkVec"><code><strong class="tok-constructor">MkVec</strong> :: forall r a. (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; data/mutable/internal/vec.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/mutable/internal/vec/#t-Vec" title="Vec">Vec</a> r a))</code></li></ul></div>
</div>
</article>
