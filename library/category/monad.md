# category/monad

Container-dependent composition through the admitted higher-kinded class vocabulary.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import category/monad</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/category/monad/source/">View source</a><a href="/packages/search/?q=%2Bcategory/monad">Search module</a><a href="/reference-sources/category/monad.cinch" download="category/monad.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [category/applicative](category/applicative.md).

<details class="doc-notes"><summary>Module notes</summary>

Category.Monad: the monad class over type constructors.

Monad is `>>=` (infixl 1, decision D2's per-module fixity
declarations) and `join`. There is NO `return` method (`return` is
handler-clause syntax; decision D152): `pure` lives on
Category.Applicative, and the monad laws state `pure` under an added
`Applicative f` constraint (the bare-`pure` rule, decision D153).
The import below is explicit because a class constraint entails
nothing (the standing no-superbundle rule): `Monad` does not extend
`Applicative`, and every function states the constraints it uses.

`do` notation and these classes (decision D22): `do` picks its
provider lexically per definition; this class abstracts over
containers. The two mechanisms do not interact.

Instance homes: the function instance is structural and lives here
permanently; the List, Option and Result instances got theirs at
the prelude split (Data.List/Data.Option/Data.Result).

The combinators below the class are the free functions `base`'s
Control.Monad carries (`>=>`, `<=<`); each states its constraint and
is reached with an explicit `import Category.Monad` (the facade
re-exports no class home). The traversals that combine this class
with a container live in Category.Traversable, which imports this
module (the class homes collect in dependency order).

import category/applicative

signature Monad (f: Type -> Type)
  (>>=): forall a b. f a -> (a -> f b) -> f b
  join: forall a. f (f a) -> f a

infixl 1 >>=
infixr 1 >=>, <=<

Structural: feed a function's result into the continuation.
instance Monad_Function r: Monad ((->) r)
  (>>=) fx k r = (k (fx r)) r
  join ffx r = (ffx r) r

------------------------------------------------------------------
Kleisli composition: two monadic steps composed into one, the
first step's result feeding the second (base's Control.Monad
operators, whose fixity is redeclared here per decision D2 so a
consumer importing this module parses them). Only `>>=` is used,
so `Monad` is the whole constraint. `join` is not redefined: the
class method is the whole of it.

Left to right: `f >=> g` is the sequenced pair, the order effects
run and results flow in.
(>=>): forall m a b c. (mon: Monad m) => (a -> m b) -> (b -> m c) -> a -> m c
(>=>) f g x = (>>=) (f x) g

Right to left: `g <=< f` is `f >=> g`, the direction that reads
like function composition. Eta-expanded to the signature's arity
(the bootstrap checks a definition against every arrow of its
signature, so a body that stops at the second arrow is read as arity
two against an arity-three signature).
(<=<): forall m a b c. (mon: Monad m) => (b -> m c) -> (a -> m b) -> a -> m c
(<=<) g f x = (>=>) f g x

</details>

<details class="doc-synopsis" open><summary>Synopsis (5 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#c-Monad">Monad</a><code class="syn-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Monad</strong> <span class="tok-variable">f</span></code></li><li class="syn-sub"><a class="syn-name" href="#m-Monad-op-3e3e3d">&gt;&gt;=</a><code class="syn-sig"><strong class="tok-variable">&gt;&gt;=</strong> :: forall (f: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). (dict: category/monad.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/monad/#c-Monad" title="Monad">Monad</a> f) =&gt; ((f a) -&gt; ((a -&gt; (f b)) -&gt; (f b)))</code></li><li class="syn-sub"><a class="syn-name" href="#m-Monad-join">join</a><code class="syn-sig"><strong class="tok-variable">join</strong> :: forall (f: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (dict: category/monad.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/monad/#c-Monad" title="Monad">Monad</a> f) =&gt; ((f (f a)) -&gt; (f a))</code></li><li><a class="syn-name" href="#v-op-3c3d3c">&lt;=&lt;</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">&lt;=&lt;</strong> :: forall (m: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (c: <span class="tok-constructor">Type</span>). (mon: category/monad.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/monad/#c-Monad" title="Monad">Monad</a> m) =&gt; ((b -&gt; (m c)) -&gt; ((a -&gt; (m b)) -&gt; (a -&gt; (m c))))</code></li><li><a class="syn-name" href="#v-op-3e3d3e">&gt;=&gt;</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">&gt;=&gt;</strong> :: forall (m: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (c: <span class="tok-constructor">Type</span>). (mon: category/monad.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/monad/#c-Monad" title="Monad">Monad</a> m) =&gt; ((a -&gt; (m b)) -&gt; ((b -&gt; (m c)) -&gt; (a -&gt; (m c))))</code></li></ul>
</details>

# Signatures

<article class="doc-entry" id="c-Monad">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Monad</strong> <span class="tok-variable">f</span></code><span class="doc-sig-links"><a href="#c-Monad" title="Permalink">#</a><a href="/packages/stdlib/category/monad/source/#L29" title="View source at line 29">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Methods</h4><ul><li id="m-Monad-op-3e3e3d"><div class="doc-method-row"><code><strong class="tok-variable">&gt;&gt;=</strong> :: forall (f: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). (dict: category/monad.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/monad/#c-Monad" title="Monad">Monad</a> f) =&gt; ((f a) -&gt; ((a -&gt; (f b)) -&gt; (f b)))</code><span class="doc-sig-links"><a href="#m-Monad-op-3e3e3d" title="Permalink">#</a><a href="/packages/stdlib/category/monad/source/#L30">Source</a></span></div></li><li id="m-Monad-join"><div class="doc-method-row"><code><strong class="tok-variable">join</strong> :: forall (f: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (dict: category/monad.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/monad/#c-Monad" title="Monad">Monad</a> f) =&gt; ((f (f a)) -&gt; (f a))</code><span class="doc-sig-links"><a href="#m-Monad-join" title="Permalink">#</a><a href="/packages/stdlib/category/monad/source/#L31">Source</a></span></div></li></ul></div>
<details class="doc-instances"><summary>Instances (6)</summary><ul><li><code>category/monad.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/monad/#c-Monad" title="Monad">Monad</a> ((-&gt;) r)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/category/monad/#instances">category/monad</a></span></li><li><code>category/monad.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/monad/#c-Monad" title="Monad">Monad</a> data/identity.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/identity/#t-Identity" title="Identity">Identity</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/identity/#instances">data/identity</a></span></li><li><code>category/monad.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/monad/#c-Monad" title="Monad">Monad</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/list/#instances">data/list</a></span></li><li><code>category/monad.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/monad/#c-Monad" title="Monad">Monad</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/option/#instances">data/option</a></span></li><li><code>category/monad.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/monad/#c-Monad" title="Monad">Monad</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/result/#instances">data/result</a></span></li><li><code>category/monad.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/monad/#c-Monad" title="Monad">Monad</a> effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/effect/stm/#instances">effect/stm</a></span></li></ul></details>
</div>
</article>

# Values

<article class="doc-entry" id="v-op-3c3d3c">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">&lt;=&lt;</strong> :: forall (m: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (c: <span class="tok-constructor">Type</span>). (mon: category/monad.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/monad/#c-Monad" title="Monad">Monad</a> m) =&gt; ((b -&gt; (m c)) -&gt; ((a -&gt; (m b)) -&gt; (a -&gt; (m c))))</code><span class="doc-sig-links"><a href="#v-op-3c3d3c" title="Permalink">#</a><a href="/packages/stdlib/category/monad/source/#L59" title="View source at line 59">Source</a></span></div>
<div class="doc-body">

Right to left: `g <=< f` is `f >=> g`, the direction that reads
like function composition. Eta-expanded to the signature's arity
(the bootstrap checks a definition against every arrow of its
signature, so a body that stops at the second arrow is read as arity
two against an arity-three signature).

</div>
</article>

<article class="doc-entry" id="v-op-3e3d3e">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">&gt;=&gt;</strong> :: forall (m: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (c: <span class="tok-constructor">Type</span>). (mon: category/monad.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/monad/#c-Monad" title="Monad">Monad</a> m) =&gt; ((a -&gt; (m b)) -&gt; ((b -&gt; (m c)) -&gt; (a -&gt; (m c))))</code><span class="doc-sig-links"><a href="#v-op-3e3d3e" title="Permalink">#</a><a href="/packages/stdlib/category/monad/source/#L51" title="View source at line 51">Source</a></span></div>
<div class="doc-body">

Left to right: `f >=> g` is the sequenced pair, the order effects
run and results flow in.

</div>
</article>

# Operator fixities

| Operator | Associativity | Precedence |
| --- | --- | --- |
| `<=<` | `infixr` | `1` |
| `>=>` | `infixr` | `1` |
| `>>=` | `infixl` | `1` |

# Instances

Exported checked instances declared in this module. For law checking, see [rewrites and optimization](../reference/12-rewrites-and-optimization.md).

<ul class="doc-module-instances">
<li id="i-Monad_Function"><code>category/monad.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/monad/#c-Monad" title="Monad">Monad</a> ((-&gt;) r)</code> <span class="doc-inst-meta">Implicit · <code>category/monad.Monad_Function</code></span><div class="doc-child-prose">Structural: feed a function's result into the continuation.</div></li>
</ul>
