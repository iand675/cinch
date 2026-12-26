# Structured concurrency and runtime operation

Concurrent programs often fail through detached background tasks, dangling references, or unsynchronized shared state. Cinch prevents those bugs at compile time with lexically scoped task lifetimes, linear task handles, cooperative cancellation, and software transactional memory. Every task runs on an M:N green-thread scheduler with explicit memory bounds and deterministic reclamation.

# Scopes, tasks, and joins

Three compiler-installed operations form the structured concurrency surface:

```text
withScope:       (Scope r s -> [..e] a) -> [..e] a
spawn:           Concurrent eb => Scope r s -> ([eb] Result x a) -> [Async r, ..eb] Task s x a
joinAllOrCancel: Scope r s -> Task s x v %1 -> Task s x w %1 -> [Async r, Cancel r] Result x (v, w)
```

`Scope r s` binds the runtime identity and a fresh scope region, while `Task s x a` tracks the owning scope, failure type, and result type.

Every task body uses a `[eb] Result x a` computation type, so `spawn` auto-thunks the body without `(\() -> ...)` boilerplate, and requires `Concurrent eb` so captured handler evidence is safe to share across threads.

`withScope` supplies a scope token, `spawn` launches a child task and returns its linear handle, and `joinAllOrCancel` consumes one or more handles in order:

<!-- cinch:run exit=0 -->
```cinch
work: [Async r, Cancel r] Result LoadError (Nat, Nat)
work = withScope (\s -> do
  a <- spawn s (Ok 20)
  b <- spawn s (Ok 2)
  joinAllOrCancel s a b)

main: [Async r, Cancel r] Int
main = case work of
  Ok (a, b) -> if a * 10 + b == 202 then 0 else 1
  Err _ -> 2
```

`joinAllOrCancel` accepts one or more handles: joining one handle returns `Result x a`, and joining `n` handles returns a tuple result `Result x (a_1, ..., a_n)`. There is no detached wait primitive because a join group is fixed by the handles passed to the join.

Effect rows track concurrency obligations explicitly:

- `Async r`: introduced by `spawn` and `joinAllOrCancel`; permits concurrent interleaving without assuming multi-core fairness or latency bounds.
- `Cancel r`: introduced by `joinAllOrCancel` and cancellation checkpoints (`poll-cancel`, `sleep-or-cancel`, `recv-or-cancel`).

## Scope and linearity rules

| Invariant | Meaning | Check-time refusal |
| --- | --- | --- |
| Task handles are `%1` | Any binder whose type mentions `Task` is linear; forwarding helpers must mark it `%1`. | `a task handle must be consumed exactly once by its function: this argument position is %many` |
| Every handle is joined | Ignoring a bound handle fails checking rather than detaching silently. | `task handle h must be joined exactly once ... but it is never used` |
| Joined at most once | Passing a handle to a join twice duplicates a linear value. | `task handle h must be joined exactly once ... but it is used 2 time(s)` |
| No scope escape | The return type of `withScope` cannot mention scope region `s`. | ``region escape: a task handle or scope of region ... leaves its `withScope` `` |
| Rigid scope regions | Distinct `withScope` calls create distinct regions; outer handles cannot join inside an inner scope. | `regions do not match` |
| One-shot task frames | `%1` and `%aff` captures transfer into a task once, even under early cancellation. | `used 2 time(s)` / `must be used exactly once` |
| Scope-exit cleanup | As runtime defense in depth, any unjoined children are cancelled and awaited before scope exit. | not applicable |

# Cancellation and non-terminating tasks

Because functions in Cinch are **total by default**, total tasks spawned inside `withScope` or combinators such as `race` and `timeout` terminate cleanly with zero cancellation checks.

When a spawned task is marked `#[diverges]`, the checker admits it **only if** every reachable unbounded recursive cycle carries `Cancel r` and passes through an explicit cancellation checkpoint:

```text
poll-cancel:     [Cancel r] Bool
sleep-or-cancel: Nat -> [IO r, Cancel r] Unit
recv-or-cancel:  Channel a -> [Channel, Cancel r] Result RecvError a
```

An uncancellable `#[diverges]` loop inside `spawn` or a structured combinator is rejected at check time, and `%1` linear values cannot remain live across a cancellation checkpoint. Outside a cancelled join group, `poll-cancel` returns false.

Requesting cancellation and acknowledging it are distinct steps. When any sibling in `joinAllOrCancel` returns `Err`, the join signals cancellation to every remaining sibling and **waits for every sibling to clean up and return** before returning the first error.

Below, `spin` notices cancellation at `poll-cancel`, writes 'C' (byte 67), and returns `Ok 0`; only then does the join return `Err (LoadError 2)`:

<!-- cinch:run stdout="C" exit=0 -->
```cinch
import data/bytes as bytes

fill: InRange 0 255 Nat -> Bytes
fill v =
  let b = bytes/new 1
      _ = bytes/set b 0 v
  in b

put-byte: InRange 0 255 Nat -> [IO r] Unit
put-byte v = ioWrite (fill v)

#[diverges]
spin: [IO r, Cancel r] Result LoadError Nat
spin = case poll-cancel of
  True -> do
    put-byte 67
    Ok 0
  False -> do
    sleep-or-cancel 5
    spin

work: [Async r, IO r, Cancel r] Result LoadError (Nat, Nat)
work = withScope (\s -> do
  h <- spawn s (Err (LoadError 2))
  h2 <- spawn s spin
  joinAllOrCancel s h h2)

main: [Async r, IO r, Cancel r] Int
main = case work of
  Ok _ -> 1
  Err (LoadError c) -> if c == 2 then 0 else 3
```

## Scheduler, memory model, and blocking FFI

Tasks run as green fibers with dedicated stacks multiplexed across an OS worker pool sized by `CINCH_THREADS` (positive integer up to `256`, defaulting to available hardware parallelism). With `CINCH_THREADS=1`, tasks interleave cooperatively on the main thread at joins, cancellation checkpoints, and STM waits.

- **Cooperative suspension and migration.** Fibers yield only at joins, cancellation checkpoints, and STM `retry`, and may resume on a different OS thread after any suspension point.
- **Happens-before edges.** `spawn` establishes a happens-before edge into the child body, and joining establishes one back to the caller. Cancellation flags use sequential consistency.
- **Dischargeable `[Blocking]` FFI.** Standard library OS I/O uses non-blocking waits (`[IO r, Cancel r]`). Foreign calls that block an OS thread carry this label. Host entry points (such as `main` and foreign exports) admit it directly, whereas concurrent scopes require discharging it explicitly, and `#![profile("jpl")]` rejects raw blocking effects altogether:

| Helper | Type | Behavior |
| --- | --- | --- |
| `run-blocking` | `Concurrent e => [Blocking, ..e] a -> [Async r, ..e] a` | Runs the blocking call on an admitted blocking worker thread. |
| `run-blocking-with-cancel` | `Concurrent e => [IO r] Unit -> [Blocking, ..e] a -> [Async r, Cancel r, ..e] a` | Invokes the wake-up hook on cancellation while waiting on the blocking call. |
| `run-blocking-or-abandon` | `Share a => [Blocking] a -> [Async r, Cancel r] Option a` | Returns `None` on cancel without waiting (`Ref r` borrows forbidden; rejected under `#![profile("jpl")]`). |

- **Data parallelism (`ParSafe e`).** Parallel combinators such as `par-map` and `par-both` require `ParSafe e` so concurrent execution remains observationally deterministic.
- **WebAssembly.** On `wasm32`, the cooperative single-thread scheduler preserves the exact same suspension points, join protocol, and ownership checks.

# Capabilities and runtime identity

`Async r` and `Cancel r` share the runtime identity `r` of their enclosing `[IO r]` scope:

```cinch
work: [Async r, IO r, Cancel r] Result LoadError Nat
```

At an executable entry point (`main: [Async r, IO r, Cancel r] Int`), `r` is bound automatically as the program's root runtime identity. Distinct region identities never unify across task or module boundaries.

# Ownership across a task boundary

Because a spawned task executes concurrently with its parent and siblings, every captured value must be safe to share or uniquely transferred:

| Captured value | Allowed? | Rule / diagnostic |
| --- | --- | --- |
| `Copy` value | Yes | Duplicated freely into the task. |
| Shared `Ref` borrow | Yes | Readable for the duration of the enclosing scope. |
| `%1` value | Once | Transferred into one task; capturing in two tasks fails with `used 2 time(s)`. |
| Affine (`%aff`) thunk | Once | Moved into the task by ownership transfer. |
| `Bytes` buffer | Only with shareable evidence | Mutable by default; rejected with `is shared across tasks without shareable evidence`. |
| Exclusive `Mut` borrow | Never | `an exclusive Mut borrow cannot cross a task boundary`. |
| `Lazy` memo cell | Never | Single-threaded by construction; `a thread-shared memo cell cannot cross a task boundary`. |

Capture analysis sees through aliasing and wrapper closures so storing a closure or mutable buffer inside a structure never bypasses the check.

## Common check-time refusals

Passing a task handle to a non-linear (`%many`) sink fails checking:

<!-- cinch:reject contains="consumed exactly once" -->
```cinch
ignore-val: a -> Unit
ignore-val _ = ()

bad: [Async r, Cancel r] Unit
bad = withScope (\s -> ignore-val (spawn s (Ok 1)))

main: Int
main = 0
```

Returning a handle out of its `withScope` fails as a region escape:

<!-- cinch:reject contains="leaves its" -->
```cinch
bad: [Async r, Cancel r] Result LoadError Nat
bad = withScope (\s -> spawn s (Ok 1))

main: Int
main = 0
```

# Entry points, exit statuses, and runtime diagnostics

An executable entry module defines `main` with either a pure or effectful signature:

- `main: Int` for a pure program.
- `main: [..e] Int` for an effectful program.

The process exit code is the low 8 bits of the returned `Int` (so 300 becomes 44, and -1 becomes 255).

Command-line arguments after the entry file under `cinch run` reach `process/args` in `effect/process` (pass `--` before arguments starting with a dash; see [Chapter 01](01-using-the-compiler.md#entry-points-and-exit-statuses)).

Four exit statuses are reserved for runtime faults rather than application return values:

| Status | Meaning | stderr diagnostic |
| --- | --- | --- |
| `70` | `BlackHole` fault (re-entrant memo cell demand across a trust boundary) or failed pattern guard | None for `__cinch_blackhole` (calls `exit(70)` directly). |
| `71` | Generic runtime fault (`cinch_panic`) or internal compiler-bug trap | Fault message (internal traps start with `compiler bug:`). |
| `73` | Resource exhaustion (`Exhausted`: heap, stack, or threads) | `cinch: exhausted: heap (<n> bytes)`, `cinch: exhausted: stack`, or `cinch: exhausted: threads`. |
| `74` | Failed leak check under `CINCH_LEAK_CHECK=1` | `cinch-leak: live=<n> immortal=<n> leaked=<n>` with `leaked > 0`. |

Because an application can return any 8-bit integer, check stderr alongside the exit code and run `cinch check` separately to separate compile failures (exit `1`) from program exit codes.

## Runtime tuning and allocation tracing

Memory caps and reclamation diagnostics (such as `CINCH_HEAP_LIMIT` and `CINCH_LEAK_CHECK`) live in [Chapter 25](25-allocators.md#environment-variables), and build-time variables (such as `CINCH_CLANG` and `CINCH_STAGE_MODE`) live in [Chapter 01](01-using-the-compiler.md#environment-variables).

For example, this program allocates a three-element list and drops it before returning:

<!-- cinch:run exit=0 -->
```cinch
main: Int
main =
  let xs = [1, 2, 3]
  in case xs of
    _ -> 0
```

Running the compiled binary with leak and allocation reporting confirms all three list cells reclaim (`header-blocks=3`, `freed=3`, `live=0`):

```text
$ CINCH_LEAK_CHECK=1 CINCH_ALLOC_STATS=1 ./example
cinch-leak: live=0 immortal=0 leaked=0
cinch-alloc: blocks=9 bytes=284 peak=196 header-blocks=3 header-bytes=72 immortal=0 freed=3 live=0
```

Heap, stack, and thread exhaustion all exit `73` with one stderr line naming the exhausted resource.

## Native execution tracing and profiling

Run a compiled native Cinch executable with [the local profiler](../tooling/cinch_profile.py). The command uses Python 3.9+ and [Samply](https://github.com/mstange/samply) for CPU sampling. The runtime alone can capture tasks, waits and heap blocks. Capture is disabled by default.

```sh
# Start with the task timeline and sampled CPU stacks. Use a fresh directory per run.
tooling/cinch_profile.py record -o before -- ./worker input
tooling/cinch_profile.py record -o after -- ./worker input
tooling/cinch_profile.py diff before after

# Keep all in-process hooks disabled, or run the runtime without the native sampler.
tooling/cinch_profile.py record --cpu-only --rate 500 -o spin -- ./worker input
tooling/cinch_profile.py record --runtime-only --heap 65536 -o heap -- ./worker input
tooling/cinch_profile.py record --heap exact -o small -- ./small-reproducer

# Direct runtime capture works without Python or Samply.
OTEL_SERVICE_NAME=worker CINCH_OTEL_DIR=./capture CINCH_OTEL_HEAP=off ./worker input
tooling/cinch_profile.py summary capture
tooling/cinch_profile.py report capture -o capture.html
```

Open the recording's `index.html` locally. Select a signal, click a task and drag over a time interval. The cards summarize the full run. The graph and table show the selection. Click a frame to isolate a branch or use **Bottom up** to find callers of a hot leaf. The table counts a recursive function once per stack for inclusive cost. The CLI comparison reports absolute differences. Use the same input, flags, sampling rate and amount of work, and repeat noisy measurements. See the [reproducible benchmark](../benchmarks/runtime/README.md).

### Allocation and reuse

Start with `--heap 65536` on a representative run. **Allocated** weights stacks by bytes. **Blocks allocated** divides each observation's weight by the physical block size, so sampled counts are estimates and can be fractional. A leaf such as `data/core.Cons #1 · 24 B` describes the constructor at allocation, including its header. Tags are local to the type. The name describes the original allocation even when a later reuse changes the tag. **Native frames** shows the original stack, including allocator internals.

For a small reproducer, use `--heap exact`. **Freed within 1 ms** groups bytes by the allocation stack of blocks observed to die in less than one millisecond. Click the lifetime chart to see which allocations were still live at that point. Compare with peak and return snapshots. Flight recordings estimate churn and survivors within the retained window. Lost lifetimes disable those views. These measurements include recorder time. A long-lived cell can have held several different values.

#### Application constructors

Use the ordinary unstripped executable and the exact Stage 3 application LLVM text used to build it. Keep the `cinch.ctor` comments, which bind checked names to allocation results. The [worked example](../benchmarks/runtime/README.md#ownership-probes) builds `cells.ll` and `plain`.

```sh
tooling/cinch_profile.py application-map build/cells.ll --executable build/plain
tooling/cinch_profile.py record --runtime-only --heap 65536 -o sampled -- ./build/plain copies
# This also works for a recording made before the map existed.
tooling/cinch_profile.py report sampled --executable build/plain -o named.html
```

The map defaults to `build/plain.ctors.json`. Use `-o` for another location and pass that path with `--application-map` to `record`, `report`, `summary` or `unpack`. For replay, supply the original `--executable`. Its SHA-256 must match the map. Generating a map and rendering a report leave the executable and the recording untouched. New recordings with a map store `cinch.heap.constructor_name` during conversion. Click a name to filter its stacks. The report shows the share of recorded constructor bytes with names. Compare runs with the same coverage.

Both map commands support macOS arm64 and Linux x86-64 and arm64. Use the same Clang as the native `-O2` build and a DWARF line reader (`llvm-dwarfdump`, macOS `dwarfdump` or GNU `readelf` on Linux). Linux also uses `ld` to combine object sections. PIE executables work without `-rdynamic` when the recorded stack identifies both the recorder and allocator. Keep the ELF symbol table. Missing or ambiguous frames retain numeric labels such as `ctor #1`.

The tool compiles temporary objects to locate inlined allocation calls and verifies their machine code against the executable. It checks the call offset, allocator, physical block size and tag, including the larger headers used by application constructors with external descriptors. Naming adds no instructions to the program. Stack capture and optional ownership counters still have a cost. See [measurements and limitations](../benchmarks/runtime/README.md#constructor-names).

#### Ownership counters

For ownership analysis, make a **separate profiling executable** from the Stage 3 LLVM file. The bootstrap compiler uses generic branch labels and supports heap capture only for this analysis. The tool uses Clang and the matching base object and runtime archive. Defaults are the adjacent `.library.o` and the local release runtime. Use `--library` and `--runtime` to override them.

```sh
# Names and ownership counters together
tooling/cinch_profile.py instrument build/cells.ll --source benchmarks/runtime/ownership.cinch -o build/probed
tooling/cinch_profile.py record --runtime-only --heap exact -o unique -- ./build/probed unique
tooling/cinch_profile.py record --runtime-only --heap exact -o joined -- ./build/probed joined
tooling/cinch_profile.py diff unique joined -o changes.html
```

- `instrument` builds an application map from the LLVM text after inserting counters. Use `--no-constructor-names` to skip map creation. For convenience, `--constructors-only` links the original text and emits its map with no counters. Add the [library map](#precompiled-library-constructors) to include precompiled calls.
- **Cell reused** and **Fresh cell** count taken branches at recognized reuse guards. A non-exclusive reset is a separate observation. A fallback can be necessary for correctness. Inspect the input's other owners before changing code. For arrays, slots and bytes, probes compare the input and returned storage. Growth can require new storage even for a unique owner.
- **Request dup/drop** counts calls. Generated helper counters distinguish actual header updates and last drops. A fused increment can represent several references. A request can also skip the write entirely. Use `--reuse-only` on the instrument command to omit reset, allocation and reference-count probes.
- The optional `--source` supplies unique Main declaration lines and signatures. Site locations use original LLVM lines and debug lines when available. Choose a function in the report to filter its allocation stacks. A symbol can cover several sites. Inlining and tail calls can remove frames.
- The counters cover recognized operations in the emitted application module. They exclude precompiled library bodies, recursive runtime releases and operations erased by optimization. The probe pass depends on the compiler's IR conventions. It cannot infer every reuse opportunity. Compact tail loops batch counts locally and publish on return. Other sites use atomic increments. The separate `ownership.json` contains whole-run totals on normal exit, independent of task and time filters. The ordinary executable has no site probes.
- The comparison aligns whole symbol paths and collapses unknown absolute addresses. Width represents the larger value per path. Red indicates additional cost and teal indicates savings. Different sampling periods are skipped. Ownership changes aggregate operations present in both builds by function, so moving a site within a function preserves the comparison.

#### Precompiled library constructors

The library map works with captures from an ordinary executable, including recordings made before the map existed. Use the original unstripped executable, its linked library object and the matching ABI 10 provider. Keep `provider.json`, `library.ll`, `library.o` and `library.cpk` together. Map generation uses the bootstrap package inspector and the [application map tools](#application-constructors). Build the map once per provider.

```sh
tooling/cinch_profile.py library-map "$PROVIDER/provider.json" -o build/library-map.json

# Add library names to an existing report without modifying the recording.
tooling/cinch_profile.py report joined --executable build/probed \
    --library build/cells.library.o --library-map build/library-map.json -o library.html

# Persist names in new profiles, including flight captures.
tooling/cinch_profile.py record --runtime-only --heap exact --library build/cells.library.o \
    --library-map build/library-map.json -o mapped -- ./build/probed joined
```

`summary` and `unpack` accept the same lookup arguments as `report`. The library object defaults to the executable path with its suffix replaced by `.library.o`. For a differential graph, record both runs with maps, or unpack each flight journal with its own executable and map first.

The tool checks the provider hashes and reads constructor identities from the packed interfaces. A temporary copy of the library IR carries synthetic line numbers through inlining. The profiler transfers sites only where instructions and relocations match the shipped object. During conversion it checks the linked function, allocator call target, adjacent return address, block size and tag. One supported two-way return sequence can share a call between constructors such as `Err` and `Ok`. The recorded tag selects between those two verified arms. Missing frames, changed code, ambiguous sites and escaped library descriptors keep their numeric labels. A mismatched library object is an error.

A [packed value](31-memory-layout.md) held entirely in a register allocates nothing. A value stored inline in a containing block contributes to that block's payload. The map uses the allocator's payload size and checks the header's low eight layout bits separately from the counted-pointer mask. Counting source fields would overcharge some records. Library mapping adds no instrumentation to the running program and leaves the scope of ownership counters unchanged.

### Rolling flight recordings

Use the flight recorder when the interesting incident could occur hours into a process. For a bounded capture without an external sampler, use the runtime alone.

```sh
# Start the service in one terminal. Keep the output directory private.
tooling/cinch_profile.py record --flight --runtime-only --events 8192 \
  --trigger-ms 20 -o run -- ./worker input

# In another terminal, seal the recent history or read the existing incident.
tooling/cinch_profile.py snapshot run -o inspection

# Add CPU stacks and sampled block lifetimes to a short reproduction.
tooling/cinch_profile.py record --flight --rate 500 --heap 65536 \
  --trigger-ms 20 -o repro -- ./worker input
```

Open `inspection/index.html` immediately. The process continues running. On normal exit the recording command writes `run/index.html` for the latest history and `run/incident/index.html` for the sealed incident, if one exists. External CPU stacks are available after Samply exits. Its raw files grow with recording time. A runtime-only recording works without Samply and uses no network service.

For direct capture, set `CINCH_OTEL_DIR` and `CINCH_OTEL_FLIGHT=1` on the executable. The native runtime writes compact `*.flight.json` journals. To convert a journal into local OpenTelemetry trace and profile JSON plus an offline report, run `tooling/cinch_profile.py unpack path/to/file.flight.json -o analysis`. The `summary` and `report` commands also accept a journal path.

| CLI option | Runtime setting | Meaning |
| --- | --- | --- |
| `--events` | `CINCH_FLIGHT_EVENTS` | 16 through 65,536 records per worker, default 8,192 |
| `--trigger-ms` | `CINCH_FLIGHT_TRIGGER_MS` | Seal at the first timer service delay or ready-to-dispatch interval at least this long |
| `--trigger-bytes` | `CINCH_FLIGHT_TRIGGER_BYTES` | Seal when a monitor observes this many live bytes in the runtime heap counter |
| `--heap` | `CINCH_OTEL_HEAP` | Off by default in flight mode. A byte interval enables sampled lifetimes |

The first automatic or manual trigger wins. Zero disables a threshold. A timer triggers when serviced, a queue delay when dispatched. A worker stuck indefinitely may need a manual snapshot. The monitor polls the manual request and heap counter about every 20 ms, so it can miss short spikes. The byte threshold includes recorder memory. The sampled lifetime chart covers Cinch blocks only.

**Reading a delay.** Select an entry under **Scheduling delays** to zoom the task and worker timelines and filter the CPU stacks to the same interval. The timer's requested deadline splits an observed timer wake into elapsed wait and late service. Ready time runs until dispatch. A wake token that arrives early may be consumed without a switch. Wakes identify the signaling task when known. A handoff during the parking transition can have an unknown source. A worker bar shows which task occupied the thread, including time the OS may have descheduled it. Overlap on the servicing worker is a lead. The CPU samples tell you what actually ran. Idle intervals come from scheduler condition-variable waits. Blank space has no recorded owner. The fiber backend supplies dispatch, stealing and timer details. The OS-thread fallback has fewer events.

**Retention.** Each participating OS thread owns a circular history and a second bank for continued recording after a trigger. The hot path avoids the global trace mutex. The recorder admits at most 128 threads and 1,048,576 entries per bank across all threads. The register of participating threads lasts for the recording. A larger per-thread capacity can reduce the number of admitted threads. Reports disclose lost events and overwrites. For wrapped histories the decoder intersects the retained windows, marks partial task lifetimes with an asterisk and leaves missing execution states unknown. Flight mode omits the detailed recorder's per-task CPU clocks and park stack unwinds. Use the ordinary capture for those measurements.

**Memory.** The optional sampled lifetime tracker retains up to 4,096 live samples and the most recent 4,096 released samples. A sampled block keeps its original task, stack and weight across worker changes. Click the chart to examine survivors from the retained allocation window. The live snapshot also includes tracked blocks born before that window, with missing owners left unlinked. Retiring a sample makes space for a new one. Exceeding live capacity invalidates the live estimate and suppresses that snapshot. Small intervals and free tracking can materially increase costs.

### Reading a detailed recording

- **CPU** uses Samply in save-only mode (tested with 0.13.1 on Apple silicon). The default rate is 250 Hz. Keep symbols in the executable. The importer uses measured thread CPU deltas, preserves inline frames where available, and retains relative addresses, module names and code IDs. On macOS an unambiguous arm64 entry branch from a Cinch function can identify its private tail loop. CPU-only mode covers the first recorded process, including startup and shutdown. Combined mode takes samples ending inside the runtime window for that PID. The first delta may include earlier work. The link needs a known thread and a complete interval between sample timestamps inside one running task with 100 µs clearance at either end. Boundary samples and ambiguous ownership stay unlinked. That margin cannot correct large clock offsets. Compare sampled CPU with the `cinch.task.cpu_time_ns` span totals, especially on short runs.
- **Tasks** start at creation. A `cinch.task.start` event marks body entry. Native thread IDs are recorded for the main span and each start or resumption on macOS and Linux x86-64/arm64. The runtime closes thread CPU accounting before park and yield, then restarts it on the resuming worker. On 64-bit Linux and macOS this measures CPU consumed while the task runs, including instrumentation. A scoped child returning `Err` has error status. Parentage survives migration, nested spawns and helping on the program thread. Cancel requests are events.
- **Park calls** shows elapsed time inside scheduler park calls lasting at least 10 µs. A stack is unwound on return. A park may consume an available wake or run another task while waiting. This is neither a measurement of kernel off-CPU time nor proof of lock contention. Timelines include shorter calls, yields and scheduling delay. Concurrent waits can overlap. A parent waiting for a child can overlap that child's entire execution.
- **Allocated** counts Cinch heap header blocks including headers. Excludes arenas, external buffer storage, stack blocks and allocator internals. `--heap 65536` draws one random byte in each 64 KiB interval per allocation stream. A large block contributes a multiple of the period with a single unwind. Once the buffer fills, weighted random replacement preserves the total estimate. Timestamps, task links and stacks then represent groups of observations. This adds uncertainty to small selections. Generated inline allocation is disabled in heap modes. Sampled mode retains the runtime's fast small allocator and only locks for observations.
- **Live at peak** and **Live at return** require `--heap exact`. Both link live blocks to the allocating task. The first snapshot is the earliest high-water mark by tracked bytes, the second is taken when the program body returns. These cover observed block lifetimes, not process RSS or a leak verdict. The recorder omits both snapshots if the allocation log overflows. Exact mode observes every allocation and free up to its limit and can substantially slow allocation-heavy code. The CLI defaults to heap capture off. Direct `CINCH_OTEL_DIR` capture defaults to exact. Set `CINCH_OTEL_HEAP` to `off`, `exact` or a byte period from 2 through 1073741824.

### Data, costs and limits

On normal return the runtime writes `<traceId>.traces.json` and `<traceId>.profiles.json` with the same resource and `cinch.runtime` scope. The CLI adds a `cinch.samply` profile when CPU sampling is selected. It retains the raw native capture and any symbol sidecar. CPU-only mode writes `cpu.profiles.json` without a trace. Use one runtime capture per directory. The tool starts no server. Treat files as private. They can contain source paths, addresses and program structure. A crash or early exit can leave no runtime data. An output error reports a diagnostic without changing the executable's return value.

The local sink follows the [OpenTelemetry trace model](https://opentelemetry.io/docs/specs/otel/trace/api/) and the [experimental Profiles dictionary](https://github.com/open-telemetry/opentelemetry-proto/blob/v1.12.0/opentelemetry/proto/profiles/v1development/profiles.proto) at development version 1. Follow `stackIndex` into `stackTable` and then `locationIndices` in leaf-first order. Follow `linkIndex` into `linkTable` for trace and span IDs. Zero means unknown. Paired `values` and `timestampsUnixNano` are grouped by stack, attributes and link. The local `cinch.park` signal uses nanoseconds. Allocation profiles use `allocated_space` and `inuse_space` in bytes. No OTLP transport, protobuf dependency or application context propagation is involved.

The detailed in-process recorder retains up to 4,096 spans including the root, 16,384 events, 4,096 allocation records and 4,096 park records. Check the root's `cinch.runtime.dropped_*`, `cinch.runtime.merged_allocation_samples` and each span's `droppedEventsCount`. Truncated event intervals have unknown state. Runtime unwinding captures up to 32 frames on macOS and glibc Linux. The runtime serializes event updates and uses memory charged against the program's heap limit. Native recording size and offline analysis memory grow with run length and sampling frequency.

# Runtime I/O

Four compiler-installed builtins provide minimal runtime I/O:

| Builtin | Type | Behavior |
| --- | --- | --- |
| `ioWrite` | `Bytes -> [IO r] Unit` | Writes bytes to stdout and flushes (convert strings via `string/to-bytes`). |
| `ioRead` | `Nat -> [IO r] Option Bytes` | Reads up to `n` bytes from stdin; returns `None` at EOF. |
| `ioSleep` / `sleep-or-cancel` | `Nat -> [IO r, Cancel r] Unit` | Sleeps for `n` milliseconds; wakes early on cancellation. |
| `poll-cancel` | `[Cancel r] Bool` | Returns `True` if cancellation has been requested for the current task. |

Higher-level OS interfaces ship in standard library modules (such as `effect/fs`, `effect/clock`, `effect/process`, and networking modules); see the [library reference](../library/00-index.md).

# Software transactional memory

`effect/stm` provides composable shared mutable state through transactional variables (`TVar a`). A transaction value executes via `atomically` so either every update commits together or none do. Inside a transaction block, use `do (Stm)` to sequence steps without adding a constraint to the function signature:

<!-- cinch:run exit=0 -->
```cinch
import effect/stm

move: TVar Nat -> TVar Nat -> Nat -> STM Unit
move src dst n = do (Stm)
  a <- tvar-read src
  if n <= a then do (Stm)
    _ <- tvar-write src (a - n)
    tvar-modify dst (\b -> b + n)
  else retry

main: [STM] Int
main = do
  a <- tvar-new-io (100: Nat)
  b <- tvar-new-io (0: Nat)
  atomically (move a b 30)
  if tvar-read-io a == 70 then (if tvar-read-io b == 30 then 0 else 2) else 1
```

| Operation | Type | Behavior |
| --- | --- | --- |
| `atomically` | `STM a -> [STM] a` | Runs a transaction, retrying automatically on conflict (`#[diverges]` if `retry` waits forever). |
| `atomically-or-cancel` | `STM a -> [STM, Cancel r] Option a` | Like `atomically`, returning `None` if cancelled while blocked on `retry`. |
| `retry` | `STM a` | Aborts the current attempt and parks until a read `TVar` changes. |
| `or-else` | `STM a -> STM a -> STM a` | Runs the first transaction; if it calls `retry`, discards its writes and runs the second. |
| `check` | `Bool -> STM Unit` | Calls `retry` when `False`. |
| `tvar-new`, `tvar-read`, `tvar-write` | `a -> STM (TVar a)`, `TVar a -> STM a`, `TVar a -> a -> STM Unit` | Create, read, and write a `TVar` inside a transaction. |
| `tvar-modify`, `tvar-swap`, `tvar-state` | `TVar a -> (a -> a) -> STM Unit`, `TVar a -> a -> STM a`, `TVar a -> (a -> (b, a)) -> STM b` | Atomic read-modify-write helpers. |
| `tvar-new-io`, `tvar-read-io` | `a -> [STM] TVar a`, `TVar a -> [STM] a` | Single-operation creation and read outside `atomically`. |
| `stm-pure`, `stm-bind`, `stm/map`, `stm-then` | `a -> STM a`, `STM a -> (a -> STM b) -> STM b`, ... | Explicit monadic combinators (also available via `Functor`, `Applicative`, `Monad`, and `Alternative`). |

In the `Alternative` instance, `retry` acts as empty and `or-else` as choice; when importing both option and STM modules, write `import data/option hiding (or-else)`.

Blocking coordination builds naturally on `retry`. Below, a producer and consumer exchange values through a `TMVar` (`effect/stm/tmvar`):

<!-- cinch:run exit=0 -->
```cinch
import effect/stm
import effect/stm/tmvar
import data/machine

produce: TMVar Nat -> I64 -> Nat -> [STM] Nat
produce slot n x = if n == 0 then 0 else do
  atomically (tmvar/put slot x)
  produce slot (wrapping-sub-i64 n 1) (x + 1)

consume: TMVar Nat -> I64 -> Nat -> [STM] Nat
consume slot n acc = if n == 0 then acc else
  let x = atomically (tmvar/take slot)
  in consume slot (wrapping-sub-i64 n 1) (acc + x)

work: TMVar Nat -> [Async r, Cancel r, STM] Result LoadError (Nat, Nat)
work slot = withScope (\s -> do
  a <- spawn s (Ok (consume slot 1000 0))
  b <- spawn s (Ok (produce slot 1000 1))
  joinAllOrCancel s a b)

main: [Async r, Cancel r, STM] Int
main = do
  slot <- tmvar/new-empty-io ()
  case work slot of
    Ok (total, _) -> if total == 500500 then 0 else 1
    Err _ -> 2
```

Standard transactional data structures ship as library modules over `TVar`:

| Module | Data structure |
| --- | --- |
| `effect/stm/tmvar` | Empty-or-full synchronized cell (`tmvar/take` blocks when empty, `tmvar/put` when full). |
| `effect/stm/tqueue` | Unbounded transactional FIFO queue. |
| `effect/stm/tbqueue` | Bounded transactional FIFO queue (writes block at capacity). |
| `effect/stm/tsem` | Counting transactional semaphore. |

## Transaction guarantees

| Property | Guarantee |
| --- | --- |
| **Serializability** | Committed transactions behave as if executed in one global commit order. |
| **Opacity** | Even an attempt that aborts sees a mutually consistent snapshot, preventing inconsistent-state faults. |
| **No lost wakeups** | A transaction parked in `retry` wakes after any commit modifying a `TVar` in its read set. |

STM uses versioned write locks with a global version clock (TL2) integrated with reference counting. Aborted attempts reclaim all temporary allocations cleanly, and external I/O must happen after `atomically` commits.

## What a transaction may not do

**No arbitrary effects.** Transaction steps are pure, so performing `IO` inside `STM` fails checking:

<!-- cinch:reject contains="effect rows do not match" -->
```cinch
import data/bytes as bytes
import effect/stm

loud: TVar Nat -> [IO r] STM Nat
loud t = stm-bind (tvar-read t) (\n -> do
  ioWrite (bytes/new 1)
  stm-pure n)

main: Int
main = 0
```

**No linear captures across retries.** Because a step may re-run across retries, a `%1` binding cannot be captured inside a `do (Stm)` step:

<!-- cinch:reject contains="multiplicity %1" -->
```cinch
import data/bytes as bytes
import effect/stm

bad: TVar Nat -> Bytes %1 -> STM Nat
bad t b = do (Stm)
  a <- tvar-read t
  pure (a + bytes/len b)

main: Int
main = 0
```

**Only shareable payloads across tasks.** Capturing a `TVar` across spawned tasks shares its element type, requiring shareable evidence (rejecting unsynchronized `Bytes`):

<!-- cinch:reject contains="shareable evidence" -->
```cinch
import data/bytes as bytes
import effect/stm

size: TVar Bytes -> [STM] Nat
size t = bytes/len (atomically (tvar-read t))

work: TVar Bytes -> [Async r, Cancel r, STM] Result LoadError (Nat, Nat)
work t = withScope (\s -> do
  a <- spawn s (Ok (size t))
  b <- spawn s (Ok (size t))
  joinAllOrCancel s a b)

main: Int
main = 0
```

# Fair `MVar` and temporal handoff guarantees

When concurrent tasks need starvation-free synchronization, use `effect/concurrent/mvar` rather than optimistic `effect/stm`. An `MVar a` is a single-slot cell backed by a strict-FIFO ticketed mutex and FIFO waiter queues. Nonblocking calls (such as `mvar/try-take`) never steal a slot reserved for a queued waiter, and cancellable variants preserve committed handoffs.

| Operation | Effect row | Behavior |
| --- | --- | --- |
| `mvar/new`, `mvar/new-empty` | `[MVar]` | Allocate a full or empty `MVar a`. |
| `mvar/take`, `mvar/put`, `mvar/read`, `mvar/swap` | `[MVar]` | Blocking FIFO-served take, put, non-destructive read, and atomic swap. |
| `mvar/try-take`, `mvar/try-put`, `mvar/try-read`, `mvar/is-empty` | `[MVar]` | Nonblocking immediate operations; never jump ahead of queued waiters. |
| `mvar/take-or-cancel`, `mvar/put-or-cancel`, `mvar/read-or-cancel`, `mvar/swap-or-cancel` | `[MVar, Cancel r]` | Cancellable blocking operations; unregister cleanly if cancelled before commit. |

Because `MVar` guarantees FIFO handoff fairness at runtime, a `#[liveness(fair_handoff)]` specification on a `machine` over `MVar` discharges automatically without an unverified assumption:

<!-- cinch:run exit=0 -->
```cinch
import effect/concurrent/mvar

exchange: MVar Nat -> Nat -> [MVar] Nat
exchange slot x = do
  _ <- mvar/put slot x
  mvar/take slot

#[liveness(fair_handoff)]
machine MvarFair
  state = Nat
  init = 0
  actions = [exchange]

main: Int
main = 0
```

By contrast, `effect/stm` is optimistic and does not promise fairness under contention, so claiming `#[liveness(fair_handoff)]` on an `STM` machine fails checking unless an explicit `assume` documents the assumption:

<!-- cinch:reject contains="does not guarantee fairness" -->
```cinch
import effect/stm

bump: TVar Nat -> [STM] Nat
bump v = atomically (tvar-read v)

#[liveness(fair_handoff)]
machine StmFair
  state = Nat
  init = 0
  actions = [bump]

main: Int
main = 0
```

See [Chapter 17](17-upgrades-and-temporal-contracts.md#concurrency-fairness-contracts-fair_handoff) and [state machines, fairness, and model checking](../learn/23-state-machines-and-model-checking.md#connecting-fairness-to-real-concurrent-code-mvar-vs-stm) for how runtime fairness connects to state-machine verification.

# Bounded channels, `select`, and `race`

`effect/channel` provides typed bounded MPMC channels (`Channel a`) with split sender and receiver endpoints, atomic multi-channel `select`, and structured `race` combinators:

- **Explicit capacity and FIFO fairness.** `channel/new n` allocates a bounded FIFO buffer (`0` creates a synchronous rendezvous channel). Strict-FIFO `FairMutex` queues discharge `#[liveness(fair_handoff)]` automatically.
- **Ownership transfer at commit.** `channel/send` and its variants take `a %1` and return `Result (SendError a) Unit`, returning unsent payloads intact on failure (`SendClosed`, full, or cancelled) while committed sends win cancellation races.
- **Closure draining.** `channel/close` is idempotent: buffered items drain in FIFO order while blocked senders wake with `SendClosed` and blocked receivers wake with `RecvClosed`.
- **Deadlock-free multi-channel selection.** `select-recv2`, `select-send-recv`, and `select-recv-any` lock channels in canonical address order, poll in rotating fairness order, and return uncommitted send payloads intact.
- **Structured racing.** `race`, `race-timeout`, and `concurrently-or-cancel` run `%1` computations inside a fresh scope, cancel losing siblings on the first win, and await every sibling's cleanup before returning.

| Operation | Effect row | Behavior |
| --- | --- | --- |
| `channel/new`, `channel/pair`, `channel/close`, `channel/len`, `channel/is-closed` | `[Channel]` | Create, split, close, and inspect bounded channels (`channel/capacity` is pure). |
| `channel/send`, `channel/recv`, `channel/recv-all` | `[Channel]` | Blocking FIFO send and receive. |
| `channel/try-send`, `channel/try-recv` | `[Channel]` | Nonblocking immediate operations; preserve unsent messages. |
| `channel/send-or-cancel`, `channel/send-timeout`, `channel/recv-or-cancel`, `channel/recv-timeout` | `[Channel, Cancel r]` | Cancellable / timed channel operations; committed handoffs win races. |
| `select-recv2`, `select-recv3`, `select-send-recv`, `select-send2`, `select-recv-any` | `[Channel]` | Atomic multi-channel select (plus `try-`, `-or-cancel`, and `-timeout` forms). |
| `race`, `race3`, `race-ok`, `race-ok3`, `race-first`, `race-timeout`, `concurrently-or-cancel` | `[Async r, Cancel r, ..e]` | Structured task racing with cooperative cancellation and cleanup acknowledgment. |

`select-send-recv` demonstrates atomic branch selection and linear ownership preservation when the receive branch wins and returns `[9, 10]` intact in `Received returned (Ok v)`:

<!-- cinch:run exit=0 -->
```cinch
import effect/channel
import data/list

main: [Channel] Int
main = do
  tx <- channel/new (1: Nat)
  rx <- channel/new (1: Nat)
  s1 <- channel/send tx [1, 2]
  s2 <- channel/send rx (55: Nat)
  o1 <- select-send-recv tx [9, 10] rx
  d1 <- channel/recv tx
  o2 <- select-send-recv tx [3, 4] rx
  got <- channel/recv tx
  case (s1, s2, d1, o1, o2, got) of
    (Ok (), Ok (), Ok _, Received returned (Ok 55), SentOk, Ok sent) ->
      if list/sum 0 returned == 19 && list/sum 0 sent == 7 then 0 else 2
    _ -> 1
```

`#[liveness(fair_handoff)]` discharges automatically over `effect/channel` machines as well:

<!-- cinch:run exit=0 -->
```cinch
import effect/channel

relay: Channel Nat -> Channel Nat -> [Channel] Result (SendError Nat) Unit
relay src dst = case channel/recv src of
  Ok v -> channel/send dst v
  Err _ -> Ok ()

#[liveness(fair_handoff)]
machine ChannelFair
  state = Nat
  init = 0
  actions = [relay]

main: Int
main = 0
```

Cinch verifies channel capacity bounds, linear payload conservation under cancellation and closure, and deadlock-free multi-channel selection with its built-in state-machine model checker alongside runtime concurrency tests.

# Planned extensions

- <span class="support-tag support-tag--planned">Coming soon</span> **Supervision and deterministic scheduling.** Long-lived supervision trees, restart policies, and deterministic schedule injection are planned beyond the current structured-task API.
- <span class="support-tag support-tag--planned">Coming soon</span> **Service launcher and runtime supervision CLI.** The CLI ([Chapter 01](01-using-the-compiler.md#commands)) covers building, running, and inspecting artifacts, without a service supervisor or rolling-update launcher yet.

For a guided walkthrough, see the [structured concurrency tutorial](../learn/17-structured-concurrency.md).
