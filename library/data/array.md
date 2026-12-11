# data/array

Immutable contiguous arrays with optional failed reads, updates, slices, and ranges, plus list conversions.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import data/array</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/data/array/source/">View source</a><a href="/packages/search/?q=%2Bdata/array">Search module</a><a href="/reference-sources/data/array.cinch" download="data/array.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [algebra/arithmetic](algebra/arithmetic.md), [algebra/monoid](algebra/monoid.md), [algebra/semigroup](algebra/semigroup.md), [category/foldable](category/foldable.md), [category/functor](category/functor.md), [data/bool](data/bool.md), [data/from-list](data/from-list.md), [data/int](data/int.md), [data/list](data/list.md), [data/nat](data/nat.md), [data/option](data/option.md), [relation/eq](relation/eq.md), [relation/ord](relation/ord.md).

<details class="doc-notes"><summary>Module notes</summary>

Immutable contiguous arrays with proved-terminating combinators and
full standard class instances (`Eq`, `Ord`, `Semigroup`, `Monoid`,
`Functor`, `Foldable`, `FromList`). Failed reads/updates/ranges return `None`.

import data/bool
import data/option
import data/from-list
import data/list (List, Nil, Cons)
import data/nat
import data/int
import relation/eq
import relation/ord
import algebra/arithmetic
import algebra/semigroup
import algebra/monoid
import category/functor
import category/foldable

export array-empty, array-singleton, array-is-empty
export array-from-list, array-replicate, array-length, array-get
export array-set, array-slice, array-append, array-tabulate, array-to-list
export array-map, array-foldl, array-foldr, array-all, array-any, array-find

foreign import ccall "cinch.runtime.arrayFromList" array-from-list: forall a. List a -> Array a
foreign import ccall "cinch.runtime.arrayReplicate" array-replicate: forall a. Nat -> a -> Array a
foreign import ccall "cinch.runtime.arrayLen" array-length: forall a. Array a -> Nat
foreign import ccall "cinch.runtime.arrayGet" array-get: forall a. Array a -> Nat -> Option a
foreign import ccall "cinch.runtime.arraySet" array-set: forall a. Array a -> Nat -> a -> Option (Array a)
foreign import ccall "cinch.runtime.arraySlice" array-slice: forall a. Array a -> Nat -> Nat -> Option (Array a)
foreign import ccall "cinch.runtime.arrayAppend" array-append: forall a. Array a -> Array a -> Array a

| The empty array (`0` elements).
array-empty: forall a. Array a
array-empty = array-from-list Nil

| A one-element array containing `x`.
array-singleton: forall a. a -> Array a
array-singleton x = array-from-list (Cons x Nil)

| True when `a` has `0` elements.
array-is-empty: forall a. Array a -> Bool
array-is-empty a = array-length a == 0

#[decreases(n - i)]
tabulate-from: forall a. Nat -> Nat -> (Nat -> a) -> List a
tabulate-from i n f =
  if i < n then Cons (f i) (tabulate-from (i + 1) n f) else Nil

array-tabulate: forall a. Nat -> (Nat -> a) -> Array a
array-tabulate n f = array-from-list (tabulate-from 0 n f)

#[decreases(n - i)]
list-from-bounded: forall a. Array a -> Nat -> Nat -> List a
list-from-bounded a i n =
  if i < n then
    case array-get a i of
      None -> Nil
      Some x -> Cons x (list-from-bounded a (i + 1) n)
  else Nil

array-to-list: forall a. Array a -> List a
array-to-list a = list-from-bounded a 0 (array-length a)

| Map `f` over every element of `a`, producing a new contiguous `Array b` of equal length.
array-map: forall a b. (a -> b) -> Array a -> Array b
array-map f a = array-from-list (map-from-bounded f a 0 (array-length a))

#[decreases(n - i)]
map-from-bounded: forall a b. (a -> b) -> Array a -> Nat -> Nat -> List b
map-from-bounded f a i n =
  if i < n then
    case array-get a i of
      None -> Nil
      Some x -> Cons (f x) (map-from-bounded f a (i + 1) n)
  else Nil

| Left-to-right strict fold over `a`.
array-foldl: forall a b. (b -> a -> b) -> b -> Array a -> b
array-foldl f z a = foldl-from-bounded f z a 0 (array-length a)

#[decreases(n - i)]
foldl-from-bounded: forall a b. (b -> a -> b) -> b -> Array a -> Nat -> Nat -> b
foldl-from-bounded f acc a i n =
  if i < n then
    case array-get a i of
      None -> acc
      Some x -> foldl-from-bounded f (f acc x) a (i + 1) n
  else acc

| Right-to-left fold over `a`.
array-foldr: forall a b. (a -> b -> b) -> b -> Array a -> b
array-foldr f z a = foldr-from-bounded f z a 0 (array-length a)

#[decreases(n - i)]
foldr-from-bounded: forall a b. (a -> b -> b) -> b -> Array a -> Nat -> Nat -> b
foldr-from-bounded f z a i n =
  if i < n then
    case array-get a i of
      None -> z
      Some x -> f x (foldr-from-bounded f z a (i + 1) n)
  else z

| True when every element of `a` satisfies `p`.
array-all: forall a. (a -> Bool) -> Array a -> Bool
array-all p a = all-from-bounded p a 0 (array-length a)

#[decreases(n - i)]
all-from-bounded: forall a. (a -> Bool) -> Array a -> Nat -> Nat -> Bool
all-from-bounded p a i n =
  if i < n then
    case array-get a i of
      None -> True
      Some x -> if p x then all-from-bounded p a (i + 1) n else False
  else True

| True when at least one element of `a` satisfies `p`.
array-any: forall a. (a -> Bool) -> Array a -> Bool
array-any p a = any-from-bounded p a 0 (array-length a)

#[decreases(n - i)]
any-from-bounded: forall a. (a -> Bool) -> Array a -> Nat -> Nat -> Bool
any-from-bounded p a i n =
  if i < n then
    case array-get a i of
      None -> False
      Some x -> if p x then True else any-from-bounded p a (i + 1) n
  else False

| Return the first element of `a` satisfying `p`, or `None`.
array-find: forall a. (a -> Bool) -> Array a -> Option a
array-find p a = find-from-bounded p a 0 (array-length a)

#[decreases(n - i)]
find-from-bounded: forall a. (a -> Bool) -> Array a -> Nat -> Nat -> Option a
find-from-bounded p a i n =
  if i < n then
    case array-get a i of
      None -> None
      Some x -> if p x then Some x else find-from-bounded p a (i + 1) n
  else None

#[decreases(n - i)]
eq-array-from: forall a. (ea: Eq a) => Array a -> Array a -> Nat -> Nat -> Bool
eq-array-from xs ys i n =
  if i < n then
    case array-get xs i of
      None -> False
      Some x -> case array-get ys i of
        None -> False
        Some y -> if x == y then eq-array-from xs ys (i + 1) n else False
  else True

same-array: forall a. (ea: Eq a) => Array a -> Array a -> Bool
same-array xs ys =
  let nx = array-length xs in
  if nx == array-length ys then eq-array-from xs ys 0 nx else False

#[decreases(lim - i)]
lt-array-from: forall a. (ea: Eq a, oa: Ord a) => Array a -> Array a -> Nat -> Nat -> Nat -> Nat -> Bool
lt-array-from xs ys i lim nx ny =
  if i < lim then
    case array-get xs i of
      None -> nx < ny
      Some x -> case array-get ys i of
        None -> False
        Some y -> if x < y then True else if x == y then lt-array-from xs ys (i + 1) lim nx ny else False
  else nx < ny

lt-array: forall a. (ea: Eq a, oa: Ord a) => Array a -> Array a -> Bool
lt-array xs ys =
  let
    nx = array-length xs
    ny = array-length ys
    lim = if nx <= ny then nx else ny
  in lt-array-from xs ys 0 lim nx ny

instance FromList_Array a: FromList (Array a) a
  from-list xs = array-from-list xs

instance Eq_Array a: (ea: Eq a) => Eq (Array a)
  (==) xs ys = same-array xs ys
  (/=) xs ys = if same-array xs ys then False else True

instance Ord_Array a: (ea: Eq a, oa: Ord a) => Ord (Array a)
  (<) xs ys = lt-array xs ys
  (<=) xs ys = if lt-array ys xs then False else True
  (>) xs ys = lt-array ys xs
  (>=) xs ys = if lt-array xs ys then False else True

instance Semigroup_Array a: Semigroup (Array a)
  (<>) xs ys = array-append xs ys

instance Monoid_Array a: Monoid (Array a)
  mempty = array-empty

instance Functor_Array: Functor Array
  map f xs = array-map f xs
  (<$>) f xs = array-map f xs

instance Foldable_Array: Foldable Array
  foldr f z xs = array-foldr f z xs
  foldl f z xs = array-foldl f z xs
  to-list xs = array-to-list xs
  null xs = array-is-empty xs
  length xs = nat-to-int (array-length xs)

</details>

<details class="doc-synopsis" open><summary>Synopsis (18 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#v-array-all">array-all</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">array-all</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code></li><li><a class="syn-name" href="#v-array-any">array-any</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">array-any</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code></li><li><a class="syn-name" href="#v-array-append">array-append</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">array-append</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a)))</code></li><li><a class="syn-name" href="#v-array-empty">array-empty</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">array-empty</strong> :: forall (a: <span class="tok-constructor">Type</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a)</code></li><li><a class="syn-name" href="#v-array-find">array-find</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">array-find</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)))</code></li><li><a class="syn-name" href="#v-array-foldl">array-foldl</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">array-foldl</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((b -&gt; (a -&gt; b)) -&gt; (b -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; b)))</code></li><li><a class="syn-name" href="#v-array-foldr">array-foldr</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">array-foldr</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((a -&gt; (b -&gt; b)) -&gt; (b -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; b)))</code></li><li><a class="syn-name" href="#v-array-from-list">array-from-list</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">array-from-list</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a))</code></li><li><a class="syn-name" href="#v-array-get">array-get</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">array-get</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)))</code></li><li><a class="syn-name" href="#v-array-is-empty">array-is-empty</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">array-is-empty</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)</code></li><li><a class="syn-name" href="#v-array-length">array-length</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">array-length</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)</code></li><li><a class="syn-name" href="#v-array-map">array-map</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">array-map</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((a -&gt; b) -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> b)))</code></li><li><a class="syn-name" href="#v-array-replicate">array-replicate</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">array-replicate</strong> :: forall (a: <span class="tok-constructor">Type</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (a -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a)))</code></li><li><a class="syn-name" href="#v-array-set">array-set</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">array-set</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (a -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a)))))</code></li><li><a class="syn-name" href="#v-array-singleton">array-singleton</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">array-singleton</strong> :: forall (a: <span class="tok-constructor">Type</span>). (a -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a))</code></li><li><a class="syn-name" href="#v-array-slice">array-slice</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">array-slice</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a)))))</code></li><li><a class="syn-name" href="#v-array-tabulate">array-tabulate</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">array-tabulate</strong> :: forall (a: <span class="tok-constructor">Type</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; a) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a)))</code></li><li><a class="syn-name" href="#v-array-to-list">array-to-list</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">array-to-list</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a))</code></li></ul>
</details>

# Values

<article class="doc-entry" id="v-array-all">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">array-all</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code><span class="doc-sig-links"><a href="#v-array-all" title="Permalink">#</a><a href="/packages/stdlib/data/array/source/#L104" title="View source at line 104">Source</a></span></div>
<div class="doc-body">

True when every element of `a` satisfies `p`.

</div>
</article>

<article class="doc-entry" id="v-array-any">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">array-any</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>))</code><span class="doc-sig-links"><a href="#v-array-any" title="Permalink">#</a><a href="/packages/stdlib/data/array/source/#L117" title="View source at line 117">Source</a></span></div>
<div class="doc-body">

True when at least one element of `a` satisfies `p`.

</div>
</article>

<article class="doc-entry" id="v-array-append">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">array-append</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a)))</code><span class="doc-sig-links"><a href="#v-array-append" title="Permalink">#</a><a href="/packages/stdlib/data/array/source/#L30" title="View source at line 30">Source</a></span></div>
</article>

<article class="doc-entry" id="v-array-empty">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">array-empty</strong> :: forall (a: <span class="tok-constructor">Type</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a)</code><span class="doc-sig-links"><a href="#v-array-empty" title="Permalink">#</a><a href="/packages/stdlib/data/array/source/#L33" title="View source at line 33">Source</a></span></div>
<div class="doc-body">

The empty array (`0` elements).

</div>
</article>

<article class="doc-entry" id="v-array-find">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">array-find</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)))</code><span class="doc-sig-links"><a href="#v-array-find" title="Permalink">#</a><a href="/packages/stdlib/data/array/source/#L130" title="View source at line 130">Source</a></span></div>
<div class="doc-body">

Return the first element of `a` satisfying `p`, or `None`.

</div>
</article>

<article class="doc-entry" id="v-array-foldl">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">array-foldl</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((b -&gt; (a -&gt; b)) -&gt; (b -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; b)))</code><span class="doc-sig-links"><a href="#v-array-foldl" title="Permalink">#</a><a href="/packages/stdlib/data/array/source/#L78" title="View source at line 78">Source</a></span></div>
<div class="doc-body">

Left-to-right strict fold over `a`.

</div>
</article>

<article class="doc-entry" id="v-array-foldr">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">array-foldr</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((a -&gt; (b -&gt; b)) -&gt; (b -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; b)))</code><span class="doc-sig-links"><a href="#v-array-foldr" title="Permalink">#</a><a href="/packages/stdlib/data/array/source/#L91" title="View source at line 91">Source</a></span></div>
<div class="doc-body">

Right-to-left fold over `a`.

</div>
</article>

<article class="doc-entry" id="v-array-from-list">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">array-from-list</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a))</code><span class="doc-sig-links"><a href="#v-array-from-list" title="Permalink">#</a><a href="/packages/stdlib/data/array/source/#L24" title="View source at line 24">Source</a></span></div>
</article>

<article class="doc-entry" id="v-array-get">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">array-get</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)))</code><span class="doc-sig-links"><a href="#v-array-get" title="Permalink">#</a><a href="/packages/stdlib/data/array/source/#L27" title="View source at line 27">Source</a></span></div>
</article>

<article class="doc-entry" id="v-array-is-empty">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">array-is-empty</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)</code><span class="doc-sig-links"><a href="#v-array-is-empty" title="Permalink">#</a><a href="/packages/stdlib/data/array/source/#L41" title="View source at line 41">Source</a></span></div>
<div class="doc-body">

True when `a` has `0` elements.

</div>
</article>

<article class="doc-entry" id="v-array-length">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">array-length</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)</code><span class="doc-sig-links"><a href="#v-array-length" title="Permalink">#</a><a href="/packages/stdlib/data/array/source/#L26" title="View source at line 26">Source</a></span></div>
</article>

<article class="doc-entry" id="v-array-map">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">array-map</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((a -&gt; b) -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> b)))</code><span class="doc-sig-links"><a href="#v-array-map" title="Permalink">#</a><a href="/packages/stdlib/data/array/source/#L65" title="View source at line 65">Source</a></span></div>
<div class="doc-body">

Map `f` over every element of `a`, producing a new contiguous `Array b` of equal length.

</div>
</article>

<article class="doc-entry" id="v-array-replicate">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">array-replicate</strong> :: forall (a: <span class="tok-constructor">Type</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (a -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a)))</code><span class="doc-sig-links"><a href="#v-array-replicate" title="Permalink">#</a><a href="/packages/stdlib/data/array/source/#L25" title="View source at line 25">Source</a></span></div>
</article>

<article class="doc-entry" id="v-array-set">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">array-set</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (a -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a)))))</code><span class="doc-sig-links"><a href="#v-array-set" title="Permalink">#</a><a href="/packages/stdlib/data/array/source/#L28" title="View source at line 28">Source</a></span></div>
</article>

<article class="doc-entry" id="v-array-singleton">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">array-singleton</strong> :: forall (a: <span class="tok-constructor">Type</span>). (a -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a))</code><span class="doc-sig-links"><a href="#v-array-singleton" title="Permalink">#</a><a href="/packages/stdlib/data/array/source/#L37" title="View source at line 37">Source</a></span></div>
<div class="doc-body">

A one-element array containing `x`.

</div>
</article>

<article class="doc-entry" id="v-array-slice">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">array-slice</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a)))))</code><span class="doc-sig-links"><a href="#v-array-slice" title="Permalink">#</a><a href="/packages/stdlib/data/array/source/#L29" title="View source at line 29">Source</a></span></div>
</article>

<article class="doc-entry" id="v-array-tabulate">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">array-tabulate</strong> :: forall (a: <span class="tok-constructor">Type</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; a) -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a)))</code><span class="doc-sig-links"><a href="#v-array-tabulate" title="Permalink">#</a><a href="/packages/stdlib/data/array/source/#L49" title="View source at line 49">Source</a></span></div>
</article>

<article class="doc-entry" id="v-array-to-list">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">array-to-list</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a))</code><span class="doc-sig-links"><a href="#v-array-to-list" title="Permalink">#</a><a href="/packages/stdlib/data/array/source/#L61" title="View source at line 61">Source</a></span></div>
</article>

# Instances

Exported checked instances declared in this module. For law checking, see [rewrites and optimization](../reference/12-rewrites-and-optimization.md).

<ul class="doc-module-instances">
<li id="i-Eq_Array"><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a)</code> <span class="doc-inst-meta">Implicit · <code>data/array.Eq_Array</code></span></li>
<li id="i-Foldable_Array"><code>category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a></code> <span class="doc-inst-meta">Implicit · <code>data/array.Foldable_Array</code></span></li>
<li id="i-FromList_Array"><code>data/from-list.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/from-list/#c-FromList" title="FromList">FromList</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a) a</code> <span class="doc-inst-meta">Implicit · <code>data/array.FromList_Array</code></span></li>
<li id="i-Functor_Array"><code>category/functor.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/functor/#c-Functor" title="Functor">Functor</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a></code> <span class="doc-inst-meta">Implicit · <code>data/array.Functor_Array</code></span></li>
<li id="i-Monoid_Array"><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a)</code> <span class="doc-inst-meta">Implicit · <code>data/array.Monoid_Array</code></span></li>
<li id="i-Ord_Array"><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a)</code> <span class="doc-inst-meta">Implicit · <code>data/array.Ord_Array</code></span></li>
<li id="i-Semigroup_Array"><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/array/" title="Array">Array</a> a)</code> <span class="doc-inst-meta">Implicit · <code>data/array.Semigroup_Array</code></span></li>
</ul>
