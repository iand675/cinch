# data/bool

Boolean operations and their comparison instances.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import data/bool</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/data/bool/source/">View source</a><a href="/packages/search/?q=%2Bdata/bool">Search module</a><a href="/reference-sources/data/bool.cinch" download="data/bool.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [data/hash](data/hash.md), [text/codec](text/codec.md).

<details class="doc-notes"><summary>Module notes</summary>

Data.Bool: the booleans and their strict operations.

`Bool` is a core runtime type; its primitive operations are pure
Cinch case expressions. `&&` and `||` are strict
functions in the bootstrap slice; the surface short-circuiting form
lands with the effects correction (primitive types specification
section 6).

Module scheme (design/base-library.md): the type's home carries its
instance family, including the `Text.Codec` instance (the A6
codec generator's BOOLEAN column is exactly one byte, 0 or 1).

import text/codec
import data/hash

infixr 2 &&
infixr 1 ||

export prim-eq-bool, prim-ne-bool, prim-not-bool, prim-and-bool, prim-or-bool, not, and, or, xor, bool, (&&), (||)
export not-not, and-true-left, and-true-right, and-false-left, and-false-right, and-comm, and-assoc
export or-true-left, or-true-right, or-false-left, or-false-right, or-comm, or-assoc
export xor-self, xor-false-right, xor-comm, de-morgan-and, de-morgan-or


prim-eq-bool: Bool -> Bool -> Bool
prim-eq-bool x y = case x of
  True -> y
  False -> case y of
    True -> False
    False -> True

prim-ne-bool: Bool -> Bool -> Bool
prim-ne-bool x y = case x of
  True -> case y of
    True -> False
    False -> True
  False -> y

prim-not-bool: Bool -> Bool
prim-not-bool b = case b of
  True -> False
  False -> True

prim-and-bool: Bool -> Bool -> Bool
prim-and-bool x y = case x of
  True -> y
  False -> False

prim-or-bool: Bool -> Bool -> Bool
prim-or-bool x y = case x of
  True -> True
  False -> y

These are strict functions in the bootstrap slice; the surface `&&`
and `||` short-circuit once that deviation is corrected (primitive
types specification, section 6).
(&&): Bool -> Bool -> Bool
(&&) x y = prim-and-bool x y

(||): Bool -> Bool -> Bool
(||) x y = prim-or-bool x y

not: Bool -> Bool
not b = prim-not-bool b

The strict boolean algebra (primitive types specification, section 6).
and: Bool -> Bool -> Bool
and x y = prim-and-bool x y

or: Bool -> Bool -> Bool
or x y = prim-or-bool x y

xor: Bool -> Bool -> Bool
xor x y = prim-and-bool (prim-or-bool x y) (prim-not-bool (prim-and-bool x y))

The boolean fold: `bool f t b` is `t` when `b` is `True` and `f`
otherwise (`Data.Bool.bool`), the elimination form matching the
constructors' order.
bool: forall a. a -> a -> Bool -> a
bool f t b = case b of
  True -> t
  False -> f

instance Eq_Bool: Eq Bool
  (==) x y = prim-eq-bool x y
  (/=) x y = prim-ne-bool x y

instance Ord_Bool: Ord Bool
  (<) x y = prim-and-bool (prim-not-bool x) y
  (<=) x y = prim-not-bool (prim-and-bool (prim-not-bool y) x)
  (>) x y = prim-and-bool (prim-not-bool y) x
  (>=) x y = prim-not-bool (prim-and-bool (prim-not-bool x) y)

The A6 column codec for booleans (modules specification section
11's `CodecGenerator.derive` vocabulary, decision D65's covered
set): one byte, 0 for False and 1 for True.
instance Codec_Bool: Codec Bool
  encode b =
    let out = bytes-new 1 in
    let u = bytes-set out 0 (if b then 1 else 0) in
    out
  decode b =
    if bytes-len b == 1 then
      let x = bytes-get b 0 in
      if x == 0 then Some False
      else if x == 1 then Some True
      else None
    else None

The A6 JSON column codec for booleans (decision D65's covered
set): `JsonCodec`'s round-trip law (`decode-json (encode-json x)`
is `Ok x`).
instance JsonCodec_Bool: JsonCodec Bool
  encode-json b = JBool b
  decode-json j = case j of
    JBool b -> Ok b
    _ -> Err (TypeMismatch "boolean")

Two buckets (instances live with their type).
instance Hash_Bool: Hash Bool
  hash b = if b then 1 else 0

---------------------------------------------------------------------
Machine-checked Boolean algebra laws (erased at runtime, exported as
`#[simp]` rewrite lemmas for downstream proofs).
---------------------------------------------------------------------

#[simp]
proof not-not: (b: Bool) -> not (not b) == b
not-not b = case b of
  True -> by simp
  False -> by simp

#[simp]
proof and-true-left: (b: Bool) -> and True b == b
and-true-left b = case b of
  True -> by simp
  False -> by simp

#[simp]
proof and-true-right: (b: Bool) -> and b True == b
and-true-right b = case b of
  True -> by simp
  False -> by simp

#[simp]
proof and-false-left: (b: Bool) -> and False b == False
and-false-left b = case b of
  True -> by simp
  False -> by simp

#[simp]
proof and-false-right: (b: Bool) -> and b False == False
and-false-right b = case b of
  True -> by simp
  False -> by simp

proof and-comm: (a: Bool) -> (b: Bool) -> and a b == and b a
and-comm a b = case a of
  True -> case b of
    True -> by simp
    False -> by simp
  False -> case b of
    True -> by simp
    False -> by simp

proof and-assoc: (a: Bool) -> (b: Bool) -> (c: Bool) -> and (and a b) c == and a (and b c)
and-assoc a b c = case a of
  True -> case b of
    True -> case c of
      True -> by simp
      False -> by simp
    False -> case c of
      True -> by simp
      False -> by simp
  False -> case b of
    True -> case c of
      True -> by simp
      False -> by simp
    False -> case c of
      True -> by simp
      False -> by simp

#[simp]
proof or-true-left: (b: Bool) -> or True b == True
or-true-left b = case b of
  True -> by simp
  False -> by simp

#[simp]
proof or-true-right: (b: Bool) -> or b True == True
or-true-right b = case b of
  True -> by simp
  False -> by simp

#[simp]
proof or-false-left: (b: Bool) -> or False b == b
or-false-left b = case b of
  True -> by simp
  False -> by simp

#[simp]
proof or-false-right: (b: Bool) -> or b False == b
or-false-right b = case b of
  True -> by simp
  False -> by simp

proof or-comm: (a: Bool) -> (b: Bool) -> or a b == or b a
or-comm a b = case a of
  True -> case b of
    True -> by simp
    False -> by simp
  False -> case b of
    True -> by simp
    False -> by simp

proof or-assoc: (a: Bool) -> (b: Bool) -> (c: Bool) -> or (or a b) c == or a (or b c)
or-assoc a b c = case a of
  True -> case b of
    True -> case c of
      True -> by simp
      False -> by simp
    False -> case c of
      True -> by simp
      False -> by simp
  False -> case b of
    True -> case c of
      True -> by simp
      False -> by simp
    False -> case c of
      True -> by simp
      False -> by simp

#[simp]
proof xor-self: (b: Bool) -> xor b b == False
xor-self b = case b of
  True -> by simp
  False -> by simp

#[simp]
proof xor-false-right: (b: Bool) -> xor b False == b
xor-false-right b = case b of
  True -> by simp
  False -> by simp

proof xor-comm: (a: Bool) -> (b: Bool) -> xor a b == xor b a
xor-comm a b = case a of
  True -> case b of
    True -> by simp
    False -> by simp
  False -> case b of
    True -> by simp
    False -> by simp

proof de-morgan-and: (a: Bool) -> (b: Bool) -> not (and a b) == or (not a) (not b)
de-morgan-and a b = case a of
  True -> case b of
    True -> by simp
    False -> by simp
  False -> case b of
    True -> by simp
    False -> by simp

proof de-morgan-or: (a: Bool) -> (b: Bool) -> not (or a b) == and (not a) (not b)
de-morgan-or a b = case a of
  True -> case b of
    True -> by simp
    False -> by simp
  False -> case b of
    True -> by simp
    False -> by simp

</details>

<details class="doc-synopsis"><summary>Synopsis (30 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#v-op-2626">&amp;&amp;</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">&amp;&amp;</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-and">and</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">and</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-and-assoc">and-assoc</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">and-assoc</strong> :: ((a: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((b: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((c: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bool.and (data/bool.and a b) c) == (data/bool.and a (data/bool.and b c)))))</code></li><li><a class="syn-name" href="#v-and-comm">and-comm</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">and-comm</strong> :: ((a: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((b: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bool.and a b) == (data/bool.and b a)))</code></li><li><a class="syn-name" href="#v-and-false-left">and-false-left</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">and-false-left</strong> :: ((b: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bool.and <span class="tok-constructor">False</span> b) == <span class="tok-constructor">False</span>)</code></li><li><a class="syn-name" href="#v-and-false-right">and-false-right</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">and-false-right</strong> :: ((b: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bool.and b <span class="tok-constructor">False</span>) == <span class="tok-constructor">False</span>)</code></li><li><a class="syn-name" href="#v-and-true-left">and-true-left</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">and-true-left</strong> :: ((b: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bool.and <span class="tok-constructor">True</span> b) == b)</code></li><li><a class="syn-name" href="#v-and-true-right">and-true-right</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">and-true-right</strong> :: ((b: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bool.and b <span class="tok-constructor">True</span>) == b)</code></li><li><a class="syn-name" href="#v-bool">bool</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bool</strong> :: forall (a: <span class="tok-constructor">Type</span>). (a -&gt; (a -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> -&gt; a)))</code></li><li><a class="syn-name" href="#v-de-morgan-and">de-morgan-and</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">de-morgan-and</strong> :: ((a: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((b: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bool.not (data/bool.and a b)) == (data/bool.or (data/bool.not a) (data/bool.not b))))</code></li><li><a class="syn-name" href="#v-de-morgan-or">de-morgan-or</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">de-morgan-or</strong> :: ((a: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((b: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bool.not (data/bool.or a b)) == (data/bool.and (data/bool.not a) (data/bool.not b))))</code></li><li><a class="syn-name" href="#v-not">not</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">not</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-not-not">not-not</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">not-not</strong> :: ((b: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bool.not (data/bool.not b)) == b)</code></li><li><a class="syn-name" href="#v-or">or</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">or</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-or-assoc">or-assoc</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">or-assoc</strong> :: ((a: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((b: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((c: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bool.or (data/bool.or a b) c) == (data/bool.or a (data/bool.or b c)))))</code></li><li><a class="syn-name" href="#v-or-comm">or-comm</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">or-comm</strong> :: ((a: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((b: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bool.or a b) == (data/bool.or b a)))</code></li><li><a class="syn-name" href="#v-or-false-left">or-false-left</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">or-false-left</strong> :: ((b: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bool.or <span class="tok-constructor">False</span> b) == b)</code></li><li><a class="syn-name" href="#v-or-false-right">or-false-right</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">or-false-right</strong> :: ((b: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bool.or b <span class="tok-constructor">False</span>) == b)</code></li><li><a class="syn-name" href="#v-or-true-left">or-true-left</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">or-true-left</strong> :: ((b: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bool.or <span class="tok-constructor">True</span> b) == <span class="tok-constructor">True</span>)</code></li><li><a class="syn-name" href="#v-or-true-right">or-true-right</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">or-true-right</strong> :: ((b: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bool.or b <span class="tok-constructor">True</span>) == <span class="tok-constructor">True</span>)</code></li><li><a class="syn-name" href="#v-prim-and-bool">prim-and-bool</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">prim-and-bool</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-prim-eq-bool">prim-eq-bool</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">prim-eq-bool</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-prim-ne-bool">prim-ne-bool</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">prim-ne-bool</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-prim-not-bool">prim-not-bool</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">prim-not-bool</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-prim-or-bool">prim-or-bool</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">prim-or-bool</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-xor">xor</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">xor</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-xor-comm">xor-comm</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">xor-comm</strong> :: ((a: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((b: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bool.xor a b) == (data/bool.xor b a)))</code></li><li><a class="syn-name" href="#v-xor-false-right">xor-false-right</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">xor-false-right</strong> :: ((b: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bool.xor b <span class="tok-constructor">False</span>) == b)</code></li><li><a class="syn-name" href="#v-xor-self">xor-self</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">xor-self</strong> :: ((b: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bool.xor b b) == <span class="tok-constructor">False</span>)</code></li><li><a class="syn-name" href="#v-op-7c7c">||</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">||</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li></ul>
</details>

# Values

<article class="doc-entry" id="v-op-2626">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">&amp;&amp;</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-op-2626" title="Permalink">#</a><a href="/packages/stdlib/data/bool/source/#L57" title="View source at line 57">Source</a></span></div>
<div class="doc-body">

These are strict functions in the bootstrap slice; the surface `&&`
and `||` short-circuit once that deviation is corrected (primitive
types specification, section 6).

</div>
</article>

<article class="doc-entry" id="v-and">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">and</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-and" title="Permalink">#</a><a href="/packages/stdlib/data/bool/source/#L67" title="View source at line 67">Source</a></span></div>
<div class="doc-body">

The strict boolean algebra (primitive types specification, section 6).

</div>
</article>

<article class="doc-entry" id="v-and-assoc">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">and-assoc</strong> :: ((a: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((b: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((c: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bool.and (data/bool.and a b) c) == (data/bool.and a (data/bool.and b c)))))</code><span class="doc-sig-links"><a href="#v-and-assoc" title="Permalink">#</a><a href="/packages/stdlib/data/bool/source/#L167" title="View source at line 167">Source</a></span></div>
</article>

<article class="doc-entry" id="v-and-comm">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">and-comm</strong> :: ((a: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((b: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bool.and a b) == (data/bool.and b a)))</code><span class="doc-sig-links"><a href="#v-and-comm" title="Permalink">#</a><a href="/packages/stdlib/data/bool/source/#L158" title="View source at line 158">Source</a></span></div>
</article>

<article class="doc-entry" id="v-and-false-left">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">and-false-left</strong> :: ((b: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bool.and <span class="tok-constructor">False</span> b) == <span class="tok-constructor">False</span>)</code><span class="doc-sig-links"><a href="#v-and-false-left" title="Permalink">#</a><a href="/packages/stdlib/data/bool/source/#L147" title="View source at line 147">Source</a></span></div>
</article>

<article class="doc-entry" id="v-and-false-right">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">and-false-right</strong> :: ((b: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bool.and b <span class="tok-constructor">False</span>) == <span class="tok-constructor">False</span>)</code><span class="doc-sig-links"><a href="#v-and-false-right" title="Permalink">#</a><a href="/packages/stdlib/data/bool/source/#L153" title="View source at line 153">Source</a></span></div>
</article>

<article class="doc-entry" id="v-and-true-left">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">and-true-left</strong> :: ((b: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bool.and <span class="tok-constructor">True</span> b) == b)</code><span class="doc-sig-links"><a href="#v-and-true-left" title="Permalink">#</a><a href="/packages/stdlib/data/bool/source/#L135" title="View source at line 135">Source</a></span></div>
</article>

<article class="doc-entry" id="v-and-true-right">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">and-true-right</strong> :: ((b: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bool.and b <span class="tok-constructor">True</span>) == b)</code><span class="doc-sig-links"><a href="#v-and-true-right" title="Permalink">#</a><a href="/packages/stdlib/data/bool/source/#L141" title="View source at line 141">Source</a></span></div>
</article>

<article class="doc-entry" id="v-bool">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bool</strong> :: forall (a: <span class="tok-constructor">Type</span>). (a -&gt; (a -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> -&gt; a)))</code><span class="doc-sig-links"><a href="#v-bool" title="Permalink">#</a><a href="/packages/stdlib/data/bool/source/#L79" title="View source at line 79">Source</a></span></div>
<div class="doc-body">

The boolean fold: `bool f t b` is `t` when `b` is `True` and `f`
otherwise (`Data.Bool.bool`), the elimination form matching the
constructors' order.

</div>
</article>

<article class="doc-entry" id="v-de-morgan-and">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">de-morgan-and</strong> :: ((a: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((b: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bool.not (data/bool.and a b)) == (data/bool.or (data/bool.not a) (data/bool.not b))))</code><span class="doc-sig-links"><a href="#v-de-morgan-and" title="Permalink">#</a><a href="/packages/stdlib/data/bool/source/#L255" title="View source at line 255">Source</a></span></div>
</article>

<article class="doc-entry" id="v-de-morgan-or">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">de-morgan-or</strong> :: ((a: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((b: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bool.not (data/bool.or a b)) == (data/bool.and (data/bool.not a) (data/bool.not b))))</code><span class="doc-sig-links"><a href="#v-de-morgan-or" title="Permalink">#</a><a href="/packages/stdlib/data/bool/source/#L264" title="View source at line 264">Source</a></span></div>
</article>

<article class="doc-entry" id="v-not">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">not</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-not" title="Permalink">#</a><a href="/packages/stdlib/data/bool/source/#L63" title="View source at line 63">Source</a></span></div>
</article>

<article class="doc-entry" id="v-not-not">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">not-not</strong> :: ((b: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bool.not (data/bool.not b)) == b)</code><span class="doc-sig-links"><a href="#v-not-not" title="Permalink">#</a><a href="/packages/stdlib/data/bool/source/#L129" title="View source at line 129">Source</a></span></div>
<div class="doc-body">

Machine-checked Boolean algebra laws (erased at runtime, exported as
`#[simp]` rewrite lemmas for downstream proofs).

</div>
</article>

<article class="doc-entry" id="v-or">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">or</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-or" title="Permalink">#</a><a href="/packages/stdlib/data/bool/source/#L70" title="View source at line 70">Source</a></span></div>
</article>

<article class="doc-entry" id="v-or-assoc">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">or-assoc</strong> :: ((a: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((b: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((c: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bool.or (data/bool.or a b) c) == (data/bool.or a (data/bool.or b c)))))</code><span class="doc-sig-links"><a href="#v-or-assoc" title="Permalink">#</a><a href="/packages/stdlib/data/bool/source/#L217" title="View source at line 217">Source</a></span></div>
</article>

<article class="doc-entry" id="v-or-comm">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">or-comm</strong> :: ((a: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((b: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bool.or a b) == (data/bool.or b a)))</code><span class="doc-sig-links"><a href="#v-or-comm" title="Permalink">#</a><a href="/packages/stdlib/data/bool/source/#L208" title="View source at line 208">Source</a></span></div>
</article>

<article class="doc-entry" id="v-or-false-left">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">or-false-left</strong> :: ((b: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bool.or <span class="tok-constructor">False</span> b) == b)</code><span class="doc-sig-links"><a href="#v-or-false-left" title="Permalink">#</a><a href="/packages/stdlib/data/bool/source/#L197" title="View source at line 197">Source</a></span></div>
</article>

<article class="doc-entry" id="v-or-false-right">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">or-false-right</strong> :: ((b: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bool.or b <span class="tok-constructor">False</span>) == b)</code><span class="doc-sig-links"><a href="#v-or-false-right" title="Permalink">#</a><a href="/packages/stdlib/data/bool/source/#L203" title="View source at line 203">Source</a></span></div>
</article>

<article class="doc-entry" id="v-or-true-left">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">or-true-left</strong> :: ((b: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bool.or <span class="tok-constructor">True</span> b) == <span class="tok-constructor">True</span>)</code><span class="doc-sig-links"><a href="#v-or-true-left" title="Permalink">#</a><a href="/packages/stdlib/data/bool/source/#L185" title="View source at line 185">Source</a></span></div>
</article>

<article class="doc-entry" id="v-or-true-right">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">or-true-right</strong> :: ((b: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bool.or b <span class="tok-constructor">True</span>) == <span class="tok-constructor">True</span>)</code><span class="doc-sig-links"><a href="#v-or-true-right" title="Permalink">#</a><a href="/packages/stdlib/data/bool/source/#L191" title="View source at line 191">Source</a></span></div>
</article>

<article class="doc-entry" id="v-prim-and-bool">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">prim-and-bool</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-prim-and-bool" title="Permalink">#</a><a href="/packages/stdlib/data/bool/source/#L44" title="View source at line 44">Source</a></span></div>
</article>

<article class="doc-entry" id="v-prim-eq-bool">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">prim-eq-bool</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-prim-eq-bool" title="Permalink">#</a><a href="/packages/stdlib/data/bool/source/#L25" title="View source at line 25">Source</a></span></div>
</article>

<article class="doc-entry" id="v-prim-ne-bool">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">prim-ne-bool</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-prim-ne-bool" title="Permalink">#</a><a href="/packages/stdlib/data/bool/source/#L32" title="View source at line 32">Source</a></span></div>
</article>

<article class="doc-entry" id="v-prim-not-bool">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">prim-not-bool</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-prim-not-bool" title="Permalink">#</a><a href="/packages/stdlib/data/bool/source/#L39" title="View source at line 39">Source</a></span></div>
</article>

<article class="doc-entry" id="v-prim-or-bool">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">prim-or-bool</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-prim-or-bool" title="Permalink">#</a><a href="/packages/stdlib/data/bool/source/#L49" title="View source at line 49">Source</a></span></div>
</article>

<article class="doc-entry" id="v-xor">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">xor</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-xor" title="Permalink">#</a><a href="/packages/stdlib/data/bool/source/#L73" title="View source at line 73">Source</a></span></div>
</article>

<article class="doc-entry" id="v-xor-comm">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">xor-comm</strong> :: ((a: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((b: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bool.xor a b) == (data/bool.xor b a)))</code><span class="doc-sig-links"><a href="#v-xor-comm" title="Permalink">#</a><a href="/packages/stdlib/data/bool/source/#L246" title="View source at line 246">Source</a></span></div>
</article>

<article class="doc-entry" id="v-xor-false-right">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">xor-false-right</strong> :: ((b: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bool.xor b <span class="tok-constructor">False</span>) == b)</code><span class="doc-sig-links"><a href="#v-xor-false-right" title="Permalink">#</a><a href="/packages/stdlib/data/bool/source/#L241" title="View source at line 241">Source</a></span></div>
</article>

<article class="doc-entry" id="v-xor-self">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">xor-self</strong> :: ((b: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; (data/bool.xor b b) == <span class="tok-constructor">False</span>)</code><span class="doc-sig-links"><a href="#v-xor-self" title="Permalink">#</a><a href="/packages/stdlib/data/bool/source/#L235" title="View source at line 235">Source</a></span></div>
</article>

<article class="doc-entry" id="v-op-7c7c">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">||</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-op-7c7c" title="Permalink">#</a><a href="/packages/stdlib/data/bool/source/#L60" title="View source at line 60">Source</a></span></div>
</article>

# Operator fixities

| Operator | Associativity | Precedence |
| --- | --- | --- |
| `&&` | `infixr` | `2` |
| `\|\|` | `infixr` | `1` |

# Instances

Exported checked instances declared in this module. For law checking, see [rewrites and optimization](../reference/12-rewrites-and-optimization.md).

<ul class="doc-module-instances">
<li id="i-Codec_Bool"><code>text/codec.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/codec/#c-Codec" title="Codec">Codec</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code> <span class="doc-inst-meta">Implicit · <code>data/bool.Codec_Bool</code></span><div class="doc-child-prose">The A6 column codec for booleans (modules specification section 11's CodecGenerator.derive vocabulary, decision D65's covered set): one byte, 0 for False and 1 for True.</div></li>
<li id="i-Eq_Bool"><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code> <span class="doc-inst-meta">Implicit · <code>data/bool.Eq_Bool</code></span></li>
<li id="i-Hash_Bool"><code>data/hash.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash/#c-Hash" title="Hash">Hash</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code> <span class="doc-inst-meta">Implicit · <code>data/bool.Hash_Bool</code></span><div class="doc-child-prose">Two buckets (instances live with their type).</div></li>
<li id="i-JsonCodec_Bool"><code>text/codec.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/codec/#c-JsonCodec" title="JsonCodec">JsonCodec</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code> <span class="doc-inst-meta">Implicit · <code>data/bool.JsonCodec_Bool</code></span><div class="doc-child-prose">The A6 JSON column codec for booleans (decision D65's covered set): JsonCodec's round-trip law (decode-json (encode-json x) is Ok x).</div></li>
<li id="i-Ord_Bool"><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code> <span class="doc-inst-meta">Implicit · <code>data/bool.Ord_Bool</code></span></li>
</ul>
