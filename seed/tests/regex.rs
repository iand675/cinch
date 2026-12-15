//! P36 text and regex tests: `Text.Regex` (the RE2-style
//! linear-time engine: the pattern language, the named refusals, the
//! Pike VM match and the regex-driven scanning family) and
//! `Text.Scan` (the literal-string scanning and formatting
//! utilities).
//!
//! The headline is the no-ReDoS pin. `(a+)+b` against a long run of
//! `a` is the classic exponential backtracking bomb; here the
//! engine's VM dispatch count is OBSERVABLE (`regex-match-counted`)
//! and grows linearly in the input, pinned two ways: a
//! wall-clock-independent step bound (dispatches per input scalar)
//! and a doubling ratio, plus an honest wall-clock probe on 10k
//! scalars where a backtracker would never finish.
//!
//! Every program is a real `Main` compiled and run through the same
//! driver the CLI uses. The modules beside it are the checked in
//! `seed/prelude/text/regex.cinch` and `Text/Scan.cinch` sources
//! (the driver does not embed them: the P30 note's pattern).

mod common;
use cinch::driver::Mode;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const REGEX_SRC: &str = include_str!("../prelude/text/regex.cinch");
const SCAN_SRC: &str = include_str!("../prelude/text/scan.cinch");

// ----------------------------------------------------------------
// Shared harness
// ----------------------------------------------------------------

/// A result alias that defaults its error type (house rule).
type RunResult<T> = std::result::Result<T, String>;

/// A self-contained project: the two toolkit modules beside a `Main`.
fn write_project(name: &str, files: &[(&str, &str)]) -> PathBuf {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("cinch_regex_{}_{}_{}", name, std::process::id(), n));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project dir");
    let prelude_files: &[(&str, &str)] = if std::env::var_os("CINCH_TEST_COMPILER").is_some() {
        &[]
    } else {
        &[("text/regex.cinch", REGEX_SRC), ("text/scan.cinch", SCAN_SRC)]
    };
    for (name, src) in prelude_files
        .iter()
        .copied()
        .chain(files.iter().copied())
    {
        let dest = dir.join(name);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).expect("create parent dir");
        }
        std::fs::write(&dest, src).unwrap_or_else(|e| panic!("write {name}: {e}"));
    }
    dir
}

/// Compile and run a `Main`; the exit code is the program's
/// `main :: Int` result (0 on success, the failing case number on a
/// named failure).
fn run_main(name: &str, main: &str) -> i32 {
    let dir = write_project(name, &[("main.cinch", main)]);
    let code = common::drive(Mode::Run, &dir, "main.cinch", None)
        .unwrap_or_else(|e| panic!("compilation failed: {e}"));
    let _ = std::fs::remove_dir_all(&dir);
    code
}

fn expect_exit(name: &str, main: &str, expected: i32) {
    let code = run_main(name, main);
    assert_eq!(code, expected, "{name}: expected exit {expected}, got {code}");
}

/// Compile a `Main` to an executable and return it (kept alive in
/// its project directory until `remove_dir`).
fn build_exe(name: &str, main: &str) -> (PathBuf, PathBuf) {
    let dir = write_project(name, &[("main.cinch", main)]);
    let exe = dir.join("program");
    let code = common::drive(Mode::Build, &dir, "main.cinch", Some(exe.clone()))
        .unwrap_or_else(|e| panic!("compilation failed: {e}"));
    assert_eq!(code, 0, "{name}: build failed");
    (dir, exe)
}

/// Run the executable with its output sink captured (`run_program_io`'s
/// shape).
fn run_exe(exe: &Path, input: &[u8]) -> (i32, String) {
    use std::io::Write;
    let mut child = std::process::Command::new(exe)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| panic!("spawn {}: {e}", exe.display()));
    child
        .stdin
        .take()
        .expect("child stdin")
        .write_all(input)
        .expect("feed input");
    let out = child.wait_with_output().expect("wait for child");
    (
        out.status.code().unwrap_or(1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    )
}

/// The `main =` check chain: `if ckNN then (if ... else NN+1) else
/// 1`, so the exit code names the first failing check.
fn chain(checks: &[&str]) -> String {
    let mut body = String::from("0");
    for (i, name) in checks.iter().enumerate().rev() {
        body = format!("(if {name} then {body} else {})", i + 1);
    }
    body
}

/// A self-contained `(chunk-bytes ...)` expression over the source's
/// bytes (the checker recurses per literal element, so one giant
/// literal overflows it; the parsers toolkit's helper).
fn bytes_lit(s: &str) -> String {
    let chunks: Vec<String> = s
        .as_bytes()
        .chunks(100)
        .map(|c| {
            let nums: Vec<String> = c.iter().map(|b| b.to_string()).collect();
            format!("bytes-from-list [{}]", nums.join(", "))
        })
        .collect();
    format!("(chunk-bytes [{}])", chunks.join(", "))
}

fn string_lit(s: &str) -> String {
    format!("(case string-from-bytes {} of Some s -> s; None -> empty-string)", bytes_lit(s))
}

/// The byte helpers the generated literals need.
fn byte_helpers_src() -> &'static str {
    common::cinch_corpus::source("regex", "byte_helpers")
}

// ----------------------------------------------------------------
// 1. The pattern language end to end: literals, classes, `.`,
//    quantifiers, alternation, groups and captures, anchors, escapes.
// ----------------------------------------------------------------

fn language_helpers_src() -> &'static str {
    common::cinch_corpus::source("regex", "language_helpers")
}

fn language_defs_src() -> &'static str {
    common::cinch_corpus::source("regex", "language_defs")
}

#[test]
fn pattern_language_matches_and_captures_end_to_end() {
    let checks: &[&str] = &[
        "ck01", "ck02", "ck03", "ck04", "ck05", "ck06", "ck07", "ck08", "ck09", "ck10", "ck11",
        "ck12", "ck13", "ck14", "ck15", "ck16", "ck17", "ck18", "ck19", "ck20", "ck21", "ck22",
        "ck23", "ck24", "ck25", "ck26", "ck27", "ck28", "ck29", "ck30", "ck31", "ck32", "ck33",
        "ck34", "ck35", "ck36", "ck37", "ck38",
    ];
    let src = format!(
        "  import text/regex\n  import data/string\n  import data/nat\n  import data/option\n\n{LANGUAGE_HELPERS}{LANGUAGE_DEFS}\n  main: Int\n  main = {}\n",
        chain(checks)
    , LANGUAGE_DEFS = language_defs_src(), LANGUAGE_HELPERS = language_helpers_src());
    expect_exit("pattern-language", &src, 0);
}

// ----------------------------------------------------------------
// 2. The named refusals: every construct outside the subset refuses
//    with an error naming itself, never a silent misbehavior.
// ----------------------------------------------------------------

fn refusal_defs_src() -> &'static str {
    common::cinch_corpus::source("regex", "refusal_defs")
}

#[test]
fn named_refusals_refuse_by_name() {
    let checks: &[&str] = &[
        "r01", "r02", "r03", "r04", "r05", "r06", "r07", "r08", "r09", "r10", "r11", "r12", "r13",
        "r14", "r15", "r16", "r17", "r18", "r19", "r20", "r21", "r22", "r23", "r24", "r25", "r26",
        "r27", "r28", "r29", "r30", "r31", "r32", "r33",
    ];
    let src = format!(
        "  import text/regex\n  import text/scan\n  import data/string hiding (string-join)\n  import data/nat\n  import data/option\n\n{REFUSAL_DEFS}\n  main: Int\n  main = {}\n",
        chain(checks)
    , REFUSAL_DEFS = refusal_defs_src());
    expect_exit("named-refusals", &src, 0);
}

// ----------------------------------------------------------------
// 3. The scanning/formatting utilities over real inputs: scan, split,
//    replace-all (function and template forms), and the Text.Scan
//    surface.
// ----------------------------------------------------------------

fn scan_defs_src() -> &'static str {
    common::cinch_corpus::source("regex", "scan_defs")
}

#[test]
fn scanning_and_formatting_utilities() {
    let checks: &[&str] = &[
        "s01", "s02", "s03", "s04", "s05", "s06", "s07", "s08", "s09", "s10", "s11", "s12", "s13",
        "s14", "s15", "s16", "s17", "s18", "s19", "s20", "s21", "s22", "s23", "s24", "s25", "s26",
        "s27", "s28", "s29", "s30", "s31", "s32", "s33", "s34", "s35", "s36", "s37", "s38", "s39",
        "s40",
    ];
    let src = format!(
        "  import text/regex\n  import text/scan\n  import data/string hiding (string-join)\n  import data/nat\n  import data/option\n  import data/list\n\n{SCAN_DEFS}\n  main: Int\n  main = {}\n",
        chain(checks)
    , SCAN_DEFS = scan_defs_src());
    expect_exit("scan-format", &src, 0);
}

// ----------------------------------------------------------------
// 4. THE NO-REDOS PIN: `(a+)+b` over growing `a` runs. The VM
//    dispatch count is linear in the input (the wall-clock-independent
//    argument), and the 10k run completes against the clock where a
//    backtracking engine would never return.
// ----------------------------------------------------------------

fn evil_src_src() -> &'static str {
    common::cinch_corpus::source("regex", "evil_src")
}

/// One parsed `fail`/`ok` line of the evil probe.
struct EvilLine {
    kind: String,
    n: u64,
    steps: u64,
    matched: bool,
    start: u64,
    end: u64,
    text_len: u64,
    group1_len: Option<u64>,
}

fn parse_evil_line(line: &str) -> RunResult<EvilLine> {
    let parts: Vec<&str> = line.split_whitespace().collect();
    let kind = parts.first().map(|s| s.to_string()).unwrap_or_default();
    let num = |i: usize| -> RunResult<u64> {
        parts
            .get(i)
            .ok_or_else(|| format!("missing field {i} in line {line:?}"))?
            .parse()
            .map_err(|e| format!("bad field {i} in line {line:?}: {e}"))
    };
    match kind.as_str() {
        "fail" => Ok(EvilLine {
            kind,
            n: num(1)?,
            steps: num(2)?,
            matched: num(3)? != 0,
            start: 0,
            end: 0,
            text_len: 0,
            group1_len: None,
        }),
        "ok" => Ok(EvilLine {
            kind,
            n: num(1)?,
            steps: num(2)?,
            matched: true,
            start: num(3)?,
            end: num(4)?,
            text_len: num(5)?,
            group1_len: Some(num(6)?),
        }),
        other => Err(format!("unknown line kind {other:?} in {line:?}")),
    }
}

#[test]
fn evil_pattern_is_linear_by_step_count_and_clock() {
    let (dir, exe) = build_exe("evil", evil_src_src());
    let t0 = Instant::now();
    let (code, out) = run_exe(&exe, b"");
    let elapsed = t0.elapsed();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(code, 0, "evil probe: expected exit 0, got {code}; output:\n{out}");

    let mut lines = Vec::new();
    for line in out.lines() {
        if line.trim().is_empty() {
            continue;
        }
        lines.push(parse_evil_line(line).unwrap_or_else(|e| panic!("evil probe: {e}")));
    }
    assert_eq!(lines.len(), 4, "evil probe: expected 4 lines, got:\n{out}");

    let fails: Vec<&EvilLine> = lines.iter().filter(|l| l.kind == "fail").collect();
    let oks: Vec<&EvilLine> = lines.iter().filter(|l| l.kind == "ok").collect();
    assert_eq!(fails.len(), 3, "evil probe: expected 3 fail lines, got:\n{out}");
    assert_eq!(oks.len(), 1, "evil probe: expected 1 ok line, got:\n{out}");

    // The failure runs: no `b`, so no match, and the dispatch count
    // is the observable. This is the wall-clock-independent no-ReDoS
    // argument: a backtracking engine explores 2^(n-1) paths here;
    // the VM dispatch count is (measured) 24n - 8, so the two pins
    // below bound the work per input scalar and the growth when the
    // input doubles.
    for l in &fails {
        assert!(!l.matched, "evil probe: (a+)+b must not match a pure a-run of {}: {out}", l.n);
    }
    let (n1, s1) = (fails[0].n, fails[0].steps as f64);
    let (n2, s2) = (fails[1].n, fails[1].steps as f64);
    let (n3, s3) = (fails[2].n, fails[2].steps as f64);
    assert_eq!((n1, n2, n3), (2500, 5000, 10000), "evil probe: unexpected input sizes: {out}");

    // Pin 1: dispatches per input scalar stay under 64 (measured
    // 24; the compiled program is 14 instructions, so this is the
    // linear bound with a small constant).
    for l in &fails {
        assert!(
            l.steps <= 64 * l.n,
            "evil probe: {} dispatches over {} scalars exceeds 64 per scalar (the linear bound): {out}",
            l.steps,
            l.n
        );
    }
    // Pin 2: doubling the input at most 2.2x the work (measured
    // exactly 2.0x).
    assert!(s2 <= 2.2 * s1, "evil probe: steps(5000) = {s2} not within 2.2x of steps(2500) = {s1}: {out}");
    assert!(s3 <= 2.2 * s2, "evil probe: steps(10000) = {s3} not within 2.2x of steps(5000) = {s2}: {out}");

    // The success run: 10k a's and a b, matched whole, with the
    // capture group spanning the a-run. Still linear work.
    let ok = oks[0];
    assert_eq!(ok.n, 10000, "evil probe: unexpected ok size: {out}");
    assert!(ok.matched, "evil probe: (a+)+b must match 10k a's and a b: {out}");
    assert_eq!(ok.start, 0, "evil probe: match must start at 0: {out}");
    assert_eq!(ok.end, 10001, "evil probe: match must span to the b: {out}");
    assert_eq!(ok.text_len, 10001, "evil probe: match text must be the whole run: {out}");
    assert_eq!(ok.group1_len, Some(10000), "evil probe: group 1 must span the a-run: {out}");
    assert!(ok.steps <= 64 * ok.n, "evil probe: the successful run must stay linear too: {out}");

    // The honest timing probe: 10k scalars through the engine,
    // measured around the run (compilation excluded). A
    // backtracking engine on this pattern and input does not
    // complete in any wall clock; the bound below is a smoke
    // ceiling, not a performance claim.
    println!(
        "evil (a+)+b: steps 2500={} 5000={} 10000={} ({} per scalar), ok 10000={} steps, wall {:?}",
        fails[0].steps,
        fails[1].steps,
        fails[2].steps,
        fails[2].steps / fails[2].n,
        ok.steps,
        elapsed
    );
    assert!(
        elapsed < Duration::from_secs(120),
        "evil probe: the 10k run took {elapsed:?}; expected seconds at most"
    );
}

// ----------------------------------------------------------------
// 5. Unicode at the documented boundary: matching is over scalar
//    values (never bytes), and the honest NOT-done list is pinned:
//    no canonical normalization (precomposed and decomposed
//    spellings of one grapheme are different inputs), no Unicode
//    case data (the case family is ASCII-only), `\w` is ASCII.
// ----------------------------------------------------------------

#[test]
fn unicode_scalars_flow_through_matching() {
    // Multi-byte subjects, built from bytes: precomposed e-acute,
    // decomposed e + combining acute, a Japanese run, and a coffee
    // cup. Expected texts in the program use the lexer's \u{...}
    // escapes so the source stays ASCII.
    let precomposed = string_lit("\u{e9}");
    let decomposed = string_lit("e\u{301}");
    let cafe_cup = string_lit("caf\u{e9}\u{2615}");
    let jp = string_lit("\u{65e5}\u{672c}\u{8a9e}");
    let jp_pair = string_lit("\u{65e5}\u{672c}");
    let accented = string_lit("x\u{e9}\u{fc}y");
    let cafe = string_lit("caf\u{e9}");
    let cafe_upper = string_lit("CAF\u{e9}");

    let checks: &[&str] = &[
        "u01", "u02", "u03", "u04", "u05", "u06", "u07", "u08", "u09", "u10", "u11",
    ];
    let defs = common::cinch_corpus::source("regex", "unicode_scalars_flow_through_matching")
    .replace("@CAFE_CUP@", &cafe_cup)
    .replace("@JP@", &jp)
    .replace("@JP_PAIR@", &jp_pair)
    .replace("@ACCENTED@", &accented)
    .replace("@PRECOMPOSED@", &precomposed)
    .replace("@DECOMPOSED@", &decomposed)
    .replace("@CAFE_UPPER@", &cafe_upper)
    .replace("@CAFE@", &cafe);
    let src = format!(
        "  import text/regex\n  import text/scan\n  import data/string hiding (string-join)\n  import data/nat\n  import data/option\n  import data/list\n  import data/bytes\n\n{BYTE_HELPERS}\n{LANGUAGE_HELPERS}{defs}\n  main: Int\n  main = {}\n",
        chain(checks)
    , BYTE_HELPERS = byte_helpers_src(), LANGUAGE_HELPERS = language_helpers_src());
    expect_exit("unicode-scope", &src, 0);
}

// ----------------------------------------------------------------
// 6. SIMD nibble-LUT byte/string search and zero-copy regex
//    prefilter / anchor / boundary regression checks.
// ----------------------------------------------------------------

#[test]
fn simd_nibble_lut_and_regex_prefilter_edge_cases() {
    let euro_subj = string_lit("abc \u{20ac}\u{20ac} xyz");
    let cafe_prefix = string_lit(&format!("{}caf\u{e9} 99!", ".".repeat(68)));
    let cafe_lit = string_lit("caf\u{e9}");
    let filler_70 = "a".repeat(70);
    let rep_a1 = string_lit(&"a1,".repeat(500));

    let checks: &[&str] = &[
        "p01", "p02", "p03", "p04", "p05", "p06", "p07", "p08",
        "p09", "p10", "p11", "p12", "p13", "p14", "p15", "p16",
    ];
    let defs = common::cinch_corpus::source("regex", "simd_nibble_lut_and_regex_prefilter_edge_cases")
    .replace("@CAFE_PREFIX@", &cafe_prefix)
    .replace("@CAFE_LIT@", &cafe_lit)
    .replace("@EURO_SUBJ@", &euro_subj)
    .replace("@FILLER70@", &filler_70)
    .replace("@REP_A1@", &rep_a1);

    let src = format!(
        "  import text/regex\n  import text/scan\n  import data/string hiding (string-join)\n  import data/bytes/search\n  import data/nat\n  import data/option\n  import data/list\n  import data/bytes\n  import data/machine\n\n{BYTE_HELPERS}\n{LANGUAGE_HELPERS}{defs}\n  main: Int\n  main = {}\n",
        chain(checks)
    , BYTE_HELPERS = byte_helpers_src(), LANGUAGE_HELPERS = language_helpers_src());
    expect_exit("simd-nibble-and-regex-prefilter", &src, 0);
}
