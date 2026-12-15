//! End-to-end tests for numeric literal improvements (hex `0x`, binary `0b`,
//! octal `0o`, strict `_` digit separators) and multiline string literals
//! (Ruby squiggly heredocs `<<~DELIM` / `<<~'DELIM'` and dedented
//! triple-quoted strings `"""..."""`).
//!
//! Routed through `common::source_frontend` so every test runs against both
//! the Rust seed and the Stage 3 self-hosted compiler.

mod common;

use common::source_frontend::{check_sources, run_source};

fn expect_run(name: &str, src: &str, expected: i32) {
    match run_source(src) {
        Ok(code) => assert_eq!(code, expected, "{name}: expected exit {expected}, got {code}"),
        Err(e) => panic!("{name}: compilation failed: {e}"),
    }
}

fn expect_reject(name: &str, src: &str) {
    if check_sources(src, "<test>").is_ok() {
        panic!("{name}: expected lexical/parse error, but the program checked");
    }
}

#[test]
fn numeric_radices_and_underscores_run() {
    expect_run(
        "numeric-literals",
        r#"
import data/float (f64-bits)
import data/machine (eq-u64)

hex: Int
hex = 0xDEAD_BEEF

hex-upper: Int
hex-upper = 0X1_F

bin: Int
bin = 0b1010_0101

bin-upper: Int
bin-upper = 0B1111_0000

oct: Int
oct = 0o755

oct-upper: Int
oct-upper = 0O1_7

neg-hex: Int
neg-hex = -0x10

neg-bin: Int
neg-bin = -0b1010

neg-oct: Int
neg-oct = -0o10

dec-under: Int
dec-under = 1_000_000

flt: F64
flt = 1_000.25_0e+0_1

main: Int
main =
  if hex == 3735928559
    && hex-upper == 31
    && bin == 165
    && bin-upper == 240
    && oct == 493
    && oct-upper == 15
    && neg-hex == -16
    && neg-bin == -10
    && neg-oct == -8
    && dec-under == 1000000
    && eq-u64 (f64-bits flt) (f64-bits 10002.5)
  then 0
  else 1
"#,
        0,
    );
}

#[test]
fn malformed_numeric_literals_rejected() {
    for (name, lit) in [
        ("empty-hex", "0x"),
        ("empty-bin", "0b"),
        ("empty-oct", "0o"),
        ("leading-hex-us", "0x_FF"),
        ("leading-bin-us", "0b_10"),
        ("leading-oct-us", "0o_77"),
        ("double-dec-us", "1__000"),
        ("trailing-dec-us", "100_"),
        ("trailing-hex-us", "0xFF_"),
        ("trailing-bin-us", "0b10_"),
        ("trailing-oct-us", "0o77_"),
        ("bad-bin-digit", "0b102"),
        ("bad-oct-digit", "0o78"),
        ("bad-hex-digit", "0x1g"),
        ("us-before-dot", "1_.5"),
        ("us-after-dot", "1._5"),
        ("us-before-exp", "1_e2"),
        ("us-after-exp", "1e_2"),
        ("us-after-exp-sign", "1e+_2"),
        ("trailing-frac-us", "1.5_"),
        ("trailing-exp-us", "1e10_"),
    ] {
        let src = format!("x: Int\nx = {lit}\nmain: Int\nmain = 0\n");
        expect_reject(name, &src);
    }
}

#[test]
fn multiline_heredocs_and_triple_quotes_run() {
    expect_run(
        "multiline-strings",
        r#"
import algebra/semigroup
import data/string

heredoc: String
heredoc = <<~TEXT
  hello
    world
  TEXT

raw-doc: String
raw-doc = <<~'RAW'
  a\nb\t\\
  RAW

esc-doc: String
esc-doc = <<~ESC
  \thello
  \u{41}
  ESC

empty-doc: String
empty-doc = <<~EOF
  EOF

chained: String
chained = <<~GREET <> "!"
  hi
  GREET

pair-concat: String
pair-concat =
  let
    p = (<<~A, <<~B)
      first
      A
        second
        B
  in case p of
    (x, y) -> x <> y

triple-inline: String
triple-inline = """say "hi" """

triple-multi: String
triple-multi = """
    alpha
      beta

    gamma
  """

triple-empty: String
triple-empty = """
  """

main: Int
main =
  if heredoc == "hello\n  world\n"
    && raw-doc == "a\\nb\\t\\\\\n"
    && esc-doc == "\thello\nA\n"
    && empty-doc == ""
    && chained == "hi\n!"
    && pair-concat == "first\nsecond\n"
    && triple-inline == "say \"hi\" "
    && triple-multi == "alpha\n  beta\n\ngamma"
    && triple-empty == ""
  then 0
  else 1
"#,
        0,
    );
}

#[test]
fn unterminated_multiline_strings_rejected() {
    expect_reject("unterminated-triple", "s: String\ns = \"\"\"hello\nmain: Int\nmain = 0\n");
    expect_reject("unterminated-heredoc", "s: String\ns = <<~EOF\n  hello\n");
    expect_reject("unterminated-heredoc-delim", "s: String\ns = <<~'EOF\n  hello\n  EOF\n");
}
