# data/nat

Mathematical nonnegative integers, exact arithmetic, checked preconditions, and admitted machine conversions.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import data/nat</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/data/nat/source/">View source</a><a href="/packages/search/?q=%2Bdata/nat">Search module</a><a href="/reference-sources/data/nat.cinch" download="data/nat.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [algebra/arithmetic](algebra/arithmetic.md), [algebra/semiring](algebra/semiring.md), [data/core](data/core.md), [data/enum](data/enum.md), [data/hash](data/hash.md).

<details class="doc-notes"><summary>Module notes</summary>

Data.Nat: the mathematical natural numbers.

`Nat` is a core runtime type (primitive types specification section
1): a boxed bignum, distinct from every machine scalar. The runtime
operations are representation-level and declared through `foreign
import`. Division and remainder are total by construction: the
divisor is a `NonZero Nat` (a numeral divisor decides at compile
time, any other comes from `decide (NonZero d)` or is threaded), and
`checked-div`/`checked-rem` answer `None` where a zero divisor is a
meaningful input. Subtraction is total the same way
(design/no-faults.md section 7): `a - b` and `nat-sub a b` require
evidence that `b <= a` (numerals decide it at compile time; a branch
condition such as `if b <= a then` supplies it), `saturating-sub`
is the truncating form (`max(a - b, 0)`, "monus") under its own
name, and `checked-sub` answers `None` when `b > a`.

Module scheme (design/base-library.md): the type's home carries its
instance family. `Nat` gets no `Semigroup` instance: two monoids
live on it and the newtypes `Sum`/`Product` choose (Algebra.Monoid).
`Semiring` names BOTH operations, so the carrier itself can be a
semiring: this is the `Sum`/`Product` story extended (no Num tower;
machine scalars keep their explicit overflow families and get no
`Semiring` instance).

import data/core
import data/enum
import algebra/arithmetic
import algebra/semiring
import data/hash

export nat-add, nat-sub, nat-mul, nat-div, nat-rem, nat-cmp, nat-from-i64, nat-to-i64, nat-from-int, nat-to-int
export checked-div, checked-rem, saturating-sub, saturating-sub-bounded, checked-sub, checked-nat-from-i64, checked-nat-to-i64
export nat-add-comm, nat-add-assoc, nat-add-zero-left, nat-add-zero-right, nat-mul-comm, nat-mul-assoc, nat-mul-one-left, nat-mul-one-right, nat-mul-zero-left, nat-mul-zero-right, nat-mul-distrib, nat-zero-le, nat-succ-pos, nat-succ-ne-zero


The mathematical `Nat` and `Int` (primitive types specification,
section 1): boxed bignums, distinct from every machine scalar.
foreign import ccall "cinch.runtime.natAdd" nat-add: Nat -> Nat -> Nat
The exact difference: the caller proves it is a `Nat`.
foreign import ccall "cinch.runtime.natSub" nat-sub: (b <= a) => (a: Nat) -> (b: Nat) -> Nat
foreign import ccall "cinch.runtime.natMul" nat-mul: Nat -> Nat -> Nat
foreign import ccall "cinch.runtime.natDiv" nat-div: Nat -> NonZero Nat -> Nat
The remainder is below the divisor (`r < d`, a fact about each
call's result: `let r = nat-rem v 256` knows `r < 256`).
foreign import ccall "cinch.runtime.natRem" nat-rem: Nat -> (d: NonZero Nat) -> { r: Nat | r < d }
foreign import ccall "cinch.runtime.natCmp" nat-cmp: Nat -> Nat -> I64
The `I64` conversions keep the value (`n == x`), and each states
the range it needs: a negative `I64` is no `Nat`, and a `Nat` past
`2^63 - 1` is no `I64`. A conversion result (`u32-to-i64`), a mask
(`mask-i64 x 255`) or a guard supplies the evidence; where the
value may be out of range, `checked-nat-from-i64`/
`checked-nat-to-i64` answer `None`.
foreign import ccall "cinch.runtime.natFromI64" nat-from-i64: (0 <= x) => (x: I64) -> { n: Nat | n == x }
foreign import ccall "cinch.runtime.natToI64" nat-to-i64: (n <= 9223372036854775807) => (n: Nat) -> { x: I64 | x == n }
The `Int` conversions: every `Nat` is an `Int`, and a non-negative
`Int` is a `Nat`, both keeping the value (no `I64` in between, so a
value of any size converts).
foreign import ccall "cinch.runtime.intFromNat" nat-to-int: (n: Nat) -> { x: Int | x == n }
foreign import ccall "cinch.runtime.intToNat" nat-from-int: (0 <= x) => (x: Int) -> { n: Nat | n == x }

Division where a zero divisor is an ordinary input the caller
handles: `None` exactly when `d` is zero. The decision is the
divisor's evidence, so the division inside is the total one.
checked-div: Nat -> Nat -> Option Nat
checked-div n d = case decide (NonZero d) of
  Yes w -> Some (nat-div n d)
  No _ -> None

checked-rem: Nat -> Nat -> Option Nat
checked-rem n d = case decide (NonZero d) of
  Yes w -> Some (nat-rem n d)
  No _ -> None

Subtraction where `b > a` is an ordinary input the caller handles:
`None` exactly then. The test is the subtraction's evidence.
checked-sub: Nat -> Nat -> Option Nat
checked-sub a b = if b <= a then Some (nat-sub a b) else None

The `I64` conversions where an out-of-range value is an ordinary
input: `None` exactly then.
checked-nat-from-i64: I64 -> Option Nat
checked-nat-from-i64 x = if 0 <= x then Some (nat-from-i64 x) else None

checked-nat-to-i64: Nat -> Option I64
checked-nat-to-i64 n = if n <= 9223372036854775807 then Some (nat-to-i64 n) else None

instance Eq_Nat: Eq Nat
  (==) x y = eq-i64 (nat-cmp x y) 0
  (/=) x y = ne-i64 (nat-cmp x y) 0

instance Ord_Nat: Ord Nat
  (<) x y = lt-i64 (nat-cmp x y) 0
  (<=) x y = le-i64 (nat-cmp x y) 0
  (>) x y = gt-i64 (nat-cmp x y) 0
  (>=) x y = ge-i64 (nat-cmp x y) 0

instance Add_Nat: Add Nat
  (+) x y = nat-add x y

`-` at `Nat` is the exact difference, so this instance states the
precondition over the method's arguments: every direct `x - y`
discharges `y <= x` (a numeral pair decides it, a branch fact or
`Dec` evidence supplies it). The class is unchanged, so `-` at
`Int` needs nothing; and since generic code over `Sub a` could
apply `-` to anything, this dictionary is never passed to it.
instance Sub_Nat: Sub Nat
  (-): (y <= x) => (x: Nat) -> (y: Nat) -> Nat
  (-) x y = nat-sub x y

Truncated subtraction ("monus", Rust's `saturating_sub`): `a - b`
when `b <= a`, else `0`.
saturating-sub: Nat -> Nat -> Nat
saturating-sub a b = if b <= a then a - b else 0

Refined variant carrying the machine-checked bound `r <= a`.
saturating-sub-bounded: (a: Nat) -> (b: Nat) -> { r: Nat | r <= a }
saturating-sub-bounded a b = if b <= a then a - b else 0

instance Mul_Nat: Mul Nat
  (*) x y = nat-mul x y

instance Rem_Nat: Rem Nat
  (%) x y = nat-rem x y

instance Div_Nat: Div Nat
  (/) x y = nat-div x y

The semiring of natural numbers: addition and multiplication with
their identities (see the header; instances live with their type).
instance Semiring_Nat: Semiring Nat
  zero = 0
  one = 1
  add x y = nat-add x y
  mul x y = nat-mul x y

A `Nat` is its own bucket digest (identity hashing; instances
live with their type).
instance Hash_Nat: Hash Nat
  hash n = n

The enumeration of natural numbers (Data.Enum): codes are the
values; `pred 0` and `to-enum` of a negative code are `None`
(instances live with their type).
instance Enum_Nat: Enum Nat
  succ n = nat-add n 1
  pred n = checked-sub n 1
  to-enum n = if n < 0 then None else Some (nat-from-int n)
  from-enum n = nat-to-int n

---------------------------------------------------------------------
Machine-checked Nat semiring and monus laws (erased at runtime).
---------------------------------------------------------------------

proof nat-add-comm: (a: Nat) -> (b: Nat) -> a + b == b + a
nat-add-comm a b = by ring

proof nat-add-assoc: (a: Nat) -> (b: Nat) -> (c: Nat) -> (a + b) + c == a + (b + c)
nat-add-assoc a b c = by ring

#[simplify]
proof nat-add-zero-left: (a: Nat) -> 0 + a == a
nat-add-zero-left a = by ring

#[simp]
proof nat-add-zero-right: (a: Nat) -> a + 0 == a
nat-add-zero-right a = by ring

proof nat-mul-comm: (a: Nat) -> (b: Nat) -> a * b == b * a
nat-mul-comm a b = by ring

proof nat-mul-assoc: (a: Nat) -> (b: Nat) -> (c: Nat) -> (a * b) * c == a * (b * c)
nat-mul-assoc a b c = by ring

#[simplify]
proof nat-mul-one-left: (a: Nat) -> 1 * a == a
nat-mul-one-left a = by ring

#[simp]
proof nat-mul-one-right: (a: Nat) -> a * 1 == a
nat-mul-one-right a = by ring

#[simplify]
proof nat-mul-zero-left: (a: Nat) -> 0 * a == 0
nat-mul-zero-left a = by ring

#[simplify]
proof nat-mul-zero-right: (a: Nat) -> a * 0 == 0
nat-mul-zero-right a = by ring

proof nat-mul-distrib: (a: Nat) -> (b: Nat) -> (c: Nat) -> a * (b + c) == a * b + a * c
nat-mul-distrib a b c = by ring

#[simplify]
proof nat-zero-le: (a: Nat) -> 0 <= a
nat-zero-le a = by simplify

#[simplify]
proof nat-succ-pos: (a: Nat) -> 0 < a + 1
nat-succ-pos a = by simplify

#[simplify]
proof nat-succ-ne-zero: (a: Nat) -> a + 1 /= 0
nat-succ-ne-zero a = by simplify

</details>

<details class="doc-synopsis"><summary>Synopsis (31 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#v-checked-div">checked-div</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-div</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)))</code></li><li><a class="syn-name" href="#v-checked-nat-from-i64">checked-nat-from-i64</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-nat-from-i64</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>))</code></li><li><a class="syn-name" href="#v-checked-nat-to-i64">checked-nat-to-i64</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-nat-to-i64</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))</code></li><li><a class="syn-name" href="#v-checked-rem">checked-rem</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-rem</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)))</code></li><li><a class="syn-name" href="#v-checked-sub">checked-sub</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-sub</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)))</code></li><li><a class="syn-name" href="#v-nat-add">nat-add</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">nat-add</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code></li><li><a class="syn-name" href="#v-nat-add-assoc">nat-add-assoc</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">nat-add-assoc</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">b</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">c</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">a</span> + <span class="tok-variable">b</span> + <span class="tok-variable">c</span> == (<span class="tok-variable">a</span> + (<span class="tok-variable">b</span> + <span class="tok-variable">c</span>))</code></li><li><a class="syn-name" href="#v-nat-add-comm">nat-add-comm</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">nat-add-comm</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">b</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">a</span> + <span class="tok-variable">b</span> == (<span class="tok-variable">b</span> + <span class="tok-variable">a</span>)</code></li><li><a class="syn-name" href="#v-nat-add-zero-left">nat-add-zero-left</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">nat-add-zero-left</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> 0 + <span class="tok-variable">a</span> == <span class="tok-variable">a</span></code></li><li><a class="syn-name" href="#v-nat-add-zero-right">nat-add-zero-right</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">nat-add-zero-right</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">a</span> + 0 == <span class="tok-variable">a</span></code></li><li><a class="syn-name" href="#v-nat-cmp">nat-cmp</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">nat-cmp</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code></li><li><a class="syn-name" href="#v-nat-div">nat-div</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">nat-div</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> { r: Nat | NonZero r } <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code></li><li><a class="syn-name" href="#v-nat-from-i64">nat-from-i64</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">nat-from-i64</strong> :: 0 &lt;= <span class="tok-variable">arg0</span> <span class="tok-operator">=&gt;</span> <span class="tok-variable">arg0</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> <span class="tok-operator">-&gt;</span> { r: Nat | r == arg0 }</code></li><li><a class="syn-name" href="#v-nat-from-int">nat-from-int</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">nat-from-int</strong> :: 0 &lt;= <span class="tok-variable">arg0</span> <span class="tok-operator">=&gt;</span> <span class="tok-variable">arg0</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> { r: Nat | r == arg0 }</code></li><li><a class="syn-name" href="#v-nat-mul">nat-mul</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">nat-mul</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code></li><li><a class="syn-name" href="#v-nat-mul-assoc">nat-mul-assoc</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">nat-mul-assoc</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">b</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">c</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">a</span> * <span class="tok-variable">b</span> * <span class="tok-variable">c</span> == (<span class="tok-variable">a</span> * (<span class="tok-variable">b</span> * <span class="tok-variable">c</span>))</code></li><li><a class="syn-name" href="#v-nat-mul-comm">nat-mul-comm</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">nat-mul-comm</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">b</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">a</span> * <span class="tok-variable">b</span> == (<span class="tok-variable">b</span> * <span class="tok-variable">a</span>)</code></li><li><a class="syn-name" href="#v-nat-mul-distrib">nat-mul-distrib</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">nat-mul-distrib</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">b</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">c</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">a</span> * (<span class="tok-variable">b</span> + <span class="tok-variable">c</span>) == (<span class="tok-variable">a</span> * <span class="tok-variable">b</span> + (<span class="tok-variable">a</span> * <span class="tok-variable">c</span>))</code></li><li><a class="syn-name" href="#v-nat-mul-one-left">nat-mul-one-left</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">nat-mul-one-left</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> 1 * <span class="tok-variable">a</span> == <span class="tok-variable">a</span></code></li><li><a class="syn-name" href="#v-nat-mul-one-right">nat-mul-one-right</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">nat-mul-one-right</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">a</span> * 1 == <span class="tok-variable">a</span></code></li><li><a class="syn-name" href="#v-nat-mul-zero-left">nat-mul-zero-left</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">nat-mul-zero-left</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> 0 * <span class="tok-variable">a</span> == 0</code></li><li><a class="syn-name" href="#v-nat-mul-zero-right">nat-mul-zero-right</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">nat-mul-zero-right</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">a</span> * 0 == 0</code></li><li><a class="syn-name" href="#v-nat-rem">nat-rem</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">nat-rem</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">a1</span> : { r: Nat | NonZero r } <span class="tok-operator">-&gt;</span> { r: Nat | r &lt; a1 }</code></li><li><a class="syn-name" href="#v-nat-sub">nat-sub</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">nat-sub</strong> :: <span class="tok-variable">arg1</span> &lt;= <span class="tok-variable">arg0</span> <span class="tok-operator">=&gt;</span> <span class="tok-variable">arg0</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">arg1</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code></li><li><a class="syn-name" href="#v-nat-succ-ne-zero">nat-succ-ne-zero</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">nat-succ-ne-zero</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">a</span> + 1 /= 0</code></li><li><a class="syn-name" href="#v-nat-succ-pos">nat-succ-pos</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">nat-succ-pos</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> 0 &lt; (<span class="tok-variable">a</span> + 1)</code></li><li><a class="syn-name" href="#v-nat-to-i64">nat-to-i64</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">nat-to-i64</strong> :: <span class="tok-variable">arg0</span> &lt;= 9223372036854775807 <span class="tok-operator">=&gt;</span> <span class="tok-variable">arg0</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> { r: I64 | r == arg0 }</code></li><li><a class="syn-name" href="#v-nat-to-int">nat-to-int</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">nat-to-int</strong> :: <span class="tok-variable">n</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> { cinch-result: Int | cinch-result == n }</code></li><li><a class="syn-name" href="#v-nat-zero-le">nat-zero-le</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">nat-zero-le</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> 0 &lt;= <span class="tok-variable">a</span></code></li><li><a class="syn-name" href="#v-saturating-sub">saturating-sub</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-sub</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code></li><li><a class="syn-name" href="#v-saturating-sub-bounded">saturating-sub-bounded</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-sub-bounded</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">b</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> { cinch-result: Nat | cinch-result &lt;= a }</code></li></ul>
</details>

# Values

<article class="doc-entry" id="v-checked-div">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-div</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)))</code><span class="doc-sig-links"><a href="#v-checked-div" title="Permalink">#</a><a href="/packages/stdlib/data/nat/source/#L64" title="View source at line 64">Source</a></span></div>
<div class="doc-body">

Division where a zero divisor is an ordinary input the caller
handles: `None` exactly when `d` is zero. The decision is the
divisor's evidence, so the division inside is the total one.

</div>
</article>

<article class="doc-entry" id="v-checked-nat-from-i64">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-nat-from-i64</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>))</code><span class="doc-sig-links"><a href="#v-checked-nat-from-i64" title="Permalink">#</a><a href="/packages/stdlib/data/nat/source/#L81" title="View source at line 81">Source</a></span></div>
<div class="doc-body">

The `I64` conversions where an out-of-range value is an ordinary
input: `None` exactly then.

</div>
</article>

<article class="doc-entry" id="v-checked-nat-to-i64">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-nat-to-i64</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))</code><span class="doc-sig-links"><a href="#v-checked-nat-to-i64" title="Permalink">#</a><a href="/packages/stdlib/data/nat/source/#L84" title="View source at line 84">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-rem">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-rem</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)))</code><span class="doc-sig-links"><a href="#v-checked-rem" title="Permalink">#</a><a href="/packages/stdlib/data/nat/source/#L69" title="View source at line 69">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-sub">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-sub</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)))</code><span class="doc-sig-links"><a href="#v-checked-sub" title="Permalink">#</a><a href="/packages/stdlib/data/nat/source/#L76" title="View source at line 76">Source</a></span></div>
<div class="doc-body">

Subtraction where `b > a` is an ordinary input the caller handles:
`None` exactly then. The test is the subtraction's evidence.

</div>
</article>

<article class="doc-entry" id="v-nat-add">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">nat-add</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code><span class="doc-sig-links"><a href="#v-nat-add" title="Permalink">#</a><a href="/packages/stdlib/data/nat/source/#L38" title="View source at line 38">Source</a></span></div>
<div class="doc-body">

The mathematical `Nat` and `Int` (primitive types specification,
section 1): boxed bignums, distinct from every machine scalar.

</div>
</article>

<article class="doc-entry" id="v-nat-add-assoc">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">nat-add-assoc</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">b</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">c</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">a</span> + <span class="tok-variable">b</span> + <span class="tok-variable">c</span> == (<span class="tok-variable">a</span> + (<span class="tok-variable">b</span> + <span class="tok-variable">c</span>))</code><span class="doc-sig-links"><a href="#v-nat-add-assoc" title="Permalink">#</a><a href="/packages/stdlib/data/nat/source/#L157" title="View source at line 157">Source</a></span></div>
</article>

<article class="doc-entry" id="v-nat-add-comm">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">nat-add-comm</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">b</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">a</span> + <span class="tok-variable">b</span> == (<span class="tok-variable">b</span> + <span class="tok-variable">a</span>)</code><span class="doc-sig-links"><a href="#v-nat-add-comm" title="Permalink">#</a><a href="/packages/stdlib/data/nat/source/#L154" title="View source at line 154">Source</a></span></div>
<div class="doc-body">

Machine-checked Nat semiring and monus laws (erased at runtime).

</div>
</article>

<article class="doc-entry" id="v-nat-add-zero-left">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">nat-add-zero-left</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> 0 + <span class="tok-variable">a</span> == <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#v-nat-add-zero-left" title="Permalink">#</a><a href="/packages/stdlib/data/nat/source/#L161" title="View source at line 161">Source</a></span></div>
</article>

<article class="doc-entry" id="v-nat-add-zero-right">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">nat-add-zero-right</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">a</span> + 0 == <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#v-nat-add-zero-right" title="Permalink">#</a><a href="/packages/stdlib/data/nat/source/#L165" title="View source at line 165">Source</a></span></div>
</article>

<article class="doc-entry" id="v-nat-cmp">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">nat-cmp</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code><span class="doc-sig-links"><a href="#v-nat-cmp" title="Permalink">#</a><a href="/packages/stdlib/data/nat/source/#L46" title="View source at line 46">Source</a></span></div>
</article>

<article class="doc-entry" id="v-nat-div">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">nat-div</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> { r: Nat | NonZero r } <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code><span class="doc-sig-links"><a href="#v-nat-div" title="Permalink">#</a><a href="/packages/stdlib/data/nat/source/#L42" title="View source at line 42">Source</a></span></div>
</article>

<article class="doc-entry" id="v-nat-from-i64">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">nat-from-i64</strong> :: 0 &lt;= <span class="tok-variable">arg0</span> <span class="tok-operator">=&gt;</span> <span class="tok-variable">arg0</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> <span class="tok-operator">-&gt;</span> { r: Nat | r == arg0 }</code><span class="doc-sig-links"><a href="#v-nat-from-i64" title="Permalink">#</a><a href="/packages/stdlib/data/nat/source/#L53" title="View source at line 53">Source</a></span></div>
<div class="doc-body">

The `I64` conversions keep the value (`n == x`), and each states
the range it needs: a negative `I64` is no `Nat`, and a `Nat` past
`2^63 - 1` is no `I64`. A conversion result (`u32-to-i64`), a mask
(`mask-i64 x 255`) or a guard supplies the evidence; where the
value may be out of range, `checked-nat-from-i64`/
`checked-nat-to-i64` answer `None`.

</div>
</article>

<article class="doc-entry" id="v-nat-from-int">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">nat-from-int</strong> :: 0 &lt;= <span class="tok-variable">arg0</span> <span class="tok-operator">=&gt;</span> <span class="tok-variable">arg0</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> { r: Nat | r == arg0 }</code><span class="doc-sig-links"><a href="#v-nat-from-int" title="Permalink">#</a><a href="/packages/stdlib/data/nat/source/#L59" title="View source at line 59">Source</a></span></div>
</article>

<article class="doc-entry" id="v-nat-mul">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">nat-mul</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code><span class="doc-sig-links"><a href="#v-nat-mul" title="Permalink">#</a><a href="/packages/stdlib/data/nat/source/#L41" title="View source at line 41">Source</a></span></div>
</article>

<article class="doc-entry" id="v-nat-mul-assoc">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">nat-mul-assoc</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">b</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">c</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">a</span> * <span class="tok-variable">b</span> * <span class="tok-variable">c</span> == (<span class="tok-variable">a</span> * (<span class="tok-variable">b</span> * <span class="tok-variable">c</span>))</code><span class="doc-sig-links"><a href="#v-nat-mul-assoc" title="Permalink">#</a><a href="/packages/stdlib/data/nat/source/#L171" title="View source at line 171">Source</a></span></div>
</article>

<article class="doc-entry" id="v-nat-mul-comm">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">nat-mul-comm</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">b</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">a</span> * <span class="tok-variable">b</span> == (<span class="tok-variable">b</span> * <span class="tok-variable">a</span>)</code><span class="doc-sig-links"><a href="#v-nat-mul-comm" title="Permalink">#</a><a href="/packages/stdlib/data/nat/source/#L168" title="View source at line 168">Source</a></span></div>
</article>

<article class="doc-entry" id="v-nat-mul-distrib">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">nat-mul-distrib</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">b</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">c</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">a</span> * (<span class="tok-variable">b</span> + <span class="tok-variable">c</span>) == (<span class="tok-variable">a</span> * <span class="tok-variable">b</span> + (<span class="tok-variable">a</span> * <span class="tok-variable">c</span>))</code><span class="doc-sig-links"><a href="#v-nat-mul-distrib" title="Permalink">#</a><a href="/packages/stdlib/data/nat/source/#L190" title="View source at line 190">Source</a></span></div>
</article>

<article class="doc-entry" id="v-nat-mul-one-left">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">nat-mul-one-left</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> 1 * <span class="tok-variable">a</span> == <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#v-nat-mul-one-left" title="Permalink">#</a><a href="/packages/stdlib/data/nat/source/#L175" title="View source at line 175">Source</a></span></div>
</article>

<article class="doc-entry" id="v-nat-mul-one-right">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">nat-mul-one-right</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">a</span> * 1 == <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#v-nat-mul-one-right" title="Permalink">#</a><a href="/packages/stdlib/data/nat/source/#L179" title="View source at line 179">Source</a></span></div>
</article>

<article class="doc-entry" id="v-nat-mul-zero-left">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">nat-mul-zero-left</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> 0 * <span class="tok-variable">a</span> == 0</code><span class="doc-sig-links"><a href="#v-nat-mul-zero-left" title="Permalink">#</a><a href="/packages/stdlib/data/nat/source/#L183" title="View source at line 183">Source</a></span></div>
</article>

<article class="doc-entry" id="v-nat-mul-zero-right">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">nat-mul-zero-right</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">a</span> * 0 == 0</code><span class="doc-sig-links"><a href="#v-nat-mul-zero-right" title="Permalink">#</a><a href="/packages/stdlib/data/nat/source/#L187" title="View source at line 187">Source</a></span></div>
</article>

<article class="doc-entry" id="v-nat-rem">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">nat-rem</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">a1</span> : { r: Nat | NonZero r } <span class="tok-operator">-&gt;</span> { r: Nat | r &lt; a1 }</code><span class="doc-sig-links"><a href="#v-nat-rem" title="Permalink">#</a><a href="/packages/stdlib/data/nat/source/#L45" title="View source at line 45">Source</a></span></div>
<div class="doc-body">

The remainder is below the divisor (`r < d`, a fact about each
call's result: `let r = nat-rem v 256` knows `r < 256`).

</div>
</article>

<article class="doc-entry" id="v-nat-sub">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">nat-sub</strong> :: <span class="tok-variable">arg1</span> &lt;= <span class="tok-variable">arg0</span> <span class="tok-operator">=&gt;</span> <span class="tok-variable">arg0</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">arg1</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code><span class="doc-sig-links"><a href="#v-nat-sub" title="Permalink">#</a><a href="/packages/stdlib/data/nat/source/#L40" title="View source at line 40">Source</a></span></div>
<div class="doc-body">

The exact difference: the caller proves it is a `Nat`.

</div>
</article>

<article class="doc-entry" id="v-nat-succ-ne-zero">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">nat-succ-ne-zero</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">a</span> + 1 /= 0</code><span class="doc-sig-links"><a href="#v-nat-succ-ne-zero" title="Permalink">#</a><a href="/packages/stdlib/data/nat/source/#L202" title="View source at line 202">Source</a></span></div>
</article>

<article class="doc-entry" id="v-nat-succ-pos">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">nat-succ-pos</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> 0 &lt; (<span class="tok-variable">a</span> + 1)</code><span class="doc-sig-links"><a href="#v-nat-succ-pos" title="Permalink">#</a><a href="/packages/stdlib/data/nat/source/#L198" title="View source at line 198">Source</a></span></div>
</article>

<article class="doc-entry" id="v-nat-to-i64">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">nat-to-i64</strong> :: <span class="tok-variable">arg0</span> &lt;= 9223372036854775807 <span class="tok-operator">=&gt;</span> <span class="tok-variable">arg0</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> { r: I64 | r == arg0 }</code><span class="doc-sig-links"><a href="#v-nat-to-i64" title="Permalink">#</a><a href="/packages/stdlib/data/nat/source/#L54" title="View source at line 54">Source</a></span></div>
</article>

<article class="doc-entry" id="v-nat-to-int">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">nat-to-int</strong> :: <span class="tok-variable">n</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> { cinch-result: Int | cinch-result == n }</code><span class="doc-sig-links"><a href="#v-nat-to-int" title="Permalink">#</a><a href="/packages/stdlib/data/nat/source/#L58" title="View source at line 58">Source</a></span></div>
<div class="doc-body">

The `Int` conversions: every `Nat` is an `Int`, and a non-negative
`Int` is a `Nat`, both keeping the value (no `I64` in between, so a
value of any size converts).

</div>
</article>

<article class="doc-entry" id="v-nat-zero-le">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">nat-zero-le</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> 0 &lt;= <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#v-nat-zero-le" title="Permalink">#</a><a href="/packages/stdlib/data/nat/source/#L194" title="View source at line 194">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-sub">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-sub</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code><span class="doc-sig-links"><a href="#v-saturating-sub" title="Permalink">#</a><a href="/packages/stdlib/data/nat/source/#L112" title="View source at line 112">Source</a></span></div>
<div class="doc-body">

Truncated subtraction ("monus", Rust's `saturating_sub`): `a - b`
when `b <= a`, else `0`.

</div>
</article>

<article class="doc-entry" id="v-saturating-sub-bounded">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-sub-bounded</strong> :: <span class="tok-variable">a</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">b</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> { cinch-result: Nat | cinch-result &lt;= a }</code><span class="doc-sig-links"><a href="#v-saturating-sub-bounded" title="Permalink">#</a><a href="/packages/stdlib/data/nat/source/#L116" title="View source at line 116">Source</a></span></div>
<div class="doc-body">

Refined variant carrying the machine-checked bound `r <= a`.

</div>
</article>

# Instances

Exported checked instances declared in this module. For law checking, see [rewrites and optimization](../reference/12-rewrites-and-optimization.md).

<ul class="doc-module-instances">
<li id="i-Add_Nat"><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Add" title="Add">Add</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code> <span class="doc-inst-meta">Implicit · <code>data/nat.Add_Nat</code></span></li>
<li id="i-Div_Nat"><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Div" title="Div">Div</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code> <span class="doc-inst-meta">Implicit · <code>data/nat.Div_Nat</code></span></li>
<li id="i-Enum_Nat"><code>data/enum.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/enum/#c-Enum" title="Enum">Enum</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code> <span class="doc-inst-meta">Implicit · <code>data/nat.Enum_Nat</code></span><div class="doc-child-prose">The enumeration of natural numbers (Data.Enum): codes are the values; pred 0 and to-enum of a negative code are None (instances live with their type).</div></li>
<li id="i-Eq_Nat"><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code> <span class="doc-inst-meta">Implicit · <code>data/nat.Eq_Nat</code></span></li>
<li id="i-Hash_Nat"><code>data/hash.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash/#c-Hash" title="Hash">Hash</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code> <span class="doc-inst-meta">Implicit · <code>data/nat.Hash_Nat</code></span><div class="doc-child-prose">A Nat is its own bucket digest (identity hashing; instances live with their type).</div></li>
<li id="i-Mul_Nat"><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Mul" title="Mul">Mul</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code> <span class="doc-inst-meta">Implicit · <code>data/nat.Mul_Nat</code></span></li>
<li id="i-Ord_Nat"><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code> <span class="doc-inst-meta">Implicit · <code>data/nat.Ord_Nat</code></span></li>
<li id="i-Rem_Nat"><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Rem" title="Rem">Rem</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code> <span class="doc-inst-meta">Implicit · <code>data/nat.Rem_Nat</code></span></li>
<li id="i-Semiring_Nat"><code>algebra/semiring.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semiring/#c-Semiring" title="Semiring">Semiring</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code> <span class="doc-inst-meta">Implicit · <code>data/nat.Semiring_Nat</code></span><div class="doc-child-prose">The semiring of natural numbers: addition and multiplication with their identities (see the header; instances live with their type).</div></li>
<li id="i-Sub_Nat"><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Sub" title="Sub">Sub</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code> <span class="doc-inst-meta">Implicit · <code>data/nat.Sub_Nat</code></span><div class="doc-child-prose">- at Nat is the exact difference, so this instance states the precondition over the method's arguments: every direct x - y discharges y &lt;= x (a numeral pair decides it, a branch fact or Dec evidence supplies it).</div></li>
</ul>
