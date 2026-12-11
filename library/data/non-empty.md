# data/non-empty

Lists refined by nonemptiness. The total constructor returns Option; transferred operations must preserve the predicate.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import data/non-empty</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/data/non-empty/source/">View source</a><a href="/packages/search/?q=%2Bdata/non-empty">Search module</a><a href="/reference-sources/data/non-empty.cinch" download="data/non-empty.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [algebra/semigroup](algebra/semigroup.md), [category/applicative](category/applicative.md), [category/foldable](category/foldable.md), [category/traversable](category/traversable.md).

<details class="doc-notes"><summary>Module notes</summary>

data/non-empty: the non-empty list as a refinement of `List`, not a
wrapper.

`NonEmpty a` is the alias `{ xs: List a | NotNull xs }`, so a value
of it IS a `List a` at runtime and every list function and instance
applies to it directly. A list becomes a `NonEmpty` where the checker
can prove `NotNull` of it, for example under the `Yes` witness of a
`decide`; there is no constructor to call and no witness to carry.

`non-empty` is the total entry point: it decides the predicate at
runtime and returns `Option`. Forging is impossible: the refinement is
only accepted where it is proved.

import category/foldable
import category/traversable
import category/applicative
import algebra/semigroup


type NonEmpty a = { xs: List a | NotNull xs }

The total constructor (refinement types design: the total API):
the runtime decision lives in the `Dec`/`decide` world, and the
`Yes` witness in scope is what proves the refinement of `xs`.
non-empty: forall a. List a -> Option (NonEmpty a)
non-empty xs = case decide (NotNull xs) of
  Yes _ -> Some xs
  No _ -> None

</details>

<details class="doc-synopsis" open><summary>Synopsis (1 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#v-non-empty">non-empty</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">non-empty</strong> :: forall a. (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a -&gt; data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> ({ r: data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a | <span class="tok-constructor">NotNull</span> r }))</code></li></ul>
</details>

# Values

<article class="doc-entry" id="v-non-empty">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">non-empty</strong> :: forall a. (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a -&gt; data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> ({ r: data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a | <span class="tok-constructor">NotNull</span> r }))</code><span class="doc-sig-links"><a href="#v-non-empty" title="Permalink">#</a><a href="/packages/stdlib/data/non-empty/source/#L25" title="View source at line 25">Source</a></span></div>
<div class="doc-body">

The total constructor (refinement types design: the total API):
the runtime decision lives in the `Dec`/`decide` world, and the
`Yes` witness in scope is what proves the refinement of `xs`.

</div>
</article>
