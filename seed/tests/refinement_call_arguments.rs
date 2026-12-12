//! Refinement obligations at a call read through the calls in its
//! arguments. A saturated call of a pure global is one index term
//! wherever it is spelled, and its declared result refinement is a fact
//! about that term. The negatives keep what makes this sound: the callee's
//! refinement must imply the obligation, an effectful call is no term,
//! a local that shadows a refined global carries no refinement, and a
//! fact about buffer contents does not survive a write to the buffer,
//! whether it is held, handed through a call, or kept in data.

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

/// A fact over a call that reads no buffer contents survives a write to
/// the buffer: the fact exists and is used. The same shape over a call
/// that does read the contents, through a function value, is refused,
/// whether the program releases checked bodies or retains them.
#[test]
fn a_content_fact_does_not_survive_a_write() {
    expect_checks("record-reader-across-write", &format!("{YSTATE}
need: (x <= 3) => (x: Nat) -> Nat
need x = x

probe: YState -> Nat
probe s = if y-off s <= 3 then (let u = (if 0 < bytes-len (y-src s) then bytes-set (y-src s) 0 200 else ()) in need (y-off s)) else 0

main: Int
main = 0
"));
    for (name, retention) in [
        ("function-value-reader-across-write", ""),
        ("function-value-reader-retained", RETAIN_BODIES),
    ] {
        expect_refused(name, &format!("{HIGHER_ORDER}{retention}
probe: Bytes -> Nat
probe b = let rd = at b in if 0 < bytes-len b && ap rd 0 <= 3 then (let u = bytes-set b 0 200 in need (ap rd 0)) else 0

main: Int
main = 0
"), &[&format!("({name}.ap rd 0) <= 3"), "needs `Dec` evidence"]);
    }
}

/// A byte reader passed as a function value and applied by a pure callee.
const HIGHER_ORDER: &str = r#"import data/bytes

ap: (Nat -> Nat) -> Nat -> Nat
ap f = f

ident: forall a. a -> a
ident x = x

at: Bytes -> Nat -> Nat
at b i = if i < bytes-len b then bytes-get b i else 0

need: (x <= 3) => (x: Nat) -> Nat
need x = x
"#;

/// A `proof` declaration makes the program retain every checked body, so
/// a callee's own scan, not the verdict recorded for a released body,
/// decides what a call of it reads. That scan covers no more arguments
/// than the callee takes: `ap f = f` reads nothing, `ap rd 0` reads what
/// `rd` reads.
const RETAIN_BODIES: &str = r#"
proof retained: Eq 3 3
retained = refl
"#;

/// A pure callee that applies a function it is given (by returning it to
/// an over-application, or through another pure callee) reads whatever
/// that function reads; its own body shows no read.
#[test]
fn a_callee_applying_a_function_value_observes_what_it_applies() {
    for (name, wrap, retention) in [
        ("wrap-ap", "wrap g = ap g 0", ""),
        ("wrap-ident", "wrap g = ident g 0", ""),
        ("wrap-ap-retained", "wrap g = ap g 0", RETAIN_BODIES),
        ("wrap-ident-retained", "wrap g = ident g 0", RETAIN_BODIES),
    ] {
        expect_refused(name, &format!("{HIGHER_ORDER}{retention}
wrap: (Nat -> Nat) -> Nat
{wrap}

probe: Bytes -> Nat
probe b = let rd = at b in if 0 < bytes-len b && wrap rd <= 3 then (let u = bytes-set b 0 200 in need (wrap rd)) else 0

main: Int
main = 0
"), &[&format!("({name}.wrap rd) <= 3"), "needs `Dec` evidence"]);
    }
}

/// A class dictionary is a runtime parameter of its callee but never a
/// visible argument of an index application: `ap2 rd 0` over `ap2 f = f`
/// supplies one argument more than the definition takes, and `ap2`'s
/// result after its one visible parameter is a function.
#[test]
fn a_constrained_callee_counts_only_its_visible_parameters() {
    for (name, retention) in [("constrained-over-applied", ""), ("constrained-over-applied-retained", RETAIN_BODIES)] {
        expect_refused(name, &format!("import data/bytes
import data/nat
{retention}
ap2: forall a. (eq: Eq a) => (a -> Nat) -> a -> Nat
ap2 f = f

at: Bytes -> Nat -> Nat
at b i = if i < bytes-len b then bytes-get b i else 0

need: (x <= 3) => (x: Nat) -> Nat
need x = x

probe: Bytes -> Nat
probe b = let rd = at b in if 0 < bytes-len b && ap2 rd 0 <= 3 then (let u = bytes-set b 0 200 in need (ap2 rd 0)) else 0

main: Int
main = 0
"), &[&format!("({name}.ap2 @(Nat)"), "rd 0) <= 3", "needs `Dec` evidence"]);
    }
}

/// A callee's result refinement holds only of calls that ran under its
/// preconditions: not of a call the other side of `&&` or `||` skipped.
#[test]
fn a_result_refinement_needs_the_call_to_have_run() {
    for (name, body) in [
        ("skipped-by-and", "probe n = if 0 < n && pos-witness n <= 3 then 0 else need-pos n"),
        ("skipped-by-or", "probe n = if n == 0 || pos-witness n <= 3 then need-pos n else 0"),
    ] {
        expect_refused(name, &format!("pos-witness: (n: {{ x: Nat | 0 < x }}) -> {{ r: Nat | r < n }}
pos-witness n = 0

need-pos: (0 < x) => (x: Nat) -> Nat
need-pos x = x

probe: Nat -> Nat
{body}

main: Int
main = 0
"), &["the obligation `0 < n`", "needs `Dec` evidence"]);
    }
}

/// A precondition that admits a callee's result fact is read like any
/// other evidence. Stated about a mutable cell before a write, it admits
/// nothing after it: with `m = 5` and `p = q = 0` the write passes `0`.
#[test]
fn a_result_fact_admitted_by_stale_evidence_is_refused() {
    let source = |write: &str| format!("pos-witness: (x: {{ v: Nat | 0 < v }}) -> {{ r: Nat | r < x }}
pos-witness x = 0

need-pos: (0 < x) => (x: Nat) -> Nat
need-pos x = x

probe: forall region. Mut region Nat -> Nat -> Nat -> Nat
probe m p q = if q + 1 <= copyOut m + p && p <= q && pos-witness (copyOut m) <= 5 then (let u = {write} in need-pos (copyOut m)) else 0

main: Int
main = 0
");
    expect_checks("precondition-without-write", &source("()"));
    expect_refused("precondition-across-write", &source("refSet m 0"), &["stale evidence", "invalidated by the write"]);
}

/// Readers of a buffer that an index term reaches through a field, a
/// thunk or a codata observation.
const READERS: &str = r#"import data/bytes

data P = {
  v: Nat,

}

codata S = {
  hd: Nat,

}

rd: Bytes -> P
rd b = P { v = if 0 < bytes-len b then bytes-get b 0 else 0 }

lz: Bytes -> Later Nat
lz b = delay (\() -> if 0 < bytes-len b then bytes-get b 0 else 0)

lzp: Bytes -> Later P
lzp b = delay (\() -> rd b)

mk: Bytes -> S
mk b = S { hd = if 0 < bytes-len b then bytes-get b 0 else 0 }

need: (x <= 3) => (x: Nat) -> Nat
need x = x

need-field: ((rd b).v <= 3) => (b: Bytes) -> Nat
need-field b = 0

need-record: (r.v <= 3) => (r: P) -> Nat
need-record r = 0

need-observed: (xs.hd <= 3) => (xs: S) -> Nat
need-observed xs = 0
"#;

/// The write the reader tests cross.
const BUFFER_WRITE: &str = "(if 0 < bytes-len b then bytes-set b 0 200 else ())";

/// A field of a call's result and a forced thunk a call returns are read
/// through the call, and each observation of a codata value runs a
/// closure over what it captured (`xs.hd` reads the buffer `mk b` holds
/// at every observation): evidence about any of them does not survive a
/// write to the buffer. Without the write, the evidence discharges a
/// precondition that names the field or the observation. The forced
/// reading has no such precondition, and re-reading it in an argument
/// passes the buffer to `lz` again, so only the write is shown for it.
#[test]
fn a_projected_forced_or_observed_reader_does_not_survive_a_write() {
    for (name, body) in [
        ("projected-reader", "case decide ((rd b).v <= 3) of
  Yes w -> let u = {write} in need-field b
  No _ -> 0"),
        ("observed-reader", "let xs = mk b in case decide (xs.hd <= 3) of
  Yes w -> let u = {write} in need-observed xs
  No _ -> 0"),
    ] {
        expect_checks(&format!("{name}-without-write"), &reader_probe(body, "()"));
        expect_refused(&format!("{name}-across-write"), &reader_probe(body, BUFFER_WRITE), &["stale evidence"]);
    }
    expect_refused("forced-reader-across-write", &reader_probe("case decide (force (lz b) <= 3) of
  Yes w -> let u = {write} in need (force (lz b))
  No _ -> 0", BUFFER_WRITE), &["stale evidence", "`$byte-content`"]);
}

/// A buffer reader, and a function that needs a proof about it.
const BUFFER_PROOF: &str = r#"import data/bytes

rd0: Bytes -> Nat
rd0 b = if 0 < bytes-len b then bytes-get b 0 else 0

need-rd-proof: (b: Bytes) -> (w: rd0 b <= 3) -> Nat
need-rd-proof b w = 0

prop Small (b: Bytes) = rd0 b <= 3
"#;

/// A hypothesis that is an implication, an equivalence, a quantified
/// statement or a defined proposition about a buffer's contents reads the
/// buffer as a comparison does. After a write it proves nothing (`by
/// grind` applies the implication to the antecedent `p`, or instantiates
/// the quantifier) and cannot be passed on; without the write it can. The
/// antecedent is a proof parameter because a branch on `0 < bytes-len b`
/// would itself be a call, which already ends any byte-content fact.
#[test]
fn a_compound_hypothesis_about_a_buffer_does_not_survive_a_write() {
    for (name, hypothesis, using) in [
        ("implication-applied", "0 < bytes-len b ==> rd0 b <= 3", "need-rd-proof b (by grind)"),
        ("implication-passed", "0 < bytes-len b ==> rd0 b <= 3", "pass-on b h"),
        ("equivalence-passed", "rd0 b <= 3 <-> True", "pass-on b h"),
        ("quantified-applied", "forall (i: Nat). rd0 b <= 3", "need-rd-proof b (by grind)"),
        ("defined-passed", "Small b", "pass-on b h"),
    ] {
        let source = |write: &str| format!("{BUFFER_PROOF}
pass-on: (b: Bytes) -> (h: {hypothesis}) -> Nat
pass-on b h = 0

use: (b: Bytes) -> (p: 0 < bytes-len b) -> (h: {hypothesis}) -> Nat
use b p h = let u = {write} in {using}

main: Int
main = 0
");
        expect_checks(&format!("{name}-without-write"), &source("()"));
        expect_refused(&format!("{name}-across-write"), &source(BUFFER_WRITE), &["stale evidence", "`$byte-content`"]);
    }
}

/// A proof about `force t` for a `Later` parameter `t` never forced `t`,
/// so it says nothing about what forcing `t` after a write reads. No
/// accepted program reaches that: in a type, `force t` is the builtin
/// applied to `t`, a call that counts as a reader, so passing the proof on
/// after a write is refused; in a body, `force t` is a forced index term,
/// a different proposition that the proof does not state; and a caller
/// with a fact about the delayed body cannot supply the proof, since the
/// builtin application does not reduce. These refusals are pinned: a
/// change to any of them must keep a forced thunk a reader.
#[test]
fn a_proof_about_a_forced_parameter_does_not_survive_a_write() {
    let source = |write: &str, using: &str, caller: &str| format!("{BUFFER_PROOF}
need: (x <= 3) => (x: Nat) -> Nat
need x = x

pass-on: (t: Later Nat) -> (w: force t <= 3) -> Nat
pass-on t w = 0

use-thunk: (b: Bytes) -> (t: Later Nat) -> (w: force t <= 3) -> Nat
use-thunk b t w = let u = {write} in {using}
{caller}
main: Int
main = 0
");
    expect_refused("forced-parameter-passed", &source(BUFFER_WRITE, "pass-on t w", ""), &["stale evidence", "`$byte-content`"]);
    expect_refused("forced-parameter-needed", &source(BUFFER_WRITE, "need (force t)", ""),
        &["`w` is evidence of `(force t) <= 3`, not of `(force t) <= 3`"]);
    expect_refused("forced-parameter-supplied", &source("()", "pass-on t w", "
probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> use-thunk b (delay (\\() -> rd0 b)) w
  No _ -> 0
"), &["index mismatch", "not of `(force (delay"]);
}

/// `probe b = {body}` over the readers, with `{write}` in the body replaced.
fn reader_probe(body: &str, write: &str) -> String {
    format!("{READERS}
probe: Bytes -> Nat
probe b = {}

main: Int
main = 0
", body.replace("{write}", write))
}

/// A decision about a codata observation held across a write does not
/// yield evidence after it. The decision's type, `Dec (xs.hd <= 3)`, is
/// judged with no local `xs` in scope, so the observation is recognised
/// by its name among the codata types' observations, and the decision
/// carries the epoch at which it was made.
#[test]
fn a_decision_about_an_observation_does_not_survive_a_write() {
    let body = "let xs = mk b in
  let d = decide (xs.hd <= 3) in
  let u = {write} in
  case d of
    Yes w -> need-observed xs
    No _ -> 0";
    expect_checks("held-decision-without-write", &reader_probe(body, "()"));
    expect_refused("held-decision-across-write", &reader_probe(body, BUFFER_WRITE),
        &["stale evidence", "`$byte-content`"]);
}

/// A field of a forced thunk reads what forcing the thunk reads.
#[test]
fn a_field_of_a_forced_thunk_does_not_survive_a_write() {
    expect_refused("forced-field-across-write", &reader_probe("case decide ((force (lzp b)).v <= 3) of
  Yes w -> let u = {write} in need ((force (lzp b)).v)
  No _ -> 0", BUFFER_WRITE), &["stale evidence", "`$byte-content`"]);
}

/// A local data record's field is the value stored when the record was
/// built, so evidence about it survives a write to the buffer it was read
/// from: only calls, forced thunks and codata observations read.
#[test]
fn a_field_of_a_local_record_survives_a_write() {
    expect_checks("record-field-across-write", &reader_probe("let r = rd b in case decide (r.v <= 3) of
  Yes w -> let u = {write} in need-record r
  No _ -> 0", BUFFER_WRITE));
}

/// The `text/digest` allocation. A call's result refinement is a fact on
/// the path that evaluated the call: the first arm's `bytes-len out ==
/// nat-from-i64 total` is not demanded of the second arm, where
/// `nat-from-i64 total` never ran (its precondition fails there), and the
/// `if` is a `Bytes`. In either arm order, and with a converter that
/// states no result relation, so that no fact about the unevaluated call
/// could make the second arm's facts contradictory.
#[test]
fn a_result_refinement_is_not_demanded_of_the_other_arm() {
    for (name, choice) in [
        ("allocate-first", "if 0 <= total then bytes-new (nat-from-i64 total) else bytes-new 0"),
        ("allocate-second", "if total < 0 then bytes-new 0 else bytes-new (nat-from-i64 total)"),
        ("allocate-unrelated", "if 0 <= total then bytes-new (to-nat total) else bytes-new 0"),
    ] {
        expect_checks(name, &format!("module Main
import data/bytes
import data/nat
to-nat: (0 <= x) => (x: I64) -> Nat
to-nat x = nat-from-i64 x
mk: I64 -> Bytes
mk total =
  let out = {choice}
  in out
main: Int
main = nat-to-int (bytes-len (mk 3)) + 39
"));
    }
}

/// An inferred `if` keeps the conjuncts of its first arm's refinement that
/// hold of its second arm's value too, stated by that value's refinement
/// (a `let` has no index reading, so only its type states it) or proved by
/// the facts of its branch, and no other. A binding that states a
/// refinement the second arm does not satisfy is refused, and so is a use
/// that needs one only the first arm has.
#[test]
fn an_if_keeps_the_refinement_both_arms_satisfy() {
    let source = |body: &str| format!("import data/bytes
import data/nat

need-len: (bytes-len o == k) => (o: Bytes) -> (k: Nat) -> Nat
need-len o k = k

mk: Nat -> I64 -> Nat
mk k total =
  {body}

main: Int
main = 0
");
    expect_checks("both-arms-state-it",
        &source("let out = if 0 <= total then bytes-new k else (let z = bytes-new k in z) in need-len out k"));
    expect_checks("branch-facts-prove-it",
        &source("if k == 0 then (let out = if 0 <= total then bytes-new k else bytes-new 0 in need-len out k) else 0"));
    for (name, body) in [
        ("one-arm-states-it", "let out = if 0 <= total then bytes-new k else bytes-new 0 in need-len out k"),
        ("branch-facts-refute-it", "if k == 1 then (let out = if 0 <= total then bytes-new k else bytes-new 0 in need-len out k) else 0"),
    ] {
        expect_refused(name, &source(body), &["the obligation `(data/bytes.bytes-len out) == k`", "needs `Dec` evidence"]);
    }
    expect_refused("annotated-binding", &source("let out: { o: Bytes | bytes-len o == k }
      out = if 0 <= total then bytes-new k else bytes-new 0
  in need-len out k"), &["the obligation `(data/bytes.bytes-len (data/bytes.bytes-new 0)) == k`", "needs `Dec` evidence"]);
}

/// The facts that carry a first arm's conjunct over to the second arm are
/// evidence like any other: stated about a mutable cell before a write,
/// they carry nothing after it. The second arm's length is then not the
/// first arm's, and the use that needs it is refused (where it was once
/// demanded of the second arm through the stale fact).
#[test]
fn an_if_keeps_no_refinement_by_stale_facts() {
    let source = |write: &str| format!("import data/bytes
import data/nat

need-len: (bytes-len o == k) => (o: Bytes) -> (k: Nat) -> Nat
need-len o k = k

probe: forall region. Mut region Nat -> Nat -> I64 -> Nat
probe m q total = if copyOut m == 0 then (let u = {write} in let out = if 0 <= total then bytes-new (copyOut m) else bytes-new 0 in need-len out (copyOut m)) else 0

main: Int
main = 0
");
    expect_checks("cell-unwritten", &source("()"));
    expect_refused("cell-written", &source("refSet m q"),
        &["the obligation `(data/bytes.bytes-len out) == m`", "needs `Dec` evidence"]);
}

/// The proof a proposition-polymorphic relay hands back: inside `relay`,
/// `h: p` reads nothing, and only the caller knows that `p` is `rd0 b <=
/// 3`. The `Dec p` it receives holds the `w` it passed in, so it is as old
/// as `w`, and the call (which writes `b`) is the write that ends it.
/// Without the write, `relay` touches no buffer and the call ends nothing.
const RELAY: &str = "module Main
import data/bytes
rd0: Bytes -> Nat
rd0 b = if 0 < bytes-len b then bytes-get b 0 else 0
need-rd-proof: (b: Bytes) -> (h: rd0 b <= 3) -> Nat
need-rd-proof b h = rd0 b
relay: forall (p: Prop). (b: Bytes) -> (h: p) -> Dec p
relay b h = let u = {write} in Yes h
probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> (case relay b w of
    Yes w2 -> need-rd-proof b w2
    No _ -> 0)
  No _ -> 0
main: Int
main = 0
";

#[test]
fn a_proof_relayed_through_a_writing_call_is_stale() {
    expect_refused("relayed-across-write", &RELAY.replace("{write}", BUFFER_WRITE),
        &["stale evidence", "derived at 10:16", "invalidated by the write at 11:18"]);
    expect_checks("relayed-without-write", &RELAY.replace("{write}", "()"));
}

/// A record that can hold a decision about a buffer.
const HELD: &str = r#"
data Held (p: Prop) = {
  n: Nat,
  d: Dec p,
}
"#;

/// The relay returning the proof inside data: a pair, a record read by
/// its field or by a pattern, and an option. A field that can hold a
/// decision is as old as the value it is taken from.
#[test]
fn a_proof_relayed_inside_returned_data_is_stale() {
    for (name, received) in [
        ("pair", "case relay-pair b w of
    (n, d) -> (case d of
      Yes w2 -> need-rd-proof b w2
      No _ -> 0)"),
        ("record-field", "case (relay-held b w).d of
    Yes w2 -> need-rd-proof b w2
    No _ -> 0"),
        ("record-pattern", "case relay-held b w of
    Held { n = n, d = d } -> (case d of
      Yes w2 -> need-rd-proof b w2
      No _ -> 0)"),
        ("option", "case relay-some b w of
    Some d -> (case d of
      Yes w2 -> need-rd-proof b w2
      No _ -> 0)
    None -> 0"),
    ] {
        let source = |write: &str| format!("{BUFFER_PROOF}{HELD}
relay-pair: forall (p: Prop). (b: Bytes) -> (h: p) -> (Nat, Dec p)
relay-pair b h = let u = {write} in (0, Yes h)

relay-held: forall (p: Prop). (b: Bytes) -> (h: p) -> Held p
relay-held b h = let u = {write} in Held {{ n = 0, d = Yes h }}

relay-some: forall (p: Prop). (b: Bytes) -> (h: p) -> Option (Dec p)
relay-some b h = let u = {write} in Some (Yes h)

probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> ({received})
  No _ -> 0

main: Int
main = 0
");
        expect_refused(&format!("{name}-relayed-across-write"), &source(BUFFER_WRITE),
            &["stale evidence", "`$byte-content`"]);
        expect_checks(&format!("{name}-relayed-without-write"), &source("()"));
    }
}

/// A relay that calls a function it is given writes whatever that function
/// writes: here a closure over `b`, made before the decision.
#[test]
fn a_proof_relayed_past_a_writing_function_argument_is_stale() {
    expect_refused("relayed-past-writing-closure", &format!("{BUFFER_PROOF}
relay2: forall (p: Prop). (Unit -> Unit) -> (h: p) -> Dec p
relay2 f h = let u = f () in Yes h

probe: Bytes -> Nat
probe b = let poke = (\\u -> {BUFFER_WRITE}) in case decide (rd0 b <= 3) of
  Yes w -> (case relay2 poke w of
    Yes w2 -> need-rd-proof b w2
    No _ -> 0)
  No _ -> 0

main: Int
main = 0
"), &["stale evidence", "`$byte-content`"]);
}

/// A type variable hides a decision from the callee as a proposition
/// variable does: `pass` sees an `a`, and only the caller knows that `a`
/// is `Dec (rd0 b <= 3)`.
#[test]
fn a_decision_relayed_at_a_type_variable_is_stale() {
    expect_refused("decision-at-type-variable", &format!("{BUFFER_PROOF}
pass: forall a. (b: Bytes) -> a -> a
pass b x = let u = {BUFFER_WRITE} in x

probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> (case pass b (Yes w) of
    Yes w2 -> need-rd-proof b w2
    No _ -> 0)
  No _ -> 0

main: Int
main = 0
"), &["stale evidence", "`$byte-content`"]);
}

/// A decision kept in a local pair, option or record is no fresher than
/// when it was stored: opening the value after a write yields nothing.
#[test]
fn a_decision_kept_in_local_data_does_not_survive_a_write() {
    for (name, kept, opened) in [
        ("pair", "let t: (Nat, Dec (rd0 b <= 3)); t = (0, Yes w) in", "case t of
      (n, d) -> (case d of
        Yes w2 -> need-rd-proof b w2
        No _ -> 0)"),
        ("option", "let o: Option (Dec (rd0 b <= 3)); o = Some (Yes w) in", "case o of
      Some d -> (case d of
        Yes w2 -> need-rd-proof b w2
        No _ -> 0)
      None -> 0"),
        ("record", "let r: Held (rd0 b <= 3); r = Held { n = 0, d = Yes w } in", "case r.d of
      Yes w2 -> need-rd-proof b w2
      No _ -> 0"),
    ] {
        let source = |write: &str| format!("{BUFFER_PROOF}{HELD}
probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> ({kept}
    let u = {write} in
    {opened})
  No _ -> 0

main: Int
main = 0
");
        expect_refused(&format!("{name}-kept-across-write"), &source(BUFFER_WRITE),
            &["stale evidence", "`$byte-content`"]);
        expect_checks(&format!("{name}-kept-without-write"), &source("()"));
    }
}

/// A proof forwarded through calls that touch no buffer is still usable
/// after them (the `named-proof-forwarding` shape, then the same over a
/// proposition about `b`): `forward` sees an `h: p` it cannot read and
/// calls only `take`, so neither call writes and `w` survives both.
#[test]
fn a_proof_forwarded_through_buffer_free_calls_survives_them() {
    let forward = "take: forall (p: Prop). (h: p) -> Int
take h = 21

forward: forall (p: Prop). (h: p) -> Int
forward h = take h + take h
";
    expect_checks("named-proof-forwarding", &format!("{forward}
main: Int
main = case decide True of
  Yes h -> forward h
  No _ -> 1
"));
    expect_checks("byte-proof-forwarding", &format!("{BUFFER_PROOF}{forward}
probe: Bytes -> Int
probe b = case decide (rd0 b <= 3) of
  Yes w -> forward w + nat-to-int (need-rd-proof b w)
  No _ -> 0

main: Int
main = 0
"));
}

/// Deferred code runs where it is demanded, observed or forced, not where
/// its body was checked, so a write in it lands between a decision made
/// before that point and a use after it, whether an argument runs it
/// (`f x`, `f xs.hd`, `f (force t)`) or a binding does. A body that
/// touches no buffer runs without ending anything.
#[test]
fn deferred_code_writes_where_it_runs() {
    for (name, deferred, running) in [
        ("memo-demand", "let ~x = (let u = {write} in 7) in", "x"),
        ("codata-observation", "let xs = S { hd = (let u = {write} in 7) } in", "xs.hd"),
        ("forced-thunk", "let t = delay (\\() -> (let u = {write} in 7)) in", "force t"),
    ] {
        for (form, run) in [("argument", format!("f ({running})")), ("binding", running.to_string())] {
            let source = |write: &str| format!("{BUFFER_PROOF}
codata S = {{
  hd: Nat,
}}

f: Nat -> Nat
f y = y

probe: Bytes -> Nat
probe b = {} case decide (rd0 b <= 3) of
  Yes w -> let y = {run} in need-rd-proof b w
  No _ -> 0

main: Int
main = 0
", deferred.replace("{write}", write));
            expect_refused(&format!("{name}-{form}-across-write"), &source(BUFFER_WRITE),
                &["stale evidence", "`$byte-content`"]);
            expect_checks(&format!("{name}-{form}-without-write"), &source("()"));
        }
    }
}

/// An operation runs its handler's clause where it is performed, and the
/// clause's code after `resume` runs once the handled body is done. A
/// write before the resumption lands between a decision and its use after
/// the operation; a write after it lands between a decision the body
/// returns and its use after the `handle`. A handler that touches no
/// buffer ends nothing.
#[test]
fn a_handler_writes_where_its_operations_run() {
    let effect = "effect Ev
  ping: Unit -> [Ev] Nat

f: Nat -> Nat
f y = y
";
    for (form, performed) in [("argument", "f (ping ())"), ("binding", "ping ()")] {
        let source = |write: &str| format!("{BUFFER_PROOF}{effect}
probe: Bytes -> Nat
probe b = handle (case decide (rd0 b <= 3) of
      Yes w -> let y = {performed} in need-rd-proof b w
      No _ -> 0)
  with (handler Ev
      return x -> x
      ping u resume k -> k (let u2 = {write} in 7))

main: Int
main = 0
");
        expect_refused(&format!("before-resume-{form}-across-write"), &source(BUFFER_WRITE),
            &["stale evidence", "`$byte-content`"]);
        expect_checks(&format!("before-resume-{form}-without-write"), &source("()"));
    }
    let after = |write: &str| format!("{BUFFER_PROOF}{effect}
probe: Bytes -> Nat
probe b =
  let d = handle (let y = ping () in decide (rd0 b <= 3)) with (handler Ev
            return x -> x
            ping u resume k -> (let r = k 7 in let u2 = {write} in r))
  in case d of
    Yes w -> need-rd-proof b w
    No _ -> 0

main: Int
main = 0
");
    expect_refused("after-resume-across-write", &after(BUFFER_WRITE), &["stale evidence", "`$byte-content`"]);
    expect_checks("after-resume-without-write", &after("()"));
}

/// A list literal at a type with a `FromList` instance calls that
/// instance's `from-list` where the literal is. One that runs the closures
/// it is given writes what they write (and is a write whatever they do,
/// since a closure's body is not known there). An instance already
/// checked, as an imported one is, that touches no buffer ends nothing.
#[test]
fn a_literal_runs_the_from_list_it_desugars_to() {
    expect_refused("from-list-running-a-writer", &format!("{BUFFER_PROOF}
import data/from-list

data Runs
  | Runs: Nat -> Runs

run-all: List (Unit -> Nat) -> Nat
run-all fs = case fs of
  Nil -> 0
  Cons f rest -> f () + run-all rest

instance FromList_Runs: FromList Runs (Unit -> Nat)
  from-list fs = Runs (run-all fs)

probe: Bytes -> Nat
probe b = let g: Unit -> Nat; g = (\\u -> let v = {BUFFER_WRITE} in 7) in case decide (rd0 b <= 3) of
  Yes w -> (let r: Runs; r = [g] in need-rd-proof b w)
  No _ -> 0

main: Int
main = 0
"), &["stale evidence", "`$byte-content`"]);
    expect_checks("imported-from-list-touching-no-buffer", "
module Lib
  export Count, FromList_Count
  import data/from-list
  import data/list

  data Count
    | Count: Nat -> Count

  instance FromList_Count: FromList Count Nat
    from-list xs = Count (list-length xs)

module main
  import data/bytes
  import Lib

  rd0: Bytes -> Nat
  rd0 b = if 0 < bytes-len b then bytes-get b 0 else 0

  need-rd-proof: (b: Bytes) -> (w: rd0 b <= 3) -> Nat
  need-rd-proof b w = 0

  probe: Bytes -> Nat
  probe b = case decide (rd0 b <= 3) of
    Yes w -> (let n: Nat; n = 1 in let r: Count; r = [n, n] in need-rd-proof b w)
    No _ -> 0

  main: Int
  main = 0
");
}

/// A `do` block through a provider binder calls the provider's `bind`
/// before the rest of the block, and the caller chooses the instance, so
/// each statement is a write there. A plain `do` is a sequence of lets.
#[test]
fn a_provider_bind_runs_before_the_rest_of_the_block() {
    expect_refused("provider-bind", &format!("{BUFFER_PROOF}
step: (seq: OptionSequencing) => Bytes -> Option Nat -> Option Nat
step b o = case decide (rd0 b <= 3) of
  Yes w -> do
    x <- o
    pure (x + need-rd-proof b w)
  No _ -> None

main: Int
main = 0
"), &["stale evidence", "`$byte-content`"]);
    expect_checks("plain-do", &format!("{BUFFER_PROOF}
step: Bytes -> Nat -> Nat
step b o = case decide (rd0 b <= 3) of
  Yes w -> do
    x <- o
    need-rd-proof b w + x
  No _ -> 0

main: Int
main = 0
"));
}

/// Passing evidence is a use of it, however the argument is spelled: a
/// relay's result that holds a proof older than the relay's write, or a
/// field of a record made before a write, is stale when it is passed on,
/// as it is when bound first.
#[test]
fn stale_evidence_passed_as_an_argument_is_refused() {
    for (name, passed) in [
        ("relayed-result", "use-dec b (relay b w)"),
        ("record-field", "(let r: Held (rd0 b <= 3); r = Held { n = 0, d = Yes w } in
    let u = {write} in
    use-dec b r.d)"),
    ] {
        let source = |write: &str| format!("{BUFFER_PROOF}{HELD}
relay: forall (p: Prop). (b: Bytes) -> (h: p) -> Dec p
relay b h = let u = {write} in Yes h

use-dec: (b: Bytes) -> Dec (rd0 b <= 3) -> Nat
use-dec b d = case d of
  Yes w -> need-rd-proof b w
  No _ -> 0

probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> {}
  No _ -> 0

main: Int
main = 0
", passed.replace("{write}", write));
        expect_refused(&format!("{name}-passed-across-write"), &source(BUFFER_WRITE),
            &["stale evidence", "`$byte-content`"]);
        expect_checks(&format!("{name}-passed-without-write"), &source("()"));
    }
}

/// A caller takes a function's result as made at the call, so a body that
/// returns evidence older than one of its writes is refused: directly,
/// through a call that hands it back, or through a field.
#[test]
fn stale_evidence_returned_to_the_caller_is_refused() {
    for (name, returned) in [("direct", "d"), ("through-a-call", "ident d"), ("through-a-field", "r.d")] {
        let source = |write: &str| format!("{BUFFER_PROOF}{HELD}
ident: forall a. a -> a
ident x = x

check: (b: Bytes) -> Dec (rd0 b <= 3)
check b = let d = decide (rd0 b <= 3) in
  let r: Held (rd0 b <= 3); r = Held {{ n = 0, d = d }} in
  let u = {write} in
  {returned}

probe: Bytes -> Nat
probe b = case check b of
  Yes w -> need-rd-proof b w
  No _ -> 0

main: Int
main = 0
");
        expect_refused(&format!("{name}-returned-across-write"), &source(BUFFER_WRITE),
            &["stale evidence", "`$byte-content`"]);
        expect_checks(&format!("{name}-returned-without-write"), &source("()"));
    }
}

/// A deferred value hands over what it holds when it is forced. A relay
/// returning a `Later (Dec p)` built from the proof it was given is no
/// fresher than that proof (the relay's closure keeps its call a write
/// even without one), and a thunk kept across a write yields a stale
/// decision; without the write the kept thunk yields a usable one.
#[test]
fn a_decision_inside_a_deferred_value_is_as_old_as_its_proof() {
    expect_refused("later-relayed-across-write", &format!("{BUFFER_PROOF}
relay-later: forall (p: Prop). (b: Bytes) -> (h: p) -> Later (Dec p)
relay-later b h = let u = {BUFFER_WRITE} in delay (\\() -> Yes h)

probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> (case force (relay-later b w) of
    Yes w2 -> need-rd-proof b w2
    No _ -> 0)
  No _ -> 0

main: Int
main = 0
"), &["stale evidence", "`$byte-content`"]);
    let kept = |write: &str| format!("{BUFFER_PROOF}
probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> (let t: Later (Dec (rd0 b <= 3)); t = delay (\\() -> Yes w) in
    let u = {write} in
    case force t of
      Yes w2 -> need-rd-proof b w2
      No _ -> 0)
  No _ -> 0

main: Int
main = 0
");
    expect_refused("later-kept-across-write", &kept(BUFFER_WRITE), &["stale evidence", "`$byte-content`"]);
    expect_checks("later-kept-without-write", &kept("()"));
}

/// A `let` that destructures a value binds components as old as the
/// value, as a `case` does: a pair or record a relay returned, or a local
/// pair opened after a write, yields a stale decision.
#[test]
fn a_destructuring_let_keeps_the_age_of_the_value() {
    for (name, opened) in [
        ("relayed-pair", "let (n, d) = relay-pair b w in"),
        ("relayed-record", "let Held { n = n, d = d } = relay-held b w in"),
        ("kept-pair", "let t: (Nat, Dec (rd0 b <= 3)); t = (0, Yes w) in
    let v = {write} in
    let (n, d) = t in"),
    ] {
        let source = |write: &str| format!("{BUFFER_PROOF}{HELD}
relay-pair: forall (p: Prop). (b: Bytes) -> (h: p) -> (Nat, Dec p)
relay-pair b h = let u = {write} in (0, Yes h)

relay-held: forall (p: Prop). (b: Bytes) -> (h: p) -> Held p
relay-held b h = let u = {write} in Held {{ n = 0, d = Yes h }}

probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> ({}
    case d of
      Yes w2 -> need-rd-proof b w2
      No _ -> 0)
  No _ -> 0

main: Int
main = 0
", opened.replace("{write}", write));
        expect_refused(&format!("{name}-destructured-across-write"), &source(BUFFER_WRITE),
            &["stale evidence", "`$byte-content`"]);
        expect_checks(&format!("{name}-destructured-without-write"), &source("()"));
    }
}

/// A type indexed by a buffer reading can carry evidence about it even
/// when none of its declared fields mentions a buffer: `Pkg (rd0 b)`
/// holds a proof of `rd0 b <= 3`. Relayed through a writing call or kept
/// across a write, it yields a stale proof.
#[test]
fn an_index_that_reads_a_buffer_makes_a_carrier() {
    for (name, opened) in [
        ("relayed", "case relay-pkg b w of
      MkPkg w2 -> need-rd-proof b w2"),
        ("kept", "let k: Pkg (rd0 b); k = MkPkg w in
    let v = {write} in
    case k of
      MkPkg w2 -> need-rd-proof b w2"),
    ] {
        let source = |write: &str| format!("{BUFFER_PROOF}
data Pkg (n: Nat)
  | MkPkg: (h: n <= 3) -> Pkg n

relay-pkg: forall (n: Nat). (b: Bytes) -> (h: n <= 3) -> Pkg n
relay-pkg b h = let u = {write} in MkPkg h

probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> ({})
  No _ -> 0

main: Int
main = 0
", opened.replace("{write}", write));
        expect_refused(&format!("{name}-package-across-write"), &source(BUFFER_WRITE),
            &["stale evidence", "`$byte-content`"]);
        expect_checks(&format!("{name}-package-without-write"), &source("()"));
    }
}

/// `probe b` and its helpers over the buffer reader and the record that
/// can hold a decision, with `{write}` in `body` replaced.
fn probe_source(body: &str, write: &str) -> String {
    format!("module Main\n{BUFFER_PROOF}{HELD}\n{}\n\nmain: Int\nmain = 0\n", body.replace("{write}", write))
}

fn expect_stale_only_across_the_write(name: &str, body: &str) {
    expect_refused(&format!("{name}-across-write"), &probe_source(body, BUFFER_WRITE),
        &["stale evidence", "`$byte-content`"]);
    expect_checks(&format!("{name}-without-write"), &probe_source(body, "()"));
}

/// A handler answers an operation only when its whole label is the
/// operation's, type argument included: a `Put Nat` operation inside an
/// inner `Put Bool` handler that writes nothing goes to the outer `Put Nat`
/// handler, whose write ends the decision. An operation the inner handler
/// does answer keeps it, whatever the outer one writes.
#[test]
fn a_perform_is_cleared_only_by_the_handler_of_its_whole_label() {
    let body = |performed: &str| format!("effect Put a
  put: a -> [Put a] Unit

f: Unit -> Nat
f u = 0

probe: Bytes -> Nat
probe b = handle (handle (case decide (rd0 b <= 3) of
        Yes w -> (let y = f ({performed}) in need-rd-proof b w)
        No _ -> 0)
      with (handler Put Bool
        return x -> x
        put v resume k -> k ()))
    with (handler Put Nat
      return x -> x
      put v resume k -> k {{write}})");
    expect_stale_only_across_the_write("outer-label-answers", &body("put (bytes-len b)"));
    expect_checks("inner-label-answers", &probe_source(&body("put True"), BUFFER_WRITE));
}

/// A closure is as old as the evidence it captures, whatever its type
/// says: a decision it returns or a proof its body uses, `case`-bound or
/// a parameter. Called after a write or returned past one, it is stale.
/// A callee that writes before running a closure it was given makes what
/// the closure captured stale too; a closure that captured nothing is
/// unaffected.
#[test]
fn a_closure_is_as_old_as_the_evidence_it_captures() {
    expect_stale_only_across_the_write("returning-a-decision", "probe: Bytes -> Nat
probe b = let d = decide (rd0 b <= 3) in
  let g = (\\u -> d) in
  let u = {write} in
  case g () of
    Yes w2 -> need-rd-proof b w2
    No _ -> 0");
    expect_stale_only_across_the_write("using-a-case-bound-proof", "poke: Bytes -> Unit
poke b = {write}

probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> (let g = (\\v -> need-rd-proof b w) in
    let u = poke b in
    g ())
  No _ -> 0");
    expect_stale_only_across_the_write("returned-past-a-write", "mk: (b: Bytes) -> Unit -> Dec (rd0 b <= 3)
mk b = let d = decide (rd0 b <= 3) in
  let g = (\\u -> d) in
  let u = {write} in
  g

probe: Bytes -> Nat
probe b = case (mk b) () of
  Yes w2 -> need-rd-proof b w2
  No _ -> 0");
    let handed = |closure: &str| probe_source(&format!("run-later: (Unit -> Nat) -> Bytes -> Nat
run-later g b = let u = {BUFFER_WRITE} in g ()

go: (b: Bytes) -> (w: rd0 b <= 3) -> Nat
go b w = run-later ({closure}) b

probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> go b w
  No _ -> 0"), "");
    expect_refused("run-by-a-writing-callee", &handed("\\v -> need-rd-proof b w"), &["stale evidence", "`$byte-content`"]);
    expect_checks("capturing-nothing-run-by-a-writing-callee", &handed("\\v -> 0"));
}

/// An argument at a rank-n type is a closure like any other: one returning
/// a field of a record made before a write hands over a stale decision.
#[test]
fn a_polymorphic_argument_is_as_old_as_what_it_captures() {
    let source = |closure: &str| probe_source(&format!("use-poly: (b: Bytes) -> (forall a. a -> Dec (rd0 b <= 3)) -> Nat
use-poly b f = case f (0: Nat) of
  Yes w -> need-rd-proof b w
  No _ -> 0

probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> (let r: Held (rd0 b <= 3); r = Held {{ n = 0, d = Yes w }} in
    let u = {{write}} in
    use-poly b ({closure}))
  No _ -> 0"), BUFFER_WRITE);
    expect_refused("rank-n-captured-field", &source("\\x -> r.d"), &["stale evidence", "`$byte-content`"]);
    expect_checks("rank-n-fresh-decision", &source("\\x -> decide (rd0 b <= 3)"));
}

/// A constructor field is handed into the value: a fresh proof field
/// beside it does not make a stale decision field fresh. Deciding that
/// fresh proof reads the buffer, which already ends older facts, so the
/// shape without a write proves it from the one decision instead.
#[test]
fn a_fresh_field_does_not_hide_a_stale_one() {
    let two = "data Two (n: Nat)
  | Two: (h: n <= 255) -> Dec (n <= 3) -> Two n
";
    expect_checks("constructor-fields-without-write", &probe_source(&format!("{two}
probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> (let r: Held (rd0 b <= 3); r = Held {{ n = 0, d = Yes w }} in
    let t: Two (rd0 b); t = Two (by grind) r.d in
    case t of
      Two h2 d2 -> (case d2 of
        Yes w2 -> need-rd-proof b w2
        No _ -> 0))
  No _ -> 0"), ""));
    expect_refused("constructor-shadow-across-write", &probe_source("data Two (n: Nat)
  | Two: (h: n <= 255) -> Dec (n <= 3) -> Two n

probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> (let r: Held (rd0 b <= 3); r = Held { n = 0, d = Yes w } in
    let u = {write} in
    case decide (rd0 b <= 255) of
      Yes h -> (let t: Two (rd0 b); t = Two h r.d in
        case t of
          Two h2 d2 -> (case d2 of
            Yes w2 -> need-rd-proof b w2
            No _ -> 0))
      No _ -> 0)
  No _ -> 0", BUFFER_WRITE), &["stale evidence", "`$byte-content`"]);
}

/// A memo cell hands over what its body holds when it is forced, however
/// late: a decision or a field of a record made before a write.
#[test]
fn a_memo_cell_is_as_old_as_its_body() {
    expect_stale_only_across_the_write("memo-of-a-decision", "probe: Bytes -> Nat
probe b = let d = decide (rd0 b <= 3) in
  let ~m = d in
  let u = {write} in
  case m of
    Yes w2 -> need-rd-proof b w2
    No _ -> 0");
    expect_stale_only_across_the_write("memo-of-a-field", "probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> (let r: Held (rd0 b <= 3); r = Held { n = 0, d = Yes w } in
    let ~m = r.d in
    let u = {write} in
    case m of
      Yes w2 -> need-rd-proof b w2
      No _ -> 0)
  No _ -> 0");
}

/// A list literal's elements are handed into the list: a decision, or a
/// field of a record, made before a write is stale there.
#[test]
fn a_list_element_is_as_old_as_its_evidence() {
    expect_stale_only_across_the_write("listed-decision", "probe: Bytes -> Nat
probe b = let d = decide (rd0 b <= 3) in
  let u = {write} in
  let xs = [d] in
  case xs of
    Cons (Yes w2) _ -> need-rd-proof b w2
    _ -> 0");
    expect_stale_only_across_the_write("listed-field", "probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> (let r: Held (rd0 b <= 3); r = Held { n = 0, d = Yes w } in
    let u = {write} in
    let xs = [r.d] in
    case xs of
      Cons (Yes w2) _ -> need-rd-proof b w2
      _ -> 0)
  No _ -> 0");
}

/// A meta lint that reads the checked Core, and a `#[materialize]` rule,
/// wrap terms in source positions; neither changes which evidence is
/// stale.
#[test]
fn a_meta_lint_changes_no_staleness_verdict() {
    expect_stale_only_across_the_write("materialized-relay", "relay: forall (p: Prop). (b: Bytes) -> (h: p) -> Dec p
relay b h = let u = {write} in Yes h

probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> (case relay b w of
    Yes w2 -> need-rd-proof b w2
    No _ -> 0)
  No _ -> 0

#[materialize]
meta lint touch-elab = do
  e <- meta/elab-info
  guard (map-option type-expr-text e.expected_ty == Some \"never\")
  warn-at (1, 1) \"W-ELAB-NEVER\" \"never\"");
    expect_stale_only_across_the_write("dominance-lint-identity", "ident: forall a. a -> a
ident x = x

probe: Bytes -> Nat
probe b = let d = decide (rd0 b <= 3) in let u = {write} in case ident d of
  Yes w -> need-rd-proof b w
  No _ -> 0

check-flag: Int -> Bool
check-flag _ = True

meta lint verify-dom = do
  d <- meta/core-dominates { fn = 'Main/check-flag }
  guard (d.dom_block == d.block)
  warn-at (1, 1) \"W-DOM-SEEN\" \"euler dom seen\"");
    expect_stale_only_across_the_write("materialized-curried-call", "poke2: Bytes -> Unit -> Unit
poke2 b u = {write}

probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> let _ = (poke2 b) () in need-rd-proof b w
  No _ -> 0

#[materialize]
meta lint touch-elab = do
  e <- meta/elab-info
  guard (map-option type-expr-text e.expected_ty == Some \"never\")
  warn-at (1, 1) \"W-ELAB-NEVER\" \"never\"");
}

/// A rigid label argument never unifies with a concrete one, yet the
/// handler may still answer once the outer binder is instantiated, so the
/// pair is a may-match. Reading it as "cannot match" would let an outer
/// clean handler clear an operation the inner writing handler may answer;
/// the whole-label rule conservatively refuses it either way.
#[test]
fn a_rigid_label_argument_may_match_a_concrete_one() {
    expect_refused("rigid-inner-writes", &probe_source("effect Put a
  put: a -> [Put a] Unit

f: Unit -> Nat
f u = 0

poly: forall a. (b: Bytes) -> a -> Nat
poly b x = handle (handle (case decide (rd0 b <= 3) of
        Yes w -> (let y = f (put (bytes-len b)) in need-rd-proof b w)
        No _ -> 0)
      with (handler Put a
        return r -> r
        put v resume k -> k {write}))
    with (handler Put Nat
      return r -> r
      put v resume k -> k ())", BUFFER_WRITE), &["stale evidence", "`$byte-content`"]);
    expect_refused("rigid-inner-clean", &probe_source("effect Put a
  put: a -> [Put a] Unit

f: Unit -> Nat
f u = 0

poly: forall a. (b: Bytes) -> a -> Nat
poly b x = handle (handle (case decide (rd0 b <= 3) of
        Yes w -> (let y = f (put (bytes-len b)) in need-rd-proof b w)
        No _ -> 0)
      with (handler Put a
        return r -> r
        put v resume k -> k ()))
    with (handler Put Nat
      return r -> r
      put v resume k -> k ())", BUFFER_WRITE), &["stale evidence", "`$byte-content`"]);
}

/// A refinement whose predicate observes buffer content is evidence about
/// the buffer, so holding the refined value across a write makes that
/// evidence stale, whether it is held in a `let` or passed as an argument.
/// Without the write it discharges the obligation. (A refined value stored
/// in a `#[repr(value)]` record field is not covered: constructing such a
/// record emits a value-record application the byte scan still treats as
/// a write.)
#[test]
fn a_refinement_that_observes_a_buffer_does_not_survive_a_write() {
    let head = "need-small: (rd0 b <= 3) => (b: Bytes) -> Nat
need-small b = rd0 b

get-ge: (b: Bytes) -> { r: Nat | rd0 b <= r }
get-ge b = rd0 b
";
    let held = format!("{head}
probe: Bytes -> Nat
probe b = let m = get-ge b in let u = {{write}} in
  case decide (m <= 3) of
    Yes h -> need-small b
    No _ -> 0");
    expect_stale_only_across_the_write("refined-held", &held);
    let passed = format!("{head}
use-m2: (b: Bytes) -> (m: {{ r: Nat | rd0 b <= r }}) -> Nat
use-m2 b m = case decide (m <= 3) of
  Yes h -> need-small b
  No _ -> 0

probe: Bytes -> Nat
probe b = let m = get-ge b in let u = {{write}} in use-m2 b m");
    expect_stale_only_across_the_write("refined-passed", &passed);
}

/// A decision made after a write is fresh: a dead `let d0 = decide ...`
/// whose `d0` the value never mentions is not part of the value, so it
/// does not age a later decision returned from the same body, nor one
/// passed as an argument.
#[test]
fn a_dead_decision_does_not_age_a_fresh_one() {
    expect_checks("fresh-result-after-a-write", &probe_source(
        "mk: (b: Bytes) -> Dec (rd0 b <= 3)
mk b = let d0 = decide (rd0 b <= 3) in let u = {write} in decide (rd0 b <= 3)

probe: Bytes -> Nat
probe b = case mk b of
  Yes w -> need-rd-proof b w
  No _ -> 0", BUFFER_WRITE));
    expect_checks("fresh-argument-after-a-write", &probe_source(
        "use2: (b: Bytes) -> Dec (rd0 b <= 3) -> Nat
use2 b d = case d of
  Yes w -> need-rd-proof b w
  No _ -> 0

probe: Bytes -> Nat
probe b = use2 b (let d0 = decide (rd0 b <= 3) in let u = {write} in decide (rd0 b <= 3))",
        BUFFER_WRITE));
}

/// A later argument that writes is read by the callee after the earlier
/// argument's evidence was made, so the earlier proof or decision is stale
/// where the call runs. Each shape names a proof, a decision, a refined
/// value, or a decision kept in a tuple, with the write in the last
/// argument. Without the write the call checks.
#[test]
fn a_later_argument_that_writes_uses_the_earlier_arguments_evidence() {
    let use2 = "use2: (b: Bytes) -> Dec (rd0 b <= 3) -> Unit -> Nat
use2 b d u = case d of
  Yes w -> need-rd-proof b w
  No _ -> 0

check-it: (b: Bytes) -> Dec (rd0 b <= 3)
check-it b = decide (rd0 b <= 3)";
    expect_stale_only_across_the_write("decision-then-write-arg", &format!("{use2}
probe: Bytes -> Nat
probe b = use2 b (check-it b) {{write}}"));
    let use_p = "use-p: (b: Bytes) -> (w: rd0 b <= 3) -> Unit -> Nat
use-p b w u = need-rd-proof b w";
    expect_stale_only_across_the_write("proof-then-write-arg", &format!("{use_p}
probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> use-p b w {{write}}
  No _ -> 0"));
    // The same relay through a tuple: a later write in a tuple's second
    // component leaves the decision in its first component stale.
    expect_stale_only_across_the_write("tuple-second-write", "check-it: (b: Bytes) -> Dec (rd0 b <= 3)
check-it b = decide (rd0 b <= 3)

probe: Bytes -> Nat
probe b = let t = (check-it b, {write}) in
  case t of
    (Yes w2, _) -> need-rd-proof b w2
    _ -> 0");
}

/// A call returning a decision makes it at the call, not only the `decide`
/// builtin: a write after the call leaves the result stale. A call that
/// writes nothing after the decision leaves it fresh, as a decision made
/// after the write is.
#[test]
fn a_returned_decision_is_made_at_the_call() {
    let head = "check-it: (b: Bytes) -> Dec (rd0 b <= 3)
check-it b = decide (rd0 b <= 3)";
    expect_refused("returned-decision-across-write", &probe_source(&format!("{head}
poke: Bytes -> Unit
poke b = {{write}}

probe: Bytes -> Nat
probe b = case (let d = check-it b in let u = poke b in d) of
  Yes w2 -> need-rd-proof b w2
  No _ -> 0"), BUFFER_WRITE), &["stale evidence", "`$byte-content`"]);
    expect_checks("returned-decision-no-write", &probe_source(&format!("{head}
probe: Bytes -> Nat
probe b = let d0 = decide (rd0 b <= 3) in let u = {{write}} in
  case decide (rd0 b <= 3) of
    Yes w2 -> need-rd-proof b w2
    No _ -> 0"), BUFFER_WRITE));
}

/// A constructor is dated at its first field: a proof field beside a later
/// field that writes leaves the value stale, so the proof it opens no
/// longer proves the buffer. Without the write it does.
#[test]
fn a_constructor_is_dated_at_its_first_field() {
    expect_stale_only_across_the_write("ctor-proof-before-write-field", "data PBox (b: Bytes)
  | PBox: (h: rd0 b <= 3) -> Unit -> PBox b

probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> (case PBox w {write} of
    PBox h _ -> need-rd-proof b h)
  No _ -> 0");
}

/// A refined value passed as an argument is evidence about the buffer made
/// where the argument is evaluated, so a later argument that writes leaves
/// it stale. Without the write the callee's obligation is discharged by the
/// refinement.
#[test]
fn a_refined_argument_is_used_where_it_is_passed() {
    let head = "need-small: (rd0 b <= 3) => (b: Bytes) -> Nat
need-small b = rd0 b

get-ge: (b: Bytes) -> { r: Nat | rd0 b <= r }
get-ge b = rd0 b

use-m: (b: Bytes) -> (m: { r: Nat | rd0 b <= r }) -> Unit -> Nat
use-m b m u = case decide (m <= 3) of
  Yes h -> need-small b
  No _ -> 0";
    expect_stale_only_across_the_write("refined-arg-then-write", &format!("{head}
probe: Bytes -> Nat
probe b = use-m b (get-ge b) {{write}}"));
}

/// A decision about a `Mut` region cell is invalidated by a write to that
/// cell: a `refSet` after the decision makes the pre-write evidence stale.
/// Without the write the obligation is discharged.
#[test]
fn a_mut_region_decision_does_not_survive_a_write() {
    let source = |write: &str| format!("module Main
import data/nat

prog: Mut region Nat -> Option (Fin 5)
prog m =
  case decide (copyOut m < 5) of
    Yes bound ->
      let u = {write} in
      Some (Fin (copyOut m) bound)
    No _ -> None

main: Int
main = 0
");
    expect_refused("mut-decision-across-write", &source("refSet m 9"), &["stale evidence"]);
    expect_checks("mut-decision-no-write", &source("()"));
}

/// A type-variable parameter applied to a callback after the callee's own
/// write is used after that write: the decision passed at the parameter is
/// stale. The obligation is derived at the definition (the callee writes
/// and then applies the parameter) and checked at the call, including when
/// the argument is forwarded through another definition. A callee that does
/// not write leaves the same call fresh.
#[test]
fn a_type_variable_argument_used_after_the_callees_write_is_stale() {
    let head = "use-dec: (b: Bytes) -> Dec (rd0 b <= 3) -> Nat
use-dec b d = case d of
  Yes w -> need-rd-proof b w
  No _ -> 0

pass2: forall a. (b: Bytes) -> a -> (a -> Nat) -> Nat
pass2 b x f = {body}";
    let probe = "probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> {call}
  No _ -> 0";
    let writing = "(let u = (if 0 < bytes-len b then bytes-set b 0 200 else ()) in f x)";
    let clean = "f x";
    // Direct: the callee writes then applies the argument.
    let direct = format!("{head}\n{probe}").replace("{body}", writing).replace("{call}", "pass2 b (Yes w) (use-dec b)");
    expect_refused("typevar-arg-after-write", &probe_source(&direct, ""), &["stale evidence", "`$byte-content`"]);
    let direct_clean = format!("{head}\n{probe}").replace("{body}", clean).replace("{call}", "pass2 b (Yes w) (use-dec b)");
    expect_checks("typevar-arg-no-write", &probe_source(&direct_clean, ""));
    // Forwarding: `forward` passes the argument to the writing `pass2`.
    let fwd = format!("{head}\nforward: forall a. (b: Bytes) -> a -> (a -> Nat) -> Nat\nforward b x f = pass2 b x f\n{probe}")
        .replace("{body}", writing).replace("{call}", "forward b (Yes w) (use-dec b)");
    expect_refused("typevar-arg-forwarded", &probe_source(&fwd, ""), &["stale evidence", "`$byte-content`"]);
    // A formal the callee drops is not used after the write, so the same
    // call stays fresh even though the callee writes.
    let dropped = format!("{head}\n{probe}").replace("{body}", "(let u = (if 0 < bytes-len b then bytes-set b 0 200 else ()) in 0)")
        .replace("{call}", "pass2 b (Yes w) (use-dec b)");
    expect_checks("typevar-arg-dropped", &probe_source(&dropped, ""));
    // A forwarding definition whose callee writes but drops the forwarded
    // formal leaves the call fresh too.
    let fwd_dropped = format!("{head}\nforward: forall a. (b: Bytes) -> a -> (a -> Nat) -> Nat\nforward b x f = pass2 b x f\n{probe}")
        .replace("{body}", "(let u = (if 0 < bytes-len b then bytes-set b 0 200 else ()) in 0)")
        .replace("{call}", "forward b (Yes w) (use-dec b)");
    expect_checks("typevar-arg-forwarded-dropped", &probe_source(&fwd_dropped, ""));
}

/// A closure that captures a decision about a `Mut` region is as old as
/// that region evidence: applying it after a `refSet` is stale, even
/// though the closure's own body writes nothing.
#[test]
fn a_closure_capturing_a_region_decision_does_not_survive_a_write() {
    let source = |write: &str| format!("module Main

small: (x < 5) => (x: Nat) -> Nat
small x = x

probe: forall region. Mut region Nat -> Nat
probe m = case decide (copyOut m < 5) of
  Yes bound -> (let g = (\\v -> small (copyOut m)) in let u = {write} in g ())
  No _ -> 0

main: Int
main = 0
");
    expect_refused("closure-captured-region-across-write", &source("refSet m 9"), &["stale evidence"]);
    expect_checks("closure-captured-region-no-write", &source("()"));
}

/// R1 / `a1`/`a5`/`a5p`/`a6`/`l4`/`x6`: every call, handle, and lambda whose
/// result may carry evidence (in a record, tuple, or closure) attaches an
/// evaluation origin and respects post-resume / later-argument / inner writes.
#[test]
fn returned_containers_and_closures_keep_their_call_or_lambda_age() {
    let prelude = "check-held: (b: Bytes) -> Held (rd0 b <= 3)
check-held b = Held { n = 0, d = decide (rd0 b <= 3) }

check-pair: (b: Bytes) -> (Nat, Dec (rd0 b <= 3))
check-pair b = (0, decide (rd0 b <= 3))

mk-closure: (b: Bytes) -> Unit -> Dec (rd0 b <= 3)
mk-closure b = let d = decide (rd0 b <= 3) in (\\u -> d)

use-held-later: (b: Bytes) -> Held (rd0 b <= 3) -> Unit -> Nat
use-held-later b h u = case (h.d) of
  Yes w -> need-rd-proof b w
  No _ -> 0

use-pair-later: (b: Bytes) -> (Nat, Dec (rd0 b <= 3)) -> Unit -> Nat
use-pair-later b p u = case p of
  (_, d) -> (case d of
    Yes w -> need-rd-proof b w
    No _ -> 0)
";
    expect_refused("a1-held-proj-later-arg", &probe_source(&format!("{prelude}
probe: Bytes -> Nat
probe b = use-held-later b (check-held b) {{write}}"), BUFFER_WRITE), &["stale evidence", "`$byte-content`"]);
    expect_checks("a1n-held-proj-nowrite", &probe_source(&format!("{prelude}
probe: Bytes -> Nat
probe b = use-held-later b (check-held b) ()"), BUFFER_WRITE));

    expect_refused("a6-held-tuple-later-write", &probe_source(&format!("{prelude}
probe: Bytes -> Nat
probe b = use-pair-later b (check-pair b) {{write}}"), BUFFER_WRITE), &["stale evidence", "`$byte-content`"]);

    let eff = "effect Ev
  ping: Unit -> [Ev] Nat
";
    expect_refused("a5-held-handle-post-resume", &probe_source(&format!("{prelude}{eff}
probe: Bytes -> Nat
probe b = case (handle (let y = ping () in check-held b) with (handler Ev
      return x -> x
      ping u resume k -> let r = k 1 in let v = {{write}} in r)) of
  Held {{ n = _, d = d }} -> (case d of
    Yes w2 -> need-rd-proof b w2
    No _ -> 0)"), BUFFER_WRITE), &["stale evidence", "`$byte-content`"]);

    expect_refused("a5p-pair-handle-post-resume", &probe_source(&format!("{prelude}{eff}
probe: Bytes -> Nat
probe b = case (handle (let y = ping () in check-pair b) with (handler Ev
      return x -> x
      ping u resume k -> let r = k 1 in let v = {{write}} in r)) of
  (_, d) -> (case d of
    Yes w2 -> need-rd-proof b w2
    No _ -> 0)"), BUFFER_WRITE), &["stale evidence", "`$byte-content`"]);

    expect_refused("x6-handle-closure-post-resume", &probe_source(&format!("{prelude}{eff}
probe: Bytes -> Nat
probe b = case (handle (let y = ping () in mk-closure b) with (handler Ev
      return x -> x
      ping u resume k -> let r = k 1 in let v = {{write}} in r)) () of
  Yes w2 -> need-rd-proof b w2
  No _ -> 0"), BUFFER_WRITE), &["stale evidence", "`$byte-content`"]);

    expect_refused("l4-lambda-returns-stale-proj", &probe_source("probe: Bytes -> Nat
probe b = let g = (\\u -> (let r: Held (rd0 b <= 3); r = Held { n = 0, d = decide (rd0 b <= 3) } in let v = {write} in r.d)) in
  case g () of
    Yes w2 -> need-rd-proof b w2
    No _ -> 0", BUFFER_WRITE), &["stale evidence", "`$byte-content`"]);
    expect_checks("l4n-lambda-returns-fresh-proj", &probe_source("probe: Bytes -> Nat
probe b = let g = (\\u -> (let r: Held (rd0 b <= 3); r = Held { n = 0, d = decide (rd0 b <= 3) } in r.d)) in
  case g () of
    Yes w2 -> need-rd-proof b w2
    No _ -> 0", BUFFER_WRITE));
}

/// False-refusal controls: `k1`/`k2` (fresh decision after a write), `k3`
/// (independent sibling fields in a tuple), `v3n` (comparing a refined value
/// without writes), and `a9` (closure parameter returning fresh `Dec`).
#[test]
fn fresh_decisions_independent_fields_and_clean_comparisons_are_accepted() {
    expect_checks("k1-fresh-decide-after-write", &probe_source("probe: Bytes -> Nat
probe b = let u = {write} in
  case decide (rd0 b <= 3) of
    Yes w -> need-rd-proof b w
    No _ -> 0", BUFFER_WRITE));

    expect_checks("k3-independent-tuple-fields", &probe_source("probe: Bytes -> Nat
probe b = let d1 = decide (rd0 b <= 3) in
  let u = {write} in
  let d2 = decide (rd0 b <= 3) in
  let p = (d1, d2) in
  case p of
    (_, d) -> (case d of
      Yes w2 -> need-rd-proof b w2
      No _ -> 0)", BUFFER_WRITE));

    expect_refused("k3-stale-first-tuple-field", &probe_source("probe: Bytes -> Nat
probe b = let d1 = decide (rd0 b <= 3) in
  let u = {write} in
  let d2 = decide (rd0 b <= 3) in
  let p = (d1, d2) in
  case p of
    (d, _) -> (case d of
      Yes w1 -> need-rd-proof b w1
      No _ -> 0)", BUFFER_WRITE), &["stale evidence", "`$byte-content`"]);

    expect_checks("v3n-refined-comparison-no-write", &probe_source("use-refined: (b: Bytes) -> (r: { r: Nat | rd0 b <= r }) -> Nat
use-refined b r = if r <= 3 then 1 else 0

probe: Bytes -> Nat
probe b = let r: { r: Nat | rd0 b <= r }; r = rd0 b in
  use-refined b r", BUFFER_WRITE));

    expect_checks("a9-closure-param-fresh-decision", &probe_source("use-cl: (b: Bytes) -> (Unit -> Dec (rd0 b <= 3)) -> Nat
use-cl b g = case g () of
  Yes w -> need-rd-proof b w
  No _ -> 0

probe: Bytes -> Nat
probe b = use-cl b (\\u -> decide (rd0 b <= 3))", BUFFER_WRITE));
}

/// N2 / R2: refinements observing buffer content inside `Option`, `List`, and
/// user ADT/record fields still carry buffer evidence across a write.
#[test]
fn buffer_observing_refinements_in_data_fields_go_stale_across_writes() {
    let head = "data Boxed (b: Bytes)
  | Boxed: { r: Nat | rd0 b <= r } -> Boxed b

use-ref: (b: Bytes) -> { r: Nat | rd0 b <= r } -> Nat
use-ref b r = 0
";
    expect_stale_only_across_the_write("option-refined-field", &format!("{head}
probe: Bytes -> Nat
probe b = let opt: Option {{ r: Nat | rd0 b <= r }}; opt = Some (rd0 b) in
  let u = {{write}} in
  case opt of
    Some r -> use-ref b r
    None -> 0"));

    expect_stale_only_across_the_write("adt-refined-field", &format!("{head}
probe: Bytes -> Nat
probe b = let bx: Boxed b; bx = Boxed (rd0 b) in
  let u = {{write}} in
  case bx of
    Boxed r -> use-ref b r"));

    expect_stale_only_across_the_write("list-refined-element", &format!("{head}
probe: Bytes -> Nat
probe b = let xs: List {{ r: Nat | rd0 b <= r }}; xs = [rd0 b] in
  let u = {{write}} in
  case xs of
    Cons r _ -> use-ref b r
    Nil -> 0"));
}

/// `Mut` controls & soundness: `Mut` regions track disjointness (`m1` vs `m2`),
/// deferred handlers / memos / thunks (`mh1`–`mh4`), memo re-demands (`mm1`/`mm2`),
/// and `relay` / later-argument writes (`m3`, `m4`).
#[test]
fn mut_region_controls_and_deferred_writes() {
    let mut_head = "module Main

small: (x < 5) => (x: Nat) -> Nat
small x = x
";
    // Disjoint Mut region control: write to m2 does not invalidate m1 decision.
    expect_checks("mut-disjoint-region-control", &format!("{mut_head}
probe: forall r1 r2. Mut r1 Nat -> Mut r2 Nat -> Nat
probe m1 m2 = case decide (copyOut m1 < 5) of
  Yes _ -> let u = refSet m2 9 in small (copyOut m1)
  No _ -> 0

main: Int
main = 0
"));
    // Same region refused (`m1` + `m3` relay + `mh1`..`mh4` deferred writes).
    expect_refused("mut-relay-write", &format!("{mut_head}
relay: forall region (p: Prop). (m: Mut region Nat) -> (h: p) -> Dec p
relay m h = let u = refSet m 9 in Yes h

probe: forall region. Mut region Nat -> Nat
probe m = case decide (copyOut m < 5) of
  Yes w -> (case relay m w of
    Yes _ -> small (copyOut m)
    No _ -> 0)
  No _ -> 0

main: Int
main = 0
"), &["stale evidence"]);

    expect_refused("mut-later-arg-write", &format!("{mut_head}
use2: forall a. a -> (a -> Nat) -> Unit -> Nat
use2 x f u = f x

probe: forall region. Mut region Nat -> Nat
probe m = use2 (decide (copyOut m < 5)) (\\d -> case d of Yes _ -> small (copyOut m); No _ -> 0) (refSet m 9)

main: Int
main = 0
"), &["stale evidence"]);

    let eff = "effect Ev
  ping: Unit -> [Ev] Nat
";
    expect_refused("mut-handle-post-resume", &format!("{mut_head}{eff}
probe: forall region. Mut region Nat -> Nat
probe m = case (handle (
    let u = ping () in
    decide (copyOut m < 5))
    with (handler Ev
      return x -> x
      ping u resume k -> let r = k 0 in let v = refSet m 9 in r)) of
  Yes _ -> small (copyOut m)
  No _ -> 0

main: Int
main = 0
"), &["stale evidence"]);

    expect_checks("mut-handle-clean-control", &format!("{mut_head}{eff}
probe: forall region. Mut region Nat -> Nat
probe m = case (handle (
    let u = ping () in
    decide (copyOut m < 5))
    with (handler Ev
      return x -> x
      ping u resume k -> k 0)) of
  Yes _ -> small (copyOut m)
  No _ -> 0

main: Int
main = 0
"));

    expect_refused("mut-memo-demand-write", &format!("{mut_head}
probe: forall region. Mut region Nat -> Nat
probe m = let ~cell = refSet m 9 in
  case decide (copyOut m < 5) of
    Yes _ -> let v = cell in small (copyOut m)
    No _ -> 0

main: Int
main = 0
"), &["stale evidence"]);

    expect_refused("memo-second-demand-after-write", &probe_source("probe: Bytes -> Nat
probe b =
  let ~m = decide (rd0 b <= 3) in
  let first = m in
  let u = {write} in
  case m of
    Yes w -> need-rd-proof b w
    No _ -> 0", BUFFER_WRITE), &["stale evidence", "`$byte-content`"]);
    expect_checks("memo-first-demand-after-write", &probe_source("probe: Bytes -> Nat
probe b =
  let ~m = decide (rd0 b <= 3) in
  let u = {write} in
  case m of
    Yes w -> need-rd-proof b w
    No _ -> 0", BUFFER_WRITE));
}

/// Partial applications, local/projected heads, constrained & erased parameter
/// offsets, aliased/destructured formals, indirect writes, repeated forwarding,
/// shadowed proof uses, and unknown writing callees.
#[test]
fn partial_apps_offsets_aliasing_indirect_writes_and_unknown_callees() {
    let head = "use-dec: (b: Bytes) -> Dec (rd0 b <= 3) -> Nat
use-dec b d = case d of
  Yes w -> need-rd-proof b w
  No _ -> 0

poke: Bytes -> Unit
poke b = (if 0 < bytes-len b then bytes-set b 0 200 else ())

pass2: forall a. (b: Bytes) -> a -> (a -> Nat) -> Nat
pass2 b x f = let u = poke b in f x

pass2-clean: forall a. (b: Bytes) -> a -> (a -> Nat) -> Nat
pass2-clean b x f = f x

data BoxFn a = {
  run: a -> (a -> Nat) -> Nat,
}
";
    // Partial applications: inline, local binding, and record field.
    expect_refused("partial-app-inline", &probe_source(&format!("{head}
probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> (pass2 b) (Yes w) (use-dec b)
  No _ -> 0"), ""), &["stale evidence", "`$byte-content`"]);

    expect_refused("partial-app-local", &probe_source(&format!("{head}
probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> let g = pass2 b in g (Yes w) (use-dec b)
  No _ -> 0"), ""), &["stale evidence", "`$byte-content`"]);

    expect_refused("partial-app-record-field", &probe_source(&format!("{head}
probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> let r = BoxFn {{ run = pass2 b }} in r.run (Yes w) (use-dec b)
  No _ -> 0"), ""), &["stale evidence", "`$byte-content`"]);

    expect_checks("partial-app-clean-control", &probe_source(&format!("{head}
probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> let g = pass2-clean b in g (Yes w) (use-dec b)
  No _ -> 0"), ""));

    // Dictionary + erased parameter offsets before the forwarded formal.
    expect_refused("dict-and-erased-param-offsets", &probe_source(&format!("{head}
pass-eq: forall a k. Eq k => (tag: k) %0 -> (b: Bytes) -> a -> (a -> Nat) -> Nat
pass-eq tag b x f = let u = poke b in f x

probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> pass-eq (0: Nat) b (Yes w) (use-dec b)
  No _ -> 0"), ""), &["stale evidence", "`$byte-content`"]);
    expect_checks("dict-and-erased-param-clean", &probe_source(&format!("{head}
pass-eq-clean: forall a k. Eq k => (tag: k) %0 -> (b: Bytes) -> a -> (a -> Nat) -> Nat
pass-eq-clean tag b x f = f x

probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> pass-eq-clean (0: Nat) b (Yes w) (use-dec b)
  No _ -> 0"), ""));

    // Aliased/destructured formal + repeated forwarding + indirect write.
    expect_refused("aliased-formal-indirect-repeated-forward", &probe_source(&format!("{head}
fwd1: forall a. (b: Bytes) -> (a, Nat) -> (a -> Nat) -> Nat
fwd1 b pair f = let (x, _) = pair in let y = x in pass2 b y f

fwd2: forall a. (b: Bytes) -> a -> (a -> Nat) -> Nat
fwd2 b x f = fwd1 b (x, 0) f

probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> fwd2 b (Yes w) (use-dec b)
  No _ -> 0"), ""), &["stale evidence", "`$byte-content`"]);

    // Shadowed proof binding: stale outer `w` cannot hide behind fresh inner `w`,
    // and fresh inner `w` is not rejected when the outer `w` is stale.
    expect_checks("shadowed-proof-fresh-inner", &probe_source("probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> (let u = {write} in
    case decide (rd0 b <= 3) of
      Yes w -> need-rd-proof b w
      No _ -> 0)
  No _ -> 0", BUFFER_WRITE));

    // Unknown writing callee passed a writing helper, returned-lambda helper,
    // forwarded helper, and a clean helper.
    expect_refused("unknown-writing-callee", &probe_source(&format!("{head}
apply2: forall a. (b: Bytes) -> (a -> (a -> Nat) -> Nat) -> a -> (a -> Nat) -> Nat
apply2 b g x f = g x f

probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> apply2 b (pass2 b) (Yes w) (use-dec b)
  No _ -> 0"), ""), &["stale evidence", "`$byte-content`"]);

    expect_refused("unknown-writing-callee-returned-lambda", &probe_source(&format!("{head}
apply2: forall a. (b: Bytes) -> (a -> (a -> Nat) -> Nat) -> a -> (a -> Nat) -> Nat
apply2 b g x f = g x f

mk: forall a. Bytes -> a -> (a -> Nat) -> Nat
mk b = let u = () in \\x f -> let w = poke b in f x

probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> apply2 b (mk b) (Yes w) (use-dec b)
  No _ -> 0"), ""), &["stale evidence", "`$byte-content`"]);

    expect_refused("unknown-writing-callee-forwarded", &probe_source(&format!("{head}
apply2: forall a. (b: Bytes) -> (a -> (a -> Nat) -> Nat) -> a -> (a -> Nat) -> Nat
apply2 b g x f = g x f

fwd: forall a. (b: Bytes) -> (a -> (a -> Nat) -> Nat) -> a -> (a -> Nat) -> Nat
fwd b g x f = apply2 b g x f

probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> fwd b (pass2 b) (Yes w) (use-dec b)
  No _ -> 0"), ""), &["stale evidence", "`$byte-content`"]);

    expect_checks("unknown-writing-callee-clean", &probe_source(&format!("{head}
apply2: forall a. (b: Bytes) -> (a -> (a -> Nat) -> Nat) -> a -> (a -> Nat) -> Nat
apply2 b g x f = g x f

probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> apply2 b (pass2-clean b) (Yes w) (use-dec b)
  No _ -> 0"), ""));
}

#[test]
fn higher_order_partial_lambda_perform_and_diverging_callees() {
    let head = "use-dec: (b: Bytes) -> Dec (rd0 b <= 3) -> Nat
use-dec b d = case d of
  Yes w -> need-rd-proof b w
  No _ -> 0

poke: Bytes -> Unit
poke b = (if 0 < bytes-len b then bytes-set b 0 200 else ())

pass2: forall a. (b: Bytes) -> a -> (a -> Nat) -> Nat
pass2 b x f = let u = poke b in f x

apply2: forall a. (b: Bytes) -> (a -> (a -> Nat) -> Nat) -> a -> (a -> Nat) -> Nat
apply2 b g x f = g x f

ho-clean: forall a. (a -> (a -> Nat) -> Nat) -> a -> (a -> Nat) -> Nat
ho-clean h x f = h x f

data BoxFn a = {
  run: a -> (a -> Nat) -> Nat,
}
";
    // Diverging callee without a post-write summary: must replay passed evidence.
    expect_refused("diverges-callee", &probe_source(&format!("{head}
#[diverges]
pass2-div: forall a. (b: Bytes) -> a -> (a -> Nat) -> Nat
pass2-div b x f = let u = poke b in f x

probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> pass2-div b (Yes w) (use-dec b)
  No _ -> 0"), ""), &["stale evidence", "`$byte-content`"]);

    // Over-applied lambda-returning callee (and clean control).
    expect_refused("over-applied-lambda-callee", &probe_source(&format!("{head}
pass2-lam: forall a. Bytes -> a -> (a -> Nat) -> Nat
pass2-lam b = \\x f -> let u = poke b in f x

probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> pass2-lam b (Yes w) (use-dec b)
  No _ -> 0"), ""), &["stale evidence", "`$byte-content`"]);

    expect_checks("over-applied-lambda-callee-clean", &probe_source(&format!("{head}
pass2-lam-clean: forall a. Bytes -> a -> (a -> Nat) -> Nat
pass2-lam-clean b = \\x f -> f x

probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> pass2-lam-clean b (Yes w) (use-dec b)
  No _ -> 0"), ""));

    // Local closure wrapping formal before a write.
    expect_refused("local-closure-delay-write", &probe_source(&format!("{head}
pass2-delay: forall a. (b: Bytes) -> a -> (a -> Nat) -> Nat
pass2-delay b x f = let g = (\\u -> f x) in let u = poke b in g ()

probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> pass2-delay b (Yes w) (use-dec b)
  No _ -> 0"), ""), &["stale evidence", "`$byte-content`"]);

    // Partial application of a clean higher-order wrapper to a writing closure.
    expect_refused("ho-partial-var-direct", &probe_source(&format!("{head}
probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> let h = ho-clean (pass2 b) in h (Yes w) (use-dec b)
  No _ -> 0"), ""), &["stale evidence", "`$byte-content`"]);

    expect_refused("ho-partial-var-apply2", &probe_source(&format!("{head}
probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> let h = ho-clean (pass2 b) in apply2 b h (Yes w) (use-dec b)
  No _ -> 0"), ""), &["stale evidence", "`$byte-content`"]);

    expect_refused("ho-partial-field-apply2", &probe_source(&format!("{head}
probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> let r = BoxFn {{ run = ho-clean (pass2 b) }} in apply2 b r.run (Yes w) (use-dec b)
  No _ -> 0"), ""), &["stale evidence", "`$byte-content`"]);

    // Helper passing a fresh writing lambda to `apply2` (and clean lambda control).
    expect_refused("fwd-writer-lambda", &probe_source(&format!("{head}
fwd-writer: forall a. (b: Bytes) -> a -> (a -> Nat) -> Nat
fwd-writer b x f = apply2 b (\\y h -> let u = poke b in h y) x f

probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> fwd-writer b (Yes w) (use-dec b)
  No _ -> 0"), ""), &["stale evidence", "`$byte-content`"]);

    expect_checks("fwd-clean-lambda", &probe_source(&format!("{head}
fwd-clean: forall a. (b: Bytes) -> a -> (a -> Nat) -> Nat
fwd-clean b x f = apply2 b (\\y h -> h y) x f

probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> fwd-clean b (Yes w) (use-dec b)
  No _ -> 0"), ""));

    // Effect perform inside a helper whose handler writes bytes.
    expect_refused("perform-write-callee", &probe_source(&format!("{head}
effect Ev
  ping: Unit -> [Ev] Unit

pass2-eff: forall a. a -> (a -> Nat) ->[Ev] Nat
pass2-eff x f = let u = ping () in f x

probe: Bytes -> Nat
probe b = handle (
    case decide (rd0 b <= 3) of
      Yes w -> pass2-eff (Yes w) (use-dec b)
      No _ -> 0)
  with (handler Ev
    return x -> x
    ping u resume k -> let w = poke b in k ())"), ""), &["stale evidence", "`$byte-content`"]);

    // Shadowed outer proof: outer `Dec` captured before write stays stale even
    // when a fresh inner `w` of the same name is introduced after the write.
    expect_refused("shadowed-proof-stale-outer-alias", &probe_source("probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w ->
    let outer = Yes w in
    let u = {write} in
    case decide (rd0 b <= 3) of
      Yes w -> (case outer of
        Yes w2 -> need-rd-proof b w2
        No _ -> 0)
      No _ -> 0
  No _ -> 0", BUFFER_WRITE), &["stale evidence", "`$byte-content`"]);

    // N1 polymorphic handler inside concrete handler (`a -> Nat` vs `Int -> Nat`).
    expect_refused("n1-rigid-handler-fun", "import data/bytes
import data/nat

effect Put a
  put-val: a -> [Put a] Unit

rd0: Bytes -> Nat
rd0 b = if 0 < bytes-len b then bytes-get b 0 else 0

use-rd: (b: Bytes) -> (rd0 b <= 3) -> Nat
use-rd b w = 1

inner: forall a. Bytes -> (Bytes -> Nat) ->[Put (a -> Nat)] Nat
inner b write = handle (
    case decide (rd0 b <= 3) of
      Yes w ->
        let u = put-val (\\_ -> 0) in
        use-rd b w
      No _ -> 0)
  with (handler Put (a -> Nat)
    return x -> x
    put-val v resume k -> let z = write b in k ())

probe: Bytes -> Nat
probe b = handle (
    inner b (\\buf -> if 0 < bytes-len buf then let z = bytes-set buf 0 9 in 0 else 0))
  with (handler Put (Int -> Nat)
    return x -> x
    put-val v resume k -> k ())

main: Int
main = 0
", &["stale evidence", "`$byte-content`"]);
}

#[test]
fn mut_refinements_named_synonyms_records_and_deferred_r1() {
    let head = "use-dec: (b: Bytes) -> Dec (rd0 b <= 3) -> Nat
use-dec b d = case d of
  Yes w -> need-rd-proof b w
  No _ -> 0

poke: Bytes -> Unit
poke b = (if 0 < bytes-len b then bytes-set b 0 200 else ())

data PRec (b: Bytes) = {
  h: (rd0 b <= 3),
  u: Unit,
}
";
    let mut_head = "module Main
import data/option

small: (x < 5) => (x: Nat) -> Nat
small x = x

use-later: forall a. a -> Unit -> (a -> Nat) -> Nat
use-later x u f = f x

data MBox (p: Prop)
  | MBox: (h: p) -> Unit -> MBox p
";

    // Mut region evidence (direct, Option, tuple, P1 later arg) + disjoint control.
    expect_refused("mut-refinement-call-result", &format!("{mut_head}
probe: forall region. Mut region Nat -> Nat
probe m =
  let get u = decide (copyOut m < 5) in
  let d = get () in
  let v = refSet m 9 in
  case d of
    Yes _ -> small (copyOut m)
    No _ -> 0
main: Int
main = 0
"), &["stale evidence"]);

    expect_refused("mut-refinement-option-result", &format!("{mut_head}
probe: forall region. Mut region Nat -> Nat
probe m =
  let get u = Some (decide (copyOut m < 5)) in
  use-later (get ()) (refSet m 9) (\\opt -> case opt of
    Some (Yes _) -> small (copyOut m)
    _ -> 0)

main: Int
main = 0
"), &["stale evidence"]);

    expect_refused("mut-refinement-pair-result", &format!("{mut_head}
probe: forall region. Mut region Nat -> Nat
probe m =
  let get u = (0, decide (copyOut m < 5)) in
  use-later (get ()) (refSet m 9) (\\p -> case p of
    (_, Yes _) -> small (copyOut m)
    (_, No _) -> 0)

main: Int
main = 0
"), &["stale evidence"]);

    expect_refused("mut-refinement-p1-later-write", &format!("{mut_head}
probe: forall region. Mut region Nat -> Nat
probe m =
  let d = decide (copyOut m < 5) in
  use-later d (refSet m 9) (\\x -> case x of
    Yes _ -> small (copyOut m)
    No _ -> 0)

main: Int
main = 0
"), &["stale evidence"]);

    expect_checks("mut-refinement-disjoint-clean", &format!("{mut_head}
probe: forall r1 r2. Mut r1 Nat -> Mut r2 Nat -> Nat
probe m1 m2 =
  let get u = decide (copyOut m1 < 5) in
  let d = get () in
  let v = refSet m2 9 in
  case d of
    Yes _ -> small (copyOut m1)
    No _ -> 0

main: Int
main = 0
"));

    // Named refinement synonym in Option / Tuple.
    expect_refused("named-byte-ref-synonym-opt", &probe_source("type ByteRef (b: Bytes) = { r: I64 | bytes-find-byte-from b 0 0 65 <= r }

mk-opt: (b: Bytes) -> ByteRef b -> Option (ByteRef b)
mk-opt b x = Some x

use-opt: (b: Bytes) -> Option (ByteRef b) -> Unit -> Nat
use-opt b opt u = 1

probe: (b: Bytes) -> ByteRef b -> Nat
probe b x = use-opt b (mk-opt b x) ({write})", BUFFER_WRITE), &["stale evidence", "`$byte-content`"]);

    expect_refused("named-byte-ref-synonym-box", &probe_source("type ByteRef (b: Bytes) = { r: I64 | bytes-find-byte-from b 0 0 65 <= r }

data BoxPair a b = {
  fst: a,
  snd: b,
}

mk-pair: (b: Bytes) -> ByteRef b -> BoxPair Nat (ByteRef b)
mk-pair b x = BoxPair { fst = 0, snd = x }

use-pair: (b: Bytes) -> BoxPair Nat (ByteRef b) -> Unit -> Nat
use-pair b p u = 1

probe: (b: Bytes) -> ByteRef b -> Nat
probe b x = use-pair b (mk-pair b x) ({write})", BUFFER_WRITE), &["stale evidence", "`$byte-content`"]);

    // P2: record literal with erased Prop + later writing field, and Mut Prop ctor.
    expect_refused("p2-record-inline-write", &probe_source(&format!("{head}
probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w ->
    let r = PRec {{ h = w, u = poke b }} in
    case r of
      PRec {{ h = h2, u = _ }} -> need-rd-proof b h2
  No _ -> 0"), ""), &["stale evidence", "`$byte-content`"]);

    expect_refused("p2-record-write-after", &probe_source(&format!("{head}
probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w ->
    let r = PRec {{ h = w, u = () }} in
    let _ = poke b in
    case r of
      PRec {{ h = h2, u = _ }} -> need-rd-proof b h2
  No _ -> 0"), ""), &["stale evidence", "`$byte-content`"]);

    expect_refused("p2-mut-prop-ctor-write", &format!("{mut_head}
probe: forall region. Mut region Nat -> Nat
probe m = case decide (copyOut m < 5) of
  Yes w ->
    let box = MBox w (refSet m 9) in
    case box of
      MBox h2 _ -> small (copyOut m)
  No _ -> 0

main: Int
main = 0
"), &["stale evidence"]);

    // R1: handler return clause, memo cell, and codata observation returning evidence after write.
    expect_refused("r1-handler-return-clause-write", &probe_source(&format!("{head}
effect Ev
  ping: Unit -> [Ev] Unit

probe: Bytes -> Nat
probe b = case (handle (0: Nat)
    with (handler Ev
      return x -> let d = decide (rd0 b <= 3) in let u = poke b in d
      ping u resume k -> k ())) of
  Yes w -> need-rd-proof b w
  No _ -> 0"), ""), &["stale evidence", "`$byte-content`"]);

    expect_refused("r1-memo-cell-body-write", &probe_source(&format!("{head}
probe: Bytes -> Nat
probe b =
  let ~m = (let d = decide (rd0 b <= 3) in let u = poke b in d) in
  case m of
    Yes w -> need-rd-proof b w
    No _ -> 0"), ""), &["stale evidence", "`$byte-content`"]);

    expect_refused("r1-codata-obs-body-write", &probe_source(&format!("{head}
codata Obs (b: Bytes) = {{
  get: Dec (rd0 b <= 3),
}}

probe: Bytes -> Nat
probe b =
  let o = Obs {{ get = (let d = decide (rd0 b <= 3) in let u = poke b in d) }} in
  case o.get of
    Yes w -> need-rd-proof b w
    No _ -> 0"), ""), &["stale evidence", "`$byte-content`"]);

    // Sibling closure argument forwarded via a lambda-bound parameter.
    expect_refused("fwd3-dirty-sibling-lambda", &probe_source(&format!("{head}
apply3: forall a. (b: Bytes) -> ((Unit -> Unit) -> a -> (a -> Nat) -> Nat) -> (Unit -> Unit) -> a -> (a -> Nat) -> Nat
apply3 b g cb x f = g cb x f

fwd3: forall a. (b: Bytes) -> (Unit -> Unit) -> a -> (a -> Nat) -> Nat
fwd3 b cb x f = apply3 b (\\c y h -> let u = c () in h y) cb x f

probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> fwd3 b (\\_ -> poke b) (Yes w) (use-dec b)
  No _ -> 0"), ""), &["stale evidence", "`$byte-content`"]);

    expect_checks("fwd3-clean-sibling-lambda", &probe_source(&format!("{head}
apply3: forall a. (b: Bytes) -> ((Unit -> Unit) -> a -> (a -> Nat) -> Nat) -> (Unit -> Unit) -> a -> (a -> Nat) -> Nat
apply3 b g cb x f = g cb x f

fwd3: forall a. (b: Bytes) -> (Unit -> Unit) -> a -> (a -> Nat) -> Nat
fwd3 b cb x f = apply3 b (\\c y h -> let u = c () in h y) cb x f

probe: Bytes -> Nat
probe b = case decide (rd0 b <= 3) of
  Yes w -> fwd3 b (\\_ -> ()) (Yes w) (use-dec b)
  No _ -> 0"), ""));

    // Recursive let-block (elab_letrec_form) memo cell body write and unannotated non-function value.
    expect_refused("r1-letrec-memo-cell-body-write", &probe_source(&format!("{head}
probe: Bytes -> Nat
probe b =
  letrec loop: Nat -> Nat
         loop n = if n == 0 then 0 else loop (n - 1)
         ~m = (let d = decide (rd0 b <= 3) in let u = poke b in d)
  in case m of
    Yes w -> need-rd-proof b w
    No _ -> 0"), ""), &["stale evidence", "`$byte-content`"]);

    expect_refused("letrec-unannotated-dec-write", &probe_source(&format!("{head}
probe: Bytes -> Nat
probe b =
  letrec loop: Nat -> Nat
         loop n = if n == 0 then 0 else loop (n - 1)
         d = decide (rd0 b <= 3)
  in let u = poke b in
  case d of
    Yes w -> need-rd-proof b w
    No _ -> 0"), ""), &["stale evidence", "`$byte-content`"]);

    // N2/R2: Indexed ADT / existential Prop carrier returned from helper retains footprint.
    expect_refused("byte-indexed-pkg-call-write", &probe_source(&format!("{head}
data BytePkg (n: Nat)
  | MkBytePkg: (h: n <= 3) -> BytePkg n

mk-byte-pkg: (b: Bytes) -> Option (BytePkg (rd0 b))
mk-byte-pkg b = case decide (rd0 b <= 3) of
  Yes h -> Some (MkBytePkg h)
  No _ -> None

probe: Bytes -> Nat
probe b = case mk-byte-pkg b of
  Some (MkBytePkg h) ->
    let _ = poke b in
    need-rd-proof b h
  None -> 0"), ""), &["stale evidence", "`$byte-content`"]);

    expect_refused("mut-mbox-call-write", &format!("{mut_head}
probe: forall region. Mut region Nat -> Nat
probe m =
  let get-box u = case decide (copyOut m < 5) of
        Yes h -> Some (MBox h ())
        No _ -> None
  in case get-box () of
    Some (MBox h _) ->
      let _ = refSet m 9 in
      small (copyOut m)
    None -> 0

main: Int
main = 0
"), &["stale evidence"]);
}
