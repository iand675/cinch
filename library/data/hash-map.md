# data/hash-map

Hash maps with explicit key constraints, lookup/update, and map-style combination operations.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import data/hash-map</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/data/hash-map/source/">View source</a><a href="/packages/search/?q=%2Bdata/hash-map">Search module</a><a href="/reference-sources/data/hash-map.cinch" download="data/hash-map.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [data/hash](data/hash.md), [data/nat](data/nat.md), [data/string](data/string.md), [prim/machine](prim/machine.md).

<details class="doc-notes"><summary>Module notes</summary>

Data.HashMap: the hash map over `Data.Hash`.

A tree-indexed bucket table: the key's hash digest indexes a
height-augmented AVL spine with unboxed `I64` heights and specialized
inline single-entry nodes (`SBin1`) alongside rare collision-bucket
nodes (`SBinMany`). For the 99.9999% single-entry case, `SBin1` stores
`(k, v)` directly inside the spine node (eliminating two heap blocks
and two pointer dereferences per entry compared to `Cons (k, v) Nil`),
while a hash collision promotes the node to `SBinMany` without losing
any key. Operations are O(log d) plus the bucket scan for d distinct
digests, using a single 3-way `nat-cmp` per tree level.

The map wraps its private spine (`HashMap :: Spine k v -> HashMap k
v`): every operation's semantics is unchanged and no test constructs
a map by hand.

Named refusals (boundaries this module deliberately does not
cross):
  bucket-order observation: the buckets' entry order is an
    implementation detail (insertion order within a bucket), so
    `hash-map-to-list`/`hash-map-keys`/`hash-map-values` list the
    entries in that unstable order and nothing may depend on it (the
    ordered views live at Data.Map);
  a fixed bucket count: the digest, not `rem` of a constant, is the
    index (there is no `hash-buckets`);
  adversarial digests: the `Hash` law is the caller's contract (the
    spine balances whatever digests arrive; only bucket scans
    degrade).

Module scheme (design/base-library.md): the type's home carries its
`FromMap` instance (`{k => v}` at `HashMap k v`).

import data/hash
import data/nat (nat-from-i64, nat-to-i64, nat-rem, nat-cmp)
import data/string (string-compare)
import prim/machine (eq-i64, lt-i64, le-i64, gt-i64, ge-i64, wrapping-add-i64)

export HashMap, hash-map-empty, hash-map-insert, hash-map-lookup, hash-map-from-pairs
export hash-map-lookup-str, hash-map-insert-str, hash-map-delete-str
export hash-map-lookup-nat, hash-map-insert-nat, hash-map-delete-nat
export hash-map-delete, hash-map-union, hash-map-union-with, hash-map-size, hash-map-is-empty
export hash-map-to-list, hash-map-keys, hash-map-values, hash-map-map, hash-map-filter, hash-map-fold

Map any `Nat` digest deterministically to an unboxed non-negative `I64`
spine key. Every `Bytes`/`String`/`Symbol`/`I64`/`U64` hash already fits in
`0 .. 2^63 - 1`, so the fast path is exact with zero collisions added;
any custom bignum `Hash` folds cleanly modulo `2^63 - 1` and still
preserves `x == y ==> digest-key (hash x) == digest-key (hash y)`.
digest-key: Nat -> I64
digest-key d =
  if d <= 9223372036854775807 then nat-to-i64 d
  else nat-to-i64 (nat-rem d 9223372036854775807)

The private bucket spine: a height-augmented AVL tree over unboxed
`I64` digest keys with unboxed `I64` heights. `SBin1` inlines the
common single-entry bucket directly in the tree node; `SBinMany`
holds >= 2 colliding entries under one digest key.
data Spine k v
  | STip: Spine k v
  | SBin1: I64 -> I64 -> k -> v -> Spine k v -> Spine k v -> Spine k v
  | SBinMany: I64 -> I64 -> List (k, v) -> Spine k v -> Spine k v -> Spine k v

data HashMap k v
  | HashMap: Spine k v -> HashMap k v

-----------------------------------------------------------------
Collision-bucket association list helpers (`SBinMany` only).
-----------------------------------------------------------------

bucket-lookup: forall k v. (eq: Eq k) => k -> List (k, v) -> Option v
bucket-lookup x b = case b of
  Nil -> None
  Cons p ps -> case p of
    (k2, v2) -> if k2 == x then Some v2 else bucket-lookup x ps

bucket-insert: forall k v. (eq: Eq k) => k -> v -> List (k, v) -> List (k, v)
bucket-insert x v b = case b of
  Nil -> Cons (x, v) Nil
  Cons p ps -> case p of
    (k2, _) -> if k2 == x then Cons (x, v) ps else Cons p (bucket-insert x v ps)

bucket-insert-if-absent: forall k v. (eq: Eq k) => k -> v -> List (k, v) -> List (k, v)
bucket-insert-if-absent x v b = case b of
  Nil -> Cons (x, v) Nil
  Cons p ps -> case p of
    (k2, _) -> if k2 == x then b else Cons p (bucket-insert-if-absent x v ps)

bucket-insert-with: forall k v. (eq: Eq k) => (v -> v -> v) -> k -> v -> List (k, v) -> List (k, v)
bucket-insert-with f x v b = case b of
  Nil -> Cons (x, v) Nil
  Cons p ps -> case p of
    (k2, v2) -> if k2 == x then Cons (x, f v v2) ps else Cons p (bucket-insert-with f x v ps)

bucket-delete: forall k v. (eq: Eq k) => k -> List (k, v) -> List (k, v)
bucket-delete x b = case b of
  Nil -> Nil
  Cons p ps -> case p of
    (k2, _) -> if k2 == x then ps else Cons p (bucket-delete x ps)

-----------------------------------------------------------------
Unboxed-height AVL primitives.
-----------------------------------------------------------------

spine-height: forall k v. Spine k v -> I64
spine-height s = case s of
  STip -> 0
  SBin1 h _ _ _ _ _ -> h
  SBinMany h _ _ _ _ -> h

sbin1: forall k v. I64 -> k -> v -> Spine k v -> Spine k v -> Spine k v
sbin1 d k v l r =
  let hl = spine-height l in
  let hr = spine-height r in
  let h = wrapping-add-i64 1 (if lt-i64 hl hr then hr else hl) in
  SBin1 h d k v l r

sbin-many: forall k v. I64 -> List (k, v) -> Spine k v -> Spine k v -> Spine k v
sbin-many d b l r =
  let hl = spine-height l in
  let hr = spine-height r in
  let h = wrapping-add-i64 1 (if lt-i64 hl hr then hr else hl) in
  SBinMany h d b l r

| Rebuild a node preserving its digest and payload with new children `l` and `r`.
spine-rebind: forall k v. Spine k v -> Spine k v -> Spine k v -> Spine k v
spine-rebind node l r = case node of
  STip -> STip
  SBin1 _ d k v _ _ -> sbin1 d k v l r
  SBinMany _ d b _ _ -> sbin-many d b l r

| Fast-path balance for single-entry `SBin1` nodes.
spine-balance1: forall k v. I64 -> k -> v -> Spine k v -> Spine k v -> Spine k v
spine-balance1 d k v l r =
  let hl = spine-height l in
  let hr = spine-height r in
  if lt-i64 (wrapping-add-i64 hr 1) hl then spine-rotate-right1 d k v l r
  else if lt-i64 (wrapping-add-i64 hl 1) hr then spine-rotate-left1 d k v l r
  else
    let h = wrapping-add-i64 1 (if lt-i64 hl hr then hr else hl) in
    SBin1 h d k v l r

spine-rotate-right1: forall k v. I64 -> k -> v -> Spine k v -> Spine k v -> Spine k v
spine-rotate-right1 d k v l r = case l of
  STip -> sbin1 d k v l r
  SBin1 _ d2 k2 v2 ll lr ->
    if le-i64 (spine-height lr) (spine-height ll) then
      sbin1 d2 k2 v2 ll (sbin1 d k v lr r)
    else case lr of
      STip -> sbin1 d k v l r
      SBin1 _ d3 k3 v3 lrl lrr -> sbin1 d3 k3 v3 (sbin1 d2 k2 v2 ll lrl) (sbin1 d k v lrr r)
      SBinMany _ d3 b3 lrl lrr -> sbin-many d3 b3 (sbin1 d2 k2 v2 ll lrl) (sbin1 d k v lrr r)
  SBinMany _ d2 b2 ll lr ->
    if le-i64 (spine-height lr) (spine-height ll) then
      sbin-many d2 b2 ll (sbin1 d k v lr r)
    else case lr of
      STip -> sbin1 d k v l r
      SBin1 _ d3 k3 v3 lrl lrr -> sbin1 d3 k3 v3 (sbin-many d2 b2 ll lrl) (sbin1 d k v lrr r)
      SBinMany _ d3 b3 lrl lrr -> sbin-many d3 b3 (sbin-many d2 b2 ll lrl) (sbin1 d k v lrr r)

spine-rotate-left1: forall k v. I64 -> k -> v -> Spine k v -> Spine k v -> Spine k v
spine-rotate-left1 d k v l r = case r of
  STip -> sbin1 d k v l r
  SBin1 _ d2 k2 v2 rl rr ->
    if le-i64 (spine-height rl) (spine-height rr) then
      sbin1 d2 k2 v2 (sbin1 d k v l rl) rr
    else case rl of
      STip -> sbin1 d k v l r
      SBin1 _ d3 k3 v3 rll rlr -> sbin1 d3 k3 v3 (sbin1 d k v l rll) (sbin1 d2 k2 v2 rlr rr)
      SBinMany _ d3 b3 rll rlr -> sbin-many d3 b3 (sbin1 d k v l rll) (sbin1 d2 k2 v2 rlr rr)
  SBinMany _ d2 b2 rl rr ->
    if le-i64 (spine-height rl) (spine-height rr) then
      sbin-many d2 b2 (sbin1 d k v l rl) rr
    else case rl of
      STip -> sbin1 d k v l r
      SBin1 _ d3 k3 v3 rll rlr -> sbin1 d3 k3 v3 (sbin1 d k v l rll) (sbin-many d2 b2 rlr rr)
      SBinMany _ d3 b3 rll rlr -> sbin-many d3 b3 (sbin1 d k v l rll) (sbin-many d2 b2 rlr rr)

| Balance for collision-bucket `SBinMany` nodes.
spine-balance-many: forall k v. I64 -> List (k, v) -> Spine k v -> Spine k v -> Spine k v
spine-balance-many d b l r =
  let hl = spine-height l in
  let hr = spine-height r in
  if lt-i64 (wrapping-add-i64 hr 1) hl then spine-rotate-right-many d b l r
  else if lt-i64 (wrapping-add-i64 hl 1) hr then spine-rotate-left-many d b l r
  else
    let h = wrapping-add-i64 1 (if lt-i64 hl hr then hr else hl) in
    SBinMany h d b l r

spine-rotate-right-many: forall k v. I64 -> List (k, v) -> Spine k v -> Spine k v -> Spine k v
spine-rotate-right-many d b l r = case l of
  STip -> sbin-many d b l r
  SBin1 _ d2 k2 v2 ll lr ->
    if le-i64 (spine-height lr) (spine-height ll) then
      sbin1 d2 k2 v2 ll (sbin-many d b lr r)
    else case lr of
      STip -> sbin-many d b l r
      SBin1 _ d3 k3 v3 lrl lrr -> sbin1 d3 k3 v3 (sbin1 d2 k2 v2 ll lrl) (sbin-many d b lrr r)
      SBinMany _ d3 b3 lrl lrr -> sbin-many d3 b3 (sbin1 d2 k2 v2 ll lrl) (sbin-many d b lrr r)
  SBinMany _ d2 b2 ll lr ->
    if le-i64 (spine-height lr) (spine-height ll) then
      sbin-many d2 b2 ll (sbin-many d b lr r)
    else case lr of
      STip -> sbin-many d b l r
      SBin1 _ d3 k3 v3 lrl lrr -> sbin1 d3 k3 v3 (sbin-many d2 b2 ll lrl) (sbin-many d b lrr r)
      SBinMany _ d3 b3 lrl lrr -> sbin-many d3 b3 (sbin-many d2 b2 ll lrl) (sbin-many d b lrr r)

spine-rotate-left-many: forall k v. I64 -> List (k, v) -> Spine k v -> Spine k v -> Spine k v
spine-rotate-left-many d b l r = case r of
  STip -> sbin-many d b l r
  SBin1 _ d2 k2 v2 rl rr ->
    if le-i64 (spine-height rl) (spine-height rr) then
      sbin1 d2 k2 v2 (sbin-many d b l rl) rr
    else case rl of
      STip -> sbin-many d b l r
      SBin1 _ d3 k3 v3 rll rlr -> sbin1 d3 k3 v3 (sbin-many d b l rll) (sbin1 d2 k2 v2 rlr rr)
      SBinMany _ d3 b3 rll rlr -> sbin-many d3 b3 (sbin-many d b l rll) (sbin1 d2 k2 v2 rlr rr)
  SBinMany _ d2 b2 rl rr ->
    if le-i64 (spine-height rl) (spine-height rr) then
      sbin-many d2 b2 (sbin-many d b l rl) rr
    else case rl of
      STip -> sbin-many d b l r
      SBin1 _ d3 k3 v3 rll rlr -> sbin1 d3 k3 v3 (sbin-many d b l rll) (sbin-many d2 b2 rlr rr)
      SBinMany _ d3 b3 rll rlr -> sbin-many d3 b3 (sbin-many d b l rll) (sbin-many d2 b2 rlr rr)

| Balance any preserved template node over children `l` and `r`.
spine-balance-node: forall k v. Spine k v -> Spine k v -> Spine k v -> Spine k v
spine-balance-node node l r = case node of
  STip -> STip
  SBin1 _ d k v _ _ -> spine-balance1 d k v l r
  SBinMany _ d b _ _ -> spine-balance-many d b l r

-----------------------------------------------------------------
Core lookup, insert, insert-if-absent, insert-with, delete.
Every level compares unboxed `I64` digest keys in registers (zero FFI,
zero digest RC), never retains the scrutinee `s` across branches (so
Perceus unique-reuse fires on every mutated path), and avoids boxing
singleton buckets.
-----------------------------------------------------------------

Borrowed O(log d) descent over unboxed `I64` digest keys: compiles to a
single-function register loop with zero RC traffic per internal node.
spine-lookup-key: forall k v. (eq: Eq k) => I64 -> k -> Spine k v -> Option v
spine-lookup-key d x s = case s of
  STip -> None
  SBin1 _ d2 k2 v2 l r ->
    if lt-i64 d d2 then spine-lookup-key d x l
    else if gt-i64 d d2 then spine-lookup-key d x r
    else if k2 == x then Some v2 else None
  SBinMany _ d2 b l r ->
    if lt-i64 d d2 then spine-lookup-key d x l
    else if gt-i64 d d2 then spine-lookup-key d x r
    else bucket-lookup x b

spine-insert: forall k v. (eq: Eq k) => I64 -> k -> v -> Spine k v -> Spine k v
spine-insert d x v s = case s of
  STip -> SBin1 1 d x v STip STip
  SBin1 h d2 k2 v2 l r ->
    if lt-i64 d d2 then
      let l1 = spine-insert d x v l in
      let hl = spine-height l1 in
      let hr = spine-height r in
      if lt-i64 (wrapping-add-i64 hr 1) hl then spine-rotate-right1 d2 k2 v2 l1 r
      else SBin1 (wrapping-add-i64 1 (if lt-i64 hl hr then hr else hl)) d2 k2 v2 l1 r
    else if gt-i64 d d2 then
      let r1 = spine-insert d x v r in
      let hl = spine-height l in
      let hr = spine-height r1 in
      if lt-i64 (wrapping-add-i64 hl 1) hr then spine-rotate-left1 d2 k2 v2 l r1
      else SBin1 (wrapping-add-i64 1 (if lt-i64 hl hr then hr else hl)) d2 k2 v2 l r1
    else if k2 == x then SBin1 h d2 x v l r
    else SBinMany h d2 (Cons (x, v) (Cons (k2, v2) Nil)) l r
  SBinMany h d2 b l r ->
    if lt-i64 d d2 then spine-balance-many d2 b (spine-insert d x v l) r
    else if gt-i64 d d2 then spine-balance-many d2 b l (spine-insert d x v r)
    else SBinMany h d2 (bucket-insert x v b) l r

| Insert only if `x` is not already present (preserves earlier-pair-wins
in a single tail-recursive pass for `hash-map-from-pairs`). Branch-sunk
Perceus drop-specialization reuses unique nodes in-place on every balanced
recursive level while returning `s` directly with zero allocations on an
existing key.
spine-insert-if-absent: forall k v. (eq: Eq k) => I64 -> k -> v -> Spine k v -> Spine k v
spine-insert-if-absent d x v s = case s of
  STip -> SBin1 1 d x v STip STip
  SBin1 h d2 k2 v2 l r ->
    if lt-i64 d d2 then
      let l1 = spine-insert-if-absent d x v l in
      let hl = spine-height l1 in
      let hr = spine-height r in
      if lt-i64 (wrapping-add-i64 hr 1) hl then spine-rotate-right1 d2 k2 v2 l1 r
      else SBin1 (wrapping-add-i64 1 (if lt-i64 hl hr then hr else hl)) d2 k2 v2 l1 r
    else if gt-i64 d d2 then
      let r1 = spine-insert-if-absent d x v r in
      let hl = spine-height l in
      let hr = spine-height r1 in
      if lt-i64 (wrapping-add-i64 hl 1) hr then spine-rotate-left1 d2 k2 v2 l r1
      else SBin1 (wrapping-add-i64 1 (if lt-i64 hl hr then hr else hl)) d2 k2 v2 l r1
    else if k2 == x then s
    else SBinMany h d2 (Cons (x, v) (Cons (k2, v2) Nil)) l r
  SBinMany h d2 b l r ->
    if lt-i64 d d2 then spine-balance-many d2 b (spine-insert-if-absent d x v l) r
    else if gt-i64 d d2 then spine-balance-many d2 b l (spine-insert-if-absent d x v r)
    else SBinMany h d2 (bucket-insert-if-absent x v b) l r

| Insert or combine (`f new old`) on a shared key without a separate lookup.
spine-insert-with: forall k v. (eq: Eq k) => (v -> v -> v) -> I64 -> k -> v -> Spine k v -> Spine k v
spine-insert-with f d x v s = case s of
  STip -> SBin1 1 d x v STip STip
  SBin1 h d2 k2 v2 l r ->
    if lt-i64 d d2 then
      let l1 = spine-insert-with f d x v l in
      let hl = spine-height l1 in
      let hr = spine-height r in
      if lt-i64 (wrapping-add-i64 hr 1) hl then spine-rotate-right1 d2 k2 v2 l1 r
      else SBin1 (wrapping-add-i64 1 (if lt-i64 hl hr then hr else hl)) d2 k2 v2 l1 r
    else if gt-i64 d d2 then
      let r1 = spine-insert-with f d x v r in
      let hl = spine-height l in
      let hr = spine-height r1 in
      if lt-i64 (wrapping-add-i64 hl 1) hr then spine-rotate-left1 d2 k2 v2 l r1
      else SBin1 (wrapping-add-i64 1 (if lt-i64 hl hr then hr else hl)) d2 k2 v2 l r1
    else if k2 == x then SBin1 h d2 x (f v v2) l r
    else SBinMany h d2 (Cons (x, v) (Cons (k2, v2) Nil)) l r
  SBinMany h d2 b l r ->
    if lt-i64 d d2 then spine-balance-many d2 b (spine-insert-with f d x v l) r
    else if gt-i64 d d2 then spine-balance-many d2 b l (spine-insert-with f d x v r)
    else SBinMany h d2 (bucket-insert-with f x v b) l r

hash-map-empty: forall k v. HashMap k v
hash-map-empty = HashMap STip

hash-map-lookup: forall k v. (h: Hash k, eq: Eq k) => k -> HashMap k v -> Option v
hash-map-lookup x m = case m of
  HashMap s -> spine-lookup-key (digest-key (hash x)) x s

hash-map-insert: forall k v. (h: Hash k, eq: Eq k) => k -> v -> HashMap k v -> HashMap k v
hash-map-insert x v m = case m of
  HashMap s -> HashMap (spine-insert (digest-key (hash x)) x v s)

Pairs fold in from the head, so an EARLIER pair wins a repeated
key, like Data.Map's `map-from-pairs`. Tail-recursive in O(1) stack.
hash-map-from-pairs: forall k v. (h: Hash k, eq: Eq k) => List (k, v) -> HashMap k v
hash-map-from-pairs kvs = HashMap (from-pairs-loop kvs STip)

from-pairs-loop: forall k v. (h: Hash k, eq: Eq k) => List (k, v) -> Spine k v -> Spine k v
from-pairs-loop kvs acc = case kvs of
  Nil -> acc
  Cons p ps -> case p of
    (a, b) -> from-pairs-loop ps (spine-insert-if-absent (digest-key (hash a)) a b acc)

Removal: the bucket loses the key's entry, a 1-element collision
bucket demotes back to `SBin1`, and an empty bucket drops its digest
node from the spine, so deleting every key leaves `STip`.
hash-map-delete: forall k v. (h: Hash k, eq: Eq k) => k -> HashMap k v -> HashMap k v
hash-map-delete x m = case m of
  HashMap s -> HashMap (spine-delete-key (digest-key (hash x)) x s)

spine-delete-key: forall k v. (eq: Eq k) => I64 -> k -> Spine k v -> Spine k v
spine-delete-key d x s = case s of
  STip -> STip
  SBin1 _ d2 k2 v2 l r ->
    if lt-i64 d d2 then
      let l1 = spine-delete-key d x l in
      let hl = spine-height l1 in
      let hr = spine-height r in
      if lt-i64 (wrapping-add-i64 hl 1) hr then spine-rotate-left1 d2 k2 v2 l1 r
      else SBin1 (wrapping-add-i64 1 (if lt-i64 hl hr then hr else hl)) d2 k2 v2 l1 r
    else if gt-i64 d d2 then
      let r1 = spine-delete-key d x r in
      let hl = spine-height l in
      let hr = spine-height r1 in
      if lt-i64 (wrapping-add-i64 hr 1) hl then spine-rotate-right1 d2 k2 v2 l r1
      else SBin1 (wrapping-add-i64 1 (if lt-i64 hl hr then hr else hl)) d2 k2 v2 l r1
    else if k2 == x then spine-glue l r
    else s
  SBinMany h d2 b l r ->
    if lt-i64 d d2 then spine-balance-many d2 b (spine-delete-key d x l) r
    else if gt-i64 d d2 then spine-balance-many d2 b l (spine-delete-key d x r)
    else spine-drop-digest h d2 (bucket-delete x b) l r

spine-drop-digest: forall k v. I64 -> I64 -> List (k, v) -> Spine k v -> Spine k v -> Spine k v
spine-drop-digest h d b l r = case b of
  Nil -> spine-glue l r
  Cons p ps -> case ps of
    Nil -> case p of
      (k1, v1) -> SBin1 h d k1 v1 l r
    Cons _ _ -> SBinMany h d b l r

Rejoin two spines where every digest of `l` is below every digest of `r`.
spine-glue: forall k v. Spine k v -> Spine k v -> Spine k v
spine-glue l r = case l of
  STip -> r
  _ -> case r of
    STip -> l
    _ -> case spine-min-node r of
      STip -> l
      SBin1 _ d k v _ _ -> spine-balance1 d k v l (spine-delete-min r)
      SBinMany _ d b _ _ -> spine-balance-many d b l (spine-delete-min r)

Return the leftmost node's payload without boxing Option/Tuple wrappers.
spine-min-node: forall k v. Spine k v -> Spine k v
spine-min-node s = case s of
  STip -> STip
  SBin1 _ d k v l _ -> case l of
    STip -> SBin1 1 d k v STip STip
    _ -> spine-min-node l
  SBinMany _ d b l _ -> case l of
    STip -> SBinMany 1 d b STip STip
    _ -> spine-min-node l

Delete the leftmost node with Perceus unique-reuse intact at every level.
spine-delete-min: forall k v. Spine k v -> Spine k v
spine-delete-min s = case s of
  STip -> STip
  SBin1 _ d k v l r -> case l of
    STip -> r
    _ ->
      let l1 = spine-delete-min l in
      let hl = spine-height l1 in
      let hr = spine-height r in
      if lt-i64 (wrapping-add-i64 hl 1) hr then spine-rotate-left1 d k v l1 r
      else SBin1 (wrapping-add-i64 1 (if lt-i64 hl hr then hr else hl)) d k v l1 r
  SBinMany _ d b l r -> case l of
    STip -> r
    _ -> spine-balance-many d b (spine-delete-min l) r

-----------------------------------------------------------------
Views, size, union, map, filter, fold.
-----------------------------------------------------------------

hash-map-to-list: forall k v. HashMap k v -> List (k, v)
hash-map-to-list m = case m of
  HashMap s -> spine-to-list-into s Nil

spine-to-list-into: forall k v. Spine k v -> List (k, v) -> List (k, v)
spine-to-list-into s acc = case s of
  STip -> acc
  SBin1 _ _ k v l r -> spine-to-list-into l (Cons (k, v) (spine-to-list-into r acc))
  SBinMany _ _ b l r -> spine-to-list-into l (entry-append-into b (spine-to-list-into r acc))

entry-append-into: forall k v. List (k, v) -> List (k, v) -> List (k, v)
entry-append-into b acc = case b of
  Nil -> acc
  Cons e es -> Cons e (entry-append-into es acc)

hash-map-keys: forall k v. HashMap k v -> List k
hash-map-keys m = case m of
  HashMap s -> spine-keys-into s Nil

spine-keys-into: forall k v. Spine k v -> List k -> List k
spine-keys-into s acc = case s of
  STip -> acc
  SBin1 _ _ k _ l r -> spine-keys-into l (Cons k (spine-keys-into r acc))
  SBinMany _ _ b l r -> spine-keys-into l (bucket-keys-into b (spine-keys-into r acc))

bucket-keys-into: forall k v. List (k, v) -> List k -> List k
bucket-keys-into b acc = case b of
  Nil -> acc
  Cons e es -> case e of
    (k, _) -> Cons k (bucket-keys-into es acc)

hash-map-values: forall k v. HashMap k v -> List v
hash-map-values m = case m of
  HashMap s -> spine-values-into s Nil

spine-values-into: forall k v. Spine k v -> List v -> List v
spine-values-into s acc = case s of
  STip -> acc
  SBin1 _ _ _ v l r -> spine-values-into l (Cons v (spine-values-into r acc))
  SBinMany _ _ b l r -> spine-values-into l (bucket-values-into b (spine-values-into r acc))

bucket-values-into: forall k v. List (k, v) -> List v -> List v
bucket-values-into b acc = case b of
  Nil -> acc
  Cons e es -> case e of
    (_, v) -> Cons v (bucket-values-into es acc)

The entry count, accumulated in an unboxed `I64` and boxed once.
hash-map-size: forall k v. HashMap k v -> Nat
hash-map-size m = case m of
  HashMap s ->
    let n = spine-size-i64 s 0 in
    if 0 <= n then nat-from-i64 n else 0

spine-size-i64: forall k v. Spine k v -> I64 -> I64
spine-size-i64 s acc = case s of
  STip -> acc
  SBin1 _ _ _ _ l r -> spine-size-i64 l (spine-size-i64 r (wrapping-add-i64 acc 1))
  SBinMany _ _ b l r -> spine-size-i64 l (spine-size-i64 r (bucket-len-i64 b acc))

bucket-len-i64: forall a. List a -> I64 -> I64
bucket-len-i64 xs acc = case xs of
  Nil -> acc
  Cons _ rest -> bucket-len-i64 rest (wrapping-add-i64 acc 1)

hash-map-is-empty: forall k v. HashMap k v -> Bool
hash-map-is-empty m = case m of
  HashMap s -> case s of
    STip -> True
    _ -> False

The LEFT map's value wins a shared key, reusing cached digests without
materializing an intermediate entry list or re-hashing keys.
hash-map-union: forall k v. (h: Hash k, eq: Eq k) => HashMap k v -> HashMap k v -> HashMap k v
hash-map-union a b = case a of
  HashMap sa -> case b of
    HashMap sb -> HashMap (spine-union-into sa sb)

spine-union-into: forall k v. (eq: Eq k) => Spine k v -> Spine k v -> Spine k v
spine-union-into s dst = case s of
  STip -> dst
  SBin1 _ d k v l r ->
    let d1 = spine-union-into l dst in
    let d2 = spine-insert d k v d1 in
    spine-union-into r d2
  SBinMany _ d b l r ->
    let d1 = spine-union-into l dst in
    let d2 = bucket-insert-all d b d1 in
    spine-union-into r d2

bucket-insert-all: forall k v. (eq: Eq k) => I64 -> List (k, v) -> Spine k v -> Spine k v
bucket-insert-all d es dst = case es of
  Nil -> dst
  Cons e rest -> case e of
    (k, v) -> bucket-insert-all d rest (spine-insert d k v dst)

Combine shared keys with `f left right`, reusing cached digests.
hash-map-union-with: forall k v. (h: Hash k, eq: Eq k) => (v -> v -> v) -> HashMap k v -> HashMap k v -> HashMap k v
hash-map-union-with f a b = case a of
  HashMap sa -> case b of
    HashMap sb -> HashMap (spine-union-with-into f sa sb)

spine-union-with-into: forall k v. (eq: Eq k) => (v -> v -> v) -> Spine k v -> Spine k v -> Spine k v
spine-union-with-into f s dst = case s of
  STip -> dst
  SBin1 _ d k v l r ->
    let d1 = spine-union-with-into f l dst in
    let d2 = spine-insert-with f d k v d1 in
    spine-union-with-into f r d2
  SBinMany _ d b l r ->
    let d1 = spine-union-with-into f l dst in
    let d2 = bucket-insert-with-all f d b d1 in
    spine-union-with-into f r d2

bucket-insert-with-all: forall k v. (eq: Eq k) => (v -> v -> v) -> I64 -> List (k, v) -> Spine k v -> Spine k v
bucket-insert-with-all f d es dst = case es of
  Nil -> dst
  Cons e rest -> case e of
    (k, v) -> bucket-insert-with-all f d rest (spine-insert-with f d k v dst)

Rewrite values in place without changing structure or cached heights.
hash-map-map: forall k v w. (v -> w) -> HashMap k v -> HashMap k w
hash-map-map f m = case m of
  HashMap s -> HashMap (spine-map f s)

spine-map: forall k v w. (v -> w) -> Spine k v -> Spine k w
spine-map f s = case s of
  STip -> STip
  SBin1 h d k v l r -> SBin1 h d k (f v) (spine-map f l) (spine-map f r)
  SBinMany h d b l r -> SBinMany h d (bucket-map f b) (spine-map f l) (spine-map f r)

bucket-map: forall k v w. (v -> w) -> List (k, v) -> List (k, w)
bucket-map f b = case b of
  Nil -> Nil
  Cons e es -> case e of
    (k, v) -> Cons (k, f v) (bucket-map f es)

Keep entries accepted by `p`, traversing the spine directly and reusing
cached digests without allocating an intermediate list.
hash-map-filter: forall k v. (h: Hash k, eq: Eq k) => (k -> v -> Bool) -> HashMap k v -> HashMap k v
hash-map-filter p m = case m of
  HashMap s -> HashMap (spine-filter-into p s STip)

spine-filter-into: forall k v. (eq: Eq k) => (k -> v -> Bool) -> Spine k v -> Spine k v -> Spine k v
spine-filter-into p s acc = case s of
  STip -> acc
  SBin1 _ d k v l r ->
    let a1 = spine-filter-into p l acc in
    let a2 = if p k v then spine-insert d k v a1 else a1 in
    spine-filter-into p r a2
  SBinMany _ d b l r ->
    let a1 = spine-filter-into p l acc in
    let a2 = bucket-filter-into p d b a1 in
    spine-filter-into p r a2

bucket-filter-into: forall k v. (eq: Eq k) => (k -> v -> Bool) -> I64 -> List (k, v) -> Spine k v -> Spine k v
bucket-filter-into p d es acc = case es of
  Nil -> acc
  Cons e rest -> case e of
    (k, v) ->
      let acc1 = if p k v then spine-insert d k v acc else acc in
      bucket-filter-into p d rest acc1

A RIGHT fold in `hash-map-to-list`'s order.
hash-map-fold: forall k v b. (k -> v -> b -> b) -> b -> HashMap k v -> b
hash-map-fold f z m = case m of
  HashMap s -> spine-fold f z s

spine-fold: forall k v b. (k -> v -> b -> b) -> b -> Spine k v -> b
spine-fold f z s = case s of
  STip -> z
  SBin1 _ _ k v l r -> spine-fold f (f k v (spine-fold f z r)) l
  SBinMany _ _ b l r -> spine-fold f (bucket-fold f (spine-fold f z r) b) l

bucket-fold: forall k v b. (k -> v -> b -> b) -> b -> List (k, v) -> b
bucket-fold f z b = case b of
  Nil -> z
  Cons e es -> case e of
    (k, v) -> f k v (bucket-fold f z es)

Map literals at `HashMap` (surface grammar local amendments
section 10).
instance FromMap_HashMap k v: (h: Hash k, eq: Eq k) => FromMap (HashMap k v) k v
  from-map kvs = hash-map-from-pairs kvs

-----------------------------------------------------------------
Monomorphic zero-dictionary specializations for `String` and `Nat` keys.
Eliminate `Hash_String.mk`/`Eq_String.mk`/`Hash_Nat.mk`/`Eq_Nat.mk`
dictionary passing and indirect `@__apply` dispatch on hot maps.
-----------------------------------------------------------------

bucket-lookup-str: forall v. String -> List (String, v) -> Option v
bucket-lookup-str x b = case b of
  Nil -> None
  Cons p ps -> case p of
    (k2, v2) -> if eq-i64 (string-compare k2 x) 0 then Some v2 else bucket-lookup-str x ps

bucket-insert-str: forall v. String -> v -> List (String, v) -> List (String, v)
bucket-insert-str x v b = case b of
  Nil -> Cons (x, v) Nil
  Cons p ps -> case p of
    (k2, _) -> if eq-i64 (string-compare k2 x) 0 then Cons (x, v) ps else Cons p (bucket-insert-str x v ps)

bucket-delete-str: forall v. String -> List (String, v) -> List (String, v)
bucket-delete-str x b = case b of
  Nil -> Nil
  Cons p ps -> case p of
    (k2, _) -> if eq-i64 (string-compare k2 x) 0 then ps else Cons p (bucket-delete-str x ps)

spine-lookup-str: forall v. I64 -> String -> Spine String v -> Option v
spine-lookup-str d x s = case s of
  STip -> None
  SBin1 _ d2 k2 v2 l r ->
    if lt-i64 d d2 then spine-lookup-str d x l
    else if gt-i64 d d2 then spine-lookup-str d x r
    else if eq-i64 (string-compare k2 x) 0 then Some v2 else None
  SBinMany _ d2 b l r ->
    if lt-i64 d d2 then spine-lookup-str d x l
    else if gt-i64 d d2 then spine-lookup-str d x r
    else bucket-lookup-str x b

spine-insert-str: forall v. I64 -> String -> v -> Spine String v -> Spine String v
spine-insert-str d x v s = case s of
  STip -> SBin1 1 d x v STip STip
  SBin1 h d2 k2 v2 l r ->
    if lt-i64 d d2 then
      let l1 = spine-insert-str d x v l in
      let hl = spine-height l1 in
      let hr = spine-height r in
      if lt-i64 (wrapping-add-i64 hr 1) hl then spine-rotate-right1 d2 k2 v2 l1 r
      else SBin1 (wrapping-add-i64 1 (if lt-i64 hl hr then hr else hl)) d2 k2 v2 l1 r
    else if gt-i64 d d2 then
      let r1 = spine-insert-str d x v r in
      let hl = spine-height l in
      let hr = spine-height r1 in
      if lt-i64 (wrapping-add-i64 hl 1) hr then spine-rotate-left1 d2 k2 v2 l r1
      else SBin1 (wrapping-add-i64 1 (if lt-i64 hl hr then hr else hl)) d2 k2 v2 l r1
    else if eq-i64 (string-compare k2 x) 0 then SBin1 h d2 x v l r
    else SBinMany h d2 (Cons (x, v) (Cons (k2, v2) Nil)) l r
  SBinMany h d2 b l r ->
    if lt-i64 d d2 then spine-balance-many d2 b (spine-insert-str d x v l) r
    else if gt-i64 d d2 then spine-balance-many d2 b l (spine-insert-str d x v r)
    else SBinMany h d2 (bucket-insert-str x v b) l r

spine-delete-str: forall v. I64 -> String -> Spine String v -> Spine String v
spine-delete-str d x s = case s of
  STip -> STip
  SBin1 _ d2 k2 v2 l r ->
    if lt-i64 d d2 then
      let l1 = spine-delete-str d x l in
      let hl = spine-height l1 in
      let hr = spine-height r in
      if lt-i64 (wrapping-add-i64 hl 1) hr then spine-rotate-left1 d2 k2 v2 l1 r
      else SBin1 (wrapping-add-i64 1 (if lt-i64 hl hr then hr else hl)) d2 k2 v2 l1 r
    else if gt-i64 d d2 then
      let r1 = spine-delete-str d x r in
      let hl = spine-height l in
      let hr = spine-height r1 in
      if lt-i64 (wrapping-add-i64 hr 1) hl then spine-rotate-right1 d2 k2 v2 l r1
      else SBin1 (wrapping-add-i64 1 (if lt-i64 hl hr then hr else hl)) d2 k2 v2 l r1
    else if eq-i64 (string-compare k2 x) 0 then spine-glue l r
    else s
  SBinMany h d2 b l r ->
    if lt-i64 d d2 then spine-balance-many d2 b (spine-delete-str d x l) r
    else if gt-i64 d d2 then spine-balance-many d2 b l (spine-delete-str d x r)
    else spine-drop-digest h d2 (bucket-delete-str x b) l r

hash-map-lookup-str: forall v. String -> HashMap String v -> Option v
hash-map-lookup-str x m = case m of
  HashMap s -> spine-lookup-str (digest-key (hash x)) x s

hash-map-insert-str: forall v. String -> v -> HashMap String v -> HashMap String v
hash-map-insert-str x v m = case m of
  HashMap s -> HashMap (spine-insert-str (digest-key (hash x)) x v s)

hash-map-delete-str: forall v. String -> HashMap String v -> HashMap String v
hash-map-delete-str x m = case m of
  HashMap s -> HashMap (spine-delete-str (digest-key (hash x)) x s)

bucket-lookup-nat: forall v. Nat -> List (Nat, v) -> Option v
bucket-lookup-nat x b = case b of
  Nil -> None
  Cons p ps -> case p of
    (k2, v2) -> if eq-i64 (nat-cmp k2 x) 0 then Some v2 else bucket-lookup-nat x ps

bucket-insert-nat: forall v. Nat -> v -> List (Nat, v) -> List (Nat, v)
bucket-insert-nat x v b = case b of
  Nil -> Cons (x, v) Nil
  Cons p ps -> case p of
    (k2, _) -> if eq-i64 (nat-cmp k2 x) 0 then Cons (x, v) ps else Cons p (bucket-insert-nat x v ps)

bucket-delete-nat: forall v. Nat -> List (Nat, v) -> List (Nat, v)
bucket-delete-nat x b = case b of
  Nil -> Nil
  Cons p ps -> case p of
    (k2, _) -> if eq-i64 (nat-cmp k2 x) 0 then ps else Cons p (bucket-delete-nat x ps)

spine-lookup-nat: forall v. I64 -> Nat -> Spine Nat v -> Option v
spine-lookup-nat d x s = case s of
  STip -> None
  SBin1 _ d2 k2 v2 l r ->
    if lt-i64 d d2 then spine-lookup-nat d x l
    else if gt-i64 d d2 then spine-lookup-nat d x r
    else if eq-i64 (nat-cmp k2 x) 0 then Some v2 else None
  SBinMany _ d2 b l r ->
    if lt-i64 d d2 then spine-lookup-nat d x l
    else if gt-i64 d d2 then spine-lookup-nat d x r
    else bucket-lookup-nat x b

spine-insert-nat: forall v. I64 -> Nat -> v -> Spine Nat v -> Spine Nat v
spine-insert-nat d x v s = case s of
  STip -> SBin1 1 d x v STip STip
  SBin1 h d2 k2 v2 l r ->
    if lt-i64 d d2 then
      let l1 = spine-insert-nat d x v l in
      let hl = spine-height l1 in
      let hr = spine-height r in
      if lt-i64 (wrapping-add-i64 hr 1) hl then spine-rotate-right1 d2 k2 v2 l1 r
      else SBin1 (wrapping-add-i64 1 (if lt-i64 hl hr then hr else hl)) d2 k2 v2 l1 r
    else if gt-i64 d d2 then
      let r1 = spine-insert-nat d x v r in
      let hl = spine-height l in
      let hr = spine-height r1 in
      if lt-i64 (wrapping-add-i64 hl 1) hr then spine-rotate-left1 d2 k2 v2 l r1
      else SBin1 (wrapping-add-i64 1 (if lt-i64 hl hr then hr else hl)) d2 k2 v2 l r1
    else if eq-i64 (nat-cmp k2 x) 0 then SBin1 h d2 x v l r
    else SBinMany h d2 (Cons (x, v) (Cons (k2, v2) Nil)) l r
  SBinMany h d2 b l r ->
    if lt-i64 d d2 then spine-balance-many d2 b (spine-insert-nat d x v l) r
    else if gt-i64 d d2 then spine-balance-many d2 b l (spine-insert-nat d x v r)
    else SBinMany h d2 (bucket-insert-nat x v b) l r

spine-delete-nat: forall v. I64 -> Nat -> Spine Nat v -> Spine Nat v
spine-delete-nat d x s = case s of
  STip -> STip
  SBin1 _ d2 k2 v2 l r ->
    if lt-i64 d d2 then
      let l1 = spine-delete-nat d x l in
      let hl = spine-height l1 in
      let hr = spine-height r in
      if lt-i64 (wrapping-add-i64 hl 1) hr then spine-rotate-left1 d2 k2 v2 l1 r
      else SBin1 (wrapping-add-i64 1 (if lt-i64 hl hr then hr else hl)) d2 k2 v2 l1 r
    else if gt-i64 d d2 then
      let r1 = spine-delete-nat d x r in
      let hl = spine-height l in
      let hr = spine-height r1 in
      if lt-i64 (wrapping-add-i64 hr 1) hl then spine-rotate-right1 d2 k2 v2 l r1
      else SBin1 (wrapping-add-i64 1 (if lt-i64 hl hr then hr else hl)) d2 k2 v2 l r1
    else if eq-i64 (nat-cmp k2 x) 0 then spine-glue l r
    else s
  SBinMany h d2 b l r ->
    if lt-i64 d d2 then spine-balance-many d2 b (spine-delete-nat d x l) r
    else if gt-i64 d d2 then spine-balance-many d2 b l (spine-delete-nat d x r)
    else spine-drop-digest h d2 (bucket-delete-nat x b) l r

hash-map-lookup-nat: forall v. Nat -> HashMap Nat v -> Option v
hash-map-lookup-nat x m = case m of
  HashMap s -> spine-lookup-nat (digest-key (hash x)) x s

hash-map-insert-nat: forall v. Nat -> v -> HashMap Nat v -> HashMap Nat v
hash-map-insert-nat x v m = case m of
  HashMap s -> HashMap (spine-insert-nat (digest-key (hash x)) x v s)

hash-map-delete-nat: forall v. Nat -> HashMap Nat v -> HashMap Nat v
hash-map-delete-nat x m = case m of
  HashMap s -> HashMap (spine-delete-nat (digest-key (hash x)) x s)

</details>

<details class="doc-synopsis"><summary>Synopsis (22 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-HashMap">HashMap</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">HashMap</strong> <span class="tok-variable">k</span> <span class="tok-variable">v</span></code></li><li><a class="syn-name" href="#v-hash-map-delete">hash-map-delete</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hash-map-delete</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). (h: data/hash.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash/#c-Hash" title="Hash">Hash</a> k, eq: relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> k) =&gt; (k -&gt; ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v) -&gt; (data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v)))</code></li><li><a class="syn-name" href="#v-hash-map-delete-nat">hash-map-delete-nat</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hash-map-delete-nat</strong> :: forall (v: <span class="tok-constructor">Type</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> v) -&gt; (data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> v)))</code></li><li><a class="syn-name" href="#v-hash-map-delete-str">hash-map-delete-str</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hash-map-delete-str</strong> :: forall (v: <span class="tok-constructor">Type</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> v) -&gt; (data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> v)))</code></li><li><a class="syn-name" href="#v-hash-map-empty">hash-map-empty</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hash-map-empty</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). (data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v)</code></li><li><a class="syn-name" href="#v-hash-map-filter">hash-map-filter</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hash-map-filter</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). (h: data/hash.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash/#c-Hash" title="Hash">Hash</a> k, eq: relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> k) =&gt; ((k -&gt; (v -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)) -&gt; ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v) -&gt; (data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v)))</code></li><li><a class="syn-name" href="#v-hash-map-fold">hash-map-fold</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hash-map-fold</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((k -&gt; (v -&gt; (b -&gt; b))) -&gt; (b -&gt; ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v) -&gt; b)))</code></li><li><a class="syn-name" href="#v-hash-map-from-pairs">hash-map-from-pairs</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hash-map-from-pairs</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). (h: data/hash.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash/#c-Hash" title="Hash">Hash</a> k, eq: relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> k) =&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (k, v)) -&gt; (data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v))</code></li><li><a class="syn-name" href="#v-hash-map-insert">hash-map-insert</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hash-map-insert</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). (h: data/hash.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash/#c-Hash" title="Hash">Hash</a> k, eq: relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> k) =&gt; (k -&gt; (v -&gt; ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v) -&gt; (data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v))))</code></li><li><a class="syn-name" href="#v-hash-map-insert-nat">hash-map-insert-nat</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hash-map-insert-nat</strong> :: forall (v: <span class="tok-constructor">Type</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (v -&gt; ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> v) -&gt; (data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> v))))</code></li><li><a class="syn-name" href="#v-hash-map-insert-str">hash-map-insert-str</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hash-map-insert-str</strong> :: forall (v: <span class="tok-constructor">Type</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (v -&gt; ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> v) -&gt; (data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> v))))</code></li><li><a class="syn-name" href="#v-hash-map-is-empty">hash-map-is-empty</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hash-map-is-empty</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)</code></li><li><a class="syn-name" href="#v-hash-map-keys">hash-map-keys</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hash-map-keys</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> k))</code></li><li><a class="syn-name" href="#v-hash-map-lookup">hash-map-lookup</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hash-map-lookup</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). (h: data/hash.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash/#c-Hash" title="Hash">Hash</a> k, eq: relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> k) =&gt; (k -&gt; ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> v)))</code></li><li><a class="syn-name" href="#v-hash-map-lookup-nat">hash-map-lookup-nat</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hash-map-lookup-nat</strong> :: forall (v: <span class="tok-constructor">Type</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> v) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> v)))</code></li><li><a class="syn-name" href="#v-hash-map-lookup-str">hash-map-lookup-str</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hash-map-lookup-str</strong> :: forall (v: <span class="tok-constructor">Type</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> v) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> v)))</code></li><li><a class="syn-name" href="#v-hash-map-map">hash-map-map</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hash-map-map</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>) (w: <span class="tok-constructor">Type</span>). ((v -&gt; w) -&gt; ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v) -&gt; (data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k w)))</code></li><li><a class="syn-name" href="#v-hash-map-size">hash-map-size</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hash-map-size</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)</code></li><li><a class="syn-name" href="#v-hash-map-to-list">hash-map-to-list</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hash-map-to-list</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (k, v)))</code></li><li><a class="syn-name" href="#v-hash-map-union">hash-map-union</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hash-map-union</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). (h: data/hash.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash/#c-Hash" title="Hash">Hash</a> k, eq: relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> k) =&gt; ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v) -&gt; ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v) -&gt; (data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v)))</code></li><li><a class="syn-name" href="#v-hash-map-union-with">hash-map-union-with</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hash-map-union-with</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). (h: data/hash.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash/#c-Hash" title="Hash">Hash</a> k, eq: relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> k) =&gt; ((v -&gt; (v -&gt; v)) -&gt; ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v) -&gt; ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v) -&gt; (data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v))))</code></li><li><a class="syn-name" href="#v-hash-map-values">hash-map-values</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hash-map-values</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> v))</code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-HashMap">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">HashMap</strong> <span class="tok-variable">k</span> <span class="tok-variable">v</span></code><span class="doc-sig-links"><a href="#t-HashMap" title="Permalink">#</a><a href="/packages/stdlib/data/hash-map/source/#L64" title="View source at line 64">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Constructors</h4><ul><li id="k-HashMap"><code><strong class="tok-constructor">HashMap</strong> :: forall k v. (data/hash-map.<span class="tok-constructor">Spine</span> k v -&gt; data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v)</code></li></ul></div>
<details class="doc-instances"><summary>Instances (1)</summary><ul><li><code>data/from-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/from-map/#c-FromMap" title="FromMap">FromMap</a> ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k) v) k v</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/hash-map/#instances">data/hash-map</a></span></li></ul></details>
</div>
</article>

# Values

<article class="doc-entry" id="v-hash-map-delete">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hash-map-delete</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). (h: data/hash.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash/#c-Hash" title="Hash">Hash</a> k, eq: relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> k) =&gt; (k -&gt; ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v) -&gt; (data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v)))</code><span class="doc-sig-links"><a href="#v-hash-map-delete" title="Permalink">#</a><a href="/packages/stdlib/data/hash-map/source/#L354" title="View source at line 354">Source</a></span></div>
<div class="doc-body">

Removal: the bucket loses the key's entry, a 1-element collision
bucket demotes back to `SBin1`, and an empty bucket drops its digest
node from the spine, so deleting every key leaves `STip`.

</div>
</article>

<article class="doc-entry" id="v-hash-map-delete-nat">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hash-map-delete-nat</strong> :: forall (v: <span class="tok-constructor">Type</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> v) -&gt; (data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> v)))</code><span class="doc-sig-links"><a href="#v-hash-map-delete-nat" title="Permalink">#</a><a href="/packages/stdlib/data/hash-map/source/#L794" title="View source at line 794">Source</a></span></div>
</article>

<article class="doc-entry" id="v-hash-map-delete-str">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hash-map-delete-str</strong> :: forall (v: <span class="tok-constructor">Type</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> v) -&gt; (data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> v)))</code><span class="doc-sig-links"><a href="#v-hash-map-delete-str" title="Permalink">#</a><a href="/packages/stdlib/data/hash-map/source/#L706" title="View source at line 706">Source</a></span></div>
</article>

<article class="doc-entry" id="v-hash-map-empty">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hash-map-empty</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). (data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v)</code><span class="doc-sig-links"><a href="#v-hash-map-empty" title="Permalink">#</a><a href="/packages/stdlib/data/hash-map/source/#L329" title="View source at line 329">Source</a></span></div>
</article>

<article class="doc-entry" id="v-hash-map-filter">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hash-map-filter</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). (h: data/hash.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash/#c-Hash" title="Hash">Hash</a> k, eq: relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> k) =&gt; ((k -&gt; (v -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)) -&gt; ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v) -&gt; (data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v)))</code><span class="doc-sig-links"><a href="#v-hash-map-filter" title="Permalink">#</a><a href="/packages/stdlib/data/hash-map/source/#L570" title="View source at line 570">Source</a></span></div>
<div class="doc-body">

Keep entries accepted by `p`, traversing the spine directly and reusing
cached digests without allocating an intermediate list.

</div>
</article>

<article class="doc-entry" id="v-hash-map-fold">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hash-map-fold</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). ((k -&gt; (v -&gt; (b -&gt; b))) -&gt; (b -&gt; ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v) -&gt; b)))</code><span class="doc-sig-links"><a href="#v-hash-map-fold" title="Permalink">#</a><a href="/packages/stdlib/data/hash-map/source/#L595" title="View source at line 595">Source</a></span></div>
<div class="doc-body">

A RIGHT fold in `hash-map-to-list`'s order.

</div>
</article>

<article class="doc-entry" id="v-hash-map-from-pairs">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hash-map-from-pairs</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). (h: data/hash.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash/#c-Hash" title="Hash">Hash</a> k, eq: relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> k) =&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (k, v)) -&gt; (data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v))</code><span class="doc-sig-links"><a href="#v-hash-map-from-pairs" title="Permalink">#</a><a href="/packages/stdlib/data/hash-map/source/#L342" title="View source at line 342">Source</a></span></div>
<div class="doc-body">

Pairs fold in from the head, so an EARLIER pair wins a repeated
key, like Data.Map's `map-from-pairs`. Tail-recursive in O(1) stack.

</div>
</article>

<article class="doc-entry" id="v-hash-map-insert">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hash-map-insert</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). (h: data/hash.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash/#c-Hash" title="Hash">Hash</a> k, eq: relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> k) =&gt; (k -&gt; (v -&gt; ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v) -&gt; (data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v))))</code><span class="doc-sig-links"><a href="#v-hash-map-insert" title="Permalink">#</a><a href="/packages/stdlib/data/hash-map/source/#L336" title="View source at line 336">Source</a></span></div>
</article>

<article class="doc-entry" id="v-hash-map-insert-nat">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hash-map-insert-nat</strong> :: forall (v: <span class="tok-constructor">Type</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (v -&gt; ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> v) -&gt; (data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> v))))</code><span class="doc-sig-links"><a href="#v-hash-map-insert-nat" title="Permalink">#</a><a href="/packages/stdlib/data/hash-map/source/#L790" title="View source at line 790">Source</a></span></div>
</article>

<article class="doc-entry" id="v-hash-map-insert-str">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hash-map-insert-str</strong> :: forall (v: <span class="tok-constructor">Type</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (v -&gt; ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> v) -&gt; (data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> v))))</code><span class="doc-sig-links"><a href="#v-hash-map-insert-str" title="Permalink">#</a><a href="/packages/stdlib/data/hash-map/source/#L702" title="View source at line 702">Source</a></span></div>
</article>

<article class="doc-entry" id="v-hash-map-is-empty">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hash-map-is-empty</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)</code><span class="doc-sig-links"><a href="#v-hash-map-is-empty" title="Permalink">#</a><a href="/packages/stdlib/data/hash-map/source/#L496" title="View source at line 496">Source</a></span></div>
</article>

<article class="doc-entry" id="v-hash-map-keys">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hash-map-keys</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> k))</code><span class="doc-sig-links"><a href="#v-hash-map-keys" title="Permalink">#</a><a href="/packages/stdlib/data/hash-map/source/#L446" title="View source at line 446">Source</a></span></div>
</article>

<article class="doc-entry" id="v-hash-map-lookup">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hash-map-lookup</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). (h: data/hash.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash/#c-Hash" title="Hash">Hash</a> k, eq: relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> k) =&gt; (k -&gt; ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> v)))</code><span class="doc-sig-links"><a href="#v-hash-map-lookup" title="Permalink">#</a><a href="/packages/stdlib/data/hash-map/source/#L332" title="View source at line 332">Source</a></span></div>
</article>

<article class="doc-entry" id="v-hash-map-lookup-nat">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hash-map-lookup-nat</strong> :: forall (v: <span class="tok-constructor">Type</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> v) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> v)))</code><span class="doc-sig-links"><a href="#v-hash-map-lookup-nat" title="Permalink">#</a><a href="/packages/stdlib/data/hash-map/source/#L786" title="View source at line 786">Source</a></span></div>
</article>

<article class="doc-entry" id="v-hash-map-lookup-str">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hash-map-lookup-str</strong> :: forall (v: <span class="tok-constructor">Type</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> v) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> v)))</code><span class="doc-sig-links"><a href="#v-hash-map-lookup-str" title="Permalink">#</a><a href="/packages/stdlib/data/hash-map/source/#L698" title="View source at line 698">Source</a></span></div>
</article>

<article class="doc-entry" id="v-hash-map-map">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hash-map-map</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>) (w: <span class="tok-constructor">Type</span>). ((v -&gt; w) -&gt; ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v) -&gt; (data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k w)))</code><span class="doc-sig-links"><a href="#v-hash-map-map" title="Permalink">#</a><a href="/packages/stdlib/data/hash-map/source/#L552" title="View source at line 552">Source</a></span></div>
<div class="doc-body">

Rewrite values in place without changing structure or cached heights.

</div>
</article>

<article class="doc-entry" id="v-hash-map-size">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hash-map-size</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)</code><span class="doc-sig-links"><a href="#v-hash-map-size" title="Permalink">#</a><a href="/packages/stdlib/data/hash-map/source/#L479" title="View source at line 479">Source</a></span></div>
<div class="doc-body">

The entry count, accumulated in an unboxed `I64` and boxed once.

</div>
</article>

<article class="doc-entry" id="v-hash-map-to-list">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hash-map-to-list</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (k, v)))</code><span class="doc-sig-links"><a href="#v-hash-map-to-list" title="Permalink">#</a><a href="/packages/stdlib/data/hash-map/source/#L431" title="View source at line 431">Source</a></span></div>
<div class="doc-body">

Views, size, union, map, filter, fold.

</div>
</article>

<article class="doc-entry" id="v-hash-map-union">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hash-map-union</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). (h: data/hash.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash/#c-Hash" title="Hash">Hash</a> k, eq: relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> k) =&gt; ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v) -&gt; ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v) -&gt; (data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v)))</code><span class="doc-sig-links"><a href="#v-hash-map-union" title="Permalink">#</a><a href="/packages/stdlib/data/hash-map/source/#L504" title="View source at line 504">Source</a></span></div>
<div class="doc-body">

The LEFT map's value wins a shared key, reusing cached digests without
materializing an intermediate entry list or re-hashing keys.

</div>
</article>

<article class="doc-entry" id="v-hash-map-union-with">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hash-map-union-with</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). (h: data/hash.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash/#c-Hash" title="Hash">Hash</a> k, eq: relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> k) =&gt; ((v -&gt; (v -&gt; v)) -&gt; ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v) -&gt; ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v) -&gt; (data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v))))</code><span class="doc-sig-links"><a href="#v-hash-map-union-with" title="Permalink">#</a><a href="/packages/stdlib/data/hash-map/source/#L528" title="View source at line 528">Source</a></span></div>
<div class="doc-body">

Combine shared keys with `f left right`, reusing cached digests.

</div>
</article>

<article class="doc-entry" id="v-hash-map-values">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hash-map-values</strong> :: forall (k: <span class="tok-constructor">Type</span>) (v: <span class="tok-constructor">Type</span>). ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k v) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> v))</code><span class="doc-sig-links"><a href="#v-hash-map-values" title="Permalink">#</a><a href="/packages/stdlib/data/hash-map/source/#L462" title="View source at line 462">Source</a></span></div>
</article>

# Instances

Exported checked instances declared in this module. For law checking, see [rewrites and optimization](../reference/12-rewrites-and-optimization.md).

<ul class="doc-module-instances">
<li id="i-FromMap_HashMap"><code>data/from-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/from-map/#c-FromMap" title="FromMap">FromMap</a> ((data/hash-map.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash-map/#t-HashMap" title="HashMap">HashMap</a> k) v) k v</code> <span class="doc-inst-meta">Implicit · <code>data/hash-map.FromMap_HashMap</code></span><div class="doc-child-prose">Map literals at HashMap (surface grammar local amendments section 10).</div></li>
</ul>
