//! Block reshaping: `record`, GADT `data ... where`, `codata`, `type family`.

use crate::convert::{indent_of, is_blank_or_comment, FileCtx};
use crate::mask::{code_mask, is_ident_char, MaskState};

pub(crate) fn rewrite_blocks(lines: Vec<String>, ctx: &mut FileCtx) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    let mut i = 0usize;
    while i < lines.len() {
        let t = lines[i].trim_start().to_string();
        let base = indent_of(&lines[i]);
        if t.starts_with("record ") && t.trim_end().ends_with(" where") {
            let header = t.trim_end().trim_end_matches(" where").trim_end().to_string();
            let header = header.replacen("record ", "data ", 1);
            out.push(format!("{}{} = {{", " ".repeat(base), header));
            i += 1;
            // Fields until an outdented line.
            while i < lines.len() {
                let l = &lines[i];
                if l.trim().is_empty() {
                    out.push(l.clone());
                    i += 1;
                    continue;
                }
                if indent_of(l) <= base {
                    break;
                }
                if is_blank_or_comment(l) {
                    out.push(l.clone());
                    i += 1;
                    continue;
                }
                // A field declaration: append a comma before any comment.
                out.push(append_before_comment(l, ","));
                i += 1;
            }
            out.push(format!("{}}}", " ".repeat(base)));
            continue;
        }
        if t.starts_with("data ") && t.trim_end().ends_with(" where") {
            let header = t.trim_end().trim_end_matches(" where").trim_end().to_string();
            out.push(format!("{}{}", " ".repeat(base), header));
            i += 1;
            let mut ctor_indent: Option<usize> = None;
            while i < lines.len() {
                let l = &lines[i];
                if l.trim().is_empty() {
                    out.push(l.clone());
                    i += 1;
                    continue;
                }
                let ind = indent_of(l);
                if ind <= base {
                    break;
                }
                if is_blank_or_comment(l) {
                    out.push(l.clone());
                    i += 1;
                    continue;
                }
                let ci = *ctor_indent.get_or_insert(ind);
                let lt = l.trim_start();
                if ind == ci {
                    // `C: T` -> `| C: T`
                    if let Some(colon) = find_tight_colon(lt) {
                        let name = lt[..colon].trim_end();
                        let rest = &lt[colon..];
                        out.push(format!("{}| {}{}", " ".repeat(ind), name, rest));
                        i += 1;
                        continue;
                    }
                    ctx.note(
                        i + 1,
                        "data where",
                        "constructor block item without a tight `:`; left untouched",
                    );
                }
                out.push(l.clone());
                i += 1;
            }
            continue;
        }
        if t.starts_with("codata ") && t.trim_end().ends_with(" where") {
            let header = t.trim_end().trim_end_matches(" where").trim_end().to_string();
            out.push(format!("{}{} = {{", " ".repeat(base), header));
            i += 1;
            while i < lines.len() {
                let l = &lines[i];
                if l.trim().is_empty() {
                    out.push(l.clone());
                    i += 1;
                    continue;
                }
                if indent_of(l) <= base {
                    break;
                }
                if is_blank_or_comment(l) {
                    out.push(l.clone());
                    i += 1;
                    continue;
                }
                out.push(append_before_comment(l, ","));
                i += 1;
            }
            out.push(format!("{}}}", " ".repeat(base)));
            continue;
        }
        if t.starts_with("type family ") && t.trim_end().ends_with(" where") {
            let header = t.trim_end().trim_end_matches(" where").trim_end().to_string();
            out.push(format!("{}{} {{", " ".repeat(base), header));
            i += 1;
            let mut eq_indent: Option<usize> = None;
            while i < lines.len() {
                let l = &lines[i];
                if l.trim().is_empty() {
                    out.push(l.clone());
                    i += 1;
                    continue;
                }
                let ind = indent_of(l);
                if ind <= base {
                    break;
                }
                if is_blank_or_comment(l) {
                    out.push(l.clone());
                    i += 1;
                    continue;
                }
                let ei = *eq_indent.get_or_insert(ind);
                if ind == ei && !l.trim_end().ends_with(';') {
                    out.push(append_before_comment(l, ";"));
                } else {
                    out.push(l.clone());
                }
                i += 1;
            }
            out.push(format!("{}}}", " ".repeat(base)));
            continue;
        }
        out.push(lines[i].clone());
        i += 1;
    }
    out
}

/// The byte offset of a tight `:` (one that types, not the spaced cons).
fn find_tight_colon(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    let mut depth = 0i32;
    let mut i = 0usize;
    while i < b.len() {
        match b[i] {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b':' if depth == 0 => {
                let prev_ident = i > 0 && is_ident_char(b[i - 1]);
                let next_not_colon = b.get(i + 1) != Some(&b':');
                if prev_ident && next_not_colon {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// Append `suffix` to the code part of a line, before any trailing comment.
fn append_before_comment(line: &str, suffix: &str) -> String {
    let mut st = MaskState::default();
    let mask = code_mask(line, &mut st);
    let b = line.as_bytes();
    let mut last_code = 0usize;
    for (i, is_code) in mask.iter().enumerate() {
        if *is_code && !b[i].is_ascii_whitespace() {
            last_code = i + 1;
        }
    }
    let mut out = String::with_capacity(line.len() + suffix.len());
    out.push_str(line[..last_code].trim_end());
    out.push_str(suffix);
    out.push_str(&line[last_code..]);
    out
}
