# algebra/commutative

Commutativity and idempotence law witnesses on semigroups.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import algebra/commutative</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/algebra/commutative/source/">View source</a><a href="/packages/search/?q=%2Balgebra/commutative">Search module</a><a href="/reference-sources/algebra/commutative.cinch" download="algebra/commutative.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [algebra/semigroup](algebra/semigroup.md).

<details class="doc-notes"><summary>Module notes</summary>

Algebra.Commutative: commutativity and idempotence law witnesses on semigroups.

Declaring `implicit instance Commutative T` or `implicit instance Idempotent T`
asserts that `T`'s `Semigroup` operation `<>` satisfies `x <> y == y <> x`
or `x <> x == x` respectively. Both laws drive:
  1. Property-based law verification (`Effect.Test.Property.prop-check-comm` / `prop-check-idempotent`),
  2. Rewrite justifications (`Commutative.comm`, `Idempotent.idempotent`), and
  3. Law-aware equivalent-mutant filtering in `cinch mutate` (skipping operand-swap
     mutants on `Commutative` types while firing them on non-commutative types).

import algebra/semigroup

export Commutative, comm-witness
export Idempotent, idempotent-witness

| Witness that a `Semigroup` carrier's `<>` operation is commutative.
signature Commutative a
  comm-witness: a -> Unit
  comm-witness _ = ()
  law comm: (s: Semigroup a) => (x: a) -> (y: a) -> Eq (x <> y) (y <> x)

| Witness that a `Semigroup` carrier's `<>` operation is idempotent.
signature Idempotent a
  idempotent-witness: a -> Unit
  idempotent-witness _ = ()
  law idempotent: (s: Semigroup a) => (x: a) -> Eq (x <> x) x

| Structural: pairs are commutative when both components are commutative.
instance Commutative_Pair t u: (st: Semigroup t, su: Semigroup u, ct: Commutative t, cu: Commutative u) => Commutative (t, u)
  comm-witness p = case p of
    (a, b) -> let _ = comm-witness a in comm-witness b

| Structural: pairs are idempotent when both components are idempotent.
instance Idempotent_Pair t u: (st: Semigroup t, su: Semigroup u, it: Idempotent t, iu: Idempotent u) => Idempotent (t, u)
  idempotent-witness p = case p of
    (a, b) -> let _ = idempotent-witness a in idempotent-witness b

</details>

<details class="doc-synopsis" open><summary>Synopsis (4 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#c-Commutative">Commutative</a><code class="syn-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Commutative</strong> <span class="tok-variable">a</span></code></li><li class="syn-sub"><a class="syn-name" href="#m-Commutative-comm-witness">comm-witness</a><code class="syn-sig"><strong class="tok-variable">comm-witness</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/commutative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/commutative/#c-Commutative" title="Commutative">Commutative</a> a) =&gt; (a -&gt; <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)</code></li><li><a class="syn-name" href="#c-Idempotent">Idempotent</a><code class="syn-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Idempotent</strong> <span class="tok-variable">a</span></code></li><li class="syn-sub"><a class="syn-name" href="#m-Idempotent-idempotent-witness">idempotent-witness</a><code class="syn-sig"><strong class="tok-variable">idempotent-witness</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/commutative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/commutative/#c-Idempotent" title="Idempotent">Idempotent</a> a) =&gt; (a -&gt; <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)</code></li></ul>
</details>

# Signatures

<article class="doc-entry" id="c-Commutative">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Commutative</strong> <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#c-Commutative" title="Permalink">#</a><a href="/packages/stdlib/algebra/commutative/source/#L17" title="View source at line 17">Source</a></span></div>
<div class="doc-body">

Witness that a `Semigroup` carrier's `<>` operation is commutative.

<div class="doc-children"><h4>Methods</h4><ul><li id="m-Commutative-comm-witness"><div class="doc-method-row"><code><strong class="tok-variable">comm-witness</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/commutative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/commutative/#c-Commutative" title="Commutative">Commutative</a> a) =&gt; (a -&gt; <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)</code><span class="doc-sig-links"><a href="#m-Commutative-comm-witness" title="Permalink">#</a><a href="/packages/stdlib/algebra/commutative/source/#L18">Source</a></span></div></li></ul></div>
<details class="doc-instances"><summary>Instances (1)</summary><ul><li><code>algebra/commutative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/commutative/#c-Commutative" title="Commutative">Commutative</a> (t, u)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/commutative/#instances">algebra/commutative</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="c-Idempotent">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Idempotent</strong> <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#c-Idempotent" title="Permalink">#</a><a href="/packages/stdlib/algebra/commutative/source/#L23" title="View source at line 23">Source</a></span></div>
<div class="doc-body">

Witness that a `Semigroup` carrier's `<>` operation is idempotent.

<div class="doc-children"><h4>Methods</h4><ul><li id="m-Idempotent-idempotent-witness"><div class="doc-method-row"><code><strong class="tok-variable">idempotent-witness</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/commutative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/commutative/#c-Idempotent" title="Idempotent">Idempotent</a> a) =&gt; (a -&gt; <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)</code><span class="doc-sig-links"><a href="#m-Idempotent-idempotent-witness" title="Permalink">#</a><a href="/packages/stdlib/algebra/commutative/source/#L24">Source</a></span></div></li></ul></div>
<details class="doc-instances"><summary>Instances (1)</summary><ul><li><code>algebra/commutative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/commutative/#c-Idempotent" title="Idempotent">Idempotent</a> (t, u)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/commutative/#instances">algebra/commutative</a></span></li></ul></details>
</div>
</article>

# Instances

Exported checked instances declared in this module. For law checking, see [rewrites and optimization](../reference/12-rewrites-and-optimization.md).

<ul class="doc-module-instances">
<li id="i-Commutative_Pair"><code>algebra/commutative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/commutative/#c-Commutative" title="Commutative">Commutative</a> (t, u)</code> <span class="doc-inst-meta">Implicit · <code>algebra/commutative.Commutative_Pair</code></span><div class="doc-child-prose">Structural: pairs are commutative when both components are commutative.</div></li>
<li id="i-Idempotent_Pair"><code>algebra/commutative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/commutative/#c-Idempotent" title="Idempotent">Idempotent</a> (t, u)</code> <span class="doc-inst-meta">Implicit · <code>algebra/commutative.Idempotent_Pair</code></span><div class="doc-child-prose">Structural: pairs are idempotent when both components are idempotent.</div></li>
</ul>
