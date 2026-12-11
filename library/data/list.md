# data/list

Finite strict lists: construction, transformation, filtering, splitting, searching, folds, and collection instances.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import data/list</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/data/list/source/">View source</a><a href="/packages/search/?q=%2Bdata/list">Search module</a><a href="/reference-sources/data/list.cinch" download="data/list.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [algebra/arithmetic](algebra/arithmetic.md), [algebra/monoid](algebra/monoid.md), [algebra/semigroup](algebra/semigroup.md), [category/alternative](category/alternative.md), [category/applicative](category/applicative.md), [category/foldable](category/foldable.md), [category/functor](category/functor.md), [category/monad](category/monad.md), [category/traversable](category/traversable.md), [data/core](data/core.md), [data/from-list](data/from-list.md), [data/ordering](data/ordering.md), [relation/eq](relation/eq.md), [relation/ord](relation/ord.md).

<details class="doc-notes"><summary>Module notes</summary>

Data.List: the inductive list: `Nil` or `Cons x xs`.

Module scheme (design/base-library.md): the type's home carries its
instance family (the parked-instance deviation of D159 is over) and
its `FromList` instance (collection literals at `List` are the
identity). `append-list` is the list append the instance family
shares; it is deliberately not in the export list (the curated
surface spells append through `Semigroup`'s `<>`).

`map` here is the concrete list map (the prelude surface's `map`,
decision D106); the `Functor` class method of the same name is
reached through its constraint or an explicit `import
Category.Functor`, which shadows this one per the import shadowing
rule (decision D145).

The concrete `base` combinators live here beside the type: the four
partial projections, the pairing and splitting family, the searching
family, the bounded generators (`iterate`/`unfold`/`cycle` take their
bound as a parameter, because every list-producing walk in this
language must end), the scans and the element-seeded folds,
`transpose`, the stable merge sort, the run grouping, the joining
family, and `nub`/`subsequences`. The container-generic twins
(`sum`, `elem`, the folds with an element seed, ...) live in
`Category.Foldable`, which is reached with an explicit `import`; a
program that wants the list operation without a class constraint uses
the name here, which is the `map` situation over again.

`Data.List` reaches `Option`, `None` and `Some` through `Data.Core`
(which declares them), so it does not import `Data.Option` too: a
name imported from two homes is an ambiguity error, and the types
live in exactly one place now.
import data/core
import data/from-list
import data/ordering
import relation/eq
import relation/ord
import algebra/arithmetic
import algebra/semigroup
import algebra/monoid
import category/functor
import category/applicative
import category/monad
import category/alternative
import category/foldable
import category/traversable

export List, Nil, Cons, (:), map, foldr, length, sum-list
export reverse, take, drop, nth, replicate, list-length, is-empty
export head, tail, last, init
export zip, zip-with, unzip, split-at, span, break, partition
export find, find-index, elem-index, lookup
export iterate, unfold, cycle, scanl, scanr, fold-left1, fold-right1
export transpose, sort, sort-by, group-by
export intersperse, intercalate, nub, subsequences
export append-list, append-list-left-identity, append-list-right-identity, append-list-associative, join-lists-append
export is-empty-cons, append-list-cons, head-cons, tail-cons


`List`, `Nil` and `Cons` are declared in `Data.Core` and re-exported
here (that module's header says why: `Data.List` and `Data.Option`
name each other in signatures, so neither can be checked first).
This home carries the type's instance family and its operations.

infixr 5 :

(:): forall a. a -> List a -> List a
(:) x xs = Cons x xs

map: forall a b. (a -> b) -> List a -> List b
map f xs = case xs of
  Nil -> Nil
  Cons y ys -> Cons (f y) (map f ys)

foldr: forall a b. (a -> b -> b) -> b -> List a -> b
foldr f z xs = case xs of
  Nil -> z
  Cons y ys -> f y (foldr f z ys)

length: forall a. List a -> Int
length xs = case xs of
  Nil -> 0
  Cons y ys -> 1 + length ys

The same count as a `Nat`, for the indexing and sizing arithmetic
that works in `Nat` (`take`/`drop`/`nth` below, offsets, widths).
`length` stays `Int` because the prelude surface has always
returned `Int` there.
list-length: forall a. List a -> Nat
list-length xs = case xs of
  Nil -> 0
  Cons _ ys -> 1 + list-length ys

Reversal (the accumulator is the reverse built so far, so the walk
is linear; `reverse-into` is the private twin every accumulator
walk here shares).
reverse: forall a. List a -> List a
reverse xs = reverse-into xs Nil

reverse-into: forall a. List a -> List a -> List a
reverse-into xs acc = case xs of
  Nil -> acc
  Cons y ys -> reverse-into ys (Cons y acc)

The first `n` elements (fewer when the list is shorter).
take: forall a. Nat -> List a -> List a
take n xs = case n == 0 of
  True -> Nil
  False -> case xs of
    Nil -> Nil
    Cons y ys -> Cons y (take (n - 1) ys)

Everything but the first `n` elements.
drop: forall a. Nat -> List a -> List a
drop n xs = case n == 0 of
  True -> xs
  False -> case xs of
    Nil -> Nil
    Cons _ ys -> drop (n - 1) ys

The element at index `n` (`None` past the end).
nth: forall a. Nat -> List a -> Option a
nth n xs = case n == 0 of
  True -> case xs of
    Nil -> None
    Cons y _ -> Some y
  False -> case xs of
    Nil -> None
    Cons _ ys -> nth (n - 1) ys

`x` repeated `n` times.
replicate: forall a. Nat -> a -> List a
replicate n x = case n == 0 of
  True -> Nil
  False -> Cons x (replicate (n - 1) x)

is-empty: forall a. List a -> Bool
is-empty xs = case xs of
  Nil -> True
  Cons _ _ -> False

The partial projections of a list: the first element, everything
but the first, the last element, and everything but the last. Each
reports the empty list as `None` (the prelude's partiality
convention: a partial accessor returns `Option`, never a fault).
`head` is `nth 0` spelled for the reader.
head: forall a. List a -> Option a
head xs = case xs of
  Nil -> None
  Cons y _ -> Some y

tail: forall a. List a -> Option (List a)
tail xs = case xs of
  Nil -> None
  Cons _ ys -> Some ys

last: forall a. List a -> Option a
last xs = case xs of
  Nil -> None
  Cons y ys -> case ys of
    Nil -> Some y
    Cons _ _ -> last ys

init: forall a. List a -> Option (List a)
init xs = case xs of
  Nil -> None
  Cons _ ys -> case ys of
    Nil -> None
    Cons _ _ -> Some (init-into xs)

Private: the prefix up to the last element of a non-empty list.
init-into: forall a. List a -> List a
init-into xs = case xs of
  Nil -> Nil
  Cons y ys -> case ys of
    Nil -> Nil
    Cons _ _ -> Cons y (init-into ys)

Pairing, truncated at the shorter side (so a length mismatch
shortens the result, never faults).
zip: forall a b. List a -> List b -> List (a, b)
zip xs ys = case xs of
  Nil -> Nil
  Cons x xr -> case ys of
    Nil -> Nil
    Cons y yr -> Cons (x, y) (zip xr yr)

`zip` with the pair built by `f`, truncated the same way.
zip-with: forall a b c. (a -> b -> c) -> List a -> List b -> List c
zip-with f xs ys = case xs of
  Nil -> Nil
  Cons x xr -> case ys of
    Nil -> Nil
    Cons y yr -> Cons (f x y) (zip-with f xr yr)

The inverse of `zip`: the first components and the second
components, each in order.
unzip: forall a b. List (a, b) -> (List a, List b)
unzip ps = case ps of
  Nil -> (Nil, Nil)
  Cons p rest -> case p of
    (a, b) -> case unzip rest of
      (af, bf) -> (Cons a af, Cons b bf)

The first `n` elements and the rest; the split clamps at the end,
so `split-at n` of a shorter list is the whole list and `Nil`.
split-at: forall a. Nat -> List a -> (List a, List a)
split-at n xs = case n == 0 of
  True -> (Nil, xs)
  False -> case xs of
    Nil -> (Nil, Nil)
    Cons y ys -> case split-at (n - 1) ys of
      (a, b) -> (Cons y a, b)

The longest prefix whose elements satisfy `p`, and the rest.
span: forall a. (a -> Bool) -> List a -> (List a, List a)
span p xs = case xs of
  Nil -> (Nil, Nil)
  Cons y ys -> case p y of
    True -> case span p ys of
      (a, b) -> (Cons y a, b)
    False -> (Nil, xs)

The longest prefix whose elements do NOT satisfy `p`, and the rest.
Written out rather than spelled `span` of a negated predicate:
`not` lives in `Data.Bool`, which is checked after this module.
break: forall a. (a -> Bool) -> List a -> (List a, List a)
break p xs = case xs of
  Nil -> (Nil, Nil)
  Cons y ys -> case p y of
    True -> (Nil, xs)
    False -> case break p ys of
      (a, b) -> (Cons y a, b)

The elements that satisfy `p` and the ones that do not, each in
input order (so the two results interleave back into the input).
partition: forall a. (a -> Bool) -> List a -> (List a, List a)
partition p xs = case xs of
  Nil -> (Nil, Nil)
  Cons y ys -> case p y of
    True -> case partition p ys of
      (a, b) -> (Cons y a, b)
    False -> case partition p ys of
      (a, b) -> (a, Cons y b)

The first element `p` accepts (`None` when none does).
find: forall a. (a -> Bool) -> List a -> Option a
find p xs = case xs of
  Nil -> None
  Cons y ys -> case p y of
    True -> Some y
    False -> find p ys

The position of the first element `p` accepts (`None` when none
does). The position is a `Nat`: it counts from zero, so it cannot
be negative.
find-index: forall a. (a -> Bool) -> List a -> Option Nat
find-index p xs = find-index-from p 0 xs

Private: the search with the position reached so far.
find-index-from: forall a. (a -> Bool) -> Nat -> List a -> Option Nat
find-index-from p i xs = case xs of
  Nil -> None
  Cons y ys -> case p y of
    True -> Some i
    False -> find-index-from p (i + 1) ys

The position of the first element equal to `x` (`None` when
absent).
elem-index: forall a. (eq: Eq a) => a -> List a -> Option Nat
elem-index x xs = find-index (\y -> y == x) xs

The value paired with `key`: the first pair whose key matches wins,
so a repeated key keeps the earliest value (`None` when absent).
`lookup` is the association-list read `Data.Map`/`Data.HashMap`
build their trees over.
lookup: forall k v. (eq: Eq k) => k -> List (k, v) -> Option v
lookup key kvs = case kvs of
  Nil -> None
  Cons p ps -> case p of
    (k2, v) -> case key == k2 of
      True -> Some v
      False -> lookup key ps

The enumeration `x, f x, f (f x), ...` cut to `n` elements. The
bound is what keeps the walk total (`base`'s `iterate` is
infinite).
iterate: forall a. Nat -> (a -> a) -> a -> List a
iterate n f x = case n == 0 of
  True -> Nil
  False -> Cons x (iterate (n - 1) f (f x))

The unfolding: `f` either yields the next element together with the
next seed, or stops. `base` spells this `unfoldr`; the `r` suffix
is historical (the walk is not a right fold), so the name here is
the plain one.
`f` chooses the next seed, so no measure over `seed` exists: the walk
is admitted only with `#[diverges]` (surface syntax v2 section 7.7),
and a caller that needs totality must pass an `f` whose seeds are
bounded.
#[diverges]
unfold: forall a b. (b -> Option (a, b)) -> b -> List a
unfold f seed = case f seed of
  None -> Nil
  Some p -> case p of
    (x, next) -> Cons x (unfold f next)

The list repeated `n` times. `base`'s `cycle` on an empty list
never returns; here the empty list stays empty, because every
list-producing walk in this language must end.
cycle: forall a. Nat -> List a -> List a
cycle n xs = case n == 0 of
  True -> Nil
  False -> case xs of
    Nil -> Nil
    Cons _ _ -> append-list xs (cycle (n - 1) xs)

The successive reductions from the left, the seed first: `scanl f z
xs` has one element more than `xs` (`base`'s `scanl`).
scanl: forall a b. (b -> a -> b) -> b -> List a -> List b
scanl f z xs = case xs of
  Nil -> Cons z Nil
  Cons y ys -> Cons z (scanl f (f z y) ys)

The successive reductions from the right: the first element is the
whole fold and the seed is last (`base`'s `scanr`).
scanr: forall a b. (a -> b -> b) -> b -> List a -> List b
scanr f z xs = case scanr-fold f z xs of
  (total, rest) -> Cons total rest

Private: the right fold and its scans together, so the seed is
never recomputed and `scanr` needs no special case for the empty
list.
scanr-fold: forall a b. (a -> b -> b) -> b -> List a -> (b, List b)
scanr-fold f z xs = case xs of
  Nil -> (z, Nil)
  Cons y ys -> case scanr-fold f z ys of
    (q, qs) -> (f y q, Cons q qs)

The left fold seeded with the first element, so an empty list has
nothing to return (`None`; `base`'s `foldl1` faults).
fold-left1: forall a. (a -> a -> a) -> List a -> Option a
fold-left1 f xs = case xs of
  Nil -> None
  Cons y ys -> Some (fold-left1-walk f y ys)

Private: the left fold whose seed is already an element.
fold-left1-walk: forall a. (a -> a -> a) -> a -> List a -> a
fold-left1-walk f acc xs = case xs of
  Nil -> acc
  Cons y ys -> fold-left1-walk f (f acc y) ys

The right fold seeded with the first element (`None` on an empty
list).
fold-right1: forall a. (a -> a -> a) -> List a -> Option a
fold-right1 f xs = case xs of
  Nil -> None
  Cons y ys -> Some (fold-right1-walk f y ys)

Private: the right fold whose seed is already an element.
fold-right1-walk: forall a. (a -> a -> a) -> a -> List a -> a
fold-right1-walk f seed rest = case rest of
  Nil -> seed
  Cons y ys -> f seed (fold-right1-walk f y ys)

The transpose of a ragged list of lists: round k is the k-th
element of every row that still has one, so a short row contributes
nothing to the later rounds and the result has as many rows as the
longest input row (`base`'s `transpose`). A rectangular `Matrix`
record keeps its own row-level helper; this is the general list
operation.

Each round removes at least one element from the rows that remain, so
the walk terminates; the size-change analysis cannot yet relate a
helper's RESULT (`peel-column`'s `rest`) back to the argument it was
peeled from, so the definition carries the explicit marker the
bootstrap accepts (surface syntax v2 section 7.7).
#[diverges]
transpose: forall a. List (List a) -> List (List a)
transpose xss = case peel-column xss of
  None -> Nil
  Some p -> case p of
    (column, rest) -> Cons column (transpose rest)

Private: one column and what remains of the rows that still have an
element after it. Exhausted rows drop out, and `None` (every row
exhausted) is what ends `transpose`.
peel-column: forall a. List (List a) -> Option (List a, List (List a))
peel-column xss = case xss of
  Nil -> None
  Cons row rows -> case row of
    Nil -> peel-column rows
    Cons x xs -> case peel-column rows of
      None -> Some (Cons x Nil, Cons xs Nil)
      Some p -> case p of
        (column, rest) -> Some (Cons x column, Cons xs rest)

Merge sort under a three-way comparator. Stable: the left element
is kept unless the right one compares strictly before it, so equal
elements stay in their input order (`base`'s `sortBy`).
Both halves of `split-half` are strictly shorter, so the walk
terminates; as with `transpose`, the size-change analysis cannot
relate a helper's result back to its argument yet.
#[diverges]
sort-by: forall a. (a -> a -> Ordering) -> List a -> List a
sort-by cmp xs = case xs of
  Nil -> Nil
  Cons _ ys -> case ys of
    Nil -> xs
    Cons _ _ -> case split-half xs of
      (a, b) -> merge-by cmp (sort-by cmp a) (sort-by cmp b)

Private: the merge of two sorted runs. The right element wins only
when it compares strictly before the left one, which is what makes
the sort stable.
merge-by: forall a. (a -> a -> Ordering) -> List a -> List a -> List a
merge-by cmp xs ys = case xs of
  Nil -> ys
  Cons x xr -> case ys of
    Nil -> xs
    Cons y yr -> case cmp x y of
      GT -> Cons y (merge-by cmp xs yr)
      _ -> Cons x (merge-by cmp xr ys)

Private: the two contiguous halves, split at the midpoint. The
split has to be contiguous for the merge below to be stable (an
even/odd deal reorders equal elements across the halves); both
halves are non-empty for a list of two or more, the only shape the
sort splits.
split-half: forall a. List a -> (List a, List a)
split-half xs = split-at (list-length xs / 2) xs

The list in ascending order under `Ord` (a stable merge sort).
sort: forall a. (ord: Ord a) => List a -> List a
sort xs = sort-by compare-ord xs

Private: `Ord`'s four boolean methods assembled into the three-way
result the comparator-taking combinators want. `Ord` carries no
`compare` method, so the assembly has to happen somewhere.
compare-ord: forall a. (ord: Ord a) => a -> a -> Ordering
compare-ord x y = case x < y of
  True -> LT
  False -> case x > y of
    True -> GT
    False -> EQ

The runs of adjacent elements the `same` test groups together: a
run starts at an element and grows while `same` holds of that
element and the next candidate, so `same` is the same-group test
rather than an equality (`base`'s `groupBy`).
#[diverges]
group-by: forall a. (a -> a -> Bool) -> List a -> List (List a)
group-by same xs = case xs of
  Nil -> Nil
  Cons y ys -> case span (same y) ys of
    (run, rest) -> Cons (Cons y run) (group-by same rest)

`sep` between the elements, one separator fewer than the list has
elements, so `Nil` and a singleton come back unchanged (`base`'s
`intersperse`).
intersperse: forall a. a -> List a -> List a
intersperse sep xs = case xs of
  Nil -> Nil
  Cons y ys -> Cons y (intersperse-into sep ys)

Private: the separators and elements after the first one.
intersperse-into: forall a. a -> List a -> List a
intersperse-into sep xs = case xs of
  Nil -> Nil
  Cons y ys -> Cons sep (Cons y (intersperse-into sep ys))

The lists joined with `sep` between them (`base`'s `intercalate`,
which is `concat` of `intersperse sep`); `Nil` and a singleton come
back unchanged. The join is the private `join-lists` below rather
than `Category.Foldable`'s class-level `concat`: this is a list
operation, its join is four lines, and a home needs no class
constraint to concatenate its own type.
intercalate: forall a. List a -> List (List a) -> List a
intercalate sep xss = join-lists (intersperse sep xss)

Private: the concatenation of a list of lists.
join-lists: forall a. List (List a) -> List a
join-lists xss = case xss of
  Nil -> Nil
  Cons ys yss -> append-list ys (join-lists yss)

The list with later duplicates removed, keeping the first
occurrence of each element (`base`'s `nub`; the `Eq` constraint is
what decides sameness).
nub: forall a. (eq: Eq a) => List a -> List a
nub xs = case xs of
  Nil -> Nil
  Cons y ys -> Cons y (nub-skip y ys)

Private: the list with every element equal to `x` removed, then the
walk resumes on what is left. Every recursive argument is a
constructor sub-pattern of the scrutinee, so the descent is structural.
nub-skip: forall a. (eq: Eq a) => a -> List a -> List a
nub-skip x xs = case xs of
  Nil -> Nil
  Cons y ys -> case y == x of
    True -> nub-skip x ys
    False -> Cons y (nub-skip x ys)

Every subsequence, the empty one first, in `base`'s order:
`subsequences [a, b]` is `[[], [a], [b], [a, b]]`. The count is
`2^n` for a list of `n` elements, so this is the one combinator
here whose result can dwarf its input; it still ends, because the
input does.
subsequences: forall a. List a -> List (List a)
subsequences xs = Cons Nil (non-empty-subsequences xs)

Private: the subsequences that keep at least one element (the
empty one is `subsequences`'s first).
non-empty-subsequences: forall a. List a -> List (List a)
non-empty-subsequences xs = case xs of
  Nil -> Nil
  Cons y ys -> Cons (Cons y Nil) (subs-with y (non-empty-subsequences ys))

Private: every subsequence of `subs` both without and with `x` in
front, in `base`'s order.
subs-with: forall a. a -> List (List a) -> List (List a)
subs-with x subs = case subs of
  Nil -> Nil
  Cons ys rest -> Cons ys (Cons (Cons x ys) (subs-with x rest))

sum-list: forall a. (add: Add a) => a -> List a -> a
sum-list z xs = foldr (\x acc -> x + acc) z xs

instance FromList_List e: FromList (List e) e
  from-list xs = xs

List append: `xs <> ys` is xs followed by ys (the helper the
instance family below shares; it moved here from
Category.Applicative at the prelude split).
append-list: forall a. List a -> List a -> List a
append-list xs ys = case xs of
  Nil -> ys
  Cons z zs -> Cons z (append-list zs ys)

These laws recurse over the live append implementation, without a
length bound or a finite sample domain. In particular a List Bytes
may contain arbitrarily many variable-length record fragments.
#[simp]
proof append-list-left-identity: forall a. (xs: List a) -> append-list Nil xs == xs
append-list-left-identity xs = refl

#[simp]
proof append-list-right-identity: forall a. (xs: List a) -> append-list xs Nil == xs
append-list-right-identity xs = case xs of
  Nil -> refl
  Cons x rest -> by simp [append-list-right-identity rest]

#[simp]
proof append-list-associative: forall a. (xs: List a) -> (ys: List a) -> (zs: List a) ->
  append-list (append-list xs ys) zs == append-list xs (append-list ys zs)
append-list-associative xs ys zs = case xs of
  Nil -> refl
  Cons x rest -> by simp [append-list-associative rest ys zs]

Reassembling a fragmented stream commutes with appending its fragment
lists. This is structural induction on an unbounded List (List a).
#[simp]
proof join-lists-append: forall a. (left: List (List a)) -> (right: List (List a)) ->
  join-lists (append-list left right) == append-list (join-lists left) (join-lists right)
join-lists-append left right = case left of
  Nil -> refl
  Cons chunk rest -> by simp [join-lists-append rest right, append-list-associative chunk (join-lists rest) (join-lists right)]

#[simp]
proof is-empty-cons: forall a. (x: a) -> (xs: List a) -> is-empty (Cons x xs) == False
is-empty-cons x xs = refl

#[simplify]
proof append-list-cons: forall a. (x: a) -> (xs: List a) -> (ys: List a) ->
  append-list (Cons x xs) ys == Cons x (append-list xs ys)
append-list-cons x xs ys = refl

#[simplify]
proof head-cons: forall a. (x: a) -> (xs: List a) -> head (Cons x xs) == Some x
head-cons x xs = refl

#[simplify]
proof tail-cons: forall a. (x: a) -> (xs: List a) -> tail (Cons x xs) == Some xs
tail-cons x xs = refl

Semigroup under append: associative because list concatenation is
(moved from Algebra.Semigroup at the prelude split).
instance Semigroup_List t: Semigroup (List t)
  (<>) xs ys = case xs of
    Nil -> ys
    Cons x rest -> Cons x ((<>) rest ys)

Monoid under append; the empty list is the identity (moved from
Algebra.Monoid).
instance Monoid_List t: Monoid (List t)
  mempty = Nil

Functor: map over every element (moved from Category.Functor).
instance Functor_List: Functor List
  map f xs = case xs of
    Nil -> Nil
    Cons y ys -> Cons (f y) (map f ys)
  (<$>) f xs = map f xs

`pure` is the singleton list; `<*>` applies every function to
every value in order (the list of all results; moved from
Category.Applicative).
instance Applicative_List: Applicative List
  pure x = Cons x Nil
  (<*>) fs xs = case fs of
    Nil -> Nil
    Cons g gs -> append-list (map g xs) ((<*>) gs xs)
  lift-a2 f xs ys = (<*>) (map f xs) ys

Bind is flatMap: every element's continuation result, in order
(moved from Category.Monad).
instance Monad_List: Monad List
  (>>=) xs k = case xs of
    Nil -> Nil
    Cons y ys -> append-list (k y) ((>>=) ys k)
  join xss = case xss of
    Nil -> Nil
    Cons ys yss -> append-list ys (join yss)

Choice is concatenation (moved from Category.Alternative).
instance Alternative_List: Alternative List
  empty = Nil
  (<|>) xs ys = append-list xs ys

The list fold (moved from Category.Foldable).
instance Foldable_List: Foldable List
  foldr f z xs = case xs of
    Nil -> z
    Cons y ys -> f y (foldr f z ys)
  foldl f z xs = case xs of
    Nil -> z
    Cons y ys -> foldl f (f z y) ys
  to-list xs = xs
  null xs = case xs of
    Nil -> True
    Cons y ys -> False
  length xs = case xs of
    Nil -> 0
    Cons y ys -> 1 + length ys

Left-to-right; the whole list rebuilds under one `f` (moved from
Category.Traversable).
instance Traversable_List: Traversable List
  traverse f xs = case xs of
    Nil -> pure Nil
    Cons y ys -> lift-a2 (\b bs -> Cons b bs) (f y) (traverse f ys)
  sequence xs = traverse (\x -> x) xs

same-list-elems: forall a. (ea: Eq a) => List a -> List a -> Bool
same-list-elems xs ys = case xs of
  Nil -> case ys of
    Nil -> True
    Cons _ _ -> False
  Cons a ra -> case ys of
    Nil -> False
    Cons b rb -> if a == b then same-list-elems ra rb else False

lt-list-elems: forall a. (ea: Eq a, oa: Ord a) => List a -> List a -> Bool
lt-list-elems xs ys = case xs of
  Nil -> case ys of
    Nil -> False
    Cons _ _ -> True
  Cons a ra -> case ys of
    Nil -> False
    Cons b rb -> if a < b then True else if a == b then lt-list-elems ra rb else False

le-list-elems: forall a. (ea: Eq a, oa: Ord a) => List a -> List a -> Bool
le-list-elems xs ys = case xs of
  Nil -> True
  Cons a ra -> case ys of
    Nil -> False
    Cons b rb -> if a < b then True else if a == b then le-list-elems ra rb else False

instance Eq_List a: (ea: Eq a) => Eq (List a)
  (==) xs ys = same-list-elems xs ys
  (/=) xs ys = if same-list-elems xs ys then False else True

instance Ord_List a: (ea: Eq a, oa: Ord a) => Ord (List a)
  (<) xs ys = lt-list-elems xs ys
  (<=) xs ys = le-list-elems xs ys
  (>) xs ys = lt-list-elems ys xs
  (>=) xs ys = le-list-elems ys xs

</details>

<details class="doc-synopsis"><summary>Synopsis (52 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-List">List</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">List</strong> <span class="tok-variable">a</span></code></li><li><a class="syn-name" href="#v-op-3a">:</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">:</strong> :: forall (a: <span class="tok-constructor">Type</span>). (a -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)))</code></li><li><a class="syn-name" href="#v-append-list">append-list</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">append-list</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)))</code></li><li><a class="syn-name" href="#v-append-list-associative">append-list-associative</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">append-list-associative</strong> :: forall a. ((xs: data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; ((ys: data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; ((zs: data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/list.append-list @(a) (data/list.append-list @(a) xs ys) zs) == (data/list.append-list @(a) xs (data/list.append-list @(a) ys zs)))))</code></li><li><a class="syn-name" href="#v-append-list-cons">append-list-cons</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">append-list-cons</strong> :: forall a. ((x: a) -&gt; ((xs: data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; ((ys: data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/list.append-list @(a) (data/core.<span class="tok-constructor">Cons</span> @(a) x xs) ys) == (data/core.<span class="tok-constructor">Cons</span> @(a) x (data/list.append-list @(a) xs ys)))))</code></li><li><a class="syn-name" href="#v-append-list-left-identity">append-list-left-identity</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">append-list-left-identity</strong> :: forall a. ((xs: data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/list.append-list @(a) data/core.<span class="tok-constructor">Nil</span> @(a) xs) == xs)</code></li><li><a class="syn-name" href="#v-append-list-right-identity">append-list-right-identity</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">append-list-right-identity</strong> :: forall a. ((xs: data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/list.append-list @(a) xs data/core.<span class="tok-constructor">Nil</span> @(a)) == xs)</code></li><li><a class="syn-name" href="#v-break">break</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">break</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a), (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a))))</code></li><li><a class="syn-name" href="#v-cycle">cycle</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">cycle</strong> :: forall (a: <span class="tok-constructor">Type</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)))</code></li><li><a class="syn-name" href="#v-drop">drop</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">drop</strong> :: forall (a: <span class="tok-constructor">Type</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)))</code></li><li><a class="syn-name" href="#v-elem-index">elem-index</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">elem-index</strong> :: forall (a: <span class="tok-constructor">Type</span>). (eq: relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> a) =&gt; (a -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)))</code></li><li><a class="syn-name" href="#v-find">find</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">find</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)))</code></li><li><a class="syn-name" href="#v-find-index">find-index</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">find-index</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)))</code></li><li><a class="syn-name" href="#v-fold-left1">fold-left1</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">fold-left1</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((a -&gt; (a -&gt; a)) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)))</code></li><li><a class="syn-name" href="#v-fold-right1">fold-right1</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">fold-right1</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((a -&gt; (a -&gt; a)) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)))</code></li><li><a class="syn-name" href="#v-foldr">foldr</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">foldr</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((a -&gt; (b -&gt; b)) -&gt; (b -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; b)))</code></li><li><a class="syn-name" href="#v-group-by">group-by</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">group-by</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((a -&gt; (a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a))))</code></li><li><a class="syn-name" href="#v-head">head</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">head</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a))</code></li><li><a class="syn-name" href="#v-head-cons">head-cons</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">head-cons</strong> :: forall a. ((x: a) -&gt; ((xs: data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/list.head @(a) (data/core.<span class="tok-constructor">Cons</span> @(a) x xs)) == (data/core.<span class="tok-constructor">Some</span> @(a) x)))</code></li><li><a class="syn-name" href="#v-init">init</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">init</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)))</code></li><li><a class="syn-name" href="#v-intercalate">intercalate</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">intercalate</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)))</code></li><li><a class="syn-name" href="#v-intersperse">intersperse</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">intersperse</strong> :: forall (a: <span class="tok-constructor">Type</span>). (a -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)))</code></li><li><a class="syn-name" href="#v-is-empty">is-empty</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">is-empty</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)</code></li><li><a class="syn-name" href="#v-is-empty-cons">is-empty-cons</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">is-empty-cons</strong> :: forall a. ((x: a) -&gt; ((xs: data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/list.is-empty @(a) (data/core.<span class="tok-constructor">Cons</span> @(a) x xs)) == <span class="tok-constructor">False</span>))</code></li><li><a class="syn-name" href="#v-iterate">iterate</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">iterate</strong> :: forall (a: <span class="tok-constructor">Type</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; ((a -&gt; a) -&gt; (a -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a))))</code></li><li><a class="syn-name" href="#v-join-lists-append">join-lists-append</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">join-lists-append</strong> :: forall a. ((left: data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)) -&gt; ((right: data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)) -&gt; (data/list.join-lists @(a) (data/list.append-list @(data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) left right)) == (data/list.append-list @(a) (data/list.join-lists @(a) left) (data/list.join-lists @(a) right))))</code></li><li><a class="syn-name" href="#v-last">last</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">last</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a))</code></li><li><a class="syn-name" href="#v-length">length</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">length</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a>)</code></li><li><a class="syn-name" href="#v-list-length">list-length</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">list-length</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)</code></li><li><a class="syn-name" href="#v-lookup">lookup</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">lookup</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). (eq: relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> k) =&gt; (k -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (k, v)) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> v)))</code></li><li><a class="syn-name" href="#v-map">map</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">map</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((a -&gt; b) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> b)))</code></li><li><a class="syn-name" href="#v-nth">nth</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">nth</strong> :: forall (a: <span class="tok-constructor">Type</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)))</code></li><li><a class="syn-name" href="#v-nub">nub</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">nub</strong> :: forall (a: <span class="tok-constructor">Type</span>). (eq: relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> a) =&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a))</code></li><li><a class="syn-name" href="#v-partition">partition</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">partition</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a), (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a))))</code></li><li><a class="syn-name" href="#v-replicate">replicate</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">replicate</strong> :: forall (a: <span class="tok-constructor">Type</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (a -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)))</code></li><li><a class="syn-name" href="#v-reverse">reverse</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">reverse</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a))</code></li><li><a class="syn-name" href="#v-scanl">scanl</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">scanl</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((b -&gt; (a -&gt; b)) -&gt; (b -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> b))))</code></li><li><a class="syn-name" href="#v-scanr">scanr</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">scanr</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((a -&gt; (b -&gt; b)) -&gt; (b -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> b))))</code></li><li><a class="syn-name" href="#v-sort">sort</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sort</strong> :: forall (a: <span class="tok-constructor">Type</span>). (ord: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a))</code></li><li><a class="syn-name" href="#v-sort-by">sort-by</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sort-by</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((a -&gt; (a -&gt; data/ordering.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/ordering/" title="Ordering">Ordering</a>)) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)))</code></li><li><a class="syn-name" href="#v-span">span</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">span</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a), (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a))))</code></li><li><a class="syn-name" href="#v-split-at">split-at</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">split-at</strong> :: forall (a: <span class="tok-constructor">Type</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a), (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a))))</code></li><li><a class="syn-name" href="#v-subsequences">subsequences</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">subsequences</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)))</code></li><li><a class="syn-name" href="#v-sum-list">sum-list</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sum-list</strong> :: forall (a: <span class="tok-constructor">Type</span>). (add: algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Add" title="Add">Add</a> a) =&gt; (a -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; a))</code></li><li><a class="syn-name" href="#v-tail">tail</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">tail</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)))</code></li><li><a class="syn-name" href="#v-tail-cons">tail-cons</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">tail-cons</strong> :: forall a. ((x: a) -&gt; ((xs: data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/list.tail @(a) (data/core.<span class="tok-constructor">Cons</span> @(a) x xs)) == (data/core.<span class="tok-constructor">Some</span> @(data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) xs)))</code></li><li><a class="syn-name" href="#v-take">take</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">take</strong> :: forall (a: <span class="tok-constructor">Type</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)))</code></li><li><a class="syn-name" href="#v-transpose">transpose</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">transpose</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)))</code></li><li><a class="syn-name" href="#v-unfold">unfold</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">unfold</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((b -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (a, b))) -&gt; (b -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)))</code></li><li><a class="syn-name" href="#v-unzip">unzip</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">unzip</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (a, b)) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a), (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> b)))</code></li><li><a class="syn-name" href="#v-zip">zip</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">zip</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> b) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (a, b))))</code></li><li><a class="syn-name" href="#v-zip-with">zip-with</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">zip-with</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (c: <span class="tok-constructor">Type</span>). ((a -&gt; (b -&gt; c)) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> b) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> c))))</code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-List">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">List</strong> <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#t-List" title="Permalink">#</a><a href="/packages/stdlib/data/core/source/#L25" title="View source at line 25">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Nil"><code><strong class="tok-constructor">Nil</strong> :: forall a. data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a</code></li><li id="k-Cons"><code><strong class="tok-constructor">Cons</strong> :: forall a. (a -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a -&gt; data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a))</code></li></ul></div>
<details class="doc-instances"><summary>Instances (12)</summary><ul><li><code>category/alternative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/alternative/#c-Alternative" title="Alternative">Alternative</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/list/#instances">data/list</a></span></li><li><code>category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/list/#instances">data/list</a></span></li><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/list/#instances">data/list</a></span></li><li><code>category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/list/#instances">data/list</a></span></li><li><code>data/from-list.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/from-list/#c-FromList" title="FromList">FromList</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> e) e</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/list/#instances">data/list</a></span></li><li><code>category/functor.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/functor/#c-Functor" title="Functor">Functor</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/list/#instances">data/list</a></span></li><li><code>category/monad.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/monad/#c-Monad" title="Monad">Monad</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/list/#instances">data/list</a></span></li><li><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> t)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/list/#instances">data/list</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/list/#instances">data/list</a></span></li><li><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> t)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/list/#instances">data/list</a></span></li><li><code>category/traversable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/traversable/#c-Traversable" title="Traversable">Traversable</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/list/#instances">data/list</a></span></li><li><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> ({ r: data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> | <span class="tok-constructor">Ordered</span> r })</code> <span class="doc-inst-meta">explicit · <a href="/packages/stdlib/data/sorted/#instances">data/sorted</a></span></li></ul></details>
</div>
</article>

# Values

<article class="doc-entry" id="v-op-3a">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">:</strong> :: forall (a: <span class="tok-constructor">Type</span>). (a -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)))</code><span class="doc-sig-links"><a href="#v-op-3a" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L64" title="View source at line 64">Source</a></span></div>
<div class="doc-body">

`List`, `Nil` and `Cons` are declared in `Data.Core` and re-exported
here (that module's header says why: `Data.List` and `Data.Option`
name each other in signatures, so neither can be checked first).
This home carries the type's instance family and its operations.

</div>
</article>

<article class="doc-entry" id="v-append-list">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">append-list</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)))</code><span class="doc-sig-links"><a href="#v-append-list" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L535" title="View source at line 535">Source</a></span></div>
<div class="doc-body">

List append: `xs <> ys` is xs followed by ys (the helper the
instance family below shares; it moved here from
Category.Applicative at the prelude split).

</div>
</article>

<article class="doc-entry" id="v-append-list-associative">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">append-list-associative</strong> :: forall a. ((xs: data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; ((ys: data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; ((zs: data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/list.append-list @(a) (data/list.append-list @(a) xs ys) zs) == (data/list.append-list @(a) xs (data/list.append-list @(a) ys zs)))))</code><span class="doc-sig-links"><a href="#v-append-list-associative" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L554" title="View source at line 554">Source</a></span></div>
</article>

<article class="doc-entry" id="v-append-list-cons">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">append-list-cons</strong> :: forall a. ((x: a) -&gt; ((xs: data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; ((ys: data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/list.append-list @(a) (data/core.<span class="tok-constructor">Cons</span> @(a) x xs) ys) == (data/core.<span class="tok-constructor">Cons</span> @(a) x (data/list.append-list @(a) xs ys)))))</code><span class="doc-sig-links"><a href="#v-append-list-cons" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L574" title="View source at line 574">Source</a></span></div>
</article>

<article class="doc-entry" id="v-append-list-left-identity">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">append-list-left-identity</strong> :: forall a. ((xs: data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/list.append-list @(a) data/core.<span class="tok-constructor">Nil</span> @(a) xs) == xs)</code><span class="doc-sig-links"><a href="#v-append-list-left-identity" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L544" title="View source at line 544">Source</a></span></div>
<div class="doc-body">

These laws recurse over the live append implementation, without a
length bound or a finite sample domain. In particular a List Bytes
may contain arbitrarily many variable-length record fragments.

</div>
</article>

<article class="doc-entry" id="v-append-list-right-identity">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">append-list-right-identity</strong> :: forall a. ((xs: data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/list.append-list @(a) xs data/core.<span class="tok-constructor">Nil</span> @(a)) == xs)</code><span class="doc-sig-links"><a href="#v-append-list-right-identity" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L548" title="View source at line 548">Source</a></span></div>
</article>

<article class="doc-entry" id="v-break">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">break</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a), (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a))))</code><span class="doc-sig-links"><a href="#v-break" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L226" title="View source at line 226">Source</a></span></div>
<div class="doc-body">

The longest prefix whose elements do NOT satisfy `p`, and the rest.
Written out rather than spelled `span` of a negated predicate:
`not` lives in `Data.Bool`, which is checked after this module.

</div>
</article>

<article class="doc-entry" id="v-cycle">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">cycle</strong> :: forall (a: <span class="tok-constructor">Type</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)))</code><span class="doc-sig-links"><a href="#v-cycle" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L310" title="View source at line 310">Source</a></span></div>
<div class="doc-body">

The list repeated `n` times. `base`'s `cycle` on an empty list
never returns; here the empty list stays empty, because every
list-producing walk in this language must end.

</div>
</article>

<article class="doc-entry" id="v-drop">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">drop</strong> :: forall (a: <span class="tok-constructor">Type</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)))</code><span class="doc-sig-links"><a href="#v-drop" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L113" title="View source at line 113">Source</a></span></div>
<div class="doc-body">

Everything but the first `n` elements.

</div>
</article>

<article class="doc-entry" id="v-elem-index">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">elem-index</strong> :: forall (a: <span class="tok-constructor">Type</span>). (eq: relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> a) =&gt; (a -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)))</code><span class="doc-sig-links"><a href="#v-elem-index" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L269" title="View source at line 269">Source</a></span></div>
<div class="doc-body">

The position of the first element equal to `x` (`None` when
absent).

</div>
</article>

<article class="doc-entry" id="v-find">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">find</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)))</code><span class="doc-sig-links"><a href="#v-find" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L246" title="View source at line 246">Source</a></span></div>
<div class="doc-body">

The first element `p` accepts (`None` when none does).

</div>
</article>

<article class="doc-entry" id="v-find-index">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">find-index</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)))</code><span class="doc-sig-links"><a href="#v-find-index" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L256" title="View source at line 256">Source</a></span></div>
<div class="doc-body">

The position of the first element `p` accepts (`None` when none
does). The position is a `Nat`: it counts from zero, so it cannot
be negative.

</div>
</article>

<article class="doc-entry" id="v-fold-left1">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">fold-left1</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((a -&gt; (a -&gt; a)) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)))</code><span class="doc-sig-links"><a href="#v-fold-left1" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L341" title="View source at line 341">Source</a></span></div>
<div class="doc-body">

The left fold seeded with the first element, so an empty list has
nothing to return (`None`; `base`'s `foldl1` faults).

</div>
</article>

<article class="doc-entry" id="v-fold-right1">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">fold-right1</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((a -&gt; (a -&gt; a)) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)))</code><span class="doc-sig-links"><a href="#v-fold-right1" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L354" title="View source at line 354">Source</a></span></div>
<div class="doc-body">

The right fold seeded with the first element (`None` on an empty
list).

</div>
</article>

<article class="doc-entry" id="v-foldr">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">foldr</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((a -&gt; (b -&gt; b)) -&gt; (b -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; b)))</code><span class="doc-sig-links"><a href="#v-foldr" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L74" title="View source at line 74">Source</a></span></div>
</article>

<article class="doc-entry" id="v-group-by">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">group-by</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((a -&gt; (a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a))))</code><span class="doc-sig-links"><a href="#v-group-by" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L451" title="View source at line 451">Source</a></span></div>
<div class="doc-body">

The runs of adjacent elements the `same` test groups together: a
run starts at an element and grows while `same` holds of that
element and the next candidate, so `same` is the same-group test
rather than an equality (`base`'s `groupBy`).

</div>
</article>

<article class="doc-entry" id="v-head">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">head</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a))</code><span class="doc-sig-links"><a href="#v-head" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L146" title="View source at line 146">Source</a></span></div>
<div class="doc-body">

The partial projections of a list: the first element, everything
but the first, the last element, and everything but the last. Each
reports the empty list as `None` (the prelude's partiality
convention: a partial accessor returns `Option`, never a fault).
`head` is `nth 0` spelled for the reader.

</div>
</article>

<article class="doc-entry" id="v-head-cons">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">head-cons</strong> :: forall a. ((x: a) -&gt; ((xs: data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/list.head @(a) (data/core.<span class="tok-constructor">Cons</span> @(a) x xs)) == (data/core.<span class="tok-constructor">Some</span> @(a) x)))</code><span class="doc-sig-links"><a href="#v-head-cons" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L579" title="View source at line 579">Source</a></span></div>
</article>

<article class="doc-entry" id="v-init">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">init</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)))</code><span class="doc-sig-links"><a href="#v-init" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L163" title="View source at line 163">Source</a></span></div>
</article>

<article class="doc-entry" id="v-intercalate">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">intercalate</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)))</code><span class="doc-sig-links"><a href="#v-intercalate" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L477" title="View source at line 477">Source</a></span></div>
<div class="doc-body">

The lists joined with `sep` between them (`base`'s `intercalate`,
which is `concat` of `intersperse sep`); `Nil` and a singleton come
back unchanged. The join is the private `join-lists` below rather
than `Category.Foldable`'s class-level `concat`: this is a list
operation, its join is four lines, and a home needs no class
constraint to concatenate its own type.

</div>
</article>

<article class="doc-entry" id="v-intersperse">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">intersperse</strong> :: forall (a: <span class="tok-constructor">Type</span>). (a -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)))</code><span class="doc-sig-links"><a href="#v-intersperse" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L460" title="View source at line 460">Source</a></span></div>
<div class="doc-body">

`sep` between the elements, one separator fewer than the list has
elements, so `Nil` and a singleton come back unchanged (`base`'s
`intersperse`).

</div>
</article>

<article class="doc-entry" id="v-is-empty">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">is-empty</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)</code><span class="doc-sig-links"><a href="#v-is-empty" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L136" title="View source at line 136">Source</a></span></div>
</article>

<article class="doc-entry" id="v-is-empty-cons">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">is-empty-cons</strong> :: forall a. ((x: a) -&gt; ((xs: data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/list.is-empty @(a) (data/core.<span class="tok-constructor">Cons</span> @(a) x xs)) == <span class="tok-constructor">False</span>))</code><span class="doc-sig-links"><a href="#v-is-empty-cons" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L570" title="View source at line 570">Source</a></span></div>
</article>

<article class="doc-entry" id="v-iterate">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">iterate</strong> :: forall (a: <span class="tok-constructor">Type</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; ((a -&gt; a) -&gt; (a -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a))))</code><span class="doc-sig-links"><a href="#v-iterate" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L287" title="View source at line 287">Source</a></span></div>
<div class="doc-body">

The enumeration `x, f x, f (f x), ...` cut to `n` elements. The
bound is what keeps the walk total (`base`'s `iterate` is
infinite).

</div>
</article>

<article class="doc-entry" id="v-join-lists-append">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">join-lists-append</strong> :: forall a. ((left: data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)) -&gt; ((right: data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)) -&gt; (data/list.join-lists @(a) (data/list.append-list @(data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) left right)) == (data/list.append-list @(a) (data/list.join-lists @(a) left) (data/list.join-lists @(a) right))))</code><span class="doc-sig-links"><a href="#v-join-lists-append" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L563" title="View source at line 563">Source</a></span></div>
<div class="doc-body">

Reassembling a fragmented stream commutes with appending its fragment
lists. This is structural induction on an unbounded List (List a).

</div>
</article>

<article class="doc-entry" id="v-last">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">last</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a))</code><span class="doc-sig-links"><a href="#v-last" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L156" title="View source at line 156">Source</a></span></div>
</article>

<article class="doc-entry" id="v-length">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">length</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a>)</code><span class="doc-sig-links"><a href="#v-length" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L79" title="View source at line 79">Source</a></span></div>
</article>

<article class="doc-entry" id="v-list-length">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">list-length</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)</code><span class="doc-sig-links"><a href="#v-list-length" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L88" title="View source at line 88">Source</a></span></div>
<div class="doc-body">

The same count as a `Nat`, for the indexing and sizing arithmetic
that works in `Nat` (`take`/`drop`/`nth` below, offsets, widths).
`length` stays `Int` because the prelude surface has always
returned `Int` there.

</div>
</article>

<article class="doc-entry" id="v-lookup">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">lookup</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). (eq: relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> k) =&gt; (k -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (k, v)) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> v)))</code><span class="doc-sig-links"><a href="#v-lookup" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L276" title="View source at line 276">Source</a></span></div>
<div class="doc-body">

The value paired with `key`: the first pair whose key matches wins,
so a repeated key keeps the earliest value (`None` when absent).
`lookup` is the association-list read `Data.Map`/`Data.HashMap`
build their trees over.

</div>
</article>

<article class="doc-entry" id="v-map">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">map</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((a -&gt; b) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> b)))</code><span class="doc-sig-links"><a href="#v-map" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L69" title="View source at line 69">Source</a></span></div>
</article>

<article class="doc-entry" id="v-nth">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">nth</strong> :: forall (a: <span class="tok-constructor">Type</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> a)))</code><span class="doc-sig-links"><a href="#v-nth" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L121" title="View source at line 121">Source</a></span></div>
<div class="doc-body">

The element at index `n` (`None` past the end).

</div>
</article>

<article class="doc-entry" id="v-nub">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">nub</strong> :: forall (a: <span class="tok-constructor">Type</span>). (eq: relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> a) =&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a))</code><span class="doc-sig-links"><a href="#v-nub" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L489" title="View source at line 489">Source</a></span></div>
<div class="doc-body">

The list with later duplicates removed, keeping the first
occurrence of each element (`base`'s `nub`; the `Eq` constraint is
what decides sameness).

</div>
</article>

<article class="doc-entry" id="v-partition">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">partition</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a), (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a))))</code><span class="doc-sig-links"><a href="#v-partition" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L236" title="View source at line 236">Source</a></span></div>
<div class="doc-body">

The elements that satisfy `p` and the ones that do not, each in
input order (so the two results interleave back into the input).

</div>
</article>

<article class="doc-entry" id="v-replicate">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">replicate</strong> :: forall (a: <span class="tok-constructor">Type</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (a -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)))</code><span class="doc-sig-links"><a href="#v-replicate" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L131" title="View source at line 131">Source</a></span></div>
<div class="doc-body">

`x` repeated `n` times.

</div>
</article>

<article class="doc-entry" id="v-reverse">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">reverse</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a))</code><span class="doc-sig-links"><a href="#v-reverse" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L96" title="View source at line 96">Source</a></span></div>
<div class="doc-body">

Reversal (the accumulator is the reverse built so far, so the walk
is linear; `reverse-into` is the private twin every accumulator
walk here shares).

</div>
</article>

<article class="doc-entry" id="v-scanl">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">scanl</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((b -&gt; (a -&gt; b)) -&gt; (b -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> b))))</code><span class="doc-sig-links"><a href="#v-scanl" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L319" title="View source at line 319">Source</a></span></div>
<div class="doc-body">

The successive reductions from the left, the seed first: `scanl f z
xs` has one element more than `xs` (`base`'s `scanl`).

</div>
</article>

<article class="doc-entry" id="v-scanr">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">scanr</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((a -&gt; (b -&gt; b)) -&gt; (b -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> b))))</code><span class="doc-sig-links"><a href="#v-scanr" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L326" title="View source at line 326">Source</a></span></div>
<div class="doc-body">

The successive reductions from the right: the first element is the
whole fold and the seed is last (`base`'s `scanr`).

</div>
</article>

<article class="doc-entry" id="v-sort">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sort</strong> :: forall (a: <span class="tok-constructor">Type</span>). (ord: relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> a) =&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a))</code><span class="doc-sig-links"><a href="#v-sort" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L433" title="View source at line 433">Source</a></span></div>
<div class="doc-body">

The list in ascending order under `Ord` (a stable merge sort).

</div>
</article>

<article class="doc-entry" id="v-sort-by">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sort-by</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((a -&gt; (a -&gt; data/ordering.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/ordering/" title="Ordering">Ordering</a>)) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)))</code><span class="doc-sig-links"><a href="#v-sort-by" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L404" title="View source at line 404">Source</a></span></div>
<div class="doc-body">

Merge sort under a three-way comparator. Stable: the left element
is kept unless the right one compares strictly before it, so equal
elements stay in their input order (`base`'s `sortBy`).
Both halves of `split-half` are strictly shorter, so the walk
terminates; as with `transpose`, the size-change analysis cannot
relate a helper's result back to its argument yet.

</div>
</article>

<article class="doc-entry" id="v-span">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">span</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((a -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a), (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a))))</code><span class="doc-sig-links"><a href="#v-span" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L215" title="View source at line 215">Source</a></span></div>
<div class="doc-body">

The longest prefix whose elements satisfy `p`, and the rest.

</div>
</article>

<article class="doc-entry" id="v-split-at">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">split-at</strong> :: forall (a: <span class="tok-constructor">Type</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a), (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a))))</code><span class="doc-sig-links"><a href="#v-split-at" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L206" title="View source at line 206">Source</a></span></div>
<div class="doc-body">

The first `n` elements and the rest; the split clamps at the end,
so `split-at n` of a shorter list is the whole list and `Nil`.

</div>
</article>

<article class="doc-entry" id="v-subsequences">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">subsequences</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)))</code><span class="doc-sig-links"><a href="#v-subsequences" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L509" title="View source at line 509">Source</a></span></div>
<div class="doc-body">

Every subsequence, the empty one first, in `base`'s order:
`subsequences [a, b]` is `[[], [a], [b], [a, b]]`. The count is
`2^n` for a list of `n` elements, so this is the one combinator
here whose result can dwarf its input; it still ends, because the
input does.

</div>
</article>

<article class="doc-entry" id="v-sum-list">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sum-list</strong> :: forall (a: <span class="tok-constructor">Type</span>). (add: algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Add" title="Add">Add</a> a) =&gt; (a -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; a))</code><span class="doc-sig-links"><a href="#v-sum-list" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L526" title="View source at line 526">Source</a></span></div>
</article>

<article class="doc-entry" id="v-tail">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">tail</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)))</code><span class="doc-sig-links"><a href="#v-tail" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L151" title="View source at line 151">Source</a></span></div>
</article>

<article class="doc-entry" id="v-tail-cons">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">tail-cons</strong> :: forall a. ((x: a) -&gt; ((xs: data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/list.tail @(a) (data/core.<span class="tok-constructor">Cons</span> @(a) x xs)) == (data/core.<span class="tok-constructor">Some</span> @(data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) xs)))</code><span class="doc-sig-links"><a href="#v-tail-cons" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L583" title="View source at line 583">Source</a></span></div>
</article>

<article class="doc-entry" id="v-take">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">take</strong> :: forall (a: <span class="tok-constructor">Type</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)))</code><span class="doc-sig-links"><a href="#v-take" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L105" title="View source at line 105">Source</a></span></div>
<div class="doc-body">

The first `n` elements (fewer when the list is shorter).

</div>
</article>

<article class="doc-entry" id="v-transpose">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">transpose</strong> :: forall (a: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)))</code><span class="doc-sig-links"><a href="#v-transpose" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L378" title="View source at line 378">Source</a></span></div>
<div class="doc-body">

The transpose of a ragged list of lists: round k is the k-th
element of every row that still has one, so a short row contributes
nothing to the later rounds and the result has as many rows as the
longest input row (`base`'s `transpose`). A rectangular `Matrix`
record keeps its own row-level helper; this is the general list
operation.

Each round removes at least one element from the rows that remain, so
the walk terminates; the size-change analysis cannot yet relate a
helper's RESULT (`peel-column`'s `rest`) back to the argument it was
peeled from, so the definition carries the explicit marker the
bootstrap accepts (surface syntax v2 section 7.7).

</div>
</article>

<article class="doc-entry" id="v-unfold">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">unfold</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((b -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (a, b))) -&gt; (b -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)))</code><span class="doc-sig-links"><a href="#v-unfold" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L301" title="View source at line 301">Source</a></span></div>
<div class="doc-body">

The unfolding: `f` either yields the next element together with the
next seed, or stops. `base` spells this `unfoldr`; the `r` suffix
is historical (the walk is not a right fold), so the name here is
the plain one.
`f` chooses the next seed, so no measure over `seed` exists: the walk
is admitted only with `#[diverges]` (surface syntax v2 section 7.7),
and a caller that needs totality must pass an `f` whose seeds are
bounded.

</div>
</article>

<article class="doc-entry" id="v-unzip">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">unzip</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (a, b)) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a), (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> b)))</code><span class="doc-sig-links"><a href="#v-unzip" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L197" title="View source at line 197">Source</a></span></div>
<div class="doc-body">

The inverse of `zip`: the first components and the second
components, each in order.

</div>
</article>

<article class="doc-entry" id="v-zip">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">zip</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> b) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (a, b))))</code><span class="doc-sig-links"><a href="#v-zip" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L180" title="View source at line 180">Source</a></span></div>
<div class="doc-body">

Pairing, truncated at the shorter side (so a length mismatch
shortens the result, never faults).

</div>
</article>

<article class="doc-entry" id="v-zip-with">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">zip-with</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (c: <span class="tok-constructor">Type</span>). ((a -&gt; (b -&gt; c)) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> b) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> c))))</code><span class="doc-sig-links"><a href="#v-zip-with" title="Permalink">#</a><a href="/packages/stdlib/data/list/source/#L188" title="View source at line 188">Source</a></span></div>
<div class="doc-body">

`zip` with the pair built by `f`, truncated the same way.

</div>
</article>

# Operator fixities

| Operator | Associativity | Precedence |
| --- | --- | --- |
| `:` | `infixr` | `5` |

# Instances

Exported checked instances declared in this module. For law checking, see [rewrites and optimization](../reference/12-rewrites-and-optimization.md).

<ul class="doc-module-instances">
<li id="i-Alternative_List"><code>category/alternative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/alternative/#c-Alternative" title="Alternative">Alternative</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a></code> <span class="doc-inst-meta">Implicit · <code>data/list.Alternative_List</code></span><div class="doc-child-prose">Choice is concatenation (moved from Category.Alternative).</div></li>
<li id="i-Applicative_List"><code>category/applicative.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/applicative/#c-Applicative" title="Applicative">Applicative</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a></code> <span class="doc-inst-meta">Implicit · <code>data/list.Applicative_List</code></span><div class="doc-child-prose">pure is the singleton list; &lt;&gt; applies every function to every value in order (the list of all results; moved from Category.Applicative).</div></li>
<li id="i-Eq_List"><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)</code> <span class="doc-inst-meta">Implicit · <code>data/list.Eq_List</code></span></li>
<li id="i-Foldable_List"><code>category/foldable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/foldable/#c-Foldable" title="Foldable">Foldable</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a></code> <span class="doc-inst-meta">Implicit · <code>data/list.Foldable_List</code></span><div class="doc-child-prose">The list fold (moved from Category.Foldable).</div></li>
<li id="i-FromList_List"><code>data/from-list.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/from-list/#c-FromList" title="FromList">FromList</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> e) e</code> <span class="doc-inst-meta">Implicit · <code>data/list.FromList_List</code></span></li>
<li id="i-Functor_List"><code>category/functor.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/functor/#c-Functor" title="Functor">Functor</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a></code> <span class="doc-inst-meta">Implicit · <code>data/list.Functor_List</code></span><div class="doc-child-prose">Functor: map over every element (moved from Category.Functor).</div></li>
<li id="i-Monad_List"><code>category/monad.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/monad/#c-Monad" title="Monad">Monad</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a></code> <span class="doc-inst-meta">Implicit · <code>data/list.Monad_List</code></span><div class="doc-child-prose">Bind is flatMap: every element's continuation result, in order (moved from Category.Monad).</div></li>
<li id="i-Monoid_List"><code>algebra/monoid.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/monoid/#c-Monoid" title="Monoid">Monoid</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> t)</code> <span class="doc-inst-meta">Implicit · <code>data/list.Monoid_List</code></span><div class="doc-child-prose">Monoid under append; the empty list is the identity (moved from Algebra.Monoid).</div></li>
<li id="i-Ord_List"><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)</code> <span class="doc-inst-meta">Implicit · <code>data/list.Ord_List</code></span></li>
<li id="i-Semigroup_List"><code>algebra/semigroup.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/semigroup/#c-Semigroup" title="Semigroup">Semigroup</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> t)</code> <span class="doc-inst-meta">Implicit · <code>data/list.Semigroup_List</code></span><div class="doc-child-prose">Semigroup under append: associative because list concatenation is (moved from Algebra.Semigroup at the prelude split).</div></li>
<li id="i-Traversable_List"><code>category/traversable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/category/traversable/#c-Traversable" title="Traversable">Traversable</a> data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a></code> <span class="doc-inst-meta">Implicit · <code>data/list.Traversable_List</code></span><div class="doc-child-prose">Left-to-right; the whole list rebuilds under one f (moved from Category.Traversable).</div></li>
</ul>
