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
