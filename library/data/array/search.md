# data/array/search

Immutable array comparison, indexed lookups, binary search and sortedness with explicit callback policies.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import data/array/search</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/data/array/search/source/">View source</a><a href="/packages/search/?q=%2Bdata/array/search">Search module</a><a href="/reference-sources/data/array/search.cinch" download="data/array/search.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [data/array](data/array.md), [data/bool](data/bool.md), [data/bytes](data/bytes.md), [data/compare](data/compare.md), [data/list](data/list.md), [data/machine](data/machine.md), [data/nat](data/nat.md), [data/option](data/option.md), [data/ordering](data/ordering.md), [data/search](data/search.md), [data/wide](data/wide.md), [relation/eq](relation/eq.md).

<details class="doc-notes"><summary>Module notes</summary>

Comparison, binary search, Eytzinger static search indices, and 16-way cache-line S-Trees. Linear searches stop at the first match. Binary, Eytzinger, and S-Tree searches return the first equivalent element or its insertion position (lower bound). Static search indices construct their contiguous byte layouts strictly through %1-linear ownership.

</details>

<details class="doc-synopsis"><summary>Synopsis (22 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-EytzingerIndex">EytzingerIndex</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">EytzingerIndex</strong> <span class="tok-variable">a</span></code></li><li><a class="syn-name" href="#t-STreeI64">STreeI64</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">STreeI64</strong></code></li><li><a class="syn-name" href="#v-array-binary-search">array-binary-search</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">array-binary-search</strong> :: forall (a: <span class="tok-constructor">Type</span>). (ordered: data/compare.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/compare/#c-Compare" title="Compare">Compare</a> a) =&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; (a -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>, <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)))</code></li><li><a class="syn-name" href="#v-array-binary-search-by">array-binary-search-by</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">array-binary-search-by</strong> :: forall (e: <span class="tok-constructor">Row</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((a -&gt; (b -&gt; [..e] data/ordering.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/ordering/" title="Ordering">Ordering</a>)) -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; (b -&gt; [..e] (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>, <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))))</code></li><li><a class="syn-name" href="#v-array-compare">array-compare</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">array-compare</strong> :: forall (a: <span class="tok-constructor">Type</span>). (ordered: data/compare.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/compare/#c-Compare" title="Compare">Compare</a> a) =&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; data/ordering.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/ordering/" title="Ordering">Ordering</a>))</code></li><li><a class="syn-name" href="#v-array-compare-by">array-compare-by</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">array-compare-by</strong> :: forall (e: <span class="tok-constructor">Row</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((a -&gt; (b -&gt; [..e] data/ordering.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/ordering/" title="Ordering">Ordering</a>)) -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> b) -&gt; [..e] data/ordering.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/ordering/" title="Ordering">Ordering</a>)))</code></li><li><a class="syn-name" href="#v-array-contains">array-contains</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">array-contains</strong> :: forall (a: <span class="tok-constructor">Type</span>). (equal: relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> a) =&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; (a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code></li><li><a class="syn-name" href="#v-array-contains-by">array-contains-by</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">array-contains-by</strong> :: forall (e: <span class="tok-constructor">Row</span>) (a: <span class="tok-constructor">Type</span>). ((a -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code></li><li><a class="syn-name" href="#v-array-equal">array-equal</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">array-equal</strong> :: forall (a: <span class="tok-constructor">Type</span>). (equal: relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> a) =&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code></li><li><a class="syn-name" href="#v-array-equal-by">array-equal-by</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">array-equal-by</strong> :: forall (e: <span class="tok-constructor">Row</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((a -&gt; (b -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)) -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> b) -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)))</code></li><li><a class="syn-name" href="#v-array-eytzinger-from-sorted">array-eytzinger-from-sorted</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">array-eytzinger-from-sorted</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; (data/array/search.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/search/#t-EytzingerIndex" title="EytzingerIndex">EytzingerIndex</a> a))</code></li><li><a class="syn-name" href="#v-array-eytzinger-lower-bound-by">array-eytzinger-lower-bound-by</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">array-eytzinger-lower-bound-by</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((a -&gt; (b -&gt; data/ordering.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/ordering/" title="Ordering">Ordering</a>)) -&gt; ((data/array/search.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/search/#t-EytzingerIndex" title="EytzingerIndex">EytzingerIndex</a> a) -&gt; (b -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)))</code></li><li><a class="syn-name" href="#v-array-eytzinger-search">array-eytzinger-search</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">array-eytzinger-search</strong> :: forall (a: <span class="tok-constructor">Type</span>). (ordered: data/compare.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/compare/#c-Compare" title="Compare">Compare</a> a) =&gt; ((data/array/search.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/search/#t-EytzingerIndex" title="EytzingerIndex">EytzingerIndex</a> a) -&gt; (a -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>, <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)))</code></li><li><a class="syn-name" href="#v-array-eytzinger-search-by">array-eytzinger-search-by</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">array-eytzinger-search-by</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((a -&gt; (b -&gt; data/ordering.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/ordering/" title="Ordering">Ordering</a>)) -&gt; ((data/array/search.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/search/#t-EytzingerIndex" title="EytzingerIndex">EytzingerIndex</a> a) -&gt; (b -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>, <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))))</code></li><li><a class="syn-name" href="#v-array-index">array-index</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">array-index</strong> :: forall (a: <span class="tok-constructor">Type</span>). (equal: relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> a) =&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; (a -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)))</code></li><li><a class="syn-name" href="#v-array-index-by">array-index-by</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">array-index-by</strong> :: forall (e: <span class="tok-constructor">Row</span>) (a: <span class="tok-constructor">Type</span>). ((a -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; [..e] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)))</code></li><li><a class="syn-name" href="#v-array-is-sorted">array-is-sorted</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">array-is-sorted</strong> :: forall (a: <span class="tok-constructor">Type</span>). (ordered: data/compare.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/compare/#c-Compare" title="Compare">Compare</a> a) =&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)</code></li><li><a class="syn-name" href="#v-array-is-sorted-by">array-is-sorted-by</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">array-is-sorted-by</strong> :: forall (e: <span class="tok-constructor">Row</span>) (a: <span class="tok-constructor">Type</span>). ((a -&gt; (a -&gt; [..e] data/ordering.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/ordering/" title="Ordering">Ordering</a>)) -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code></li><li><a class="syn-name" href="#v-stree-i64-contains">stree-i64-contains</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">stree-i64-contains</strong> :: (data/array/search.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/search/#t-STreeI64" title="STreeI64">STreeI64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code></li><li><a class="syn-name" href="#v-stree-i64-from-sorted">stree-i64-from-sorted</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">stree-i64-from-sorted</strong> :: ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>) -&gt; data/array/search.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/search/#t-STreeI64" title="STreeI64">STreeI64</a>)</code></li><li><a class="syn-name" href="#v-stree-i64-length">stree-i64-length</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">stree-i64-length</strong> :: (data/array/search.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/search/#t-STreeI64" title="STreeI64">STreeI64</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)</code></li><li><a class="syn-name" href="#v-stree-i64-lower-bound">stree-i64-lower-bound</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">stree-i64-lower-bound</strong> :: (data/array/search.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/search/#t-STreeI64" title="STreeI64">STreeI64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>))</code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-EytzingerIndex">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">EytzingerIndex</strong> <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#t-EytzingerIndex" title="Permalink">#</a><a href="/packages/stdlib/data/array/search/source/#L180" title="View source at line 180">Source</a></span></div>
<div class="doc-body">

Static cache-friendly 1-indexed BFS (Eytzinger) search index over sorted elements.
Top tree levels remain L1-resident; lower-bound queries run branchlessly and recover
exact original sorted indices via trailing-ones extraction.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-EytzIndex"><code><strong class="tok-constructor">EytzIndex</strong> :: forall a. (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; data/array/search.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/search/#t-EytzingerIndex" title="EytzingerIndex">EytzingerIndex</a> a)))</code><div class="doc-child-prose">1-indexed BFS element array (length n+1 when n&gt;0), packed I64 original-index map, and length n.</div></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-STreeI64">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">STreeI64</strong></code><span class="doc-sig-links"><a href="#t-STreeI64" title="Permalink">#</a><a href="/packages/stdlib/data/array/search/source/#L275" title="View source at line 275">Source</a></span></div>
<div class="doc-body">

Cache-line-aligned 16-way static B+ search tree (S-Tree) for sorted `I64` keys.
Each node packs 16 sorted `I64` keys into one 128-byte block inside a single contiguous
`Bytes` buffer built linearly (`%1`). Lower-bound queries descend root-to-leaf in
`ceil(log_16(N))` branchless 16-key block scans with no index indirection table.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-STree"><code><strong class="tok-constructor">STree</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; data/array/search.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/search/#t-STreeI64" title="STreeI64">STreeI64</a>)))))))))))</code><div class="doc-child-prose">Backing buffer, element count, height (0..8), root child-block count, and level byte offsets o1..o7 (o0 is 0).</div></li></ul></div>
</div>
</article>

# Values

<article class="doc-entry" id="v-array-binary-search">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">array-binary-search</strong> :: forall (a: <span class="tok-constructor">Type</span>). (ordered: data/compare.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/compare/#c-Compare" title="Compare">Compare</a> a) =&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; (a -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>, <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)))</code><span class="doc-sig-links"><a href="#v-array-binary-search" title="Permalink">#</a><a href="/packages/stdlib/data/array/search/source/#L101" title="View source at line 101">Source</a></span></div>
<div class="doc-body">

Find the first equivalent value or its insertion position using Compare.

</div>
</article>

<article class="doc-entry" id="v-array-binary-search-by">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">array-binary-search-by</strong> :: forall (e: <span class="tok-constructor">Row</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((a -&gt; (b -&gt; [..e] data/ordering.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/ordering/" title="Ordering">Ordering</a>)) -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; (b -&gt; [..e] (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>, <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))))</code><span class="doc-sig-links"><a href="#v-array-binary-search-by" title="Permalink">#</a><a href="/packages/stdlib/data/array/search/source/#L83" title="View source at line 83">Source</a></span></div>
<div class="doc-body">

Find a key in ascending order. The callback compares an array element
with the key, allowing a different key type. Duplicate keys return the first index.

</div>
</article>

<article class="doc-entry" id="v-array-compare">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">array-compare</strong> :: forall (a: <span class="tok-constructor">Type</span>). (ordered: data/compare.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/compare/#c-Compare" title="Compare">Compare</a> a) =&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; data/ordering.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/ordering/" title="Ordering">Ordering</a>))</code><span class="doc-sig-links"><a href="#v-array-compare" title="Permalink">#</a><a href="/packages/stdlib/data/array/search/source/#L78" title="View source at line 78">Source</a></span></div>
<div class="doc-body">

Lexicographic comparison using the element Compare instance.

</div>
</article>

<article class="doc-entry" id="v-array-compare-by">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">array-compare-by</strong> :: forall (e: <span class="tok-constructor">Row</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((a -&gt; (b -&gt; [..e] data/ordering.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/ordering/" title="Ordering">Ordering</a>)) -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> b) -&gt; [..e] data/ordering.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/ordering/" title="Ordering">Ordering</a>)))</code><span class="doc-sig-links"><a href="#v-array-compare-by" title="Permalink">#</a><a href="/packages/stdlib/data/array/search/source/#L64" title="View source at line 64">Source</a></span></div>
<div class="doc-body">

Lexicographically compare arrays, putting a proper prefix before the longer array.

</div>
</article>

<article class="doc-entry" id="v-array-contains">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">array-contains</strong> :: forall (a: <span class="tok-constructor">Type</span>). (equal: relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> a) =&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; (a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code><span class="doc-sig-links"><a href="#v-array-contains" title="Permalink">#</a><a href="/packages/stdlib/data/array/search/source/#L44" title="View source at line 44">Source</a></span></div>
<div class="doc-body">

Whether an element equals the requested value.

</div>
</article>

<article class="doc-entry" id="v-array-contains-by">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">array-contains-by</strong> :: forall (e: <span class="tok-constructor">Row</span>) (a: <span class="tok-constructor">Type</span>). ((a -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code><span class="doc-sig-links"><a href="#v-array-contains-by" title="Permalink">#</a><a href="/packages/stdlib/data/array/search/source/#L40" title="View source at line 40">Source</a></span></div>
<div class="doc-body">

Whether an element satisfies the predicate.

</div>
</article>

<article class="doc-entry" id="v-array-equal">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">array-equal</strong> :: forall (a: <span class="tok-constructor">Type</span>). (equal: relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> a) =&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code><span class="doc-sig-links"><a href="#v-array-equal" title="Permalink">#</a><a href="/packages/stdlib/data/array/search/source/#L60" title="View source at line 60">Source</a></span></div>
<div class="doc-body">

Compare corresponding elements using their equality instance.

</div>
</article>

<article class="doc-entry" id="v-array-equal-by">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">array-equal-by</strong> :: forall (e: <span class="tok-constructor">Row</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((a -&gt; (b -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)) -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> b) -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)))</code><span class="doc-sig-links"><a href="#v-array-equal-by" title="Permalink">#</a><a href="/packages/stdlib/data/array/search/source/#L49" title="View source at line 49">Source</a></span></div>
<div class="doc-body">

Compare lengths before calling the element equality predicate. An unequal
pair ends comparison immediately. The two element types may differ.

</div>
</article>

<article class="doc-entry" id="v-array-eytzinger-from-sorted">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">array-eytzinger-from-sorted</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; (data/array/search.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/search/#t-EytzingerIndex" title="EytzingerIndex">EytzingerIndex</a> a))</code><span class="doc-sig-links"><a href="#v-array-eytzinger-from-sorted" title="Permalink">#</a><a href="/packages/stdlib/data/array/search/source/#L193" title="View source at line 193">Source</a></span></div>
<div class="doc-body">

Build an Eytzinger BFS search index from a sorted array in O(n) time and O(log n) stack.

</div>
</article>

<article class="doc-entry" id="v-array-eytzinger-lower-bound-by">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">array-eytzinger-lower-bound-by</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((a -&gt; (b -&gt; data/ordering.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/ordering/" title="Ordering">Ordering</a>)) -&gt; ((data/array/search.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/search/#t-EytzingerIndex" title="EytzingerIndex">EytzingerIndex</a> a) -&gt; (b -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)))</code><span class="doc-sig-links"><a href="#v-array-eytzinger-lower-bound-by" title="Permalink">#</a><a href="/packages/stdlib/data/array/search/source/#L244" title="View source at line 244">Source</a></span></div>
<div class="doc-body">

Return the lower-bound index (first element >= key, or length) in original sorted order.

</div>
</article>

<article class="doc-entry" id="v-array-eytzinger-search">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">array-eytzinger-search</strong> :: forall (a: <span class="tok-constructor">Type</span>). (ordered: data/compare.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/compare/#c-Compare" title="Compare">Compare</a> a) =&gt; ((data/array/search.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/search/#t-EytzingerIndex" title="EytzingerIndex">EytzingerIndex</a> a) -&gt; (a -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>, <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)))</code><span class="doc-sig-links"><a href="#v-array-eytzinger-search" title="Permalink">#</a><a href="/packages/stdlib/data/array/search/source/#L264" title="View source at line 264">Source</a></span></div>
<div class="doc-body">

Search an Eytzinger index using the element Compare instance.

</div>
</article>

<article class="doc-entry" id="v-array-eytzinger-search-by">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">array-eytzinger-search-by</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((a -&gt; (b -&gt; data/ordering.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/ordering/" title="Ordering">Ordering</a>)) -&gt; ((data/array/search.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/search/#t-EytzingerIndex" title="EytzingerIndex">EytzingerIndex</a> a) -&gt; (b -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>, <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))))</code><span class="doc-sig-links"><a href="#v-array-eytzinger-search-by" title="Permalink">#</a><a href="/packages/stdlib/data/array/search/source/#L252" title="View source at line 252">Source</a></span></div>
<div class="doc-body">

Search an Eytzinger index returning `(index, found)` matching `array-binary-search-by`.

</div>
</article>

<article class="doc-entry" id="v-array-index">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">array-index</strong> :: forall (a: <span class="tok-constructor">Type</span>). (equal: relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> a) =&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; (a -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)))</code><span class="doc-sig-links"><a href="#v-array-index" title="Permalink">#</a><a href="/packages/stdlib/data/array/search/source/#L36" title="View source at line 36">Source</a></span></div>
<div class="doc-body">

Locate the first element equal to the requested value.

</div>
</article>

<article class="doc-entry" id="v-array-index-by">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">array-index-by</strong> :: forall (e: <span class="tok-constructor">Row</span>) (a: <span class="tok-constructor">Type</span>). ((a -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; [..e] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)))</code><span class="doc-sig-links"><a href="#v-array-index-by" title="Permalink">#</a><a href="/packages/stdlib/data/array/search/source/#L26" title="View source at line 26">Source</a></span></div>
<div class="doc-body">

Locate the first element satisfying a predicate, visiting elements in order.

</div>
</article>

<article class="doc-entry" id="v-array-is-sorted">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">array-is-sorted</strong> :: forall (a: <span class="tok-constructor">Type</span>). (ordered: data/compare.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/compare/#c-Compare" title="Compare">Compare</a> a) =&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)</code><span class="doc-sig-links"><a href="#v-array-is-sorted" title="Permalink">#</a><a href="/packages/stdlib/data/array/search/source/#L119" title="View source at line 119">Source</a></span></div>
<div class="doc-body">

Test nondecreasing order using Compare, including its floating NaN policy.

</div>
</article>

<article class="doc-entry" id="v-array-is-sorted-by">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">array-is-sorted-by</strong> :: forall (e: <span class="tok-constructor">Row</span>) (a: <span class="tok-constructor">Type</span>). ((a -&gt; (a -&gt; [..e] data/ordering.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/ordering/" title="Ordering">Ordering</a>)) -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code><span class="doc-sig-links"><a href="#v-array-is-sorted-by" title="Permalink">#</a><a href="/packages/stdlib/data/array/search/source/#L105" title="View source at line 105">Source</a></span></div>
<div class="doc-body">

Test whether the array is in nondecreasing order, stopping at the first inversion.

</div>
</article>

<article class="doc-entry" id="v-stree-i64-contains">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">stree-i64-contains</strong> :: (data/array/search.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/search/#t-STreeI64" title="STreeI64">STreeI64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code><span class="doc-sig-links"><a href="#v-stree-i64-contains" title="Permalink">#</a><a href="/packages/stdlib/data/array/search/source/#L481" title="View source at line 481">Source</a></span></div>
<div class="doc-body">

Test whether `key` is present in an `STreeI64`.

</div>
</article>

<article class="doc-entry" id="v-stree-i64-from-sorted">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">stree-i64-from-sorted</strong> :: ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>) -&gt; data/array/search.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/search/#t-STreeI64" title="STreeI64">STreeI64</a>)</code><span class="doc-sig-links"><a href="#v-stree-i64-from-sorted" title="Permalink">#</a><a href="/packages/stdlib/data/array/search/source/#L289" title="View source at line 289">Source</a></span></div>
<div class="doc-body">

Build a 16-way cache-line S-Tree from a sorted `Array I64` using `%1`-linear buffer fills.

</div>
</article>

<article class="doc-entry" id="v-stree-i64-length">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">stree-i64-length</strong> :: (data/array/search.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/search/#t-STreeI64" title="STreeI64">STreeI64</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)</code><span class="doc-sig-links"><a href="#v-stree-i64-length" title="Permalink">#</a><a href="/packages/stdlib/data/array/search/source/#L280" title="View source at line 280">Source</a></span></div>
<div class="doc-body">

Number of elements stored in an `STreeI64`.

</div>
</article>

<article class="doc-entry" id="v-stree-i64-lower-bound">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">stree-i64-lower-bound</strong> :: (data/array/search.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/search/#t-STreeI64" title="STreeI64">STreeI64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>))</code><span class="doc-sig-links"><a href="#v-stree-i64-lower-bound" title="Permalink">#</a><a href="/packages/stdlib/data/array/search/source/#L476" title="View source at line 476">Source</a></span></div>
<div class="doc-body">

Return the lower-bound index (first index with value >= key, or length) in an `STreeI64`.

</div>
</article>
