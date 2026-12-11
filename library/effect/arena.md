# effect/arena

Region-delimited bump arenas with O(1) fast escape (with-arena, arena-abort) and typed byte-budget boundaries (with-arena-budget, BudgetError).

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import effect/arena</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/effect/arena/source/">View source</a><a href="/packages/search/?q=%2Beffect/arena">Search module</a><a href="/reference-sources/effect/arena.cinch" download="effect/arena.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [data/core](data/core.md).

<details class="doc-notes"><summary>Module notes</summary>

Effect.Arena: region-delimited O(1) fast escape and typed heap budget boundary.

`with-arena` and `with-arena-budget` execute a pure computation inside a
dedicated bump arena scoped to an unforgeable region `r`. Calling
`arena-abort tok err` (or exceeding the byte cap in `with-arena-budget`)
jumps straight back to the prompt in O(1), reclaiming every arena chunk and
tracked allocation without leaking.

Static safety invariants enforced by the compiler:
  1. Region `r` is Rank-2 universally quantified, so `ArenaToken r e` cannot
     escape the arena scope.
  2. Return type `a` and error type `e` must be arena-escape-safe (scalars,
     `Bool`, `Unit`, `Int`, `Nat`, or nullary enums) so no arena pointer can
     outlive the arena.
  3. The callback closure cannot capture any linear (`%1`) binder.
  4. The callback arrow is pure (`->{}`), forbidding `Async`/`Spawn`/`IO`
     inside the O(1) jump extent.
import data/core (Result, Ok, Err)
export ArenaToken, BudgetError, Exhausted
export with-arena, with-arena-budget, arena-abort

| Typed error returned when an arena exceeds its byte budget.
data BudgetError
  | Exhausted: BudgetError

| Unforgeable region-indexed escape prompt token.
data ArenaToken (r: Region) e
  | MkArenaToken: I64 -> ArenaToken r e

foreign import ccall "cinch.runtime.arenaEscapeRun" prim-arena-escape-run: forall e a r. I64 -> (I64 -> a) -> (a -> r) -> (e -> r) -> (Unit -> r) -> r

foreign import ccall "cinch.runtime.arenaEscapeAbort" prim-arena-escape-abort: forall e a. I64 -> e -> a

| Run a pure computation in a fresh bump arena with O(1) `arena-abort`.
with-arena: forall e a. (forall (r: Region). ArenaToken r e -> a) -> Result e a
with-arena body =
  prim-arena-escape-run 0 (\h -> body (MkArenaToken h)) (\v -> Ok v) (\err -> Err err) (\u -> prim-arena-escape-abort 0 0)

| Run a pure computation in a bump arena capped at `budget-bytes` bytes.
Exceeding the budget escapes in O(1) with `Err Exhausted`.
with-arena-budget: forall a. I64 -> (forall (r: Region). ArenaToken r BudgetError -> a) -> Result BudgetError a
with-arena-budget budget-bytes body =
  prim-arena-escape-run budget-bytes (\h -> body (MkArenaToken h)) (\v -> Ok v) (\err -> Err err) (\u -> Err Exhausted)

| Escape in O(1) to the prompt owning `tok` with error value `err`.
arena-abort: forall (r: Region) e a. ArenaToken r e -> e -> a
arena-abort tok err = case tok of
  MkArenaToken h -> prim-arena-escape-abort h err

</details>

<details class="doc-synopsis" open><summary>Synopsis (5 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-ArenaToken">ArenaToken</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">ArenaToken</strong> (<span class="tok-variable">r</span> :: <span class="tok-constructor">Region</span>) <span class="tok-variable">e</span></code></li><li><a class="syn-name" href="#t-BudgetError">BudgetError</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">BudgetError</strong></code></li><li><a class="syn-name" href="#v-arena-abort">arena-abort</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">arena-abort</strong> :: forall (r: <span class="tok-constructor">Region</span>) (e: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). ((effect/arena.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/arena/#t-ArenaToken" title="ArenaToken">ArenaToken</a> r e) -&gt; (e -&gt; a))</code></li><li><a class="syn-name" href="#v-with-arena">with-arena</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">with-arena</strong> :: forall (e: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). ((forall (r: <span class="tok-constructor">Region</span>). ((effect/arena.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/arena/#t-ArenaToken" title="ArenaToken">ArenaToken</a> r e) -&gt; a)) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e a))</code></li><li><a class="syn-name" href="#v-with-arena-budget">with-arena-budget</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">with-arena-budget</strong> :: forall (a: <span class="tok-constructor">Type</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; ((forall (r: <span class="tok-constructor">Region</span>). ((effect/arena.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/arena/#t-ArenaToken" title="ArenaToken">ArenaToken</a> r effect/arena.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/arena/#t-BudgetError" title="BudgetError">BudgetError</a>) -&gt; a)) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> effect/arena.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/arena/#t-BudgetError" title="BudgetError">BudgetError</a> a)))</code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-ArenaToken">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">ArenaToken</strong> (<span class="tok-variable">r</span> :: <span class="tok-constructor">Region</span>) <span class="tok-variable">e</span></code><span class="doc-sig-links"><a href="#t-ArenaToken" title="Permalink">#</a><a href="/packages/stdlib/effect/arena/source/#L27" title="View source at line 27">Source</a></span></div>
<div class="doc-body">

Unforgeable region-indexed escape prompt token.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-MkArenaToken"><code><strong class="tok-constructor">MkArenaToken</strong> :: forall r e. (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; effect/arena.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/arena/#t-ArenaToken" title="ArenaToken">ArenaToken</a> r e)</code></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-BudgetError">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">BudgetError</strong></code><span class="doc-sig-links"><a href="#t-BudgetError" title="Permalink">#</a><a href="/packages/stdlib/effect/arena/source/#L23" title="View source at line 23">Source</a></span></div>
<div class="doc-body">

Typed error returned when an arena exceeds its byte budget.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Exhausted"><code><strong class="tok-constructor">Exhausted</strong> :: effect/arena.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/arena/#t-BudgetError" title="BudgetError">BudgetError</a></code></li></ul></div>
</div>
</article>

# Values

<article class="doc-entry" id="v-arena-abort">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">arena-abort</strong> :: forall (r: <span class="tok-constructor">Region</span>) (e: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). ((effect/arena.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/arena/#t-ArenaToken" title="ArenaToken">ArenaToken</a> r e) -&gt; (e -&gt; a))</code><span class="doc-sig-links"><a href="#v-arena-abort" title="Permalink">#</a><a href="/packages/stdlib/effect/arena/source/#L46" title="View source at line 46">Source</a></span></div>
<div class="doc-body">

Escape in O(1) to the prompt owning `tok` with error value `err`.

</div>
</article>

<article class="doc-entry" id="v-with-arena">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">with-arena</strong> :: forall (e: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). ((forall (r: <span class="tok-constructor">Region</span>). ((effect/arena.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/arena/#t-ArenaToken" title="ArenaToken">ArenaToken</a> r e) -&gt; a)) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> e a))</code><span class="doc-sig-links"><a href="#v-with-arena" title="Permalink">#</a><a href="/packages/stdlib/effect/arena/source/#L35" title="View source at line 35">Source</a></span></div>
<div class="doc-body">

Run a pure computation in a fresh bump arena with O(1) `arena-abort`.

</div>
</article>

<article class="doc-entry" id="v-with-arena-budget">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">with-arena-budget</strong> :: forall (a: <span class="tok-constructor">Type</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; ((forall (r: <span class="tok-constructor">Region</span>). ((effect/arena.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/arena/#t-ArenaToken" title="ArenaToken">ArenaToken</a> r effect/arena.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/arena/#t-BudgetError" title="BudgetError">BudgetError</a>) -&gt; a)) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> effect/arena.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/arena/#t-BudgetError" title="BudgetError">BudgetError</a> a)))</code><span class="doc-sig-links"><a href="#v-with-arena-budget" title="Permalink">#</a><a href="/packages/stdlib/effect/arena/source/#L41" title="View source at line 41">Source</a></span></div>
<div class="doc-body">

Run a pure computation in a bump arena capped at `budget-bytes` bytes.
Exceeding the budget escapes in O(1) with `Err Exhausted`.

</div>
</article>
