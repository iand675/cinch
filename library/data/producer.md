# data/producer

Partial producer vocabulary, distinct from codata whose next observation is guaranteed productive.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import data/producer</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/data/producer/source/">View source</a><a href="/packages/search/?q=%2Bdata/producer">Search module</a><a href="/reference-sources/data/producer.cinch" download="data/producer.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

<details class="doc-notes"><summary>Module notes</summary>

Data.Producer: the vector step form and the producer library.

The step form (modules and compilation specification section 6):
`Done`, `Skip(state)` and `Yield(value, state)`. Producer pipelines
lower to state machines; the fusion rules compose them. `vec-stream`
is a producer over a borrowed vector: the block walk of the step
form is the `vecStreamStep` intrinsic. `scalar-sum-wrap32` is the
scalar model (platform proofs and SIMD specification section 5):
the sum modulo 2^32 over the borrowed vector.

export Step, Done, Skip, Yield, Producer, TakeSt, prod-map, prod-take-step, prod-take, prod-fold-go, prod-fold, vec-stream, scalar-sum-wrap32


The vector step form (modules section 6): `Done`, `Skip(state)` and
`Yield(value, state)`. Producer pipelines lower to state machines.
data Step s a
  | Done: Step s a
  | Skip: s -> Step s a
  | Yield: a -> s -> Step s a

A producer: a state with its step function.
data Producer s a
  | Producer: (s -> Step s a) -> s -> Producer s a

prod-map: forall s a b. (a -> b) -> Producer s a -> Producer s b
prod-map f p = case p of
  Producer step s0 ->
    Producer (\s -> case step s of
      Done -> Done
      Skip s1 -> Skip s1
      Yield x s1 -> Yield (f x) s1) s0

data TakeSt s
  | TakeSt: Nat -> s -> TakeSt s

prod-take-step: forall s a. (s -> Step s a) -> TakeSt s -> Step (TakeSt s) a
prod-take-step step st = case st of
  TakeSt k s0 ->
    if k == 0 then Done
    else case step s0 of
      Done -> Done
      Skip s1 -> Skip (TakeSt k s1)
      Yield x s1 -> Yield x (TakeSt (k - 1) s1)

prod-take: forall s a. Nat -> Producer s a -> Producer (TakeSt s) a
prod-take n p = case p of
  Producer step s0 -> Producer (prod-take-step step) (TakeSt n s0)

The step function chooses the next state, so no measure over `s`
exists: the walk is admitted only with `#[diverges]` (surface syntax v2
section 7.7), and its return type's inhabitance is the caller's
`Nonempty b` obligation.
#[diverges]
prod-fold-go: forall s a b. (ne: Nonempty b) => (s -> Step s a) -> (b -> a -> b) -> b -> s -> b
prod-fold-go step k acc s = case step s of
  Done -> acc
  Skip s1 -> prod-fold-go step k acc s1
  Yield x s1 -> prod-fold-go step k (k acc x) s1

prod-fold: forall s a b. (ne: Nonempty b) => b -> (b -> a -> b) -> Producer s a -> b
prod-fold z k p = case p of
  Producer step s0 -> prod-fold-go step k z s0

A producer over a borrowed vector: the block walk of the step form
is the `vecStreamStep` intrinsic.
vec-stream: forall n a region. Ref region (Vec n a) -> Producer (Ref region (Vec n a)) a
vec-stream xs = Producer vecStreamStep xs

scalar-sum-wrap32: forall n region. Ref region (Vec n U32) -> U32
scalar-sum-wrap32 xs = prod-fold zero-u32 wrapping-add-u32 (vec-stream xs)

</details>

<details class="doc-synopsis" open><summary>Synopsis (10 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-Producer">Producer</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Producer</strong> <span class="tok-variable">s</span> <span class="tok-variable">a</span></code></li><li><a class="syn-name" href="#t-Step">Step</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Step</strong> <span class="tok-variable">s</span> <span class="tok-variable">a</span></code></li><li><a class="syn-name" href="#t-TakeSt">TakeSt</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">TakeSt</strong> <span class="tok-variable">s</span></code></li><li><a class="syn-name" href="#v-prod-fold">prod-fold</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">prod-fold</strong> :: forall s a b. (ne: <span class="tok-constructor">Nonempty</span> b) =&gt; (b -&gt; ((b -&gt; (a -&gt; b)) -&gt; (data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-Producer" title="Producer">Producer</a> s a -&gt; b)))</code></li><li><a class="syn-name" href="#v-prod-fold-go">prod-fold-go</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">prod-fold-go</strong> :: forall s a b. (ne: <span class="tok-constructor">Nonempty</span> b) =&gt; ((s -&gt; data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-Step" title="Step">Step</a> s a) -&gt; ((b -&gt; (a -&gt; b)) -&gt; (b -&gt; (s -&gt; b))))</code></li><li><a class="syn-name" href="#v-prod-map">prod-map</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">prod-map</strong> :: forall (s: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((a -&gt; b) -&gt; ((data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-Producer" title="Producer">Producer</a> s a) -&gt; (data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-Producer" title="Producer">Producer</a> s b)))</code></li><li><a class="syn-name" href="#v-prod-take">prod-take</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">prod-take</strong> :: forall (s: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; ((data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-Producer" title="Producer">Producer</a> s a) -&gt; (data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-Producer" title="Producer">Producer</a> (data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-TakeSt" title="TakeSt">TakeSt</a> s) a)))</code></li><li><a class="syn-name" href="#v-prod-take-step">prod-take-step</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">prod-take-step</strong> :: forall (s: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). ((s -&gt; (data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-Step" title="Step">Step</a> s a)) -&gt; ((data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-TakeSt" title="TakeSt">TakeSt</a> s) -&gt; (data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-Step" title="Step">Step</a> (data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-TakeSt" title="TakeSt">TakeSt</a> s) a)))</code></li><li><a class="syn-name" href="#v-scalar-sum-wrap32">scalar-sum-wrap32</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">scalar-sum-wrap32</strong> :: forall (n: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) region. (<a class="doc-type-link tok-constructor" href="/reference/10-ownership-and-memory/" title="Ref">Ref</a> region <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/mutable/internal/vec/#t-Vec" title="Vec">Vec</a> n <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a>)</code></li><li><a class="syn-name" href="#v-vec-stream">vec-stream</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">vec-stream</strong> :: forall (n: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) a region. (<a class="doc-type-link tok-constructor" href="/reference/10-ownership-and-memory/" title="Ref">Ref</a> region <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/mutable/internal/vec/#t-Vec" title="Vec">Vec</a> n a -&gt; data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-Producer" title="Producer">Producer</a> (<a class="doc-type-link tok-constructor" href="/reference/10-ownership-and-memory/" title="Ref">Ref</a> region <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/mutable/internal/vec/#t-Vec" title="Vec">Vec</a> n a) a)</code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-Producer">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Producer</strong> <span class="tok-variable">s</span> <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#t-Producer" title="Permalink">#</a><a href="/packages/stdlib/data/producer/source/#L22" title="View source at line 22">Source</a></span></div>
<div class="doc-body">

A producer: a state with its step function.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Producer"><code><strong class="tok-constructor">Producer</strong> :: forall s a. ((s -&gt; data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-Step" title="Step">Step</a> s a) -&gt; (s -&gt; data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-Producer" title="Producer">Producer</a> s a))</code></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-Step">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Step</strong> <span class="tok-variable">s</span> <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#t-Step" title="Permalink">#</a><a href="/packages/stdlib/data/producer/source/#L16" title="View source at line 16">Source</a></span></div>
<div class="doc-body">

The vector step form (modules section 6): `Done`, `Skip(state)` and
`Yield(value, state)`. Producer pipelines lower to state machines.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Done"><code><strong class="tok-constructor">Done</strong> :: forall s a. data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-Step" title="Step">Step</a> s a</code></li><li id="k-Skip"><code><strong class="tok-constructor">Skip</strong> :: forall s a. (s -&gt; data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-Step" title="Step">Step</a> s a)</code></li><li id="k-Yield"><code><strong class="tok-constructor">Yield</strong> :: forall s a. (a -&gt; (s -&gt; data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-Step" title="Step">Step</a> s a))</code></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-TakeSt">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">TakeSt</strong> <span class="tok-variable">s</span></code><span class="doc-sig-links"><a href="#t-TakeSt" title="Permalink">#</a><a href="/packages/stdlib/data/producer/source/#L34" title="View source at line 34">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Constructors</h4><ul><li id="k-TakeSt"><code><strong class="tok-constructor">TakeSt</strong> :: forall s. (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (s -&gt; data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-TakeSt" title="TakeSt">TakeSt</a> s))</code></li></ul></div>
</div>
</article>

# Values

<article class="doc-entry" id="v-prod-fold">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">prod-fold</strong> :: forall s a b. (ne: <span class="tok-constructor">Nonempty</span> b) =&gt; (b -&gt; ((b -&gt; (a -&gt; b)) -&gt; (data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-Producer" title="Producer">Producer</a> s a -&gt; b)))</code><span class="doc-sig-links"><a href="#v-prod-fold" title="Permalink">#</a><a href="/packages/stdlib/data/producer/source/#L60" title="View source at line 60">Source</a></span></div>
</article>

<article class="doc-entry" id="v-prod-fold-go">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">prod-fold-go</strong> :: forall s a b. (ne: <span class="tok-constructor">Nonempty</span> b) =&gt; ((s -&gt; data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-Step" title="Step">Step</a> s a) -&gt; ((b -&gt; (a -&gt; b)) -&gt; (b -&gt; (s -&gt; b))))</code><span class="doc-sig-links"><a href="#v-prod-fold-go" title="Permalink">#</a><a href="/packages/stdlib/data/producer/source/#L54" title="View source at line 54">Source</a></span></div>
<div class="doc-body">

The step function chooses the next state, so no measure over `s`
exists: the walk is admitted only with `#[diverges]` (surface syntax v2
section 7.7), and its return type's inhabitance is the caller's
`Nonempty b` obligation.

</div>
</article>

<article class="doc-entry" id="v-prod-map">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">prod-map</strong> :: forall (s: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((a -&gt; b) -&gt; ((data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-Producer" title="Producer">Producer</a> s a) -&gt; (data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-Producer" title="Producer">Producer</a> s b)))</code><span class="doc-sig-links"><a href="#v-prod-map" title="Permalink">#</a><a href="/packages/stdlib/data/producer/source/#L25" title="View source at line 25">Source</a></span></div>
</article>

<article class="doc-entry" id="v-prod-take">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">prod-take</strong> :: forall (s: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; ((data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-Producer" title="Producer">Producer</a> s a) -&gt; (data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-Producer" title="Producer">Producer</a> (data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-TakeSt" title="TakeSt">TakeSt</a> s) a)))</code><span class="doc-sig-links"><a href="#v-prod-take" title="Permalink">#</a><a href="/packages/stdlib/data/producer/source/#L45" title="View source at line 45">Source</a></span></div>
</article>

<article class="doc-entry" id="v-prod-take-step">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">prod-take-step</strong> :: forall (s: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). ((s -&gt; (data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-Step" title="Step">Step</a> s a)) -&gt; ((data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-TakeSt" title="TakeSt">TakeSt</a> s) -&gt; (data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-Step" title="Step">Step</a> (data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-TakeSt" title="TakeSt">TakeSt</a> s) a)))</code><span class="doc-sig-links"><a href="#v-prod-take-step" title="Permalink">#</a><a href="/packages/stdlib/data/producer/source/#L36" title="View source at line 36">Source</a></span></div>
</article>

<article class="doc-entry" id="v-scalar-sum-wrap32">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">scalar-sum-wrap32</strong> :: forall (n: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) region. (<a class="doc-type-link tok-constructor" href="/reference/10-ownership-and-memory/" title="Ref">Ref</a> region <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/mutable/internal/vec/#t-Vec" title="Vec">Vec</a> n <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a>)</code><span class="doc-sig-links"><a href="#v-scalar-sum-wrap32" title="Permalink">#</a><a href="/packages/stdlib/data/producer/source/#L69" title="View source at line 69">Source</a></span></div>
</article>

<article class="doc-entry" id="v-vec-stream">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">vec-stream</strong> :: forall (n: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) a region. (<a class="doc-type-link tok-constructor" href="/reference/10-ownership-and-memory/" title="Ref">Ref</a> region <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/mutable/internal/vec/#t-Vec" title="Vec">Vec</a> n a -&gt; data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-Producer" title="Producer">Producer</a> (<a class="doc-type-link tok-constructor" href="/reference/10-ownership-and-memory/" title="Ref">Ref</a> region <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/mutable/internal/vec/#t-Vec" title="Vec">Vec</a> n a) a)</code><span class="doc-sig-links"><a href="#v-vec-stream" title="Permalink">#</a><a href="/packages/stdlib/data/producer/source/#L66" title="View source at line 66">Source</a></span></div>
<div class="doc-body">

A producer over a borrowed vector: the block walk of the step form
is the `vecStreamStep` intrinsic.

</div>
</article>
