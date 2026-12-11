# data/ascii

ASCII-refined values and checked construction at text boundaries.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import data/ascii</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/data/ascii/source/">View source</a><a href="/packages/search/?q=%2Bdata/ascii">Search module</a><a href="/reference-sources/data/ascii.cinch" download="data/ascii.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [algebra/semigroup](algebra/semigroup.md), [data/string](data/string.md).

<details class="doc-notes"><summary>Module notes</summary>

Data.Ascii: the ASCII string as a refinement (refinement types
design; decision D151).

`type Ascii = refine (s :: String) with Ascii s`: `Ascii` IS `String`
at runtime (the witness is `Prop`-erased, decision D31). The
predicate `Ascii` decides text values (`String`, and `Bytes` for the
buffer-level twin); over anything else it is refused naming the
predicate. `String` wraps its `Bytes` backing (decision D88), so the
decision procedure reads the bytes directly.

The total constructor `to-ascii` discharges at runtime through the
`Dec`/`decide` world and returns `Option`; the transparent
constructor `Ascii s w` takes the string and its witness.

The instance below is the container's own `<>` (string
concatenation, the transfer rule): the concatenation of ASCII
strings is ASCII (preserved), and concatenation is associative;
both checked sample-wise by the law layer.

import data/string
import algebra/semigroup


type Ascii = { s: String | Ascii s }

The total constructor (refinement types design: the total API).
to-ascii: String -> Option Ascii
to-ascii s = case decide (Ascii s) of
  Yes w -> Some s
  No _ -> None

named instance Semigroup_Ascii: Semigroup Ascii
  (<>) p q = (<>) p q

</details>

<details class="doc-synopsis" open><summary>Synopsis (1 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#v-to-ascii">to-ascii</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">to-ascii</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> ({ r: data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> | <span class="tok-constructor">Ascii</span> r }))</code></li></ul>
</details>

# Values

<article class="doc-entry" id="v-to-ascii">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">to-ascii</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> ({ r: data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> | <span class="tok-constructor">Ascii</span> r }))</code><span class="doc-sig-links"><a href="#v-to-ascii" title="Permalink">#</a><a href="/packages/stdlib/data/ascii/source/#L27" title="View source at line 27">Source</a></span></div>
<div class="doc-body">

The total constructor (refinement types design: the total API).

</div>
</article>

# Instances

Exported checked instances declared in this module. For law checking, see [rewrites and optimization](../reference/12-rewrites-and-optimization.md).

<ul class="doc-module-instances">
<li id="i-Semigroup_Ascii"><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> ({ r: data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> | <span class="tok-constructor">Ascii</span> r })</code> <span class="doc-inst-meta">Explicit · <code>data/ascii.Semigroup_Ascii</code></span></li>
</ul>
