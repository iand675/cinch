use cinch_bootstrap::{
    bootstrap,
    json::{obj, Json},
};
use cinch_malleable::{
    drive, editor, editor_tests,
    engine::{integer, string, utf16_position, Engine, Failure},
    engine_tests, gate, lsp, lsp_tests, native_tests,
};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};
fn option(args: &[String], key: &str) -> Option<PathBuf> {
    args.windows(2)
        .find(|p| p[0] == key)
        .map(|p| PathBuf::from(&p[1]))
}
fn root() -> Result<PathBuf, String> {
    if let Some(root) = std::env::var_os("CINCH_MALLEABLE_ROOT") {
        return PathBuf::from(root)
            .canonicalize()
            .map_err(|e| e.to_string());
    }
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .map_err(|e| e.to_string())
}
fn suite(here: &Path, args: &[String]) -> Result<i32, String> {
    let report = option(args, "--report");
    let selected = args
        .windows(2)
        .find(|p| p[0] == "--suite")
        .map(|p| p[1].as_str());
    if let Some(s) = selected {
        if !["engine", "editor", "lsp", "native"].contains(&s) {
            return Err(format!("unknown suite {s}"));
        }
    }
    let mut suites = BTreeMap::new();
    let mut failure = None;
    for (name, run) in [
        (
            "engine",
            engine_tests::run_tests as fn(&Path) -> Result<usize, String>,
        ),
        ("editor", editor_tests::run_tests),
        ("lsp", lsp_tests::run_tests),
        ("native", native_tests::run_tests),
    ] {
        if selected.is_some_and(|s| s != name) {
            continue;
        }
        match run(here) {
            Ok(n) => {
                suites.insert(name.to_owned(), integer(n));
            }
            Err(e) => {
                failure = Some(format!("{name}: {e}"));
                break;
            }
        }
    }
    let tests = suites.values().filter_map(Json::as_usize).sum();
    let status = if failure.is_none() {
        "passed"
    } else {
        "failed"
    };
    let mut result = obj([
        ("status", string(status)),
        ("tests", integer(tests)),
        ("skipped", integer(0)),
        ("suites", Json::Object(suites)),
    ]);
    if let Some(e) = failure {
        eprintln!("{e}");
        result
            .as_object_mut()
            .unwrap()
            .insert("error".into(), string(e));
    }
    if let Some(report) = report {
        bootstrap::write_json(&report, &result)?
    }
    println!("{}", result.to_pretty());
    Ok(if status == "passed" { 0 } else { 1 })
}
fn run() -> Result<i32, String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let Some(command) = args.first().map(String::as_str) else {
        return Err("usage: cinch-malleable expand|explain|check|run SOURCE | generate | lsp | test [--suite engine|editor|lsp|native] | verify --source ROOT --evidence DIR --compiler BIN".into());
    };
    if command == "--help" || command == "-h" {
        println!("cinch-malleable expand|explain|check|run SOURCE\ncinch-malleable generate|lsp|test [--here EXPERIMENT] [--suite engine|editor|lsp|native] [--report JSON]\ncinch-malleable verify --source ROOT --evidence DIR --compiler BIN");
        return Ok(0);
    }
    if command == "verify" {
        return gate::verify(
            &option(&args, "--source").ok_or("--source required")?,
            &option(&args, "--evidence").ok_or("--evidence required")?,
            &option(&args, "--compiler").ok_or("--compiler required")?,
        );
    }
    let here = option(&args, "--here").unwrap_or(root()?.join("experiments/malleable-syntax"));
    let action: Result<i32, Failure> = (|| match command {
        "test" => return suite(&here, &args).map_err(|e| Failure::new(0, e)),
        "lsp" => {
            lsp::serve(&here)?;
            Ok(0)
        }
        "generate" => {
            for path in drive::files(&here.join("syntax"), "json")? {
                println!("{}", editor::generate(&here, &path)?.display())
            }
            println!("{}", editor::generate_expression(&here)?.display());
            let mut sources = drive::files(&here.join("examples"), "cinch")?;
            sources.extend(drive::files(&here.join("libraries"), "cinch")?);
            println!("{}", editor::generate_project(&here, &sources)?.display());
            Ok(0)
        }
        "expand" | "explain" | "check" | "run" => {
            let path = PathBuf::from(
                args.get(1)
                    .ok_or_else(|| Failure::new(0, "source required"))?,
            );
            if command == "expand" || command == "explain" {
                let expansion = Engine::new(fs::read_to_string(&path)?, &path)?.expand()?;
                if command == "expand" {
                    print!("{}", expansion.fragment.text)
                } else {
                    println!(
                        "{}",
                        obj([
                            ("imports", Json::Array(expansion.imports)),
                            ("trace", Json::Array(expansion.trace))
                        ])
                        .to_pretty()
                    )
                }
                Ok(0)
            } else {
                let (code, out, err) = drive::drive(&here, command, &path)?;
                print!("{out}");
                eprint!("{err}");
                Ok(code)
            }
        }
        _ => Err(Failure::new(0, format!("unknown command {command}"))),
    })();
    action.map_err(|e| {
        if let Some(path) = args
            .get(1)
            .filter(|_| matches!(command, "expand" | "explain" | "check" | "run"))
        {
            if let Ok(source) = fs::read_to_string(path) {
                let (line, col) = utf16_position(&source, e.position);
                return format!("{path}:{}:{}: {}", line + 1, col + 1, e.message);
            }
        }
        e.to_string()
    })
}
fn main() {
    match run() {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            eprintln!("cinch-malleable: {e}");
            std::process::exit(1)
        }
    }
}
