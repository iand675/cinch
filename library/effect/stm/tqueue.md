# effect/stm/tqueue

An unbounded first-in first-out queue for transactions, as two lists so that writers and readers touch different variables.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import effect/stm/tqueue</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/effect/stm/tqueue/source/">View source</a><a href="/packages/search/?q=%2Beffect/stm/tqueue">Search module</a><a href="/reference-sources/effect/stm/tqueue.cinch" download="effect/stm/tqueue.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [data/list](data/list.md), [effect/stm](effect/stm.md).

<details class="doc-notes"><summary>Module notes</summary>

Effect.Stm.TQueue: an unbounded first-in, first-out queue of
transactions.

The queue is two lists in two variables: writers push onto the back
list, readers pop from the front list, and a reader that finds the
front empty takes the whole back list, reversed. Each element is
moved once, so a write and a read cost constant time amortized, and
writers and readers touch different variables: a write does not
conflict with a read unless the front has run dry.

`tqueue-read` waits while the queue is empty. Nothing bounds the
queue, so a writer never waits and a producer that outruns its
consumer grows the heap; `Effect.Stm.TBQueue` is the bounded form.

Module scheme (design/base-library.md): a concrete type over
`Effect.Stm`, shipped beside it.

import data/list
import effect/stm

export TQueue, tqueue-new, tqueue-new-io
export tqueue-write, tqueue-read, tqueue-try-read, tqueue-peek, tqueue-unget
export tqueue-flush, tqueue-is-empty

The front (next out first) and the back (last in first).
data TQueue a
  | MkTQueue: TVar (List a) -> TVar (List a) -> TQueue a

tqueue-new: forall a. STM (TQueue a)
tqueue-new = stm-bind (tvar-new Nil) (\front -> stm-map (\back -> MkTQueue front back) (tvar-new Nil))

tqueue-new-io: forall a. [STM] TQueue a
tqueue-new-io = MkTQueue (tvar-new-io Nil) (tvar-new-io Nil)

Append `x`. Never waits.
tqueue-write: forall a. TQueue a -> a -> STM Unit
tqueue-write (MkTQueue _ back) x = tvar-modify back (\xs -> Cons x xs)

The oldest element, removed, or `None` when the queue is empty.
tqueue-try-read: forall a. TQueue a -> STM (Option a)
tqueue-try-read (MkTQueue front back) = stm-bind (tvar-read front) (\xs -> case xs of
  Cons x rest -> stm-map (\_ -> Some x) (tvar-write front rest)
  Nil -> stm-bind (tvar-read back) (\ys -> case reverse ys of
    Nil -> stm-pure None
    Cons y rest -> stm-then (tvar-write back Nil) (stm-map (\_ -> Some y) (tvar-write front rest))))

The oldest element, removed. Waits while the queue is empty.
tqueue-read: forall a. TQueue a -> STM a
tqueue-read q = stm-bind (tqueue-try-read q) (\v -> case v of
  None -> retry
  Some x -> stm-pure x)

The oldest element, left in place. Waits while the queue is empty.
tqueue-peek: forall a. TQueue a -> STM a
tqueue-peek q = stm-bind (tqueue-read q) (\x -> stm-map (\_ -> x) (tqueue-unget q x))

Put `x` back at the front: the next read answers it.
tqueue-unget: forall a. TQueue a -> a -> STM Unit
tqueue-unget (MkTQueue front _) x = tvar-modify front (\xs -> Cons x xs)

Every element, oldest first, leaving the queue empty.
tqueue-flush: forall a. TQueue a -> STM (List a)
tqueue-flush (MkTQueue front back) =
  stm-bind (tvar-swap front Nil) (\xs ->
    stm-map (\ys -> list-append-reversed xs ys) (tvar-swap back Nil))

`xs` followed by the reverse of `ys`.
list-append-reversed: forall a. List a -> List a -> List a
list-append-reversed xs ys = case xs of
  Nil -> reverse ys
  Cons x rest -> Cons x (list-append-reversed rest ys)

tqueue-is-empty: forall a. TQueue a -> STM Bool
tqueue-is-empty (MkTQueue front back) = stm-bind (tvar-read front) (\xs -> case xs of
  Cons _ _ -> stm-pure False
  Nil -> stm-map (\ys -> case ys of
    Nil -> True
    Cons _ _ -> False) (tvar-read back))

</details>

<details class="doc-synopsis" open><summary>Synopsis (10 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-TQueue">TQueue</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">TQueue</strong> <span class="tok-variable">a</span></code></li><li><a class="syn-name" href="#v-tqueue-flush">tqueue-flush</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">tqueue-flush</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tqueue.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tqueue/#t-TQueue" title="TQueue">TQueue</a> a) -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)))</code></li><li><a class="syn-name" href="#v-tqueue-is-empty">tqueue-is-empty</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">tqueue-is-empty</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tqueue.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tqueue/#t-TQueue" title="TQueue">TQueue</a> a) -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code></li><li><a class="syn-name" href="#v-tqueue-new">tqueue-new</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">tqueue-new</strong> :: forall (a: <span class="tok-constructor">Type</span>). (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> (effect/stm/tqueue.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tqueue/#t-TQueue" title="TQueue">TQueue</a> a))</code></li><li><a class="syn-name" href="#v-tqueue-new-io">tqueue-new-io</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">tqueue-new-io</strong> :: forall (a: <span class="tok-constructor">Type</span>). ([<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a>] (effect/stm/tqueue.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tqueue/#t-TQueue" title="TQueue">TQueue</a> a))</code></li><li><a class="syn-name" href="#v-tqueue-peek">tqueue-peek</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">tqueue-peek</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tqueue.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tqueue/#t-TQueue" title="TQueue">TQueue</a> a) -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> a))</code></li><li><a class="syn-name" href="#v-tqueue-read">tqueue-read</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">tqueue-read</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tqueue.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tqueue/#t-TQueue" title="TQueue">TQueue</a> a) -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> a))</code></li><li><a class="syn-name" href="#v-tqueue-try-read">tqueue-try-read</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">tqueue-try-read</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tqueue.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tqueue/#t-TQueue" title="TQueue">TQueue</a> a) -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)))</code></li><li><a class="syn-name" href="#v-tqueue-unget">tqueue-unget</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">tqueue-unget</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tqueue.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tqueue/#t-TQueue" title="TQueue">TQueue</a> a) -&gt; (a -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code></li><li><a class="syn-name" href="#v-tqueue-write">tqueue-write</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">tqueue-write</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tqueue.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tqueue/#t-TQueue" title="TQueue">TQueue</a> a) -&gt; (a -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-TQueue">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">TQueue</strong> <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#t-TQueue" title="Permalink">#</a><a href="/packages/stdlib/effect/stm/tqueue/source/#L26" title="View source at line 26">Source</a></span></div>
<div class="doc-body">

The front (next out first) and the back (last in first).

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-MkTQueue"><code><strong class="tok-constructor">MkTQueue</strong> :: forall a. (<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="TVar">TVar</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="TVar">TVar</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; effect/stm/tqueue.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tqueue/#t-TQueue" title="TQueue">TQueue</a> a))</code></li></ul></div>
</div>
</article>

# Values

<article class="doc-entry" id="v-tqueue-flush">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">tqueue-flush</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tqueue.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tqueue/#t-TQueue" title="TQueue">TQueue</a> a) -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)))</code><span class="doc-sig-links"><a href="#v-tqueue-flush" title="Permalink">#</a><a href="/packages/stdlib/effect/stm/tqueue/source/#L62" title="View source at line 62">Source</a></span></div>
<div class="doc-body">

Every element, oldest first, leaving the queue empty.

</div>
</article>

<article class="doc-entry" id="v-tqueue-is-empty">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">tqueue-is-empty</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tqueue.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tqueue/#t-TQueue" title="TQueue">TQueue</a> a) -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code><span class="doc-sig-links"><a href="#v-tqueue-is-empty" title="Permalink">#</a><a href="/packages/stdlib/effect/stm/tqueue/source/#L73" title="View source at line 73">Source</a></span></div>
</article>

<article class="doc-entry" id="v-tqueue-new">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">tqueue-new</strong> :: forall (a: <span class="tok-constructor">Type</span>). (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> (effect/stm/tqueue.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tqueue/#t-TQueue" title="TQueue">TQueue</a> a))</code><span class="doc-sig-links"><a href="#v-tqueue-new" title="Permalink">#</a><a href="/packages/stdlib/effect/stm/tqueue/source/#L29" title="View source at line 29">Source</a></span></div>
</article>

<article class="doc-entry" id="v-tqueue-new-io">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">tqueue-new-io</strong> :: forall (a: <span class="tok-constructor">Type</span>). ([<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a>] (effect/stm/tqueue.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tqueue/#t-TQueue" title="TQueue">TQueue</a> a))</code><span class="doc-sig-links"><a href="#v-tqueue-new-io" title="Permalink">#</a><a href="/packages/stdlib/effect/stm/tqueue/source/#L32" title="View source at line 32">Source</a></span></div>
</article>

<article class="doc-entry" id="v-tqueue-peek">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">tqueue-peek</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tqueue.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tqueue/#t-TQueue" title="TQueue">TQueue</a> a) -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> a))</code><span class="doc-sig-links"><a href="#v-tqueue-peek" title="Permalink">#</a><a href="/packages/stdlib/effect/stm/tqueue/source/#L54" title="View source at line 54">Source</a></span></div>
<div class="doc-body">

The oldest element, left in place. Waits while the queue is empty.

</div>
</article>

<article class="doc-entry" id="v-tqueue-read">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">tqueue-read</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tqueue.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tqueue/#t-TQueue" title="TQueue">TQueue</a> a) -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> a))</code><span class="doc-sig-links"><a href="#v-tqueue-read" title="Permalink">#</a><a href="/packages/stdlib/effect/stm/tqueue/source/#L48" title="View source at line 48">Source</a></span></div>
<div class="doc-body">

The oldest element, removed. Waits while the queue is empty.

</div>
</article>

<article class="doc-entry" id="v-tqueue-try-read">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">tqueue-try-read</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tqueue.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tqueue/#t-TQueue" title="TQueue">TQueue</a> a) -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)))</code><span class="doc-sig-links"><a href="#v-tqueue-try-read" title="Permalink">#</a><a href="/packages/stdlib/effect/stm/tqueue/source/#L40" title="View source at line 40">Source</a></span></div>
<div class="doc-body">

The oldest element, removed, or `None` when the queue is empty.

</div>
</article>

<article class="doc-entry" id="v-tqueue-unget">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">tqueue-unget</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tqueue.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tqueue/#t-TQueue" title="TQueue">TQueue</a> a) -&gt; (a -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code><span class="doc-sig-links"><a href="#v-tqueue-unget" title="Permalink">#</a><a href="/packages/stdlib/effect/stm/tqueue/source/#L58" title="View source at line 58">Source</a></span></div>
<div class="doc-body">

Put `x` back at the front: the next read answers it.

</div>
</article>

<article class="doc-entry" id="v-tqueue-write">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">tqueue-write</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tqueue.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tqueue/#t-TQueue" title="TQueue">TQueue</a> a) -&gt; (a -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code><span class="doc-sig-links"><a href="#v-tqueue-write" title="Permalink">#</a><a href="/packages/stdlib/effect/stm/tqueue/source/#L36" title="View source at line 36">Source</a></span></div>
<div class="doc-body">

Append `x`. Never waits.

</div>
</article>
