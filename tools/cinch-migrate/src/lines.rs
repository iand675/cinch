//! Line-level rewrites: `using`, effect rows, `refine`/`refined`, `proof`,
//! `instance`, header `where`, qualified references, and the `MIGRATE:`
//! detectors for constructs with no mechanical translation.

use crate::convert::{indent_of, FileCtx};
use crate::mask::{code_mask, find_code_word, is_ident_char, is_ident_start, MaskState};

pub(crate) fn word_at(b: &[u8], i: usize) -> (String, usize) {
    let mut j = i;
    while j < b.len() && is_ident_char(b[j]) {
        j += 1;
    }
    (String::from_utf8_lossy(&b[i..j]).to_string(), j)
}

pub(crate) fn rewrite_line(line: &str, mask: &[bool], ctx: &mut FileCtx, line_no: usize) -> String {
    // ---- prefix forms ---------------------------------------------------
    let t = line.trim_start();
    let indent_len = line.len() - t.len();
    if mask.get(indent_len).copied().unwrap_or(false) {
        // Retired declaration forms: report and leave the line alone.
        for kw in [
            "contract", "refines", "rewrite", "upgrade", "generate", "stage", "macro",
            "quoteDecls", "import data",
        ] {
            if t.starts_with(kw) && t[kw.len()..].starts_with(|c: char| c.is_whitespace() || c == '(')
            {
                ctx.note(
                    line_no,
                    kw,
                    "retired Draft 0.2 form with no mechanical Draft 0.3 translation (see relational-metaprogramming-proposal.md §14)",
                );
            }
        }
        if t.starts_with("when ") && !t.starts_with("when ::") && !t.starts_with("when (") {
            // `when <clause> <decl>` declaration prefix. `when` as an
            // ordinary function name has a `:` or `=` after it.
            let after = &t["when ".len()..];
            let clause_head = after.split_whitespace().next().unwrap_or("");
            if matches!(
                clause_head,
                "os" | "arch" | "libc" | "endian" | "word-size" | "target" | "not" | "Available"
            ) {
                ctx.note(
                    line_no,
                    "when",
                    "retired `when` declaration prefix; Draft 0.3 selects with `#[when(...)]` over `meta/target` (attribute not built into this parser build)",
                );
            }
        }
        if t.starts_with("meta:") || t.starts_with("meta ") && !t.starts_with("meta table")
            && !t.starts_with("meta lattice") && !t.starts_with("meta attr")
            && !t.starts_with("meta rule") && !t.starts_with("meta lint")
            && !t.starts_with("meta test") && !t.starts_with("meta fn")
        {
            ctx.note(
                line_no,
                "meta",
                "`meta` is a Draft 0.3 keyword; a value named `meta` must be renamed by hand",
            );
        }
        if t.starts_with("data family ") || t.starts_with("data instance ") {
            ctx.note(
                line_no,
                if t.starts_with("data family ") { "data family" } else { "data instance" },
                "retired; Draft 0.3 uses `open data` + `extend`",
            );
        }
        // `proof name :: T` -> `proof name: T`; `proof name pats = e` -> `name pats = e`.
        if let Some(rest) = t.strip_prefix("proof ") {
            let (name, after) = word_at(rest.as_bytes(), 0);
            if !name.is_empty() {
                let tail = &rest[after..];
                if tail.starts_with(':') {
                    // signature: keep `proof`, drop to the colon rewrite below.
                } else if tail.contains('=') {
                    // equation: the `proof` modifier is carried by the signature.
                    let mut out = String::with_capacity(line.len());
                    out.push_str(&line[..indent_len]);
                    out.push_str(&name);
                    out.push_str(tail);
                    return finish_line(out, mask, ctx, line_no);
                }
            }
        }
        // `implicit instance N p: S` -> `instance N p: S`
        // `instance N: S` (non-implicit) -> `named instance N: S`
        if let Some(rest) = t.strip_prefix("implicit instance ") {
            let mut out = String::with_capacity(line.len());
            out.push_str(&line[..indent_len]);
            out.push_str("instance ");
            out.push_str(rest);
            return finish_line(out, mask, ctx, line_no);
        }
        if t.starts_with("instance ") {
            let rest = &t["instance ".len()..];
            // An instance with a name has `Name ...: spec`; an anonymous
            // one starts with the class applied to a type.
            let (first, after) = word_at(rest.as_bytes(), 0);
            let head_tail = rest[after..].trim_start();
            let named = !first.is_empty()
                && first.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
                && head_tail.starts_with(':');
            if named {
                let mut out = String::with_capacity(line.len());
                out.push_str(&line[..indent_len]);
                out.push_str("named instance ");
                out.push_str(rest);
                return finish_line(out, mask, ctx, line_no);
            }
        }
    }

    // `forall (R: Region)`: a Draft 0.3 binder name must be lowercase, and the
    // source's uppercase role name has no mechanical rename.
    if let Some(pos) = find_code_word(&line, "forall") {
        let rest = line[pos + "forall".len()..].trim_start();
        if let Some(inner) = rest.strip_prefix('(') {
            let name: String = inner
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '\'')
                .collect();
            if name.chars().next().is_some_and(|c| c.is_ascii_uppercase()) {
                ctx.note(
                    line_no,
                    "uppercase binder",
                    &format!(
                        "`{name}` is a constructor spelling used as a `forall` binder; Draft 0.3 binder names are lowercase, so rename it by hand"
                    ),
                );
            }
        }
    }
    // `data X {r: Region} where {}`: a `where` that does not end the header
    // line carries an explicit body block the line scanner cannot reshape.
    if t.starts_with("data ")
        && find_code_word(&t, "where").is_some()
        && !t.trim_end().ends_with(" where")
    {
        ctx.note(
            line_no,
            "data where",
            "`where` on a `data` header that is not a plain block opener; reshape by hand to `| ...` branches or `= { ... }`",
        );
    }
    // Layout hazard: after dedenting, an `else`/`in`/`|` continuation that
    // starts at column 1 would close the block it belongs to.
    let first_code = line.trim_start();
    let col = line.len() - first_code.len();
    if col == 0
        && (first_code.starts_with("else ")
            || first_code == "else"
            || first_code.starts_with("in ")
            || first_code == "in")
    {
        ctx.note(
            line_no,
            "layout hazard",
            "a continuation (`else`/`in`) sits at column 1 after dedenting, which closes its block; re-indent by hand",
        );
    }

    // A Draft 0.3 contextual keyword used as an ordinary identifier (a
    // binder, an equation head, a field or an argument) cannot be migrated
    // mechanically: the source has to choose a different spelling.
    // True keywords cannot be identifiers anywhere. Contextual keywords
    // (`meta`, `fact`, `snapshot`) are ordinary names outside a declaration
    // head, so only their declaration position is reported.
    for kw in [
        "machine", "corec", "proof", "spec", "law", "codata", "opaque", "erased", "own",
    ] {
        let Some(pos) = find_code_word(&line, kw) else { continue };
        let before = line[..pos].trim_end();
        if before.ends_with('.') || before.ends_with('/') {
            continue;
        }
        let after = line[pos + kw.len()..].trim_start();
        // A declaration keyword's own followers are not identifier uses.
        let keyword_use = after.starts_with(|c: char| c.is_ascii_alphabetic())
            && matches!(
                after.split_whitespace().next().unwrap_or(""),
                "table" | "lattice" | "attr" | "rule" | "lint" | "test" | "fn" | "decls"
            );
        if keyword_use {
            continue;
        }
        let binder = after.starts_with(':')
            || after.starts_with('=')
            || after.starts_with(')')
            || after.starts_with(',')
            || after.starts_with('|')
            || after.starts_with("->");
        if binder {
            ctx.note(
                line_no,
                "keyword identifier",
                &format!(
                    "`{kw}` is a Draft 0.3 keyword and is used here as an identifier; rename it by hand"
                ),
            );
            break;
        }
    }
    // A contextual keyword used as a bare pattern, parameter or equation
    // head is a keyword collision the parser rejects.
    for kw in ["meta", "fact", "snapshot"] {
        let mut rest: &str = &line;
        while let Some(pos) = find_code_word(rest, kw) {
            let before = rest[..pos].trim_end();
            let after = rest[pos + kw.len()..].trim_start();
            let binderish = before.is_empty()
                || before.ends_with('(')
                || before.ends_with("->")
                || before.ends_with(',')
                || before.ends_with('|')
                || before.ends_with('=')
                || before.ends_with("of")
                || before
                    .chars()
                    .last()
                    .is_some_and(|c| c.is_alphanumeric() || c == '_');
            let follows = after.starts_with(|c: char| c.is_alphanumeric())
                || after.starts_with('(')
                || after.starts_with('=')
                || after.starts_with(':')
                || after.starts_with("->")
                || after.starts_with(',')
                || after.starts_with(')');
            if binderish && follows {
                ctx.note(
                    line_no,
                    "keyword identifier",
                    &format!("`{kw}` is a Draft 0.3 contextual keyword and is used here as a name; rename it by hand"),
                );
                break;
            }
            rest = &rest[pos + kw.len()..];
        }
    }

    finish_line(line.to_string(), mask, ctx, line_no)
}

/// The remaining line-level rewrites, applied to an already prefix-adjusted
/// line: header `where` removal, `using`, effect rows, refine/refined, and
/// qualified references.
pub(crate) fn finish_line(
    line: String,
    mask: &[bool],
    ctx: &mut FileCtx,
    line_no: usize,
) -> String {
    let mut line = drop_header_where(line, mask);
    line = rewrite_scanned(&line, ctx, line_no);
    line
}

/// Drop ` where` from the headers that keep a layout block in Draft 0.3.
pub(crate) fn drop_header_where(line: String, mask: &[bool]) -> String {
    let t = line.trim_start();
    let indent = &line[..line.len() - t.len()];
    let keep = ["data ", "record ", "codata ", "type family "]
        .iter()
        .any(|k| t.starts_with(k));
    let is_header = ["signature ", "effect ", "machine ", "prim ", "handler ", "type family "]
        .iter()
        .any(|k| t.starts_with(k))
        || (t.starts_with("prim ") || t.starts_with("unsafe prim "));
    let trailing_where = t.trim_end().ends_with(" where")
        && !t.trim_end().ends_with("= where");
    if !trailing_where || keep {
        return line;
    }
    let handler_where = t.contains("(handler ") || t.contains("with (handler");
    if !is_header
        && !t.starts_with("instance ")
        && !t.starts_with("named instance ")
        && !handler_where
    {
        return line;
    }
    let _ = mask;
    let mut out = line.trim_end().to_string();
    out.truncate(out.len() - " where".len());
    let _ = indent;
    out
}

/// Scan code bytes for `using`, `->{...}`, `refine`/`refined`, and
/// `Head.rest` qualification.
pub(crate) fn rewrite_scanned(line: &str, ctx: &mut FileCtx, line_no: usize) -> String {
    // The parameter binders this line's declaration has established, with
    // the offset at which each became bound.
    let telescope = telescope_for(line, ctx);
    let mut st = MaskState::default();
    let mask = code_mask(line, &mut st);
    let b = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut i = 0usize;
    while i < b.len() {
        if !mask[i] || !line.is_char_boundary(i) {
            // Copy one UTF-8 scalar verbatim.
            let ch = line[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }
        // `using (` -> drop the keyword and the space after it.
        if b[i] == b'u' && line[i..].starts_with("using") {
            let (w, j) = word_at(b, i);
            if w == "using" {
                let mut k = j;
                while k < b.len() && b[k] == b' ' {
                    k += 1;
                }
                if k < b.len() && b[k] == b'(' {
                    i = k;
                    continue;
                }
            }
        }
        // `->{...}` / `->{...|e}` effect rows.
        if b[i] == b'-' && i + 1 < b.len() && b[i + 1] == b'>' {
            let mut k = i + 2;
            while k < b.len() && b[k] == b' ' {
                k += 1;
            }
            if k < b.len() && b[k] == b'{' {
                if let Some(close) = matching_brace(b, k) {
                    let inner = &line[k + 1..close];
                    let row = old_row_to_new(inner);
                    // `Unit ->{E} T` is a first-class computation `[E] T`.
                    let unit_left = out.trim_end().ends_with("Unit")
                        && !out
                            .trim_end()
                            .trim_end_matches("Unit")
                            .ends_with(|c: char| c.is_alphanumeric() || c == '_');
                    if unit_left {
                        let keep = out.trim_end().len() - "Unit".len();
                        out.truncate(keep);
                        while out.ends_with(' ') {
                            out.pop();
                        }
                        out.push(' ');
                        out.push_str(&row);
                        out.push(' ');
                    } else {
                        out.push_str("-> ");
                        out.push_str(&row);
                        out.push(' ');
                    }
                    i = close + 1;
                    while i < b.len() && b[i] == b' ' {
                        i += 1;
                    }
                    continue;
                }
            }
        }
        // `refine (x: T) with P` -> `{ x: T | P }`
        if b[i] == b'r' && line[i..].starts_with("refine") {
            let (w, j) = word_at(b, i);
            if w == "refine" {
                let mut k = j;
                while k < b.len() && b[k] == b' ' {
                    k += 1;
                }
                if k < b.len() && b[k] == b'(' {
                    if let Some(close) = matching_brace(b, k) {
                        let binder = line[k + 1..close].trim();
                        let mut m = close + 1;
                        while m < b.len() && b[m] == b' ' {
                            m += 1;
                        }
                        if line[m..].starts_with("with") {
                            m += 4;
                            while m < b.len() && b[m] == b' ' {
                                m += 1;
                            }
                            let pred = line[m..].trim_end();
                            out.push_str(&format!("{{ {binder} | {pred} }}"));
                            return out;
                        }
                    }
                }
            }
        }
        // `refined (P) T` -> `{ binder: T | P }`
        if b[i] == b'r' && line[i..].starts_with("refined") {
            let (w, j) = word_at(b, i);
            if w == "refined" {
                let mut k = j;
                while k < b.len() && b[k] == b' ' {
                    k += 1;
                }
                if k < b.len() && b[k] == b'(' {
                    if let Some(close) = matching_brace(b, k) {
                        let pred = line[k + 1..close].trim();
                        let ty_start = close + 1;
                        let ty_end = type_end(b, &mask, ty_start);
                        let ty = line[ty_start..ty_end].trim();
                        if ty.is_empty() {
                            ctx.note(
                                0,
                                "refined",
                                "predicate form with no carrier type; left untouched",
                            );
                        } else {
                            // The predicate's binder is the one free variable
                            // no earlier named parameter already binds and no
                            // application supplies.
                            let bound = telescope.before(i);
                            match pred_binder(pred, &bound) {
                                Some(binder) => {
                                    out.push_str(&format!("{{ {binder}: {ty} | {pred} }}"));
                                    // A following type token needs a space:
                                    // `}-> T` and `}(...)` would run together.
                                    if b.get(ty_end).is_some_and(|c| {
                                        is_ident_start(*c) || matches!(c, b'(' | b'-' | b'[')
                                    }) {
                                        out.push(' ');
                                    }
                                    i = ty_end;
                                    continue;
                                }
                                None => {
                                    let free = pred_free_vars(pred, &bound);
                                    let candidates = if free.is_empty() {
                                        "none".to_string()
                                    } else {
                                        free.join(", ")
                                    };
                                    ctx.note(
                                        line_no,
                                        "MIGRATE",
                                        &format!(
                                            "`refined ({pred}) {ty}` has no unique binder: {} free candidate(s) ({candidates}); write the refinement's binder by hand",
                                            free.len()
                                        ),
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
        // `Head.rest` / `A.B.rest` module qualification -> `path/rest`. The
        // longest chain that names an imported module wins, so `Utf8.Utf8Step`
        // resolves through the `Utf8` alias.
        if b[i].is_ascii_uppercase() && (i == 0 || !is_ident_char(b[i - 1]) && b[i - 1] != b'/') {
            if let Some((chain, dot_pos)) = dotted_chain(b, &mask, i) {
                let mut candidate = chain.as_str();
                loop {
                    if let Some(path) = ctx.quals.get(candidate) {
                        let rest_at = i + candidate.len();
                        if rest_at < b.len()
                            && b[rest_at] == b'.'
                            && is_ident_start(b[rest_at + 1])
                        {
                            out.push_str(path);
                            out.push('/');
                            i = rest_at + 1;
                            break;
                        }
                    }
                    match candidate.rfind('.') {
                        Some(k) => candidate = &candidate[..k],
                        None => break,
                    }
                }
                let _ = dot_pos;
                if i != 0 && out.ends_with('/') {
                    continue;
                }
            }
        }
        let ch = line[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

pub(crate) fn matching_brace(b: &[u8], open: usize) -> Option<usize> {
    let mut depth = 0i32;
    let mut i = open;
    while i < b.len() {
        match b[i] {
            b'(' | b'{' | b'[' => depth += 1,
            b')' | b'}' | b']' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// Old effect row body (`IO r, MVar` / `IO r | e` / `|e` / `e`) -> new
/// square-bracket row.
pub(crate) fn old_row_to_new(inner: &str) -> String {
    let inner = inner.trim();
    if inner.is_empty() {
        return "[]".to_string();
    }
    let (labels, tail) = match inner.split_once('|') {
        Some((l, t)) => (l.trim(), Some(t.trim())),
        None => (inner, None),
    };
    if labels.is_empty() {
        return format!("[..{}]", tail.unwrap_or(""));
    }
    // A lone lowercase identifier is a row variable, not an effect label.
    let lone_var = tail.is_none()
        && !labels.contains(',')
        && labels
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_lowercase())
        && labels.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '\'');
    if lone_var {
        return format!("[..{labels}]");
    }
    match tail {
        Some(t) if !t.is_empty() => format!("[{labels}, ..{t}]"),
        _ => format!("[{labels}]"),
    }
}

/// The end of a type starting at `start`: the first depth-0 delimiter
/// (`->`, `)`, `,`, `]`, `}`, `=`, `|`) or end of code on the line.
pub(crate) fn type_end(b: &[u8], mask: &[bool], start: usize) -> usize {
    let mut i = start;
    let mut depth = 0i32;
    while i < b.len() {
        if !mask.get(i).copied().unwrap_or(false) {
            i += 1;
            continue;
        }
        match b[i] {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => {
                if depth == 0 {
                    return i;
                }
                depth -= 1;
            }
            b'-' if depth == 0 && i + 1 < b.len() && b[i + 1] == b'>' => return i,
            b',' | b'=' | b'|' if depth == 0 => return i,
            _ => {}
        }
        i += 1;
    }
    b.len()
}

/// The refined binder: the predicate's free variable that no completed
/// named parameter binds and no application supplies, mirroring the seed
/// checker's `conv_refine_former` (which excludes the enclosing telescope's
/// names before adopting the remaining one as the refinement's binder).
/// `None` when the predicate has no such variable or more than one, so the
/// caller reports instead of guessing.
pub(crate) fn pred_binder(pred: &str, bound: &[String]) -> Option<String> {
    let mut free = pred_free_vars(pred, bound);
    match free.len() {
        1 => Some(free.remove(0)),
        _ => None,
    }
}

/// A predicate's free variables in source order: identifiers that are not
/// applied to an argument (a function name is not a value) and that no
/// `bound` name already binds.
pub(crate) fn pred_free_vars(pred: &str, bound: &[String]) -> Vec<String> {
    let b = pred.as_bytes();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < b.len() {
        if is_ident_start(b[i]) && (i == 0 || !is_ident_char(b[i - 1])) {
            // A kebab identifier is one word (`bytes-len`), so a tight dash
            // continues it rather than starting a new name.
            let (mut w, mut j) = word_at(b, i);
            while j + 1 < b.len()
                && b[j] == b'-'
                && b[j + 1].is_ascii_alphabetic()
                && !w.is_empty()
            {
                let (next, nj) = word_at(b, j + 1);
                w.push('-');
                w.push_str(&next);
                j = nj;
            }
            let mut k = j;
            while k < b.len() && b[k] == b' ' {
                k += 1;
            }
            // `f x`/`f(x)` applies `f`: the head names a function, not a
            // value the refinement states its truth over. The argument
            // itself is still a candidate.
            let applied = k < b.len() && (is_ident_start(b[k]) || b[k] == b'(');
            let lowercase = w.chars().next().is_some_and(|c| c.is_ascii_lowercase());
            if lowercase && !applied && !bound.iter().any(|n| *n == w) && !out.contains(&w) {
                out.push(w);
            }
            i = j;
            continue;
        }
        i += 1;
    }
    out
}

/// The parameter binders in force along one line, each with the byte offset
/// at which it became bound (0 for a name an earlier line of the same
/// signature bound). A refinement predicate may not take one of these as its
/// binder: the seed checker's `conv_refine_former` excludes the enclosing
/// telescope's names the same way.
pub(crate) struct Telescope {
    /// `(bound at or after this byte offset, name)`.
    pub(crate) bound: Vec<(usize, String)>,
}

impl Telescope {
    /// The names bound strictly before `pos`, in source order.
    pub(crate) fn before(&self, pos: usize) -> Vec<String> {
        self.bound
            .iter()
            .filter(|(at, _)| *at < pos)
            .map(|(_, n)| n.clone())
            .collect()
    }
}

/// Collect the binders a signature line introduces. A line continues the
/// declaration whose head set `ctx.sig_indent` when it is that signature's
/// head or a wrapped continuation of it (`(a :: Nat) ->`, `-> refined ...`).
/// Any other line at or left of that indent ends the telescope, so a later
/// declaration never inherits it.
pub(crate) fn telescope_for(line: &str, ctx: &mut FileCtx) -> Telescope {
    let indent = indent_of(line);
    let t = line.trim_start();
    let code = !t.is_empty() && !t.starts_with("--");
    let mut st = MaskState::default();
    let mask = code_mask(line, &mut st);
    let head = code && signature_head(line, &mask);
    let wrapped = code
        && (ctx.sig_indent.is_some_and(|h| indent > h)
            || (ctx.sig_indent == Some(indent) && type_continuation(t)));
    if head {
        // A new declaration's signature: its telescope starts here.
        ctx.sig_binders.clear();
        ctx.sig_indent = Some(indent);
    } else if !wrapped {
        if ctx.sig_indent.is_some_and(|h| indent <= h) {
            ctx.sig_binders.clear();
            ctx.sig_indent = None;
        }
        return Telescope {
            bound: ctx.sig_binders.iter().map(|n| (0, n.clone())).collect(),
        };
    }

    let b = line.as_bytes();
    let mut bound: Vec<(usize, String)> =
        ctx.sig_binders.iter().map(|n| (0, n.clone())).collect();
    let mut open: Vec<usize> = Vec::new();
    let mut i = 0usize;
    while i < b.len() {
        if !mask.get(i).copied().unwrap_or(false) {
            i += 1;
            continue;
        }
        match b[i] {
            b'(' => open.push(i),
            b')' => {
                if let Some(start) = open.pop() {
                    if let Some(name) = group_binder(&line[start + 1..i]) {
                        ctx.sig_binders.push(name.clone());
                        // The name binds from the group's closing paren on.
                        bound.push((i + 1, name));
                    }
                }
            }
            _ => {}
        }
        i += 1;
    }
    Telescope { bound }
}

/// A wrapped signature continuation starts with a type or an arrow rather
/// than a fresh declaration.
fn type_continuation(t: &str) -> bool {
    ["(", "->", "[", "forall "]
        .iter()
        .any(|p| t.starts_with(p))
}

/// Whether a line states a signature: a depth-0 `:` after a name, with no
/// depth-0 `=`. The colon pass has already run, so an old `::` is a `:` here.
fn signature_head(line: &str, mask: &[bool]) -> bool {
    let b = line.as_bytes();
    let mut depth = 0i32;
    let mut i = 0usize;
    while i < b.len() {
        if !mask.get(i).copied().unwrap_or(false) {
            i += 1;
            continue;
        }
        match b[i] {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b'=' if depth == 0 => return false,
            b':' if depth == 0 => {
                // `::` also states a signature (a raw fragment the colon pass
                // skipped); either way the head names a signature.
                return true;
            }
            _ => {}
        }
        i += 1;
    }
    false
}

/// The binder a parameter group states: `name: T` / `name :: T` binds `name`.
/// Any other group (a parenthesised type, a tuple, a constraint list) binds
/// nothing.
fn group_binder(inner: &str) -> Option<String> {
    let inner = inner.trim_start();
    let (name, after) = word_at(inner.as_bytes(), 0);
    if name.is_empty() {
        return None;
    }
    let rest = inner[after..].trim_start();
    if !rest.starts_with(':') {
        return None;
    }
    let lowercase = name.chars().next().is_some_and(|c| c.is_ascii_lowercase());
    lowercase.then_some(name)
}

/// The dotted uppercase chain starting at `i` (`A`, `A.B`, `A.B.C`) and the
/// position of the final `.` that separates it from the member name.
pub(crate) fn dotted_chain(b: &[u8], mask: &[bool], i: usize) -> Option<(String, usize)> {
    let (mut word, mut j) = word_at(b, i);
    let mut last_dot = None;
    loop {
        if j < b.len() && b[j] == b'.' && mask.get(j).copied().unwrap_or(false) {
            if j + 1 < b.len() && b[j + 1].is_ascii_uppercase() {
                let (next, nj) = word_at(b, j + 1);
                word.push('.');
                word.push_str(&next);
                last_dot = Some(j);
                j = nj;
                continue;
            }
            if j + 1 < b.len() && is_ident_start(b[j + 1]) {
                return Some((word, j));
            }
        }
        break;
    }
    last_dot.map(|d| (word, d))
}
