# data/map

Ordered maps with comparison constraints, lookup, insertion, removal, traversal, and collection-literal support.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import data/map</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/data/map/source/">View source</a><a href="/packages/search/?q=%2Bdata/map">Search module</a><a href="/reference-sources/data/map.cinch" download="data/map.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [data/from-map](data/from-map.md), [data/list](data/list.md), [data/machine](data/machine.md), [data/option](data/option.md), [relation/ord](relation/ord.md).

<details class="doc-notes"><summary>Module notes</summary>

Data.Map: the ordered map.

An unbalanced binary search tree over `Ord k` (decision D105).
`map-insert` keeps the left subtree strictly smaller and the right
strictly greater, so a repeated key replaces the stored value in
place.

Module scheme (design/base-library.md): the type's home carries its
`FromMap` instance (map literals at `Map`).

import data/list
import data/from-map
import data/machine
import data/option
import relation/ord
export Map, Tip, Bin, map-insert, map-lookup, map-from-pairs
export map-empty, map-delete, map-union, map-union-with, map-keys, map-values, map-to-list
export map-size, map-is-empty, map-map, map-filter, map-fold


The ordered map: an unbalanced binary search tree over `Ord k`
(decision D105). `map-insert` keeps the left subtree strictly
smaller and the right strictly greater, so a repeated key replaces
the stored value in place.
data Map k v
  | Tip: Map k v
  | Bin: k -> v -> Map k v -> Map k v -> Map k v

map-insert: forall k v. (ord: Ord k) => k -> v -> Map k v -> Map k v
map-insert k v m = case m of
  Tip -> Bin k v Tip Tip
  Bin k2 v2 l r ->
    if k < k2 then Bin k2 v2 (map-insert k v l) r
    else if k2 < k then Bin k2 v2 l (map-insert k v r)
    else Bin k v l r

map-lookup: forall k v. (ord: Ord k) => k -> Map k v -> Option v
map-lookup k m = case m of
  Tip -> None
  Bin k2 v2 l r ->
    if k < k2 then map-lookup k l
    else if k2 < k then map-lookup k r
    else Some v2

map-from-pairs: forall k v. (ord: Ord k) => List (k, v) -> Map k v
map-from-pairs kvs = case kvs of
  Nil -> Tip
  Cons p ps -> case p of
    (a, b) -> map-insert a b (map-from-pairs ps)

The empty map, as a name (the family's other homes already spell
theirs `set-empty`/`hash-map-empty`; the bootstrap exposed `Tip`
only through the data declaration).
map-empty: forall k v. Map k v
map-empty = Tip

Removal: the search descends as `map-lookup` does, and the found
node's subtrees rejoin through `map-glue`. An absent key rebuilds
the same tree, so no view can tell a delete of an absent key from
the identity.
map-delete: forall k v. (ord: Ord k) => k -> Map k v -> Map k v
map-delete k m = case m of
  Tip -> Tip
  Bin k2 v2 l r ->
    if k < k2 then Bin k2 v2 (map-delete k l) r
    else if k2 < k then Bin k2 v2 l (map-delete k r)
    else map-glue l r

Rejoin two trees where every key of the first is below every key
of the second (exactly the situation a deleted or filtered node
leaves). The right tree's smallest entry is raised towards the
root, nothing is compared, and no entry is dropped: this is the
rejoin, not a union.
map-glue: forall k v. Map k v -> Map k v -> Map k v
map-glue l r = case r of
  Tip -> l
  Bin d v rl rr -> case rl of
    Tip -> Bin d v l rr
    Bin _ _ _ _ -> Bin d v (map-glue l rl) rr

The LEFT map's value wins a shared key (Data.Map's `union`): the
left map's entries are inserted into the right, and `map-insert`
replaces the stored value in place. Two n-entry maps cost
O(n log n).
map-union: forall k v. (ord: Ord k) => Map k v -> Map k v -> Map k v
map-union a b = map-insert-all (map-to-list a) b

The union of `map-union` with a shared key combined instead of
chosen: `f` sees the LEFT value first and the right value second
(Data.Map's `unionWith`).
map-union-with: forall k v. (ord: Ord k) => (v -> v -> v) -> Map k v -> Map k v -> Map k v
map-union-with f a b = map-combine-into f (map-to-list a) b

map-insert-all: forall k v. (ord: Ord k) => List (k, v) -> Map k v -> Map k v
map-insert-all kvs m = case kvs of
  Nil -> m
  Cons p ps -> case p of
    (k, v) -> map-insert-all ps (map-insert k v m)

map-combine-into: forall k v. (ord: Ord k) => (v -> v -> v) -> List (k, v) -> Map k v -> Map k v
map-combine-into f kvs m = case kvs of
  Nil -> m
  Cons p ps -> case p of
    (k, v) -> case map-lookup k m of
      None -> map-combine-into f ps (map-insert k v m)
      Some v2 -> map-combine-into f ps (map-insert k (f v v2) m)

The entries in ascending key order. The tree IS an ordered search
tree, so this order is observable and stable: the tests pin it
against a known construction, and a caller may rely on it.
map-to-list: forall k v. Map k v -> List (k, v)
map-to-list m = map-to-list-into m Nil

map-to-list-into: forall k v. Map k v -> List (k, v) -> List (k, v)
map-to-list-into m acc = case m of
  Tip -> acc
  Bin k v l r -> map-to-list-into l (Cons (k, v) (map-to-list-into r acc))

The keys in ascending order.
map-keys: forall k v. Map k v -> List k
map-keys m = map-keys-into m Nil

map-keys-into: forall k v. Map k v -> List k -> List k
map-keys-into m acc = case m of
  Tip -> acc
  Bin k _ l r -> map-keys-into l (Cons k (map-keys-into r acc))

The values in ascending KEY order (Data.Map's `elems`), never in
insertion order.
map-values: forall k v. Map k v -> List v
map-values m = map-values-into m Nil

map-values-into: forall k v. Map k v -> List v -> List v
map-values-into m acc = case m of
  Tip -> acc
  Bin _ v l r -> map-values-into l (Cons v (map-values-into r acc))

The entry count: the O(n) walk (the node carries no size, only the
key/value pair).
map-size: forall k v. Map k v -> U64
map-size m = case m of
  Tip -> 0
  Bin _ _ l r -> wrapping-add-u64 1 (wrapping-add-u64 (map-size l) (map-size r))

Named `map-is-empty` because the bare `is-empty` is the list's
(`List a -> Bool`) and this language has no overloading to share
one spelling across carriers; the module prefix is how the family
disambiguates. (`map-null` was the alternative; `null` is the
`Foldable` class method's name and would suggest that class.)
map-is-empty: forall k v. Map k v -> Bool
map-is-empty m = case m of
  Tip -> True
  Bin _ _ _ _ -> False

Rewrite the values, leave the keys where they are. The shape is
preserved, so no `Ord` is needed (Data.Map's `map`).
map-map: forall k v w. (v -> w) -> Map k v -> Map k w
map-map f m = case m of
  Tip -> Tip
  Bin k v l r -> Bin k (f v) (map-map f l) (map-map f r)

Keep the entries the predicate accepts; a dropped node's children
rejoin with `map-glue`, so no `Ord` is needed either (Data.Map's
`filterWithKey`). The predicate sees the KEY as well as the value:
the entry, not the bare value, is what this module lists.
map-filter: forall k v. (k -> v -> Bool) -> Map k v -> Map k v
map-filter p m = case m of
  Tip -> Tip
  Bin k v l r ->
    if p k v then Bin k v (map-filter p l) (map-filter p r)
    else map-glue (map-filter p l) (map-filter p r)

A RIGHT fold in ascending key order (Data.Map's `foldrWithKey`).
The right direction is the one that agrees with the view: folding
with `Cons` rebuilds `map-to-list` exactly, and the empty map is
the identity. The accumulator's role is the right (second) value.
map-fold: forall k v b. (k -> v -> b -> b) -> b -> Map k v -> b
map-fold f z m = case m of
  Tip -> z
  Bin k v l r -> map-fold f (f k v (map-fold f z r)) l

instance FromMap_Map k v: (ord: Ord k) => FromMap (Map k v) k v
  from-map kvs = map-from-pairs kvs

</details>

<details class="doc-synopsis" open><summary>Synopsis (16 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-Map">Map</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Map</strong> <span class="tok-variable">k</span> <span class="tok-variable">v</span></code></li><li><a class="syn-name" href="#v-map-delete">map-delete</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">map-delete</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). (ord: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> k) =&gt; (k -&gt; ((data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v) -&gt; (data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v)))</code></li><li><a class="syn-name" href="#v-map-empty">map-empty</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">map-empty</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). (data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v)</code></li><li><a class="syn-name" href="#v-map-filter">map-filter</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">map-filter</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). ((k -&gt; (v -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)) -&gt; ((data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v) -&gt; (data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v)))</code></li><li><a class="syn-name" href="#v-map-fold">map-fold</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">map-fold</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((k -&gt; (v -&gt; (b -&gt; b))) -&gt; (b -&gt; ((data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v) -&gt; b)))</code></li><li><a class="syn-name" href="#v-map-from-pairs">map-from-pairs</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">map-from-pairs</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). (ord: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> k) =&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (k, v)) -&gt; (data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v))</code></li><li><a class="syn-name" href="#v-map-insert">map-insert</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">map-insert</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). (ord: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> k) =&gt; (k -&gt; (v -&gt; ((data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v) -&gt; (data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v))))</code></li><li><a class="syn-name" href="#v-map-is-empty">map-is-empty</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">map-is-empty</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). ((data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)</code></li><li><a class="syn-name" href="#v-map-keys">map-keys</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">map-keys</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). ((data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> k))</code></li><li><a class="syn-name" href="#v-map-lookup">map-lookup</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">map-lookup</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). (ord: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> k) =&gt; (k -&gt; ((data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> v)))</code></li><li><a class="syn-name" href="#v-map-map">map-map</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">map-map</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>) (w: <span class="tok-constructor">Type</span>). ((v -&gt; w) -&gt; ((data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v) -&gt; (data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k w)))</code></li><li><a class="syn-name" href="#v-map-size">map-size</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">map-size</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). ((data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>)</code></li><li><a class="syn-name" href="#v-map-to-list">map-to-list</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">map-to-list</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). ((data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (k, v)))</code></li><li><a class="syn-name" href="#v-map-union">map-union</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">map-union</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). (ord: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> k) =&gt; ((data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v) -&gt; ((data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v) -&gt; (data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v)))</code></li><li><a class="syn-name" href="#v-map-union-with">map-union-with</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">map-union-with</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). (ord: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> k) =&gt; ((v -&gt; (v -&gt; v)) -&gt; ((data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v) -&gt; ((data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v) -&gt; (data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v))))</code></li><li><a class="syn-name" href="#v-map-values">map-values</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">map-values</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). ((data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> v))</code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-Map">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Map</strong> <span class="tok-variable">k</span> <span class="tok-variable">v</span></code><span class="doc-sig-links"><a href="#t-Map" title="Permalink">#</a><a href="/packages/stdlib/data/map/source/#L25" title="View source at line 25">Source</a></span></div>
<div class="doc-body">

The ordered map: an unbalanced binary search tree over `Ord k`
(decision D105). `map-insert` keeps the left subtree strictly
smaller and the right strictly greater, so a repeated key replaces
the stored value in place.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Tip"><code><strong class="tok-constructor">Tip</strong> :: forall k v. data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v</code></li><li id="k-Bin"><code><strong class="tok-constructor">Bin</strong> :: forall k v. (k -&gt; (v -&gt; (data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v -&gt; (data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v -&gt; data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v))))</code></li></ul></div>
<details class="doc-instances"><summary>Instances (1)</summary><ul><li><code>data/from-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/from-map/#c-FromMap" title="FromMap">FromMap</a> ((data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k) v) k v</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/map/#instances">data/map</a></span></li></ul></details>
</div>
</article>

# Values

<article class="doc-entry" id="v-map-delete">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">map-delete</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). (ord: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> k) =&gt; (k -&gt; ((data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v) -&gt; (data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v)))</code><span class="doc-sig-links"><a href="#v-map-delete" title="Permalink">#</a><a href="/packages/stdlib/data/map/source/#L61" title="View source at line 61">Source</a></span></div>
<div class="doc-body">

Removal: the search descends as `map-lookup` does, and the found
node's subtrees rejoin through `map-glue`. An absent key rebuilds
the same tree, so no view can tell a delete of an absent key from
the identity.

</div>
</article>

<article class="doc-entry" id="v-map-empty">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">map-empty</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). (data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v)</code><span class="doc-sig-links"><a href="#v-map-empty" title="Permalink">#</a><a href="/packages/stdlib/data/map/source/#L54" title="View source at line 54">Source</a></span></div>
<div class="doc-body">

The empty map, as a name (the family's other homes already spell
theirs `set-empty`/`hash-map-empty`; the bootstrap exposed `Tip`
only through the data declaration).

</div>
</article>

<article class="doc-entry" id="v-map-filter">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">map-filter</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). ((k -&gt; (v -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)) -&gt; ((data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v) -&gt; (data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v)))</code><span class="doc-sig-links"><a href="#v-map-filter" title="Permalink">#</a><a href="/packages/stdlib/data/map/source/#L166" title="View source at line 166">Source</a></span></div>
<div class="doc-body">

Keep the entries the predicate accepts; a dropped node's children
rejoin with `map-glue`, so no `Ord` is needed either (Data.Map's
`filterWithKey`). The predicate sees the KEY as well as the value:
the entry, not the bare value, is what this module lists.

</div>
</article>

<article class="doc-entry" id="v-map-fold">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">map-fold</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((k -&gt; (v -&gt; (b -&gt; b))) -&gt; (b -&gt; ((data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v) -&gt; b)))</code><span class="doc-sig-links"><a href="#v-map-fold" title="Permalink">#</a><a href="/packages/stdlib/data/map/source/#L177" title="View source at line 177">Source</a></span></div>
<div class="doc-body">

A RIGHT fold in ascending key order (Data.Map's `foldrWithKey`).
The right direction is the one that agrees with the view: folding
with `Cons` rebuilds `map-to-list` exactly, and the empty map is
the identity. The accumulator's role is the right (second) value.

</div>
</article>

<article class="doc-entry" id="v-map-from-pairs">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">map-from-pairs</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). (ord: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> k) =&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (k, v)) -&gt; (data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v))</code><span class="doc-sig-links"><a href="#v-map-from-pairs" title="Permalink">#</a><a href="/packages/stdlib/data/map/source/#L45" title="View source at line 45">Source</a></span></div>
</article>

<article class="doc-entry" id="v-map-insert">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">map-insert</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). (ord: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> k) =&gt; (k -&gt; (v -&gt; ((data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v) -&gt; (data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v))))</code><span class="doc-sig-links"><a href="#v-map-insert" title="Permalink">#</a><a href="/packages/stdlib/data/map/source/#L29" title="View source at line 29">Source</a></span></div>
</article>

<article class="doc-entry" id="v-map-is-empty">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">map-is-empty</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). ((data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)</code><span class="doc-sig-links"><a href="#v-map-is-empty" title="Permalink">#</a><a href="/packages/stdlib/data/map/source/#L150" title="View source at line 150">Source</a></span></div>
<div class="doc-body">

Named `map-is-empty` because the bare `is-empty` is the list's
(`List a -> Bool`) and this language has no overloading to share
one spelling across carriers; the module prefix is how the family
disambiguates. (`map-null` was the alternative; `null` is the
`Foldable` class method's name and would suggest that class.)

</div>
</article>

<article class="doc-entry" id="v-map-keys">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">map-keys</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). ((data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> k))</code><span class="doc-sig-links"><a href="#v-map-keys" title="Permalink">#</a><a href="/packages/stdlib/data/map/source/#L120" title="View source at line 120">Source</a></span></div>
<div class="doc-body">

The keys in ascending order.

</div>
</article>

<article class="doc-entry" id="v-map-lookup">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">map-lookup</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). (ord: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> k) =&gt; (k -&gt; ((data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> v)))</code><span class="doc-sig-links"><a href="#v-map-lookup" title="Permalink">#</a><a href="/packages/stdlib/data/map/source/#L37" title="View source at line 37">Source</a></span></div>
</article>

<article class="doc-entry" id="v-map-map">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">map-map</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>) (w: <span class="tok-constructor">Type</span>). ((v -&gt; w) -&gt; ((data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v) -&gt; (data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k w)))</code><span class="doc-sig-links"><a href="#v-map-map" title="Permalink">#</a><a href="/packages/stdlib/data/map/source/#L157" title="View source at line 157">Source</a></span></div>
<div class="doc-body">

Rewrite the values, leave the keys where they are. The shape is
preserved, so no `Ord` is needed (Data.Map's `map`).

</div>
</article>

<article class="doc-entry" id="v-map-size">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">map-size</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). ((data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>)</code><span class="doc-sig-links"><a href="#v-map-size" title="Permalink">#</a><a href="/packages/stdlib/data/map/source/#L140" title="View source at line 140">Source</a></span></div>
<div class="doc-body">

The entry count: the O(n) walk (the node carries no size, only the
key/value pair).

</div>
</article>

<article class="doc-entry" id="v-map-to-list">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">map-to-list</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). ((data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (k, v)))</code><span class="doc-sig-links"><a href="#v-map-to-list" title="Permalink">#</a><a href="/packages/stdlib/data/map/source/#L111" title="View source at line 111">Source</a></span></div>
<div class="doc-body">

The entries in ascending key order. The tree IS an ordered search
tree, so this order is observable and stable: the tests pin it
against a known construction, and a caller may rely on it.

</div>
</article>

<article class="doc-entry" id="v-map-union">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">map-union</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). (ord: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> k) =&gt; ((data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v) -&gt; ((data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v) -&gt; (data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v)))</code><span class="doc-sig-links"><a href="#v-map-union" title="Permalink">#</a><a href="/packages/stdlib/data/map/source/#L85" title="View source at line 85">Source</a></span></div>
<div class="doc-body">

The LEFT map's value wins a shared key (Data.Map's `union`): the
left map's entries are inserted into the right, and `map-insert`
replaces the stored value in place. Two n-entry maps cost
O(n log n).

</div>
</article>

<article class="doc-entry" id="v-map-union-with">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">map-union-with</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). (ord: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> k) =&gt; ((v -&gt; (v -&gt; v)) -&gt; ((data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v) -&gt; ((data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v) -&gt; (data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v))))</code><span class="doc-sig-links"><a href="#v-map-union-with" title="Permalink">#</a><a href="/packages/stdlib/data/map/source/#L91" title="View source at line 91">Source</a></span></div>
<div class="doc-body">

The union of `map-union` with a shared key combined instead of
chosen: `f` sees the LEFT value first and the right value second
(Data.Map's `unionWith`).

</div>
</article>

<article class="doc-entry" id="v-map-values">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">map-values</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). ((data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> v))</code><span class="doc-sig-links"><a href="#v-map-values" title="Permalink">#</a><a href="/packages/stdlib/data/map/source/#L130" title="View source at line 130">Source</a></span></div>
<div class="doc-body">

The values in ascending KEY order (Data.Map's `elems`), never in
insertion order.

</div>
</article>

# Instances

Exported checked instances declared in this module. For law checking, see [rewrites and optimization](../reference/12-rewrites-and-optimization.md).

<ul class="doc-module-instances">
<li id="i-FromMap_Map"><code>data/from-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/from-map/#c-FromMap" title="FromMap">FromMap</a> ((data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k) v) k v</code> <span class="doc-inst-meta">Implicit · <code>data/map.FromMap_Map</code></span></li>
</ul>
