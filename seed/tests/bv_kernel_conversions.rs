//! The `bv_decide` checked-body kernel carries every narrow machine scalar in
//! its 64-bit slot exactly as compiled code does: a signed integer
//! sign-extended, an unsigned one zero-extended. Each claim below goes through
//! a user definition, so the kernel re-checks it against the actual checked
//! Core and the prims' own `llvm` bodies.

mod common;

use cinch::driver::Mode;

fn check(tag: &str, source: &str) -> Result<i32, String> {
    let dir = common::project(tag, &[("Main.cinch", source)]);
    let result = common::drive(Mode::Check, &dir, "Main.cinch", None);
    common::cleanup(&dir);
    result
}

fn run(tag: &str, source: &str) -> i32 {
    let dir = common::project(tag, &[("Main.cinch", source)]);
    let code = common::run(&dir, "Main.cinch");
    common::cleanup(&dir);
    code
}

const POSITION: &str = r#"
compute: I32 -> U32 -> U32 -> I32 -> U64
compute term-id term-offset pos-bits initial-term-id =
  let term-count = u32-to-u64 (wrapping-i32-to-u32 (wrapping-sub-i32 term-id initial-term-id)) in
  wrapping-add-u64 (wrapping-shl-u64 term-count pos-bits) (u32-to-u64 term-offset)

decode: U64 -> U32 -> I32 -> I32
decode pos pos-bits initial-term-id =
  let term-count = wrapping-u64-to-u32 (wrapping-shr-u64 pos pos-bits) in
  wrapping-add-i32 initial-term-id (wrapping-u32-to-i32 term-count)

offset: U64 -> U32 -> U32
offset pos term-length =
  let mask = wrapping-sub-u32 term-length 1 in
  bit-and-u32 (wrapping-u64-to-u32 pos) mask
"#;

#[test]
fn stream_position_roundtrip_proves_over_signed_term_ids() {
    let source = format!(r#"
import data/machine
{POSITION}
#[rewrite]
proof roundtrip-term-id: (tid: I32) -> (off: U32) -> (init: I32) -> decode (compute tid (bit-and-u32 off 65535) 16 init) 16 init == tid
roundtrip-term-id tid off init = by bv_decide

#[rewrite]
proof roundtrip-term-offset: (tid: I32) -> (off: U32) -> (init: I32) -> offset (compute tid (bit-and-u32 off 65535) 16 init) 65536 == (bit-and-u32 off 65535)
roundtrip-term-offset tid off init = by bv_decide

main: Int
main = 0
"#);
    assert_eq!(check("bv-kernel-position-roundtrip", &source), Ok(0));
}

#[test]
fn conversion_and_wrapping_identities_prove() {
    let source = r#"
import data/machine

i32-via-u32: I32 -> I32
i32-via-u32 x = wrapping-u32-to-i32 (wrapping-i32-to-u32 x)
proof i32-via-u32-identity: (x: I32) -> i32-via-u32 x == x
i32-via-u32-identity x = by bv_decide

u32-via-i32: U32 -> U32
u32-via-i32 x = wrapping-i32-to-u32 (wrapping-u32-to-i32 x)
proof u32-via-i32-identity: (x: U32) -> u32-via-i32 x == x
u32-via-i32-identity x = by bv_decide

i8-via-u8: I8 -> I8
i8-via-u8 x = wrapping-u8-to-i8 (wrapping-i8-to-u8 x)
proof i8-via-u8-identity: (x: I8) -> i8-via-u8 x == x
i8-via-u8-identity x = by bv_decide

i16-via-u16: I16 -> I16
i16-via-u16 x = wrapping-u16-to-i16 (wrapping-i16-to-u16 x)
proof i16-via-u16-identity: (x: I16) -> i16-via-u16 x == x
i16-via-u16-identity x = by bv_decide

i32-via-i64: I32 -> I32
i32-via-i64 x = wrapping-i64-to-i32 (i32-to-i64 x)
proof i32-via-i64-identity: (x: I32) -> i32-via-i64 x == x
i32-via-i64-identity x = by bv_decide

i32-via-u64: I32 -> I32
i32-via-u64 x = wrapping-u64-to-i32 (wrapping-i32-to-u64 x)
proof i32-via-u64-identity: (x: I32) -> i32-via-u64 x == x
i32-via-u64-identity x = by bv_decide

u32-via-u64: U32 -> U32
u32-via-u64 x = wrapping-u64-to-u32 (u32-to-u64 x)
proof u32-via-u64-identity: (x: U32) -> u32-via-u64 x == x
u32-via-u64-identity x = by bv_decide

term-count: I32 -> U64
term-count x = u32-to-u64 (wrapping-i32-to-u32 x)
proof term-count-fits-u32: (x: I32) -> term-count x < 4294967296
term-count-fits-u32 x = by bv_decide

add-zero-i8: I8 -> I8
add-zero-i8 x = wrapping-add-i8 x 0
proof add-zero-i8-identity: (x: I8) -> add-zero-i8 x == x
add-zero-i8-identity x = by bv_decide

add-zero-i16: I16 -> I16
add-zero-i16 x = wrapping-add-i16 x 0
proof add-zero-i16-identity: (x: I16) -> add-zero-i16 x == x
add-zero-i16-identity x = by bv_decide

add-zero-i32: I32 -> I32
add-zero-i32 x = wrapping-add-i32 x 0
proof add-zero-i32-identity: (x: I32) -> add-zero-i32 x == x
add-zero-i32-identity x = by bv_decide

sub-then-add-i32: I32 -> I32 -> I32
sub-then-add-i32 x y = wrapping-add-i32 (wrapping-sub-i32 x y) y
proof sub-then-add-i32-identity: (x: I32) -> (y: I32) -> sub-then-add-i32 x y == x
sub-then-add-i32-identity x y = by bv_decide

main: Int
main = 0
"#;
    assert_eq!(check("bv-kernel-conversion-identities", source), Ok(0));
}

#[test]
fn false_conversion_claims_are_refused_with_validated_counterexamples() {
    let claims = [
        ("i32-to-u32-high-half", "f: I32 -> U64\nf x = u32-to-u64 (wrapping-i32-to-u32 x)", "(x: I32) -> f x < 2147483648"),
        ("u32-to-i32-sign", "f: U32 -> I32\nf x = wrapping-u32-to-i32 x", "(x: U32) -> f x >= 0"),
        ("u64-to-u32-truncates", "f: U64 -> U64\nf x = u32-to-u64 (wrapping-u64-to-u32 x)", "(x: U64) -> f x == x"),
        ("i32-to-u64-sign-extends", "f: I32 -> U64\nf x = wrapping-i32-to-u64 x", "(x: I32) -> f x < 4294967296"),
        ("i64-to-i32-truncates", "f: I64 -> I64\nf x = i32-to-i64 (wrapping-i64-to-i32 x)", "(x: I64) -> f x == x"),
        ("u8-to-i8-sign", "f: U8 -> I8\nf x = wrapping-u8-to-i8 x", "(x: U8) -> f x >= 0"),
        ("add-i8-sign", "f: I8 -> I8\nf x = wrapping-add-i8 x 0", "(x: I8) -> f x >= 0"),
        ("add-i32-sign", "f: I32 -> I32\nf x = wrapping-add-i32 x 0", "(x: I32) -> f x >= 0"),
    ];
    for (tag, definition, claim) in claims {
        let source = format!(
            "import data/machine\n\n{definition}\n\nproof claim: {claim}\nclaim x = by bv_decide\n\nmain: Int\nmain = 0\n");
        let error = check(&format!("bv-kernel-false-{tag}"), &source)
            .expect_err(&format!("`{claim}` is false and must not be proved"));
        assert!(error.contains("Disproved") && error.contains("validated: true"),
            "`{claim}` must be refuted by a validated counterexample: {error}");
    }
}

/// The decimal values of a kernel counterexample's inputs, in parameter order.
fn counterexample_inputs(error: &str) -> Vec<i64> {
    let start = error.find("inputs: [").expect("a counterexample lists its inputs") + "inputs: [".len();
    let mut inputs = Vec::new();
    let mut rest = &error[start..];
    while let Some(open) = rest.find("(\"") {
        if rest[..open].contains(']') {
            break;
        }
        let pair = &rest[open + 2..];
        let value = &pair[pair.find(", \"").expect("an input pairs a name with a value") + 3..];
        let decimal = value.split_whitespace().next().expect("an input value starts with its decimal");
        inputs.push(decimal.parse().unwrap_or_else(|_| panic!("decimal input `{decimal}`")));
        rest = value;
    }
    inputs
}

fn i32_term(value: i64) -> String {
    if value >= 0 {
        value.to_string()
    } else if value == -2147483648 {
        "(wrapping-sub-i32 (wrapping-sub-i32 0 2147483647) 1)".to_owned()
    } else {
        format!("(wrapping-sub-i32 0 {})", -value)
    }
}

#[test]
fn a_kernel_counterexample_falsifies_its_claim_when_run() {
    let broken = POSITION.replace("wrapping-shr-u64 pos pos-bits", "wrapping-shr-u64 pos (wrapping-sub-u32 pos-bits 1)");
    let claim = "decode (compute tid (bit-and-u32 off 65535) 16 init) 16 init == tid";
    let source = format!(r#"
import data/machine
{broken}
proof roundtrip: (tid: I32) -> (off: U32) -> (init: I32) -> {claim}
roundtrip tid off init = by bv_decide

main: Int
main = 0
"#);
    let error = check("bv-kernel-broken-roundtrip", &source).expect_err("a wrong decoder must not prove the roundtrip");
    assert!(error.contains("Disproved") && error.contains("validated: true"), "validated refutation: {error}");
    let inputs = counterexample_inputs(&error);
    let &[tid, off, init] = inputs.as_slice() else { panic!("three counterexample inputs: {inputs:?} in {error}") };
    let claim = claim.replace("tid", &i32_term(tid)).replace("init", &i32_term(init)).replace("off", &off.to_string());
    let program = format!("import data/machine\n{broken}\nmain: Int\nmain = if {claim} then 1 else 0\n");
    assert_eq!(run("bv-kernel-broken-roundtrip-run", &program), 0,
        "the compiled program must falsify the claim at the kernel's counterexample ({tid}, {off}, {init})");
}
