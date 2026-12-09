//! Documentation comments, the canonical `.cinchdoc` artifact, symbol lookup,
//! and the documentation test runner.
//!
//! The parser is source-order and indentation-aware, not a compiler AST pass.
//! It agrees with the contract in
//! `specifications/documentation-comments-specification.md` and is the
//! implementation behind `cinch doc`.

use crate::doc_html;
use crate::doc_search::{self, pretty_signature, SearchEntry};
use crate::highlight;
use regex::Regex;
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::LazyLock;
use std::thread;
use std::time::{Duration, Instant};

pub const SCHEMA: i32 = 1;

const RESERVED: &[&str] = &[
    "module", "import", "export", "data", "codata", "signature", "instance", "named", "foreign",
    "where", "let", "letrec", "in", "case", "of", "if", "then", "else", "do", "type", "opaque",
    "forall", "Sigma", "sigma", "as", "infix", "infixl", "infixr", "effect", "handle", "handler",
    "with", "resume", "return", "spec", "corec", "erased", "own", "meta", "fact", "axiom",
    "machine", "static", "unsafe", "prop", "via", "narrow", "forget", "later", "law", "prim",
    "proof",
];

fn known_tag(name: &str) -> bool {
    matches!(
        name,
        "since"
            | "see"
            | "deprecated"
            | "experimental"
            | "param"
            | "arg"
            | "typeparam"
            | "field"
            | "returns"
            | "safety"
            | "errors"
            | "law"
            | "effect"
    )
}

static RE_LINE_COMMENT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*--\s?(.*)$").unwrap());
static RE_LEADING_KIND: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^--\s*\|").unwrap());
static RE_TRAILING_KIND: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^--\s*\^").unwrap());
static RE_LEADING_MARKER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^--\s*\|\s?").unwrap());
static RE_TRAILING_MARKER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^--\s*\^\s?").unwrap());
static RE_TAG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*@([A-Za-z][\w-]*)(?:\s+(.*))?$").unwrap());
static RE_FENCE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*(`{3,})(.*)$").unwrap());
static RE_FENCE_CLOSE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*(`{3,})\s*$").unwrap());
static RE_BLANK_RUN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\n{3,}").unwrap());
static RE_LINK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[([^\]]+)\]\(symbol:([^)\s]+)\)").unwrap());
static RE_PLAIN_LINK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[([^\]]+)\]\([^)]+\)").unwrap());
static RE_CODE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"`([^`]*)`").unwrap());
static RE_EMPHASIS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[*_]{1,2}([^*_\n]+)[*_]{1,2}").unwrap());
static RE_HTML: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"</?[A-Za-z][^>]*>").unwrap());
static RE_WS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").unwrap());
static RE_TEST_SECTION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^---\s*(input|stdin|args|expect|error|exit)\s*$").unwrap()
});
static RE_INT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^-?\d+$").unwrap());
static RE_BINDER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\(([A-Za-z_][\w'-]*)\s*:\s*").unwrap());
static RE_INLINE_CODE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"`+[^`\n]*`+").unwrap());
static RE_MODULE_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*module\s+([A-Za-z_][\w./'-]*)").unwrap());
static RE_FOREIGN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^\s*foreign\s+import\s+\w+\s+"[^"]*"\s+([A-Za-z_][\w'-]*)\s*:"#).unwrap()
});
static RE_IDENT_PREFIX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([A-Za-z_][\w'-]*)").unwrap());
static RE_PIPE_CTOR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*\|\s*([A-Z][\w'-]*)").unwrap());
static RE_FIXITY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*(infixl|infixr|infix)\s+\d+\s+(.+)$").unwrap());
static RE_FIXITY_SPLIT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s*,\s*").unwrap());
static RE_CONTAINER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*(opaque\s+|open\s+)?(data|codata|signature|type|effect)\s+([A-Za-z_][\w'-]*)")
        .unwrap()
});
static RE_OTHER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*(law|prim|proof|spec|corec|fact|axiom|static|prop|machine)\s+([A-Za-z_][\w'-]*)")
        .unwrap()
});
static RE_SIGNATURE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*([A-Za-z_][\w'-]*|\([^)]+\))\s*:").unwrap());
static RE_EQUATION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*([A-Za-z_][\w'-]*)\s*(?:[^=]*)=.*$").unwrap());
static RE_WHERE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bwhere\b").unwrap());
static RE_HASH_LINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*#\[").unwrap());
static RE_TRIM_DASHES: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[-= ]+$").unwrap());

#[derive(Clone, Debug)]
struct CommentBlock {
    kind: &'static str,
    start: usize,
    end: usize,
    text: String,
    marker: &'static str,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Link {
    pub text: String,
    pub target: String,
    pub resolved: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct MathSpan {
    pub tex: String,
    pub display: bool,
    pub line: usize,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TestCase {
    pub name: String,
    pub mode: String,
    pub input: String,
    pub stdin: Option<String>,
    pub args: Vec<String>,
    pub expect: Option<String>,
    pub error: Option<String>,
    pub exit: i32,
    pub line: usize,
    pub fence: String,
}

#[derive(crate::StackClone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Doc {
    pub summary: String,
    pub markdown: String,
    pub tags: BTreeMap<String, Value>,
    pub links: Vec<Link>,
    pub tests: Vec<TestCase>,
    pub math: Vec<MathSpan>,
    pub legacy: bool,
    pub line: usize,
}

#[derive(crate::StackClone, Debug)]
pub struct Decl {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub line: usize,
    pub indent: usize,
    pub signature: String,
    pub doc: Option<Doc>,
    pub children: Vec<Decl>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Parameter {
    pub name: String,
    #[serde(rename = "type")]
    pub ty: String,
    pub doc: String,
}

#[derive(Clone, Debug)]
pub struct ModuleDoc {
    pub module: String,
    pub source: String,
    pub source_sha256: String,
    pub doc: Option<Doc>,
    pub declarations: Vec<Decl>,
    pub orphans: Vec<Value>,
    pub diagnostics: Vec<Value>,
}

impl Decl {
    pub fn parameters(&self) -> Vec<Parameter> {
        let mut found: Vec<Parameter> = Vec::new();
        let mut at: HashMap<String, usize> = HashMap::new();
        if let Some(doc) = &self.doc {
            if let Some(items) = doc.tags.get("params").and_then(Value::as_array) {
                for item in items {
                    let name = item.get("name").and_then(Value::as_str).unwrap_or("").to_string();
                    let text = item.get("text").and_then(Value::as_str).unwrap_or("").to_string();
                    if let Some(index) = at.get(&name) {
                        found[*index].doc = text;
                    } else {
                        at.insert(name.clone(), found.len());
                        found.push(Parameter { name, ty: String::new(), doc: text });
                    }
                }
            }
        }
        for (name, ty) in named_parameters(&self.signature) {
            if let Some(index) = at.get(&name) {
                found[*index].ty = ty;
            } else {
                at.insert(name.clone(), found.len());
                found.push(Parameter { name, ty, doc: String::new() });
            }
        }
        found
    }

    #[crate::grows_stack]
    fn to_value(&self) -> Value {
        let type_parameters = self
            .doc
            .as_ref()
            .and_then(|doc| doc.tags.get("typeParams"))
            .cloned()
            .unwrap_or_else(|| json!([]));
        let fields = self
            .doc
            .as_ref()
            .and_then(|doc| doc.tags.get("fields"))
            .cloned()
            .unwrap_or_else(|| json!([]));
        json!({
            "id": self.id,
            "kind": self.kind,
            "name": self.name,
            "signature": self.signature,
            "doc": self.doc.as_ref().map(|doc| serde_json::to_value(doc).unwrap()).unwrap_or(Value::Null),
            "parameters": self.parameters(),
            "typeParameters": type_parameters,
            "fields": fields,
            "children": self.children.iter().map(Decl::to_value).collect::<Vec<_>>(),
            "source": {"line": self.line},
        })
    }
}

impl ModuleDoc {
    #[crate::grows_stack]
    pub fn to_value(&self) -> Value {
        json!({
            "schema": SCHEMA,
            "module": self.module,
            "source": self.source,
            "sourceSha256": self.source_sha256,
            "doc": self.doc.as_ref().map(|doc| serde_json::to_value(doc).unwrap()).unwrap_or(Value::Null),
            "declarations": self.declarations.iter().map(Decl::to_value).collect::<Vec<_>>(),
            "orphans": self.orphans,
            "diagnostics": self.diagnostics,
        })
    }
}

fn named_parameters(signature: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    for capture in RE_BINDER.captures_iter(signature) {
        let name = capture.get(1).unwrap().as_str().to_string();
        let start = capture.get(0).unwrap().end();
        let bytes = signature.as_bytes();
        let mut depth = 1usize;
        let mut index = start;
        while index < bytes.len() && depth > 0 {
            match bytes[index] {
                b'(' => depth += 1,
                b')' => depth -= 1,
                _ => {}
            }
            index += 1;
        }
        if depth == 0 {
            found.push((name, signature[start..index - 1].trim().to_string()));
        }
    }
    found
}

fn strip_line_comment(line: &str) -> String {
    RE_LINE_COMMENT
        .captures(line)
        .and_then(|capture| capture.get(1))
        .map(|m| m.as_str().to_string())
        .unwrap_or_else(|| line.to_string())
}

fn line_comment_kind(line: &str) -> Option<&'static str> {
    let stripped = line.trim_start();
    if !stripped.starts_with("--") {
        return None;
    }
    if RE_LEADING_KIND.is_match(stripped) {
        return Some("leading");
    }
    if RE_TRAILING_KIND.is_match(stripped) {
        return Some("trailing");
    }
    Some("legacy")
}

fn strip_leading_marker(line: &str, kind: &str) -> String {
    let stripped = line.trim_start();
    match kind {
        "leading" => RE_LEADING_MARKER.replace(stripped, "").to_string(),
        "trailing" => RE_TRAILING_MARKER.replace(stripped, "").to_string(),
        _ => strip_line_comment(stripped),
    }
}

fn block_comment(lines: &[&str], start: usize) -> Option<(String, usize, &'static str)> {
    let first = lines.get(start)?;
    let stripped = first.trim_start();
    let marker = if stripped.starts_with("{-|") {
        "|"
    } else if stripped.starts_with("{-^") {
        "^"
    } else {
        return None;
    };
    let opener = if marker == "|" { "{-|" } else { "{-^" };
    let at = first.find(opener)?;
    let rest = &first[at + 3..];
    let mut chunks = Vec::new();
    if let Some(index) = rest.find("-}") {
        chunks.push(rest[..index].to_string());
        return Some((chunks.join("\n"), start, marker));
    }
    chunks.push(rest.to_string());
    for (offset, line) in lines.iter().enumerate().skip(start + 1) {
        if let Some(index) = line.find("-}") {
            chunks.push(line[..index].to_string());
            return Some((chunks.join("\n"), offset, marker));
        }
        chunks.push((*line).to_string());
    }
    Some((chunks.join("\n"), lines.len().saturating_sub(1), marker))
}

fn comment_lines(lines: &[&str]) -> HashSet<usize> {
    let mut marked = HashSet::new();
    let mut index = 0;
    while index < lines.len() {
        let stripped = lines[index].trim_start();
        if stripped.starts_with("--") {
            marked.insert(index);
            index += 1;
            continue;
        }
        if stripped.starts_with("{-") {
            let mut end = index;
            let mut depth = 0i32;
            let mut cursor = index;
            'outer: while cursor < lines.len() {
                let bytes = lines[cursor].as_bytes();
                let mut pos = 0;
                while pos < bytes.len() {
                    if bytes.get(pos) == Some(&b'{') && bytes.get(pos + 1) == Some(&b'-') {
                        depth += 1;
                        pos += 2;
                    } else if bytes.get(pos) == Some(&b'-') && bytes.get(pos + 1) == Some(&b'}') {
                        depth -= 1;
                        pos += 2;
                        if depth == 0 {
                            end = cursor;
                            break 'outer;
                        }
                    } else {
                        pos += 1;
                    }
                }
                cursor += 1;
            }
            for line in index..=end.min(lines.len().saturating_sub(1)) {
                marked.insert(line);
            }
            index = end + 1;
            continue;
        }
        index += 1;
    }
    marked
}

fn scan_blocks(lines: &[&str], legacy: bool) -> Vec<CommentBlock> {
    let mut blocks = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        let stripped = lines[index].trim_start();
        if stripped.starts_with("{-|") || stripped.starts_with("{-^") {
            if let Some((text, end, marker)) = block_comment(lines, index) {
                blocks.push(CommentBlock {
                    kind: if marker == "|" { "leading" } else { "trailing" },
                    start: index,
                    end,
                    text,
                    marker,
                });
                index = end + 1;
                continue;
            }
        }
        if let Some(kind) = line_comment_kind(lines[index]) {
            let start = index;
            let mut parts = vec![strip_leading_marker(lines[index], kind)];
            index += 1;
            while index < lines.len() {
                match line_comment_kind(lines[index]) {
                    Some("leading") | Some("trailing") | None => break,
                    Some(_) => {
                        parts.push(strip_line_comment(lines[index]));
                        index += 1;
                    }
                }
            }
            blocks.push(CommentBlock {
                kind,
                start,
                end: index - 1,
                text: parts.join("\n"),
                marker: kind,
            });
            continue;
        }
        index += 1;
    }
    if !legacy {
        blocks.retain(|block| block.kind != "legacy");
    }
    blocks
}

fn compact(text: &str) -> String {
    text.lines()
        .filter(|line| !RE_TRIM_DASHES.is_match(line.trim()))
        .collect::<Vec<_>>()
        .join("\n")
}

fn plain(text: &str) -> String {
    let text = RE_PLAIN_LINK.replace_all(text, "$1");
    let text = RE_CODE.replace_all(&text, "$1");
    let text = RE_EMPHASIS.replace_all(&text, "$1");
    let text = RE_HTML.replace_all(&text, "");
    RE_WS.replace_all(&text, " ").trim().to_string()
}

fn parse_test(info: &str, body: &[String], line: usize) -> Result<Option<TestCase>, String> {
    let mut name = "test".to_string();
    for word in info.split_whitespace() {
        if let Some(rest) = word.strip_prefix("name=") {
            name = rest.trim_matches('"').trim_matches('\'').to_string();
        }
    }
    let mut sections: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for key in ["input", "stdin", "args", "expect", "error", "exit"] {
        sections.insert(key.to_string(), Vec::new());
    }
    let mut current = "input".to_string();
    for raw in body {
        if let Some(capture) = RE_TEST_SECTION.captures(raw.trim()) {
            current = capture.get(1).unwrap().as_str().to_string();
            continue;
        }
        sections.get_mut(&current).unwrap().push(raw.clone());
    }
    let mut mode = "run";
    if sections["expect"].is_empty() && sections["error"].is_empty() {
        let mut prompt_input = Vec::new();
        let mut prompt_expected = Vec::new();
        let mut in_prompt = false;
        for raw in body {
            if let Some(rest) = raw.strip_prefix('>') {
                in_prompt = true;
                prompt_input.push(rest.trim_start().to_string());
            } else if in_prompt {
                prompt_expected.push(raw.clone());
            }
        }
        if !prompt_input.is_empty() {
            sections.insert("input".into(), prompt_input);
            sections.insert("expect".into(), prompt_expected);
            mode = "transcript";
        }
    }
    let input = sections["input"].join("\n").trim_matches('\n').to_string();
    let expect = sections["expect"].join("\n").trim_matches('\n').to_string();
    let error = sections["error"].join("\n").trim_matches('\n').to_string();
    if input.is_empty() && expect.is_empty() && error.is_empty() {
        return Ok(None);
    }
    let args = if sections["args"].is_empty() {
        Vec::new()
    } else {
        shlex::split(&sections["args"].join("\n").trim()).unwrap_or_default()
    };
    let stdin = if sections["stdin"].is_empty() {
        None
    } else {
        Some(sections["stdin"].join("\n").trim_matches('\n').to_string())
    };
    let exit_text = sections["exit"].join("\n").trim().to_string();
    if !exit_text.is_empty() && !RE_INT.is_match(&exit_text) {
        return Err(format!(
            "line {line}: --- exit expects an integer, got {exit_text:?}"
        ));
    }
    Ok(Some(TestCase {
        name,
        mode: if error.is_empty() { mode } else { "error" }.to_string(),
        input,
        stdin,
        args,
        expect: if expect.is_empty() { None } else { Some(expect) },
        error: if error.is_empty() { None } else { Some(error) },
        exit: if exit_text.is_empty() {
            0
        } else {
            exit_text.parse().map_err(|_| format!("line {line}: invalid --- exit"))?
        },
        line,
        fence: info.to_string(),
    }))
}

fn extract_tests(markdown: &str, base_line: usize) -> Result<Vec<TestCase>, String> {
    let lines: Vec<&str> = markdown.lines().collect();
    let mut tests = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        let Some(open) = RE_FENCE.captures(lines[index]) else {
            index += 1;
            continue;
        };
        let fence_len = open.get(1).unwrap().as_str().len();
        let info = open.get(2).map(|m| m.as_str().trim()).unwrap_or("");
        let mut body = Vec::new();
        let mut end = index + 1;
        while end < lines.len() {
            if let Some(close) = RE_FENCE_CLOSE.captures(lines[end]) {
                if close.get(1).unwrap().as_str().len() >= fence_len {
                    break;
                }
            }
            body.push(lines[end].to_string());
            end += 1;
        }
        let words: Vec<&str> = info.split_whitespace().collect();
        let is_test = fence_len == 3
            && !words.is_empty()
            && ((words[0] == "cinch" && words[1..].contains(&"test"))
                || words[0].starts_with("cinch-test"));
        if is_test {
            if let Some(test) = parse_test(info, &body, base_line + index)? {
                tests.push(test);
            }
        }
        index = end + 1;
    }
    Ok(tests)
}

fn mask_fenced_code(markdown: &str) -> String {
    let lines: Vec<&str> = markdown.lines().collect();
    let mut out = Vec::with_capacity(lines.len());
    let mut in_fence = false;
    let mut fence_len = 0;
    for line in lines {
        if let Some(open) = RE_FENCE.captures(line) {
            if in_fence && open.get(2).map(|m| m.as_str().trim()).unwrap_or("").is_empty() {
                if open.get(1).unwrap().as_str().len() >= fence_len {
                    in_fence = false;
                }
                out.push(String::new());
                continue;
            }
            if !in_fence {
                in_fence = true;
                fence_len = open.get(1).unwrap().as_str().len();
                out.push(String::new());
                continue;
            }
        }
        out.push(if in_fence { String::new() } else { line.to_string() });
    }
    out.join("\n")
}

fn extract_math(markdown: &str, base_line: usize) -> Vec<MathSpan> {
    let masked = mask_fenced_code(markdown);
    let masked = RE_INLINE_CODE
        .replace_all(&masked, |capture: &regex::Captures<'_>| {
            " ".repeat(capture.get(0).unwrap().as_str().len())
        })
        .to_string();
    let mut math = Vec::new();
    for capture in Regex::new(r"(?s)\$\$(.+?)\$\$").unwrap().captures_iter(&masked) {
        let whole = capture.get(0).unwrap();
        math.push(MathSpan {
            tex: capture.get(1).unwrap().as_str().trim().to_string(),
            display: true,
            line: base_line + masked[..whole.start()].matches('\n').count(),
        });
    }
    let without_display = Regex::new(r"(?s)\$\$(.+?)\$\$")
        .unwrap()
        .replace_all(&masked, |capture: &regex::Captures<'_>| {
            " ".repeat(capture.get(0).unwrap().as_str().len())
        })
        .to_string();
    let bytes = without_display.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] != b'$' || (index > 0 && bytes[index - 1] == b'\\') {
            index += 1;
            continue;
        }
        if bytes.get(index + 1) == Some(&b'$') {
            index += 1;
            continue;
        }
        let start = index;
        index += 1;
        while index < bytes.len() && bytes[index] != b'$' && bytes[index] != b'\n' {
            if bytes[index] == b'\\' {
                index += 2;
            } else {
                index += 1;
            }
        }
        if index < bytes.len() && bytes[index] == b'$' {
            let tex = without_display[start + 1..index].trim();
            if !tex.is_empty() {
                math.push(MathSpan {
                    tex: tex.to_string(),
                    display: false,
                    line: base_line + without_display[..start].matches('\n').count(),
                });
            }
            index += 1;
        }
    }
    math.sort_by_key(|item| item.line);
    math
}

fn parse_doc(text: &str, line: usize, legacy: bool) -> Result<Option<Doc>, String> {
    let mut raw = text.trim_matches('\n').to_string();
    if legacy {
        raw = compact(&raw);
    }
    if raw.trim().is_empty() {
        return Ok(None);
    }
    let mut tags: BTreeMap<String, Value> = BTreeMap::new();
    let mut body = Vec::new();
    let mut in_fence = false;
    let mut fence_len = 0;
    for raw_line in raw.lines() {
        if in_fence {
            if let Some(fence) = RE_FENCE.captures(raw_line) {
                let len = fence.get(1).unwrap().as_str().len();
                let rest = fence.get(2).map(|m| m.as_str()).unwrap_or("");
                if rest.trim().is_empty() && len >= fence_len {
                    in_fence = false;
                }
            }
            body.push(raw_line.to_string());
            continue;
        }
        if let Some(fence) = RE_FENCE.captures(raw_line) {
            in_fence = true;
            fence_len = fence.get(1).unwrap().as_str().len();
            body.push(raw_line.to_string());
            continue;
        }
        let Some(capture) = RE_TAG.captures(raw_line) else {
            body.push(raw_line.to_string());
            continue;
        };
        let name = capture.get(1).unwrap().as_str();
        if !known_tag(name) {
            body.push(raw_line.to_string());
            continue;
        }
        let value = capture.get(2).map(|m| m.as_str()).unwrap_or("").trim().to_string();
        match name {
            "param" | "arg" | "typeparam" | "field" => {
                let mut pieces = value.splitn(2, char::is_whitespace);
                let item = json!({
                    "name": pieces.next().unwrap_or(""),
                    "text": pieces.next().unwrap_or("").trim_start(),
                });
                let key = if name == "typeparam" {
                    "typeParams"
                } else if name == "field" {
                    "fields"
                } else {
                    "params"
                };
                tags.entry(key.to_string())
                    .or_insert_with(|| json!([]))
                    .as_array_mut()
                    .unwrap()
                    .push(item);
            }
            "see" => {
                let items = Regex::new(r"[,\s]+").unwrap();
                let list = tags.entry("see".to_string()).or_insert_with(|| json!([]));
                for piece in items.split(&value).filter(|piece| !piece.is_empty()) {
                    list.as_array_mut().unwrap().push(json!(piece));
                }
            }
            "law" | "effect" => {
                let key = format!("{name}s");
                tags.entry(key).or_insert_with(|| json!([])).as_array_mut().unwrap().push(json!(value));
            }
            _ => {
                tags.insert(name.to_string(), if value.is_empty() { json!(true) } else { json!(value) });
            }
        }
    }
    let markdown = RE_BLANK_RUN
        .replace_all(body.join("\n").trim_matches('\n'), "\n\n")
        .to_string();
    if markdown.trim().is_empty() {
        return Ok(None);
    }
    let summary = markdown
        .split("\n\n")
        .find(|paragraph| !paragraph.trim().is_empty())
        .map(plain)
        .unwrap_or_default();
    let links = RE_LINK
        .captures_iter(&markdown)
        .map(|capture| Link {
            text: capture.get(1).unwrap().as_str().to_string(),
            target: capture.get(2).unwrap().as_str().to_string(),
            resolved: true,
        })
        .collect();
    let tests = extract_tests(&markdown, line)?;
    let math = extract_math(&markdown, line);
    Ok(Some(Doc { summary, markdown, tags, links, tests, math, legacy, line }))
}

fn module_name(lines: &[&str], comment_lines: &HashSet<usize>) -> (String, Option<usize>) {
    for (index, line) in lines.iter().enumerate() {
        if comment_lines.contains(&index) {
            continue;
        }
        if let Some(capture) = RE_MODULE_NAME.captures(line) {
            return (capture.get(1).unwrap().as_str().to_string(), Some(index));
        }
    }
    (String::new(), None)
}

fn top_indent(lines: &[&str], module_line: Option<usize>, comment_lines: &HashSet<usize>) -> usize {
    let start = module_line.map(|line| line + 1).unwrap_or(0);
    for (index, line) in lines.iter().enumerate().skip(start) {
        if comment_lines.contains(&index) || line.trim().is_empty() {
            continue;
        }
        let stripped = line.trim();
        if stripped.starts_with("import ")
            || stripped.starts_with("export ")
            || stripped.starts_with('{')
            || stripped.starts_with('}')
        {
            continue;
        }
        return line.len() - line.trim_start_matches(' ').len();
    }
    0
}

#[derive(Clone, Debug)]
struct InterfaceEntry {
    id: String,
    signature: String,
}

fn json_str(value: &Value, key: &str) -> String {
    value.get(key).and_then(Value::as_str).unwrap_or("").to_string()
}

fn interface_index(iface: Option<&Value>) -> HashMap<Vec<String>, InterfaceEntry> {
    let mut index = HashMap::new();
    let Some(iface) = iface else { return index };
    let module = json_str(iface, "module");
    let Some(exports) = iface.get("exports").and_then(Value::as_object) else {
        return index;
    };
    if let Some(values) = exports.get("values").and_then(Value::as_array) {
        for value in values {
            let name = json_str(value, "name");
            let id = value.get("symbol").and_then(Value::as_str).map(str::to_string)
                .unwrap_or_else(|| format!("{module}.{name}"));
            index.insert(
                vec!["value".to_string(), name],
                InterfaceEntry { id, signature: json_str(value, "scheme") },
            );
        }
    }
    if let Some(types) = exports.get("types").and_then(Value::as_array) {
        for ty in types {
            let name = json_str(ty, "name");
            let id = ty.get("identity").and_then(Value::as_str).map(str::to_string)
                .unwrap_or_else(|| format!("{module}.{name}"));
            let params = ty
                .get("params")
                .and_then(Value::as_array)
                .map(|items| items.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" "))
                .unwrap_or_default();
            let kind = json_str(ty, "kind");
            index.insert(
                vec!["type".to_string(), name.clone()],
                InterfaceEntry {
                    id,
                    signature: format!("{kind} {name} {params}").trim().to_string(),
                },
            );
            if let Some(ctors) = ty.get("ctors").and_then(Value::as_array) {
                for ctor in ctors {
                    if ctor.get("private").and_then(Value::as_bool).unwrap_or(false) {
                        continue;
                    }
                    let ctor_name = json_str(ctor, "name");
                    let ctor_id = ctor.get("symbol").and_then(Value::as_str).map(str::to_string)
                        .unwrap_or_else(|| format!("{module}.{name}.{ctor_name}"));
                    index.insert(
                        vec!["constructor".to_string(), name.clone(), ctor_name],
                        InterfaceEntry { id: ctor_id, signature: json_str(ctor, "scheme") },
                    );
                }
            }
            if let Some(fields) = ty.get("fields").and_then(Value::as_array) {
                for field in fields {
                    let field_name = field.get("name").and_then(Value::as_str)
                        .map(str::to_string)
                        .unwrap_or_else(|| field.as_str().unwrap_or("").to_string());
                    index.insert(
                        vec!["field".to_string(), name.clone(), field_name.clone()],
                        InterfaceEntry {
                            id: format!("{module}.{name}.{field_name}"),
                            signature: field.get("ty").and_then(Value::as_str).unwrap_or("").to_string(),
                        },
                    );
                }
            }
        }
    }
    if let Some(signatures) = exports.get("signatures").and_then(Value::as_array) {
        for sig in signatures {
            let name = json_str(sig, "name");
            let id = sig.get("identity").and_then(Value::as_str).map(str::to_string)
                .unwrap_or_else(|| format!("{module}.{name}"));
            let params = sig
                .get("params")
                .and_then(Value::as_array)
                .map(|items| items.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" "))
                .unwrap_or_default();
            if let Some(methods) = sig.get("methods").and_then(Value::as_array) {
                for method in methods {
                    let method_name = json_str(method, "name");
                    index.insert(
                        vec!["method".to_string(), name.clone(), method_name.clone()],
                        InterfaceEntry {
                            id: format!("{id}.{method_name}"),
                            signature: json_str(method, "scheme"),
                        },
                    );
                }
            }
            index.insert(
                vec!["signature".to_string(), name.clone()],
                InterfaceEntry {
                    id,
                    signature: format!("signature {name} {params}").trim().to_string(),
                },
            );
        }
    }
    if let Some(instances) = exports.get("instances").and_then(Value::as_array) {
        for instance in instances {
            let full = json_str(instance, "id");
            let name = full.rsplit('.').next().unwrap_or("").to_string();
            index.insert(
                vec!["instance".to_string(), name.clone()],
                InterfaceEntry {
                    id: if full.is_empty() { format!("{module}.{name}") } else { full },
                    signature: format!(
                        "{name}: {} {}",
                        json_str(instance, "class"),
                        json_str(instance, "target")
                    )
                    .trim()
                    .to_string(),
                },
            );
        }
    }
    if let Some(foreign) = exports.get("foreign").and_then(Value::as_array) {
        for item in foreign {
            let name = json_str(item, "name");
            let id = item.get("symbol").and_then(Value::as_str).map(str::to_string)
                .unwrap_or_else(|| format!("{module}.{name}"));
            index.insert(
                vec!["foreign".to_string(), name],
                InterfaceEntry { id, signature: json_str(item, "scheme") },
            );
        }
    }
    index
}

struct FlatNode {
    decl: Decl,
    parent: Option<usize>,
}

fn add_decl(
    nodes: &mut Vec<FlatNode>,
    by_line: &mut HashMap<usize, Vec<usize>>,
    containers: &[usize],
    module: &str,
    interface: &HashMap<Vec<String>, InterfaceEntry>,
    kind: &str,
    name: &str,
    line_index: usize,
    indent: usize,
    signature: &str,
    keys: &[&str],
) -> usize {
    let real_keys = if keys.is_empty() { vec![name] } else { keys.to_vec() };
    let lookup_kind = if matches!(kind, "data" | "record" | "codata") { "type" } else { kind };
    let mut key = vec![lookup_kind.to_string()];
    key.extend(real_keys.iter().map(|item| item.to_string()));
    let found = interface.get(&key);
    let parent = containers
        .last()
        .copied()
        .filter(|index| indent > nodes[*index].decl.indent);
    let id = found
        .map(|entry| entry.id.clone())
        .unwrap_or_else(|| match parent {
            Some(index) => format!("{module}.{}.{}", nodes[index].decl.name, name),
            None => format!("{module}.{name}"),
        });
    let final_signature = found
        .filter(|entry| !entry.signature.is_empty())
        .map(|entry| entry.signature.clone())
        .unwrap_or_else(|| signature.to_string());
    let node_index = nodes.len();
    nodes.push(FlatNode {
        decl: Decl {
            id,
            kind: kind.to_string(),
            name: name.to_string(),
            line: line_index + 1,
            indent,
            signature: final_signature,
            doc: None,
            children: Vec::new(),
        },
        parent,
    });
    by_line.entry(line_index).or_default().push(node_index);
    node_index
}

fn strip_inline_spj_body(s: &str) -> &str {
    // Strip trailing inline `--` comment if present outside string literals.
    let mut in_str = false;
    let mut escaped = false;
    let bytes = s.as_bytes();
    let mut end = s.len();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if b == b'"' {
            in_str = true;
        } else if b == b'-' && i + 1 < bytes.len() && bytes[i + 1] == b'-' {
            end = i;
            break;
        }
        i += 1;
    }
    let mut head = s[..end].trim();
    // Strip trailing SPJ `{ ... }` body if it appears at the end of the line.
    if head.ends_with('}') {
        let mut depth = 0isize;
        let mut open_idx = None;
        for (idx, ch) in head.char_indices().rev() {
            match ch {
                '}' => depth += 1,
                '{' => {
                    depth -= 1;
                    if depth == 0 {
                        open_idx = Some(idx);
                        break;
                    }
                }
                _ => {}
            }
        }
        if let Some(idx) = open_idx {
            let inner = head[idx + 1..head.len() - 1].trim();
            if inner.is_empty() || inner.contains('=') || inner.contains(';') {
                head = head[..idx].trim();
            }
        }
    }
    head
}

fn has_top_level_colon_before_arrow(s: &str) -> bool {
    let mut depth = 0usize;
    let bytes = s.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth = depth.saturating_sub(1),
            b':' if depth == 0 => return true,
            b'=' if depth == 0 && i + 1 < bytes.len() && bytes[i + 1] == b'>' => return false,
            _ => {}
        }
        i += 1;
    }
    false
}

fn strip_forall_prefixes(mut s: &str) -> &str {
    loop {
        let trimmed = s.trim_start();
        let Some(after_kw) = trimmed.strip_prefix("forall") else {
            return trimmed;
        };
        if !after_kw.starts_with(|c: char| c.is_whitespace() || c == '(' || c == '{') {
            return trimmed;
        }
        let mut depth = 0usize;
        let mut dot_at = None;
        for (idx, ch) in after_kw.char_indices() {
            match ch {
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' => depth = depth.saturating_sub(1),
                '.' if depth == 0 => {
                    dot_at = Some(idx);
                    break;
                }
                _ => {}
            }
        }
        let Some(dot_idx) = dot_at else {
            return trimmed;
        };
        s = after_kw[dot_idx + 1..].trim_start();
    }
}

fn strip_constraint_prefixes(mut s: &str) -> &str {
    loop {
        let trimmed = s.trim_start();
        let mut depth = 0usize;
        let bytes = trimmed.as_bytes();
        let mut arrow_at = None;
        let mut i = 0usize;
        while i < bytes.len() {
            match bytes[i] {
                b'(' | b'[' | b'{' => depth += 1,
                b')' | b']' | b'}' => depth = depth.saturating_sub(1),
                b'=' if depth == 0 && i + 1 < bytes.len() && bytes[i + 1] == b'>' => {
                    arrow_at = Some(i);
                    break;
                }
                _ => {}
            }
            i += 1;
        }
        let Some(idx) = arrow_at else {
            return trimmed;
        };
        s = trimmed[idx + 2..].trim_start();
    }
}

fn parse_instance_decl_name(line: &str) -> Option<String> {
    let trimmed = line.trim_start();
    let (is_named, after_named) = if let Some(rest) = trimmed.strip_prefix("named") {
        if rest.starts_with(char::is_whitespace) {
            (true, rest.trim_start())
        } else {
            (false, trimmed)
        }
    } else {
        (false, trimmed)
    };
    let after_inst = after_named.strip_prefix("instance")?;
    if !after_inst.starts_with(char::is_whitespace) {
        return None;
    }
    let rest = strip_inline_spj_body(after_inst.trim_start());
    if rest.is_empty() {
        return None;
    }
    if is_named || has_top_level_colon_before_arrow(rest) {
        return RE_IDENT_PREFIX
            .captures(rest)
            .map(|c| c.get(1).unwrap().as_str().to_string());
    }
    let head = strip_constraint_prefixes(strip_forall_prefixes(rest)).trim();
    if head.is_empty() {
        RE_IDENT_PREFIX
            .captures(rest)
            .map(|c| c.get(1).unwrap().as_str().to_string())
    } else {
        Some(head.to_string())
    }
}

fn scan_declarations(
    lines: &[&str],
    comments: &HashSet<usize>,
    module: &str,
    top: usize,
    interface: &HashMap<Vec<String>, InterfaceEntry>,
) -> (Vec<FlatNode>, HashMap<usize, Vec<usize>>) {
    let mut nodes: Vec<FlatNode> = Vec::new();
    let mut by_line = HashMap::new();
    let mut containers: Vec<usize> = Vec::new();

    for (index, line) in lines.iter().enumerate() {
        if comments.contains(&index) || line.trim().is_empty() {
            continue;
        }
        if RE_HASH_LINE.is_match(line) {
            continue;
        }
        let indent = line.len() - line.trim_start_matches(' ').len();
        while let Some(last) = containers.last().copied() {
            if indent <= nodes[last].decl.indent {
                containers.pop();
            } else {
                break;
            }
        }
        if RE_MODULE_NAME.is_match(line) {
            continue;
        }
        if let Some(capture) = RE_FOREIGN.captures(line) {
            add_decl(
                &mut nodes, &mut by_line, &containers, module, interface,
                "foreign", capture.get(1).unwrap().as_str(), index, indent, line.trim(), &[],
            );
            continue;
        }
        if let Some(inst_name) = parse_instance_decl_name(line) {
            let decl = add_decl(
                &mut nodes, &mut by_line, &containers, module, interface,
                "instance", &inst_name, index, indent, line.trim(), &[],
            );
            containers.push(decl);
            continue;
        }
        if let Some(capture) = RE_FIXITY.captures(line) {
            for op in RE_FIXITY_SPLIT.split(capture.get(2).unwrap().as_str().trim()) {
                if !op.is_empty() {
                    add_decl(
                        &mut nodes, &mut by_line, &containers, module, interface,
                        "fixity", op, index, indent, line.trim(), &[],
                    );
                }
            }
            continue;
        }
        if let Some(capture) = RE_CONTAINER.captures(line) {
            let keyword = capture.get(2).unwrap().as_str();
            let name = capture.get(3).unwrap().as_str();
            let kind = if keyword == "signature" { "signature" } else { keyword };
            let decl = add_decl(
                &mut nodes, &mut by_line, &containers, module, interface,
                kind, name, index, indent, line.trim(), &[],
            );
            if matches!(keyword, "data" | "codata" | "signature" | "effect") {
                containers.push(decl);
            }
            continue;
        }
        if let Some(capture) = RE_OTHER.captures(line) {
            let kind = capture.get(1).unwrap().as_str();
            let name = capture.get(2).unwrap().as_str();
            if matches!(kind, "proof" | "spec")
                && nodes.iter().any(|node| {
                    node.parent.is_none() && node.decl.kind == kind && node.decl.name == name
                })
            {
                continue;
            }
            add_decl(
                &mut nodes, &mut by_line, &containers, module, interface,
                kind, name,
                index, indent, line.trim(), &[],
            );
            continue;
        }
        if let Some(capture) = RE_PIPE_CTOR.captures(line) {
            let parent = containers
                .last()
                .copied()
                .filter(|index| indent > nodes[*index].decl.indent);
            if let Some(parent) = parent {
                if nodes[parent].decl.kind == "data" {
                    let ctor_name = capture.get(1).unwrap().as_str();
                    let parent_name = nodes[parent].decl.name.clone();
                    add_decl(
                        &mut nodes, &mut by_line, &containers, module, interface,
                        "constructor", ctor_name, index, indent, line.trim(), &[&parent_name, ctor_name],
                    );
                    continue;
                }
            }
        }
        if let Some(capture) = RE_SIGNATURE.captures(line) {
            let raw_name = capture.get(1).unwrap().as_str();
            let name = raw_name.trim_start_matches('(').trim_end_matches(')');
            let parent = containers
                .last()
                .copied()
                .filter(|index| indent > nodes[*index].decl.indent);
            if let Some(parent) = parent {
                let parent_kind = nodes[parent].decl.kind.as_str();
                if parent_kind == "signature" {
                    let parent_name = nodes[parent].decl.name.clone();
                    add_decl(
                        &mut nodes, &mut by_line, &containers, module, interface,
                        "method", name, index, indent, line.trim(), &[&parent_name, name],
                    );
                    continue;
                }
                if matches!(parent_kind, "data" | "record" | "codata") {
                    let kind = if parent_kind == "record" { "field" } else { "constructor" };
                    let parent_name = nodes[parent].decl.name.clone();
                    add_decl(
                        &mut nodes, &mut by_line, &containers, module, interface,
                        kind, name, index, indent, line.trim(), &[&parent_name, name],
                    );
                    continue;
                }
            }
            if indent == top {
                add_decl(
                    &mut nodes, &mut by_line, &containers, module, interface,
                    "value", name, index, indent, line.trim(), &[],
                );
            }
            continue;
        }
        if let Some(capture) = RE_EQUATION.captures(line) {
            if indent == top {
                let name = capture.get(1).unwrap().as_str();
                if !RESERVED.contains(&name)
                    && !nodes.iter().any(|node| {
                        node.parent.is_none()
                            && matches!(node.decl.kind.as_str(), "value" | "proof" | "spec")
                            && node.decl.name == name
                    })
                {
                    add_decl(
                        &mut nodes, &mut by_line, &containers, module, interface,
                        "value", name, index, indent, line.trim(), &[],
                    );
                }
            }
        }
    }
    (nodes, by_line)
}

fn next_significant(lines: &[&str], comments: &HashSet<usize>, start: usize) -> Option<usize> {
    let mut index = start;
    while index < lines.len() {
        if comments.contains(&index) || lines[index].trim().is_empty() || RE_HASH_LINE.is_match(lines[index]) {
            index += 1;
        } else {
            return Some(index);
        }
    }
    None
}

fn previous_significant(lines: &[&str], comments: &HashSet<usize>, start: usize) -> Option<usize> {
    let mut index = start as isize;
    while index >= 0 {
        let at = index as usize;
        if comments.contains(&at) || lines[at].trim().is_empty() || RE_HASH_LINE.is_match(lines[at]) {
            index -= 1;
        } else {
            return Some(at);
        }
    }
    None
}

fn duplicate(decl: &mut FlatNode, doc: Doc, diagnostics: &mut Vec<Value>) {
    if let Some(existing) = &decl.decl.doc {
        if doc.legacy && !existing.legacy {
            return;
        }
        if !doc.legacy && existing.legacy {
            decl.decl.doc = Some(doc);
            return;
        }
        if !doc.legacy && !existing.legacy {
            diagnostics.push(json!({
                "code": "duplicate-doc",
                "message": format!("{} already has a documentation block", decl.decl.id),
                "line": doc.line,
            }));
        }
    }
    decl.decl.doc = Some(doc);
}

/// Parse one source file.
pub fn parse_source(
    text: &str,
    module: Option<&str>,
    source: &str,
    iface: Option<&Value>,
    legacy: bool,
) -> Result<ModuleDoc, String> {
    let lines: Vec<&str> = text.lines().collect();
    let comments = comment_lines(&lines);
    let (detected, module_line) = module_name(&lines, &comments);
    let module_name = module
        .map(str::to_string)
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| {
            if !detected.is_empty() {
                detected
            } else {
                Path::new(source)
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .unwrap_or("source")
                    .to_string()
            }
        });
    let top = top_indent(&lines, module_line, &comments);
    let interface = interface_index(iface);
    let (mut nodes, by_line) = scan_declarations(&lines, &comments, &module_name, top, &interface);
    let mut diagnostics = Vec::new();
    let mut module_doc: Option<Doc> = None;

    for block in scan_blocks(&lines, legacy) {
        let doc = match parse_doc(&block.text, block.start + 1, block.kind == "legacy")? {
            Some(doc) => doc,
            None => continue,
        };
        if block.kind == "leading" || block.kind == "legacy" {
            let target = next_significant(&lines, &comments, block.end + 1);
            if target == module_line {
                if module_doc.is_none()
                    || (!doc.legacy && module_doc.as_ref().is_some_and(|existing| existing.legacy))
                {
                    module_doc = Some(doc);
                } else if !doc.legacy && module_doc.as_ref().is_some_and(|existing| !existing.legacy) {
                    diagnostics.push(json!({
                        "code": "duplicate-doc",
                        "message": format!("{module_name} already has a module documentation block"),
                        "line": doc.line,
                    }));
                }
                continue;
            }
            let Some(target) = target else {
                if block.kind == "leading" {
                    diagnostics.push(json!({"code": "orphan-doc", "message": doc.summary, "line": doc.line}));
                }
                continue;
            };
            let Some(targets) = by_line.get(&target) else {
                // The orphan list is rebuilt below, so this pass only
                // attaches docs that found a declaration.
                continue;
            };
            for &target in targets {
                duplicate(&mut nodes[target], doc.clone(), &mut diagnostics);
            }
        } else {
            let target = block
                .start
                .checked_sub(1)
                .and_then(|start| previous_significant(&lines, &comments, start));
            let Some(target) = target else {
                continue;
            };
            let candidates: Vec<usize> = by_line.keys().copied().filter(|line| *line <= target).collect();
            let Some(best) = candidates.into_iter().max() else {
                continue;
            };
            for &target in &by_line[&best] {
                duplicate(&mut nodes[target], doc.clone(), &mut diagnostics);
            }
        }
    }
    // The orphan list is separate from diagnostics in the schema. Re-scan
    // leading blocks that found no declaration.
    let mut orphans = Vec::new();
    for block in scan_blocks(&lines, legacy) {
        let Ok(Some(doc)) = parse_doc(&block.text, block.start + 1, block.kind == "legacy") else {
            continue;
        };
        if block.kind == "leading" || block.kind == "legacy" {
            let target = next_significant(&lines, &comments, block.end + 1);
            if target != module_line && target.and_then(|line| by_line.get(&line)).is_none() {
                if block.kind == "leading" {
                    orphans.push(json!({"kind": "leading", "line": doc.line, "text": doc.summary}));
                }
                continue;
            }
        }
        if block.kind == "trailing" {
            let target = block
                .start
                .checked_sub(1)
                .and_then(|start| previous_significant(&lines, &comments, start));
            let has_target = target.is_some_and(|line| by_line.keys().any(|key| *key <= line));
            if !has_target {
                orphans.push(json!({"kind": "trailing", "line": doc.line, "text": doc.summary}));
            }
        }
    }

    let known_ids: HashSet<String> = nodes.iter().map(|node| node.decl.id.clone()).collect();
    let known_names: HashSet<String> = nodes.iter().map(|node| node.decl.name.clone()).collect();
    for node in &mut nodes {
        if let Some(doc) = &mut node.decl.doc {
            for link in &mut doc.links {
                link.resolved = known_ids.contains(&link.target) || known_names.contains(&link.target);
                if !link.resolved {
                    diagnostics.push(json!({
                        "code": "unresolved-symbol",
                        "message": format!("{} links to unknown symbol {}", node.decl.id, link.target),
                        "line": doc.line,
                    }));
                }
            }
        }
    }
    if let Some(doc) = &mut module_doc {
        for link in &mut doc.links {
            link.resolved = known_ids.contains(&link.target) || known_names.contains(&link.target);
            if !link.resolved {
                diagnostics.push(json!({
                    "code": "unresolved-symbol",
                    "message": format!("{module_name} links to unknown symbol {}", link.target),
                    "line": doc.line,
                }));
            }
        }
    }

    let mut declarations = Vec::new();
    build_forest(&nodes, None, &mut declarations);
    Ok(ModuleDoc {
        module: module_name,
        source: source.to_string(),
        source_sha256: format!("{:x}", Sha256::digest(text.as_bytes())),
        doc: module_doc,
        declarations,
        orphans,
        diagnostics,
    })
}

#[crate::grows_stack]
fn build_forest(nodes: &[FlatNode], parent: Option<usize>, out: &mut Vec<Decl>) {
    for (index, node) in nodes.iter().enumerate() {
        if node.parent == parent {
            let mut decl = node.decl.clone();
            build_forest(nodes, Some(index), &mut decl.children);
            out.push(decl);
        }
    }
}

/// Flatten a declaration forest in source order.
#[crate::grows_stack]
pub fn flatten<'a>(declarations: &'a [Decl], out: &mut Vec<&'a Decl>) {
    for decl in declarations {
        out.push(decl);
        flatten(&decl.children, out);
    }
}

fn tag_text(value: &Value) -> String {
    if value.as_bool() == Some(true) {
        String::new()
    } else {
        value.as_str().map(str::to_string).unwrap_or_else(|| value.to_string())
    }
}

fn tag_lines(doc: &Doc) -> Vec<String> {
    let mut lines = Vec::new();
    for (key, label) in [("params", "Parameters"), ("typeParams", "Type parameters"), ("fields", "Fields")] {
        if let Some(items) = doc.tags.get(key).and_then(Value::as_array) {
            lines.push(format!("**{label}**"));
            lines.push(String::new());
            for item in items {
                lines.push(format!(
                    "- `{}`: {}",
                    item.get("name").and_then(Value::as_str).unwrap_or(""),
                    item.get("text").and_then(Value::as_str).unwrap_or("")
                ));
            }
            lines.push(String::new());
        }
    }
    if let Some(value) = doc.tags.get("returns") {
        lines.push(format!("**Returns:** {}", tag_text(value)));
        lines.push(String::new());
    }
    for (key, label) in [("safety", "Safety"), ("errors", "Errors")] {
        if let Some(value) = doc.tags.get(key) {
            lines.push(format!("**{label}:** {}", tag_text(value)));
            lines.push(String::new());
        }
    }
    for (key, label) in [("laws", "Laws"), ("effects", "Effects")] {
        if let Some(items) = doc.tags.get(key).and_then(Value::as_array) {
            lines.push(format!("**{label}**"));
            lines.push(String::new());
            for item in items {
                lines.push(format!("- {}", item.as_str().unwrap_or("")));
            }
            lines.push(String::new());
        }
    }
    let mut meta = Vec::new();
    if let Some(value) = doc.tags.get("since") {
        meta.push(format!("Since {}", tag_text(value)));
    }
    if let Some(value) = doc.tags.get("deprecated") {
        meta.push(format!("Deprecated: {}", tag_text(value)));
    }
    if let Some(value) = doc.tags.get("experimental") {
        meta.push(format!("Experimental: {}", tag_text(value)));
    }
    if let Some(items) = doc.tags.get("see").and_then(Value::as_array) {
        meta.push(format!(
            "See also: {}",
            items.iter().map(|item| format!("`{}`", item.as_str().unwrap_or(""))).collect::<Vec<_>>().join(", ")
        ));
    }
    if !meta.is_empty() {
        lines.push(meta.join(" · "));
        lines.push(String::new());
    }
    lines
}

fn doc_lines(doc: &Doc, plain: bool) -> Vec<String> {
    let markdown = if plain { doc.markdown.clone() } else { highlight::markdown(&doc.markdown) };
    let mut lines = vec![markdown, String::new()];
    lines.extend(tag_lines(doc));
    lines
}

#[crate::grows_stack]
fn render_decl(decl: &Decl, level: usize, plain: bool, out: &mut Vec<String>) {
    let anchor = doc_html::decl_anchor(&decl.kind, &decl.name);
    let heading = "#".repeat(level);
    out.push(format!("<a id=\"{anchor}\"></a>"));
    out.push(String::new());
    out.push(format!("{heading} `{}`", decl.name));
    out.push(String::new());
    if !decl.signature.is_empty() {
        let pretty = pretty_signature(&decl.signature, true);
        if plain {
            out.push("```cinch".into());
            out.push(pretty);
            out.push("```".into());
        } else {
            out.push(highlight::html(&pretty));
        }
        out.push(String::new());
    }
    if let Some(doc) = &decl.doc {
        out.extend(doc_lines(doc, plain));
    }
    for child in &decl.children {
        render_decl(child, level + 1, plain, out);
    }
}

/// Render one module as Hackage-style Markdown with a synopsis, grouped
/// sections, readable anchors, and pretty-printed signatures. Cinch code
/// blocks are tree-sitter highlighted unless `plain` is set.
pub fn render_module(module: &ModuleDoc, plain: bool) -> String {
    let mut lines = vec![format!("# {}", module.module), String::new()];
    if let Some(doc) = &module.doc {
        lines.extend(doc_lines(doc, plain));
    }
    if !module.declarations.is_empty() {
        let mut types = Vec::new();
        let mut signatures = Vec::new();
        let mut values = Vec::new();
        let mut fixities = Vec::new();
        let mut instances = Vec::new();
        for decl in &module.declarations {
            match decl.kind.as_str() {
                "data" | "record" | "codata" | "type" => types.push(decl),
                "signature" => signatures.push(decl),
                "fixity" => fixities.push(decl),
                "instance" => instances.push(decl),
                _ => values.push(decl),
            }
        }

        // Synopsis
        lines.push("## Synopsis".into());
        lines.push(String::new());
        for decl in &module.declarations {
            if matches!(decl.kind.as_str(), "fixity" | "instance") {
                continue;
            }
            let anchor = doc_html::decl_anchor(&decl.kind, &decl.name);
            let pretty = pretty_signature(&decl.signature, true);
            lines.push(format!("- [`{}`](#{anchor}) — `{pretty}`", decl.name));
        }
        lines.push(String::new());

        for (title, group) in [
            ("Types", types),
            ("Signatures", signatures),
            ("Values", values),
            ("Operator fixities", fixities),
            ("Instances", instances),
        ] {
            if group.is_empty() {
                continue;
            }
            lines.push(format!("## {title}"));
            lines.push(String::new());
            for decl in group {
                render_decl(decl, 3, plain, &mut lines);
            }
        }
    }
    if !module.orphans.is_empty() {
        lines.push("## Unattached documentation".into());
        lines.push(String::new());
        for orphan in &module.orphans {
            lines.push(format!(
                "- Line {}: {}",
                orphan.get("line").and_then(Value::as_u64).unwrap_or(0),
                orphan.get("text").and_then(Value::as_str).unwrap_or("")
            ));
        }
        lines.push(String::new());
    }
    lines.join("\n").trim_end().to_string() + "\n"
}

/// Recursively collect `.cinch` files from a file or directory.
pub fn iter_sources(root: &Path) -> Vec<PathBuf> {
    if root.is_file() {
        return vec![root.to_path_buf()];
    }
    let mut paths = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(directory) = stack.pop() {
        let Ok(entries) = fs::read_dir(&directory) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().and_then(|ext| ext.to_str()) == Some("cinch") {
                paths.push(path);
            }
        }
    }
    paths.sort();
    paths
}

pub(crate) fn root_relative_module_name(root: &Path, path: &Path) -> Option<String> {
    if !root.is_dir() {
        return None;
    }
    let rel = path.strip_prefix(root).ok()?;
    let mut parts: Vec<String> = rel
        .components()
        .filter_map(|c| match c {
            std::path::Component::Normal(os) => Some(os.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    if let Some(last) = parts.last_mut() {
        if let Some(stripped) = last.strip_suffix(".cinch") {
            *last = stripped.to_string();
        }
    }
    let joined = parts.join("/");
    if joined.is_empty() { None } else { Some(joined) }
}

/// Build the symbol lookup and Hoogle search index for a source tree.
pub fn build_index(root: &Path, legacy: bool) -> Result<Value, String> {
    let mut symbols = Vec::new();
    for path in iter_sources(root) {
        let text = fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        let mod_name_opt = root_relative_module_name(root, &path);
        let parsed = parse_source(&text, mod_name_opt.as_deref(), &path.to_string_lossy(), None, legacy)?;
        let mut decls = Vec::new();
        flatten(&parsed.declarations, &mut decls);
        for decl in decls {
            let pretty = pretty_signature(&decl.signature, true);
            symbols.push(json!({
                "id": decl.id,
                "module": parsed.module,
                "kind": decl.kind,
                "name": decl.name,
                "signature": decl.signature,
                "prettySignature": pretty,
                "summary": decl.doc.as_ref().map(|doc| doc.summary.clone()).unwrap_or_default(),
                "source": parsed.source,
                "line": decl.line,
            }));
        }
    }
    symbols.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    Ok(json!({"schema": SCHEMA, "symbols": symbols}))
}

/// Canonical JSON: sorted object keys, two-space indent, UTF-8.
pub fn canonical_json(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap() + "\n"
}

fn read_json(path: &Path) -> Result<Value, String> {
    let text = fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    serde_json::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))
}

fn wrap_program(source: &str) -> String {
    if Regex::new(r"(?m)^\s*module\s+[A-Za-z_][\w/.-]*").unwrap().is_match(source) {
        return source.trim_end_matches('\n').to_string() + "\n";
    }
    let body = source
        .lines()
        .map(|line| if line.trim().is_empty() { String::new() } else { format!("  {line}") })
        .collect::<Vec<_>>()
        .join("\n");
    format!("module main\n{body}\n")
}

fn iter_docs<'a>(module: &'a ModuleDoc) -> Vec<(String, &'a Doc)> {
    let mut out = Vec::new();
    if let Some(doc) = &module.doc {
        out.push((module.module.clone(), doc));
    }
    let mut decls = Vec::new();
    flatten(&module.declarations, &mut decls);
    for decl in decls {
        if let Some(doc) = &decl.doc {
            out.push((decl.id.clone(), doc));
        }
    }
    out
}

fn run_child(mut command: Command, timeout: Duration) -> Result<(i32, String, String, bool), String> {
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| error.to_string())?;
    let mut stdout = child.stdout.take().expect("piped stdout");
    let mut stderr = child.stderr.take().expect("piped stderr");
    let stdout_thread = thread::spawn(move || {
        let mut output = Vec::new();
        let _ = stdout.read_to_end(&mut output);
        output
    });
    let stderr_thread = thread::spawn(move || {
        let mut output = Vec::new();
        let _ = stderr.read_to_end(&mut output);
        output
    });
    let start = Instant::now();
    let mut timed_out = false;
    let status = loop {
        match child.try_wait().map_err(|error| error.to_string())? {
            Some(status) => break status,
            None if start.elapsed() > timeout => {
                timed_out = true;
                let _ = child.kill();
                break child.wait().map_err(|error| error.to_string())?;
            }
            None => thread::sleep(Duration::from_millis(10)),
        }
    };
    let stdout = stdout_thread.join().unwrap_or_default();
    let stderr = stderr_thread.join().unwrap_or_default();
    Ok((
        status.code().unwrap_or(-1),
        String::from_utf8_lossy(&stdout).into_owned(),
        String::from_utf8_lossy(&stderr).into_owned(),
        timed_out,
    ))
}

/// Compile and run every documentation test under the given roots.
pub fn run_doc_tests(
    roots: &[PathBuf],
    legacy: bool,
    compiler: &Path,
    pattern: Option<&str>,
    timeout: u64,
) -> Vec<Value> {
    let mut results = Vec::new();
    let Ok(workspace) = tempfile::tempdir() else {
        return vec![json!({"case": "<temporary directory>", "passed": false, "detail": "could not create a temporary directory"})];
    };
    for root in roots {
        let mut modules = Vec::new();
        for path in iter_sources(root) {
            let Ok(text) = fs::read_to_string(&path) else {
                results.push(json!({"case": path.to_string_lossy(), "passed": false, "detail": "could not read source"}));
                continue;
            };
            match parse_source(&text, None, &path.to_string_lossy(), None, legacy) {
                Ok(module) => modules.push(module),
                Err(error) => results.push(json!({"case": path.to_string_lossy(), "passed": false, "detail": error})),
            }
        }
        for module in &modules {
            for (owner, doc) in iter_docs(module) {
                for test in &doc.tests {
                    let case = format!("{owner}.{}", test.name);
                    if pattern.is_some_and(|pattern| !case.contains(pattern)) {
                        continue;
                    }
                    if test.mode == "transcript" {
                        results.push(json!({"case": case, "passed": false, "detail": "transcript tests have no executable runner"}));
                        println!("FAIL {case}");
                        continue;
                    }
                    if test.input.is_empty() {
                        results.push(json!({"case": case, "passed": false, "detail": "test has no --- input section"}));
                        println!("FAIL {case}");
                        continue;
                    }
                    let directory = workspace.path().join(format!("{:04}", results.len()));
                    let _ = fs::create_dir_all(&directory);
                    let program = directory.join("Main.cinch");
                    let _ = fs::write(&program, wrap_program(&test.input));
                    let stdin_path = directory.join("stdin.txt");
                    if let Some(stdin) = &test.stdin {
                        let _ = fs::write(&stdin_path, stdin);
                    }
                    let mut command = Command::new(compiler);
                    command.arg("run").arg("Main.cinch").current_dir(&directory);
                    if let Some(stdin) = &test.stdin {
                        if let Ok(file) = fs::File::open(&stdin_path) {
                            command.stdin(Stdio::from(file));
                        }
                    } else {
                        command.stdin(Stdio::null());
                    }
                    if !test.args.is_empty() {
                        command.arg("--");
                        command.args(&test.args);
                    }
                    let (code, stdout, stderr, timed_out) = match run_child(command, Duration::from_secs(timeout)) {
                        Ok(result) => result,
                        Err(error) => {
                            results.push(json!({"case": case, "passed": false, "detail": error}));
                            println!("FAIL {case}");
                            println!("{error}");
                            continue;
                        }
                    };
                    let (passed, detail) = if timed_out {
                        (false, format!("timed out after {timeout}s"))
                    } else if let Some(error) = &test.error {
                        let combined = format!("{stderr}{stdout}");
                        (code != 0 && combined.contains(error), format!("exit={code}, stdout={stdout:?}, stderr={stderr:?}"))
                    } else {
                        let mut passed = code == test.exit;
                        if passed {
                            if let Some(expect) = &test.expect {
                                passed = stdout.trim_end_matches('\n') == expect.trim_end_matches('\n');
                            }
                        }
                        (passed, format!("exit={code} (expected {}), stdout={stdout:?}, stderr={stderr:?}", test.exit))
                    };
                    results.push(json!({"case": case, "passed": passed, "detail": detail}));
                    println!("{} {case}", if passed { "PASS" } else { "FAIL" });
                    if !passed {
                        println!("{detail}");
                    }
                }
            }
        }
    }
    results
}

fn option_value(args: &[String], index: &mut usize, flag: &str) -> Result<String, String> {
    *index += 1;
    args.get(*index).cloned().ok_or_else(|| format!("{flag} needs a value"))
}

fn parse_extract(args: &[String]) -> Result<(), String> {
    let mut source = None;
    let mut iface = None;
    let mut module = None;
    let mut legacy = false;
    let mut out = None;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--iface" => iface = Some(PathBuf::from(option_value(args, &mut index, "--iface")?)),
            "--module" => module = Some(option_value(args, &mut index, "--module")?),
            "--legacy" => legacy = true,
            "--out" | "-o" => out = Some(PathBuf::from(option_value(args, &mut index, "--out")?)),
            other if source.is_none() => source = Some(PathBuf::from(other)),
            other => return Err(format!("unknown argument {other}")),
        }
        index += 1;
    }
    let source = source.ok_or("extract needs a source path")?;
    let text = fs::read_to_string(&source).map_err(|error| format!("{}: {error}", source.display()))?;
    let iface = match iface {
        Some(path) => Some(read_json(&path)?),
        None => None,
    };
    let parsed = parse_source(&text, module.as_deref(), &source.to_string_lossy(), iface.as_ref(), legacy)?;
    let payload = canonical_json(&parsed.to_value());
    if let Some(path) = out {
        fs::write(&path, payload).map_err(|error| format!("{}: {error}", path.display()))?;
    } else {
        print!("{payload}");
    }
    if !parsed.orphans.is_empty() {
        return Err("source contains unattached documentation".into());
    }
    Ok(())
}

fn parse_render(args: &[String]) -> Result<(), String> {
    let mut source = None;
    let mut iface = None;
    let mut module = None;
    let mut legacy = false;
    let mut plain = false;
    let mut out = None;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--iface" => iface = Some(PathBuf::from(option_value(args, &mut index, "--iface")?)),
            "--module" => module = Some(option_value(args, &mut index, "--module")?),
            "--legacy" => legacy = true,
            "--plain" => plain = true,
            "--out" | "-o" => out = Some(PathBuf::from(option_value(args, &mut index, "--out")?)),
            other if source.is_none() => source = Some(PathBuf::from(other)),
            other => return Err(format!("unknown argument {other}")),
        }
        index += 1;
    }
    let source = source.ok_or("render needs a source path")?;
    let text = fs::read_to_string(&source).map_err(|error| format!("{}: {error}", source.display()))?;
    let iface = match iface {
        Some(path) => Some(read_json(&path)?),
        None => None,
    };
    let parsed = parse_source(&text, module.as_deref(), &source.to_string_lossy(), iface.as_ref(), legacy)?;
    let rendered = render_module(&parsed, plain);
    if let Some(path) = out {
        fs::write(&path, rendered).map_err(|error| format!("{}: {error}", path.display()))?;
    } else {
        print!("{rendered}");
    }
    Ok(())
}

fn parse_index(args: &[String]) -> Result<(), String> {
    let mut root = None;
    let mut legacy = false;
    let mut out = None;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--legacy" => legacy = true,
            "--out" | "-o" => out = Some(PathBuf::from(option_value(args, &mut index, "--out")?)),
            other if root.is_none() => root = Some(PathBuf::from(other)),
            other => return Err(format!("unknown argument {other}")),
        }
        index += 1;
    }
    let root = root.ok_or("index needs a directory or source path")?;
    let payload = canonical_json(&build_index(&root, legacy)?);
    if let Some(path) = out {
        fs::write(&path, payload).map_err(|error| format!("{}: {error}", path.display()))?;
    } else {
        print!("{payload}");
    }
    Ok(())
}

fn parse_lookup(args: &[String]) -> Result<(), String> {
    let mut symbol = None;
    let mut root = PathBuf::from("seed/prelude");
    let mut legacy = false;
    let mut as_json = false;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--dir" => root = PathBuf::from(option_value(args, &mut index, "--dir")?),
            "--legacy" => legacy = true,
            "--json" => as_json = true,
            other if symbol.is_none() => symbol = Some(other.to_string()),
            other => return Err(format!("unknown argument {other}")),
        }
        index += 1;
    }
    let symbol = symbol.ok_or("lookup needs a symbol")?;
    let data = build_index(&root, legacy)?;
    let symbols = data.get("symbols").and_then(Value::as_array).cloned().unwrap_or_default();
    let found = symbols
        .iter()
        .find(|item| item.get("id").and_then(Value::as_str) == Some(&symbol))
        .or_else(|| {
            symbols
                .iter()
                .find(|item| item.get("name").and_then(Value::as_str) == Some(&symbol))
        })
        .ok_or_else(|| format!("no documentation for {symbol}"))?;
    if as_json {
        print!("{}", canonical_json(found));
    } else {
        let sig = found
            .get("prettySignature")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .or_else(|| found.get("signature").and_then(Value::as_str))
            .unwrap_or("");
        println!(
            "{} ({})\n{}:{}",
            found.get("id").and_then(Value::as_str).unwrap_or(""),
            found.get("kind").and_then(Value::as_str).unwrap_or(""),
            found.get("source").and_then(Value::as_str).unwrap_or(""),
            found.get("line").and_then(Value::as_u64).unwrap_or(0),
        );
        if !sig.is_empty() {
            println!("{sig}");
        }
        println!(
            "\n{}",
            found
                .get("summary")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .unwrap_or("(no summary)"),
        );
    }
    Ok(())
}

fn search_entries_from_value(data: &Value) -> Vec<SearchEntry> {
    let items = data
        .get("symbols")
        .or_else(|| data.get("entries"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    items
        .into_iter()
        .map(|item| {
            let signature = json_str(&item, "signature");
            let pretty = {
                let p = json_str(&item, "prettySignature");
                if !p.is_empty() {
                    p
                } else {
                    let p2 = json_str(&item, "pretty");
                    if !p2.is_empty() {
                        p2
                    } else {
                        pretty_signature(&signature, true)
                    }
                }
            };
            SearchEntry {
                id: json_str(&item, "id"),
                module: json_str(&item, "module"),
                kind: json_str(&item, "kind"),
                name: json_str(&item, "name"),
                signature,
                pretty_signature: pretty,
                summary: json_str(&item, "summary"),
                source: json_str(&item, "source"),
                line: item.get("line").and_then(Value::as_u64).unwrap_or(0) as usize,
            }
        })
        .collect()
}

fn parse_search(args: &[String]) -> Result<(), String> {
    let mut query_parts = Vec::new();
    let mut root = PathBuf::from("seed/prelude");
    let mut index_file: Option<PathBuf> = None;
    let mut legacy = true;
    let mut as_json = false;
    let mut limit = 25usize;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--dir" => root = PathBuf::from(option_value(args, &mut index, "--dir")?),
            "--index" => index_file = Some(PathBuf::from(option_value(args, &mut index, "--index")?)),
            "--legacy" => legacy = true,
            "--strict-comments" => legacy = false,
            "--json" => as_json = true,
            "--limit" | "-n" => {
                limit = option_value(args, &mut index, "--limit")?
                    .parse()
                    .map_err(|_| "--limit expects a positive integer")?;
            }
            other => query_parts.push(other.to_string()),
        }
        index += 1;
    }
    let query = query_parts.join(" ");
    if query.trim().is_empty() {
        return Err("search needs a query (name, type signature, +Module, or is:kind)".into());
    }
    let data = match index_file {
        Some(path) => read_json(&path)?,
        None => build_index(&root, legacy)?,
    };
    let entries = search_entries_from_value(&data);
    let hits = doc_search::search_entries(&entries, &query);
    if as_json {
        let rows: Vec<Value> = hits
            .iter()
            .take(limit)
            .map(|hit| {
                json!({
                    "id": hit.entry.id,
                    "module": hit.entry.module,
                    "kind": hit.entry.kind,
                    "name": hit.entry.name,
                    "signature": hit.entry.signature,
                    "prettySignature": hit.entry.pretty_signature,
                    "summary": hit.entry.summary,
                    "source": hit.entry.source,
                    "line": hit.entry.line,
                    "score": hit.score,
                })
            })
            .collect();
        print!("{}", canonical_json(&json!({"query": query, "total": hits.len(), "results": rows})));
        return Ok(());
    }
    if hits.is_empty() {
        return Err(format!("no matches for {query:?}"));
    }
    for hit in hits.iter().take(limit) {
        let sig = if hit.entry.pretty_signature.is_empty() {
            hit.entry.name.as_str()
        } else {
            hit.entry.pretty_signature.as_str()
        };
        println!("{:<24} {}", hit.entry.module, sig);
        if !hit.entry.summary.is_empty() {
            println!("{:<24} {}", "", hit.entry.summary);
        }
        println!("{:<24} {}:{} ({})", "", hit.entry.source, hit.entry.line, hit.entry.kind);
    }
    if hits.len() > limit {
        println!("({} more matches; pass --limit N to show more)", hits.len() - limit);
    }
    Ok(())
}

fn parse_html(args: &[String]) -> Result<(), String> {
    let mut root = None;
    let mut out_dir = PathBuf::from("docs");
    let mut iface_dir: Option<PathBuf> = None;
    let mut legacy = false;
    let mut title = "Cinch API documentation".to_string();
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--out-dir" | "-o" => out_dir = PathBuf::from(option_value(args, &mut index, "--out-dir")?),
            "--iface-dir" => iface_dir = Some(PathBuf::from(option_value(args, &mut index, "--iface-dir")?)),
            "--legacy" => legacy = true,
            "--title" => title = option_value(args, &mut index, "--title")?,
            other if root.is_none() => root = Some(PathBuf::from(other)),
            other => return Err(format!("unknown argument {other}")),
        }
        index += 1;
    }
    let root = root.ok_or("html needs a directory or source path")?;
    let (mods, syms) = doc_html::generate_html_site(&root, &out_dir, iface_dir.as_deref(), legacy, &title)?;
    println!("Wrote HTML documentation for {mods} module(s) ({syms} symbols) to {}", out_dir.display());
    Ok(())
}

fn parse_test_command(args: &[String]) -> Result<(), String> {
    let mut roots = Vec::new();
    let mut compiler = PathBuf::from("cinch");
    let mut legacy = false;
    let mut pattern = None;
    let mut timeout = 90u64;
    let mut report = None;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--compiler" => compiler = PathBuf::from(option_value(args, &mut index, "--compiler")?),
            "--legacy" => legacy = true,
            "--match" => pattern = Some(option_value(args, &mut index, "--match")?),
            "--timeout" => timeout = option_value(args, &mut index, "--timeout")?.parse().map_err(|_| "--timeout expects seconds")?,
            "--report" => report = Some(PathBuf::from(option_value(args, &mut index, "--report")?)),
            other => roots.push(PathBuf::from(other)),
        }
        index += 1;
    }
    if roots.is_empty() {
        return Err("test needs at least one source or directory".into());
    }
    if !compiler.exists() && compiler.components().count() > 1 {
        return Err(format!("compiler not found: {}", compiler.display()));
    }
    let compiler = fs::canonicalize(&compiler).unwrap_or(compiler);
    let results = run_doc_tests(&roots, legacy, &compiler, pattern.as_deref(), timeout);
    if results.is_empty() {
        return Err("no documentation tests matched".into());
    }
    if let Some(path) = report {
        let compiler_sha = fs::read(&compiler)
            .map(|bytes| format!("{:x}", Sha256::digest(&bytes)))
            .unwrap_or_default();
        let payload = json!({"compilerSha256": compiler_sha, "tests": results});
        fs::write(&path, canonical_json(&payload)).map_err(|error| format!("{}: {error}", path.display()))?;
    }
    let failed = results.iter().filter(|item| item.get("passed").and_then(Value::as_bool) != Some(true)).count();
    println!("{}/{} documentation tests passed", results.len() - failed, results.len());
    if failed > 0 {
        return Err(String::new());
    }
    Ok(())
}

fn parse_markdown(args: &[String]) -> Result<(), String> {
    let mut source = None;
    let mut out = None;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--out" | "-o" => out = Some(PathBuf::from(option_value(args, &mut index, "--out")?)),
            other if source.is_none() => source = Some(PathBuf::from(other)),
            other => return Err(format!("unknown argument {other}")),
        }
        index += 1;
    }
    let text = if let Some(path) = source {
        fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?
    } else {
        let mut text = String::new();
        std::io::stdin()
            .read_to_string(&mut text)
            .map_err(|error| error.to_string())?;
        text
    };
    let transformed = highlight::markdown(&text);
    if let Some(path) = out {
        fs::write(&path, transformed).map_err(|error| format!("{}: {error}", path.display()))?;
    } else {
        print!("{transformed}");
    }
    Ok(())
}

fn parse_highlight(args: &[String]) -> Result<(), String> {
    let mut source = None;
    let mut out = None;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--out" | "-o" => out = Some(PathBuf::from(option_value(args, &mut index, "--out")?)),
            other if source.is_none() => source = Some(PathBuf::from(other)),
            other => return Err(format!("unknown argument {other}")),
        }
        index += 1;
    }
    let source = source.ok_or("highlight needs a source path")?;
    let text = fs::read_to_string(&source).map_err(|error| format!("{}: {error}", source.display()))?;
    let html = highlight::html(&text);
    if let Some(path) = out {
        fs::write(&path, html).map_err(|error| format!("{}: {error}", path.display()))?;
    } else {
        print!("{html}");
    }
    Ok(())
}

/// Entry point for `cinch doc ...`.
pub fn cli(args: &[String]) -> i32 {
    let Some(command) = args.first().map(String::as_str) else {
        eprintln!("cinch doc: expected extract, render, html, search, lookup, index, test, highlight, or markdown");
        return 2;
    };
    let result = match command {
        "extract" => parse_extract(&args[1..]),
        "render" => parse_render(&args[1..]),
        "html" => parse_html(&args[1..]),
        "search" => parse_search(&args[1..]),
        "lookup" => parse_lookup(&args[1..]),
        "index" => parse_index(&args[1..]),
        "test" => parse_test_command(&args[1..]),
        "markdown" => parse_markdown(&args[1..]),
        "highlight" => parse_highlight(&args[1..]),
        other => Err(format!("unknown doc command {other}")),
    };
    match result {
        Ok(()) => 0,
        Err(message) => {
            if !message.is_empty() {
                eprintln!("cinch doc: {message}");
            }
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CANONICAL: &str = r#"-- | The demo module.
--
-- See [the option](symbol:Demo.Option).
module Demo

  -- | The option type.
  data Option a
    -- | No value.
    None: Option a
    Some: a -> Option a
    -- ^ A present value.

  -- | Map a function.
  --
  -- ```cinch
  -- map f (Some 1)
  -- ```
  --
  -- The bound is $O(1)$ and the identity is:
  --
  -- $$map id x = x$$
  --
  -- ```cinch test name=map-some
  -- --- input
  -- map (\x -> x + 1) (Some 1)
  -- --- expect
  -- Some 2
  -- ```
  --
  -- @since 0.1.0
  -- @see Demo.Option
  -- @param f the transformation
  -- @param o the option
  -- @typeparam a the input element
  -- @returns the mapped option
  map: forall a b. (f: a -> b) -> (o: Option a) -> Option b

  -- | Add two numbers.
  --
  -- @param x the first number
  -- @arg y the second number
  add: Int -> Int -> Int

  -- | A nested binder.
  nested: forall a b c. (g: a -> (b -> c)) -> a -> b -> c
"#;

    #[test]
    fn parses_canonical_docs() {
        let module = parse_source(CANONICAL, Some("Demo"), "Demo.cinch", None, false).unwrap();
        assert_eq!(module.doc.as_ref().unwrap().summary, "The demo module.");
        assert_eq!(module.diagnostics.len(), 0);
        assert_eq!(module.orphans.len(), 0);
        let map = module.declarations.iter().find(|decl| decl.name == "map").unwrap();
        let doc = map.doc.as_ref().unwrap();
        assert_eq!(doc.tests.len(), 1);
        assert_eq!(doc.tests[0].name, "map-some");
        assert_eq!(doc.math.len(), 2);
        let params = map.parameters();
        assert_eq!(params[0].name, "f");
        assert_eq!(params[0].ty, "a -> b");
        assert_eq!(params[0].doc, "the transformation");
        assert_eq!(params[1].name, "o");
        assert_eq!(params[1].ty, "Option a");
        assert_eq!(doc.tags["typeParams"][0]["name"], "a");
        let nested = module.declarations.iter().find(|decl| decl.name == "nested").unwrap();
        assert_eq!(nested.parameters()[0].ty, "a -> (b -> c)");
    }

    #[test]
    fn nested_fence_is_literal() {
        let source = r#"-- | Nested fences.
--
-- ````markdown
-- ```cinch test name=literal
-- --- input
-- main = 0
-- ```
-- @since not a tag
-- ````
--
-- ```cinch test name=real
-- --- input
-- main = 0
-- --- exit
-- 0
-- ```
module Demo
"#;
        let module = parse_source(source, Some("Demo"), "Demo.cinch", None, false).unwrap();
        let doc = module.doc.as_ref().unwrap();
        assert_eq!(doc.tests.len(), 1);
        assert_eq!(doc.tests[0].name, "real");
        assert!(doc.tags.get("since").is_none());
    }

    #[test]
    fn renders_named_parameter_sections() {
        let module = parse_source(CANONICAL, Some("Demo"), "Demo.cinch", None, false).unwrap();
        let rendered = render_module(&module, true);
        assert!(rendered.contains("**Parameters**"));
        assert!(rendered.contains("`f`: the transformation"));
        assert!(rendered.contains("**Type parameters**"));
    }

    #[test]
    fn parses_test_sections_and_protects_tags() {
        let source = r#"-- | A test case.
--
-- ```cinch test name=main
-- --- input
-- main
-- --- args
-- --verbose input.txt
-- --- stdin
-- hello
-- --- expect
-- hello
-- --- exit
-- 0
-- ```
--
-- ```cinch test name=tag-text
-- --- input
-- value
-- --- expect
-- @since is example text
-- ```
module Demo where
"#;
        let module = parse_source(source, Some("Demo"), "Demo.cinch", None, false).unwrap();
        let doc = module.doc.as_ref().unwrap();
        assert_eq!(doc.tests.len(), 2);
        let main = &doc.tests[0];
        assert_eq!(main.args, ["--verbose", "input.txt"]);
        assert_eq!(main.stdin.as_deref(), Some("hello"));
        assert_eq!(main.expect.as_deref(), Some("hello"));
        assert_eq!(main.exit, 0);
        assert!(doc.tags.get("since").is_none());
    }

    #[test]
    fn reports_orphans_and_duplicate_docs() {
        let orphan = parse_source(
            "-- | unattached\nimport Demo\nmodule Demo where\n",
            Some("Demo"),
            "Demo.cinch",
            None,
            false,
        )
        .unwrap();
        assert_eq!(orphan.orphans.len(), 1);
        assert_eq!(orphan.orphans[0]["kind"], "leading");

        let duplicate = parse_source(
            "-- | first\n-- | second\nvalue: Int\nmodule Demo\n",
            Some("Demo"),
            "Demo.cinch",
            None,
            false,
        )
        .unwrap();
        assert!(duplicate.diagnostics.iter().any(|item| item["code"] == "duplicate-doc"));
    }

    #[test]
    fn uses_checked_interface_identity() {
        let iface = json!({
            "module": "Demo",
            "exports": {
                "values": [{"name": "value", "symbol": "Demo.value", "scheme": "Int"}],
            }
        });
        let module = parse_source(
            "-- | value doc\nvalue: Int\nmodule Demo\n",
            Some("Demo"),
            "Demo.cinch",
            Some(&iface),
            false,
        )
        .unwrap();
        let value = module.declarations.iter().find(|decl| decl.name == "value").unwrap();
        assert_eq!(value.id, "Demo.value");
        assert_eq!(value.signature, "Int");
    }

    #[test]
    fn cli_extract_writes_canonical_json() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("Demo.cinch");
        let out = temp.path().join("Demo.cinchdoc");
        fs::write(&source, "-- | Demo.\nvalue: Int\nmodule Demo\n").unwrap();
        let status = cli(&[
            "extract".into(),
            source.to_string_lossy().into_owned(),
            "--legacy".into(),
            "--out".into(),
            out.to_string_lossy().into_owned(),
        ]);
        assert_eq!(status, 0);
        let value: Value = serde_json::from_str(&fs::read_to_string(&out).unwrap()).unwrap();
        assert_eq!(value["module"], "Demo");
        assert_eq!(value["declarations"][0]["id"], "Demo.value");
    }

    #[test]
    fn render_uses_tree_sitter_highlighting() {
        let module = parse_source(CANONICAL, Some("Demo"), "Demo.cinch", None, false).unwrap();
        let rendered = render_module(&module, false);
        assert!(rendered.contains("class=\"cinch-highlight\""), "{rendered}");
        assert!(rendered.contains("tok-keyword"), "{rendered}");
    }

    #[cfg(unix)]
    #[test]
    fn runs_a_documentation_test_with_a_compiler() {
        use std::os::unix::fs::PermissionsExt;
        let temp = tempfile::tempdir().unwrap();
        let compiler = temp.path().join("fake-cinch");
        fs::write(&compiler, "#!/bin/sh\nprintf ok\n").unwrap();
        let mut permissions = fs::metadata(&compiler).unwrap().permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(&compiler, permissions).unwrap();
        let source = temp.path().join("Demo.cinch");
        fs::write(
            &source,
            r#"-- | A test.
--
-- ```cinch test name=ok
-- --- input
-- main = 0
-- --- expect
-- ok
-- --- exit
-- 0
-- ```
module Demo
"#,
        )
        .unwrap();
        let results = run_doc_tests(&[source], false, &compiler, None, 10);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0]["passed"], true, "{results:?}");
    }

    #[test]
    fn render_includes_synopsis_grouped_sections_and_anchors() {
        let module = parse_source(CANONICAL, Some("Demo"), "Demo.cinch", None, false).unwrap();
        let rendered = render_module(&module, true);
        assert!(rendered.contains("## Synopsis"), "{rendered}");
        assert!(rendered.contains("## Types"), "{rendered}");
        assert!(rendered.contains("## Values"), "{rendered}");
        assert!(rendered.contains("<a id=\"t-Option\"></a>"), "{rendered}");
        assert!(rendered.contains("<a id=\"v-map\"></a>"), "{rendered}");
    }

    #[test]
    fn build_index_and_cli_search_support_type_queries() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("Demo.cinch");
        fs::write(&source, CANONICAL).unwrap();

        let idx = build_index(temp.path(), false).unwrap();
        let symbols = idx["symbols"].as_array().unwrap();
        let add_entry = symbols.iter().find(|s| s["name"] == "add").unwrap();
        assert_eq!(add_entry["prettySignature"], "add: Int -> Int -> Int");

        let status = cli(&[
            "search".into(),
            "Int -> Int -> Int".into(),
            "--dir".into(),
            temp.path().to_string_lossy().into_owned(),
        ]);
        assert_eq!(status, 0);
    }

    #[test]
    fn cli_html_generates_searchable_hackage_site() {
        let temp = tempfile::tempdir().unwrap();
        let src_dir = temp.path().join("src");
        let out_dir = temp.path().join("html");
        fs::create_dir_all(&src_dir).unwrap();
        fs::write(src_dir.join("Demo.cinch"), CANONICAL).unwrap();

        let status = cli(&[
            "html".into(),
            src_dir.to_string_lossy().into_owned(),
            "--out-dir".into(),
            out_dir.to_string_lossy().into_owned(),
            "--title".into(),
            "Demo Docs".into(),
        ]);
        assert_eq!(status, 0);
        assert!(out_dir.join("index.html").exists());
        assert!(out_dir.join("Demo.html").exists());
        assert!(out_dir.join("source/Demo.html").exists());
        assert!(out_dir.join("search-index.json").exists());
        assert!(out_dir.join("style.css").exists());
        assert!(out_dir.join("search.js").exists());

        let demo_html = fs::read_to_string(out_dir.join("Demo.html")).unwrap();
        assert!(demo_html.contains("class=\"synopsis\""), "{demo_html}");
        assert!(demo_html.contains("doc-type-link"), "{demo_html}");
        assert!(demo_html.contains("source/Demo.html#L"), "{demo_html}");
    }

    #[test]
    fn m1_2a_nested_slash_paths_preserve_module_name_and_root_rel_source_href() {
        let temp = tempfile::tempdir().unwrap();
        let src_dir = temp.path().join("src");
        let out_dir = temp.path().join("html");
        fs::create_dir_all(src_dir.join("data")).unwrap();
        let nested_src = "export id-fn\nid-fn: Int -> Int\nid-fn x = x\n";
        fs::write(src_dir.join("data/list.cinch"), nested_src).unwrap();

        let idx = build_index(&src_dir, false).unwrap();
        let symbols = idx["symbols"].as_array().unwrap();
        assert!(
            symbols.iter().any(|s| s["module"] == "data/list" && s["name"] == "id-fn"),
            "expected module data/list in search index: {symbols:?}"
        );

        let status = cli(&[
            "html".into(),
            src_dir.to_string_lossy().into_owned(),
            "--out-dir".into(),
            out_dir.to_string_lossy().into_owned(),
            "--title".into(),
            "Nested Docs".into(),
        ]);
        assert_eq!(status, 0);
        let page_path = out_dir.join("data/list.html");
        assert!(page_path.exists(), "expected {}", page_path.display());
        let page_html = fs::read_to_string(&page_path).unwrap();
        assert!(
            page_html.contains("href=\"../source/data/list.html#L"),
            "expected root_rel source href in nested module page: {page_html}"
        );
        let search_index: Value = serde_json::from_str(
            &fs::read_to_string(out_dir.join("search-index.json")).unwrap(),
        )
        .unwrap();
        let entries = search_index["entries"].as_array().unwrap();
        assert!(
            entries.iter().any(|e| e["module"] == "data/list" && e["name"] == "id-fn"),
            "expected module data/list in HTML search-index.json: {entries:?}"
        );
    }

    #[test]
    fn named_instance_and_unnamed_instance_attach_documentation() {
        let source = r#"-- | Mapper signature.
signature Mapper f
  smap: (a -> b) -> f a -> f b

-- | Box type.
data Box a
  | MkBox a

-- | Named instance.
named instance box-mapper: Mapper Box
  smap fn b = case b of
    MkBox x -> MkBox (fn x)
"#;
        let module = parse_source(source, Some("Demo"), "Demo.cinch", None, false).unwrap();
        assert!(
            module.diagnostics.is_empty(),
            "unexpected diagnostics: {:?}",
            module.diagnostics
        );
        let inst = module
            .declarations
            .iter()
            .find(|d| d.kind == "instance" && d.name == "box-mapper")
            .expect("expected named instance box-mapper declaration");
        assert!(inst.doc.is_some());
    }

    #[test]
    fn unnamed_constrained_and_forall_instances_and_pipe_ctors_attach_docs() {
        let source = r#"-- | Demo module.
module Demo

  -- | Shape type.
  data Shape
    -- | Circle.
    | Circle Nat
    -- | Rect.
    | Rect Nat Nat

  -- | FromMap instance.
  instance (Hash k, Eq k) => FromMap (HashMap k v) k v
    from-map _ = 0

  -- | Forall Eq instance.
  instance forall a. Eq a => Eq (Box a)
    eq _ _ = True
"#;
        let module = parse_source(source, Some("Demo"), "Demo.cinch", None, false).unwrap();
        assert!(
            module.diagnostics.is_empty(),
            "unexpected diagnostics: {:?}",
            module.diagnostics
        );
        assert!(
            module.orphans.is_empty(),
            "unexpected unattached docs (orphans): {:?}",
            module.orphans
        );

        let shape = module
            .declarations
            .iter()
            .find(|d| d.kind == "data" && d.name == "Shape")
            .expect("expected Shape declaration");
        let circle = shape
            .children
            .iter()
            .find(|c| c.kind == "constructor" && c.name == "Circle")
            .expect("expected Circle constructor child");
        assert_eq!(circle.doc.as_ref().unwrap().summary, "Circle.");
        let rect = shape
            .children
            .iter()
            .find(|c| c.kind == "constructor" && c.name == "Rect")
            .expect("expected Rect constructor child");
        assert_eq!(rect.doc.as_ref().unwrap().summary, "Rect.");

        let from_map = module
            .declarations
            .iter()
            .find(|d| d.kind == "instance" && d.name == "FromMap (HashMap k v) k v")
            .expect("expected FromMap instance");
        assert_eq!(from_map.doc.as_ref().unwrap().summary, "FromMap instance.");

        let eq_box = module
            .declarations
            .iter()
            .find(|d| d.kind == "instance" && d.name == "Eq (Box a)")
            .expect("expected Eq (Box a) instance");
        assert_ne!(eq_box.name, "forall");
        assert!(!eq_box.id.ends_with(".forall"), "id={}", eq_box.id);
        assert_eq!(eq_box.doc.as_ref().unwrap().summary, "Forall Eq instance.");
    }
}
