//! The `::` -> tight `:` rewrite and the header continuations it implies.

use crate::lines::{matching_brace, old_row_to_new};
use crate::mask::{code_mask, first_code_pos, MaskState};

/// A line that opens with an old effect row `{E}` and follows a `->` is the
/// continuation of an arrow: `->` newline `{E} T` is `-> [E] T`.
pub(crate) fn rewrite_leading_rows(lines: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    let mut st = MaskState::default();
    for line in lines {
        let mask = code_mask(&line, &mut st);
        let first = first_code_pos(&line, &mask);
        let leads_brace = first.is_some_and(|k| line[k..].starts_with('{'));
        if leads_brace {
            let prev_arrow = out
                .iter()
                .rev()
                .find(|l| !l.trim().is_empty())
                .map(|l| {
                    let mut st2 = MaskState::default();
                    let m = code_mask(l, &mut st2);
                    let code: String = l
                        .char_indices()
                        .filter(|(j, _)| m.get(*j).copied().unwrap_or(false))
                        .map(|(_, c)| c)
                        .collect();
                    code.trim_end().ends_with("->")
                })
                .unwrap_or(false);
            if prev_arrow {
                if let Some(k) = first {
                    if let Some(close) = matching_brace(line.as_bytes(), k) {
                        let row = old_row_to_new(&line[k + 1..close]);
                        let mut new = line[..k].to_string();
                        new.push_str(&row);
                        new.push(' ');
                        new.push_str(line[close + 1..].trim_start());
                        out.push(new);
                        continue;
                    }
                }
            }
        }
        out.push(line);
    }
    out
}

/// Fold every line whose first code token is `::` onto the end of the
/// previous non-blank code line. Draft 0.3's tight `:` must follow its name,
/// so a wrapped signature (`foreign import ccall "f" g` newline `:: T`) has to
/// become one line; the type's own continuation lines are untouched.
pub(crate) fn join_leading_colons(lines: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    let mut st = MaskState::default();
    for line in lines {
        let mask = code_mask(&line, &mut st);
        let leads_colon =
            first_code_pos(&line, &mask).is_some_and(|k| line[k..].starts_with("::"));
        if leads_colon {
            if let Some(prev) = out.iter_mut().rev().find(|l| !l.trim().is_empty()) {
                let keep = prev.trim_end().len();
                prev.truncate(keep);
                prev.push(' ');
                prev.push_str(line.trim_start());
                continue;
            }
        }
        out.push(line);
    }
    out
}

pub(crate) fn pass_colon(line: &str, st: &mut MaskState) -> String {
    let mask = code_mask(line, st);
    let b = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut i = 0usize;
    while i < b.len() {
        if mask[i] && i + 1 < b.len() && b[i] == b':' && b[i + 1] == b':' {
            // `::` is typing: emit tight `:` and drop the space before it,
            // keeping exactly one space after when the old form had any.
            while out.ends_with(' ') {
                out.pop();
            }
            out.push(':');
            i += 2;
            let mut skipped = false;
            while i < b.len() && b[i] == b' ' {
                skipped = true;
                i += 1;
            }
            if skipped {
                out.push(' ');
            }
            continue;
        }
        out.push(b[i] as char);
        i += 1;
    }
    // Non-ASCII bytes were copied as chars above only if the line is ASCII;
    // rebuild safely for UTF-8 input.
    if line.is_ascii() {
        out
    } else {
        rebuild_utf8(line, &mask)
    }
}

fn rebuild_utf8(line: &str, mask: &[bool]) -> String {
    let mut out = String::with_capacity(line.len());
    let chars: Vec<(usize, char)> = line.char_indices().collect();
    let mut k = 0usize;
    while k < chars.len() {
        let (idx, c) = chars[k];
        if mask.get(idx).copied().unwrap_or(false)
            && c == ':'
            && chars.get(k + 1).map(|(_, n)| *n) == Some(':')
        {
            while out.ends_with(' ') {
                out.pop();
            }
            out.push(':');
            k += 2;
            while let Some((_, n)) = chars.get(k) {
                if *n == ' ' {
                    k += 1;
                } else {
                    break;
                }
            }
            continue;
        }
        out.push(c);
        k += 1;
    }
    out
}
