//! Executable Tree-sitter integration coverage; requires the real CLI and C compiler.
use crate::{
    editor::{files, generate, generate_expression, generate_project},
    engine::Engine,
};
use cinch_bootstrap::json::Json;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicU64, Ordering},
};
static SERIAL: AtomicU64 = AtomicU64::new(0);
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Result<Self, String> {
        loop {
            let p = std::env::temp_dir().join(format!(
                "cinch-syntax-editor-{}-{}",
                std::process::id(),
                SERIAL.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&p) {
                Ok(()) => return Ok(Self(p)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.to_string()),
            }
        }
    }
    fn run(&self, dir: &Path, args: &[&str]) -> Result<Output, String> {
        Command::new("tree-sitter")
            .args(args)
            .current_dir(dir)
            .env("XDG_CACHE_HOME", self.0.join("cache"))
            .output()
            .map_err(|e| format!("tree-sitter {}: {e}", args.join(" ")))
    }
    fn parse(&self, dir: &Path, text: &str, quiet: bool) -> Result<Output, String> {
        let p = self.0.join("probe.txt");
        fs::write(&p, text).map_err(|e| e.to_string())?;
        let p = p.to_str().ok_or("non-UTF8 scratch path")?;
        self.run(
            dir,
            if quiet {
                vec!["parse", "-q", p]
            } else {
                vec!["parse", p]
            }
            .as_slice(),
        )
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn success(o: Output, context: &str) -> Result<(), String> {
    if o.status.success() {
        Ok(())
    } else {
        Err(format!(
            "{context}: {}\n{}\n{}",
            o.status,
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        ))
    }
}
fn read(p: &Path) -> Result<String, String> {
    fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))
}
fn s<'a>(j: &'a Json, k: &str) -> Result<&'a str, String> {
    j.get_str(k).ok_or_else(|| format!("trace missing {k}"))
}
fn n(j: &Json, k: &str) -> Result<usize, String> {
    j.get(k)
        .and_then(Json::as_usize)
        .ok_or_else(|| format!("trace missing {k}"))
}
pub fn run_tests(here: &Path) -> Result<usize, String> {
    let scratch = Scratch::new()?;
    let mut grammars = BTreeMap::new();
    let mut sources = files(&here.join("examples"), ".cinch").map_err(|e| e.to_string())?;
    sources.extend(files(&here.join("libraries"), ".cinch").map_err(|e| e.to_string())?);
    for p in files(&here.join("syntax"), ".syntax.json").map_err(|e| e.to_string())? {
        let d = generate(here, &p).map_err(|e| e.to_string())?;
        success(
            scratch.run(&d, &["generate"])?,
            &format!("generate {}", d.display()),
        )?;
        grammars.insert(p.canonicalize().map_err(|e| e.to_string())?, d);
    }
    let expression = generate_expression(here).map_err(|e| e.to_string())?;
    success(
        scratch.run(&expression, &["generate"])?,
        "generate expression",
    )?;
    let project = generate_project(here, &sources).map_err(|e| e.to_string())?;
    success(scratch.run(&project, &["generate"])?, "generate project")?;
    let mut cases = 0;
    let mut islands = 0;
    // Every real example and library island, using scalar trace offsets.
    for p in &sources {
        let source = read(p)?;
        let expansion = Engine::new(source.clone(), p)
            .and_then(|mut e| e.expand())
            .map_err(|e| format!("{}: {e}", p.display()))?;
        for trace in expansion.trace {
            if s(&trace, "rule")? != "root" {
                continue;
            }
            let library = Path::new(s(&trace, "library")?)
                .canonicalize()
                .map_err(|e| e.to_string())?;
            let d = grammars
                .get(&library)
                .ok_or_else(|| format!("no generated grammar for {}", library.display()))?;
            let start = n(&trace, "start")?
                .checked_sub(1)
                .ok_or("island starts at zero")?;
            let end = n(&trace, "end")?;
            if end < start || end > source.chars().count() {
                return Err("invalid island trace extent".into());
            }
            let island = source
                .chars()
                .skip(start)
                .take(end - start)
                .collect::<String>();
            success(
                scratch.parse(d, &island, true)?,
                &format!("island {}: {island}", p.display()),
            )?;
            islands += 1;
            cases += 1;
        }
    }
    if islands < 15 {
        return Err(format!(
            "expected at least 15 actual source islands, got {islands}"
        ));
    }
    cases += 1;
    // Original documents parse through the composed outer grammar.
    for p in &sources {
        success(
            scratch.parse(&project, &read(p)?, true)?,
            &format!("outer source {}", p.display()),
        )?;
        cases += 1;
    }
    let raw="module Main where\n  import syntax \"../syntax/html.syntax.json\" as html\n  view = html!{<p>Don't treat this unmatched \" as a Cinch string {f '}'}</p>}\n";
    success(
        scratch.parse(&project, raw, true)?,
        "raw markup lexical separation",
    )?;
    cases += 1;
    let html_path = here
        .join("syntax/html.syntax.json")
        .canonicalize()
        .map_err(|e| e.to_string())?;
    let html = grammars.get(&html_path).ok_or("missing HTML grammar")?;
    for sample in [
        "{<p>{let s = \"}\" in s}</p>}",
        "{<p>{let c = '}' in f c 'name}</p>}",
        "{<p>{f {- { nested {- } -} -} x}</p>}",
        "{<p>{f -- } is a comment\n x}</p>}",
        "{<p>{f '\\u{7d}'}</p>}",
    ] {
        success(
            scratch.parse(html, sample, true)?,
            &format!("host lexical modes: {sample}"),
        )?;
        cases += 1;
    }
    for expr in [
        "let name = \"🦊\" in f name",
        "\\() -> 42",
        "person <$> people",
        "if ok then x else y",
    ] {
        success(
            scratch.parse(&expression, expr, true)?,
            &format!("inherited host expression: {expr}"),
        )?;
        cases += 1;
    }
    let unfinished = scratch.parse(html, "{<section><h1>Hello</h1><Button onClick={", false)?;
    if unfinished.status.success() {
        return Err("unfinished HTML unexpectedly parsed without error".into());
    }
    cases += 1;
    if !String::from_utf8_lossy(&unfinished.stdout).contains("capture_tag") {
        return Err(format!(
            "unfinished HTML lost structural capture_tag: {}",
            String::from_utf8_lossy(&unfinished.stdout)
        ));
    }
    cases += 1;
    let sample = scratch.0.join("highlight.txt");
    fs::write(&sample, "{<p class=\"x\">Hello {person}</p>}").map_err(|e| e.to_string())?;
    let query = html.join("queries/highlights.scm");
    let o = scratch.run(
        html,
        &[
            "query",
            query.to_str().ok_or("non-UTF8 query path")?,
            sample.to_str().ok_or("non-UTF8 sample path")?,
        ],
    )?;
    if !o.status.success() || !String::from_utf8_lossy(&o.stdout).contains("tag") {
        return Err(format!(
            "executable highlight query: {}\n{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        ));
    }
    cases += 1;
    let config = scratch.0.join("config.json");
    let editor = Json::Str(here.join("editor").to_string_lossy().into_owned()).to_canonical();
    fs::write(&config,format!(r##"{{"parser-directories":[{editor}],"theme":{{"tag":"#ff5555","keyword":"#5555ff","string":"#55ff55","variable":"#ffffff","function":"#ffff55","operator":"#55ffff"}}}}"##)).map_err(|e|e.to_string())?;
    let source = here.join("examples/Html.cinch");
    let o = scratch.run(
        here,
        &[
            "highlight",
            "--html",
            "--css-classes",
            "--scope",
            "source.cinch_project",
            "--config-path",
            config.to_str().ok_or("non-UTF8 config path")?,
            source.to_str().ok_or("non-UTF8 source path")?,
        ],
    )?;
    if !o.status.success() {
        return Err(format!(
            "two-level document highlighting: {}",
            String::from_utf8_lossy(&o.stderr)
        ));
    }
    cases += 1;
    let output = String::from_utf8_lossy(&o.stdout);
    for class in ["tag", "function", "keyword"] {
        if !output.contains(&format!("class='{class}'")) {
            return Err(format!(
                "two-level document highlighting missing {class}: {output}"
            ));
        }
        cases += 1;
    }
    Ok(cases)
}
