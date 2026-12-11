# effect/stm/tbqueue

A bounded first-in first-out queue for transactions: a write waits while the queue is at capacity, a read waits while it is empty.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import effect/stm/tbqueue</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/effect/stm/tbqueue/source/">View source</a><a href="/packages/search/?q=%2Beffect/stm/tbqueue">Search module</a><a href="/reference-sources/effect/stm/tbqueue.cinch" download="effect/stm/tbqueue.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [data/list](data/list.md), [data/machine](data/machine.md), [effect/stm](effect/stm.md).

<details class="doc-notes"><summary>Module notes</summary>

Effect.Stm.TBQueue: a bounded first-in, first-out queue of
transactions.

The bounded channel of the concurrency specification's section 5,
built from transactions: the capacity is explicit, a writer waits
while the queue is full, and a reader waits while it is empty, so a
producer cannot outrun its consumer by more than the capacity.

Ownership of an element passes at a commit, and only there: a write
that has not committed has put nothing in the queue, and a read that
has not committed has taken nothing out. A task cancelled while it
waits (`atomically-or-cancel`) therefore neither loses an element nor
leaves half of one behind.

The representation is `Effect.Stm.TQueue`'s two lists plus a count.
The count is one more variable every write and every read both
change, so unlike the unbounded queue a writer and a reader do
conflict; that is the price of the bound.

Module scheme (design/base-library.md): a concrete type over
`Effect.Stm`, shipped beside it.

import data/list
import data/machine (wrapping-add-u64, wrapping-sub-u64)
import effect/stm

export TBQueue, tbqueue-new, tbqueue-new-io, tbqueue-capacity
export tbqueue-write, tbqueue-read, tbqueue-try-write, tbqueue-try-read
export tbqueue-length, tbqueue-is-empty, tbqueue-is-full

The capacity, the number of elements held, the front (next out
first) and the back (last in first).
data TBQueue a
  | MkTBQueue: U64 -> TVar U64 -> TVar (List a) -> TVar (List a) -> TBQueue a

A queue that holds at most `capacity` elements. A capacity of zero
makes a queue no write can ever enter.
tbqueue-new: forall a. U64 -> STM (TBQueue a)
tbqueue-new capacity =
  stm-bind (tvar-new 0) (\count ->
    stm-bind (tvar-new Nil) (\front ->
      stm-map (\back -> MkTBQueue capacity count front back) (tvar-new Nil)))

tbqueue-new-io: forall a. U64 -> [STM] TBQueue a
tbqueue-new-io capacity = MkTBQueue capacity (tvar-new-io 0) (tvar-new-io Nil) (tvar-new-io Nil)

tbqueue-capacity: forall a. TBQueue a -> U64
tbqueue-capacity (MkTBQueue capacity _ _ _) = capacity

Append `x`, or answer False when the queue is full.
tbqueue-try-write: forall a. TBQueue a -> a -> STM Bool
tbqueue-try-write (MkTBQueue capacity count _ back) x = stm-bind (tvar-read count) (\n ->
  if n < capacity then
    stm-then (tvar-write count (wrapping-add-u64 n 1)) (stm-map (\_ -> True) (tvar-modify back (\xs -> Cons x xs)))
  else stm-pure False)

Append `x`. Waits while the queue is full.
tbqueue-write: forall a. TBQueue a -> a -> STM Unit
tbqueue-write q x = stm-bind (tbqueue-try-write q x) (\ok -> check ok)

The oldest element, removed, or `None` when the queue is empty.
tbqueue-try-read: forall a. TBQueue a -> STM (Option a)
tbqueue-try-read (MkTBQueue _ count front back) = stm-bind (tvar-read count) (\n ->
  if 0 < n then
    stm-then (tvar-write count (wrapping-sub-u64 n 1)) (stm-bind (tvar-read front) (\xs -> case xs of
      Cons x rest -> stm-map (\_ -> Some x) (tvar-write front rest)
      Nil -> stm-bind (tvar-read back) (\ys -> case reverse ys of
        -- The count says an element exists, so one of the lists has it.
        Nil -> stm-pure None
        Cons y rest -> stm-then (tvar-write back Nil) (stm-map (\_ -> Some y) (tvar-write front rest)))))
  else stm-pure None)

The oldest element, removed. Waits while the queue is empty.
tbqueue-read: forall a. TBQueue a -> STM a
tbqueue-read q = stm-bind (tbqueue-try-read q) (\v -> case v of
  None -> retry
  Some x -> stm-pure x)

tbqueue-length: forall a. TBQueue a -> STM U64
tbqueue-length (MkTBQueue _ count _ _) = tvar-read count

tbqueue-is-empty: forall a. TBQueue a -> STM Bool
tbqueue-is-empty q = stm-map (\n -> n == 0) (tbqueue-length q)

tbqueue-is-full: forall a. TBQueue a -> STM Bool
tbqueue-is-full (MkTBQueue capacity count _ _) = stm-map (\n -> capacity <= n) (tvar-read count)

</details>

<details class="doc-synopsis" open><summary>Synopsis (11 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-TBQueue">TBQueue</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">TBQueue</strong> <span class="tok-variable">a</span></code></li><li><a class="syn-name" href="#v-tbqueue-capacity">tbqueue-capacity</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">tbqueue-capacity</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tbqueue.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tbqueue/#t-TBQueue" title="TBQueue">TBQueue</a> a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>)</code></li><li><a class="syn-name" href="#v-tbqueue-is-empty">tbqueue-is-empty</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">tbqueue-is-empty</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tbqueue.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tbqueue/#t-TBQueue" title="TBQueue">TBQueue</a> a) -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code></li><li><a class="syn-name" href="#v-tbqueue-is-full">tbqueue-is-full</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">tbqueue-is-full</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tbqueue.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tbqueue/#t-TBQueue" title="TBQueue">TBQueue</a> a) -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code></li><li><a class="syn-name" href="#v-tbqueue-length">tbqueue-length</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">tbqueue-length</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tbqueue.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tbqueue/#t-TBQueue" title="TBQueue">TBQueue</a> a) -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>))</code></li><li><a class="syn-name" href="#v-tbqueue-new">tbqueue-new</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">tbqueue-new</strong> :: forall (a: <span class="tok-constructor">Type</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> (effect/stm/tbqueue.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tbqueue/#t-TBQueue" title="TBQueue">TBQueue</a> a)))</code></li><li><a class="syn-name" href="#v-tbqueue-new-io">tbqueue-new-io</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">tbqueue-new-io</strong> :: forall (a: <span class="tok-constructor">Type</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a>] (effect/stm/tbqueue.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tbqueue/#t-TBQueue" title="TBQueue">TBQueue</a> a))</code></li><li><a class="syn-name" href="#v-tbqueue-read">tbqueue-read</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">tbqueue-read</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tbqueue.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tbqueue/#t-TBQueue" title="TBQueue">TBQueue</a> a) -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> a))</code></li><li><a class="syn-name" href="#v-tbqueue-try-read">tbqueue-try-read</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">tbqueue-try-read</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tbqueue.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tbqueue/#t-TBQueue" title="TBQueue">TBQueue</a> a) -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)))</code></li><li><a class="syn-name" href="#v-tbqueue-try-write">tbqueue-try-write</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">tbqueue-try-write</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tbqueue.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tbqueue/#t-TBQueue" title="TBQueue">TBQueue</a> a) -&gt; (a -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)))</code></li><li><a class="syn-name" href="#v-tbqueue-write">tbqueue-write</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">tbqueue-write</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tbqueue.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tbqueue/#t-TBQueue" title="TBQueue">TBQueue</a> a) -&gt; (a -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-TBQueue">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">TBQueue</strong> <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#t-TBQueue" title="Permalink">#</a><a href="/packages/stdlib/effect/stm/tbqueue/source/#L33" title="View source at line 33">Source</a></span></div>
<div class="doc-body">

The capacity, the number of elements held, the front (next out
first) and the back (last in first).

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-MkTBQueue"><code><strong class="tok-constructor">MkTBQueue</strong> :: forall a. (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="TVar">TVar</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="TVar">TVar</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="TVar">TVar</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; effect/stm/tbqueue.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tbqueue/#t-TBQueue" title="TBQueue">TBQueue</a> a))))</code></li></ul></div>
</div>
</article>

# Values

<article class="doc-entry" id="v-tbqueue-capacity">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">tbqueue-capacity</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tbqueue.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tbqueue/#t-TBQueue" title="TBQueue">TBQueue</a> a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>)</code><span class="doc-sig-links"><a href="#v-tbqueue-capacity" title="Permalink">#</a><a href="/packages/stdlib/effect/stm/tbqueue/source/#L47" title="View source at line 47">Source</a></span></div>
</article>

<article class="doc-entry" id="v-tbqueue-is-empty">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">tbqueue-is-empty</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tbqueue.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tbqueue/#t-TBQueue" title="TBQueue">TBQueue</a> a) -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code><span class="doc-sig-links"><a href="#v-tbqueue-is-empty" title="Permalink">#</a><a href="/packages/stdlib/effect/stm/tbqueue/source/#L82" title="View source at line 82">Source</a></span></div>
</article>

<article class="doc-entry" id="v-tbqueue-is-full">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">tbqueue-is-full</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tbqueue.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tbqueue/#t-TBQueue" title="TBQueue">TBQueue</a> a) -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code><span class="doc-sig-links"><a href="#v-tbqueue-is-full" title="Permalink">#</a><a href="/packages/stdlib/effect/stm/tbqueue/source/#L85" title="View source at line 85">Source</a></span></div>
</article>

<article class="doc-entry" id="v-tbqueue-length">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">tbqueue-length</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tbqueue.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tbqueue/#t-TBQueue" title="TBQueue">TBQueue</a> a) -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>))</code><span class="doc-sig-links"><a href="#v-tbqueue-length" title="Permalink">#</a><a href="/packages/stdlib/effect/stm/tbqueue/source/#L79" title="View source at line 79">Source</a></span></div>
</article>

<article class="doc-entry" id="v-tbqueue-new">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">tbqueue-new</strong> :: forall (a: <span class="tok-constructor">Type</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> (effect/stm/tbqueue.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tbqueue/#t-TBQueue" title="TBQueue">TBQueue</a> a)))</code><span class="doc-sig-links"><a href="#v-tbqueue-new" title="Permalink">#</a><a href="/packages/stdlib/effect/stm/tbqueue/source/#L38" title="View source at line 38">Source</a></span></div>
<div class="doc-body">

A queue that holds at most `capacity` elements. A capacity of zero
makes a queue no write can ever enter.

</div>
</article>

<article class="doc-entry" id="v-tbqueue-new-io">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">tbqueue-new-io</strong> :: forall (a: <span class="tok-constructor">Type</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a>] (effect/stm/tbqueue.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tbqueue/#t-TBQueue" title="TBQueue">TBQueue</a> a))</code><span class="doc-sig-links"><a href="#v-tbqueue-new-io" title="Permalink">#</a><a href="/packages/stdlib/effect/stm/tbqueue/source/#L44" title="View source at line 44">Source</a></span></div>
</article>

<article class="doc-entry" id="v-tbqueue-read">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">tbqueue-read</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tbqueue.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tbqueue/#t-TBQueue" title="TBQueue">TBQueue</a> a) -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> a))</code><span class="doc-sig-links"><a href="#v-tbqueue-read" title="Permalink">#</a><a href="/packages/stdlib/effect/stm/tbqueue/source/#L74" title="View source at line 74">Source</a></span></div>
<div class="doc-body">

The oldest element, removed. Waits while the queue is empty.

</div>
</article>

<article class="doc-entry" id="v-tbqueue-try-read">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">tbqueue-try-read</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tbqueue.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tbqueue/#t-TBQueue" title="TBQueue">TBQueue</a> a) -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)))</code><span class="doc-sig-links"><a href="#v-tbqueue-try-read" title="Permalink">#</a><a href="/packages/stdlib/effect/stm/tbqueue/source/#L62" title="View source at line 62">Source</a></span></div>
<div class="doc-body">

The oldest element, removed, or `None` when the queue is empty.

</div>
</article>

<article class="doc-entry" id="v-tbqueue-try-write">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">tbqueue-try-write</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tbqueue.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tbqueue/#t-TBQueue" title="TBQueue">TBQueue</a> a) -&gt; (a -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)))</code><span class="doc-sig-links"><a href="#v-tbqueue-try-write" title="Permalink">#</a><a href="/packages/stdlib/effect/stm/tbqueue/source/#L51" title="View source at line 51">Source</a></span></div>
<div class="doc-body">

Append `x`, or answer False when the queue is full.

</div>
</article>

<article class="doc-entry" id="v-tbqueue-write">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">tbqueue-write</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/stm/tbqueue.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/tbqueue/#t-TBQueue" title="TBQueue">TBQueue</a> a) -&gt; (a -&gt; (effect/stm.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/stm/" title="STM">STM</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code><span class="doc-sig-links"><a href="#v-tbqueue-write" title="Permalink">#</a><a href="/packages/stdlib/effect/stm/tbqueue/source/#L58" title="View source at line 58">Source</a></span></div>
<div class="doc-body">

Append `x`. Waits while the queue is full.

</div>
</article>
