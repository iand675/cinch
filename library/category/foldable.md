# category/foldable

Generic folds, conversion to lists, size/emptiness, and related operations over container instances.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import category/foldable</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/category/foldable/source/">View source</a><a href="/packages/search/?q=%2Bcategory/foldable">Search module</a><a href="/reference-sources/category/foldable.cinch" download="category/foldable.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [algebra/monoid](algebra/monoid.md), [algebra/semigroup](algebra/semigroup.md), [algebra/semiring](algebra/semiring.md), [data/core](data/core.md), [data/ordering](data/ordering.md), [relation/eq](relation/eq.md), [relation/ord](relation/ord.md).

<details class="doc-notes"><summary>Module notes</summary>

Category.Foldable: the fold class over containers.

Class shape: `Foldable (t :: Type -> Type)` with `foldr`, `foldl`,
`to-list`, `null` and `length` at the applied container `t a`. The
defunctionalized two-parameter scaffolding (`Foldable t a`) that
this module carried is gone: higher-kinded parameters landed and the
class is the mathematical one now. The methods have exactly their
mathematical meanings at every instance.

`to-list`/`null`/`length` agree with the fold at every lawful
instance (`foldr Cons Nil (to-list xs) == to-list xs`, `length` is
the `to-list` length, `null` is the empty check); the semantics
tests in seed/tests/lib_foldable.rs carry them over sample
values for List, Option and NonEmpty.

Instance homes. The ownership rule is "instances live with their
type" (design/base-library.md). The List and Option instances got
theirs at the prelude split (Data.List/Data.Option). NonEmpty's
instance lives with its type in Data/NonEmpty.cinch.

The free combinators below the class are the folds `base` spells as
methods or helpers. The class has no default methods, so each one is
a free function stating its constraints (the `sum-list`/`enum-from-to`
scheme), and each reaches a container only through the class methods,
so one definition serves every instance. The partial ones
(`fold-right1`, `fold-left1`, `maximum`, `minimum`, `maximum-by`,
`minimum-by`) report an empty container as `None` (the prelude's
partiality convention). They are reached with an explicit `import
Category.Foldable`: the facade re-exports no class home, and
`Data.List` deliberately carries no concrete twin of them (reported
to the lead with this slice).

import data/core
import data/ordering
import relation/eq
import relation/ord
import algebra/semigroup
import algebra/monoid
import algebra/semiring

signature Foldable (t: Type -> Type)
  foldr: forall a b. (a -> b -> b) -> b -> t a -> b
  foldl: forall a b. (b -> a -> b) -> b -> t a -> b
  to-list: forall a. t a -> List a
  null: forall a. t a -> Bool
  length: forall a. t a -> Int

------------------------------------------------------------------
The free combinators. Each states its constraints and walks the
container through the class methods, so a new instance inherits all
of them with no further code.

`fold-map`: map every element into a monoid and combine with `<>`,
starting from `mempty`. The empty container therefore gives the
identity, never an absent value. Both constraints are stated: the
identity comes from `Monoid` and the combination from
`Semigroup`, and a `Monoid` does not entail a `Semigroup` (the
no-superbundle rule; the same pair Data.Const's Applicative
instance states).
The combination is `Monoid`'s `mconcat` over the mapped elements, so
a carrier with a one-pass combine (String) uses it and every other
one gets the balanced fold; a right fold of `<>` re-copies the
accumulated suffix at every element for a `<>` that copies.
fold-map: forall t a m. (fold: Foldable t, mon: Monoid m, sg: Semigroup m) => (a -> m) -> t a -> m
fold-map f xs = mconcat (foldr (\y acc -> Cons (f y) acc) Nil xs)

`fold-right1`/`fold-left1`: the fold with an element of the
container as its seed, so an empty container has nothing to return.
The right form seeds with the first element and folds the tail into
it. The left form folds the original container once, using its
first element as the accumulator. Both names are `base`'s `foldr1`/`foldl1` spelled the way
a name may be spelled here (a digit cannot follow the dash).
fold-right1: forall t a. (fold: Foldable t) => (a -> a -> a) -> t a -> Option a
fold-right1 f xs = case to-list xs of
  Nil -> None
  Cons y ys -> Some (fold-right1-into f y ys)

fold-left1: forall t a. (fold: Foldable t) => (a -> a -> a) -> t a -> Option a
fold-left1 f xs = foldl (\acc y -> case acc of { None -> Some y; Some value -> Some (f value y) }) None xs

Private: the `foldr1` walk over the tail, seeded with the first
element.
fold-right1-into: forall a. (a -> a -> a) -> a -> List a -> a
fold-right1-into f seed rest = case rest of
  Nil -> seed
  Cons y ys -> f seed (fold-right1-into f y ys)

`any`/`all`: a predicate decided over the whole container. The
names collide with nothing: `Data.Bool`'s `and`/`or` are the binary
operations `Bool -> Bool -> Bool`, these take a predicate and a
container. The walk is the class `foldr`, which this language
evaluates strictly in its recursive position, so every element is
visited; the answer is the same, the short-circuit is not there.
any: forall t a. (fold: Foldable t) => (a -> Bool) -> t a -> Bool
any p xs = foldr (\y acc -> if p y then True else acc) False xs

all: forall t a. (fold: Foldable t) => (a -> Bool) -> t a -> Bool
all p xs = foldr (\y acc -> if p y then acc else False) True xs

`elem`: membership under `Eq`, in `base`'s argument order (the
element, then the container).
elem: forall t a. (fold: Foldable t, ea: Eq a) => a -> t a -> Bool
elem x xs = any (\y -> y == x) xs

not-elem: forall t a. (fold: Foldable t, ea: Eq a) => a -> t a -> Bool
not-elem x xs = if elem x xs then False else True

`find`: the first element the predicate accepts, or `None`. The
predicate does the deciding, so no `Eq` constraint is stated (the
same reason `base`'s `find` takes a predicate).
find: forall t a. (fold: Foldable t) => (a -> Bool) -> t a -> Option a
find p xs = find-list p (to-list xs)

Private: the list-level search the container search materializes
into.
find-list: forall a. (a -> Bool) -> List a -> Option a
find-list p xs = case xs of
  Nil -> None
  Cons y ys -> if p y then Some y else find-list p ys

`sum`/`product`: the container's additive or multiplicative
combination. The constraint is `Semiring`, not `Add`: an empty
container needs an identity to return and `Add` carries none, while
`Semiring`'s `zero`/`one` are exactly the two identities
(Algebra.Semiring). `sum-list` (Data.List) is the seeded list twin
of `sum`: the same walk with an explicit starting value.
sum: forall t a. (fold: Foldable t, sr: Semiring a) => t a -> a
sum xs = foldr (\y acc -> add y acc) zero xs

product: forall t a. (fold: Foldable t, sr: Semiring a) => t a -> a
product xs = foldr (\y acc -> mul y acc) one xs

`concat`: the monoid fold over the container's elements, so
`List String` gives a `String` and `List (List a)` a `List a`. The
identity keeps the empty container meaningful; the combination is
`mconcat` (see `fold-map`), whose `Semigroup` is stated separately
(a `Monoid` entails nothing).
concat: forall t a. (fold: Foldable t, mon: Monoid a, sg: Semigroup a) => t a -> a
concat xs = mconcat (to-list xs)

`maximum`/`minimum`: partial over an empty container (an `Option`
value), and decided by comparison rather than position, so an
element before the greatest one still wins when it is greater. A
tie keeps the first element for `minimum` and the last one for
`maximum`, exactly as `base`'s `min`/`max` do. The `-by` forms take
the comparator, so non-`Ord` shapes and keys compare too.
maximum: forall t a. (fold: Foldable t, oa: Ord a) => t a -> Option a
maximum xs = fold-right1 larger xs

minimum: forall t a. (fold: Foldable t, oa: Ord a) => t a -> Option a
minimum xs = fold-right1 smaller xs

maximum-by: forall t a. (fold: Foldable t) => (a -> a -> Ordering) -> t a -> Option a
maximum-by cmp xs = fold-right1 (better cmp) xs

minimum-by: forall t a. (fold: Foldable t) => (a -> a -> Ordering) -> t a -> Option a
minimum-by cmp xs = fold-right1 (worse cmp) xs

Private: the four comparisons the `Ord` walks and the comparator
walks share. Each keeps the element the comparison favours and, on
a tie, the one `base`'s `min`/`max`/`minBy`/`maxBy` keep.
larger: forall a. (oa: Ord a) => a -> a -> a
larger x y = if y < x then x else y

smaller: forall a. (oa: Ord a) => a -> a -> a
smaller x y = if y < x then y else x

better: forall a. (a -> a -> Ordering) -> a -> a -> a
better cmp x y = case cmp x y of
  GT -> x
  _ -> y

worse: forall a. (a -> a -> Ordering) -> a -> a -> a
worse cmp x y = case cmp x y of
  GT -> y
  _ -> x

</details>

<details class="doc-synopsis"><summary>Synopsis (27 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#c-Foldable">Foldable</a><code class="syn-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Foldable</strong> <span class="tok-variable">t</span></code></li><li class="syn-sub"><a class="syn-name" href="#m-Foldable-foldr">foldr</a><code class="syn-sig"><strong class="tok-variable">foldr</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). (dict: category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> t) =&gt; ((a -&gt; (b -&gt; b)) -&gt; (b -&gt; ((t a) -&gt; b)))</code></li><li class="syn-sub"><a class="syn-name" href="#m-Foldable-foldl">foldl</a><code class="syn-sig"><strong class="tok-variable">foldl</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). (dict: category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> t) =&gt; ((b -&gt; (a -&gt; b)) -&gt; (b -&gt; ((t a) -&gt; b)))</code></li><li class="syn-sub"><a class="syn-name" href="#m-Foldable-to-list">to-list</a><code class="syn-sig"><strong class="tok-variable">to-list</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (dict: category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> t) =&gt; ((t a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a))</code></li><li class="syn-sub"><a class="syn-name" href="#m-Foldable-null">null</a><code class="syn-sig"><strong class="tok-variable">null</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (dict: category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> t) =&gt; ((t a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)</code></li><li class="syn-sub"><a class="syn-name" href="#m-Foldable-length">length</a><code class="syn-sig"><strong class="tok-variable">length</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (dict: category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> t) =&gt; ((t a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a>)</code></li><li><a class="syn-name" href="#v-all">all</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">all</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (fold: category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> t) =&gt; ((a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((t a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code></li><li><a class="syn-name" href="#v-any">any</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">any</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (fold: category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> t) =&gt; ((a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((t a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code></li><li><a class="syn-name" href="#v-better">better</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">better</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((a -&gt; (a -&gt; data/ordering.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/ordering/" title="Ordering">Ordering</a>)) -&gt; (a -&gt; (a -&gt; a)))</code></li><li><a class="syn-name" href="#v-concat">concat</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">concat</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (fold: category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> t, mon: algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> a, sg: algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> a) =&gt; ((t a) -&gt; a)</code></li><li><a class="syn-name" href="#v-elem">elem</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">elem</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (fold: category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> t, ea: relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> a) =&gt; (a -&gt; ((t a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code></li><li><a class="syn-name" href="#v-find">find</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">find</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (fold: category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> t) =&gt; ((a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((t a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)))</code></li><li><a class="syn-name" href="#v-find-list">find-list</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">find-list</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)))</code></li><li><a class="syn-name" href="#v-fold-left1">fold-left1</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">fold-left1</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (fold: category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> t) =&gt; ((a -&gt; (a -&gt; a)) -&gt; ((t a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)))</code></li><li><a class="syn-name" href="#v-fold-map">fold-map</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">fold-map</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (m: <span class="tok-constructor">Type</span>). (fold: category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> t, mon: algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> m, sg: algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> m) =&gt; ((a -&gt; m) -&gt; ((t a) -&gt; m))</code></li><li><a class="syn-name" href="#v-fold-right1">fold-right1</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">fold-right1</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (fold: category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> t) =&gt; ((a -&gt; (a -&gt; a)) -&gt; ((t a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)))</code></li><li><a class="syn-name" href="#v-fold-right1-into">fold-right1-into</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">fold-right1-into</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((a -&gt; (a -&gt; a)) -&gt; (a -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; a)))</code></li><li><a class="syn-name" href="#v-larger">larger</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">larger</strong> :: forall (a: <span class="tok-constructor">Type</span>). (oa: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; (a -&gt; (a -&gt; a))</code></li><li><a class="syn-name" href="#v-maximum">maximum</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">maximum</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (fold: category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> t, oa: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; ((t a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a))</code></li><li><a class="syn-name" href="#v-maximum-by">maximum-by</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">maximum-by</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (fold: category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> t) =&gt; ((a -&gt; (a -&gt; data/ordering.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/ordering/" title="Ordering">Ordering</a>)) -&gt; ((t a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)))</code></li><li><a class="syn-name" href="#v-minimum">minimum</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">minimum</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (fold: category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> t, oa: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; ((t a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a))</code></li><li><a class="syn-name" href="#v-minimum-by">minimum-by</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">minimum-by</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (fold: category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> t) =&gt; ((a -&gt; (a -&gt; data/ordering.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/ordering/" title="Ordering">Ordering</a>)) -&gt; ((t a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)))</code></li><li><a class="syn-name" href="#v-not-elem">not-elem</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">not-elem</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (fold: category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> t, ea: relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> a) =&gt; (a -&gt; ((t a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code></li><li><a class="syn-name" href="#v-product">product</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">product</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (fold: category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> t, sr: algebra/semiring.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semiring/#c-Semiring" title="Semiring">Semiring</a> a) =&gt; ((t a) -&gt; a)</code></li><li><a class="syn-name" href="#v-smaller">smaller</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">smaller</strong> :: forall (a: <span class="tok-constructor">Type</span>). (oa: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; (a -&gt; (a -&gt; a))</code></li><li><a class="syn-name" href="#v-sum">sum</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sum</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (fold: category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> t, sr: algebra/semiring.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semiring/#c-Semiring" title="Semiring">Semiring</a> a) =&gt; ((t a) -&gt; a)</code></li><li><a class="syn-name" href="#v-worse">worse</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">worse</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((a -&gt; (a -&gt; data/ordering.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/ordering/" title="Ordering">Ordering</a>)) -&gt; (a -&gt; (a -&gt; a)))</code></li></ul>
</details>

# Signatures

<article class="doc-entry" id="c-Foldable">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Foldable</strong> <span class="tok-variable">t</span></code><span class="doc-sig-links"><a href="#c-Foldable" title="Permalink">#</a><a href="/packages/stdlib/category/foldable/source/#L41" title="View source at line 41">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Methods</h4><ul><li id="m-Foldable-foldr"><div class="doc-method-row"><code><strong class="tok-variable">foldr</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). (dict: category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> t) =&gt; ((a -&gt; (b -&gt; b)) -&gt; (b -&gt; ((t a) -&gt; b)))</code><span class="doc-sig-links"><a href="#m-Foldable-foldr" title="Permalink">#</a><a href="/packages/stdlib/category/foldable/source/#L42">Source</a></span></div></li><li id="m-Foldable-foldl"><div class="doc-method-row"><code><strong class="tok-variable">foldl</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). (dict: category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> t) =&gt; ((b -&gt; (a -&gt; b)) -&gt; (b -&gt; ((t a) -&gt; b)))</code><span class="doc-sig-links"><a href="#m-Foldable-foldl" title="Permalink">#</a><a href="/packages/stdlib/category/foldable/source/#L43">Source</a></span></div></li><li id="m-Foldable-to-list"><div class="doc-method-row"><code><strong class="tok-variable">to-list</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (dict: category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> t) =&gt; ((t a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a))</code><span class="doc-sig-links"><a href="#m-Foldable-to-list" title="Permalink">#</a><a href="/packages/stdlib/category/foldable/source/#L44">Source</a></span></div></li><li id="m-Foldable-null"><div class="doc-method-row"><code><strong class="tok-variable">null</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (dict: category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> t) =&gt; ((t a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)</code><span class="doc-sig-links"><a href="#m-Foldable-null" title="Permalink">#</a><a href="/packages/stdlib/category/foldable/source/#L45">Source</a></span></div></li><li id="m-Foldable-length"><div class="doc-method-row"><code><strong class="tok-variable">length</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (dict: category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> t) =&gt; ((t a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a>)</code><span class="doc-sig-links"><a href="#m-Foldable-length" title="Permalink">#</a><a href="/packages/stdlib/category/foldable/source/#L46">Source</a></span></div></li></ul></div>
<details class="doc-instances"><summary>Instances (3)</summary><ul><li><code>category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/array/#instances">data/array</a></span></li><li><code>category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/list/#instances">data/list</a></span></li><li><code>category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/option/#instances">data/option</a></span></li></ul></details>
</div>
</article>

# Values

<article class="doc-entry" id="v-all">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">all</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (fold: category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> t) =&gt; ((a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((t a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code><span class="doc-sig-links"><a href="#v-all" title="Permalink">#</a><a href="/packages/stdlib/category/foldable/source/#L97" title="View source at line 97">Source</a></span></div>
</article>

<article class="doc-entry" id="v-any">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">any</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (fold: category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> t) =&gt; ((a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((t a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code><span class="doc-sig-links"><a href="#v-any" title="Permalink">#</a><a href="/packages/stdlib/category/foldable/source/#L94" title="View source at line 94">Source</a></span></div>
<div class="doc-body">

`any`/`all`: a predicate decided over the whole container. The
names collide with nothing: `Data.Bool`'s `and`/`or` are the binary
operations `Bool -> Bool -> Bool`, these take a predicate and a
container. The walk is the class `foldr`, which this language
evaluates strictly in its recursive position, so every element is
visited; the answer is the same, the short-circuit is not there.

</div>
</article>

<article class="doc-entry" id="v-better">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">better</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((a -&gt; (a -&gt; data/ordering.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/ordering/" title="Ordering">Ordering</a>)) -&gt; (a -&gt; (a -&gt; a)))</code><span class="doc-sig-links"><a href="#v-better" title="Permalink">#</a><a href="/packages/stdlib/category/foldable/source/#L168" title="View source at line 168">Source</a></span></div>
</article>

<article class="doc-entry" id="v-concat">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">concat</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (fold: category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> t, mon: algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> a, sg: algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> a) =&gt; ((t a) -&gt; a)</code><span class="doc-sig-links"><a href="#v-concat" title="Permalink">#</a><a href="/packages/stdlib/category/foldable/source/#L138" title="View source at line 138">Source</a></span></div>
<div class="doc-body">

`concat`: the monoid fold over the container's elements, so
`List String` gives a `String` and `List (List a)` a `List a`. The
identity keeps the empty container meaningful; the combination is
`mconcat` (see `fold-map`), whose `Semigroup` is stated separately
(a `Monoid` entails nothing).

</div>
</article>

<article class="doc-entry" id="v-elem">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">elem</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (fold: category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> t, ea: relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> a) =&gt; (a -&gt; ((t a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code><span class="doc-sig-links"><a href="#v-elem" title="Permalink">#</a><a href="/packages/stdlib/category/foldable/source/#L102" title="View source at line 102">Source</a></span></div>
<div class="doc-body">

`elem`: membership under `Eq`, in `base`'s argument order (the
element, then the container).

</div>
</article>

<article class="doc-entry" id="v-find">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">find</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (fold: category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> t) =&gt; ((a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((t a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)))</code><span class="doc-sig-links"><a href="#v-find" title="Permalink">#</a><a href="/packages/stdlib/category/foldable/source/#L111" title="View source at line 111">Source</a></span></div>
<div class="doc-body">

`find`: the first element the predicate accepts, or `None`. The
predicate does the deciding, so no `Eq` constraint is stated (the
same reason `base`'s `find` takes a predicate).

</div>
</article>

<article class="doc-entry" id="v-find-list">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">find-list</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)))</code><span class="doc-sig-links"><a href="#v-find-list" title="Permalink">#</a><a href="/packages/stdlib/category/foldable/source/#L116" title="View source at line 116">Source</a></span></div>
<div class="doc-body">

Private: the list-level search the container search materializes
into.

</div>
</article>

<article class="doc-entry" id="v-fold-left1">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">fold-left1</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (fold: category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> t) =&gt; ((a -&gt; (a -&gt; a)) -&gt; ((t a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)))</code><span class="doc-sig-links"><a href="#v-fold-left1" title="Permalink">#</a><a href="/packages/stdlib/category/foldable/source/#L78" title="View source at line 78">Source</a></span></div>
</article>

<article class="doc-entry" id="v-fold-map">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">fold-map</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (m: <span class="tok-constructor">Type</span>). (fold: category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> t, mon: algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> m, sg: algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> m) =&gt; ((a -&gt; m) -&gt; ((t a) -&gt; m))</code><span class="doc-sig-links"><a href="#v-fold-map" title="Permalink">#</a><a href="/packages/stdlib/category/foldable/source/#L64" title="View source at line 64">Source</a></span></div>
<div class="doc-body">

`fold-map`: map every element into a monoid and combine with `<>`,
starting from `mempty`. The empty container therefore gives the
identity, never an absent value. Both constraints are stated: the
identity comes from `Monoid` and the combination from
`Semigroup`, and a `Monoid` does not entail a `Semigroup` (the
no-superbundle rule; the same pair Data.Const's Applicative
instance states).
The combination is `Monoid`'s `mconcat` over the mapped elements, so
a carrier with a one-pass combine (String) uses it and every other
one gets the balanced fold; a right fold of `<>` re-copies the
accumulated suffix at every element for a `<>` that copies.

</div>
</article>

<article class="doc-entry" id="v-fold-right1">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">fold-right1</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (fold: category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> t) =&gt; ((a -&gt; (a -&gt; a)) -&gt; ((t a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)))</code><span class="doc-sig-links"><a href="#v-fold-right1" title="Permalink">#</a><a href="/packages/stdlib/category/foldable/source/#L73" title="View source at line 73">Source</a></span></div>
<div class="doc-body">

`fold-right1`/`fold-left1`: the fold with an element of the
container as its seed, so an empty container has nothing to return.
The right form seeds with the first element and folds the tail into
it. The left form folds the original container once, using its
first element as the accumulator. Both names are `base`'s `foldr1`/`foldl1` spelled the way
a name may be spelled here (a digit cannot follow the dash).

</div>
</article>

<article class="doc-entry" id="v-fold-right1-into">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">fold-right1-into</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((a -&gt; (a -&gt; a)) -&gt; (a -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; a)))</code><span class="doc-sig-links"><a href="#v-fold-right1-into" title="Permalink">#</a><a href="/packages/stdlib/category/foldable/source/#L83" title="View source at line 83">Source</a></span></div>
<div class="doc-body">

Private: the `foldr1` walk over the tail, seeded with the first
element.

</div>
</article>

<article class="doc-entry" id="v-larger">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">larger</strong> :: forall (a: <span class="tok-constructor">Type</span>). (oa: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; (a -&gt; (a -&gt; a))</code><span class="doc-sig-links"><a href="#v-larger" title="Permalink">#</a><a href="/packages/stdlib/category/foldable/source/#L162" title="View source at line 162">Source</a></span></div>
<div class="doc-body">

Private: the four comparisons the `Ord` walks and the comparator
walks share. Each keeps the element the comparison favours and, on
a tie, the one `base`'s `min`/`max`/`minBy`/`maxBy` keep.

</div>
</article>

<article class="doc-entry" id="v-maximum">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">maximum</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (fold: category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> t, oa: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; ((t a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a))</code><span class="doc-sig-links"><a href="#v-maximum" title="Permalink">#</a><a href="/packages/stdlib/category/foldable/source/#L147" title="View source at line 147">Source</a></span></div>
<div class="doc-body">

`maximum`/`minimum`: partial over an empty container (an `Option`
value), and decided by comparison rather than position, so an
element before the greatest one still wins when it is greater. A
tie keeps the first element for `minimum` and the last one for
`maximum`, exactly as `base`'s `min`/`max` do. The `-by` forms take
the comparator, so non-`Ord` shapes and keys compare too.

</div>
</article>

<article class="doc-entry" id="v-maximum-by">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">maximum-by</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (fold: category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> t) =&gt; ((a -&gt; (a -&gt; data/ordering.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/ordering/" title="Ordering">Ordering</a>)) -&gt; ((t a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)))</code><span class="doc-sig-links"><a href="#v-maximum-by" title="Permalink">#</a><a href="/packages/stdlib/category/foldable/source/#L153" title="View source at line 153">Source</a></span></div>
</article>

<article class="doc-entry" id="v-minimum">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">minimum</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (fold: category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> t, oa: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; ((t a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a))</code><span class="doc-sig-links"><a href="#v-minimum" title="Permalink">#</a><a href="/packages/stdlib/category/foldable/source/#L150" title="View source at line 150">Source</a></span></div>
</article>

<article class="doc-entry" id="v-minimum-by">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">minimum-by</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (fold: category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> t) =&gt; ((a -&gt; (a -&gt; data/ordering.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/ordering/" title="Ordering">Ordering</a>)) -&gt; ((t a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)))</code><span class="doc-sig-links"><a href="#v-minimum-by" title="Permalink">#</a><a href="/packages/stdlib/category/foldable/source/#L156" title="View source at line 156">Source</a></span></div>
</article>

<article class="doc-entry" id="v-not-elem">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">not-elem</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (fold: category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> t, ea: relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> a) =&gt; (a -&gt; ((t a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code><span class="doc-sig-links"><a href="#v-not-elem" title="Permalink">#</a><a href="/packages/stdlib/category/foldable/source/#L105" title="View source at line 105">Source</a></span></div>
</article>

<article class="doc-entry" id="v-product">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">product</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (fold: category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> t, sr: algebra/semiring.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semiring/#c-Semiring" title="Semiring">Semiring</a> a) =&gt; ((t a) -&gt; a)</code><span class="doc-sig-links"><a href="#v-product" title="Permalink">#</a><a href="/packages/stdlib/category/foldable/source/#L130" title="View source at line 130">Source</a></span></div>
</article>

<article class="doc-entry" id="v-smaller">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">smaller</strong> :: forall (a: <span class="tok-constructor">Type</span>). (oa: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; (a -&gt; (a -&gt; a))</code><span class="doc-sig-links"><a href="#v-smaller" title="Permalink">#</a><a href="/packages/stdlib/category/foldable/source/#L165" title="View source at line 165">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sum">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sum</strong> :: forall (t: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (fold: category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> t, sr: algebra/semiring.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semiring/#c-Semiring" title="Semiring">Semiring</a> a) =&gt; ((t a) -&gt; a)</code><span class="doc-sig-links"><a href="#v-sum" title="Permalink">#</a><a href="/packages/stdlib/category/foldable/source/#L127" title="View source at line 127">Source</a></span></div>
<div class="doc-body">

`sum`/`product`: the container's additive or multiplicative
combination. The constraint is `Semiring`, not `Add`: an empty
container needs an identity to return and `Add` carries none, while
`Semiring`'s `zero`/`one` are exactly the two identities
(Algebra.Semiring). `sum-list` (Data.List) is the seeded list twin
of `sum`: the same walk with an explicit starting value.

</div>
</article>

<article class="doc-entry" id="v-worse">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">worse</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((a -&gt; (a -&gt; data/ordering.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/ordering/" title="Ordering">Ordering</a>)) -&gt; (a -&gt; (a -&gt; a)))</code><span class="doc-sig-links"><a href="#v-worse" title="Permalink">#</a><a href="/packages/stdlib/category/foldable/source/#L173" title="View source at line 173">Source</a></span></div>
</article>
