# data/non-zero

Total nonzero-number constructors. The NonZero type is also available through the arithmetic vocabulary for safe divisors.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import data/non-zero</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/data/non-zero/source/">View source</a><a href="/packages/search/?q=%2Bdata/non-zero">Search module</a><a href="/reference-sources/data/non-zero.cinch" download="data/non-zero.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [algebra/monoid](algebra/monoid.md), [algebra/semigroup](algebra/semigroup.md).

<details class="doc-notes"><summary>Module notes</summary>

Data.NonZero: the non-zero number as a refinement (refinement types
design; decision D151).

`type NonZero a = refine (n :: a) with NonZero n` (declared in
Algebra.Arithmetic, whose `Div`/`Rem` classes name it, and in the
implicit surface from there; this is its public home): a `NonZero
Nat` IS its `Nat` at runtime, a `NonZero Int` its `Int` (the witness
is `Prop`-erased, decision D31). The carrier is any type the
predicate `NonZero` decides (`Nat`, `Int`, machine integers); any
other carrier is refused naming the predicate.

A numeral is a `NonZero` with nothing written: `10` at `NonZero Nat`
decides its predicate at compile time (and `0` is a compile error).
The total constructors `non-zero`/`non-zero-nat` discharge at
runtime through the `Dec`/`decide` world and return `Option`; the
transparent constructor `NonZero n w` takes the number and its
witness.

The instances below are the multiplicative ones on `NonZero Int`,
written at the container's types (the transfer rule): the product of
non-zeros is non-zero (preserved) and 1 is non-zero, so unlike
`Monoid (NonEmpty a)` (whose identity is empty) `Monoid (NonZero
Int)` exists. The unit laws state over `Semigroup.<>`, which a class
constraint does not entail; the law's own context supplies the
`Semigroup (NonZero Int)` dictionary, so the check reads this
module's product and identity and decides both laws at samples
(asserted in seed/tests/refinements.rs).

import algebra/semigroup
import algebra/monoid


export non-zero, non-zero-nat, non-zero-mul, non-zero-one

The total constructors (refinement types design: the total API).
non-zero: Int -> Option (NonZero Int)
non-zero n = case decide (NonZero n) of
  Yes w -> Some n
  No _ -> None

non-zero-nat: Nat -> Option (NonZero Nat)
non-zero-nat n = case decide (NonZero n) of
  Yes w -> Some n
  No _ -> None

The product of non-zero integers is non-zero. `NonZero Int` is a
refinement of `Int`, so it shares `Int`'s instances; the multiplicative
structure is these functions rather than a competing `Semigroup`.
non-zero-mul: NonZero Int -> NonZero Int -> NonZero Int
non-zero-mul p q = p * q

non-zero-one: NonZero Int
non-zero-one = 1

</details>

<details class="doc-synopsis" open><summary>Synopsis (4 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#v-non-zero">non-zero</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">non-zero</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> -&gt; data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> ({ r: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> | <span class="tok-constructor">NonZero</span> r }))</code></li><li><a class="syn-name" href="#v-non-zero-mul">non-zero-mul</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">non-zero-mul</strong> :: { r: Int | NonZero r } <span class="tok-operator">-&gt;</span> { r: Int | NonZero r } <span class="tok-operator">-&gt;</span> { r: Int | NonZero r }</code></li><li><a class="syn-name" href="#v-non-zero-nat">non-zero-nat</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">non-zero-nat</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> ({ r: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> | <span class="tok-constructor">NonZero</span> r }))</code></li><li><a class="syn-name" href="#v-non-zero-one">non-zero-one</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">non-zero-one</strong> :: { r: Int | NonZero r }</code></li></ul>
</details>

# Values

<article class="doc-entry" id="v-non-zero">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">non-zero</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> -&gt; data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> ({ r: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> | <span class="tok-constructor">NonZero</span> r }))</code><span class="doc-sig-links"><a href="#v-non-zero" title="Permalink">#</a><a href="/packages/stdlib/data/non-zero/source/#L36" title="View source at line 36">Source</a></span></div>
<div class="doc-body">

The total constructors (refinement types design: the total API).

</div>
</article>

<article class="doc-entry" id="v-non-zero-mul">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">non-zero-mul</strong> :: { r: Int | NonZero r } <span class="tok-operator">-&gt;</span> { r: Int | NonZero r } <span class="tok-operator">-&gt;</span> { r: Int | NonZero r }</code><span class="doc-sig-links"><a href="#v-non-zero-mul" title="Permalink">#</a><a href="/packages/stdlib/data/non-zero/source/#L49" title="View source at line 49">Source</a></span></div>
<div class="doc-body">

The product of non-zero integers is non-zero. `NonZero Int` is a
refinement of `Int`, so it shares `Int`'s instances; the multiplicative
structure is these functions rather than a competing `Semigroup`.

</div>
</article>

<article class="doc-entry" id="v-non-zero-nat">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">non-zero-nat</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> ({ r: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> | <span class="tok-constructor">NonZero</span> r }))</code><span class="doc-sig-links"><a href="#v-non-zero-nat" title="Permalink">#</a><a href="/packages/stdlib/data/non-zero/source/#L41" title="View source at line 41">Source</a></span></div>
</article>

<article class="doc-entry" id="v-non-zero-one">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">non-zero-one</strong> :: { r: Int | NonZero r }</code><span class="doc-sig-links"><a href="#v-non-zero-one" title="Permalink">#</a><a href="/packages/stdlib/data/non-zero/source/#L52" title="View source at line 52">Source</a></span></div>
</article>
