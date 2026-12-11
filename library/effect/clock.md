# effect/clock

Runtime monotonic and wall-clock readings under an I/O capability. Clocks are not ambient compile-time inputs.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import effect/clock</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/effect/clock/source/">View source</a><a href="/packages/search/?q=%2Beffect/clock">Search module</a><a href="/reference-sources/effect/clock.cinch" download="effect/clock.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [algebra/arithmetic](algebra/arithmetic.md), [data/machine](data/machine.md), [data/nat](data/nat.md), [data/option](data/option.md), [data/result](data/result.md), [relation/ord](relation/ord.md).

<details class="doc-notes"><summary>Module notes</summary>

Effect.Clock: the runtime clocks, durations and timeouts (P34).

The clock is a runtime capability (decision D45's determinism
rule): every reading carries the `[IO r]` effect and
performs `IO r`, so nothing ambient exists and a program's build
output cannot depend on when it compiles. Staging use is refused
outright rather than recorded: a `stage` body's row is pure and the
compile-time interpreter refuses foreign calls ("a foreign import
cannot run at compile time"), so no clock reading can enter a build
product (the env/capability precedent of example 05 records
declared inputs; the clock records nothing because it cannot
participate).

Durations are milliseconds (`Duration`), the unit the `IO r`
suspension (`ioSleep`) takes. `timeout` runs a delayed computation
under the P12 structured machinery and cancels it at the deadline:
the computation is watched by a sibling task whose failure at the
deadline cancels it (the `joinAllOrCancel` failure policy), and its
result is discarded if cancellation was requested during the run.
A value is returned only when the computation ran without observing
a cancellation request; at the deadline either outcome is allowed.
Cancellation is cooperative (concurrency specification section 4):
the computation is not killed, it observes the request at its next
suspension point.

Named refusals (boundaries this module deliberately does not
cross):
  compile-time readings: see above (D45; there is no staging path);
  pre-epoch or far-future wall times: `cinch_clock_wall_ns` clamps
    to `0..=i64::MAX` nanoseconds (the Unix epoch to the year 2262);
  killing a timed-out computation: P12 cancellation is cooperative;
  a work row wider than `{IO r, Cancel r}`: the worked shape is the
    delayed computation (sleeps and observes cancellation); wider
    rows need the checker's row-variable unification to carry
    labels through a rigid tail, which it currently drops (see the
    report), so `timeout` states its worked row exactly.

Module scheme (design/base-library.md): `Effect.*` is the effect
system's vocabulary.

import algebra/arithmetic
import data/machine
import data/nat
import data/option
import data/result
import relation/ord

export Duration, duration-from-millis, duration-millis, monotonic-elapsed
export clock-monotonic-ns, clock-wall-ns
export Timeout, TimedOut, Finished, timeout


A length of time in milliseconds.
data Duration
  | Duration: U64 -> Duration

duration-from-millis: U64 -> Duration
duration-from-millis ms = Duration ms

duration-millis: Duration -> U64
duration-millis d = case d of
  Duration ms -> ms

The time between two monotonic readings (the first earlier):
milliseconds, truncated. A duration is never negative, so readings
passed in the other order measure zero.
monotonic-elapsed: U64 -> U64 -> Duration
monotonic-elapsed t0 t1 = Duration (div-u64 (saturating-sub-u64 t1 t0) 1000000)

The runtime clock words behind the capability (`seed/runtime/
src/platform.rs`, the `cinch_clock_*` externs). Both readings are
clamped by the runtime to `0..=i64::MAX` (a duration since the
origin or the epoch, saturated; a wall clock before the epoch reads
0), so their declared range is the runtime's own guarantee.
foreign import ccall "cinch_clock_monotonic_ns" raw-monotonic-ns: forall r. [IO r] InRange 0 9223372036854775807 I64
foreign import ccall "cinch_clock_wall_ns" raw-wall-ns: forall r. [IO r] InRange 0 9223372036854775807 I64

Nanoseconds since an arbitrary origin: non-decreasing across
calls (two readings never go backwards).
clock-monotonic-ns: forall r. [IO r] U64
clock-monotonic-ns = wrapping-i64-to-u64 (raw-monotonic-ns)

Nanoseconds since the Unix epoch (the clamped range above).
clock-wall-ns: forall r. [IO r] U64
clock-wall-ns = wrapping-i64-to-u64 (raw-wall-ns)

Exact private conversion from `U64` to `Nat` for Stage-0 `ioSleep`.
nat-from-u64: U64 -> Nat
nat-from-u64 w = case checked-u64-to-i64 w of
  Some i -> if 0 <= i then nat-from-i64 i else 0
  None ->
    let hi = u32-to-nat (wrapping-u64-to-u32 (wrapping-shr-u64 w 32)) in
    let lo = u32-to-nat (wrapping-u64-to-u32 w) in
    nat-add (nat-mul hi 4294967296) lo

The outcome of a computation raced against its deadline: it
finished (`Finished x`), or the deadline fired first and cancelled
it (`TimedOut`).
data Timeout a
  | TimedOut: Timeout a
  | Finished: a -> Timeout a

The computation under the deadline: it runs on a task of the
scope. Its value is delivered as the join's first failure (which
is what cancels the watchdog sibling); if cancellation was
observed during the run, the value is discarded and the timeout
is reported instead.
#[diverges]
worker-body: forall r a. ( [IO r, Cancel r] a) %1 -> [IO r, Cancel r] Result (Timeout a) Unit
worker-body work = case work of
  x -> case pollCancel () of
    True -> Err TimedOut
    False -> Err (Finished x)

The watchdog: it sleeps out the deadline and fails with the
timeout, which cancels the sibling computation (the `joinAllOrCancel`
failure policy). A sibling that finished first has already
cancelled this task, so its early return is never observed as a
completion.
watchdog-body: forall r a. Duration -> [IO r, Cancel r] Result (Timeout a) Unit
watchdog-body d = case ioSleep (nat-from-u64 (duration-millis d)) of
  _ -> Err TimedOut

Both task bodies end in `Err`, so the join can only report the
first one observed: the computation's `Finished` or the watchdog's
`TimedOut`.
#[diverges]
run-timeout: forall r a. Duration -> ( [IO r, Cancel r] a) %1 -> [Async r, IO r, Cancel r] Result (Timeout a) (Unit, Unit)
run-timeout d work = withScope $ \s -> do
  h <- spawn s (\() -> worker-body work)
  h2 <- spawn s (\() -> watchdog-body d)
  joinAllOrCancel s h h2

Run `work` under the deadline `d`: `Finished` its value when it
ran first, `TimedOut` when the deadline fired first and cancelled
it (the worked shape and its boundary above).
#[diverges]
timeout: forall r a. Duration -> ( [IO r, Cancel r] a) %1 -> [Async r, IO r, Cancel r] Timeout a
timeout d work = case run-timeout d work of
  Ok _ -> TimedOut
  Err o -> o

</details>

<details class="doc-synopsis" open><summary>Synopsis (8 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-Duration">Duration</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Duration</strong></code></li><li><a class="syn-name" href="#t-Timeout">Timeout</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Timeout</strong> <span class="tok-variable">a</span></code></li><li><a class="syn-name" href="#v-clock-monotonic-ns">clock-monotonic-ns</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">clock-monotonic-ns</strong> :: forall (r: <span class="tok-constructor">Region</span>). ([<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>)</code></li><li><a class="syn-name" href="#v-clock-wall-ns">clock-wall-ns</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">clock-wall-ns</strong> :: forall (r: <span class="tok-constructor">Region</span>). ([<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>)</code></li><li><a class="syn-name" href="#v-duration-from-millis">duration-from-millis</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">duration-from-millis</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; effect/clock.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/clock/#t-Duration" title="Duration">Duration</a>)</code></li><li><a class="syn-name" href="#v-duration-millis">duration-millis</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">duration-millis</strong> :: (effect/clock.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/clock/#t-Duration" title="Duration">Duration</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>)</code></li><li><a class="syn-name" href="#v-monotonic-elapsed">monotonic-elapsed</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">monotonic-elapsed</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; effect/clock.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/clock/#t-Duration" title="Duration">Duration</a>))</code></li><li><a class="syn-name" href="#v-timeout">timeout</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">timeout</strong> :: forall (r: <span class="tok-constructor">Region</span>) (a: <span class="tok-constructor">Type</span>). (effect/clock.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/clock/#t-Duration" title="Duration">Duration</a> -&gt; (([<a class="doc-type-link tok-constructor" href="/reference/13-concurrency-and-runtime/" title="Cancel">Cancel</a> r, <a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] a) %1 -&gt; [<a class="doc-type-link tok-constructor" href="/reference/13-concurrency-and-runtime/" title="Async">Async</a> r, <a class="doc-type-link tok-constructor" href="/reference/13-concurrency-and-runtime/" title="Cancel">Cancel</a> r, <a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (effect/clock.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/clock/#t-Timeout" title="Timeout">Timeout</a> a)))</code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-Duration">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Duration</strong></code><span class="doc-sig-links"><a href="#t-Duration" title="Permalink">#</a><a href="/packages/stdlib/effect/clock/source/#L54" title="View source at line 54">Source</a></span></div>
<div class="doc-body">

A length of time in milliseconds.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Duration"><code><strong class="tok-constructor">Duration</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; effect/clock.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/clock/#t-Duration" title="Duration">Duration</a>)</code></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-Timeout">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Timeout</strong> <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#t-Timeout" title="Permalink">#</a><a href="/packages/stdlib/effect/clock/source/#L99" title="View source at line 99">Source</a></span></div>
<div class="doc-body">

The outcome of a computation raced against its deadline: it
finished (`Finished x`), or the deadline fired first and cancelled
it (`TimedOut`).

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-TimedOut"><code><strong class="tok-constructor">TimedOut</strong> :: forall a. effect/clock.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/clock/#t-Timeout" title="Timeout">Timeout</a> a</code></li><li id="k-Finished"><code><strong class="tok-constructor">Finished</strong> :: forall a. (a -&gt; effect/clock.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/clock/#t-Timeout" title="Timeout">Timeout</a> a)</code></li></ul></div>
</div>
</article>

# Values

<article class="doc-entry" id="v-clock-monotonic-ns">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">clock-monotonic-ns</strong> :: forall (r: <span class="tok-constructor">Region</span>). ([<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>)</code><span class="doc-sig-links"><a href="#v-clock-monotonic-ns" title="Permalink">#</a><a href="/packages/stdlib/effect/clock/source/#L80" title="View source at line 80">Source</a></span></div>
<div class="doc-body">

Nanoseconds since an arbitrary origin: non-decreasing across
calls (two readings never go backwards).

</div>
</article>

<article class="doc-entry" id="v-clock-wall-ns">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">clock-wall-ns</strong> :: forall (r: <span class="tok-constructor">Region</span>). ([<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>)</code><span class="doc-sig-links"><a href="#v-clock-wall-ns" title="Permalink">#</a><a href="/packages/stdlib/effect/clock/source/#L84" title="View source at line 84">Source</a></span></div>
<div class="doc-body">

Nanoseconds since the Unix epoch (the clamped range above).

</div>
</article>

<article class="doc-entry" id="v-duration-from-millis">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">duration-from-millis</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; effect/clock.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/clock/#t-Duration" title="Duration">Duration</a>)</code><span class="doc-sig-links"><a href="#v-duration-from-millis" title="Permalink">#</a><a href="/packages/stdlib/effect/clock/source/#L57" title="View source at line 57">Source</a></span></div>
</article>

<article class="doc-entry" id="v-duration-millis">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">duration-millis</strong> :: (effect/clock.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/clock/#t-Duration" title="Duration">Duration</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>)</code><span class="doc-sig-links"><a href="#v-duration-millis" title="Permalink">#</a><a href="/packages/stdlib/effect/clock/source/#L60" title="View source at line 60">Source</a></span></div>
</article>

<article class="doc-entry" id="v-monotonic-elapsed">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">monotonic-elapsed</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; effect/clock.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/clock/#t-Duration" title="Duration">Duration</a>))</code><span class="doc-sig-links"><a href="#v-monotonic-elapsed" title="Permalink">#</a><a href="/packages/stdlib/effect/clock/source/#L67" title="View source at line 67">Source</a></span></div>
<div class="doc-body">

The time between two monotonic readings (the first earlier):
milliseconds, truncated. A duration is never negative, so readings
passed in the other order measure zero.

</div>
</article>

<article class="doc-entry" id="v-timeout">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">timeout</strong> :: forall (r: <span class="tok-constructor">Region</span>) (a: <span class="tok-constructor">Type</span>). (effect/clock.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/clock/#t-Duration" title="Duration">Duration</a> -&gt; (([<a class="doc-type-link tok-constructor" href="/reference/13-concurrency-and-runtime/" title="Cancel">Cancel</a> r, <a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] a) %1 -&gt; [<a class="doc-type-link tok-constructor" href="/reference/13-concurrency-and-runtime/" title="Async">Async</a> r, <a class="doc-type-link tok-constructor" href="/reference/13-concurrency-and-runtime/" title="Cancel">Cancel</a> r, <a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (effect/clock.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/clock/#t-Timeout" title="Timeout">Timeout</a> a)))</code><span class="doc-sig-links"><a href="#v-timeout" title="Permalink">#</a><a href="/packages/stdlib/effect/clock/source/#L138" title="View source at line 138">Source</a></span></div>
<div class="doc-body">

Run `work` under the deadline `d`: `Finished` its value when it
ran first, `TimedOut` when the deadline fired first and cancelled
it (the worked shape and its boundary above).

</div>
</article>
