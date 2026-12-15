//! Per-file conversion: module header, dedent, and the ordered rewrite passes.

use std::collections::HashMap;

use crate::blocks::rewrite_blocks;
use crate::colons::{join_leading_colons, pass_colon, rewrite_leading_rows};
use crate::imports::rewrite_import_export;
use crate::lines::rewrite_line;
use crate::mask::{code_mask, count_code_word, MaskState};
use crate::rename::RenameMap;

pub(crate) struct FileCtx {
    /// Qualifier spelling -> Draft 0.3 module path (aliases, last segments,
    /// full dotted names of this file's imports).
    pub(crate) quals: HashMap<String, String>,
    /// Old dotted module name of each import, for full-path qualification.
    pub(crate) full: HashMap<String, String>,
    /// Names the completed parameter groups of the declaration being
    /// rewritten already bind (see `lines::completed_binders`): a refinement
    /// predicate may not take one of them as its binder.
    pub(crate) sig_binders: Vec<String>,
    /// Indent of that declaration's head line.
    pub(crate) sig_indent: Option<usize>,
    report: Vec<String>,
    file: String,
    /// Original lines removed above the current text (the root `module`
    /// header), so report entries name the source's own line numbers.
    line_offset: usize,
}

impl FileCtx {
    pub(crate) fn new(file: String) -> FileCtx {
        FileCtx {
            quals: HashMap::new(),
            full: HashMap::new(),
            sig_binders: Vec::new(),
            sig_indent: None,
            report: Vec::new(),
            file,
            line_offset: 0,
        }
    }

    pub(crate) fn note(&mut self, line_no: usize, construct: &str, detail: &str) {
        self.report.push(format!(
            "{}:{}: {}: {}",
            self.file,
            line_no + self.line_offset,
            construct,
            detail
        ));
    }
}

pub(crate) fn indent_of(l: &str) -> usize {
    l.len() - l.trim_start_matches(' ').len()
}

pub(crate) fn is_blank_or_comment(l: &str) -> bool {
    let t = l.trim_start();
    t.is_empty() || t.starts_with("--")
}

/// Convert one Draft 0.2 source file. `rel` is the repo-relative old path
/// (used for report entries and for the map's target path).

pub(crate) fn convert_file(src: &str, rel: &str, map: &RenameMap) -> (String, Vec<String>) {
    let mut ctx = FileCtx::new(rel.to_string());
    let mut lines: Vec<String> = src.split('\n').map(|l| l.to_string()).collect();
    // A trailing newline yields one empty element; drop it and re-add later.
    let trailing_newline = src.ends_with('\n');
    if trailing_newline {
        lines.pop();
    }

    // ---- 1. Module header: drop the root `module X where` + dedent, or
    //         rename every `module X` (nested / multi-module file).
    let module_lines: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| {
            let t = l.trim_start();
            t.starts_with("module ") && !t.starts_with("module (")
        })
        .map(|(i, _)| i)
        .collect();
    let root_only = module_lines.len() == 1;
    let mut dedent = 0usize;
    if root_only {
        let i = module_lines[0];
        let indent = lines[i].len() - lines[i].trim_start().len();
        let header = lines[i].clone();
        let (name, params) = parse_module_header(&header).unwrap_or((None, None));
        if indent == 0 && params.is_none() {
            lines.remove(i);
            ctx.line_offset = 1;
            dedent = min_indent(&lines);
        } else if let Some(p) = params {
            // Parameterized root: keep `module (params)` at column 1.
            let mut new = String::from("module (");
            new.push_str(&p);
            new.push(')');
            lines[i] = new;
            dedent = min_indent(&lines[i + 1..]);
        } else {
            // Indented single module: still the root header.
            lines.remove(i);
            ctx.line_offset = 1;
            dedent = min_indent(&lines);
        }
        let _ = name;
    } else {
        for &i in &module_lines {
            lines[i] = rename_module_line(&lines[i], map, false);
        }
    }
    if dedent > 0 {
        for l in lines.iter_mut() {
            *l = dedent_line(l, dedent);
        }
    }

    // A prim body's closing line may carry a tail clause (`} uses (f :: T)`);
    // that tail is ordinary code and must still be rewritten.
    let raw = {
        let r = prim_fragment_lines(&lines);
        r
    };
    let tail_only: Vec<Option<usize>> = raw
        .iter()
        .enumerate()
        .map(|(i, is_raw)| {
            if !*is_raw {
                return None;
            }
            let l = &lines[i];
            l.rfind('}').map(|k| k + 1)
        })
        .collect();

    // ---- 2. Pass A: `::` -> tight `:`. A `::` that begins a line is the
    //         continuation of the previous header, and tight `:` cannot
    //         begin a line in Draft 0.3, so the continuation joins the header.
    //         An old effect row that begins a line (`->` newline `{E} T`)
    //         becomes the prefix row `[E] T` on that line.
    lines = join_leading_colons(lines);
    lines = rewrite_leading_rows(lines);
    // Mark prim raw fragments (`llvm { ... }` and friends): their bodies are
    // verbatim target IR and must never be rewritten.
    let raw = prim_fragment_lines(&lines);
    let mut st = MaskState::default();
    for (i, l) in lines.iter_mut().enumerate() {
        if raw.get(i).copied().unwrap_or(false) {
            continue;
        }
        *l = pass_colon(l, &mut st);
    }

    // The `uses`/`justify` tail after a prim body's closing brace.
    for (i, tail) in tail_only.iter().enumerate() {
        if let Some(k) = tail {
            let (head, rest) = lines[i].split_at(*k);
            let mut st2 = MaskState::default();
            let fixed = pass_colon(rest, &mut st2);
            lines[i] = format!("{head}{fixed}");
        }
    }

    // ---- 4. Imports/exports: rename module paths and collect qualifiers.
    let mut st = MaskState::default();
    for (i, l) in lines.iter_mut().enumerate() {
        if raw[i] {
            continue;
        }
        let mask = code_mask(l, &mut st);
        if !mask.iter().any(|x| *x) {
            continue;
        }
        *l = rewrite_import_export(l, &mask, map, &mut ctx);
    }

    // ---- 5. Line-level rewrites (using, effect rows, refine/refined,
    //         proof, instance, header `where`, qualified references).
    let mut st = MaskState::default();
    for i in 0..lines.len() {
        if raw[i] {
            continue;
        }
        let mut line = std::mem::take(&mut lines[i]);
        let mask = code_mask(&line, &mut st);
        line = rewrite_line(&line, &mask, &mut ctx, i + 1);
        lines[i] = line;
    }

    // ---- 6. Block rewrites: record / data-where / codata / type family.
    let lines = rewrite_blocks(lines, &mut ctx);

    let mut out = lines.join("\n");
    if trailing_newline {
        out.push('\n');
    }
    // A `let`/`in` imbalance means the dedented layout no longer pairs a
    // local block with its `in`; the parser reports the mismatch far from
    // the cause, so name the file here.
    let lets = count_code_word(&out, "let") + count_code_word(&out, "letrec");
    let ins = count_code_word(&out, "in");
    if lets != ins {
        ctx.note(
            0,
            "layout hazard",
            &format!("{lets} `let` block(s) against {ins} `in`; a local block and its `in` no longer pair after dedenting"),
        );
    }
    (out, ctx.report)
}

pub(crate) fn dedent_line(line: &str, n: usize) -> String {
    let spaces = line.len() - line.trim_start_matches(' ').len();
    let cut = spaces.min(n);
    line[cut..].to_string()
}

pub(crate) fn min_indent(lines: &[String]) -> usize {
    lines
        .iter()
        .filter(|l| !is_blank_or_comment(l))
        .map(|l| l.len() - l.trim_start_matches(' ').len())
        .min()
        .unwrap_or(0)
}

/// `module X.Y (p :: T) where` -> (Some("X.Y"), Some("p :: T")).
pub(crate) fn parse_module_header(line: &str) -> Option<(Option<String>, Option<String>)> {
    let t = line.trim();
    let rest = t.strip_prefix("module ")?;
    let rest = rest.trim_end();
    let rest = rest.strip_suffix("where").unwrap_or(rest).trim_end();
    if let Some(after) = rest.strip_prefix('(') {
        let end = after.find(')')?;
        return Some((None, Some(after[..end].to_string())));
    }
    let name_end = rest.find(|c: char| c == '(' || c.is_whitespace()).unwrap_or(rest.len());
    let name = rest[..name_end].to_string();
    let tail = rest[name_end..].trim();
    let params = tail
        .strip_prefix('(')
        .and_then(|a| a.find(')').map(|e| a[..e].to_string()));
    Some((Some(name), params))
}

pub(crate) fn rename_module_line(line: &str, map: &RenameMap, keep_where: bool) -> String {
    let indent = &line[..line.len() - line.trim_start().len()];
    let t = line.trim_start();
    let body = t.strip_prefix("module ").unwrap_or(t);
    let (path_part, tail) = match body.find(|c: char| c == '(' || c.is_whitespace()) {
        Some(i) => (&body[..i], &body[i..]),
        None => (body, ""),
    };
    let mut tail = tail.trim_end().to_string();
    let had_where = tail.ends_with("where");
    if had_where {
        tail = tail[..tail.len() - "where".len()].trim_end().to_string();
    }
    let new_path = map.module(path_part);
    let mut out = format!("{indent}module {new_path}");
    if !tail.is_empty() {
        out.push(' ');
        out.push_str(tail.trim());
    }
    if keep_where && had_where {
        out.push_str(" where");
    }
    out
}

/// Lines inside a `prim` body's inline target-IR fragment.
pub(crate) fn prim_fragment_lines(lines: &[String]) -> Vec<bool> {
    let mut raw = vec![false; lines.len()];
    let mut in_prim = false;
    let mut depth = 0i32;
    let mut st = MaskState::default();
    for (i, l) in lines.iter().enumerate() {
        let mask = code_mask(l, &mut st);
        let code: String = l
            .char_indices()
            .filter(|(j, _)| mask.get(*j).copied().unwrap_or(false))
            .map(|(_, c)| c)
            .collect();
        let t = code.trim_start();
        if depth == 0 && t.starts_with("prim ") {
            in_prim = true;
        }
        if in_prim && depth == 0 {
            let word_ok = ["llvm", "wasm", "asm", "clr", "jvm"]
                .iter()
                .any(|w| t.starts_with(w) || t.starts_with(&format!("unsafe {w}")));
            if word_ok && t.contains('{') {
                raw[i] = true;
                depth += t.matches('{').count() as i32 - t.matches('}').count() as i32;
                if depth <= 0 {
                    depth = 0;
                }
                continue;
            }
        } else if depth > 0 {
            raw[i] = true;
            depth += t.matches('{').count() as i32 - t.matches('}').count() as i32;
            if depth < 0 {
                depth = 0;
            }
            continue;
        }
        if depth == 0 && !t.is_empty() && !t.starts_with('#') && !t.starts_with("prim ") {
            // A non-indented declaration ends the prim context.
            let indent = l.len() - l.trim_start().len();
            if in_prim && indent == 0 {
                in_prim = false;
            }
        }
    }
    raw
}
