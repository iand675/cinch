# prelude

The implicit, curated base surface available in every program. This facade re-exports selected defining modules; it is not the whole library.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> Implicitly in scope.</div><div class="doc-mod-bar-links"><a href="/packages/stdlib/prelude/source/">View source</a><a href="/packages/search/?q=%2Bprelude">Search module</a><a href="/reference-sources/prelude.cinch" download="prelude.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [algebra/arithmetic](algebra/arithmetic.md), [algebra/bits](algebra/bits.md), [data/bool](data/bool.md), [data/bytes](data/bytes.md), [data/char](data/char.md), [data/enum](data/enum.md), [data/from-list](data/from-list.md), [data/from-map](data/from-map.md), [data/int](data/int.md), [data/json](data/json.md), [data/list](data/list.md), [data/machine](data/machine.md), [data/map](data/map.md), [data/nat](data/nat.md), [data/option](data/option.md), [data/ordering](data/ordering.md), [data/producer](data/producer.md), [data/reflect](data/reflect.md), [data/result](data/result.md), [data/string](data/string.md), [data/symbol](data/symbol.md), [data/target](data/target.md), [effect/concurrent](effect/concurrent.md), [effect/io](effect/io.md), [effect/sequencing](effect/sequencing.md), [function/combinators](function/combinators.md), `prelude/generated`, [relation/eq](relation/eq.md), [relation/ord](relation/ord.md), [text/show](text/show.md).

<details class="doc-notes"><summary>Module notes</summary>

Prelude: the curated re-export facade (decision D107's export
machinery, D143's surface rule, D146's re-export forms).

The prelude is no longer one big module: every type, class and
function family lives in its scheme home (design/base-library.md:
`Category.*`, `Algebra.*`, `Relation.*`, `Data.*`, `Function.*`,
`Text.*`, `Effect.*`), and this module is the implicit base layer
every program sees. Its surface is EXACTLY the names the old
single-module prelude declared (the compatibility rule is absolute:
every program that checked before the split checks unchanged), by
`export module X` re-exports of the homes' own curated surfaces and
`export A.b` items for the `Text.Show` conversions. Curation
trimming is deliberately NOT done here; a trim proposal is a
separate step. Two additions are deliberate: `Data.Symbol`'s `intern` and
`sym-name` (interned symbols, primitive types specification section
9) extend the surface, since that specification puts both in the
prelude; and `Data.Reflect`'s reflection handles (`ModulePath`,
`Span` and the rest, with their views, and the `RuleSite` capability
with `current-module` and `current-span`), since the relational
metaprogramming specification (section 3.1) makes them built-in
types every `meta` declaration can name.

The negative space is real: a name this list does not name is
unreachable through `Prelude` (reach it with an explicit `import`
of its home). That covers the new base-library families
(Algebra.Group, Algebra.Semiring, Data.Set, Data.Hash,
Data.HashMap, Text.Show's class, Text.Codec) and every home's
private helpers.

`Prelude.Generated` is the WIT adapter vocabulary module: the
generated vocabulary types (WebAssembly and WASI specification
section 3) are declared there and re-exported here, so they stay
part of the implicit surface exactly as when they appended to the
old single module.

The operator table (decision D90's order) is inherited through these
exports from the defining homes. Only an operator's declaring module
may declare its fixity; this facade carries those facts without
redeclaring them (user direction, 2026-10-30).

import data/option
import data/result
import data/list
import data/enum
import data/ordering
import data/nat
import data/int
import data/char
import data/bool
import data/machine
import data/bytes
import data/map
import data/json
import data/string
import data/from-list
import data/from-map
import relation/eq
import relation/ord
import algebra/arithmetic
import algebra/bits
import function/combinators
import effect/sequencing
import effect/concurrent
import effect/io
import data/producer
import data/target
import text/show
import data/symbol
import data/reflect
import prelude/generated


Operator fixities are inherited from their defining modules, with
the exported bindings. The facade does not redeclare them.

export module data/option
export module data/result
export module data/list
export module data/enum
export module data/ordering
export module data/nat
export module data/int
export module data/char
export module data/bool
export module data/machine
export module data/bytes
export module data/map
export module data/json
export module data/string
export module data/from-list
export module data/from-map
export module relation/eq
export module relation/ord
export module algebra/arithmetic
export module algebra/bits
export module function/combinators
export module effect/sequencing
export module effect/concurrent
export module effect/io
export module data/producer
export module data/target
export module data/symbol
export module data/reflect
export module prelude/generated

The `Text.Show` surface is curated per name: the old surface's
formatting family, NOT the new `Show` class (that one is reached
with `import Text.Show`).
export char-string, nat-digits-into, pow10, nat-digit-count, nat-to-string, int-to-string

</details>

<details class="doc-synopsis"><summary>Synopsis (96 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-AVX2_256">AVX2_256</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">AVX2_256</strong></code></li><li><a class="syn-name" href="#t-AttrArg">AttrArg</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">AttrArg</strong></code></li><li><a class="syn-name" href="#t-CapAvailable">CapAvailable</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">CapAvailable</strong> <span class="tok-variable">t</span> <span class="tok-variable">w</span></code></li><li><a class="syn-name" href="#t-Config">Config</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Config</strong></code></li><li><a class="syn-name" href="#t-ConfigError">ConfigError</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">ConfigError</strong></code></li><li><a class="syn-name" href="#t-CoreBlockId">CoreBlockId</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">CoreBlockId</strong></code></li><li><a class="syn-name" href="#t-CoreExprId">CoreExprId</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">CoreExprId</strong></code></li><li><a class="syn-name" href="#t-CoreVarId">CoreVarId</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">CoreVarId</strong></code></li><li><a class="syn-name" href="#t-Down">Down</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Down</strong> <span class="tok-variable">a</span></code></li><li><a class="syn-name" href="#t-EightLanes">EightLanes</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">EightLanes</strong></code></li><li><a class="syn-name" href="#t-ExpId">ExpId</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">ExpId</strong></code></li><li><a class="syn-name" href="#t-ExprPattern">ExprPattern</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">ExprPattern</strong></code></li><li><a class="syn-name" href="#t-ExprTemplate">ExprTemplate</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">ExprTemplate</strong></code></li><li><a class="syn-name" href="#t-Json">Json</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Json</strong></code></li><li><a class="syn-name" href="#t-List">List</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">List</strong> <span class="tok-variable">a</span></code></li><li><a class="syn-name" href="#t-LoadError">LoadError</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">LoadError</strong></code></li><li><a class="syn-name" href="#t-Map">Map</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Map</strong> <span class="tok-variable">k</span> <span class="tok-variable">v</span></code></li><li><a class="syn-name" href="#t-MetaDyn">MetaDyn</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">MetaDyn</strong></code></li><li><a class="syn-name" href="#t-ModulePath">ModulePath</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">ModulePath</strong></code></li><li><a class="syn-name" href="#t-NEON64">NEON64</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">NEON64</strong></code></li><li><a class="syn-name" href="#t-Option">Option</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Option</strong> <span class="tok-variable">a</span></code></li><li><a class="syn-name" href="#t-Ordering">Ordering</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Ordering</strong></code></li><li><a class="syn-name" href="#t-Path">Path</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Path</strong></code></li><li><a class="syn-name" href="#t-Producer">Producer</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Producer</strong> <span class="tok-variable">s</span> <span class="tok-variable">a</span></code></li><li><a class="syn-name" href="#t-Request">Request</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Request</strong></code></li><li><a class="syn-name" href="#t-Result">Result</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Result</strong> <span class="tok-variable">e</span> <span class="tok-variable">a</span></code></li><li><a class="syn-name" href="#t-RuleSite">RuleSite</a><code class="syn-sig"><span class="tok-keyword">record</span> <strong class="doc-decl-name tok-constructor">RuleSite</strong></code></li><li><a class="syn-name" href="#t-ScalableShape">ScalableShape</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">ScalableShape</strong></code></li><li><a class="syn-name" href="#t-Scheme">Scheme</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Scheme</strong></code></li><li><a class="syn-name" href="#t-Span">Span</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Span</strong></code></li><li><a class="syn-name" href="#t-Step">Step</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Step</strong> <span class="tok-variable">s</span> <span class="tok-variable">a</span></code></li><li><a class="syn-name" href="#t-String">String</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">String</strong></code></li><li><a class="syn-name" href="#t-StringBuilder">StringBuilder</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">StringBuilder</strong></code></li><li><a class="syn-name" href="#t-StringSink">StringSink</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">StringSink</strong> (<span class="tok-variable">r</span> :: <span class="tok-constructor">Region</span>)</code></li><li><a class="syn-name" href="#t-TakeSt">TakeSt</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">TakeSt</strong> <span class="tok-variable">s</span></code></li><li><a class="syn-name" href="#t-TargetEndian">TargetEndian</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">TargetEndian</strong></code></li><li><a class="syn-name" href="#t-TypeExpr">TypeExpr</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">TypeExpr</strong></code></li><li><a class="syn-name" href="#t-TypeId">TypeId</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">TypeId</strong></code></li><li><a class="syn-name" href="#c-Add">Add</a><code class="syn-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Add</strong> <span class="tok-variable">a</span></code></li><li class="syn-sub"><a class="syn-name" href="#m-Add-op-2b">+</a><code class="syn-sig"><strong class="tok-variable">+</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Add" title="Add">Add</a> a) =&gt; (a -&gt; (a -&gt; a))</code></li><li><a class="syn-name" href="#c-Bits">Bits</a><code class="syn-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Bits</strong> <span class="tok-variable">a</span></code></li><li class="syn-sub"><a class="syn-name" href="#m-Bits-bit-and">bit-and</a><code class="syn-sig"><strong class="tok-variable">bit-and</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; (a -&gt; a))</code></li><li class="syn-sub"><a class="syn-name" href="#m-Bits-bit-or">bit-or</a><code class="syn-sig"><strong class="tok-variable">bit-or</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; (a -&gt; a))</code></li><li class="syn-sub"><a class="syn-name" href="#m-Bits-bit-xor">bit-xor</a><code class="syn-sig"><strong class="tok-variable">bit-xor</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; (a -&gt; a))</code></li><li class="syn-sub"><a class="syn-name" href="#m-Bits-bit-not">bit-not</a><code class="syn-sig"><strong class="tok-variable">bit-not</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; a)</code></li><li class="syn-sub"><a class="syn-name" href="#m-Bits-shift-left">shift-left</a><code class="syn-sig"><strong class="tok-variable">shift-left</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; a))</code></li><li class="syn-sub"><a class="syn-name" href="#m-Bits-shift-right">shift-right</a><code class="syn-sig"><strong class="tok-variable">shift-right</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; a))</code></li><li class="syn-sub"><a class="syn-name" href="#m-Bits-rotate-left">rotate-left</a><code class="syn-sig"><strong class="tok-variable">rotate-left</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; a))</code></li><li class="syn-sub"><a class="syn-name" href="#m-Bits-rotate-right">rotate-right</a><code class="syn-sig"><strong class="tok-variable">rotate-right</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; a))</code></li><li class="syn-sub"><a class="syn-name" href="#m-Bits-test-bit">test-bit</a><code class="syn-sig"><strong class="tok-variable">test-bit</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code></li><li class="syn-sub"><a class="syn-name" href="#m-Bits-set-bit">set-bit</a><code class="syn-sig"><strong class="tok-variable">set-bit</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; a))</code></li><li class="syn-sub"><a class="syn-name" href="#m-Bits-clear-bit">clear-bit</a><code class="syn-sig"><strong class="tok-variable">clear-bit</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; a))</code></li><li class="syn-sub"><a class="syn-name" href="#m-Bits-complement-bit">complement-bit</a><code class="syn-sig"><strong class="tok-variable">complement-bit</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; a))</code></li><li class="syn-sub"><a class="syn-name" href="#m-Bits-count-ones">count-ones</a><code class="syn-sig"><strong class="tok-variable">count-ones</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a>)</code></li><li class="syn-sub"><a class="syn-name" href="#m-Bits-leading-zeros">leading-zeros</a><code class="syn-sig"><strong class="tok-variable">leading-zeros</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a>)</code></li><li class="syn-sub"><a class="syn-name" href="#m-Bits-trailing-zeros">trailing-zeros</a><code class="syn-sig"><strong class="tok-variable">trailing-zeros</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a>)</code></li><li><a class="syn-name" href="#c-DirectSequencing">DirectSequencing</a><code class="syn-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">DirectSequencing</strong></code></li><li class="syn-sub"><a class="syn-name" href="#m-DirectSequencing-pure">pure</a><code class="syn-sig"><strong class="tok-variable">pure</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: effect/sequencing.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/sequencing/#c-DirectSequencing" title="DirectSequencing">DirectSequencing</a>) =&gt; (a -&gt; a)</code></li><li class="syn-sub"><a class="syn-name" href="#m-DirectSequencing-bind">bind</a><code class="syn-sig"><strong class="tok-variable">bind</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (ef: <span class="tok-constructor">Row</span>). (dict: effect/sequencing.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/sequencing/#c-DirectSequencing" title="DirectSequencing">DirectSequencing</a>) =&gt; (a -&gt; ((a -&gt; [..ef] b) -&gt; [..ef] b))</code></li><li><a class="syn-name" href="#c-Div">Div</a><code class="syn-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Div</strong> <span class="tok-variable">a</span></code></li><li class="syn-sub"><a class="syn-name" href="#m-Div-op-2f">/</a><code class="syn-sig"><strong class="tok-variable">/</strong> :: forall a. (dict: algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Div" title="Div">Div</a> a) =&gt; (a -&gt; ({ r: a | <span class="tok-constructor">NonZero</span> r } -&gt; a))</code></li><li><a class="syn-name" href="#c-Enum">Enum</a><code class="syn-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Enum</strong> <span class="tok-variable">a</span></code></li><li class="syn-sub"><a class="syn-name" href="#m-Enum-succ">succ</a><code class="syn-sig"><strong class="tok-variable">succ</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: data/enum.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/enum/#c-Enum" title="Enum">Enum</a> a) =&gt; (a -&gt; a)</code></li><li class="syn-sub"><a class="syn-name" href="#m-Enum-pred">pred</a><code class="syn-sig"><strong class="tok-variable">pred</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: data/enum.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/enum/#c-Enum" title="Enum">Enum</a> a) =&gt; (a -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a))</code></li><li class="syn-sub"><a class="syn-name" href="#m-Enum-to-enum">to-enum</a><code class="syn-sig"><strong class="tok-variable">to-enum</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: data/enum.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/enum/#c-Enum" title="Enum">Enum</a> a) =&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a))</code></li><li class="syn-sub"><a class="syn-name" href="#m-Enum-from-enum">from-enum</a><code class="syn-sig"><strong class="tok-variable">from-enum</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: data/enum.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/enum/#c-Enum" title="Enum">Enum</a> a) =&gt; (a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a>)</code></li><li><a class="syn-name" href="#c-Eq">Eq</a><code class="syn-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Eq</strong> <span class="tok-variable">a</span></code></li><li class="syn-sub"><a class="syn-name" href="#m-Eq-op-3d3d">==</a><code class="syn-sig"><strong class="tok-variable">==</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> a) =&gt; (a -&gt; (a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code></li><li class="syn-sub"><a class="syn-name" href="#m-Eq-op-2f3d">/=</a><code class="syn-sig"><strong class="tok-variable">/=</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> a) =&gt; (a -&gt; (a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code></li><li><a class="syn-name" href="#c-FromList">FromList</a><code class="syn-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">FromList</strong> <span class="tok-variable">c</span> <span class="tok-variable">e</span></code></li><li class="syn-sub"><a class="syn-name" href="#m-FromList-from-list">from-list</a><code class="syn-sig"><strong class="tok-variable">from-list</strong> :: forall (c: <span class="tok-constructor">Type</span>) (e: <span class="tok-constructor">Type</span>). (dict: data/from-list.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/from-list/#c-FromList" title="FromList">FromList</a> c e) =&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> e) -&gt; c)</code></li><li><a class="syn-name" href="#c-FromMap">FromMap</a><code class="syn-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">FromMap</strong> <span class="tok-variable">m</span> <span class="tok-variable">k</span> <span class="tok-variable">v</span></code></li><li class="syn-sub"><a class="syn-name" href="#m-FromMap-from-map">from-map</a><code class="syn-sig"><strong class="tok-variable">from-map</strong> :: forall (m: <span class="tok-constructor">Type</span>) (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). (dict: data/from-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/from-map/#c-FromMap" title="FromMap">FromMap</a> m k v) =&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (k, v)) -&gt; m)</code></li><li><a class="syn-name" href="#c-Mul">Mul</a><code class="syn-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Mul</strong> <span class="tok-variable">a</span></code></li><li class="syn-sub"><a class="syn-name" href="#m-Mul-op-2a">*</a><code class="syn-sig"><strong class="tok-variable">*</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Mul" title="Mul">Mul</a> a) =&gt; (a -&gt; (a -&gt; a))</code></li><li><a class="syn-name" href="#c-Neg">Neg</a><code class="syn-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Neg</strong> <span class="tok-variable">a</span></code></li><li class="syn-sub"><a class="syn-name" href="#m-Neg-negate">negate</a><code class="syn-sig"><strong class="tok-variable">negate</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Neg" title="Neg">Neg</a> a) =&gt; (a -&gt; a)</code></li><li><a class="syn-name" href="#c-OptionSequencing">OptionSequencing</a><code class="syn-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">OptionSequencing</strong></code></li><li class="syn-sub"><a class="syn-name" href="#m-OptionSequencing-pure">pure</a><code class="syn-sig"><strong class="tok-variable">pure</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: effect/sequencing.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/sequencing/#c-OptionSequencing" title="OptionSequencing">OptionSequencing</a>) =&gt; (a -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a))</code></li><li class="syn-sub"><a class="syn-name" href="#m-OptionSequencing-bind">bind</a><code class="syn-sig"><strong class="tok-variable">bind</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (ef: <span class="tok-constructor">Row</span>). (dict: effect/sequencing.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/sequencing/#c-OptionSequencing" title="OptionSequencing">OptionSequencing</a>) =&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a) -&gt; ((a -&gt; [..ef] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> b)) -&gt; [..ef] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> b)))</code></li><li><a class="syn-name" href="#c-Ord">Ord</a><code class="syn-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Ord</strong> <span class="tok-variable">a</span></code></li><li class="syn-sub"><a class="syn-name" href="#m-Ord-op-3c">&lt;</a><code class="syn-sig"><strong class="tok-variable">&lt;</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; (a -&gt; (a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code></li><li class="syn-sub"><a class="syn-name" href="#m-Ord-op-3c3d">&lt;=</a><code class="syn-sig"><strong class="tok-variable">&lt;=</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; (a -&gt; (a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code></li><li class="syn-sub"><a class="syn-name" href="#m-Ord-op-3e">&gt;</a><code class="syn-sig"><strong class="tok-variable">&gt;</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; (a -&gt; (a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code></li><li class="syn-sub"><a class="syn-name" href="#m-Ord-op-3e3d">&gt;=</a><code class="syn-sig"><strong class="tok-variable">&gt;=</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; (a -&gt; (a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code></li><li><a class="syn-name" href="#c-Rem">Rem</a><code class="syn-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Rem</strong> <span class="tok-variable">a</span></code></li><li class="syn-sub"><a class="syn-name" href="#m-Rem-op-25">%</a><code class="syn-sig"><strong class="tok-variable">%</strong> :: forall a. (dict: algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Rem" title="Rem">Rem</a> a) =&gt; (a -&gt; ({ r: a | <span class="tok-constructor">NonZero</span> r } -&gt; a))</code></li><li><a class="syn-name" href="#c-ResultSequencing">ResultSequencing</a><code class="syn-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">ResultSequencing</strong> <span class="tok-variable">e</span></code></li><li class="syn-sub"><a class="syn-name" href="#m-ResultSequencing-pure">pure</a><code class="syn-sig"><strong class="tok-variable">pure</strong> :: forall (e: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (dict: effect/sequencing.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/sequencing/#c-ResultSequencing" title="ResultSequencing">ResultSequencing</a> e) =&gt; (a -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e) a))</code></li><li class="syn-sub"><a class="syn-name" href="#m-ResultSequencing-bind">bind</a><code class="syn-sig"><strong class="tok-variable">bind</strong> :: forall (e: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (ef: <span class="tok-constructor">Row</span>). (dict: effect/sequencing.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/sequencing/#c-ResultSequencing" title="ResultSequencing">ResultSequencing</a> e) =&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e a) -&gt; ((a -&gt; [..ef] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e b)) -&gt; [..ef] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e b)))</code></li><li><a class="syn-name" href="#c-Sub">Sub</a><code class="syn-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Sub</strong> <span class="tok-variable">a</span></code></li><li class="syn-sub"><a class="syn-name" href="#m-Sub--">-</a><code class="syn-sig"><strong class="tok-variable">-</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Sub" title="Sub">Sub</a> a) =&gt; (a -&gt; (a -&gt; a))</code></li><li><a class="syn-name" href="#c-SumProofs">SumProofs</a><code class="syn-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">SumProofs</strong></code></li><li class="syn-sub"><a class="syn-name" href="#m-SumProofs-scalar-to-simd">scalar-to-simd</a><code class="syn-sig"><strong class="tok-variable">scalar-to-simd</strong> :: forall t w (n: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) region. (dict: data/target.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/target/#c-SumProofs" title="SumProofs">SumProofs</a>) =&gt; ((vectors: data/target.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/target/#c-VecU32Target" title="VecU32Target">VecU32Target</a> t w) -&gt; ((xs: <a class="doc-type-link tok-constructor" href="/reference/10-ownership-and-memory/" title="Ref">Ref</a> region <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/mutable/internal/vec/#t-Vec" title="Vec">Vec</a> n <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a>) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> (data/producer.scalar-sum-wrap32 @(<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) @(region) @1((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>, n)) @4(region) xs) (data/target.simd-sum-wrap32 @(t) @(w) @(<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) @(region) @1((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>, n)) @4(region) vectors xs)))</code></li><li><a class="syn-name" href="#c-VecU32Target">VecU32Target</a><code class="syn-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">VecU32Target</strong> <span class="tok-variable">t</span> <span class="tok-variable">w</span></code></li><li class="syn-sub"><a class="syn-name" href="#m-VecU32Target-positive-width">positive-width</a><code class="syn-sig"><strong class="tok-variable">positive-width</strong> :: forall (t: <span class="tok-constructor">Type</span>) (w: <span class="tok-constructor">Type</span>). (dict: data/target.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/target/#c-VecU32Target" title="VecU32Target">VecU32Target</a> t w) =&gt; (<a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)</code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-AVX2_256">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">AVX2_256</strong></code><span class="doc-sig-links"><a href="#t-AVX2_256" title="Permalink">#</a><a href="/packages/stdlib/data/target/source/#L46" title="View source at line 46">Source</a></span></div>
<div class="doc-body">

Target profiles and vector shapes as marker types: the platform
chapter's `Target` kind and the compile-time lane width are
represented as types in the bootstrap (decision D58).

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-AVX2_256Tag"><code><strong class="tok-constructor">AVX2_256Tag</strong> :: data/target.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/target/#t-AVX2_256" title="AVX2_256">AVX2_256</a></code></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-AttrArg">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">AttrArg</strong></code><span class="doc-sig-links"><a href="#t-AttrArg" title="Permalink">#</a><a href="/packages/stdlib/data/reflect/source/#L71" title="View source at line 71">Source</a></span></div>
<div class="doc-body">

An attribute argument, held as the canonical text of the relational
value it carries.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-AttrArg"><code><strong class="tok-constructor">AttrArg</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-AttrArg" title="AttrArg">AttrArg</a>)</code></li></ul></div>
<details class="doc-instances"><summary>Instances (2)</summary><ul><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-AttrArg" title="AttrArg">AttrArg</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-AttrArg" title="AttrArg">AttrArg</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="t-CapAvailable">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">CapAvailable</strong> <span class="tok-variable">t</span> <span class="tok-variable">w</span></code><span class="doc-sig-links"><a href="#t-CapAvailable" title="Permalink">#</a><a href="/packages/stdlib/data/target/source/#L68" title="View source at line 68">Source</a></span></div>
<div class="doc-body">

Operational evidence that a capability is valid in the current
validity scope (platform section 2): the lexical region and thread
supplying it. A rewrite's `require` clause names it.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Available"><code><strong class="tok-constructor">Available</strong> :: forall t w. (data/target.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/target/#c-VecU32Target" title="VecU32Target">VecU32Target</a> t w -&gt; data/target.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/target/#t-CapAvailable" title="CapAvailable">CapAvailable</a> t w)</code></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-Config">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Config</strong></code><span class="doc-sig-links"><a href="#t-Config" title="Permalink">#</a><a href="/packages/stdlib/effect/io/source/#L33" title="View source at line 33">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Config"><code><strong class="tok-constructor">Config</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; effect/io.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/io/#t-Config" title="Config">Config</a>)</code></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-ConfigError">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">ConfigError</strong></code><span class="doc-sig-links"><a href="#t-ConfigError" title="Permalink">#</a><a href="/packages/stdlib/effect/io/source/#L29" title="View source at line 29">Source</a></span></div>
<div class="doc-body">

The worked vocabulary of the sequencing chapter's `loadConfig`
sketch (runtime capabilities, effects and sequencing
specification), provided over the filesystem like Effect.Fs's
operations. A `Path` (Data.Path) names bytes to read;
`read-config-bytes` performs the read under the `[IO r]`
capability and reports a missing or unreadable file as a
`ConfigError`. `parse-config` is pure over the read bytes: the
bootstrap's config document is the payload, and an empty
document is not a config.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-BadConfig"><code><strong class="tok-constructor">BadConfig</strong> :: effect/io.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/io/#t-ConfigError" title="ConfigError">ConfigError</a></code></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-CoreBlockId">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">CoreBlockId</strong></code><span class="doc-sig-links"><a href="#t-CoreBlockId" title="Permalink">#</a><a href="/packages/stdlib/data/reflect/source/#L82" title="View source at line 82">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Constructors</h4><ul><li id="k-CoreBlockId"><code><strong class="tok-constructor">CoreBlockId</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-CoreBlockId" title="CoreBlockId">CoreBlockId</a>)</code></li></ul></div>
<details class="doc-instances"><summary>Instances (2)</summary><ul><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-CoreBlockId" title="CoreBlockId">CoreBlockId</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-CoreBlockId" title="CoreBlockId">CoreBlockId</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="t-CoreExprId">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">CoreExprId</strong></code><span class="doc-sig-links"><a href="#t-CoreExprId" title="Permalink">#</a><a href="/packages/stdlib/data/reflect/source/#L75" title="View source at line 75">Source</a></span></div>
<div class="doc-body">

Core IR expression, variable and block identifiers.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-CoreExprId"><code><strong class="tok-constructor">CoreExprId</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-CoreExprId" title="CoreExprId">CoreExprId</a>)</code></li></ul></div>
<details class="doc-instances"><summary>Instances (2)</summary><ul><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-CoreExprId" title="CoreExprId">CoreExprId</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-CoreExprId" title="CoreExprId">CoreExprId</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="t-CoreVarId">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">CoreVarId</strong></code><span class="doc-sig-links"><a href="#t-CoreVarId" title="Permalink">#</a><a href="/packages/stdlib/data/reflect/source/#L79" title="View source at line 79">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Constructors</h4><ul><li id="k-CoreVarId"><code><strong class="tok-constructor">CoreVarId</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-CoreVarId" title="CoreVarId">CoreVarId</a>)</code></li></ul></div>
<details class="doc-instances"><summary>Instances (2)</summary><ul><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-CoreVarId" title="CoreVarId">CoreVarId</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-CoreVarId" title="CoreVarId">CoreVarId</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="t-Down">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Down</strong> <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#t-Down" title="Permalink">#</a><a href="/packages/stdlib/relation/ord/source/#L45" title="View source at line 45">Source</a></span></div>
<div class="doc-body">

The order-reversing newtype: `Down x` is `x` with the order
swapped, so `comparing (\p -> Down (key p))` sorts by `key`
descending. Equality is unaffected by the flip (only the four
ordering methods reverse).

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Down"><code><strong class="tok-constructor">Down</strong> :: forall a. (a -&gt; relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#t-Down" title="Down">Down</a> a)</code></li></ul></div>
<details class="doc-instances"><summary>Instances (2)</summary><ul><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> (relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#t-Down" title="Down">Down</a> a)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/relation/ord/#instances">relation/ord</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> (relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#t-Down" title="Down">Down</a> a)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/relation/ord/#instances">relation/ord</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="t-EightLanes">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">EightLanes</strong></code><span class="doc-sig-links"><a href="#t-EightLanes" title="Permalink">#</a><a href="/packages/stdlib/data/target/source/#L55" title="View source at line 55">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Constructors</h4><ul><li id="k-EightLanesTag"><code><strong class="tok-constructor">EightLanesTag</strong> :: data/target.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/target/#t-EightLanes" title="EightLanes">EightLanes</a></code></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-ExpId">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">ExpId</strong></code><span class="doc-sig-links"><a href="#t-ExpId" title="Permalink">#</a><a href="/packages/stdlib/data/reflect/source/#L66" title="View source at line 66">Source</a></span></div>
<div class="doc-body">

A checked expression's identifier.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-ExpId"><code><strong class="tok-constructor">ExpId</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ExpId" title="ExpId">ExpId</a>)</code></li></ul></div>
<details class="doc-instances"><summary>Instances (2)</summary><ul><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ExpId" title="ExpId">ExpId</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ExpId" title="ExpId">ExpId</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="t-ExprPattern">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">ExprPattern</strong></code><span class="doc-sig-links"><a href="#t-ExprPattern" title="Permalink">#</a><a href="/packages/stdlib/data/reflect/source/#L89" title="View source at line 89">Source</a></span></div>
<div class="doc-body">

The two sides of a kernel-checked lemma's equation, as `meta/lemmas`
reflects them: the left side as the pattern a rewrite matches and the
right side as the template it rewrites to. Each holds the lemma's
symbol; the compiler reads the side's term from the lemma itself, so a
side can only be one a checked proof states.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-ExprPattern"><code><strong class="tok-constructor">ExprPattern</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ExprPattern" title="ExprPattern">ExprPattern</a>)</code></li></ul></div>
<details class="doc-instances"><summary>Instances (2)</summary><ul><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ExprPattern" title="ExprPattern">ExprPattern</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ExprPattern" title="ExprPattern">ExprPattern</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="t-ExprTemplate">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">ExprTemplate</strong></code><span class="doc-sig-links"><a href="#t-ExprTemplate" title="Permalink">#</a><a href="/packages/stdlib/data/reflect/source/#L93" title="View source at line 93">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Constructors</h4><ul><li id="k-ExprTemplate"><code><strong class="tok-constructor">ExprTemplate</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ExprTemplate" title="ExprTemplate">ExprTemplate</a>)</code></li></ul></div>
<details class="doc-instances"><summary>Instances (2)</summary><ul><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ExprTemplate" title="ExprTemplate">ExprTemplate</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ExprTemplate" title="ExprTemplate">ExprTemplate</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="t-Json">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Json</strong></code><span class="doc-sig-links"><a href="#t-Json" title="Permalink">#</a><a href="/packages/stdlib/data/json/source/#L22" title="View source at line 22">Source</a></span></div>
<div class="doc-body">

The `Json`-shaped value a file converter binds for a JSON file with
no declared type (surface grammar local amendments section 11); with
a declared record type the converter decodes into it instead. An
array is a cons spine (`JArr item tail`, ended by `JArrEnd`) and an
object entry is `JObj key value tail` (ended by `JObjEnd`): the
positivity discipline allows only direct recursive occurrences, so
the payloads stay inside the family.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-JNull"><code><strong class="tok-constructor">JNull</strong> :: data/json.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/json/" title="Json">Json</a></code></li><li id="k-JBool"><code><strong class="tok-constructor">JBool</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> -&gt; data/json.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/json/" title="Json">Json</a>)</code></li><li id="k-JNum"><code><strong class="tok-constructor">JNum</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> -&gt; data/json.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/json/" title="Json">Json</a>)</code></li><li id="k-JFloat"><code><strong class="tok-constructor">JFloat</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="F64">F64</a> -&gt; data/json.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/json/" title="Json">Json</a>)</code></li><li id="k-JStr"><code><strong class="tok-constructor">JStr</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; data/json.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/json/" title="Json">Json</a>)</code></li><li id="k-JArr"><code><strong class="tok-constructor">JArr</strong> :: (data/json.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/json/" title="Json">Json</a> -&gt; (data/json.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/json/" title="Json">Json</a> -&gt; data/json.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/json/" title="Json">Json</a>))</code></li><li id="k-JObj"><code><strong class="tok-constructor">JObj</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (data/json.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/json/" title="Json">Json</a> -&gt; (data/json.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/json/" title="Json">Json</a> -&gt; data/json.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/json/" title="Json">Json</a>)))</code></li><li id="k-JArrEnd"><code><strong class="tok-constructor">JArrEnd</strong> :: data/json.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/json/" title="Json">Json</a></code></li><li id="k-JObjEnd"><code><strong class="tok-constructor">JObjEnd</strong> :: data/json.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/json/" title="Json">Json</a></code></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-List">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">List</strong> <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#t-List" title="Permalink">#</a><a href="/packages/stdlib/data/core/source/#L25" title="View source at line 25">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Nil"><code><strong class="tok-constructor">Nil</strong> :: forall a. data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a</code></li><li id="k-Cons"><code><strong class="tok-constructor">Cons</strong> :: forall a. (a -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a -&gt; data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a))</code></li></ul></div>
<details class="doc-instances"><summary>Instances (12)</summary><ul><li><code>category/alternative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/alternative/#c-Alternative" title="Alternative">Alternative</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/list/#instances">data/list</a></span></li><li><code>category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/list/#instances">data/list</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/list/#instances">data/list</a></span></li><li><code>category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/list/#instances">data/list</a></span></li><li><code>data/from-list.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/from-list/#c-FromList" title="FromList">FromList</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> e) e</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/list/#instances">data/list</a></span></li><li><code>category/functor.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/functor/#c-Functor" title="Functor">Functor</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/list/#instances">data/list</a></span></li><li><code>category/monad.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/monad/#c-Monad" title="Monad">Monad</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/list/#instances">data/list</a></span></li><li><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> t)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/list/#instances">data/list</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/list/#instances">data/list</a></span></li><li><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> t)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/list/#instances">data/list</a></span></li><li><code>category/traversable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/traversable/#c-Traversable" title="Traversable">Traversable</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/list/#instances">data/list</a></span></li><li><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> ({ r: data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> | <span class="tok-constructor">Ordered</span> r })</code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/sorted/#instances">data/sorted</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="t-LoadError">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">LoadError</strong></code><span class="doc-sig-links"><a href="#t-LoadError" title="Permalink">#</a><a href="/packages/stdlib/effect/concurrent/source/#L42" title="View source at line 42">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Constructors</h4><ul><li id="k-LoadError"><code><strong class="tok-constructor">LoadError</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; effect/concurrent.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/#t-LoadError" title="LoadError">LoadError</a>)</code></li></ul></div>
<details class="doc-instances"><summary>Instances (1)</summary><ul><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> effect/concurrent.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/#t-LoadError" title="LoadError">LoadError</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/effect/concurrent/#instances">effect/concurrent</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="t-Map">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Map</strong> <span class="tok-variable">k</span> <span class="tok-variable">v</span></code><span class="doc-sig-links"><a href="#t-Map" title="Permalink">#</a><a href="/packages/stdlib/data/map/source/#L25" title="View source at line 25">Source</a></span></div>
<div class="doc-body">

The ordered map: an unbalanced binary search tree over `Ord k`
(decision D105). `map-insert` keeps the left subtree strictly
smaller and the right strictly greater, so a repeated key replaces
the stored value in place.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Tip"><code><strong class="tok-constructor">Tip</strong> :: forall k v. data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v</code></li><li id="k-Bin"><code><strong class="tok-constructor">Bin</strong> :: forall k v. (k -&gt; (v -&gt; (data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v -&gt; (data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v -&gt; data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k v))))</code></li></ul></div>
<details class="doc-instances"><summary>Instances (1)</summary><ul><li><code>data/from-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/from-map/#c-FromMap" title="FromMap">FromMap</a> ((data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k) v) k v</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/map/#instances">data/map</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="t-MetaDyn">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">MetaDyn</strong></code><span class="doc-sig-links"><a href="#t-MetaDyn" title="Permalink">#</a><a href="/packages/stdlib/data/reflect/source/#L99" title="View source at line 99">Source</a></span></div>
<div class="doc-body">

The value of a column whose type the relational vocabulary leaves open
(`MetaDyn`: a wrapper's static meta, a rewrite rule's side conditions
and target, a derive request's options). A rule writes one with the
constructor of the value's kind, and reads one by matching on it.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-DynUnit"><code><strong class="tok-constructor">DynUnit</strong> :: data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-MetaDyn" title="MetaDyn">MetaDyn</a></code></li><li id="k-DynBool"><code><strong class="tok-constructor">DynBool</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-MetaDyn" title="MetaDyn">MetaDyn</a>)</code></li><li id="k-DynInt"><code><strong class="tok-constructor">DynInt</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-MetaDyn" title="MetaDyn">MetaDyn</a>)</code></li><li id="k-DynNat"><code><strong class="tok-constructor">DynNat</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-MetaDyn" title="MetaDyn">MetaDyn</a>)</code></li><li id="k-DynString"><code><strong class="tok-constructor">DynString</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-MetaDyn" title="MetaDyn">MetaDyn</a>)</code></li><li id="k-DynSymbol"><code><strong class="tok-constructor">DynSymbol</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/symbol/" title="Symbol">Symbol</a> -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-MetaDyn" title="MetaDyn">MetaDyn</a>)</code></li><li id="k-DynBytes"><code><strong class="tok-constructor">DynBytes</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-MetaDyn" title="MetaDyn">MetaDyn</a>)</code></li><li id="k-DynList"><code><strong class="tok-constructor">DynList</strong> :: (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-MetaDyn" title="MetaDyn">MetaDyn</a> -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-MetaDyn" title="MetaDyn">MetaDyn</a>)</code></li><li id="k-DynRecord"><code><strong class="tok-constructor">DynRecord</strong> :: (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>, data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-MetaDyn" title="MetaDyn">MetaDyn</a>) -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-MetaDyn" title="MetaDyn">MetaDyn</a>)</code></li></ul></div>
<details class="doc-instances"><summary>Instances (1)</summary><ul><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-MetaDyn" title="MetaDyn">MetaDyn</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="t-ModulePath">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">ModulePath</strong></code><span class="doc-sig-links"><a href="#t-ModulePath" title="Permalink">#</a><a href="/packages/stdlib/data/reflect/source/#L42" title="View source at line 42">Source</a></span></div>
<div class="doc-body">

A module path such as `app/main`.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-ModulePath"><code><strong class="tok-constructor">ModulePath</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ModulePath" title="ModulePath">ModulePath</a>)</code></li></ul></div>
<details class="doc-instances"><summary>Instances (2)</summary><ul><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ModulePath" title="ModulePath">ModulePath</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ModulePath" title="ModulePath">ModulePath</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="t-NEON64">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">NEON64</strong></code><span class="doc-sig-links"><a href="#t-NEON64" title="Permalink">#</a><a href="/packages/stdlib/data/target/source/#L49" title="View source at line 49">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Constructors</h4><ul><li id="k-NEON64Tag"><code><strong class="tok-constructor">NEON64Tag</strong> :: data/target.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/target/#t-NEON64" title="NEON64">NEON64</a></code></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-Option">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Option</strong> <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#t-Option" title="Permalink">#</a><a href="/packages/stdlib/data/core/source/#L29" title="View source at line 29">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Constructors</h4><ul><li id="k-None"><code><strong class="tok-constructor">None</strong> :: forall a. data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a</code></li><li id="k-Some"><code><strong class="tok-constructor">Some</strong> :: forall a. (a -&gt; data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)</code></li></ul></div>
<details class="doc-instances"><summary>Instances (10)</summary><ul><li><code>category/alternative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/alternative/#c-Alternative" title="Alternative">Alternative</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/option/#instances">data/option</a></span></li><li><code>category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/option/#instances">data/option</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/option/#instances">data/option</a></span></li><li><code>category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/option/#instances">data/option</a></span></li><li><code>category/functor.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/functor/#c-Functor" title="Functor">Functor</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/option/#instances">data/option</a></span></li><li><code>category/monad.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/monad/#c-Monad" title="Monad">Monad</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/option/#instances">data/option</a></span></li><li><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> t)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/option/#instances">data/option</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/option/#instances">data/option</a></span></li><li><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> t)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/option/#instances">data/option</a></span></li><li><code>category/traversable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/traversable/#c-Traversable" title="Traversable">Traversable</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/option/#instances">data/option</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="t-Ordering">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Ordering</strong></code><span class="doc-sig-links"><a href="#t-Ordering" title="Permalink">#</a><a href="/packages/stdlib/data/ordering/source/#L12" title="View source at line 12">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Constructors</h4><ul><li id="k-LT"><code><strong class="tok-constructor">LT</strong> :: data/ordering.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/ordering/" title="Ordering">Ordering</a></code></li><li id="k-EQ"><code><strong class="tok-constructor">EQ</strong> :: data/ordering.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/ordering/" title="Ordering">Ordering</a></code></li><li id="k-GT"><code><strong class="tok-constructor">GT</strong> :: data/ordering.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/ordering/" title="Ordering">Ordering</a></code></li></ul></div>
<details class="doc-instances"><summary>Instances (3)</summary><ul><li><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> data/ordering.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/ordering/" title="Ordering">Ordering</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/ordering/#instances">data/ordering</a></span></li><li><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> data/ordering.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/ordering/" title="Ordering">Ordering</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/ordering/#instances">data/ordering</a></span></li><li><code>text/show.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/show/#c-Show" title="Show">Show</a> data/ordering.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/ordering/" title="Ordering">Ordering</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/text/show/#instances">text/show</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="t-Path">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Path</strong></code><span class="doc-sig-links"><a href="#t-Path" title="Permalink">#</a><a href="/packages/stdlib/data/path/source/#L47" title="View source at line 47">Source</a></span></div>
<div class="doc-body">

The path text (POSIX; UTF-8 at the boundary).

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Path"><code><strong class="tok-constructor">Path</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; data/path.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/path/" title="Path">Path</a>)</code></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-Producer">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Producer</strong> <span class="tok-variable">s</span> <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#t-Producer" title="Permalink">#</a><a href="/packages/stdlib/data/producer/source/#L22" title="View source at line 22">Source</a></span></div>
<div class="doc-body">

A producer: a state with its step function.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Producer"><code><strong class="tok-constructor">Producer</strong> :: forall s a. ((s -&gt; data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-Step" title="Step">Step</a> s a) -&gt; (s -&gt; data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-Producer" title="Producer">Producer</a> s a))</code></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-Request">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Request</strong></code><span class="doc-sig-links"><a href="#t-Request" title="Permalink">#</a><a href="/packages/stdlib/effect/concurrent/source/#L38" title="View source at line 38">Source</a></span></div>
<div class="doc-body">

Structured concurrency (concurrency specification, section 2): the
worked vocabulary of the spec's `loadPair` sketch. A `Request` names
bytes to read from the runtime's input source; `fetch` performs the
read under `[IO r]` and reports a short read as a
`LoadError`. `withScope`, `spawn`, `joinAllOrCancel` and the `IO r`
operations (`ioWrite`, `ioRead`, `ioSleep`, `pollCancel`) are builtin
values with compiler-known schemes, never foreign
imports.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Request"><code><strong class="tok-constructor">Request</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; effect/concurrent.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/#t-Request" title="Request">Request</a>)</code></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-Result">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Result</strong> <span class="tok-variable">e</span> <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#t-Result" title="Permalink">#</a><a href="/packages/stdlib/data/core/source/#L36" title="View source at line 36">Source</a></span></div>
<div class="doc-body">

`Result` is here for the same reason: `Data.Result`'s
`partition-results` and `results` consume a `List`, and it too is
checked before `Data.List`.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Err"><code><strong class="tok-constructor">Err</strong> :: forall e a. (e -&gt; data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e a)</code></li><li id="k-Ok"><code><strong class="tok-constructor">Ok</strong> :: forall e a. (a -&gt; data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e a)</code></li></ul></div>
<details class="doc-instances"><summary>Instances (5)</summary><ul><li><code>category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/result/#instances">data/result</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e) a)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/result/#instances">data/result</a></span></li><li><code>category/functor.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/functor/#c-Functor" title="Functor">Functor</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/result/#instances">data/result</a></span></li><li><code>category/monad.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/monad/#c-Monad" title="Monad">Monad</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/result/#instances">data/result</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e) a)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/result/#instances">data/result</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="t-RuleSite">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">record</span> <strong class="doc-decl-name tok-constructor">RuleSite</strong></code><span class="doc-sig-links"><a href="#t-RuleSite" title="Permalink">#</a><a href="/packages/stdlib/data/reflect/source/#L116" title="View source at line 116">Source</a></span></div>
<div class="doc-body">

Where a rule's code runs: the module that declares the rule, and the
span of the subterm being evaluated (for `insert T (decl/here d)`, the
builder call). The compiler supplies it with `with` around each piece
of a rule body that runs as Cinch code; a helper that needs it states
`(site: RuleSite) =>`.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-RuleSite"><code><strong class="tok-constructor">RuleSite</strong> :: (data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ModulePath" title="ModulePath">ModulePath</a> -&gt; (data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-Span" title="Span">Span</a> -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-RuleSite" title="RuleSite">RuleSite</a>))</code></li></ul></div>
<div class="doc-children"><h4>Fields</h4><ul><li><code>module</code></li><li><code>span</code></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-ScalableShape">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">ScalableShape</strong></code><span class="doc-sig-links"><a href="#t-ScalableShape" title="Permalink">#</a><a href="/packages/stdlib/data/target/source/#L52" title="View source at line 52">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Constructors</h4><ul><li id="k-ScalableShapeTag"><code><strong class="tok-constructor">ScalableShapeTag</strong> :: data/target.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/target/#t-ScalableShape" title="ScalableShape">ScalableShape</a></code></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-Scheme">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Scheme</strong></code><span class="doc-sig-links"><a href="#t-Scheme" title="Permalink">#</a><a href="/packages/stdlib/data/reflect/source/#L58" title="View source at line 58">Source</a></span></div>
<div class="doc-body">

A rendered type scheme.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Scheme"><code><strong class="tok-constructor">Scheme</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-Scheme" title="Scheme">Scheme</a>)</code></li></ul></div>
<details class="doc-instances"><summary>Instances (2)</summary><ul><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-Scheme" title="Scheme">Scheme</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-Scheme" title="Scheme">Scheme</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="t-Span">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Span</strong></code><span class="doc-sig-links"><a href="#t-Span" title="Permalink">#</a><a href="/packages/stdlib/data/reflect/source/#L62" title="View source at line 62">Source</a></span></div>
<div class="doc-body">

A source position: line, then column.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Span"><code><strong class="tok-constructor">Span</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-Span" title="Span">Span</a>))</code></li></ul></div>
<details class="doc-instances"><summary>Instances (3)</summary><ul><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-Span" title="Span">Span</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-Span" title="Span">Span</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>meta/compiler.<a class="doc-type-link tok-constructor" href="/packages/stdlib/meta/compiler/#c-FlowStep" title="FlowStep">FlowStep</a> (data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-Span" title="Span">Span</a>, data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/meta/compiler/#instances">meta/compiler</a></span></li></ul></details>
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

<article class="doc-entry" id="t-String">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">String</strong></code><span class="doc-sig-links"><a href="#t-String" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L83" title="View source at line 83">Source</a></span></div>
<div class="doc-body">

The representation constructor: module-private (the immutability
contract: no API hands out a string's backing). A `StrBuf` wraps a
buffer that is either fresh (`bytes-new` filled here) or a copy,
never one a caller retains.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-StrBuf"><code><strong class="tok-constructor">StrBuf</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code></li></ul></div>
<details class="doc-instances"><summary>Instances (9)</summary><ul><li><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> ({ r: data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> | <span class="tok-constructor">Ascii</span> r })</code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/ascii/#instances">data/ascii</a></span></li><li><code>data/compare.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/compare/#c-Compare" title="Compare">Compare</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/compare/#instances">data/compare</a></span></li><li><code>data/compare.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/compare/#c-Default" title="Default">Default</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/compare/#instances">data/compare</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/string/#instances">data/string</a></span></li><li><code>data/hash.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash/#c-Hash" title="Hash">Hash</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/string/#instances">data/string</a></span></li><li><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/string/#instances">data/string</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/string/#instances">data/string</a></span></li><li><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/string/#instances">data/string</a></span></li><li><code>text/show.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/show/#c-Show" title="Show">Show</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/text/show/#instances">text/show</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="t-StringBuilder">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">StringBuilder</strong></code><span class="doc-sig-links"><a href="#t-StringBuilder" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L728" title="View source at line 728">Source</a></span></div>
<div class="doc-body">

Sealed `%1`-linear `StringBuilder` and streaming `StringSink`.

Defined inside `Data.String` so `StrBuf` and `string-bytes-raw` remain
strictly module-private: every push preserves UTF-8 by construction, so
`sb-push-str` reads `String` backings zero-copy and `sb-finish` wraps the
finished `Bytes` in `StrBuf` with zero UTF-8 re-validation and zero extra
full-buffer copy.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-MkStringBuilder"><code><strong class="tok-constructor">MkStringBuilder</strong> :: (data/bytes-builder.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes-builder/#t-BytesBuilder" title="BytesBuilder">BytesBuilder</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringBuilder" title="StringBuilder">StringBuilder</a>)</code></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-StringSink">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">StringSink</strong> (<span class="tok-variable">r</span> :: <span class="tok-constructor">Region</span>)</code><span class="doc-sig-links"><a href="#t-StringSink" title="Permalink">#</a><a href="/packages/stdlib/data/string/source/#L731" title="View source at line 731">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Constructors</h4><ul><li id="k-MkStringSink"><code><strong class="tok-constructor">MkStringSink</strong> :: forall r. (data/bytes-builder.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes-builder/#t-BytesSink" title="BytesSink">BytesSink</a> r -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/#t-StringSink" title="StringSink">StringSink</a> r)</code></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-TakeSt">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">TakeSt</strong> <span class="tok-variable">s</span></code><span class="doc-sig-links"><a href="#t-TakeSt" title="Permalink">#</a><a href="/packages/stdlib/data/producer/source/#L34" title="View source at line 34">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Constructors</h4><ul><li id="k-TakeSt"><code><strong class="tok-constructor">TakeSt</strong> :: forall s. (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (s -&gt; data/producer.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/producer/#t-TakeSt" title="TakeSt">TakeSt</a> s))</code></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-TargetEndian">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">TargetEndian</strong></code><span class="doc-sig-links"><a href="#t-TargetEndian" title="Permalink">#</a><a href="/packages/stdlib/data/machine/source/#L79" title="View source at line 79">Source</a></span></div>
<div class="doc-body">

Target byte order.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-TargetLittleEndian"><code><strong class="tok-constructor">TargetLittleEndian</strong> :: data/machine.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/#t-TargetEndian" title="TargetEndian">TargetEndian</a></code></li><li id="k-TargetBigEndian"><code><strong class="tok-constructor">TargetBigEndian</strong> :: data/machine.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/#t-TargetEndian" title="TargetEndian">TargetEndian</a></code></li></ul></div>
<details class="doc-instances"><summary>Instances (1)</summary><ul><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/machine.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/#t-TargetEndian" title="TargetEndian">TargetEndian</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="t-TypeExpr">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">TypeExpr</strong></code><span class="doc-sig-links"><a href="#t-TypeExpr" title="Permalink">#</a><a href="/packages/stdlib/data/reflect/source/#L54" title="View source at line 54">Source</a></span></div>
<div class="doc-body">

A Cinch type as data, as reflection tables give it and `quote-type { T }`
builds it: its canonical text, every type named by its declaration
(`data/string.String`, `Main.Point`) and no source positions, so a quoted
and a reflected type compare equal. A `$(e)` splice in a type position
takes one; no builder turns arbitrary text into one.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-TypeExpr"><code><strong class="tok-constructor">TypeExpr</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-TypeExpr" title="TypeExpr">TypeExpr</a>)</code></li></ul></div>
<details class="doc-instances"><summary>Instances (2)</summary><ul><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-TypeExpr" title="TypeExpr">TypeExpr</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-TypeExpr" title="TypeExpr">TypeExpr</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="t-TypeId">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">TypeId</strong></code><span class="doc-sig-links"><a href="#t-TypeId" title="Permalink">#</a><a href="/packages/stdlib/data/reflect/source/#L46" title="View source at line 46">Source</a></span></div>
<div class="doc-body">

A resolved nominal type identity.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-TypeId"><code><strong class="tok-constructor">TypeId</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-TypeId" title="TypeId">TypeId</a>)</code></li></ul></div>
<details class="doc-instances"><summary>Instances (2)</summary><ul><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-TypeId" title="TypeId">TypeId</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-TypeId" title="TypeId">TypeId</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li></ul></details>
</div>
</article>

# Signatures

<article class="doc-entry" id="c-Add">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Add</strong> <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#c-Add" title="Permalink">#</a><a href="/packages/stdlib/algebra/arithmetic/source/#L43" title="View source at line 43">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Methods</h4><ul><li id="m-Add-op-2b"><div class="doc-method-row"><code><strong class="tok-variable">+</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Add" title="Add">Add</a> a) =&gt; (a -&gt; (a -&gt; a))</code><span class="doc-sig-links"><a href="#m-Add-op-2b" title="Permalink">#</a><a href="/packages/stdlib/algebra/arithmetic/source/#L44">Source</a></span></div></li></ul></div>
<details class="doc-instances"><summary>Instances (30)</summary><ul><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Add" title="Add">Add</a> crypto/p256.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/field25519/#t-Fe" title="Fe">Fe</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/crypto/p256/#instances">crypto/p256</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Add" title="Add">Add</a> crypto/p256.<span class="tok-constructor">Sc</span></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/crypto/p256/#instances">crypto/p256</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Add" title="Add">Add</a> crypto/p384.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/field25519/#t-Fe" title="Fe">Fe</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/crypto/p384/#instances">crypto/p384</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Add" title="Add">Add</a> crypto/p384.<span class="tok-constructor">Sc</span></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/crypto/p384/#instances">crypto/p384</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Add" title="Add">Add</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/int/#instances">data/int</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Add" title="Add">Add</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I16">I16</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Add" title="Add">Add</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Add" title="Add">Add</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Add" title="Add">Add</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I8">I8</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Add" title="Add">Add</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Isize">Isize</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Add" title="Add">Add</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U16">U16</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Add" title="Add">Add</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Add" title="Add">Add</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Add" title="Add">Add</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Add" title="Add">Add</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Usize">Usize</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Add" title="Add">Add</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I16">I16</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Add" title="Add">Add</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Add" title="Add">Add</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Add" title="Add">Add</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I8">I8</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Add" title="Add">Add</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Isize">Isize</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Add" title="Add">Add</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U16">U16</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Add" title="Add">Add</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Add" title="Add">Add</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Add" title="Add">Add</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Add" title="Add">Add</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Usize">Usize</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Add" title="Add">Add</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/nat/#instances">data/nat</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Add" title="Add">Add</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/wide/#instances">data/wide</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Add" title="Add">Add</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/wide/#instances">data/wide</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Add" title="Add">Add</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/wide/#instances">data/wide</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Add" title="Add">Add</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/wide/#instances">data/wide</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="c-Bits">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Bits</strong> <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#c-Bits" title="Permalink">#</a><a href="/packages/stdlib/algebra/bits/source/#L40" title="View source at line 40">Source</a></span></div>
<div class="doc-body">

Bit manipulation (primitive types specification section 4).

The `Bits` class unifies the per-type primitive families so generic
code can be written over machine integers. All methods are total,
following the specification: the bitwise operations are total,
shifts reduce the count modulo the width (the wrapping family), and
rotates are total. The checked shift family stays as the per-type
`checkedShlX`/`checkedShrX` primitives. `test-bit`/`set-bit`/
`clear-bit`/`complement-bit` are expressed through the mask rule: bit
position n means position n modulo the width, consistent with the
shift rule.

<div class="doc-children"><h4>Methods</h4><ul><li id="m-Bits-bit-and"><div class="doc-method-row"><code><strong class="tok-variable">bit-and</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; (a -&gt; a))</code><span class="doc-sig-links"><a href="#m-Bits-bit-and" title="Permalink">#</a><a href="/packages/stdlib/algebra/bits/source/#L41">Source</a></span></div></li><li id="m-Bits-bit-or"><div class="doc-method-row"><code><strong class="tok-variable">bit-or</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; (a -&gt; a))</code><span class="doc-sig-links"><a href="#m-Bits-bit-or" title="Permalink">#</a><a href="/packages/stdlib/algebra/bits/source/#L42">Source</a></span></div></li><li id="m-Bits-bit-xor"><div class="doc-method-row"><code><strong class="tok-variable">bit-xor</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; (a -&gt; a))</code><span class="doc-sig-links"><a href="#m-Bits-bit-xor" title="Permalink">#</a><a href="/packages/stdlib/algebra/bits/source/#L43">Source</a></span></div></li><li id="m-Bits-bit-not"><div class="doc-method-row"><code><strong class="tok-variable">bit-not</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; a)</code><span class="doc-sig-links"><a href="#m-Bits-bit-not" title="Permalink">#</a><a href="/packages/stdlib/algebra/bits/source/#L44">Source</a></span></div></li><li id="m-Bits-shift-left"><div class="doc-method-row"><code><strong class="tok-variable">shift-left</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; a))</code><span class="doc-sig-links"><a href="#m-Bits-shift-left" title="Permalink">#</a><a href="/packages/stdlib/algebra/bits/source/#L45">Source</a></span></div></li><li id="m-Bits-shift-right"><div class="doc-method-row"><code><strong class="tok-variable">shift-right</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; a))</code><span class="doc-sig-links"><a href="#m-Bits-shift-right" title="Permalink">#</a><a href="/packages/stdlib/algebra/bits/source/#L46">Source</a></span></div></li><li id="m-Bits-rotate-left"><div class="doc-method-row"><code><strong class="tok-variable">rotate-left</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; a))</code><span class="doc-sig-links"><a href="#m-Bits-rotate-left" title="Permalink">#</a><a href="/packages/stdlib/algebra/bits/source/#L47">Source</a></span></div></li><li id="m-Bits-rotate-right"><div class="doc-method-row"><code><strong class="tok-variable">rotate-right</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; a))</code><span class="doc-sig-links"><a href="#m-Bits-rotate-right" title="Permalink">#</a><a href="/packages/stdlib/algebra/bits/source/#L48">Source</a></span></div></li><li id="m-Bits-test-bit"><div class="doc-method-row"><code><strong class="tok-variable">test-bit</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code><span class="doc-sig-links"><a href="#m-Bits-test-bit" title="Permalink">#</a><a href="/packages/stdlib/algebra/bits/source/#L49">Source</a></span></div></li><li id="m-Bits-set-bit"><div class="doc-method-row"><code><strong class="tok-variable">set-bit</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; a))</code><span class="doc-sig-links"><a href="#m-Bits-set-bit" title="Permalink">#</a><a href="/packages/stdlib/algebra/bits/source/#L50">Source</a></span></div></li><li id="m-Bits-clear-bit"><div class="doc-method-row"><code><strong class="tok-variable">clear-bit</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; a))</code><span class="doc-sig-links"><a href="#m-Bits-clear-bit" title="Permalink">#</a><a href="/packages/stdlib/algebra/bits/source/#L51">Source</a></span></div></li><li id="m-Bits-complement-bit"><div class="doc-method-row"><code><strong class="tok-variable">complement-bit</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; a))</code><span class="doc-sig-links"><a href="#m-Bits-complement-bit" title="Permalink">#</a><a href="/packages/stdlib/algebra/bits/source/#L52">Source</a></span></div></li><li id="m-Bits-count-ones"><div class="doc-method-row"><code><strong class="tok-variable">count-ones</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a>)</code><span class="doc-sig-links"><a href="#m-Bits-count-ones" title="Permalink">#</a><a href="/packages/stdlib/algebra/bits/source/#L53">Source</a></span></div></li><li id="m-Bits-leading-zeros"><div class="doc-method-row"><code><strong class="tok-variable">leading-zeros</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a>)</code><span class="doc-sig-links"><a href="#m-Bits-leading-zeros" title="Permalink">#</a><a href="/packages/stdlib/algebra/bits/source/#L54">Source</a></span></div></li><li id="m-Bits-trailing-zeros"><div class="doc-method-row"><code><strong class="tok-variable">trailing-zeros</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a>)</code><span class="doc-sig-links"><a href="#m-Bits-trailing-zeros" title="Permalink">#</a><a href="/packages/stdlib/algebra/bits/source/#L55">Source</a></span></div></li></ul></div>
<details class="doc-instances"><summary>Instances (12)</summary><ul><li><code>algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I16">I16</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I8">I8</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Isize">Isize</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U16">U16</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Usize">Usize</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/wide/#instances">data/wide</a></span></li><li><code>algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/wide/#instances">data/wide</a></span></li></ul></details>
</div>
</article>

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

<article class="doc-entry" id="c-Div">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Div</strong> <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#c-Div" title="Permalink">#</a><a href="/packages/stdlib/algebra/arithmetic/source/#L67" title="View source at line 67">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Methods</h4><ul><li id="m-Div-op-2f"><div class="doc-method-row"><code><strong class="tok-variable">/</strong> :: forall a. (dict: algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Div" title="Div">Div</a> a) =&gt; (a -&gt; ({ r: a | <span class="tok-constructor">NonZero</span> r } -&gt; a))</code><span class="doc-sig-links"><a href="#m-Div-op-2f" title="Permalink">#</a><a href="/packages/stdlib/algebra/arithmetic/source/#L68">Source</a></span></div></li></ul></div>
<details class="doc-instances"><summary>Instances (2)</summary><ul><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Div" title="Div">Div</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/int/#instances">data/int</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Div" title="Div">Div</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/nat/#instances">data/nat</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="c-Enum">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Enum</strong> <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#c-Enum" title="Permalink">#</a><a href="/packages/stdlib/data/enum/source/#L29" title="View source at line 29">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Methods</h4><ul><li id="m-Enum-succ"><div class="doc-method-row"><code><strong class="tok-variable">succ</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: data/enum.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/enum/#c-Enum" title="Enum">Enum</a> a) =&gt; (a -&gt; a)</code><span class="doc-sig-links"><a href="#m-Enum-succ" title="Permalink">#</a><a href="/packages/stdlib/data/enum/source/#L30">Source</a></span></div></li><li id="m-Enum-pred"><div class="doc-method-row"><code><strong class="tok-variable">pred</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: data/enum.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/enum/#c-Enum" title="Enum">Enum</a> a) =&gt; (a -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a))</code><span class="doc-sig-links"><a href="#m-Enum-pred" title="Permalink">#</a><a href="/packages/stdlib/data/enum/source/#L31">Source</a></span></div></li><li id="m-Enum-to-enum"><div class="doc-method-row"><code><strong class="tok-variable">to-enum</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: data/enum.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/enum/#c-Enum" title="Enum">Enum</a> a) =&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a))</code><span class="doc-sig-links"><a href="#m-Enum-to-enum" title="Permalink">#</a><a href="/packages/stdlib/data/enum/source/#L32">Source</a></span></div></li><li id="m-Enum-from-enum"><div class="doc-method-row"><code><strong class="tok-variable">from-enum</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: data/enum.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/enum/#c-Enum" title="Enum">Enum</a> a) =&gt; (a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a>)</code><span class="doc-sig-links"><a href="#m-Enum-from-enum" title="Permalink">#</a><a href="/packages/stdlib/data/enum/source/#L33">Source</a></span></div></li></ul></div>
<details class="doc-instances"><summary>Instances (2)</summary><ul><li><code>data/enum.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/enum/#c-Enum" title="Enum">Enum</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/int/#instances">data/int</a></span></li><li><code>data/enum.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/enum/#c-Enum" title="Enum">Enum</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/nat/#instances">data/nat</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="c-Eq">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Eq</strong> <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#c-Eq" title="Permalink">#</a><a href="/packages/stdlib/relation/eq/source/#L14" title="View source at line 14">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Methods</h4><ul><li id="m-Eq-op-3d3d"><div class="doc-method-row"><code><strong class="tok-variable">==</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> a) =&gt; (a -&gt; (a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code><span class="doc-sig-links"><a href="#m-Eq-op-3d3d" title="Permalink">#</a><a href="/packages/stdlib/relation/eq/source/#L15">Source</a></span></div></li><li id="m-Eq-op-2f3d"><div class="doc-method-row"><code><strong class="tok-variable">/=</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> a) =&gt; (a -&gt; (a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code><span class="doc-sig-links"><a href="#m-Eq-op-2f3d" title="Permalink">#</a><a href="/packages/stdlib/relation/eq/source/#L16">Source</a></span></div></li></ul></div>
<details class="doc-instances"><summary>Instances (46)</summary><ul><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-All" title="All">All</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/monoid/#instances">algebra/monoid</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#t-Any" title="Any">Any</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/algebra/monoid/#instances">algebra/monoid</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> crypto/p256.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/field25519/#t-Fe" title="Fe">Fe</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/crypto/p256/#instances">crypto/p256</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/array/#instances">data/array</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/big-decimal.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/big-decimal/#t-BigDecimal" title="BigDecimal">BigDecimal</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/big-decimal/#instances">data/big-decimal</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/bool/#instances">data/bool</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/bytes/#instances">data/bytes</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/char/#instances">data/char</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/int/#instances">data/int</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/list/#instances">data/list</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I16">I16</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I8">I8</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Isize">Isize</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/machine.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/#t-TargetEndian" title="TargetEndian">TargetEndian</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U16">U16</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Usize">Usize</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/nat/#instances">data/nat</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/option/#instances">data/option</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-AttrArg" title="AttrArg">AttrArg</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-CoreBlockId" title="CoreBlockId">CoreBlockId</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-CoreExprId" title="CoreExprId">CoreExprId</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-CoreVarId" title="CoreVarId">CoreVarId</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ExpId" title="ExpId">ExpId</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ExprPattern" title="ExprPattern">ExprPattern</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ExprTemplate" title="ExprTemplate">ExprTemplate</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-MetaDyn" title="MetaDyn">MetaDyn</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ModulePath" title="ModulePath">ModulePath</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-Scheme" title="Scheme">Scheme</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-Span" title="Span">Span</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-TypeExpr" title="TypeExpr">TypeExpr</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-TypeId" title="TypeId">TypeId</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e) a)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/result/#instances">data/result</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/string/#instances">data/string</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/symbol/" title="Symbol">Symbol</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/symbol/#instances">data/symbol</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/wide/#instances">data/wide</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/wide/#instances">data/wide</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> effect/concurrent.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/#t-LoadError" title="LoadError">LoadError</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/effect/concurrent/#instances">effect/concurrent</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> (a, b)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/relation/eq/#instances">relation/eq</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> (a, b, c)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/relation/eq/#instances">relation/eq</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/relation/eq/#instances">relation/eq</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> (relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#t-Down" title="Down">Down</a> a)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/relation/ord/#instances">relation/ord</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="c-FromList">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">FromList</strong> <span class="tok-variable">c</span> <span class="tok-variable">e</span></code><span class="doc-sig-links"><a href="#c-FromList" title="Permalink">#</a><a href="/packages/stdlib/data/from-list/source/#L18" title="View source at line 18">Source</a></span></div>
<div class="doc-body">

Collection literals (surface grammar local amendments, section 10):
`[a, b, c]` desugars to `from-list` at the expected type's `FromList
c e` instance and `{k => v}` to `from-map` over a `List (k, v)` of
pairs at the expected type's `FromMap m k v` instance; unconstrained
they default to `List` and `Map`. Instances opt in per container.

<div class="doc-children"><h4>Methods</h4><ul><li id="m-FromList-from-list"><div class="doc-method-row"><code><strong class="tok-variable">from-list</strong> :: forall (c: <span class="tok-constructor">Type</span>) (e: <span class="tok-constructor">Type</span>). (dict: data/from-list.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/from-list/#c-FromList" title="FromList">FromList</a> c e) =&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> e) -&gt; c)</code><span class="doc-sig-links"><a href="#m-FromList-from-list" title="Permalink">#</a><a href="/packages/stdlib/data/from-list/source/#L19">Source</a></span></div></li></ul></div>
<details class="doc-instances"><summary>Instances (4)</summary><ul><li><code>data/from-list.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/from-list/#c-FromList" title="FromList">FromList</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) a</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/array/#instances">data/array</a></span></li><li><code>data/from-list.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/from-list/#c-FromList" title="FromList">FromList</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/bytes/#instances">data/bytes</a></span></li><li><code>data/from-list.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/from-list/#c-FromList" title="FromList">FromList</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> e) e</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/list/#instances">data/list</a></span></li><li><code>data/from-list.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/from-list/#c-FromList" title="FromList">FromList</a> (data/set.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/set/#t-Set" title="Set">Set</a> a) a</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/set/#instances">data/set</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="c-FromMap">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">FromMap</strong> <span class="tok-variable">m</span> <span class="tok-variable">k</span> <span class="tok-variable">v</span></code><span class="doc-sig-links"><a href="#c-FromMap" title="Permalink">#</a><a href="/packages/stdlib/data/from-map/source/#L12" title="View source at line 12">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Methods</h4><ul><li id="m-FromMap-from-map"><div class="doc-method-row"><code><strong class="tok-variable">from-map</strong> :: forall (m: <span class="tok-constructor">Type</span>) (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). (dict: data/from-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/from-map/#c-FromMap" title="FromMap">FromMap</a> m k v) =&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (k, v)) -&gt; m)</code><span class="doc-sig-links"><a href="#m-FromMap-from-map" title="Permalink">#</a><a href="/packages/stdlib/data/from-map/source/#L13">Source</a></span></div></li></ul></div>
<details class="doc-instances"><summary>Instances (2)</summary><ul><li><code>data/from-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/from-map/#c-FromMap" title="FromMap">FromMap</a> ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k) v) k v</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/hash-map/#instances">data/hash-map</a></span></li><li><code>data/from-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/from-map/#c-FromMap" title="FromMap">FromMap</a> ((data/map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/map/#t-Map" title="Map">Map</a> k) v) k v</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/map/#instances">data/map</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="c-Mul">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Mul</strong> <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#c-Mul" title="Permalink">#</a><a href="/packages/stdlib/algebra/arithmetic/source/#L49" title="View source at line 49">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Methods</h4><ul><li id="m-Mul-op-2a"><div class="doc-method-row"><code><strong class="tok-variable">*</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Mul" title="Mul">Mul</a> a) =&gt; (a -&gt; (a -&gt; a))</code><span class="doc-sig-links"><a href="#m-Mul-op-2a" title="Permalink">#</a><a href="/packages/stdlib/algebra/arithmetic/source/#L50">Source</a></span></div></li></ul></div>
<details class="doc-instances"><summary>Instances (30)</summary><ul><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Mul" title="Mul">Mul</a> crypto/p256.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/field25519/#t-Fe" title="Fe">Fe</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/crypto/p256/#instances">crypto/p256</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Mul" title="Mul">Mul</a> crypto/p256.<span class="tok-constructor">Sc</span></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/crypto/p256/#instances">crypto/p256</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Mul" title="Mul">Mul</a> crypto/p384.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/field25519/#t-Fe" title="Fe">Fe</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/crypto/p384/#instances">crypto/p384</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Mul" title="Mul">Mul</a> crypto/p384.<span class="tok-constructor">Sc</span></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/crypto/p384/#instances">crypto/p384</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Mul" title="Mul">Mul</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/int/#instances">data/int</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Mul" title="Mul">Mul</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I16">I16</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Mul" title="Mul">Mul</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Mul" title="Mul">Mul</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Mul" title="Mul">Mul</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I8">I8</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Mul" title="Mul">Mul</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Isize">Isize</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Mul" title="Mul">Mul</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U16">U16</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Mul" title="Mul">Mul</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Mul" title="Mul">Mul</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Mul" title="Mul">Mul</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Mul" title="Mul">Mul</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Usize">Usize</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Mul" title="Mul">Mul</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I16">I16</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Mul" title="Mul">Mul</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Mul" title="Mul">Mul</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Mul" title="Mul">Mul</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I8">I8</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Mul" title="Mul">Mul</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Isize">Isize</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Mul" title="Mul">Mul</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U16">U16</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Mul" title="Mul">Mul</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Mul" title="Mul">Mul</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Mul" title="Mul">Mul</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Mul" title="Mul">Mul</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Usize">Usize</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Mul" title="Mul">Mul</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/nat/#instances">data/nat</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Mul" title="Mul">Mul</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/wide/#instances">data/wide</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Mul" title="Mul">Mul</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/wide/#instances">data/wide</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Mul" title="Mul">Mul</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/wide/#instances">data/wide</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Mul" title="Mul">Mul</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/wide/#instances">data/wide</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="c-Neg">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Neg</strong> <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#c-Neg" title="Permalink">#</a><a href="/packages/stdlib/algebra/arithmetic/source/#L52" title="View source at line 52">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Methods</h4><ul><li id="m-Neg-negate"><div class="doc-method-row"><code><strong class="tok-variable">negate</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Neg" title="Neg">Neg</a> a) =&gt; (a -&gt; a)</code><span class="doc-sig-links"><a href="#m-Neg-negate" title="Permalink">#</a><a href="/packages/stdlib/algebra/arithmetic/source/#L53">Source</a></span></div></li></ul></div>
<details class="doc-instances"><summary>Instances (25)</summary><ul><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Neg" title="Neg">Neg</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/int/#instances">data/int</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Neg" title="Neg">Neg</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I16">I16</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Neg" title="Neg">Neg</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Neg" title="Neg">Neg</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Neg" title="Neg">Neg</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I8">I8</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Neg" title="Neg">Neg</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Isize">Isize</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Neg" title="Neg">Neg</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U16">U16</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Neg" title="Neg">Neg</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Neg" title="Neg">Neg</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Neg" title="Neg">Neg</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Neg" title="Neg">Neg</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Usize">Usize</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Neg" title="Neg">Neg</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I16">I16</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Neg" title="Neg">Neg</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Neg" title="Neg">Neg</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Neg" title="Neg">Neg</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I8">I8</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Neg" title="Neg">Neg</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Isize">Isize</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Neg" title="Neg">Neg</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U16">U16</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Neg" title="Neg">Neg</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Neg" title="Neg">Neg</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Neg" title="Neg">Neg</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Neg" title="Neg">Neg</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Usize">Usize</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Neg" title="Neg">Neg</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/wide/#instances">data/wide</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Neg" title="Neg">Neg</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/wide/#instances">data/wide</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Neg" title="Neg">Neg</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/wide/#instances">data/wide</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Neg" title="Neg">Neg</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/wide/#instances">data/wide</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="c-OptionSequencing">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">OptionSequencing</strong></code><span class="doc-sig-links"><a href="#c-OptionSequencing" title="Permalink">#</a><a href="/packages/stdlib/effect/sequencing/source/#L39" title="View source at line 39">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Methods</h4><ul><li id="m-OptionSequencing-pure"><div class="doc-method-row"><code><strong class="tok-variable">pure</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: effect/sequencing.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/sequencing/#c-OptionSequencing" title="OptionSequencing">OptionSequencing</a>) =&gt; (a -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a))</code><span class="doc-sig-links"><a href="#m-OptionSequencing-pure" title="Permalink">#</a><a href="/packages/stdlib/effect/sequencing/source/#L40">Source</a></span></div></li><li id="m-OptionSequencing-bind"><div class="doc-method-row"><code><strong class="tok-variable">bind</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (ef: <span class="tok-constructor">Row</span>). (dict: effect/sequencing.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/sequencing/#c-OptionSequencing" title="OptionSequencing">OptionSequencing</a>) =&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a) -&gt; ((a -&gt; [..ef] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> b)) -&gt; [..ef] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> b)))</code><span class="doc-sig-links"><a href="#m-OptionSequencing-bind" title="Permalink">#</a><a href="/packages/stdlib/effect/sequencing/source/#L41">Source</a></span></div></li></ul></div>
<details class="doc-instances"><summary>Instances (1)</summary><ul><li><code>effect/sequencing.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/sequencing/#c-OptionSequencing" title="OptionSequencing">OptionSequencing</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/option/#instances">data/option</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="c-Ord">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Ord</strong> <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#c-Ord" title="Permalink">#</a><a href="/packages/stdlib/relation/ord/source/#L24" title="View source at line 24">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Methods</h4><ul><li id="m-Ord-op-3c"><div class="doc-method-row"><code><strong class="tok-variable">&lt;</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; (a -&gt; (a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code><span class="doc-sig-links"><a href="#m-Ord-op-3c" title="Permalink">#</a><a href="/packages/stdlib/relation/ord/source/#L25">Source</a></span></div></li><li id="m-Ord-op-3c3d"><div class="doc-method-row"><code><strong class="tok-variable">&lt;=</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; (a -&gt; (a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code><span class="doc-sig-links"><a href="#m-Ord-op-3c3d" title="Permalink">#</a><a href="/packages/stdlib/relation/ord/source/#L26">Source</a></span></div></li><li id="m-Ord-op-3e"><div class="doc-method-row"><code><strong class="tok-variable">&gt;</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; (a -&gt; (a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code><span class="doc-sig-links"><a href="#m-Ord-op-3e" title="Permalink">#</a><a href="/packages/stdlib/relation/ord/source/#L27">Source</a></span></div></li><li id="m-Ord-op-3e3d"><div class="doc-method-row"><code><strong class="tok-variable">&gt;=</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; (a -&gt; (a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code><span class="doc-sig-links"><a href="#m-Ord-op-3e3d" title="Permalink">#</a><a href="/packages/stdlib/relation/ord/source/#L28">Source</a></span></div></li></ul></div>
<details class="doc-instances"><summary>Instances (38)</summary><ul><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/array/#instances">data/array</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/big-decimal.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/big-decimal/#t-BigDecimal" title="BigDecimal">BigDecimal</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/big-decimal/#instances">data/big-decimal</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/bool/#instances">data/bool</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/char/#instances">data/char</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/int/#instances">data/int</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/list/#instances">data/list</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I16">I16</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I8">I8</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Isize">Isize</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U16">U16</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Usize">Usize</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/nat/#instances">data/nat</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/option/#instances">data/option</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-AttrArg" title="AttrArg">AttrArg</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-CoreBlockId" title="CoreBlockId">CoreBlockId</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-CoreExprId" title="CoreExprId">CoreExprId</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-CoreVarId" title="CoreVarId">CoreVarId</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ExpId" title="ExpId">ExpId</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ExprPattern" title="ExprPattern">ExprPattern</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ExprTemplate" title="ExprTemplate">ExprTemplate</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ModulePath" title="ModulePath">ModulePath</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-Scheme" title="Scheme">Scheme</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-Span" title="Span">Span</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-TypeExpr" title="TypeExpr">TypeExpr</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-TypeId" title="TypeId">TypeId</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e) a)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/result/#instances">data/result</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/string/#instances">data/string</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/symbol/" title="Symbol">Symbol</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/symbol/#instances">data/symbol</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/wide/#instances">data/wide</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/wide/#instances">data/wide</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> (relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#t-Down" title="Down">Down</a> a)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/relation/ord/#instances">relation/ord</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> (a, b)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/relation/ord/#instances">relation/ord</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/relation/ord/#instances">relation/ord</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="c-Rem">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Rem</strong> <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#c-Rem" title="Permalink">#</a><a href="/packages/stdlib/algebra/arithmetic/source/#L64" title="View source at line 64">Source</a></span></div>
<div class="doc-body">

Modulo and division for the mathematical types (decision D91).
The divisor carries its evidence: a `NonZero a`, so no instance
can reach a zero divisor. A numeral divisor needs nothing written
(`n / 10` and `n % 10` decide `NonZero 10` at compile time); any
other divisor is a threaded `NonZero a` or the product of a
runtime decision (`decide (NonZero d)`). A total division whose
divisor may be zero is not this operation: `Data.Complex.div`'s
IEEE quotient stays a named function. Machine integers keep the
checked family only, per the primitive types specification.

<div class="doc-children"><h4>Methods</h4><ul><li id="m-Rem-op-25"><div class="doc-method-row"><code><strong class="tok-variable">%</strong> :: forall a. (dict: algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Rem" title="Rem">Rem</a> a) =&gt; (a -&gt; ({ r: a | <span class="tok-constructor">NonZero</span> r } -&gt; a))</code><span class="doc-sig-links"><a href="#m-Rem-op-25" title="Permalink">#</a><a href="/packages/stdlib/algebra/arithmetic/source/#L65">Source</a></span></div></li></ul></div>
<details class="doc-instances"><summary>Instances (2)</summary><ul><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Rem" title="Rem">Rem</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/int/#instances">data/int</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Rem" title="Rem">Rem</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/nat/#instances">data/nat</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="c-ResultSequencing">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">ResultSequencing</strong> <span class="tok-variable">e</span></code><span class="doc-sig-links"><a href="#c-ResultSequencing" title="Permalink">#</a><a href="/packages/stdlib/effect/sequencing/source/#L35" title="View source at line 35">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Methods</h4><ul><li id="m-ResultSequencing-pure"><div class="doc-method-row"><code><strong class="tok-variable">pure</strong> :: forall (e: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (dict: effect/sequencing.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/sequencing/#c-ResultSequencing" title="ResultSequencing">ResultSequencing</a> e) =&gt; (a -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e) a))</code><span class="doc-sig-links"><a href="#m-ResultSequencing-pure" title="Permalink">#</a><a href="/packages/stdlib/effect/sequencing/source/#L36">Source</a></span></div></li><li id="m-ResultSequencing-bind"><div class="doc-method-row"><code><strong class="tok-variable">bind</strong> :: forall (e: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (ef: <span class="tok-constructor">Row</span>). (dict: effect/sequencing.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/sequencing/#c-ResultSequencing" title="ResultSequencing">ResultSequencing</a> e) =&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e a) -&gt; ((a -&gt; [..ef] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e b)) -&gt; [..ef] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e b)))</code><span class="doc-sig-links"><a href="#m-ResultSequencing-bind" title="Permalink">#</a><a href="/packages/stdlib/effect/sequencing/source/#L37">Source</a></span></div></li></ul></div>
<details class="doc-instances"><summary>Instances (1)</summary><ul><li><code>effect/sequencing.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/sequencing/#c-ResultSequencing" title="ResultSequencing">ResultSequencing</a> e</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/result/#instances">data/result</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="c-Sub">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Sub</strong> <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#c-Sub" title="Permalink">#</a><a href="/packages/stdlib/algebra/arithmetic/source/#L46" title="View source at line 46">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Methods</h4><ul><li id="m-Sub--"><div class="doc-method-row"><code><strong class="tok-variable">-</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Sub" title="Sub">Sub</a> a) =&gt; (a -&gt; (a -&gt; a))</code><span class="doc-sig-links"><a href="#m-Sub--" title="Permalink">#</a><a href="/packages/stdlib/algebra/arithmetic/source/#L47">Source</a></span></div></li></ul></div>
<details class="doc-instances"><summary>Instances (28)</summary><ul><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Sub" title="Sub">Sub</a> crypto/p256.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/field25519/#t-Fe" title="Fe">Fe</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/crypto/p256/#instances">crypto/p256</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Sub" title="Sub">Sub</a> crypto/p384.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/field25519/#t-Fe" title="Fe">Fe</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/crypto/p384/#instances">crypto/p384</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Sub" title="Sub">Sub</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/int/#instances">data/int</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Sub" title="Sub">Sub</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I16">I16</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Sub" title="Sub">Sub</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Sub" title="Sub">Sub</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Sub" title="Sub">Sub</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I8">I8</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Sub" title="Sub">Sub</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Isize">Isize</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Sub" title="Sub">Sub</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U16">U16</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Sub" title="Sub">Sub</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Sub" title="Sub">Sub</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Sub" title="Sub">Sub</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Sub" title="Sub">Sub</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Usize">Usize</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Sub" title="Sub">Sub</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I16">I16</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Sub" title="Sub">Sub</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Sub" title="Sub">Sub</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Sub" title="Sub">Sub</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I8">I8</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Sub" title="Sub">Sub</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Isize">Isize</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Sub" title="Sub">Sub</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U16">U16</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Sub" title="Sub">Sub</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Sub" title="Sub">Sub</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Sub" title="Sub">Sub</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Sub" title="Sub">Sub</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Usize">Usize</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Sub" title="Sub">Sub</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/nat/#instances">data/nat</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Sub" title="Sub">Sub</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/wide/#instances">data/wide</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Sub" title="Sub">Sub</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/wide/#instances">data/wide</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Sub" title="Sub">Sub</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/wide/#instances">data/wide</a></span></li><li><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Sub" title="Sub">Sub</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/wide/#instances">data/wide</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="c-SumProofs">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">SumProofs</strong></code><span class="doc-sig-links"><a href="#c-SumProofs" title="Permalink">#</a><a href="/packages/stdlib/data/target/source/#L88" title="View source at line 88">Source</a></span></div>
<div class="doc-body">

The instruction law (platform section 5): the scalar model and the
SIMD intrinsic compute the same sum. Discharging it is a proof
obligation of the target library; a rewrite citing it records the
assumption in the artifact manifest (decision D55).

<div class="doc-children"><h4>Methods</h4><ul><li id="m-SumProofs-scalar-to-simd"><div class="doc-method-row"><code><strong class="tok-variable">scalar-to-simd</strong> :: forall t w (n: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) region. (dict: data/target.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/target/#c-SumProofs" title="SumProofs">SumProofs</a>) =&gt; ((vectors: data/target.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/target/#c-VecU32Target" title="VecU32Target">VecU32Target</a> t w) -&gt; ((xs: <a class="doc-type-link tok-constructor" href="/reference/10-ownership-and-memory/" title="Ref">Ref</a> region <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/mutable/internal/vec/#t-Vec" title="Vec">Vec</a> n <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a>) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> (data/producer.scalar-sum-wrap32 @(<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) @(region) @1((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>, n)) @4(region) xs) (data/target.simd-sum-wrap32 @(t) @(w) @(<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>) @(region) @1((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>, n)) @4(region) vectors xs)))</code><span class="doc-sig-links"><a href="#m-SumProofs-scalar-to-simd" title="Permalink">#</a><a href="/packages/stdlib/data/target/source/#L89">Source</a></span></div></li></ul></div>
</div>
</article>

<article class="doc-entry" id="c-VecU32Target">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">VecU32Target</strong> <span class="tok-variable">t</span> <span class="tok-variable">w</span></code><span class="doc-sig-links"><a href="#c-VecU32Target" title="Permalink">#</a><a href="/packages/stdlib/data/target/source/#L62" title="View source at line 62">Source</a></span></div>
<div class="doc-body">

The u32-sum capability: its construction establishes that the sum
intrinsics may execute in the current environment (platform proofs
and SIMD specification section 2). The method is the width evidence
a generic proof consumes (section 6).

<div class="doc-children"><h4>Methods</h4><ul><li id="m-VecU32Target-positive-width"><div class="doc-method-row"><code><strong class="tok-variable">positive-width</strong> :: forall (t: <span class="tok-constructor">Type</span>) (w: <span class="tok-constructor">Type</span>). (dict: data/target.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/target/#c-VecU32Target" title="VecU32Target">VecU32Target</a> t w) =&gt; (<a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)</code><span class="doc-sig-links"><a href="#m-VecU32Target-positive-width" title="Permalink">#</a><a href="/packages/stdlib/data/target/source/#L63">Source</a></span></div></li></ul></div>
</div>
</article>

# Re-exported values

The `prelude` facade re-exports a curated subset of the standard library. Follow the defining module link for documentation, or use [API Search](/packages/search/) to query by type signature. Compiler-installed forms such as `ioWrite` are documented in [compiler vocabulary](../reference/20-compiler-vocabulary.md).

| Value | Signature | Defining module |
| --- | --- | --- |
| `$` | `forall (a: Type) (b: Type) (ef: Row). ((a -> [..ef] b) -> (a -> [..ef] b))` | [function/combinators](function/combinators.md#v-op-24) |
| `&` | `forall (a: Type). (bits: algebra/bits.Bits a) => (a -> (a -> a))` | [algebra/bits](algebra/bits.md#v-op-26) |
| `&&` | `Bool -> Bool -> Bool` | [data/bool](data/bool.md#v-op-2626) |
| `:` | `forall (a: Type). (a -> ((data/core.List a) -> (data/core.List a)))` | [data/list](data/list.md#v-op-3a) |
| `<<` | `forall (a: Type). (bits: algebra/bits.Bits a) => (a -> (U32 -> a))` | [algebra/bits](algebra/bits.md#v-op-3c3c) |
| `>>` | `forall (a: Type). (bits: algebra/bits.Bits a) => (a -> (U32 -> a))` | [algebra/bits](algebra/bits.md#v-op-3e3e) |
| `^` | `forall (a: Type). (bits: algebra/bits.Bits a) => (a -> (a -> a))` | [algebra/bits](algebra/bits.md#v-op-5e) |
| `abs-f32` | `F32 -> F32` | [data/machine](data/machine.md#v-abs-f32) |
| `abs-f64` | `F64 -> F64` | [data/machine](data/machine.md#v-abs-f64) |
| `add-f32` | `F32 -> F32 -> F32` | [data/machine](data/machine.md#v-add-f32) |
| `add-f64` | `F64 -> F64 -> F64` | [data/machine](data/machine.md#v-add-f64) |
| `add-finite-f32` | `x : { cinch-result: F32 \| Finite cinch-result } -> y : { cinch-result: F32 \| Finite cinch-result } -> { cinch-result: F32 \| NotNaN cinch-result }` | [data/machine](data/machine.md#v-add-finite-f32) |
| `add-finite-f64` | `x : { cinch-result: F64 \| Finite cinch-result } -> y : { cinch-result: F64 \| Finite cinch-result } -> { cinch-result: F64 \| NotNaN cinch-result }` | [data/machine](data/machine.md#v-add-finite-f64) |
| `and` | `Bool -> Bool -> Bool` | [data/bool](data/bool.md#v-and) |
| `and-assoc` | `((a: Bool) -> ((b: Bool) -> ((c: Bool) -> (data/bool.and (data/bool.and a b) c) == (data/bool.and a (data/bool.and b c)))))` | [data/bool](data/bool.md#v-and-assoc) |
| `and-comm` | `((a: Bool) -> ((b: Bool) -> (data/bool.and a b) == (data/bool.and b a)))` | [data/bool](data/bool.md#v-and-comm) |
| `and-false-left` | `((b: Bool) -> (data/bool.and False b) == False)` | [data/bool](data/bool.md#v-and-false-left) |
| `and-false-right` | `((b: Bool) -> (data/bool.and b False) == False)` | [data/bool](data/bool.md#v-and-false-right) |
| `and-true-left` | `((b: Bool) -> (data/bool.and True b) == b)` | [data/bool](data/bool.md#v-and-true-left) |
| `and-true-right` | `((b: Bool) -> (data/bool.and b True) == b)` | [data/bool](data/bool.md#v-and-true-right) |
| `append-list` | `forall (a: Type). ((data/core.List a) -> ((data/core.List a) -> (data/core.List a)))` | [data/list](data/list.md#v-append-list) |
| `append-list-associative` | `forall a. ((xs: data/core.List a) -> ((ys: data/core.List a) -> ((zs: data/core.List a) -> (data/list.append-list @(a) (data/list.append-list @(a) xs ys) zs) == (data/list.append-list @(a) xs (data/list.append-list @(a) ys zs)))))` | [data/list](data/list.md#v-append-list-associative) |
| `append-list-cons` | `forall a. ((x: a) -> ((xs: data/core.List a) -> ((ys: data/core.List a) -> (data/list.append-list @(a) (data/core.Cons @(a) x xs) ys) == (data/core.Cons @(a) x (data/list.append-list @(a) xs ys)))))` | [data/list](data/list.md#v-append-list-cons) |
| `append-list-left-identity` | `forall a. ((xs: data/core.List a) -> (data/list.append-list @(a) data/core.Nil @(a) xs) == xs)` | [data/list](data/list.md#v-append-list-left-identity) |
| `append-list-right-identity` | `forall a. ((xs: data/core.List a) -> (data/list.append-list @(a) xs data/core.Nil @(a)) == xs)` | [data/list](data/list.md#v-append-list-right-identity) |
| `apply-n-times` | `forall (a: Type). (Nat -> ((a -> a) -> (a -> a)))` | [function/combinators](function/combinators.md#v-apply-n-times) |
| `apply-to` | `forall (a: Type) (b: Type). (a -> ((a -> b) -> b))` | [function/combinators](function/combinators.md#v-apply-to) |
| `bit-and-i16` | `I16 -> I16 -> I16` | [prim/machine](prim/machine.md#v-bit-and-i16) |
| `bit-and-i32` | `I32 -> I32 -> I32` | [prim/machine](prim/machine.md#v-bit-and-i32) |
| `bit-and-i64` | `I64 -> I64 -> I64` | [prim/machine](prim/machine.md#v-bit-and-i64) |
| `bit-and-i8` | `I8 -> I8 -> I8` | [prim/machine](prim/machine.md#v-bit-and-i8) |
| `bit-and-isize` | `Isize -> Isize -> Isize` | [data/machine](data/machine.md#v-bit-and-isize) |
| `bit-and-u16` | `U16 -> U16 -> U16` | [prim/machine](prim/machine.md#v-bit-and-u16) |
| `bit-and-u32` | `U32 -> U32 -> U32` | [prim/machine](prim/machine.md#v-bit-and-u32) |
| `bit-and-u64` | `U64 -> U64 -> U64` | [prim/machine](prim/machine.md#v-bit-and-u64) |
| `bit-and-u8` | `U8 -> U8 -> U8` | [prim/machine](prim/machine.md#v-bit-and-u8) |
| `bit-and-usize` | `Usize -> Usize -> Usize` | [data/machine](data/machine.md#v-bit-and-usize) |
| `bit-not-i16` | `I16 -> I16` | [prim/machine](prim/machine.md#v-bit-not-i16) |
| `bit-not-i32` | `I32 -> I32` | [prim/machine](prim/machine.md#v-bit-not-i32) |
| `bit-not-i64` | `I64 -> I64` | [prim/machine](prim/machine.md#v-bit-not-i64) |
| `bit-not-i8` | `I8 -> I8` | [prim/machine](prim/machine.md#v-bit-not-i8) |
| `bit-not-isize` | `Isize -> Isize` | [data/machine](data/machine.md#v-bit-not-isize) |
| `bit-not-u16` | `U16 -> U16` | [prim/machine](prim/machine.md#v-bit-not-u16) |
| `bit-not-u32` | `U32 -> U32` | [prim/machine](prim/machine.md#v-bit-not-u32) |
| `bit-not-u64` | `U64 -> U64` | [prim/machine](prim/machine.md#v-bit-not-u64) |
| `bit-not-u8` | `U8 -> U8` | [prim/machine](prim/machine.md#v-bit-not-u8) |
| `bit-not-usize` | `Usize -> Usize` | [data/machine](data/machine.md#v-bit-not-usize) |
| `bit-or-i16` | `I16 -> I16 -> I16` | [prim/machine](prim/machine.md#v-bit-or-i16) |
| `bit-or-i32` | `I32 -> I32 -> I32` | [prim/machine](prim/machine.md#v-bit-or-i32) |
| `bit-or-i64` | `I64 -> I64 -> I64` | [prim/machine](prim/machine.md#v-bit-or-i64) |
| `bit-or-i8` | `I8 -> I8 -> I8` | [prim/machine](prim/machine.md#v-bit-or-i8) |
| `bit-or-isize` | `Isize -> Isize -> Isize` | [data/machine](data/machine.md#v-bit-or-isize) |
| `bit-or-u16` | `U16 -> U16 -> U16` | [prim/machine](prim/machine.md#v-bit-or-u16) |
| `bit-or-u32` | `U32 -> U32 -> U32` | [prim/machine](prim/machine.md#v-bit-or-u32) |
| `bit-or-u64` | `U64 -> U64 -> U64` | [prim/machine](prim/machine.md#v-bit-or-u64) |
| `bit-or-u8` | `U8 -> U8 -> U8` | [prim/machine](prim/machine.md#v-bit-or-u8) |
| `bit-or-usize` | `Usize -> Usize -> Usize` | [data/machine](data/machine.md#v-bit-or-usize) |
| `bit-xor-i16` | `I16 -> I16 -> I16` | [prim/machine](prim/machine.md#v-bit-xor-i16) |
| `bit-xor-i32` | `I32 -> I32 -> I32` | [prim/machine](prim/machine.md#v-bit-xor-i32) |
| `bit-xor-i64` | `I64 -> I64 -> I64` | [prim/machine](prim/machine.md#v-bit-xor-i64) |
| `bit-xor-i8` | `I8 -> I8 -> I8` | [prim/machine](prim/machine.md#v-bit-xor-i8) |
| `bit-xor-isize` | `Isize -> Isize -> Isize` | [data/machine](data/machine.md#v-bit-xor-isize) |
| `bit-xor-u16` | `U16 -> U16 -> U16` | [prim/machine](prim/machine.md#v-bit-xor-u16) |
| `bit-xor-u32` | `U32 -> U32 -> U32` | [prim/machine](prim/machine.md#v-bit-xor-u32) |
| `bit-xor-u64` | `U64 -> U64 -> U64` | [prim/machine](prim/machine.md#v-bit-xor-u64) |
| `bit-xor-u8` | `U8 -> U8 -> U8` | [prim/machine](prim/machine.md#v-bit-xor-u8) |
| `bit-xor-usize` | `Usize -> Usize -> Usize` | [data/machine](data/machine.md#v-bit-xor-usize) |
| `bool` | `forall (a: Type). (a -> (a -> (Bool -> a)))` | [data/bool](data/bool.md#v-bool) |
| `both` | `forall (a: Type) (b: Type) (c: Type). ((a -> b) -> ((a -> c) -> (a -> (b, c))))` | [function/combinators](function/combinators.md#v-both) |
| `break` | `forall (a: Type). ((a -> Bool) -> ((data/core.List a) -> ((data/core.List a), (data/core.List a))))` | [data/list](data/list.md#v-break) |
| `bytes-compare` | `Bytes -> Bytes -> I64` | [data/bytes](data/bytes.md#v-bytes-compare) |
| `bytes-copy-range` | `((arg2 + arg4) <= (data/bytes.bytes-len arg0), (arg3 + arg4) <= (data/bytes.bytes-len arg1)) => ((arg0: Bytes) -> ((arg1: Bytes) -> ((arg2: Nat) -> ((arg3: Nat) -> ((arg4: Nat) -> Unit)))))` | [data/bytes](data/bytes.md#v-bytes-copy-range) |
| `bytes-data` | `Bytes -> I64` | [data/bytes](data/bytes.md#v-bytes-data) |
| `bytes-find-byte-from` | `Bytes -> I64 -> I64 -> U8 -> I64` | [data/bytes](data/bytes.md#v-bytes-find-byte-from) |
| `bytes-find-substring-from` | `Bytes -> I64 -> Bytes -> I64` | [data/bytes](data/bytes.md#v-bytes-find-substring-from) |
| `bytes-from-list` | `(data/core.List ({ r: Nat \| (0 <= r && r <= 255) }) -> Bytes)` | [data/bytes](data/bytes.md#v-bytes-from-list) |
| `bytes-from-u8s` | `((data/core.List U8) -> Bytes)` | [data/bytes](data/bytes.md#v-bytes-from-u8s) |
| `bytes-get` | `(arg1 < (data/bytes.bytes-len arg0)) => ((arg0: Bytes) -> ((arg1: Nat) -> { r: Nat \| (0 <= r && r <= 255) }))` | [data/bytes](data/bytes.md#v-bytes-get) |
| `bytes-get-u8` | `(arg1 < (data/bytes.bytes-len arg0)) => ((arg0: Bytes) -> ((arg1: Nat) -> U8))` | [data/bytes](data/bytes.md#v-bytes-get-u8) |
| `bytes-get-u8-at` | `(0 <= arg1, arg1 < (data/bytes.bytes-len arg0)) => ((arg0: Bytes) -> ((arg1: I64) -> U8))` | [data/bytes](data/bytes.md#v-bytes-get-u8-at) |
| `bytes-len` | `Bytes -> { r: Nat \| (0 <= r && r <= 9223372036854775807) }` | [data/bytes](data/bytes.md#v-bytes-len) |
| `bytes-len-i64` | `b : Bytes -> { cinch-result: I64 \| (0 <= cinch-result && cinch-result == (b.bytesLen b)) }` | [data/bytes](data/bytes.md#v-bytes-len-i64) |
| `bytes-load-le32` | `((arg1 + 4) <= (data/bytes.bytes-len arg0)) => ((arg0: Bytes) -> ((arg1: Nat) -> U32))` | [data/bytes](data/bytes.md#v-bytes-load-le32) |
| `bytes-load-le32-at` | `(0 <= arg1, (arg1 + 4) <= (data/bytes.bytes-len arg0)) => ((arg0: Bytes) -> ((arg1: I64) -> U32))` | [data/bytes](data/bytes.md#v-bytes-load-le32-at) |
| `bytes-load-le64` | `((arg1 + 8) <= (data/bytes.bytes-len arg0)) => ((arg0: Bytes) -> ((arg1: Nat) -> U64))` | [data/bytes](data/bytes.md#v-bytes-load-le64) |
| `bytes-load-le64-at` | `(0 <= arg1, (arg1 + 8) <= (data/bytes.bytes-len arg0)) => ((arg0: Bytes) -> ((arg1: I64) -> U64))` | [data/bytes](data/bytes.md#v-bytes-load-le64-at) |
| `bytes-load-u128` | `((arg1 + 16) <= (data/bytes.bytes-len arg0)) => ((arg0: Bytes) -> ((arg1: Nat) -> U128))` | [data/bytes](data/bytes.md#v-bytes-load-u128) |
| `bytes-load-u128-at` | `(0 <= arg1, (arg1 + 16) <= (data/bytes.bytes-len arg0)) => ((arg0: Bytes) -> ((arg1: I64) -> U128))` | [data/bytes](data/bytes.md#v-bytes-load-u128-at) |
| `bytes-match-range` | `Bytes -> I64 -> Bytes -> I64 -> I64 -> Bool` | [data/bytes](data/bytes.md#v-bytes-match-range) |
| `bytes-new` | `n : Nat -> { cinch-result: Bytes \| (b.bytesLen cinch-result) == n }` | [data/bytes](data/bytes.md#v-bytes-new) |
| `bytes-set` | `(arg1 < (data/bytes.bytes-len arg0)) => ((arg0: Bytes) -> ((arg1: Nat) -> ((arg2: { r: Nat \| (0 <= r && r <= 255) }) -> Unit)))` | [data/bytes](data/bytes.md#v-bytes-set) |
| `bytes-set-u8` | `(arg1 < (data/bytes.bytes-len arg0)) => ((arg0: Bytes) -> ((arg1: Nat) -> ((arg2: U8) -> Unit)))` | [data/bytes](data/bytes.md#v-bytes-set-u8) |
| `bytes-set-u8-at` | `(0 <= arg1, arg1 < (data/bytes.bytes-len arg0)) => ((arg0: Bytes) -> ((arg1: I64) -> ((arg2: U8) -> Unit)))` | [data/bytes](data/bytes.md#v-bytes-set-u8-at) |
| `bytes-split-spans` | `((input: Bytes) -> ((cut: Nat) -> ((inside: cut <= (b.bytesLen input)) -> (Eq (cut + ((b.bytesLen input) - cut)) (b.bytesLen input) && ((b.bytesLen input) - cut) <= (b.bytesLen input)))))` | [data/bytes](data/bytes.md#v-bytes-split-spans) |
| `bytes-store-le32` | `((arg1 + 4) <= (data/bytes.bytes-len arg0)) => ((arg0: Bytes) -> ((arg1: Nat) -> ((arg2: U32) -> Unit)))` | [data/bytes](data/bytes.md#v-bytes-store-le32) |
| `bytes-store-le32-at` | `(0 <= arg1, (arg1 + 4) <= (data/bytes.bytes-len arg0)) => ((arg0: Bytes) -> ((arg1: I64) -> ((arg2: U32) -> Unit)))` | [data/bytes](data/bytes.md#v-bytes-store-le32-at) |
| `bytes-store-le64` | `((arg1 + 8) <= (data/bytes.bytes-len arg0)) => ((arg0: Bytes) -> ((arg1: Nat) -> ((arg2: U64) -> Unit)))` | [data/bytes](data/bytes.md#v-bytes-store-le64) |
| `bytes-store-le64-at` | `(0 <= arg1, (arg1 + 8) <= (data/bytes.bytes-len arg0)) => ((arg0: Bytes) -> ((arg1: I64) -> ((arg2: U64) -> Unit)))` | [data/bytes](data/bytes.md#v-bytes-store-le64-at) |
| `bytes-store-u128` | `((arg1 + 16) <= (data/bytes.bytes-len arg0)) => ((arg0: Bytes) -> ((arg1: Nat) -> ((arg2: U128) -> Unit)))` | [data/bytes](data/bytes.md#v-bytes-store-u128) |
| `bytes-store-u128-at` | `(0 <= arg1, (arg1 + 16) <= (data/bytes.bytes-len arg0)) => ((arg0: Bytes) -> ((arg1: I64) -> ((arg2: U128) -> Unit)))` | [data/bytes](data/bytes.md#v-bytes-store-u128-at) |
| `cat-options` | `forall (a: Type). ((data/core.List (data/core.Option a)) -> (data/core.List a))` | [data/option](data/option.md#v-cat-options) |
| `ceil-f32` | `F32 -> F32` | [data/machine](data/machine.md#v-ceil-f32) |
| `ceil-f64` | `F64 -> F64` | [data/machine](data/machine.md#v-ceil-f64) |
| `char-code` | `Char -> { r: Nat \| (0 <= r && r <= 1114111) }` | [data/char](data/char.md#v-char-code) |
| `char-from-code` | `(Nat -> (data/core.Option Char))` | [data/char](data/char.md#v-char-from-code) |
| `char-string` | `(Char -> data/string.String)` | [text/show](text/show.md#v-char-string) |
| `char-to-u32` | `c : Char -> { cinch-result: U32 \| ((0 <= cinch-result && cinch-result <= 1114111) && cinch-result == c) }` | [data/char](data/char.md#v-char-to-u32) |
| `checked-add-i16` | `(I16 -> (I16 -> (data/core.Option I16)))` | [data/machine](data/machine.md#v-checked-add-i16) |
| `checked-add-i32` | `(I32 -> (I32 -> (data/core.Option I32)))` | [data/machine](data/machine.md#v-checked-add-i32) |
| `checked-add-i64` | `(I64 -> (I64 -> (data/core.Option I64)))` | [data/machine](data/machine.md#v-checked-add-i64) |
| `checked-add-i8` | `(I8 -> (I8 -> (data/core.Option I8)))` | [data/machine](data/machine.md#v-checked-add-i8) |
| `checked-add-isize` | `(Isize -> (Isize -> (data/core.Option Isize)))` | [data/machine](data/machine.md#v-checked-add-isize) |
| `checked-add-u16` | `(U16 -> (U16 -> (data/core.Option U16)))` | [data/machine](data/machine.md#v-checked-add-u16) |
| `checked-add-u32` | `(U32 -> (U32 -> (data/core.Option U32)))` | [data/machine](data/machine.md#v-checked-add-u32) |
| `checked-add-u64` | `(U64 -> (U64 -> (data/core.Option U64)))` | [data/machine](data/machine.md#v-checked-add-u64) |
| `checked-add-u8` | `(U8 -> (U8 -> (data/core.Option U8)))` | [data/machine](data/machine.md#v-checked-add-u8) |
| `checked-add-usize` | `(Usize -> (Usize -> (data/core.Option Usize)))` | [data/machine](data/machine.md#v-checked-add-usize) |
| `checked-div` | `(Nat -> (Nat -> (data/core.Option Nat)))` | [data/nat](data/nat.md#v-checked-div) |
| `checked-div-i16` | `(I16 -> (I16 -> (data/core.Option I16)))` | [data/machine](data/machine.md#v-checked-div-i16) |
| `checked-div-i32` | `(I32 -> (I32 -> (data/core.Option I32)))` | [data/machine](data/machine.md#v-checked-div-i32) |
| `checked-div-i64` | `(I64 -> (I64 -> (data/core.Option I64)))` | [data/machine](data/machine.md#v-checked-div-i64) |
| `checked-div-i8` | `(I8 -> (I8 -> (data/core.Option I8)))` | [data/machine](data/machine.md#v-checked-div-i8) |
| `checked-div-isize` | `(Isize -> (Isize -> (data/core.Option Isize)))` | [data/machine](data/machine.md#v-checked-div-isize) |
| `checked-div-u16` | `(U16 -> (U16 -> (data/core.Option U16)))` | [data/machine](data/machine.md#v-checked-div-u16) |
| `checked-div-u32` | `(U32 -> (U32 -> (data/core.Option U32)))` | [data/machine](data/machine.md#v-checked-div-u32) |
| `checked-div-u64` | `(U64 -> (U64 -> (data/core.Option U64)))` | [data/machine](data/machine.md#v-checked-div-u64) |
| `checked-div-u8` | `(U8 -> (U8 -> (data/core.Option U8)))` | [data/machine](data/machine.md#v-checked-div-u8) |
| `checked-div-usize` | `(Usize -> (Usize -> (data/core.Option Usize)))` | [data/machine](data/machine.md#v-checked-div-usize) |
| `checked-f32-to-i16` | `(F32 -> (data/core.Option I16))` | [data/machine](data/machine.md#v-checked-f32-to-i16) |
| `checked-f32-to-i32` | `(F32 -> (data/core.Option I32))` | [data/machine](data/machine.md#v-checked-f32-to-i32) |
| `checked-f32-to-i64` | `(F32 -> (data/core.Option I64))` | [data/machine](data/machine.md#v-checked-f32-to-i64) |
| `checked-f32-to-i8` | `(F32 -> (data/core.Option I8))` | [data/machine](data/machine.md#v-checked-f32-to-i8) |
| `checked-f32-to-isize` | `(F32 -> (data/core.Option Isize))` | [data/machine](data/machine.md#v-checked-f32-to-isize) |
| `checked-f32-to-u16` | `(F32 -> (data/core.Option U16))` | [data/machine](data/machine.md#v-checked-f32-to-u16) |
| `checked-f32-to-u32` | `(F32 -> (data/core.Option U32))` | [data/machine](data/machine.md#v-checked-f32-to-u32) |
| `checked-f32-to-u64` | `(F32 -> (data/core.Option U64))` | [data/machine](data/machine.md#v-checked-f32-to-u64) |
| `checked-f32-to-u8` | `(F32 -> (data/core.Option U8))` | [data/machine](data/machine.md#v-checked-f32-to-u8) |
| `checked-f32-to-usize` | `(F32 -> (data/core.Option Usize))` | [data/machine](data/machine.md#v-checked-f32-to-usize) |
| `checked-f64-to-i16` | `(F64 -> (data/core.Option I16))` | [data/machine](data/machine.md#v-checked-f64-to-i16) |
| `checked-f64-to-i32` | `(F64 -> (data/core.Option I32))` | [data/machine](data/machine.md#v-checked-f64-to-i32) |
| `checked-f64-to-i64` | `(F64 -> (data/core.Option I64))` | [data/machine](data/machine.md#v-checked-f64-to-i64) |
| `checked-f64-to-i8` | `(F64 -> (data/core.Option I8))` | [data/machine](data/machine.md#v-checked-f64-to-i8) |
| `checked-f64-to-isize` | `(F64 -> (data/core.Option Isize))` | [data/machine](data/machine.md#v-checked-f64-to-isize) |
| `checked-f64-to-u16` | `(F64 -> (data/core.Option U16))` | [data/machine](data/machine.md#v-checked-f64-to-u16) |
| `checked-f64-to-u32` | `(F64 -> (data/core.Option U32))` | [data/machine](data/machine.md#v-checked-f64-to-u32) |
| `checked-f64-to-u64` | `(F64 -> (data/core.Option U64))` | [data/machine](data/machine.md#v-checked-f64-to-u64) |
| `checked-f64-to-u8` | `(F64 -> (data/core.Option U8))` | [data/machine](data/machine.md#v-checked-f64-to-u8) |
| `checked-f64-to-usize` | `(F64 -> (data/core.Option Usize))` | [data/machine](data/machine.md#v-checked-f64-to-usize) |
| `checked-i16-to-i16` | `(I16 -> (data/core.Option I16))` | [data/machine](data/machine.md#v-checked-i16-to-i16) |
| `checked-i16-to-i32` | `(I16 -> (data/core.Option I32))` | [data/machine](data/machine.md#v-checked-i16-to-i32) |
| `checked-i16-to-i64` | `(I16 -> (data/core.Option I64))` | [data/machine](data/machine.md#v-checked-i16-to-i64) |
| `checked-i16-to-i8` | `(I16 -> (data/core.Option I8))` | [data/machine](data/machine.md#v-checked-i16-to-i8) |
| `checked-i16-to-isize` | `(I16 -> (data/core.Option Isize))` | [data/machine](data/machine.md#v-checked-i16-to-isize) |
| `checked-i16-to-u16` | `(I16 -> (data/core.Option U16))` | [data/machine](data/machine.md#v-checked-i16-to-u16) |
| `checked-i16-to-u32` | `(I16 -> (data/core.Option U32))` | [data/machine](data/machine.md#v-checked-i16-to-u32) |
| `checked-i16-to-u64` | `(I16 -> (data/core.Option U64))` | [data/machine](data/machine.md#v-checked-i16-to-u64) |
| `checked-i16-to-u8` | `(I16 -> (data/core.Option U8))` | [data/machine](data/machine.md#v-checked-i16-to-u8) |
| `checked-i16-to-usize` | `(I16 -> (data/core.Option Usize))` | [data/machine](data/machine.md#v-checked-i16-to-usize) |
| `checked-i32-to-i16` | `(I32 -> (data/core.Option I16))` | [data/machine](data/machine.md#v-checked-i32-to-i16) |
| `checked-i32-to-i32` | `(I32 -> (data/core.Option I32))` | [data/machine](data/machine.md#v-checked-i32-to-i32) |
| `checked-i32-to-i64` | `(I32 -> (data/core.Option I64))` | [data/machine](data/machine.md#v-checked-i32-to-i64) |
| `checked-i32-to-i8` | `(I32 -> (data/core.Option I8))` | [data/machine](data/machine.md#v-checked-i32-to-i8) |
| `checked-i32-to-isize` | `(I32 -> (data/core.Option Isize))` | [data/machine](data/machine.md#v-checked-i32-to-isize) |
| `checked-i32-to-u16` | `(I32 -> (data/core.Option U16))` | [data/machine](data/machine.md#v-checked-i32-to-u16) |
| `checked-i32-to-u32` | `(I32 -> (data/core.Option U32))` | [data/machine](data/machine.md#v-checked-i32-to-u32) |
| `checked-i32-to-u64` | `(I32 -> (data/core.Option U64))` | [data/machine](data/machine.md#v-checked-i32-to-u64) |
| `checked-i32-to-u8` | `(I32 -> (data/core.Option U8))` | [data/machine](data/machine.md#v-checked-i32-to-u8) |
| `checked-i32-to-usize` | `(I32 -> (data/core.Option Usize))` | [data/machine](data/machine.md#v-checked-i32-to-usize) |
| `checked-i64-to-i16` | `(I64 -> (data/core.Option I16))` | [data/machine](data/machine.md#v-checked-i64-to-i16) |
| `checked-i64-to-i32` | `(I64 -> (data/core.Option I32))` | [data/machine](data/machine.md#v-checked-i64-to-i32) |
| `checked-i64-to-i64` | `(I64 -> (data/core.Option I64))` | [data/machine](data/machine.md#v-checked-i64-to-i64) |
| `checked-i64-to-i8` | `(I64 -> (data/core.Option I8))` | [data/machine](data/machine.md#v-checked-i64-to-i8) |
| `checked-i64-to-isize` | `(I64 -> (data/core.Option Isize))` | [data/machine](data/machine.md#v-checked-i64-to-isize) |
| `checked-i64-to-u16` | `(I64 -> (data/core.Option U16))` | [data/machine](data/machine.md#v-checked-i64-to-u16) |
| `checked-i64-to-u32` | `(I64 -> (data/core.Option U32))` | [data/machine](data/machine.md#v-checked-i64-to-u32) |
| `checked-i64-to-u64` | `(I64 -> (data/core.Option U64))` | [data/machine](data/machine.md#v-checked-i64-to-u64) |
| `checked-i64-to-u8` | `(I64 -> (data/core.Option U8))` | [data/machine](data/machine.md#v-checked-i64-to-u8) |
| `checked-i64-to-usize` | `(I64 -> (data/core.Option Usize))` | [data/machine](data/machine.md#v-checked-i64-to-usize) |
| `checked-i8-to-i16` | `(I8 -> (data/core.Option I16))` | [data/machine](data/machine.md#v-checked-i8-to-i16) |
| `checked-i8-to-i32` | `(I8 -> (data/core.Option I32))` | [data/machine](data/machine.md#v-checked-i8-to-i32) |
| `checked-i8-to-i64` | `(I8 -> (data/core.Option I64))` | [data/machine](data/machine.md#v-checked-i8-to-i64) |
| `checked-i8-to-i8` | `(I8 -> (data/core.Option I8))` | [data/machine](data/machine.md#v-checked-i8-to-i8) |
| `checked-i8-to-isize` | `(I8 -> (data/core.Option Isize))` | [data/machine](data/machine.md#v-checked-i8-to-isize) |
| `checked-i8-to-u16` | `(I8 -> (data/core.Option U16))` | [data/machine](data/machine.md#v-checked-i8-to-u16) |
| `checked-i8-to-u32` | `(I8 -> (data/core.Option U32))` | [data/machine](data/machine.md#v-checked-i8-to-u32) |
| `checked-i8-to-u64` | `(I8 -> (data/core.Option U64))` | [data/machine](data/machine.md#v-checked-i8-to-u64) |
| `checked-i8-to-u8` | `(I8 -> (data/core.Option U8))` | [data/machine](data/machine.md#v-checked-i8-to-u8) |
| `checked-i8-to-usize` | `(I8 -> (data/core.Option Usize))` | [data/machine](data/machine.md#v-checked-i8-to-usize) |
| `checked-int-to-i64` | `(Int -> (data/core.Option I64))` | [data/int](data/int.md#v-checked-int-to-i64) |
| `checked-isize-to-i16` | `(Isize -> (data/core.Option I16))` | [data/machine](data/machine.md#v-checked-isize-to-i16) |
| `checked-isize-to-i32` | `(Isize -> (data/core.Option I32))` | [data/machine](data/machine.md#v-checked-isize-to-i32) |
| `checked-isize-to-i64` | `(Isize -> (data/core.Option I64))` | [data/machine](data/machine.md#v-checked-isize-to-i64) |
| `checked-isize-to-i8` | `(Isize -> (data/core.Option I8))` | [data/machine](data/machine.md#v-checked-isize-to-i8) |
| `checked-isize-to-isize` | `(Isize -> (data/core.Option Isize))` | [data/machine](data/machine.md#v-checked-isize-to-isize) |
| `checked-isize-to-u16` | `(Isize -> (data/core.Option U16))` | [data/machine](data/machine.md#v-checked-isize-to-u16) |
| `checked-isize-to-u32` | `(Isize -> (data/core.Option U32))` | [data/machine](data/machine.md#v-checked-isize-to-u32) |
| `checked-isize-to-u64` | `(Isize -> (data/core.Option U64))` | [data/machine](data/machine.md#v-checked-isize-to-u64) |
| `checked-isize-to-u8` | `(Isize -> (data/core.Option U8))` | [data/machine](data/machine.md#v-checked-isize-to-u8) |
| `checked-isize-to-usize` | `(Isize -> (data/core.Option Usize))` | [data/machine](data/machine.md#v-checked-isize-to-usize) |
| `checked-mul-i16` | `(I16 -> (I16 -> (data/core.Option I16)))` | [data/machine](data/machine.md#v-checked-mul-i16) |
| `checked-mul-i32` | `(I32 -> (I32 -> (data/core.Option I32)))` | [data/machine](data/machine.md#v-checked-mul-i32) |
| `checked-mul-i64` | `(I64 -> (I64 -> (data/core.Option I64)))` | [data/machine](data/machine.md#v-checked-mul-i64) |
| `checked-mul-i8` | `(I8 -> (I8 -> (data/core.Option I8)))` | [data/machine](data/machine.md#v-checked-mul-i8) |
| `checked-mul-isize` | `(Isize -> (Isize -> (data/core.Option Isize)))` | [data/machine](data/machine.md#v-checked-mul-isize) |
| `checked-mul-u16` | `(U16 -> (U16 -> (data/core.Option U16)))` | [data/machine](data/machine.md#v-checked-mul-u16) |
| `checked-mul-u32` | `(U32 -> (U32 -> (data/core.Option U32)))` | [data/machine](data/machine.md#v-checked-mul-u32) |
| `checked-mul-u64` | `(U64 -> (U64 -> (data/core.Option U64)))` | [data/machine](data/machine.md#v-checked-mul-u64) |
| `checked-mul-u8` | `(U8 -> (U8 -> (data/core.Option U8)))` | [data/machine](data/machine.md#v-checked-mul-u8) |
| `checked-mul-usize` | `(Usize -> (Usize -> (data/core.Option Usize)))` | [data/machine](data/machine.md#v-checked-mul-usize) |
| `checked-nat-from-i64` | `(I64 -> (data/core.Option Nat))` | [data/nat](data/nat.md#v-checked-nat-from-i64) |
| `checked-nat-to-i64` | `(Nat -> (data/core.Option I64))` | [data/nat](data/nat.md#v-checked-nat-to-i64) |
| `checked-neg-i16` | `(I16 -> (data/core.Option I16))` | [data/machine](data/machine.md#v-checked-neg-i16) |
| `checked-neg-i32` | `(I32 -> (data/core.Option I32))` | [data/machine](data/machine.md#v-checked-neg-i32) |
| `checked-neg-i64` | `(I64 -> (data/core.Option I64))` | [data/machine](data/machine.md#v-checked-neg-i64) |
| `checked-neg-i8` | `(I8 -> (data/core.Option I8))` | [data/machine](data/machine.md#v-checked-neg-i8) |
| `checked-neg-isize` | `(Isize -> (data/core.Option Isize))` | [data/machine](data/machine.md#v-checked-neg-isize) |
| `checked-neg-u16` | `(U16 -> (data/core.Option U16))` | [data/machine](data/machine.md#v-checked-neg-u16) |
| `checked-neg-u32` | `(U32 -> (data/core.Option U32))` | [data/machine](data/machine.md#v-checked-neg-u32) |
| `checked-neg-u64` | `(U64 -> (data/core.Option U64))` | [data/machine](data/machine.md#v-checked-neg-u64) |
| `checked-neg-u8` | `(U8 -> (data/core.Option U8))` | [data/machine](data/machine.md#v-checked-neg-u8) |
| `checked-neg-usize` | `(Usize -> (data/core.Option Usize))` | [data/machine](data/machine.md#v-checked-neg-usize) |
| `checked-rem` | `(Nat -> (Nat -> (data/core.Option Nat)))` | [data/nat](data/nat.md#v-checked-rem) |
| `checked-rem-i16` | `(I16 -> (I16 -> (data/core.Option I16)))` | [data/machine](data/machine.md#v-checked-rem-i16) |
| `checked-rem-i32` | `(I32 -> (I32 -> (data/core.Option I32)))` | [data/machine](data/machine.md#v-checked-rem-i32) |
| `checked-rem-i64` | `(I64 -> (I64 -> (data/core.Option I64)))` | [data/machine](data/machine.md#v-checked-rem-i64) |
| `checked-rem-i8` | `(I8 -> (I8 -> (data/core.Option I8)))` | [data/machine](data/machine.md#v-checked-rem-i8) |
| `checked-rem-isize` | `(Isize -> (Isize -> (data/core.Option Isize)))` | [data/machine](data/machine.md#v-checked-rem-isize) |
| `checked-rem-u16` | `(U16 -> (U16 -> (data/core.Option U16)))` | [data/machine](data/machine.md#v-checked-rem-u16) |
| `checked-rem-u32` | `(U32 -> (U32 -> (data/core.Option U32)))` | [data/machine](data/machine.md#v-checked-rem-u32) |
| `checked-rem-u64` | `(U64 -> (U64 -> (data/core.Option U64)))` | [data/machine](data/machine.md#v-checked-rem-u64) |
| `checked-rem-u8` | `(U8 -> (U8 -> (data/core.Option U8)))` | [data/machine](data/machine.md#v-checked-rem-u8) |
| `checked-rem-usize` | `(Usize -> (Usize -> (data/core.Option Usize)))` | [data/machine](data/machine.md#v-checked-rem-usize) |
| `checked-shl-i16` | `(I16 -> (U32 -> (data/core.Option I16)))` | [data/machine](data/machine.md#v-checked-shl-i16) |
| `checked-shl-i32` | `(I32 -> (U32 -> (data/core.Option I32)))` | [data/machine](data/machine.md#v-checked-shl-i32) |
| `checked-shl-i64` | `(I64 -> (U32 -> (data/core.Option I64)))` | [data/machine](data/machine.md#v-checked-shl-i64) |
| `checked-shl-i8` | `(I8 -> (U32 -> (data/core.Option I8)))` | [data/machine](data/machine.md#v-checked-shl-i8) |
| `checked-shl-isize` | `(Isize -> (U32 -> (data/core.Option Isize)))` | [data/machine](data/machine.md#v-checked-shl-isize) |
| `checked-shl-u16` | `(U16 -> (U32 -> (data/core.Option U16)))` | [data/machine](data/machine.md#v-checked-shl-u16) |
| `checked-shl-u32` | `(U32 -> (U32 -> (data/core.Option U32)))` | [data/machine](data/machine.md#v-checked-shl-u32) |
| `checked-shl-u64` | `(U64 -> (U32 -> (data/core.Option U64)))` | [data/machine](data/machine.md#v-checked-shl-u64) |
| `checked-shl-u8` | `(U8 -> (U32 -> (data/core.Option U8)))` | [data/machine](data/machine.md#v-checked-shl-u8) |
| `checked-shl-usize` | `(Usize -> (U32 -> (data/core.Option Usize)))` | [data/machine](data/machine.md#v-checked-shl-usize) |
| `checked-shr-i16` | `(I16 -> (U32 -> (data/core.Option I16)))` | [data/machine](data/machine.md#v-checked-shr-i16) |
| `checked-shr-i32` | `(I32 -> (U32 -> (data/core.Option I32)))` | [data/machine](data/machine.md#v-checked-shr-i32) |
| `checked-shr-i64` | `(I64 -> (U32 -> (data/core.Option I64)))` | [data/machine](data/machine.md#v-checked-shr-i64) |
| `checked-shr-i8` | `(I8 -> (U32 -> (data/core.Option I8)))` | [data/machine](data/machine.md#v-checked-shr-i8) |
| `checked-shr-isize` | `(Isize -> (U32 -> (data/core.Option Isize)))` | [data/machine](data/machine.md#v-checked-shr-isize) |
| `checked-shr-u16` | `(U16 -> (U32 -> (data/core.Option U16)))` | [data/machine](data/machine.md#v-checked-shr-u16) |
| `checked-shr-u32` | `(U32 -> (U32 -> (data/core.Option U32)))` | [data/machine](data/machine.md#v-checked-shr-u32) |
| `checked-shr-u64` | `(U64 -> (U32 -> (data/core.Option U64)))` | [data/machine](data/machine.md#v-checked-shr-u64) |
| `checked-shr-u8` | `(U8 -> (U32 -> (data/core.Option U8)))` | [data/machine](data/machine.md#v-checked-shr-u8) |
| `checked-shr-usize` | `(Usize -> (U32 -> (data/core.Option Usize)))` | [data/machine](data/machine.md#v-checked-shr-usize) |
| `checked-sub` | `(Nat -> (Nat -> (data/core.Option Nat)))` | [data/nat](data/nat.md#v-checked-sub) |
| `checked-sub-i16` | `(I16 -> (I16 -> (data/core.Option I16)))` | [data/machine](data/machine.md#v-checked-sub-i16) |
| `checked-sub-i32` | `(I32 -> (I32 -> (data/core.Option I32)))` | [data/machine](data/machine.md#v-checked-sub-i32) |
| `checked-sub-i64` | `(I64 -> (I64 -> (data/core.Option I64)))` | [data/machine](data/machine.md#v-checked-sub-i64) |
| `checked-sub-i8` | `(I8 -> (I8 -> (data/core.Option I8)))` | [data/machine](data/machine.md#v-checked-sub-i8) |
| `checked-sub-isize` | `(Isize -> (Isize -> (data/core.Option Isize)))` | [data/machine](data/machine.md#v-checked-sub-isize) |
| `checked-sub-u16` | `(U16 -> (U16 -> (data/core.Option U16)))` | [data/machine](data/machine.md#v-checked-sub-u16) |
| `checked-sub-u32` | `(U32 -> (U32 -> (data/core.Option U32)))` | [data/machine](data/machine.md#v-checked-sub-u32) |
| `checked-sub-u64` | `(U64 -> (U64 -> (data/core.Option U64)))` | [data/machine](data/machine.md#v-checked-sub-u64) |
| `checked-sub-u8` | `(U8 -> (U8 -> (data/core.Option U8)))` | [data/machine](data/machine.md#v-checked-sub-u8) |
| `checked-sub-usize` | `(Usize -> (Usize -> (data/core.Option Usize)))` | [data/machine](data/machine.md#v-checked-sub-usize) |
| `checked-u16-to-i16` | `(U16 -> (data/core.Option I16))` | [data/machine](data/machine.md#v-checked-u16-to-i16) |
| `checked-u16-to-i32` | `(U16 -> (data/core.Option I32))` | [data/machine](data/machine.md#v-checked-u16-to-i32) |
| `checked-u16-to-i64` | `(U16 -> (data/core.Option I64))` | [data/machine](data/machine.md#v-checked-u16-to-i64) |
| `checked-u16-to-i8` | `(U16 -> (data/core.Option I8))` | [data/machine](data/machine.md#v-checked-u16-to-i8) |
| `checked-u16-to-isize` | `(U16 -> (data/core.Option Isize))` | [data/machine](data/machine.md#v-checked-u16-to-isize) |
| `checked-u16-to-u16` | `(U16 -> (data/core.Option U16))` | [data/machine](data/machine.md#v-checked-u16-to-u16) |
| `checked-u16-to-u32` | `(U16 -> (data/core.Option U32))` | [data/machine](data/machine.md#v-checked-u16-to-u32) |
| `checked-u16-to-u64` | `(U16 -> (data/core.Option U64))` | [data/machine](data/machine.md#v-checked-u16-to-u64) |
| `checked-u16-to-u8` | `(U16 -> (data/core.Option U8))` | [data/machine](data/machine.md#v-checked-u16-to-u8) |
| `checked-u16-to-usize` | `(U16 -> (data/core.Option Usize))` | [data/machine](data/machine.md#v-checked-u16-to-usize) |
| `checked-u32-to-i16` | `(U32 -> (data/core.Option I16))` | [data/machine](data/machine.md#v-checked-u32-to-i16) |
| `checked-u32-to-i32` | `(U32 -> (data/core.Option I32))` | [data/machine](data/machine.md#v-checked-u32-to-i32) |
| `checked-u32-to-i64` | `(U32 -> (data/core.Option I64))` | [data/machine](data/machine.md#v-checked-u32-to-i64) |
| `checked-u32-to-i8` | `(U32 -> (data/core.Option I8))` | [data/machine](data/machine.md#v-checked-u32-to-i8) |
| `checked-u32-to-isize` | `(U32 -> (data/core.Option Isize))` | [data/machine](data/machine.md#v-checked-u32-to-isize) |
| `checked-u32-to-u16` | `(U32 -> (data/core.Option U16))` | [data/machine](data/machine.md#v-checked-u32-to-u16) |
| `checked-u32-to-u32` | `(U32 -> (data/core.Option U32))` | [data/machine](data/machine.md#v-checked-u32-to-u32) |
| `checked-u32-to-u64` | `(U32 -> (data/core.Option U64))` | [data/machine](data/machine.md#v-checked-u32-to-u64) |
| `checked-u32-to-u8` | `(U32 -> (data/core.Option U8))` | [data/machine](data/machine.md#v-checked-u32-to-u8) |
| `checked-u32-to-usize` | `(U32 -> (data/core.Option Usize))` | [data/machine](data/machine.md#v-checked-u32-to-usize) |
| `checked-u64-to-i16` | `(U64 -> (data/core.Option I16))` | [data/machine](data/machine.md#v-checked-u64-to-i16) |
| `checked-u64-to-i32` | `(U64 -> (data/core.Option I32))` | [data/machine](data/machine.md#v-checked-u64-to-i32) |
| `checked-u64-to-i64` | `(U64 -> (data/core.Option I64))` | [data/machine](data/machine.md#v-checked-u64-to-i64) |
| `checked-u64-to-i8` | `(U64 -> (data/core.Option I8))` | [data/machine](data/machine.md#v-checked-u64-to-i8) |
| `checked-u64-to-isize` | `(U64 -> (data/core.Option Isize))` | [data/machine](data/machine.md#v-checked-u64-to-isize) |
| `checked-u64-to-u16` | `(U64 -> (data/core.Option U16))` | [data/machine](data/machine.md#v-checked-u64-to-u16) |
| `checked-u64-to-u32` | `(U64 -> (data/core.Option U32))` | [data/machine](data/machine.md#v-checked-u64-to-u32) |
| `checked-u64-to-u64` | `(U64 -> (data/core.Option U64))` | [data/machine](data/machine.md#v-checked-u64-to-u64) |
| `checked-u64-to-u8` | `(U64 -> (data/core.Option U8))` | [data/machine](data/machine.md#v-checked-u64-to-u8) |
| `checked-u64-to-usize` | `(U64 -> (data/core.Option Usize))` | [data/machine](data/machine.md#v-checked-u64-to-usize) |
| `checked-u8-to-i16` | `(U8 -> (data/core.Option I16))` | [data/machine](data/machine.md#v-checked-u8-to-i16) |
| `checked-u8-to-i32` | `(U8 -> (data/core.Option I32))` | [data/machine](data/machine.md#v-checked-u8-to-i32) |
| `checked-u8-to-i64` | `(U8 -> (data/core.Option I64))` | [data/machine](data/machine.md#v-checked-u8-to-i64) |
| `checked-u8-to-i8` | `(U8 -> (data/core.Option I8))` | [data/machine](data/machine.md#v-checked-u8-to-i8) |
| `checked-u8-to-isize` | `(U8 -> (data/core.Option Isize))` | [data/machine](data/machine.md#v-checked-u8-to-isize) |
| `checked-u8-to-u16` | `(U8 -> (data/core.Option U16))` | [data/machine](data/machine.md#v-checked-u8-to-u16) |
| `checked-u8-to-u32` | `(U8 -> (data/core.Option U32))` | [data/machine](data/machine.md#v-checked-u8-to-u32) |
| `checked-u8-to-u64` | `(U8 -> (data/core.Option U64))` | [data/machine](data/machine.md#v-checked-u8-to-u64) |
| `checked-u8-to-u8` | `(U8 -> (data/core.Option U8))` | [data/machine](data/machine.md#v-checked-u8-to-u8) |
| `checked-u8-to-usize` | `(U8 -> (data/core.Option Usize))` | [data/machine](data/machine.md#v-checked-u8-to-usize) |
| `checked-usize-to-i16` | `(Usize -> (data/core.Option I16))` | [data/machine](data/machine.md#v-checked-usize-to-i16) |
| `checked-usize-to-i32` | `(Usize -> (data/core.Option I32))` | [data/machine](data/machine.md#v-checked-usize-to-i32) |
| `checked-usize-to-i64` | `(Usize -> (data/core.Option I64))` | [data/machine](data/machine.md#v-checked-usize-to-i64) |
| `checked-usize-to-i8` | `(Usize -> (data/core.Option I8))` | [data/machine](data/machine.md#v-checked-usize-to-i8) |
| `checked-usize-to-isize` | `(Usize -> (data/core.Option Isize))` | [data/machine](data/machine.md#v-checked-usize-to-isize) |
| `checked-usize-to-u16` | `(Usize -> (data/core.Option U16))` | [data/machine](data/machine.md#v-checked-usize-to-u16) |
| `checked-usize-to-u32` | `(Usize -> (data/core.Option U32))` | [data/machine](data/machine.md#v-checked-usize-to-u32) |
| `checked-usize-to-u64` | `(Usize -> (data/core.Option U64))` | [data/machine](data/machine.md#v-checked-usize-to-u64) |
| `checked-usize-to-u8` | `(Usize -> (data/core.Option U8))` | [data/machine](data/machine.md#v-checked-usize-to-u8) |
| `checked-usize-to-usize` | `(Usize -> (data/core.Option Usize))` | [data/machine](data/machine.md#v-checked-usize-to-usize) |
| `compare-bytes-from` | `Bytes -> Bytes -> Nat -> I64` | [data/string](data/string.md#v-compare-bytes-from) |
| `comparing` | `forall (a: Type) (b: Type). (ord: relation/ord.Ord b) => ((a -> b) -> (a -> (a -> data/ordering.Ordering)))` | [relation/ord](relation/ord.md#v-comparing) |
| `compose` | `forall (a: Type) (b: Type) (c: Type). ((b -> c) -> ((a -> b) -> (a -> c)))` | [function/combinators](function/combinators.md#v-compose) |
| `const` | `forall (a: Type) (b: Type). (a -> (b -> a))` | [function/combinators](function/combinators.md#v-const) |
| `copy-bytes-into` | `((arg2 + arg4) <= (data/bytes.bytes-len arg0), (arg3 + arg4) <= (data/bytes.bytes-len arg1)) => ((arg0: Bytes) -> ((arg1: Bytes) -> ((arg2: Nat) -> ((arg3: Nat) -> ((arg4: Nat) -> Unit)))))` | [data/string](data/string.md#v-copy-bytes-into) |
| `copysign-f32` | `F32 -> F32 -> F32` | [data/machine](data/machine.md#v-copysign-f32) |
| `copysign-f64` | `F64 -> F64 -> F64` | [data/machine](data/machine.md#v-copysign-f64) |
| `count-ones-i16` | `I16 -> { cinch-result: U32 \| (0 <= cinch-result && cinch-result <= 16) }` | [prim/machine](prim/machine.md#v-count-ones-i16) |
| `count-ones-i32` | `I32 -> { cinch-result: U32 \| (0 <= cinch-result && cinch-result <= 32) }` | [prim/machine](prim/machine.md#v-count-ones-i32) |
| `count-ones-i64` | `I64 -> { cinch-result: U32 \| (0 <= cinch-result && cinch-result <= 64) }` | [prim/machine](prim/machine.md#v-count-ones-i64) |
| `count-ones-i8` | `I8 -> { cinch-result: U32 \| (0 <= cinch-result && cinch-result <= 8) }` | [prim/machine](prim/machine.md#v-count-ones-i8) |
| `count-ones-isize` | `Isize -> U32` | [data/machine](data/machine.md#v-count-ones-isize) |
| `count-ones-u16` | `U16 -> { cinch-result: U32 \| (0 <= cinch-result && cinch-result <= 16) }` | [prim/machine](prim/machine.md#v-count-ones-u16) |
| `count-ones-u32` | `U32 -> { cinch-result: U32 \| (0 <= cinch-result && cinch-result <= 32) }` | [prim/machine](prim/machine.md#v-count-ones-u32) |
| `count-ones-u64` | `U64 -> { cinch-result: U32 \| (0 <= cinch-result && cinch-result <= 64) }` | [prim/machine](prim/machine.md#v-count-ones-u64) |
| `count-ones-u8` | `U8 -> { cinch-result: U32 \| (0 <= cinch-result && cinch-result <= 8) }` | [prim/machine](prim/machine.md#v-count-ones-u8) |
| `count-ones-usize` | `Usize -> U32` | [data/machine](data/machine.md#v-count-ones-usize) |
| `current-module` | `(site: data/reflect.RuleSite) => data/reflect.ModulePath` | [data/reflect](data/reflect.md#v-current-module) |
| `current-span` | `(site: data/reflect.RuleSite) => data/reflect.Span` | [data/reflect](data/reflect.md#v-current-span) |
| `curry` | `forall (a: Type) (b: Type) (c: Type). (((a, b) -> c) -> (a -> (b -> c)))` | [function/combinators](function/combinators.md#v-curry) |
| `cycle` | `forall (a: Type). (Nat -> ((data/core.List a) -> (data/core.List a)))` | [data/list](data/list.md#v-cycle) |
| `de-morgan-and` | `((a: Bool) -> ((b: Bool) -> (data/bool.not (data/bool.and a b)) == (data/bool.or (data/bool.not a) (data/bool.not b))))` | [data/bool](data/bool.md#v-de-morgan-and) |
| `de-morgan-or` | `((a: Bool) -> ((b: Bool) -> (data/bool.not (data/bool.or a b)) == (data/bool.and (data/bool.not a) (data/bool.not b))))` | [data/bool](data/bool.md#v-de-morgan-or) |
| `detect-vec-u32` | `(Unit -> (data/core.Option (data/target.VecU32Target data/target.AVX2_256 data/target.EightLanes)))` | [data/target](data/target.md#v-detect-vec-u32) |
| `digit-value` | `(Char -> (data/core.Option Nat))` | [data/char](data/char.md#v-digit-value) |
| `div-f32` | `F32 -> F32 -> F32` | [data/machine](data/machine.md#v-div-f32) |
| `div-f64` | `F64 -> F64 -> F64` | [data/machine](data/machine.md#v-div-f64) |
| `div-finite-f32` | `x : { cinch-result: F32 \| Finite cinch-result } -> y : { cinch-result: F32 \| (Finite cinch-result && NonZero cinch-result) } -> { cinch-result: F32 \| NotNaN cinch-result }` | [data/machine](data/machine.md#v-div-finite-f32) |
| `div-finite-f64` | `x : { cinch-result: F64 \| Finite cinch-result } -> y : { cinch-result: F64 \| (Finite cinch-result && NonZero cinch-result) } -> { cinch-result: F64 \| NotNaN cinch-result }` | [data/machine](data/machine.md#v-div-finite-f64) |
| `div-u16` | `arg1 /= 0 => arg0 : U16 -> arg1 : U16 -> U16` | [data/machine](data/machine.md#v-div-u16) |
| `div-u32` | `arg1 /= 0 => arg0 : U32 -> arg1 : U32 -> U32` | [data/machine](data/machine.md#v-div-u32) |
| `div-u64` | `arg1 /= 0 => arg0 : U64 -> arg1 : U64 -> U64` | [data/machine](data/machine.md#v-div-u64) |
| `div-u8` | `arg1 /= 0 => arg0 : U8 -> arg1 : U8 -> U8` | [data/machine](data/machine.md#v-div-u8) |
| `div-usize` | `arg1 /= 0 => arg0 : Usize -> arg1 : Usize -> Usize` | [data/machine](data/machine.md#v-div-usize) |
| `drop` | `forall (a: Type). (Nat -> ((data/core.List a) -> (data/core.List a)))` | [data/list](data/list.md#v-drop) |
| `either` | `forall (e: Type) (a: Type) (b: Type). ((e -> b) -> ((a -> b) -> ((data/core.Result e a) -> b)))` | [data/result](data/result.md#v-either) |
| `either-err` | `forall e a b. ((f: (e -> b)) -> ((g: (a -> b)) -> ((err: e) -> (data/result.either @(e) @(a) @(b) f g (data/core.Err @(e) @(a) err)) == (f err))))` | [data/result](data/result.md#v-either-err) |
| `either-ok` | `forall e a b. ((f: (e -> b)) -> ((g: (a -> b)) -> ((x: a) -> (data/result.either @(e) @(a) @(b) f g (data/core.Ok @(e) @(a) x)) == (g x))))` | [data/result](data/result.md#v-either-ok) |
| `elem-index` | `forall (a: Type). (eq: relation/eq.Eq a) => (a -> ((data/core.List a) -> (data/core.Option Nat)))` | [data/list](data/list.md#v-elem-index) |
| `empty-string` | `data/string.String` | [data/string](data/string.md#v-empty-string) |
| `enum-from-then-to` | `forall (a: Type). (e: data/enum.Enum a) => (a -> (a -> (a -> (data/core.List a))))` | [data/enum](data/enum.md#v-enum-from-then-to) |
| `enum-from-to` | `forall (a: Type). (e: data/enum.Enum a) => (a -> (a -> (data/core.List a)))` | [data/enum](data/enum.md#v-enum-from-to) |
| `eq-char` | `Char -> Char -> Bool` | [data/char](data/char.md#v-eq-char) |
| `eq-i16` | `I16 -> I16 -> Bool` | [prim/machine](prim/machine.md#v-eq-i16) |
| `eq-i32` | `I32 -> I32 -> Bool` | [prim/machine](prim/machine.md#v-eq-i32) |
| `eq-i64` | `I64 -> I64 -> Bool` | [prim/machine](prim/machine.md#v-eq-i64) |
| `eq-i8` | `I8 -> I8 -> Bool` | [prim/machine](prim/machine.md#v-eq-i8) |
| `eq-isize` | `Isize -> Isize -> Bool` | [data/machine](data/machine.md#v-eq-isize) |
| `eq-u16` | `U16 -> U16 -> Bool` | [prim/machine](prim/machine.md#v-eq-u16) |
| `eq-u32` | `U32 -> U32 -> Bool` | [prim/machine](prim/machine.md#v-eq-u32) |
| `eq-u64` | `U64 -> U64 -> Bool` | [prim/machine](prim/machine.md#v-eq-u64) |
| `eq-u8` | `U8 -> U8 -> Bool` | [prim/machine](prim/machine.md#v-eq-u8) |
| `eq-usize` | `Usize -> Usize -> Bool` | [data/machine](data/machine.md#v-eq-usize) |
| `errors` | `forall (e: Type) (a: Type). ((data/core.List (data/core.Result e a)) -> (data/core.List e))` | [data/result](data/result.md#v-errors) |
| `f32-bits` | `F32 -> U32` | [data/machine](data/machine.md#v-f32-bits) |
| `f32-from-bits` | `U32 -> F32` | [data/machine](data/machine.md#v-f32-from-bits) |
| `f32-to-f32` | `F32 -> F32` | [data/machine](data/machine.md#v-f32-to-f32) |
| `f32-to-f64` | `F32 -> F64` | [prim/machine](prim/machine.md#v-f32-to-f64) |
| `f32-to-i32` | `{ r: F32 \| (-2147483648 <= r && r <= 2147483520) } -> I32` | [data/machine](data/machine.md#v-f32-to-i32) |
| `f64-bits` | `F64 -> U64` | [data/machine](data/machine.md#v-f64-bits) |
| `f64-from-bits` | `U64 -> F64` | [data/machine](data/machine.md#v-f64-from-bits) |
| `f64-from-decimal` | `Bytes -> F64` | [data/machine](data/machine.md#v-f64-from-decimal) |
| `f64-to-decimal` | `F64 -> Bytes` | [data/machine](data/machine.md#v-f64-to-decimal) |
| `f64-to-f32` | `F64 -> F32` | [prim/machine](prim/machine.md#v-f64-to-f32) |
| `f64-to-f64` | `F64 -> F64` | [data/machine](data/machine.md#v-f64-to-f64) |
| `f64-to-i32` | `{ r: F64 \| (-2147483648 <= r && r <= 2147483647) } -> I32` | [data/machine](data/machine.md#v-f64-to-i32) |
| `f64-to-i64` | `{ r: F64 \| (-9223372036854775808 <= r && r <= 9223372036854774784) } -> I64` | [data/machine](data/machine.md#v-f64-to-i64) |
| `f64-to-u32` | `{ r: F64 \| (0 <= r && r <= 4294967295) } -> U32` | [data/machine](data/machine.md#v-f64-to-u32) |
| `feq-f32` | `F32 -> F32 -> Bool` | [data/machine](data/machine.md#v-feq-f32) |
| `feq-f64` | `F64 -> F64 -> Bool` | [data/machine](data/machine.md#v-feq-f64) |
| `fetch` | `forall (r: Region). (effect/concurrent.Request -> [IO r] (data/core.Result effect/concurrent.LoadError Bytes))` | [effect/concurrent](effect/concurrent.md#v-fetch) |
| `fge-f32` | `F32 -> F32 -> Bool` | [data/machine](data/machine.md#v-fge-f32) |
| `fge-f64` | `F64 -> F64 -> Bool` | [data/machine](data/machine.md#v-fge-f64) |
| `fgt-f32` | `F32 -> F32 -> Bool` | [data/machine](data/machine.md#v-fgt-f32) |
| `fgt-f64` | `F64 -> F64 -> Bool` | [data/machine](data/machine.md#v-fgt-f64) |
| `find` | `forall (a: Type). ((a -> Bool) -> ((data/core.List a) -> (data/core.Option a)))` | [data/list](data/list.md#v-find) |
| `find-index` | `forall (a: Type). ((a -> Bool) -> ((data/core.List a) -> (data/core.Option Nat)))` | [data/list](data/list.md#v-find-index) |
| `fle-f32` | `F32 -> F32 -> Bool` | [data/machine](data/machine.md#v-fle-f32) |
| `fle-f64` | `F64 -> F64 -> Bool` | [data/machine](data/machine.md#v-fle-f64) |
| `flip` | `forall (a: Type) (b: Type) (c: Type). ((a -> (b -> c)) -> (b -> (a -> c)))` | [function/combinators](function/combinators.md#v-flip) |
| `floor-f32` | `F32 -> F32` | [data/machine](data/machine.md#v-floor-f32) |
| `floor-f64` | `F64 -> F64` | [data/machine](data/machine.md#v-floor-f64) |
| `flt-f32` | `F32 -> F32 -> Bool` | [data/machine](data/machine.md#v-flt-f32) |
| `flt-f64` | `F64 -> F64 -> Bool` | [data/machine](data/machine.md#v-flt-f64) |
| `fne-f32` | `F32 -> F32 -> Bool` | [data/machine](data/machine.md#v-fne-f32) |
| `fne-f64` | `F64 -> F64 -> Bool` | [data/machine](data/machine.md#v-fne-f64) |
| `fold-left1` | `forall (a: Type). ((a -> (a -> a)) -> ((data/core.List a) -> (data/core.Option a)))` | [data/list](data/list.md#v-fold-left1) |
| `fold-right1` | `forall (a: Type). ((a -> (a -> a)) -> ((data/core.List a) -> (data/core.Option a)))` | [data/list](data/list.md#v-fold-right1) |
| `foldr` | `forall (a: Type) (b: Type). ((a -> (b -> b)) -> (b -> ((data/core.List a) -> b)))` | [data/list](data/list.md#v-foldr) |
| `from-option` | `forall (a: Type). (a -> ((data/core.Option a) -> a))` | [data/option](data/option.md#v-from-option) |
| `from-option-none` | `forall a. ((d: a) -> (data/option.from-option @(a) d data/core.None @(a)) == d)` | [data/option](data/option.md#v-from-option-none) |
| `from-option-some` | `forall a. ((d: a) -> ((x: a) -> (data/option.from-option @(a) d (data/core.Some @(a) x)) == x))` | [data/option](data/option.md#v-from-option-some) |
| `from-result` | `forall (e: Type) (a: Type). (a -> ((data/core.Result e a) -> a))` | [data/result](data/result.md#v-from-result) |
| `from-result-err` | `forall e a. ((d: a) -> ((err: e) -> (data/result.from-result @(e) @(a) d (data/core.Err @(e) @(a) err)) == d))` | [data/result](data/result.md#v-from-result-err) |
| `from-result-ok` | `forall e a. ((d: a) -> ((err: e) -> ((x: a) -> (data/result.from-result @(e) @(a) d (data/result.option-to-result @(e) @(a) err (data/core.Some @(a) x))) == x)))` | [data/result](data/result.md#v-from-result-ok) |
| `fst` | `forall (a: Type) (b: Type). ((a, b) -> a)` | [function/combinators](function/combinators.md#v-fst) |
| `ge-char` | `Char -> Char -> Bool` | [data/char](data/char.md#v-ge-char) |
| `ge-i16` | `I16 -> I16 -> Bool` | [prim/machine](prim/machine.md#v-ge-i16) |
| `ge-i32` | `I32 -> I32 -> Bool` | [prim/machine](prim/machine.md#v-ge-i32) |
| `ge-i64` | `I64 -> I64 -> Bool` | [prim/machine](prim/machine.md#v-ge-i64) |
| `ge-i8` | `I8 -> I8 -> Bool` | [prim/machine](prim/machine.md#v-ge-i8) |
| `ge-isize` | `Isize -> Isize -> Bool` | [data/machine](data/machine.md#v-ge-isize) |
| `ge-u16` | `U16 -> U16 -> Bool` | [prim/machine](prim/machine.md#v-ge-u16) |
| `ge-u32` | `U32 -> U32 -> Bool` | [prim/machine](prim/machine.md#v-ge-u32) |
| `ge-u64` | `U64 -> U64 -> Bool` | [prim/machine](prim/machine.md#v-ge-u64) |
| `ge-u8` | `U8 -> U8 -> Bool` | [prim/machine](prim/machine.md#v-ge-u8) |
| `ge-usize` | `Usize -> Usize -> Bool` | [data/machine](data/machine.md#v-ge-usize) |
| `group-by` | `forall (a: Type). ((a -> (a -> Bool)) -> ((data/core.List a) -> (data/core.List (data/core.List a))))` | [data/list](data/list.md#v-group-by) |
| `gt-char` | `Char -> Char -> Bool` | [data/char](data/char.md#v-gt-char) |
| `gt-i16` | `I16 -> I16 -> Bool` | [prim/machine](prim/machine.md#v-gt-i16) |
| `gt-i32` | `I32 -> I32 -> Bool` | [prim/machine](prim/machine.md#v-gt-i32) |
| `gt-i64` | `I64 -> I64 -> Bool` | [prim/machine](prim/machine.md#v-gt-i64) |
| `gt-i8` | `I8 -> I8 -> Bool` | [prim/machine](prim/machine.md#v-gt-i8) |
| `gt-isize` | `Isize -> Isize -> Bool` | [data/machine](data/machine.md#v-gt-isize) |
| `gt-u16` | `U16 -> U16 -> Bool` | [prim/machine](prim/machine.md#v-gt-u16) |
| `gt-u32` | `U32 -> U32 -> Bool` | [prim/machine](prim/machine.md#v-gt-u32) |
| `gt-u64` | `U64 -> U64 -> Bool` | [prim/machine](prim/machine.md#v-gt-u64) |
| `gt-u8` | `U8 -> U8 -> Bool` | [prim/machine](prim/machine.md#v-gt-u8) |
| `gt-usize` | `Usize -> Usize -> Bool` | [data/machine](data/machine.md#v-gt-usize) |
| `head` | `forall (a: Type). ((data/core.List a) -> (data/core.Option a))` | [data/list](data/list.md#v-head) |
| `head-cons` | `forall a. ((x: a) -> ((xs: data/core.List a) -> (data/list.head @(a) (data/core.Cons @(a) x xs)) == (data/core.Some @(a) x)))` | [data/list](data/list.md#v-head-cons) |
| `hex-digit-value` | `(Char -> (data/core.Option Nat))` | [data/char](data/char.md#v-hex-digit-value) |
| `i16-from-be` | `I16 -> I16` | [data/machine](data/machine.md#v-i16-from-be) |
| `i16-from-le` | `I16 -> I16` | [data/machine](data/machine.md#v-i16-from-le) |
| `i16-to-be` | `I16 -> I16` | [data/machine](data/machine.md#v-i16-to-be) |
| `i16-to-f32` | `I16 -> F32` | [prim/machine](prim/machine.md#v-i16-to-f32) |
| `i16-to-f64` | `I16 -> F64` | [prim/machine](prim/machine.md#v-i16-to-f64) |
| `i16-to-i16` | `I16 -> I16` | [data/machine](data/machine.md#v-i16-to-i16) |
| `i16-to-i32` | `x : I16 -> { cinch-result: I32 \| ((-32768 <= cinch-result && cinch-result <= 32767) && cinch-result == x) }` | [prim/machine](prim/machine.md#v-i16-to-i32) |
| `i16-to-i64` | `x : I16 -> { cinch-result: I64 \| ((-32768 <= cinch-result && cinch-result <= 32767) && cinch-result == x) }` | [prim/machine](prim/machine.md#v-i16-to-i64) |
| `i16-to-isize` | `x : I16 -> { cinch-result: Isize \| ((-32768 <= cinch-result && cinch-result <= 32767) && cinch-result == x) }` | [prim/machine](prim/machine.md#v-i16-to-isize) |
| `i16-to-le` | `I16 -> I16` | [data/machine](data/machine.md#v-i16-to-le) |
| `i32-from-be` | `I32 -> I32` | [data/machine](data/machine.md#v-i32-from-be) |
| `i32-from-le` | `I32 -> I32` | [data/machine](data/machine.md#v-i32-from-le) |
| `i32-to-be` | `I32 -> I32` | [data/machine](data/machine.md#v-i32-to-be) |
| `i32-to-f32` | `I32 -> F32` | [prim/machine](prim/machine.md#v-i32-to-f32) |
| `i32-to-f64` | `I32 -> F64` | [prim/machine](prim/machine.md#v-i32-to-f64) |
| `i32-to-i32` | `I32 -> I32` | [data/machine](data/machine.md#v-i32-to-i32) |
| `i32-to-i64` | `x : I32 -> { cinch-result: I64 \| ((-2147483648 <= cinch-result && cinch-result <= 2147483647) && cinch-result == x) }` | [prim/machine](prim/machine.md#v-i32-to-i64) |
| `i32-to-isize` | `x : I32 -> { cinch-result: Isize \| ((-2147483648 <= cinch-result && cinch-result <= 2147483647) && cinch-result == x) }` | [prim/machine](prim/machine.md#v-i32-to-isize) |
| `i32-to-le` | `I32 -> I32` | [data/machine](data/machine.md#v-i32-to-le) |
| `i64-from-be` | `I64 -> I64` | [data/machine](data/machine.md#v-i64-from-be) |
| `i64-from-le` | `I64 -> I64` | [data/machine](data/machine.md#v-i64-from-le) |
| `i64-le-byte` | `I64 -> U32 -> { r: Nat \| (0 <= r && r <= 255) }` | [data/machine](data/machine.md#v-i64-le-byte) |
| `i64-to-be` | `I64 -> I64` | [data/machine](data/machine.md#v-i64-to-be) |
| `i64-to-f32` | `I64 -> F32` | [prim/machine](prim/machine.md#v-i64-to-f32) |
| `i64-to-f64` | `I64 -> F64` | [prim/machine](prim/machine.md#v-i64-to-f64) |
| `i64-to-i64` | `I64 -> I64` | [data/machine](data/machine.md#v-i64-to-i64) |
| `i64-to-isize` | `x : { cinch-result: I64 \| (-2147483648 <= cinch-result && cinch-result <= 2147483647) } -> { cinch-result: Isize \| cinch-result == x }` | [prim/machine](prim/machine.md#v-i64-to-isize) |
| `i64-to-le` | `I64 -> I64` | [data/machine](data/machine.md#v-i64-to-le) |
| `i8-to-f32` | `I8 -> F32` | [prim/machine](prim/machine.md#v-i8-to-f32) |
| `i8-to-f64` | `I8 -> F64` | [prim/machine](prim/machine.md#v-i8-to-f64) |
| `i8-to-i16` | `x : I8 -> { cinch-result: I16 \| ((-128 <= cinch-result && cinch-result <= 127) && cinch-result == x) }` | [prim/machine](prim/machine.md#v-i8-to-i16) |
| `i8-to-i32` | `x : I8 -> { cinch-result: I32 \| ((-128 <= cinch-result && cinch-result <= 127) && cinch-result == x) }` | [prim/machine](prim/machine.md#v-i8-to-i32) |
| `i8-to-i64` | `x : I8 -> { cinch-result: I64 \| ((-128 <= cinch-result && cinch-result <= 127) && cinch-result == x) }` | [prim/machine](prim/machine.md#v-i8-to-i64) |
| `i8-to-i8` | `I8 -> I8` | [data/machine](data/machine.md#v-i8-to-i8) |
| `i8-to-isize` | `x : I8 -> { cinch-result: Isize \| ((-128 <= cinch-result && cinch-result <= 127) && cinch-result == x) }` | [prim/machine](prim/machine.md#v-i8-to-isize) |
| `identity` | `forall (a: Type). (a -> a)` | [function/combinators](function/combinators.md#v-identity) |
| `init` | `forall (a: Type). ((data/core.List a) -> (data/core.Option (data/core.List a)))` | [data/list](data/list.md#v-init) |
| `int-add` | `Int -> Int -> Int` | [data/int](data/int.md#v-int-add) |
| `int-add-assoc` | `a : Int -> b : Int -> c : Int -> a + b + c == (a + (b + c))` | [data/int](data/int.md#v-int-add-assoc) |
| `int-add-comm` | `a : Int -> b : Int -> a + b == (b + a)` | [data/int](data/int.md#v-int-add-comm) |
| `int-add-neg-left` | `a : Int -> 0 - a + a == 0` | [data/int](data/int.md#v-int-add-neg-left) |
| `int-add-neg-right` | `a : Int -> a + (0 - a) == 0` | [data/int](data/int.md#v-int-add-neg-right) |
| `int-add-zero-left` | `a : Int -> 0 + a == a` | [data/int](data/int.md#v-int-add-zero-left) |
| `int-add-zero-right` | `a : Int -> a + 0 == a` | [data/int](data/int.md#v-int-add-zero-right) |
| `int-cmp` | `Int -> Int -> I64` | [data/int](data/int.md#v-int-cmp) |
| `int-div` | `Int -> { r: Int \| NonZero r } -> Int` | [data/int](data/int.md#v-int-div) |
| `int-from-i64` | `x : I64 -> { cinch-result: Int \| cinch-result == x }` | [data/int](data/int.md#v-int-from-i64) |
| `int-mod-nat` | `Int -> { r: Nat \| NonZero r } -> Nat` | [data/int](data/int.md#v-int-mod-nat) |
| `int-mul` | `Int -> Int -> Int` | [data/int](data/int.md#v-int-mul) |
| `int-mul-assoc` | `a : Int -> b : Int -> c : Int -> a * b * c == (a * (b * c))` | [data/int](data/int.md#v-int-mul-assoc) |
| `int-mul-comm` | `a : Int -> b : Int -> a * b == (b * a)` | [data/int](data/int.md#v-int-mul-comm) |
| `int-mul-distrib` | `a : Int -> b : Int -> c : Int -> a * (b + c) == (a * b + (a * c))` | [data/int](data/int.md#v-int-mul-distrib) |
| `int-mul-one-left` | `a : Int -> 1 * a == a` | [data/int](data/int.md#v-int-mul-one-left) |
| `int-mul-one-right` | `a : Int -> a * 1 == a` | [data/int](data/int.md#v-int-mul-one-right) |
| `int-mul-zero-left` | `a : Int -> 0 * a == 0` | [data/int](data/int.md#v-int-mul-zero-left) |
| `int-mul-zero-right` | `a : Int -> a * 0 == 0` | [data/int](data/int.md#v-int-mul-zero-right) |
| `int-neg` | `Int -> Int` | [data/int](data/int.md#v-int-neg) |
| `int-neg-neg` | `a : Int -> 0 - (0 - a) == a` | [data/int](data/int.md#v-int-neg-neg) |
| `int-rem` | `Int -> { r: Int \| NonZero r } -> Int` | [data/int](data/int.md#v-int-rem) |
| `int-square-nonneg` | `a : Int -> 0 <= (a * a)` | [data/int](data/int.md#v-int-square-nonneg) |
| `int-sub` | `Int -> Int -> Int` | [data/int](data/int.md#v-int-sub) |
| `int-sub-self` | `a : Int -> a - a == 0` | [data/int](data/int.md#v-int-sub-self) |
| `int-sub-zero` | `a : Int -> a - 0 == a` | [data/int](data/int.md#v-int-sub-zero) |
| `int-to-i64` | `(- 9223372036854775808 <= arg0, arg0 <= 9223372036854775807) => arg0 : Int -> { r: I64 \| r == arg0 }` | [data/int](data/int.md#v-int-to-i64) |
| `int-to-string` | `(Int -> data/string.String)` | [text/show](text/show.md#v-int-to-string) |
| `intercalate` | `forall (a: Type). ((data/core.List a) -> ((data/core.List (data/core.List a)) -> (data/core.List a)))` | [data/list](data/list.md#v-intercalate) |
| `intern` | `(data/string.String -> Symbol)` | [data/symbol](data/symbol.md#v-intern) |
| `intersperse` | `forall (a: Type). (a -> ((data/core.List a) -> (data/core.List a)))` | [data/list](data/list.md#v-intersperse) |
| `is-ascii-alpha` | `Char -> Bool` | [data/char](data/char.md#v-is-ascii-alpha) |
| `is-ascii-alpha-numeric` | `Char -> Bool` | [data/char](data/char.md#v-is-ascii-alpha-numeric) |
| `is-ascii-digit` | `Char -> Bool` | [data/char](data/char.md#v-is-ascii-digit) |
| `is-ascii-hex-digit` | `Char -> Bool` | [data/char](data/char.md#v-is-ascii-hex-digit) |
| `is-ascii-lower` | `Char -> Bool` | [data/char](data/char.md#v-is-ascii-lower) |
| `is-ascii-space` | `Char -> Bool` | [data/char](data/char.md#v-is-ascii-space) |
| `is-ascii-upper` | `Char -> Bool` | [data/char](data/char.md#v-is-ascii-upper) |
| `is-empty` | `forall (a: Type). ((data/core.List a) -> Bool)` | [data/list](data/list.md#v-is-empty) |
| `is-empty-cons` | `forall a. ((x: a) -> ((xs: data/core.List a) -> (data/list.is-empty @(a) (data/core.Cons @(a) x xs)) == False))` | [data/list](data/list.md#v-is-empty-cons) |
| `is-err` | `forall (e: Type) (a: Type). ((data/core.Result e a) -> Bool)` | [data/result](data/result.md#v-is-err) |
| `is-finite-f32` | `F32 -> Bool` | [data/machine](data/machine.md#v-is-finite-f32) |
| `is-finite-f64` | `F64 -> Bool` | [data/machine](data/machine.md#v-is-finite-f64) |
| `is-infinite-f32` | `F32 -> Bool` | [data/machine](data/machine.md#v-is-infinite-f32) |
| `is-infinite-f64` | `F64 -> Bool` | [data/machine](data/machine.md#v-is-infinite-f64) |
| `is-na-nf32` | `F32 -> Bool` | [data/machine](data/machine.md#v-is-na-nf32) |
| `is-na-nf64` | `F64 -> Bool` | [data/machine](data/machine.md#v-is-na-nf64) |
| `is-none` | `forall (a: Type). ((data/core.Option a) -> Bool)` | [data/option](data/option.md#v-is-none) |
| `is-none-some` | `forall a. ((x: a) -> (data/option.is-none @(a) (data/core.Some @(a) x)) == False)` | [data/option](data/option.md#v-is-none-some) |
| `is-normal-f32` | `F32 -> Bool` | [data/machine](data/machine.md#v-is-normal-f32) |
| `is-normal-f64` | `F64 -> Bool` | [data/machine](data/machine.md#v-is-normal-f64) |
| `is-ok` | `forall (e: Type) (a: Type). ((data/core.Result e a) -> Bool)` | [data/result](data/result.md#v-is-ok) |
| `is-ok-ok` | `forall e a. ((err: e) -> ((x: a) -> (data/result.is-ok @(e) @(a) (data/result.option-to-result @(e) @(a) err (data/core.Some @(a) x))) == True))` | [data/result](data/result.md#v-is-ok-ok) |
| `is-some` | `forall (a: Type). ((data/core.Option a) -> Bool)` | [data/option](data/option.md#v-is-some) |
| `is-some-some` | `forall a. ((x: a) -> (data/option.is-some @(a) (data/core.Some @(a) x)) == True)` | [data/option](data/option.md#v-is-some-some) |
| `isize-to-f32` | `Isize -> F32` | [data/machine](data/machine.md#v-isize-to-f32) |
| `isize-to-f64` | `Isize -> F64` | [data/machine](data/machine.md#v-isize-to-f64) |
| `isize-to-i64` | `x : Isize -> { cinch-result: I64 \| cinch-result == x }` | [prim/machine](prim/machine.md#v-isize-to-i64) |
| `isize-to-isize` | `Isize -> Isize` | [data/machine](data/machine.md#v-isize-to-isize) |
| `iterate` | `forall (a: Type). (Nat -> ((a -> a) -> (a -> (data/core.List a))))` | [data/list](data/list.md#v-iterate) |
| `join-lists-append` | `forall a. ((left: data/core.List (data/core.List a)) -> ((right: data/core.List (data/core.List a)) -> (data/list.join-lists @(a) (data/list.append-list @(data/core.List a) left right)) == (data/list.append-list @(a) (data/list.join-lists @(a) left) (data/list.join-lists @(a) right))))` | [data/list](data/list.md#v-join-lists-append) |
| `last` | `forall (a: Type). ((data/core.List a) -> (data/core.Option a))` | [data/list](data/list.md#v-last) |
| `le-char` | `Char -> Char -> Bool` | [data/char](data/char.md#v-le-char) |
| `le-i16` | `I16 -> I16 -> Bool` | [prim/machine](prim/machine.md#v-le-i16) |
| `le-i32` | `I32 -> I32 -> Bool` | [prim/machine](prim/machine.md#v-le-i32) |
| `le-i64` | `I64 -> I64 -> Bool` | [prim/machine](prim/machine.md#v-le-i64) |
| `le-i8` | `I8 -> I8 -> Bool` | [prim/machine](prim/machine.md#v-le-i8) |
| `le-isize` | `Isize -> Isize -> Bool` | [data/machine](data/machine.md#v-le-isize) |
| `le-u16` | `U16 -> U16 -> Bool` | [prim/machine](prim/machine.md#v-le-u16) |
| `le-u32` | `U32 -> U32 -> Bool` | [prim/machine](prim/machine.md#v-le-u32) |
| `le-u64` | `U64 -> U64 -> Bool` | [prim/machine](prim/machine.md#v-le-u64) |
| `le-u8` | `U8 -> U8 -> Bool` | [prim/machine](prim/machine.md#v-le-u8) |
| `le-usize` | `Usize -> Usize -> Bool` | [data/machine](data/machine.md#v-le-usize) |
| `leading-zeros-i16` | `I16 -> { cinch-result: U32 \| (0 <= cinch-result && cinch-result <= 16) }` | [prim/machine](prim/machine.md#v-leading-zeros-i16) |
| `leading-zeros-i32` | `I32 -> { cinch-result: U32 \| (0 <= cinch-result && cinch-result <= 32) }` | [prim/machine](prim/machine.md#v-leading-zeros-i32) |
| `leading-zeros-i64` | `I64 -> { cinch-result: U32 \| (0 <= cinch-result && cinch-result <= 64) }` | [prim/machine](prim/machine.md#v-leading-zeros-i64) |
| `leading-zeros-i8` | `I8 -> { cinch-result: U32 \| (0 <= cinch-result && cinch-result <= 8) }` | [prim/machine](prim/machine.md#v-leading-zeros-i8) |
| `leading-zeros-isize` | `Isize -> U32` | [data/machine](data/machine.md#v-leading-zeros-isize) |
| `leading-zeros-u16` | `U16 -> { cinch-result: U32 \| (0 <= cinch-result && cinch-result <= 16) }` | [prim/machine](prim/machine.md#v-leading-zeros-u16) |
| `leading-zeros-u32` | `U32 -> { cinch-result: U32 \| (0 <= cinch-result && cinch-result <= 32) }` | [prim/machine](prim/machine.md#v-leading-zeros-u32) |
| `leading-zeros-u64` | `U64 -> { cinch-result: U32 \| (0 <= cinch-result && cinch-result <= 64) }` | [prim/machine](prim/machine.md#v-leading-zeros-u64) |
| `leading-zeros-u8` | `U8 -> { cinch-result: U32 \| (0 <= cinch-result && cinch-result <= 8) }` | [prim/machine](prim/machine.md#v-leading-zeros-u8) |
| `leading-zeros-usize` | `Usize -> U32` | [data/machine](data/machine.md#v-leading-zeros-usize) |
| `length` | `forall (a: Type). ((data/core.List a) -> Int)` | [data/list](data/list.md#v-length) |
| `list-length` | `forall (a: Type). ((data/core.List a) -> Nat)` | [data/list](data/list.md#v-list-length) |
| `list-to-option` | `forall (a: Type). ((data/core.List a) -> (data/core.Option a))` | [data/option](data/option.md#v-list-to-option) |
| `lookup` | `forall (k: Type) (v: Type). (eq: relation/eq.Eq k) => (k -> ((data/core.List (k, v)) -> (data/core.Option v)))` | [data/list](data/list.md#v-lookup) |
| `lt-char` | `Char -> Char -> Bool` | [data/char](data/char.md#v-lt-char) |
| `lt-i16` | `I16 -> I16 -> Bool` | [prim/machine](prim/machine.md#v-lt-i16) |
| `lt-i32` | `I32 -> I32 -> Bool` | [prim/machine](prim/machine.md#v-lt-i32) |
| `lt-i64` | `I64 -> I64 -> Bool` | [prim/machine](prim/machine.md#v-lt-i64) |
| `lt-i8` | `I8 -> I8 -> Bool` | [prim/machine](prim/machine.md#v-lt-i8) |
| `lt-isize` | `Isize -> Isize -> Bool` | [data/machine](data/machine.md#v-lt-isize) |
| `lt-u16` | `U16 -> U16 -> Bool` | [prim/machine](prim/machine.md#v-lt-u16) |
| `lt-u32` | `U32 -> U32 -> Bool` | [prim/machine](prim/machine.md#v-lt-u32) |
| `lt-u64` | `U64 -> U64 -> Bool` | [prim/machine](prim/machine.md#v-lt-u64) |
| `lt-u8` | `U8 -> U8 -> Bool` | [prim/machine](prim/machine.md#v-lt-u8) |
| `lt-usize` | `Usize -> Usize -> Bool` | [data/machine](data/machine.md#v-lt-usize) |
| `map` | `forall (a: Type) (b: Type). ((a -> b) -> ((data/core.List a) -> (data/core.List b)))` | [data/list](data/list.md#v-map) |
| `map-delete` | `forall (k: Type) (v: Type). (ord: relation/ord.Ord k) => (k -> ((data/map.Map k v) -> (data/map.Map k v)))` | [data/map](data/map.md#v-map-delete) |
| `map-empty` | `forall (k: Type) (v: Type). (data/map.Map k v)` | [data/map](data/map.md#v-map-empty) |
| `map-err` | `forall (e: Type) (f: Type) (a: Type). ((e -> f) -> ((data/core.Result e a) -> (data/core.Result f a)))` | [data/result](data/result.md#v-map-err) |
| `map-filter` | `forall (k: Type) (v: Type). ((k -> (v -> Bool)) -> ((data/map.Map k v) -> (data/map.Map k v)))` | [data/map](data/map.md#v-map-filter) |
| `map-fold` | `forall (k: Type) (v: Type) (b: Type). ((k -> (v -> (b -> b))) -> (b -> ((data/map.Map k v) -> b)))` | [data/map](data/map.md#v-map-fold) |
| `map-from-pairs` | `forall (k: Type) (v: Type). (ord: relation/ord.Ord k) => ((data/core.List (k, v)) -> (data/map.Map k v))` | [data/map](data/map.md#v-map-from-pairs) |
| `map-insert` | `forall (k: Type) (v: Type). (ord: relation/ord.Ord k) => (k -> (v -> ((data/map.Map k v) -> (data/map.Map k v))))` | [data/map](data/map.md#v-map-insert) |
| `map-is-empty` | `forall (k: Type) (v: Type). ((data/map.Map k v) -> Bool)` | [data/map](data/map.md#v-map-is-empty) |
| `map-keys` | `forall (k: Type) (v: Type). ((data/map.Map k v) -> (data/core.List k))` | [data/map](data/map.md#v-map-keys) |
| `map-lookup` | `forall (k: Type) (v: Type). (ord: relation/ord.Ord k) => (k -> ((data/map.Map k v) -> (data/core.Option v)))` | [data/map](data/map.md#v-map-lookup) |
| `map-map` | `forall (k: Type) (v: Type) (w: Type). ((v -> w) -> ((data/map.Map k v) -> (data/map.Map k w)))` | [data/map](data/map.md#v-map-map) |
| `map-option` | `forall (a: Type) (b: Type). ((a -> b) -> ((data/core.Option a) -> (data/core.Option b)))` | [data/option](data/option.md#v-map-option) |
| `map-result` | `forall (e: Type) (a: Type) (b: Type). ((a -> b) -> ((data/core.Result e a) -> (data/core.Result e b)))` | [data/result](data/result.md#v-map-result) |
| `map-size` | `forall (k: Type) (v: Type). ((data/map.Map k v) -> U64)` | [data/map](data/map.md#v-map-size) |
| `map-to-list` | `forall (k: Type) (v: Type). ((data/map.Map k v) -> (data/core.List (k, v)))` | [data/map](data/map.md#v-map-to-list) |
| `map-union` | `forall (k: Type) (v: Type). (ord: relation/ord.Ord k) => ((data/map.Map k v) -> ((data/map.Map k v) -> (data/map.Map k v)))` | [data/map](data/map.md#v-map-union) |
| `map-union-with` | `forall (k: Type) (v: Type). (ord: relation/ord.Ord k) => ((v -> (v -> v)) -> ((data/map.Map k v) -> ((data/map.Map k v) -> (data/map.Map k v))))` | [data/map](data/map.md#v-map-union-with) |
| `map-values` | `forall (k: Type) (v: Type). ((data/map.Map k v) -> (data/core.List v))` | [data/map](data/map.md#v-map-values) |
| `mask-i64` | `I64 -> a1 : { r: I64 \| (0 <= r && r <= 9223372036854775807) } -> { r: I64 \| (0 <= r && r <= a1) }` | [prim/machine](prim/machine.md#v-mask-i64) |
| `max-bound-i16` | `{ cinch-result: I16 \| cinch-result == 32767 }` | [data/machine](data/machine.md#v-max-bound-i16) |
| `max-bound-i32` | `{ cinch-result: I32 \| cinch-result == 2147483647 }` | [data/machine](data/machine.md#v-max-bound-i32) |
| `max-bound-i64` | `{ cinch-result: I64 \| cinch-result == 9223372036854775807 }` | [data/machine](data/machine.md#v-max-bound-i64) |
| `max-bound-i8` | `{ cinch-result: I8 \| cinch-result == 127 }` | [data/machine](data/machine.md#v-max-bound-i8) |
| `max-bound-isize` | `Isize` | [data/machine](data/machine.md#v-max-bound-isize) |
| `max-bound-u16` | `{ cinch-result: U16 \| cinch-result == 65535 }` | [data/machine](data/machine.md#v-max-bound-u16) |
| `max-bound-u32` | `{ cinch-result: U32 \| cinch-result == 4294967295 }` | [data/machine](data/machine.md#v-max-bound-u32) |
| `max-bound-u64` | `{ cinch-result: U64 \| cinch-result == 18446744073709551615 }` | [data/machine](data/machine.md#v-max-bound-u64) |
| `max-bound-u8` | `{ cinch-result: U8 \| cinch-result == 255 }` | [data/machine](data/machine.md#v-max-bound-u8) |
| `max-bound-usize` | `Usize` | [data/machine](data/machine.md#v-max-bound-usize) |
| `maximum-f32` | `F32 -> F32 -> F32` | [data/machine](data/machine.md#v-maximum-f32) |
| `maximum-f64` | `F64 -> F64 -> F64` | [data/machine](data/machine.md#v-maximum-f64) |
| `maybe` | `forall (a: Type) (b: Type). (b -> ((a -> b) -> ((data/core.Option a) -> b)))` | [data/option](data/option.md#v-maybe) |
| `maybe-none` | `forall a b. ((d: b) -> ((f: (a -> b)) -> (data/option.maybe @(a) @(b) d f data/core.None @(a)) == d))` | [data/option](data/option.md#v-maybe-none) |
| `maybe-some` | `forall a b. ((d: b) -> ((f: (a -> b)) -> ((x: a) -> (data/option.maybe @(a) @(b) d f (data/core.Some @(a) x)) == (f x))))` | [data/option](data/option.md#v-maybe-some) |
| `min-bound-i16` | `{ cinch-result: I16 \| cinch-result == -32768 }` | [data/machine](data/machine.md#v-min-bound-i16) |
| `min-bound-i32` | `{ cinch-result: I32 \| cinch-result == -2147483648 }` | [data/machine](data/machine.md#v-min-bound-i32) |
| `min-bound-i64` | `{ cinch-result: I64 \| cinch-result == -9223372036854775808 }` | [data/machine](data/machine.md#v-min-bound-i64) |
| `min-bound-i8` | `{ cinch-result: I8 \| cinch-result == -128 }` | [data/machine](data/machine.md#v-min-bound-i8) |
| `min-bound-isize` | `Isize` | [data/machine](data/machine.md#v-min-bound-isize) |
| `min-bound-u16` | `{ cinch-result: U16 \| cinch-result == 0 }` | [data/machine](data/machine.md#v-min-bound-u16) |
| `min-bound-u32` | `{ cinch-result: U32 \| cinch-result == 0 }` | [data/machine](data/machine.md#v-min-bound-u32) |
| `min-bound-u64` | `{ cinch-result: U64 \| cinch-result == 0 }` | [data/machine](data/machine.md#v-min-bound-u64) |
| `min-bound-u8` | `{ cinch-result: U8 \| cinch-result == 0 }` | [data/machine](data/machine.md#v-min-bound-u8) |
| `min-bound-usize` | `Usize` | [data/machine](data/machine.md#v-min-bound-usize) |
| `minimum-f32` | `F32 -> F32 -> F32` | [data/machine](data/machine.md#v-minimum-f32) |
| `minimum-f64` | `F64 -> F64 -> F64` | [data/machine](data/machine.md#v-minimum-f64) |
| `module-path` | `(data/string.String -> data/reflect.ModulePath)` | [data/reflect](data/reflect.md#v-module-path) |
| `module-path-name` | `(data/reflect.ModulePath -> data/string.String)` | [data/reflect](data/reflect.md#v-module-path-name) |
| `mul-f32` | `F32 -> F32 -> F32` | [data/machine](data/machine.md#v-mul-f32) |
| `mul-f64` | `F64 -> F64 -> F64` | [data/machine](data/machine.md#v-mul-f64) |
| `mul-finite-f32` | `x : { cinch-result: F32 \| Finite cinch-result } -> y : { cinch-result: F32 \| Finite cinch-result } -> { cinch-result: F32 \| NotNaN cinch-result }` | [data/machine](data/machine.md#v-mul-finite-f32) |
| `mul-finite-f64` | `x : { cinch-result: F64 \| Finite cinch-result } -> y : { cinch-result: F64 \| Finite cinch-result } -> { cinch-result: F64 \| NotNaN cinch-result }` | [data/machine](data/machine.md#v-mul-finite-f64) |
| `nat-add` | `Nat -> Nat -> Nat` | [data/nat](data/nat.md#v-nat-add) |
| `nat-add-assoc` | `a : Nat -> b : Nat -> c : Nat -> a + b + c == (a + (b + c))` | [data/nat](data/nat.md#v-nat-add-assoc) |
| `nat-add-comm` | `a : Nat -> b : Nat -> a + b == (b + a)` | [data/nat](data/nat.md#v-nat-add-comm) |
| `nat-add-zero-left` | `a : Nat -> 0 + a == a` | [data/nat](data/nat.md#v-nat-add-zero-left) |
| `nat-add-zero-right` | `a : Nat -> a + 0 == a` | [data/nat](data/nat.md#v-nat-add-zero-right) |
| `nat-cmp` | `Nat -> Nat -> I64` | [data/nat](data/nat.md#v-nat-cmp) |
| `nat-digit-count` | `Nat -> Nat` | [text/show](text/show.md#v-nat-digit-count) |
| `nat-digits-into` | `((arg1 + arg3) <= (data/bytes.bytes-len arg0)) => ((arg0: Bytes) -> ((arg1: Nat) -> ((arg2: Nat) -> ((arg3: Nat) -> Unit))))` | [text/show](text/show.md#v-nat-digits-into) |
| `nat-div` | `Nat -> { r: Nat \| NonZero r } -> Nat` | [data/nat](data/nat.md#v-nat-div) |
| `nat-from-i64` | `0 <= arg0 => arg0 : I64 -> { r: Nat \| r == arg0 }` | [data/nat](data/nat.md#v-nat-from-i64) |
| `nat-from-int` | `0 <= arg0 => arg0 : Int -> { r: Nat \| r == arg0 }` | [data/nat](data/nat.md#v-nat-from-int) |
| `nat-mul` | `Nat -> Nat -> Nat` | [data/nat](data/nat.md#v-nat-mul) |
| `nat-mul-assoc` | `a : Nat -> b : Nat -> c : Nat -> a * b * c == (a * (b * c))` | [data/nat](data/nat.md#v-nat-mul-assoc) |
| `nat-mul-comm` | `a : Nat -> b : Nat -> a * b == (b * a)` | [data/nat](data/nat.md#v-nat-mul-comm) |
| `nat-mul-distrib` | `a : Nat -> b : Nat -> c : Nat -> a * (b + c) == (a * b + (a * c))` | [data/nat](data/nat.md#v-nat-mul-distrib) |
| `nat-mul-one-left` | `a : Nat -> 1 * a == a` | [data/nat](data/nat.md#v-nat-mul-one-left) |
| `nat-mul-one-right` | `a : Nat -> a * 1 == a` | [data/nat](data/nat.md#v-nat-mul-one-right) |
| `nat-mul-zero-left` | `a : Nat -> 0 * a == 0` | [data/nat](data/nat.md#v-nat-mul-zero-left) |
| `nat-mul-zero-right` | `a : Nat -> a * 0 == 0` | [data/nat](data/nat.md#v-nat-mul-zero-right) |
| `nat-rem` | `Nat -> a1 : { r: Nat \| NonZero r } -> { r: Nat \| r < a1 }` | [data/nat](data/nat.md#v-nat-rem) |
| `nat-sub` | `arg1 <= arg0 => arg0 : Nat -> arg1 : Nat -> Nat` | [data/nat](data/nat.md#v-nat-sub) |
| `nat-succ-ne-zero` | `a : Nat -> a + 1 /= 0` | [data/nat](data/nat.md#v-nat-succ-ne-zero) |
| `nat-succ-pos` | `a : Nat -> 0 < (a + 1)` | [data/nat](data/nat.md#v-nat-succ-pos) |
| `nat-to-i64` | `arg0 <= 9223372036854775807 => arg0 : Nat -> { r: I64 \| r == arg0 }` | [data/nat](data/nat.md#v-nat-to-i64) |
| `nat-to-int` | `n : Nat -> { cinch-result: Int \| cinch-result == n }` | [data/nat](data/nat.md#v-nat-to-int) |
| `nat-to-string` | `(Nat -> data/string.String)` | [text/show](text/show.md#v-nat-to-string) |
| `nat-zero-le` | `a : Nat -> 0 <= a` | [data/nat](data/nat.md#v-nat-zero-le) |
| `ne-char` | `Char -> Char -> Bool` | [data/char](data/char.md#v-ne-char) |
| `ne-i16` | `I16 -> I16 -> Bool` | [prim/machine](prim/machine.md#v-ne-i16) |
| `ne-i32` | `I32 -> I32 -> Bool` | [prim/machine](prim/machine.md#v-ne-i32) |
| `ne-i64` | `I64 -> I64 -> Bool` | [prim/machine](prim/machine.md#v-ne-i64) |
| `ne-i8` | `I8 -> I8 -> Bool` | [prim/machine](prim/machine.md#v-ne-i8) |
| `ne-isize` | `Isize -> Isize -> Bool` | [data/machine](data/machine.md#v-ne-isize) |
| `ne-u16` | `U16 -> U16 -> Bool` | [prim/machine](prim/machine.md#v-ne-u16) |
| `ne-u32` | `U32 -> U32 -> Bool` | [prim/machine](prim/machine.md#v-ne-u32) |
| `ne-u64` | `U64 -> U64 -> Bool` | [prim/machine](prim/machine.md#v-ne-u64) |
| `ne-u8` | `U8 -> U8 -> Bool` | [prim/machine](prim/machine.md#v-ne-u8) |
| `ne-usize` | `Usize -> Usize -> Bool` | [data/machine](data/machine.md#v-ne-usize) |
| `neg-f32` | `F32 -> F32` | [data/machine](data/machine.md#v-neg-f32) |
| `neg-f64` | `F64 -> F64` | [data/machine](data/machine.md#v-neg-f64) |
| `not` | `Bool -> Bool` | [data/bool](data/bool.md#v-not) |
| `not-not` | `((b: Bool) -> (data/bool.not (data/bool.not b)) == b)` | [data/bool](data/bool.md#v-not-not) |
| `nth` | `forall (a: Type). (Nat -> ((data/core.List a) -> (data/core.Option a)))` | [data/list](data/list.md#v-nth) |
| `nub` | `forall (a: Type). (eq: relation/eq.Eq a) => ((data/core.List a) -> (data/core.List a))` | [data/list](data/list.md#v-nub) |
| `on` | `forall (a: Type) (b: Type) (c: Type). ((b -> (b -> c)) -> ((a -> b) -> (a -> (a -> c))))` | [function/combinators](function/combinators.md#v-on) |
| `option-to-list` | `forall (a: Type). ((data/core.Option a) -> (data/core.List a))` | [data/option](data/option.md#v-option-to-list) |
| `option-to-result` | `forall (e: Type) (a: Type). (e -> ((data/core.Option a) -> (data/core.Result e a)))` | [data/result](data/result.md#v-option-to-result) |
| `or` | `Bool -> Bool -> Bool` | [data/bool](data/bool.md#v-or) |
| `or-assoc` | `((a: Bool) -> ((b: Bool) -> ((c: Bool) -> (data/bool.or (data/bool.or a b) c) == (data/bool.or a (data/bool.or b c)))))` | [data/bool](data/bool.md#v-or-assoc) |
| `or-comm` | `((a: Bool) -> ((b: Bool) -> (data/bool.or a b) == (data/bool.or b a)))` | [data/bool](data/bool.md#v-or-comm) |
| `or-else` | `forall (a: Type). ((data/core.Option a) -> ((data/core.Option a) -> (data/core.Option a)))` | [data/option](data/option.md#v-or-else) |
| `or-false-left` | `((b: Bool) -> (data/bool.or False b) == b)` | [data/bool](data/bool.md#v-or-false-left) |
| `or-false-right` | `((b: Bool) -> (data/bool.or b False) == b)` | [data/bool](data/bool.md#v-or-false-right) |
| `or-true-left` | `((b: Bool) -> (data/bool.or True b) == True)` | [data/bool](data/bool.md#v-or-true-left) |
| `or-true-right` | `((b: Bool) -> (data/bool.or b True) == True)` | [data/bool](data/bool.md#v-or-true-right) |
| `pack` | `((data/core.List Char) -> data/string.String)` | [data/string](data/string.md#v-pack) |
| `par-both-scope` | `forall (r: Region) (a: Type) (b: Type) (err: Type) (e: Row). Concurrent e => (([..e] (data/core.Result err a)) %1 -> (([..e] (data/core.Result err b)) %1 -> [Async r, Cancel r, IO r, ..e] (data/core.Result err (a, b))))` | [effect/concurrent](effect/concurrent.md#v-par-both-scope) |
| `par-for-each` | `forall (r: Region) (err: Type) (e: Row). Concurrent e => ((data/core.List ([..e] (data/core.Result err Unit))) %1 -> [Async r, Cancel r, IO r, ..e] (data/core.Result err Unit))` | [effect/concurrent](effect/concurrent.md#v-par-for-each) |
| `par-map-scope` | `forall (r: Region) (a: Type) (err: Type) (e: Row). Concurrent e => ((data/core.List ([..e] (data/core.Result err a))) %1 -> [Async r, Cancel r, IO r, ..e] (data/core.Result err (data/core.List a)))` | [effect/concurrent](effect/concurrent.md#v-par-map-scope) |
| `parse-config` | `(Bytes -> (data/core.Result effect/io.ConfigError effect/io.Config))` | [effect/io](effect/io.md#v-parse-config) |
| `partition` | `forall (a: Type). ((a -> Bool) -> ((data/core.List a) -> ((data/core.List a), (data/core.List a))))` | [data/list](data/list.md#v-partition) |
| `partition-results` | `forall (e: Type) (a: Type). ((data/core.List (data/core.Result e a)) -> ((data/core.List e), (data/core.List a)))` | [data/result](data/result.md#v-partition-results) |
| `pow10` | `Nat -> Nat` | [text/show](text/show.md#v-pow10) |
| `prim-and-bool` | `Bool -> Bool -> Bool` | [data/bool](data/bool.md#v-prim-and-bool) |
| `prim-eq-bool` | `Bool -> Bool -> Bool` | [data/bool](data/bool.md#v-prim-eq-bool) |
| `prim-ne-bool` | `Bool -> Bool -> Bool` | [data/bool](data/bool.md#v-prim-ne-bool) |
| `prim-not-bool` | `Bool -> Bool` | [data/bool](data/bool.md#v-prim-not-bool) |
| `prim-or-bool` | `Bool -> Bool -> Bool` | [data/bool](data/bool.md#v-prim-or-bool) |
| `prod-fold` | `forall s a b. (ne: Nonempty b) => (b -> ((b -> (a -> b)) -> (data/producer.Producer s a -> b)))` | [data/producer](data/producer.md#v-prod-fold) |
| `prod-fold-go` | `forall s a b. (ne: Nonempty b) => ((s -> data/producer.Step s a) -> ((b -> (a -> b)) -> (b -> (s -> b))))` | [data/producer](data/producer.md#v-prod-fold-go) |
| `prod-map` | `forall (s: Type) (a: Type) (b: Type). ((a -> b) -> ((data/producer.Producer s a) -> (data/producer.Producer s b)))` | [data/producer](data/producer.md#v-prod-map) |
| `prod-take` | `forall (s: Type) (a: Type). (Nat -> ((data/producer.Producer s a) -> (data/producer.Producer (data/producer.TakeSt s) a)))` | [data/producer](data/producer.md#v-prod-take) |
| `prod-take-step` | `forall (s: Type) (a: Type). ((s -> (data/producer.Step s a)) -> ((data/producer.TakeSt s) -> (data/producer.Step (data/producer.TakeSt s) a)))` | [data/producer](data/producer.md#v-prod-take-step) |
| `read-config-bytes` | `forall (r: Region). (data/path.Path -> [IO r] (data/core.Result effect/io.ConfigError Bytes))` | [effect/io](effect/io.md#v-read-config-bytes) |
| `rem-u16` | `arg1 /= 0 => arg0 : U16 -> arg1 : U16 -> U16` | [data/machine](data/machine.md#v-rem-u16) |
| `rem-u32` | `arg1 /= 0 => arg0 : U32 -> arg1 : U32 -> U32` | [data/machine](data/machine.md#v-rem-u32) |
| `rem-u64` | `arg1 /= 0 => arg0 : U64 -> arg1 : U64 -> U64` | [data/machine](data/machine.md#v-rem-u64) |
| `rem-u8` | `arg1 /= 0 => arg0 : U8 -> arg1 : U8 -> U8` | [data/machine](data/machine.md#v-rem-u8) |
| `rem-usize` | `arg1 /= 0 => arg0 : Usize -> arg1 : Usize -> Usize` | [data/machine](data/machine.md#v-rem-usize) |
| `replicate` | `forall (a: Type). (Nat -> (a -> (data/core.List a)))` | [data/list](data/list.md#v-replicate) |
| `result-to-option` | `forall (e: Type) (a: Type). ((data/core.Result e a) -> (data/core.Option a))` | [data/result](data/result.md#v-result-to-option) |
| `results` | `forall (e: Type) (a: Type). ((data/core.List (data/core.Result e a)) -> (data/core.List a))` | [data/result](data/result.md#v-results) |
| `reverse` | `forall (a: Type). ((data/core.List a) -> (data/core.List a))` | [data/list](data/list.md#v-reverse) |
| `reverse-bits-i16` | `I16 -> I16` | [prim/machine](prim/machine.md#v-reverse-bits-i16) |
| `reverse-bits-i32` | `I32 -> I32` | [prim/machine](prim/machine.md#v-reverse-bits-i32) |
| `reverse-bits-i64` | `I64 -> I64` | [prim/machine](prim/machine.md#v-reverse-bits-i64) |
| `reverse-bits-i8` | `I8 -> I8` | [prim/machine](prim/machine.md#v-reverse-bits-i8) |
| `reverse-bits-isize` | `Isize -> Isize` | [data/machine](data/machine.md#v-reverse-bits-isize) |
| `reverse-bits-u16` | `U16 -> U16` | [prim/machine](prim/machine.md#v-reverse-bits-u16) |
| `reverse-bits-u32` | `U32 -> U32` | [prim/machine](prim/machine.md#v-reverse-bits-u32) |
| `reverse-bits-u64` | `U64 -> U64` | [prim/machine](prim/machine.md#v-reverse-bits-u64) |
| `reverse-bits-u8` | `U8 -> U8` | [prim/machine](prim/machine.md#v-reverse-bits-u8) |
| `reverse-bits-usize` | `Usize -> Usize` | [data/machine](data/machine.md#v-reverse-bits-usize) |
| `rotate-left-i16` | `I16 -> U32 -> I16` | [prim/machine](prim/machine.md#v-rotate-left-i16) |
| `rotate-left-i32` | `I32 -> U32 -> I32` | [prim/machine](prim/machine.md#v-rotate-left-i32) |
| `rotate-left-i64` | `I64 -> U32 -> I64` | [prim/machine](prim/machine.md#v-rotate-left-i64) |
| `rotate-left-i8` | `I8 -> U32 -> I8` | [prim/machine](prim/machine.md#v-rotate-left-i8) |
| `rotate-left-isize` | `Isize -> U32 -> Isize` | [data/machine](data/machine.md#v-rotate-left-isize) |
| `rotate-left-u16` | `U16 -> U32 -> U16` | [prim/machine](prim/machine.md#v-rotate-left-u16) |
| `rotate-left-u32` | `U32 -> U32 -> U32` | [prim/machine](prim/machine.md#v-rotate-left-u32) |
| `rotate-left-u64` | `U64 -> U32 -> U64` | [prim/machine](prim/machine.md#v-rotate-left-u64) |
| `rotate-left-u8` | `U8 -> U32 -> U8` | [prim/machine](prim/machine.md#v-rotate-left-u8) |
| `rotate-left-usize` | `Usize -> U32 -> Usize` | [data/machine](data/machine.md#v-rotate-left-usize) |
| `rotate-right-i16` | `I16 -> U32 -> I16` | [prim/machine](prim/machine.md#v-rotate-right-i16) |
| `rotate-right-i32` | `I32 -> U32 -> I32` | [prim/machine](prim/machine.md#v-rotate-right-i32) |
| `rotate-right-i64` | `I64 -> U32 -> I64` | [prim/machine](prim/machine.md#v-rotate-right-i64) |
| `rotate-right-i8` | `I8 -> U32 -> I8` | [prim/machine](prim/machine.md#v-rotate-right-i8) |
| `rotate-right-isize` | `Isize -> U32 -> Isize` | [data/machine](data/machine.md#v-rotate-right-isize) |
| `rotate-right-u16` | `U16 -> U32 -> U16` | [prim/machine](prim/machine.md#v-rotate-right-u16) |
| `rotate-right-u32` | `U32 -> U32 -> U32` | [prim/machine](prim/machine.md#v-rotate-right-u32) |
| `rotate-right-u64` | `U64 -> U32 -> U64` | [prim/machine](prim/machine.md#v-rotate-right-u64) |
| `rotate-right-u8` | `U8 -> U32 -> U8` | [prim/machine](prim/machine.md#v-rotate-right-u8) |
| `rotate-right-usize` | `Usize -> U32 -> Usize` | [data/machine](data/machine.md#v-rotate-right-usize) |
| `round-f32` | `F32 -> F32` | [data/machine](data/machine.md#v-round-f32) |
| `round-f64` | `F64 -> F64` | [data/machine](data/machine.md#v-round-f64) |
| `round-to-even-f32` | `F32 -> F32` | [data/machine](data/machine.md#v-round-to-even-f32) |
| `round-to-even-f64` | `F64 -> F64` | [data/machine](data/machine.md#v-round-to-even-f64) |
| `saturating-add-i16` | `I16 -> I16 -> I16` | [prim/machine](prim/machine.md#v-saturating-add-i16) |
| `saturating-add-i32` | `I32 -> I32 -> I32` | [prim/machine](prim/machine.md#v-saturating-add-i32) |
| `saturating-add-i64` | `I64 -> I64 -> I64` | [prim/machine](prim/machine.md#v-saturating-add-i64) |
| `saturating-add-i8` | `I8 -> I8 -> I8` | [prim/machine](prim/machine.md#v-saturating-add-i8) |
| `saturating-add-isize` | `Isize -> Isize -> Isize` | [data/machine](data/machine.md#v-saturating-add-isize) |
| `saturating-add-u16` | `U16 -> U16 -> U16` | [prim/machine](prim/machine.md#v-saturating-add-u16) |
| `saturating-add-u32` | `U32 -> U32 -> U32` | [prim/machine](prim/machine.md#v-saturating-add-u32) |
| `saturating-add-u64` | `U64 -> U64 -> U64` | [prim/machine](prim/machine.md#v-saturating-add-u64) |
| `saturating-add-u8` | `U8 -> U8 -> U8` | [prim/machine](prim/machine.md#v-saturating-add-u8) |
| `saturating-add-usize` | `Usize -> Usize -> Usize` | [data/machine](data/machine.md#v-saturating-add-usize) |
| `saturating-f32-to-i16` | `F32 -> I16` | [data/machine](data/machine.md#v-saturating-f32-to-i16) |
| `saturating-f32-to-i32` | `F32 -> I32` | [data/machine](data/machine.md#v-saturating-f32-to-i32) |
| `saturating-f32-to-i64` | `F32 -> I64` | [data/machine](data/machine.md#v-saturating-f32-to-i64) |
| `saturating-f32-to-i8` | `F32 -> I8` | [data/machine](data/machine.md#v-saturating-f32-to-i8) |
| `saturating-f32-to-isize` | `F32 -> Isize` | [data/machine](data/machine.md#v-saturating-f32-to-isize) |
| `saturating-f32-to-u16` | `F32 -> U16` | [data/machine](data/machine.md#v-saturating-f32-to-u16) |
| `saturating-f32-to-u32` | `F32 -> U32` | [data/machine](data/machine.md#v-saturating-f32-to-u32) |
| `saturating-f32-to-u64` | `F32 -> U64` | [data/machine](data/machine.md#v-saturating-f32-to-u64) |
| `saturating-f32-to-u8` | `F32 -> U8` | [data/machine](data/machine.md#v-saturating-f32-to-u8) |
| `saturating-f32-to-usize` | `F32 -> Usize` | [data/machine](data/machine.md#v-saturating-f32-to-usize) |
| `saturating-f64-to-i16` | `F64 -> I16` | [prim/machine](prim/machine.md#v-saturating-f64-to-i16) |
| `saturating-f64-to-i32` | `F64 -> I32` | [prim/machine](prim/machine.md#v-saturating-f64-to-i32) |
| `saturating-f64-to-i64` | `F64 -> I64` | [prim/machine](prim/machine.md#v-saturating-f64-to-i64) |
| `saturating-f64-to-i8` | `F64 -> I8` | [prim/machine](prim/machine.md#v-saturating-f64-to-i8) |
| `saturating-f64-to-isize` | `F64 -> Isize` | [data/machine](data/machine.md#v-saturating-f64-to-isize) |
| `saturating-f64-to-u16` | `F64 -> U16` | [prim/machine](prim/machine.md#v-saturating-f64-to-u16) |
| `saturating-f64-to-u32` | `F64 -> U32` | [prim/machine](prim/machine.md#v-saturating-f64-to-u32) |
| `saturating-f64-to-u64` | `F64 -> U64` | [prim/machine](prim/machine.md#v-saturating-f64-to-u64) |
| `saturating-f64-to-u8` | `F64 -> U8` | [prim/machine](prim/machine.md#v-saturating-f64-to-u8) |
| `saturating-f64-to-usize` | `F64 -> Usize` | [data/machine](data/machine.md#v-saturating-f64-to-usize) |
| `saturating-i16-to-i16` | `I16 -> I16` | [data/machine](data/machine.md#v-saturating-i16-to-i16) |
| `saturating-i16-to-i32` | `I16 -> I32` | [data/machine](data/machine.md#v-saturating-i16-to-i32) |
| `saturating-i16-to-i64` | `I16 -> I64` | [data/machine](data/machine.md#v-saturating-i16-to-i64) |
| `saturating-i16-to-i8` | `I16 -> I8` | [data/machine](data/machine.md#v-saturating-i16-to-i8) |
| `saturating-i16-to-isize` | `I16 -> Isize` | [data/machine](data/machine.md#v-saturating-i16-to-isize) |
| `saturating-i16-to-u16` | `I16 -> U16` | [data/machine](data/machine.md#v-saturating-i16-to-u16) |
| `saturating-i16-to-u32` | `I16 -> U32` | [data/machine](data/machine.md#v-saturating-i16-to-u32) |
| `saturating-i16-to-u64` | `I16 -> U64` | [data/machine](data/machine.md#v-saturating-i16-to-u64) |
| `saturating-i16-to-u8` | `I16 -> U8` | [data/machine](data/machine.md#v-saturating-i16-to-u8) |
| `saturating-i16-to-usize` | `I16 -> Usize` | [data/machine](data/machine.md#v-saturating-i16-to-usize) |
| `saturating-i32-to-i16` | `I32 -> I16` | [data/machine](data/machine.md#v-saturating-i32-to-i16) |
| `saturating-i32-to-i32` | `I32 -> I32` | [data/machine](data/machine.md#v-saturating-i32-to-i32) |
| `saturating-i32-to-i64` | `I32 -> I64` | [data/machine](data/machine.md#v-saturating-i32-to-i64) |
| `saturating-i32-to-i8` | `I32 -> I8` | [data/machine](data/machine.md#v-saturating-i32-to-i8) |
| `saturating-i32-to-isize` | `I32 -> Isize` | [data/machine](data/machine.md#v-saturating-i32-to-isize) |
| `saturating-i32-to-u16` | `I32 -> U16` | [data/machine](data/machine.md#v-saturating-i32-to-u16) |
| `saturating-i32-to-u32` | `I32 -> U32` | [data/machine](data/machine.md#v-saturating-i32-to-u32) |
| `saturating-i32-to-u64` | `I32 -> U64` | [data/machine](data/machine.md#v-saturating-i32-to-u64) |
| `saturating-i32-to-u8` | `I32 -> U8` | [data/machine](data/machine.md#v-saturating-i32-to-u8) |
| `saturating-i32-to-usize` | `I32 -> Usize` | [data/machine](data/machine.md#v-saturating-i32-to-usize) |
| `saturating-i64-to-i16` | `I64 -> I16` | [data/machine](data/machine.md#v-saturating-i64-to-i16) |
| `saturating-i64-to-i32` | `I64 -> I32` | [data/machine](data/machine.md#v-saturating-i64-to-i32) |
| `saturating-i64-to-i64` | `I64 -> I64` | [data/machine](data/machine.md#v-saturating-i64-to-i64) |
| `saturating-i64-to-i8` | `I64 -> I8` | [data/machine](data/machine.md#v-saturating-i64-to-i8) |
| `saturating-i64-to-isize` | `I64 -> Isize` | [data/machine](data/machine.md#v-saturating-i64-to-isize) |
| `saturating-i64-to-u16` | `I64 -> U16` | [data/machine](data/machine.md#v-saturating-i64-to-u16) |
| `saturating-i64-to-u32` | `I64 -> U32` | [data/machine](data/machine.md#v-saturating-i64-to-u32) |
| `saturating-i64-to-u64` | `I64 -> U64` | [data/machine](data/machine.md#v-saturating-i64-to-u64) |
| `saturating-i64-to-u8` | `I64 -> U8` | [data/machine](data/machine.md#v-saturating-i64-to-u8) |
| `saturating-i64-to-usize` | `I64 -> Usize` | [data/machine](data/machine.md#v-saturating-i64-to-usize) |
| `saturating-i8-to-i16` | `I8 -> I16` | [data/machine](data/machine.md#v-saturating-i8-to-i16) |
| `saturating-i8-to-i32` | `I8 -> I32` | [data/machine](data/machine.md#v-saturating-i8-to-i32) |
| `saturating-i8-to-i64` | `I8 -> I64` | [data/machine](data/machine.md#v-saturating-i8-to-i64) |
| `saturating-i8-to-i8` | `I8 -> I8` | [data/machine](data/machine.md#v-saturating-i8-to-i8) |
| `saturating-i8-to-isize` | `I8 -> Isize` | [data/machine](data/machine.md#v-saturating-i8-to-isize) |
| `saturating-i8-to-u16` | `I8 -> U16` | [data/machine](data/machine.md#v-saturating-i8-to-u16) |
| `saturating-i8-to-u32` | `I8 -> U32` | [data/machine](data/machine.md#v-saturating-i8-to-u32) |
| `saturating-i8-to-u64` | `I8 -> U64` | [data/machine](data/machine.md#v-saturating-i8-to-u64) |
| `saturating-i8-to-u8` | `I8 -> U8` | [data/machine](data/machine.md#v-saturating-i8-to-u8) |
| `saturating-i8-to-usize` | `I8 -> Usize` | [data/machine](data/machine.md#v-saturating-i8-to-usize) |
| `saturating-isize-to-i16` | `Isize -> I16` | [data/machine](data/machine.md#v-saturating-isize-to-i16) |
| `saturating-isize-to-i32` | `Isize -> I32` | [data/machine](data/machine.md#v-saturating-isize-to-i32) |
| `saturating-isize-to-i64` | `Isize -> I64` | [data/machine](data/machine.md#v-saturating-isize-to-i64) |
| `saturating-isize-to-i8` | `Isize -> I8` | [data/machine](data/machine.md#v-saturating-isize-to-i8) |
| `saturating-isize-to-isize` | `Isize -> Isize` | [data/machine](data/machine.md#v-saturating-isize-to-isize) |
| `saturating-isize-to-u16` | `Isize -> U16` | [data/machine](data/machine.md#v-saturating-isize-to-u16) |
| `saturating-isize-to-u32` | `Isize -> U32` | [data/machine](data/machine.md#v-saturating-isize-to-u32) |
| `saturating-isize-to-u64` | `Isize -> U64` | [data/machine](data/machine.md#v-saturating-isize-to-u64) |
| `saturating-isize-to-u8` | `Isize -> U8` | [data/machine](data/machine.md#v-saturating-isize-to-u8) |
| `saturating-isize-to-usize` | `Isize -> Usize` | [data/machine](data/machine.md#v-saturating-isize-to-usize) |
| `saturating-mul-i16` | `I16 -> I16 -> I16` | [prim/machine](prim/machine.md#v-saturating-mul-i16) |
| `saturating-mul-i32` | `I32 -> I32 -> I32` | [prim/machine](prim/machine.md#v-saturating-mul-i32) |
| `saturating-mul-i64` | `I64 -> I64 -> I64` | [prim/machine](prim/machine.md#v-saturating-mul-i64) |
| `saturating-mul-i8` | `I8 -> I8 -> I8` | [prim/machine](prim/machine.md#v-saturating-mul-i8) |
| `saturating-mul-isize` | `Isize -> Isize -> Isize` | [data/machine](data/machine.md#v-saturating-mul-isize) |
| `saturating-mul-u16` | `U16 -> U16 -> U16` | [prim/machine](prim/machine.md#v-saturating-mul-u16) |
| `saturating-mul-u32` | `U32 -> U32 -> U32` | [prim/machine](prim/machine.md#v-saturating-mul-u32) |
| `saturating-mul-u64` | `U64 -> U64 -> U64` | [prim/machine](prim/machine.md#v-saturating-mul-u64) |
| `saturating-mul-u8` | `U8 -> U8 -> U8` | [prim/machine](prim/machine.md#v-saturating-mul-u8) |
| `saturating-mul-usize` | `Usize -> Usize -> Usize` | [data/machine](data/machine.md#v-saturating-mul-usize) |
| `saturating-neg-i16` | `I16 -> I16` | [data/machine](data/machine.md#v-saturating-neg-i16) |
| `saturating-neg-i32` | `I32 -> I32` | [data/machine](data/machine.md#v-saturating-neg-i32) |
| `saturating-neg-i64` | `I64 -> I64` | [data/machine](data/machine.md#v-saturating-neg-i64) |
| `saturating-neg-i8` | `I8 -> I8` | [data/machine](data/machine.md#v-saturating-neg-i8) |
| `saturating-neg-isize` | `Isize -> Isize` | [data/machine](data/machine.md#v-saturating-neg-isize) |
| `saturating-neg-u16` | `U16 -> U16` | [data/machine](data/machine.md#v-saturating-neg-u16) |
| `saturating-neg-u32` | `U32 -> U32` | [data/machine](data/machine.md#v-saturating-neg-u32) |
| `saturating-neg-u64` | `U64 -> U64` | [data/machine](data/machine.md#v-saturating-neg-u64) |
| `saturating-neg-u8` | `U8 -> U8` | [data/machine](data/machine.md#v-saturating-neg-u8) |
| `saturating-neg-usize` | `Usize -> Usize` | [data/machine](data/machine.md#v-saturating-neg-usize) |
| `saturating-sub` | `Nat -> Nat -> Nat` | [data/nat](data/nat.md#v-saturating-sub) |
| `saturating-sub-bounded` | `a : Nat -> b : Nat -> { cinch-result: Nat \| cinch-result <= a }` | [data/nat](data/nat.md#v-saturating-sub-bounded) |
| `saturating-sub-i16` | `I16 -> I16 -> I16` | [prim/machine](prim/machine.md#v-saturating-sub-i16) |
| `saturating-sub-i32` | `I32 -> I32 -> I32` | [prim/machine](prim/machine.md#v-saturating-sub-i32) |
| `saturating-sub-i64` | `I64 -> I64 -> I64` | [prim/machine](prim/machine.md#v-saturating-sub-i64) |
| `saturating-sub-i8` | `I8 -> I8 -> I8` | [prim/machine](prim/machine.md#v-saturating-sub-i8) |
| `saturating-sub-isize` | `Isize -> Isize -> Isize` | [data/machine](data/machine.md#v-saturating-sub-isize) |
| `saturating-sub-u16` | `U16 -> U16 -> U16` | [prim/machine](prim/machine.md#v-saturating-sub-u16) |
| `saturating-sub-u32` | `U32 -> U32 -> U32` | [prim/machine](prim/machine.md#v-saturating-sub-u32) |
| `saturating-sub-u64` | `U64 -> U64 -> U64` | [prim/machine](prim/machine.md#v-saturating-sub-u64) |
| `saturating-sub-u8` | `U8 -> U8 -> U8` | [prim/machine](prim/machine.md#v-saturating-sub-u8) |
| `saturating-sub-usize` | `Usize -> Usize -> Usize` | [data/machine](data/machine.md#v-saturating-sub-usize) |
| `saturating-u16-to-i16` | `U16 -> I16` | [data/machine](data/machine.md#v-saturating-u16-to-i16) |
| `saturating-u16-to-i32` | `U16 -> I32` | [data/machine](data/machine.md#v-saturating-u16-to-i32) |
| `saturating-u16-to-i64` | `U16 -> I64` | [data/machine](data/machine.md#v-saturating-u16-to-i64) |
| `saturating-u16-to-i8` | `U16 -> I8` | [data/machine](data/machine.md#v-saturating-u16-to-i8) |
| `saturating-u16-to-isize` | `U16 -> Isize` | [data/machine](data/machine.md#v-saturating-u16-to-isize) |
| `saturating-u16-to-u16` | `U16 -> U16` | [data/machine](data/machine.md#v-saturating-u16-to-u16) |
| `saturating-u16-to-u32` | `U16 -> U32` | [data/machine](data/machine.md#v-saturating-u16-to-u32) |
| `saturating-u16-to-u64` | `U16 -> U64` | [data/machine](data/machine.md#v-saturating-u16-to-u64) |
| `saturating-u16-to-u8` | `U16 -> U8` | [data/machine](data/machine.md#v-saturating-u16-to-u8) |
| `saturating-u16-to-usize` | `U16 -> Usize` | [data/machine](data/machine.md#v-saturating-u16-to-usize) |
| `saturating-u32-to-i16` | `U32 -> I16` | [data/machine](data/machine.md#v-saturating-u32-to-i16) |
| `saturating-u32-to-i32` | `U32 -> I32` | [data/machine](data/machine.md#v-saturating-u32-to-i32) |
| `saturating-u32-to-i64` | `U32 -> I64` | [data/machine](data/machine.md#v-saturating-u32-to-i64) |
| `saturating-u32-to-i8` | `U32 -> I8` | [data/machine](data/machine.md#v-saturating-u32-to-i8) |
| `saturating-u32-to-isize` | `U32 -> Isize` | [data/machine](data/machine.md#v-saturating-u32-to-isize) |
| `saturating-u32-to-u16` | `U32 -> U16` | [data/machine](data/machine.md#v-saturating-u32-to-u16) |
| `saturating-u32-to-u32` | `U32 -> U32` | [data/machine](data/machine.md#v-saturating-u32-to-u32) |
| `saturating-u32-to-u64` | `U32 -> U64` | [data/machine](data/machine.md#v-saturating-u32-to-u64) |
| `saturating-u32-to-u8` | `U32 -> U8` | [data/machine](data/machine.md#v-saturating-u32-to-u8) |
| `saturating-u32-to-usize` | `U32 -> Usize` | [data/machine](data/machine.md#v-saturating-u32-to-usize) |
| `saturating-u64-to-i16` | `U64 -> I16` | [data/machine](data/machine.md#v-saturating-u64-to-i16) |
| `saturating-u64-to-i32` | `U64 -> I32` | [data/machine](data/machine.md#v-saturating-u64-to-i32) |
| `saturating-u64-to-i64` | `U64 -> I64` | [data/machine](data/machine.md#v-saturating-u64-to-i64) |
| `saturating-u64-to-i8` | `U64 -> I8` | [data/machine](data/machine.md#v-saturating-u64-to-i8) |
| `saturating-u64-to-isize` | `U64 -> Isize` | [data/machine](data/machine.md#v-saturating-u64-to-isize) |
| `saturating-u64-to-u16` | `U64 -> U16` | [data/machine](data/machine.md#v-saturating-u64-to-u16) |
| `saturating-u64-to-u32` | `U64 -> U32` | [data/machine](data/machine.md#v-saturating-u64-to-u32) |
| `saturating-u64-to-u64` | `U64 -> U64` | [data/machine](data/machine.md#v-saturating-u64-to-u64) |
| `saturating-u64-to-u8` | `U64 -> U8` | [data/machine](data/machine.md#v-saturating-u64-to-u8) |
| `saturating-u64-to-usize` | `U64 -> Usize` | [data/machine](data/machine.md#v-saturating-u64-to-usize) |
| `saturating-u8-to-i16` | `U8 -> I16` | [data/machine](data/machine.md#v-saturating-u8-to-i16) |
| `saturating-u8-to-i32` | `U8 -> I32` | [data/machine](data/machine.md#v-saturating-u8-to-i32) |
| `saturating-u8-to-i64` | `U8 -> I64` | [data/machine](data/machine.md#v-saturating-u8-to-i64) |
| `saturating-u8-to-i8` | `U8 -> I8` | [data/machine](data/machine.md#v-saturating-u8-to-i8) |
| `saturating-u8-to-isize` | `U8 -> Isize` | [data/machine](data/machine.md#v-saturating-u8-to-isize) |
| `saturating-u8-to-u16` | `U8 -> U16` | [data/machine](data/machine.md#v-saturating-u8-to-u16) |
| `saturating-u8-to-u32` | `U8 -> U32` | [data/machine](data/machine.md#v-saturating-u8-to-u32) |
| `saturating-u8-to-u64` | `U8 -> U64` | [data/machine](data/machine.md#v-saturating-u8-to-u64) |
| `saturating-u8-to-u8` | `U8 -> U8` | [data/machine](data/machine.md#v-saturating-u8-to-u8) |
| `saturating-u8-to-usize` | `U8 -> Usize` | [data/machine](data/machine.md#v-saturating-u8-to-usize) |
| `saturating-usize-to-i16` | `Usize -> I16` | [data/machine](data/machine.md#v-saturating-usize-to-i16) |
| `saturating-usize-to-i32` | `Usize -> I32` | [data/machine](data/machine.md#v-saturating-usize-to-i32) |
| `saturating-usize-to-i64` | `Usize -> I64` | [data/machine](data/machine.md#v-saturating-usize-to-i64) |
| `saturating-usize-to-i8` | `Usize -> I8` | [data/machine](data/machine.md#v-saturating-usize-to-i8) |
| `saturating-usize-to-isize` | `Usize -> Isize` | [data/machine](data/machine.md#v-saturating-usize-to-isize) |
| `saturating-usize-to-u16` | `Usize -> U16` | [data/machine](data/machine.md#v-saturating-usize-to-u16) |
| `saturating-usize-to-u32` | `Usize -> U32` | [data/machine](data/machine.md#v-saturating-usize-to-u32) |
| `saturating-usize-to-u64` | `Usize -> U64` | [data/machine](data/machine.md#v-saturating-usize-to-u64) |
| `saturating-usize-to-u8` | `Usize -> U8` | [data/machine](data/machine.md#v-saturating-usize-to-u8) |
| `saturating-usize-to-usize` | `Usize -> Usize` | [data/machine](data/machine.md#v-saturating-usize-to-usize) |
| `sb-clear` | `(data/string.StringBuilder %1 -> data/string.StringBuilder)` | [data/string](data/string.md#v-sb-clear) |
| `sb-finish` | `(data/string.StringBuilder %1 -> data/string.String)` | [data/string](data/string.md#v-sb-finish) |
| `sb-finish-bytes` | `(data/string.StringBuilder %1 -> Bytes)` | [data/string](data/string.md#v-sb-finish-bytes) |
| `sb-flush-span` | `forall (e: Row). (data/string.StringBuilder %1 -> ((Bytes -> (I64 -> (I64 -> [..e] Unit))) -> [..e] data/string.StringBuilder))` | [data/string](data/string.md#v-sb-flush-span) |
| `sb-is-empty` | `(data/string.StringBuilder %1 -> (Bool, data/string.StringBuilder))` | [data/string](data/string.md#v-sb-is-empty) |
| `sb-len` | `(data/string.StringBuilder %1 -> (I64, data/string.StringBuilder))` | [data/string](data/string.md#v-sb-len) |
| `sb-new` | `(Unit -> data/string.StringBuilder)` | [data/string](data/string.md#v-sb-new) |
| `sb-prepend-str` | `(data/string.StringBuilder %1 -> (data/string.String -> data/string.StringBuilder))` | [data/string](data/string.md#v-sb-prepend-str) |
| `sb-push-ascii` | `(data/string.StringBuilder %1 -> ({ r: Nat \| (0 <= r && r <= 127) } -> data/string.StringBuilder))` | [data/string](data/string.md#v-sb-push-ascii) |
| `sb-push-builder` | `(data/string.StringBuilder %1 -> (data/string.StringBuilder %1 -> data/string.StringBuilder))` | [data/string](data/string.md#v-sb-push-builder) |
| `sb-push-char` | `(data/string.StringBuilder %1 -> (Char -> data/string.StringBuilder))` | [data/string](data/string.md#v-sb-push-char) |
| `sb-push-hex-u64` | `(data/string.StringBuilder %1 -> (U64 -> data/string.StringBuilder))` | [data/string](data/string.md#v-sb-push-hex-u64) |
| `sb-push-i64` | `(data/string.StringBuilder %1 -> (I64 -> data/string.StringBuilder))` | [data/string](data/string.md#v-sb-push-i64) |
| `sb-push-line` | `(data/string.StringBuilder %1 -> (data/string.String -> data/string.StringBuilder))` | [data/string](data/string.md#v-sb-push-line) |
| `sb-push-line-strs` | `(data/string.StringBuilder %1 -> ((data/core.List data/string.String) -> data/string.StringBuilder))` | [data/string](data/string.md#v-sb-push-line-strs) |
| `sb-push-repeat-ascii` | `(data/string.StringBuilder %1 -> ({ r: Nat \| (0 <= r && r <= 127) } -> (I64 -> data/string.StringBuilder)))` | [data/string](data/string.md#v-sb-push-repeat-ascii) |
| `sb-push-str` | `(data/string.StringBuilder %1 -> (data/string.String -> data/string.StringBuilder))` | [data/string](data/string.md#v-sb-push-str) |
| `sb-push-strs` | `(data/string.StringBuilder %1 -> ((data/core.List data/string.String) -> data/string.StringBuilder))` | [data/string](data/string.md#v-sb-push-strs) |
| `sb-push-u64` | `(data/string.StringBuilder %1 -> (U64 -> data/string.StringBuilder))` | [data/string](data/string.md#v-sb-push-u64) |
| `sb-reserve` | `(data/string.StringBuilder %1 -> (I64 -> data/string.StringBuilder))` | [data/string](data/string.md#v-sb-reserve) |
| `sb-sink-finish` | `forall (r: Region). ((data/string.StringSink r) %1 -> [IO r] Unit)` | [data/string](data/string.md#v-sb-sink-finish) |
| `sb-sink-flush` | `forall (r: Region). ((data/string.StringSink r) %1 -> [IO r] (data/string.StringSink r))` | [data/string](data/string.md#v-sb-sink-flush) |
| `sb-sink-new` | `forall (r: Region). (I64 -> ((Bytes -> [IO r] Unit) -> (data/string.StringSink r)))` | [data/string](data/string.md#v-sb-sink-new) |
| `sb-sink-push-ascii` | `forall r. (data/string.StringSink r %1 -> ({ r: Nat \| (0 <= r && r <= 127) } -> [IO r] data/string.StringSink r))` | [data/string](data/string.md#v-sb-sink-push-ascii) |
| `sb-sink-push-char` | `forall (r: Region). ((data/string.StringSink r) %1 -> (Char -> [IO r] (data/string.StringSink r)))` | [data/string](data/string.md#v-sb-sink-push-char) |
| `sb-sink-push-hex-u64` | `forall (r: Region). ((data/string.StringSink r) %1 -> (U64 -> [IO r] (data/string.StringSink r)))` | [data/string](data/string.md#v-sb-sink-push-hex-u64) |
| `sb-sink-push-i64` | `forall (r: Region). ((data/string.StringSink r) %1 -> (I64 -> [IO r] (data/string.StringSink r)))` | [data/string](data/string.md#v-sb-sink-push-i64) |
| `sb-sink-push-line` | `forall (r: Region). ((data/string.StringSink r) %1 -> (data/string.String -> [IO r] (data/string.StringSink r)))` | [data/string](data/string.md#v-sb-sink-push-line) |
| `sb-sink-push-line-strs` | `forall (r: Region). ((data/string.StringSink r) %1 -> ((data/core.List data/string.String) -> [IO r] (data/string.StringSink r)))` | [data/string](data/string.md#v-sb-sink-push-line-strs) |
| `sb-sink-push-str` | `forall (r: Region). ((data/string.StringSink r) %1 -> (data/string.String -> [IO r] (data/string.StringSink r)))` | [data/string](data/string.md#v-sb-sink-push-str) |
| `sb-sink-push-strs` | `forall (r: Region). ((data/string.StringSink r) %1 -> ((data/core.List data/string.String) -> [IO r] (data/string.StringSink r)))` | [data/string](data/string.md#v-sb-sink-push-strs) |
| `sb-sink-push-u64` | `forall (r: Region). ((data/string.StringSink r) %1 -> (U64 -> [IO r] (data/string.StringSink r)))` | [data/string](data/string.md#v-sb-sink-push-u64) |
| `sb-sink-span-new` | `forall (r: Region). (I64 -> ((Bytes -> (I64 -> (I64 -> [IO r] Unit))) -> (data/string.StringSink r)))` | [data/string](data/string.md#v-sb-sink-span-new) |
| `sb-with-capacity` | `(I64 -> data/string.StringBuilder)` | [data/string](data/string.md#v-sb-with-capacity) |
| `sb-with-headroom` | `(I64 -> (I64 -> data/string.StringBuilder))` | [data/string](data/string.md#v-sb-with-headroom) |
| `scalar-sum-wrap32` | `forall (n: Nat) region. (Ref region Vec n U32 -> U32)` | [data/producer](data/producer.md#v-scalar-sum-wrap32) |
| `scanl` | `forall (a: Type) (b: Type). ((b -> (a -> b)) -> (b -> ((data/core.List a) -> (data/core.List b))))` | [data/list](data/list.md#v-scanl) |
| `scanr` | `forall (a: Type) (b: Type). ((a -> (b -> b)) -> (b -> ((data/core.List a) -> (data/core.List b))))` | [data/list](data/list.md#v-scanr) |
| `sha256-bytes` | `Bytes -> Bytes` | [data/bytes](data/bytes.md#v-sha256-bytes) |
| `sign-bit-f32` | `F32 -> Bool` | [data/machine](data/machine.md#v-sign-bit-f32) |
| `sign-bit-f64` | `F64 -> Bool` | [data/machine](data/machine.md#v-sign-bit-f64) |
| `simd-sum-wrap32` | `forall t w (n: Nat) region. (data/target.VecU32Target t w -> (Ref region Vec n U32 -> U32))` | [data/target](data/target.md#v-simd-sum-wrap32) |
| `snd` | `forall (a: Type) (b: Type). ((a, b) -> b)` | [function/combinators](function/combinators.md#v-snd) |
| `sort` | `forall (a: Type). (ord: relation/ord.Ord a) => ((data/core.List a) -> (data/core.List a))` | [data/list](data/list.md#v-sort) |
| `sort-by` | `forall (a: Type). ((a -> (a -> data/ordering.Ordering)) -> ((data/core.List a) -> (data/core.List a)))` | [data/list](data/list.md#v-sort-by) |
| `span` | `forall (a: Type). ((a -> Bool) -> ((data/core.List a) -> ((data/core.List a), (data/core.List a))))` | [data/list](data/list.md#v-span) |
| `span-column` | `(data/reflect.Span -> Nat)` | [data/reflect](data/reflect.md#v-span-column) |
| `span-line` | `(data/reflect.Span -> Nat)` | [data/reflect](data/reflect.md#v-span-line) |
| `split-at` | `forall (a: Type). (Nat -> ((data/core.List a) -> ((data/core.List a), (data/core.List a))))` | [data/list](data/list.md#v-split-at) |
| `sqrt-f32` | `F32 -> F32` | [data/machine](data/machine.md#v-sqrt-f32) |
| `sqrt-f64` | `F64 -> F64` | [data/machine](data/machine.md#v-sqrt-f64) |
| `string-byte-index-from` | `(arg1 <= (data/bytes.bytes-len arg0)) => ((arg0: Bytes) -> ((arg1: Nat) -> ((arg2: Nat) -> { r: Nat \| (arg1 <= r && r <= (data/bytes.bytes-len arg0)) })))` | [data/string](data/string.md#v-string-byte-index-from) |
| `string-byte-length` | `(data/string.String -> Nat)` | [data/string](data/string.md#v-string-byte-length) |
| `string-byte-length-i64` | `(data/string.String -> { cinch-result: I64 \| 0 <= cinch-result })` | [data/string](data/string.md#v-string-byte-length-i64) |
| `string-char-at` | `(data/string.String -> (Nat -> (data/core.Option Char)))` | [data/string](data/string.md#v-string-char-at) |
| `string-char-at-from` | `(Bytes -> (Nat -> (Nat -> (data/core.Option Char))))` | [data/string](data/string.md#v-string-char-at-from) |
| `string-clone` | `(data/string.String -> data/string.String)` | [data/string](data/string.md#v-string-clone) |
| `string-compare` | `(data/string.String -> (data/string.String -> I64))` | [data/string](data/string.md#v-string-compare) |
| `string-concat` | `(data/string.String -> (data/string.String -> data/string.String))` | [data/string](data/string.md#v-string-concat) |
| `string-concat-all` | `((data/core.List data/string.String) -> data/string.String)` | [data/string](data/string.md#v-string-concat-all) |
| `string-from-bytes` | `(Bytes -> (data/core.Option data/string.String))` | [data/string](data/string.md#v-string-from-bytes) |
| `string-from-hex-u64` | `(U64 -> data/string.String)` | [data/string](data/string.md#v-string-from-hex-u64) |
| `string-from-i64` | `(I64 -> data/string.String)` | [data/string](data/string.md#v-string-from-i64) |
| `string-from-int` | `(Int -> data/string.String)` | [data/string](data/string.md#v-string-from-int) |
| `string-from-nat` | `(Nat -> data/string.String)` | [data/string](data/string.md#v-string-from-nat) |
| `string-from-u64` | `(U64 -> data/string.String)` | [data/string](data/string.md#v-string-from-u64) |
| `string-get-u8-at` | `(data/string.String -> (I64 -> U8))` | [data/string](data/string.md#v-string-get-u8-at) |
| `string-has-prefix` | `(data/string.String -> (data/string.String -> Bool))` | [data/string](data/string.md#v-string-has-prefix) |
| `string-has-substring` | `(data/string.String -> (data/string.String -> Bool))` | [data/string](data/string.md#v-string-has-substring) |
| `string-has-suffix` | `(data/string.String -> (data/string.String -> Bool))` | [data/string](data/string.md#v-string-has-suffix) |
| `string-join` | `((data/core.List data/string.String) -> (data/string.String -> data/string.String))` | [data/string](data/string.md#v-string-join) |
| `string-length` | `(data/string.String -> Nat)` | [data/string](data/string.md#v-string-length) |
| `string-length-from` | `Bytes -> Nat -> Nat -> Nat` | [data/string](data/string.md#v-string-length-from) |
| `string-load-le64-at` | `(data/string.String -> (I64 -> U64))` | [data/string](data/string.md#v-string-load-le64-at) |
| `string-repeat` | `(Nat -> (data/string.String -> data/string.String))` | [data/string](data/string.md#v-string-repeat) |
| `string-scalar-index` | `(Char -> (data/string.String -> (data/core.Option Nat)))` | [data/string](data/string.md#v-string-scalar-index) |
| `string-slice` | `(data/string.String -> (Nat -> (Nat -> data/string.String)))` | [data/string](data/string.md#v-string-slice) |
| `string-substring-index` | `(data/string.String -> (data/string.String -> (data/core.Option Nat)))` | [data/string](data/string.md#v-string-substring-index) |
| `string-to-bytes` | `(data/string.String -> Bytes)` | [data/string](data/string.md#v-string-to-bytes) |
| `string-utf8-first` | `(data/string.String -> (data/core.Option (Char, Nat)))` | [data/string](data/string.md#v-string-utf8-first) |
| `string-utf8-last` | `(data/string.String -> (data/core.Option (Char, Nat)))` | [data/string](data/string.md#v-string-utf8-last) |
| `sub-f32` | `F32 -> F32 -> F32` | [data/machine](data/machine.md#v-sub-f32) |
| `sub-f64` | `F64 -> F64 -> F64` | [data/machine](data/machine.md#v-sub-f64) |
| `sub-finite-f32` | `x : { cinch-result: F32 \| Finite cinch-result } -> y : { cinch-result: F32 \| Finite cinch-result } -> { cinch-result: F32 \| NotNaN cinch-result }` | [data/machine](data/machine.md#v-sub-finite-f32) |
| `sub-finite-f64` | `x : { cinch-result: F64 \| Finite cinch-result } -> y : { cinch-result: F64 \| Finite cinch-result } -> { cinch-result: F64 \| NotNaN cinch-result }` | [data/machine](data/machine.md#v-sub-finite-f64) |
| `subsequences` | `forall (a: Type). ((data/core.List a) -> (data/core.List (data/core.List a)))` | [data/list](data/list.md#v-subsequences) |
| `sum-list` | `forall (a: Type). (add: algebra/arithmetic.Add a) => (a -> ((data/core.List a) -> a))` | [data/list](data/list.md#v-sum-list) |
| `swap` | `forall (a: Type) (b: Type). ((a, b) -> (b, a))` | [function/combinators](function/combinators.md#v-swap) |
| `swap-bytes-i16` | `I16 -> I16` | [prim/machine](prim/machine.md#v-swap-bytes-i16) |
| `swap-bytes-i32` | `I32 -> I32` | [prim/machine](prim/machine.md#v-swap-bytes-i32) |
| `swap-bytes-i64` | `I64 -> I64` | [prim/machine](prim/machine.md#v-swap-bytes-i64) |
| `swap-bytes-i8` | `I8 -> I8` | [data/machine](data/machine.md#v-swap-bytes-i8) |
| `swap-bytes-isize` | `Isize -> Isize` | [data/machine](data/machine.md#v-swap-bytes-isize) |
| `swap-bytes-u16` | `U16 -> U16` | [prim/machine](prim/machine.md#v-swap-bytes-u16) |
| `swap-bytes-u32` | `U32 -> U32` | [prim/machine](prim/machine.md#v-swap-bytes-u32) |
| `swap-bytes-u64` | `U64 -> U64` | [prim/machine](prim/machine.md#v-swap-bytes-u64) |
| `swap-bytes-u8` | `U8 -> U8` | [data/machine](data/machine.md#v-swap-bytes-u8) |
| `swap-bytes-usize` | `Usize -> Usize` | [data/machine](data/machine.md#v-swap-bytes-usize) |
| `sym-name` | `(Symbol -> data/string.String)` | [data/symbol](data/symbol.md#v-sym-name) |
| `symbol-name` | `(Symbol -> data/string.String)` | [data/reflect](data/reflect.md#v-symbol-name) |
| `tail` | `forall (a: Type). ((data/core.List a) -> (data/core.Option (data/core.List a)))` | [data/list](data/list.md#v-tail) |
| `tail-cons` | `forall a. ((x: a) -> ((xs: data/core.List a) -> (data/list.tail @(a) (data/core.Cons @(a) x xs)) == (data/core.Some @(data/core.List a) xs)))` | [data/list](data/list.md#v-tail-cons) |
| `take` | `forall (a: Type). (Nat -> ((data/core.List a) -> (data/core.List a)))` | [data/list](data/list.md#v-take) |
| `target-endian` | `data/machine.TargetEndian` | [data/machine](data/machine.md#v-target-endian) |
| `target-is-big-endian` | `Bool` | [data/machine](data/machine.md#v-target-is-big-endian) |
| `target-is-little-endian` | `Bool` | [data/machine](data/machine.md#v-target-is-little-endian) |
| `to-lower-ascii` | `Char -> Char` | [data/char](data/char.md#v-to-lower-ascii) |
| `to-upper-ascii` | `Char -> Char` | [data/char](data/char.md#v-to-upper-ascii) |
| `total-order-f32` | `(F32 -> (F32 -> data/ordering.Ordering))` | [data/machine](data/machine.md#v-total-order-f32) |
| `total-order-f64` | `(F64 -> (F64 -> data/ordering.Ordering))` | [data/machine](data/machine.md#v-total-order-f64) |
| `trailing-zeros-i16` | `I16 -> { cinch-result: U32 \| (0 <= cinch-result && cinch-result <= 16) }` | [prim/machine](prim/machine.md#v-trailing-zeros-i16) |
| `trailing-zeros-i32` | `I32 -> { cinch-result: U32 \| (0 <= cinch-result && cinch-result <= 32) }` | [prim/machine](prim/machine.md#v-trailing-zeros-i32) |
| `trailing-zeros-i64` | `I64 -> { cinch-result: U32 \| (0 <= cinch-result && cinch-result <= 64) }` | [prim/machine](prim/machine.md#v-trailing-zeros-i64) |
| `trailing-zeros-i8` | `I8 -> { cinch-result: U32 \| (0 <= cinch-result && cinch-result <= 8) }` | [prim/machine](prim/machine.md#v-trailing-zeros-i8) |
| `trailing-zeros-isize` | `Isize -> U32` | [data/machine](data/machine.md#v-trailing-zeros-isize) |
| `trailing-zeros-u16` | `U16 -> { cinch-result: U32 \| (0 <= cinch-result && cinch-result <= 16) }` | [prim/machine](prim/machine.md#v-trailing-zeros-u16) |
| `trailing-zeros-u32` | `U32 -> { cinch-result: U32 \| (0 <= cinch-result && cinch-result <= 32) }` | [prim/machine](prim/machine.md#v-trailing-zeros-u32) |
| `trailing-zeros-u64` | `U64 -> { cinch-result: U32 \| (0 <= cinch-result && cinch-result <= 64) }` | [prim/machine](prim/machine.md#v-trailing-zeros-u64) |
| `trailing-zeros-u8` | `U8 -> { cinch-result: U32 \| (0 <= cinch-result && cinch-result <= 8) }` | [prim/machine](prim/machine.md#v-trailing-zeros-u8) |
| `trailing-zeros-usize` | `Usize -> U32` | [data/machine](data/machine.md#v-trailing-zeros-usize) |
| `transpose` | `forall (a: Type). ((data/core.List (data/core.List a)) -> (data/core.List (data/core.List a)))` | [data/list](data/list.md#v-transpose) |
| `trunc-f32` | `F32 -> F32` | [data/machine](data/machine.md#v-trunc-f32) |
| `trunc-f64` | `F64 -> F64` | [data/machine](data/machine.md#v-trunc-f64) |
| `type-expr-text` | `(data/reflect.TypeExpr -> data/string.String)` | [data/reflect](data/reflect.md#v-type-expr-text) |
| `u16-from-be` | `U16 -> U16` | [data/machine](data/machine.md#v-u16-from-be) |
| `u16-from-le` | `U16 -> U16` | [data/machine](data/machine.md#v-u16-from-le) |
| `u16-to-be` | `U16 -> U16` | [data/machine](data/machine.md#v-u16-to-be) |
| `u16-to-f32` | `U16 -> F32` | [prim/machine](prim/machine.md#v-u16-to-f32) |
| `u16-to-f64` | `U16 -> F64` | [prim/machine](prim/machine.md#v-u16-to-f64) |
| `u16-to-i32` | `x : U16 -> { cinch-result: I32 \| ((0 <= cinch-result && cinch-result <= 65535) && cinch-result == x) }` | [prim/machine](prim/machine.md#v-u16-to-i32) |
| `u16-to-i64` | `x : U16 -> { cinch-result: I64 \| ((0 <= cinch-result && cinch-result <= 65535) && cinch-result == x) }` | [prim/machine](prim/machine.md#v-u16-to-i64) |
| `u16-to-isize` | `x : U16 -> { cinch-result: Isize \| ((0 <= cinch-result && cinch-result <= 65535) && cinch-result == x) }` | [prim/machine](prim/machine.md#v-u16-to-isize) |
| `u16-to-le` | `U16 -> U16` | [data/machine](data/machine.md#v-u16-to-le) |
| `u16-to-nat` | `U16 -> { r: Nat \| (0 <= r && r <= 65535) }` | [data/machine](data/machine.md#v-u16-to-nat) |
| `u16-to-u16` | `U16 -> U16` | [data/machine](data/machine.md#v-u16-to-u16) |
| `u16-to-u32` | `x : U16 -> { cinch-result: U32 \| ((0 <= cinch-result && cinch-result <= 65535) && cinch-result == x) }` | [prim/machine](prim/machine.md#v-u16-to-u32) |
| `u16-to-u64` | `x : U16 -> { cinch-result: U64 \| ((0 <= cinch-result && cinch-result <= 65535) && cinch-result == x) }` | [prim/machine](prim/machine.md#v-u16-to-u64) |
| `u16-to-usize` | `x : U16 -> { cinch-result: Usize \| ((0 <= cinch-result && cinch-result <= 65535) && cinch-result == x) }` | [prim/machine](prim/machine.md#v-u16-to-usize) |
| `u32-from-be` | `U32 -> U32` | [data/machine](data/machine.md#v-u32-from-be) |
| `u32-from-le` | `U32 -> U32` | [data/machine](data/machine.md#v-u32-from-le) |
| `u32-to-be` | `U32 -> U32` | [data/machine](data/machine.md#v-u32-to-be) |
| `u32-to-char` | `(U32 -> (data/core.Option Char))` | [data/char](data/char.md#v-u32-to-char) |
| `u32-to-f32` | `U32 -> F32` | [prim/machine](prim/machine.md#v-u32-to-f32) |
| `u32-to-f64` | `U32 -> F64` | [prim/machine](prim/machine.md#v-u32-to-f64) |
| `u32-to-i64` | `x : U32 -> { cinch-result: I64 \| ((0 <= cinch-result && cinch-result <= 4294967295) && cinch-result == x) }` | [prim/machine](prim/machine.md#v-u32-to-i64) |
| `u32-to-isize` | `x : { cinch-result: U32 \| (0 <= cinch-result && cinch-result <= 2147483647) } -> { cinch-result: Isize \| ((0 <= cinch-result && cinch-result <= 2147483647) && cinch-result == x) }` | [prim/machine](prim/machine.md#v-u32-to-isize) |
| `u32-to-le` | `U32 -> U32` | [data/machine](data/machine.md#v-u32-to-le) |
| `u32-to-nat` | `U32 -> { r: Nat \| (0 <= r && r <= 4294967295) }` | [data/machine](data/machine.md#v-u32-to-nat) |
| `u32-to-u32` | `U32 -> U32` | [data/machine](data/machine.md#v-u32-to-u32) |
| `u32-to-u64` | `x : U32 -> { cinch-result: U64 \| ((0 <= cinch-result && cinch-result <= 4294967295) && cinch-result == x) }` | [prim/machine](prim/machine.md#v-u32-to-u64) |
| `u32-to-usize` | `x : U32 -> { cinch-result: Usize \| ((0 <= cinch-result && cinch-result <= 4294967295) && cinch-result == x) }` | [prim/machine](prim/machine.md#v-u32-to-usize) |
| `u64-from-be` | `U64 -> U64` | [data/machine](data/machine.md#v-u64-from-be) |
| `u64-from-le` | `U64 -> U64` | [data/machine](data/machine.md#v-u64-from-le) |
| `u64-to-be` | `U64 -> U64` | [data/machine](data/machine.md#v-u64-to-be) |
| `u64-to-f32` | `U64 -> F32` | [prim/machine](prim/machine.md#v-u64-to-f32) |
| `u64-to-f64` | `U64 -> F64` | [prim/machine](prim/machine.md#v-u64-to-f64) |
| `u64-to-le` | `U64 -> U64` | [data/machine](data/machine.md#v-u64-to-le) |
| `u64-to-u64` | `U64 -> U64` | [data/machine](data/machine.md#v-u64-to-u64) |
| `u64-to-usize` | `x : { cinch-result: U64 \| (0 <= cinch-result && cinch-result <= 4294967295) } -> { cinch-result: Usize \| cinch-result == x }` | [prim/machine](prim/machine.md#v-u64-to-usize) |
| `u8-to-f32` | `U8 -> F32` | [prim/machine](prim/machine.md#v-u8-to-f32) |
| `u8-to-f64` | `U8 -> F64` | [prim/machine](prim/machine.md#v-u8-to-f64) |
| `u8-to-i16` | `x : U8 -> { cinch-result: I16 \| ((0 <= cinch-result && cinch-result <= 255) && cinch-result == x) }` | [prim/machine](prim/machine.md#v-u8-to-i16) |
| `u8-to-i32` | `x : U8 -> { cinch-result: I32 \| ((0 <= cinch-result && cinch-result <= 255) && cinch-result == x) }` | [prim/machine](prim/machine.md#v-u8-to-i32) |
| `u8-to-i64` | `x : U8 -> { cinch-result: I64 \| ((0 <= cinch-result && cinch-result <= 255) && cinch-result == x) }` | [prim/machine](prim/machine.md#v-u8-to-i64) |
| `u8-to-isize` | `x : U8 -> { cinch-result: Isize \| ((0 <= cinch-result && cinch-result <= 255) && cinch-result == x) }` | [prim/machine](prim/machine.md#v-u8-to-isize) |
| `u8-to-nat` | `U8 -> { r: Nat \| (0 <= r && r <= 255) }` | [data/machine](data/machine.md#v-u8-to-nat) |
| `u8-to-u16` | `x : U8 -> { cinch-result: U16 \| ((0 <= cinch-result && cinch-result <= 255) && cinch-result == x) }` | [prim/machine](prim/machine.md#v-u8-to-u16) |
| `u8-to-u32` | `x : U8 -> { cinch-result: U32 \| ((0 <= cinch-result && cinch-result <= 255) && cinch-result == x) }` | [prim/machine](prim/machine.md#v-u8-to-u32) |
| `u8-to-u64` | `x : U8 -> { cinch-result: U64 \| ((0 <= cinch-result && cinch-result <= 255) && cinch-result == x) }` | [prim/machine](prim/machine.md#v-u8-to-u64) |
| `u8-to-u8` | `U8 -> U8` | [data/machine](data/machine.md#v-u8-to-u8) |
| `u8-to-usize` | `x : U8 -> { cinch-result: Usize \| ((0 <= cinch-result && cinch-result <= 255) && cinch-result == x) }` | [prim/machine](prim/machine.md#v-u8-to-usize) |
| `uncurry` | `forall (a: Type) (b: Type) (c: Type). ((a -> (b -> c)) -> ((a, b) -> c))` | [function/combinators](function/combinators.md#v-uncurry) |
| `unfold` | `forall (a: Type) (b: Type). ((b -> (data/core.Option (a, b))) -> (b -> (data/core.List a)))` | [data/list](data/list.md#v-unfold) |
| `unpack` | `(data/string.String -> (data/core.List Char))` | [data/string](data/string.md#v-unpack) |
| `unzip` | `forall (a: Type) (b: Type). ((data/core.List (a, b)) -> ((data/core.List a), (data/core.List b)))` | [data/list](data/list.md#v-unzip) |
| `usize-to-f32` | `Usize -> F32` | [data/machine](data/machine.md#v-usize-to-f32) |
| `usize-to-f64` | `Usize -> F64` | [data/machine](data/machine.md#v-usize-to-f64) |
| `usize-to-u64` | `x : Usize -> { cinch-result: U64 \| cinch-result == x }` | [prim/machine](prim/machine.md#v-usize-to-u64) |
| `usize-to-usize` | `Usize -> Usize` | [data/machine](data/machine.md#v-usize-to-usize) |
| `utf8-at` | `(Bytes -> (Nat -> (data/core.Option (Char, Nat))))` | [data/string](data/string.md#v-utf8-at) |
| `utf8-char` | `(Nat -> (Nat -> (data/core.Option (Char, Nat))))` | [data/string](data/string.md#v-utf8-char) |
| `utf8-cont` | `((arg1 + arg2) <= (data/bytes.bytes-len arg0)) => ((arg0: Bytes) -> ((arg1: Nat) -> ((arg2: Nat) -> ((arg3: Nat) -> data/core.Option Nat))))` | [data/string](data/string.md#v-utf8-cont) |
| `utf8-encode-into` | `((arg1 + (data/string.utf8-encode-width arg2)) <= (data/bytes.bytes-len arg0)) => ((arg0: Bytes) -> ((arg1: Nat) -> ((arg2: Nat) -> Nat)))` | [data/string](data/string.md#v-utf8-encode-into) |
| `utf8-encode-width` | `Nat -> { r: Nat \| (1 <= r && r <= 4) }` | [data/string](data/string.md#v-utf8-encode-width) |
| `utf8-lead-payload` | `Nat -> Nat -> Nat` | [data/string](data/string.md#v-utf8-lead-payload) |
| `utf8-min` | `Nat -> Nat` | [data/string](data/string.md#v-utf8-min) |
| `utf8-valid-from` | `Bytes -> Nat -> Bool` | [data/string](data/string.md#v-utf8-valid-from) |
| `utf8-width` | `Nat -> Nat` | [data/string](data/string.md#v-utf8-width) |
| `vec-stream` | `forall (n: Nat) a region. (Ref region Vec n a -> data/producer.Producer (Ref region Vec n a) a)` | [data/producer](data/producer.md#v-vec-stream) |
| `with-string-builder` | `(I64 -> ((data/string.StringBuilder %1 -> data/string.StringBuilder) -> data/string.String))` | [data/string](data/string.md#v-with-string-builder) |
| `with-string-sink` | `forall (r: Region). (I64 -> ((Bytes -> [IO r] Unit) -> (((data/string.StringSink r) %1 -> [IO r] (data/string.StringSink r)) -> [IO r] Unit)))` | [data/string](data/string.md#v-with-string-sink) |
| `with-string-span-sink` | `forall (r: Region). (I64 -> ((Bytes -> (I64 -> (I64 -> [IO r] Unit))) -> (((data/string.StringSink r) %1 -> [IO r] (data/string.StringSink r)) -> [IO r] Unit)))` | [data/string](data/string.md#v-with-string-span-sink) |
| `wrapping-add-i16` | `I16 -> I16 -> I16` | [prim/machine](prim/machine.md#v-wrapping-add-i16) |
| `wrapping-add-i32` | `I32 -> I32 -> I32` | [prim/machine](prim/machine.md#v-wrapping-add-i32) |
| `wrapping-add-i64` | `I64 -> I64 -> I64` | [prim/machine](prim/machine.md#v-wrapping-add-i64) |
| `wrapping-add-i8` | `I8 -> I8 -> I8` | [prim/machine](prim/machine.md#v-wrapping-add-i8) |
| `wrapping-add-isize` | `Isize -> Isize -> Isize` | [data/machine](data/machine.md#v-wrapping-add-isize) |
| `wrapping-add-u16` | `U16 -> U16 -> U16` | [prim/machine](prim/machine.md#v-wrapping-add-u16) |
| `wrapping-add-u32` | `U32 -> U32 -> U32` | [prim/machine](prim/machine.md#v-wrapping-add-u32) |
| `wrapping-add-u64` | `U64 -> U64 -> U64` | [prim/machine](prim/machine.md#v-wrapping-add-u64) |
| `wrapping-add-u8` | `U8 -> U8 -> U8` | [prim/machine](prim/machine.md#v-wrapping-add-u8) |
| `wrapping-add-usize` | `Usize -> Usize -> Usize` | [data/machine](data/machine.md#v-wrapping-add-usize) |
| `wrapping-i16-to-i16` | `I16 -> I16` | [data/machine](data/machine.md#v-wrapping-i16-to-i16) |
| `wrapping-i16-to-i32` | `I16 -> I32` | [data/machine](data/machine.md#v-wrapping-i16-to-i32) |
| `wrapping-i16-to-i64` | `I16 -> I64` | [data/machine](data/machine.md#v-wrapping-i16-to-i64) |
| `wrapping-i16-to-i8` | `I16 -> I8` | [prim/machine](prim/machine.md#v-wrapping-i16-to-i8) |
| `wrapping-i16-to-isize` | `I16 -> Isize` | [data/machine](data/machine.md#v-wrapping-i16-to-isize) |
| `wrapping-i16-to-u16` | `I16 -> U16` | [prim/machine](prim/machine.md#v-wrapping-i16-to-u16) |
| `wrapping-i16-to-u32` | `I16 -> U32` | [prim/machine](prim/machine.md#v-wrapping-i16-to-u32) |
| `wrapping-i16-to-u64` | `I16 -> U64` | [prim/machine](prim/machine.md#v-wrapping-i16-to-u64) |
| `wrapping-i16-to-u8` | `I16 -> U8` | [prim/machine](prim/machine.md#v-wrapping-i16-to-u8) |
| `wrapping-i16-to-usize` | `I16 -> Usize` | [data/machine](data/machine.md#v-wrapping-i16-to-usize) |
| `wrapping-i32-to-i16` | `I32 -> I16` | [prim/machine](prim/machine.md#v-wrapping-i32-to-i16) |
| `wrapping-i32-to-i32` | `I32 -> I32` | [data/machine](data/machine.md#v-wrapping-i32-to-i32) |
| `wrapping-i32-to-i64` | `I32 -> I64` | [data/machine](data/machine.md#v-wrapping-i32-to-i64) |
| `wrapping-i32-to-i8` | `I32 -> I8` | [prim/machine](prim/machine.md#v-wrapping-i32-to-i8) |
| `wrapping-i32-to-isize` | `I32 -> Isize` | [data/machine](data/machine.md#v-wrapping-i32-to-isize) |
| `wrapping-i32-to-u16` | `I32 -> U16` | [prim/machine](prim/machine.md#v-wrapping-i32-to-u16) |
| `wrapping-i32-to-u32` | `I32 -> U32` | [prim/machine](prim/machine.md#v-wrapping-i32-to-u32) |
| `wrapping-i32-to-u64` | `I32 -> U64` | [prim/machine](prim/machine.md#v-wrapping-i32-to-u64) |
| `wrapping-i32-to-u8` | `I32 -> U8` | [prim/machine](prim/machine.md#v-wrapping-i32-to-u8) |
| `wrapping-i32-to-usize` | `I32 -> Usize` | [data/machine](data/machine.md#v-wrapping-i32-to-usize) |
| `wrapping-i64-to-i16` | `I64 -> I16` | [prim/machine](prim/machine.md#v-wrapping-i64-to-i16) |
| `wrapping-i64-to-i32` | `I64 -> I32` | [prim/machine](prim/machine.md#v-wrapping-i64-to-i32) |
| `wrapping-i64-to-i64` | `I64 -> I64` | [data/machine](data/machine.md#v-wrapping-i64-to-i64) |
| `wrapping-i64-to-i8` | `I64 -> I8` | [prim/machine](prim/machine.md#v-wrapping-i64-to-i8) |
| `wrapping-i64-to-isize` | `I64 -> Isize` | [prim/machine](prim/machine.md#v-wrapping-i64-to-isize) |
| `wrapping-i64-to-u16` | `I64 -> U16` | [prim/machine](prim/machine.md#v-wrapping-i64-to-u16) |
| `wrapping-i64-to-u32` | `I64 -> U32` | [prim/machine](prim/machine.md#v-wrapping-i64-to-u32) |
| `wrapping-i64-to-u64` | `I64 -> U64` | [prim/machine](prim/machine.md#v-wrapping-i64-to-u64) |
| `wrapping-i64-to-u8` | `I64 -> U8` | [prim/machine](prim/machine.md#v-wrapping-i64-to-u8) |
| `wrapping-i64-to-usize` | `I64 -> Usize` | [data/machine](data/machine.md#v-wrapping-i64-to-usize) |
| `wrapping-i8-to-i16` | `I8 -> I16` | [data/machine](data/machine.md#v-wrapping-i8-to-i16) |
| `wrapping-i8-to-i32` | `I8 -> I32` | [data/machine](data/machine.md#v-wrapping-i8-to-i32) |
| `wrapping-i8-to-i64` | `I8 -> I64` | [data/machine](data/machine.md#v-wrapping-i8-to-i64) |
| `wrapping-i8-to-i8` | `I8 -> I8` | [data/machine](data/machine.md#v-wrapping-i8-to-i8) |
| `wrapping-i8-to-isize` | `I8 -> Isize` | [data/machine](data/machine.md#v-wrapping-i8-to-isize) |
| `wrapping-i8-to-u16` | `I8 -> U16` | [prim/machine](prim/machine.md#v-wrapping-i8-to-u16) |
| `wrapping-i8-to-u32` | `I8 -> U32` | [prim/machine](prim/machine.md#v-wrapping-i8-to-u32) |
| `wrapping-i8-to-u64` | `I8 -> U64` | [prim/machine](prim/machine.md#v-wrapping-i8-to-u64) |
| `wrapping-i8-to-u8` | `I8 -> U8` | [prim/machine](prim/machine.md#v-wrapping-i8-to-u8) |
| `wrapping-i8-to-usize` | `I8 -> Usize` | [data/machine](data/machine.md#v-wrapping-i8-to-usize) |
| `wrapping-isize-to-i16` | `Isize -> I16` | [data/machine](data/machine.md#v-wrapping-isize-to-i16) |
| `wrapping-isize-to-i32` | `Isize -> I32` | [prim/machine](prim/machine.md#v-wrapping-isize-to-i32) |
| `wrapping-isize-to-i64` | `Isize -> I64` | [data/machine](data/machine.md#v-wrapping-isize-to-i64) |
| `wrapping-isize-to-i8` | `Isize -> I8` | [data/machine](data/machine.md#v-wrapping-isize-to-i8) |
| `wrapping-isize-to-isize` | `Isize -> Isize` | [data/machine](data/machine.md#v-wrapping-isize-to-isize) |
| `wrapping-isize-to-u16` | `Isize -> U16` | [data/machine](data/machine.md#v-wrapping-isize-to-u16) |
| `wrapping-isize-to-u32` | `Isize -> U32` | [data/machine](data/machine.md#v-wrapping-isize-to-u32) |
| `wrapping-isize-to-u64` | `Isize -> U64` | [data/machine](data/machine.md#v-wrapping-isize-to-u64) |
| `wrapping-isize-to-u8` | `Isize -> U8` | [data/machine](data/machine.md#v-wrapping-isize-to-u8) |
| `wrapping-isize-to-usize` | `Isize -> Usize` | [data/machine](data/machine.md#v-wrapping-isize-to-usize) |
| `wrapping-mul-i16` | `I16 -> I16 -> I16` | [prim/machine](prim/machine.md#v-wrapping-mul-i16) |
| `wrapping-mul-i32` | `I32 -> I32 -> I32` | [prim/machine](prim/machine.md#v-wrapping-mul-i32) |
| `wrapping-mul-i64` | `I64 -> I64 -> I64` | [prim/machine](prim/machine.md#v-wrapping-mul-i64) |
| `wrapping-mul-i8` | `I8 -> I8 -> I8` | [prim/machine](prim/machine.md#v-wrapping-mul-i8) |
| `wrapping-mul-isize` | `Isize -> Isize -> Isize` | [data/machine](data/machine.md#v-wrapping-mul-isize) |
| `wrapping-mul-u16` | `U16 -> U16 -> U16` | [prim/machine](prim/machine.md#v-wrapping-mul-u16) |
| `wrapping-mul-u32` | `U32 -> U32 -> U32` | [prim/machine](prim/machine.md#v-wrapping-mul-u32) |
| `wrapping-mul-u64` | `U64 -> U64 -> U64` | [prim/machine](prim/machine.md#v-wrapping-mul-u64) |
| `wrapping-mul-u8` | `U8 -> U8 -> U8` | [prim/machine](prim/machine.md#v-wrapping-mul-u8) |
| `wrapping-mul-usize` | `Usize -> Usize -> Usize` | [data/machine](data/machine.md#v-wrapping-mul-usize) |
| `wrapping-neg-i16` | `I16 -> I16` | [prim/machine](prim/machine.md#v-wrapping-neg-i16) |
| `wrapping-neg-i32` | `I32 -> I32` | [prim/machine](prim/machine.md#v-wrapping-neg-i32) |
| `wrapping-neg-i64` | `I64 -> I64` | [prim/machine](prim/machine.md#v-wrapping-neg-i64) |
| `wrapping-neg-i8` | `I8 -> I8` | [prim/machine](prim/machine.md#v-wrapping-neg-i8) |
| `wrapping-neg-isize` | `Isize -> Isize` | [data/machine](data/machine.md#v-wrapping-neg-isize) |
| `wrapping-neg-u16` | `U16 -> U16` | [prim/machine](prim/machine.md#v-wrapping-neg-u16) |
| `wrapping-neg-u32` | `U32 -> U32` | [prim/machine](prim/machine.md#v-wrapping-neg-u32) |
| `wrapping-neg-u64` | `U64 -> U64` | [prim/machine](prim/machine.md#v-wrapping-neg-u64) |
| `wrapping-neg-u8` | `U8 -> U8` | [prim/machine](prim/machine.md#v-wrapping-neg-u8) |
| `wrapping-neg-usize` | `Usize -> Usize` | [data/machine](data/machine.md#v-wrapping-neg-usize) |
| `wrapping-shl-i16` | `I16 -> U32 -> I16` | [prim/machine](prim/machine.md#v-wrapping-shl-i16) |
| `wrapping-shl-i32` | `I32 -> U32 -> I32` | [prim/machine](prim/machine.md#v-wrapping-shl-i32) |
| `wrapping-shl-i64` | `I64 -> U32 -> I64` | [prim/machine](prim/machine.md#v-wrapping-shl-i64) |
| `wrapping-shl-i8` | `I8 -> U32 -> I8` | [prim/machine](prim/machine.md#v-wrapping-shl-i8) |
| `wrapping-shl-isize` | `Isize -> U32 -> Isize` | [data/machine](data/machine.md#v-wrapping-shl-isize) |
| `wrapping-shl-u16` | `U16 -> U32 -> U16` | [prim/machine](prim/machine.md#v-wrapping-shl-u16) |
| `wrapping-shl-u32` | `U32 -> U32 -> U32` | [prim/machine](prim/machine.md#v-wrapping-shl-u32) |
| `wrapping-shl-u64` | `U64 -> U32 -> U64` | [prim/machine](prim/machine.md#v-wrapping-shl-u64) |
| `wrapping-shl-u8` | `U8 -> U32 -> U8` | [prim/machine](prim/machine.md#v-wrapping-shl-u8) |
| `wrapping-shl-usize` | `Usize -> U32 -> Usize` | [data/machine](data/machine.md#v-wrapping-shl-usize) |
| `wrapping-shr-i16` | `I16 -> U32 -> I16` | [prim/machine](prim/machine.md#v-wrapping-shr-i16) |
| `wrapping-shr-i32` | `I32 -> U32 -> I32` | [prim/machine](prim/machine.md#v-wrapping-shr-i32) |
| `wrapping-shr-i64` | `I64 -> U32 -> I64` | [prim/machine](prim/machine.md#v-wrapping-shr-i64) |
| `wrapping-shr-i8` | `I8 -> U32 -> I8` | [prim/machine](prim/machine.md#v-wrapping-shr-i8) |
| `wrapping-shr-isize` | `Isize -> U32 -> Isize` | [data/machine](data/machine.md#v-wrapping-shr-isize) |
| `wrapping-shr-u16` | `U16 -> U32 -> U16` | [prim/machine](prim/machine.md#v-wrapping-shr-u16) |
| `wrapping-shr-u32` | `U32 -> U32 -> U32` | [prim/machine](prim/machine.md#v-wrapping-shr-u32) |
| `wrapping-shr-u64` | `U64 -> U32 -> U64` | [prim/machine](prim/machine.md#v-wrapping-shr-u64) |
| `wrapping-shr-u8` | `U8 -> U32 -> U8` | [prim/machine](prim/machine.md#v-wrapping-shr-u8) |
| `wrapping-shr-usize` | `Usize -> U32 -> Usize` | [data/machine](data/machine.md#v-wrapping-shr-usize) |
| `wrapping-sub-i16` | `I16 -> I16 -> I16` | [prim/machine](prim/machine.md#v-wrapping-sub-i16) |
| `wrapping-sub-i32` | `I32 -> I32 -> I32` | [prim/machine](prim/machine.md#v-wrapping-sub-i32) |
| `wrapping-sub-i64` | `I64 -> I64 -> I64` | [prim/machine](prim/machine.md#v-wrapping-sub-i64) |
| `wrapping-sub-i8` | `I8 -> I8 -> I8` | [prim/machine](prim/machine.md#v-wrapping-sub-i8) |
| `wrapping-sub-isize` | `Isize -> Isize -> Isize` | [data/machine](data/machine.md#v-wrapping-sub-isize) |
| `wrapping-sub-u16` | `U16 -> U16 -> U16` | [prim/machine](prim/machine.md#v-wrapping-sub-u16) |
| `wrapping-sub-u32` | `U32 -> U32 -> U32` | [prim/machine](prim/machine.md#v-wrapping-sub-u32) |
| `wrapping-sub-u64` | `U64 -> U64 -> U64` | [prim/machine](prim/machine.md#v-wrapping-sub-u64) |
| `wrapping-sub-u8` | `U8 -> U8 -> U8` | [prim/machine](prim/machine.md#v-wrapping-sub-u8) |
| `wrapping-sub-usize` | `Usize -> Usize -> Usize` | [data/machine](data/machine.md#v-wrapping-sub-usize) |
| `wrapping-u16-to-i16` | `U16 -> I16` | [prim/machine](prim/machine.md#v-wrapping-u16-to-i16) |
| `wrapping-u16-to-i32` | `U16 -> I32` | [data/machine](data/machine.md#v-wrapping-u16-to-i32) |
| `wrapping-u16-to-i64` | `U16 -> I64` | [data/machine](data/machine.md#v-wrapping-u16-to-i64) |
| `wrapping-u16-to-i8` | `U16 -> I8` | [prim/machine](prim/machine.md#v-wrapping-u16-to-i8) |
| `wrapping-u16-to-isize` | `U16 -> Isize` | [data/machine](data/machine.md#v-wrapping-u16-to-isize) |
| `wrapping-u16-to-u16` | `U16 -> U16` | [data/machine](data/machine.md#v-wrapping-u16-to-u16) |
| `wrapping-u16-to-u32` | `U16 -> U32` | [data/machine](data/machine.md#v-wrapping-u16-to-u32) |
| `wrapping-u16-to-u64` | `U16 -> U64` | [data/machine](data/machine.md#v-wrapping-u16-to-u64) |
| `wrapping-u16-to-u8` | `U16 -> U8` | [prim/machine](prim/machine.md#v-wrapping-u16-to-u8) |
| `wrapping-u16-to-usize` | `U16 -> Usize` | [data/machine](data/machine.md#v-wrapping-u16-to-usize) |
| `wrapping-u32-to-i16` | `U32 -> I16` | [prim/machine](prim/machine.md#v-wrapping-u32-to-i16) |
| `wrapping-u32-to-i32` | `U32 -> I32` | [prim/machine](prim/machine.md#v-wrapping-u32-to-i32) |
| `wrapping-u32-to-i64` | `U32 -> I64` | [data/machine](data/machine.md#v-wrapping-u32-to-i64) |
| `wrapping-u32-to-i8` | `U32 -> I8` | [prim/machine](prim/machine.md#v-wrapping-u32-to-i8) |
| `wrapping-u32-to-isize` | `U32 -> Isize` | [data/machine](data/machine.md#v-wrapping-u32-to-isize) |
| `wrapping-u32-to-u16` | `U32 -> U16` | [prim/machine](prim/machine.md#v-wrapping-u32-to-u16) |
| `wrapping-u32-to-u32` | `U32 -> U32` | [data/machine](data/machine.md#v-wrapping-u32-to-u32) |
| `wrapping-u32-to-u64` | `U32 -> U64` | [data/machine](data/machine.md#v-wrapping-u32-to-u64) |
| `wrapping-u32-to-u8` | `U32 -> U8` | [prim/machine](prim/machine.md#v-wrapping-u32-to-u8) |
| `wrapping-u32-to-usize` | `U32 -> Usize` | [data/machine](data/machine.md#v-wrapping-u32-to-usize) |
| `wrapping-u64-to-i16` | `U64 -> I16` | [prim/machine](prim/machine.md#v-wrapping-u64-to-i16) |
| `wrapping-u64-to-i32` | `U64 -> I32` | [prim/machine](prim/machine.md#v-wrapping-u64-to-i32) |
| `wrapping-u64-to-i64` | `U64 -> I64` | [prim/machine](prim/machine.md#v-wrapping-u64-to-i64) |
| `wrapping-u64-to-i8` | `U64 -> I8` | [prim/machine](prim/machine.md#v-wrapping-u64-to-i8) |
| `wrapping-u64-to-isize` | `U64 -> Isize` | [data/machine](data/machine.md#v-wrapping-u64-to-isize) |
| `wrapping-u64-to-u16` | `U64 -> U16` | [prim/machine](prim/machine.md#v-wrapping-u64-to-u16) |
| `wrapping-u64-to-u32` | `U64 -> U32` | [prim/machine](prim/machine.md#v-wrapping-u64-to-u32) |
| `wrapping-u64-to-u64` | `U64 -> U64` | [data/machine](data/machine.md#v-wrapping-u64-to-u64) |
| `wrapping-u64-to-u8` | `U64 -> U8` | [prim/machine](prim/machine.md#v-wrapping-u64-to-u8) |
| `wrapping-u64-to-usize` | `U64 -> Usize` | [prim/machine](prim/machine.md#v-wrapping-u64-to-usize) |
| `wrapping-u8-to-i16` | `U8 -> I16` | [data/machine](data/machine.md#v-wrapping-u8-to-i16) |
| `wrapping-u8-to-i32` | `U8 -> I32` | [data/machine](data/machine.md#v-wrapping-u8-to-i32) |
| `wrapping-u8-to-i64` | `U8 -> I64` | [data/machine](data/machine.md#v-wrapping-u8-to-i64) |
| `wrapping-u8-to-i8` | `U8 -> I8` | [prim/machine](prim/machine.md#v-wrapping-u8-to-i8) |
| `wrapping-u8-to-isize` | `U8 -> Isize` | [data/machine](data/machine.md#v-wrapping-u8-to-isize) |
| `wrapping-u8-to-u16` | `U8 -> U16` | [data/machine](data/machine.md#v-wrapping-u8-to-u16) |
| `wrapping-u8-to-u32` | `U8 -> U32` | [data/machine](data/machine.md#v-wrapping-u8-to-u32) |
| `wrapping-u8-to-u64` | `U8 -> U64` | [data/machine](data/machine.md#v-wrapping-u8-to-u64) |
| `wrapping-u8-to-u8` | `U8 -> U8` | [data/machine](data/machine.md#v-wrapping-u8-to-u8) |
| `wrapping-u8-to-usize` | `U8 -> Usize` | [data/machine](data/machine.md#v-wrapping-u8-to-usize) |
| `wrapping-usize-to-i16` | `Usize -> I16` | [data/machine](data/machine.md#v-wrapping-usize-to-i16) |
| `wrapping-usize-to-i32` | `Usize -> I32` | [data/machine](data/machine.md#v-wrapping-usize-to-i32) |
| `wrapping-usize-to-i64` | `Usize -> I64` | [data/machine](data/machine.md#v-wrapping-usize-to-i64) |
| `wrapping-usize-to-i8` | `Usize -> I8` | [data/machine](data/machine.md#v-wrapping-usize-to-i8) |
| `wrapping-usize-to-isize` | `Usize -> Isize` | [data/machine](data/machine.md#v-wrapping-usize-to-isize) |
| `wrapping-usize-to-u16` | `Usize -> U16` | [data/machine](data/machine.md#v-wrapping-usize-to-u16) |
| `wrapping-usize-to-u32` | `Usize -> U32` | [prim/machine](prim/machine.md#v-wrapping-usize-to-u32) |
| `wrapping-usize-to-u64` | `Usize -> U64` | [data/machine](data/machine.md#v-wrapping-usize-to-u64) |
| `wrapping-usize-to-u8` | `Usize -> U8` | [data/machine](data/machine.md#v-wrapping-usize-to-u8) |
| `wrapping-usize-to-usize` | `Usize -> Usize` | [data/machine](data/machine.md#v-wrapping-usize-to-usize) |
| `xor` | `Bool -> Bool -> Bool` | [data/bool](data/bool.md#v-xor) |
| `xor-comm` | `((a: Bool) -> ((b: Bool) -> (data/bool.xor a b) == (data/bool.xor b a)))` | [data/bool](data/bool.md#v-xor-comm) |
| `xor-false-right` | `((b: Bool) -> (data/bool.xor b False) == b)` | [data/bool](data/bool.md#v-xor-false-right) |
| `xor-self` | `((b: Bool) -> (data/bool.xor b b) == False)` | [data/bool](data/bool.md#v-xor-self) |
| `zero-u32` | `U32` | [data/machine](data/machine.md#v-zero-u32) |
| `zip` | `forall (a: Type) (b: Type). ((data/core.List a) -> ((data/core.List b) -> (data/core.List (a, b))))` | [data/list](data/list.md#v-zip) |
| `zip-with` | `forall (a: Type) (b: Type) (c: Type). ((a -> (b -> c)) -> ((data/core.List a) -> ((data/core.List b) -> (data/core.List c))))` | [data/list](data/list.md#v-zip-with) |
| `\|` | `forall (a: Type). (bits: algebra/bits.Bits a) => (a -> (a -> a))` | [algebra/bits](algebra/bits.md#v-op-7c) |
| `\|>` | `forall (a: Type) (b: Type). (a -> ((a -> b) -> b))` | [function/combinators](function/combinators.md#v-op-7c3e) |
| `\|\|` | `Bool -> Bool -> Bool` | [data/bool](data/bool.md#v-op-7c7c) |

# Operator fixities

| Operator | Associativity | Precedence |
| --- | --- | --- |
| `$` | `infixr` | `0` |
| `%` | `infixl` | `9` |
| `&` | `infixl` | `6` |
| `&&` | `infixr` | `2` |
| `*` | `infixl` | `9` |
| `+` | `infixl` | `8` |
| `-` | `infixl` | `8` |
| `/` | `infixl` | `9` |
| `/=` | `infix` | `3` |
| `:` | `infixr` | `5` |
| `<` | `infix` | `3` |
| `<<` | `infixl` | `7` |
| `<=` | `infix` | `3` |
| `==` | `infix` | `3` |
| `>` | `infix` | `3` |
| `>=` | `infix` | `3` |
| `>>` | `infixl` | `7` |
| `^` | `infixl` | `5` |
| `\|` | `infixl` | `4` |
| `\|>` | `infixl` | `1` |
| `\|\|` | `infixr` | `1` |
