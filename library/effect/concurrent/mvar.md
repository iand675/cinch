# effect/concurrent/mvar

Native single-place shared variables with FIFO handoff, blocking take/put/read/swap, nonblocking operations, and cancellable waits through the task scheduler.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import effect/concurrent/mvar</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/effect/concurrent/mvar/source/">View source</a><a href="/packages/search/?q=%2Beffect/concurrent/mvar">Search module</a><a href="/reference-sources/effect/concurrent/mvar.cinch" download="effect/concurrent/mvar.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [data/option](data/option.md).

<details class="doc-notes"><summary>Module notes</summary>

A native, shared single-place variable with FIFO handoff.

</details>

<details class="doc-synopsis" open><summary>Synopsis (15 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-MVar">MVar</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">MVar</strong> <span class="tok-variable">a</span></code></li><li><a class="syn-name" href="#v-mvar-is-empty">mvar-is-empty</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">mvar-is-empty</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/concurrent/mvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a> a) -&gt; [<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a>] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)</code></li><li><a class="syn-name" href="#v-mvar-new">mvar-new</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">mvar-new</strong> :: forall (a: <span class="tok-constructor">Type</span>). (a -&gt; [<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a>] (effect/concurrent/mvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a> a))</code></li><li><a class="syn-name" href="#v-mvar-new-empty">mvar-new-empty</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">mvar-new-empty</strong> :: forall (a: <span class="tok-constructor">Type</span>). ([<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a>] (effect/concurrent/mvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a> a))</code></li><li><a class="syn-name" href="#v-mvar-put">mvar-put</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">mvar-put</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/concurrent/mvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a> a) -&gt; (a -&gt; [<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a>] <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code></li><li><a class="syn-name" href="#v-mvar-put-or-cancel">mvar-put-or-cancel</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">mvar-put-or-cancel</strong> :: forall (r: <span class="tok-constructor">Region</span>) (a: <span class="tok-constructor">Type</span>). ((effect/concurrent/mvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a> a) -&gt; (a -&gt; [<a class="doc-type-link tok-constructor" href="/reference/13-concurrency-and-runtime/" title="Cancel">Cancel</a> r, <a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a>] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code></li><li><a class="syn-name" href="#v-mvar-read">mvar-read</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">mvar-read</strong> :: forall a. <span class="tok-constructor">Nonempty</span> a =&gt; (effect/concurrent/mvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a> a -&gt; [<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a>] a)</code></li><li><a class="syn-name" href="#v-mvar-read-or-cancel">mvar-read-or-cancel</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">mvar-read-or-cancel</strong> :: forall (r: <span class="tok-constructor">Region</span>) (a: <span class="tok-constructor">Type</span>). ((effect/concurrent/mvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a> a) -&gt; [<a class="doc-type-link tok-constructor" href="/reference/13-concurrency-and-runtime/" title="Cancel">Cancel</a> r, <a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a>] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a))</code></li><li><a class="syn-name" href="#v-mvar-swap">mvar-swap</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">mvar-swap</strong> :: forall a. <span class="tok-constructor">Nonempty</span> a =&gt; (effect/concurrent/mvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a> a -&gt; (a -&gt; [<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a>] a))</code></li><li><a class="syn-name" href="#v-mvar-swap-or-cancel">mvar-swap-or-cancel</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">mvar-swap-or-cancel</strong> :: forall (r: <span class="tok-constructor">Region</span>) (a: <span class="tok-constructor">Type</span>). ((effect/concurrent/mvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a> a) -&gt; (a -&gt; [<a class="doc-type-link tok-constructor" href="/reference/13-concurrency-and-runtime/" title="Cancel">Cancel</a> r, <a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a>] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)))</code></li><li><a class="syn-name" href="#v-mvar-take">mvar-take</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">mvar-take</strong> :: forall a. <span class="tok-constructor">Nonempty</span> a =&gt; (effect/concurrent/mvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a> a -&gt; [<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a>] a)</code></li><li><a class="syn-name" href="#v-mvar-take-or-cancel">mvar-take-or-cancel</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">mvar-take-or-cancel</strong> :: forall (r: <span class="tok-constructor">Region</span>) (a: <span class="tok-constructor">Type</span>). ((effect/concurrent/mvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a> a) -&gt; [<a class="doc-type-link tok-constructor" href="/reference/13-concurrency-and-runtime/" title="Cancel">Cancel</a> r, <a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a>] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a))</code></li><li><a class="syn-name" href="#v-mvar-try-put">mvar-try-put</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">mvar-try-put</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/concurrent/mvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a> a) -&gt; (a -&gt; [<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a>] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code></li><li><a class="syn-name" href="#v-mvar-try-read">mvar-try-read</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">mvar-try-read</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/concurrent/mvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a> a) -&gt; [<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a>] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a))</code></li><li><a class="syn-name" href="#v-mvar-try-take">mvar-try-take</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">mvar-try-take</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/concurrent/mvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a> a) -&gt; [<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a>] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a))</code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-MVar">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">MVar</strong> <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#t-MVar" title="Permalink">#</a><a href="/packages/stdlib/effect/concurrent/mvar/source/#L35" title="View source at line 35">Source</a></span></div>
<div class="doc-body">

A shared single-place variable whose operations preserve stored-value ownership. Constructors are private; task sharing requires shareable contents.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-MkMVar"><code><strong class="tok-constructor">MkMVar</strong> :: forall a. (<span class="tok-constructor">MVarCell</span> a -&gt; effect/concurrent/mvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a> a)</code><div class="doc-child-prose">Retain the runtime cell behind the public shared handle.</div></li></ul></div>
</div>
</article>

# Values

<article class="doc-entry" id="v-mvar-is-empty">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">mvar-is-empty</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/concurrent/mvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a> a) -&gt; [<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a>] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)</code><span class="doc-sig-links"><a href="#v-mvar-is-empty" title="Permalink">#</a><a href="/packages/stdlib/effect/concurrent/mvar/source/#L109" title="View source at line 109">Source</a></span></div>
<div class="doc-body">

Return an instantaneous empty-state observation. The result does not reserve space or a value.

</div>
</article>

<article class="doc-entry" id="v-mvar-new">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">mvar-new</strong> :: forall (a: <span class="tok-constructor">Type</span>). (a -&gt; [<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a>] (effect/concurrent/mvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a> a))</code><span class="doc-sig-links"><a href="#v-mvar-new" title="Permalink">#</a><a href="/packages/stdlib/effect/concurrent/mvar/source/#L69" title="View source at line 69">Source</a></span></div>
<div class="doc-body">

Create a full shared variable containing the supplied value.

</div>
</article>

<article class="doc-entry" id="v-mvar-new-empty">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">mvar-new-empty</strong> :: forall (a: <span class="tok-constructor">Type</span>). ([<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a>] (effect/concurrent/mvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a> a))</code><span class="doc-sig-links"><a href="#v-mvar-new-empty" title="Permalink">#</a><a href="/packages/stdlib/effect/concurrent/mvar/source/#L73" title="View source at line 73">Source</a></span></div>
<div class="doc-body">

Create an empty shared variable; a take or read waits until a value arrives.

</div>
</article>

<article class="doc-entry" id="v-mvar-put">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">mvar-put</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/concurrent/mvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a> a) -&gt; (a -&gt; [<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a>] <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code><span class="doc-sig-links"><a href="#v-mvar-put" title="Permalink">#</a><a href="/packages/stdlib/effect/concurrent/mvar/source/#L83" title="View source at line 83">Source</a></span></div>
<div class="doc-body">

Wait until space is available and store the supplied value. Registered putters are served in FIFO order.

</div>
</article>

<article class="doc-entry" id="v-mvar-put-or-cancel">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">mvar-put-or-cancel</strong> :: forall (r: <span class="tok-constructor">Region</span>) (a: <span class="tok-constructor">Type</span>). ((effect/concurrent/mvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a> a) -&gt; (a -&gt; [<a class="doc-type-link tok-constructor" href="/reference/13-concurrency-and-runtime/" title="Cancel">Cancel</a> r, <a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a>] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code><span class="doc-sig-links"><a href="#v-mvar-put-or-cancel" title="Permalink">#</a><a href="/packages/stdlib/effect/concurrent/mvar/source/#L129" title="View source at line 129">Source</a></span></div>
<div class="doc-body">

Store the value and return True, or return False if cancellation wins before handoff. A committed put succeeds.

</div>
</article>

<article class="doc-entry" id="v-mvar-read">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">mvar-read</strong> :: forall a. <span class="tok-constructor">Nonempty</span> a =&gt; (effect/concurrent/mvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a> a -&gt; [<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a>] a)</code><span class="doc-sig-links"><a href="#v-mvar-read" title="Permalink">#</a><a href="/packages/stdlib/effect/concurrent/mvar/source/#L88" title="View source at line 88">Source</a></span></div>
<div class="doc-body">

Wait until a value is available and return it without emptying the variable.

</div>
</article>

<article class="doc-entry" id="v-mvar-read-or-cancel">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">mvar-read-or-cancel</strong> :: forall (r: <span class="tok-constructor">Region</span>) (a: <span class="tok-constructor">Type</span>). ((effect/concurrent/mvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a> a) -&gt; [<a class="doc-type-link tok-constructor" href="/reference/13-concurrency-and-runtime/" title="Cancel">Cancel</a> r, <a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a>] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a))</code><span class="doc-sig-links"><a href="#v-mvar-read-or-cancel" title="Permalink">#</a><a href="/packages/stdlib/effect/concurrent/mvar/source/#L119" title="View source at line 119">Source</a></span></div>
<div class="doc-body">

Read a value without removal, or return None if cancellation wins before delivery. Immediate reads succeed despite prior cancellation.

</div>
</article>

<article class="doc-entry" id="v-mvar-swap">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">mvar-swap</strong> :: forall a. <span class="tok-constructor">Nonempty</span> a =&gt; (effect/concurrent/mvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a> a -&gt; (a -&gt; [<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a>] a))</code><span class="doc-sig-links"><a href="#v-mvar-swap" title="Permalink">#</a><a href="/packages/stdlib/effect/concurrent/mvar/source/#L93" title="View source at line 93">Source</a></span></div>
<div class="doc-body">

Wait until a value is available, replace it atomically, and return the previous value.

</div>
</article>

<article class="doc-entry" id="v-mvar-swap-or-cancel">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">mvar-swap-or-cancel</strong> :: forall (r: <span class="tok-constructor">Region</span>) (a: <span class="tok-constructor">Type</span>). ((effect/concurrent/mvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a> a) -&gt; (a -&gt; [<a class="doc-type-link tok-constructor" href="/reference/13-concurrency-and-runtime/" title="Cancel">Cancel</a> r, <a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a>] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)))</code><span class="doc-sig-links"><a href="#v-mvar-swap-or-cancel" title="Permalink">#</a><a href="/packages/stdlib/effect/concurrent/mvar/source/#L124" title="View source at line 124">Source</a></span></div>
<div class="doc-body">

Exchange values or return None if cancellation wins before handoff. A committed exchange returns the previous value.

</div>
</article>

<article class="doc-entry" id="v-mvar-take">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">mvar-take</strong> :: forall a. <span class="tok-constructor">Nonempty</span> a =&gt; (effect/concurrent/mvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a> a -&gt; [<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a>] a)</code><span class="doc-sig-links"><a href="#v-mvar-take" title="Permalink">#</a><a href="/packages/stdlib/effect/concurrent/mvar/source/#L78" title="View source at line 78">Source</a></span></div>
<div class="doc-body">

Wait until a value is available, remove it, and return it. Registered takers are served in FIFO order.

</div>
</article>

<article class="doc-entry" id="v-mvar-take-or-cancel">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">mvar-take-or-cancel</strong> :: forall (r: <span class="tok-constructor">Region</span>) (a: <span class="tok-constructor">Type</span>). ((effect/concurrent/mvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a> a) -&gt; [<a class="doc-type-link tok-constructor" href="/reference/13-concurrency-and-runtime/" title="Cancel">Cancel</a> r, <a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a>] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a))</code><span class="doc-sig-links"><a href="#v-mvar-take-or-cancel" title="Permalink">#</a><a href="/packages/stdlib/effect/concurrent/mvar/source/#L114" title="View source at line 114">Source</a></span></div>
<div class="doc-body">

Take a value or return None if cancellation wins before handoff. An already committed handoff succeeds.

</div>
</article>

<article class="doc-entry" id="v-mvar-try-put">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">mvar-try-put</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/concurrent/mvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a> a) -&gt; (a -&gt; [<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a>] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code><span class="doc-sig-links"><a href="#v-mvar-try-put" title="Permalink">#</a><a href="/packages/stdlib/effect/concurrent/mvar/source/#L101" title="View source at line 101">Source</a></span></div>
<div class="doc-body">

Store the value and return True when space is immediately available; otherwise return False without waiting.

</div>
</article>

<article class="doc-entry" id="v-mvar-try-read">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">mvar-try-read</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/concurrent/mvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a> a) -&gt; [<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a>] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a))</code><span class="doc-sig-links"><a href="#v-mvar-try-read" title="Permalink">#</a><a href="/packages/stdlib/effect/concurrent/mvar/source/#L105" title="View source at line 105">Source</a></span></div>
<div class="doc-body">

Return an immediately available value without removing it, or return None without waiting.

</div>
</article>

<article class="doc-entry" id="v-mvar-try-take">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">mvar-try-take</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((effect/concurrent/mvar.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a> a) -&gt; [<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/mvar/" title="MVar">MVar</a>] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a))</code><span class="doc-sig-links"><a href="#v-mvar-try-take" title="Permalink">#</a><a href="/packages/stdlib/effect/concurrent/mvar/source/#L97" title="View source at line 97">Source</a></span></div>
<div class="doc-body">

Remove and return an immediately available value, or return None without waiting.

</div>
</article>
