# effect/stm/tsem

A counting semaphore for transactions: wait takes a permit or retries, signal returns one.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import effect/stm/tsem</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/effect/stm/tsem/source/">View source</a><a href="/packages/search/?q=%2Beffect/stm/tsem">Search module</a><a href="/reference-sources/effect/stm/tsem.cinch" download="effect/stm/tsem.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [data/machine](data/machine.md), [effect/stm](effect/stm.md).

<details class="doc-notes"><summary>Module notes</summary>

Effect.Stm.TSem: a counting semaphore of transactions.

A semaphore holds a number of permits. `tsem-wait` takes one and
waits while there are none; `tsem-signal` returns one. Because both
are transactions, taking a permit composes with whatever else the
transaction does: it takes the permit and does the rest, or neither.

There is no fairness: a returned permit goes to whichever waiter
commits first.

Module scheme (design/base-library.md): a concrete type over
`Effect.Stm`, shipped beside it.

import data/machine (saturating-add-u64, wrapping-sub-u64)
import effect/stm

export TSem, tsem-new, tsem-new-io, tsem-wait, tsem-try-wait, tsem-signal, tsem-signal-n, tsem-available

data TSem
  | MkTSem: TVar U64 -> TSem

A semaphore with `permits` permits.
tsem-new: U64 -> STM TSem
tsem-new permits = stm-map (\t -> MkTSem t) (tvar-new permits)

tsem-new-io: U64 -> [STM] TSem
tsem-new-io permits = MkTSem (tvar-new-io permits)

Take a permit, or answer False when there is none.
tsem-try-wait: TSem -> STM Bool
tsem-try-wait (MkTSem t) = stm-bind (tvar-read t) (\n ->
  if 0 < n then stm-map (\_ -> True) (tvar-write t (wrapping-sub-u64 n 1)) else stm-pure False)

Take a permit. Waits while there is none.
tsem-wait: TSem -> STM Unit
tsem-wait s = stm-bind (tsem-try-wait s) (\ok -> check ok)

Return a permit.
tsem-signal: TSem -> STM Unit
tsem-signal (MkTSem t) = tvar-modify t (\n -> saturating-add-u64 n 1)

Return `k` permits at once.
tsem-signal-n: TSem -> U64 -> STM Unit
tsem-signal-n (MkTSem t) k = tvar-modify t (\n -> saturating-add-u64 n k)

The permits available at the transaction's instant.
tsem-available: TSem -> STM U64
tsem-available (MkTSem t) = tvar-read t

</details>

<details class="doc-synopsis" open><summary>Synopsis (8 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-TSem">TSem</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">TSem</strong></code></li><li><a class="syn-name" href="#v-tsem-available">tsem-available</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">tsem-available</strong> :: (effect/stm/tsem.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tsem/#t-TSem" title="TSem">TSem</a> -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>))</code></li><li><a class="syn-name" href="#v-tsem-new">tsem-new</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">tsem-new</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> effect/stm/tsem.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tsem/#t-TSem" title="TSem">TSem</a>))</code></li><li><a class="syn-name" href="#v-tsem-new-io">tsem-new-io</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">tsem-new-io</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a>] effect/stm/tsem.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tsem/#t-TSem" title="TSem">TSem</a>)</code></li><li><a class="syn-name" href="#v-tsem-signal">tsem-signal</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">tsem-signal</strong> :: (effect/stm/tsem.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tsem/#t-TSem" title="TSem">TSem</a> -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code></li><li><a class="syn-name" href="#v-tsem-signal-n">tsem-signal-n</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">tsem-signal-n</strong> :: (effect/stm/tsem.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tsem/#t-TSem" title="TSem">TSem</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code></li><li><a class="syn-name" href="#v-tsem-try-wait">tsem-try-wait</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">tsem-try-wait</strong> :: (effect/stm/tsem.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tsem/#t-TSem" title="TSem">TSem</a> -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code></li><li><a class="syn-name" href="#v-tsem-wait">tsem-wait</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">tsem-wait</strong> :: (effect/stm/tsem.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tsem/#t-TSem" title="TSem">TSem</a> -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-TSem">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">TSem</strong></code><span class="doc-sig-links"><a href="#t-TSem" title="Permalink">#</a><a href="/packages/stdlib/effect/stm/tsem/source/#L19" title="View source at line 19">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Constructors</h4><ul><li id="k-MkTSem"><code><strong class="tok-constructor">MkTSem</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="TVar">TVar</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; effect/stm/tsem.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tsem/#t-TSem" title="TSem">TSem</a>)</code></li></ul></div>
</div>
</article>

# Values

<article class="doc-entry" id="v-tsem-available">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">tsem-available</strong> :: (effect/stm/tsem.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tsem/#t-TSem" title="TSem">TSem</a> -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>))</code><span class="doc-sig-links"><a href="#v-tsem-available" title="Permalink">#</a><a href="/packages/stdlib/effect/stm/tsem/source/#L47" title="View source at line 47">Source</a></span></div>
<div class="doc-body">

The permits available at the transaction's instant.

</div>
</article>

<article class="doc-entry" id="v-tsem-new">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">tsem-new</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> effect/stm/tsem.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tsem/#t-TSem" title="TSem">TSem</a>))</code><span class="doc-sig-links"><a href="#v-tsem-new" title="Permalink">#</a><a href="/packages/stdlib/effect/stm/tsem/source/#L23" title="View source at line 23">Source</a></span></div>
<div class="doc-body">

A semaphore with `permits` permits.

</div>
</article>

<article class="doc-entry" id="v-tsem-new-io">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">tsem-new-io</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a>] effect/stm/tsem.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tsem/#t-TSem" title="TSem">TSem</a>)</code><span class="doc-sig-links"><a href="#v-tsem-new-io" title="Permalink">#</a><a href="/packages/stdlib/effect/stm/tsem/source/#L26" title="View source at line 26">Source</a></span></div>
</article>

<article class="doc-entry" id="v-tsem-signal">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">tsem-signal</strong> :: (effect/stm/tsem.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tsem/#t-TSem" title="TSem">TSem</a> -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code><span class="doc-sig-links"><a href="#v-tsem-signal" title="Permalink">#</a><a href="/packages/stdlib/effect/stm/tsem/source/#L39" title="View source at line 39">Source</a></span></div>
<div class="doc-body">

Return a permit.

</div>
</article>

<article class="doc-entry" id="v-tsem-signal-n">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">tsem-signal-n</strong> :: (effect/stm/tsem.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tsem/#t-TSem" title="TSem">TSem</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code><span class="doc-sig-links"><a href="#v-tsem-signal-n" title="Permalink">#</a><a href="/packages/stdlib/effect/stm/tsem/source/#L43" title="View source at line 43">Source</a></span></div>
<div class="doc-body">

Return `k` permits at once.

</div>
</article>

<article class="doc-entry" id="v-tsem-try-wait">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">tsem-try-wait</strong> :: (effect/stm/tsem.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tsem/#t-TSem" title="TSem">TSem</a> -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code><span class="doc-sig-links"><a href="#v-tsem-try-wait" title="Permalink">#</a><a href="/packages/stdlib/effect/stm/tsem/source/#L30" title="View source at line 30">Source</a></span></div>
<div class="doc-body">

Take a permit, or answer False when there is none.

</div>
</article>

<article class="doc-entry" id="v-tsem-wait">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">tsem-wait</strong> :: (effect/stm/tsem.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tsem/#t-TSem" title="TSem">TSem</a> -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code><span class="doc-sig-links"><a href="#v-tsem-wait" title="Permalink">#</a><a href="/packages/stdlib/effect/stm/tsem/source/#L35" title="View source at line 35">Source</a></span></div>
<div class="doc-body">

Take a permit. Waits while there is none.

</div>
</article>
