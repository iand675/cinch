# Handoff: task capture in `Concurrent` rows (lane/task-capture)

Reviewed code SHA: **`cc4b4870`** (chain `4abcda2d -> f088fd02 -> 0f0dcd17 -> fe892b71 -> 6b859e63 -> cd427eff -> cc4b4870`).
Everything below was verified on this lane's `seed/target/debug/cinch` and by
`cargo test --test task_capture`.

## What the lane does

A `%1` computation parameter of a definition whose context constrains
`Concurrent e` may receive a *moved* capture from its caller. That is sound only
when the definition runs the computation exactly once, so a verdict is computed
per definition and read at the call site:

- `core_one_shot_uses` (seed/src/check.rs) walks the definition's checked Core.
  A use is a direct force (`Prim(Force)`, or a `case` on the parameter when its
  domain is a thunk), a task builtin (`spawn`, `race`, `timeout`,
  `with-background`, `run-blocking*`), a *saturated* application of a global at
  a visible parameter position, or opaque. A callee is an `ECore::Global`
  identity, so a local shadowing a top-level name is a `Var` and refuses.
- A task builtin's argument is the computation itself when it is a direct
  `Var`; any other argument is walked as a one-shot body (`delay` included), so
  `spawn s (worker-body work)` reaches `worker-body` and
  `spawn s (Ok (both c))` reaches `both`.
- Facts are recorded per `(unit id, parameter)` at definition completion, only
  for a definition reached through its scheme and only for a `Thunk` parameter,
  and resolved to a least fixed point seeded `false`
  (`resolve_concurrent_param_oneshot`). A verdict flips true only when every use
  is preserving and every callee it forwards to is already true, so a forward
  reference or a recursive cycle cannot grant itself authority.
- A saturated call means the Core spine equals the callee's
  `top_visible_arity` plus its implicit arguments; a partial application grants
  nothing.

## Verified results

`cargo test --test task_capture`: **19 passed, 0 failed**.

Refused (negative controls, all `without shareable evidence` unless noted):
p2, p20, p40 (`Mut`), p48, p50, p60bm, p60s, p70 (`%1` into `%many`), p71
(partial application), p72 (multiplicity: capture in the
`run-blocking-with-cancel` hook), p73 (tuple round trip), p82 (forward
reference), p83 (shadowed top-level name and shadowed `spawn`), p90 (partial
application at a `%1` position), p91 (`case` alias of a function value), p92
(spawned task laundering through `%many`), p93 (blocking offload laundering).

Accepted (positive controls): p1, p4 (`par-both-scope`), p5 (`Clock/timeout`
chain `timeout -> run-timeout -> spawn (worker-body work)`), p8, p12, p19, p48b,
p48c, p63, p72b.

Whole-base probe `cinch check build/probe/all.cinch` exited 0 at the state
before `6b859e63`; it was not re-run after the Core rewrite (the rewrite only
adds analysis, it does not change emitted Core).

## Known limitations (all conservative refusals; no soundness hole known)

1. **A base loaded from an interface or artifact has no facts**, so its prelude
   forwarders resolve `false` and their callers keep the `Share` rule. Closing
   this needs the verdict carried beside the exported scheme and validated by
   the dependency's own check. No trusted flag was added; admission must stay
   conservative until that validation exists.
2. **Erased parameters**: `ApplyErased` wraps the head, so a forwarder taking an
   erased argument resolves opaque (refused).
3. **`let` aliases and higher-order forwarding**: `let c2 = c` and
   `apply f t = f t` are opaque (refused).
4. **`%aff` computation positions** never accept a move even when the body
   forces once.
5. **`run-blocking-or-abandon`** still uses its own older `free_locals` loop
   rather than the Core analysis; it is stricter than needed and skips locals
   without a `local_tys` entry.
6. Row-parameterised ADTs holding computations (`data Job e | Job: ([..e] ...)`)
   still fail before the capture rule: first a row-identity mismatch
   (`[..e#838] vs [..e]`), and in the full p41 shape
   `compiler bug: no representation class for e`.

## Probes

`/tmp/tcrev/p*.cinch` and `/tmp/tcfix/*.cinch` hold the reviewer's and this
lane's probe programs. They are outside the repository and may not survive a
reboot; the `task_capture` suite carries the same shapes as tests.
