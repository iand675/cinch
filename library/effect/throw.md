# effect/throw

Typed short-circuiting algebraic error effect (Throw e) with cross-call cooperative bubbling, throw, catch, and try-throw.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import effect/throw</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/effect/throw/source/">View source</a><a href="/packages/search/?q=%2Beffect/throw">Search module</a><a href="/reference-sources/effect/throw.cinch" download="effect/throw.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [data/core](data/core.md).

<details class="doc-notes"><summary>Module notes</summary>

Effect.Throw: typed short-circuiting algebraic error effect.

`Throw e` is a type-parameterized algebraic effect lowered via Koka-style
evidence passing and cooperative bubbling:
  * Pure (`->{}`) functions pay zero overhead and retain `nounwind`/`willreturn`.
  * `throw err` unwinds cooperatively across arbitrarily deep call chains,
    running exact Perceus reference-count drops on every popped frame.
  * Distinct error types (`Throw ParseErr`, `Throw IoErr`) carry distinct
    canonical label hashes and compose cleanly with nested `catch` prompts.
import data/core (Result, Ok, Err)
export Throw, throw, catch, try-throw

effect Throw (e: Type)
  throw: forall a. e -> [Throw e] a

| Run `body` under a `Throw e` handler, capturing any thrown `e` as `Err e`
and wrapping a normal completion as `Ok x`.
catch: forall e a (r: Row). ( [Throw e, ..r] a) -> [..r] Result e a
catch body = handle body with (handler Throw e
  return x -> Ok x
  throw err -> Err err)

| Lift a `Result e a` value into the `Throw e` effect.
try-throw: forall e a. Result e a -> [Throw e] a
try-throw res = case res of
  Ok x -> x
  Err err -> throw err

</details>

<details class="doc-synopsis" open><summary>Synopsis (4 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-Throw">Throw</a><code class="syn-sig"><span class="tok-keyword">effect</span> <strong class="doc-decl-name tok-constructor">Throw</strong> <span class="tok-variable">e</span></code></li><li><a class="syn-name" href="#v-catch">catch</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">catch</strong> :: forall (e: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (r: <span class="tok-constructor">Row</span>). (([effect/throw.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/throw/" title="Throw">Throw</a> e, ..r] a) -&gt; [..r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e a))</code></li><li><a class="syn-name" href="#v-throw">throw</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">throw</strong> :: forall (e: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (e -&gt; [effect/throw.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/throw/" title="Throw">Throw</a> e] a)</code></li><li><a class="syn-name" href="#v-try-throw">try-throw</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">try-throw</strong> :: forall (e: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e a) -&gt; [effect/throw.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/throw/" title="Throw">Throw</a> e] a)</code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-Throw">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">effect</span> <strong class="doc-decl-name tok-constructor">Throw</strong> <span class="tok-variable">e</span></code><span class="doc-sig-links"><a href="#t-Throw" title="Permalink">#</a><a href="/packages/stdlib/effect/throw/source/#L13" title="View source at line 13">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Fields</h4><ul><li><code>throw</code></li></ul></div>
</div>
</article>

# Values

<article class="doc-entry" id="v-catch">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">catch</strong> :: forall (e: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (r: <span class="tok-constructor">Row</span>). (([effect/throw.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/throw/" title="Throw">Throw</a> e, ..r] a) -&gt; [..r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e a))</code><span class="doc-sig-links"><a href="#v-catch" title="Permalink">#</a><a href="/packages/stdlib/effect/throw/source/#L18" title="View source at line 18">Source</a></span></div>
<div class="doc-body">

Run `body` under a `Throw e` handler, capturing any thrown `e` as `Err e`
and wrapping a normal completion as `Ok x`.

</div>
</article>

<article class="doc-entry" id="v-throw">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">throw</strong> :: forall (e: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (e -&gt; [effect/throw.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/throw/" title="Throw">Throw</a> e] a)</code><span class="doc-sig-links"><a href="#v-throw" title="Permalink">#</a><a href="/packages/stdlib/effect/throw/source/" title="View source">Source</a></span></div>
</article>

<article class="doc-entry" id="v-try-throw">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">try-throw</strong> :: forall (e: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e a) -&gt; [effect/throw.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/throw/" title="Throw">Throw</a> e] a)</code><span class="doc-sig-links"><a href="#v-try-throw" title="Permalink">#</a><a href="/packages/stdlib/effect/throw/source/#L24" title="View source at line 24">Source</a></span></div>
<div class="doc-body">

Lift a `Result e a` value into the `Throw e` effect.

</div>
</article>
