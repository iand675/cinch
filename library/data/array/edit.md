# data/array/edit

Checked immutable array range edits, predicate deletion, adjacent compaction, reversal and concatenation.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import data/array/edit</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/data/array/edit/source/">View source</a><a href="/packages/search/?q=%2Bdata/array/edit">Search module</a><a href="/reference-sources/data/array/edit.cinch" download="data/array/edit.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [data/array](data/array.md), [data/list](data/list.md), [data/nat](data/nat.md), [data/option](data/option.md), [relation/eq](relation/eq.md).

<details class="doc-notes"><summary>Module notes</summary>

Persistent edits over immutable arrays. Half-open ranges are checked before constructing a result, and the original arrays remain usable.

</details>

<details class="doc-synopsis" open><summary>Synopsis (9 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#v-array-compact">array-compact</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">array-compact</strong> :: forall (a: <span class="tok-constructor">Type</span>). (equal: relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> a) =&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a))</code></li><li><a class="syn-name" href="#v-array-compact-by">array-compact-by</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">array-compact-by</strong> :: forall (e: <span class="tok-constructor">Row</span>) (a: <span class="tok-constructor">Type</span>). ((a -&gt; (a -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)) -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; [..e] (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a)))</code></li><li><a class="syn-name" href="#v-array-concat">array-concat</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">array-concat</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a)) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a))</code></li><li><a class="syn-name" href="#v-array-delete-by">array-delete-by</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">array-delete-by</strong> :: forall (e: <span class="tok-constructor">Row</span>) (a: <span class="tok-constructor">Type</span>). ((a -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; [..e] (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a)))</code></li><li><a class="syn-name" href="#v-array-delete-range">array-delete-range</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">array-delete-range</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a)))))</code></li><li><a class="syn-name" href="#v-array-insert">array-insert</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">array-insert</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a)))))</code></li><li><a class="syn-name" href="#v-array-replace-range">array-replace-range</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">array-replace-range</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a))))))</code></li><li><a class="syn-name" href="#v-array-reverse">array-reverse</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">array-reverse</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a))</code></li><li><a class="syn-name" href="#v-array-update-at">array-update-at</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">array-update-at</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; ((a -&gt; a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a)))))</code></li></ul>
</details>

# Values

<article class="doc-entry" id="v-array-compact">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">array-compact</strong> :: forall (a: <span class="tok-constructor">Type</span>). (equal: relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> a) =&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a))</code><span class="doc-sig-links"><a href="#v-array-compact" title="Permalink">#</a><a href="/packages/stdlib/data/array/edit/source/#L74" title="View source at line 74">Source</a></span></div>
<div class="doc-body">

Remove adjacent duplicate values using element equality.

</div>
</article>

<article class="doc-entry" id="v-array-compact-by">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">array-compact-by</strong> :: forall (e: <span class="tok-constructor">Row</span>) (a: <span class="tok-constructor">Type</span>). ((a -&gt; (a -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)) -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; [..e] (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a)))</code><span class="doc-sig-links"><a href="#v-array-compact-by" title="Permalink">#</a><a href="/packages/stdlib/data/array/edit/source/#L62" title="View source at line 62">Source</a></span></div>
<div class="doc-body">

Keep the first element of each adjacent run. Compare each current
element with its immediate predecessor, passing the current element first.

</div>
</article>

<article class="doc-entry" id="v-array-concat">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">array-concat</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a)) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a))</code><span class="doc-sig-links"><a href="#v-array-concat" title="Permalink">#</a><a href="/packages/stdlib/data/array/edit/source/#L83" title="View source at line 83">Source</a></span></div>
<div class="doc-body">

Concatenate arrays in order, walking each input once. The temporary list
keeps earlier prefixes from being copied for every subsequent input.

</div>
</article>

<article class="doc-entry" id="v-array-delete-by">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">array-delete-by</strong> :: forall (e: <span class="tok-constructor">Row</span>) (a: <span class="tok-constructor">Type</span>). ((a -&gt; [..e] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; [..e] (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a)))</code><span class="doc-sig-links"><a href="#v-array-delete-by" title="Permalink">#</a><a href="/packages/stdlib/data/array/edit/source/#L51" title="View source at line 51">Source</a></span></div>
<div class="doc-body">

Delete each matching element. Run the predicate once per element from left to right.

</div>
</article>

<article class="doc-entry" id="v-array-delete-range">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">array-delete-range</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a)))))</code><span class="doc-sig-links"><a href="#v-array-delete-range" title="Permalink">#</a><a href="/packages/stdlib/data/array/edit/source/#L47" title="View source at line 47">Source</a></span></div>
<div class="doc-body">

Delete exactly the elements in the half-open range.

</div>
</article>

<article class="doc-entry" id="v-array-insert">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">array-insert</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a)))))</code><span class="doc-sig-links"><a href="#v-array-insert" title="Permalink">#</a><a href="/packages/stdlib/data/array/edit/source/#L43" title="View source at line 43">Source</a></span></div>
<div class="doc-body">

Insert all new elements at an index in the closed range from zero to length.

</div>
</article>

<article class="doc-entry" id="v-array-replace-range">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">array-replace-range</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a))))))</code><span class="doc-sig-links"><a href="#v-array-replace-range" title="Permalink">#</a><a href="/packages/stdlib/data/array/edit/source/#L32" title="View source at line 32">Source</a></span></div>
<div class="doc-body">

Replace [start,end) with the replacement's elements. Both bounds may
equal the array length; reversed or out-of-range bounds return None.

</div>
</article>

<article class="doc-entry" id="v-array-reverse">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">array-reverse</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a))</code><span class="doc-sig-links"><a href="#v-array-reverse" title="Permalink">#</a><a href="/packages/stdlib/data/array/edit/source/#L78" title="View source at line 78">Source</a></span></div>
<div class="doc-body">

Return the elements in reverse order.

</div>
</article>

<article class="doc-entry" id="v-array-update-at">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">array-update-at</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; ((a -&gt; a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a)))))</code><span class="doc-sig-links"><a href="#v-array-update-at" title="Permalink">#</a><a href="/packages/stdlib/data/array/edit/source/#L21" title="View source at line 21">Source</a></span></div>
<div class="doc-body">

Update the element at `i` by applying `f`.

Complexity: O(1) time and O(1) extra space when the array is uniquely owned
(`rc == 1`), moving the element out via a counted hole so nested containers
keep `rc == 1` and mutate in place inside `f`; O(n) copy when shared.

</div>
</article>
