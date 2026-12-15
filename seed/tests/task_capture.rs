//! The task capture rule (concurrency specification, section 3) for every
//! way a task body reaches another task: a lambda or a thunk written at the
//! crossing, a closure nested inside a task body, a computation built
//! elsewhere and passed as a value, a forwarder whose parameter carries a
//! `Concurrent` row (surface syntax v2 section 7.5), nested forwarders, a
//! thunk stored in a tuple, a partial application, the children of
//! `with-background`, `timeout` and `race`, and the result of a definition
//! whose result type carries a `Concurrent` computation. Every refusal has a
//! variant capturing only shareable values that checks.

mod common;

use common::source_frontend::check_sources;
use std::process::Command;

fn refused(name: &str, src: &str, needle: &str) {
    match check_sources(src, name) {
        Ok(()) => panic!("{name}: expected an error containing {needle:?}, but the program checked"),
        Err(message) => assert!(message.contains(needle), "{name}: error {message:?} does not contain {needle:?}"),
    }
}

fn checks(name: &str, src: &str) {
    if let Err(message) = check_sources(src, name) {
        panic!("{name}: expected the program to check, got {message}");
    }
}

const SHARE: &str = "without shareable evidence";

macro_rules! counterexample {
    ($file:literal) => {
        include_str!(concat!("../../compiler/programs/task-capture-counterexamples/", $file))
    };
}

#[test]
fn counterexample_programs_refuse_mutable_captures_and_admit_shareable_ones() {
    let pairs: [(&str, &str, &str, &str); 7] = [
        ("direct-mutable-capture", counterexample!("direct-mutable-capture.cinch"),
         "literal-safe", counterexample!("literal-safe.cinch")),
        ("opaque-mutable-capture", counterexample!("opaque-mutable-capture.cinch"),
         "literal-safe", counterexample!("literal-safe.cinch")),
        ("wrapped-mutable-capture", counterexample!("wrapped-mutable-capture.cinch"),
         "wrapper-safe", counterexample!("wrapper-safe.cinch")),
        ("computation-forwarder-mutable-capture", counterexample!("computation-forwarder-mutable-capture.cinch"),
         "computation-forwarder-safe", counterexample!("computation-forwarder-safe.cinch")),
        ("function-forwarder-mutable-capture", counterexample!("function-forwarder-mutable-capture.cinch"),
         "function-forwarder-safe", counterexample!("function-forwarder-safe.cinch")),
        ("nested-forwarder-mutable-capture", counterexample!("nested-forwarder-mutable-capture.cinch"),
         "nested-forwarder-safe", counterexample!("nested-forwarder-safe.cinch")),
        ("tuple-thunk-mutable-capture", counterexample!("tuple-thunk-mutable-capture.cinch"),
         "tuple-thunk-safe", counterexample!("tuple-thunk-safe.cinch")),
    ];
    for (bad_name, bad, safe_name, safe) in pairs {
        refused(bad_name, bad, SHARE);
        checks(safe_name, safe);
    }
    refused("partial-application-mutable-capture", counterexample!("partial-application-mutable-capture.cinch"), SHARE);
    checks("partial-application-safe", counterexample!("partial-application-safe.cinch"));
}

#[test]
fn builtin_children_check_their_captures() {
    refused("timeout", TIMEOUT, SHARE);
    checks("timeout-safe", TIMEOUT_SAFE);
    refused("race", RACE, SHARE);
    checks("race-safe", RACE_SAFE);
    refused("with-background", BACKGROUND, SHARE);
    checks("with-background-safe", BACKGROUND_SAFE);
    refused("first-class-timeout", "t: Nat\nt = let f = timeout in 0\nmain: Int\nmain = 0\n", "timeout must be applied directly");
}

#[test]
fn closures_and_scopes_nested_in_a_task_body_carry_their_captures() {
    refused("nested-lambda", NESTEDLAM, SHARE);
    checks("nested-lambda-safe", NESTEDLAM_SAFE);
    refused("nested-scope", NESTEDSCOPE, SHARE);
    checks("nested-scope-safe", NESTEDSCOPE_SAFE);
}

#[test]
fn a_computation_built_elsewhere_crosses_with_its_captures() {
    refused("thunk-local", THUNKVAR, SHARE);
    checks("thunk-local-safe", THUNKVAR_SAFE);
}

#[test]
fn a_forwarder_carries_its_obligation_in_a_concurrent_row() {
    // A closed row says nothing about what the callback captured.
    refused("closed-row-forwarder", CLOSEDROW, "a forwarded task body needs a `Concurrent` row");
    // As a value the forwarder would carry its parameter past the call
    // that checks it.
    refused("partially-applied-forwarder", FWDPARTIAL, "must be fully applied");
}

#[test]
fn a_concurrent_result_is_checked_where_it_is_built() {
    refused("concurrent-result-capturing-bytes", RESULT2_BAD, SHARE);
    checks("concurrent-result", RESULT2);
    refused("plain-result", RESULT2_PLAIN, "its captures are not known here");
    checks("concurrent-result-list", RESULT_LIST);
    refused("plain-result-list", RESULT_LIST_BAD, "its captures are not known here");
}

const TIMEOUT: &str = r#"
work: forall r. Runtime r => Bytes -> [Async r, IO r, Cancel r] Option Nat
work bytes = timeout 100 (bytes-len bytes)
main: Int
main = 0
"#;

const TIMEOUT_SAFE: &str = r#"
work: forall r. Runtime r => Nat -> [Async r, IO r, Cancel r] Option Nat
work count = timeout 100 (count + 1)
main: Int
main = 0
"#;

const RACE: &str = r#"
work: forall r. Runtime r => Bytes -> Nat -> [Async r, IO r, Cancel r] Nat
work bytes count = race (count + 1) (bytes-len bytes)
main: Int
main = 0
"#;

const RACE_SAFE: &str = r#"
work: forall r. Runtime r => Nat -> Nat -> [Async r, IO r, Cancel r] Nat
work other count = race (count + 1) (other + 2)
main: Int
main = 0
"#;

const BACKGROUND: &str = r#"
work: forall r. Runtime r => Bytes -> [Async r, IO r, Cancel r] Nat
work bytes = with-background (ignore (bytes-len bytes)) 7
main: Int
main = 0
"#;

const BACKGROUND_SAFE: &str = r#"
work: forall r. Runtime r => Nat -> [Async r, IO r, Cancel r] Nat
work count = with-background (ignore (count + 1)) 7
main: Int
main = 0
"#;

const NESTEDLAM: &str = r#"
work: Bytes -> [Async r, IO r, Cancel r] Result Int Nat
work bytes = withScope $ \s -> do
  h <- spawn s (\() -> Ok ((\u -> bytes-len bytes) ()))
  joinAllOrCancel s h
main: Int
main = 0
"#;

const NESTEDLAM_SAFE: &str = r#"
work: Nat -> [Async r, IO r, Cancel r] Result Int Nat
work bytes = withScope $ \s -> do
  h <- spawn s (\() -> Ok ((\u -> bytes + 1) ()))
  joinAllOrCancel s h
main: Int
main = 0
"#;

const NESTEDSCOPE: &str = r#"
work: Bytes -> [Async r, IO r, Cancel r] Result Int Nat
work bytes = withScope $ \s -> do
  h <- spawn s (\() -> withScope (\s2 -> Ok (bytes-len bytes)))
  joinAllOrCancel s h
main: Int
main = 0
"#;

const NESTEDSCOPE_SAFE: &str = r#"
work: Nat -> [Async r, IO r, Cancel r] Result Int Nat
work bytes = withScope $ \s -> do
  h <- spawn s (\() -> withScope (\s2 -> Ok (bytes + 1)))
  joinAllOrCancel s h
main: Int
main = 0
"#;

const THUNKVAR: &str = r#"
work: Bytes -> [Async r, IO r, Cancel r] Result Int Nat
work bytes =
  let body: [] Result Int Nat
      body = Ok (bytes-len bytes) in
  withScope $ \s -> do
    h <- spawn s body
    joinAllOrCancel s h
main: Int
main = 0
"#;

const THUNKVAR_SAFE: &str = r#"
work: Nat -> [Async r, IO r, Cancel r] Result Int Nat
work bytes =
  let body: [] Result Int Nat
      body = Ok (bytes + 1) in
  withScope $ \s -> do
    h <- spawn s body
    joinAllOrCancel s h
main: Int
main = 0
"#;

const CLOSEDROW: &str = r#"
fork-io: forall r s x a. Scope r s -> ( [IO r] Result x a) -> [Async r, IO r] Task s x a
fork-io scope body = spawn scope body
main: Int
main = 0
"#;

const FWDPARTIAL: &str = r#"
work: Nat -> [Async r, IO r, Cancel r] Result Int Nat
work count = withScope $ \s -> do
  let go = fork s
  h <- go (Ok count)
  joinAllOrCancel s h
fork: forall r s x a e. Concurrent e => Scope r s -> ( [..e] Result x a) -> [Async r, ..e] Task s x a
fork scope body = spawn scope body
main: Int
main = 0
"#;

const RESULT2: &str = r#"
work: Nat -> [Async r, IO r, Cancel r] Result Int Nat
work count = withScope $ \s -> do
  h <- spawn s (make count)
  joinAllOrCancel s h
make: forall e. Concurrent e => Nat -> [] ( [..e] Result Int Nat)
make n = Ok (n + 1)
main: Int
main = 0
"#;

const RESULT2_BAD: &str = r#"
make: forall e. Concurrent e => Bytes -> [] ( [..e] Result Int Nat)
make b = Ok (bytes-len b)
main: Int
main = 0
"#;

const RESULT2_PLAIN: &str = r#"
work: Nat -> [Async r, IO r, Cancel r] Result Int Nat
work count = withScope $ \s -> do
  h <- spawn s (make count)
  joinAllOrCancel s h
make: Nat -> [] ( [] Result Int Nat)
make n = Ok (n + 1)
main: Int
main = 0
"#;

const RESULT_LIST: &str = r#"
import effect/concurrent (par-map-scope)
work: Nat -> [Async r, IO r, Cancel r] Result LoadError (List Nat)
work count = par-map-scope (tasks count)
tasks: forall e. Concurrent e => Nat -> List ( [..e] Result LoadError Nat)
tasks n = if n == 0 then Nil else Cons (Ok n) (tasks (n - 1))
main: Int
main = 0
"#;

const RESULT_LIST_BAD: &str = r#"
import effect/concurrent (par-map-scope)
work: Nat -> [Async r, IO r, Cancel r] Result LoadError (List Nat)
work count = par-map-scope (tasks count)
tasks: Nat -> List ( [] Result LoadError Nat)
tasks n = if n == 0 then Nil else Cons (Ok n) (tasks (n - 1))
main: Int
main = 0
"#;

/// An intermediate `let` whose value is an opaque call (a method, a
/// primitive) does not hide what the builder returns: the local is judged
/// by its own type at the capture check, so a shareable builder checks.
#[test]
fn an_opaque_let_in_a_concurrent_result_builder_is_judged_by_its_type() {
    checks(
        "opaque-let-arithmetic",
        r#"
tasks: forall e. Concurrent e => Nat -> List ( [..e] Result LoadError Nat)
tasks n = let m = n + 1 in Cons (Ok m) Nil
main: Int
main = 0
"#,
    );
    checks(
        "opaque-let-nested",
        r#"
tasks: forall e. Concurrent e => Nat -> List ( [..e] Result LoadError Nat)
tasks n = let m = n + 1 in let k = m * 2 in Cons (Ok k) Nil
main: Int
main = 0
"#,
    );
    // The same shape capturing a `Bytes` still refuses: the local's type
    // carries the buffer, whatever its construction.
    refused(
        "opaque-let-bytes",
        r#"
tasks: forall e. Concurrent e => Bytes -> List ( [..e] Result LoadError Nat)
tasks b = let m = bytes-len b in Cons (Ok (m + bytes-len b)) Nil
main: Int
main = 0
"#,
        SHARE,
    );
}

/// `$` is juxtaposition, so `f a $ b` is one application of `f` to two
/// arguments. A `Concurrent` position is then a full application, not a
/// partial one, and the prelude's own combinators are usable at the call.
#[test]
fn dollar_application_reaches_a_concurrent_position() {
    refused(
        "dollar-concurrent-capture",
        r#"
work: Bytes -> [Async r, IO r, Cancel r] Result Int Nat
work bytes = withScope $ \s -> do
  h <- spawn s $ Ok (bytes-len bytes)
  joinAllOrCancel s h
main: Int
main = 0
"#,
        SHARE,
    );
    checks(
        "dollar-concurrent-safe",
        r#"
work: Nat -> [Async r, IO r, Cancel r] Result Int Nat
work count = withScope $ \s -> do
  h <- spawn s $ Ok (count + 1)
  joinAllOrCancel s h
main: Int
main = 0
"#,
    );
    refused(
        "dollar-prelude-forwarder",
        r#"
work: Bytes -> [Async r, IO r, Cancel r] Option Nat
work bytes = timeout 100 $ bytes-len bytes
main: Int
main = 0
"#,
        SHARE,
    );
}

/// A `%1` value of type-parameter type moves into the closure the callee
/// builds and runs once, exactly as it does through a direct `spawn`
/// (D77). A shared use of it still refuses.
#[test]
fn a_one_shot_concurrent_position_transfers_a_linear_capture() {
    checks(
        "linear-transfer-through-spawn",
        r#"
work: forall a. a %1 -> [Async r, IO r, Cancel r] Result Int a
work x = withScope $ \s -> do
  h <- spawn s (\() -> Ok x)
  joinAllOrCancel s h
main: Int
main = 0
"#,
    );
    refused(
        "linear-shared-through-spawn",
        r#"
work: forall a. a -> [Async r, IO r, Cancel r] Result Int a
work x = withScope $ \s -> do
  h <- spawn s (\() -> Ok x)
  joinAllOrCancel s h
main: Int
main = 0
"#,
        SHARE,
    );
    refused(
        "linear-twice-through-prelude-forwarder",
        r#"
import effect/concurrent (par-both-scope)
work: forall r. Bytes %1 -> [Async r, IO r, Cancel r] Result Int (Nat, Nat)
work x = par-both-scope (Ok (bytes-len x)) (Ok (bytes-len x))
main: Int
main = 0
"#,
        "must be used exactly once",
    );
}

/// Only a `%1` `Concurrent` position may receive a moved capture. A
/// `%many` parameter lets the callee run the closure any number of times,
/// so a `%1` value stays under the `Share` rule there; a shareable
/// capture is still fine.
#[test]
fn a_many_shot_concurrent_position_does_not_admit_a_transfer() {
    refused(
        "many-shot-linear-capture",
        r#"
consume: forall r. Bytes %1 -> [IO r] Nat
consume b = bytes-len b
work: forall r. Bytes %1 -> [Async r, IO r, Cancel r] Nat
work x = both (consume x)
both: forall e. Concurrent e => ( [..e] Nat) %many -> [..e] Nat
both c = c + c
main: Int
main = 0
"#,
        SHARE,
    );
    checks(
        "many-shot-shareable-capture",
        r#"
both: forall e. Concurrent e => ( [..e] Nat) %many -> [..e] Nat
both c = c + c
work: forall r. Nat -> [Async r, IO r, Cancel r] Nat
work n = both (n + 1)
main: Int
main = 0
"#,
    );
}

/// A `%1` `Concurrent` parameter is a transfer position only when the
/// definition uses it exactly once in a form that preserves the promise.
/// Laundering it through a `%many` position, a tuple field or a partial
/// application would run the caller's capture zero or many times.
#[test]
fn a_forwarder_that_launders_its_parameter_is_not_a_transfer_position() {
    const CONSUME: &str = "\
consume: forall r. Bytes %1 -> [IO r] Nat
consume b = bytes-len b
";
    // Through a `%many` position.
    refused(
        "launder-through-many",
        &format!(
            "{CONSUME}\
#[diverges]
work: forall r. Bytes %1 -> [Async r, IO r, Cancel r] Nat
work x = fwd (consume x)
fwd: forall e. Concurrent e => ( [..e] Nat) %1 -> [..e] Nat
fwd c = both c
both: forall e. Concurrent e => ( [..e] Nat) %many -> [..e] Nat
both c = c + c
main: Int
main = 0
"
        ),
        SHARE,
    );
    // Through a tuple field.
    refused(
        "launder-through-tuple",
        &format!(
            "{CONSUME}\
#[diverges]
work: forall r. Bytes %1 -> [Async r, IO r, Cancel r] Nat
work x = keep (consume x)
keep: forall e. Concurrent e => ( [..e] Nat) %1 -> [..e] Nat
keep c = let p = (c, 0) in case p of
  (c1, _) -> c1 + c1
main: Int
main = 0
"
        ),
        SHARE,
    );
    // Through a partial application.
    refused(
        "launder-through-partial-application",
        &format!(
            "{CONSUME}\
#[diverges]
work: forall r. Bytes %1 -> [Async r, IO r, Cancel r] Nat
work x = twice2 (\\a b -> consume x)
twice2: forall e. Concurrent e => (Nat -> Nat -> [..e] Nat) %1 -> [..e] Nat
twice2 f = let g = f 1 in g 2 + g 3
main: Int
main = 0
"
        ),
        SHARE,
    );
    // A forwarder that only passes the computation to `spawn` preserves it,
    // so the caller may move a capture in.
    checks(
        "forwarder-that-spawns-preserves",
        &format!(
            "{CONSUME}\
fork: forall r s x a e. Concurrent e => Scope r s -> ( [..e] Result x a) %1 -> [Async r, ..e] Task s x a
fork scope body = spawn scope body
#[diverges]
work: forall r. Bytes %1 -> [Async r, IO r, Cancel r] Result Int Nat
work x = withScope $ \\s -> do
  h <- fork s (Ok (consume x))
  joinAllOrCancel s h
main: Int
main = 0
"
        ),
    );
}

/// A task builtin runs its computation once, but that is not proof the
/// parameter is *forced* once inside it. A `%1` capture laundered through a
/// `%many` position inside a spawned task or a blocking offload must still
/// refuse; a direct computation argument (`spawn s f`) stays accepted.
#[test]
fn a_task_body_that_launders_its_capture_is_refused() {
    const CONSUME: &str = "\
consume: forall r. Bytes %1 -> [IO r] Nat
consume b = bytes-len b
";
    const BOTH: &str = "\
both: forall e. Concurrent e => ( [..e] Nat) %many -> [..e] Nat
both c = c + c
";
    refused(
        "spawned-task-launders",
        &format!(
            "{CONSUME}\
#[diverges]
work: forall r. Bytes %1 -> [Async r, IO r, Cancel r] Result Int Nat
work x = fwd (consume x)
#[diverges]
fwd: forall r e. Concurrent e => ( [..e] Nat) %1 -> [Async r, IO r, Cancel r, ..e] Result Int Nat
fwd c = withScope $ \\s -> do
  h <- spawn s (Ok (both c))
  joinAllOrCancel s h
{BOTH}\
main: Int
main = 0
"
        ),
        SHARE,
    );
    refused(
        "blocking-offload-launders",
        &format!(
            "{CONSUME}\
#[diverges]
work: forall r. Bytes %1 -> [Async r, IO r, Cancel r] Nat
work x = fwd (consume x)
#[diverges]
fwd: forall r e. Concurrent e => ( [..e] Nat) %1 -> [Async r, IO r, Cancel r, ..e] Nat
fwd c = run-blocking (both c)
{BOTH}\
main: Int
main = 0
"
        ),
        SHARE,
    );
    // A task that receives the computation directly forces it once.
    checks(
        "direct-computation-argument",
        &format!(
            "{CONSUME}\
fork: forall r s x a e. Concurrent e => Scope r s -> ( [..e] Result x a) %1 -> [Async r, ..e] Task s x a
fork scope body = spawn scope body
#[diverges]
work: forall r. Bytes %1 -> [Async r, IO r, Cancel r] Result Int Nat
work x = withScope $ \\s -> do
  h <- fork s (Ok (consume x))
  joinAllOrCancel s h
main: Int
main = 0
"
        ),
    );
}

/// A `%1` computation parameter grants the one-shot promise only when the
/// definition hands it to a *saturated* task position. A partial application
/// yields a closure that re-runs the callee, and a `case` on a function value
/// aliases it rather than forcing it, so neither preserves the promise.
#[test]
fn a_partial_application_or_function_alias_does_not_preserve_the_promise() {
    const CONSUME: &str = "\
consume: forall r. Bytes %1 -> [IO r] Nat
consume b = bytes-len b
";
    // A partial application of a `%1` helper: `h 1 + h 2` forces twice.
    refused(
        "partial-application-position",
        &format!(
            "{CONSUME}\
#[diverges]
work: forall r. Bytes %1 -> [Async r, IO r, Cancel r] Nat
work x = fwd (consume x)
fwd: forall e. Concurrent e => ( [..e] Nat) %1 -> [..e] Nat
fwd c = let h = g c in h 1 + h 2
g: forall e. ( [..e] Nat) %1 -> Nat -> [..e] Nat
g t n = case t of m -> m + n
main: Int
main = 0
"
        ),
        SHARE,
    );
    // A `case` on a function value aliases it; `g () + g ()` runs twice.
    refused(
        "function-valued-case-alias",
        &format!(
            "{CONSUME}\
#[diverges]
work: forall r. Bytes %1 -> [Async r, IO r, Cancel r] Nat
work x = fwd (\\u -> consume x)
fwd: forall e. Concurrent e => (Unit -> [..e] Nat) %1 -> [..e] Nat
fwd f = case f of g -> g () + g ()
main: Int
main = 0
"
        ),
        SHARE,
    );
}

/// A `%1` capture moves through the shipped prelude forwarders, whose own
/// bodies pass their computation to a task builtin. The `timeout` chain is
/// the deepest: `timeout` forces `run-timeout`, which spawns its worker.
/// Both must stay accepted, and their laundering counterparts refused.
#[test]
fn prelude_forwarders_accept_a_moved_capture() {
    checks(
        "par-both-scope",
        r#"
import effect/concurrent (par-both-scope)
consume: forall r. Bytes %1 -> [IO r] Nat
consume b = bytes-len b
#[diverges]
work: forall r. Bytes %1 -> [Async r, IO r, Cancel r] Result Int (Nat, Nat)
work x = par-both-scope (Ok (consume x)) (Ok 1)
main: Int
main = 0
"#,
    );
    checks(
        "clock-timeout",
        r#"
import effect/clock (timeout, Duration, Timeout)
consume: forall r. Bytes %1 -> [IO r] Nat
consume b = bytes-len b
#[diverges]
work: forall r. Bytes %1 -> [Async r, IO r, Cancel r] Nat
work x = case timeout (Duration 100) (consume x) of
  Finished n -> n
  TimedOut -> 0
main: Int
main = 0
"#,
    );
    // The same shapes with a shared buffer stay refused.
    refused(
        "par-both-scope-shared",
        r#"
import effect/concurrent (par-both-scope)
#[diverges]
work: forall r. Bytes -> [Async r, IO r, Cancel r] Result Int (Nat, Nat)
work x = par-both-scope (Ok (bytes-len x)) (Ok 1)
main: Int
main = 0
"#,
        SHARE,
    );
    refused(
        "clock-timeout-shared",
        r#"
import effect/clock (timeout, Duration, Timeout)
#[diverges]
work: forall r. Bytes -> [Async r, IO r, Cancel r] Nat
work x = case timeout (Duration 100) (bytes-len x) of
  Finished n -> n
  TimedOut -> 0
main: Int
main = 0
"#,
        SHARE,
    );
}

/// A definition's `%1` computation parameter is a transfer position only
/// when its own body uses it exactly once without laundering the promise.
/// The verdict must not depend on declaration order (a forward reference is
/// not optimistically trusted) and must resolve a callee by identity, not by
/// spelling (a local binding shadows a top-level name).
#[test]
fn a_forwarder_verdict_is_order_independent_and_shadowing_is_refused() {
    const CONSUME: &str = "\
consume: forall r. Bytes %1 -> [IO r] Nat
consume b = bytes-len b
";
    const HEADER: &str = "\
#[diverges]
work: forall r. Bytes %1 -> [Async r, IO r, Cancel r] Nat
work x = fwd (consume x)
main: Int
main = 0
";
    // The laundering callee sorts *after* the forwarder (a forward
    // reference) and *before* it: both refuse.
    for (name, callee_name) in [("forward-reference", "zzz"), ("backward-reference", "aaa")] {
        refused(
            name,
            &format!(
                "{CONSUME}{HEADER}\
fwd: forall e. Concurrent e => ( [..e] Nat) %1 -> [..e] Nat
fwd c = {callee_name} c
{callee_name}: forall e. Concurrent e => ( [..e] Nat) %1 -> [..e] Nat
{callee_name} c = both c
both: forall e. Concurrent e => ( [..e] Nat) %many -> [..e] Nat
both c = c + c
"
            ),
            SHARE,
        );
    }
    // A local lambda shadows the top-level `keep`; the forwarder's own body
    // forces its parameter twice, so it does not preserve the promise.
    refused(
        "shadowed-top-level-name",
        &format!(
            "{CONSUME}{HEADER}\
fwd: forall e. Concurrent e => ( [..e] Nat) %1 -> [..e] Nat
fwd c = let keep = \\t -> (case t of n -> n) + (case t of m -> m) in keep c
keep: forall e. Concurrent e => ( [..e] Nat) %1 -> [..e] Nat
keep t = case t of n -> n
"
        ),
        SHARE,
    );
    // A local named like the `spawn` builtin does not grant task authority.
    refused(
        "shadowed-builtin-name",
        &format!(
            "{CONSUME}{HEADER}\
fwd: forall e. Concurrent e => ( [..e] Nat) %1 -> [..e] Nat
fwd c = let spawn = \\t -> both t in spawn c
both: forall e. Concurrent e => ( [..e] Nat) %many -> [..e] Nat
both c = c + c
"
        ),
        SHARE,
    );
}

/// A `%1` value of type-parameter type also moves through a prelude
/// forwarder's `Concurrent` position: it is used exactly once there, so
/// the move transfers.
#[test]
fn a_linear_type_parameter_moves_through_a_prelude_forwarder() {
    checks(
        "linear-type-parameter-forwarded",
        r#"
import effect/concurrent (par-both-scope)
work: forall r a. a %1 -> [Async r, IO r, Cancel r] Result Int (a, Nat)
work x = par-both-scope (Ok x) (Ok 1)
main: Int
main = 0
"#,
    );
}

/// `run-blocking` and `run-blocking-with-cancel` run their computation on a
/// thread of its own, joined before the call returns. A `%1` buffer may
/// move into the closure written there; a shared buffer, or a computation
/// built elsewhere, must be shareable.
#[test]
fn blocking_offload_checks_its_captures() {
    refused(
        "run-blocking-shared-bytes",
        r#"
#[diverges]
work: forall r. Runtime r => Bytes -> [Async r, IO r, Cancel r] Nat
work bytes = run-blocking (bytes-len bytes)
main: Int
main = 0
"#,
        SHARE,
    );
    checks(
        "run-blocking-linear-bytes",
        r#"
#[diverges]
work: forall r. Runtime r => Bytes %1 -> [Async r, IO r, Cancel r] Nat
work bytes = run-blocking (bytes-len bytes)
main: Int
main = 0
"#,
    );
    checks(
        "run-blocking-shareable",
        r#"
#[diverges]
work: forall r. Runtime r => Nat -> [Async r, IO r, Cancel r] Nat
work count = run-blocking (count + 1)
main: Int
main = 0
"#,
    );
    refused(
        "run-blocking-with-cancel-shared-bytes",
        r#"
#[diverges]
work: forall r. Runtime r => Bytes -> [Async r, IO r, Cancel r] Nat
work bytes = run-blocking-with-cancel () (bytes-len bytes)
main: Int
main = 0
"#,
        SHARE,
    );
    checks(
        "run-blocking-with-cancel-linear-bytes",
        r#"
#[diverges]
work: forall r. Runtime r => Bytes %1 -> [Async r, IO r, Cancel r] Nat
work bytes = run-blocking-with-cancel () (bytes-len bytes)
main: Int
main = 0
"#,
    );
}

/// A forwarder that takes the scope it spawns into (`fork scope body`)
/// runs its callback under that scope, so a capture of a region that
/// predates the scope crosses exactly as it does through a direct
/// `spawn`. A `Mut` capture still refuses in both shapes.
#[test]
fn a_forwarded_callback_runs_under_the_scope_it_is_given() {
    const FORK: &str = "\
fork: forall r s x a e. Concurrent e => Scope r s -> ( [..e] Result x a) -> [Async r, ..e] Task s x a
fork scope body = spawn scope body
";
    // `Ref` of a caller region, through the forwarder and through `spawn`:
    // both accept, so the forwarder is not stricter than the builtin.
    let reference = "\
#[diverges]
work: forall r g. Ref g Nat -> [Async r, IO r, Cancel r] Result Int Nat
work b = withScope $ \\s -> do
  h <- fork s (Ok (copyOut b))
  joinAllOrCancel s h
main: Int
main = 0
";
    checks("forwarded-ref-capture", &format!("{FORK}{reference}"));
    let direct = reference.replace("fork s (Ok (copyOut b))", "spawn s (\\() -> Ok (copyOut b))");
    checks("direct-ref-capture", &format!("{FORK}{direct}"));
    // `Mut` refuses through both: the exclusive borrow never crosses.
    let exclusive = "\
#[diverges]
work: forall r g. Mut g Bytes -> [Async r, IO r, Cancel r] Result Int Nat
work m = withScope $ \\s -> do
  h <- fork s (Ok (bytes-len (copyOut m)))
  joinAllOrCancel s h
main: Int
main = 0
";
    refused(
        "forwarded-mut-capture",
        &format!("{FORK}{exclusive}"),
        "exclusive `Mut` borrow cannot cross a task boundary",
    );
}

/// The `Concurrent`-result and forwarder checks are what a caller relies
/// on across a module boundary. A checked module's equations are released
/// once its bodies are done, so the arity must survive that: the CLI must
/// accept the same programs in-memory checking accepts.
#[test]
fn cross_module_concurrent_uses_check_under_the_cli() {
    let dir = tempfile::tempdir().expect("project dir");
    let write = |name: &str, text: &str| {
        std::fs::write(dir.path().join(name), text).expect("write source");
    };
    write(
        "Lib.cinch",
        "\
module Lib
  export make, measure, fork
  make: forall e. Concurrent e => Nat -> [] ( [..e] Result Int Nat)
  make n = Ok (n + 1)
  measure: Nat -> Unit -> Result Int Nat
  measure n u = Ok n
  fork: forall r s x a e. Concurrent e => Scope r s -> ( [..e] Result x a) -> [Async r, ..e] Task s x a
  fork scope body = spawn scope body
",
    );
    write(
        "Main.cinch",
        "\
module main
  import Lib (make, measure, fork)
  work: Nat -> [Async r, IO r, Cancel r] Result Int Nat
  work count = withScope $ \\s -> do
    h <- spawn s (make count)
    joinAllOrCancel s h
  partial: Nat -> [Async r, IO r, Cancel r] Result Int Nat
  partial count = withScope $ \\s -> do
    h <- spawn s (measure count)
    joinAllOrCancel s h
  forwarded: Nat -> [Async r, IO r, Cancel r] Result Int Nat
  forwarded count = withScope $ \\s -> do
    h <- fork s (Ok (count + 1))
    joinAllOrCancel s h
  main: Int
  main = 0
",
    );
    let caches = tempfile::tempdir().expect("cache dir");
    let output = Command::new(env!("CARGO_BIN_EXE_cinch"))
        .current_dir(dir.path())
        .args(["check", "Main.cinch"])
        .env_remove("CINCH_BASE")
        .env_remove("CINCH_STDLIB")
        .env("CINCH_BASE_CACHE", "0")
        .env("CINCH_NO_QUERY_CACHE", "1")
        .env("CINCH_SHARED_CACHE", caches.path().join("shared"))
        .env("CINCH_STORE", caches.path().join("store"))
        .output()
        .expect("run cinch");
    assert_eq!(
        output.status.code(),
        Some(0),
        "cross-module `Concurrent` use must check: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    // The same program with a `Bytes` capture still refuses at the call,
    // so the acceptance is not vacuous.
    write(
        "Main.cinch",
        "\
module main
  import Lib (fork)
  work: Bytes -> [Async r, IO r, Cancel r] Result Int Nat
  work bytes = withScope $ \\s -> do
    h <- fork s (Ok (bytes-len bytes))
    joinAllOrCancel s h
  main: Int
  main = 0
",
    );
    let refused = Command::new(env!("CARGO_BIN_EXE_cinch"))
        .current_dir(dir.path())
        .args(["check", "Main.cinch"])
        .env_remove("CINCH_BASE")
        .env_remove("CINCH_STDLIB")
        .env("CINCH_BASE_CACHE", "0")
        .env("CINCH_NO_QUERY_CACHE", "1")
        .env("CINCH_SHARED_CACHE", caches.path().join("shared2"))
        .env("CINCH_STORE", caches.path().join("store2"))
        .output()
        .expect("run cinch");
    assert_ne!(refused.status.code(), Some(0), "a `Bytes` capture must still refuse");
}

#[test]
fn share_given_is_admitted_and_copy_given_is_rejected_for_task_capture() {
    checks(
        "share-given-task-capture",
        r#"
work: forall r a. (Runtime r, Share a) => a -> [Async r, IO r, Cancel r] Result Int a
work x = withScope $ \s -> do
  h <- spawn s (Ok x)
  joinAllOrCancel s h
main: Int
main = 0
"#,
    );
    refused(
        "copy-given-task-capture-rejected",
        r#"
work: forall r a. (Runtime r, Copy a) => a -> [Async r, IO r, Cancel r] Result Int a
work x = withScope $ \s -> do
  h <- spawn s (Ok x)
  joinAllOrCancel s h
main: Int
main = 0
"#,
        SHARE,
    );
}

#[test]
fn affine_and_timeout_oneshot_capture_rules() {
    checks(
        "affine-spawn-transfer",
        r#"
work: forall r. Runtime r => (Bytes) %aff -> [Async r, IO r, Cancel r] Result Int Nat
work b = withScope $ \s -> do
  h <- spawn s (Ok (bytes-len b))
  joinAllOrCancel s h
main: Int
main = 0
"#,
    );
    checks(
        "linear-timeout-oneshot",
        r#"
work: forall r. Runtime r => (Bytes) %1 -> [Async r, IO r, Cancel r] Option Nat
work b = timeout 100 (bytes-len b)
main: Int
main = 0
"#,
    );
    checks(
        "affine-timeout-oneshot",
        r#"
work: forall r. Runtime r => (Bytes) %aff -> [Async r, IO r, Cancel r] Option Nat
work b = timeout 100 (bytes-len b)
main: Int
main = 0
"#,
    );
    refused(
        "linear-in-affine-forwarder-rejected",
        r#"
aff-fwd: forall e. Concurrent e => ([..e] Nat) %aff -> [..e] Nat
aff-fwd act = 0
work: forall r. Runtime r => (Bytes) %1 -> [Async r, IO r, Cancel r] Nat
work b = aff-fwd (bytes-len b)
main: Int
main = 0
"#,
        "",
    );
}

#[test]
fn mut_borrow_inside_composite_types_is_rejected() {
    refused(
        "mut-inside-option-rejected",
        r#"
work: forall r g. Runtime r => Option (Mut g Nat) -> [Async r, IO r, Cancel r] Result Int Bool
work m = withScope $ \s -> do
  let check _ = case m of Some _ -> True; None -> False
  h <- spawn s (Ok (check ()))
  joinAllOrCancel s h
main: Int
main = 0
"#,
        "Mut",
    );
    refused(
        "mut-inside-tuple-rejected",
        r#"
work: forall r g. Runtime r => (Mut g Nat, Nat) -> [Async r, IO r, Cancel r] Result Int Nat
work p = withScope $ \s -> do
  h <- spawn s (Ok (snd p))
  joinAllOrCancel s h
main: Int
main = 0
"#,
        "Mut",
    );
}

#[test]
fn row_parameterized_adt_captures_are_checked() {
    refused(
        "row-param-adt-nonshareable-rejected",
        r#"
data Box a
  | MkBox a

work: forall r. Runtime r => Bytes -> [Async r, IO r, Cancel r] Result Int Nat
work b = case MkBox (\_ -> Ok (bytes-len b)) of
  MkBox f -> withScope $ \s -> do
    h <- spawn s (f ())
    joinAllOrCancel s h
main: Int
main = 0
"#,
        SHARE,
    );
    checks(
        "row-param-adt-shareable-accepted",
        r#"
data Box a
  | MkBox a

work: forall r. Runtime r => Nat -> [Async r, IO r, Cancel r] Result Int Nat
work n = case MkBox (\_ -> Ok (n + 1)) of
  MkBox f -> withScope $ \s -> do
    h <- spawn s (f ())
    joinAllOrCancel s h
main: Int
main = 0
"#,
    );
}

#[test]
fn recursive_cycle_concurrent_forwarder_does_not_grant_oneshot_transfer() {
    refused(
        "recursive-cycle-forwarder-rejected",
        r#"
#[diverges]
cyc-fwd: forall e. Concurrent e => Nat -> ([..e] Nat) %1 -> [..e] Nat
cyc-fwd n act = if n == 0 then act else cyc-fwd (n - 1) act

work: forall r. Runtime r => (Bytes) %1 -> [Async r, IO r, Cancel r] Nat
work b = cyc-fwd 2 (bytes-len b)
main: Int
main = 0
"#,
        "",
    );
}
