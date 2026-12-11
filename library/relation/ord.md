# relation/ord

Ordering vocabulary and comparison helpers. State all required dictionaries explicitly; superclass entailment is not implicit.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import relation/ord</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/relation/ord/source/">View source</a><a href="/packages/search/?q=%2Brelation/ord">Search module</a><a href="/reference-sources/relation/ord.cinch" download="relation/ord.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [data/ordering](data/ordering.md), [relation/eq](relation/eq.md).

<details class="doc-notes"><summary>Module notes</summary>

Relation.Ord: value-level ordering.

The `Ord` class of the base library scheme (design/base-library.md).
The order is numeric on the integer types and code point order on
`Char` (primitive types specification section 8); `F32`/`F64` have
no `Eq`/`Ord` instances. A class constraint entails nothing: `Ord`
does not extend `Eq`. Instances live with their type.

`comparing` and `Down` are the keyed-comparison vocabulary. The
`Ord` methods are the four booleans, so the class never returns
`Ordering`; `comparing` assembles the three-way result from those
booleans. `Down` is the order-reversing newtype, and its instances
live here with the type.

import relation/eq
import data/ordering

infix 3 <, <=, >, >=

export Ord, (<), (<=), (>), (>=)
export comparing, Down


signature Ord a
  (<): a -> a -> Bool
  (<=): a -> a -> Bool
  (>): a -> a -> Bool
  (>=): a -> a -> Bool

Keyed comparison: `comparing k x y` orders `x` and `y` by the
projections of `k`. The `Ord` class carries only the four boolean
methods, so the three-way result is assembled here: `LT` when the
key is `<`, `GT` when it is `>`, `EQ` otherwise.
comparing: forall a b. (ord: Ord b) => (a -> b) -> a -> a -> Ordering
comparing k x y = case k x < k y of
  True -> LT
  False -> case k x > k y of
    True -> GT
    False -> EQ

The order-reversing newtype: `Down x` is `x` with the order
swapped, so `comparing (\p -> Down (key p))` sorts by `key`
descending. Equality is unaffected by the flip (only the four
ordering methods reverse).
data Down a
  | Down: a -> Down a

instance Eq_Down a: (ea: Eq a) => Eq (Down a)
  (==) x y = case x of
    Down a -> case y of
      Down b -> a == b
  (/=) x y = case x of
    Down a -> case y of
      Down b -> a /= b

instance Ord_Down a: (oa: Ord a) => Ord (Down a)
  (<) x y = case x of
    Down a -> case y of
      Down b -> b < a
  (<=) x y = case x of
    Down a -> case y of
      Down b -> b <= a
  (>) x y = case x of
    Down a -> case y of
      Down b -> b > a
  (>=) x y = case x of
    Down a -> case y of
      Down b -> b >= a

instance Ord_Unit: Ord Unit
  (<) _ _ = False
  (<=) _ _ = True
  (>) _ _ = False
  (>=) _ _ = True

instance Ord_Tuple2 a b: (ea: Eq a, oa: Ord a, ob: Ord b) => Ord (a, b)
  (<) x y = case x of
    (x1, x2) -> case y of
      (y1, y2) -> if x1 < y1 then True else if x1 == y1 then x2 < y2 else False
  (<=) x y = case x of
    (x1, x2) -> case y of
      (y1, y2) -> if x1 < y1 then True else if x1 == y1 then x2 <= y2 else False
  (>) x y = y < x
  (>=) x y = y <= x

</details>

<details class="doc-synopsis" open><summary>Synopsis (7 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-Down">Down</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Down</strong> <span class="tok-variable">a</span></code></li><li><a class="syn-name" href="#c-Ord">Ord</a><code class="syn-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Ord</strong> <span class="tok-variable">a</span></code></li><li class="syn-sub"><a class="syn-name" href="#m-Ord-op-3c">&lt;</a><code class="syn-sig"><strong class="tok-variable">&lt;</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; (a -&gt; (a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code></li><li class="syn-sub"><a class="syn-name" href="#m-Ord-op-3c3d">&lt;=</a><code class="syn-sig"><strong class="tok-variable">&lt;=</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; (a -&gt; (a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code></li><li class="syn-sub"><a class="syn-name" href="#m-Ord-op-3e">&gt;</a><code class="syn-sig"><strong class="tok-variable">&gt;</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; (a -&gt; (a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code></li><li class="syn-sub"><a class="syn-name" href="#m-Ord-op-3e3d">&gt;=</a><code class="syn-sig"><strong class="tok-variable">&gt;=</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; (a -&gt; (a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code></li><li><a class="syn-name" href="#v-comparing">comparing</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">comparing</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). (ord: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> b) =&gt; ((a -&gt; b) -&gt; (a -&gt; (a -&gt; data/ordering.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/ordering/" title="Ordering">Ordering</a>)))</code></li></ul>
</details>

# Types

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

# Signatures

<article class="doc-entry" id="c-Ord">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">Ord</strong> <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#c-Ord" title="Permalink">#</a><a href="/packages/stdlib/relation/ord/source/#L24" title="View source at line 24">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Methods</h4><ul><li id="m-Ord-op-3c"><div class="doc-method-row"><code><strong class="tok-variable">&lt;</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; (a -&gt; (a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code><span class="doc-sig-links"><a href="#m-Ord-op-3c" title="Permalink">#</a><a href="/packages/stdlib/relation/ord/source/#L25">Source</a></span></div></li><li id="m-Ord-op-3c3d"><div class="doc-method-row"><code><strong class="tok-variable">&lt;=</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; (a -&gt; (a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code><span class="doc-sig-links"><a href="#m-Ord-op-3c3d" title="Permalink">#</a><a href="/packages/stdlib/relation/ord/source/#L26">Source</a></span></div></li><li id="m-Ord-op-3e"><div class="doc-method-row"><code><strong class="tok-variable">&gt;</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; (a -&gt; (a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code><span class="doc-sig-links"><a href="#m-Ord-op-3e" title="Permalink">#</a><a href="/packages/stdlib/relation/ord/source/#L27">Source</a></span></div></li><li id="m-Ord-op-3e3d"><div class="doc-method-row"><code><strong class="tok-variable">&gt;=</strong> :: forall (a: <span class="tok-constructor">Type</span>). (dict: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; (a -&gt; (a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code><span class="doc-sig-links"><a href="#m-Ord-op-3e3d" title="Permalink">#</a><a href="/packages/stdlib/relation/ord/source/#L28">Source</a></span></div></li></ul></div>
<details class="doc-instances"><summary>Instances (38)</summary><ul><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/array/#instances">data/array</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/big-decimal.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/big-decimal/#t-BigDecimal" title="BigDecimal">BigDecimal</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/big-decimal/#instances">data/big-decimal</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/bool/#instances">data/bool</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/char/#instances">data/char</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/int/#instances">data/int</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/list/#instances">data/list</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I16">I16</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I8">I8</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Isize">Isize</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U16">U16</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Usize">Usize</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/machine/#instances">data/machine</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/nat/#instances">data/nat</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/option/#instances">data/option</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-AttrArg" title="AttrArg">AttrArg</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-CoreBlockId" title="CoreBlockId">CoreBlockId</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-CoreExprId" title="CoreExprId">CoreExprId</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-CoreVarId" title="CoreVarId">CoreVarId</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ExpId" title="ExpId">ExpId</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ExprPattern" title="ExprPattern">ExprPattern</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ExprTemplate" title="ExprTemplate">ExprTemplate</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ModulePath" title="ModulePath">ModulePath</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-Scheme" title="Scheme">Scheme</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-Span" title="Span">Span</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-TypeExpr" title="TypeExpr">TypeExpr</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-TypeId" title="TypeId">TypeId</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e) a)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/result/#instances">data/result</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/string/#instances">data/string</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/symbol/" title="Symbol">Symbol</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/symbol/#instances">data/symbol</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/wide/#instances">data/wide</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/wide/#instances">data/wide</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> (relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#t-Down" title="Down">Down</a> a)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/relation/ord/#instances">relation/ord</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> (a, b)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/relation/ord/#instances">relation/ord</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/relation/ord/#instances">relation/ord</a></span></li></ul></details>
</div>
</article>

# Values

<article class="doc-entry" id="v-comparing">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">comparing</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). (ord: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> b) =&gt; ((a -&gt; b) -&gt; (a -&gt; (a -&gt; data/ordering.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/ordering/" title="Ordering">Ordering</a>)))</code><span class="doc-sig-links"><a href="#v-comparing" title="Permalink">#</a><a href="/packages/stdlib/relation/ord/source/#L34" title="View source at line 34">Source</a></span></div>
<div class="doc-body">

Keyed comparison: `comparing k x y` orders `x` and `y` by the
projections of `k`. The `Ord` class carries only the four boolean
methods, so the three-way result is assembled here: `LT` when the
key is `<`, `GT` when it is `>`, `EQ` otherwise.

</div>
</article>

# Operator fixities

| Operator | Associativity | Precedence |
| --- | --- | --- |
| `<` | `infix` | `3` |
| `<=` | `infix` | `3` |
| `>` | `infix` | `3` |
| `>=` | `infix` | `3` |

# Instances

Exported checked instances declared in this module. For law checking, see [rewrites and optimization](../reference/12-rewrites-and-optimization.md).

<ul class="doc-module-instances">
<li id="i-Eq_Down"><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> (relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#t-Down" title="Down">Down</a> a)</code> <span class="doc-inst-meta">Implicit · <code>relation/ord.Eq_Down</code></span></li>
<li id="i-Ord_Down"><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> (relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#t-Down" title="Down">Down</a> a)</code> <span class="doc-inst-meta">Implicit · <code>relation/ord.Ord_Down</code></span></li>
<li id="i-Ord_Tuple2"><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> (a, b)</code> <span class="doc-inst-meta">Implicit · <code>relation/ord.Ord_Tuple2</code></span></li>
<li id="i-Ord_Unit"><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a></code> <span class="doc-inst-meta">Implicit · <code>relation/ord.Ord_Unit</code></span></li>
</ul>
