# effect/sequencing

The direct, Result, and Option do providers. One lexical provider/container is selected per definition.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import effect/sequencing</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/effect/sequencing/source/">View source</a><a href="/packages/search/?q=%2Beffect/sequencing">Search module</a><a href="/reference-sources/effect/sequencing.cinch" download="effect/sequencing.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [data/core](data/core.md).

<details class="doc-notes"><summary>Module notes</summary>

Effect.Sequencing: the `do` sequencing providers (decision D22).

The same `do` spelling types differently per provider: direct
sequencing is the default and a `using` binder with a provider head
selects another. `pure` and `bind` are the provider's class methods
(decision D2). `do` picks its provider lexically per definition:
exactly one container per definition, no polymorphism. The
Category.* classes abstract over containers for polymorphic code;
the two mechanisms do not interact.

Module scheme (design/base-library.md): `Effect.*` is the effect
system's vocabulary. The provider instances live with their
container's type (Data.Option, Data.Result); the direct provider is
the identity and its instance lives here with its class.

import data/core (Option, Result)
export DirectSequencing, ResultSequencing, OptionSequencing, pure, bind


Sequencing providers for `do` notation (runtime capabilities,
effects and sequencing specification, "Unqualified do through
modules and typeclasses"; design section 5). The same `do` spelling
types differently per provider: direct sequencing is the default and
a `using` binder with a provider head selects another. `pure` and
`bind` are the provider's class methods (decision D2).

signature DirectSequencing
  pure: forall a. a -> a
  bind: forall a b ef. a -> (a -> [..ef] b) -> [..ef] b

instance SeqDirect: DirectSequencing
  pure x = x
  bind v k = k v

signature ResultSequencing e
  pure: forall a. a -> Result e a
  bind: forall a b ef. Result e a -> (a -> [..ef] Result e b) -> [..ef] Result e b

signature OptionSequencing
  pure: forall a. a -> Option a
  bind: forall a b ef. Option a -> (a -> [..ef] Option b) -> [..ef] Option b

</details>

<details class="doc-synopsis" open><summary>Synopsis (9 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#c-DirectSequencing">DirectSequencing</a><code class="syn-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">DirectSequencing</strong></code></li><li class="syn-sub"><a class="syn-name" href="#m-DirectSequencing-pure">pure</a><code class="syn-sig"><strong class="tok-variable">pure</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: effect/sequencing.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/sequencing/#c-DirectSequencing" title="DirectSequencing">DirectSequencing</a>) =&gt; (a -&gt; a)</code></li><li class="syn-sub"><a class="syn-name" href="#m-DirectSequencing-bind">bind</a><code class="syn-sig"><strong class="tok-variable">bind</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (ef: <span class="tok-constructor">Row</span>). (dict: effect/sequencing.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/sequencing/#c-DirectSequencing" title="DirectSequencing">DirectSequencing</a>) =&gt; (a -&gt; ((a -&gt; [..ef] b) -&gt; [..ef] b))</code></li><li><a class="syn-name" href="#c-OptionSequencing">OptionSequencing</a><code class="syn-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">OptionSequencing</strong></code></li><li class="syn-sub"><a class="syn-name" href="#m-OptionSequencing-pure">pure</a><code class="syn-sig"><strong class="tok-variable">pure</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: effect/sequencing.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/sequencing/#c-OptionSequencing" title="OptionSequencing">OptionSequencing</a>) =&gt; (a -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a))</code></li><li class="syn-sub"><a class="syn-name" href="#m-OptionSequencing-bind">bind</a><code class="syn-sig"><strong class="tok-variable">bind</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (ef: <span class="tok-constructor">Row</span>). (dict: effect/sequencing.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/sequencing/#c-OptionSequencing" title="OptionSequencing">OptionSequencing</a>) =&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a) -&gt; ((a -&gt; [..ef] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> b)) -&gt; [..ef] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> b)))</code></li><li><a class="syn-name" href="#c-ResultSequencing">ResultSequencing</a><code class="syn-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">ResultSequencing</strong> <span class="tok-variable">e</span></code></li><li class="syn-sub"><a class="syn-name" href="#m-ResultSequencing-pure">pure</a><code class="syn-sig"><strong class="tok-variable">pure</strong> :: forall (e: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (dict: effect/sequencing.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/sequencing/#c-ResultSequencing" title="ResultSequencing">ResultSequencing</a> e) =&gt; (a -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e) a))</code></li><li class="syn-sub"><a class="syn-name" href="#m-ResultSequencing-bind">bind</a><code class="syn-sig"><strong class="tok-variable">bind</strong> :: forall (e: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (ef: <span class="tok-constructor">Row</span>). (dict: effect/sequencing.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/sequencing/#c-ResultSequencing" title="ResultSequencing">ResultSequencing</a> e) =&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e a) -&gt; ((a -&gt; [..ef] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e b)) -&gt; [..ef] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e b)))</code></li></ul>
</details>

# Signatures

<article class="doc-entry" id="c-DirectSequencing">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">DirectSequencing</strong></code><span class="doc-sig-links"><a href="#c-DirectSequencing" title="Permalink">#</a><a href="/packages/stdlib/effect/sequencing/source/#L27" title="View source at line 27">Source</a></span></div>
<div class="doc-body">

Sequencing providers for `do` notation (runtime capabilities,
effects and sequencing specification, "Unqualified do through
modules and typeclasses"; design section 5). The same `do` spelling
types differently per provider: direct sequencing is the default and
a `using` binder with a provider head selects another. `pure` and
`bind` are the provider's class methods (decision D2).

<div class="doc-children"><h4>Methods</h4><ul><li id="m-DirectSequencing-pure"><div class="doc-method-row"><code><strong class="tok-variable">pure</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: effect/sequencing.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/sequencing/#c-DirectSequencing" title="DirectSequencing">DirectSequencing</a>) =&gt; (a -&gt; a)</code><span class="doc-sig-links"><a href="#m-DirectSequencing-pure" title="Permalink">#</a><a href="/packages/stdlib/effect/sequencing/source/#L28">Source</a></span></div></li><li id="m-DirectSequencing-bind"><div class="doc-method-row"><code><strong class="tok-variable">bind</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (ef: <span class="tok-constructor">Row</span>). (dict: effect/sequencing.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/sequencing/#c-DirectSequencing" title="DirectSequencing">DirectSequencing</a>) =&gt; (a -&gt; ((a -&gt; [..ef] b) -&gt; [..ef] b))</code><span class="doc-sig-links"><a href="#m-DirectSequencing-bind" title="Permalink">#</a><a href="/packages/stdlib/effect/sequencing/source/#L29">Source</a></span></div></li></ul></div>
<details class="doc-instances"><summary>Instances (1)</summary><ul><li><code>effect/sequencing.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/sequencing/#c-DirectSequencing" title="DirectSequencing">DirectSequencing</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/effect/sequencing/#instances">effect/sequencing</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="c-OptionSequencing">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">OptionSequencing</strong></code><span class="doc-sig-links"><a href="#c-OptionSequencing" title="Permalink">#</a><a href="/packages/stdlib/effect/sequencing/source/#L39" title="View source at line 39">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Methods</h4><ul><li id="m-OptionSequencing-pure"><div class="doc-method-row"><code><strong class="tok-variable">pure</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: effect/sequencing.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/sequencing/#c-OptionSequencing" title="OptionSequencing">OptionSequencing</a>) =&gt; (a -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a))</code><span class="doc-sig-links"><a href="#m-OptionSequencing-pure" title="Permalink">#</a><a href="/packages/stdlib/effect/sequencing/source/#L40">Source</a></span></div></li><li id="m-OptionSequencing-bind"><div class="doc-method-row"><code><strong class="tok-variable">bind</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (ef: <span class="tok-constructor">Row</span>). (dict: effect/sequencing.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/sequencing/#c-OptionSequencing" title="OptionSequencing">OptionSequencing</a>) =&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a) -&gt; ((a -&gt; [..ef] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> b)) -&gt; [..ef] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> b)))</code><span class="doc-sig-links"><a href="#m-OptionSequencing-bind" title="Permalink">#</a><a href="/packages/stdlib/effect/sequencing/source/#L41">Source</a></span></div></li></ul></div>
<details class="doc-instances"><summary>Instances (1)</summary><ul><li><code>effect/sequencing.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/sequencing/#c-OptionSequencing" title="OptionSequencing">OptionSequencing</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/option/#instances">data/option</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="c-ResultSequencing">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">ResultSequencing</strong> <span class="tok-variable">e</span></code><span class="doc-sig-links"><a href="#c-ResultSequencing" title="Permalink">#</a><a href="/packages/stdlib/effect/sequencing/source/#L35" title="View source at line 35">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Methods</h4><ul><li id="m-ResultSequencing-pure"><div class="doc-method-row"><code><strong class="tok-variable">pure</strong> :: forall (e: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (dict: effect/sequencing.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/sequencing/#c-ResultSequencing" title="ResultSequencing">ResultSequencing</a> e) =&gt; (a -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e) a))</code><span class="doc-sig-links"><a href="#m-ResultSequencing-pure" title="Permalink">#</a><a href="/packages/stdlib/effect/sequencing/source/#L36">Source</a></span></div></li><li id="m-ResultSequencing-bind"><div class="doc-method-row"><code><strong class="tok-variable">bind</strong> :: forall (e: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (ef: <span class="tok-constructor">Row</span>). (dict: effect/sequencing.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/sequencing/#c-ResultSequencing" title="ResultSequencing">ResultSequencing</a> e) =&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e a) -&gt; ((a -&gt; [..ef] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e b)) -&gt; [..ef] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e b)))</code><span class="doc-sig-links"><a href="#m-ResultSequencing-bind" title="Permalink">#</a><a href="/packages/stdlib/effect/sequencing/source/#L37">Source</a></span></div></li></ul></div>
<details class="doc-instances"><summary>Instances (1)</summary><ul><li><code>effect/sequencing.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/sequencing/#c-ResultSequencing" title="ResultSequencing">ResultSequencing</a> e</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/result/#instances">data/result</a></span></li></ul></details>
</div>
</article>

# Instances

Exported checked instances declared in this module. For law checking, see [rewrites and optimization](../reference/12-rewrites-and-optimization.md).

<ul class="doc-module-instances">
<li id="i-SeqDirect"><code>effect/sequencing.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/sequencing/#c-DirectSequencing" title="DirectSequencing">DirectSequencing</a></code> <span class="doc-inst-meta">Implicit · <code>effect/sequencing.SeqDirect</code></span></li>
</ul>
