# data/set

Ordered sets and their membership, combination, difference, and conversion operations.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import data/set</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/data/set/source/">View source</a><a href="/packages/search/?q=%2Bdata/set">Search module</a><a href="/reference-sources/data/set.cinch" download="data/set.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [data/machine](data/machine.md).

<details class="doc-notes"><summary>Module notes</summary>

Data.Set: the ordered set.

A height-augmented AVL tree over `Ord a`: `set-insert` keeps the
left subtree strictly smaller and the right strictly greater (so a
repeated element keeps one copy) and rebalances on the way out, so
the operations are O(log n) and the tree is never deeper than
~1.44 log2(n). The earlier family was the documented UNBALANCED
bootstrap BST (decision D105's shape, "a balanced tree is a later
family, same surface"): this is that later family, and the
observable semantics are exactly as before (a repeated element
keeps one copy, insert/lookup round trip, `set-to-list` lists the
tree's elements in ascending order, each exactly once).

The node carries its cached height (`Bin h x l r`): the balanced
family needs O(1) balance metadata, so the bootstrap's three-field
node grows its height field (an observable shape change, reported
with P34; the operations' semantics are unchanged and no test
constructs a node by hand). A hand-built `Bin` tree is still a
correct search tree for every operation (`set-member`,
`set-to-list`, `set-size` never read heights), and `set-insert`
repairs the heights along the path it rebuilds; heights a hand-built
node lies about may cost it a rebalance, never correctness.

Named refusals (boundaries this module deliberately does not
cross):
  an arbitrary-height join: `balance` fixes subtrees that differ by
    at most two levels, so the ordered operations that drop a node
    rejoin through the right subtree's minimum (`set-glue`), and
    `set-filter`/`set-map` rebuild through `set-from-list` rather
    than a structural rejoin. That rebuild is why `set-filter`
    states `Ord a` where Data.Set's `filter` needs nothing;
  a size-augmented node: the node carries the height (AVL), so
    `set-size` stays the O(n) walk it has always been.

The bootstrap's deletion and union refusals are over: the family now
ships `set-delete`, `set-union`, `set-intersection`,
`set-difference`, `set-subset`, `set-map`, `set-filter` and
`set-fold` (the union behavior the bootstrap asserted test-locally
in seed/tests/prelude_split.rs is now the family's own).

Module scheme (design/base-library.md): the type's home carries its
`FromList` instance (`[a, b, c]` at `Set a` folds `set-insert`).

import data/machine

export Set, Tip, Bin, set-empty, set-insert, set-member, set-to-list, set-size, set-from-list
export set-delete, set-is-empty, set-union, set-intersection, set-difference, set-subset
export set-map, set-filter, set-fold

The ordered set: a height-augmented AVL tree over `Ord a`.
data Set a
  | Tip: Set a
  | Bin: U64 -> a -> Set a -> Set a -> Set a

set-empty: forall a. Set a
set-empty = Tip

A node's cached height (leaves are height 0).
set-height: forall a. Set a -> U64
set-height s = case s of
  Tip -> 0
  Bin h _ _ _ -> h

The node with its height computed from the subtrees: every
rebuild on the insert path goes through here, so heights stay
honest over the shapes `set-insert` builds.
bin: forall a. a -> Set a -> Set a -> Set a
bin x l r = case lt-u64 (set-height l) (set-height r) of
  True -> Bin (wrapping-add-u64 1 (set-height r)) x l r
  False -> Bin (wrapping-add-u64 1 (set-height l)) x l r

Rebalance a node whose subtrees' heights differ by at most two
after an insertion (the AVL fixup: a single rotation for the
outer case, a double rotation for the inner one).
balance: forall a. a -> Set a -> Set a -> Set a
balance x l r =
  let hl = set-height l in
  let hr = set-height r in
  if gt-u64 hl 1 && lt-u64 hr (wrapping-sub-u64 hl 1) then rotate-right x l r
  else if gt-u64 hr 1 && lt-u64 hl (wrapping-sub-u64 hr 1) then rotate-left x l r
  else bin x l r

The left-heavy case.
rotate-right: forall a. a -> Set a -> Set a -> Set a
rotate-right x l r = case l of
  Tip -> bin x l r
  Bin _ y ll lr -> case le-u64 (set-height lr) (set-height ll) of
    True -> bin y ll (bin x lr r)
    False -> case lr of
      Tip -> bin x l r
      Bin _ z lrl lrr -> bin z (bin y ll lrl) (bin x lrr r)

The right-heavy case (symmetric).
rotate-left: forall a. a -> Set a -> Set a -> Set a
rotate-left x l r = case r of
  Tip -> bin x l r
  Bin _ y rl rr -> case le-u64 (set-height rl) (set-height rr) of
    True -> bin y (bin x l rl) rr
    False -> case rl of
      Tip -> bin x l r
      Bin _ z rll rrr -> bin z (bin x l rll) (bin y rrr rr)

set-insert: forall a. (ord: Ord a) => a -> Set a -> Set a
set-insert x s = case s of
  Tip -> bin x Tip Tip
  Bin _ y l r ->
    if x < y then balance y (set-insert x l) r
    else if y < x then balance y l (set-insert x r)
    else bin x l r

set-member: forall a. (ord: Ord a) => a -> Set a -> Bool
set-member x s = case s of
  Tip -> False
  Bin _ y l r ->
    if x < y then set-member x l
    else if y < x then set-member x r
    else True

The elements in ascending order, each exactly once.
set-to-list-into: forall a. Set a -> List a -> List a
set-to-list-into s acc = case s of
  Tip -> acc
  Bin _ y l r -> set-to-list-into l (Cons y (set-to-list-into r acc))

set-to-list: forall a. Set a -> List a
set-to-list s = set-to-list-into s Nil

set-size: forall a. Set a -> U64
set-size s = case s of
  Tip -> 0
  Bin _ _ l r -> wrapping-add-u64 1 (wrapping-add-u64 (set-size l) (set-size r))

set-from-list: forall a. (ord: Ord a) => List a -> Set a
set-from-list xs = case xs of
  Nil -> Tip
  Cons y ys -> set-insert y (set-from-list ys)

Removal: the search descends as `set-member` does, and a found
node's subtrees rejoin through the right subtree's smallest element
(the AVL delete), so the height invariant survives. An absent
element rebuilds the same tree.
set-delete: forall a. (ord: Ord a) => a -> Set a -> Set a
set-delete x s = case s of
  Tip -> Tip
  Bin _ y l r ->
    if x < y then balance y (set-delete x l) r
    else if y < x then balance y l (set-delete x r)
    else set-glue l r

Rejoin two trees where every element of the first is below every
element of the second: the right tree's smallest element becomes
the root. The node a delete or filter dropped took one level from
each side at most, so the subtrees handed to `balance` differ by at
most two levels, exactly what it fixes.
set-glue: forall a. Set a -> Set a -> Set a
set-glue l r = case set-min r of
  None -> l
  Some y -> balance y l (set-delete-min r)

The smallest element, read down the left spine (no comparison).
set-min: forall a. Set a -> Option a
set-min s = case s of
  Tip -> None
  Bin _ y l _ -> case l of
    Tip -> Some y
    Bin _ _ _ _ -> set-min l

The same tree without its smallest element, rebalancing on the way
back up.
set-delete-min: forall a. Set a -> Set a
set-delete-min s = case s of
  Tip -> Tip
  Bin _ y l r -> case l of
    Tip -> r
    Bin _ _ _ _ -> balance y (set-delete-min l) r

Named `set-is-empty` because the bare `is-empty` is the list's
(`List a -> Bool`) and there is no overloading to share one
spelling; the module prefix is how the family disambiguates.
set-is-empty: forall a. Set a -> Bool
set-is-empty s = case s of
  Tip -> True
  Bin _ _ _ _ -> False

The union inserts the left set's ascending listing into the right;
`set-insert` keeps one copy per element and rebalances, so the
result is a proper AVL tree. The result is symmetric in its
elements but the cost is not: O(m log n) for m and n elements.
set-union: forall a. (ord: Ord a) => Set a -> Set a -> Set a
set-union a b = set-insert-all (set-to-list a) b

set-insert-all: forall a. (ord: Ord a) => List a -> Set a -> Set a
set-insert-all xs s = case xs of
  Nil -> s
  Cons y ys -> set-insert-all ys (set-insert y s)

The elements of the left set that the right set also holds.
set-intersection: forall a. (ord: Ord a) => Set a -> Set a -> Set a
set-intersection a b = set-keep-member (set-to-list a) b set-empty

set-keep-member: forall a. (ord: Ord a) => List a -> Set a -> Set a -> Set a
set-keep-member xs b acc = case xs of
  Nil -> acc
  Cons y ys -> case set-member y b of
    True -> set-keep-member ys b (set-insert y acc)
    False -> set-keep-member ys b acc

The elements of the left set that the right set does NOT hold.
set-difference: forall a. (ord: Ord a) => Set a -> Set a -> Set a
set-difference a b = set-drop-member (set-to-list a) b set-empty

set-drop-member: forall a. (ord: Ord a) => List a -> Set a -> Set a -> Set a
set-drop-member xs b acc = case xs of
  Nil -> acc
  Cons y ys -> case set-member y b of
    True -> set-drop-member ys b acc
    False -> set-drop-member ys b (set-insert y acc)

Whether every element of the first set is in the second (Data.Set's
`isSubsetOf`, kept under the module prefix, which is how every
other ordered operation here names itself).
set-subset: forall a. (ord: Ord a) => Set a -> Set a -> Bool
set-subset a b = set-subset-of (set-to-list a) b

set-subset-of: forall a. (ord: Ord a) => List a -> Set a -> Bool
set-subset-of xs b = case xs of
  Nil -> True
  Cons y ys -> if set-member y b then set-subset-of ys b else False

The image of a set under a function (Data.Set's `map`): every
element is rewritten and reinserted, so two elements that collide
keep one copy and the result is ordered by the NEW values, hence
`Ord b` and never `Ord a`.
set-map: forall a b. (ord: Ord b) => (a -> b) -> Set a -> Set b
set-map f s = set-from-list (map f (set-to-list s))

The elements the predicate accepts, rebuilt from the surviving
ascending listing. The rebuild is why this states `Ord a` where
Data.Set's `filter` needs nothing: `balance` only fixes subtrees
that differ by at most two levels, so a structural filter (which
can empty one whole side) has no join to use and reinserts
instead. The rebuild also means duplicates cannot appear and the
ascending order is re-derived.
set-filter: forall a. (ord: Ord a) => (a -> Bool) -> Set a -> Set a
set-filter p s = set-from-list (set-keep-if p (set-to-list s))

set-keep-if: forall a. (a -> Bool) -> List a -> List a
set-keep-if p xs = case xs of
  Nil -> Nil
  Cons y ys -> case p y of
    True -> Cons y (set-keep-if p ys)
    False -> set-keep-if p ys

A RIGHT fold in ascending order (Data.Set's `foldr`): folding with
`Cons` rebuilds `set-to-list`, and the empty set is the identity.
set-fold: forall a b. (a -> b -> b) -> b -> Set a -> b
set-fold f z s = case s of
  Tip -> z
  Bin _ y l r -> set-fold f (f y (set-fold f z r)) l

Collection literals at `Set` (surface grammar local amendments
section 10).
instance FromList_Set a: (ord: Ord a) => FromList (Set a) a
  from-list xs = set-from-list xs

</details>

<details class="doc-synopsis" open><summary>Synopsis (16 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-Set">Set</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Set</strong> <span class="tok-variable">a</span></code></li><li><a class="syn-name" href="#v-set-delete">set-delete</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">set-delete</strong> :: forall (a: <span class="tok-constructor">Type</span>). (ord: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; (a -&gt; ((data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a) -&gt; (data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a)))</code></li><li><a class="syn-name" href="#v-set-difference">set-difference</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">set-difference</strong> :: forall (a: <span class="tok-constructor">Type</span>). (ord: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; ((data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a) -&gt; ((data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a) -&gt; (data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a)))</code></li><li><a class="syn-name" href="#v-set-empty">set-empty</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">set-empty</strong> :: forall (a: <span class="tok-constructor">Type</span>). (data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a)</code></li><li><a class="syn-name" href="#v-set-filter">set-filter</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">set-filter</strong> :: forall (a: <span class="tok-constructor">Type</span>). (ord: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; ((a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a) -&gt; (data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a)))</code></li><li><a class="syn-name" href="#v-set-fold">set-fold</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">set-fold</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((a -&gt; (b -&gt; b)) -&gt; (b -&gt; ((data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a) -&gt; b)))</code></li><li><a class="syn-name" href="#v-set-from-list">set-from-list</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">set-from-list</strong> :: forall (a: <span class="tok-constructor">Type</span>). (ord: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a))</code></li><li><a class="syn-name" href="#v-set-insert">set-insert</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">set-insert</strong> :: forall (a: <span class="tok-constructor">Type</span>). (ord: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; (a -&gt; ((data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a) -&gt; (data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a)))</code></li><li><a class="syn-name" href="#v-set-intersection">set-intersection</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">set-intersection</strong> :: forall (a: <span class="tok-constructor">Type</span>). (ord: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; ((data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a) -&gt; ((data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a) -&gt; (data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a)))</code></li><li><a class="syn-name" href="#v-set-is-empty">set-is-empty</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">set-is-empty</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)</code></li><li><a class="syn-name" href="#v-set-map">set-map</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">set-map</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). (ord: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> b) =&gt; ((a -&gt; b) -&gt; ((data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a) -&gt; (data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> b)))</code></li><li><a class="syn-name" href="#v-set-member">set-member</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">set-member</strong> :: forall (a: <span class="tok-constructor">Type</span>). (ord: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; (a -&gt; ((data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code></li><li><a class="syn-name" href="#v-set-size">set-size</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">set-size</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>)</code></li><li><a class="syn-name" href="#v-set-subset">set-subset</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">set-subset</strong> :: forall (a: <span class="tok-constructor">Type</span>). (ord: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; ((data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a) -&gt; ((data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code></li><li><a class="syn-name" href="#v-set-to-list">set-to-list</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">set-to-list</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a))</code></li><li><a class="syn-name" href="#v-set-union">set-union</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">set-union</strong> :: forall (a: <span class="tok-constructor">Type</span>). (ord: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; ((data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a) -&gt; ((data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a) -&gt; (data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a)))</code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-Set">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Set</strong> <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#t-Set" title="Permalink">#</a><a href="/packages/stdlib/data/set/source/#L51" title="View source at line 51">Source</a></span></div>
<div class="doc-body">

The ordered set: a height-augmented AVL tree over `Ord a`.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Tip"><code><strong class="tok-constructor">Tip</strong> :: forall a. data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a</code></li><li id="k-Bin"><code><strong class="tok-constructor">Bin</strong> :: forall a. (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; (a -&gt; (data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a -&gt; (data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a -&gt; data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a))))</code></li></ul></div>
<details class="doc-instances"><summary>Instances (1)</summary><ul><li><code>data/from-list.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/from-list/#c-FromList" title="FromList">FromList</a> (data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a) a</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/set/#instances">data/set</a></span></li></ul></details>
</div>
</article>

# Values

<article class="doc-entry" id="v-set-delete">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">set-delete</strong> :: forall (a: <span class="tok-constructor">Type</span>). (ord: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; (a -&gt; ((data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a) -&gt; (data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a)))</code><span class="doc-sig-links"><a href="#v-set-delete" title="Permalink">#</a><a href="/packages/stdlib/data/set/source/#L142" title="View source at line 142">Source</a></span></div>
<div class="doc-body">

Removal: the search descends as `set-member` does, and a found
node's subtrees rejoin through the right subtree's smallest element
(the AVL delete), so the height invariant survives. An absent
element rebuilds the same tree.

</div>
</article>

<article class="doc-entry" id="v-set-difference">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">set-difference</strong> :: forall (a: <span class="tok-constructor">Type</span>). (ord: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; ((data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a) -&gt; ((data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a) -&gt; (data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a)))</code><span class="doc-sig-links"><a href="#v-set-difference" title="Permalink">#</a><a href="/packages/stdlib/data/set/source/#L209" title="View source at line 209">Source</a></span></div>
<div class="doc-body">

The elements of the left set that the right set does NOT hold.

</div>
</article>

<article class="doc-entry" id="v-set-empty">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">set-empty</strong> :: forall (a: <span class="tok-constructor">Type</span>). (data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a)</code><span class="doc-sig-links"><a href="#v-set-empty" title="Permalink">#</a><a href="/packages/stdlib/data/set/source/#L55" title="View source at line 55">Source</a></span></div>
</article>

<article class="doc-entry" id="v-set-filter">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">set-filter</strong> :: forall (a: <span class="tok-constructor">Type</span>). (ord: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; ((a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a) -&gt; (data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a)))</code><span class="doc-sig-links"><a href="#v-set-filter" title="Permalink">#</a><a href="/packages/stdlib/data/set/source/#L244" title="View source at line 244">Source</a></span></div>
<div class="doc-body">

The elements the predicate accepts, rebuilt from the surviving
ascending listing. The rebuild is why this states `Ord a` where
Data.Set's `filter` needs nothing: `balance` only fixes subtrees
that differ by at most two levels, so a structural filter (which
can empty one whole side) has no join to use and reinserts
instead. The rebuild also means duplicates cannot appear and the
ascending order is re-derived.

</div>
</article>

<article class="doc-entry" id="v-set-fold">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">set-fold</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((a -&gt; (b -&gt; b)) -&gt; (b -&gt; ((data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a) -&gt; b)))</code><span class="doc-sig-links"><a href="#v-set-fold" title="Permalink">#</a><a href="/packages/stdlib/data/set/source/#L256" title="View source at line 256">Source</a></span></div>
<div class="doc-body">

A RIGHT fold in ascending order (Data.Set's `foldr`): folding with
`Cons` rebuilds `set-to-list`, and the empty set is the identity.

</div>
</article>

<article class="doc-entry" id="v-set-from-list">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">set-from-list</strong> :: forall (a: <span class="tok-constructor">Type</span>). (ord: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a))</code><span class="doc-sig-links"><a href="#v-set-from-list" title="Permalink">#</a><a href="/packages/stdlib/data/set/source/#L133" title="View source at line 133">Source</a></span></div>
</article>

<article class="doc-entry" id="v-set-insert">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">set-insert</strong> :: forall (a: <span class="tok-constructor">Type</span>). (ord: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; (a -&gt; ((data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a) -&gt; (data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a)))</code><span class="doc-sig-links"><a href="#v-set-insert" title="Permalink">#</a><a href="/packages/stdlib/data/set/source/#L103" title="View source at line 103">Source</a></span></div>
</article>

<article class="doc-entry" id="v-set-intersection">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">set-intersection</strong> :: forall (a: <span class="tok-constructor">Type</span>). (ord: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; ((data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a) -&gt; ((data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a) -&gt; (data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a)))</code><span class="doc-sig-links"><a href="#v-set-intersection" title="Permalink">#</a><a href="/packages/stdlib/data/set/source/#L198" title="View source at line 198">Source</a></span></div>
<div class="doc-body">

The elements of the left set that the right set also holds.

</div>
</article>

<article class="doc-entry" id="v-set-is-empty">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">set-is-empty</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)</code><span class="doc-sig-links"><a href="#v-set-is-empty" title="Permalink">#</a><a href="/packages/stdlib/data/set/source/#L180" title="View source at line 180">Source</a></span></div>
<div class="doc-body">

Named `set-is-empty` because the bare `is-empty` is the list's
(`List a -> Bool`) and there is no overloading to share one
spelling; the module prefix is how the family disambiguates.

</div>
</article>

<article class="doc-entry" id="v-set-map">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">set-map</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). (ord: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> b) =&gt; ((a -&gt; b) -&gt; ((data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a) -&gt; (data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> b)))</code><span class="doc-sig-links"><a href="#v-set-map" title="Permalink">#</a><a href="/packages/stdlib/data/set/source/#L234" title="View source at line 234">Source</a></span></div>
<div class="doc-body">

The image of a set under a function (Data.Set's `map`): every
element is rewritten and reinserted, so two elements that collide
keep one copy and the result is ordered by the NEW values, hence
`Ord b` and never `Ord a`.

</div>
</article>

<article class="doc-entry" id="v-set-member">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">set-member</strong> :: forall (a: <span class="tok-constructor">Type</span>). (ord: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; (a -&gt; ((data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code><span class="doc-sig-links"><a href="#v-set-member" title="Permalink">#</a><a href="/packages/stdlib/data/set/source/#L111" title="View source at line 111">Source</a></span></div>
</article>

<article class="doc-entry" id="v-set-size">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">set-size</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>)</code><span class="doc-sig-links"><a href="#v-set-size" title="Permalink">#</a><a href="/packages/stdlib/data/set/source/#L128" title="View source at line 128">Source</a></span></div>
</article>

<article class="doc-entry" id="v-set-subset">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">set-subset</strong> :: forall (a: <span class="tok-constructor">Type</span>). (ord: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; ((data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a) -&gt; ((data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code><span class="doc-sig-links"><a href="#v-set-subset" title="Permalink">#</a><a href="/packages/stdlib/data/set/source/#L222" title="View source at line 222">Source</a></span></div>
<div class="doc-body">

Whether every element of the first set is in the second (Data.Set's
`isSubsetOf`, kept under the module prefix, which is how every
other ordered operation here names itself).

</div>
</article>

<article class="doc-entry" id="v-set-to-list">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">set-to-list</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a))</code><span class="doc-sig-links"><a href="#v-set-to-list" title="Permalink">#</a><a href="/packages/stdlib/data/set/source/#L125" title="View source at line 125">Source</a></span></div>
</article>

<article class="doc-entry" id="v-set-union">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">set-union</strong> :: forall (a: <span class="tok-constructor">Type</span>). (ord: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; ((data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a) -&gt; ((data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a) -&gt; (data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a)))</code><span class="doc-sig-links"><a href="#v-set-union" title="Permalink">#</a><a href="/packages/stdlib/data/set/source/#L189" title="View source at line 189">Source</a></span></div>
<div class="doc-body">

The union inserts the left set's ascending listing into the right;
`set-insert` keeps one copy per element and rebalances, so the
result is a proper AVL tree. The result is symmetric in its
elements but the cost is not: O(m log n) for m and n elements.

</div>
</article>

# Instances

Exported checked instances declared in this module. For law checking, see [rewrites and optimization](../reference/12-rewrites-and-optimization.md).

<ul class="doc-module-instances">
<li id="i-FromList_Set"><code>data/from-list.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/from-list/#c-FromList" title="FromList">FromList</a> (data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a) a</code> <span class="doc-inst-meta">Implicit · <code>data/set.FromList_Set</code></span><div class="doc-child-prose">Collection literals at Set (surface grammar local amendments section 10).</div></li>
</ul>
