# algebra/group

Group-style inverse/subtraction vocabulary over admitted carrier instances.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import algebra/group</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/algebra/group/source/">View source</a><a href="/packages/search/?q=%2Balgebra/group">Search module</a><a href="/reference-sources/algebra/group.cinch" download="algebra/group.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

<details class="doc-notes"><summary>Module notes</summary>

Algebra.Group: carriers with a total inverse.

The base library scheme's group (design/base-library.md):
`Group` adds `invert` to the associative `<>` with identity
`mempty` (Algebra.Semigroup, Algebra.Monoid). A class constraint
entails nothing (the standing no-superbundle rule): the class
states `invert` alone, and the laws below are the law shape the P18
law-axiom layer will formalize.

Laws (asserted over sample values in seed/tests/prelude_split.rs):
  left inverse:  invert x <> x == mempty
  right inverse: x <> invert x == mempty
For `Int` the monoid is the semiring's additive one (`add`/`zero`,
Algebra.Semiring), the form the tests state.

Instance homes. The ownership rule is "instances live with their
type; structural instances over functions and tuples live with the
class module" (design/base-library.md). `Int`'s instance lives in
Data.Int with its family; `Dual`'s lives with its type in
Algebra.Monoid; the function and tuple instances are structural and
here. `Nat` gets no `Group` instance: its subtraction truncates
(there is no additive inverse below zero).

export Group, invert

signature Group a
  invert: a -> a

Structural: a pair inverts componentwise, each side under its own
constraint.
instance Group_Pair t u: (ga: Group t, gb: Group u) => Group (t, u)
  invert p = case p of
    (a, b) -> (invert a, invert b)

Structural: pointwise inversion of functions into a group. The
method is eta-expanded (`invert f` at x is `invert (f x)`)
because the bootstrap checks equations against every arrow of the
substituted method type.
instance Group_Function t u: (gb: Group u) => Group (t -> u)
  invert f x = invert (f x)

</details>

<details class="doc-synopsis" open><summary>Synopsis (2 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#c-Group">Group</a><code class="syn-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Group</strong> <span class="tok-variable">a</span></code></li><li class="syn-sub"><a class="syn-name" href="#m-Group-invert">invert</a><code class="syn-sig"><strong class="tok-variable">invert</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/group.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/group/#c-Group" title="Group">Group</a> a) =&gt; (a -&gt; a)</code></li></ul>
</details>

# Signatures

<article class="doc-entry" id="c-Group">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Group</strong> <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#c-Group" title="Permalink">#</a><a href="/packages/stdlib/algebra/group/source/#L26" title="View source at line 26">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Methods</h4><ul><li id="m-Group-invert"><div class="doc-method-row"><code><strong class="tok-variable">invert</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/group.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/group/#c-Group" title="Group">Group</a> a) =&gt; (a -&gt; a)</code><span class="doc-sig-links"><a href="#m-Group-invert" title="Permalink">#</a><a href="/packages/stdlib/algebra/group/source/#L27">Source</a></span></div></li></ul></div>
<details class="doc-instances"><summary>Instances (4)</summary><ul><li><code>algebra/group.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/group/#c-Group" title="Group">Group</a> (t -&gt; u)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/group/#instances">algebra/group</a></span></li><li><code>algebra/group.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/group/#c-Group" title="Group">Group</a> (t, u)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/group/#instances">algebra/group</a></span></li><li><code>algebra/group.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/group/#c-Group" title="Group">Group</a> (algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Dual" title="Dual">Dual</a> t)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/monoid/#instances">algebra/monoid</a></span></li><li><code>algebra/group.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/group/#c-Group" title="Group">Group</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/int/#instances">data/int</a></span></li></ul></details>
</div>
</article>

# Instances

Exported checked instances declared in this module. For law checking, see [rewrites and optimization](../reference/12-rewrites-and-optimization.md).

<ul class="doc-module-instances">
<li id="i-Group_Function"><code>algebra/group.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/group/#c-Group" title="Group">Group</a> (t -&gt; u)</code> <span class="doc-inst-meta">Implicit · <code>algebra/group.Group_Function</code></span><div class="doc-child-prose">Structural: pointwise inversion of functions into a group.</div></li>
<li id="i-Group_Pair"><code>algebra/group.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/group/#c-Group" title="Group">Group</a> (t, u)</code> <span class="doc-inst-meta">Implicit · <code>algebra/group.Group_Pair</code></span><div class="doc-child-prose">Structural: a pair inverts componentwise, each side under its own constraint.</div></li>
</ul>
