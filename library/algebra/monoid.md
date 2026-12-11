# algebra/monoid

Identity plus combination vocabulary, default folding, and unit laws with explicit checking status.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import algebra/monoid</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/algebra/monoid/source/">View source</a><a href="/packages/search/?q=%2Balgebra/monoid">Search module</a><a href="/reference-sources/algebra/monoid.cinch" download="algebra/monoid.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [algebra/arithmetic](algebra/arithmetic.md), [algebra/group](algebra/group.md), [algebra/semigroup](algebra/semigroup.md), [data/core](data/core.md), [relation/eq](relation/eq.md).

<details class="doc-notes"><summary>Module notes</summary>

Algebra.Monoid: semigroups with an identity element.

`Monoid` adds the identity to the associative `<>`
(Algebra.Semigroup). The import below is explicit because a class
constraint entails nothing (the standing no-superbundle rule):
`Monoid` does not extend `Semigroup`, and every function states the
constraints it uses. The imported operator keeps the fixity declared
by Algebra.Semigroup; this module cannot redeclare it.

`mempty` is the nullary class method `mempty :: a` (the higher-kinded
slice lifted the function-type requirement on class methods): the
dictionary carries the identity value directly, so call sites write
`mempty`.

Laws (asserted over sample values in seed/tests/lib_algebra.rs):
  left unit:  mempty <> x == x
  right unit: x <> mempty == x
plus associativity of `<>` from Algebra.Semigroup.

Instance homes. The newtypes below exist only to carry instances, so
the base library scheme puts them with their class module (here).
Every instance lives with its type: the newtypes' Semigroup and
Monoid instances are both here because the newtypes are declared
here. The carriers that were parked here (List, Option, Ordering,
String) got their instances at the prelude split: they live in the
types' Data.* homes now. Structural instances over functions and
tuples live with the class module permanently; the Semigroup halves
of those live in Algebra.Semigroup. `Dual`'s `Group` instance is
here too (it lives with its type): the opposite group of any group.

import data/core
import relation/eq
import algebra/arithmetic
import algebra/semigroup
import algebra/group


signature Monoid a
  mempty: a
  -- `mconcat`: combine the whole list with `<>`, in order, or `mempty`
  -- for the empty list. This is the operation the text homes kept
  -- rebuilding as a private `concat-strings`; they call it now.
  --
  -- A method with a default (D388), so a carrier whose `<>` copies its
  -- operands can override it with a one-pass combine (`Monoid String`
  -- does) while every other instance inherits the default below. The
  -- `Semigroup a` constraint is the method's own, not the class's (a
  -- class constraint entails nothing, the standing no-superbundle
  -- rule): the default needs it for `<>`, so every caller supplies it,
  -- exactly as the free function it replaces required.
  --
  -- The default's bracketing is BALANCED: each round combines adjacent
  -- pairs, and rounds repeat until one value remains. Associativity (the
  -- Semigroup law) makes every bracketing of the same sequence equal, so
  -- this equals the right fold `foldr (<>) mempty` (the right unit law
  -- covers dropping the fold's trailing `mempty`), in n - 1 combinations
  -- for n values. What the bracketing changes is the cost of a `<>` that
  -- copies its operands: the right fold re-copies the whole accumulated
  -- suffix at every step, O(n^2) bytes, while each balanced round copies
  -- every byte once, O(n log n) over the log n rounds. An override must
  -- equal the default. The rounds are Algebra.Semigroup's balanced
  -- `sconcat`, with `mempty` for the empty list.
  mconcat: (sa: Semigroup a) => List a -> a
  mconcat xs = case sconcat xs of
    None -> mempty
    Some v -> v
  -- The class laws (primitive operations and inline target IR
  -- specification section 5): `mempty` is a left and right unit of
  -- `<>` (Algebra.Semigroup's method; a class constraint entails
  -- nothing, so the law names the operator it uses). Citable by
  -- identity as `Monoid.left-unit` and `Monoid.right-unit`.
  law left-unit: (x: a) -> Eq (mempty <> x) x
  law right-unit: (x: a) -> Eq (x <> mempty) x

------------------------------------------------------------------
The instance-carrying newtypes (design/base-library.md: "the
newtypes that exist only to carry instances live with their class
module"). Their instances live with their type, so both the
Semigroup and Monoid instances of each are declared here.

Nat under addition: `Sum x <> Sum y` adds. The bare `Nat` gets no
Semigroup instance (two monoids live on Nat; the newtype chooses).
data Sum
  | Sum: Nat -> Sum

instance Semigroup_Sum: Semigroup Sum
  (<>) x y = case x of
    Sum a -> case y of
      Sum b -> Sum (a + b)

instance Monoid_Sum: Monoid Sum
  mempty = Sum 0

Nat under multiplication.
data Product
  | Product: Nat -> Product

instance Semigroup_Product: Semigroup Product
  (<>) x y = case x of
    Product a -> case y of
      Product b -> Product (a * b)

instance Monoid_Product: Monoid Product
  mempty = Product 1

Bool under conjunction. A list of `Bool` folds through `Monoid`
only under an explicit choice of which boolean monoid is meant
(the bare `Bool` carries none), so `All` picks conjunction and
`Any` picks disjunction, the pair base's `Data.Monoid` names. The
identity of conjunction is `True`, so `mconcat Nil` (an `All`) is
`All True`.
data All
  | All: Bool -> All

instance Semigroup_All: Semigroup All
  (<>) x y = case x of
    All a -> case y of
      All b -> All (if a then b else False)

instance Monoid_All: Monoid All
  mempty = All True

instance Eq_All: Eq All
  (==) x y = case x of
    All a -> case y of
      All b -> a == b
  (/=) x y = case x of
    All a -> case y of
      All b -> a /= b

Bool under disjunction: `Any`'s identity is `False`, so
`mconcat Nil` (an `Any`) is `Any False`.
data Any
  | Any: Bool -> Any

instance Semigroup_Any: Semigroup Any
  (<>) x y = case x of
    Any a -> case y of
      Any b -> Any (if a then True else b)

instance Monoid_Any: Monoid Any
  mempty = Any False

instance Eq_Any: Eq Any
  (==) x y = case x of
    Any a -> case y of
      Any b -> a == b
  (/=) x y = case x of
    Any a -> case y of
      Any b -> a /= b

Dual: composition in the opposite order. `Dual x <> Dual y`
combines y before x, turning any monoid into its opposite.
data Dual t
  | Dual: t -> Dual t

instance Semigroup_Dual t: (sa: Semigroup t) => Semigroup (Dual t)
  (<>) x y = case x of
    Dual p -> case y of
      Dual q -> Dual ((<>) q p)

instance Monoid_Dual t: (ma: Monoid t) => Monoid (Dual t)
  mempty = Dual mempty

The opposite group: `invert (Dual x)` is `Dual (invert x)`. The
inverse laws hold in the opposite order (instances live with
their type).
instance Group_Dual t: (ga: Group t) => Group (Dual t)
  invert x = case x of
    Dual p -> Dual (invert p)

First: the leftmost `Some`, in a wrapper that keeps this choice
apart from Option's own first-some reading (they agree today; the
wrapper makes the intent explicit and leaves Option free).
data First t
  | First: Option t -> First t

instance Semigroup_First t: Semigroup (First t)
  (<>) x y = case x of
    First o -> case o of
      None -> y
      Some _ -> x

instance Monoid_First t: Monoid (First t)
  mempty = First None

Last: the rightmost `Some`.
data Last t
  | Last: Option t -> Last t

instance Semigroup_Last t: Semigroup (Last t)
  (<>) x y = case y of
    Last o -> case o of
      None -> x
      Some _ -> y

instance Monoid_Last t: Monoid (Last t)
  mempty = Last None

Endo: endomorphisms under composition. `Endo f <> Endo g` is
`f` after `g` (like `(.)`), and `mempty` is the identity, so
folding `<>` over endomorphisms chains them left to right.
data Endo t
  | Endo: (t -> t) -> Endo t

instance Semigroup_Endo t: Semigroup (Endo t)
  (<>) x y = case x of
    Endo f -> case y of
      Endo g -> Endo (\z -> f (g z))

instance Monoid_Endo t: Monoid (Endo t)
  mempty = Endo (\x -> x)

------------------------------------------------------------------
Structural instances (functions and tuples), with the class
module.

A function into a monoid is a monoid pointwise: the identity is the
function returning the identity. Eta-expanded like the function
Semigroup above: `mempty x` is the identity at x. `mconcat` is the
class default, eta-expanded by the checker to this carrier's arity.
instance Monoid_Function t u: (mb: Monoid u) => Monoid (t -> u)
  mempty x = mempty

Tuples of monoids are monoids componentwise.
instance Monoid_Pair t u: (ma: Monoid t, mb: Monoid u) => Monoid (t, u)
  mempty = (mempty, mempty)

</details>

<details class="doc-synopsis" open><summary>Synopsis (11 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-All">All</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">All</strong></code></li><li><a class="syn-name" href="#t-Any">Any</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Any</strong></code></li><li><a class="syn-name" href="#t-Dual">Dual</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Dual</strong> <span class="tok-variable">t</span></code></li><li><a class="syn-name" href="#t-Endo">Endo</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Endo</strong> <span class="tok-variable">t</span></code></li><li><a class="syn-name" href="#t-First">First</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">First</strong> <span class="tok-variable">t</span></code></li><li><a class="syn-name" href="#t-Last">Last</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Last</strong> <span class="tok-variable">t</span></code></li><li><a class="syn-name" href="#t-Product">Product</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Product</strong></code></li><li><a class="syn-name" href="#t-Sum">Sum</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Sum</strong></code></li><li><a class="syn-name" href="#c-Monoid">Monoid</a><code class="syn-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Monoid</strong> <span class="tok-variable">a</span></code></li><li class="syn-sub"><a class="syn-name" href="#m-Monoid-mempty">mempty</a><code class="syn-sig"><strong class="tok-variable">mempty</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> a) =&gt; a</code></li><li class="syn-sub"><a class="syn-name" href="#m-Monoid-mconcat">mconcat</a><code class="syn-sig"><strong class="tok-variable">mconcat</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> a, sa: algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> a) =&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; a)</code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-All">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">All</strong></code><span class="doc-sig-links"><a href="#t-All" title="Permalink">#</a><a href="/packages/stdlib/algebra/monoid/source/#L112" title="View source at line 112">Source</a></span></div>
<div class="doc-body">

Bool under conjunction. A list of `Bool` folds through `Monoid`
only under an explicit choice of which boolean monoid is meant
(the bare `Bool` carries none), so `All` picks conjunction and
`Any` picks disjunction, the pair base's `Data.Monoid` names. The
identity of conjunction is `True`, so `mconcat Nil` (an `All`) is
`All True`.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-All"><code><strong class="tok-constructor">All</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> -&gt; algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-All" title="All">All</a>)</code></li></ul></div>
<details class="doc-instances"><summary>Instances (3)</summary><ul><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-All" title="All">All</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/monoid/#instances">algebra/monoid</a></span></li><li><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-All" title="All">All</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/monoid/#instances">algebra/monoid</a></span></li><li><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-All" title="All">All</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/monoid/#instances">algebra/monoid</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="t-Any">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Any</strong></code><span class="doc-sig-links"><a href="#t-Any" title="Permalink">#</a><a href="/packages/stdlib/algebra/monoid/source/#L133" title="View source at line 133">Source</a></span></div>
<div class="doc-body">

Bool under disjunction: `Any`'s identity is `False`, so
`mconcat Nil` (an `Any`) is `Any False`.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Any"><code><strong class="tok-constructor">Any</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> -&gt; algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Any" title="Any">Any</a>)</code></li></ul></div>
<details class="doc-instances"><summary>Instances (3)</summary><ul><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Any" title="Any">Any</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/monoid/#instances">algebra/monoid</a></span></li><li><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Any" title="Any">Any</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/monoid/#instances">algebra/monoid</a></span></li><li><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Any" title="Any">Any</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/monoid/#instances">algebra/monoid</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="t-Dual">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Dual</strong> <span class="tok-variable">t</span></code><span class="doc-sig-links"><a href="#t-Dual" title="Permalink">#</a><a href="/packages/stdlib/algebra/monoid/source/#L154" title="View source at line 154">Source</a></span></div>
<div class="doc-body">

Dual: composition in the opposite order. `Dual x <> Dual y`
combines y before x, turning any monoid into its opposite.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Dual"><code><strong class="tok-constructor">Dual</strong> :: forall t. (t -&gt; algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Dual" title="Dual">Dual</a> t)</code></li></ul></div>
<details class="doc-instances"><summary>Instances (3)</summary><ul><li><code>algebra/group.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/group/#c-Group" title="Group">Group</a> (algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Dual" title="Dual">Dual</a> t)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/monoid/#instances">algebra/monoid</a></span></li><li><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> (algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Dual" title="Dual">Dual</a> t)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/monoid/#instances">algebra/monoid</a></span></li><li><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> (algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Dual" title="Dual">Dual</a> t)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/monoid/#instances">algebra/monoid</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="t-Endo">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Endo</strong> <span class="tok-variable">t</span></code><span class="doc-sig-links"><a href="#t-Endo" title="Permalink">#</a><a href="/packages/stdlib/algebra/monoid/source/#L203" title="View source at line 203">Source</a></span></div>
<div class="doc-body">

Endo: endomorphisms under composition. `Endo f <> Endo g` is
`f` after `g` (like `(.)`), and `mempty` is the identity, so
folding `<>` over endomorphisms chains them left to right.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Endo"><code><strong class="tok-constructor">Endo</strong> :: forall t. ((t -&gt; t) -&gt; algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Endo" title="Endo">Endo</a> t)</code></li></ul></div>
<details class="doc-instances"><summary>Instances (2)</summary><ul><li><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> (algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Endo" title="Endo">Endo</a> t)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/monoid/#instances">algebra/monoid</a></span></li><li><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> (algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Endo" title="Endo">Endo</a> t)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/monoid/#instances">algebra/monoid</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="t-First">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">First</strong> <span class="tok-variable">t</span></code><span class="doc-sig-links"><a href="#t-First" title="Permalink">#</a><a href="/packages/stdlib/algebra/monoid/source/#L175" title="View source at line 175">Source</a></span></div>
<div class="doc-body">

First: the leftmost `Some`, in a wrapper that keeps this choice
apart from Option's own first-some reading (they agree today; the
wrapper makes the intent explicit and leaves Option free).

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-First"><code><strong class="tok-constructor">First</strong> :: forall t. (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> t -&gt; algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-First" title="First">First</a> t)</code></li></ul></div>
<details class="doc-instances"><summary>Instances (2)</summary><ul><li><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> (algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-First" title="First">First</a> t)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/monoid/#instances">algebra/monoid</a></span></li><li><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> (algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-First" title="First">First</a> t)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/monoid/#instances">algebra/monoid</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="t-Last">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Last</strong> <span class="tok-variable">t</span></code><span class="doc-sig-links"><a href="#t-Last" title="Permalink">#</a><a href="/packages/stdlib/algebra/monoid/source/#L188" title="View source at line 188">Source</a></span></div>
<div class="doc-body">

Last: the rightmost `Some`.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Last"><code><strong class="tok-constructor">Last</strong> :: forall t. (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> t -&gt; algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Last" title="Last">Last</a> t)</code></li></ul></div>
<details class="doc-instances"><summary>Instances (2)</summary><ul><li><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> (algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Last" title="Last">Last</a> t)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/monoid/#instances">algebra/monoid</a></span></li><li><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> (algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Last" title="Last">Last</a> t)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/monoid/#instances">algebra/monoid</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="t-Product">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Product</strong></code><span class="doc-sig-links"><a href="#t-Product" title="Permalink">#</a><a href="/packages/stdlib/algebra/monoid/source/#L95" title="View source at line 95">Source</a></span></div>
<div class="doc-body">

Nat under multiplication.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Product"><code><strong class="tok-constructor">Product</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Product" title="Product">Product</a>)</code></li></ul></div>
<details class="doc-instances"><summary>Instances (2)</summary><ul><li><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Product" title="Product">Product</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/monoid/#instances">algebra/monoid</a></span></li><li><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Product" title="Product">Product</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/monoid/#instances">algebra/monoid</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="t-Sum">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Sum</strong></code><span class="doc-sig-links"><a href="#t-Sum" title="Permalink">#</a><a href="/packages/stdlib/algebra/monoid/source/#L83" title="View source at line 83">Source</a></span></div>
<div class="doc-body">

Nat under addition: `Sum x <> Sum y` adds. The bare `Nat` gets no
Semigroup instance (two monoids live on Nat; the newtype chooses).

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Sum"><code><strong class="tok-constructor">Sum</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Sum" title="Sum">Sum</a>)</code></li></ul></div>
<details class="doc-instances"><summary>Instances (2)</summary><ul><li><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Sum" title="Sum">Sum</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/monoid/#instances">algebra/monoid</a></span></li><li><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Sum" title="Sum">Sum</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/monoid/#instances">algebra/monoid</a></span></li></ul></details>
</div>
</article>

# Signatures

<article class="doc-entry" id="c-Monoid">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Monoid</strong> <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#c-Monoid" title="Permalink">#</a><a href="/packages/stdlib/algebra/monoid/source/#L38" title="View source at line 38">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Methods</h4><ul><li id="m-Monoid-mempty"><div class="doc-method-row"><code><strong class="tok-variable">mempty</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> a) =&gt; a</code><span class="doc-sig-links"><a href="#m-Monoid-mempty" title="Permalink">#</a><a href="/packages/stdlib/algebra/monoid/source/#L39">Source</a></span></div></li><li id="m-Monoid-mconcat"><div class="doc-method-row"><code><strong class="tok-variable">mconcat</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> a, sa: algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> a) =&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; a)</code><span class="doc-sig-links"><a href="#m-Monoid-mconcat" title="Permalink">#</a><a href="/packages/stdlib/algebra/monoid/source/#L63">Source</a></span></div><div class="doc-child-prose">mconcat: combine the whole list with &lt;&gt;, in order, or mempty for the empty list.</div></li></ul></div>
<details class="doc-instances"><summary>Instances (16)</summary><ul><li><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-All" title="All">All</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/monoid/#instances">algebra/monoid</a></span></li><li><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Any" title="Any">Any</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/monoid/#instances">algebra/monoid</a></span></li><li><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> (algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Dual" title="Dual">Dual</a> t)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/monoid/#instances">algebra/monoid</a></span></li><li><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> (algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Endo" title="Endo">Endo</a> t)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/monoid/#instances">algebra/monoid</a></span></li><li><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> (algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-First" title="First">First</a> t)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/monoid/#instances">algebra/monoid</a></span></li><li><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> (t -&gt; u)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/monoid/#instances">algebra/monoid</a></span></li><li><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> (algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Last" title="Last">Last</a> t)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/monoid/#instances">algebra/monoid</a></span></li><li><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> (t, u)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/monoid/#instances">algebra/monoid</a></span></li><li><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Product" title="Product">Product</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/monoid/#instances">algebra/monoid</a></span></li><li><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Sum" title="Sum">Sum</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/monoid/#instances">algebra/monoid</a></span></li><li><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/array/#instances">data/array</a></span></li><li><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> data/bytes-builder.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes-builder/#t-BytesDoc" title="BytesDoc">BytesDoc</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/bytes-builder/#instances">data/bytes-builder</a></span></li><li><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> t)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/list/#instances">data/list</a></span></li><li><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> t)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/option/#instances">data/option</a></span></li><li><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> data/ordering.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/ordering/" title="Ordering">Ordering</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/ordering/#instances">data/ordering</a></span></li><li><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/string/#instances">data/string</a></span></li></ul></details>
</div>
</article>

# Instances

Exported checked instances declared in this module. For law checking, see [rewrites and optimization](../reference/12-rewrites-and-optimization.md).

<ul class="doc-module-instances">
<li id="i-Eq_All"><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-All" title="All">All</a></code> <span class="doc-inst-meta">Implicit · <code>algebra/monoid.Eq_All</code></span></li>
<li id="i-Eq_Any"><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Any" title="Any">Any</a></code> <span class="doc-inst-meta">Implicit · <code>algebra/monoid.Eq_Any</code></span></li>
<li id="i-Group_Dual"><code>algebra/group.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/group/#c-Group" title="Group">Group</a> (algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Dual" title="Dual">Dual</a> t)</code> <span class="doc-inst-meta">Implicit · <code>algebra/monoid.Group_Dual</code></span><div class="doc-child-prose">The opposite group: invert (Dual x) is Dual (invert x).</div></li>
<li id="i-Monoid_All"><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-All" title="All">All</a></code> <span class="doc-inst-meta">Implicit · <code>algebra/monoid.Monoid_All</code></span></li>
<li id="i-Monoid_Any"><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Any" title="Any">Any</a></code> <span class="doc-inst-meta">Implicit · <code>algebra/monoid.Monoid_Any</code></span></li>
<li id="i-Monoid_Dual"><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> (algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Dual" title="Dual">Dual</a> t)</code> <span class="doc-inst-meta">Implicit · <code>algebra/monoid.Monoid_Dual</code></span></li>
<li id="i-Monoid_Endo"><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> (algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Endo" title="Endo">Endo</a> t)</code> <span class="doc-inst-meta">Implicit · <code>algebra/monoid.Monoid_Endo</code></span></li>
<li id="i-Monoid_First"><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> (algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-First" title="First">First</a> t)</code> <span class="doc-inst-meta">Implicit · <code>algebra/monoid.Monoid_First</code></span></li>
<li id="i-Monoid_Function"><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> (t -&gt; u)</code> <span class="doc-inst-meta">Implicit · <code>algebra/monoid.Monoid_Function</code></span><div class="doc-child-prose">A function into a monoid is a monoid pointwise: the identity is the function returning the identity.</div></li>
<li id="i-Monoid_Last"><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> (algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Last" title="Last">Last</a> t)</code> <span class="doc-inst-meta">Implicit · <code>algebra/monoid.Monoid_Last</code></span></li>
<li id="i-Monoid_Pair"><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> (t, u)</code> <span class="doc-inst-meta">Implicit · <code>algebra/monoid.Monoid_Pair</code></span><div class="doc-child-prose">Tuples of monoids are monoids componentwise.</div></li>
<li id="i-Monoid_Product"><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Product" title="Product">Product</a></code> <span class="doc-inst-meta">Implicit · <code>algebra/monoid.Monoid_Product</code></span></li>
<li id="i-Monoid_Sum"><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Sum" title="Sum">Sum</a></code> <span class="doc-inst-meta">Implicit · <code>algebra/monoid.Monoid_Sum</code></span></li>
<li id="i-Semigroup_All"><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-All" title="All">All</a></code> <span class="doc-inst-meta">Implicit · <code>algebra/monoid.Semigroup_All</code></span></li>
<li id="i-Semigroup_Any"><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Any" title="Any">Any</a></code> <span class="doc-inst-meta">Implicit · <code>algebra/monoid.Semigroup_Any</code></span></li>
<li id="i-Semigroup_Dual"><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> (algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Dual" title="Dual">Dual</a> t)</code> <span class="doc-inst-meta">Implicit · <code>algebra/monoid.Semigroup_Dual</code></span></li>
<li id="i-Semigroup_Endo"><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> (algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Endo" title="Endo">Endo</a> t)</code> <span class="doc-inst-meta">Implicit · <code>algebra/monoid.Semigroup_Endo</code></span></li>
<li id="i-Semigroup_First"><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> (algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-First" title="First">First</a> t)</code> <span class="doc-inst-meta">Implicit · <code>algebra/monoid.Semigroup_First</code></span></li>
<li id="i-Semigroup_Last"><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> (algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Last" title="Last">Last</a> t)</code> <span class="doc-inst-meta">Implicit · <code>algebra/monoid.Semigroup_Last</code></span></li>
<li id="i-Semigroup_Product"><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Product" title="Product">Product</a></code> <span class="doc-inst-meta">Implicit · <code>algebra/monoid.Semigroup_Product</code></span></li>
<li id="i-Semigroup_Sum"><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Sum" title="Sum">Sum</a></code> <span class="doc-inst-meta">Implicit · <code>algebra/monoid.Semigroup_Sum</code></span></li>
</ul>
