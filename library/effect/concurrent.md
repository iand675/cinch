# effect/concurrent

Shipped task/worker vocabulary supplementing the compiler-installed structured scope and join operations.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import effect/concurrent</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/effect/concurrent/source/">View source</a><a href="/packages/search/?q=%2Beffect/concurrent">Search module</a><a href="/reference-sources/effect/concurrent.cinch" download="effect/concurrent.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [data/bool](data/bool.md), [data/list](data/list.md), [data/machine](data/machine.md), [data/nat](data/nat.md), [data/option](data/option.md), [data/result](data/result.md), [relation/eq](relation/eq.md), [relation/ord](relation/ord.md).

<details class="doc-notes"><summary>Module notes</summary>

Effect.Concurrent: the structured concurrency worked vocabulary.

The worked vocabulary of the concurrency specification's `loadPair`
sketch (section 2). A `Request` names bytes to read from the
runtime's input source; `fetch` performs the read under `[IO r]`
capability and reports a short read as a `LoadError`. `withScope`,
`spawn`, `joinAllOrCancel` and the `IO r` operations (`ioWrite`,
`ioRead`, `ioSleep`, `pollCancel`) are builtin values with
compiler-known schemes, never foreign imports.

import data/list (List, Nil, Cons)
import data/machine (checked-u64-to-i64, u32-to-nat, wrapping-shr-u64, wrapping-u64-to-u32)
import data/nat (nat-div, nat-from-i64, nat-add, nat-mul)
import data/option (Option, Some, None)
import data/result
import data/bool (not)
import relation/eq (Eq, (==), (/=))
import relation/ord
export Request, LoadError, fetch
export par-both-scope, par-map-scope, par-for-each

u64-to-nat: U64 -> Nat
u64-to-nat w = case checked-u64-to-i64 w of
  Some i -> if 0 <= i then nat-from-i64 i else 0
  None ->
    let hi = u32-to-nat (wrapping-u64-to-u32 (wrapping-shr-u64 w 32)) in
    let lo = u32-to-nat (wrapping-u64-to-u32 w) in
    nat-add (nat-mul hi 4294967296) lo

Structured concurrency (concurrency specification, section 2): the
worked vocabulary of the spec's `loadPair` sketch. A `Request` names
bytes to read from the runtime's input source; `fetch` performs the
read under `[IO r]` and reports a short read as a
`LoadError`. `withScope`, `spawn`, `joinAllOrCancel` and the `IO r`
operations (`ioWrite`, `ioRead`, `ioSleep`, `pollCancel`) are builtin
values with compiler-known schemes, never foreign
imports.
data Request
  | Request: U64 -> Request

data LoadError
  | LoadError: U64 -> LoadError


instance Eq LoadError
  (==) (LoadError a) (LoadError b) = a == b
  (/=) a b = not (a == b)
#[diverges]
fetch: forall r. Request -> [IO r] Result LoadError Bytes
fetch (Request n) = case ioRead (u64-to-nat n) of
  None -> Err (LoadError 1)
  Some b -> Ok b

| Run two effectful computations concurrently inside a structured scope,
cancelling the sibling on `Err` and returning both results on `Ok`.
Unlike pure `parBoth`, `par-both-scope` admits `{MVar}`, `{STM}`, and
`{IO r}` and runs on the Tokio/Go work-stealing fiber scheduler.
#[diverges]
par-both-scope: forall r a b err e. (Concurrent e) => ( [..e] Result err a) %1 -> ( [..e] Result err b) %1 -> [Async r, IO r, Cancel r, ..e] Result err (a, b)
par-both-scope f g = withScope (\s ->
  let h1 = spawn s f in
  let h2 = spawn s g in
  joinAllOrCancel s h1 h2)

| Run a list of effectful tasks in parallel under structured concurrency.
Each step spawns the head task beside the walk over the rest, so every
task runs concurrently, results keep the input order, and the first
`Err` cancels the remaining siblings. The walk is structural on `tasks`.
Admits `{MVar}`, `{STM}`, and `{IO r}`.
par-map-scope: forall r a err e. (Concurrent e) => List ( [..e] Result err a) %1 -> [Async r, IO r, Cancel r, ..e] Result err (List a)
par-map-scope tasks = case tasks of
  Nil -> Ok Nil
  Cons t rest -> par-map-cons t rest

The head task and the rest arrive as linear parameters so each is
transferred into exactly one task.
par-map-cons: forall r a err e. (Concurrent e) => ( [..e] Result err a) %1 -> List ( [..e] Result err a) %1 -> [Async r, IO r, Cancel r, ..e] Result err (List a)
par-map-cons t rest =
  case withScope (\s ->
    let h1 = spawn s t in
    let h2 = spawn s (\() -> par-map-scope rest) in
    joinAllOrCancel s h1 h2) of
    Err err -> Err err
    Ok (y, ys) -> Ok (Cons y ys)

| Execute a list of effectful actions in parallel under structured
concurrency, cancelling siblings on first `Err`.
par-for-each: forall r err e. (Concurrent e) => List ( [..e] Result err Unit) %1 -> [Async r, IO r, Cancel r, ..e] Result err Unit
par-for-each tasks = case tasks of
  Nil -> Ok ()
  Cons t rest -> par-for-each-cons t rest

par-for-each-cons: forall r err e. (Concurrent e) => ( [..e] Result err Unit) %1 -> List ( [..e] Result err Unit) %1 -> [Async r, IO r, Cancel r, ..e] Result err Unit
par-for-each-cons t rest =
  case withScope (\s ->
    let h1 = spawn s t in
    let h2 = spawn s (\() -> par-for-each rest) in
    joinAllOrCancel s h1 h2) of
    Err err -> Err err
    Ok (_, _) -> Ok ()

</details>

<details class="doc-synopsis" open><summary>Synopsis (6 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-LoadError">LoadError</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">LoadError</strong></code></li><li><a class="syn-name" href="#t-Request">Request</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Request</strong></code></li><li><a class="syn-name" href="#v-fetch">fetch</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">fetch</strong> :: forall (r: <span class="tok-constructor">Region</span>). (effect/concurrent.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/#t-Request" title="Request">Request</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> effect/concurrent.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/#t-LoadError" title="LoadError">LoadError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))</code></li><li><a class="syn-name" href="#v-par-both-scope">par-both-scope</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">par-both-scope</strong> :: forall (r: <span class="tok-constructor">Region</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (err: <span class="tok-constructor">Type</span>) (e: <span class="tok-constructor">Row</span>). <span class="tok-constructor">Concurrent</span> e =&gt; (([..e] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> err a)) %1 -&gt; (([..e] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> err b)) %1 -&gt; [<a class="doc-type-link tok-constructor" href="/reference/13-concurrency-and-runtime/" title="Async">Async</a> r, <a class="doc-type-link tok-constructor" href="/reference/13-concurrency-and-runtime/" title="Cancel">Cancel</a> r, <a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r, ..e] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> err (a, b))))</code></li><li><a class="syn-name" href="#v-par-for-each">par-for-each</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">par-for-each</strong> :: forall (r: <span class="tok-constructor">Region</span>) (err: <span class="tok-constructor">Type</span>) (e: <span class="tok-constructor">Row</span>). <span class="tok-constructor">Concurrent</span> e =&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> ([..e] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> err <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))) %1 -&gt; [<a class="doc-type-link tok-constructor" href="/reference/13-concurrency-and-runtime/" title="Async">Async</a> r, <a class="doc-type-link tok-constructor" href="/reference/13-concurrency-and-runtime/" title="Cancel">Cancel</a> r, <a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r, ..e] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> err <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code></li><li><a class="syn-name" href="#v-par-map-scope">par-map-scope</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">par-map-scope</strong> :: forall (r: <span class="tok-constructor">Region</span>) (a: <span class="tok-constructor">Type</span>) (err: <span class="tok-constructor">Type</span>) (e: <span class="tok-constructor">Row</span>). <span class="tok-constructor">Concurrent</span> e =&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> ([..e] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> err a))) %1 -&gt; [<a class="doc-type-link tok-constructor" href="/reference/13-concurrency-and-runtime/" title="Async">Async</a> r, <a class="doc-type-link tok-constructor" href="/reference/13-concurrency-and-runtime/" title="Cancel">Cancel</a> r, <a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r, ..e] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> err (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)))</code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-LoadError">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">LoadError</strong></code><span class="doc-sig-links"><a href="#t-LoadError" title="Permalink">#</a><a href="/packages/stdlib/effect/concurrent/source/#L42" title="View source at line 42">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Constructors</h4><ul><li id="k-LoadError"><code><strong class="tok-constructor">LoadError</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; effect/concurrent.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/#t-LoadError" title="LoadError">LoadError</a>)</code></li></ul></div>
<details class="doc-instances"><summary>Instances (1)</summary><ul><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> effect/concurrent.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/#t-LoadError" title="LoadError">LoadError</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/effect/concurrent/#instances">effect/concurrent</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="t-Request">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Request</strong></code><span class="doc-sig-links"><a href="#t-Request" title="Permalink">#</a><a href="/packages/stdlib/effect/concurrent/source/#L38" title="View source at line 38">Source</a></span></div>
<div class="doc-body">

Structured concurrency (concurrency specification, section 2): the
worked vocabulary of the spec's `loadPair` sketch. A `Request` names
bytes to read from the runtime's input source; `fetch` performs the
read under `[IO r]` and reports a short read as a
`LoadError`. `withScope`, `spawn`, `joinAllOrCancel` and the `IO r`
operations (`ioWrite`, `ioRead`, `ioSleep`, `pollCancel`) are builtin
values with compiler-known schemes, never foreign
imports.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Request"><code><strong class="tok-constructor">Request</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; effect/concurrent.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/#t-Request" title="Request">Request</a>)</code></li></ul></div>
</div>
</article>

# Values

<article class="doc-entry" id="v-fetch">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">fetch</strong> :: forall (r: <span class="tok-constructor">Region</span>). (effect/concurrent.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/#t-Request" title="Request">Request</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> effect/concurrent.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/#t-LoadError" title="LoadError">LoadError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))</code><span class="doc-sig-links"><a href="#v-fetch" title="Permalink">#</a><a href="/packages/stdlib/effect/concurrent/source/#L49" title="View source at line 49">Source</a></span></div>
</article>

<article class="doc-entry" id="v-par-both-scope">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">par-both-scope</strong> :: forall (r: <span class="tok-constructor">Region</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (err: <span class="tok-constructor">Type</span>) (e: <span class="tok-constructor">Row</span>). <span class="tok-constructor">Concurrent</span> e =&gt; (([..e] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> err a)) %1 -&gt; (([..e] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> err b)) %1 -&gt; [<a class="doc-type-link tok-constructor" href="/reference/13-concurrency-and-runtime/" title="Async">Async</a> r, <a class="doc-type-link tok-constructor" href="/reference/13-concurrency-and-runtime/" title="Cancel">Cancel</a> r, <a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r, ..e] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> err (a, b))))</code><span class="doc-sig-links"><a href="#v-par-both-scope" title="Permalink">#</a><a href="/packages/stdlib/effect/concurrent/source/#L59" title="View source at line 59">Source</a></span></div>
<div class="doc-body">

Run two effectful computations concurrently inside a structured scope,
cancelling the sibling on `Err` and returning both results on `Ok`.
Unlike pure `parBoth`, `par-both-scope` admits `{MVar}`, `{STM}`, and
`{IO r}` and runs on the Tokio/Go work-stealing fiber scheduler.

</div>
</article>

<article class="doc-entry" id="v-par-for-each">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">par-for-each</strong> :: forall (r: <span class="tok-constructor">Region</span>) (err: <span class="tok-constructor">Type</span>) (e: <span class="tok-constructor">Row</span>). <span class="tok-constructor">Concurrent</span> e =&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> ([..e] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> err <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))) %1 -&gt; [<a class="doc-type-link tok-constructor" href="/reference/13-concurrency-and-runtime/" title="Async">Async</a> r, <a class="doc-type-link tok-constructor" href="/reference/13-concurrency-and-runtime/" title="Cancel">Cancel</a> r, <a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r, ..e] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> err <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code><span class="doc-sig-links"><a href="#v-par-for-each" title="Permalink">#</a><a href="/packages/stdlib/effect/concurrent/source/#L88" title="View source at line 88">Source</a></span></div>
<div class="doc-body">

Execute a list of effectful actions in parallel under structured
concurrency, cancelling siblings on first `Err`.

</div>
</article>

<article class="doc-entry" id="v-par-map-scope">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">par-map-scope</strong> :: forall (r: <span class="tok-constructor">Region</span>) (a: <span class="tok-constructor">Type</span>) (err: <span class="tok-constructor">Type</span>) (e: <span class="tok-constructor">Row</span>). <span class="tok-constructor">Concurrent</span> e =&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> ([..e] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> err a))) %1 -&gt; [<a class="doc-type-link tok-constructor" href="/reference/13-concurrency-and-runtime/" title="Async">Async</a> r, <a class="doc-type-link tok-constructor" href="/reference/13-concurrency-and-runtime/" title="Cancel">Cancel</a> r, <a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r, ..e] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> err (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> a)))</code><span class="doc-sig-links"><a href="#v-par-map-scope" title="Permalink">#</a><a href="/packages/stdlib/effect/concurrent/source/#L70" title="View source at line 70">Source</a></span></div>
<div class="doc-body">

Run a list of effectful tasks in parallel under structured concurrency.
Each step spawns the head task beside the walk over the rest, so every
task runs concurrently, results keep the input order, and the first
`Err` cancels the remaining siblings. The walk is structural on `tasks`.
Admits `{MVar}`, `{STM}`, and `{IO r}`.

</div>
</article>

# Instances

Exported checked instances declared in this module. For law checking, see [rewrites and optimization](../reference/12-rewrites-and-optimization.md).

<ul class="doc-module-instances">
<li id="i-_inst_45_1"><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> effect/concurrent.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/concurrent/#t-LoadError" title="LoadError">LoadError</a></code> <span class="doc-inst-meta">Implicit · <code>effect/concurrent._inst_45_1</code></span></li>
</ul>
