//! Tree-sitter library grammars and inherited host-language compositions.
use crate::engine::{Engine, Failure, Grammar};
use cinch_bootstrap::json::{parse, Json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};
fn fail(message: impl Into<String>) -> Failure {
    Failure::new(0, message)
}
fn string(s: &str) -> Json {
    Json::Str(s.into())
}
fn q(s: &str) -> String {
    string(s).to_python_default()
}
fn field<'a>(j: &'a Json, key: &str) -> Result<&'a Json, Failure> {
    j.get(key)
        .ok_or_else(|| fail(format!("missing editor grammar field {key}")))
}
fn text<'a>(j: &'a Json, key: &str) -> Result<&'a str, Failure> {
    field(j, key)?
        .as_str()
        .ok_or_else(|| fail(format!("expected string {key}")))
}
fn object(j: &Json) -> Result<&BTreeMap<String, Json>, Failure> {
    j.as_object().ok_or_else(|| fail("expected grammar object"))
}
fn regex_escape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if !c.is_alphanumeric() && c != '_' {
            out.push('\\');
        }
        out.push(c);
    }
    out
}
fn language(j: &Json) -> Result<String, Failure> {
    Ok(format!("cinch_{}", text(j, "name")?.replace('-', "_")))
}
fn raw(j: &Json) -> bool {
    j.get("editor").and_then(|v| v.get_str("reader")) == Some("text-tag-code")
}
fn prepare(here: &Path, name: &str) -> Result<PathBuf, Failure> {
    let d = here
        .join("editor")
        .join(format!("tree-sitter-{}", name.replace('_', "-")));
    fs::create_dir_all(d.join("src"))?;
    fs::create_dir_all(d.join("queries"))?;
    Ok(d)
}
pub(crate) fn files(dir: &Path, suffix: &str) -> Result<Vec<PathBuf>, Failure> {
    let mut out = Vec::new();
    for e in fs::read_dir(dir)? {
        let p = e?.path();
        if p.is_file() && p.file_name().unwrap().to_string_lossy().ends_with(suffix) {
            out.push(p);
        }
    }
    out.sort();
    Ok(out)
}
struct Converter {
    captures: BTreeMap<String, (String, String)>,
    ids: BTreeMap<(String, String), String>,
    serial: usize,
}
impl Converter {
    fn convert(&mut self, p: &Json) -> Result<String, Failure> {
        if let Some(s) = p.as_str() {
            return Ok(q(s));
        }
        if let Some(a) = p.as_array() {
            return Ok(format!("seq({})", self.list(a)?));
        }
        if let Some(c) = p.get_str("capture") {
            let of = field(p, "of")?;
            if of.get("many").is_some() {
                return self.convert(of);
            }
            let identity = (c.to_owned(), of.to_python_default());
            let key = if let Some(k) = self.ids.get(&identity) {
                k.clone()
            } else {
                self.serial += 1;
                let k = format!("capture_{c}_{}", self.serial);
                self.ids.insert(identity, k.clone());
                let value = self.convert(of)?;
                self.captures.insert(k.clone(), (c.into(), value));
                k
            };
            return Ok(format!("field({}, $.{key})", q(c)));
        }
        if let Some(s) = p.get_str("ref") {
            return Ok(format!("$.{}", s.replace('-', "_")));
        }
        if let Some(s) = p.get_str("regex") {
            return Ok(format!("/{}/", s.replace('/', "\\/")));
        }
        if let Some(v) = p.get("quote") {
            return self.convert(v);
        }
        if p.get("host").is_some() {
            return Ok("$.host_expression".into());
        }
        if let Some(a) = p.get("choice").and_then(Json::as_array) {
            return Ok(format!("choice({})", self.list(a)?));
        }
        if let Some(v) = p.get("many") {
            return Ok(format!(
                "{}({})",
                if p.get("min").and_then(Json::as_i64).unwrap_or(0) != 0 {
                    "repeat1"
                } else {
                    "repeat"
                },
                self.convert(v)?
            ));
        }
        Err(fail(format!(
            "unsupported editor pattern {}",
            p.to_canonical()
        )))
    }
    fn list(&mut self, a: &[Json]) -> Result<String, Failure> {
        a.iter()
            .map(|v| self.convert(v))
            .collect::<Result<Vec<_>, _>>()
            .map(|v| v.join(", "))
    }
}
pub fn generate(here: &Path, path: &Path) -> Result<PathBuf, Failure> {
    let grammar = Grammar::load(path)?;
    let data = &grammar.data;
    let name = language(data)?;
    let directory = prepare(here, &name)?;
    let mut c = Converter {
        captures: BTreeMap::new(),
        ids: BTreeMap::new(),
        serial: 0,
    };
    let mut entries = vec![
        format!(
            "    source_file: $ => repeat1(seq(\"{{\", $.{})), ",
            text(data, "entry")?.replace('-', "_")
        ),
        "    host_expression: $ => seq(\"{\", optional($.host_code), \"}\"),".into(),
    ];
    let rules = object(field(data, "rules")?)?;
    for (key, value) in rules {
        entries.push(format!(
            "    {}: $ => {},",
            key.replace('-', "_"),
            c.convert(field(value, "pattern")?)?
        ));
    }
    for (key, (_, value)) in &c.captures {
        entries.push(format!("    {key}: $ => {value},"));
    }
    fs::write(directory.join("grammar.js"),format!("// Generated by cinch-malleable; edit the syntax library.\nmodule.exports = grammar({{\n  name: {name:?},\n  externals: $ => [$.host_code],\n  extras: $ => [/\\s/],\n  rules: {{\n{}\n  }}\n}});\n",entries.join("\n")))?;
    fs::write(
        directory.join("src/scanner.c"),
        SCANNER.replace("LANGUAGE", &name),
    )?;
    let camel = name
        .split('_')
        .map(|s| {
            let mut c = s.chars();
            c.next()
                .map(|v| v.to_uppercase().collect::<String>() + c.as_str())
                .unwrap_or_default()
        })
        .collect::<String>();
    let metadata = format!(
        r#"{{"grammars":[{{"name":{n},"camelcase":{camel},"scope":{scope},"path":".","file-types":[{n}],"injection-regex":{regex},"highlights":"queries/highlights.scm","injections":"queries/injections.scm"}}],"metadata":{{"version":"0.1.0","license":"UNLICENSED","description":"Experimental Cinch syntax library","authors":[{{"name":"Cinch"}}],"links":{{"repository":"https://github.com/mercurytechnologies/designing-a-safe-language"}}}},"bindings":{{}}}}"#,
        n = q(&name),
        camel = q(&camel),
        scope = q(&format!("source.{name}")),
        regex = q(&format!(
            "^(?:{name}|{})$",
            regex_escape(text(data, "name")?)
        ))
    );
    fs::write(
        directory.join("tree-sitter.json"),
        parse(&metadata)?.to_pretty() + "\n",
    )?;
    let mut highlights = Vec::new();
    for (key, (capture, _)) in &c.captures {
        if let Some(category) = data
            .get("editor")
            .and_then(|v| v.get("highlights"))
            .and_then(|v| v.get_str(capture))
        {
            highlights.push(format!("({key}) @{category}"));
        }
    }
    if rules.contains_key("text") {
        highlights.push("(text) @string".into());
    }
    fs::write(
        directory.join("queries/highlights.scm"),
        highlights.join("\n") + "\n",
    )?;
    fs::write(
        directory.join("queries/injections.scm"),
        "((host_code) @injection.content\n (#set! injection.language \"cinch_expr\"))\n",
    )?;
    Ok(directory)
}
fn root(here: &Path) -> Result<&Path, Failure> {
    here.parent()
        .and_then(Path::parent)
        .ok_or_else(|| fail("malleable directory has no repository root"))
}
fn injection_query(aliases: &BTreeMap<String, String>) -> String {
    aliases.iter().map(|(a,l)|format!("((macro_invocation (variable (identifier) @_syntax_name)\n  (token_tree) @injection.content)\n (#eq? @_syntax_name {})\n (#set! injection.language {})\n (#set! injection.combined))\n",q(a),q(l))).collect()
}
fn parent_scanner(base: &Path, name: &str, aliases: &BTreeSet<String>) -> Result<String, Failure> {
    let mut s = fs::read_to_string(base.join("src/scanner.c"))?.replace(
        "tree_sitter_cinch_external",
        &format!("tree_sitter_{name}_external"),
    );
    s = s.replace(
        "  bool bang_pending;",
        "  bool bang_pending;\n  bool syntax_markup;",
    );
    let condition = if aliases.is_empty() {
        "false".into()
    } else {
        aliases
            .iter()
            .map(|a| format!("strcmp(s->last_word, {}) == 0", q(a)))
            .collect::<Vec<_>>()
            .join(" || ")
    };
    let hooks=[("uint32_t tok_col) {\n  if (tc->kind == KIND_WORD)",format!("uint32_t tok_col) {{\n  bool syntax_markup = tc->symbol == BANG && ({condition});\n  if (tc->kind == KIND_WORD)")),("    s->bang_pending = true;","    s->bang_pending = true;\n    s->syntax_markup = syntax_markup;".into()),("/* The balanced raw capture of a macro token tree",format!("{PARENT_READER}\n/* The balanced raw capture of a macro token tree")),("if (!scan_token_tree(s, lexer, 1, '}')) return false;","if (s->syntax_markup) { if (!scan_markup_island(s, lexer)) return false; }\n      else if (!scan_token_tree(s, lexer, 1, '}')) return false;".into())];
    for (needle, replacement) in hooks {
        if !s.contains(needle) {
            return Err(fail(format!("parent scanner hook drifted: {needle}")));
        }
        s = s.replace(needle, &replacement);
    }
    Ok(s)
}
fn inherited(
    here: &Path,
    name: &str,
    camel: &str,
    file_type: &str,
    body: &str,
    aliases: &BTreeMap<String, String>,
    raw: &BTreeSet<String>,
) -> Result<PathBuf, Failure> {
    let directory = prepare(here, name)?;
    let base = root(here)?.join("tooling/tree-sitter-cinch");
    fs::write(directory.join("grammar.js"),format!("// Generated composition; the core grammar is inherited.\nconst base = require({});\nmodule.exports = grammar(base, {{name: {}, rules: {{ {body} }} }});\n",q(&base.join("grammar.js").to_string_lossy()),q(name)))?;
    fs::write(
        directory.join("src/scanner.c"),
        parent_scanner(&base, name, raw)?,
    )?;
    let mut metadata = parse(&fs::read_to_string(base.join("tree-sitter.json"))?)?;
    let g = metadata
        .as_object_mut()
        .and_then(|v| v.get_mut("grammars"))
        .and_then(Json::as_array_mut)
        .and_then(|v| v.first_mut())
        .and_then(Json::as_object_mut)
        .ok_or_else(|| fail("invalid parent tree-sitter metadata"))?;
    for (k, v) in [
        ("name", string(name)),
        ("camelcase", string(camel)),
        ("scope", string(&format!("source.{name}"))),
        ("file-types", Json::Array(vec![string(file_type)])),
        ("highlights", string("queries/highlights.scm")),
        ("injections", string("queries/injections.scm")),
    ] {
        g.insert(k.into(), v);
    }
    if name == "cinch_expr" {
        g.insert("injection-regex".into(), string("^cinch_expr$"));
    }
    fs::write(
        directory.join("tree-sitter.json"),
        metadata.to_pretty() + "\n",
    )?;
    let mut highlights =
        fs::read_to_string(root(here)?.join("tooling/editors/zed/languages/cinch/highlights.scm"))?
            .replace("(token_tree) @string", "");
    // The inherited grammar wraps even a bare identifier in `application`.
    // Require an argument before painting a head as a function, so ordinary
    // variables keep their structural highlight in host-code injections.
    highlights.push_str("\n(application . (variable (identifier) @function) (_))\n");
    if name == "cinch_project" {
        highlights.push_str("\n(syntax_import qualifier: (identifier) @keyword)\n");
    }
    fs::write(directory.join("queries/highlights.scm"), highlights)?;
    fs::write(
        directory.join("queries/injections.scm"),
        injection_query(aliases),
    )?;
    Ok(directory)
}
pub fn generate_expression(here: &Path) -> Result<PathBuf, Failure> {
    let mut aliases = BTreeMap::new();
    let mut raw_aliases = BTreeSet::new();
    for p in files(&here.join("syntax"), ".syntax.json")? {
        let g = Grammar::load(&p)?;
        let name = text(&g.data, "name")?.to_owned();
        if raw(&g.data) {
            raw_aliases.insert(name.clone());
        }
        aliases.insert(name, language(&g.data)?);
    }
    inherited(
        here,
        "cinch_expr",
        "CinchExpr",
        "cinch_expr",
        "source_file: $ => $._term",
        &aliases,
        &raw_aliases,
    )
}
pub fn generate_project(here: &Path, sources: &[PathBuf]) -> Result<PathBuf, Failure> {
    let mut aliases = BTreeMap::new();
    let mut raw_aliases = BTreeSet::new();
    for p in sources {
        let e = Engine::new(fs::read_to_string(p)?, p)?;
        for i in e.imports {
            let g = Grammar::load(Path::new(text(&i, "path")?))?;
            let alias = text(&i, "alias")?.to_owned();
            let lang = language(&g.data)?;
            if aliases.get(&alias).is_some_and(|v| v != &lang) {
                return Err(fail(format!("project has conflicting editor syntax alias `{alias}`; per-document parser selection is required")));
            }
            if raw(&g.data) {
                raw_aliases.insert(alias.clone());
            }
            aliases.insert(alias, lang);
        }
    }
    let d=inherited(here,"cinch_project","CinchProject","cinch","declaration: ($, original) => choice($.syntax_import, $.macro_invocation, original),\n syntax_import: $ => seq($.kw_import, field(\"qualifier\", $.identifier), $.string_literal, $.kw_as, field(\"alias\", $.identifier)),",&aliases,&raw_aliases)?;
    for lang in aliases.values().collect::<BTreeSet<_>>() {
        let p = here
            .join("editor")
            .join(format!("tree-sitter-{}", lang.replace('_', "-")))
            .join("tree-sitter.json");
        let mut data = parse(&fs::read_to_string(&p)?)?;
        let mut names = vec![lang.clone()];
        names.extend(
            aliases
                .iter()
                .filter(|(_, l)| *l == lang)
                .map(|(a, _)| a.clone()),
        );
        names.sort();
        let re = format!(
            "^(?:{})$",
            names
                .iter()
                .map(|n| regex_escape(n))
                .collect::<Vec<_>>()
                .join("|")
        );
        let g = data
            .as_object_mut()
            .and_then(|o| o.get_mut("grammars"))
            .and_then(Json::as_array_mut)
            .and_then(|v| v.first_mut())
            .and_then(Json::as_object_mut)
            .ok_or_else(|| fail("invalid generated metadata"))?;
        g.insert("injection-regex".into(), string(&re));
        fs::write(p, data.to_pretty() + "\n")?;
    }
    Ok(d)
}

const PARENT_READER: &str = r#"
/* Library-declared text/tag/code modes for finding an island's boundary.
   Strings and comments have Cinch meaning only inside a host-code hole. */
static bool scan_host_hole(Scanner *s, TSLexer *l) {
  unsigned depth = 1, comment = 0;
  bool string = false, line_comment = false;
  while (!at_eof(s,l)) {
    char c = peekc(s,l); take(s, l, false);
    if (line_comment) { if (c == '\n') line_comment = false; continue; }
    if (string) {
      if (c == '\\' && !at_eof(s,l)) take(s, l, false);
      else if (c == '"') string = false;
      continue;
    }
    if (comment) {
      if (c == '{' && peekc(s,l) == '-') { take(s,l,false); comment++; }
      else if (c == '-' && peekc(s,l) == '}') { take(s,l,false); comment--; }
      continue;
    }
    if (c == '"') string = true;
    else if (c == '-' && peekc(s,l) == '-') { take(s,l,false); line_comment = true; }
    else if (c == '{' && peekc(s,l) == '-') { take(s,l,false); comment = 1; }
    else if (c == '{') depth++;
    else if (c == '}') { if (--depth == 0) return true; }
    else if (c == '\'') {
      if (peekc(s,l) == '\\') {
        take(s,l,false);
        if (peekc(s,l) == 'u') {
          take(s,l,false);
          if (peekc(s,l) == '{') {
            take(s,l,false);
            while (!at_eof(s,l) && peekc(s,l) != '}') take(s,l,false);
            if (!at_eof(s,l)) take(s,l,false);
          }
        } else if (!at_eof(s,l)) take(s,l,false);
        if (peekc(s,l) == '\'') take(s,l,false);
      } else if (!at_eof(s,l)) {
        take(s,l,false);
        if (peekc(s,l) == '\'') take(s,l,false);
      }
    }
  }
  return false;
}
static bool scan_markup_island(Scanner *s, TSLexer *l) {
  bool tag = false, quoted = false;
  while (!at_eof(s,l)) {
    char c = peekc(s,l); take(s,l,false);
    if (quoted) { if (c == '"') quoted = false; continue; }
    if (tag && c == '"') { quoted = true; continue; }
    if (c == '{') { if (!scan_host_hole(s,l)) return false; continue; }
    if (c == '}') { mark(s,l); return true; }
    if (c == '<') tag = true;
    else if (c == '>') tag = false;
  }
  return false;
}
"#;
const SCANNER: &str = r#"// Generated host-code boundary scanner. No domain grammar is embedded here.
#include "tree_sitter/parser.h"
#include <stdlib.h>
void *tree_sitter_LANGUAGE_external_scanner_create(void) { return NULL; }
void tree_sitter_LANGUAGE_external_scanner_destroy(void *p) { (void)p; }
unsigned tree_sitter_LANGUAGE_external_scanner_serialize(void *p, char *b) { (void)p; (void)b; return 0; }
void tree_sitter_LANGUAGE_external_scanner_deserialize(void *p, const char *b, unsigned n) { (void)p; (void)b; (void)n; }
static void advance(TSLexer *l) { l->advance(l, false); }
bool tree_sitter_LANGUAGE_external_scanner_scan(void *p, TSLexer *l, const bool *valid) {
  (void)p;
  if (!valid[0] || l->lookahead == '}' || l->eof(l)) return false;
  unsigned braces = 0, comments = 0;
  bool string = false, line_comment = false;
  while (!l->eof(l)) {
    int32_t c = l->lookahead;
    if (line_comment) { advance(l); if (c == '\n') line_comment = false; continue; }
    if (string) {
      advance(l);
      if (c == '\\' && !l->eof(l)) advance(l);
      else if (c == '"') string = false;
      continue;
    }
    if (comments) {
      advance(l);
      if (c == '{' && l->lookahead == '-') { advance(l); comments++; }
      else if (c == '-' && l->lookahead == '}') { advance(l); comments--; }
      continue;
    }
    if (c == '}' && braces == 0) break;
    advance(l);
    if (c == '"') string = true;
    else if (c == '-' && l->lookahead == '-') { advance(l); line_comment = true; }
    else if (c == '{' && l->lookahead == '-') { advance(l); comments = 1; }
    else if (c == '{') braces++;
    else if (c == '}') braces--;
    else if (c == '\'') {
      // A single codepoint character has a closing tick. Tick identifiers
      // remain ordinary code. Escaped characters consume their closing tick.
      if (l->lookahead == '\\') {
        advance(l);
        if (l->lookahead == 'u') {
          advance(l);
          if (l->lookahead == '{') {
            advance(l);
            while (!l->eof(l) && l->lookahead != '}') advance(l);
            if (!l->eof(l)) advance(l);
          }
        } else if (!l->eof(l)) advance(l);
        if (l->lookahead == '\'') advance(l);
      } else if (!l->eof(l) && l->lookahead != '}') {
        advance(l);
        if (l->lookahead == '\'') advance(l);
      } else if (l->lookahead == '}') {
        // This may be the character '}', so inspect its following tick.
        l->mark_end(l);
        advance(l);
        if (l->lookahead == '\'') advance(l);
        else { l->result_symbol = 0; return true; }
      }
    }
    l->mark_end(l);
  }
  l->mark_end(l);
  l->result_symbol = 0;
  return true;
}
"#;
