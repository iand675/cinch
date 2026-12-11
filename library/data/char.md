# data/char

Unicode scalar values and checked character/code conversions, with range information for safe use.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import data/char</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/data/char/source/">View source</a><a href="/packages/search/?q=%2Bdata/char">Search module</a><a href="/reference-sources/data/char.cinch" download="data/char.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [algebra/arithmetic](algebra/arithmetic.md), [data/hash](data/hash.md), [data/option](data/option.md), [prim/machine](prim/machine.md).

<details class="doc-notes"><summary>Module notes</summary>

Data.Char: Unicode scalar values.

`Char` is a core runtime type (primitive types specification
section 1): one scalar value. `u32-to-char` rejects values outside
the scalar range (surrogates and above 0x10FFFF) as `None`.

Module scheme (design/base-library.md): the type's home carries its
instance family (the parked-instance deviation of D159 is over).

import prim/machine (eq-u32, ne-u32, lt-u32, le-u32, gt-u32, ge-u32, wrapping-add-u32, wrapping-sub-u32, u32-to-i64, wrapping-i64-to-u32)
import data/option
import algebra/arithmetic
import data/hash

export char-to-u32, u32-to-char, eq-char, ne-char, lt-char, le-char, gt-char, ge-char
export char-code, char-from-code
export is-ascii-digit, digit-value, hex-digit-value, is-ascii-hex-digit
export is-ascii-alpha, is-ascii-alpha-numeric, is-ascii-space
export is-ascii-upper, is-ascii-lower, to-upper-ascii, to-lower-ascii


Primitive types specification, section 6: Char values are Unicode
scalar values, in code point order. `u32-to-char` rejects surrogates
and values above 0x10FFFF.
prim char-to-u32: (c: Char) -> { r: U32 | InRange 0 1114111 r && r == c }
  llvm {
    ret i32 %0
  } justify verify

prim raw-u32-to-char: U32 -> Char
  llvm {
    ret i32 %0
  } justify verify

u32-to-char: U32 -> Option Char
u32-to-char n =
  if le-u32 n 1114111 && (lt-u32 n 55296 || gt-u32 n 57343) then Some (raw-u32-to-char n) else None

eq-char: Char -> Char -> Bool
eq-char a b = eq-u32 (char-to-u32 a) (char-to-u32 b)

ne-char: Char -> Char -> Bool
ne-char a b = ne-u32 (char-to-u32 a) (char-to-u32 b)

lt-char: Char -> Char -> Bool
lt-char a b = lt-u32 (char-to-u32 a) (char-to-u32 b)

le-char: Char -> Char -> Bool
le-char a b = le-u32 (char-to-u32 a) (char-to-u32 b)

gt-char: Char -> Char -> Bool
gt-char a b = gt-u32 (char-to-u32 a) (char-to-u32 b)

ge-char: Char -> Char -> Bool
ge-char a b = ge-u32 (char-to-u32 a) (char-to-u32 b)

The scalar value as a `Nat`: the conversion the text and data
homes all spelled out by hand before this was its home. A scalar
value is at most 0x10FFFF, and the result says so.
char-code: Char -> InRange 0 1114111 Nat
char-code c = nat-from-i64 (u32-to-i64 (char-to-u32 c))

The inverse, partial exactly as `u32-to-char` is: a value outside
the scalar range (a surrogate, or above 0x10FFFF) is `None`. The
range test comes first, so a value past `U32` is `None` rather than
a wrapped scalar.
char-from-code: Nat -> Option Char
char-from-code n =
  if n <= 1114111 then u32-to-char (wrapping-i64-to-u32 (nat-to-i64 n)) else None

The ASCII digit and hex-digit test/value pairs. Every text and
data home that parses numeric text had written its own (under
`is-digit-char`, `digit-of`, `is-hex`, `hex-of`, ...), and this is
their one home. The names say ASCII because that is the whole
class they accept: there is no Unicode digit or decimal-digit
database here, and none is claimed.

is-ascii-digit: Char -> Bool
is-ascii-digit c =
  let n = char-to-u32 c in
  ge-u32 n 48 && le-u32 n 57

`Some 0..9` for the ASCII digits, `None` otherwise (the caller
has already decided what a non-digit means).
digit-value: Char -> Option Nat
digit-value c =
  let n = char-code c in
  if (n >= 48) && (n <= 57) then Some (n - 48) else None

`Some 0..15` for `0`-`9`, `a`-`f` and `A`-`F`; `None` otherwise.
hex-digit-value: Char -> Option Nat
hex-digit-value c =
  let n = char-code c in
  if (n >= 48) && (n <= 57) then Some (n - 48)
  else if (n >= 97) && (n <= 102) then Some (n - 87)
  else if (n >= 65) && (n <= 70) then Some (n - 55)
  else None

is-ascii-hex-digit: Char -> Bool
is-ascii-hex-digit c =
  let n = char-to-u32 c in
  (ge-u32 n 48 && le-u32 n 57) || (ge-u32 n 97 && le-u32 n 102) || (ge-u32 n 65 && le-u32 n 70)

The ASCII character classes and the ASCII case fold, the whole
families every text home had spelled out by hand before this was
their home (`is-alpha-char`/`is-upper-char` in Text.Lex,
`is-ws-char` in Text.Scan, `ascii-up`/`ascii-down` there and in
Effect.Http). The names say ASCII because that is the whole class
they accept: there is no Unicode letter, whitespace, case or
digit database in the UTF-8 layers, and none is claimed (the
Unicode scope statement in Text.Scan's header is the house
position). `is-ascii-digit` above follows the same rule.

A-Z is `65..90`, `a`-`z` is `97..122` in code point order.
is-ascii-upper: Char -> Bool
is-ascii-upper c =
  let n = char-to-u32 c in
  ge-u32 n 65 && le-u32 n 90

is-ascii-lower: Char -> Bool
is-ascii-lower c =
  let n = char-to-u32 c in
  ge-u32 n 97 && le-u32 n 122

is-ascii-alpha: Char -> Bool
is-ascii-alpha c = is-ascii-upper c || is-ascii-lower c

is-ascii-alpha-numeric: Char -> Bool
is-ascii-alpha-numeric c = is-ascii-alpha c || is-ascii-digit c

ASCII whitespace: space, tab, LF, VT, FF, CR (the ASCII subset of
base's `isSpace`; the other three controls are the whitespace
classes that exist outside ASCII).
is-ascii-space: Char -> Bool
is-ascii-space c =
  let n = char-to-u32 c in
  eq-u32 n 32 || (ge-u32 n 9 && le-u32 n 13)

The ASCII case fold. A scalar outside the affected range is
returned unchanged, which is the documented behaviour for every
non-ASCII scalar and every non-letter. `u32-to-char` cannot
fail on a code an upper/lower test just admitted, so the `None`
arm returns the input unchanged (never a magic placeholder).
to-upper-ascii: Char -> Char
to-upper-ascii c =
  let n = char-to-u32 c in
  if ge-u32 n 97 && le-u32 n 122 then
    (case u32-to-char (wrapping-sub-u32 n 32) of Some d -> d; None -> c)
  else c

to-lower-ascii: Char -> Char
to-lower-ascii c =
  let n = char-to-u32 c in
  if ge-u32 n 65 && le-u32 n 90 then
    (case u32-to-char (wrapping-add-u32 n 32) of Some d -> d; None -> c)
  else c

instance Eq_Char: Eq Char
  (==) x y = eq-char x y
  (/=) x y = ne-char x y

instance Ord_Char: Ord Char
  (<) x y = lt-char x y
  (<=) x y = le-char x y
  (>) x y = gt-char x y
  (>=) x y = ge-char x y

The scalar value is the digest (instances live with their type).
instance Hash_Char: Hash Char
  hash c = nat-from-i64 (u32-to-i64 (char-to-u32 c))

</details>

<details class="doc-synopsis"><summary>Synopsis (21 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#v-char-code">char-code</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">char-code</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> { r: Nat | (0 &lt;= r &amp;&amp; r &lt;= 1114111) }</code></li><li><a class="syn-name" href="#v-char-from-code">char-from-code</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">char-from-code</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a>))</code></li><li><a class="syn-name" href="#v-char-to-u32">char-to-u32</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">char-to-u32</strong> :: <span class="tok-variable">c</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> { cinch-result: U32 | ((0 &lt;= cinch-result &amp;&amp; cinch-result &lt;= 1114111) &amp;&amp; cinch-result == c) }</code></li><li><a class="syn-name" href="#v-digit-value">digit-value</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">digit-value</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>))</code></li><li><a class="syn-name" href="#v-eq-char">eq-char</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">eq-char</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-ge-char">ge-char</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">ge-char</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-gt-char">gt-char</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">gt-char</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-hex-digit-value">hex-digit-value</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hex-digit-value</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>))</code></li><li><a class="syn-name" href="#v-is-ascii-alpha">is-ascii-alpha</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">is-ascii-alpha</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-is-ascii-alpha-numeric">is-ascii-alpha-numeric</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">is-ascii-alpha-numeric</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-is-ascii-digit">is-ascii-digit</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">is-ascii-digit</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-is-ascii-hex-digit">is-ascii-hex-digit</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">is-ascii-hex-digit</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-is-ascii-lower">is-ascii-lower</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">is-ascii-lower</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-is-ascii-space">is-ascii-space</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">is-ascii-space</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-is-ascii-upper">is-ascii-upper</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">is-ascii-upper</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-le-char">le-char</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">le-char</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-lt-char">lt-char</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">lt-char</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-ne-char">ne-char</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">ne-char</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-to-lower-ascii">to-lower-ascii</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">to-lower-ascii</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a></code></li><li><a class="syn-name" href="#v-to-upper-ascii">to-upper-ascii</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">to-upper-ascii</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a></code></li><li><a class="syn-name" href="#v-u32-to-char">u32-to-char</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">u32-to-char</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a>))</code></li></ul>
</details>

# Values

<article class="doc-entry" id="v-char-code">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">char-code</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> { r: Nat | (0 &lt;= r &amp;&amp; r &lt;= 1114111) }</code><span class="doc-sig-links"><a href="#v-char-code" title="Permalink">#</a><a href="/packages/stdlib/data/char/source/#L60" title="View source at line 60">Source</a></span></div>
<div class="doc-body">

The scalar value as a `Nat`: the conversion the text and data
homes all spelled out by hand before this was its home. A scalar
value is at most 0x10FFFF, and the result says so.

</div>
</article>

<article class="doc-entry" id="v-char-from-code">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">char-from-code</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a>))</code><span class="doc-sig-links"><a href="#v-char-from-code" title="Permalink">#</a><a href="/packages/stdlib/data/char/source/#L67" title="View source at line 67">Source</a></span></div>
<div class="doc-body">

The inverse, partial exactly as `u32-to-char` is: a value outside
the scalar range (a surrogate, or above 0x10FFFF) is `None`. The
range test comes first, so a value past `U32` is `None` rather than
a wrapped scalar.

</div>
</article>

<article class="doc-entry" id="v-char-to-u32">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">char-to-u32</strong> :: <span class="tok-variable">c</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> { cinch-result: U32 | ((0 &lt;= cinch-result &amp;&amp; cinch-result &lt;= 1114111) &amp;&amp; cinch-result == c) }</code><span class="doc-sig-links"><a href="#v-char-to-u32" title="Permalink">#</a><a href="/packages/stdlib/data/char/source/#L25" title="View source at line 25">Source</a></span></div>
<div class="doc-body">

Primitive types specification, section 6: Char values are Unicode
scalar values, in code point order. `u32-to-char` rejects surrogates
and values above 0x10FFFF.

</div>
</article>

<article class="doc-entry" id="v-digit-value">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">digit-value</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>))</code><span class="doc-sig-links"><a href="#v-digit-value" title="Permalink">#</a><a href="/packages/stdlib/data/char/source/#L85" title="View source at line 85">Source</a></span></div>
<div class="doc-body">

`Some 0..9` for the ASCII digits, `None` otherwise (the caller
has already decided what a non-digit means).

</div>
</article>

<article class="doc-entry" id="v-eq-char">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">eq-char</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-eq-char" title="Permalink">#</a><a href="/packages/stdlib/data/char/source/#L39" title="View source at line 39">Source</a></span></div>
</article>

<article class="doc-entry" id="v-ge-char">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">ge-char</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-ge-char" title="Permalink">#</a><a href="/packages/stdlib/data/char/source/#L54" title="View source at line 54">Source</a></span></div>
</article>

<article class="doc-entry" id="v-gt-char">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">gt-char</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-gt-char" title="Permalink">#</a><a href="/packages/stdlib/data/char/source/#L51" title="View source at line 51">Source</a></span></div>
</article>

<article class="doc-entry" id="v-hex-digit-value">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hex-digit-value</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>))</code><span class="doc-sig-links"><a href="#v-hex-digit-value" title="Permalink">#</a><a href="/packages/stdlib/data/char/source/#L91" title="View source at line 91">Source</a></span></div>
<div class="doc-body">

`Some 0..15` for `0`-`9`, `a`-`f` and `A`-`F`; `None` otherwise.

</div>
</article>

<article class="doc-entry" id="v-is-ascii-alpha">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">is-ascii-alpha</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-is-ascii-alpha" title="Permalink">#</a><a href="/packages/stdlib/data/char/source/#L125" title="View source at line 125">Source</a></span></div>
</article>

<article class="doc-entry" id="v-is-ascii-alpha-numeric">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">is-ascii-alpha-numeric</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-is-ascii-alpha-numeric" title="Permalink">#</a><a href="/packages/stdlib/data/char/source/#L128" title="View source at line 128">Source</a></span></div>
</article>

<article class="doc-entry" id="v-is-ascii-digit">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">is-ascii-digit</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-is-ascii-digit" title="Permalink">#</a><a href="/packages/stdlib/data/char/source/#L78" title="View source at line 78">Source</a></span></div>
<div class="doc-body">

The ASCII digit and hex-digit test/value pairs. Every text and
data home that parses numeric text had written its own (under
`is-digit-char`, `digit-of`, `is-hex`, `hex-of`, ...), and this is
their one home. The names say ASCII because that is the whole
class they accept: there is no Unicode digit or decimal-digit
database here, and none is claimed.

</div>
</article>

<article class="doc-entry" id="v-is-ascii-hex-digit">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">is-ascii-hex-digit</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-is-ascii-hex-digit" title="Permalink">#</a><a href="/packages/stdlib/data/char/source/#L99" title="View source at line 99">Source</a></span></div>
</article>

<article class="doc-entry" id="v-is-ascii-lower">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">is-ascii-lower</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-is-ascii-lower" title="Permalink">#</a><a href="/packages/stdlib/data/char/source/#L120" title="View source at line 120">Source</a></span></div>
</article>

<article class="doc-entry" id="v-is-ascii-space">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">is-ascii-space</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-is-ascii-space" title="Permalink">#</a><a href="/packages/stdlib/data/char/source/#L134" title="View source at line 134">Source</a></span></div>
<div class="doc-body">

ASCII whitespace: space, tab, LF, VT, FF, CR (the ASCII subset of
base's `isSpace`; the other three controls are the whitespace
classes that exist outside ASCII).

</div>
</article>

<article class="doc-entry" id="v-is-ascii-upper">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">is-ascii-upper</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-is-ascii-upper" title="Permalink">#</a><a href="/packages/stdlib/data/char/source/#L115" title="View source at line 115">Source</a></span></div>
<div class="doc-body">

A-Z is `65..90`, `a`-`z` is `97..122` in code point order.

</div>
</article>

<article class="doc-entry" id="v-le-char">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">le-char</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-le-char" title="Permalink">#</a><a href="/packages/stdlib/data/char/source/#L48" title="View source at line 48">Source</a></span></div>
</article>

<article class="doc-entry" id="v-lt-char">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">lt-char</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-lt-char" title="Permalink">#</a><a href="/packages/stdlib/data/char/source/#L45" title="View source at line 45">Source</a></span></div>
</article>

<article class="doc-entry" id="v-ne-char">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">ne-char</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-ne-char" title="Permalink">#</a><a href="/packages/stdlib/data/char/source/#L42" title="View source at line 42">Source</a></span></div>
</article>

<article class="doc-entry" id="v-to-lower-ascii">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">to-lower-ascii</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a></code><span class="doc-sig-links"><a href="#v-to-lower-ascii" title="Permalink">#</a><a href="/packages/stdlib/data/char/source/#L151" title="View source at line 151">Source</a></span></div>
</article>

<article class="doc-entry" id="v-to-upper-ascii">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">to-upper-ascii</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a></code><span class="doc-sig-links"><a href="#v-to-upper-ascii" title="Permalink">#</a><a href="/packages/stdlib/data/char/source/#L144" title="View source at line 144">Source</a></span></div>
<div class="doc-body">

The ASCII case fold. A scalar outside the affected range is
returned unchanged, which is the documented behaviour for every
non-ASCII scalar and every non-letter. `u32-to-char` cannot
fail on a code an upper/lower test just admitted, so the `None`
arm returns the input unchanged (never a magic placeholder).

</div>
</article>

<article class="doc-entry" id="v-u32-to-char">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">u32-to-char</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a>))</code><span class="doc-sig-links"><a href="#v-u32-to-char" title="Permalink">#</a><a href="/packages/stdlib/data/char/source/#L35" title="View source at line 35">Source</a></span></div>
</article>

# Instances

Exported checked instances declared in this module. For law checking, see [rewrites and optimization](../reference/12-rewrites-and-optimization.md).

<ul class="doc-module-instances">
<li id="i-Eq_Char"><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a></code> <span class="doc-inst-meta">Implicit · <code>data/char.Eq_Char</code></span></li>
<li id="i-Hash_Char"><code>data/hash.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash/#c-Hash" title="Hash">Hash</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a></code> <span class="doc-inst-meta">Implicit · <code>data/char.Hash_Char</code></span><div class="doc-child-prose">The scalar value is the digest (instances live with their type).</div></li>
<li id="i-Ord_Char"><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/char/" title="Char">Char</a></code> <span class="doc-inst-meta">Implicit · <code>data/char.Ord_Char</code></span></li>
</ul>
