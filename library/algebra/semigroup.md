# algebra/semigroup

Associative combination vocabulary and its law. Reported finite checks are distinct from universal proofs.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import algebra/semigroup</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/algebra/semigroup/source/">View source</a><a href="/packages/search/?q=%2Balgebra/semigroup">Search module</a><a href="/reference-sources/algebra/semigroup.cinch" download="algebra/semigroup.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [algebra/arithmetic](algebra/arithmetic.md), [data/core](data/core.md), [relation/eq](relation/eq.md).

<details class="doc-notes"><summary>Module notes</summary>

Algebra.Semigroup: associative binary combination on a carrier.

`Semigroup` is the value-level class of the base library scheme
(design/base-library.md): one operator method `<>`, associative by
law. This module declares the operator and owns its fixity. Consumers
inherit the declaration through imports and cannot redeclare it.

Laws (asserted over sample values in seed/tests/lib_algebra.rs):
  associativity: (x <> y) <> z == x <> (y <> z)
A class constraint entails nothing (the standing no-superbundle
rule): this module states no Monoid import and every function names
exactly the constraints it uses.

Instance homes. The ownership rule is "instances live with their
type; structural instances over functions and tuples live with the
class module". The carriers that were parked here (List, Option,
Ordering, String) got their instances at the prelude split: they
live in the types' Data.* homes now. Function and tuple instances
are structural and here permanently. The instance-carrying newtypes
(Sum, Product, Dual, First, Last, Endo) are declared in
Algebra.Monoid with both of their instances, because an instance
lives with its type and a newtype's home is its class module.

import data/core
import relation/eq
import algebra/arithmetic

infixr 6 <>

signature Semigroup a
  (<>): a -> a -> a
  -- The class law (primitive operations and inline target IR
  -- specification section 5): association. Instances are checked
  -- against it sample-wise where the law machinery can decide it, and
  -- `rewrite` justifications may cite it by identity
  -- (`Semigroup.assoc`).
  law assoc: (x: a) -> (y: a) -> (z: a) -> Eq ((x <> y) <> z) (x <> (y <> z))

Structural: pointwise combination of functions into a semigroup.
(t -> u) is a semigroup whenever the result is; the constraint is
stated, never entailed. The method is eta-expanded (`f <> g` at x
is `f x <> g x`) because the bootstrap checks equations against
every arrow of the substituted method type.
instance Semigroup_Function t u: (sb: Semigroup u) => Semigroup (t -> u)
  (<>) f g x = (<>) (f x) (g x)

Structural: tuples combine componentwise, each side under its own
constraint.
instance Semigroup_Pair t u: (sa: Semigroup t, sb: Semigroup u) => Semigroup (t, u)
  (<>) x y = case x of
    (x1, x2) -> case y of
      (y1, y2) -> ((<>) x1 y1, (<>) x2 y2)

------------------------------------------------------------------
The class-generic folds. These are free functions with a `using`
constraint, not new class methods (the scheme of `sum-list` and
`enum-from-to`): the class is the interface and reaching one of
these costs an explicit import of this module, since the facade
re-exports no class home.

`sconcat`: combine the whole list with `<>`, in order, or `None`
when there is nothing to combine. The carrier is `List a` and the
emptiness is reported as an `Option` (the prelude's partiality
convention). `NonEmpty` would be the more precise argument, but its
home (Data.NonEmpty) imports this module for `<>`, so naming it here
would be a cycle; the `Option` result is the version that lives in
this module.

The bracketing is balanced (rounds of `combine-pairs`), which the
associativity law makes equal to base's right fold `foldr1 (<>)`
with the same n - 1 combinations; for a `<>` that copies its
operands (String) the right fold re-copies the accumulated suffix at
every step, O(n^2) bytes, where the rounds copy O(n log n).
#[diverges]
sconcat: forall a. (s: Semigroup a) => List a -> Option a
sconcat xs = case xs of
  Nil -> None
  Cons y ys -> case ys of
    Nil -> Some y
    Cons _ _ -> sconcat (combine-pairs xs)

One round of a balanced combine: adjacent pairs combined in order,
an odd last value carried unchanged (shared with Algebra.Monoid's
`mconcat`).
combine-pairs: forall a. (sa: Semigroup a) => List a -> List a
combine-pairs xs = case xs of
  Nil -> Nil
  Cons x rest -> case rest of
    Nil -> Cons x Nil
    Cons y more -> Cons ((<>) x y) (combine-pairs more)

`stimes n x`: `n` copies of `x` combined with `<>`. A `Nat` cannot
be negative, but it can be zero, and a bare `Semigroup` has no
identity to return; base's `stimes 0` is an error and the prelude
refuses faults, so `0` reads as one copy. That is the reading under
which the law `stimes (m + n) x == stimes m x <> stimes n x` is
stated for `m, n >= 1`. By repeated doubling (associativity makes
any bracketing of the n copies equal): O(log n) combinations, where
chaining one copy at a time costs n - 1 and, for a `<>` that copies
its operands, O(n^2) bytes.
stimes: forall a. (s: Semigroup a) => Nat -> a -> a
stimes n x = case n == 0 of
  True -> x
  False -> if n == 1 then x else
    let half = n / 2 in
    let h = stimes half x in
    let hh = (<>) h h in
    if half + half == n then hh else (<>) hh x

</details>

<details class="doc-synopsis" open><summary>Synopsis (5 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#c-Semigroup">Semigroup</a><code class="syn-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Semigroup</strong> <span class="tok-variable">a</span></code></li><li class="syn-sub"><a class="syn-name" href="#m-Semigroup-op-3c3e">&lt;&gt;</a><code class="syn-sig"><strong class="tok-variable">&lt;&gt;</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> a) =&gt; (a -&gt; (a -&gt; a))</code></li><li><a class="syn-name" href="#v-combine-pairs">combine-pairs</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">combine-pairs</strong> :: forall (a: <span class="tok-constructor">Type</span>). (sa: algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> a) =&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a))</code></li><li><a class="syn-name" href="#v-sconcat">sconcat</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sconcat</strong> :: forall (a: <span class="tok-constructor">Type</span>). (s: algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> a) =&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a))</code></li><li><a class="syn-name" href="#v-stimes">stimes</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">stimes</strong> :: forall (a: <span class="tok-constructor">Type</span>). (s: algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> a) =&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (a -&gt; a))</code></li></ul>
</details>

# Signatures

<article class="doc-entry" id="c-Semigroup">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Semigroup</strong> <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#c-Semigroup" title="Permalink">#</a><a href="/packages/stdlib/algebra/semigroup/source/#L30" title="View source at line 30">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Methods</h4><ul><li id="m-Semigroup-op-3c3e"><div class="doc-method-row"><code><strong class="tok-variable">&lt;&gt;</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> a) =&gt; (a -&gt; (a -&gt; a))</code><span class="doc-sig-links"><a href="#m-Semigroup-op-3c3e" title="Permalink">#</a><a href="/packages/stdlib/algebra/semigroup/source/#L31">Source</a></span></div></li></ul></div>
<details class="doc-instances"><summary>Instances (18)</summary><ul><li><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-All" title="All">All</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/monoid/#instances">algebra/monoid</a></span></li><li><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Any" title="Any">Any</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/monoid/#instances">algebra/monoid</a></span></li><li><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> (algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Dual" title="Dual">Dual</a> t)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/monoid/#instances">algebra/monoid</a></span></li><li><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> (algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Endo" title="Endo">Endo</a> t)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/monoid/#instances">algebra/monoid</a></span></li><li><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> (algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-First" title="First">First</a> t)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/monoid/#instances">algebra/monoid</a></span></li><li><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> (algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Last" title="Last">Last</a> t)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/monoid/#instances">algebra/monoid</a></span></li><li><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Product" title="Product">Product</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/monoid/#instances">algebra/monoid</a></span></li><li><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Sum" title="Sum">Sum</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/monoid/#instances">algebra/monoid</a></span></li><li><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> (t -&gt; u)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/semigroup/#instances">algebra/semigroup</a></span></li><li><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> (t, u)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/semigroup/#instances">algebra/semigroup</a></span></li><li><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/array/#instances">data/array</a></span></li><li><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> ({ r: data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> | <span class="tok-constructor">Ascii</span> r })</code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/ascii/#instances">data/ascii</a></span></li><li><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> data/bytes-builder.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes-builder/#t-BytesDoc" title="BytesDoc">BytesDoc</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/bytes-builder/#instances">data/bytes-builder</a></span></li><li><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> t)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/list/#instances">data/list</a></span></li><li><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> t)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/option/#instances">data/option</a></span></li><li><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> data/ordering.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/ordering/" title="Ordering">Ordering</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/ordering/#instances">data/ordering</a></span></li><li><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> ({ r: data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> | <span class="tok-constructor">Ordered</span> r })</code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/sorted/#instances">data/sorted</a></span></li><li><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/string/#instances">data/string</a></span></li></ul></details>
</div>
</article>

# Values

<article class="doc-entry" id="v-combine-pairs">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">combine-pairs</strong> :: forall (a: <span class="tok-constructor">Type</span>). (sa: algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> a) =&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a))</code><span class="doc-sig-links"><a href="#v-combine-pairs" title="Permalink">#</a><a href="/packages/stdlib/algebra/semigroup/source/#L85" title="View source at line 85">Source</a></span></div>
<div class="doc-body">

One round of a balanced combine: adjacent pairs combined in order,
an odd last value carried unchanged (shared with Algebra.Monoid's
`mconcat`).

</div>
</article>

<article class="doc-entry" id="v-sconcat">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sconcat</strong> :: forall (a: <span class="tok-constructor">Type</span>). (s: algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> a) =&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a))</code><span class="doc-sig-links"><a href="#v-sconcat" title="Permalink">#</a><a href="/packages/stdlib/algebra/semigroup/source/#L75" title="View source at line 75">Source</a></span></div>
<div class="doc-body">

`sconcat`: combine the whole list with `<>`, in order, or `None`
when there is nothing to combine. The carrier is `List a` and the
emptiness is reported as an `Option` (the prelude's partiality
convention). `NonEmpty` would be the more precise argument, but its
home (Data.NonEmpty) imports this module for `<>`, so naming it here
would be a cycle; the `Option` result is the version that lives in
this module.

The bracketing is balanced (rounds of `combine-pairs`), which the
associativity law makes equal to base's right fold `foldr1 (<>)`
with the same n - 1 combinations; for a `<>` that copies its
operands (String) the right fold re-copies the accumulated suffix at
every step, O(n^2) bytes, where the rounds copy O(n log n).

</div>
</article>

<article class="doc-entry" id="v-stimes">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">stimes</strong> :: forall (a: <span class="tok-constructor">Type</span>). (s: algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> a) =&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (a -&gt; a))</code><span class="doc-sig-links"><a href="#v-stimes" title="Permalink">#</a><a href="/packages/stdlib/algebra/semigroup/source/#L101" title="View source at line 101">Source</a></span></div>
<div class="doc-body">

`stimes n x`: `n` copies of `x` combined with `<>`. A `Nat` cannot
be negative, but it can be zero, and a bare `Semigroup` has no
identity to return; base's `stimes 0` is an error and the prelude
refuses faults, so `0` reads as one copy. That is the reading under
which the law `stimes (m + n) x == stimes m x <> stimes n x` is
stated for `m, n >= 1`. By repeated doubling (associativity makes
any bracketing of the n copies equal): O(log n) combinations, where
chaining one copy at a time costs n - 1 and, for a `<>` that copies
its operands, O(n^2) bytes.

</div>
</article>

# Operator fixities

| Operator | Associativity | Precedence |
| --- | --- | --- |
| `<>` | `infixr` | `6` |

# Instances

Exported checked instances declared in this module. For law checking, see [rewrites and optimization](../reference/12-rewrites-and-optimization.md).

<ul class="doc-module-instances">
<li id="i-Semigroup_Function"><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> (t -&gt; u)</code> <span class="doc-inst-meta">Implicit · <code>algebra/semigroup.Semigroup_Function</code></span><div class="doc-child-prose">Structural: pointwise combination of functions into a semigroup.</div></li>
<li id="i-Semigroup_Pair"><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> (t, u)</code> <span class="doc-inst-meta">Implicit · <code>algebra/semigroup.Semigroup_Pair</code></span><div class="doc-child-prose">Structural: tuples combine componentwise, each side under its own constraint.</div></li>
</ul>
