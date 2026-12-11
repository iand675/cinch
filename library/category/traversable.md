# category/traversable

Generic effect/container-aware traversal and sequencing while retaining the input shape.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import category/traversable</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/category/traversable/source/">View source</a><a href="/packages/search/?q=%2Bcategory/traversable">Search module</a><a href="/reference-sources/category/traversable.cinch" download="category/traversable.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [category/applicative](category/applicative.md), [category/monad](category/monad.md).

<details class="doc-notes"><summary>Module notes</summary>

Category.Traversable: the traversal class over containers.

Class shape: `Traversable (t :: Type -> Type)` with the two
mathematical methods at the applied container:
  traverse :: (a -> f b) -> t a -> f (t b)
  sequence :: t (f a) -> f (t a)
The effect constructor `f` is quantified per method under its
`Applicative f` constraint (a class constraint entails nothing, so
the constraint is stated on each method). The defunctionalized
six-parameter scaffolding (`Traversable t x g h tg hs`) is gone,
`hs`-duplicates-`h` and all: higher-kinded parameters landed and
the class is the mathematical one now.

The instances below are written against the effect's Applicative
dictionary (`pure`/`lift-a2`), so one instance serves every effect.
For `Result` and `Option` this preserves the tested short-circuit
order exactly: their applicatives are left-biased and the
combinations nest in traversal order, so the returned error is
always the FIRST error in traversal order (asserted over sample
values in seed/tests/lib_foldable.rs).

Instance homes. List and Option got theirs at the prelude split
(Data.List/Data.Option). NonEmpty's instance lives with its type in
Data/NonEmpty.cinch and reuses the List instance on the tail.

import category/applicative
import category/monad

signature Traversable (t: Type -> Type)
  traverse: forall f a b. (app: Applicative f) => (a -> f b) -> t a -> f (t b)
  sequence: forall f a. (app: Applicative f) => t (f a) -> f (t a)

------------------------------------------------------------------
The free combinators. Each states its constraints (the class has no
default methods) and reaches the container through the class
method, so a new instance inherits all of them.

`sequence-a` is `sequence` under its `Applicative` spelling: base
keeps both names for the one function, because the traversal only
ever needed the effect's `Applicative`.
sequence-a: forall t f a. (trav: Traversable t, app: Applicative f) => t (f a) -> f (t a)
sequence-a xs = sequence xs

`for` is `traverse` with the container first, so a call reads as a
walk over the container.
for: forall t f a b. (trav: Traversable t, app: Applicative f) => t a -> (a -> f b) -> f (t b)
for xs f = traverse f xs

`map-m`/`for-m` are the monadic traversals (base's `mapM`/`forM`).
Beyond the container they state two constraints on the effect: its
`Applicative`, whose dictionary the traversal actually threads, and
its `Monad`, which is the vocabulary these names belong to. Both
are named because a `Monad` does not entail an `Applicative` (the
no-superbundle rule) and the traversal needs the latter.
map-m: forall t m a b. (trav: Traversable t, mon: Monad m, app: Applicative m) => (a -> m b) -> t a -> m (t b)
map-m f xs = traverse f xs

for-m: forall t m a b. (trav: Traversable t, mon: Monad m, app: Applicative m) => t a -> (a -> m b) -> m (t b)
for-m xs f = map-m f xs

</details>

<details class="doc-synopsis" open><summary>Synopsis (7 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#c-Traversable">Traversable</a><code class="syn-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Traversable</strong> <span class="tok-variable">t</span></code></li><li class="syn-sub"><a class="syn-name" href="#m-Traversable-traverse">traverse</a><code class="syn-sig"><strong class="tok-variable">traverse</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (f: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). (dict: category/traversable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/traversable/#c-Traversable" title="Traversable">Traversable</a> t, app: category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> f) =&gt; ((a -&gt; (f b)) -&gt; ((t a) -&gt; (f (t b))))</code></li><li class="syn-sub"><a class="syn-name" href="#m-Traversable-sequence">sequence</a><code class="syn-sig"><strong class="tok-variable">sequence</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (f: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (dict: category/traversable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/traversable/#c-Traversable" title="Traversable">Traversable</a> t, app: category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> f) =&gt; ((t (f a)) -&gt; (f (t a)))</code></li><li><a class="syn-name" href="#v-for">for</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">for</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (f: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). (trav: category/traversable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/traversable/#c-Traversable" title="Traversable">Traversable</a> t, app: category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> f) =&gt; ((t a) -&gt; ((a -&gt; (f b)) -&gt; (f (t b))))</code></li><li><a class="syn-name" href="#v-for-m">for-m</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">for-m</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (m: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). (trav: category/traversable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/traversable/#c-Traversable" title="Traversable">Traversable</a> t, mon: category/monad.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/monad/#c-Monad" title="Monad">Monad</a> m, app: category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> m) =&gt; ((t a) -&gt; ((a -&gt; (m b)) -&gt; (m (t b))))</code></li><li><a class="syn-name" href="#v-map-m">map-m</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">map-m</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (m: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). (trav: category/traversable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/traversable/#c-Traversable" title="Traversable">Traversable</a> t, mon: category/monad.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/monad/#c-Monad" title="Monad">Monad</a> m, app: category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> m) =&gt; ((a -&gt; (m b)) -&gt; ((t a) -&gt; (m (t b))))</code></li><li><a class="syn-name" href="#v-sequence-a">sequence-a</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sequence-a</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (f: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (trav: category/traversable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/traversable/#c-Traversable" title="Traversable">Traversable</a> t, app: category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> f) =&gt; ((t (f a)) -&gt; (f (t a)))</code></li></ul>
</details>

# Signatures

<article class="doc-entry" id="c-Traversable">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Traversable</strong> <span class="tok-variable">t</span></code><span class="doc-sig-links"><a href="#c-Traversable" title="Permalink">#</a><a href="/packages/stdlib/category/traversable/source/#L29" title="View source at line 29">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Methods</h4><ul><li id="m-Traversable-traverse"><div class="doc-method-row"><code><strong class="tok-variable">traverse</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (f: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). (dict: category/traversable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/traversable/#c-Traversable" title="Traversable">Traversable</a> t, app: category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> f) =&gt; ((a -&gt; (f b)) -&gt; ((t a) -&gt; (f (t b))))</code><span class="doc-sig-links"><a href="#m-Traversable-traverse" title="Permalink">#</a><a href="/packages/stdlib/category/traversable/source/#L30">Source</a></span></div></li><li id="m-Traversable-sequence"><div class="doc-method-row"><code><strong class="tok-variable">sequence</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (f: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (dict: category/traversable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/traversable/#c-Traversable" title="Traversable">Traversable</a> t, app: category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> f) =&gt; ((t (f a)) -&gt; (f (t a)))</code><span class="doc-sig-links"><a href="#m-Traversable-sequence" title="Permalink">#</a><a href="/packages/stdlib/category/traversable/source/#L31">Source</a></span></div></li></ul></div>
<details class="doc-instances"><summary>Instances (2)</summary><ul><li><code>category/traversable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/traversable/#c-Traversable" title="Traversable">Traversable</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/list/#instances">data/list</a></span></li><li><code>category/traversable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/traversable/#c-Traversable" title="Traversable">Traversable</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/option/#instances">data/option</a></span></li></ul></details>
</div>
</article>

# Values

<article class="doc-entry" id="v-for">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">for</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (f: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). (trav: category/traversable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/traversable/#c-Traversable" title="Traversable">Traversable</a> t, app: category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> f) =&gt; ((t a) -&gt; ((a -&gt; (f b)) -&gt; (f (t b))))</code><span class="doc-sig-links"><a href="#v-for" title="Permalink">#</a><a href="/packages/stdlib/category/traversable/source/#L46" title="View source at line 46">Source</a></span></div>
<div class="doc-body">

`for` is `traverse` with the container first, so a call reads as a
walk over the container.

</div>
</article>

<article class="doc-entry" id="v-for-m">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">for-m</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (m: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). (trav: category/traversable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/traversable/#c-Traversable" title="Traversable">Traversable</a> t, mon: category/monad.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/monad/#c-Monad" title="Monad">Monad</a> m, app: category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> m) =&gt; ((t a) -&gt; ((a -&gt; (m b)) -&gt; (m (t b))))</code><span class="doc-sig-links"><a href="#v-for-m" title="Permalink">#</a><a href="/packages/stdlib/category/traversable/source/#L58" title="View source at line 58">Source</a></span></div>
</article>

<article class="doc-entry" id="v-map-m">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">map-m</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (m: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). (trav: category/traversable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/traversable/#c-Traversable" title="Traversable">Traversable</a> t, mon: category/monad.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/monad/#c-Monad" title="Monad">Monad</a> m, app: category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> m) =&gt; ((a -&gt; (m b)) -&gt; ((t a) -&gt; (m (t b))))</code><span class="doc-sig-links"><a href="#v-map-m" title="Permalink">#</a><a href="/packages/stdlib/category/traversable/source/#L55" title="View source at line 55">Source</a></span></div>
<div class="doc-body">

`map-m`/`for-m` are the monadic traversals (base's `mapM`/`forM`).
Beyond the container they state two constraints on the effect: its
`Applicative`, whose dictionary the traversal actually threads, and
its `Monad`, which is the vocabulary these names belong to. Both
are named because a `Monad` does not entail an `Applicative` (the
no-superbundle rule) and the traversal needs the latter.

</div>
</article>

<article class="doc-entry" id="v-sequence-a">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sequence-a</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (f: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (trav: category/traversable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/traversable/#c-Traversable" title="Traversable">Traversable</a> t, app: category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> f) =&gt; ((t (f a)) -&gt; (f (t a)))</code><span class="doc-sig-links"><a href="#v-sequence-a" title="Permalink">#</a><a href="/packages/stdlib/category/traversable/source/#L41" title="View source at line 41">Source</a></span></div>
<div class="doc-body">

`sequence-a` is `sequence` under its `Applicative` spelling: base
keeps both names for the one function, because the traversal only
ever needed the effect's `Applicative`.

</div>
</article>
