
//! Rung 1 of the bootstrap ladder: `Cinch.Parse` reads the language's
//! own surface grammar into the shared contract tree.
//!
//! The Cinch program this test runs is
//! `compiler/programs/Run.Parse.cinch` (shipped as the entry, with
//! `__DIR__` substituted for the project directory), beside
//! `compiler/Cinch.Parse.cinch` and the toolkit. It parses the two
//! hand-checked examples and the whole prelude corpus and writes
//! `report.txt`; the test reads that back. The evidence pinned here:
//!
//!   * `examples/compiler/fib.cinch` and `classes.cinch` parse with ZERO
//!     unmodeled nodes, and their declaration names, constructor names
//!     and fixity facts are the hand-listed ones;
//!   * every corpus module (the 59 of
//!     `seed/prelude/cinch-base.cinchpkg` plus `examples/source/*.cinch`)
//!     is fed through the parser in its OWN process (one module's
//!     allocation per process, while the runtime frees nothing), and its
//!     unmodeled count matches the measured table;
//!   * the agreement relation against the compiler's own parser: for each
//!     corpus module the compiler parses, every declaration name the
//!     compiler finds is also found by `Cinch.Parse`, unless the
//!     module has an unmodeled node to account for the miss. A missing
//!     name with no unmodeled node is the silent drop this catches.
//!
//! What is still unmodeled (named, so the boundary is honest): the `when`
//! clauses of a conditional import (`Prim.Sys` selects its backend that
//! way, one unmodeled node per conditional import), and any form only
//! `examples/source` (the surface proposals, "not compiled") uses.
//! `EXPECTED_UNMODELED` is the measured residual per module.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

const AST_SRC: &str = include_str!("../../compiler/Cinch.Ast.cinch");
const REPORT_SRC: &str = include_str!("../../compiler/Cinch.Report.cinch");
const PARSE_SRC: &str = include_str!("../../compiler/Cinch.Parse.cinch");
const RUN: &str = include_str!("../../compiler/programs/Run.Parse.cinch");
const FIB: &str = include_str!("../../examples/compiler/fib.cinch");
const CLASSES: &str = include_str!("../../examples/compiler/classes.cinch");

/// Coverage is a number: each corpus module's unmodeled-node count, measured
/// module by module. A regression fails here, and so does an improvement, on
/// purpose: the table is the record of what the parser covers, and the
/// failure message prints the whole measured table to replace this one.
const EXPECTED_UNMODELED: &[(&str, usize)] = &[
    ("Cinch.Ad", 0),
    ("Cinch.Ast", 0),
    ("Cinch.Borrow", 0),
    ("Cinch.Builtin", 0),
    ("Cinch.BenchRunner", 0),
    ("Cinch.BodyContract", 0),
    ("Cinch.BodyScope", 0),
    ("Cinch.Check", 0),
    ("Cinch.Contracts", 0),
    ("Cinch.Core", 0),
    ("Cinch.CoreBody", 0),
    ("Cinch.Dictionary", 0),
    ("Cinch.Document", 0),
    ("Cinch.Eager", 0),
    ("Cinch.Driver", 0),
    ("Cinch.Eval", 0),
    ("Cinch.Expand", 0),
    ("Cinch.Export", 0),
    ("Cinch.ExportNominal", 0),
    ("Cinch.ExportType", 0),
    ("Cinch.Foreign", 0),
    ("Cinch.Incremental", 0),
    ("Cinch.Index", 0),
    ("Cinch.Infer", 0),
    ("Cinch.Inputs", 0),
    ("Cinch.Instance", 0),
    ("Cinch.Global", 0),
    ("Cinch.Guarded", 0),
    ("Cinch.Kinds", 0),
    ("Cinch.Layout", 0),
    ("Cinch.Typing", 0),
    ("Cinch.Target", 0),
    ("Cinch.TargetLiterals", 0),
    ("Cinch.Usage", 0),
    ("Cinch.ValueRules", 0),
    ("Cinch.Interface", 0),
    ("Cinch.Ir", 0),
    ("Cinch.Load", 0),
    ("Cinch.Logical", 0),
    ("Cinch.Lsp", 0),
    ("Cinch.Manifest", 0),
    ("Cinch.Nominal", 0),
    ("Cinch.Object", 0),
    ("Cinch.Ownership", 0),
    ("Cinch.Package", 0),
    ("Cinch.PackageHash", 0),
    ("Cinch.PackageWrite", 0),
    ("Cinch.PackedBody", 0),
    ("Cinch.Parallel", 0),
    ("Cinch.Parse", 0),
    ("Cinch.PartialEval", 0),
    ("Cinch.Pipeline", 0),
    ("Cinch.PrimVerify", 0),
    ("Cinch.Promote", 0),
    ("Cinch.Proof", 0),
    ("Cinch.ProofGoals", 0),
    ("Cinch.Report", 0),
    ("Cinch.Resolve", 0),
    ("Cinch.RuntimeAbi", 0),
    ("Cinch.RuntimeIr", 0),
    ("Cinch.Simp", 0),
    ("Cinch.Stage", 0),
    ("Cinch.Temporal", 0),
    ("Cinch.TemporalCheck", 0),
    ("Cinch.StageEval", 0),
    ("Cinch.TemporalMc", 0),
    ("Cinch.Test", 0),
    ("Cinch.TestRunner", 0),
    ("Cinch.Total", 0),
    ("Cinch.TotalRules", 0),
    ("Cinch.TotalSemantics", 0),
    ("Cinch.Type", 0),
    ("Cinch.Unpack", 0),
    ("Cinch.UnpackMatch", 0),
    ("Text.Lex", 0),
    ("Text.Scan", 0),
    ("Text.Parse", 0),
    ("Text.Json", 0),
    ("Text.Builder", 0),
    ("Data.Bytes.Word", 0),
    ("Text.Fnv", 0),
    ("Data.Core", 0),
    ("Data.Ordering", 0),
    ("Relation.Eq", 0),
    ("Relation.Ord", 0),
    ("Algebra.Arithmetic", 0),
    ("Algebra.Bits", 0),
    ("Function.Combinators", 0),
    ("Data.Nat", 0),
    ("Data.Int", 0),
    ("Data.Option", 0),
    ("Data.Result", 0),
    ("Data.List", 0),
    ("Data.Enum", 0),
    ("Prim.Machine", 0),
    ("Data.BytesBuilder", 0),
    ("Data.Char", 0),
    ("Data.Bool", 0),
    ("Data.Machine", 0),
    ("Data.Wide", 0),
    ("Data.Bytes", 0),
    ("Data.Map", 0),
    ("Prim.Wide", 0),
    ("Data.String", 0),
    ("Data.Json", 0),
    ("Data.Producer", 0),
    ("Data.Target", 0),
    ("Data.Path", 0),
    ("Effect.Reader", 0),
    ("Effect.Sequencing", 0),
    ("Effect.Concurrent", 0),
    ("Effect.Concurrent.Atomic", 0),
    ("Effect.Concurrent.MVar", 0),
    ("Effect.Arena", 0),
    ("Effect.Clock", 0),
    ("Prim.Sys.Darwin", 0),
    ("Prim.Sys.Linux", 0),
    ("Prim.Sys.Portable", 0),
    ("Prim.Sys", 0),
    ("Effect.Concurrent.RwLock", 0),
    ("Effect.Fs", 0),
    ("Effect.Process", 0),
    ("Effect.Io", 0),
    ("Effect.Stm", 0),
    ("Effect.Stm.TMVar", 0),
    ("Effect.Stm.TQueue", 0),
    ("Effect.Stm.TBQueue", 0),
    ("Effect.Stm.TSem", 0),
    ("Effect.Throw", 0),
    ("Data.FromList", 0),
    ("Data.FromMap", 0),
    ("Text.Show", 0),
    ("Data.Sym", 0),
    ("Prelude", 0),
    ("Algebra.Semigroup", 0),
    ("Algebra.Group", 0),
    ("Algebra.Semiring", 0),
    ("Algebra.Monoid", 0),
    ("Category.Functor", 0),
    ("Category.Applicative", 0),
    ("Category.Monad", 0),
    ("Category.Alternative", 0),
    ("Category.Foldable", 0),
    ("Category.Traversable", 0),
    ("Data.Identity", 0),
    ("Data.Const", 0),
    ("Data.Compose", 0),
    ("Data.NonEmpty", 0),
    ("Data.Sorted", 0),
    ("Data.NonZero", 0),
    ("Data.Ascii", 0),
    ("Data.Set", 0),
    ("Data.Hash", 0),
    ("Text.Codec", 0),
    ("Data.HashMap", 0),
    ("stdlib-byte-split-literal-depth-host-stack-repro", 0),
    ("stdlib-byte-view-nested-abi-repro", 0),
    ("stdlib-byte-view-nested-abi-sequenced", 0),
    ("stdlib-csv-char-contract-repro", 0),
    ("stdlib-csv-expected-text-stack-repro", 0),
    ("01-bounded-index", 0),
    ("02-vector-filter", 0),
    ("03-map-fusion", 0),
    ("04-productive-stream", 0),
    ("05-schema-generator", 1),
    ("06-counter-upgrade", 0),
    ("07-rejected-programs", 0),
    ("08-platform-simd", 0),
    ("09-foreign-codec", 0),
    ("10-wasm-component", 0),
    ("11-structured-tasks", 0),
    ("12-runtime-effects", 1),
];

/// A corpus module: its declared name, the path the test writes it under,
/// and the source.
fn corpus() -> Vec<(String, String, String)> {
    let mut out: Vec<(String, String, String)> = Vec::new();
    for (path, src) in cinch::driver::prelude_sources() {
        let name = module_name(src).unwrap_or_else(|| path.to_string());
        out.push((name, path.to_string(), src.to_string()));
    }
    // Self-hosting starts with reading the actual compiler sources, not
    // only its examples. Keep this directory-driven as the ladder grows.
    let bootstrap = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../compiler");
    let mut sources: Vec<PathBuf> = std::fs::read_dir(&bootstrap)
        .expect("read bootstrap sources")
        .map(|e| e.expect("bootstrap source").path())
        .filter(|p| p.extension().is_some_and(|e| e == "cinch"))
        .collect();
    sources.sort();
    for path in sources {
        let src = std::fs::read_to_string(&path).expect("read bootstrap module");
        let name = module_name(&src).expect("bootstrap module name");
        // Several standalone regression programs declare Main. Measure each
        // file independently so one result cannot overwrite another.
        let stem = path.file_stem().unwrap().to_str().unwrap();
        let label = if name == "Main" { stem.to_owned() } else { name };
        out.push((label, format!("compiler/{stem}"), src));
    }
    for (path, src) in common::TOOLKIT {
        let name = module_name(src).expect("toolkit module name");
        out.push((name, format!("toolkit/{path}"), src.to_string()));
    }
    let exdir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../examples/source");
    let mut entries: Vec<PathBuf> = std::fs::read_dir(&exdir)
        .unwrap_or_else(|e| panic!("read {}: {e}", exdir.display()))
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().map(|x| x == "cinch").unwrap_or(false))
        .collect();
    entries.sort();
    for p in entries {
        let src =
            std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("read {}: {e}", p.display()));
        let key = p.file_stem().unwrap().to_string_lossy().into_owned();
        // A relative path: the copy lands under the project's `corpus/`,
        // never back in the repository (joining an absolute path replaces
        // the directory it is joined onto).
        out.push((key.clone(), format!("examples/source/{key}"), src));
    }
    out
}

/// The `module X` header's name, from the source, without a full parse.
fn module_name(src: &str) -> Option<String> {
    cinch::driver::scan_file(src, "<scan>")
        .ok()
        .and_then(|s| s.modules.into_iter().next().map(|(m, _)| m))
}

/// One module's parse result from the report.
#[derive(Default)]
struct ModuleFacts {
    unmodeled: usize,
    failed: bool,
    decls: BTreeSet<String>,
    ctors: BTreeSet<String>,
    fixities: BTreeSet<(String, usize, String)>,
}

fn parse_report(text: &str) -> (BTreeMap<String, ModuleFacts>, Vec<String>) {
    let mut mods: BTreeMap<String, ModuleFacts> = BTreeMap::new();
    let mut order: Vec<String> = Vec::new();
    let touch = |mods: &mut BTreeMap<String, ModuleFacts>, name: &str| {
        mods.entry(name.to_string()).or_default();
    };
    for line in text.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        match f.as_slice() {
            ["D", module, name] => {
                touch(&mut mods, module);
                mods.get_mut(*module).unwrap().decls.insert(name.to_string());
            }
            ["C", module, ctor] => {
                touch(&mut mods, module);
                mods.get_mut(*module).unwrap().ctors.insert(ctor.to_string());
            }
            ["X", module, assoc, prec, op] => {
                touch(&mut mods, module);
                mods.get_mut(*module)
                    .unwrap()
                    .fixities
                    .insert((assoc.to_string(), prec.parse().unwrap(), op.to_string()));
            }
            [module, "unmodeled", n] => {
                touch(&mut mods, module);
                mods.get_mut(*module).unwrap().unmodeled = n.parse().unwrap();
            }
            [module, "failed", ..] => {
                touch(&mut mods, module);
                mods.get_mut(*module).unwrap().failed = true;
            }
            _ => {}
        }
        if let Some(first) = f.first() {
            if !order.contains(&first.to_string()) {
                order.push(first.to_string());
            }
        }
    }
    (mods, order)
}

/// A declaration's name, as the compiler's own parser sees it.
fn decl_name(d: &cinch::ast::Decl) -> Option<String> {
    use cinch::ast::Decl::*;
    match d {
        Signature(s) => Some(s.name.text.clone()),
        Instance(i) => Some(i.name.text.clone()),
        Data(x) => Some(x.name.text.clone()),
        Record(x) => Some(x.name.text.clone()),
        Codata(x) => Some(x.name.text.clone()),
        ValueSig { name, .. } => Some(name.text.clone()),
        Equation { eq, .. } => Some(eq.name.text.clone()),
        Foreign(x) => Some(x.name.text.clone()),
        Refine(x) => Some(x.name.text.clone()),
        OpaqueType(x) => Some(x.name.text.clone()),
        Effect(x) => Some(x.name.text.clone()),
        Attributed { inner, .. } => decl_name(inner),
        _ => None,
    }
}

/// Every top-level declaration name the compiler's parser finds in a
/// corpus module, or `None` when the compiler itself refuses the source.
fn compiler_names(
    base: &cinch::parser::FixityTable,
    tables: &std::collections::HashMap<String, cinch::parser::FixityTable>,
    src: &str,
    path: &str,
) -> Option<BTreeSet<String>> {
    let parsed = cinch::driver::parse_source(src, path, base, tables).ok()?;
    let mut out = BTreeSet::new();
    for m in &parsed.modules {
        for d in &m.decls {
            if let Some(n) = decl_name(d) {
                out.insert(n);
            }
        }
    }
    Some(out)
}

/// The built parse program, in a project holding only its own sources: the
/// examples and the corpus are written after the build, because every
/// `.cinch` beside the entry joins the project (and corpus copies named like
/// prelude modules would shadow the embedded family).
fn built_program(tag: &str) -> (PathBuf, PathBuf) {
    let dir = common::project(tag, &[
        ("Cinch.Ast.cinch", AST_SRC),
        ("Cinch.Report.cinch", REPORT_SRC),
        ("Cinch.Parse.cinch", PARSE_SRC),
    ]);
    let lit = format!("{:?}", dir.to_string_lossy());
    std::fs::write(dir.join("Main.cinch"), RUN.replace("__DIR__", &lit)).expect("write run");
    let exe = common::build_executable(&dir, "Main.cinch", "parse")
        .unwrap_or_else(|e| panic!("building the parse program failed: {e}"));
    std::fs::write(dir.join("fib.cinch"), FIB).expect("write fib");
    std::fs::write(dir.join("classes.cinch"), CLASSES).expect("write classes");
    (dir, exe)
}

/// One run of the program over one corpus module (or none), in its own
/// process: its exit code, its stderr (the `cinch-alloc` line among it) and
/// the report it wrote.
fn run_one(dir: &std::path::Path, exe: &std::path::Path, module: Option<(&str, &str, &str)>) -> (Option<i32>, String, String) {
    let mut manifest = String::new();
    if let Some((name, generated, src)) = module {
        let file = dir.join("corpus").join(format!("{generated}.cinch"));
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, src).unwrap_or_else(|e| panic!("write {}: {e}", file.display()));
        manifest.push_str(name);
        manifest.push('\t');
        manifest.push_str(&file.to_string_lossy());
        manifest.push('\n');
    }
    std::fs::write(dir.join("corpus.txt"), manifest).expect("write manifest");
    let _ = std::fs::remove_file(dir.join("report.txt"));
    let out = std::process::Command::new(exe)
        .current_dir(dir)
        .env("CINCH_ALLOC_STATS", "1")
        .output()
        .expect("run the parse program");
    let report = std::fs::read_to_string(dir.join("report.txt")).unwrap_or_default();
    (out.status.code(), String::from_utf8_lossy(&out.stderr).into_owned(), report)
}

#[test]
fn the_parser_reads_the_examples_and_agrees_on_the_corpus() {
    let corpus = corpus();
    let (dir, exe) = built_program("parse");

    // 1. the examples, alone: zero unmodeled nodes and the hand-listed facts.
    let (code, stderr, report) = run_one(&dir, &exe, None);
    assert_eq!(code, Some(0), "the examples run must exit 0\nstderr: {stderr}\nreport:\n{report}");
    let (mods, _) = parse_report(&report);
    let fib = mods.get("FIB").expect("FIB section");
    let classes = mods.get("CLASSES").expect("CLASSES section");
    assert_eq!(fib.unmodeled, 0, "fib.cinch must parse with zero unmodeled nodes\n{report}");
    assert_eq!(classes.unmodeled, 0, "classes.cinch must parse with zero unmodeled nodes\n{report}");
    for name in ["fib", "main"] {
        assert!(fib.decls.contains(name), "fib.cinch declaration `{name}` missing");
    }
    for name in ["Box", "|+|", "Wrap", "Box_Wrap", "twice", "main"] {
        assert!(classes.decls.contains(name), "classes.cinch declaration `{name}` missing");
    }
    assert!(classes.ctors.contains("W"), "classes.cinch constructor `W` missing");
    assert!(
        classes.fixities.contains(&("infixl".to_string(), 5, "|+|".to_string())),
        "classes.cinch fixity `infixl 5 |+|` missing: {:?}",
        classes.fixities
    );

    // 2. every corpus module in its own process: blocked ones stop at the
    // heap cap, every other one parses, and its unmodeled count is measured.
    let prelude = cinch::driver::parse_prelude(&[]).expect("the embedded prelude parses");
    let mut measured: Vec<(String, usize)> = Vec::new();
    let mut problems: Vec<String> = Vec::new();
    for (name, generated, src) in &corpus {
        let (code, stderr, report) = run_one(&dir, &exe, Some((name, generated, src)));
        let alloc = stderr.lines().find(|l| l.starts_with("cinch-alloc:")).unwrap_or("").to_string();
        let (mods, _) = parse_report(&report);
        let Some(m) = mods.get(name.as_str()) else {
            problems.push(format!("{name}: no report line (exit {code:?}, {alloc})\n{stderr}"));
            continue;
        };
        if m.failed {
            problems.push(format!("{name}: failed to parse (exit {code:?})"));
            continue;
        }
        measured.push((name.clone(), m.unmodeled));
        // 3. agreement with the compiler's own parser as a subset relation:
        // a name the compiler finds and the ladder misses must be accounted
        // for by an unmodeled node, or it is a silent drop.
        if let Some(want) = compiler_names(&prelude.base, &prelude.exported_fixities, src, name) {
            let missing: Vec<&String> = want.difference(&m.decls).collect();
            if missing.len() > m.unmodeled {
                problems.push(format!(
                    "{name}: {} declaration names the compiler finds are absent from Cinch.Parse with only {} unmodeled nodes to account for them: {missing:?}",
                    missing.len(),
                    m.unmodeled
                ));
            }
        }
    }
    common::cleanup(&dir);

    let expected: BTreeMap<&str, usize> = EXPECTED_UNMODELED.iter().copied().collect();
    let got: BTreeMap<&str, usize> = measured.iter().map(|(n, c)| (n.as_str(), *c)).collect();
    if expected != got {
        let table: String = measured
            .iter()
            .map(|(n, c)| format!("    ({n:?}, {c}),\n"))
            .collect();
        problems.push(format!(
            "the measured unmodeled counts differ from EXPECTED_UNMODELED; the measured table:\nconst EXPECTED_UNMODELED: &[(&str, usize)] = &[\n{table}];"
        ));
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

fn syntax_program(tag: &str) -> (PathBuf, PathBuf) {
    let dir = common::project(tag, &[
        ("Cinch.Ast.cinch", AST_SRC),
        ("Cinch.Report.cinch", REPORT_SRC),
        ("Cinch.Parse.cinch", PARSE_SRC),
        ("Main.cinch", include_str!("../../compiler/programs/Run.RecordSyntax.cinch")),
    ]);
    let exe = common::build_executable(&dir, "Main.cinch", "record-syntax").expect("build record parser");
    (dir, exe)
}

#[test]
fn record_syntax_keeps_labels_order_patterns_and_nested_values() {
    let (dir, exe) = syntax_program("record_syntax");
    let source = "module Records where\n  record Box a where\n    zed :: Int\n    value :: a\n    name :: String\n  make = Box { value = 42, name = \"kept\", zed = 7 }\n  nested = use (Box { value = Other.Pair { second = 2, first = 1 }, zed = 0, name = \"nested\" })\n  read (Box { value = x, zed = n }) = x\n  project box = (box).value\n  direct box = box.value\n  qualified = Module.value.field\n  applied = (make 42).value\n  empty = Box {}\n  duplicates = Box { value = 1, value = 2 }\n";
    let prelude = cinch::driver::parse_prelude(&[]).unwrap();
    let native = cinch::driver::parse_source(source, "records", &prelude.base, &prelude.exported_fixities)
        .expect("the Native parser accepts these record forms");
    let equations: BTreeMap<_, _> = native.modules[0].decls.iter().filter_map(|decl| {
        if let cinch::ast::Decl::Equation { eq, .. } = decl { Some((eq.name.text.as_str(), eq)) } else { None }
    }).collect();
    let cinch::ast::Term::Record(_, fields, _) = &equations["make"].body else { panic!("Native make is not a record") };
    assert_eq!(fields.iter().map(|(name, _)| name.text.as_str()).collect::<Vec<_>>(), ["value", "name", "zed"]);
    let cinch::ast::Pat::Record(_, fields, _) = &equations["read"].pats[0] else { panic!("Native read lost its record pattern") };
    assert_eq!(fields.iter().map(|(name, _)| name.text.as_str()).collect::<Vec<_>>(), ["value", "zed"]);
    let cinch::ast::Term::Record(_, fields, _) = &equations["duplicates"].body else { panic!("Native duplicates is not a record") };
    assert_eq!(fields.iter().map(|(name, _)| name.text.as_str()).collect::<Vec<_>>(), ["value", "value"]);
    std::fs::write(dir.join("source.cinch"), source).unwrap();
    let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
    let report = common::read_output(&dir, "record-syntax-report.txt");
    assert_eq!(output.status.code(), Some(0), "{}\n{report}", String::from_utf8_lossy(&output.stderr));
    for expected in [
        "make[]=record(Box:value=42;name=string(kept);zed=7;)",
        "nested[]=apply(use:record(Box:value=record(Other.Pair:second=2;first=1;);zed=0;name=string(nested);))",
        "read[record(Box:value=x;zed=n;);]=x",
        "project[box;]=project(box:value)",
        "direct[box;]=project(box:value)",
        "qualified[]=project(Module.value:field)",
        "applied[]=project(apply(make:42):value)",
        "empty[]=record(Box:)",
        "duplicates[]=record(Box:value=1;value=2;)",
    ] {
        assert!(report.lines().any(|line| line == expected), "missing {expected}\n{report}");
    }
    // A malformed field must remain a parser failure or an explicit
    // unmodeled node; it must not become an empty/shortened record.
    for body in ["Box { value = 42", "Box { value 42 }", "Box { value = }", "Box { value = 42 name = 7 }", "Box { _ = 42 }", "Box { value = 42, }", "Box { value = 42; name = 7 }", "(Box {}). _"] {
        let malformed = format!("module Records where\n  make = {body}\n");
        assert!(cinch::driver::parse_source(&malformed, "malformed-record", &prelude.base, &prelude.exported_fixities).is_err(), "Native accepts negative parser control: {body}");
        std::fs::write(dir.join("source.cinch"), malformed).unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        assert_eq!(output.status.code(), Some(4), "malformed record accepted: {body}\n{}", String::from_utf8_lossy(&output.stderr));
    }
    std::fs::write(dir.join("source.cinch"), "module Records where\n  read (Box {}) = 0\n").unwrap();
    let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
    assert_eq!(output.status.code(), Some(4), "empty record pattern silently accepted");
    common::cleanup(&dir);
}

#[test]
fn parallel_parse_preserves_source_order_spans_and_recovery() {
    let (dir, exe) = syntax_program("parse_windows");
    let run = |source: &str, status: i32| {
        std::fs::write(dir.join("source.cinch"), source).unwrap();
        let mut reports = BTreeSet::new();
        for workers in ["1", "2", "4"] {
            let _ = std::fs::remove_file(dir.join("record-syntax-report.txt"));
            let out = std::process::Command::new(&exe)
                .current_dir(&dir)
                .env("CINCH_THREADS", workers)
                .env("CINCH_LEAK_CHECK", "1")
                .output()
                .unwrap();
            let stderr = String::from_utf8_lossy(&out.stderr);
            assert_eq!(out.status.code(), Some(status), "{workers} workers: {stderr}");
            reports.insert(std::fs::read_to_string(dir.join("record-syntax-report.txt")).unwrap_or_default());
        }
        assert_eq!(reports.len(), 1, "worker count changed the parse");
        reports.pop_first().unwrap()
    };

    // Cross both lexer cuts in a single large module. The next module
    // starts at a byte offset different from its character offset.
    let pad = format!("  -- {}\r\n", "λ".repeat(17_000));
    let large = format!("module Big where\r\n{pad}  x = 1\r\n{pad}  y = 2\r\n");
    let tail = "module Tail where\r\n  z = \"λ\"\r\n";
    let source = format!("{large}{tail}");
    let expected = format!(
        "Big 0 {} 1\nx[]=1\ny[]=2\nTail {} {} 6\nz[]=string(λ)\n",
        large.len(), large.len(), source.len()
    );
    assert_eq!(run(&source, 0), expected);

    // Proposed cuts inside nested block comments must be retried, both
    // before a column-three word and before a column-one module keyword.
    let hidden = format!("module A where\n  {{- {{- {pad}  hidden = 3\n{pad}  stillHidden = 4\n-}} -}}\n  ok = 5\n");
    assert_eq!(run(&hidden, 0), format!("A 0 {} 1\nok[]=5\n", hidden.len()));
    let fake = format!("{large}{{-\nmodule Bogus where\n  bad = 0\n-}}\n{tail}");
    let report = run(&fake, 0);
    assert!(!report.contains("Bogus") && !report.contains("bad"));
    assert!(report.ends_with("z[]=string(λ)\n"));

    // A forward import needs the complete fixity environment.
    let fixity = format!("{large}module Use where\n  import Ops\n  val = 1 <+> 2 <+> 3\nmodule Ops where\n  export (<+>)\n  infixr 6 <+>\n  (<+>) a b = a\n");
    assert!(run(&fixity, 0).contains("val[]=(1<+>(2<+>3))"));
    let malformed = format!("{large}module Broken where\n  ??? 123\n");
    assert!(run(&malformed, 4).contains("unmodeled=??? 123"));
    assert!(run(&format!("{source}  {{- open"), 4).is_empty());
    common::cleanup(&dir);
}
