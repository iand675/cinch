//! `import` / `export module` path renaming and qualifier collection.

use crate::convert::FileCtx;
use crate::mask::find_code_word;
use crate::rename::RenameMap;

pub(crate) fn rewrite_import_export(
    line: &str,
    mask: &[bool],
    map: &RenameMap,
    ctx: &mut FileCtx,
) -> String {
    let t = line.trim_start();
    let indent = &line[..line.len() - t.len()];
    if t.starts_with("export module ") {
        let rest = &t["export module ".len()..];
        let (path, tail) = split_path(rest);
        return format!("{indent}export module {}{}", map.module(path), tail);
    }
    if !t.starts_with("import ") {
        return line.to_string();
    }
    let rest = &t["import ".len()..];
    let mut rest = rest;
    let mut prefix = String::new();
    for kw in ["replaceable ", "specialized "] {
        if let Some(r) = rest.strip_prefix(kw) {
            prefix.push_str(kw);
            rest = r;
        }
    }
    let (path, tail) = split_path(rest);
    let new_path = map.module(path);
    // Record qualifiers: an explicit alias, the module's last segment, and
    // the full dotted name.
    let mut alias = None;
    if let Some(pos) = tail.find(" as ") {
        let a = tail[pos + 4..].trim();
        let a = a.split_whitespace().next().unwrap_or(a);
        if !a.is_empty() {
            alias = Some(a.to_string());
        }
    }
    if let Some(a) = alias {
        // The alias is what the source names; Draft 0.3 keeps it verbatim.
        ctx.quals.insert(a.clone(), a);
    } else {
        // Draft 0.2 qualifies by the last dotted segment (`List.map`), and
        // Draft 0.3 by the last path segment (`list/map`).
        let last = path.rsplit('.').next().unwrap_or(path).to_string();
        let last_new = new_path.rsplit('/').next().unwrap_or(&new_path).to_string();
        ctx.quals.entry(last).or_insert(last_new);
    }
    ctx.quals.insert(path.to_string(), new_path.clone());
    ctx.full.insert(path.to_string(), new_path.clone());
    let _ = mask;
    // `import X when <clause>` is a retired declaration-prefix form; report it
    // and drop the clause so the import itself still parses.
    let mut tail = tail.to_string();
    if let Some(pos) = find_code_word(&tail, "when") {
        ctx.note(
            0,
            "when",
            "retired `when` import clause; Draft 0.3 selects with `#[when(...)]`",
        );
        tail.truncate(pos);
        tail = tail.trim_end().to_string();
    }
    format!("{indent}import {prefix}{new_path}{tail}")
}

/// Split a module path from the rest of an import/export line.
fn split_path(s: &str) -> (&str, &str) {
    let end = s
        .find(|c: char| c.is_whitespace() || c == '(' || c == ',')
        .unwrap_or(s.len());
    (&s[..end], &s[end..])
}
