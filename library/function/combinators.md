# function/combinators

Small reusable function operations such as identity, composition, argument manipulation, and application.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import function/combinators</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/function/combinators/source/">View source</a><a href="/packages/search/?q=%2Bfunction/combinators">Search module</a><a href="/reference-sources/function/combinators.cinch" download="function/combinators.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [algebra/arithmetic](algebra/arithmetic.md), [relation/eq](relation/eq.md).

<details class="doc-notes"><summary>Module notes</summary>

Function.Combinators: combinators over plain functions.

Module scheme (design/base-library.md): `Function.*` is the kind of
combinators over plain functions. The pair projections (`fst`,
`snd`, `swap`, `curry`, `uncurry`) live here too: a tuple is a
language-level type with no home module of its own, and these are
function-level projections over a pair, the same kind of value as
the combinators around them, not list operations.

import relation/eq
import algebra/arithmetic

export identity, const, compose, flip, on, apply-to, apply-n-times, both, (|>), ($)
export fst, snd, swap, curry, uncurry


infixl 1 |>
infixr 0 $

identity: forall a. a -> a
identity x = x

const: forall a b. a -> b -> a
const x y = x

`compose h g` applies `g` then `h` (the functor composition law's
named composition: a law equation states total function
applications, never a lambda; primitive operations and inline
target IR specification section 5).
compose: forall a b c. (b -> c) -> (a -> b) -> a -> c
compose h g x = h (g x)

`flip f` swaps `f`'s two arguments, so `flip (-) x y` is `y - x`
and `flip const x y` is `y` (`Data.Function.flip`).
flip: forall a b c. (a -> b -> c) -> b -> a -> c
flip f x y = f y x

`on g k` compares two values through `k`'s projections: `on (<)
fst` is the comparator on first components (the `Data.Function.on`
combinator, prefix here since the surface declares no `on`
fixity).
on: forall a b c. (b -> b -> c) -> (a -> b) -> a -> a -> c
on g k x y = g (k x) (k y)

Reverse application: `apply-to x f` is `f x` (the `Data.Function.(&)`
pipe), also exported as the left-associative pipeline operator `(|>)`.
apply-to: forall a b. a -> (a -> b) -> b
apply-to x f = f x

| Forward pipeline operator: `x |> f` applies `f` to `x`.
(|>): forall a b. a -> (a -> b) -> b
(|>) x f = f x

| Right-associative low-precedence application operator: `($) f x` is `f x`.
($): forall a b ef. (a -> [..ef] b) -> a -> [..ef] b
($) f x = f x

`apply-n-times n f x` applies `f` to `x` `n` times: `f (f x)` at
`n` = 2 and `x` at `n` = 0. The count is a `Nat`, so the base case
is the zero test and the step decrements (the same `Nat` walk as
`Data.List`'s `take`).
apply-n-times: forall a. Nat -> (a -> a) -> a -> a
apply-n-times n f x = case n == 0 of
  True -> x
  False -> apply-n-times (n - 1) f (f x)

`both f g x` is the pair of both projections of `x` (the fan-out
combinator, the `(&&&)` shape without the arrow machinery).
both: forall a b c. (a -> b) -> (a -> c) -> a -> (b, c)
both f g x = (f x, g x)

fst: forall a b. (a, b) -> a
fst p = case p of
  (a, b) -> a

snd: forall a b. (a, b) -> b
snd p = case p of
  (a, b) -> b

swap: forall a b. (a, b) -> (b, a)
swap p = case p of
  (a, b) -> (b, a)

curry: forall a b c. ((a, b) -> c) -> a -> b -> c
curry f x y = f (x, y)

uncurry: forall a b c. (a -> b -> c) -> (a, b) -> c
uncurry f p = case p of
  (a, b) -> f a b

</details>

<details class="doc-synopsis" open><summary>Synopsis (15 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#v-op-24">$</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">$</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (ef: <span class="tok-constructor">Row</span>). ((a -&gt; [..ef] b) -&gt; (a -&gt; [..ef] b))</code></li><li><a class="syn-name" href="#v-apply-n-times">apply-n-times</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">apply-n-times</strong> :: forall (a: <span class="tok-constructor">Type</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; ((a -&gt; a) -&gt; (a -&gt; a)))</code></li><li><a class="syn-name" href="#v-apply-to">apply-to</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">apply-to</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). (a -&gt; ((a -&gt; b) -&gt; b))</code></li><li><a class="syn-name" href="#v-both">both</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">both</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (c: <span class="tok-constructor">Type</span>). ((a -&gt; b) -&gt; ((a -&gt; c) -&gt; (a -&gt; (b, c))))</code></li><li><a class="syn-name" href="#v-compose">compose</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">compose</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (c: <span class="tok-constructor">Type</span>). ((b -&gt; c) -&gt; ((a -&gt; b) -&gt; (a -&gt; c)))</code></li><li><a class="syn-name" href="#v-const">const</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">const</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). (a -&gt; (b -&gt; a))</code></li><li><a class="syn-name" href="#v-curry">curry</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">curry</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (c: <span class="tok-constructor">Type</span>). (((a, b) -&gt; c) -&gt; (a -&gt; (b -&gt; c)))</code></li><li><a class="syn-name" href="#v-flip">flip</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">flip</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (c: <span class="tok-constructor">Type</span>). ((a -&gt; (b -&gt; c)) -&gt; (b -&gt; (a -&gt; c)))</code></li><li><a class="syn-name" href="#v-fst">fst</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">fst</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((a, b) -&gt; a)</code></li><li><a class="syn-name" href="#v-identity">identity</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">identity</strong> :: forall (a: <span class="tok-constructor">Type</span>). (a -&gt; a)</code></li><li><a class="syn-name" href="#v-on">on</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">on</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (c: <span class="tok-constructor">Type</span>). ((b -&gt; (b -&gt; c)) -&gt; ((a -&gt; b) -&gt; (a -&gt; (a -&gt; c))))</code></li><li><a class="syn-name" href="#v-snd">snd</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">snd</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((a, b) -&gt; b)</code></li><li><a class="syn-name" href="#v-swap">swap</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">swap</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((a, b) -&gt; (b, a))</code></li><li><a class="syn-name" href="#v-uncurry">uncurry</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">uncurry</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (c: <span class="tok-constructor">Type</span>). ((a -&gt; (b -&gt; c)) -&gt; ((a, b) -&gt; c))</code></li><li><a class="syn-name" href="#v-op-7c3e">|&gt;</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">|&gt;</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). (a -&gt; ((a -&gt; b) -&gt; b))</code></li></ul>
</details>

# Values

<article class="doc-entry" id="v-op-24">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">$</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (ef: <span class="tok-constructor">Row</span>). ((a -&gt; [..ef] b) -&gt; (a -&gt; [..ef] b))</code><span class="doc-sig-links"><a href="#v-op-24" title="Permalink">#</a><a href="/packages/stdlib/function/combinators/source/#L55" title="View source at line 55">Source</a></span></div>
<div class="doc-body">

Right-associative low-precedence application operator: `($) f x` is `f x`.

</div>
</article>

<article class="doc-entry" id="v-apply-n-times">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">apply-n-times</strong> :: forall (a: <span class="tok-constructor">Type</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; ((a -&gt; a) -&gt; (a -&gt; a)))</code><span class="doc-sig-links"><a href="#v-apply-n-times" title="Permalink">#</a><a href="/packages/stdlib/function/combinators/source/#L62" title="View source at line 62">Source</a></span></div>
<div class="doc-body">

`apply-n-times n f x` applies `f` to `x` `n` times: `f (f x)` at
`n` = 2 and `x` at `n` = 0. The count is a `Nat`, so the base case
is the zero test and the step decrements (the same `Nat` walk as
`Data.List`'s `take`).

</div>
</article>

<article class="doc-entry" id="v-apply-to">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">apply-to</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). (a -&gt; ((a -&gt; b) -&gt; b))</code><span class="doc-sig-links"><a href="#v-apply-to" title="Permalink">#</a><a href="/packages/stdlib/function/combinators/source/#L47" title="View source at line 47">Source</a></span></div>
<div class="doc-body">

Reverse application: `apply-to x f` is `f x` (the `Data.Function.(&)`
pipe), also exported as the left-associative pipeline operator `(|>)`.

</div>
</article>

<article class="doc-entry" id="v-both">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">both</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (c: <span class="tok-constructor">Type</span>). ((a -&gt; b) -&gt; ((a -&gt; c) -&gt; (a -&gt; (b, c))))</code><span class="doc-sig-links"><a href="#v-both" title="Permalink">#</a><a href="/packages/stdlib/function/combinators/source/#L69" title="View source at line 69">Source</a></span></div>
<div class="doc-body">

`both f g x` is the pair of both projections of `x` (the fan-out
combinator, the `(&&&)` shape without the arrow machinery).

</div>
</article>

<article class="doc-entry" id="v-compose">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">compose</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (c: <span class="tok-constructor">Type</span>). ((b -&gt; c) -&gt; ((a -&gt; b) -&gt; (a -&gt; c)))</code><span class="doc-sig-links"><a href="#v-compose" title="Permalink">#</a><a href="/packages/stdlib/function/combinators/source/#L30" title="View source at line 30">Source</a></span></div>
<div class="doc-body">

`compose h g` applies `g` then `h` (the functor composition law's
named composition: a law equation states total function
applications, never a lambda; primitive operations and inline
target IR specification section 5).

</div>
</article>

<article class="doc-entry" id="v-const">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">const</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). (a -&gt; (b -&gt; a))</code><span class="doc-sig-links"><a href="#v-const" title="Permalink">#</a><a href="/packages/stdlib/function/combinators/source/#L23" title="View source at line 23">Source</a></span></div>
</article>

<article class="doc-entry" id="v-curry">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">curry</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (c: <span class="tok-constructor">Type</span>). (((a, b) -&gt; c) -&gt; (a -&gt; (b -&gt; c)))</code><span class="doc-sig-links"><a href="#v-curry" title="Permalink">#</a><a href="/packages/stdlib/function/combinators/source/#L84" title="View source at line 84">Source</a></span></div>
</article>

<article class="doc-entry" id="v-flip">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">flip</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (c: <span class="tok-constructor">Type</span>). ((a -&gt; (b -&gt; c)) -&gt; (b -&gt; (a -&gt; c)))</code><span class="doc-sig-links"><a href="#v-flip" title="Permalink">#</a><a href="/packages/stdlib/function/combinators/source/#L35" title="View source at line 35">Source</a></span></div>
<div class="doc-body">

`flip f` swaps `f`'s two arguments, so `flip (-) x y` is `y - x`
and `flip const x y` is `y` (`Data.Function.flip`).

</div>
</article>

<article class="doc-entry" id="v-fst">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">fst</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((a, b) -&gt; a)</code><span class="doc-sig-links"><a href="#v-fst" title="Permalink">#</a><a href="/packages/stdlib/function/combinators/source/#L72" title="View source at line 72">Source</a></span></div>
</article>

<article class="doc-entry" id="v-identity">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">identity</strong> :: forall (a: <span class="tok-constructor">Type</span>). (a -&gt; a)</code><span class="doc-sig-links"><a href="#v-identity" title="Permalink">#</a><a href="/packages/stdlib/function/combinators/source/#L20" title="View source at line 20">Source</a></span></div>
</article>

<article class="doc-entry" id="v-on">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">on</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (c: <span class="tok-constructor">Type</span>). ((b -&gt; (b -&gt; c)) -&gt; ((a -&gt; b) -&gt; (a -&gt; (a -&gt; c))))</code><span class="doc-sig-links"><a href="#v-on" title="Permalink">#</a><a href="/packages/stdlib/function/combinators/source/#L42" title="View source at line 42">Source</a></span></div>
<div class="doc-body">

`on g k` compares two values through `k`'s projections: `on (<)
fst` is the comparator on first components (the `Data.Function.on`
combinator, prefix here since the surface declares no `on`
fixity).

</div>
</article>

<article class="doc-entry" id="v-snd">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">snd</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((a, b) -&gt; b)</code><span class="doc-sig-links"><a href="#v-snd" title="Permalink">#</a><a href="/packages/stdlib/function/combinators/source/#L76" title="View source at line 76">Source</a></span></div>
</article>

<article class="doc-entry" id="v-swap">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">swap</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((a, b) -&gt; (b, a))</code><span class="doc-sig-links"><a href="#v-swap" title="Permalink">#</a><a href="/packages/stdlib/function/combinators/source/#L80" title="View source at line 80">Source</a></span></div>
</article>

<article class="doc-entry" id="v-uncurry">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">uncurry</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (c: <span class="tok-constructor">Type</span>). ((a -&gt; (b -&gt; c)) -&gt; ((a, b) -&gt; c))</code><span class="doc-sig-links"><a href="#v-uncurry" title="Permalink">#</a><a href="/packages/stdlib/function/combinators/source/#L87" title="View source at line 87">Source</a></span></div>
</article>

<article class="doc-entry" id="v-op-7c3e">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">|&gt;</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). (a -&gt; ((a -&gt; b) -&gt; b))</code><span class="doc-sig-links"><a href="#v-op-7c3e" title="Permalink">#</a><a href="/packages/stdlib/function/combinators/source/#L51" title="View source at line 51">Source</a></span></div>
<div class="doc-body">

Forward pipeline operator: `x |> f` applies `f` to `x`.

</div>
</article>

# Operator fixities

| Operator | Associativity | Precedence |
| --- | --- | --- |
| `$` | `infixr` | `0` |
| `\|>` | `infixl` | `1` |
