# data/from-list

The opt-in collection-literal vocabulary used to interpret [elements] at the expected container type.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import data/from-list</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/data/from-list/source/">View source</a><a href="/packages/search/?q=%2Bdata/from-list">Search module</a><a href="/reference-sources/data/from-list.cinch" download="data/from-list.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [data/core](data/core.md).

<details class="doc-notes"><summary>Module notes</summary>

Data.FromList: the collection-literal construction class.

`[a, b, c]` desugars to `from-list` at the expected type's
`FromList c e` instance; unconstrained it defaults to `List`
(surface grammar local amendments section 10). Instances opt in per
container and live with their type (Data.List, Data.Bytes,
Data.Set).

import data/core
export FromList, from-list


Collection literals (surface grammar local amendments, section 10):
`[a, b, c]` desugars to `from-list` at the expected type's `FromList
c e` instance and `{k => v}` to `from-map` over a `List (k, v)` of
pairs at the expected type's `FromMap m k v` instance; unconstrained
they default to `List` and `Map`. Instances opt in per container.
signature FromList c e
  from-list: List e -> c

</details>

<details class="doc-synopsis" open><summary>Synopsis (2 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#c-FromList">FromList</a><code class="syn-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">FromList</strong> <span class="tok-variable">c</span> <span class="tok-variable">e</span></code></li><li class="syn-sub"><a class="syn-name" href="#m-FromList-from-list">from-list</a><code class="syn-sig"><strong class="tok-variable">from-list</strong> :: forall (c: <span class="tok-constructor">Type</span>) (e: <span class="tok-constructor">Type</span>). (dict: data/from-list.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/from-list/#c-FromList" title="FromList">FromList</a> c e) =&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> e) -&gt; c)</code></li></ul>
</details>

# Signatures

<article class="doc-entry" id="c-FromList">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">FromList</strong> <span class="tok-variable">c</span> <span class="tok-variable">e</span></code><span class="doc-sig-links"><a href="#c-FromList" title="Permalink">#</a><a href="/packages/stdlib/data/from-list/source/#L18" title="View source at line 18">Source</a></span></div>
<div class="doc-body">

Collection literals (surface grammar local amendments, section 10):
`[a, b, c]` desugars to `from-list` at the expected type's `FromList
c e` instance and `{k => v}` to `from-map` over a `List (k, v)` of
pairs at the expected type's `FromMap m k v` instance; unconstrained
they default to `List` and `Map`. Instances opt in per container.

<div class="doc-children"><h4>Methods</h4><ul><li id="m-FromList-from-list"><div class="doc-method-row"><code><strong class="tok-variable">from-list</strong> :: forall (c: <span class="tok-constructor">Type</span>) (e: <span class="tok-constructor">Type</span>). (dict: data/from-list.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/from-list/#c-FromList" title="FromList">FromList</a> c e) =&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> e) -&gt; c)</code><span class="doc-sig-links"><a href="#m-FromList-from-list" title="Permalink">#</a><a href="/packages/stdlib/data/from-list/source/#L19">Source</a></span></div></li></ul></div>
<details class="doc-instances"><summary>Instances (4)</summary><ul><li><code>data/from-list.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/from-list/#c-FromList" title="FromList">FromList</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) a</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/array/#instances">data/array</a></span></li><li><code>data/from-list.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/from-list/#c-FromList" title="FromList">FromList</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/bytes/#instances">data/bytes</a></span></li><li><code>data/from-list.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/from-list/#c-FromList" title="FromList">FromList</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> e) e</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/list/#instances">data/list</a></span></li><li><code>data/from-list.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/from-list/#c-FromList" title="FromList">FromList</a> (data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a) a</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/set/#instances">data/set</a></span></li></ul></details>
</div>
</article>
