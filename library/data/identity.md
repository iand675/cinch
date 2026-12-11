# data/identity

The identity container and its generic abstraction instances.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import data/identity</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/data/identity/source/">View source</a><a href="/packages/search/?q=%2Bdata/identity">Search module</a><a href="/reference-sources/data/identity.cinch" download="data/identity.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [category/applicative](category/applicative.md), [category/functor](category/functor.md), [category/monad](category/monad.md).

<details class="doc-notes"><summary>Module notes</summary>

The identity type: the universal visitor that changes nothing. It is
the unit of the category family (the identity functor and the trivial
monad), so its operations below are the instance method bodies the
Category.* classes carry as this type's instances.

Module name: `Data.Identity` (the module scheme's name,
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

The functions and the instances: the functions below are the
instance method bodies (Functor `map`, Applicative `pure`/`<*>`/
`lift-a2`, Monad `>>=`/`join`; there is no `return`, decision D152).
The classes have landed (higher-kinded parameters), so the instances
at the bottom are defined through these bodies: the plain functions
stay as the type's direct API and the class methods resolve to them.
The operators `<$>`, `<*>` and `>>=` are class methods per decision
D2 (operators are class methods with per-module fixity
declarations), so no per-type operator stand-ins are defined here.

import category/functor
import category/applicative
import category/monad

data Identity a
  | Identity: a -> Identity a

Elimination: the wrapped value.
run-identity: forall a. Identity a -> a
run-identity v = case v of
  Identity x -> x

Functor body: map over the wrapped value.
map-identity: forall a b. (a -> b) -> Identity a -> Identity b
map-identity f v = case v of
  Identity x -> Identity (f x)

Applicative body.
pure-identity: forall a. a -> Identity a
pure-identity x = Identity x

Applicative body: apply a wrapped function to a wrapped value.
ap-identity: forall a b. Identity (a -> b) -> Identity a -> Identity b
ap-identity vf vx = case vf of
  Identity f -> map-identity f vx

Applicative body: lift a two-argument function.
lift-a2-identity: forall a b c. (a -> b -> c) -> Identity a -> Identity b -> Identity c
lift-a2-identity f vx vy = ap-identity (map-identity f vx) vy

Monad body: sequence a dependent computation.
bind-identity: forall a b. Identity a -> (a -> Identity b) -> Identity b
bind-identity v k = case v of
  Identity x -> k x

Monad body: collapse one layer.
join-identity: forall a. Identity (Identity a) -> Identity a
join-identity vv = case vv of
  Identity v -> v

The class instances (instances live with their type), defined
through the bodies above.

instance Functor_Identity: Functor Identity
  map f v = map-identity f v
  (<$>) f v = map-identity f v

instance Applicative_Identity: Applicative Identity
  pure x = pure-identity x
  (<*>) vf vx = ap-identity vf vx
  lift-a2 f vx vy = lift-a2-identity f vx vy

instance Monad_Identity: Monad Identity
  (>>=) v k = bind-identity v k
  join vv = join-identity vv

</details>

<details class="doc-synopsis" open><summary>Synopsis (8 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-Identity">Identity</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Identity</strong> <span class="tok-variable">a</span></code></li><li><a class="syn-name" href="#v-ap-identity">ap-identity</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">ap-identity</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((data/identity.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/identity/#t-Identity" title="Identity">Identity</a> (a -&gt; b)) -&gt; ((data/identity.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/identity/#t-Identity" title="Identity">Identity</a> a) -&gt; (data/identity.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/identity/#t-Identity" title="Identity">Identity</a> b)))</code></li><li><a class="syn-name" href="#v-bind-identity">bind-identity</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bind-identity</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((data/identity.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/identity/#t-Identity" title="Identity">Identity</a> a) -&gt; ((a -&gt; (data/identity.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/identity/#t-Identity" title="Identity">Identity</a> b)) -&gt; (data/identity.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/identity/#t-Identity" title="Identity">Identity</a> b)))</code></li><li><a class="syn-name" href="#v-join-identity">join-identity</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">join-identity</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/identity.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/identity/#t-Identity" title="Identity">Identity</a> (data/identity.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/identity/#t-Identity" title="Identity">Identity</a> a)) -&gt; (data/identity.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/identity/#t-Identity" title="Identity">Identity</a> a))</code></li><li><a class="syn-name" href="#v-lift-a2-identity">lift-a2-identity</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">lift-a2-identity</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (c: <span class="tok-constructor">Type</span>). ((a -&gt; (b -&gt; c)) -&gt; ((data/identity.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/identity/#t-Identity" title="Identity">Identity</a> a) -&gt; ((data/identity.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/identity/#t-Identity" title="Identity">Identity</a> b) -&gt; (data/identity.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/identity/#t-Identity" title="Identity">Identity</a> c))))</code></li><li><a class="syn-name" href="#v-map-identity">map-identity</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">map-identity</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((a -&gt; b) -&gt; ((data/identity.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/identity/#t-Identity" title="Identity">Identity</a> a) -&gt; (data/identity.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/identity/#t-Identity" title="Identity">Identity</a> b)))</code></li><li><a class="syn-name" href="#v-pure-identity">pure-identity</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">pure-identity</strong> :: forall (a: <span class="tok-constructor">Type</span>). (a -&gt; (data/identity.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/identity/#t-Identity" title="Identity">Identity</a> a))</code></li><li><a class="syn-name" href="#v-run-identity">run-identity</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">run-identity</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/identity.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/identity/#t-Identity" title="Identity">Identity</a> a) -&gt; a)</code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-Identity">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Identity</strong> <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#t-Identity" title="Permalink">#</a><a href="/packages/stdlib/data/identity/source/#L36" title="View source at line 36">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Identity"><code><strong class="tok-constructor">Identity</strong> :: forall a. (a -&gt; data/identity.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/identity/#t-Identity" title="Identity">Identity</a> a)</code></li></ul></div>
<details class="doc-instances"><summary>Instances (3)</summary><ul><li><code>category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> data/identity.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/identity/#t-Identity" title="Identity">Identity</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/identity/#instances">data/identity</a></span></li><li><code>category/functor.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/functor/#c-Functor" title="Functor">Functor</a> data/identity.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/identity/#t-Identity" title="Identity">Identity</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/identity/#instances">data/identity</a></span></li><li><code>category/monad.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/monad/#c-Monad" title="Monad">Monad</a> data/identity.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/identity/#t-Identity" title="Identity">Identity</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/identity/#instances">data/identity</a></span></li></ul></details>
</div>
</article>

# Values

<article class="doc-entry" id="v-ap-identity">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">ap-identity</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((data/identity.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/identity/#t-Identity" title="Identity">Identity</a> (a -&gt; b)) -&gt; ((data/identity.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/identity/#t-Identity" title="Identity">Identity</a> a) -&gt; (data/identity.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/identity/#t-Identity" title="Identity">Identity</a> b)))</code><span class="doc-sig-links"><a href="#v-ap-identity" title="Permalink">#</a><a href="/packages/stdlib/data/identity/source/#L53" title="View source at line 53">Source</a></span></div>
<div class="doc-body">

Applicative body: apply a wrapped function to a wrapped value.

</div>
</article>

<article class="doc-entry" id="v-bind-identity">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bind-identity</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((data/identity.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/identity/#t-Identity" title="Identity">Identity</a> a) -&gt; ((a -&gt; (data/identity.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/identity/#t-Identity" title="Identity">Identity</a> b)) -&gt; (data/identity.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/identity/#t-Identity" title="Identity">Identity</a> b)))</code><span class="doc-sig-links"><a href="#v-bind-identity" title="Permalink">#</a><a href="/packages/stdlib/data/identity/source/#L62" title="View source at line 62">Source</a></span></div>
<div class="doc-body">

Monad body: sequence a dependent computation.

</div>
</article>

<article class="doc-entry" id="v-join-identity">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">join-identity</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/identity.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/identity/#t-Identity" title="Identity">Identity</a> (data/identity.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/identity/#t-Identity" title="Identity">Identity</a> a)) -&gt; (data/identity.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/identity/#t-Identity" title="Identity">Identity</a> a))</code><span class="doc-sig-links"><a href="#v-join-identity" title="Permalink">#</a><a href="/packages/stdlib/data/identity/source/#L67" title="View source at line 67">Source</a></span></div>
<div class="doc-body">

Monad body: collapse one layer.

</div>
</article>

<article class="doc-entry" id="v-lift-a2-identity">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">lift-a2-identity</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (c: <span class="tok-constructor">Type</span>). ((a -&gt; (b -&gt; c)) -&gt; ((data/identity.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/identity/#t-Identity" title="Identity">Identity</a> a) -&gt; ((data/identity.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/identity/#t-Identity" title="Identity">Identity</a> b) -&gt; (data/identity.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/identity/#t-Identity" title="Identity">Identity</a> c))))</code><span class="doc-sig-links"><a href="#v-lift-a2-identity" title="Permalink">#</a><a href="/packages/stdlib/data/identity/source/#L58" title="View source at line 58">Source</a></span></div>
<div class="doc-body">

Applicative body: lift a two-argument function.

</div>
</article>

<article class="doc-entry" id="v-map-identity">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">map-identity</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((a -&gt; b) -&gt; ((data/identity.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/identity/#t-Identity" title="Identity">Identity</a> a) -&gt; (data/identity.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/identity/#t-Identity" title="Identity">Identity</a> b)))</code><span class="doc-sig-links"><a href="#v-map-identity" title="Permalink">#</a><a href="/packages/stdlib/data/identity/source/#L44" title="View source at line 44">Source</a></span></div>
<div class="doc-body">

Functor body: map over the wrapped value.

</div>
</article>

<article class="doc-entry" id="v-pure-identity">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">pure-identity</strong> :: forall (a: <span class="tok-constructor">Type</span>). (a -&gt; (data/identity.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/identity/#t-Identity" title="Identity">Identity</a> a))</code><span class="doc-sig-links"><a href="#v-pure-identity" title="Permalink">#</a><a href="/packages/stdlib/data/identity/source/#L49" title="View source at line 49">Source</a></span></div>
<div class="doc-body">

Applicative body.

</div>
</article>

<article class="doc-entry" id="v-run-identity">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">run-identity</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/identity.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/identity/#t-Identity" title="Identity">Identity</a> a) -&gt; a)</code><span class="doc-sig-links"><a href="#v-run-identity" title="Permalink">#</a><a href="/packages/stdlib/data/identity/source/#L39" title="View source at line 39">Source</a></span></div>
<div class="doc-body">

Elimination: the wrapped value.

</div>
</article>

# Instances

Exported checked instances declared in this module. For law checking, see [rewrites and optimization](../reference/12-rewrites-and-optimization.md).

<ul class="doc-module-instances">
<li id="i-Applicative_Identity"><code>category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> data/identity.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/identity/#t-Identity" title="Identity">Identity</a></code> <span class="doc-inst-meta">Implicit · <code>data/identity.Applicative_Identity</code></span></li>
<li id="i-Functor_Identity"><code>category/functor.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/functor/#c-Functor" title="Functor">Functor</a> data/identity.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/identity/#t-Identity" title="Identity">Identity</a></code> <span class="doc-inst-meta">Implicit · <code>data/identity.Functor_Identity</code></span><div class="doc-child-prose">The class instances (instances live with their type), defined through the bodies above.</div></li>
<li id="i-Monad_Identity"><code>category/monad.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/monad/#c-Monad" title="Monad">Monad</a> data/identity.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/identity/#t-Identity" title="Identity">Identity</a></code> <span class="doc-inst-meta">Implicit · <code>data/identity.Monad_Identity</code></span></li>
</ul>
