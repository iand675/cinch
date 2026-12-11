# data/symbol

Interned symbols: one word per name cell, identity equality, lexicographic spelling order, and String conversions.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import data/symbol</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/data/symbol/source/">View source</a><a href="/packages/search/?q=%2Bdata/symbol">Search module</a><a href="/reference-sources/data/symbol.cinch" download="data/symbol.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [data/bytes](data/bytes.md), [data/hash](data/hash.md), [data/string](data/string.md), [text/show](text/show.md).

<details class="doc-notes"><summary>Module notes</summary>

Data.Symbol: interned symbols.

`Symbol` is a core runtime type (primitive types specification section
9): one word, a handle to a process-wide interned name cell. Two
equal names are the same cell, so `Eq` is identity (an O(1) pointer
test) and `Ord` is lexicographic by name (deterministic across runs;
never insertion order). `Show` prints `'foo`. Nothing here exposes a
cell address as data: the foreign boundary takes `sym-name` (or
`Bytes`), and the type has no C counterpart.

Literals are constants first: `'foo` interns at compile time and is
emitted as a constant (the P14 constant-emission path), and `intern`
of an equal name at runtime resolves to the same cell (the runtime
table is keyed by name). Symbol literal patterns test identity.

Module scheme (design/base-library.md): the type's home carries its
instance family (the `Eq`, `Ord` and `Show` instances over the
runtime cells).

import data/bytes
import data/hash
import data/string
import text/show

export intern, sym-name


The runtime cells (`seed/runtime/src/sym.rs`): the intrinsic
layer speaks `Bytes` and the raw -1/0/1 comparison immediate (the
`natCmp` convention); the surface conversions below are the
section 9 signatures.
foreign import ccall "cinch.runtime.symIntern" sym-intern-bytes: Bytes -> Symbol
foreign import ccall "cinch.runtime.symName" sym-name-bytes: Symbol -> Bytes
foreign import ccall "cinch.runtime.symEq" sym-eq: Symbol -> Symbol -> Bool
foreign import ccall "cinch.runtime.symCmp" sym-cmp: Symbol -> Symbol -> I64

The prelude surface of section 9.
intern: String -> Symbol
intern s = sym-intern-bytes (string-to-bytes s)

sym-name: Symbol -> String
The runtime hands out a fresh buffer per call and the name is
valid UTF-8 (`intern` takes a `String`), so the `None` case is
unreachable; the safe conversion in copies (the string
immutability contract: the representation constructor is private).
sym-name s = case string-from-bytes (sym-name-bytes s) of
  Some n -> n
  None -> empty-string

`Eq` is identity: the same interned cell (section 9).
instance Eq_Symbol: Eq Symbol
  (==) x y = sym-eq x y
  (/=) x y = not (sym-eq x y)

`Ord` is lexicographic by name: `symCmp`'s immediate against 0
(the `natCmp`/`intCmp` reading), never the cell addresses.
instance Ord_Symbol: Ord Symbol
  (<) x y = lt-i64 (sym-cmp x y) 0
  (<=) x y = le-i64 (sym-cmp x y) 0
  (>) x y = gt-i64 (sym-cmp x y) 0
  (>=) x y = ge-i64 (sym-cmp x y) 0

`Show` prints `'foo` (section 9): the tick is `char-string '\''`
(raw ASCII 39), the name renders as itself.
instance Show_Symbol: Show Symbol
  show s = string-concat (char-string '\'') (sym-name s)

The digest is the interned name's bytes through the `Bytes`
instance (Data.Bytes owns the fold), read straight off the
intrinsic layer with no `String` in between. Interning keys on the
name, so two names equal under `Eq` are the same cell and hash
alike (the `Hash` law), and the digest never reads a cell address,
so it is deterministic across runs exactly as `Ord` is.

The cell's own word would be the stronger answer (identity is
already the `Eq`), but nothing here exposes a handle as data: the
type has no C counterpart and no `Symbol`-to-word conversion exists,
and inventing one to hash by address would buy only the weaker
property (addresses are not reproducible across runs).
`symName` hands out a fresh buffer per call, so a hash allocates
once.
instance Hash_Symbol: Hash Symbol
  hash s = hash (sym-name-bytes s)

</details>

<details class="doc-synopsis" open><summary>Synopsis (2 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#v-intern">intern</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">intern</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/symbol/" title="Symbol">Symbol</a>)</code></li><li><a class="syn-name" href="#v-sym-name">sym-name</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sym-name</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/symbol/" title="Symbol">Symbol</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code></li></ul>
</details>

# Values

<article class="doc-entry" id="v-intern">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">intern</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/symbol/" title="Symbol">Symbol</a>)</code><span class="doc-sig-links"><a href="#v-intern" title="Permalink">#</a><a href="/packages/stdlib/data/symbol/source/#L38" title="View source at line 38">Source</a></span></div>
<div class="doc-body">

The prelude surface of section 9.

</div>
</article>

<article class="doc-entry" id="v-sym-name">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sym-name</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/symbol/" title="Symbol">Symbol</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code><span class="doc-sig-links"><a href="#v-sym-name" title="Permalink">#</a><a href="/packages/stdlib/data/symbol/source/#L41" title="View source at line 41">Source</a></span></div>
</article>

# Instances

Exported checked instances declared in this module. For law checking, see [rewrites and optimization](../reference/12-rewrites-and-optimization.md).

<ul class="doc-module-instances">
<li id="i-Eq_Symbol"><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/symbol/" title="Symbol">Symbol</a></code> <span class="doc-inst-meta">Implicit · <code>data/symbol.Eq_Symbol</code></span><div class="doc-child-prose">Eq is identity: the same interned cell (section 9).</div></li>
<li id="i-Hash_Symbol"><code>data/hash.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/hash/#c-Hash" title="Hash">Hash</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/symbol/" title="Symbol">Symbol</a></code> <span class="doc-inst-meta">Implicit · <code>data/symbol.Hash_Symbol</code></span><div class="doc-child-prose">The digest is the interned name's bytes through the Bytes instance (Data.Bytes owns the fold), read straight off the intrinsic layer with no String in between.</div></li>
<li id="i-Ord_Symbol"><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/symbol/" title="Symbol">Symbol</a></code> <span class="doc-inst-meta">Implicit · <code>data/symbol.Ord_Symbol</code></span><div class="doc-child-prose">Ord is lexicographic by name: symCmp's immediate against 0 (the natCmp/intCmp reading), never the cell addresses.</div></li>
<li id="i-Show_Symbol"><code>text/show.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/show/#c-Show" title="Show">Show</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/symbol/" title="Symbol">Symbol</a></code> <span class="doc-inst-meta">Implicit · <code>data/symbol.Show_Symbol</code></span><div class="doc-child-prose">Show prints 'foo (section 9): the tick is char-string '\'' (raw ASCII 39), the name renders as itself.</div></li>
</ul>
