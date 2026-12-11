# data/option

Optional values with None and Some, plus combinators for propagating or consuming absence.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import data/option</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/data/option/source/">View source</a><a href="/packages/search/?q=%2Bdata/option">Search module</a><a href="/reference-sources/data/option.cinch" download="data/option.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [algebra/monoid](algebra/monoid.md), [algebra/semigroup](algebra/semigroup.md), [category/alternative](category/alternative.md), [category/applicative](category/applicative.md), [category/foldable](category/foldable.md), [category/functor](category/functor.md), [category/monad](category/monad.md), [category/traversable](category/traversable.md), [data/core](data/core.md), [effect/sequencing](effect/sequencing.md), [relation/eq](relation/eq.md), [relation/ord](relation/ord.md).

<details class="doc-notes"><summary>Module notes</summary>

Data.Option: the optional value: `None` or `Some x`.

Module scheme (design/base-library.md): `Data.*` homes are the
concrete types; every instance lives with its type, so the instance
family for `Option` is here (the parked-instance deviation of D159
is over). The class modules own only their structural instances.

The D22 sequencing provider (`OptionSequencing`) is a property of
the container, so its provider instance is here too: one instance
per provider class keeps `do` selection order-independent (decision
D22; the classes live in Effect.Sequencing).

`Data.Option` reaches `List`, `Nil` and `Cons` through `Data.Core`
(which declares them), so it does not import `Data.List` too: a name
imported from two homes is an ambiguity error, and the types live in
exactly one place now.
import data/core
import effect/sequencing (OptionSequencing)
import relation/eq
import relation/ord
import algebra/semigroup
import algebra/monoid
import category/functor
import category/applicative
import category/monad
import category/alternative
import category/foldable
import category/traversable

export Option, None, Some
export maybe, from-option, is-some, is-none, cat-options, map-option, option-to-list, list-to-option, or-else
export maybe-none, maybe-some, from-option-none, from-option-some, is-some-some, is-none-some

`Option`, `None` and `Some` are declared in `Data.Core` and
re-exported here (that module's header says why: this home consumes
a `List` in `cat-options`, and `Data.List` answers an `Option` in
`nth`, so neither home could be checked first). This home carries
the type's instance family and its combinators.

---------------------------------------------------------------------
The combinators: `Data.Maybe`'s folds and conversions, as free
functions beside the class instances below. Every one of them is a
total function: partiality here is `Option` itself, never a fault.
---------------------------------------------------------------------

The fold: the default `d` unless there is a value, which `f`
consumes. The default leads and the function follows, matching
Haskell's `maybe` (`maybe d f o`); parity of argument order is the
point of these combinators, and the option is the thing opened last.
maybe: forall a b. b -> (a -> b) -> Option a -> b
maybe d f o = case o of
  None -> d
  Some x -> f x

The value, or the default when there is none
(`Data.Maybe.fromMaybe`); the default leads for the same reason, and
because the result's type is the default's type.
from-option: forall a. a -> Option a -> a
from-option d o = case o of
  None -> d
  Some x -> x

The presence tests: the tag read, no payload work, no constraint.
is-some: forall a. Option a -> Bool
is-some o = case o of
  None -> False
  Some _ -> True

is-none: forall a. Option a -> Bool
is-none o = case o of
  None -> True
  Some _ -> False

The present values, in order; `None`s drop (`Data.Maybe.catMaybes`).
`List` is nameable here because `Data.Core` declares it ahead of
every home (this function's signature is exactly the cycle that
module exists to break).
cat-options: forall a. List (Option a) -> List a
cat-options xs = case xs of
  Nil -> Nil
  Cons o ys -> case o of
    None -> cat-options ys
    Some x -> Cons x (cat-options ys)

The option's own map, for a caller who has only the prelude: the
`Functor` method of the same name (`map` in Data.List's surface) is
reached through its constraint or with `import Category.Functor`.

```cinch test name=map-some
--- input
main :: Int
main = case map-option (\x -> x + 1) (Some 1) of
  Some n -> n - 2
  None -> 1
--- exit
0
```
map-option: forall a b. (a -> b) -> Option a -> Option b
map-option f o = case o of
  None -> None
  Some x -> Some (f x)

A `Some` is a one-element list and a `None` the empty list
(`Data.Maybe.maybeToList`); `list-to-option` is its left inverse.
option-to-list: forall a. Option a -> List a
option-to-list o = case o of
  None -> Nil
  Some x -> Cons x Nil

The first element, or `None` for the empty list
(`Data.Maybe.listToMaybe`); the tail is deliberately not inspected,
so this is O(1) on any list.
list-to-option: forall a. List a -> Option a
list-to-option xs = case xs of
  Nil -> None
  Cons x _ -> Some x

First success: `None` falls through to the second option, `Some`
keeps the first (`Control.Applicative`'s `(<|>)` for `Option`, which
a prelude-only caller cannot reach: `Alternative` is not in the
implicit surface). The name is the value-fallback one, as in Scala's
`orElse` and this repo's `Text.Json.or-else`; Rust's closure-taking
`or_else` is deliberately not the shape, so an eager second option
is never built.
or-else: forall a. Option a -> Option a -> Option a
or-else o1 o2 = case o1 of
  None -> o2
  Some x -> Some x

instance SeqOption: OptionSequencing
  pure x = Some x
  bind o k = case o of
    None -> None
    Some x -> k x

Option first-some: the leftmost `Some` wins, `None` is ignored
(moved from Algebra.Semigroup at the prelude split; the instance
lives with its type).
instance Semigroup_Option t: Semigroup (Option t)
  (<>) x y = case x of
    None -> y
    Some _ -> x

`None` is the identity (moved from Algebra.Monoid).
instance Monoid_Option t: Monoid (Option t)
  mempty = None

`map` is `Some` under the function; `None` is fixed (moved from
Category.Functor).
instance Functor_Option: Functor Option
  map f o = case o of
    None -> None
    Some x -> Some (f x)
  (<$>) f o = map f o

`pure` is `Some`; application is `None` if either side is (moved
from Category.Applicative).
instance Applicative_Option: Applicative Option
  pure x = Some x
  (<*>) g ox = case g of
    None -> None
    Some f -> case ox of
      None -> None
      Some x -> Some (f x)
  lift-a2 f ox oy = (<*>) (map f ox) oy

The failing case short-circuits: `None >>= k` is `None` (moved
from Category.Monad).
instance Monad_Option: Monad Option
  (>>=) o k = case o of
    None -> None
    Some x -> k x
  join oo = case oo of
    None -> None
    Some o -> o

First success wins: `None <|> y` is `y`, `Some x <|> y` keeps `x`
(moved from Category.Alternative).
instance Alternative_Option: Alternative Option
  empty = None
  (<|>) o1 o2 = case o1 of
    None -> o2
    Some x -> Some x

A `Some` is a one-element container; `None` folds as empty (moved
from Category.Foldable).
instance Foldable_Option: Foldable Option
  foldr f z o = case o of
    None -> z
    Some y -> f y z
  foldl f z o = case o of
    None -> z
    Some y -> f z y
  to-list o = case o of
    None -> Nil
    Some y -> Cons y Nil
  null o = case o of
    None -> True
    Some y -> False
  length o = case o of
    None -> 0
    Some y -> 1

`None` traverses to `pure None`; `Some` carries one effect (moved
from Category.Traversable).
instance Traversable_Option: Traversable Option
  traverse f o = case o of
    None -> pure None
    Some a -> (<*>) (pure (\b -> Some b)) (f a)
  sequence o = traverse (\x -> x) o

instance Eq_Option a: (ea: Eq a) => Eq (Option a)
  (==) x y = case x of
    None -> case y of
      None -> True
      Some _ -> False
    Some a -> case y of
      None -> False
      Some b -> a == b
  (/=) x y = if x == y then False else True

instance Ord_Option a: (ea: Eq a, oa: Ord a) => Ord (Option a)
  (<) x y = case x of
    None -> case y of
      None -> False
      Some _ -> True
    Some a -> case y of
      None -> False
      Some b -> a < b
  (<=) x y = case x of
    None -> True
    Some a -> case y of
      None -> False
      Some b -> a <= b
  (>) x y = y < x
  (>=) x y = y <= x

---------------------------------------------------------------------
Machine-checked Option combinator laws (erased at runtime).
---------------------------------------------------------------------

#[simp]
proof maybe-none: forall a b. (d: b) -> (f: a -> b) -> maybe d f None == d
maybe-none d f = refl

#[simp]
proof maybe-some: forall a b. (d: b) -> (f: a -> b) -> (x: a) -> maybe d f (Some x) == f x
maybe-some d f x = refl

#[simp]
proof from-option-none: forall a. (d: a) -> from-option d None == d
from-option-none d = refl

#[simp]
proof from-option-some: forall a. (d: a) -> (x: a) -> from-option d (Some x) == x
from-option-some d x = refl

#[simp]
proof is-some-some: forall a. (x: a) -> is-some (Some x) == True
is-some-some x = refl

#[simp]
proof is-none-some: forall a. (x: a) -> is-none (Some x) == False
is-none-some x = refl

</details>

<details class="doc-synopsis" open><summary>Synopsis (16 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-Option">Option</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Option</strong> <span class="tok-variable">a</span></code></li><li><a class="syn-name" href="#v-cat-options">cat-options</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">cat-options</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a))</code></li><li><a class="syn-name" href="#v-from-option">from-option</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">from-option</strong> :: forall (a: <span class="tok-constructor">Type</span>). (a -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a) -&gt; a))</code></li><li><a class="syn-name" href="#v-from-option-none">from-option-none</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">from-option-none</strong> :: forall a. ((d: a) -&gt; (data/option.from-option @(a) d data/core.<span class="tok-constructor">None</span> @(a)) == d)</code></li><li><a class="syn-name" href="#v-from-option-some">from-option-some</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">from-option-some</strong> :: forall a. ((d: a) -&gt; ((x: a) -&gt; (data/option.from-option @(a) d (data/core.<span class="tok-constructor">Some</span> @(a) x)) == x))</code></li><li><a class="syn-name" href="#v-is-none">is-none</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">is-none</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)</code></li><li><a class="syn-name" href="#v-is-none-some">is-none-some</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">is-none-some</strong> :: forall a. ((x: a) -&gt; (data/option.is-none @(a) (data/core.<span class="tok-constructor">Some</span> @(a) x)) == <span class="tok-constructor">False</span>)</code></li><li><a class="syn-name" href="#v-is-some">is-some</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">is-some</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)</code></li><li><a class="syn-name" href="#v-is-some-some">is-some-some</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">is-some-some</strong> :: forall a. ((x: a) -&gt; (data/option.is-some @(a) (data/core.<span class="tok-constructor">Some</span> @(a) x)) == <span class="tok-constructor">True</span>)</code></li><li><a class="syn-name" href="#v-list-to-option">list-to-option</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">list-to-option</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a))</code></li><li><a class="syn-name" href="#v-map-option">map-option</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">map-option</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((a -&gt; b) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> b)))</code></li><li><a class="syn-name" href="#v-maybe">maybe</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">maybe</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). (b -&gt; ((a -&gt; b) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a) -&gt; b)))</code></li><li><a class="syn-name" href="#v-maybe-none">maybe-none</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">maybe-none</strong> :: forall a b. ((d: b) -&gt; ((f: (a -&gt; b)) -&gt; (data/option.maybe @(a) @(b) d f data/core.<span class="tok-constructor">None</span> @(a)) == d))</code></li><li><a class="syn-name" href="#v-maybe-some">maybe-some</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">maybe-some</strong> :: forall a b. ((d: b) -&gt; ((f: (a -&gt; b)) -&gt; ((x: a) -&gt; (data/option.maybe @(a) @(b) d f (data/core.<span class="tok-constructor">Some</span> @(a) x)) == (f x))))</code></li><li><a class="syn-name" href="#v-option-to-list">option-to-list</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">option-to-list</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a))</code></li><li><a class="syn-name" href="#v-or-else">or-else</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">or-else</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)))</code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-Option">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Option</strong> <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#t-Option" title="Permalink">#</a><a href="/packages/stdlib/data/core/source/#L29" title="View source at line 29">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Constructors</h4><ul><li id="k-None"><code><strong class="tok-constructor">None</strong> :: forall a. data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a</code></li><li id="k-Some"><code><strong class="tok-constructor">Some</strong> :: forall a. (a -&gt; data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)</code></li></ul></div>
<details class="doc-instances"><summary>Instances (10)</summary><ul><li><code>category/alternative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/alternative/#c-Alternative" title="Alternative">Alternative</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/option/#instances">data/option</a></span></li><li><code>category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/option/#instances">data/option</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/option/#instances">data/option</a></span></li><li><code>category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/option/#instances">data/option</a></span></li><li><code>category/functor.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/functor/#c-Functor" title="Functor">Functor</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/option/#instances">data/option</a></span></li><li><code>category/monad.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/monad/#c-Monad" title="Monad">Monad</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/option/#instances">data/option</a></span></li><li><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> t)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/option/#instances">data/option</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/option/#instances">data/option</a></span></li><li><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> t)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/option/#instances">data/option</a></span></li><li><code>category/traversable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/traversable/#c-Traversable" title="Traversable">Traversable</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/option/#instances">data/option</a></span></li></ul></details>
</div>
</article>

# Values

<article class="doc-entry" id="v-cat-options">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">cat-options</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a))</code><span class="doc-sig-links"><a href="#v-cat-options" title="Permalink">#</a><a href="/packages/stdlib/data/option/source/#L78" title="View source at line 78">Source</a></span></div>
<div class="doc-body">

The present values, in order; `None`s drop (`Data.Maybe.catMaybes`).
`List` is nameable here because `Data.Core` declares it ahead of
every home (this function's signature is exactly the cycle that
module exists to break).

</div>
</article>

<article class="doc-entry" id="v-from-option">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">from-option</strong> :: forall (a: <span class="tok-constructor">Type</span>). (a -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a) -&gt; a))</code><span class="doc-sig-links"><a href="#v-from-option" title="Permalink">#</a><a href="/packages/stdlib/data/option/source/#L58" title="View source at line 58">Source</a></span></div>
<div class="doc-body">

The value, or the default when there is none
(`Data.Maybe.fromMaybe`); the default leads for the same reason, and
because the result's type is the default's type.

</div>
</article>

<article class="doc-entry" id="v-from-option-none">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">from-option-none</strong> :: forall a. ((d: a) -&gt; (data/option.from-option @(a) d data/core.<span class="tok-constructor">None</span> @(a)) == d)</code><span class="doc-sig-links"><a href="#v-from-option-none" title="Permalink">#</a><a href="/packages/stdlib/data/option/source/#L251" title="View source at line 251">Source</a></span></div>
</article>

<article class="doc-entry" id="v-from-option-some">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">from-option-some</strong> :: forall a. ((d: a) -&gt; ((x: a) -&gt; (data/option.from-option @(a) d (data/core.<span class="tok-constructor">Some</span> @(a) x)) == x))</code><span class="doc-sig-links"><a href="#v-from-option-some" title="Permalink">#</a><a href="/packages/stdlib/data/option/source/#L255" title="View source at line 255">Source</a></span></div>
</article>

<article class="doc-entry" id="v-is-none">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">is-none</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)</code><span class="doc-sig-links"><a href="#v-is-none" title="Permalink">#</a><a href="/packages/stdlib/data/option/source/#L69" title="View source at line 69">Source</a></span></div>
</article>

<article class="doc-entry" id="v-is-none-some">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">is-none-some</strong> :: forall a. ((x: a) -&gt; (data/option.is-none @(a) (data/core.<span class="tok-constructor">Some</span> @(a) x)) == <span class="tok-constructor">False</span>)</code><span class="doc-sig-links"><a href="#v-is-none-some" title="Permalink">#</a><a href="/packages/stdlib/data/option/source/#L263" title="View source at line 263">Source</a></span></div>
</article>

<article class="doc-entry" id="v-is-some">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">is-some</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)</code><span class="doc-sig-links"><a href="#v-is-some" title="Permalink">#</a><a href="/packages/stdlib/data/option/source/#L64" title="View source at line 64">Source</a></span></div>
<div class="doc-body">

The presence tests: the tag read, no payload work, no constraint.

</div>
</article>

<article class="doc-entry" id="v-is-some-some">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">is-some-some</strong> :: forall a. ((x: a) -&gt; (data/option.is-some @(a) (data/core.<span class="tok-constructor">Some</span> @(a) x)) == <span class="tok-constructor">True</span>)</code><span class="doc-sig-links"><a href="#v-is-some-some" title="Permalink">#</a><a href="/packages/stdlib/data/option/source/#L259" title="View source at line 259">Source</a></span></div>
</article>

<article class="doc-entry" id="v-list-to-option">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">list-to-option</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a))</code><span class="doc-sig-links"><a href="#v-list-to-option" title="Permalink">#</a><a href="/packages/stdlib/data/option/source/#L113" title="View source at line 113">Source</a></span></div>
<div class="doc-body">

The first element, or `None` for the empty list
(`Data.Maybe.listToMaybe`); the tail is deliberately not inspected,
so this is O(1) on any list.

</div>
</article>

<article class="doc-entry" id="v-map-option">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">map-option</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((a -&gt; b) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> b)))</code><span class="doc-sig-links"><a href="#v-map-option" title="Permalink">#</a><a href="/packages/stdlib/data/option/source/#L98" title="View source at line 98">Source</a></span></div>
<div class="doc-body">

The option's own map, for a caller who has only the prelude: the
`Functor` method of the same name (`map` in Data.List's surface) is
reached through its constraint or with `import Category.Functor`.

```cinch test name=map-some
--- input
main :: Int
main = case map-option (\x -> x + 1) (Some 1) of
  Some n -> n - 2
  None -> 1
--- exit
0
```

</div>
</article>

<article class="doc-entry" id="v-maybe">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">maybe</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). (b -&gt; ((a -&gt; b) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a) -&gt; b)))</code><span class="doc-sig-links"><a href="#v-maybe" title="Permalink">#</a><a href="/packages/stdlib/data/option/source/#L50" title="View source at line 50">Source</a></span></div>
<div class="doc-body">

The fold: the default `d` unless there is a value, which `f`
consumes. The default leads and the function follows, matching
Haskell's `maybe` (`maybe d f o`); parity of argument order is the
point of these combinators, and the option is the thing opened last.

</div>
</article>

<article class="doc-entry" id="v-maybe-none">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">maybe-none</strong> :: forall a b. ((d: b) -&gt; ((f: (a -&gt; b)) -&gt; (data/option.maybe @(a) @(b) d f data/core.<span class="tok-constructor">None</span> @(a)) == d))</code><span class="doc-sig-links"><a href="#v-maybe-none" title="Permalink">#</a><a href="/packages/stdlib/data/option/source/#L243" title="View source at line 243">Source</a></span></div>
<div class="doc-body">

Machine-checked Option combinator laws (erased at runtime).

</div>
</article>

<article class="doc-entry" id="v-maybe-some">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">maybe-some</strong> :: forall a b. ((d: b) -&gt; ((f: (a -&gt; b)) -&gt; ((x: a) -&gt; (data/option.maybe @(a) @(b) d f (data/core.<span class="tok-constructor">Some</span> @(a) x)) == (f x))))</code><span class="doc-sig-links"><a href="#v-maybe-some" title="Permalink">#</a><a href="/packages/stdlib/data/option/source/#L247" title="View source at line 247">Source</a></span></div>
</article>

<article class="doc-entry" id="v-option-to-list">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">option-to-list</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a))</code><span class="doc-sig-links"><a href="#v-option-to-list" title="Permalink">#</a><a href="/packages/stdlib/data/option/source/#L105" title="View source at line 105">Source</a></span></div>
<div class="doc-body">

A `Some` is a one-element list and a `None` the empty list
(`Data.Maybe.maybeToList`); `list-to-option` is its left inverse.

</div>
</article>

<article class="doc-entry" id="v-or-else">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">or-else</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)))</code><span class="doc-sig-links"><a href="#v-or-else" title="Permalink">#</a><a href="/packages/stdlib/data/option/source/#L125" title="View source at line 125">Source</a></span></div>
<div class="doc-body">

First success: `None` falls through to the second option, `Some`
keeps the first (`Control.Applicative`'s `(<|>)` for `Option`, which
a prelude-only caller cannot reach: `Alternative` is not in the
implicit surface). The name is the value-fallback one, as in Scala's
`orElse` and this repo's `Text.Json.or-else`; Rust's closure-taking
`or_else` is deliberately not the shape, so an eager second option
is never built.

</div>
</article>

# Instances

Exported checked instances declared in this module. For law checking, see [rewrites and optimization](../reference/12-rewrites-and-optimization.md).

<ul class="doc-module-instances">
<li id="i-Alternative_Option"><code>category/alternative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/alternative/#c-Alternative" title="Alternative">Alternative</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a></code> <span class="doc-inst-meta">Implicit · <code>data/option.Alternative_Option</code></span><div class="doc-child-prose">First success wins: None &lt;|&gt; y is y, Some x &lt;|&gt; y keeps x (moved from Category.Alternative).</div></li>
<li id="i-Applicative_Option"><code>category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a></code> <span class="doc-inst-meta">Implicit · <code>data/option.Applicative_Option</code></span><div class="doc-child-prose">pure is Some; application is None if either side is (moved from Category.Applicative).</div></li>
<li id="i-Eq_Option"><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)</code> <span class="doc-inst-meta">Implicit · <code>data/option.Eq_Option</code></span></li>
<li id="i-Foldable_Option"><code>category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a></code> <span class="doc-inst-meta">Implicit · <code>data/option.Foldable_Option</code></span><div class="doc-child-prose">A Some is a one-element container; None folds as empty (moved from Category.Foldable).</div></li>
<li id="i-Functor_Option"><code>category/functor.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/functor/#c-Functor" title="Functor">Functor</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a></code> <span class="doc-inst-meta">Implicit · <code>data/option.Functor_Option</code></span><div class="doc-child-prose">map is Some under the function; None is fixed (moved from Category.Functor).</div></li>
<li id="i-Monad_Option"><code>category/monad.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/monad/#c-Monad" title="Monad">Monad</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a></code> <span class="doc-inst-meta">Implicit · <code>data/option.Monad_Option</code></span><div class="doc-child-prose">The failing case short-circuits: None &gt;&gt;= k is None (moved from Category.Monad).</div></li>
<li id="i-Monoid_Option"><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> t)</code> <span class="doc-inst-meta">Implicit · <code>data/option.Monoid_Option</code></span><div class="doc-child-prose">None is the identity (moved from Algebra.Monoid).</div></li>
<li id="i-Ord_Option"><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)</code> <span class="doc-inst-meta">Implicit · <code>data/option.Ord_Option</code></span></li>
<li id="i-Semigroup_Option"><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> t)</code> <span class="doc-inst-meta">Implicit · <code>data/option.Semigroup_Option</code></span><div class="doc-child-prose">Option first-some: the leftmost Some wins, None is ignored (moved from Algebra.Semigroup at the prelude split; the instance lives with its type).</div></li>
<li id="i-SeqOption"><code>effect/sequencing.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/sequencing/#c-OptionSequencing" title="OptionSequencing">OptionSequencing</a></code> <span class="doc-inst-meta">Implicit · <code>data/option.SeqOption</code></span></li>
<li id="i-Traversable_Option"><code>category/traversable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/traversable/#c-Traversable" title="Traversable">Traversable</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a></code> <span class="doc-inst-meta">Implicit · <code>data/option.Traversable_Option</code></span><div class="doc-child-prose">None traverses to pure None; Some carries one effect (moved from Category.Traversable).</div></li>
</ul>
