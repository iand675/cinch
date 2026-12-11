# data/mutable/var

A single mutable cell, written in place; not synchronized (TVar is the shared cell).

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import data/mutable/var</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/data/mutable/var/source/">View source</a><a href="/packages/search/?q=%2Bdata/mutable/var">Search module</a><a href="/reference-sources/data/mutable/var.cinch" download="data/mutable/var.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

<details class="doc-notes"><summary>Module notes</summary>

Data.Mutable.Var: the single mutable cell (Haskell's `IORef`/`STRef`,
OCaml's `ref`).

A `Var r a` always holds one value. `var-write` releases the value it
replaces; `var-modify` moves the value out and back, so a uniquely held
value is rewritten without a copy. It is not synchronized: the shared
cell between tasks is `Effect.Stm`'s `TVar`.

The trusted core is the private `cinch.runtime.slots*` imports (the
compiler's `slots.rs`); none of them leaves the module. The one slot is
written before the cell is returned.

export Var, var-new, var-read, var-write, var-modify, var-swap

foreign import ccall "cinch.runtime.slotsNew" slots-new: forall a. U64 -> Array a
foreign import ccall "cinch.runtime.slotsRead" slots-read: forall a. Array a -> U64 -> a
foreign import ccall "cinch.runtime.slotsWrite" slots-write: forall a. Array a -> U64 -> a -> Unit
foreign import ccall "cinch.runtime.slotsTake" slots-take: forall a. Array a -> U64 -> a

data Var r a
  | MkVar: Array a -> Var r a

cell: forall r a. Var r a -> Array a
cell v = case v of
  MkVar c -> c

var-new: forall r a. a -> [Mut r] Var r a
var-new x =
  let c = slots-new 1 in
  let written = slots-write c 0 x in
  MkVar c

var-read: forall r a. Var r a -> [Mut r] a
var-read v =
  let c = cell v in
  let x = slots-read c 0 in
  x

var-write: forall r a. Var r a -> a -> [Mut r] Unit
var-write v x =
  let c = cell v in
  let written = slots-write c 0 x in
  written

var-modify: forall r a. Var r a -> (a -> a) -> [Mut r] Unit
var-modify v f =
  let c = cell v in
  let x = slots-take c 0 in
  let written = slots-write c 0 (f x) in
  written

Store `x` and return the value it replaced.
var-swap: forall r a. Var r a -> a -> [Mut r] a
var-swap v x =
  let c = cell v in
  let old = slots-take c 0 in
  let written = slots-write c 0 x in
  old

</details>

<details class="doc-synopsis" open><summary>Synopsis (6 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-Var">Var</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Var</strong> <span class="tok-variable">r</span> <span class="tok-variable">a</span></code></li><li><a class="syn-name" href="#v-var-modify">var-modify</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">var-modify</strong> :: forall (r: <span class="tok-constructor">Region</span>) (a: <span class="tok-constructor">Type</span>). ((data/mutable/var.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/mutable/var/#t-Var" title="Var">Var</a> r a) -&gt; ((a -&gt; a) -&gt; [<a class="doc-type-link tok-constructor" href="/reference/10-ownership-and-memory/" title="Mut">Mut</a> r] <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code></li><li><a class="syn-name" href="#v-var-new">var-new</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">var-new</strong> :: forall (r: <span class="tok-constructor">Region</span>) (a: <span class="tok-constructor">Type</span>). (a -&gt; [<a class="doc-type-link tok-constructor" href="/reference/10-ownership-and-memory/" title="Mut">Mut</a> r] (data/mutable/var.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/mutable/var/#t-Var" title="Var">Var</a> r a))</code></li><li><a class="syn-name" href="#v-var-read">var-read</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">var-read</strong> :: forall (r: <span class="tok-constructor">Region</span>) (a: <span class="tok-constructor">Type</span>). ((data/mutable/var.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/mutable/var/#t-Var" title="Var">Var</a> r a) -&gt; [<a class="doc-type-link tok-constructor" href="/reference/10-ownership-and-memory/" title="Mut">Mut</a> r] a)</code></li><li><a class="syn-name" href="#v-var-swap">var-swap</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">var-swap</strong> :: forall (r: <span class="tok-constructor">Region</span>) (a: <span class="tok-constructor">Type</span>). ((data/mutable/var.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/mutable/var/#t-Var" title="Var">Var</a> r a) -&gt; (a -&gt; [<a class="doc-type-link tok-constructor" href="/reference/10-ownership-and-memory/" title="Mut">Mut</a> r] a))</code></li><li><a class="syn-name" href="#v-var-write">var-write</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">var-write</strong> :: forall (r: <span class="tok-constructor">Region</span>) (a: <span class="tok-constructor">Type</span>). ((data/mutable/var.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/mutable/var/#t-Var" title="Var">Var</a> r a) -&gt; (a -&gt; [<a class="doc-type-link tok-constructor" href="/reference/10-ownership-and-memory/" title="Mut">Mut</a> r] <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-Var">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Var</strong> <span class="tok-variable">r</span> <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#t-Var" title="Permalink">#</a><a href="/packages/stdlib/data/mutable/var/source/#L20" title="View source at line 20">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Constructors</h4><ul><li id="k-MkVar"><code><strong class="tok-constructor">MkVar</strong> :: forall r a. (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a -&gt; data/mutable/var.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/mutable/var/#t-Var" title="Var">Var</a> r a)</code></li></ul></div>
</div>
</article>

# Values

<article class="doc-entry" id="v-var-modify">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">var-modify</strong> :: forall (r: <span class="tok-constructor">Region</span>) (a: <span class="tok-constructor">Type</span>). ((data/mutable/var.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/mutable/var/#t-Var" title="Var">Var</a> r a) -&gt; ((a -&gt; a) -&gt; [<a class="doc-type-link tok-constructor" href="/reference/10-ownership-and-memory/" title="Mut">Mut</a> r] <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code><span class="doc-sig-links"><a href="#v-var-modify" title="Permalink">#</a><a href="/packages/stdlib/data/mutable/var/source/#L45" title="View source at line 45">Source</a></span></div>
</article>

<article class="doc-entry" id="v-var-new">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">var-new</strong> :: forall (r: <span class="tok-constructor">Region</span>) (a: <span class="tok-constructor">Type</span>). (a -&gt; [<a class="doc-type-link tok-constructor" href="/reference/10-ownership-and-memory/" title="Mut">Mut</a> r] (data/mutable/var.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/mutable/var/#t-Var" title="Var">Var</a> r a))</code><span class="doc-sig-links"><a href="#v-var-new" title="Permalink">#</a><a href="/packages/stdlib/data/mutable/var/source/#L27" title="View source at line 27">Source</a></span></div>
</article>

<article class="doc-entry" id="v-var-read">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">var-read</strong> :: forall (r: <span class="tok-constructor">Region</span>) (a: <span class="tok-constructor">Type</span>). ((data/mutable/var.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/mutable/var/#t-Var" title="Var">Var</a> r a) -&gt; [<a class="doc-type-link tok-constructor" href="/reference/10-ownership-and-memory/" title="Mut">Mut</a> r] a)</code><span class="doc-sig-links"><a href="#v-var-read" title="Permalink">#</a><a href="/packages/stdlib/data/mutable/var/source/#L33" title="View source at line 33">Source</a></span></div>
</article>

<article class="doc-entry" id="v-var-swap">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">var-swap</strong> :: forall (r: <span class="tok-constructor">Region</span>) (a: <span class="tok-constructor">Type</span>). ((data/mutable/var.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/mutable/var/#t-Var" title="Var">Var</a> r a) -&gt; (a -&gt; [<a class="doc-type-link tok-constructor" href="/reference/10-ownership-and-memory/" title="Mut">Mut</a> r] a))</code><span class="doc-sig-links"><a href="#v-var-swap" title="Permalink">#</a><a href="/packages/stdlib/data/mutable/var/source/#L53" title="View source at line 53">Source</a></span></div>
<div class="doc-body">

Store `x` and return the value it replaced.

</div>
</article>

<article class="doc-entry" id="v-var-write">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">var-write</strong> :: forall (r: <span class="tok-constructor">Region</span>) (a: <span class="tok-constructor">Type</span>). ((data/mutable/var.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/mutable/var/#t-Var" title="Var">Var</a> r a) -&gt; (a -&gt; [<a class="doc-type-link tok-constructor" href="/reference/10-ownership-and-memory/" title="Mut">Mut</a> r] <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code><span class="doc-sig-links"><a href="#v-var-write" title="Permalink">#</a><a href="/packages/stdlib/data/mutable/var/source/#L39" title="View source at line 39">Source</a></span></div>
</article>
