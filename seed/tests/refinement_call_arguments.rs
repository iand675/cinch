//! Refinement obligations at a call read through the calls in its
//! arguments. A saturated call of a pure global is one index term
//! wherever it is spelled, and its declared result refinement is a fact
//! about that term. The negatives keep what makes this sound: the callee's
//! refinement must imply the obligation, an effectful call is no term,
//! a local that shadows a refined global carries no refinement, and a
//! fact about buffer contents does not survive a write to the buffer.

mod common;

fn expect_checks(name: &str, source: &str) {
    if let Err(error) = common::source_frontend::check_sources(source, name) {
        panic!("{name}: expected the program to check, got: {error}");
    }
}

fn expect_refused(name: &str, source: &str, needles: &[&str]) {
    match common::source_frontend::check_sources(source, name) {
        Ok(()) => panic!("{name}: expected a refusal, but the program checked"),
        Err(error) => {
            for needle in needles {
                assert!(error.contains(needle), "{name}: expected `{needle}` in: {error}");
            }
        }
    }
}

/// The `text/regex` encoder: the byte written is `nat-rem` of a call, and
/// the opcode reader is defined after its caller, as in the library.
#[test]
fn a_remainder_of_a_call_is_bounded_by_its_divisor() {
    expect_checks("regex-shape", r#"import data/bytes
import data/nat
import data/core

data Instr
  | IChar: Nat -> Instr
  | IAny: Instr

encode-from: (pc: Nat) -> List Instr -> { out: Bytes | 16 * pc <= bytes-len out }
encode-from pc instrs = case instrs of
  Nil -> bytes-new (16 * pc)
  Cons i rest ->
    let out = encode-from (pc + 1) rest in
    let u = bytes-set out (16 * pc) (nat-rem (instr-op i) 256) in
    out

instr-op: Instr -> Nat
instr-op i = case i of
  IChar _ -> 3
  IAny -> 5

main: Int
main = 0
"#);
}

/// The YAML state readers of `text/yaml`: `y-line-end` scans the buffer's
/// contents, and its result refinement names the buffer through `y-src`.
const YSTATE: &str = r#"import data/bytes

data YState
  | YState: Bytes -> Nat -> YState

y-src: YState -> Bytes
y-src s = case s of
  YState b o -> b

y-off: YState -> Nat
y-off s = case s of
  YState b o -> o

scan-eol: (b: Bytes) -> (i: Nat) -> { r: Nat | r <= bytes-len b }
scan-eol b i = if i < bytes-len b then (if bytes-get b i == 10 then i else bytes-len b) else bytes-len b

y-line-end: (s: YState) -> { r: Nat | r <= bytes-len (y-src s) }
y-line-end s = scan-eol (y-src s) (y-off s)

bs-line-text: (j <= bytes-len b) => (b: Bytes) -> (i: Nat) -> (j: Nat) -> Nat
bs-line-text b i j = i + j
"#;

#[test]
fn a_callee_result_refinement_discharges_an_obligation_over_the_same_call() {
    expect_checks("yaml-inline", &format!("{YSTATE}
collect: YState -> Nat
collect s = bs-line-text (y-src s) (y-off s) (y-line-end s)

main: Int
main = 0
"));
    expect_checks("yaml-repeated", &format!("{YSTATE}
collect: YState -> Nat
collect s = bs-line-text (y-src s) (y-off s) (y-line-end s) + bs-line-text (y-src s) 0 (y-line-end s)

main: Int
main = 0
"));
}

#[test]
fn a_callee_result_refinement_that_does_not_imply_the_obligation_is_refused() {
    expect_refused("yaml-weaker-refinement", &format!("{YSTATE}
y-line-past: (s: YState) -> {{ r: Nat | r <= bytes-len (y-src s) + 1 }}
y-line-past s = y-line-end s + 1

collect: YState -> Nat
collect s = bs-line-text (y-src s) (y-off s) (y-line-past s)

main: Int
main = 0
"), &["(yaml-weaker-refinement.y-line-past s) <=", "needs `Dec` evidence"]);
}

/// Two evaluations of an effectful call are two values: neither is an
/// index term, so `tick () <= tick ()` is not a reflexive fact.
#[test]
fn an_effectful_call_argument_is_not_an_index_term() {
    expect_refused("effectful-argument", r#"effect Tick
  tick: Nat -> [Tick] Nat

next: Nat -> [Tick] Nat
next u = tick u

ordered: (i <= j) => (i: Nat) -> (j: Nat) -> Nat
ordered i j = j - i

probe: Nat -> [Tick] Nat
probe x = ordered (next x) (next x)

main: Int
main = 0
"#, &["(effectful-argument.next x) <= (effectful-argument.next x)", "needs `Dec` evidence"]);
}

/// A local named like the refined global is a different function: the
/// global's result refinement says nothing about it.
#[test]
fn a_local_shadowing_a_refined_global_carries_no_refinement() {
    expect_refused("shadowing-local", &format!("{YSTATE}
collect: YState -> Nat
collect s =
  let y-line-end = \\t -> y-off t + 100 in
  bs-line-text (y-src s) (y-off s) (y-line-end s)

main: Int
main = 0
"), &["(y-line-end s) <=", "needs `Dec` evidence"]);
}

/// A fact about a call that reads a buffer's contents goes stale when the
/// buffer is written before the obligation that would use it.
#[test]
fn a_content_fact_does_not_survive_a_write() {
    expect_refused("byte-write", r#"import data/bytes

first: Bytes -> Nat
first b = if 0 < bytes-len b then bytes-get b 0 else 0

need: (x <= 3) => (x: Nat) -> Nat
need x = x

probe: Bytes -> Nat
probe b =
  if 0 < bytes-len b && first b <= 3 then
    let u = bytes-set b 0 200 in
    need (first b)
  else 0

main: Int
main = 0
"#, &["(byte-write.first b) <= 3", "needs `Dec` evidence"]);
}
