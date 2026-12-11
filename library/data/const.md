# data/const

A constant container that retains its first parameter while ignoring the mapped value parameter.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import data/const</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/data/const/source/">View source</a><a href="/packages/search/?q=%2Bdata/const">Search module</a><a href="/reference-sources/data/const.cinch" download="data/const.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [algebra/monoid](algebra/monoid.md), [algebra/semigroup](algebra/semigroup.md), [category/applicative](category/applicative.md), [category/functor](category/functor.md).

<details class="doc-notes"><summary>Module notes</summary>

The constant functor: `Const a b` carries an `a` and erases the `b`.
It is the universal visitor for computations whose result type is
fixed, and the composing piece the Category.* classes use as their
lawful constant functor.

Module name: `Data.Const` (the module scheme's name,
design/base-library.md; the temporary single-segment header is gone
now that dotted module names resolve).

`do` notation and these classes (decision D22): `do` picks its
provider lexically per definition, through a `using` binder with a
DirectSequencing/ResultSequencing/OptionSequencing head (default:
DirectSequencing). A do-provider is a fixed instance choice: exactly
one container per definition, no polymorphism. The Category.*
classes (Functor/Applicative/Monad) abstract over containers for
polymorphic code; their `map`/`pure`/`>>=` are ordinary class
methods resolved per use site. The two mechanisms do not interact
and neither is changing: `do` never consults the classes, and a class
constraint never selects a do provider.

The functions and the instances: `map-const` is the Functor `map`
body for `Const` (the class name is `map`, decision D152), and the
Functor instance at the bottom is defined through it (instances live
with their type). `Const`'s Applicative lands with the prelude
split (D157's waiter is discharged): its `pure` fabricates the
`Monoid` payload and its `<*>` combines payloads under `Semigroup`,
so the instance states both constraints (a class constraint entails
nothing; the standing no-superbundle rule). The operator `<$>` is a
class method per decision D2 (operators are class methods with
per-module fixity declarations), so no per-type operator stand-in is
defined here.

import category/functor
import category/applicative
import algebra/semigroup
import algebra/monoid

data Const a b
  | Const: a -> Const a b

Elimination: the carried value.
get-const: forall a b. Const a b -> a
get-const c = case c of
  Const x -> x

Functor body: the carried value is unchanged and the function is
ignored (the constant functor).
map-const: forall m a b. (a -> b) -> Const m a -> Const m b
map-const f c = case c of
  Const x -> Const x

The class instance (instances live with their type), defined
through the body above.
instance Functor_Const m: Functor (Const m)
  map f c = map-const f c
  (<$>) f c = map-const f c

The applicative (D157's waiter is discharged at the prelude
split): `pure` fabricates the `Monoid` payload and `<*>` combines
payloads under `Semigroup`. The instance states both constraints
because a class constraint entails nothing (the standing
no-superbundle rule). The combination is written in prefix form
like the other instance bodies (decision D2's per-module fixity
style keeps `<>` out of this module's parse).
instance Applicative_Const m: (mb: Monoid m, sb: Semigroup m) => Applicative (Const m)
  pure x = Const mempty
  (<*>) cf cg = Const ((<>) (get-const cf) (get-const cg))
  lift-a2 f cx cy = Const ((<>) (get-const cx) (get-const cy))

</details>

<details class="doc-synopsis" open><summary>Synopsis (3 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-Const">Const</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Const</strong> <span class="tok-variable">a</span> <span class="tok-variable">b</span></code></li><li><a class="syn-name" href="#v-get-const">get-const</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">get-const</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((data/const.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/const/#t-Const" title="Const">Const</a> a b) -&gt; a)</code></li><li><a class="syn-name" href="#v-map-const">map-const</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">map-const</strong> :: forall (m: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((a -&gt; b) -&gt; ((data/const.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/const/#t-Const" title="Const">Const</a> m a) -&gt; (data/const.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/const/#t-Const" title="Const">Const</a> m b)))</code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-Const">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Const</strong> <span class="tok-variable">a</span> <span class="tok-variable">b</span></code><span class="doc-sig-links"><a href="#t-Const" title="Permalink">#</a><a href="/packages/stdlib/data/const/source/#L39" title="View source at line 39">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Const"><code><strong class="tok-constructor">Const</strong> :: forall a b. (a -&gt; data/const.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/const/#t-Const" title="Const">Const</a> a b)</code></li></ul></div>
<details class="doc-instances"><summary>Instances (2)</summary><ul><li><code>category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> (data/const.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/const/#t-Const" title="Const">Const</a> m)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/const/#instances">data/const</a></span></li><li><code>category/functor.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/functor/#c-Functor" title="Functor">Functor</a> (data/const.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/const/#t-Const" title="Const">Const</a> m)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/const/#instances">data/const</a></span></li></ul></details>
</div>
</article>

# Values

<article class="doc-entry" id="v-get-const">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">get-const</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((data/const.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/const/#t-Const" title="Const">Const</a> a b) -&gt; a)</code><span class="doc-sig-links"><a href="#v-get-const" title="Permalink">#</a><a href="/packages/stdlib/data/const/source/#L42" title="View source at line 42">Source</a></span></div>
<div class="doc-body">

Elimination: the carried value.

</div>
</article>

<article class="doc-entry" id="v-map-const">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">map-const</strong> :: forall (m: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((a -&gt; b) -&gt; ((data/const.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/const/#t-Const" title="Const">Const</a> m a) -&gt; (data/const.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/const/#t-Const" title="Const">Const</a> m b)))</code><span class="doc-sig-links"><a href="#v-map-const" title="Permalink">#</a><a href="/packages/stdlib/data/const/source/#L48" title="View source at line 48">Source</a></span></div>
<div class="doc-body">

Functor body: the carried value is unchanged and the function is
ignored (the constant functor).

</div>
</article>

# Instances

Exported checked instances declared in this module. For law checking, see [rewrites and optimization](../reference/12-rewrites-and-optimization.md).

<ul class="doc-module-instances">
<li id="i-Applicative_Const"><code>category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> (data/const.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/const/#t-Const" title="Const">Const</a> m)</code> <span class="doc-inst-meta">Implicit · <code>data/const.Applicative_Const</code></span><div class="doc-child-prose">The applicative (D157's waiter is discharged at the prelude split): pure fabricates the Monoid payload and &lt;&gt; combines payloads under Semigroup.</div></li>
<li id="i-Functor_Const"><code>category/functor.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/functor/#c-Functor" title="Functor">Functor</a> (data/const.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/const/#t-Const" title="Const">Const</a> m)</code> <span class="doc-inst-meta">Implicit · <code>data/const.Functor_Const</code></span><div class="doc-child-prose">The class instance (instances live with their type), defined through the body above.</div></li>
</ul>
