//! Rung 3: the fragment checker (`compiler/Cinch.Check.cinch`).
//!
//! The rung's artifact is a real program, `compiler/programs/Run.Check.cinch`,
//! shipped here as the entry module of a project holding the toolkit, the two
//! shared contract modules and the checker. It hand-builds the AST of
//! `examples/compiler/fib.cinch` and then, for each case, compares the checker's
//! rendered diagnostics against the text pinned in the program itself, so the
//! program's exit code is the 1-based number of the first case that does not
//! match (0 when the whole suite agrees), and it writes the same rendering to
//! `bootstrap-check-report.txt` in its working directory.
//!
//! This test asserts both artefacts: the exit code, and the report file byte for
//! byte, so the exact diagnostic text of every refusal is pinned here rather
//! than asserted in a message a reader has to reconstruct. The cases are the
//! accepted `fib` program, an unbound variable, a type mismatch, an arity
//! mismatch against the signature, a duplicated signature, a function with no
//! signature, an unmodeled expression, declaration, type and pattern, class, instance and
//! fixity declarations, an operator and an expression and a type and a pattern
//! form outside the fragment, an unknown constructor, a constructor at the wrong
//! arity, a constructor whose result type is not its declaration's, an
//! unreachable clause, an accepted recursive corpus (a data type, case
//! matching, mutual recursion) and the accepted literal surface.

mod common;

const AST_SRC: &str = include_str!("../../compiler/cinch/ast.cinch");
const REPORT_SRC: &str = include_str!("../../compiler/cinch/report.cinch");
const CHECK_SRC: &str = include_str!("../../compiler/cinch/check.cinch");
const RUN: &str = include_str!("../../compiler/programs/Run.Check.cinch");

/// The report file the rung's program writes, pinned byte for byte. Each case
/// contributes its label, a colon and a newline, then the checker's own
/// rendering of that program (empty for an accepted one).
fn expected_report_src() -> &'static str {
    common::cinch_corpus::source("bootstrap_check", "expected_report")
}

/// The report path the program writes and this test reads (both run with the
/// same working directory, so the name is all either needs to know).
const REPORT_FILE: &str = "bootstrap-check-report.txt";

#[test]
fn the_fragment_checker_accepts_fib_and_names_every_refusal() {
    let path = std::path::Path::new(REPORT_FILE);
    let _ = std::fs::remove_file(path);
    let dir = common::project(
        "check",
        &[
            ("cinch/ast.cinch", AST_SRC),
            ("cinch/report.cinch", REPORT_SRC),
            ("cinch/check.cinch", CHECK_SRC),
            ("Main.cinch", RUN),
        ],
    );
    let code = common::run(&dir, "Main.cinch");
    let report = std::fs::read_to_string(path).unwrap_or_else(|e| {
        panic!("the rung's program wrote no {REPORT_FILE}: {e} (exit code {code})")
    });
    assert_eq!(
        code, 0,
        "rung 3 driver exited {code}: that is the 1-based number of the first case whose \
         diagnostics differ from the text pinned for it in compiler/programs/Run.Check.cinch.\n{report}"
    );
    assert_eq!(report, expected_report_src(), "the rung's report");
    let _ = std::fs::remove_file(path);
    common::cleanup(&dir);
}
