# data/int

Mathematical signed integers, arithmetic, division/remainder, formatting support, and explicit conversions.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import data/int</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/data/int/source/">View source</a><a href="/packages/search/?q=%2Bdata/int">Search module</a><a href="/reference-sources/data/int.cinch" download="data/int.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [algebra/arithmetic](algebra/arithmetic.md), [algebra/group](algebra/group.md), [algebra/semiring](algebra/semiring.md), [data/core](data/core.md), [data/enum](data/enum.md), [data/hash](data/hash.md).

<details class="doc-notes"><summary>Module notes</summary>

Data.Int: the mathematical integers.

`Int` is a core runtime type (primitive types specification section
1): a boxed bignum, distinct from every machine scalar. Division
and remainder are total by construction: the divisor is a `NonZero
Int` (see Data.Nat).

Module scheme (design/base-library.md): the type's home carries its
instance family. `Int` gets no `Semigroup` instance (two monoids
live on it, chosen by `Sum`/`Product` in Algebra.Monoid); its
`Semiring` names both operations, and its `Group` is the additive
group of that semiring (`invert` is `int-neg`, the only total
inversion on `Int`).

import data/core
import data/enum
import algebra/arithmetic
import algebra/group
import algebra/semiring
import data/hash

export int-add, int-sub, int-mul, int-div, int-rem, int-neg, int-cmp, int-from-i64, int-to-i64, checked-int-to-i64, int-mod-nat
export int-add-comm, int-add-assoc, int-add-zero-left, int-add-zero-right, int-add-neg-left, int-add-neg-right, int-sub-zero, int-sub-self, int-neg-neg, int-mul-comm, int-mul-assoc, int-mul-one-left, int-mul-one-right, int-mul-zero-left, int-mul-zero-right, int-mul-distrib, int-square-nonneg

foreign import ccall "cinch.runtime.intAdd" int-add: Int -> Int -> Int
foreign import ccall "cinch.runtime.intSub" int-sub: Int -> Int -> Int
foreign import ccall "cinch.runtime.intMul" int-mul: Int -> Int -> Int
foreign import ccall "cinch.runtime.intDiv" int-div: Int -> NonZero Int -> Int
foreign import ccall "cinch.runtime.intRem" int-rem: Int -> NonZero Int -> Int
foreign import ccall "cinch.runtime.intNeg" int-neg: Int -> Int
foreign import ccall "cinch.runtime.intCmp" int-cmp: Int -> Int -> I64
The `I64` conversions keep the value; an `Int` past the `I64`
range is no `I64`, so `int-to-i64` states the range it needs (a
guard or a conversion result supplies it) and `checked-int-to-i64`
answers `None` outside it.
foreign import ccall "cinch.runtime.intFromI64" int-from-i64: (x: I64) -> { r: Int | r == x }
foreign import ccall "cinch.runtime.intToI64" int-to-i64: (-9223372036854775808 <= x, x <= 9223372036854775807) => (x: Int) -> { r: I64 | r == x }

checked-int-to-i64: Int -> Option I64
checked-int-to-i64 x =
  if -9223372036854775808 <= x && x <= 9223372036854775807 then Some (int-to-i64 x) else None

The floored residue of `x` modulo `d` as a `Nat`, `0 <= r < d`
for every `x` (a negative `x` counts up from `d`): an encoding into
`d` values that needs no range of `x`.
int-mod-nat: Int -> NonZero Nat -> Nat
int-mod-nat x d =
  if x < 0 then
    let m = nat-rem (nat-from-int (0 - x)) d in
    if m == 0 then 0 else unrefine d - m
  else nat-rem (nat-from-int x) d

Primitive types specification, section 8: class instances. Eq and
Ord cover Bool, Char, the mathematical Nat and Int, every machine
integer type, Usize and Isize; the order is numeric on the integer
types and code point order on Char. F32 and F64 have none of these
instances.

Mathematical `Int` and `Nat` instances (primitive types
specification, section 1): comparison through the cmp prims'
immediates, arithmetic through the runtime. `-` on `Int` needs no
evidence; `-` on `Nat` is the exact difference and requires
`b <= a` (see Data.Nat).

instance Eq_Int: Eq Int
  (==) x y = eq-i64 (int-cmp x y) 0
  (/=) x y = ne-i64 (int-cmp x y) 0

instance Ord_Int: Ord Int
  (<) x y = lt-i64 (int-cmp x y) 0
  (<=) x y = le-i64 (int-cmp x y) 0
  (>) x y = gt-i64 (int-cmp x y) 0
  (>=) x y = ge-i64 (int-cmp x y) 0

instance Add_Int: Add Int
  (+) x y = int-add x y

instance Sub_Int: Sub Int
  (-) x y = int-sub x y

instance Mul_Int: Mul Int
  (*) x y = int-mul x y

instance Neg_Int: Neg Int
  negate x = int-neg x

instance Rem_Int: Rem Int
  (%) x y = int-rem x y

instance Div_Int: Div Int
  (/) x y = int-div x y

The additive group of the integers: `invert x` is `-x` (the group
inverse laws are asserted over samples in
seed/tests/prelude_split.rs; instances live with their type).
instance Group_Int: Group Int
  invert x = int-neg x

The semiring of integers: addition and multiplication with their
identities (see the header).
instance Semiring_Int: Semiring Int
  zero = 0
  one = 1
  add x y = int-add x y
  mul x y = int-mul x y

The magnitude's digest: equal integers hash alike (the `Hash` law
holds by construction; instances live with their type). The
magnitude is the `Nat` of the same value, of any size, hashed as a
`Nat` is (no `I64` in between).
instance Hash_Int: Hash Int
  hash x = if x < 0 then nat-from-int (0 - x) else nat-from-int x

The enumeration of mathematical integers (Data.Enum): total in
both directions, codes consecutive (instances live with their
type).
instance Enum_Int: Enum Int
  succ n = int-add n 1
  pred n = Some (int-sub n 1)
  to-enum n = Some n
  from-enum n = n

---------------------------------------------------------------------
Machine-checked Int ring, additive group, and positivity laws (erased
at runtime).
---------------------------------------------------------------------

proof int-add-comm: (a: Int) -> (b: Int) -> a + b == b + a
int-add-comm a b = by ring

proof int-add-assoc: (a: Int) -> (b: Int) -> (c: Int) -> (a + b) + c == a + (b + c)
int-add-assoc a b c = by ring

#[simplify]
proof int-add-zero-left: (a: Int) -> 0 + a == a
int-add-zero-left a = by ring

#[simp]
proof int-add-zero-right: (a: Int) -> a + 0 == a
int-add-zero-right a = by ring

#[simplify]
proof int-add-neg-left: (a: Int) -> (0 - a) + a == 0
int-add-neg-left a = by ring

#[simp]
proof int-add-neg-right: (a: Int) -> a + (0 - a) == 0
int-add-neg-right a = by ring

#[simplify]
proof int-sub-zero: (a: Int) -> a - 0 == a
int-sub-zero a = by ring

#[simplify]
proof int-sub-self: (a: Int) -> a - a == 0
int-sub-self a = by ring

#[simplify]
proof int-neg-neg: (a: Int) -> 0 - (0 - a) == a
int-neg-neg a = by ring

proof int-mul-comm: (a: Int) -> (b: Int) -> a * b == b * a
int-mul-comm a b = by ring

proof int-mul-assoc: (a: Int) -> (b: Int) -> (c: Int) -> (a * b) * c == a * (b * c)
int-mul-assoc a b c = by ring

#[simplify]
proof int-mul-one-left: (a: Int) -> 1 * a == a
int-mul-one-left a = by ring

#[simp]
proof int-mul-one-right: (a: Int) -> a * 1 == a
int-mul-one-right a = by ring

#[simplify]
proof int-mul-zero-left: (a: Int) -> 0 * a == 0
int-mul-zero-left a = by ring

#[simplify]
proof int-mul-zero-right: (a: Int) -> a * 0 == 0
int-mul-zero-right a = by ring

proof int-mul-distrib: (a: Int) -> (b: Int) -> (c: Int) -> a * (b + c) == a * b + a * c
int-mul-distrib a b c = by ring

#[simplify]
proof int-square-nonneg: (a: Int) -> 0 <= a^2
int-square-nonneg a = by positivity

</details>

<details class="doc-synopsis"><summary>Synopsis (28 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#v-checked-int-to-i64">checked-int-to-i64</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-int-to-i64</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))</code></li><li><a class="syn-name" href="#v-int-add">int-add</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">int-add</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a></code></li><li><a class="syn-name" href="#v-int-add-assoc">int-add-assoc</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">int-add-assoc</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">b</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">c</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">a</span> + <span class="tok-variable">b</span> + <span class="tok-variable">c</span> == (<span class="tok-variable">a</span> + (<span class="tok-variable">b</span> + <span class="tok-variable">c</span>))</code></li><li><a class="syn-name" href="#v-int-add-comm">int-add-comm</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">int-add-comm</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">b</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">a</span> + <span class="tok-variable">b</span> == (<span class="tok-variable">b</span> + <span class="tok-variable">a</span>)</code></li><li><a class="syn-name" href="#v-int-add-neg-left">int-add-neg-left</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">int-add-neg-left</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> 0 - <span class="tok-variable">a</span> + <span class="tok-variable">a</span> == 0</code></li><li><a class="syn-name" href="#v-int-add-neg-right">int-add-neg-right</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">int-add-neg-right</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">a</span> + (0 - <span class="tok-variable">a</span>) == 0</code></li><li><a class="syn-name" href="#v-int-add-zero-left">int-add-zero-left</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">int-add-zero-left</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> 0 + <span class="tok-variable">a</span> == <span class="tok-variable">a</span></code></li><li><a class="syn-name" href="#v-int-add-zero-right">int-add-zero-right</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">int-add-zero-right</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">a</span> + 0 == <span class="tok-variable">a</span></code></li><li><a class="syn-name" href="#v-int-cmp">int-cmp</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">int-cmp</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code></li><li><a class="syn-name" href="#v-int-div">int-div</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">int-div</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> { r: Int | NonZero r } <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a></code></li><li><a class="syn-name" href="#v-int-from-i64">int-from-i64</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">int-from-i64</strong> :: <span class="tok-variable">x</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> <span class="tok-operator">-&gt;</span> { cinch-result: Int | cinch-result == x }</code></li><li><a class="syn-name" href="#v-int-mod-nat">int-mod-nat</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">int-mod-nat</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> { r: Nat | NonZero r } <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code></li><li><a class="syn-name" href="#v-int-mul">int-mul</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">int-mul</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a></code></li><li><a class="syn-name" href="#v-int-mul-assoc">int-mul-assoc</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">int-mul-assoc</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">b</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">c</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">a</span> * <span class="tok-variable">b</span> * <span class="tok-variable">c</span> == (<span class="tok-variable">a</span> * (<span class="tok-variable">b</span> * <span class="tok-variable">c</span>))</code></li><li><a class="syn-name" href="#v-int-mul-comm">int-mul-comm</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">int-mul-comm</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">b</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">a</span> * <span class="tok-variable">b</span> == (<span class="tok-variable">b</span> * <span class="tok-variable">a</span>)</code></li><li><a class="syn-name" href="#v-int-mul-distrib">int-mul-distrib</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">int-mul-distrib</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">b</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">c</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">a</span> * (<span class="tok-variable">b</span> + <span class="tok-variable">c</span>) == (<span class="tok-variable">a</span> * <span class="tok-variable">b</span> + (<span class="tok-variable">a</span> * <span class="tok-variable">c</span>))</code></li><li><a class="syn-name" href="#v-int-mul-one-left">int-mul-one-left</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">int-mul-one-left</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> 1 * <span class="tok-variable">a</span> == <span class="tok-variable">a</span></code></li><li><a class="syn-name" href="#v-int-mul-one-right">int-mul-one-right</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">int-mul-one-right</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">a</span> * 1 == <span class="tok-variable">a</span></code></li><li><a class="syn-name" href="#v-int-mul-zero-left">int-mul-zero-left</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">int-mul-zero-left</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> 0 * <span class="tok-variable">a</span> == 0</code></li><li><a class="syn-name" href="#v-int-mul-zero-right">int-mul-zero-right</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">int-mul-zero-right</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">a</span> * 0 == 0</code></li><li><a class="syn-name" href="#v-int-neg">int-neg</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">int-neg</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a></code></li><li><a class="syn-name" href="#v-int-neg-neg">int-neg-neg</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">int-neg-neg</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> 0 - (0 - <span class="tok-variable">a</span>) == <span class="tok-variable">a</span></code></li><li><a class="syn-name" href="#v-int-rem">int-rem</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">int-rem</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> { r: Int | NonZero r } <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a></code></li><li><a class="syn-name" href="#v-int-square-nonneg">int-square-nonneg</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">int-square-nonneg</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> 0 &lt;= (<span class="tok-variable">a</span> * <span class="tok-variable">a</span>)</code></li><li><a class="syn-name" href="#v-int-sub">int-sub</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">int-sub</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a></code></li><li><a class="syn-name" href="#v-int-sub-self">int-sub-self</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">int-sub-self</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">a</span> - <span class="tok-variable">a</span> == 0</code></li><li><a class="syn-name" href="#v-int-sub-zero">int-sub-zero</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">int-sub-zero</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">a</span> - 0 == <span class="tok-variable">a</span></code></li><li><a class="syn-name" href="#v-int-to-i64">int-to-i64</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">int-to-i64</strong> :: (- 9223372036854775808 &lt;= <span class="tok-variable">arg0</span>, <span class="tok-variable">arg0</span> &lt;= 9223372036854775807) <span class="tok-operator">=&gt;</span> <span class="tok-variable">arg0</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> { r: I64 | r == arg0 }</code></li></ul>
</details>

# Values

<article class="doc-entry" id="v-checked-int-to-i64">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-int-to-i64</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))</code><span class="doc-sig-links"><a href="#v-checked-int-to-i64" title="Permalink">#</a><a href="/packages/stdlib/data/int/source/#L39" title="View source at line 39">Source</a></span></div>
</article>

<article class="doc-entry" id="v-int-add">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">int-add</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a></code><span class="doc-sig-links"><a href="#v-int-add" title="Permalink">#</a><a href="/packages/stdlib/data/int/source/#L25" title="View source at line 25">Source</a></span></div>
</article>

<article class="doc-entry" id="v-int-add-assoc">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">int-add-assoc</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">b</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">c</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">a</span> + <span class="tok-variable">b</span> + <span class="tok-variable">c</span> == (<span class="tok-variable">a</span> + (<span class="tok-variable">b</span> + <span class="tok-variable">c</span>))</code><span class="doc-sig-links"><a href="#v-int-add-assoc" title="Permalink">#</a><a href="/packages/stdlib/data/int/source/#L131" title="View source at line 131">Source</a></span></div>
</article>

<article class="doc-entry" id="v-int-add-comm">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">int-add-comm</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">b</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">a</span> + <span class="tok-variable">b</span> == (<span class="tok-variable">b</span> + <span class="tok-variable">a</span>)</code><span class="doc-sig-links"><a href="#v-int-add-comm" title="Permalink">#</a><a href="/packages/stdlib/data/int/source/#L128" title="View source at line 128">Source</a></span></div>
<div class="doc-body">

Machine-checked Int ring, additive group, and positivity laws (erased
at runtime).

</div>
</article>

<article class="doc-entry" id="v-int-add-neg-left">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">int-add-neg-left</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> 0 - <span class="tok-variable">a</span> + <span class="tok-variable">a</span> == 0</code><span class="doc-sig-links"><a href="#v-int-add-neg-left" title="Permalink">#</a><a href="/packages/stdlib/data/int/source/#L143" title="View source at line 143">Source</a></span></div>
</article>

<article class="doc-entry" id="v-int-add-neg-right">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">int-add-neg-right</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">a</span> + (0 - <span class="tok-variable">a</span>) == 0</code><span class="doc-sig-links"><a href="#v-int-add-neg-right" title="Permalink">#</a><a href="/packages/stdlib/data/int/source/#L147" title="View source at line 147">Source</a></span></div>
</article>

<article class="doc-entry" id="v-int-add-zero-left">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">int-add-zero-left</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> 0 + <span class="tok-variable">a</span> == <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#v-int-add-zero-left" title="Permalink">#</a><a href="/packages/stdlib/data/int/source/#L135" title="View source at line 135">Source</a></span></div>
</article>

<article class="doc-entry" id="v-int-add-zero-right">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">int-add-zero-right</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">a</span> + 0 == <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#v-int-add-zero-right" title="Permalink">#</a><a href="/packages/stdlib/data/int/source/#L139" title="View source at line 139">Source</a></span></div>
</article>

<article class="doc-entry" id="v-int-cmp">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">int-cmp</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code><span class="doc-sig-links"><a href="#v-int-cmp" title="Permalink">#</a><a href="/packages/stdlib/data/int/source/#L31" title="View source at line 31">Source</a></span></div>
</article>

<article class="doc-entry" id="v-int-div">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">int-div</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> { r: Int | NonZero r } <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a></code><span class="doc-sig-links"><a href="#v-int-div" title="Permalink">#</a><a href="/packages/stdlib/data/int/source/#L28" title="View source at line 28">Source</a></span></div>
</article>

<article class="doc-entry" id="v-int-from-i64">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">int-from-i64</strong> :: <span class="tok-variable">x</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> <span class="tok-operator">-&gt;</span> { cinch-result: Int | cinch-result == x }</code><span class="doc-sig-links"><a href="#v-int-from-i64" title="Permalink">#</a><a href="/packages/stdlib/data/int/source/#L36" title="View source at line 36">Source</a></span></div>
<div class="doc-body">

The `I64` conversions keep the value; an `Int` past the `I64`
range is no `I64`, so `int-to-i64` states the range it needs (a
guard or a conversion result supplies it) and `checked-int-to-i64`
answers `None` outside it.

</div>
</article>

<article class="doc-entry" id="v-int-mod-nat">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">int-mod-nat</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> { r: Nat | NonZero r } <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code><span class="doc-sig-links"><a href="#v-int-mod-nat" title="Permalink">#</a><a href="/packages/stdlib/data/int/source/#L46" title="View source at line 46">Source</a></span></div>
<div class="doc-body">

The floored residue of `x` modulo `d` as a `Nat`, `0 <= r < d`
for every `x` (a negative `x` counts up from `d`): an encoding into
`d` values that needs no range of `x`.

</div>
</article>

<article class="doc-entry" id="v-int-mul">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">int-mul</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a></code><span class="doc-sig-links"><a href="#v-int-mul" title="Permalink">#</a><a href="/packages/stdlib/data/int/source/#L27" title="View source at line 27">Source</a></span></div>
</article>

<article class="doc-entry" id="v-int-mul-assoc">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">int-mul-assoc</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">b</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">c</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">a</span> * <span class="tok-variable">b</span> * <span class="tok-variable">c</span> == (<span class="tok-variable">a</span> * (<span class="tok-variable">b</span> * <span class="tok-variable">c</span>))</code><span class="doc-sig-links"><a href="#v-int-mul-assoc" title="Permalink">#</a><a href="/packages/stdlib/data/int/source/#L165" title="View source at line 165">Source</a></span></div>
</article>

<article class="doc-entry" id="v-int-mul-comm">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">int-mul-comm</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">b</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">a</span> * <span class="tok-variable">b</span> == (<span class="tok-variable">b</span> * <span class="tok-variable">a</span>)</code><span class="doc-sig-links"><a href="#v-int-mul-comm" title="Permalink">#</a><a href="/packages/stdlib/data/int/source/#L162" title="View source at line 162">Source</a></span></div>
</article>

<article class="doc-entry" id="v-int-mul-distrib">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">int-mul-distrib</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">b</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">c</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">a</span> * (<span class="tok-variable">b</span> + <span class="tok-variable">c</span>) == (<span class="tok-variable">a</span> * <span class="tok-variable">b</span> + (<span class="tok-variable">a</span> * <span class="tok-variable">c</span>))</code><span class="doc-sig-links"><a href="#v-int-mul-distrib" title="Permalink">#</a><a href="/packages/stdlib/data/int/source/#L184" title="View source at line 184">Source</a></span></div>
</article>

<article class="doc-entry" id="v-int-mul-one-left">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">int-mul-one-left</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> 1 * <span class="tok-variable">a</span> == <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#v-int-mul-one-left" title="Permalink">#</a><a href="/packages/stdlib/data/int/source/#L169" title="View source at line 169">Source</a></span></div>
</article>

<article class="doc-entry" id="v-int-mul-one-right">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">int-mul-one-right</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">a</span> * 1 == <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#v-int-mul-one-right" title="Permalink">#</a><a href="/packages/stdlib/data/int/source/#L173" title="View source at line 173">Source</a></span></div>
</article>

<article class="doc-entry" id="v-int-mul-zero-left">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">int-mul-zero-left</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> 0 * <span class="tok-variable">a</span> == 0</code><span class="doc-sig-links"><a href="#v-int-mul-zero-left" title="Permalink">#</a><a href="/packages/stdlib/data/int/source/#L177" title="View source at line 177">Source</a></span></div>
</article>

<article class="doc-entry" id="v-int-mul-zero-right">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">int-mul-zero-right</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">a</span> * 0 == 0</code><span class="doc-sig-links"><a href="#v-int-mul-zero-right" title="Permalink">#</a><a href="/packages/stdlib/data/int/source/#L181" title="View source at line 181">Source</a></span></div>
</article>

<article class="doc-entry" id="v-int-neg">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">int-neg</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a></code><span class="doc-sig-links"><a href="#v-int-neg" title="Permalink">#</a><a href="/packages/stdlib/data/int/source/#L30" title="View source at line 30">Source</a></span></div>
</article>

<article class="doc-entry" id="v-int-neg-neg">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">int-neg-neg</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> 0 - (0 - <span class="tok-variable">a</span>) == <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#v-int-neg-neg" title="Permalink">#</a><a href="/packages/stdlib/data/int/source/#L159" title="View source at line 159">Source</a></span></div>
</article>

<article class="doc-entry" id="v-int-rem">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">int-rem</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> { r: Int | NonZero r } <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a></code><span class="doc-sig-links"><a href="#v-int-rem" title="Permalink">#</a><a href="/packages/stdlib/data/int/source/#L29" title="View source at line 29">Source</a></span></div>
</article>

<article class="doc-entry" id="v-int-square-nonneg">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">int-square-nonneg</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> 0 &lt;= (<span class="tok-variable">a</span> * <span class="tok-variable">a</span>)</code><span class="doc-sig-links"><a href="#v-int-square-nonneg" title="Permalink">#</a><a href="/packages/stdlib/data/int/source/#L188" title="View source at line 188">Source</a></span></div>
</article>

<article class="doc-entry" id="v-int-sub">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">int-sub</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a></code><span class="doc-sig-links"><a href="#v-int-sub" title="Permalink">#</a><a href="/packages/stdlib/data/int/source/#L26" title="View source at line 26">Source</a></span></div>
</article>

<article class="doc-entry" id="v-int-sub-self">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">int-sub-self</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">a</span> - <span class="tok-variable">a</span> == 0</code><span class="doc-sig-links"><a href="#v-int-sub-self" title="Permalink">#</a><a href="/packages/stdlib/data/int/source/#L155" title="View source at line 155">Source</a></span></div>
</article>

<article class="doc-entry" id="v-int-sub-zero">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">int-sub-zero</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">a</span> - 0 == <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#v-int-sub-zero" title="Permalink">#</a><a href="/packages/stdlib/data/int/source/#L151" title="View source at line 151">Source</a></span></div>
</article>

<article class="doc-entry" id="v-int-to-i64">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">int-to-i64</strong> :: (- 9223372036854775808 &lt;= <span class="tok-variable">arg0</span>, <span class="tok-variable">arg0</span> &lt;= 9223372036854775807) <span class="tok-operator">=&gt;</span> <span class="tok-variable">arg0</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> { r: I64 | r == arg0 }</code><span class="doc-sig-links"><a href="#v-int-to-i64" title="Permalink">#</a><a href="/packages/stdlib/data/int/source/#L37" title="View source at line 37">Source</a></span></div>
</article>

# Instances

Exported checked instances declared in this module. For law checking, see [rewrites and optimization](../reference/12-rewrites-and-optimization.md).

<ul class="doc-module-instances">
<li id="i-Add_Int"><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Add" title="Add">Add</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a></code> <span class="doc-inst-meta">Implicit · <code>data/int.Add_Int</code></span></li>
<li id="i-Div_Int"><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Div" title="Div">Div</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a></code> <span class="doc-inst-meta">Implicit · <code>data/int.Div_Int</code></span></li>
<li id="i-Enum_Int"><code>data/enum.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/enum/#c-Enum" title="Enum">Enum</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a></code> <span class="doc-inst-meta">Implicit · <code>data/int.Enum_Int</code></span><div class="doc-child-prose">The enumeration of mathematical integers (Data.Enum): total in both directions, codes consecutive (instances live with their type).</div></li>
<li id="i-Eq_Int"><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a></code> <span class="doc-inst-meta">Implicit · <code>data/int.Eq_Int</code></span><div class="doc-child-prose">Mathematical Int and Nat instances (primitive types specification, section 1): comparison through the cmp prims' immediates, arithmetic through the runtime.</div></li>
<li id="i-Group_Int"><code>algebra/group.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/group/#c-Group" title="Group">Group</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a></code> <span class="doc-inst-meta">Implicit · <code>data/int.Group_Int</code></span><div class="doc-child-prose">The additive group of the integers: invert x is -x (the group inverse laws are asserted over samples in seed/tests/preludesplit.rs; instances live with their type).</div></li>
<li id="i-Hash_Int"><code>data/hash.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash/#c-Hash" title="Hash">Hash</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a></code> <span class="doc-inst-meta">Implicit · <code>data/int.Hash_Int</code></span><div class="doc-child-prose">The magnitude's digest: equal integers hash alike (the Hash law holds by construction; instances live with their type).</div></li>
<li id="i-Mul_Int"><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Mul" title="Mul">Mul</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a></code> <span class="doc-inst-meta">Implicit · <code>data/int.Mul_Int</code></span></li>
<li id="i-Neg_Int"><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Neg" title="Neg">Neg</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a></code> <span class="doc-inst-meta">Implicit · <code>data/int.Neg_Int</code></span></li>
<li id="i-Ord_Int"><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a></code> <span class="doc-inst-meta">Implicit · <code>data/int.Ord_Int</code></span></li>
<li id="i-Rem_Int"><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Rem" title="Rem">Rem</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a></code> <span class="doc-inst-meta">Implicit · <code>data/int.Rem_Int</code></span></li>
<li id="i-Semiring_Int"><code>algebra/semiring.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semiring/#c-Semiring" title="Semiring">Semiring</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a></code> <span class="doc-inst-meta">Implicit · <code>data/int.Semiring_Int</code></span><div class="doc-child-prose">The semiring of integers: addition and multiplication with their identities (see the header).</div></li>
<li id="i-Sub_Int"><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Sub" title="Sub">Sub</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a></code> <span class="doc-inst-meta">Implicit · <code>data/int.Sub_Int</code></span></li>
</ul>
