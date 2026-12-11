# data/from-map

The opt-in map-literal vocabulary used to interpret {key => value} at the expected container type.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import data/from-map</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/data/from-map/source/">View source</a><a href="/packages/search/?q=%2Bdata/from-map">Search module</a><a href="/reference-sources/data/from-map.cinch" download="data/from-map.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [data/list](data/list.md).

<details class="doc-notes"><summary>Module notes</summary>

Data.FromMap: the map-literal construction class.

`{k => v}` desugars to `from-map` over a `List (k, v)` of pairs at
the expected type's `FromMap m k v` instance; unconstrained it
defaults to `Map` (surface grammar local amendments section 10).
Instances live with their type (Data.Map, Data.HashMap).

import data/list
export FromMap, from-map


signature FromMap m k v
  from-map: List (k, v) -> m

</details>

<details class="doc-synopsis" open><summary>Synopsis (2 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#c-FromMap">FromMap</a><code class="syn-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">FromMap</strong> <span class="tok-variable">m</span> <span class="tok-variable">k</span> <span class="tok-variable">v</span></code></li><li class="syn-sub"><a class="syn-name" href="#m-FromMap-from-map">from-map</a><code class="syn-sig"><strong class="tok-variable">from-map</strong> :: forall (m: <span class="tok-constructor">Type</span>) (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). (dict: data/from-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/from-map/#c-FromMap" title="FromMap">FromMap</a> m k v) =&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (k, v)) -&gt; m)</code></li></ul>
</details>

# Signatures

<article class="doc-entry" id="c-FromMap">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">FromMap</strong> <span class="tok-variable">m</span> <span class="tok-variable">k</span> <span class="tok-variable">v</span></code><span class="doc-sig-links"><a href="#c-FromMap" title="Permalink">#</a><a href="/packages/stdlib/data/from-map/source/#L12" title="View source at line 12">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Methods</h4><ul><li id="m-FromMap-from-map"><div class="doc-method-row"><code><strong class="tok-variable">from-map</strong> :: forall (m: <span class="tok-constructor">Type</span>) (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). (dict: data/from-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/from-map/#c-FromMap" title="FromMap">FromMap</a> m k v) =&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (k, v)) -&gt; m)</code><span class="doc-sig-links"><a href="#m-FromMap-from-map" title="Permalink">#</a><a href="/packages/stdlib/data/from-map/source/#L13">Source</a></span></div></li></ul></div>
<details class="doc-instances"><summary>Instances (2)</summary><ul><li><code>data/from-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/from-map/#c-FromMap" title="FromMap">FromMap</a> ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k) v) k v</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/hash-map/#instances">data/hash-map</a></span></li><li><code>data/from-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/from-map/#c-FromMap" title="FromMap">FromMap</a> ((data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k) v) k v</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/map/#instances">data/map</a></span></li></ul></details>
</div>
</article>
