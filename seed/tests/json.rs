//! P31 JSON and canonical serialization: `Text.Json` (the parser over
//! the P30 toolkit's error vocabulary, the total printer, the
//! canonical form and its SHA-256 content hash), `Text.Json`'s
//! `JsonCodec` over the A6 schema vocabulary, `Text.Args` (CLI
//! argument parsing), and the bootstrap manifest round trip: a real
//! `build/*.cinchif` through parse -> `Json` -> canonical print.
//!
//! Every program is a real `Main` compiled and run through the same
//! driver the CLI uses. The toolkit modules beside it are the checked
//! in `seed/prelude/Text/*.cinch` sources (the driver does not
//! embed them: the P30 note). Test programs import the two toolkits
//! by name selection (`import text/json (parse-json, ...)`) because
//! both export the P30 combinator vocabulary; P19's qualified import
//! syntax (`import text/json as Json`) is the other disambiguation.
//!
//! The canonical printer's byte-level claims are pinned here against
//! exact expected texts, and the content hash is pinned against an
//! independent SHA-256 computation of the canonical document.

mod common;

use std::path::{Path, PathBuf};

const LEX_SRC: &str = include_str!("../prelude/text/lex.cinch");
const SCAN_SRC: &str = include_str!("../prelude/text/scan.cinch");
const PARSE_SRC: &str = include_str!("../prelude/text/parse.cinch");
const JSON_SRC: &str = include_str!("../prelude/text/json.cinch");
const BUILDER_SRC: &str = include_str!("../prelude/text/builder.cinch");
const ARGS_SRC: &str = include_str!("../prelude/text/args.cinch");

// ----------------------------------------------------------------
// Shared harness
// ----------------------------------------------------------------

/// A self-contained project: the toolkit sources beside a `Main`.
fn write_project(name: &str, files: &[(&str, &str)]) -> PathBuf {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "cinch_json_{}_{}_{}",
        name,
        std::process::id(),
        n
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project dir");
    std::fs::write(dir.join("text/lex.cinch"), LEX_SRC).expect("write Text.Lex");
    std::fs::write(dir.join("text/scan.cinch"), SCAN_SRC).expect("write Text.Scan");
    std::fs::write(dir.join("text/parse.cinch"), PARSE_SRC).expect("write Text.Parse");
    std::fs::write(dir.join("text/json.cinch"), JSON_SRC).expect("write Text.Json");
    std::fs::write(dir.join("data/bytes/word.cinch"), include_str!("../prelude/data/bytes/word.cinch"))
        .expect("write Data.Bytes.Word");
    std::fs::write(dir.join("text/builder.cinch"), BUILDER_SRC).expect("write Text.Builder");
    std::fs::write(dir.join("text/args.cinch"), ARGS_SRC).expect("write Text.Args");
    for (name, src) in files {
        std::fs::write(dir.join(name), src).unwrap_or_else(|e| panic!("write {name}: {e}"));
    }
    dir
}

/// Compile and run a `Main`; the exit code is the program's
/// `main :: Int` result (0 on success, the failing case number on a
/// named failure).
fn run_main(name: &str, main: &str) -> i32 {
    let dir = write_project(name, &[("main.cinch", main)]);
    let code = common::run_executable(&dir, "main.cinch")
        .unwrap_or_else(|e| panic!("{name}: compilation failed: {e}"));
    let _ = std::fs::remove_dir_all(&dir);
    code
}

fn expect_exit(name: &str, main: &str, expected: i32) {
    let code = run_main(name, main);
    assert_eq!(code, expected, "{name}: expected exit {expected}, got {code}");
}

/// Compile a `Main` to an executable and return it (kept alive in its
/// project directory until `remove_dir`).
fn build_exe(name: &str, main: &str) -> (PathBuf, PathBuf) {
    let dir = write_project(name, &[("main.cinch", main)]);
    let exe = common::build_executable(&dir, "main.cinch", "program")
        .unwrap_or_else(|e| panic!("{name}: build failed: {e}"));
    (dir, exe)
}

/// Run the executable with the runtime's input source fed from
/// `input` and its output sink captured (`run_program_io`'s shape).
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

// ----------------------------------------------------------------
// Programs (the IO shape: read the document from the input source,
// write the result to the output sink)
// ----------------------------------------------------------------

/// stdin -> parse -> canonical print -> stdout; the error bundle on
/// failure (exit 1).
fn canonical_io_src() -> &'static str {
    common::cinch_corpus::source("json", "canonical_io")
}

/// stdin -> parse -> canonical-hash -> stdout (the hex digest).
fn digest_io_src() -> &'static str {
    common::cinch_corpus::source("json", "digest_io")
}

// ----------------------------------------------------------------
// The grammar end to end (stdin corpus against pinned canonical
// texts) and the error bundles
// ----------------------------------------------------------------

/// The whole RFC 8259 grammar through the executable: each input
/// parses and canonically prints to the pinned text.
#[test]
fn json_parser_covers_the_grammar_end_to_end() {
    let (dir, exe) = build_exe("grammar-main", canonical_io_src());
    // (input, expected canonical text): objects, arrays, strings with
    // every escape (including `\uXXXX` and the surrogate pair form),
    // numbers (integer, float, exponent, negative zero, bignum),
    // true/false/null, nesting, and insignificant whitespace.
    let corpus: &[(&str, &str)] = &[
        (r#"null"#, "null"),
        ("true", "true"),
        ("false", "false"),
        ("0", "0"),
        ("-0", "0"),
        ("42", "42"),
        ("-7", "-7"),
        ("-1234", "-1234"),
        ("98765432109876543210", "98765432109876543210"),
        ("1000000000000000000000000000000000001", "1000000000000000000000000000000000001"),
        ("2.5", "2.5e0"),
        ("0.5", "5e-1"),
        ("1.0", "1e0"),
        ("1E2", "1e2"),
        ("-1.5e-10", "-1.5e-10"),
        ("  \t\r\n42\n ", "42"),
        ("\"\"", "\"\""),
        (r#""hello""#, "\"hello\""),
        (r#""\"\\\/\b\f\n\r\t""#, "\"\\\"\\\\/\\b\\f\\n\\r\\t\""),
        (r#""Aé""#, "\"Aé\""),
        (r#""𝄞""#, "\"\u{1D11E}\""),
        ("\"raw é text\"", "\"raw é text\""),
        ("[]", "[]"),
        ("[ ]", "[]"),
        ("[1, 2.5, true, null]", "[1,2.5e0,true,null]"),
        ("[ 1 , [ 2 , [ 3 ] ] ]", "[1,[2,[3]]]"),
        ("{}", "{}"),
        ("{ }", "{}"),
        (r#"{"b":1,"a":2}"#, "{\"a\":2,\"b\":1}"),
        (r#"{"z":{"y":1,"x":2},"a":[true]}"#, "{\"a\":[true],\"z\":{\"x\":2,\"y\":1}}"),
        (r#"{"esc":"a\"b"}"#, "{\"esc\":\"a\\\"b\"}"),
    ];
    for (input, expected) in corpus {
        let (code, out) = run_exe(&exe, input.as_bytes());
        assert_eq!(code, 0, "{input}: parse failed: {out}");
        assert_eq!(out, *expected, "{input}: canonical rendering");
    }
    for prefix in [7, 8, 9, 15, 16, 17] {
        let input = serde_json::to_string(&format!(r#"{}\"é"#, "a".repeat(prefix))).unwrap();
        let (code, out) = run_exe(&exe, input.as_bytes());
        assert_eq!(code, 0, "{input}: parse failed: {out}");
        assert_eq!(out, input, "escape and UTF-8 after {prefix} ASCII bytes");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Malformed input reports a real bundle: the `unexpected` and
/// `expecting` lines of `render-bundle`, and the named refusals.
#[test]
fn json_parser_reports_unexpected_and_expecting() {
    let (dir, exe) = build_exe("errors-main", canonical_io_src());
    // Cases whose bundle must carry the `unexpected`/`expecting`
    // rendering (the megaparsec shape).
    let needles: &[&str] = &[
        "{",
        "[1,]",
        r#"{"a"}"#,
        r#"{"a" 1}"#,
        r#"{"a":}"#,
        "tru",
        "\"unterminated",
        "x",
        "{\"a\":1} x",
        "1.",
        "[1 2]",
        r#"{"a": tru}"#,
    ];
    for input in needles {
        let (code, out) = run_exe(&exe, input.as_bytes());
        assert_eq!(code, 1, "{input}: expected a failed parse, got {code}: {out}");
        assert!(out.contains("unexpected"), "{input}: no unexpected line in:\n{out}");
        assert!(out.contains("expecting"), "{input}: no expecting line in:\n{out}");
    }
    // The named refusals (fancy errors): each message names itself.
    let named: &[(&str, &str)] = &[
        ("01", "leading zero in a JSON number"),
        (r#"{"a": 01}"#, "leading zero in a JSON number"),
        (r#"{"a":1,"a":2}"#, "duplicate object key"),
        (r#"{"z":1,"a":2,"z":3,"a":4}"#, "duplicate object key z"),
        (r#"{"inner":{"outer":1,"other":2,"outer":3}}"#, "duplicate object key outer"),
        (r#""\udc00""#, "unpaired low surrogate in a string escape"),
        (r#""\ud834x""#, "expected"),
    ];
    for (input, needle) in named {
        let (code, out) = run_exe(&exe, input.as_bytes());
        assert_eq!(code, 1, "{input}: expected a failed parse, got {code}: {out}");
        assert!(out.contains(needle), "{input}: no {needle:?} in:\n{out}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

// ----------------------------------------------------------------
// Round trip and canonical form (the pure probes)
// ----------------------------------------------------------------

/// The round trip (the P31 acceptance): `parse . print . parse` is
/// the identity on the corpus, and the second print is byte
/// identical to the first.
fn round_trip_probe_src() -> &'static str {
    common::cinch_corpus::source("json", "round_trip_probe")
}

/// The canonical form (the P31 acceptance): sorted keys, stable
/// numbers, fixed whitespace, byte-identical repeats, the fixed-point
/// property, and the non-finite rendering.
fn canonical_probe_src() -> &'static str {
    common::cinch_corpus::source("json", "canonical_probe")
}

// ----------------------------------------------------------------
// JsonCodec: the Text.Codec round-trip law over the A6 covered set
// ----------------------------------------------------------------

/// `Text.Codec`'s law shape (`json_codec_round_trips_the_d65_set`):
/// `decode-json (encode-json x)` is `Ok x` over decision D65's
/// covered set (`I64`, `Bool`), with the named decode errors.
fn codec_probe_src() -> &'static str {
    common::cinch_corpus::source("json", "codec_probe")
}

// ----------------------------------------------------------------
// Text.Args: named errors and the render round trip
// ----------------------------------------------------------------

/// CLI argument parsing (the P31 acceptance): the argv walk, the
/// named errors for unknown and missing arguments, the `--`
/// terminator, and the `render-argv` round-trip probe.
fn args_probe_src() -> &'static str {
    common::cinch_corpus::source("json", "args_probe")
}

// ----------------------------------------------------------------
// The content hash and the bootstrap manifest round trip
// ----------------------------------------------------------------

/// The digest of a canonical document is pinned (an independent
/// SHA-256 of the canonical text) and stable across runs.
#[test]
fn canonical_hash_is_stable_and_pinned() {
    let (dir, exe) = build_exe("digest-main", digest_io_src());
    // The canonical text of this input is
    // {"a":[1,2.5e0,true,null],"b":"x"}; the digest is pinned against
    // an independent SHA-256 computation of those exact bytes.
    let input = br#"{"a":[1,2.5,true,null],"b":"x"}"#;
    let pinned = "b797e90889e23382dbcea8cc56cfca2c0cb798f15ce674a86a3e381ca085b628";
    let (code, out) = run_exe(&exe, input);
    assert_eq!(code, 0, "digest run failed: {out}");
    assert_eq!(out, pinned, "the pinned digest of the canonical document");
    let (code2, out2) = run_exe(&exe, input);
    assert_eq!(code2, 0);
    assert_eq!(out, out2, "the hash must be stable across runs");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The bootstrap milestone (P35's manifest half): a real
/// `build/*.cinchif` file round trips byte identically through parse
/// -> `Json` -> canonical print, keeps every manifest fact, and
/// hashes stably.
#[test]
fn bootstrap_manifest_round_trip_is_byte_identical() {
    // A real two-module project with data, instances and values to
    // fill the interface tables.
    let mdir = write_project(
        "manifest-src",
        &[
            (
                "Lib.cinch",
                "export Token, Tok, describe, peek\n\
                 data Token\n\
                 \x20 | Tok: I64 -> Token\n\
                 describe: Token -> I64\n\
                 describe t = case t of\n\
                 \x20 Tok n -> n\n\
                 peek: Token -> Token\n\
                 peek t = case t of\n\
                 \x20 Tok n -> Tok n\n\
                 foreign import ccall \"cinch.prim.eqI64\" primEqI64: I64 -> I64 -> Bool\n\
                 instance Eq_Token: Eq Token\n\
                 \x20 (==) a b = case a of\n\
                 \x20   Tok x -> case b of\n\
                 \x20     Tok y -> primEqI64 x y\n\
                 \x20 (/=) a b = case a of\n\
                 \x20   Tok x -> case b of\n\
                 \x20     Tok y -> not (primEqI64 x y)\n\
                 ",
            ),
            (
                "Main.cinch",
                "import Lib\n\
                 main: Int\n\
                 main = if lib/describe (lib/Tok 7) == 7 then 0 else 1\n\
                 ",
            ),
        ],
    );
    common::check(&mdir, "Main.cinch").expect("emit the manifest project's interfaces");
    let original =
        common::project_interface(&mdir, "Main.cinch", "Main").to_json().into_bytes();
    let original_text = String::from_utf8(original.clone()).expect("manifest is UTF-8");

    let (dir, exe) = build_exe("manifest-round", canonical_io_src());
    let (c1, out1) = run_exe(&exe, &original);
    assert_eq!(c1, 0, "the manifest must parse: {out1}");
    let (c2, out2) = run_exe(&exe, &original);
    assert_eq!(c2, 0);
    assert_eq!(out1, out2, "the same input must print the same bytes");

    // The round trip is byte identical: the canonical form of a real
    // manifest is a fixed point of parse then canonical print.
    let (c3, out3) = run_exe(&exe, out1.as_bytes());
    assert_eq!(c3, 0);
    assert_eq!(out3, out1, "the canonical manifest must round trip byte identically");
    // The compiler already writes the canonical form, so the Cinch
    // printer reproduces the artifact's own bytes.
    assert_eq!(out1, original_text, "the written interface is already canonical");

    // No manifest fact is lost: the interface parses back to the same
    // canonical projection on both sides.
    let before =
        cinch::interface::Iface::from_json(&original_text).expect("parse the written iface");
    let after = cinch::interface::Iface::from_json(&out1).expect("parse the canonical iface");
    assert_eq!(
        before.to_json(),
        after.to_json(),
        "canonicalization must not lose manifest facts"
    );

    // The content identity is stable across runs.
    let (ddir, dexe) = build_exe("manifest-digest", digest_io_src());
    let (d0, digest0) = run_exe(&dexe, out1.as_bytes());
    let (d1, digest1) = run_exe(&dexe, out1.as_bytes());
    assert_eq!(d0, 0);
    assert_eq!(d1, 0);
    assert_eq!(digest0, digest1, "the manifest hash must be stable across runs");
    assert_eq!(digest0.len(), 64, "a hex SHA-256 digest: {digest0}");

    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&ddir);
    let _ = std::fs::remove_dir_all(&mdir);
}

// ----------------------------------------------------------------
// The law and probe tests (pure `main :: Int` programs)
// ----------------------------------------------------------------

/// The round trip (the P31 acceptance): `parse . print . parse` is
/// the identity over the corpus, with byte-identical repeat prints.
#[test]
fn json_round_trip_parse_print_parse_is_identity() {
    expect_exit("round-trip-probe", round_trip_probe_src(), 0);
}

/// The canonical form (the P31 acceptance): sorted keys, stable
/// numbers, fixed whitespace, byte-identical repeats, and the
/// fixed-point property.
#[test]
fn canonical_form_is_sorted_stable_and_byte_identical() {
    expect_exit("canonical-probe", canonical_probe_src(), 0);
}

#[test]
fn canonical_strings_escape_every_lane_and_scalar_tail() {
    let mut values = vec![String::new(), "a".repeat(16), "a".repeat(17), "é😀".repeat(8)];
    values.extend(('\0'..='\u{7f}').map(|byte| byte.to_string()));
    for lane in 0..=17 {
        for escaped in ('\0'..='\u{1f}').chain(['"', '\\']) {
            values.push(format!(
                "{}{escaped}é😀\\\u{7f}{}",
                "a".repeat(lane),
                "z".repeat(17 - lane)
            ));
        }
    }
    let expected = serde_json::to_string(&values).expect("serialize reference strings");
    let (dir, exe) = build_exe("canonical-escape-lanes", canonical_io_src());
    let (code, actual) = run_exe(&exe, expected.as_bytes());
    assert_eq!(code, 0, "{actual}");
    assert_eq!(actual, expected);
    let _ = std::fs::remove_dir_all(&dir);
}

/// JsonCodec's round-trip law over the D65 covered set, named like
/// `Text.Codec`'s (`codec_round_trips_the_d65_set`).
#[test]
fn json_codec_round_trips_the_d65_set() {
    expect_exit("codec-round-trip", codec_probe_src(), 0);
}

/// Text.Args: named errors for unknown and missing arguments and the
/// render round trip.
#[test]
fn args_parsing_names_errors_and_round_trips() {
    expect_exit("args-probe", args_probe_src(), 0);
}

/// The canonical printer prints `200 * (argument count)` small objects,
/// so one build measures two sizes.
fn scaling_probe_src() -> &'static str {
    common::cinch_corpus::source("json", "scaling_probe")
}

/// The canonical printer's cost is linear in the document: four times
/// the objects allocate about four times the bytes (`CINCH_ALLOC_STATS`
/// counts every allocation, so the ratio is deterministic, not a timing).
/// Concatenating each piece onto the rendering of the rest, the shape
/// this printer replaced, copied the built suffix at every step and
/// showed the ratio of a quadratic, well above 10 at these sizes.
#[test]
fn canonical_printing_allocates_linearly_in_the_document() {
    let (dir, exe) = build_exe("canonical-scaling", scaling_probe_src());
    let alloc_bytes = |args: &[&str]| -> u64 {
        let out = std::process::Command::new(&exe)
            .args(args)
            .env("CINCH_ALLOC_STATS", "1")
            .env("CINCH_HEAP_LIMIT", "1G")
            .output()
            .unwrap_or_else(|e| panic!("spawn {}: {e}", exe.display()));
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        let stderr = String::from_utf8_lossy(&out.stderr);
        let line = stderr
            .lines()
            .find(|l| l.starts_with("cinch-alloc:"))
            .unwrap_or_else(|| panic!("no cinch-alloc line: {stderr}"));
        line.split_whitespace()
            .find_map(|w| w.strip_prefix("bytes="))
            .and_then(|v| v.parse().ok())
            .unwrap_or_else(|| panic!("no bytes= in {line:?}"))
    };
    let small = alloc_bytes(&["x"]);
    let large = alloc_bytes(&["x", "x", "x", "x"]);
    let ratio = large as f64 / small as f64;
    assert!(
        ratio < 6.0,
        "4x the objects allocated {ratio:.2}x the bytes ({small} -> {large}); linear is about 4"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
