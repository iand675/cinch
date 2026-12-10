# 23. State machines, fairness, and model checking

Unit tests check the handful of execution paths you thought to write down. Concurrent services, retry loops, payment pipelines, and lock protocols often fail on an interleaving you did not anticipate: a third retry running while a lease expires, a worker stealing a slot mid-check, or a state where every actor waits on everyone else.

Standalone model checkers such as TLA+ catch those bugs by exploring every reachable state automatically, but their specifications live in a separate language and file. Three months after checking the model, production code often drifts away from it.

Cinch builds explicit-state model checking directly into the compiler. Your state is an ordinary Cinch `data` record, your transitions are ordinary Cinch functions, your action inputs come from finite Cinch types (`Bool`, enums, `Fin n`, `InRange`), and `#[refines]` verifies that a detailed implementation stays faithful to a simpler specification. You do not need any background in TLA+ or formal methods to use it.

Prerequisites: [data and matching](04-data-and-matching.md) for records and algebraic data types, [refinements](13-refinements-and-safe-operations.md) for `InRange`, [productive streams](15-streams-and-producers.md) for `codata` and `Later`, and [state evolution and temporal contracts](21-upgrades-and-contracts.md) for temporal attributes. The exact rules live in [runtime upgrades and temporal contracts](../reference/17-upgrades-and-temporal-contracts.md).

# What a state machine is

Think of a protocol or service as three plain pieces:

1. **The state**: a snapshot of everything that matters right now, stored in an ordinary `data` record (for example, how many jobs are queued, running, and completed).
2. **The initial state (`init`)**: the snapshot the system starts in before anything happens.
3. **The actions (`actions`)**: pure Cinch functions that take the current state and produce the next state.

An action function has one of three return shapes:

| Return shape | Meaning |
| --- | --- |
| `State -> State` | Always enabled and produces one next state. |
| `State -> Option State` | Guarded: `Some next` fires and produces `next`; `None` means the action is currently disabled. |
| `State -> List State` | Non-deterministic: each list element is a possible next state; `Nil` means disabled. |

When you declare a `machine`, the compiler runs a breadth-first search from `init`, trying every enabled action from every discovered state until it maps out the reachable state graph, then checks every `#[invariant]` and `#[liveness]` property on that machine.

# Your first machine and safety invariant

Start with a bounded worker pool holding at most `2` active jobs (queued plus running) and running at most `1` job at a time. Each action is an ordinary function you can also call at runtime:

<!-- cinch:run exit=0 -->
```cinch
data Pool = {
  queued: Nat,
  running: Nat,
  done: Nat,
}

accept: Pool -> Option Pool
accept s =
  if s.queued + s.running < 2
  then Some (Pool { ..s, queued = s.queued + 1 })
  else None

start: Pool -> Option Pool
start s =
  let q = s.queued
  in if q > 0 && s.running < 1
     then Some (Pool { ..s, queued = q - 1, running = s.running + 1 })
     else None

finish: Pool -> Option Pool
finish s =
  let r = s.running
  in if r > 0 && s.done < 3
     then Some (Pool { ..s, running = r - 1, done = s.done + 1 })
     else None

machine WorkerPool
  state = Pool
  init = Pool { queued = 0, running = 0, done = 0 }
  actions = [accept, start, finish]

#[invariant(WorkerPool)]
pool-capacity: Pool -> Bool
pool-capacity s = s.queued + s.running <= 2 && s.running <= 1

main: Int
main = 0
```

Read `#[invariant] pool-capacity` as a plain sentence: *"No matter what sequence of `accept`, `start`, and `finish` steps runs from `init`, `s.queued + s.running <= 2` and `s.running <= 1` always hold."*

Notice two details:

- `let q = s.queued in if q > 0 ...` gives Cinch's refinement checker the branch fact `q > 0` it needs to prove `q - 1` cannot underflow `Nat`. The same typechecker protects your model code and your runtime code.
- `finish` bounds `s.done < 3` so the reachable state space stays finite. Bounded model checking explores every reachable state up to `max_states` (default `4096`), stopping and reporting explicitly if the cap is exceeded rather than claiming unbounded coverage.

# Catching a bug and reading a counterexample trace

A **safety property** says *"something bad never happens."* When a safety property fails, there is always a concrete finite sequence of steps from `init` to a bad state. Because the checker explores states in breadth-first order, it prints the **shortest possible reproduction trace**.

Suppose `accept` forgets to count running jobs against the queue cap:

<!-- cinch:reject contains="temporal safety violation" -->
```cinch
data Pool = {
  queued: Nat,
  running: Nat,
}

-- Bug: checks only s.queued < 2, ignoring jobs that are already running.
accept: Pool -> Option Pool
accept s =
  if s.queued < 2
  then Some (Pool { ..s, queued = s.queued + 1 })
  else None

start: Pool -> Option Pool
start s =
  let q = s.queued
  in if q > 0 && s.running < 1
     then Some (Pool { ..s, queued = q - 1, running = s.running + 1 })
     else None

finish: Pool -> Option Pool
finish s =
  let r = s.running
  in if r > 0
     then Some (Pool { ..s, running = r - 1 })
     else None

machine BuggyPool
  state = Pool
  init = Pool { queued = 0, running = 0 }
  actions = [accept, start, finish]

#[invariant(BuggyPool)]
pool-capacity: Pool -> Bool
pool-capacity s = s.queued + s.running <= 2

main: Int
main = 0
```

The compiler rejects the program during `cinch check` and prints the exact sequence of actions that breaks the invariant:

```text
cinch: temporal safety violation: contract `pool-capacity` on machine `BuggyPool` falsified:
  State 0 (init): Pool { queued = 0, running = 0 }
    --[accept]-->
  State 1: Pool { queued = 1, running = 0 }
    --[start]-->
  State 2: Pool { queued = 0, running = 1 }
    --[accept]-->
  State 3: Pool { queued = 1, running = 1 }
    --[accept]-->
  State 4: Pool { queued = 2, running = 1 }   <-- violates always
```

You stated the capacity rule once, and the compiler discovered the minimal 4-step failing interleaving (`accept`, `start`, `accept`, `accept`) automatically.

# Catching deadlocks

A **deadlock** is a reachable state where every action returns `None` (or `Nil`), leaving the machine permanently stuck. Even if every safety invariant holds, a stuck protocol is usually a bug.

Attach `#[deadlock-free(StuckLimiter)] deadlock-free: Limiter -> Bool` with the body `True` to verify that every reachable state has at least one enabled outgoing action. Here is a bounded limiter that forgets to add a release transition once it hits its cap of `2`:

<!-- cinch:reject contains="deadlock" -->
```cinch
data Limiter = { in_flight: Nat }

acquire: Limiter -> Option Limiter
acquire s =
  if s.in_flight < 2
  then Some (Limiter { in_flight = s.in_flight + 1 })
  else None

machine StuckLimiter
  state = Limiter
  init = Limiter { in_flight = 0 }
  actions = [acquire]

#[deadlock-free(StuckLimiter)]
deadlock-free: Limiter -> Bool
deadlock-free _ = True

main: Int
main = 0
```

The compiler prints the shortest path to the deadlocked state:

```text
  State 0 (init): Limiter { in_flight = 0 }
    --[acquire]-->
  State 1: Limiter { in_flight = 1 }
    --[acquire]-->
  State 2: Limiter { in_flight = 2 }   <-- deadlock (no action enabled)
```

Adding a `release` action fixes the deadlock, and the `#[deadlock-free]` contract passes:

<!-- cinch:run exit=0 -->
```cinch
data Limiter = { in_flight: Nat }

acquire: Limiter -> Option Limiter
acquire s =
  if s.in_flight < 2
  then Some (Limiter { in_flight = s.in_flight + 1 })
  else None

release: Limiter -> Option Limiter
release s =
  let n = s.in_flight
  in if n > 0
     then Some (Limiter { in_flight = n - 1 })
     else None

machine LiveLimiter
  state = Limiter
  init = Limiter { in_flight = 0 }
  actions = [acquire, release]

#[deadlock-free(LiveLimiter)]
deadlock-free: Limiter -> Bool
deadlock-free _ = True

main: Int
main = 0
```

If a machine intentionally has a terminal "finished" state (such as a one-shot workflow ending in `done = True`), add an explicit `idle` self-loop (`if s.done then Some s else None`) so `#[deadlock-free]` distinguishes intentional completion from accidental stuck states.

# Liveness: "something good eventually happens"

Safety ensures a system never enters a bad state, yet a machine that sits idle satisfies every safety invariant trivially. **Liveness** checks the other half: *does the system actually make progress?*

Cinch checks four progress and persistence shapes on machines. Each is a separate attribute, and the annotated function's body is the predicate `P`:

| Attribute | Formula | Plain-English meaning |
| --- | --- | --- |
| `#[liveness(M)]` | `eventually P` | Starting from `init`, every valid infinite run reaches a state where `P` holds. |
| `#[liveness(M, to = Q)]` | `P ~> Q` | Whenever the system reaches a state where `P` holds, it eventually reaches a state where `Q` holds. |
| `#[recurrence(M)]` | `[]<> P` | `P` becomes true infinitely often (it never stops happening). |
| `#[stable(M)]` | `[]<>` of `P` holding forever | Once `P` becomes true, it stays true forever. |

Unlike safety, you cannot disprove *"this request eventually gets a response"* with a finite prefix, because the response might arrive on the next step. Instead, the model checker looks for an **infinite loop** (called a **lasso** or **fair cycle**): a path from `init` into a repeating cycle that never satisfies `Q`.

# Why fairness exists: Weak (`fair`) vs Strong (`strong_fair`)

Suppose you model a job service with three actions:

- `tick`: a background heartbeat advancing `ticks` (`0 -> 1 -> 2 -> 0`), always enabled.
- `complete`: finishes a pending job (`pending = True -> False`).
- `submit`: queues a new job (`pending = False -> True`).

You want to verify `(\s -> s.pending) ~> (\s -> not s.pending)`: *"every pending job eventually completes."*

Without scheduling rules, the checker rightly asks: *"What if the scheduler keeps running `tick` forever and never schedules `complete`?"* That infinite loop (`tick -> tick -> ...`) violates the liveness claim.

Fairness rules out unrealistic "ignore this ready action forever" schedules using two distinct rules:

- **Weak fairness (`fair = [a]`)**: if action `a` stays **continuously** enabled without interruption, it must eventually fire.
- **Strong fairness (`strong_fair = [a]`)**: if action `a` becomes enabled **repeatedly** (even if other actions temporarily disable it again), it must eventually fire.

## Weak fairness: continuously ready work

In the job service below, while `s.pending` is `True`, `tick` never disables `complete`. `complete` stays continuously ready across every tick, so **weak fairness** (`fair`) suffices:

<!-- cinch:run exit=0 -->
```cinch
data Job = {
  pending: Bool,
  ticks: Nat,
}

tick: Job -> Option Job
tick s =
  if s.ticks < 2
  then Some (Job { ..s, ticks = s.ticks + 1 })
  else Some (Job { ..s, ticks = 0 })

complete: Job -> Option Job
complete s =
  if s.pending
  then Some (Job { ..s, pending = False })
  else None

submit: Job -> Option Job
submit s =
  if not s.pending
  then Some (Job { ..s, pending = True })
  else None

machine JobService
  state = Job
  init = Job { pending = True, ticks = 0 }
  actions = [tick, complete, submit]
  fair = [complete, submit]

#[liveness(JobService, to = (\s -> not s.pending))]
always-completes: Job -> Bool
always-completes = (\s -> s.pending)

#[recurrence(JobService)]
keeps-serving: Job -> Bool
keeps-serving s = not s.pending

main: Int
main = 0
```

Because `complete` is weakly fair, any infinite loop staying in `pending = True` violates weak fairness. The second claim states recurrence directly: `[]<> (not s.pending)` says every fair run reaches an idle state again and again, and `submit` being weakly fair is what makes that true. Writing the same property as `#[liveness(M, to = Q)]` over a constantly-true `P` would check the same formula, but it would say nothing about `P`; `#[recurrence]` is the form whose predicate *is* the state that has to recur, and it refuses a predicate no reachable state satisfies as vacuous.

## Strong fairness: intermittently ready work (flaky links and contended locks)

Now consider sending a message over a flapping link (or acquiring a lock under contention):

- `flap` toggles `link_up` between `False` and `True` while `not s.sent`.
- `deliver` can fire only when `s.link_up && not s.sent`.
- `idle` self-loops once `s.sent` is `True`.

**1. No fairness**: rejected with a `flap` cycle:

<!-- cinch:reject contains="temporal liveness violation" -->
```cinch
data Link = {
  link_up: Bool,
  sent: Bool,
}

flap: Link -> Option Link
flap s =
  if not s.sent
  then Some (Link { ..s, link_up = not s.link_up })
  else None

deliver: Link -> Option Link
deliver s =
  if s.link_up && not s.sent
  then Some (Link { link_up = False, sent = True })
  else None

idle: Link -> Option Link
idle s = if s.sent then Some s else None

machine FlakyLink
  state = Link
  init = Link { link_up = False, sent = False }
  actions = [flap, deliver, idle]

#[liveness(FlakyLink, to = (\s -> s.sent))]
eventually-delivered: Link -> Bool
eventually-delivered = (\s -> not s.sent)

main: Int
main = 0
```

**2. Weak fairness (`fair = [deliver]`)**: still rejected!

<!-- cinch:reject contains="fair cycle" -->
```cinch
data Link = {
  link_up: Bool,
  sent: Bool,
}

flap: Link -> Option Link
flap s =
  if not s.sent
  then Some (Link { ..s, link_up = not s.link_up })
  else None

deliver: Link -> Option Link
deliver s =
  if s.link_up && not s.sent
  then Some (Link { link_up = False, sent = True })
  else None

idle: Link -> Option Link
idle s = if s.sent then Some s else None

machine WeakLink
  state = Link
  init = Link { link_up = False, sent = False }
  actions = [flap, deliver, idle]
  fair = [deliver]

#[liveness(WeakLink, to = (\s -> s.sent))]
eventually-delivered: Link -> Bool
eventually-delivered = (\s -> not s.sent)

main: Int
main = 0
```

Trace the cycle:

```text
Link { link_up = False, sent = False }
  --[flap]-->
Link { link_up = True, sent = False }    -- deliver IS enabled here
  --[flap]-->
Link { link_up = False, sent = False }   -- deliver is DISABLED again!
```

Because `flap` keeps disabling `deliver` when `link_up` flips back to `False`, `deliver` is never continuously enabled. Weak fairness allows that starvation cycle, matching real polling loops that miss brief readiness windows.

**3. Strong fairness (`strong_fair = [deliver]`)**: verifies!

<!-- cinch:run exit=0 -->
```cinch
data Link = {
  link_up: Bool,
  sent: Bool,
}

flap: Link -> Option Link
flap s =
  if not s.sent
  then Some (Link { ..s, link_up = not s.link_up })
  else None

deliver: Link -> Option Link
deliver s =
  if s.link_up && not s.sent
  then Some (Link { link_up = False, sent = True })
  else None

idle: Link -> Option Link
idle s = if s.sent then Some s else None

machine StrongLink
  state = Link
  init = Link { link_up = False, sent = False }
  actions = [flap, deliver, idle]
  strong_fair = [deliver]

#[liveness(StrongLink, to = (\s -> s.sent))]
eventually-delivered: Link -> Bool
eventually-delivered = (\s -> not s.sent)

#[liveness(StrongLink)]
reaches-sent: Link -> Bool
reaches-sent = (\s -> s.sent)

#[stable(StrongLink)]
stays-sent: Link -> Bool
stays-sent = (\s -> s.sent)

main: Int
main = 0
```

Under strong fairness, because `deliver` becomes enabled repeatedly whenever `link_up = True`, no fair run can starve it forever. `stays-sent` also verifies with `stable` that once `sent` becomes `True`, no action reverts it.

**Rule of thumb:** always try `fair` first. Reach for `strong_fair` only when readiness flickers and your runtime provides fair scheduling (such as a FIFO queue or Cinch's `MVar`).

# Parameterized actions, symmetry, and partial order reduction

Real protocols often take actor or shard parameters before the `State` argument (for example, `acquire: Node -> Cluster -> Option Cluster`). Cinch enumerates finite parameter domains automatically directly from their types:

- `Bool` enumerates `[False, True]`.
- Nullary `data` enums (such as `data Node | N0 | N1`) enumerate every constructor.
- `Fin n` enumerates `0 .. n - 1` when `n` is a static numeral.
- `InRange lo hi Nat` enumerates `lo .. hi`.

To keep multi-actor state spaces small, Cinch provides two automatic reductions:

1. **Symmetry reduction (`symmetry = [Node]`):** When actors `N0` and `N1` are interchangeable, merging symmetric states ("N0 holds the lock" and "N1 holds the lock") shrinks the explored graph factorially.
2. **Automatic Partial Order Reduction (POR):** The compiler detects pairs of actions touching disjoint record fields (such as `bump-metrics` and `bump-audit` below) and avoids exploring redundant interleavings.

<!-- cinch:run exit=0 -->
```cinch
data Node
  | N0
  | N1

data Cluster = {
  lease_holder: Option Node,
  metrics_ticks: Nat,
  audit_ticks: Nat,
}

acquire: Node -> Cluster -> Option Cluster
acquire n s = case s.lease_holder of
  None -> Some (Cluster { ..s, lease_holder = Some n })
  Some _ -> None

release: Cluster -> Option Cluster
release s = case s.lease_holder of
  Some _ -> Some (Cluster { ..s, lease_holder = None })
  None -> None

bump-metrics: InRange 0 1 Nat -> Cluster -> Option Cluster
bump-metrics d s =
  if s.metrics_ticks == 0 && d == 1
  then Some (Cluster { ..s, metrics_ticks = 1 })
  else None

bump-audit: Cluster -> Option Cluster
bump-audit s =
  if s.audit_ticks == 0
  then Some (Cluster { ..s, audit_ticks = 1 })
  else None

machine LeaseCluster
  state = Cluster
  init = Cluster { lease_holder = None, metrics_ticks = 0, audit_ticks = 0 }
  actions = [acquire, release, bump-metrics, bump-audit]
  symmetry = [Node]

#[invariant(LeaseCluster)]
bounded-ticks: Cluster -> Bool
bounded-ticks s = s.metrics_ticks <= 1 && s.audit_ticks <= 1

main: Int
main = 0
```

## Symmetry soundness is enforced by the type system

Symmetry reduction is sound only if code cannot break symmetry by ordering actors (for example, electing the node with the smallest ID via `<`). Declaring `symmetry = [Node]` asks the compiler to verify that `Node` has no `Ord` instance in scope. Adding `Ord Node` fails immediately:

<!-- cinch:reject contains="unsound symmetry reduction" -->
```cinch
data Node
  | N0
  | N1

node-tag: Node -> Nat
node-tag n = case n of
  N0 -> 0
  N1 -> 1

instance Eq Node
  (==) a b = node-tag a == node-tag b
  (/=) a b = node-tag a /= node-tag b

instance Ord Node
  (<) a b = node-tag a < node-tag b
  (<=) a b = node-tag a <= node-tag b
  (>) a b = node-tag a > node-tag b
  (>=) a b = node-tag a >= node-tag b

data Cluster = { lease_holder: Option Node }

acquire: Node -> Cluster -> Option Cluster
acquire n s = Some (Cluster { lease_holder = Some n })

machine BadSymCluster
  state = Cluster
  init = Cluster { lease_holder = None }
  actions = [acquire]
  symmetry = [Node]

main: Int
main = 0
```

# Stopping model-code drift with `refines`

An abstract specification stays small (for example, a checkout moving from `paid = False` to `paid = True` in one step), while the real implementation takes internal steps (`Idle -> Authorizing -> Capturing -> Paid`).

Connect the two machines with `#[refines(AbstractMachine)]` on a projection function `project: ConcreteState -> AbstractState`, adding `#[measure(g)]` when you also want livelock freedom:

```text
#[refines(AbstractMachine)]
#[measure(remaining-internal-steps)]
project: ConcreteState -> AbstractState
```

For every reachable concrete step `c1 -> c2`, the compiler checks:

1. **Initial states match:** `project concrete-init == abstract-init`.
2. **Every concrete step stutters or matches an abstract step:** either `project c1 == project c2` (a **stuttering step** that does not change the abstract view yet) or `project c1 -> project c2` is an enabled transition of `AbstractMachine`.
3. **Optional livelock freedom (`measure`):** every stuttering step strictly decreases `measure c`, proving the implementation cannot spin forever internally.

## A valid multi-step checkout refining a one-step spec

<!-- cinch:run exit=0 -->
```cinch
-- High-level specification: an order moves from unpaid to paid.
data OrderSpecState = { paid: Bool }

spec-pay: OrderSpecState -> Option OrderSpecState
spec-pay s = if not s.paid then Some (OrderSpecState { paid = True }) else None

machine OrderSpec
  state = OrderSpecState
  init = OrderSpecState { paid = False }
  actions = [spec-pay]

-- Concrete implementation:
-- phase 0 = Idle, 1 = Authorizing (stutter), 2 = Capturing (stutter), 3 = Paid
data CheckoutState = { phase: Nat }

authorize: CheckoutState -> Option CheckoutState
authorize s = if s.phase == 0 then Some (CheckoutState { phase = 1 }) else None

capture: CheckoutState -> Option CheckoutState
capture s = if s.phase == 1 then Some (CheckoutState { phase = 2 }) else None

settle: CheckoutState -> Option CheckoutState
settle s = if s.phase == 2 then Some (CheckoutState { phase = 3 }) else None

project: CheckoutState -> OrderSpecState
project s = OrderSpecState { paid = s.phase == 3 }

steps-until-abstract-move: CheckoutState -> Nat
steps-until-abstract-move s =
  if s.phase == 0 then 3
  else (if s.phase == 1 then 2
  else (if s.phase == 2 then 1 else 0))

machine CheckoutImpl
  state = CheckoutState
  init = CheckoutState { phase = 0 }
  actions = [authorize, capture, settle]

#[refines(OrderSpec)]
#[measure(steps-until-abstract-move)]
project: CheckoutState -> OrderSpecState
project s = OrderSpecState { paid = s.phase == 3 }

main: Int
main = 0
```

Both `authorize` (`0 -> 1`) and `capture` (`1 -> 2`) leave `project s` at `paid = False` while decreasing `steps-until-abstract-move` (`3 -> 2 -> 1`), and `settle` (`2 -> 3`) matches `spec-pay`.

## Catching implementation drift automatically

If someone adds a `rollback` transition that moves a paid order back to unpaid (forbidden by `OrderSpec`), the compiler rejects it and names the offending transition:

<!-- cinch:reject contains="refinement violation" -->
```cinch
data OrderSpecState = { paid: Bool }

spec-pay: OrderSpecState -> Option OrderSpecState
spec-pay s = if not s.paid then Some (OrderSpecState { paid = True }) else None

machine OrderSpec
  state = OrderSpecState
  init = OrderSpecState { paid = False }
  actions = [spec-pay]

data CheckoutState = { phase: Nat }

settle: CheckoutState -> Option CheckoutState
settle s = if s.phase == 0 then Some (CheckoutState { phase = 1 }) else None

rollback: CheckoutState -> Option CheckoutState
rollback s = if s.phase == 1 then Some (CheckoutState { phase = 0 }) else None

machine DriftedCheckout
  state = CheckoutState
  init = CheckoutState { phase = 0 }
  actions = [settle, rollback]

#[refines(OrderSpec)]
project: CheckoutState -> OrderSpecState
project s = OrderSpecState { paid = s.phase == 1 }

main: Int
main = 0
```

## Catching infinite internal spinning with `measure`

If an internal retry loops (`phase 0 -> phase 0`) without decreasing `measure`, the compiler catches the livelock too:

<!-- cinch:reject contains="did not decrease `measure`" -->
```cinch
data OrderSpecState = { paid: Bool }

spec-pay: OrderSpecState -> Option OrderSpecState
spec-pay s = if not s.paid then Some (OrderSpecState { paid = True }) else None

machine OrderSpec
  state = OrderSpecState
  init = OrderSpecState { paid = False }
  actions = [spec-pay]

data CheckoutState = { phase: Nat }

spin-auth: CheckoutState -> Option CheckoutState
spin-auth s = if s.phase == 0 then Some (CheckoutState { phase = 0 }) else None

rank: CheckoutState -> Nat
rank s = if s.phase == 0 then 1 else 0

machine SpinningCheckout
  state = CheckoutState
  init = CheckoutState { phase = 0 }
  actions = [spin-auth]

#[refines(OrderSpec)]
#[measure(rank)]
project: CheckoutState -> OrderSpecState
project s = OrderSpecState { paid = s.phase == 1 }

main: Int
main = 0
```

## Why contracts cannot look one step ahead

Every temporal attribute is a **stuttering-invariant** operator: `always` and `deadlock_free` from `#[invariant]` and `#[deadlock-free]`, `<>[]` from `#[stable]`, and `eventually`, `leads_to`, and `[]<>` from `#[liveness]`. None of them can observe a single transition in isolation. If `OrderSpec` could assert a property about the very next step, then a multi-step implementation such as `CheckoutImpl` (which takes internal steps before settling) would break that property, so restricting contracts to stuttering-invariant operators is what lets every property proved on `OrderSpec` hold on every refinement of it. A one-step predicate has no spelling: the checker reads the annotated function's body, and a body that names an operator outside that fragment fails as an unknown name:

<!-- cinch:reject contains="unknown name" -->
```cinch
data S = { x: Nat }

step: S -> S
step s = S { x = s.x }

machine M
  state = S
  init = S { x = 0 }
  actions = [step]

#[invariant(M)]
bad-next: S -> Bool
bad-next s = next (s.x == 0)

main: Int
main = 0
```

# Connecting fairness to real concurrent code: `MVar` vs `STM`

Fairness assumptions in models should match runtime synchronization guarantees. `effect/concurrent/mvar` uses strict-FIFO ticketed mutexes and FIFO waiter queues, so a weakly fair handoff action really does fire: a `slot` that is filled can always be taken, and the queue serves waiters in arrival order rather than letting a later caller win. The model below states exactly that, and the checker discharges it from the machine's own `fair` list:

<!-- cinch:run exit=0 -->
```cinch
data Slot = {
  held: Bool,
  handed: Nat,
}

handoff: Slot -> Option Slot
handoff s =
  let h = s.handed
  in if s.held && h < 2
     then Some (Slot { held = False, handed = h + 1 })
     else None

take: Slot -> Option Slot
take s = if not s.held then Some (Slot { ..s, held = True }) else None

machine Handoff
  state = Slot
  init = Slot { held = True, handed = 0 }
  actions = [handoff, take]
  fair = [handoff]

#[liveness(Handoff, to = (\s -> s.handed == 2))]
every-handoff-lands: Slot -> Bool
every-handoff-lands = (\s -> s.held && s.handed < 2)

main: Int
main = 0
```

`effect/stm` gives no such guarantee. Optimistic transactions (`TVar`, `atomically`, `retry`) may retry indefinitely under contention, so a fairness claim there has to be earned rather than assumed, and a `#[liveness]` contract over an `STM` machine with no fairness list is rejected along a fair cycle:

<!-- cinch:reject contains="temporal liveness violation" -->
```cinch
data Counter = {
  value: Nat,
  retries: Nat,
}

bump: Counter -> Option Counter
bump s = if s.value < 2 then Some (Counter { ..s, value = s.value + 1 }) else None

retry-again: Counter -> Option Counter
retry-again s = Some (Counter { ..s, retries = s.retries + 1 })

machine StmCounter
  state = Counter
  init = Counter { value = 0, retries = 0 }
  actions = [bump, retry-again]

#[liveness(StmCounter, to = (\s -> s.value == 2))]
reaches-two: Counter -> Bool
reaches-two = (\s -> s.value < 2)

main: Int
main = 0
```

Recording the workload assumption is what turns that refusal into an auditable claim. `assume = (\s -> ...)` restricts the check to runs whose every state satisfies the predicate, and the predicate is written in `build/main.manifest.json` beside the verdict:

<!-- cinch:run exit=0 -->
```cinch
data Counter = {
  value: Nat,
  retries: Nat,
}

bump: Counter -> Option Counter
bump s = if s.value < 2 then Some (Counter { ..s, value = s.value + 1 }) else None

retry-again: Counter -> Option Counter
retry-again s =
  if s.retries < 2
  then Some (Counter { ..s, retries = s.retries + 1 })
  else None

machine BoundedStmCounter
  state = Counter
  init = Counter { value = 0, retries = 0 }
  actions = [bump, retry-again]
  fair = [bump]

#[liveness(BoundedStmCounter, to = (\s -> s.value == 2), assume = (\s -> s.retries <= 2))]
reaches-two: Counter -> Bool
reaches-two = (\s -> s.value < 2)

main: Int
main = 0
```

# Compositional infinite streams with clocked `Later k`

In [chapter 15](15-streams-and-producers.md), `corec` required recursive calls to appear syntactically inside `delay` in one function. **Clocked `Later k a`** (where `k: Region` acts as a logical clock for one step) lets you build infinite streams from reusable combinators instead:

| Combinator | Type | What it does |
| --- | --- | --- |
| `laterPure` | `a -> Later k a` | Lifts a ready value into the next step of clock `k`. |
| `laterAp` | `Later k (a -> b) -> Later k a -> Later k b` | Combines two values on the same clock `k`. |
| `laterFix` | `(Later k a -> a) -> a` | Builds a productive recursive value from a delayed handle to itself. |
| `forceClock` | `(forall (k: Region). Later k a) -> a` | Extracts a value once polymorphic over any clock `k`. |

<!-- cinch:run exit=0 -->
```cinch
codata CStream (k: Region) a = {
  head: a,
  tail: Later k (CStream k a),
}

ones: Unit -> CStream k Nat
ones _ = laterFix (\self -> CStream { head = 1, tail = self })

add-later: Later k Nat -> Later k Nat -> Later k Nat
add-later x y = laterAp (laterAp (laterPure (\a b -> a + b)) x) y

run-closed: (forall (k: Region). Later k Nat) -> Nat
run-closed lx = forceClock lx

main: Int
main =
  let s = ones ()
      v = run-closed (laterPure (40 + s.head))
  in if v == 41 then 0 else 1
```

Mixing values from different clocks `k1` and `k2` in `laterAp` or calling `forceClock` on a fixed clock `k` fails typechecking:

<!-- cinch:reject contains="regions do not match" -->
```cinch
bad-mix: Later k1 (Nat -> Nat) -> Later k2 Nat -> Later k1 Nat
bad-mix lf lx = laterAp lf lx

main: Int
main = 0
```

<!-- cinch:reject contains="forceClock requires a clock-polymorphic" -->
```cinch
bad-force: Later k Nat -> Nat
bad-force lx = forceClock lx

main: Int
main = 0
```

See [explicit laziness, memoization, and codata](../reference/11-laziness-and-codata.md#clocked-later-k-and-compositional-guarded-recursion) for the full clocked `Later` rules.

# What the compiler enforces

- Every `machine` explores reachable states from `init` up to `max_states` (default `4096`) and reports explicitly if the cap is exceeded.
- `#[invariant]` and `#[deadlock-free]` failures print a shortest breadth-first trace from `init`.
- `#[liveness]` checks fair cycles under `fair` (weak) and `strong_fair` (strong) fairness.
- Parameterized actions enumerate finite domains (`Bool`, nullary enums, `Fin n`, `InRange lo hi Nat`).
- `symmetry = [T]` requires no `Ord T` instance in scope; static field-footprint Partial Order Reduction runs automatically.
- `#[refines(A)]` with `#[measure(g)]` verifies initial-state equality, stuttering simulation at every concrete step, and optional `measure` descent.
- Every contract operator is stuttering-invariant, so a property proved on an abstract machine survives every refinement of it; a one-step operator is not part of the fragment and fails as an unknown name.
- `fair = [...]` and `strong_fair = [...]` supply the scheduling assumptions a liveness claim needs; `effect/concurrent/mvar` and `effect/channel` justify them, while `effect/stm` needs an explicit `assume`.
- Checked machines record their verified action kernels so `cinch test` automatically runs guard-mutation tests against your shipped implementation.

# Diagnostics you will meet

| You wrote | The compiler says |
| --- | --- |
| An action breaking an `#[invariant]` | `temporal safety violation` with the shortest trace from `init` |
| A state with no enabled action under `#[deadlock-free]` | `temporal safety (deadlock)` with the shortest trace to the stuck state |
| A liveness claim with a starvation loop | `temporal liveness violation` with a `fair cycle` lasso |
| `symmetry = [Node]` with `Ord Node` in scope | `unsound symmetry reduction` |
| Concrete action violating abstract spec under `#[refines]` | `refinement violation` naming the offending action |
| Stuttering step not decreasing `measure` | `did not decrease \`measure\`` |
| A one-step operator such as `next` in a predicate body | `unknown name next` |
| Mixing `Later k1` and `Later k2` | `regions do not match` |
| `forceClock` on a fixed clock `k` | `forceClock requires a clock-polymorphic` |

# Exercises

**Exercise 1.** In `FlakyLink`, why did `fair = [deliver]` fail while `strong_fair = [deliver]` passed? What real-world bug does this reflect?

<details><summary>Answer</summary>

`fair` (weak fairness) only requires an action to fire if it stays continuously enabled without interruption. Because `flap` toggles `link_up` back to `False` every second step, `deliver` is repeatedly disabled and weak fairness allows starvation forever. `strong_fair` requires an action enabled infinitely often to eventually fire, modelling primitives like FIFO queues that prevent starvation under contention.

</details>

**Exercise 2.** Suppose `CheckoutImpl` adds a `log-attempt` action incrementing `attempts` (capped at `2`) while staying in `phase = 1`. Does it still refine `OrderSpec` with `project s = OrderSpecState { paid = s.phase == 3 }`, and how must `measure` change?

<details><summary>Answer</summary>

Yes for safety refinement: `project` returns `paid = False` before and after `log-attempt`, so it is a valid stuttering step. For livelock freedom (`measure`), `steps-until-abstract-move` must strictly decrease on `log-attempt` (for example, by adding `(2 - s.attempts)` to the rank) so the checker knows `CheckoutImpl` cannot log attempts forever.

</details>

**Exercise 3.** Why does Cinch forbid `Ord Node` anywhere in scope when `symmetry = [Node]` is declared, even if your current `acquire` function never calls `<`?

<details><summary>Answer</summary>

Symmetry reduction merges states that differ only by swapping `Node` labels (`N0` and `N1`). If `Ord Node` exists in scope, any callee or library helper could branch on `N0 < N1` and behave differently across permuted states, causing the reduction to miss real counterexamples. Forbidding `Ord Node` statically guarantees symmetry soundness without auditing every helper by hand.

</details>

Next: compose larger multi-actor models and debug them with `cinch model`, the REPL, and LSP in [chapter 24](24-composing-state-machines.md), read the [guide for TLA+ users and checkable value domains](../reference/30-tla-plus-guide-and-value-domains.md), or consult [runtime upgrades and temporal contracts](../reference/17-upgrades-and-temporal-contracts.md).
