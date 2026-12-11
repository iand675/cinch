# data/result

Success and named failure values, error-aware transformations, partitioning, and sequencing instances.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import data/result</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/data/result/source/">View source</a><a href="/packages/search/?q=%2Bdata/result">Search module</a><a href="/reference-sources/data/result.cinch" download="data/result.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [category/applicative](category/applicative.md), [category/functor](category/functor.md), [category/monad](category/monad.md), [data/core](data/core.md), [effect/sequencing](effect/sequencing.md), [relation/eq](relation/eq.md), [relation/ord](relation/ord.md).

<details class="doc-notes"><summary>Module notes</summary>

Data.Result: a computation's outcome: `Err e` or `Ok x`.

Module scheme (design/base-library.md): the type's home carries its
instance family (the parked-instance deviation of D159 is over) and
its D22 sequencing provider instance (`ResultSequencing`: `do`
short-circuits on the first `Err`; the class lives in
Effect.Sequencing).

The shared types (`List`/`Option`/`Result` and their constructors)
come from `Data.Core`, their one declaration site, so the sibling
homes are not imported: a name imported from two homes is an
ambiguity error.
import data/core
import effect/sequencing (ResultSequencing)
import relation/eq
import relation/ord
import category/functor
import category/applicative
import category/monad

export Result, Err, Ok
export either, is-ok, is-err, map-result, map-err, from-result, partition-results, results, errors, result-to-option, option-to-result
export either-err, either-ok, from-result-err, from-result-ok, is-ok-ok


`Result`, `Err` and `Ok` are declared in `Data.Core` and re-exported
here (that module's header says why: this home consumes a `List` in
its signatures and is checked before `Data.List`, so one of the two
types has to be declared ahead of both).

---------------------------------------------------------------------
The combinators: `Data.Either`'s folds and conversions, as free
functions beside the class instances below. Every one of them is a
total function, and every one of them is a `case` over the two
constructors: no combinator re-wraps an untouched side, so a caller
can see which side it costs.
---------------------------------------------------------------------

The two-branch fold: `f` consumes an error, `g` a value. The error
branch leads, matching Haskell's `either` and this type's
constructor order (the error is the first argument everywhere,
including `Result e a` itself).
either: forall e a b. (e -> b) -> (a -> b) -> Result e a -> b
either f g r = case r of
  Err e -> f e
  Ok x -> g x

The branch tests: the tag read, no payload work, no constraint.
is-ok: forall e a. Result e a -> Bool
is-ok r = case r of
  Err _ -> False
  Ok _ -> True

is-err: forall e a. Result e a -> Bool
is-err r = case r of
  Err _ -> True
  Ok _ -> False

The value's own map, for a caller who has only the prelude: the
`Functor` method of the same name (`map` in Data.List's surface) is
reached through its constraint or with `import Category.Functor`.
The error side is untouched.
map-result: forall e a b. (a -> b) -> Result e a -> Result e b
map-result f r = case r of
  Err e -> Err e
  Ok x -> Ok (f x)

The error's map (`Data.Either`'s `first`, `mapLeft` in ML-family
spellings: it maps the LEFT type). The value side is untouched.
map-err: forall e f a. (e -> f) -> Result e a -> Result f a
map-err f r = case r of
  Err e -> Err (f e)
  Ok x -> Ok x

The value, or the default when there is an error
(`Data.Either.fromRight`); the default leads, like `from-option`'s.
from-result: forall e a. a -> Result e a -> a
from-result d r = case r of
  Err _ -> d
  Ok x -> x

The classic `partitionEithers`: every error and every value, each
side in the input order with its relative order preserved. One pass,
and the recursion happens once per element (the returned tuple is
taken apart by pattern, so neither side is walked twice).
partition-results: forall e a. List (Result e a) -> (List e, List a)
partition-results rs = case rs of
  Nil -> (Nil, Nil)
  Cons r rest -> case r of
    Err e -> case partition-results rest of
      (es, xs) -> (Cons e es, xs)
    Ok x -> case partition-results rest of
      (es, xs) -> (es, Cons x xs)

The value projection, the errors dropped (`Data.Either.rights`).
`partition-results` is the pair form; these two are the single-side
walks a caller reaches for when it wants one side only.
results: forall e a. List (Result e a) -> List a
results rs = case rs of
  Nil -> Nil
  Cons r rest -> case r of
    Err _ -> results rest
    Ok x -> Cons x (results rest)

The error projection, the values dropped (`Data.Either.lefts`).
errors: forall e a. List (Result e a) -> List e
errors rs = case rs of
  Nil -> Nil
  Cons r rest -> case r of
    Err e -> Cons e (errors rest)
    Ok _ -> errors rest

The value as an option, the error dropped. This is the projection a
caller reaches for in this repo because `Ok` is the success; the
error-side twin is `Data.Either`'s `hush` and is deliberately not
added (its name would have to be spelled for the error side, and no
caller has asked for it).
result-to-option: forall e a. Result e a -> Option a
result-to-option r = case r of
  Err _ -> None
  Ok x -> Some x

The option as a result, with the error value supplied for `None`
(`Data.Either.note`); the error leads, as everywhere in this module.
option-to-result: forall e a. e -> Option a -> Result e a
option-to-result e o = case o of
  None -> Err e
  Some x -> Ok x

instance SeqResult e: ResultSequencing e
  pure x = Ok x
  bind r k = case r of
    Err err -> Err err
    Ok x -> k x

The error side is untouched: `map f (Err e)` is `Err e` (moved
from Category.Functor at the prelude split).
instance Functor_Result e: Functor (Result e)
  map f r = case r of
    Err e -> Err e
    Ok x -> Ok (f x)
  (<$>) f r = map f r

`pure` is `Ok`; application propagates the FIRST `Err` (the left
operand's error wins), which is what makes `traverse` into `Result`
short-circuit on the first error in traversal order (moved from
Category.Applicative).
instance Applicative_Result e: Applicative (Result e)
  pure x = Ok x
  (<*>) rf rx = case rf of
    Err e -> Err e
    Ok f -> case rx of
      Err e -> Err e
      Ok x -> Ok (f x)
  lift-a2 f rx ry = (<*>) (map f rx) ry

The error case short-circuits: `Err e >>= k` is `Err e` (moved
from Category.Monad).
instance Monad_Result e: Monad (Result e)
  (>>=) r k = case r of
    Err e -> Err e
    Ok x -> k x
  join rr = case rr of
    Err e -> Err e
    Ok r -> r

instance Eq_Result e a: (ee: Eq e, ea: Eq a) => Eq (Result e a)
  (==) x y = case x of
    Err p -> case y of
      Err q -> p == q
      Ok _ -> False
    Ok a -> case y of
      Err _ -> False
      Ok b -> a == b
  (/=) x y = if x == y then False else True

instance Ord_Result e a: (ee: Eq e, oe: Ord e, oa: Ord a) => Ord (Result e a)
  (<) x y = case x of
    Err p -> case y of
      Err q -> p < q
      Ok _ -> True
    Ok a -> case y of
      Err _ -> False
      Ok b -> a < b
  (<=) x y = case x of
    Err p -> case y of
      Err q -> p <= q
      Ok _ -> True
    Ok a -> case y of
      Err _ -> False
      Ok b -> a <= b
  (>) x y = y < x
  (>=) x y = y <= x

---------------------------------------------------------------------
Machine-checked Result combinator laws (erased at runtime).
---------------------------------------------------------------------

#[simp]
proof either-err: forall e a b. (f: e -> b) -> (g: a -> b) -> (err: e) -> either f g (Err err) == f err
either-err f g err = refl

#[simp]
proof either-ok: forall e a b. (f: e -> b) -> (g: a -> b) -> (x: a) -> either f g (Ok x) == g x
either-ok f g x = refl

#[simp]
proof from-result-err: forall e a. (d: a) -> (err: e) -> from-result d (Err err) == d
from-result-err d err = refl

#[simplify]
proof from-result-ok: forall e a. (d: a) -> (err: e) -> (x: a) -> from-result d (option-to-result err (Some x)) == x
from-result-ok d err x = refl

#[simp]
proof is-ok-ok: forall e a. (err: e) -> (x: a) -> is-ok (option-to-result err (Some x)) == True
is-ok-ok err x = refl

</details>

<details class="doc-synopsis" open><summary>Synopsis (17 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-Result">Result</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Result</strong> <span class="tok-variable">e</span> <span class="tok-variable">a</span></code></li><li><a class="syn-name" href="#v-either">either</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">either</strong> :: forall (e: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((e -&gt; b) -&gt; ((a -&gt; b) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e a) -&gt; b)))</code></li><li><a class="syn-name" href="#v-either-err">either-err</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">either-err</strong> :: forall e a b. ((f: (e -&gt; b)) -&gt; ((g: (a -&gt; b)) -&gt; ((err: e) -&gt; (data/result.either @(e) @(a) @(b) f g (data/core.<span class="tok-constructor">Err</span> @(e) @(a) err)) == (f err))))</code></li><li><a class="syn-name" href="#v-either-ok">either-ok</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">either-ok</strong> :: forall e a b. ((f: (e -&gt; b)) -&gt; ((g: (a -&gt; b)) -&gt; ((x: a) -&gt; (data/result.either @(e) @(a) @(b) f g (data/core.<span class="tok-constructor">Ok</span> @(e) @(a) x)) == (g x))))</code></li><li><a class="syn-name" href="#v-errors">errors</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">errors</strong> :: forall (e: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e a)) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> e))</code></li><li><a class="syn-name" href="#v-from-result">from-result</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">from-result</strong> :: forall (e: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (a -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e a) -&gt; a))</code></li><li><a class="syn-name" href="#v-from-result-err">from-result-err</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">from-result-err</strong> :: forall e a. ((d: a) -&gt; ((err: e) -&gt; (data/result.from-result @(e) @(a) d (data/core.<span class="tok-constructor">Err</span> @(e) @(a) err)) == d))</code></li><li><a class="syn-name" href="#v-from-result-ok">from-result-ok</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">from-result-ok</strong> :: forall e a. ((d: a) -&gt; ((err: e) -&gt; ((x: a) -&gt; (data/result.from-result @(e) @(a) d (data/result.option-to-result @(e) @(a) err (data/core.<span class="tok-constructor">Some</span> @(a) x))) == x)))</code></li><li><a class="syn-name" href="#v-is-err">is-err</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">is-err</strong> :: forall (e: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)</code></li><li><a class="syn-name" href="#v-is-ok">is-ok</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">is-ok</strong> :: forall (e: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)</code></li><li><a class="syn-name" href="#v-is-ok-ok">is-ok-ok</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">is-ok-ok</strong> :: forall e a. ((err: e) -&gt; ((x: a) -&gt; (data/result.is-ok @(e) @(a) (data/result.option-to-result @(e) @(a) err (data/core.<span class="tok-constructor">Some</span> @(a) x))) == <span class="tok-constructor">True</span>))</code></li><li><a class="syn-name" href="#v-map-err">map-err</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">map-err</strong> :: forall (e: <span class="tok-constructor">Type</span>) (f: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). ((e -&gt; f) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> f a)))</code></li><li><a class="syn-name" href="#v-map-result">map-result</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">map-result</strong> :: forall (e: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((a -&gt; b) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e b)))</code></li><li><a class="syn-name" href="#v-option-to-result">option-to-result</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">option-to-result</strong> :: forall (e: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (e -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e a)))</code></li><li><a class="syn-name" href="#v-partition-results">partition-results</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">partition-results</strong> :: forall (e: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e a)) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> e), (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)))</code></li><li><a class="syn-name" href="#v-result-to-option">result-to-option</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">result-to-option</strong> :: forall (e: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a))</code></li><li><a class="syn-name" href="#v-results">results</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">results</strong> :: forall (e: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e a)) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a))</code></li></ul>
</details>

# Types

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

# Values

<article class="doc-entry" id="v-either">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">either</strong> :: forall (e: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((e -&gt; b) -&gt; ((a -&gt; b) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e a) -&gt; b)))</code><span class="doc-sig-links"><a href="#v-either" title="Permalink">#</a><a href="/packages/stdlib/data/result/source/#L43" title="View source at line 43">Source</a></span></div>
<div class="doc-body">

The two-branch fold: `f` consumes an error, `g` a value. The error
branch leads, matching Haskell's `either` and this type's
constructor order (the error is the first argument everywhere,
including `Result e a` itself).

</div>
</article>

<article class="doc-entry" id="v-either-err">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">either-err</strong> :: forall e a b. ((f: (e -&gt; b)) -&gt; ((g: (a -&gt; b)) -&gt; ((err: e) -&gt; (data/result.either @(e) @(a) @(b) f g (data/core.<span class="tok-constructor">Err</span> @(e) @(a) err)) == (f err))))</code><span class="doc-sig-links"><a href="#v-either-err" title="Permalink">#</a><a href="/packages/stdlib/data/result/source/#L200" title="View source at line 200">Source</a></span></div>
<div class="doc-body">

Machine-checked Result combinator laws (erased at runtime).

</div>
</article>

<article class="doc-entry" id="v-either-ok">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">either-ok</strong> :: forall e a b. ((f: (e -&gt; b)) -&gt; ((g: (a -&gt; b)) -&gt; ((x: a) -&gt; (data/result.either @(e) @(a) @(b) f g (data/core.<span class="tok-constructor">Ok</span> @(e) @(a) x)) == (g x))))</code><span class="doc-sig-links"><a href="#v-either-ok" title="Permalink">#</a><a href="/packages/stdlib/data/result/source/#L204" title="View source at line 204">Source</a></span></div>
</article>

<article class="doc-entry" id="v-errors">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">errors</strong> :: forall (e: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e a)) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> e))</code><span class="doc-sig-links"><a href="#v-errors" title="Permalink">#</a><a href="/packages/stdlib/data/result/source/#L106" title="View source at line 106">Source</a></span></div>
<div class="doc-body">

The error projection, the values dropped (`Data.Either.lefts`).

</div>
</article>

<article class="doc-entry" id="v-from-result">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">from-result</strong> :: forall (e: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (a -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e a) -&gt; a))</code><span class="doc-sig-links"><a href="#v-from-result" title="Permalink">#</a><a href="/packages/stdlib/data/result/source/#L77" title="View source at line 77">Source</a></span></div>
<div class="doc-body">

The value, or the default when there is an error
(`Data.Either.fromRight`); the default leads, like `from-option`'s.

</div>
</article>

<article class="doc-entry" id="v-from-result-err">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">from-result-err</strong> :: forall e a. ((d: a) -&gt; ((err: e) -&gt; (data/result.from-result @(e) @(a) d (data/core.<span class="tok-constructor">Err</span> @(e) @(a) err)) == d))</code><span class="doc-sig-links"><a href="#v-from-result-err" title="Permalink">#</a><a href="/packages/stdlib/data/result/source/#L208" title="View source at line 208">Source</a></span></div>
</article>

<article class="doc-entry" id="v-from-result-ok">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">from-result-ok</strong> :: forall e a. ((d: a) -&gt; ((err: e) -&gt; ((x: a) -&gt; (data/result.from-result @(e) @(a) d (data/result.option-to-result @(e) @(a) err (data/core.<span class="tok-constructor">Some</span> @(a) x))) == x)))</code><span class="doc-sig-links"><a href="#v-from-result-ok" title="Permalink">#</a><a href="/packages/stdlib/data/result/source/#L212" title="View source at line 212">Source</a></span></div>
</article>

<article class="doc-entry" id="v-is-err">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">is-err</strong> :: forall (e: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)</code><span class="doc-sig-links"><a href="#v-is-err" title="Permalink">#</a><a href="/packages/stdlib/data/result/source/#L54" title="View source at line 54">Source</a></span></div>
</article>

<article class="doc-entry" id="v-is-ok">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">is-ok</strong> :: forall (e: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)</code><span class="doc-sig-links"><a href="#v-is-ok" title="Permalink">#</a><a href="/packages/stdlib/data/result/source/#L49" title="View source at line 49">Source</a></span></div>
<div class="doc-body">

The branch tests: the tag read, no payload work, no constraint.

</div>
</article>

<article class="doc-entry" id="v-is-ok-ok">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">is-ok-ok</strong> :: forall e a. ((err: e) -&gt; ((x: a) -&gt; (data/result.is-ok @(e) @(a) (data/result.option-to-result @(e) @(a) err (data/core.<span class="tok-constructor">Some</span> @(a) x))) == <span class="tok-constructor">True</span>))</code><span class="doc-sig-links"><a href="#v-is-ok-ok" title="Permalink">#</a><a href="/packages/stdlib/data/result/source/#L216" title="View source at line 216">Source</a></span></div>
</article>

<article class="doc-entry" id="v-map-err">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">map-err</strong> :: forall (e: <span class="tok-constructor">Type</span>) (f: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). ((e -&gt; f) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> f a)))</code><span class="doc-sig-links"><a href="#v-map-err" title="Permalink">#</a><a href="/packages/stdlib/data/result/source/#L70" title="View source at line 70">Source</a></span></div>
<div class="doc-body">

The error's map (`Data.Either`'s `first`, `mapLeft` in ML-family
spellings: it maps the LEFT type). The value side is untouched.

</div>
</article>

<article class="doc-entry" id="v-map-result">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">map-result</strong> :: forall (e: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((a -&gt; b) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e b)))</code><span class="doc-sig-links"><a href="#v-map-result" title="Permalink">#</a><a href="/packages/stdlib/data/result/source/#L63" title="View source at line 63">Source</a></span></div>
<div class="doc-body">

The value's own map, for a caller who has only the prelude: the
`Functor` method of the same name (`map` in Data.List's surface) is
reached through its constraint or with `import Category.Functor`.
The error side is untouched.

</div>
</article>

<article class="doc-entry" id="v-option-to-result">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">option-to-result</strong> :: forall (e: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (e -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e a)))</code><span class="doc-sig-links"><a href="#v-option-to-result" title="Permalink">#</a><a href="/packages/stdlib/data/result/source/#L125" title="View source at line 125">Source</a></span></div>
<div class="doc-body">

The option as a result, with the error value supplied for `None`
(`Data.Either.note`); the error leads, as everywhere in this module.

</div>
</article>

<article class="doc-entry" id="v-partition-results">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">partition-results</strong> :: forall (e: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e a)) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> e), (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)))</code><span class="doc-sig-links"><a href="#v-partition-results" title="Permalink">#</a><a href="/packages/stdlib/data/result/source/#L86" title="View source at line 86">Source</a></span></div>
<div class="doc-body">

The classic `partitionEithers`: every error and every value, each
side in the input order with its relative order preserved. One pass,
and the recursion happens once per element (the returned tuple is
taken apart by pattern, so neither side is walked twice).

</div>
</article>

<article class="doc-entry" id="v-result-to-option">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">result-to-option</strong> :: forall (e: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a))</code><span class="doc-sig-links"><a href="#v-result-to-option" title="Permalink">#</a><a href="/packages/stdlib/data/result/source/#L118" title="View source at line 118">Source</a></span></div>
<div class="doc-body">

The value as an option, the error dropped. This is the projection a
caller reaches for in this repo because `Ok` is the success; the
error-side twin is `Data.Either`'s `hush` and is deliberately not
added (its name would have to be spelled for the error side, and no
caller has asked for it).

</div>
</article>

<article class="doc-entry" id="v-results">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">results</strong> :: forall (e: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e a)) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a))</code><span class="doc-sig-links"><a href="#v-results" title="Permalink">#</a><a href="/packages/stdlib/data/result/source/#L98" title="View source at line 98">Source</a></span></div>
<div class="doc-body">

The value projection, the errors dropped (`Data.Either.rights`).
`partition-results` is the pair form; these two are the single-side
walks a caller reaches for when it wants one side only.

</div>
</article>

# Instances

Exported checked instances declared in this module. For law checking, see [rewrites and optimization](../reference/12-rewrites-and-optimization.md).

<ul class="doc-module-instances">
<li id="i-Applicative_Result"><code>category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e)</code> <span class="doc-inst-meta">Implicit · <code>data/result.Applicative_Result</code></span><div class="doc-child-prose">pure is Ok; application propagates the FIRST Err (the left operand's error wins), which is what makes traverse into Result short-circuit on the first error in traversal order (moved from Category.Applicative).</div></li>
<li id="i-Eq_Result"><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e) a)</code> <span class="doc-inst-meta">Implicit · <code>data/result.Eq_Result</code></span></li>
<li id="i-Functor_Result"><code>category/functor.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/functor/#c-Functor" title="Functor">Functor</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e)</code> <span class="doc-inst-meta">Implicit · <code>data/result.Functor_Result</code></span><div class="doc-child-prose">The error side is untouched: map f (Err e) is Err e (moved from Category.Functor at the prelude split).</div></li>
<li id="i-Monad_Result"><code>category/monad.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/monad/#c-Monad" title="Monad">Monad</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e)</code> <span class="doc-inst-meta">Implicit · <code>data/result.Monad_Result</code></span><div class="doc-child-prose">The error case short-circuits: Err e &gt;&gt;= k is Err e (moved from Category.Monad).</div></li>
<li id="i-Ord_Result"><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e) a)</code> <span class="doc-inst-meta">Implicit · <code>data/result.Ord_Result</code></span></li>
<li id="i-SeqResult"><code>effect/sequencing.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/sequencing/#c-ResultSequencing" title="ResultSequencing">ResultSequencing</a> e</code> <span class="doc-inst-meta">Implicit · <code>data/result.SeqResult</code></span></li>
</ul>
