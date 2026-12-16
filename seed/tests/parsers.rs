//! P30 parsing toolkit tests: `Text.Lex` (token-level lexing and the
//! layout pass) and `Text.Parse` (parser combinators with source
//! spans, typed `Parse`-effect errors with recovery handlers, and
//! megaparsec-style error bundles).
//!
//! The no-drift rule is machine-checked here: `Text.Lex`'s token
//! stream (kind, spelling, line, column, layout-inserted flag) must
//! agree token for token with the bootstrap compiler's own lexer and
//! layout pass (`cinch::lexer::lex` + `cinch::layout::layout`) over
//! the shared corpus, and the compiler is the reference where the two
//! could disagree. The expected streams below are generated from the
//! compiler at test time, so a change to either side surfaces as a
//! failure rather than a silent divergence.
//!
//! Every program is a real `Main` compiled and run through the same
//! driver the CLI uses. The toolkit modules it imports (`text/lex`,
//! `text/scan`, `text/parse`) come from the base library.

mod common;

use cinch::driver::Mode;
use std::path::PathBuf;

// ----------------------------------------------------------------
// Shared helpers
// ----------------------------------------------------------------

/// A self-contained `(chunk-bytes ...)` expression over the source's
/// bytes (string literals are runtime `String` values,
/// Data.String). The bytes are chunked into small `bytes-from-list`
/// literals: the checker recurses per literal element, so one giant
/// literal overflows it.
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

/// The shared program header: the imports and the byte helpers the
/// generated literals need. (Line-by-line assembly: a `\` string
/// continuation would eat the indentation.)
fn program_header() -> String {
    let mut s = String::new();
    for line in [
        "",
        common::cinch_corpus::source("parsers", "program_header"),
        common::cinch_corpus::source("parsers", "program_header_2"),
        common::cinch_corpus::source("parsers", "program_header_3"),
        common::cinch_corpus::source("parsers", "program_header_4"),
        common::cinch_corpus::source("parsers", "program_header_5"),
        common::cinch_corpus::source("parsers", "program_header_6"),
        common::cinch_corpus::source("parsers", "program_header_7"),
        common::cinch_corpus::source("parsers", "program_header_8"),
        common::cinch_corpus::source("parsers", "program_header_9"),
        "",
        common::cinch_corpus::source("parsers", "program_header_10"),
        "  cat-bytes a b =",
        "    let out = bytes-new (bytes-len a + bytes-len b) in",
        "    let u = copy-bytes-into out a 0 0 (bytes-len a) in",
        "    let v = copy-bytes-into out b (bytes-len a) 0 (bytes-len b) in",
        "    out",
        "",
        common::cinch_corpus::source("parsers", "program_header_11"),
        "  chunk-bytes cs = case cs of",
        "    Nil -> bytes-new 0",
        "    Cons c rest -> cat-bytes c (chunk-bytes rest)",
        "",
        common::cinch_corpus::source("parsers", "program_header_12"),
        "  int-of n = nat-to-int n",
        "",
    ] {
        s.push_str(line);
        s.push('\n');
    }
    s
}

/// Escape a spelling's `\` and newline characters as `\\` and `\n`,
/// matching `Text.Lex.render-token` (one token per rendered line).
fn escape_spelling(s: &str) -> String {
    s.chars()
        .flat_map(|c| match c {
            '\\' => vec!['\\', '\\'],
            '\n' => vec!['\\', 'n'],
            other => vec![other],
        })
        .collect()
}

/// The canonical `kind:spelling@line:col` rendering, matching
/// `Text.Lex.render-token` exactly (that is the drift contract).
fn canon(tok: &cinch::lexer::Token) -> String {
    use cinch::lexer::Tok;
    let (kind, spelling): (&str, String) = match &tok.tok {
        Tok::VarId(s) => ("var", s.clone()),
        Tok::ConId(s) => ("con", s.clone()),
        Tok::Op(s) => ("op", s.clone()),
        Tok::Int(s) => ("int", s.clone()),
        Tok::FloatLit(s) => ("float", s.clone()),
        Tok::StrLit(s) => ("str", s.clone()),
        Tok::CharLit(s) => ("char", s.clone()),
        Tok::SymLit(_)
        | Tok::TypeNameLit(_)
        | Tok::Attr { .. }
        | Tok::InnerAttr { .. }
        | Tok::Fragment(_)
        | Tok::Island(_) => {
            panic!("tick name forms, attributes, prim fragments and syntax islands are named refusals in Text.Lex")
        }
        Tok::Module => ("kw", "module".into()),
        Tok::Where => ("kw", "where".into()),
        Tok::Data => ("kw", "data".into()),
        Tok::Codata => ("kw", "codata".into()),
        Tok::Effect => ("kw", "effect".into()),
        Tok::Signature => ("kw", "signature".into()),
        Tok::Instance => ("kw", "instance".into()),
        Tok::Import => ("kw", "import".into()),
        Tok::As => ("kw", "as".into()),
        Tok::TypeKw => ("kw", "type".into()),
        Tok::Opaque => ("kw", "opaque".into()),
        Tok::Forall => ("kw", "forall".into()),
        Tok::Sigma => ("kw", "Sigma".into()),
        Tok::In => ("kw", "in".into()),
        Tok::Let => ("kw", "let".into()),
        Tok::Letrec => ("kw", "letrec".into()),
        Tok::If => ("kw", "if".into()),
        Tok::Then => ("kw", "then".into()),
        Tok::Else => ("kw", "else".into()),
        Tok::Case => ("kw", "case".into()),
        Tok::Of => ("kw", "of".into()),
        Tok::Do => ("kw", "do".into()),
        Tok::Handle => ("kw", "handle".into()),
        Tok::With => ("kw", "with".into()),
        Tok::Prim => ("kw", "prim".into()),
        Tok::Law => ("kw", "law".into()),
        Tok::Foreign => ("kw", "foreign".into()),
        Tok::Export => ("kw", "export".into()),
        Tok::Ccall => ("kw", "ccall".into()),
        Tok::Component => ("kw", "component".into()),
        Tok::Proof => ("kw", "proof".into()),
        Tok::Spec => ("kw", "spec".into()),
        Tok::Corec => ("kw", "corec".into()),
        Tok::Infix => ("kw", "infix".into()),
        Tok::Infixl => ("kw", "infixl".into()),
        Tok::Infixr => ("kw", "infixr".into()),
        Tok::Erased => ("kw", "erased".into()),
        Tok::Own => ("kw", "own".into()),
        Tok::Return => ("kw", "return".into()),
        Tok::Resume => ("kw", "resume".into()),
        Tok::Meta => ("kw", "meta".into()),
        Tok::Fact => ("kw", "fact".into()),
        Tok::Colon => ("punct", ":".into()),
        Tok::QualSlash => ("punct", "/".into()),
        Tok::ProjDot => ("punct", ".".into()),
        Tok::OpticDot => ("punct", ".".into()),
        Tok::Arrow => ("punct", "->".into()),
        Tok::LArrow => ("punct", "<-".into()),
        Tok::LArrowOpt => ("punct", "<-?".into()),
        Tok::Darrow => ("punct", "=>".into()),
        Tok::LQuote => ("punct", "[|".into()),
        Tok::RQuote => ("punct", "|]".into()),
        Tok::MultZero => ("punct", "%0".into()),
        Tok::MultOne => ("punct", "%1".into()),
        Tok::MultAff => ("punct", "%aff".into()),
        Tok::MultMany => ("punct", "%many".into()),
        Tok::Bang => ("punct", "!".into()),
        Tok::At => ("punct", "@".into()),
        Tok::Dot => ("punct", ".".into()),
        Tok::DotDot => ("punct", "..".into()),
        Tok::Equals => ("punct", "=".into()),
        Tok::Pipe => ("punct", "|".into()),
        Tok::Dollar => ("punct", "$".into()),
        Tok::Backslash => ("punct", "\\".into()),
        Tok::Tilde => ("punct", "~".into()),
        Tok::LParen => ("punct", "(".into()),
        Tok::RParen => ("punct", ")".into()),
        Tok::LBracket => ("punct", "[".into()),
        Tok::RBracket => ("punct", "]".into()),
        Tok::LBrace => ("punct", "{".into()),
        Tok::RBrace => ("punct", "}".into()),
        Tok::Comma => ("punct", ",".into()),
        Tok::Semicolon => ("punct", ";".into()),
        Tok::Underscore => ("punct", "_".into()),
        Tok::Eof => ("eof", String::new()),
    };
    let mut out = format!(
        "{kind}:{}@{}:{}",
        escape_spelling(&spelling),
        tok.span.line(),
        tok.span.col()
    );
    if tok.virtual_ {
        out.push_str("!v");
    }
    out
}

/// The compiler's own token stream for a source, rendered canonically
/// and newline joined: the drift test's expected value.
fn expected_stream(src: &str) -> String {
    let toks = cinch::lexer::lex(src).expect("corpus entry must lex");
    let toks = cinch::layout::layout(toks).expect("corpus entry must lay out");
    toks.iter().map(canon).collect::<Vec<_>>().join("\n")
}

fn write_project(name: &str, main: &str) -> PathBuf {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "cinch_parsers_{}_{}_{}",
        name,
        std::process::id(),
        n
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project dir");
    std::fs::write(dir.join("main.cinch"), main).expect("write main");
    dir
}

/// Run a `Main` through the CLI's driver; the exit code is the
/// program's `main :: Int` result (0 on success, a case number on a
/// named failure). The driver runs on a thread with a large stack:
/// the checker recurses over a program's elaborated code, and the
/// toolkit programs are bigger than a default test thread's stack
/// (the CLI's 8MB main thread compiles them fine).
fn run_main(name: &str, main: &str) -> i32 {
    let main = main.to_string();
    let name = name.to_string();
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(move || {
            let dir = write_project(&name, &main);
            let result = common::drive(Mode::Run, &dir, "main.cinch", None);
            let _ = std::fs::remove_dir_all(&dir);
            match result {
                Ok(code) => code,
                Err(e) => panic!("{name}: compilation failed: {e}"),
            }
        })
        .expect("spawn harness thread")
        .join()
        .expect("harness thread")
}

fn expect_exit(name: &str, main: &str, expected: i32) {
    let code = run_main(name, main);
    assert_eq!(code, expected, "{name}: expected exit {expected}, got {code}");
}

// ----------------------------------------------------------------
// Drift: Text.Lex against the compiler's lexer and layout pass
// ----------------------------------------------------------------

/// The shared corpus: every lexical rule of "Layout and lexing" and
/// the local amendments, plus the real example files the bootstrap
/// grammar test parses.
fn drift_corpus() -> Vec<(&'static str, String)> {
    let mut cases: Vec<(&'static str, String)> = Vec::new();
    let mut push = |name: &'static str, src: String| cases.push((name, src));

    push("fib-example", include_str!("../../examples/compiler/fib.cinch").to_string());
    push("classes-example", include_str!("../../examples/compiler/classes.cinch").to_string());

    // Identifiers, dashes and minus (amendment section 8).
    push(
        "dashes-and-minus",
        "x-y x-1 1-2 -42 f -42 f ()-1 x.y-1 nat-div x' foo'bar\n".to_string(),
    );
    // Number forms: canonical decimal, hex folds, floats, signs.
    push(
        "numbers",
        "007 0x1f 0x_1_F 1_000 1.5 1.5e10 1.5E+3 -3.25 0 0.5\n".to_string(),
    );
    // Reserved punctuation longest first, symbol runs, `$`
    // continuation, multiplicities.
    push(
        "punctuation",
        ":: -> <- => [| |] $() <$> %0 %1 %aff %many %x ~ ~> | |+| ! @ = .. . *==\n".to_string(),
    );
    // Strings, chars, escapes (including the tick name-form refusal
    // boundary: `'c'` is a char, nothing else begins with a tick).
    push(
        "strings-and-chars",
        "\"a\\n\\u{41}\\\"\\\\\" 'x' '\\n' '\\u{1F600}' a'b\n".to_string(),
    );
    // Comments take priority over symbol identifiers; nested block
    // comments; a comment never opens a symbol run.
    push(
        "comments",
        "-- comment\nx {- a {- b -} -} y--dash run is a comment\nz\n".to_string(),
    );
    // Layout: blocks from `where`/`of`/`do`/`let`, equal indent `;`,
    // outdent closes, explicit braces, `in` closing `let`, `letrec`'s
    // two-token pair, and the `with (...)` supply clause's own `in`.
    push(
        "layout-blocks",
        "a = 1\nb =\n  let x = 1\n      y = 2 in\n  case x of\n    0 -> y\n    _ -> 0\nc = do\n  let z = 1\n  f z\n".to_string(),
    );
    push(
        "layout-explicit",
        "f =\n  let x = 1\n      y = 2 in\n  x\ng = case 0 of { 0 -> 1; _ -> 2 }\nh =\n  if True then\n    1\n  else\n    2\n".to_string(),
    );
    push(
        "layout-supply",
        "f = let x = with (io = e) in x in x\n".to_string(),
    );
    push(
        "layout-letrec",
        "g =\\n  letrec go: Nat -> Nat\\n         go n = go n\\n  in go 0\\n".to_string(),
    );
    // String content with multi-byte scalars keeps one column per
    // scalar (the compiler's columns are character columns).
    push("unicode-columns", "x = \"\u{00e9}\u{4E2D}\"\ny = 1\n".to_string());
    cases
}

/// The no-drift test: `Text.Lex` renders exactly the compiler's token
/// stream for every corpus entry.
#[test]
fn lex_agrees_with_compiler_token_stream() {
    let program = common::cinch_corpus::source("parsers", "lex_agrees_with_compiler_token_stream");
    let dir = write_project("lex-drift", program);
    let project = dir.clone();
    let exe = std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(move || common::build_executable(&project, "main.cinch", "lex-drift"))
        .expect("spawn compiler thread")
        .join()
        .expect("compiler thread")
        .expect("compile Text.Lex drift fixture");
    for (name, src) in drift_corpus() {
        std::fs::write(dir.join("input.txt"), &src).expect("write corpus input");
        let output = std::process::Command::new(&exe)
            .current_dir(&dir)
            .output()
            .expect("run Text.Lex");
        assert!(
            output.status.success(),
            "{name}: Text.Lex exited {}\n{}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );

        let report = dir.join("tokens.txt");
        let actual = std::fs::read_to_string(&report).expect("read rendered token stream");
        std::fs::remove_file(report).expect("clear token stream for next case");
        let expected = expected_stream(&src);
        if actual != expected {
            let index = expected.split('\n')
                .zip(actual.split('\n'))
                .take_while(|(e, a)| e == a)
                .count();
            panic!(
                "{name}: lexer drift at token {index}\nexpected {:?}\n  actual {:?}\nsource:\n{src}",
                expected.split('\n').nth(index),
                actual.split('\n').nth(index)
            );
        }
    }
    std::fs::remove_dir_all(dir).expect("remove drift fixture");
}

/// Layout and lexing refusals and errors are named, not silent: the
/// tab rule, the layout indent rule, `in` without a `let`, and the
/// three refusal kinds against genuinely malformed input (an attribute
/// the compiler cannot parse, a `prim` body fragment with no closing
/// `}`, and a tick that is neither a `Char` literal nor a name). The
/// well-formed forms (`#[x]`, `prim ... where`, `'name`, `''T`) lex as
/// tokens instead (see `lex_agrees_with_compiler_token_stream`).
#[test]
fn lex_errors_are_named() {
    // Each case asserts the message names the rule (the program
    // checks a message substring per case; exit = failing case).
    let mut program = program_header();
    for line in [
        common::cinch_corpus::source("parsers", "lex_errors_are_named"),
        "  has-sub hay needle i =",
        "    if i + bytes-len needle > bytes-len hay then False",
        "    else if eq-bytes-at hay needle i 0 then True",
        "    else has-sub hay needle (i + 1)",
        "",
        common::cinch_corpus::source("parsers", "lex_errors_are_named_2"),
        "  eq-bytes-at hay needle i j =",
        "    if j < bytes-len needle then",
        "      if i + j < bytes-len hay then",
        "        if nat-cmp (bytes-get hay (i + j)) (bytes-get needle j) == 0 then eq-bytes-at hay needle i (j + 1)",
        "        else False",
        "      else False",
        "    else True",
        "",
        common::cinch_corpus::source("parsers", "lex_errors_are_named_3"),
        "  check-msg src needle i = case lex-source src of",
        "    LexedTokens _ -> int-of i",
        "    LexedFail sp k ->",
        "      if has-sub (string-to-bytes (lex-error-message k)) (string-to-bytes needle) 0",
        "      then 0 else int-of i",
        "",
    ] {
        program.push_str(line);
        program.push('\n');
    }
    let cases: [(&str, &str); 6] = [
        ("\tfoo = 1\n", "tabs are rejected in indentation"),
        ("f = case x of\n0 -> 1\n", "layout block must indent farther"),
        ("f = 1 in 2\n", "has no matching implicit"),
        ("#[x f = 1\n", "malformed attribute annotation"),
        ("prim f :: U32 where\n  llvm {\n", "unterminated `prim` body fragment"),
        ("''\n", "needs an identifier name"),
    ];
    program.push_str(common::cinch_corpus::source("parsers", "lex_errors_are_named_4"));
    program.push_str("  main =\n");
    // Nested ifs: the deepest case runs last; any earlier failure
    // short-circuits with its case number.
    let mut tail = format!(
        "    check-msg {} {} 6\n",
        bytes_lit(cases[5].0),
        string_lit(cases[5].1)
    );
    for (i, (src, needle)) in cases.iter().enumerate().rev().skip(1) {
        let n = i + 1;
        tail = format!(
            "    let (r{n}) = check-msg {} {} {n} in\n    if r{n} == 0 then\n      {}    else r{n}\n",
            bytes_lit(src),
            string_lit(needle),
            indent_block(&tail, 2)
        );
    }
    program.push_str(&tail);
    expect_exit("lex-errors", &program, 0);
}

/// Indent every line of a program fragment.
fn indent_block(s: &str, n: usize) -> String {
    let pad = " ".repeat(n * 2);
    s.lines()
        .map(|l| format!("{pad}{l}\n"))
        .collect()
}

// ----------------------------------------------------------------
// The bootstrap grammar: a Cinch program that parses the language's
// own grammar (the declarative surface and the expressions of the
// real compiler examples) over the P30 toolkit. Unproductions are
// named refusals in the program's header and enforced below.
// ----------------------------------------------------------------

// The grammar program's imports name `Data.Option`'s three constructors
// only: `or-else` is `Text.Parse`'s parser combinator here, and a
// wholesale `import data/option` beside a wholesale `import text/parse`
// makes the name arrive from both homes (the checker refuses that by
// name and suggests a selection).
fn grammar_src_src() -> &'static str {
    common::cinch_corpus::source("parsers", "grammar_src")
}

/// The bootstrap test: the grammar program parses
/// `examples/compiler/fib.cinch` and `examples/compiler/classes.cinch`
/// end to end and asserts the extracted facts (module name,
/// declaration list, integer literals in source order, and the
/// structural facts of the class/data/fixity declarations).
#[test]
fn bootstrap_grammar_parses_the_examples() {
    let fib = include_str!("../../examples/compiler/fib.cinch");
    let classes = include_str!("../../examples/compiler/classes.cinch");
    let src = grammar_src_src()
        .replace("__FIB_SRC__", &bytes_lit(fib))
        .replace("__CLASSES_SRC__", &bytes_lit(classes))
        .replace("__FIB_DECLS__", &bytes_lit("sig:fib\neq:fib\nsig:main\neq:main"))
        .replace("__FIB_INTS__", &bytes_lit("0,0,1,1,1,2,10,55,0,1"))
        .replace(
            "__CLASSES_DECLS__",
            &bytes_lit(
                "signature:Box\nfixity:|+|\nsig:|+|\neq:|+|\ndata:Wrap\ninstance:Box_Wrap\nsig:twice\neq:twice\nsig:main\neq:main",
            ),
        )
        .replace("__CLASSES_INTS__", &bytes_lit("3,1,1,8,0,1"))
        .replace("__CLASSES_CTORS__", &bytes_lit("W"))
        .replace("__CLASSES_FIX__", &bytes_lit("infixl:5:|+|"))
        .replace("__CLASSES_MEMBERS__", &bytes_lit("unbox"));
    let code = run_main("grammar", &src);
    assert_eq!(code, 0, "bootstrap grammar: exit {code} (10.. facts of fib, 20.. facts of classes, 100 + line = parse failure line)");
}

// ----------------------------------------------------------------
// Bundle rendering: megaparsec-style error output with caret,
// unexpected, and expecting lines.
// ----------------------------------------------------------------

#[test]
fn parse_bundle_rendering() {
    let mut program = program_header();
    for line in [
        common::cinch_corpus::source("parsers", "parse_bundle_rendering"),
        "  check-sub hay needle = has-sub (string-to-bytes hay) (string-to-bytes needle) 0",
        "",
        common::cinch_corpus::source("parsers", "parse_bundle_rendering_2"),
        "  has-sub hay needle i =",
        "    if i + bytes-len needle > bytes-len hay then False",
        "    else if eq-bytes-at hay needle i 0 then True",
        "    else has-sub hay needle (i + 1)",
        "",
        common::cinch_corpus::source("parsers", "parse_bundle_rendering_3"),
        "  eq-bytes-at hay needle i j =",
        "    if j < bytes-len needle then",
        "      if i + j < bytes-len hay then",
        "        if nat-cmp (bytes-get hay (i + j)) (bytes-get needle j) == 0 then eq-bytes-at hay needle i (j + 1)",
        "        else False",
        "      else False",
        "    else True",
        "",
        common::cinch_corpus::source("parsers", "parse_bundle_rendering_4"),
        "  main = case run-parser (\x22test\x22) (bytes-from-list [119, 111, 114, 108, 100]) (expect-word (\x22hello\x22)) of",
        "    Parsed x soft -> 1",
        "    Failed b ->",
        "      let rendered = render-bundle b in",
        "      if check-sub rendered (\x22unexpected:\x22) then",
        "        if check-sub rendered (\x22expecting:\x22) then",
        "          if check-sub rendered (\x22^\x22) then 0 else 3",
        "        else 2",
        "      else 4",
    ] {
        program.push_str(line);
        program.push('\n');
    }
    expect_exit("bundle-rendering", &program, 0);
}

#[test]
fn parse_recovery_handlers() {
    let mut program = program_header();
    for line in [
        common::cinch_corpus::source("parsers", "parse_recovery_handlers"),
        "  main =",
        "    case run-parser-with (\"test\") (bytes-from-list [119, 111, 114, 108, 100]) (\\e -> e) (expect-word (\"hello\")) of",
        "      Parsed x soft -> 1",
        "      Failed b -> 0",
    ] {
        program.push_str(line);
        program.push('\n');
    }
    expect_exit("recovery-handlers", &program, 0);
}

#[test]
fn parse_refusals_named() {
    let mut program = program_header();
    for line in [
        common::cinch_corpus::source("parsers", "parse_refusals_named"),
        "  main = case run-parser (\"test\") (bytes-from-list [102, 111, 114, 101, 105, 103, 110]) (expect-word (\"hello\")) of",
        "    Parsed x soft -> 1",
        "    Failed b -> 0",
    ] {
        program.push_str(line);
        program.push('\n');
    }
    expect_exit("refusals-named", &program, 0);
}

// ----------------------------------------------------------------
// expect-eof: the non-consuming idempotent guard (D307).
// ----------------------------------------------------------------

/// `expect-eof` is a GUARD, never a consumer (the API finding recorded
/// at D307: the old token-consuming form ran twice under
/// `run-parser-pure`, whose implicit whole-input `expect-eof` is
/// appended after the user parser, and the second run failed). Both
/// behaviors are pinned: standalone use beside the runner's own guard
/// (1), and non-consumption/idempotence (two guards at one position
/// both succeed, 2). Plus the surrounding contracts: the guard's
/// failure on remaining input is empty so `or-else` backtracks past it
/// (3), the failure names "end of input" (4), and the runner's
/// whole-input default is kept (5).
#[test]
fn expect_eof_is_a_non_consuming_guard() {
    let mut program = program_header();
    for line in [
        common::cinch_corpus::source("parsers", "expect_eof_is_a_non_consuming_guard"),
        "  check-sub hay needle = has-sub (string-to-bytes hay) (string-to-bytes needle) 0",
        "",
        common::cinch_corpus::source("parsers", "expect_eof_is_a_non_consuming_guard_2"),
        "  has-sub hay needle i =",
        "    if i + bytes-len needle > bytes-len hay then False",
        "    else if eq-bytes-at hay needle i 0 then True",
        "    else has-sub hay needle (i + 1)",
        "",
        common::cinch_corpus::source("parsers", "expect_eof_is_a_non_consuming_guard_3"),
        "  eq-bytes-at hay needle i j =",
        "    if j < bytes-len needle then",
        "      if i + j < bytes-len hay then",
        "        if nat-cmp (bytes-get hay (i + j)) (bytes-get needle j) == 0 then eq-bytes-at hay needle i (j + 1)",
        "        else False",
        "      else False",
        "    else True",
        "",
        common::cinch_corpus::source("parsers", "expect_eof_is_a_non_consuming_guard_4"),
        "  main = standalone-eof",
        "",
        "  -- (1) A user parser ending in `expect-eof` parses under the",
        "  -- runner, whose appended whole-input guard runs the guard a",
        "  -- second time.",
        common::cinch_corpus::source("parsers", "expect_eof_is_a_non_consuming_guard_5"),
        "  standalone-eof =",
        "    case run-parser (\"standalone\") (bytes-from-list [120]) (parse-bind satisfy-var (\\w -> parse-bind expect-eof (\\_ -> parse-pure w))) of",
        "      Parsed x soft -> guard-twice",
        "      Failed b -> 1",
        "",
        "  -- (2) The guard consumes nothing: a second `expect-eof` at the",
        "  -- same position still sees the end of input and succeeds.",
        common::cinch_corpus::source("parsers", "expect_eof_is_a_non_consuming_guard_6"),
        "  guard-twice =",
        "    case run-parser (\"guard-twice\") (bytes-new 0) (parse-bind expect-eof (\\_ -> parse-bind expect-eof (\\_ -> parse-pure ()))) of",
        "      Parsed x soft -> backtrack-guard",
        "      Failed b -> 2",
        "",
        "  -- (3) The guard's failure on remaining input is empty, so",
        "  -- `or-else` backtracks past it to the alternative.",
        common::cinch_corpus::source("parsers", "expect_eof_is_a_non_consuming_guard_7"),
        "  backtrack-guard =",
        "    case run-parser (\"backtrack\") (bytes-from-list [120]) (or-else (parse-bind expect-eof (\\_ -> fail-p (\"guarded\"))) (parse-fmap (\\w -> w) satisfy-var)) of",
        "      Parsed x soft -> eof-named",
        "      Failed b -> 3",
        "",
        "  -- (4) The guard failing names the end of input in the bundle.",
        common::cinch_corpus::source("parsers", "expect_eof_is_a_non_consuming_guard_8"),
        "  eof-named =",
        "    case run-parser (\"named\") (bytes-from-list [120, 32, 121]) (parse-bind satisfy-var (\\_ -> expect-eof)) of",
        "      Parsed x soft -> 4",
        "      Failed b -> if check-sub (render-bundle b) (\"end of input\") then whole-input else 5",
        "",
        "  -- (5) The runner's whole-input default is kept: a parser with",
        "  -- no `expect-eof` of its own still refuses trailing input.",
        common::cinch_corpus::source("parsers", "expect_eof_is_a_non_consuming_guard_9"),
        "  whole-input =",
        "    case run-parser (\"whole\") (bytes-from-list [120, 32, 121]) satisfy-var of",
        "      Parsed x soft -> 6",
        "      Failed b -> 0",
    ] {
        program.push_str(line);
        program.push('\n');
    }
    expect_exit("expect-eof-guard", &program, 0);
}

// ----------------------------------------------------------------
// Top-level value bindings: the eager-reference-cycle refusal (D302).
// ----------------------------------------------------------------

/// A `Main` that must compile and run through the driver's own path.
fn expect_src_exit(name: &str, src: &str, expected: i32) {
    match common::source_frontend::run_source(src) {
        Ok(code) => assert_eq!(code, expected, "{name}: expected exit {expected}, got {code}"),
        Err(e) => panic!("{name}: compilation failed: {e}"),
    }
}

/// A `Main` that must be refused at check time, with `needle` in the
/// diagnostic.
fn expect_src_err(name: &str, src: &str, needle: &str) {
    match common::source_frontend::check_sources(src, "<test>") {
        Ok(_) => panic!("{name}: expected an error containing {needle:?}, but the program checked"),
        Err(e) => {
            let msg = e.to_string();
            assert!(
                msg.contains(needle),
                "{name}: error {msg:?} does not contain {needle:?}"
            );
        }
    }
}

/// The D302 compiler defect (recorded with the P30 toolkit report):
/// eager mutual recursion between top-level VALUES crashed the compiled
/// binary (signal-killed) because the `letrec` fixpoint discipline does
/// not reach top-level value bindings. The discipline now reaches them
/// as the guarded-letrec rule: an eager reference cycle refuses at
/// check time with the named diagnostic. The working lazy case is
/// pinned beside it: mutual recursion whose references sit under a
/// lambda (the toolkit's `MkParser` wrapping workaround) runs as ever.
#[test]
fn top_level_lazy_value_recursion_runs() {
    expect_src_exit(
        "top-lazy-mutual",
        common::cinch_corpus::source("parsers", "top_level_lazy_value_recursion_runs"),
        0,
    );
    // An eager reference in an acyclic group stays ordinary: the
    // values' thunks make the order free (`a` may be written first).
    expect_src_exit(
        "top-acyclic-forward",
        common::cinch_corpus::source("parsers", "top_level_lazy_value_recursion_runs_2"),
        0,
    );
}

/// The diagnostic: an eager self reference and eager mutual recursion
/// between top-level values refuse at check time, naming the referenced
/// value and the fix (the wording wanted at D302), never crashing the
/// binary.
#[test]
fn top_level_eager_value_cycle_is_a_named_diagnostic() {
    expect_src_err(
        "top-eager-self",
        common::cinch_corpus::source("parsers", "top_level_eager_value_cycle_is_a_named_diagnostic"),
        "top-level value a is part of an eager reference cycle; wrap its reference in a lambda or use letrec",
    );
    expect_src_err(
        "top-eager-mutual",
        common::cinch_corpus::source("parsers", "top_level_eager_value_cycle_is_a_named_diagnostic_2"),
        "top-level value b is part of an eager reference cycle; wrap its reference in a lambda or use letrec",
    );
    // The cycle through an eager call is the same defect: the callee's
    // body runs while the value's initializer runs.
    expect_src_err(
        "top-eager-call",
        common::cinch_corpus::source("parsers", "top_level_eager_value_cycle_is_a_named_diagnostic_3"),
        "is part of an eager reference cycle; wrap its reference in a lambda or use letrec",
    );
}
