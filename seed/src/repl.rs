//! P21: the REPL, backed by the shared analysis layer.
//!
//! The REPL drives [`Analysis`] exactly as the language server does: one
//! incremental checker, two front ends. Each input is either a session
//! command (`:type`, `:kind`, `:browse`, `:load`, `:reload`), a block of
//! declarations, or an expression; session state persists across inputs
//! and expression evaluation runs through the D92 evaluator. Incomplete
//! input (an open block, an unfinished operator or literal) continues on
//! the next line. Errors show their source span. Completion covers the
//! session's and the prelude's names.

use crate::analysis::{self, Analysis, ProbeOutcome, SESSION_FILE, SESSION_MODULE};
use crate::ast;
use crate::lexer::{self, Span, Tok};
use crate::types::{Scalar, Ty};
use std::collections::HashSet;
use std::fs;
use std::io::{self, BufRead, IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// The outcome of feeding one input line to the REPL.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReplOutcome {
    /// The input completed a block; this is what the REPL prints.
    Output(String),
    /// The input is incomplete: the REPL waits for more lines.
    Incomplete,
    /// `:quit`.
    Quit,
}

/// The REPL session: accumulated declarations and their analysis.
pub struct Repl {
    analysis: Analysis,
    /// The accepted declaration blocks, in order (the session source).
    entries: Vec<String>,
    /// Lines each entry carries before its block's own (synthesized
    /// signatures and joined pending ones).
    entry_skips: Vec<u32>,
    /// Signatures whose defining equations have not arrived yet (a
    /// signature alone is not a checked state).
    pending_sigs: Vec<(String, String)>,
    /// The lines of the block being continued.
    pending: Vec<String>,
    /// Outputs from implicitly flushed prior blocks when `eval` transitions
    /// directly into a new multi-line block.
    pending_outputs: Vec<String>,
    history: Vec<String>,
    root: PathBuf,
    compiler: PathBuf,
    runtime_store: PathBuf,
}

#[derive(Clone, Copy)]
enum RuntimePrint {
    Show,
    Unit,
    Bytes,
    Opaque,
}

impl RuntimePrint {
    fn of(ty: &Ty) -> Option<RuntimePrint> {
        match ty {
            Ty::Int | Ty::Nat | Ty::Bool => Some(RuntimePrint::Show),
            Ty::Unit => Some(RuntimePrint::Unit),
            Ty::Bytes => Some(RuntimePrint::Bytes),
            Ty::Prim(Scalar::Char) => Some(RuntimePrint::Show),
            Ty::Adt(name, _) if name == crate::known::STRING => Some(RuntimePrint::Show),
            Ty::Fun(..) | Ty::Pi { .. } => None,
            Ty::Param(_) | Ty::Region(_) | Ty::Meta(_) | Ty::Sort(_) | Ty::Prp(_) | Ty::Idx(_) => {
                None
            }
            _ => Some(RuntimePrint::Opaque),
        }
    }
}

fn indent_expr(block: &str, spaces: usize) -> String {
    let pad = " ".repeat(spaces);
    block
        .lines()
        .map(|line| format!("{pad}{line}"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn run_with_timeout(
    mut command: Command,
    timeout: Duration,
) -> Option<(bool, String, String, bool)> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let mut stderr = child.stderr.take()?;
    let stdout_thread = thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stdout.read_to_end(&mut bytes);
        bytes
    });
    let stderr_thread = thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stderr.read_to_end(&mut bytes);
        bytes
    });
    let start = Instant::now();
    let (status, timed_out) = loop {
        match child.try_wait().ok()? {
            Some(status) => break (status, false),
            None if start.elapsed() > timeout => {
                let _ = child.kill();
                break (child.wait().ok()?, true);
            }
            None => thread::sleep(Duration::from_millis(20)),
        }
    };
    let stdout = String::from_utf8_lossy(&stdout_thread.join().ok()?).into_owned();
    let stderr = String::from_utf8_lossy(&stderr_thread.join().ok()?).into_owned();
    Some((status.success(), stdout, stderr, timed_out))
}

fn copy_cinch_sources(root: &Path, destination: &Path) {
    let mut stack = vec![root.to_path_buf()];
    while let Some(directory) = stack.pop() {
        let Ok(entries) = fs::read_dir(&directory) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                let name = path.file_name().and_then(|name| name.to_str()).unwrap_or("");
                if matches!(name, "target" | ".git" | "node_modules" | "build" | "dist" | ".devenv") {
                    continue;
                }
                stack.push(path);
            } else if path.extension().and_then(|ext| ext.to_str()) == Some("cinch") {
                let Some(relative) = path.strip_prefix(root).ok() else {
                    continue;
                };
                let target = destination.join(relative);
                if let Some(parent) = target.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                let _ = fs::copy(&path, &target);
            }
        }
    }
}

impl Default for Repl {
    fn default() -> Repl {
        Repl::new()
    }
}

impl Repl {
    /// A REPL over the current directory.
    #[crate::grows_stack]
    pub fn new() -> Repl {
        Repl::with_root(std::env::current_dir().unwrap_or_default())
    }

    /// A REPL whose paths resolve against `root`.
    #[crate::grows_stack]
    pub fn with_root(root: impl AsRef<std::path::Path>) -> Repl {
        let compiler = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("cinch"));
        Repl::with_compiler(root, compiler)
    }

    /// A REPL that uses `compiler` for runtime-backed probes. Embedders and
    /// integration tests point this at the built `cinch` binary; the CLI
    /// uses its own executable.
    #[crate::grows_stack]
    pub fn with_compiler(root: impl AsRef<std::path::Path>, compiler: impl Into<PathBuf>) -> Repl {
        let root = root.as_ref().to_path_buf();
        static STORE_COUNTER: std::sync::atomic::AtomicUsize =
            std::sync::atomic::AtomicUsize::new(0);
        let count = STORE_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let runtime_store = std::env::temp_dir().join(format!(
            "cinch-repl-store-{}-{count}",
            std::process::id()
        ));
        let _ = fs::create_dir_all(&runtime_store);
        let mut repl = Repl {
            analysis: Analysis::new(&root),
            entries: Vec::new(),
            entry_skips: Vec::new(),
            pending_sigs: Vec::new(),
            pending: Vec::new(),
            pending_outputs: Vec::new(),
            history: Vec::new(),
            root,
            compiler: compiler.into(),
            runtime_store,
        };
        repl.sync_session();
        repl
    }

    /// The shared analysis layer (diagnostics, recheck reports).
    pub fn analysis(&self) -> &Analysis {
        &self.analysis
    }

    /// The current project root, which moves after a successful `:load`.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Every accepted input line, in order.
    pub fn history(&self) -> &[String] {
        &self.history
    }

    /// The session source the analysis sees (for tests and debugging).
    #[crate::grows_stack]
    pub fn session_source(&self) -> String {
        session_source(&self.entries)
    }

    /// Discard the lines of an unfinished block. The accepted session is
    /// untouched; the next input starts at a fresh prompt.
    pub fn abort_pending(&mut self) {
        self.pending.clear();
        self.pending_outputs.clear();
    }

    /// Whether a multi-line block is currently buffered waiting for more lines.
    pub fn has_pending(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Whether `input` terminates the currently buffered block before `input`
    /// itself is processed.
    pub fn should_flush_before(&self, input: &str) -> bool {
        if self.pending.is_empty() {
            return false;
        }
        let block = self.pending.join("\n");
        if input.trim().is_empty() {
            return !has_unclosed_delims(&block);
        }
        if input.starts_with([' ', '\t']) {
            return false;
        }
        if input.trim_start().starts_with(':') {
            return true;
        }
        if has_unclosed_delims(&block) || ends_with_forced_continuation(&block) {
            return false;
        }
        !starts_with_line_continuation(input)
    }

    /// Evaluate and clear any buffered multi-line block.
    pub fn flush_pending(&mut self) -> Option<ReplOutcome> {
        if self.pending.is_empty() {
            return None;
        }
        let block = self.pending.join("\n");
        self.pending.clear();
        let out = self.eval_block(&block);
        Some(self.with_pending_outputs(out))
    }

    fn with_pending_outputs(&mut self, outcome: ReplOutcome) -> ReplOutcome {
        if self.pending_outputs.is_empty() {
            return outcome;
        }
        match outcome {
            ReplOutcome::Output(text) => {
                let mut parts = std::mem::take(&mut self.pending_outputs);
                if !text.is_empty() {
                    parts.push(text);
                }
                ReplOutcome::Output(parts.join("\n"))
            }
            other => other,
        }
    }

    /// Feed one input line. Lines of a multi-line block are fed one at a
    /// time; [`ReplOutcome::Incomplete`] says the block is not closed.
    pub fn eval(&mut self, input: &str) -> ReplOutcome {
        self.history.push(input.to_string());
        if !self.pending.is_empty() {
            if input.trim().is_empty() && !has_unclosed_delims(&self.pending.join("\n")) {
                let block = self.pending.join("\n");
                self.pending.clear();
                let out = self.eval_block(&block);
                return self.with_pending_outputs(out);
            }
            if self.should_flush_before(input) {
                let block = self.pending.join("\n");
                self.pending.clear();
                let prev = self.eval_block(&block);
                if matches!(input.trim(), ":quit" | ":q") {
                    return ReplOutcome::Quit;
                }
                if let ReplOutcome::Output(text) = prev {
                    if !text.is_empty() {
                        self.pending_outputs.push(text);
                    }
                }
            }
        }
        if self.pending.is_empty() {
            let trimmed = input.trim();
            if trimmed.is_empty() {
                return self.with_pending_outputs(ReplOutcome::Output(String::new()));
            }
            if trimmed.starts_with(':') {
                let out = self.command(trimmed);
                return self.with_pending_outputs(out);
            }
        }
        let single_shot_multiline = self.pending.is_empty() && input.contains('\n');
        self.pending.push(input.to_string());
        let block = self.pending.join("\n");
        if is_incomplete(&block, single_shot_multiline) {
            return ReplOutcome::Incomplete;
        }
        self.pending.clear();
        let out = self.eval_block(&block);
        self.with_pending_outputs(out)
    }

    /// Completion over the session's and the prelude's names (and the
    /// command names after `:`).
    pub fn complete(&self, partial: &str) -> Vec<String> {
        if let Some(cmd) = partial.strip_prefix(':') {
            return [
                ":type",
                ":kind",
                ":browse",
                ":machines",
                ":machine",
                ":explore",
                ":trace",
                ":dot",
                ":load",
                ":reload",
                ":history",
                ":help",
                ":quit",
            ]
                .iter()
                .filter(|c| c.starts_with(&format!(":{cmd}")) || **c == partial)
                .map(|c| c.to_string())
                .collect();
        }
        self.analysis
            .completions_matching(SESSION_FILE, partial)
            .into_iter()
            .map(|c| c.label)
            .collect()
    }

    // ------------------------------------------------------- blocks

    /// The session source: the module header and every entry, each
    /// entry's lines indented into the module body.
    fn sync_session(&mut self) {
        let src = self.session_source();
        self.analysis.set_document(SESSION_FILE, &src);
    }

    /// Evaluate one complete block: declarations or an expression.
    fn eval_block(&mut self, block: &str) -> ReplOutcome {
        let decls = match self.analysis.parse_decls(SESSION_MODULE, block) {
            Ok(d) if !d.is_empty() => d,
            _ => return self.eval_expr(block),
        };
        self.eval_decls(block, &decls)
    }

    /// A block of declarations: signatures pair with their equations,
    /// bare equations get their signature synthesized by the checker
    /// (this draft's rule is that definitions state their types), and
    /// everything else enters the session directly.
    fn eval_decls(&mut self, block: &str, decls: &[ast::Decl]) -> ReplOutcome {
        let session_sigs: Vec<String> = self
            .analysis
            .parse_decls(SESSION_MODULE, &self.session_source())
            .map(|ds| {
                ds.iter()
                    .filter_map(|d| match d {
                        ast::Decl::ValueSig { name, .. } => Some(name.text.clone()),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mut sig_names: Vec<String> = Vec::new();
        let mut eq_names: Vec<String> = Vec::new();
        let mut other_names: Vec<String> = Vec::new();
        for d in decls {
            match d {
                ast::Decl::ValueSig { name, .. } => sig_names.push(name.text.clone()),
                ast::Decl::Equation { eq, .. } => eq_names.push(eq.name.text.clone()),
                ast::Decl::Data(t) => {
                    other_names.push(t.name.text.clone());
                    for c in t.ctors() {
                        other_names.push(c.name.text.clone());
                    }
                }
                ast::Decl::Codata(r) => {
                    other_names.push(r.name.text.clone());
                }
                ast::Decl::OpenData(r) => {
                    other_names.push(r.name.text.clone());
                }
                ast::Decl::TypeAlias(a) => {
                    other_names.push(a.name.text.clone());
                }
                ast::Decl::Signature(s) => {
                    other_names.push(s.name.text.clone());
                    for (m, _) in &s.methods {
                        other_names.push(m.text.clone());
                    }
                }
                ast::Decl::Instance(i) => {
                    if let Some(n) = &i.name {
                        other_names.push(n.text.clone());
                    }
                }
                ast::Decl::Foreign(f) => other_names.push(f.name.text.clone()),
                ast::Decl::Static(st) => other_names.push(st.name.text.clone()),
                ast::Decl::Prim(p) => other_names.push(p.name.text.clone()),
                ast::Decl::OpaqueType(o) => other_names.push(o.name.text.clone()),
                ast::Decl::Effect(e) => {
                    other_names.push(e.name.text.clone());
                    for (op, _) in &e.ops {
                        other_names.push(op.text.clone());
                    }
                }
                _ => {}
            }
        }
        // Equations without a signature: synthesize it through the
        // checker (only where the scheme re-states as surface syntax).
        let mut synth: Vec<String> = Vec::new();
        for (name, eq) in equations_of(decls) {
            let has_sig = sig_names.iter().any(|n| n == name)
                || self.pending_sigs.iter().any(|(n, _)| n == name)
                || session_sigs.iter().any(|n| n == name);
            if has_sig {
                continue;
            }
            match self.synthesize(name, eq) {
                Ok(sig) => synth.push(sig),
                Err(e) => {
                    let at = (eq.span.line(), eq.span.col());
                    return ReplOutcome::Output(render_error(&e, block, at));
                }
            }
        }
        // Every declaration's source text, by its start line.
        let mut starts: Vec<usize> = decls.iter().map(|d| decl_span(d).line() as usize).collect();
        starts.sort_unstable();
        let mut texts: Vec<(&ast::Decl, String)> = Vec::new();
        for d in decls.iter() {
            let start = decl_span(d).line() as usize;
            let end = starts
                .iter()
                .copied()
                .filter(|s| *s > start)
                .min()
                .unwrap_or(usize::MAX);
            let lines: Vec<&str> = block
                .lines()
                .skip(start.saturating_sub(1))
                .take(end.saturating_sub(start))
                .collect();
            texts.push((d, lines.join("\n")));
        }
        // Signatures with no equation here: hold them until the defining
        // equation arrives (a signature alone does not check).
        let mut held: Vec<(String, String)> = Vec::new();
        let mut entry_lines: Vec<String> = synth.clone();
        for (d, text) in &texts {
            if let ast::Decl::ValueSig { name, .. } = d {
                let defined = eq_names.contains(&name.text)
                    || self.pending_sigs.iter().any(|(n, _)| n == &name.text)
                    || self.session_defines(&name.text);
                if !defined {
                    held.push((name.text.clone(), text.clone()));
                    continue;
                }
            }
            entry_lines.push(text.clone());
        }
        // A pending signature joins its equation's entry.
        let mut joined_pending: Vec<String> = Vec::new();
        self.pending_sigs.retain(|(n, text)| {
            if eq_names.contains(n) {
                joined_pending.push(text.clone());
                false
            } else {
                !held.iter().any(|(h, _)| h == n)
            }
        });
        entry_lines.splice(0..0, joined_pending.iter().cloned());
        self.pending_sigs.extend(held.iter().cloned());
        let skip_lines = synth.len() + joined_pending.len();
        let joined = entry_lines.join("\n");
        if joined.trim().is_empty() {
            let noted: Vec<String> = held
                .iter()
                .map(|(n, _)| format!("noted {n} (add its definition)"))
                .collect();
            return ReplOutcome::Output(noted.join("\n"));
        }
        self.entries.push(joined);
        self.entry_skips.push(skip_lines as u32);
        self.sync_session();
        let report = self.analysis.update();
        if let Some(diag) = report
            .diagnostics
            .iter()
            .find(|d| d.severity == analysis::Severity::Error)
        {
            let rendered = render_session_diag(diag, &self.entries, &self.entry_skips);
            // Roll the failed entry back; the session stays checkable.
            self.entries.pop();
            self.entry_skips.pop();
            self.pending_sigs.retain(|(n, _)| !eq_names.contains(n) || held.iter().any(|(h, _)| h == n));
            self.sync_session();
            self.analysis.update();
            return ReplOutcome::Output(rendered);
        }
        let mut out: Vec<String> = Vec::new();
        for (name, _) in &held {
            out.push(format!("noted {name} (add its definition)"));
        }
        let mut names = other_names.clone();
        names.extend(eq_names.iter().cloned());
        names.sort();
        names.dedup();
        for name in names {
            let scheme = self
                .analysis
                .scheme_of(SESSION_MODULE, &name, analysis::SymKind::Value)
                .or_else(|| {
                    self.analysis
                        .scheme_of(SESSION_MODULE, &name, analysis::SymKind::Type)
                })
                .unwrap_or_default();
            if scheme.is_empty() {
                out.push(format!("defined {name}"));
            } else {
                out.push(format!("defined {name}: {scheme}"));
            }
        }
        if out.is_empty() {
            out.push("ok".to_string());
        }
        ReplOutcome::Output(out.join("\n"))
    }

    /// Is `name` defined (equation-bearing) in the session already?
    fn session_defines(&mut self, name: &str) -> bool {
        let entries = self.entries.clone();
        for e in entries {
            let found = self
                .analysis
                .parse_decls(SESSION_MODULE, &e)
                .map(|ds| {
                    ds.iter().any(|d| {
                        matches!(d, ast::Decl::Equation { eq, .. } if eq.name.text == name)
                    })
                })
                .unwrap_or(false);
            if found {
                return true;
            }
        }
        false
    }

    /// The signature of `name` from the equation alone: infer it with
    /// the checker (the D92 evaluator's elaboration) and re-state it as
    /// surface syntax.
    fn synthesize(&mut self, name: &str, eq: &ast::Equation) -> Result<String, String> {
        if !eq.locals.is_empty() {
            return Err(format!(
                "cannot infer the type of `{name}` (it binds `where` locals); state its signature"
            ));
        }
        if eq.guard.is_some() {
            return Err(format!("cannot infer the type of guarded definition `{name}`; state its signature"));
        }
        let term = if eq.pats.is_empty() {
            eq.body.clone()
        } else {
            ast::Term::Lam(eq.pats.clone(), Box::new(eq.body.clone()), eq.span)
        };
        let (_report, outcome) = self.analysis.update_probe_term(SESSION_MODULE, &term);
        let scheme = match outcome {
            ProbeOutcome {
                scheme: Some(s),
                error: None,
                ..
            } => s,
            ProbeOutcome { error: Some(e), .. } => {
                return Err(format!(
                    "cannot infer the type of `{name}`: {}",
                    e.message
                ))
            }
            _ => {
                return Err(format!(
                    "cannot infer the type of `{name}`; state its signature (`{name}: ...`)"
                ))
            }
        };
        if scheme.contains('$') || scheme.contains('?') {
            return Err(format!(
                "cannot infer the type of `{name}`; state its signature (`{name}: ...`)"
            ));
        }
        Ok(format!("{name}: {scheme}"))
    }

    /// An expression block: evaluate it through the D92 evaluator.
    fn eval_expr(&mut self, block: &str) -> ReplOutcome {
        if let Err(e) = self.analysis.parse_expr(SESSION_MODULE, block) {
            let at = e.span.map(|s| (s.line(), s.col())).unwrap_or((1, 1));
            return ReplOutcome::Output(render_error(&e.message, block, at));
        }
        let (report, outcome) = self.analysis.update_probe(SESSION_MODULE, block);
        if let Some(e) = &outcome.error {
            return ReplOutcome::Output(render_error(
                &e.message,
                block,
                e.span.map(|s| (s.line(), s.col())).unwrap_or((1, 1)),
            ));
        }
        if let Some(diag) = report
            .diagnostics
            .iter()
            .find(|d| d.severity == analysis::Severity::Error)
        {
            return ReplOutcome::Output(render_session_diag(diag, &self.entries, &self.entry_skips));
        }
        if outcome.value.is_none() && outcome.eval_error.is_some() {
            if let Some(rendered) = self.runtime_eval(block, &outcome) {
                return ReplOutcome::Output(rendered);
            }
        }
        match outcome {
            ProbeOutcome {
                value: Some(v),
                scheme: Some(s),
                ..
            } => ReplOutcome::Output(format!("{v}: {s}")),
            ProbeOutcome {
                value: None,
                scheme: Some(s),
                eval_error,
                ..
            } => {
                let mut out = format!("it: {s}");
                if let Some(err) = eval_error {
                    out.push('\n');
                    out.push_str(&format!("error: {err}"));
                }
                ReplOutcome::Output(out)
            }
            _ => ReplOutcome::Output("error: the expression does not elaborate".to_string()),
        }
    }

    /// D92 is the fast path. Foreign calls, effects, and a few runtime-only
    /// constructs need target code, so a failed probe falls back to a
    /// temporary native program that imports the session and executes the
    /// expression. Successful stdout is the REPL's answer; a failed build
    /// keeps the original evaluator diagnostic.
    fn runtime_eval(&self, block: &str, outcome: &ProbeOutcome) -> Option<String> {
        let ty = outcome.ty.as_ref()?;
        let scheme = outcome.scheme.as_deref()?;
        let mode = RuntimePrint::of(ty)?;
        let workspace = tempfile::tempdir().ok()?;
        copy_cinch_sources(&self.root, workspace.path());
        fs::write(workspace.path().join("ReplSession.cinch"), self.session_source()).ok()?;
        let expression = indent_expr(block, 6);
        let body = match mode {
            RuntimePrint::Show => format!(
                "    let value = (\n{expression}\n    )\n    \
                 in let written = ioWrite (string-to-bytes (string-concat (show value) \"\\n\"))\n       \
                 in 0"
            ),
            RuntimePrint::Unit => format!(
                "    let _ = (\n{expression}\n    )\n    \
                 in let written = ioWrite (string-to-bytes \"()\\n\")\n       in 0"
            ),
            RuntimePrint::Bytes => format!(
                "    let value = (\n{expression}\n    )\n    \
                 in let written = ioWrite value\n       \
                 in let newline = ioWrite (string-to-bytes \"\\n\")\n          in 0"
            ),
            RuntimePrint::Opaque => format!(
                "    let _ = ignore (\n{expression}\n    )\n    \
                 in let written = ioWrite (string-to-bytes \"<value>\\n\")\n       in 0"
            ),
        };
        let mut imports = Vec::new();
        let mut seen = HashSet::new();
        for entry in &self.entries {
            for line in entry.lines() {
                let Some(rest) = line.trim_start().strip_prefix("import ") else {
                    continue;
                };
                let rest = rest.trim();
                let name = rest.split_whitespace().next().unwrap_or(rest);
                if !name.is_empty() && seen.insert(name.to_string()) {
                    imports.push(format!("  import {rest}"));
                }
            }
        }
        if seen.insert("text/show".to_string()) {
            imports.push("  import text/show".to_string());
        }
        if seen.insert(SESSION_MODULE.to_string()) {
            imports.push(format!("  import {SESSION_MODULE}"));
        }
        let main = format!(
            "module repl-probe\n{}\n\n  \
             main: [IO r] Int\n  main =\n{body}\n",
            imports.join("\n")
        );
        fs::write(workspace.path().join("ReplProbe.cinch"), main).ok()?;
        let probe = workspace.path().join("ReplProbe.cinch");
        // A build with embedded ORC runs the probe through LLJIT; the
        // default build keeps the native compile-and-link path. The
        // subcommand check is compile-time, so a plain build never pays
        // for an attempted JIT invocation.
        #[cfg(feature = "jit")]
        let subcommand = "jit";
        #[cfg(not(feature = "jit"))]
        let subcommand = "run";
        let mut command = Command::new(&self.compiler);
        command
            .arg(subcommand)
            .arg(probe)
            .current_dir(&self.root)
            .env("CINCH_STORE", &self.runtime_store);
        let (success, stdout, stderr, timed_out) =
            run_with_timeout(command, Duration::from_secs(60))?;
        if timed_out {
            return Some("error: runtime evaluation timed out after 60s".to_string());
        }
        if !success {
            let detail = stderr.trim();
            return if detail.is_empty() {
                None
            } else {
                Some(format!("error: runtime evaluation failed\n{detail}"))
            };
        }
        let text = stdout.trim_end_matches(['\n', '\r']);
        Some(format!("{text}: {scheme}"))
    }

    /// Load a project as one transaction. A missing import, a parse failure,
    /// or a check error restores the previous workspace and session imports.
    fn load(&mut self, arg: &str) -> ReplOutcome {
        if arg.is_empty() {
            return ReplOutcome::Output("usage: :load <file>".to_string());
        }
        let previous_root = self.analysis.root().to_path_buf();
        let previous_files = self.analysis.files();
        let previous_texts: Vec<(String, String)> = previous_files
            .iter()
            .filter(|file| *file != SESSION_FILE)
            .filter_map(|file| {
                self.analysis
                    .document(file)
                    .map(|text| (file.clone(), text.to_string()))
            })
            .collect();
        let previous_keys: HashSet<String> = previous_files.into_iter().collect();
        let entry_count = self.entries.len();
        match self.analysis.load_project(arg) {
            Ok(loaded) => {
                self.root = self.analysis.root().to_path_buf();
                for m in &loaded {
                    let imp = format!("import {m}");
                    if !self.entries.iter().any(|e| e.trim() == imp) {
                        self.entries.push(imp);
                    }
                }
                self.sync_session();
                let report = self.analysis.update();
                let errors: Vec<String> = report
                    .diagnostics
                    .iter()
                    .filter(|d| d.severity == analysis::Severity::Error)
                    .map(|d| format!("{}:{}: {}", d.file, d.line, d.message))
                    .collect();
                if !errors.is_empty() {
                    self.entries.truncate(entry_count);
                    self.restore_workspace(&previous_root, &previous_keys, &previous_texts);
                    return ReplOutcome::Output(format!(
                        "error: load failed; kept the previous checked session\n{}",
                        errors.join("\n")
                    ));
                }
                let mut out = vec![format!(
                    "loaded {}",
                    self.analysis.rel_path(std::path::Path::new(arg))
                )];
                for m in &loaded {
                    out.push(format!("rechecked {m}"));
                }
                ReplOutcome::Output(out.join("\n"))
            }
            Err(e) => {
                self.restore_workspace(&previous_root, &previous_keys, &previous_texts);
                ReplOutcome::Output(format!(
                    "error: {e}; kept the previous checked session"
                ))
            }
        }
    }

    fn restore_workspace(
        &mut self,
        root: &Path,
        keys: &HashSet<String>,
        texts: &[(String, String)],
    ) {
        for file in self.analysis.files() {
            if !keys.contains(&file) {
                self.analysis.remove_document(&file);
            }
        }
        for (file, text) in texts {
            self.analysis.set_document(file, text);
        }
        self.analysis.set_root(root.to_path_buf());
        self.root = root.to_path_buf();
        self.sync_session();
        let _ = self.analysis.update();
    }

    /// Re-read the project. If the new revision does not check, restore
    /// the previous in-memory revision instead of leaving the session
    /// evaluating against a half-replaced interface chain.
    fn reload(&mut self) -> ReplOutcome {
        let previous: Vec<(String, String)> = self
            .analysis
            .files()
            .into_iter()
            .filter(|file| file != SESSION_FILE)
            .filter_map(|file| {
                self.analysis
                    .document(&file)
                    .map(|text| (file, text.to_string()))
            })
            .collect();
        if let Err(e) = self.analysis.reload_from_disk() {
            for (file, text) in &previous {
                self.analysis.set_document(file, text);
            }
            let _ = self.analysis.update();
            return ReplOutcome::Output(format!(
                "error: reload failed; kept the previous checked session\n{e}"
            ));
        }
        let report = self.analysis.update();
        let errors: Vec<String> = report
            .diagnostics
            .iter()
            .filter(|d| d.severity == analysis::Severity::Error)
            .map(|d| format!("{}:{}: {}", d.file, d.line, d.message))
            .collect();
        if !errors.is_empty() {
            for (file, text) in &previous {
                self.analysis.set_document(file, text);
            }
            let restored = self.analysis.update();
            let mut out = vec![
                "error: reload failed; kept the previous checked session".to_string(),
            ];
            out.extend(errors);
            for d in restored.diagnostics.iter() {
                if d.severity == analysis::Severity::Error {
                    out.push(format!(
                        "error: previous session also fails: {}:{}: {}",
                        d.file, d.line, d.message
                    ));
                }
            }
            return ReplOutcome::Output(out.join("\n"));
        }
        let mut out: Vec<String> = Vec::new();
        for m in &report.rechecked {
            out.push(format!("rechecked {m}"));
        }
        if out.is_empty() {
            out.push("ok".to_string());
        }
        ReplOutcome::Output(out.join("\n"))
    }

    // ------------------------------------------------------- commands

    fn command(&mut self, cmd: &str) -> ReplOutcome {
        let (name, arg) = match cmd.split_once(' ') {
            Some((n, a)) => (n, a.trim()),
            None => (cmd, ""),
        };
        match name {
            ":type" | ":t" => {
                if arg.is_empty() {
                    return ReplOutcome::Output("usage: :type <expression>".to_string());
                }
                let (report, outcome) = self.analysis.update_probe(SESSION_MODULE, arg);
                if let Some(e) = &outcome.error {
                    return ReplOutcome::Output(render_error(
                        &e.message,
                        arg,
                        e.span.map(|s| (s.line(), s.col())).unwrap_or((1, 1)),
                    ));
                }
                if let Some(diag) = report
                    .diagnostics
                    .iter()
                    .find(|d| d.severity == analysis::Severity::Error)
                {
                    return ReplOutcome::Output(render_session_diag(
                        diag,
                        &self.entries,
                        &self.entry_skips,
                    ));
                }
                match outcome.scheme {
                    Some(s) => ReplOutcome::Output(s),
                    None => ReplOutcome::Output("error: the expression does not elaborate".to_string()),
                }
            }
            ":kind" | ":k" => {
                if arg.is_empty() {
                    return ReplOutcome::Output("usage: :kind <type>".to_string());
                }
                match self.analysis.kind_of(arg) {
                    Some(k) => ReplOutcome::Output(format!("{arg}: {k}")),
                    None => ReplOutcome::Output(format!("error: no type or class named {arg}")),
                }
            }
            ":browse" | ":b" => {
                let mut modules: Vec<String> = Vec::new();
                if arg.is_empty() {
                    modules.push(SESSION_MODULE.to_string());
                    for m in self.analysis.modules() {
                        if m != SESSION_MODULE {
                            modules.push(m);
                        }
                    }
                } else {
                    modules.push(arg.to_string());
                }
                let mut out: Vec<String> = Vec::new();
                for m in modules {
                    for (n, t) in self.analysis.browse(&m) {
                        out.push(format!("{n}: {t}"));
                    }
                }
                ReplOutcome::Output(out.join("\n"))
            }
            ":machines" | ":m" => {
                let ms = self.analysis.machines();
                if ms.is_empty() {
                    return ReplOutcome::Output("no `machine` declarations loaded".to_string());
                }
                let lines: Vec<String> = ms
                    .iter()
                    .map(|m| {
                        let pass = m.contracts.iter().filter(|c| c.passed).count();
                        let total = m.contracts.len();
                        let cap = if m.capped { " [CAPPED]" } else { "" };
                        format!(
                            "{}.{} ({} states, {} edges, {} deadlocks, {}/{} contracts ok){cap}",
                            m.module,
                            m.name,
                            m.states.len(),
                            m.edge_count(),
                            m.deadlocks.len(),
                            pass,
                            total
                        )
                    })
                    .collect();
                ReplOutcome::Output(lines.join("\n"))
            }
            ":machine" => {
                if arg.is_empty() {
                    return ReplOutcome::Output("usage: :machine <MachineName>".to_string());
                }
                match self.analysis.find_machine(arg) {
                    Some(m) => ReplOutcome::Output(m.format_summary()),
                    None => ReplOutcome::Output(format!("error: no machine named {arg}")),
                }
            }
            ":explore" => {
                let mut parts = arg.split_whitespace();
                let Some(mname) = parts.next() else {
                    return ReplOutcome::Output("usage: :explore <MachineName> [stateId]".to_string());
                };
                let state_id = match parts.next() {
                    None => 0usize,
                    Some(s) => match s.parse::<usize>() {
                        Ok(n) => n,
                        Err(_) => {
                            return ReplOutcome::Output(format!(
                                "error: invalid state index `{s}` (expected non-negative integer)"
                            ));
                        }
                    },
                };
                let Some(m) = self.analysis.find_machine(mname) else {
                    return ReplOutcome::Output(format!("error: no machine named {mname}"));
                };
                match m.format_state(state_id) {
                    Some(out) => ReplOutcome::Output(out),
                    None => ReplOutcome::Output(format!(
                        "error: state #{state_id} out of range (0..{})",
                        m.states.len()
                    )),
                }
            }
            ":trace" => {
                let mut parts = arg.split_whitespace();
                let Some(mname) = parts.next() else {
                    return ReplOutcome::Output(
                        "usage: :trace <MachineName> <stateId | deadlock>".to_string(),
                    );
                };
                let Some(target_arg) = parts.next() else {
                    return ReplOutcome::Output(
                        "usage: :trace <MachineName> <stateId | deadlock>".to_string(),
                    );
                };
                let Some(m) = self.analysis.find_machine(mname) else {
                    return ReplOutcome::Output(format!("error: no machine named {mname}"));
                };
                let target = if target_arg == "deadlock" {
                    match m.deadlocks.first().copied() {
                        Some(d) => d,
                        None => {
                            return ReplOutcome::Output(format!(
                                "machine `{}` has no reachable deadlocks",
                                m.name
                            ));
                        }
                    }
                } else {
                    match target_arg.parse::<usize>() {
                        Ok(n) => n,
                        Err(_) => {
                            return ReplOutcome::Output(format!(
                                "error: expected state index or `deadlock`, got `{target_arg}`"
                            ));
                        }
                    }
                };
                match m.format_trace_to(target) {
                    Some(trace) => ReplOutcome::Output(format!(
                        "Shortest trace in `{}` to state #{target}:\n{trace}",
                        m.name
                    )),
                    None => ReplOutcome::Output(format!(
                        "error: state #{target} out of range (0..{})",
                        m.states.len()
                    )),
                }
            }
            ":dot" => {
                if arg.is_empty() {
                    return ReplOutcome::Output("usage: :dot <MachineName>".to_string());
                }
                match self.analysis.find_machine(arg) {
                    Some(m) => ReplOutcome::Output(m.to_dot()),
                    None => ReplOutcome::Output(format!("error: no machine named {arg}")),
                }
            }
            ":load" | ":l" => self.load(arg),
            ":reload" | ":r" => self.reload(),
            ":history" | ":hist" => {
                let out: Vec<String> = self
                    .history
                    .iter()
                    .enumerate()
                    .map(|(i, h)| format!("{}: {h}", i + 1))
                    .collect();
                ReplOutcome::Output(out.join("\n"))
            }
            ":help" | ":h" | "?" => ReplOutcome::Output(
                ":type <expr>, :kind <type>, :browse [module], :machines, :machine <Name>, :explore <Name> [id], :trace <Name> <id|deadlock>, :dot <Name>, :load <file>, :reload, :history, :quit"
                    .to_string(),
            ),
            ":quit" | ":q" => ReplOutcome::Quit,
            other => ReplOutcome::Output(format!("error: unknown command {other}")),
        }
    }
}

// ------------------------------------------------------- helpers

/// The session source: one module whose body is every entry.
fn session_source(entries: &[String]) -> String {
    let mut out = format!("module {SESSION_MODULE}\n");
    for e in entries {
        for line in e.lines() {
            out.push_str("  ");
            out.push_str(line);
            out.push('\n');
        }
        if e.lines().next().is_none() {
            out.push('\n');
        }
    }
    out
}

/// The equations of a declaration block: `(name, equation)`.
fn equations_of<'a>(decls: &'a [ast::Decl]) -> Vec<(&'a String, &'a ast::Equation)> {
    decls
        .iter()
        .filter_map(|d| match d {
            ast::Decl::Equation { eq, .. } => Some((&eq.name.text, eq.as_ref())),
            _ => None,
        })
        .collect()
}

/// A session diagnostic, mapped back through the entries to the input
/// that produced it (line and column in that input's coordinates).
fn render_session_diag(
    diag: &analysis::Diag,
    entries: &[String],
    skips: &[u32],
) -> String {
    // The session source is the header line plus every indented entry
    // line; walk the entries to find the input the span belongs to.
    let mut base = 2u32; // first entry line
    let mut which = 0usize;
    let mut within = diag.line;
    for (i, e) in entries.iter().enumerate() {
        let lines = e.lines().count().max(1) as u32;
        if diag.line < base + lines || i + 1 == entries.len() {
            which = i;
            within = diag.line.saturating_sub(base) + 1;
            break;
        }
        base += lines;
    }
    let entry = entries.get(which).map(|s| s.as_str()).unwrap_or("");
    let skip = skips.get(which).copied().unwrap_or(0);
    let within = within.saturating_sub(skip);
    let col = diag.col.saturating_sub(2);
    let src = entry
        .lines()
        .nth(within.saturating_sub(1) as usize)
        .unwrap_or("");
    format!(
        "error: {}\n  at {}:{}\n  {}\n  {}^",
        diag.message,
        within,
        col,
        src,
        " ".repeat(col.saturating_sub(1) as usize),
    )
}

/// A declaration's start span (its first line).
#[crate::grows_stack]
fn decl_span(d: &ast::Decl) -> Span {
    match d {
        ast::Decl::ValueSig { span, .. } => *span,
        ast::Decl::Equation { eq, .. } => eq.span,
        ast::Decl::Data(t) => t.span,
        ast::Decl::Codata(r) => r.span,
        ast::Decl::TypeAlias(a) => a.span,
        ast::Decl::OpenData(o) => o.span,
        ast::Decl::Extend(e) => e.span,
        ast::Decl::Signature(s) => s.span,
        ast::Decl::Instance(i) => i.span,
        ast::Decl::Foreign(f) => f.span,
        ast::Decl::Static(st) => st.span,
        ast::Decl::Prim(p) => p.span,
        ast::Decl::OpaqueType(o) => o.span,
        ast::Decl::TypeFamily(tf) => tf.span,
        ast::Decl::TypeInstance(ti) => ti.span,
        ast::Decl::Effect(e) => e.span,
        ast::Decl::Import(i) => i.span,
        ast::Decl::Attributed { inner, .. } => decl_span(inner),
        _ => Span::new(1, 1),
    }
}

fn has_unclosed_delims(block: &str) -> bool {
    let tokens = match lexer::lex(block) {
        Ok(t) => t,
        Err(e) => {
            let last = block.lines().count() as u32;
            return e.span.map(|s| s.line() >= last.max(1)).unwrap_or(false);
        }
    };
    let mut depth = 0i64;
    for t in &tokens {
        match t.tok {
            Tok::LParen | Tok::LBracket | Tok::LBrace | Tok::LQuote => depth += 1,
            Tok::RParen | Tok::RBracket | Tok::RBrace | Tok::RQuote => depth -= 1,
            _ => {}
        }
    }
    depth > 0
}

fn is_forced_continuation_tok(tok: &Tok) -> bool {
    matches!(
        tok,
        Tok::Where
            | Tok::Of
            | Tok::Do
            | Tok::Then
            | Tok::Else
            | Tok::In
            | Tok::Equals
            | Tok::Arrow
            | Tok::Darrow
            | Tok::Colon
            | Tok::LArrow
            | Tok::LArrowOpt
            | Tok::Comma
            | Tok::Pipe
            | Tok::Op(_)
            | Tok::LParen
            | Tok::LBracket
            | Tok::LBrace
            | Tok::LQuote
            | Tok::Forall
            | Tok::Let
            | Tok::Letrec
            | Tok::If
            | Tok::Case
            | Tok::Handle
            | Tok::With
            | Tok::Signature
            | Tok::Data
            | Tok::Codata
            | Tok::Effect
            | Tok::Instance
            | Tok::Import
            | Tok::Export
            | Tok::Opaque
    ) || matches!(
        tok,
        Tok::VarId(s) if matches!(s.as_str(), "named" | "open" | "extend" | "handler" | "machine" | "deriving")
    )
}

fn ends_with_forced_continuation(block: &str) -> bool {
    let Ok(tokens) = lexer::lex(block) else {
        return false;
    };
    tokens
        .iter()
        .rev()
        .find(|t| t.tok != Tok::Eof)
        .is_some_and(|t| is_forced_continuation_tok(&t.tok))
}

fn starts_with_line_continuation(input: &str) -> bool {
    let trimmed = input.trim_start();
    if trimmed.starts_with(['|', ')', ']', '}'])
        || trimmed.starts_with("->")
        || trimmed.starts_with("=>")
    {
        return true;
    }
    let word = trimmed
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-' && c != '\'')
        .next()
        .unwrap_or("");
    matches!(word, "in" | "then" | "else" | "where" | "with" | "deriving")
}

fn has_open_data_or_codata(tokens: &[lexer::Token], is_multiline: bool) -> bool {
    let mut i = 0usize;
    while matches!(tokens.get(i).map(|t| &t.tok), Some(Tok::Attr { .. })) {
        i += 1;
    }
    let Some(first) = tokens.get(i).map(|t| &t.tok) else {
        return false;
    };
    let is_data_like = matches!(first, Tok::Data)
        || (matches!(first, Tok::VarId(s) if s == "open")
            && matches!(tokens.get(i + 1).map(|t| &t.tok), Some(Tok::Data)))
        || matches!(first, Tok::VarId(s) if s == "extend");
    if is_data_like {
        let mut depth = 0i64;
        let mut has_body = false;
        let mut has_pipe = false;
        for t in &tokens[i..] {
            match t.tok {
                Tok::LParen | Tok::LBracket | Tok::LBrace => depth += 1,
                Tok::RParen | Tok::RBracket | Tok::RBrace => depth -= 1,
                Tok::Equals if depth == 0 => {
                    has_body = true;
                    break;
                }
                Tok::Pipe if depth == 0 => {
                    has_pipe = true;
                }
                _ => {}
            }
        }
        if !has_body && !has_pipe {
            return true;
        }
        if has_pipe && is_multiline {
            return true;
        }
        return false;
    }
    if matches!(first, Tok::Codata) {
        let mut depth = 0i64;
        for t in &tokens[i..] {
            match t.tok {
                Tok::LParen | Tok::LBracket | Tok::LBrace => depth += 1,
                Tok::RParen | Tok::RBracket | Tok::RBrace => depth -= 1,
                Tok::Equals if depth == 0 => return false,
                _ => {}
            }
        }
        return true;
    }
    false
}

/// Is the block unfinished: an open delimiter, an open Draft 0.3 layout block
/// or `where`-less header, a trailing operator or keyword, or a literal cut off
/// at the end?
fn is_incomplete(block: &str, single_shot_multiline: bool) -> bool {
    let raw_tokens = match lexer::lex(block) {
        Ok(t) => t,
        Err(e) => {
            // A lexical error at the block's last line is an unfinished
            // literal; anywhere else is a real error.
            let last = block.lines().count() as u32;
            return e.span.map(|s| s.line() >= last.max(1)).unwrap_or(false);
        }
    };
    let mut depth = 0i64;
    for t in &raw_tokens {
        match t.tok {
            Tok::LParen | Tok::LBracket | Tok::LBrace | Tok::LQuote => depth += 1,
            Tok::RParen | Tok::RBracket | Tok::RBrace | Tok::RQuote => depth -= 1,
            _ => {}
        }
    }
    if depth > 0 {
        return true;
    }
    let last_raw = raw_tokens
        .iter()
        .rev()
        .find(|t| t.tok != Tok::Eof)
        .map(|t| &t.tok);
    if last_raw.is_some_and(is_forced_continuation_tok) {
        return true;
    }
    let is_multiline = block.contains('\n');
    let (layout_tokens, open_layout) = match crate::layout::layout_with_open_state(raw_tokens.clone()) {
        Ok(res) => res,
        Err(_) => return false,
    };
    if !single_shot_multiline && (open_layout || has_open_data_or_codata(&raw_tokens, is_multiline)) {
        return true;
    }
    if single_shot_multiline && has_open_data_or_codata(&raw_tokens, false) {
        return true;
    }
    let last = layout_tokens
        .iter()
        .rev()
        .find(|t| t.tok != Tok::Eof && !t.virtual_)
        .map(|t| &t.tok);
    last.is_some_and(is_forced_continuation_tok)
}

/// An error with its source span, in block coordinates: the offending
/// line and a caret under the column.
fn render_error(message: &str, block: &str, at: (u32, u32)) -> String {
    let (line, col) = at;
    let mut out = format!("error: {message}\n  at {line}:{col}");
    if let Some(src) = block.lines().nth(line.saturating_sub(1) as usize) {
        out.push('\n');
        out.push_str("  ");
        out.push_str(src);
        out.push('\n');
        out.push_str("  ");
        for _ in 1..col {
            out.push(' ');
        }
        out.push('^');
    }
    out
}

/// Start the REPL. A terminal gets the full-screen TUI; a pipe gets the
/// same session loop without prompts, which keeps scripted transcripts
/// usable and testable.
#[crate::grows_stack]
pub fn run() -> io::Result<()> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    if stdin.is_terminal() && stdout.is_terminal() {
        #[cfg(not(target_os = "wasi"))]
        return crate::repl_tui::run();
    }
    run_with_root(
        std::env::current_dir().unwrap_or_default(),
        &mut stdin.lock(),
        &mut stdout.lock(),
        false,
    )
}

/// Drive a plain REPL from an arbitrary reader and writer.
pub fn run_with_root(
    root: impl AsRef<std::path::Path>,
    reader: &mut impl BufRead,
    writer: &mut impl Write,
    interactive: bool,
) -> io::Result<()> {
    let mut repl = Repl::with_root(root);
    run_with_repl(&mut repl, reader, writer, interactive)
}

fn run_with_repl(
    repl: &mut Repl,
    reader: &mut impl BufRead,
    writer: &mut impl Write,
    interactive: bool,
) -> io::Result<()> {
    if interactive {
        writeln!(writer, "Cinch REPL. :help for commands, :quit to exit.")?;
    }
    let mut continuation = false;
    loop {
        if interactive {
            writer.write_all(if continuation { b"...> " } else { b"cinch> " })?;
            writer.flush()?;
        }
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            if let Some(ReplOutcome::Output(text)) = repl.flush_pending() {
                if !text.is_empty() {
                    writeln!(writer, "{text}")?;
                }
            }
            writer.flush()?;
            break;
        }
        let line_input = line.trim_end_matches(['\n', '\r']);
        if repl.should_flush_before(line_input) {
            if let Some(ReplOutcome::Output(prev)) = repl.flush_pending() {
                if !prev.is_empty() {
                    writeln!(writer, "{prev}")?;
                }
            }
            continuation = false;
        }
        match repl.eval(line_input) {
            ReplOutcome::Output(text) => {
                if !text.is_empty() {
                    writeln!(writer, "{text}")?;
                }
                continuation = repl.has_pending();
            }
            ReplOutcome::Incomplete => continuation = true,
            ReplOutcome::Quit => break,
        }
        writer.flush()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn test_repl() -> Repl {
        let base = crate::parser::FixityTable::new();
        let src = "module prelude\n  export (+), (==)\n  infixl 6 +\n  infix 4 ==\n  (+): Int -> Int -> Int\n  (+) x _ = x\n  (==): Int -> Int -> Bool\n  (==) _ _ = True\nmodule effect/sequencing\n  export DirectSequencing, pure, bind\n  signature DirectSequencing\n    pure: forall a. a -> a\n    bind: forall a b ef. a -> (a -> [..ef] b) -> [..ef] b\n  instance DirectSequencing\n    pure x = x\n    bind v k = k v\n";
        let toks = crate::layout::layout(lexer::lex(src).unwrap()).unwrap();
        let parsed = crate::parser::parse_modules_with_root(
            &toks,
            "prelude",
            &base,
            &std::collections::HashMap::new(),
        )
        .unwrap();
        let mut analysis = Analysis::new(".");
        analysis.set_test_prelude(crate::driver::PreludeSources {
            modules: parsed.modules,
            fixities: parsed.fixities,
            exported_fixities: parsed.exported_fixities,
            base,
        });
        let runtime_store = std::env::temp_dir().join(format!(
            "cinch-repl-unit-test-{}",
            std::process::id()
        ));
        let mut repl = Repl {
            analysis,
            entries: Vec::new(),
            entry_skips: Vec::new(),
            pending_sigs: Vec::new(),
            pending: Vec::new(),
            pending_outputs: Vec::new(),
            history: Vec::new(),
            root: PathBuf::from("."),
            compiler: PathBuf::from("cinch"),
            runtime_store,
        };
        repl.sync_session();
        repl
    }

    #[test]
    fn repl_type_and_browse_use_draft_03_syntax_without_lbrace_error() {
        let mut repl = test_repl();
        assert!(matches!(repl.eval("id: forall {r: Region} a. a -> a"), ReplOutcome::Output(_)));
        assert!(matches!(repl.eval("id x = x"), ReplOutcome::Output(_)));
        assert!(matches!(repl.eval("data Box a\n  | MkBox a"), ReplOutcome::Output(_)));

        let ty_id = match repl.eval(":type id") {
            ReplOutcome::Output(s) => s,
            other => panic!("unexpected :type id outcome: {other:?}"),
        };
        assert!(!ty_id.contains("LBrace") && !ty_id.contains("error:"), "{ty_id}");

        let ty_app = match repl.eval(":type id @Int") {
            ReplOutcome::Output(s) => s,
            other => panic!("unexpected :type id @Int outcome: {other:?}"),
        };
        assert!(ty_app.contains("Int -> Int"), "{ty_app}");

        let browsed = match repl.eval(":browse") {
            ReplOutcome::Output(s) => s,
            other => panic!("unexpected :browse outcome: {other:?}"),
        };
        assert!(!browsed.contains("::"), "unexpected Draft 0.2 `::` in :browse: {browsed}");
        assert!(browsed.contains("type Box a: Type"), "{browsed}");
    }

    #[test]
    fn repl_instance_diag_does_not_underflow_and_spj_signature_succeeds() {
        let mut repl = test_repl();
        // Previously panicked at `diag.line - base + 1` when `analysis.update()`
        // emitted a diagnostic with `diag.line < 2` (missing `Eq`).
        let outcome = repl.eval("instance Eq Int { eq x y = x == y }");
        assert!(matches!(outcome, ReplOutcome::Output(_)), "{outcome:?}");

        // SPJ single-line signature + instance should evaluate cleanly.
        let sig_out = match repl.eval("signature Eq a { eq: a -> a -> Bool }") {
            ReplOutcome::Output(s) => s,
            other => panic!("unexpected signature outcome: {other:?}"),
        };
        assert!(sig_out.contains("defined Eq"), "{sig_out}");
        assert!(sig_out.contains("defined eq"), "{sig_out}");

        let inst_out = match repl.eval("instance Eq Int { eq x y = x == y }") {
            ReplOutcome::Output(s) => s,
            other => panic!("unexpected instance outcome: {other:?}"),
        };
        assert!(!inst_out.contains("error:"), "{inst_out}");
    }

    #[test]
    fn repl_line_by_line_draft_03_multiline_blocks_and_immediate_single_lines() {
        let mut repl = test_repl();
        // Single-line inputs must evaluate immediately without waiting for a blank line.
        assert_eq!(repl.eval("42"), ReplOutcome::Output("42: Int".to_string()));
        let ty_out = match repl.eval(":type 42") {
            ReplOutcome::Output(s) => s,
            other => panic!("unexpected :type 42: {other:?}"),
        };
        assert_eq!(ty_out, "Int");

        // Line-by-line Draft 0.3 `data`, `signature`, `instance`, `case`, `do` via `run_with_repl`.
        let script = "\
data Box a
  | MkBox a
signature Eq a
  eq: a -> a -> Bool
instance Eq Int
  eq x y = x == y
case True of
  True -> 1
  False -> 2
do
  let a = 1
  a + 2
:browse
:quit
";
        let mut input = Cursor::new(script);
        let mut output = Vec::new();
        run_with_repl(&mut repl, &mut input, &mut output, false).unwrap();
        let text = String::from_utf8(output).unwrap();
        assert!(!text.contains("error:"), "unexpected error in transcript:\n{text}");
        assert!(text.contains("defined Box: Type -> Type"), "{text}");
        assert!(text.contains("defined MkBox: a -> Box a"), "{text}");
        assert!(text.contains("defined Eq:"), "{text}");
        assert!(text.contains("Eq: signature Eq a"), "{text}");
        assert!(text.contains("defined eq:"), "{text}");
        assert_eq!(text.matches("1: Int").count(), 2, "{text}");

        // Blank-line termination also flushes a buffered block cleanly.
        let mut repl2 = test_repl();
        let script2 = "data Color\n  | Red\n  | Blue\n\n42\n:quit\n";
        let mut input2 = Cursor::new(script2);
        let mut output2 = Vec::new();
        run_with_repl(&mut repl2, &mut input2, &mut output2, false).unwrap();
        let text2 = String::from_utf8(output2).unwrap();
        assert!(!text2.contains("error:"), "unexpected error in blank-line transcript:\n{text2}");
        assert!(text2.contains("defined Color:"), "{text2}");
        assert!(text2.contains("defined Red: Color"), "{text2}");
        assert!(text2.contains("42: Int"), "{text2}");
    }
}
