# data/upgrade

Checked schema migrations between the state records of two code revisions, with the field mapping, rollback and activation strategy recorded as interface evidence.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import data/upgrade</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/data/upgrade/source/">View source</a><a href="/packages/search/?q=%2Bdata/upgrade">Search module</a><a href="/reference-sources/data/upgrade.cinch" download="data/upgrade.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [data/option](data/option.md).

<details class="doc-notes"><summary>Module notes</summary>

Schema evolution between the state records of two code revisions (runtime evolution specification sections 2, 3 and 10).

</details>

<details class="doc-synopsis" open><summary>Synopsis (5 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-Strategy">Strategy</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Strategy</strong></code></li><li><a class="syn-name" href="#c-Upgrade">Upgrade</a><code class="syn-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Upgrade</strong> <span class="tok-variable">old</span> <span class="tok-variable">new</span></code></li><li class="syn-sub"><a class="syn-name" href="#m-Upgrade-migrate">migrate</a><code class="syn-sig"><strong class="tok-variable">migrate</strong> :: forall (old: <span class="tok-constructor">Type</span>) (new: <span class="tok-constructor">Type</span>). (dict: data/upgrade.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/upgrade/#c-Upgrade" title="Upgrade">Upgrade</a> old new) =&gt; (old %1 -&gt; new)</code></li><li class="syn-sub"><a class="syn-name" href="#m-Upgrade-rollback">rollback</a><code class="syn-sig"><strong class="tok-variable">rollback</strong> :: forall (old: <span class="tok-constructor">Type</span>) (new: <span class="tok-constructor">Type</span>). (dict: data/upgrade.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/upgrade/#c-Upgrade" title="Upgrade">Upgrade</a> old new) =&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (new %1 -&gt; old))</code></li><li class="syn-sub"><a class="syn-name" href="#m-Upgrade-strategy">strategy</a><code class="syn-sig"><strong class="tok-variable">strategy</strong> :: forall (old: <span class="tok-constructor">Type</span>) (new: <span class="tok-constructor">Type</span>). (dict: data/upgrade.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/upgrade/#c-Upgrade" title="Upgrade">Upgrade</a> old new) =&gt; data/upgrade.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/upgrade/#t-Strategy" title="Strategy">Strategy</a></code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-Strategy">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Strategy</strong></code><span class="doc-sig-links"><a href="#t-Strategy" title="Permalink">#</a><a href="/packages/stdlib/data/upgrade/source/#L15" title="View source at line 15">Source</a></span></div>
<div class="doc-body">

How a live update activates against calls already in flight.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Drain"><code><strong class="tok-constructor">Drain</strong> :: data/upgrade.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/upgrade/#t-Strategy" title="Strategy">Strategy</a></code></li><li id="k-Coexist"><code><strong class="tok-constructor">Coexist</strong> :: data/upgrade.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/upgrade/#t-Strategy" title="Strategy">Strategy</a></code></li><li id="k-Checkpoint"><code><strong class="tok-constructor">Checkpoint</strong> :: data/upgrade.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/upgrade/#t-Strategy" title="Strategy">Strategy</a></code></li></ul></div>
</div>
</article>

# Signatures

<article class="doc-entry" id="c-Upgrade">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Upgrade</strong> <span class="tok-variable">old</span> <span class="tok-variable">new</span></code><span class="doc-sig-links"><a href="#c-Upgrade" title="Permalink">#</a><a href="/packages/stdlib/data/upgrade/source/#L24" title="View source at line 24">Source</a></span></div>
<div class="doc-body">

The evolution of state record `old` into its successor `new`.

<div class="doc-children"><h4>Methods</h4><ul><li id="m-Upgrade-migrate"><div class="doc-method-row"><code><strong class="tok-variable">migrate</strong> :: forall (old: <span class="tok-constructor">Type</span>) (new: <span class="tok-constructor">Type</span>). (dict: data/upgrade.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/upgrade/#c-Upgrade" title="Upgrade">Upgrade</a> old new) =&gt; (old %1 -&gt; new)</code><span class="doc-sig-links"><a href="#m-Upgrade-migrate" title="Permalink">#</a><a href="/packages/stdlib/data/upgrade/source/#L26">Source</a></span></div><div class="doc-child-prose">Consume the old state exactly once and produce the new one.</div></li><li id="m-Upgrade-rollback"><div class="doc-method-row"><code><strong class="tok-variable">rollback</strong> :: forall (old: <span class="tok-constructor">Type</span>) (new: <span class="tok-constructor">Type</span>). (dict: data/upgrade.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/upgrade/#c-Upgrade" title="Upgrade">Upgrade</a> old new) =&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (new %1 -&gt; old))</code><span class="doc-sig-links"><a href="#m-Upgrade-rollback" title="Permalink">#</a><a href="/packages/stdlib/data/upgrade/source/#L28">Source</a></span></div><div class="doc-child-prose">The reverse migration that authorizes a live rollback, if any.</div></li><li id="m-Upgrade-strategy"><div class="doc-method-row"><code><strong class="tok-variable">strategy</strong> :: forall (old: <span class="tok-constructor">Type</span>) (new: <span class="tok-constructor">Type</span>). (dict: data/upgrade.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/upgrade/#c-Upgrade" title="Upgrade">Upgrade</a> old new) =&gt; data/upgrade.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/upgrade/#t-Strategy" title="Strategy">Strategy</a></code><span class="doc-sig-links"><a href="#m-Upgrade-strategy" title="Permalink">#</a><a href="/packages/stdlib/data/upgrade/source/#L30">Source</a></span></div><div class="doc-child-prose">The activation strategy of the update.</div></li></ul></div>
</div>
</article>
