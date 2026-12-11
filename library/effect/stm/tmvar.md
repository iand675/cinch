# effect/stm/tmvar

A transactional variable that is either empty or full: take waits while empty, put waits while full. The building block for handoff and mutual exclusion inside transactions.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import effect/stm/tmvar</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/effect/stm/tmvar/source/">View source</a><a href="/packages/search/?q=%2Beffect/stm/tmvar">Search module</a><a href="/reference-sources/effect/stm/tmvar.cinch" download="effect/stm/tmvar.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [effect/stm](effect/stm.md).

<details class="doc-notes"><summary>Module notes</summary>

Effect.Stm.TMVar: a transactional variable that is either full or empty.

`tmvar-take` waits for a value and leaves the variable empty;
`tmvar-put` waits for room and leaves it full. Both wait by `retry`,
so they compose: a transaction that takes from two of them takes
both or neither, and `or-else` chooses between them.

Used as a lock, an empty variable is "held": take to acquire, put to
release. Used as a one-place channel, a put is a send and a take is
a receive, and the value changes hands at the taker's commit.

There is no fairness: when several tasks wait on one variable, the
next value goes to whichever of them commits first.

Module scheme (design/base-library.md): a concrete type over
`Effect.Stm`, shipped beside it.

import effect/stm

export TMVar, tmvar-new, tmvar-new-empty, tmvar-new-io, tmvar-new-empty-io
export tmvar-take, tmvar-put, tmvar-read, tmvar-swap
export tmvar-try-take, tmvar-try-put, tmvar-try-read, tmvar-is-empty

data TMVar a
  | MkTMVar: TVar (Option a) -> TMVar a

slot: forall a. TMVar a -> TVar (Option a)
slot (MkTMVar t) = t

A full variable holding `x`.
tmvar-new: forall a. a -> STM (TMVar a)
tmvar-new x = stm-map (\t -> MkTMVar t) (tvar-new (Some x))

tmvar-new-empty: forall a. STM (TMVar a)
tmvar-new-empty = stm-map (\t -> MkTMVar t) (tvar-new None)

tmvar-new-io: forall a. a -> [STM] TMVar a
tmvar-new-io x = MkTMVar (tvar-new-io (Some x))

tmvar-new-empty-io: forall a. [STM] TMVar a
tmvar-new-empty-io = MkTMVar (tvar-new-io None)

The value, leaving the variable empty. Waits while it is empty.
tmvar-take: forall a. TMVar a -> STM a
tmvar-take m = stm-bind (tvar-read (slot m)) (\v -> case v of
  None -> retry
  Some x -> stm-map (\_ -> x) (tvar-write (slot m) None))

Fill the variable. Waits while it is full.
tmvar-put: forall a. TMVar a -> a -> STM Unit
tmvar-put m x = stm-bind (tvar-read (slot m)) (\v -> case v of
  None -> tvar-write (slot m) (Some x)
  Some _ -> retry)

The value, leaving it in place. Waits while the variable is empty.
tmvar-read: forall a. TMVar a -> STM a
tmvar-read m = stm-bind (tvar-read (slot m)) (\v -> case v of
  None -> retry
  Some x -> stm-pure x)

Replace the value and answer the old one. Waits while empty.
tmvar-swap: forall a. TMVar a -> a -> STM a
tmvar-swap m x = stm-bind (tvar-read (slot m)) (\v -> case v of
  None -> retry
  Some old -> stm-map (\_ -> old) (tvar-write (slot m) (Some x)))

`tmvar-take` that answers `None` instead of waiting.
tmvar-try-take: forall a. TMVar a -> STM (Option a)
tmvar-try-take m = stm-bind (tvar-read (slot m)) (\v -> case v of
  None -> stm-pure None
  Some x -> stm-map (\_ -> Some x) (tvar-write (slot m) None))

`tmvar-put` that answers whether it filled the variable instead of
waiting.
tmvar-try-put: forall a. TMVar a -> a -> STM Bool
tmvar-try-put m x = stm-bind (tvar-read (slot m)) (\v -> case v of
  None -> stm-map (\_ -> True) (tvar-write (slot m) (Some x))
  Some _ -> stm-pure False)

tmvar-try-read: forall a. TMVar a -> STM (Option a)
tmvar-try-read m = tvar-read (slot m)

tmvar-is-empty: forall a. TMVar a -> STM Bool
tmvar-is-empty m = stm-map (\v -> case v of
  None -> True
  Some _ -> False) (tvar-read (slot m))

</details>

<details class="doc-synopsis" open><summary>Synopsis (13 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-TMVar">TMVar</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">TMVar</strong> <span class="tok-variable">a</span></code></li><li><a class="syn-name" href="#v-tmvar-is-empty">tmvar-is-empty</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">tmvar-is-empty</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tmvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tmvar/#t-TMVar" title="TMVar">TMVar</a> a) -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code></li><li><a class="syn-name" href="#v-tmvar-new">tmvar-new</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">tmvar-new</strong> :: forall (a: <span class="tok-constructor">Type</span>). (a -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> (effect/stm/tmvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tmvar/#t-TMVar" title="TMVar">TMVar</a> a)))</code></li><li><a class="syn-name" href="#v-tmvar-new-empty">tmvar-new-empty</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">tmvar-new-empty</strong> :: forall (a: <span class="tok-constructor">Type</span>). (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> (effect/stm/tmvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tmvar/#t-TMVar" title="TMVar">TMVar</a> a))</code></li><li><a class="syn-name" href="#v-tmvar-new-empty-io">tmvar-new-empty-io</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">tmvar-new-empty-io</strong> :: forall (a: <span class="tok-constructor">Type</span>). ([<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a>] (effect/stm/tmvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tmvar/#t-TMVar" title="TMVar">TMVar</a> a))</code></li><li><a class="syn-name" href="#v-tmvar-new-io">tmvar-new-io</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">tmvar-new-io</strong> :: forall (a: <span class="tok-constructor">Type</span>). (a -&gt; [<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a>] (effect/stm/tmvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tmvar/#t-TMVar" title="TMVar">TMVar</a> a))</code></li><li><a class="syn-name" href="#v-tmvar-put">tmvar-put</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">tmvar-put</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tmvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tmvar/#t-TMVar" title="TMVar">TMVar</a> a) -&gt; (a -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code></li><li><a class="syn-name" href="#v-tmvar-read">tmvar-read</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">tmvar-read</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tmvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tmvar/#t-TMVar" title="TMVar">TMVar</a> a) -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> a))</code></li><li><a class="syn-name" href="#v-tmvar-swap">tmvar-swap</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">tmvar-swap</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tmvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tmvar/#t-TMVar" title="TMVar">TMVar</a> a) -&gt; (a -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> a)))</code></li><li><a class="syn-name" href="#v-tmvar-take">tmvar-take</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">tmvar-take</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tmvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tmvar/#t-TMVar" title="TMVar">TMVar</a> a) -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> a))</code></li><li><a class="syn-name" href="#v-tmvar-try-put">tmvar-try-put</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">tmvar-try-put</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tmvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tmvar/#t-TMVar" title="TMVar">TMVar</a> a) -&gt; (a -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)))</code></li><li><a class="syn-name" href="#v-tmvar-try-read">tmvar-try-read</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">tmvar-try-read</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tmvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tmvar/#t-TMVar" title="TMVar">TMVar</a> a) -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)))</code></li><li><a class="syn-name" href="#v-tmvar-try-take">tmvar-try-take</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">tmvar-try-take</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tmvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tmvar/#t-TMVar" title="TMVar">TMVar</a> a) -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)))</code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-TMVar">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">TMVar</strong> <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#t-TMVar" title="Permalink">#</a><a href="/packages/stdlib/effect/stm/tmvar/source/#L24" title="View source at line 24">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Constructors</h4><ul><li id="k-MkTMVar"><code><strong class="tok-constructor">MkTMVar</strong> :: forall a. (<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="TVar">TVar</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a) -&gt; effect/stm/tmvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tmvar/#t-TMVar" title="TMVar">TMVar</a> a)</code></li></ul></div>
</div>
</article>

# Values

<article class="doc-entry" id="v-tmvar-is-empty">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">tmvar-is-empty</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tmvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tmvar/#t-TMVar" title="TMVar">TMVar</a> a) -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code><span class="doc-sig-links"><a href="#v-tmvar-is-empty" title="Permalink">#</a><a href="/packages/stdlib/effect/stm/tmvar/source/#L83" title="View source at line 83">Source</a></span></div>
</article>

<article class="doc-entry" id="v-tmvar-new">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">tmvar-new</strong> :: forall (a: <span class="tok-constructor">Type</span>). (a -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> (effect/stm/tmvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tmvar/#t-TMVar" title="TMVar">TMVar</a> a)))</code><span class="doc-sig-links"><a href="#v-tmvar-new" title="Permalink">#</a><a href="/packages/stdlib/effect/stm/tmvar/source/#L31" title="View source at line 31">Source</a></span></div>
<div class="doc-body">

A full variable holding `x`.

</div>
</article>

<article class="doc-entry" id="v-tmvar-new-empty">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">tmvar-new-empty</strong> :: forall (a: <span class="tok-constructor">Type</span>). (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> (effect/stm/tmvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tmvar/#t-TMVar" title="TMVar">TMVar</a> a))</code><span class="doc-sig-links"><a href="#v-tmvar-new-empty" title="Permalink">#</a><a href="/packages/stdlib/effect/stm/tmvar/source/#L34" title="View source at line 34">Source</a></span></div>
</article>

<article class="doc-entry" id="v-tmvar-new-empty-io">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">tmvar-new-empty-io</strong> :: forall (a: <span class="tok-constructor">Type</span>). ([<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a>] (effect/stm/tmvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tmvar/#t-TMVar" title="TMVar">TMVar</a> a))</code><span class="doc-sig-links"><a href="#v-tmvar-new-empty-io" title="Permalink">#</a><a href="/packages/stdlib/effect/stm/tmvar/source/#L40" title="View source at line 40">Source</a></span></div>
</article>

<article class="doc-entry" id="v-tmvar-new-io">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">tmvar-new-io</strong> :: forall (a: <span class="tok-constructor">Type</span>). (a -&gt; [<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a>] (effect/stm/tmvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tmvar/#t-TMVar" title="TMVar">TMVar</a> a))</code><span class="doc-sig-links"><a href="#v-tmvar-new-io" title="Permalink">#</a><a href="/packages/stdlib/effect/stm/tmvar/source/#L37" title="View source at line 37">Source</a></span></div>
</article>

<article class="doc-entry" id="v-tmvar-put">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">tmvar-put</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tmvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tmvar/#t-TMVar" title="TMVar">TMVar</a> a) -&gt; (a -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code><span class="doc-sig-links"><a href="#v-tmvar-put" title="Permalink">#</a><a href="/packages/stdlib/effect/stm/tmvar/source/#L50" title="View source at line 50">Source</a></span></div>
<div class="doc-body">

Fill the variable. Waits while it is full.

</div>
</article>

<article class="doc-entry" id="v-tmvar-read">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">tmvar-read</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tmvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tmvar/#t-TMVar" title="TMVar">TMVar</a> a) -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> a))</code><span class="doc-sig-links"><a href="#v-tmvar-read" title="Permalink">#</a><a href="/packages/stdlib/effect/stm/tmvar/source/#L56" title="View source at line 56">Source</a></span></div>
<div class="doc-body">

The value, leaving it in place. Waits while the variable is empty.

</div>
</article>

<article class="doc-entry" id="v-tmvar-swap">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">tmvar-swap</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tmvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tmvar/#t-TMVar" title="TMVar">TMVar</a> a) -&gt; (a -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> a)))</code><span class="doc-sig-links"><a href="#v-tmvar-swap" title="Permalink">#</a><a href="/packages/stdlib/effect/stm/tmvar/source/#L62" title="View source at line 62">Source</a></span></div>
<div class="doc-body">

Replace the value and answer the old one. Waits while empty.

</div>
</article>

<article class="doc-entry" id="v-tmvar-take">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">tmvar-take</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tmvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tmvar/#t-TMVar" title="TMVar">TMVar</a> a) -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> a))</code><span class="doc-sig-links"><a href="#v-tmvar-take" title="Permalink">#</a><a href="/packages/stdlib/effect/stm/tmvar/source/#L44" title="View source at line 44">Source</a></span></div>
<div class="doc-body">

The value, leaving the variable empty. Waits while it is empty.

</div>
</article>

<article class="doc-entry" id="v-tmvar-try-put">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">tmvar-try-put</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tmvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tmvar/#t-TMVar" title="TMVar">TMVar</a> a) -&gt; (a -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)))</code><span class="doc-sig-links"><a href="#v-tmvar-try-put" title="Permalink">#</a><a href="/packages/stdlib/effect/stm/tmvar/source/#L75" title="View source at line 75">Source</a></span></div>
<div class="doc-body">

`tmvar-put` that answers whether it filled the variable instead of
waiting.

</div>
</article>

<article class="doc-entry" id="v-tmvar-try-read">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">tmvar-try-read</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tmvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tmvar/#t-TMVar" title="TMVar">TMVar</a> a) -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)))</code><span class="doc-sig-links"><a href="#v-tmvar-try-read" title="Permalink">#</a><a href="/packages/stdlib/effect/stm/tmvar/source/#L80" title="View source at line 80">Source</a></span></div>
</article>

<article class="doc-entry" id="v-tmvar-try-take">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">tmvar-try-take</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tmvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tmvar/#t-TMVar" title="TMVar">TMVar</a> a) -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)))</code><span class="doc-sig-links"><a href="#v-tmvar-try-take" title="Permalink">#</a><a href="/packages/stdlib/effect/stm/tmvar/source/#L68" title="View source at line 68">Source</a></span></div>
<div class="doc-body">

`tmvar-take` that answers `None` instead of waiting.

</div>
</article>
