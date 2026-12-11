# data/enum

Finite enumeration and the class behind inclusive range literals, including an explicit next element for a step.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import data/enum</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/data/enum/source/">View source</a><a href="/packages/search/?q=%2Bdata/enum">Search module</a><a href="/reference-sources/data/enum.cinch" download="data/enum.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [algebra/arithmetic](algebra/arithmetic.md), [data/core](data/core.md), [data/list](data/list.md), [relation/eq](relation/eq.md), [relation/ord](relation/ord.md).

<details class="doc-notes"><summary>Module notes</summary>

Data.Enum: the enumeration class behind the range literals.

`[e1..e2]` desugars to `from-list (enum-from-to e1 e2)` and
`[e1, e2 .. e3]` to `from-list (enum-from-then-to e1 e2 e3)` at the
expected type's `FromList c e` instance (the collection-literal
machinery of the surface grammar local amendments, section 10): the
container comes from the expected type, the enumeration steps through
this class, and a stage-known construction folds to a constant value
at compile time like every collection literal.

Module scheme (design/base-library.md): the class and the range
builders live here; instances live with their type (Data.Int,
Data.Nat). The enumeration codes are consecutive (`to-enum`/
`from-enum` are mutually inverse and neighbors differ by one), so the
range builders walk codes. A bounded instance answers `None` past
its edges (`pred` of its least value, `to-enum` of a code outside
the type), so no method faults (design/no-faults.md section 3); a
range stops where its codes leave the type.

import data/core (Option, Some, None)
import data/list
import algebra/arithmetic
import relation/eq
import relation/ord

export Enum, succ, pred, to-enum, from-enum, enum-from-to, enum-from-then-to


signature Enum a
  succ: a -> a
  pred: a -> Option a
  to-enum: Int -> Option a
  from-enum: a -> Int

The codes behind a range: step from `n` to `stop` by `step`,
`to-enum` at each code. A zero step is the empty sequence (it never
progresses), and a step away from `stop` is empty too.
`n` moves toward `stop` by the fixed `step` and the guard stops the
walk at `stop`, so the distance strictly decreases. The measure states
that directly; the size-change analysis does not reason about a signed
step.
#[diverges]
enum-codes: forall a. (e: Enum a) => Int -> Int -> Int -> List a
enum-codes step stop n =
  if step == 0 then Nil
  else if (if step > 0 then n > stop else n < stop) then Nil
  else case to-enum n of
    Some x -> Cons x (enum-codes step stop (n + step))
    None -> Nil

`[lo..hi]`'s builder: the codes from `lo` to `hi` inclusive, step
one.
enum-from-to: forall a. (e: Enum a) => a -> a -> List a
enum-from-to lo hi = enum-codes 1 (from-enum hi) (from-enum lo)

`[lo, next .. hi]`'s builder: the codes from `lo` toward `hi`
inclusive, step `next - lo`.
enum-from-then-to: forall a. (e: Enum a) => a -> a -> a -> List a
enum-from-then-to lo next hi = enum-codes (from-enum next - from-enum lo) (from-enum hi) (from-enum lo)

</details>

<details class="doc-synopsis" open><summary>Synopsis (7 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#c-Enum">Enum</a><code class="syn-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Enum</strong> <span class="tok-variable">a</span></code></li><li class="syn-sub"><a class="syn-name" href="#m-Enum-succ">succ</a><code class="syn-sig"><strong class="tok-variable">succ</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: data/enum.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/enum/#c-Enum" title="Enum">Enum</a> a) =&gt; (a -&gt; a)</code></li><li class="syn-sub"><a class="syn-name" href="#m-Enum-pred">pred</a><code class="syn-sig"><strong class="tok-variable">pred</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: data/enum.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/enum/#c-Enum" title="Enum">Enum</a> a) =&gt; (a -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a))</code></li><li class="syn-sub"><a class="syn-name" href="#m-Enum-to-enum">to-enum</a><code class="syn-sig"><strong class="tok-variable">to-enum</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: data/enum.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/enum/#c-Enum" title="Enum">Enum</a> a) =&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a))</code></li><li class="syn-sub"><a class="syn-name" href="#m-Enum-from-enum">from-enum</a><code class="syn-sig"><strong class="tok-variable">from-enum</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: data/enum.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/enum/#c-Enum" title="Enum">Enum</a> a) =&gt; (a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a>)</code></li><li><a class="syn-name" href="#v-enum-from-then-to">enum-from-then-to</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">enum-from-then-to</strong> :: forall (a: <span class="tok-constructor">Type</span>). (e: data/enum.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/enum/#c-Enum" title="Enum">Enum</a> a) =&gt; (a -&gt; (a -&gt; (a -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a))))</code></li><li><a class="syn-name" href="#v-enum-from-to">enum-from-to</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">enum-from-to</strong> :: forall (a: <span class="tok-constructor">Type</span>). (e: data/enum.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/enum/#c-Enum" title="Enum">Enum</a> a) =&gt; (a -&gt; (a -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)))</code></li></ul>
</details>

# Signatures

<article class="doc-entry" id="c-Enum">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Enum</strong> <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#c-Enum" title="Permalink">#</a><a href="/packages/stdlib/data/enum/source/#L29" title="View source at line 29">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Methods</h4><ul><li id="m-Enum-succ"><div class="doc-method-row"><code><strong class="tok-variable">succ</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: data/enum.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/enum/#c-Enum" title="Enum">Enum</a> a) =&gt; (a -&gt; a)</code><span class="doc-sig-links"><a href="#m-Enum-succ" title="Permalink">#</a><a href="/packages/stdlib/data/enum/source/#L30">Source</a></span></div></li><li id="m-Enum-pred"><div class="doc-method-row"><code><strong class="tok-variable">pred</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: data/enum.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/enum/#c-Enum" title="Enum">Enum</a> a) =&gt; (a -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a))</code><span class="doc-sig-links"><a href="#m-Enum-pred" title="Permalink">#</a><a href="/packages/stdlib/data/enum/source/#L31">Source</a></span></div></li><li id="m-Enum-to-enum"><div class="doc-method-row"><code><strong class="tok-variable">to-enum</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: data/enum.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/enum/#c-Enum" title="Enum">Enum</a> a) =&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a))</code><span class="doc-sig-links"><a href="#m-Enum-to-enum" title="Permalink">#</a><a href="/packages/stdlib/data/enum/source/#L32">Source</a></span></div></li><li id="m-Enum-from-enum"><div class="doc-method-row"><code><strong class="tok-variable">from-enum</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: data/enum.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/enum/#c-Enum" title="Enum">Enum</a> a) =&gt; (a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a>)</code><span class="doc-sig-links"><a href="#m-Enum-from-enum" title="Permalink">#</a><a href="/packages/stdlib/data/enum/source/#L33">Source</a></span></div></li></ul></div>
<details class="doc-instances"><summary>Instances (2)</summary><ul><li><code>data/enum.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/enum/#c-Enum" title="Enum">Enum</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/int/#instances">data/int</a></span></li><li><code>data/enum.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/enum/#c-Enum" title="Enum">Enum</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/nat/#instances">data/nat</a></span></li></ul></details>
</div>
</article>

# Values

<article class="doc-entry" id="v-enum-from-then-to">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">enum-from-then-to</strong> :: forall (a: <span class="tok-constructor">Type</span>). (e: data/enum.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/enum/#c-Enum" title="Enum">Enum</a> a) =&gt; (a -&gt; (a -&gt; (a -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a))))</code><span class="doc-sig-links"><a href="#v-enum-from-then-to" title="Permalink">#</a><a href="/packages/stdlib/data/enum/source/#L58" title="View source at line 58">Source</a></span></div>
<div class="doc-body">

`[lo, next .. hi]`'s builder: the codes from `lo` toward `hi`
inclusive, step `next - lo`.

</div>
</article>

<article class="doc-entry" id="v-enum-from-to">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">enum-from-to</strong> :: forall (a: <span class="tok-constructor">Type</span>). (e: data/enum.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/enum/#c-Enum" title="Enum">Enum</a> a) =&gt; (a -&gt; (a -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)))</code><span class="doc-sig-links"><a href="#v-enum-from-to" title="Permalink">#</a><a href="/packages/stdlib/data/enum/source/#L53" title="View source at line 53">Source</a></span></div>
<div class="doc-body">

`[lo..hi]`'s builder: the codes from `lo` to `hi` inclusive, step
one.

</div>
</article>
