# data/columnar

Columnar leaves over typed arrays, zipped into nested pairs that share their buffers. A length mismatch is None.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import data/columnar</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/data/columnar/source/">View source</a><a href="/packages/search/?q=%2Bdata/columnar">Search module</a><a href="/reference-sources/data/columnar.cinch" download="data/columnar.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [data/array](data/array.md), [data/core](data/core.md).

<details class="doc-notes"><summary>Module notes</summary>

A leaf is one typed array. Zip composes any number of heterogeneous
columns as nested pairs, sharing their buffers. Length mismatch is None.
import data/core
import data/array

export columnar-column, columnar-zip, columnar-rows, columnar-columns, columnar-get
foreign import ccall "cinch.runtime.columnarColumn" columnar-column: forall a. Array a -> Columnar a
foreign import ccall "cinch.runtime.columnarZip" columnar-zip: forall a b. Columnar a -> Columnar b -> Option (Columnar (a, b))
foreign import ccall "cinch.runtime.columnarRows" columnar-rows: forall a. Columnar a -> Nat
foreign import ccall "cinch.runtime.columnarColumns" columnar-columns: forall a. Columnar a -> Nat
foreign import ccall "cinch.runtime.columnarGet" columnar-get: forall a. Columnar a -> Nat -> Option a

export columnar-left, columnar-right, columnar-array
foreign import ccall "cinch.runtime.columnarLeft" columnar-left: forall a b. Columnar (a, b) -> Option (Columnar a)
foreign import ccall "cinch.runtime.columnarRight" columnar-right: forall a b. Columnar (a, b) -> Option (Columnar b)
foreign import ccall "cinch.runtime.columnarArray" columnar-array: forall a. Columnar a -> Option (Array a)

</details>

<details class="doc-synopsis" open><summary>Synopsis (8 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#v-columnar-array">columnar-array</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">columnar-array</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((<span class="tok-constructor">Columnar</span> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a)))</code></li><li><a class="syn-name" href="#v-columnar-column">columnar-column</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">columnar-column</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; (<span class="tok-constructor">Columnar</span> a))</code></li><li><a class="syn-name" href="#v-columnar-columns">columnar-columns</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">columnar-columns</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((<span class="tok-constructor">Columnar</span> a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)</code></li><li><a class="syn-name" href="#v-columnar-get">columnar-get</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">columnar-get</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((<span class="tok-constructor">Columnar</span> a) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)))</code></li><li><a class="syn-name" href="#v-columnar-left">columnar-left</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">columnar-left</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((<span class="tok-constructor">Columnar</span> (a, b)) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (<span class="tok-constructor">Columnar</span> a)))</code></li><li><a class="syn-name" href="#v-columnar-right">columnar-right</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">columnar-right</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((<span class="tok-constructor">Columnar</span> (a, b)) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (<span class="tok-constructor">Columnar</span> b)))</code></li><li><a class="syn-name" href="#v-columnar-rows">columnar-rows</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">columnar-rows</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((<span class="tok-constructor">Columnar</span> a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)</code></li><li><a class="syn-name" href="#v-columnar-zip">columnar-zip</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">columnar-zip</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((<span class="tok-constructor">Columnar</span> a) -&gt; ((<span class="tok-constructor">Columnar</span> b) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (<span class="tok-constructor">Columnar</span> (a, b)))))</code></li></ul>
</details>

# Values

<article class="doc-entry" id="v-columnar-array">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">columnar-array</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((<span class="tok-constructor">Columnar</span> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a)))</code><span class="doc-sig-links"><a href="#v-columnar-array" title="Permalink">#</a><a href="/packages/stdlib/data/columnar/source/#L16" title="View source at line 16">Source</a></span></div>
</article>

<article class="doc-entry" id="v-columnar-column">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">columnar-column</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; (<span class="tok-constructor">Columnar</span> a))</code><span class="doc-sig-links"><a href="#v-columnar-column" title="Permalink">#</a><a href="/packages/stdlib/data/columnar/source/#L7" title="View source at line 7">Source</a></span></div>
</article>

<article class="doc-entry" id="v-columnar-columns">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">columnar-columns</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((<span class="tok-constructor">Columnar</span> a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)</code><span class="doc-sig-links"><a href="#v-columnar-columns" title="Permalink">#</a><a href="/packages/stdlib/data/columnar/source/#L10" title="View source at line 10">Source</a></span></div>
</article>

<article class="doc-entry" id="v-columnar-get">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">columnar-get</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((<span class="tok-constructor">Columnar</span> a) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)))</code><span class="doc-sig-links"><a href="#v-columnar-get" title="Permalink">#</a><a href="/packages/stdlib/data/columnar/source/#L11" title="View source at line 11">Source</a></span></div>
</article>

<article class="doc-entry" id="v-columnar-left">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">columnar-left</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((<span class="tok-constructor">Columnar</span> (a, b)) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (<span class="tok-constructor">Columnar</span> a)))</code><span class="doc-sig-links"><a href="#v-columnar-left" title="Permalink">#</a><a href="/packages/stdlib/data/columnar/source/#L14" title="View source at line 14">Source</a></span></div>
</article>

<article class="doc-entry" id="v-columnar-right">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">columnar-right</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((<span class="tok-constructor">Columnar</span> (a, b)) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (<span class="tok-constructor">Columnar</span> b)))</code><span class="doc-sig-links"><a href="#v-columnar-right" title="Permalink">#</a><a href="/packages/stdlib/data/columnar/source/#L15" title="View source at line 15">Source</a></span></div>
</article>

<article class="doc-entry" id="v-columnar-rows">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">columnar-rows</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((<span class="tok-constructor">Columnar</span> a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)</code><span class="doc-sig-links"><a href="#v-columnar-rows" title="Permalink">#</a><a href="/packages/stdlib/data/columnar/source/#L9" title="View source at line 9">Source</a></span></div>
</article>

<article class="doc-entry" id="v-columnar-zip">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">columnar-zip</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((<span class="tok-constructor">Columnar</span> a) -&gt; ((<span class="tok-constructor">Columnar</span> b) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (<span class="tok-constructor">Columnar</span> (a, b)))))</code><span class="doc-sig-links"><a href="#v-columnar-zip" title="Permalink">#</a><a href="/packages/stdlib/data/columnar/source/#L8" title="View source at line 8">Source</a></span></div>
</article>
