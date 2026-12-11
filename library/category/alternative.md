# category/alternative

Empty and choice operations for admitted higher-kinded containers.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import category/alternative</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/category/alternative/source/">View source</a><a href="/packages/search/?q=%2Bcategory/alternative">Search module</a><a href="/reference-sources/category/alternative.cinch" download="category/alternative.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [category/applicative](category/applicative.md).

<details class="doc-notes"><summary>Module notes</summary>

Category.Alternative: the class of containers with an identity for
choice.

`empty` is the nullary method (the dictionary carries the value
itself) and `<|>` is the choice operator (infixl 3, decision D2's
per-module fixity declarations). As in Haskell the class sits over
Applicative (the import below).

`Alternative (Result e)` is omitted by design: its `empty` needs a
distinguished error value, which is a Monoid on `e`'s error type;
it belongs with the Monoid integration, not here.

Instance homes: the List and Option instances got theirs at the
prelude split (Data.List/Data.Option).

import category/applicative

signature Alternative (f: Type -> Type)
  empty: forall a. f a
  (<|>): forall a. f a -> f a -> f a

infixl 3 <|>

</details>

<details class="doc-synopsis" open><summary>Synopsis (3 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#c-Alternative">Alternative</a><code class="syn-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Alternative</strong> <span class="tok-variable">f</span></code></li><li class="syn-sub"><a class="syn-name" href="#m-Alternative-empty">empty</a><code class="syn-sig"><strong class="tok-variable">empty</strong> :: forall (f: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (dict: category/alternative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/alternative/#c-Alternative" title="Alternative">Alternative</a> f) =&gt; (f a)</code></li><li class="syn-sub"><a class="syn-name" href="#m-Alternative-op-3c7c3e">&lt;|&gt;</a><code class="syn-sig"><strong class="tok-variable">&lt;|&gt;</strong> :: forall (f: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (dict: category/alternative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/alternative/#c-Alternative" title="Alternative">Alternative</a> f) =&gt; ((f a) -&gt; ((f a) -&gt; (f a)))</code></li></ul>
</details>

# Signatures

<article class="doc-entry" id="c-Alternative">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Alternative</strong> <span class="tok-variable">f</span></code><span class="doc-sig-links"><a href="#c-Alternative" title="Permalink">#</a><a href="/packages/stdlib/category/alternative/source/#L18" title="View source at line 18">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Methods</h4><ul><li id="m-Alternative-empty"><div class="doc-method-row"><code><strong class="tok-variable">empty</strong> :: forall (f: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (dict: category/alternative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/alternative/#c-Alternative" title="Alternative">Alternative</a> f) =&gt; (f a)</code><span class="doc-sig-links"><a href="#m-Alternative-empty" title="Permalink">#</a><a href="/packages/stdlib/category/alternative/source/#L19">Source</a></span></div></li><li id="m-Alternative-op-3c7c3e"><div class="doc-method-row"><code><strong class="tok-variable">&lt;|&gt;</strong> :: forall (f: <span class="tok-constructor">Type</span> -&gt; <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (dict: category/alternative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/alternative/#c-Alternative" title="Alternative">Alternative</a> f) =&gt; ((f a) -&gt; ((f a) -&gt; (f a)))</code><span class="doc-sig-links"><a href="#m-Alternative-op-3c7c3e" title="Permalink">#</a><a href="/packages/stdlib/category/alternative/source/#L20">Source</a></span></div></li></ul></div>
<details class="doc-instances"><summary>Instances (3)</summary><ul><li><code>category/alternative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/alternative/#c-Alternative" title="Alternative">Alternative</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/list/#instances">data/list</a></span></li><li><code>category/alternative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/alternative/#c-Alternative" title="Alternative">Alternative</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/option/#instances">data/option</a></span></li><li><code>category/alternative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/alternative/#c-Alternative" title="Alternative">Alternative</a> effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/effect/stm/#instances">effect/stm</a></span></li></ul></details>
</div>
</article>

# Operator fixities

| Operator | Associativity | Precedence |
| --- | --- | --- |
| `<\|>` | `infixl` | `3` |
