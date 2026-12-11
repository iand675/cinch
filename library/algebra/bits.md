# algebra/bits

Bit operations, shifts, and the corresponding operator/fixity vocabulary.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import algebra/bits</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/algebra/bits/source/">View source</a><a href="/packages/search/?q=%2Balgebra/bits">Search module</a><a href="/reference-sources/algebra/bits.cinch" download="algebra/bits.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

<details class="doc-notes"><summary>Module notes</summary>

Algebra.Bits: the bit manipulation class.

The `Bits` class unifies the per-type primitive families so generic
code can be written over machine integers (primitive types
specification section 4). All methods are total: the bitwise
operations are total, shifts reduce the count modulo the width (the
wrapping family), and rotates are total. The checked shift family
stays as the per-type `checkedShlX`/`checkedShrX` primitives.
`test-bit`/`set-bit`/`clear-bit`/`complement-bit` follow the mask
rule: bit position n means position n modulo the width, consistent
with the shift rule. Instances live with their type (Data.Machine).

The traditional operator spellings below are wrappers over the
class methods (decision D90), like the weight wrappers, never new
compiler mechanisms. Bitwise NOT has no operator spelling because
both candidate symbols are reserved punctuation (`!` and `~`); use
`bit-not`.

infixl 7 <<, >>
infixl 6 &
infixl 5 ^
infixl 4 |

export Bits, bit-and, bit-or, bit-xor, bit-not, shift-left, shift-right, rotate-left, rotate-right, test-bit, set-bit, clear-bit, complement-bit, count-ones, leading-zeros, trailing-zeros, (&), (|), (^), (<<), (>>)


---------------------------------------------------------------------------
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

signature Bits a
  bit-and: a -> a -> a
  bit-or: a -> a -> a
  bit-xor: a -> a -> a
  bit-not: a -> a
  shift-left: a -> U32 -> a
  shift-right: a -> U32 -> a
  rotate-left: a -> U32 -> a
  rotate-right: a -> U32 -> a
  test-bit: a -> U32 -> Bool
  set-bit: a -> U32 -> a
  clear-bit: a -> U32 -> a
  complement-bit: a -> U32 -> a
  count-ones: a -> U32
  leading-zeros: a -> U32
  trailing-zeros: a -> U32

Traditional bitwise operator spellings over the `Bits` class
(decision D90): wrappers like the weight wrappers, never new
compiler mechanisms. Bitwise NOT has no operator spelling because
both candidate symbols are reserved punctuation (`!` and `~`); use
`bit-not`. Machine integers deliberately get no arithmetic operator
instances (primitive types specification section 8): `%` and `/`
below cover the mathematical `Nat` and `Int` only.
(&): forall a. (bits: Bits a) => a -> a -> a
(&) x y = bit-and x y

(|): forall a. (bits: Bits a) => a -> a -> a
(|) x y = bit-or x y

(^): forall a. (bits: Bits a) => a -> a -> a
(^) x y = bit-xor x y

(<<): forall a. (bits: Bits a) => a -> U32 -> a
(<<) x n = shift-left x n

(>>): forall a. (bits: Bits a) => a -> U32 -> a
(>>) x n = shift-right x n

</details>

<details class="doc-synopsis"><summary>Synopsis (21 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#c-Bits">Bits</a><code class="syn-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Bits</strong> <span class="tok-variable">a</span></code></li><li class="syn-sub"><a class="syn-name" href="#m-Bits-bit-and">bit-and</a><code class="syn-sig"><strong class="tok-variable">bit-and</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; (a -&gt; a))</code></li><li class="syn-sub"><a class="syn-name" href="#m-Bits-bit-or">bit-or</a><code class="syn-sig"><strong class="tok-variable">bit-or</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; (a -&gt; a))</code></li><li class="syn-sub"><a class="syn-name" href="#m-Bits-bit-xor">bit-xor</a><code class="syn-sig"><strong class="tok-variable">bit-xor</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; (a -&gt; a))</code></li><li class="syn-sub"><a class="syn-name" href="#m-Bits-bit-not">bit-not</a><code class="syn-sig"><strong class="tok-variable">bit-not</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; a)</code></li><li class="syn-sub"><a class="syn-name" href="#m-Bits-shift-left">shift-left</a><code class="syn-sig"><strong class="tok-variable">shift-left</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; a))</code></li><li class="syn-sub"><a class="syn-name" href="#m-Bits-shift-right">shift-right</a><code class="syn-sig"><strong class="tok-variable">shift-right</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; a))</code></li><li class="syn-sub"><a class="syn-name" href="#m-Bits-rotate-left">rotate-left</a><code class="syn-sig"><strong class="tok-variable">rotate-left</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; a))</code></li><li class="syn-sub"><a class="syn-name" href="#m-Bits-rotate-right">rotate-right</a><code class="syn-sig"><strong class="tok-variable">rotate-right</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; a))</code></li><li class="syn-sub"><a class="syn-name" href="#m-Bits-test-bit">test-bit</a><code class="syn-sig"><strong class="tok-variable">test-bit</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code></li><li class="syn-sub"><a class="syn-name" href="#m-Bits-set-bit">set-bit</a><code class="syn-sig"><strong class="tok-variable">set-bit</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; a))</code></li><li class="syn-sub"><a class="syn-name" href="#m-Bits-clear-bit">clear-bit</a><code class="syn-sig"><strong class="tok-variable">clear-bit</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; a))</code></li><li class="syn-sub"><a class="syn-name" href="#m-Bits-complement-bit">complement-bit</a><code class="syn-sig"><strong class="tok-variable">complement-bit</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; a))</code></li><li class="syn-sub"><a class="syn-name" href="#m-Bits-count-ones">count-ones</a><code class="syn-sig"><strong class="tok-variable">count-ones</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a>)</code></li><li class="syn-sub"><a class="syn-name" href="#m-Bits-leading-zeros">leading-zeros</a><code class="syn-sig"><strong class="tok-variable">leading-zeros</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a>)</code></li><li class="syn-sub"><a class="syn-name" href="#m-Bits-trailing-zeros">trailing-zeros</a><code class="syn-sig"><strong class="tok-variable">trailing-zeros</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a>)</code></li><li><a class="syn-name" href="#v-op-26">&amp;</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">&amp;</strong> :: forall (a: <span class="tok-constructor">Type</span>). (bits: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; (a -&gt; a))</code></li><li><a class="syn-name" href="#v-op-3c3c">&lt;&lt;</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">&lt;&lt;</strong> :: forall (a: <span class="tok-constructor">Type</span>). (bits: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; a))</code></li><li><a class="syn-name" href="#v-op-3e3e">&gt;&gt;</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">&gt;&gt;</strong> :: forall (a: <span class="tok-constructor">Type</span>). (bits: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; a))</code></li><li><a class="syn-name" href="#v-op-5e">^</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">^</strong> :: forall (a: <span class="tok-constructor">Type</span>). (bits: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; (a -&gt; a))</code></li><li><a class="syn-name" href="#v-op-7c">|</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">|</strong> :: forall (a: <span class="tok-constructor">Type</span>). (bits: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; (a -&gt; a))</code></li></ul>
</details>

# Signatures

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

# Values

<article class="doc-entry" id="v-op-26">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">&amp;</strong> :: forall (a: <span class="tok-constructor">Type</span>). (bits: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; (a -&gt; a))</code><span class="doc-sig-links"><a href="#v-op-26" title="Permalink">#</a><a href="/packages/stdlib/algebra/bits/source/#L64" title="View source at line 64">Source</a></span></div>
<div class="doc-body">

Traditional bitwise operator spellings over the `Bits` class
(decision D90): wrappers like the weight wrappers, never new
compiler mechanisms. Bitwise NOT has no operator spelling because
both candidate symbols are reserved punctuation (`!` and `~`); use
`bit-not`. Machine integers deliberately get no arithmetic operator
instances (primitive types specification section 8): `%` and `/`
below cover the mathematical `Nat` and `Int` only.

</div>
</article>

<article class="doc-entry" id="v-op-3c3c">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">&lt;&lt;</strong> :: forall (a: <span class="tok-constructor">Type</span>). (bits: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; a))</code><span class="doc-sig-links"><a href="#v-op-3c3c" title="Permalink">#</a><a href="/packages/stdlib/algebra/bits/source/#L19" title="View source at line 19">Source</a></span></div>
<div class="doc-body">

Algebra.Bits: the bit manipulation class.

The `Bits` class unifies the per-type primitive families so generic
code can be written over machine integers (primitive types
specification section 4). All methods are total: the bitwise
operations are total, shifts reduce the count modulo the width (the
wrapping family), and rotates are total. The checked shift family
stays as the per-type `checkedShlX`/`checkedShrX` primitives.
`test-bit`/`set-bit`/`clear-bit`/`complement-bit` follow the mask
rule: bit position n means position n modulo the width, consistent
with the shift rule. Instances live with their type (Data.Machine).

The traditional operator spellings below are wrappers over the
class methods (decision D90), like the weight wrappers, never new
compiler mechanisms. Bitwise NOT has no operator spelling because
both candidate symbols are reserved punctuation (`!` and `~`); use
`bit-not`.

</div>
</article>

<article class="doc-entry" id="v-op-3e3e">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">&gt;&gt;</strong> :: forall (a: <span class="tok-constructor">Type</span>). (bits: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; a))</code><span class="doc-sig-links"><a href="#v-op-3e3e" title="Permalink">#</a><a href="/packages/stdlib/algebra/bits/source/#L19" title="View source at line 19">Source</a></span></div>
<div class="doc-body">

Algebra.Bits: the bit manipulation class.

The `Bits` class unifies the per-type primitive families so generic
code can be written over machine integers (primitive types
specification section 4). All methods are total: the bitwise
operations are total, shifts reduce the count modulo the width (the
wrapping family), and rotates are total. The checked shift family
stays as the per-type `checkedShlX`/`checkedShrX` primitives.
`test-bit`/`set-bit`/`clear-bit`/`complement-bit` follow the mask
rule: bit position n means position n modulo the width, consistent
with the shift rule. Instances live with their type (Data.Machine).

The traditional operator spellings below are wrappers over the
class methods (decision D90), like the weight wrappers, never new
compiler mechanisms. Bitwise NOT has no operator spelling because
both candidate symbols are reserved punctuation (`!` and `~`); use
`bit-not`.

</div>
</article>

<article class="doc-entry" id="v-op-5e">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">^</strong> :: forall (a: <span class="tok-constructor">Type</span>). (bits: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; (a -&gt; a))</code><span class="doc-sig-links"><a href="#v-op-5e" title="Permalink">#</a><a href="/packages/stdlib/algebra/bits/source/#L70" title="View source at line 70">Source</a></span></div>
</article>

<article class="doc-entry" id="v-op-7c">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">|</strong> :: forall (a: <span class="tok-constructor">Type</span>). (bits: algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> a) =&gt; (a -&gt; (a -&gt; a))</code><span class="doc-sig-links"><a href="#v-op-7c" title="Permalink">#</a><a href="/packages/stdlib/algebra/bits/source/#L67" title="View source at line 67">Source</a></span></div>
</article>

# Operator fixities

| Operator | Associativity | Precedence |
| --- | --- | --- |
| `&` | `infixl` | `6` |
| `<<` | `infixl` | `7` |
| `>>` | `infixl` | `7` |
| `^` | `infixl` | `5` |
| `\|` | `infixl` | `4` |
