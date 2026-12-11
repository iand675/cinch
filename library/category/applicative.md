# category/applicative

Container application and value lifting for independent structure-preserving composition.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import category/applicative</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/category/applicative/source/">View source</a><a href="/packages/search/?q=%2Bcategory/applicative">Search module</a><a href="/reference-sources/category/applicative.cinch" download="category/applicative.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [algebra/arithmetic](algebra/arithmetic.md), [category/functor](category/functor.md), [data/core](data/core.md).

<details class="doc-notes"><summary>Module notes</summary>

Category.Applicative: the applicative class over type constructors.

`pure` and the operator `<*>` (infixl 4, decision D2's per-module
fixity declarations) plus `lift-a2`, which lets an instance express
two-effect combination directly. All three are methods so a lawful
instance can implement whichever pair is primitive (`lift-a2 f x y`
is `(<*>) (map f x) y` for the instances below).

Bare `pure` (decision D153): a `pure` carried by an in-scope
non-provider class constraint answers a bare `pure` first; with no
such constraint and this module imported, a bare `pure` is this
class's method (its constraint is solved at the use site); with this
module unimported the D22 provider meaning stands (`do`'s lexically
selected provider is untouched).

`do` notation and these classes (decision D22): `do` picks its
provider lexically per definition; this class abstracts over
containers. The two mechanisms do not interact.

Instance homes: the function instance is structural and lives here
permanently; the List, Option and Result instances got theirs at
the prelude split (Data.List/Data.Option/Data.Result; the list
append helper moved to Data.List with them). `map` in the instance
bodies is the Category.Functor method, resolved at the same
container through its instance there.

The combinators below the class are the free functions an
`Applicative` body needs and none of them is a class method (there
are none to inherit): `void`, `when`, `unless`, `ap`, `replicate-m`.
Each states its own constraint and is reached with an explicit
`import Category.Applicative` (the facade re-exports no class home).

import data/core
import algebra/arithmetic
import category/functor

signature Applicative (f: Type -> Type)
  pure: forall a. a -> f a
  (<*>): forall a b. f (a -> b) -> f a -> f b
  lift-a2: forall a b c. (a -> b -> c) -> f a -> f b -> f c

infixl 4 <*>

Structural: apply a function in an environment to a value in it.
instance Applicative_Function r: Applicative ((->) r)
  pure x _ = x
  (<*>) ff fx r = (ff r) (fx r)
  lift-a2 f fx fy r = f (fx r) (fy r)

------------------------------------------------------------------
The free combinators. Each states its constraint: the class has no
default methods, and a `Monad` does not entail an `Applicative`
(the no-superbundle rule), so the constraint named is the one the
body actually uses.

`void` keeps the structure and discards its values (base's
Data.Functor.void). Its home is this module, whose combinators
below discard their results the same way; `()` is a constant, so
nothing is built and nothing is observed.
void: forall f a. (fun: Functor f) => f a -> f Unit
void v = map (\_ -> ()) v

`when`/`unless`: run the action only under the condition. The
branch that does not run still needs a value of the effect's type
and `pure ()` is the only operation either body uses, which is why
the constraint is `Applicative` (base's own constraint for both).
when: forall f. (app: Applicative f) => Bool -> f Unit -> f Unit
when c act = if c then act else pure ()

unless: forall f. (app: Applicative f) => Bool -> f Unit -> f Unit
unless c act = if c then pure () else act

`ap` is `(<*>)` under the name `Control.Monad` carries for it.
`base` states it at `Monad` because its body there reaches `pure`;
here `Monad` entails no `Applicative`, so the honest constraint is
the `Applicative` itself, whose `<*>` is this function.
ap: forall f a b. (app: Applicative f) => f (a -> b) -> f a -> f b
ap mf mx = (<*>) mf mx

`replicate-m`: the action run `n` times, its results in order. Zero
runs nothing and yields the empty list inside the effect; n runs
the action left to right through `lift-a2`. The count is a `Nat`
because a length cannot be negative and a count that cannot be
negative needs no refusal.
replicate-m: forall f a. (app: Applicative f) => Nat -> f a -> f (List a)
replicate-m n act = case n of
  0 -> pure Nil
  _ -> lift-a2 (\x xs -> Cons x xs) act (replicate-m (n - 1) act)

</details>

<details class="doc-synopsis" open><summary>Synopsis (9 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#c-Applicative">Applicative</a><code class="syn-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Applicative</strong> <span class="tok-variable">f</span></code></li><li class="syn-sub"><a class="syn-name" href="#m-Applicative-pure">pure</a><code class="syn-sig"><strong class="tok-variable">pure</strong> :: forall (f: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (dict: category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> f) =&gt; (a -&gt; (f a))</code></li><li class="syn-sub"><a class="syn-name" href="#m-Applicative-op-3c2a3e">&lt;*&gt;</a><code class="syn-sig"><strong class="tok-variable">&lt;*&gt;</strong> :: forall (f: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). (dict: category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> f) =&gt; ((f (a -&gt; b)) -&gt; ((f a) -&gt; (f b)))</code></li><li class="syn-sub"><a class="syn-name" href="#m-Applicative-lift-a2">lift-a2</a><code class="syn-sig"><strong class="tok-variable">lift-a2</strong> :: forall (f: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (c: <span class="tok-constructor">Type</span>). (dict: category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> f) =&gt; ((a -&gt; (b -&gt; c)) -&gt; ((f a) -&gt; ((f b) -&gt; (f c))))</code></li><li><a class="syn-name" href="#v-ap">ap</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">ap</strong> :: forall (f: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). (app: category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> f) =&gt; ((f (a -&gt; b)) -&gt; ((f a) -&gt; (f b)))</code></li><li><a class="syn-name" href="#v-replicate-m">replicate-m</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">replicate-m</strong> :: forall (f: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (app: category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> f) =&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; ((f a) -&gt; (f (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a))))</code></li><li><a class="syn-name" href="#v-unless">unless</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">unless</strong> :: forall (f: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>). (app: category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> f) =&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> -&gt; ((f <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>) -&gt; (f <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code></li><li><a class="syn-name" href="#v-void">void</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">void</strong> :: forall (f: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (fun: category/functor.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/functor/#c-Functor" title="Functor">Functor</a> f) =&gt; ((f a) -&gt; (f <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code></li><li><a class="syn-name" href="#v-when">when</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">when</strong> :: forall (f: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>). (app: category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> f) =&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> -&gt; ((f <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>) -&gt; (f <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code></li></ul>
</details>

# Signatures

<article class="doc-entry" id="c-Applicative">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Applicative</strong> <span class="tok-variable">f</span></code><span class="doc-sig-links"><a href="#c-Applicative" title="Permalink">#</a><a href="/packages/stdlib/category/applicative/source/#L37" title="View source at line 37">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Methods</h4><ul><li id="m-Applicative-pure"><div class="doc-method-row"><code><strong class="tok-variable">pure</strong> :: forall (f: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (dict: category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> f) =&gt; (a -&gt; (f a))</code><span class="doc-sig-links"><a href="#m-Applicative-pure" title="Permalink">#</a><a href="/packages/stdlib/category/applicative/source/#L38">Source</a></span></div></li><li id="m-Applicative-op-3c2a3e"><div class="doc-method-row"><code><strong class="tok-variable">&lt;*&gt;</strong> :: forall (f: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). (dict: category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> f) =&gt; ((f (a -&gt; b)) -&gt; ((f a) -&gt; (f b)))</code><span class="doc-sig-links"><a href="#m-Applicative-op-3c2a3e" title="Permalink">#</a><a href="/packages/stdlib/category/applicative/source/#L39">Source</a></span></div></li><li id="m-Applicative-lift-a2"><div class="doc-method-row"><code><strong class="tok-variable">lift-a2</strong> :: forall (f: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (c: <span class="tok-constructor">Type</span>). (dict: category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> f) =&gt; ((a -&gt; (b -&gt; c)) -&gt; ((f a) -&gt; ((f b) -&gt; (f c))))</code><span class="doc-sig-links"><a href="#m-Applicative-lift-a2" title="Permalink">#</a><a href="/packages/stdlib/category/applicative/source/#L40">Source</a></span></div></li></ul></div>
<details class="doc-instances"><summary>Instances (7)</summary><ul><li><code>category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> ((-&gt;) r)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/category/applicative/#instances">category/applicative</a></span></li><li><code>category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> (data/const.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/const/#t-Const" title="Const">Const</a> m)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/const/#instances">data/const</a></span></li><li><code>category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> data/identity.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/identity/#t-Identity" title="Identity">Identity</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/identity/#instances">data/identity</a></span></li><li><code>category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/list/#instances">data/list</a></span></li><li><code>category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/option/#instances">data/option</a></span></li><li><code>category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/result/#instances">data/result</a></span></li><li><code>category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/effect/stm/#instances">effect/stm</a></span></li></ul></details>
</div>
</article>

# Values

<article class="doc-entry" id="v-ap">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">ap</strong> :: forall (f: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). (app: category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> f) =&gt; ((f (a -&gt; b)) -&gt; ((f a) -&gt; (f b)))</code><span class="doc-sig-links"><a href="#v-ap" title="Permalink">#</a><a href="/packages/stdlib/category/applicative/source/#L77" title="View source at line 77">Source</a></span></div>
<div class="doc-body">

`ap` is `(<*>)` under the name `Control.Monad` carries for it.
`base` states it at `Monad` because its body there reaches `pure`;
here `Monad` entails no `Applicative`, so the honest constraint is
the `Applicative` itself, whose `<*>` is this function.

</div>
</article>

<article class="doc-entry" id="v-replicate-m">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">replicate-m</strong> :: forall (f: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (app: category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> f) =&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; ((f a) -&gt; (f (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a))))</code><span class="doc-sig-links"><a href="#v-replicate-m" title="Permalink">#</a><a href="/packages/stdlib/category/applicative/source/#L85" title="View source at line 85">Source</a></span></div>
<div class="doc-body">

`replicate-m`: the action run `n` times, its results in order. Zero
runs nothing and yields the empty list inside the effect; n runs
the action left to right through `lift-a2`. The count is a `Nat`
because a length cannot be negative and a count that cannot be
negative needs no refusal.

</div>
</article>

<article class="doc-entry" id="v-unless">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">unless</strong> :: forall (f: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>). (app: category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> f) =&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> -&gt; ((f <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>) -&gt; (f <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code><span class="doc-sig-links"><a href="#v-unless" title="Permalink">#</a><a href="/packages/stdlib/category/applicative/source/#L70" title="View source at line 70">Source</a></span></div>
</article>

<article class="doc-entry" id="v-void">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">void</strong> :: forall (f: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (fun: category/functor.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/functor/#c-Functor" title="Functor">Functor</a> f) =&gt; ((f a) -&gt; (f <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code><span class="doc-sig-links"><a href="#v-void" title="Permalink">#</a><a href="/packages/stdlib/category/applicative/source/#L60" title="View source at line 60">Source</a></span></div>
<div class="doc-body">

`void` keeps the structure and discards its values (base's
Data.Functor.void). Its home is this module, whose combinators
below discard their results the same way; `()` is a constant, so
nothing is built and nothing is observed.

</div>
</article>

<article class="doc-entry" id="v-when">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">when</strong> :: forall (f: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>). (app: category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> f) =&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> -&gt; ((f <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>) -&gt; (f <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code><span class="doc-sig-links"><a href="#v-when" title="Permalink">#</a><a href="/packages/stdlib/category/applicative/source/#L67" title="View source at line 67">Source</a></span></div>
<div class="doc-body">

`when`/`unless`: run the action only under the condition. The
branch that does not run still needs a value of the effect's type
and `pure ()` is the only operation either body uses, which is why
the constraint is `Applicative` (base's own constraint for both).

</div>
</article>

# Operator fixities

| Operator | Associativity | Precedence |
| --- | --- | --- |
| `<*>` | `infixl` | `4` |

# Instances

Exported checked instances declared in this module. For law checking, see [rewrites and optimization](../reference/12-rewrites-and-optimization.md).

<ul class="doc-module-instances">
<li id="i-Applicative_Function"><code>category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> ((-&gt;) r)</code> <span class="doc-inst-meta">Implicit · <code>category/applicative.Applicative_Function</code></span><div class="doc-child-prose">Structural: apply a function in an environment to a value in it.</div></li>
</ul>
