# data/compose

Composition of higher-kinded containers with the admitted generic instances.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import data/compose</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/data/compose/source/">View source</a><a href="/packages/search/?q=%2Bdata/compose">Search module</a><a href="/reference-sources/data/compose.cinch" download="data/compose.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

<details class="doc-notes"><summary>Module notes</summary>

Data.Compose: composition of type constructors, the composing piece
of the category family.

`Compose f g a` wraps `f (g a)`: the composite of `f` after `g` at
`a`. `get-compose` is the elimination.

Instance homes: the Functor/Applicative/Monad instances of the
composite arrive with the prelude split's instance homes (they need
the component instances as constraints); the type ships first so the
family's shape is complete.

data Compose f g a
  | Compose: f (g a) -> Compose f g a

get-compose: forall f g a. Compose f g a -> f (g a)
get-compose c = case c of
  Compose x -> x

</details>

<details class="doc-synopsis" open><summary>Synopsis (2 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-Compose">Compose</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Compose</strong> <span class="tok-variable">f</span> <span class="tok-variable">g</span> <span class="tok-variable">a</span></code></li><li><a class="syn-name" href="#v-get-compose">get-compose</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">get-compose</strong> :: forall (f: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (g: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). ((data/compose.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/compose/#t-Compose" title="Compose">Compose</a> f g a) -&gt; (f (g a)))</code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-Compose">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Compose</strong> <span class="tok-variable">f</span> <span class="tok-variable">g</span> <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#t-Compose" title="Permalink">#</a><a href="/packages/stdlib/data/compose/source/#L12" title="View source at line 12">Source</a></span></div>
<div class="doc-body">

Data.Compose: composition of type constructors, the composing piece
of the category family.

`Compose f g a` wraps `f (g a)`: the composite of `f` after `g` at
`a`. `get-compose` is the elimination.

Instance homes: the Functor/Applicative/Monad instances of the
composite arrive with the prelude split's instance homes (they need
the component instances as constraints); the type ships first so the
family's shape is complete.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Compose"><code><strong class="tok-constructor">Compose</strong> :: forall f g a. ((f ((g a))) -&gt; data/compose.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/compose/#t-Compose" title="Compose">Compose</a> f g a)</code></li></ul></div>
</div>
</article>

# Values

<article class="doc-entry" id="v-get-compose">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">get-compose</strong> :: forall (f: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (g: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). ((data/compose.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/compose/#t-Compose" title="Compose">Compose</a> f g a) -&gt; (f (g a)))</code><span class="doc-sig-links"><a href="#v-get-compose" title="Permalink">#</a><a href="/packages/stdlib/data/compose/source/#L15" title="View source at line 15">Source</a></span></div>
</article>
