//! Which bytes of a line are code rather than comment or literal text.

#[derive(Default)]
pub(crate) struct MaskState {
    pub(crate) in_block_comment: bool,
}

/// Which bytes of `line` are code (true) rather than string/char literal or
/// comment text. Rewrites only ever fire on code bytes, so comments and
/// string payloads survive byte-for-byte.
pub(crate) fn code_mask(line: &str, st: &mut MaskState) -> Vec<bool> {
    let b = line.as_bytes();
    let mut m = vec![false; b.len()];
    let mut i = 0usize;
    let mut in_str = false;
    while i < b.len() {
        if st.in_block_comment {
            if i + 1 < b.len() && b[i] == b'-' && b[i + 1] == b'}' {
                st.in_block_comment = false;
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        if in_str {
            if b[i] == b'\\' {
                i += 2;
                continue;
            }
            if b[i] == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if i + 1 < b.len() && b[i] == b'-' && b[i + 1] == b'-' {
            break;
        }
        if i + 1 < b.len() && b[i] == b'{' && b[i + 1] == b'-' {
            st.in_block_comment = true;
            i += 2;
            continue;
        }
        if b[i] == b'"' {
            in_str = true;
            i += 1;
            continue;
        }
        if b[i] == b'\'' {
            if i + 2 < b.len() && b[i + 2] == b'\'' {
                i += 3;
                continue;
            }
            if i + 3 < b.len() && b[i + 1] == b'\\' && b[i + 3] == b'\'' {
                i += 4;
                continue;
            }
        }
        m[i] = true;
        i += 1;
    }
    m
}

/// The first byte of `line` that is code (not whitespace, comment or literal).
pub(crate) fn first_code_pos(line: &str, mask: &[bool]) -> Option<usize> {
    let b = line.as_bytes();
    mask.iter()
        .enumerate()
        .find(|(i, c)| **c && !b[*i].is_ascii_whitespace())
        .map(|(i, _)| i)
}

/// The byte offset of a whole-word `word` in `s`'s code, or `None`.
pub(crate) fn find_code_word(s: &str, word: &str) -> Option<usize> {
    let mut st = MaskState::default();
    let mask = code_mask(s, &mut st);
    let b = s.as_bytes();
    let mut i = 0usize;
    while i < b.len() {
        if !s.is_char_boundary(i) {
            i += 1;
            continue;
        }
        if mask.get(i).copied().unwrap_or(false)
            && s[i..].starts_with(word)
            && (i == 0 || !is_ident_char(b[i - 1]))
            && b.get(i + word.len()).map(|c| !is_ident_char(*c)).unwrap_or(true)
        {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// How many whole-word occurrences of `word` a multi-line text's code holds.
pub(crate) fn count_code_word(text: &str, word: &str) -> usize {
    text.lines()
        .filter_map(|l| {
            let mut n = 0usize;
            let mut rest = l;
            while let Some(p) = find_code_word(rest, word) {
                n += 1;
                rest = &rest[p + word.len()..];
            }
            Some(n)
        })
        .sum()
}

/// Identifier characters for *word boundaries*: Cinch names are kebab-case,
/// so a tight dash continues a name and `entry-meta` is one word.
pub(crate) fn is_ident_char(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c == b'\'' || c == b'!' || c == b'?' || c == b'-'
}

pub(crate) fn is_ident_start(c: u8) -> bool {
    c.is_ascii_alphabetic() || c == b'_'
}
