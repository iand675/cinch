//! Declarative syntax islands (`import syntax "<path>" as <alias>` and `<alias>!{...}`).
//!
//! Expands user-imported `.syntax.json` (version 1) DSL islands into ordinary
//! Cinch expressions or declarations before surface lexing and layout, while
//! preserving exact line numbers and enforcing module scope and `#[no-macros]`.

use crate::{Error, Result};
use serde_json::Value;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::LazyLock;

const MAX_REGEX_REPEAT: usize = 1024;
const MAX_REGEX_INSTS: usize = 16_384;
const MAX_REGEX_STEPS: usize = 100_000;
const MAX_SYNTAX_STEPS: usize = 100_000;
const MAX_TEMPLATE_STEPS: usize = 100_000;
const MAX_RULE_DEPTH: usize = 96;
const MAX_HOST_DEPTH: usize = 64;
const MAX_EXPANSIONS_PER_MODULE: usize = 4_096;
const MAX_OUTPUT_CHARS: usize = 2_000_000;

static HTML_ENTITIES: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../tools/cinch-malleable/src/html-entities.json"))
        .expect("vendored HTML entity data")
});

/// Expand all declarative syntax islands in `src` for source path `file`.
///
/// Fast path: when `src` contains no `"import syntax"` substring, returns
/// `Cow::Borrowed(src)` immediately with zero heap allocation and zero file I/O.
pub fn expand_source<'a>(src: &'a str, file: &str) -> Result<Cow<'a, str>> {
    if !src.contains("import syntax") {
        return Ok(Cow::Borrowed(src));
    }
    let expanded = Expander::new(src, file).expand()?;
    Ok(Cow::Owned(expanded))
}

#[derive(Clone, Debug)]
struct Failure {
    position: usize,
    message: String,
    recoverable: bool,
}

impl Failure {
    fn new(position: usize, message: impl Into<String>) -> Self {
        Self {
            position,
            message: message.into(),
            recoverable: false,
        }
    }

    fn syntax(position: usize, message: impl Into<String>) -> Self {
        Self {
            position,
            message: message.into(),
            recoverable: true,
        }
    }

    fn with_alias(mut self, alias: &str) -> Self {
        let prefix = format!("{alias}: ");
        if !self.message.starts_with(&prefix) {
            self.message = format!("{alias}: {}", self.message);
        }
        self
    }
}

#[derive(Clone, Debug)]
enum ClassItem {
    Range(char, char),
    Category(char),
}

impl ClassItem {
    fn accepts(&self, c: char) -> bool {
        match self {
            Self::Range(a, b) => *a <= c && c <= *b,
            Self::Category(k) => {
                let yes = match k.to_ascii_lowercase() {
                    'w' => c.is_alphanumeric() || c == '_',
                    's' => c.is_whitespace(),
                    'd' => c.is_numeric(),
                    _ => false,
                };
                yes == k.is_ascii_lowercase()
            }
        }
    }
}

#[derive(Clone, Debug)]
enum CharPred {
    Literal(char),
    Any,
    Class(bool, Vec<ClassItem>),
}

impl CharPred {
    fn accepts(&self, c: char) -> bool {
        match self {
            Self::Literal(a) => *a == c,
            Self::Any => c != '\n',
            Self::Class(neg, items) => items.iter().any(|item| item.accepts(c)) != *neg,
        }
    }
}

#[derive(Clone, Debug)]
enum AstAtom {
    Pred(CharPred),
    Assert(char),
    Group(Vec<Vec<Piece>>),
}

#[derive(Clone, Copy, Debug)]
struct Quantifier {
    min: usize,
    max: Option<usize>,
    lazy: bool,
}

#[derive(Clone, Debug)]
struct Piece {
    atom: AstAtom,
    quant: Quantifier,
}

#[derive(Clone, Debug)]
enum Inst {
    Match,
    Consume(CharPred),
    Assert(char),
    Jump(usize),
    Split(usize, usize),
}

#[derive(Clone, Debug)]
struct Regex {
    insts: Vec<Inst>,
}

impl Regex {
    fn compile(pattern: &str) -> std::result::Result<Self, String> {
        let chars: Vec<char> = pattern.chars().collect();
        let mut p = 0usize;
        let alts = parse_regex_alts(&chars, &mut p, false)?;
        let mut insts = Vec::new();
        emit_regex_alts(&alts, &mut insts)?;
        if insts.len() >= MAX_REGEX_INSTS {
            return Err("lexical regex exceeds instruction budget".to_string());
        }
        insts.push(Inst::Match);
        let compiled = Self { insts };
        if compiled.matches_inner(&[], 0, true).is_some() {
            return Err("lexical patterns must consume input".to_string());
        }
        Ok(compiled)
    }

    fn matches(&self, text: &[char], position: usize) -> Option<usize> {
        self.matches_inner(text, position, false)
    }

    fn matches_inner(&self, text: &[char], start: usize, allow_empty: bool) -> Option<usize> {
        let mut stack: Vec<(usize, usize)> = vec![(0, start)];
        let mut seen: HashSet<(usize, usize)> = HashSet::new();
        let mut steps = 0usize;
        while let Some((mut pc, mut p)) = stack.pop() {
            loop {
                steps += 1;
                if steps > MAX_REGEX_STEPS {
                    return None;
                }
                match &self.insts[pc] {
                    Inst::Match => {
                        if allow_empty || p > start {
                            return Some(p);
                        }
                        break;
                    }
                    Inst::Consume(pred) => {
                        if text.get(p).is_some_and(|c| pred.accepts(*c)) {
                            p += 1;
                            pc += 1;
                        } else {
                            break;
                        }
                    }
                    Inst::Assert(a) => {
                        if regex_assert_holds(*a, text, p) {
                            pc += 1;
                        } else {
                            break;
                        }
                    }
                    Inst::Jump(target) => {
                        pc = *target;
                    }
                    Inst::Split(first, second) => {
                        if !seen.insert((pc, p)) {
                            break;
                        }
                        stack.push((*second, p));
                        pc = *first;
                    }
                }
            }
        }
        None
    }
}

fn regex_assert_holds(a: char, t: &[char], p: usize) -> bool {
    let is_word = |c: Option<&char>| c.is_some_and(|ch| ch.is_alphanumeric() || *ch == '_');
    let boundary = is_word(p.checked_sub(1).and_then(|i| t.get(i))) != is_word(t.get(p));
    match a {
        '^' | 'A' => p == 0,
        '$' => p == t.len() || (p + 1 == t.len() && t[p] == '\n'),
        'Z' => p == t.len(),
        'b' => boundary,
        'B' => !boundary,
        _ => false,
    }
}

fn parse_regex_hex(chars: &[char], p: &mut usize, count: usize) -> std::result::Result<char, String> {
    let end = *p + count;
    let slice = chars
        .get(*p..end)
        .ok_or_else(|| "unfinished hexadecimal lexical escape".to_string())?;
    let digits: String = slice.iter().collect();
    let scalar = u32::from_str_radix(&digits, 16)
        .ok()
        .and_then(char::from_u32)
        .ok_or_else(|| "invalid hexadecimal lexical escape".to_string())?;
    *p = end;
    Ok(scalar)
}

fn parse_regex_escape(
    chars: &[char],
    p: &mut usize,
    in_class: bool,
) -> std::result::Result<AstAtom, String> {
    let c = *chars
        .get(*p)
        .ok_or_else(|| "unfinished lexical escape".to_string())?;
    *p += 1;
    Ok(match c {
        'w' | 'W' | 's' | 'S' | 'd' | 'D' => {
            AstAtom::Pred(CharPred::Class(false, vec![ClassItem::Category(c)]))
        }
        'b' if in_class => AstAtom::Pred(CharPred::Literal('\u{8}')),
        'b' | 'B' | 'A' | 'Z' => AstAtom::Assert(c),
        'n' => AstAtom::Pred(CharPred::Literal('\n')),
        'r' => AstAtom::Pred(CharPred::Literal('\r')),
        't' => AstAtom::Pred(CharPred::Literal('\t')),
        'a' => AstAtom::Pred(CharPred::Literal('\u{7}')),
        'f' => AstAtom::Pred(CharPred::Literal('\u{c}')),
        'v' => AstAtom::Pred(CharPred::Literal('\u{b}')),
        'x' => AstAtom::Pred(CharPred::Literal(parse_regex_hex(chars, p, 2)?)),
        'u' => {
            if chars.get(*p) == Some(&'{') {
                *p += 1;
                let a = *p;
                while chars.get(*p).is_some_and(|ch| ch.is_ascii_hexdigit()) {
                    *p += 1;
                }
                if *p == a || chars.get(*p) != Some(&'}') {
                    return Err("invalid braced \\u lexical escape".to_string());
                }
                let digits: String = chars[a..*p].iter().collect();
                *p += 1;
                let scalar = u32::from_str_radix(&digits, 16)
                    .ok()
                    .and_then(char::from_u32)
                    .ok_or_else(|| "invalid hexadecimal lexical escape".to_string())?;
                AstAtom::Pred(CharPred::Literal(scalar))
            } else {
                AstAtom::Pred(CharPred::Literal(parse_regex_hex(chars, p, 4)?))
            }
        }
        'U' => AstAtom::Pred(CharPred::Literal(parse_regex_hex(chars, p, 8)?)),
        c if c.is_ascii_alphanumeric() => {
            return Err("lexical regex uses an unsupported escape".to_string())
        }
        c => AstAtom::Pred(CharPred::Literal(c)),
    })
}

fn parse_regex_class(chars: &[char], p: &mut usize) -> std::result::Result<AstAtom, String> {
    let neg = chars.get(*p) == Some(&'^');
    if neg {
        *p += 1;
    }
    let mut items = Vec::new();
    let mut first = true;
    while *p < chars.len() && (chars[*p] != ']' || first) {
        first = false;
        let a = if chars[*p] == '\\' {
            *p += 1;
            parse_regex_escape(chars, p, true)?
        } else {
            let c = chars[*p];
            *p += 1;
            AstAtom::Pred(CharPred::Literal(c))
        };
        if chars.get(*p) == Some(&'-') && chars.get(*p + 1).is_some_and(|c| *c != ']') {
            *p += 1;
            let b = if chars[*p] == '\\' {
                *p += 1;
                parse_regex_escape(chars, p, true)?
            } else {
                let c = chars[*p];
                *p += 1;
                AstAtom::Pred(CharPred::Literal(c))
            };
            let (
                AstAtom::Pred(CharPred::Literal(ca)),
                AstAtom::Pred(CharPred::Literal(cb)),
            ) = (a, b)
            else {
                return Err("invalid lexical range".to_string());
            };
            if ca > cb {
                return Err("invalid lexical range".to_string());
            }
            items.push(ClassItem::Range(ca, cb));
        } else {
            match a {
                AstAtom::Pred(CharPred::Literal(c)) => items.push(ClassItem::Range(c, c)),
                AstAtom::Pred(CharPred::Class(false, sub)) => items.extend(sub),
                _ => return Err("invalid lexical class".to_string()),
            }
        }
    }
    if chars.get(*p) != Some(&']') {
        return Err("unfinished lexical character class".to_string());
    }
    *p += 1;
    Ok(AstAtom::Pred(CharPred::Class(neg, items)))
}

fn parse_regex_quantifier(chars: &[char], p: &mut usize) -> std::result::Result<Quantifier, String> {
    let (min, max) = match chars.get(*p).copied() {
        Some('*') => {
            *p += 1;
            (0, None)
        }
        Some('+') => {
            *p += 1;
            (1, None)
        }
        Some('?') => {
            *p += 1;
            (0, Some(1))
        }
        Some('{') => {
            *p += 1;
            let a = *p;
            while chars.get(*p).is_some_and(|c| c.is_ascii_digit()) {
                *p += 1;
            }
            if *p == a {
                return Err("invalid quantifier in lexical regex".to_string());
            }
            let min_str: String = chars[a..*p].iter().collect();
            let min: usize = min_str
                .parse()
                .map_err(|_| "invalid quantifier bound in lexical regex".to_string())?;
            let max = if chars.get(*p) == Some(&',') {
                *p += 1;
                let b = *p;
                while chars.get(*p).is_some_and(|c| c.is_ascii_digit()) {
                    *p += 1;
                }
                if *p == b {
                    None
                } else {
                    let max_str: String = chars[b..*p].iter().collect();
                    let max: usize = max_str
                        .parse()
                        .map_err(|_| "invalid quantifier bound in lexical regex".to_string())?;
                    if max < min {
                        return Err("invalid quantifier range in lexical regex".to_string());
                    }
                    Some(max)
                }
            } else {
                Some(min)
            };
            if chars.get(*p) != Some(&'}') {
                return Err("unterminated `{...}` quantifier in lexical regex".to_string());
            }
            *p += 1;
            (min, max)
        }
        _ => return Ok(Quantifier { min: 1, max: Some(1), lazy: false }),
    };
    let lazy = if chars.get(*p) == Some(&'?') {
        *p += 1;
        true
    } else {
        false
    };
    if min > MAX_REGEX_REPEAT || max.is_some_and(|m| m > MAX_REGEX_REPEAT) {
        return Err("lexical regex repetition bound exceeds limit".to_string());
    }
    Ok(Quantifier { min, max, lazy })
}

fn parse_regex_alts(
    chars: &[char],
    p: &mut usize,
    stop_on_rparen: bool,
) -> std::result::Result<Vec<Vec<Piece>>, String> {
    let mut alternatives = Vec::new();
    let mut parts = Vec::new();
    while *p < chars.len() {
        let c = chars[*p];
        if c == ')' {
            if !stop_on_rparen {
                return Err("unmatched `)` in lexical regex".to_string());
            }
            *p += 1;
            alternatives.push(parts);
            return Ok(alternatives);
        }
        *p += 1;
        if c == '|' {
            alternatives.push(parts);
            parts = Vec::new();
            continue;
        }
        let atom = match c {
            '[' => parse_regex_class(chars, p)?,
            '\\' => parse_regex_escape(chars, p, false)?,
            '.' => AstAtom::Pred(CharPred::Any),
            '^' | '$' => AstAtom::Assert(c),
            '(' => {
                if chars.get(*p) == Some(&'?') {
                    if chars.get(*p + 1) == Some(&':') {
                        *p += 2;
                    } else {
                        return Err("lexical regex uses an unsupported group modifier".to_string());
                    }
                }
                AstAtom::Group(parse_regex_alts(chars, p, true)?)
            }
            '*' | '+' | '?' | '{' | '}' => {
                return Err("unexpected quantifier or delimiter in lexical regex".to_string());
            }
            other => AstAtom::Pred(CharPred::Literal(other)),
        };
        let quant = parse_regex_quantifier(chars, p)?;
        if matches!(atom, AstAtom::Assert(_)) && (quant.min != 1 || quant.max != Some(1)) {
            return Err("cannot repeat lexical assertion".to_string());
        }
        parts.push(Piece { atom, quant });
    }
    if stop_on_rparen {
        return Err("unterminated `(` in lexical regex".to_string());
    }
    alternatives.push(parts);
    Ok(alternatives)
}

fn emit_regex_atom(atom: &AstAtom, insts: &mut Vec<Inst>) -> std::result::Result<(), String> {
    if insts.len() >= MAX_REGEX_INSTS {
        return Err("lexical regex exceeds instruction budget".to_string());
    }
    match atom {
        AstAtom::Pred(pred) => {
            insts.push(Inst::Consume(pred.clone()));
            Ok(())
        }
        AstAtom::Assert(a) => {
            insts.push(Inst::Assert(*a));
            Ok(())
        }
        AstAtom::Group(alts) => emit_regex_alts(alts, insts),
    }
}

fn emit_regex_repeat_zero_or_more(
    atom: &AstAtom,
    lazy: bool,
    insts: &mut Vec<Inst>,
) -> std::result::Result<(), String> {
    let split_idx = insts.len();
    insts.push(Inst::Jump(0));
    let body_start = insts.len();
    emit_regex_atom(atom, insts)?;
    insts.push(Inst::Jump(split_idx));
    let after = insts.len();
    insts[split_idx] = if lazy {
        Inst::Split(after, body_start)
    } else {
        Inst::Split(body_start, after)
    };
    Ok(())
}

fn emit_regex_piece(piece: &Piece, insts: &mut Vec<Inst>) -> std::result::Result<(), String> {
    let q = piece.quant;
    match (q.min, q.max) {
        (1, Some(1)) => emit_regex_atom(&piece.atom, insts),
        (0, None) => emit_regex_repeat_zero_or_more(&piece.atom, q.lazy, insts),
        (1, None) => {
            let body_start = insts.len();
            emit_regex_atom(&piece.atom, insts)?;
            let split_idx = insts.len();
            insts.push(Inst::Jump(0));
            let after = insts.len();
            insts[split_idx] = if q.lazy {
                Inst::Split(after, body_start)
            } else {
                Inst::Split(body_start, after)
            };
            Ok(())
        }
        (min, None) => {
            for _ in 0..min {
                emit_regex_atom(&piece.atom, insts)?;
            }
            emit_regex_repeat_zero_or_more(&piece.atom, q.lazy, insts)
        }
        (min, Some(max)) => {
            for _ in 0..min {
                emit_regex_atom(&piece.atom, insts)?;
            }
            let extra = max - min;
            let mut optionals = Vec::with_capacity(extra);
            for _ in 0..extra {
                let split_idx = insts.len();
                insts.push(Inst::Jump(0));
                let body_start = insts.len();
                emit_regex_atom(&piece.atom, insts)?;
                optionals.push((split_idx, body_start));
            }
            let after = insts.len();
            for (split_idx, body_start) in optionals {
                insts[split_idx] = if q.lazy {
                    Inst::Split(after, body_start)
                } else {
                    Inst::Split(body_start, after)
                };
            }
            Ok(())
        }
    }
}

fn emit_regex_seq(seq: &[Piece], insts: &mut Vec<Inst>) -> std::result::Result<(), String> {
    for piece in seq {
        emit_regex_piece(piece, insts)?;
        if insts.len() >= MAX_REGEX_INSTS {
            return Err("lexical regex exceeds instruction budget".to_string());
        }
    }
    Ok(())
}

fn emit_regex_alts(
    alts: &[Vec<Piece>],
    insts: &mut Vec<Inst>,
) -> std::result::Result<(), String> {
    if alts.len() == 1 {
        return emit_regex_seq(&alts[0], insts);
    }
    let mut end_jumps = Vec::with_capacity(alts.len().saturating_sub(1));
    for (idx, alt) in alts.iter().enumerate() {
        if idx + 1 < alts.len() {
            let split_idx = insts.len();
            insts.push(Inst::Jump(0));
            let branch_start = insts.len();
            emit_regex_seq(alt, insts)?;
            let jump_idx = insts.len();
            insts.push(Inst::Jump(0));
            end_jumps.push(jump_idx);
            let next_branch = insts.len();
            insts[split_idx] = Inst::Split(branch_start, next_branch);
        } else {
            emit_regex_seq(alt, insts)?;
        }
    }
    let end = insts.len();
    for jump_idx in end_jumps {
        insts[jump_idx] = Inst::Jump(end);
    }
    Ok(())
}

#[derive(Clone, Debug)]
struct Grammar {
    path: PathBuf,
    entry: String,
    rules: BTreeMap<String, Value>,
    helpers: BTreeMap<String, String>,
    lexers: BTreeMap<String, Regex>,
}

impl Grammar {
    fn load(path: &Path) -> std::result::Result<Self, String> {
        let canonical = path.canonicalize().map_err(|e| format!("{}: {e}", path.display()))?;
        let raw = fs::read_to_string(&canonical)
            .map_err(|e| format!("{}: {e}", canonical.display()))?;
        let data: Value = serde_json::from_str(&raw)
            .map_err(|e| format!("{}: invalid syntax JSON: {e}", canonical.display()))?;
        let obj = data
            .as_object()
            .ok_or_else(|| format!("{}: expected top-level grammar object", canonical.display()))?;
        let version = obj.get("version").and_then(Value::as_u64);
        if version != Some(1) {
            return Err(format!(
                "{}: unsupported syntax version (expected 1)",
                canonical.display()
            ));
        }
        let entry = obj
            .get("entry")
            .and_then(Value::as_str)
            .ok_or_else(|| format!("{}: missing grammar `entry` string", canonical.display()))?
            .to_string();
        let rules_obj = obj
            .get("rules")
            .and_then(Value::as_object)
            .ok_or_else(|| format!("{}: invalid or missing `rules` object", canonical.display()))?;
        if !rules_obj.contains_key(&entry) {
            return Err(format!(
                "{}: missing entry rule `{entry}`",
                canonical.display()
            ));
        }
        let mut rules = BTreeMap::new();
        let mut lexers = BTreeMap::new();
        for (name, rule) in rules_obj {
            rules.insert(name.clone(), rule.clone());
        }
        fn visit_pattern(
            v: &Value,
            rules: &BTreeMap<String, Value>,
            lexers: &mut BTreeMap<String, Regex>,
            display_path: &Path,
        ) -> std::result::Result<(), String> {
            match v {
                Value::String(s) => {
                    if s.is_empty() {
                        return Err(format!(
                            "{}: empty literals are not allowed",
                            display_path.display()
                        ));
                    }
                }
                Value::Array(arr) => {
                    for child in arr {
                        visit_pattern(child, rules, lexers, display_path)?;
                    }
                }
                Value::Object(map) => {
                    if let Some(r) = map.get("ref").and_then(Value::as_str) {
                        if !rules.contains_key(r) {
                            return Err(format!(
                                "{}: unknown syntax rule `{r}`",
                                display_path.display()
                            ));
                        }
                    }
                    if let Some(pat) = map.get("regex").and_then(Value::as_str) {
                        let compiled = Regex::compile(pat).map_err(|e| {
                            format!("{}: invalid regex `{pat}`: {e}", display_path.display())
                        })?;
                        lexers.insert(pat.to_string(), compiled);
                    }
                    for key in ["of", "many", "quote"] {
                        if let Some(child) = map.get(key) {
                            visit_pattern(child, rules, lexers, display_path)?;
                        }
                    }
                    if let Some(choice) = map.get("choice") {
                        let arr = choice.as_array().ok_or_else(|| {
                            format!("{}: `choice` must be an array", display_path.display())
                        })?;
                        for child in arr {
                            visit_pattern(child, rules, lexers, display_path)?;
                        }
                    }
                }
                _ => {
                    return Err(format!(
                        "{}: invalid syntax pattern",
                        display_path.display()
                    ));
                }
            }
            Ok(())
        }
        for (name, rule) in &rules {
            let pattern = rule.get("pattern").ok_or_else(|| {
                format!(
                    "{}: rule `{name}` missing `pattern` field",
                    canonical.display()
                )
            })?;
            visit_pattern(pattern, &rules, &mut lexers, &canonical)?;
        }
        let mut helpers = BTreeMap::new();
        if let Some(h_val) = obj.get("helpers") {
            let h_obj = h_val.as_object().ok_or_else(|| {
                format!("{}: invalid `helpers` object", canonical.display())
            })?;
            for (k, v) in h_obj {
                let qualified = v.as_str().ok_or_else(|| {
                    format!(
                        "{}: helper `{k}` value must be a string",
                        canonical.display()
                    )
                })?;
                let parts: Vec<_> = qualified.split('.').collect();
                if parts.len() < 2
                    || !parts[0].chars().next().is_some_and(|c| c.is_ascii_uppercase())
                    || parts.iter().any(|part| {
                        part.is_empty()
                            || !part
                                .chars()
                                .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
                    })
                {
                    return Err(format!(
                        "{}: template helpers must have definition-site module qualification (`{qualified}`)",
                        canonical.display()
                    ));
                }
                helpers.insert(k.clone(), qualified.to_string());
            }
        }
        Ok(Self {
            path: canonical,
            entry,
            rules,
            helpers,
            lexers,
        })
    }
}

#[derive(Clone, Debug, Default)]
struct Match {
    start: usize,
    end: usize,
    value: String,
    captures: BTreeMap<String, Match>,
    items: Vec<Match>,
    outputs: BTreeMap<String, String>,
}

impl Match {
    fn output(&self, name: &str, base: usize) -> std::result::Result<String, Failure> {
        if let Some(v) = self.outputs.get(name) {
            Ok(v.clone())
        } else if name == "code" {
            Ok(self.value.clone())
        } else {
            Err(Failure::new(
                base + self.start,
                format!("unknown output `{name}`"),
            ))
        }
    }
}

struct IslandParser<'a, 't> {
    expander: &'a mut Expander,
    active_aliases: &'a BTreeMap<String, Rc<Grammar>>,
    grammar: Rc<Grammar>,
    text: &'t [char],
    base: usize,
    host_depth: usize,
    steps: usize,
    depth: usize,
    farthest: Failure,
    active: BTreeSet<(String, usize)>,
    fresh: BTreeMap<String, String>,
    template_steps: usize,
}

impl<'a, 't> IslandParser<'a, 't> {
    fn new(
        expander: &'a mut Expander,
        active_aliases: &'a BTreeMap<String, Rc<Grammar>>,
        grammar: Rc<Grammar>,
        text: &'t [char],
        base: usize,
        host_depth: usize,
    ) -> Self {
        Self {
            expander,
            active_aliases,
            grammar,
            text,
            base,
            host_depth,
            steps: 0,
            depth: 0,
            farthest: Failure::syntax(base, "expected syntax"),
            active: BTreeSet::new(),
            fresh: BTreeMap::new(),
            template_steps: 0,
        }
    }

    fn error<T>(&mut self, p: usize, message: impl Into<String>) -> std::result::Result<T, Failure> {
        let abs = self.base + p;
        let e = Failure::syntax(abs, message);
        if abs >= self.farthest.position {
            self.farthest = e.clone();
        }
        Err(e)
    }

    fn ws(&self, mut p: usize) -> usize {
        while self.text.get(p).is_some_and(|c| c.is_whitespace()) {
            p += 1;
        }
        p
    }

    fn nodes<'m>(&self, m: &'m Match, path: &str) -> std::result::Result<Vec<&'m Match>, Failure> {
        let mut nodes = vec![m];
        for part in path.split('.') {
            if part == "self" || part.is_empty() {
                continue;
            }
            nodes = if part == "*" {
                nodes.into_iter().flat_map(|n| n.items.iter()).collect()
            } else {
                nodes
                    .into_iter()
                    .map(|n| {
                        n.captures.get(part).ok_or_else(|| {
                            Failure::new(
                                self.base + m.start,
                                format!(
                                    "unknown capture `{path}` in {}",
                                    self.grammar.path.display()
                                ),
                            )
                        })
                    })
                    .collect::<std::result::Result<_, _>>()?
            };
        }
        Ok(nodes)
    }

    fn lookup(&self, m: &Match, path: &str) -> std::result::Result<String, Failure> {
        let parts: Vec<_> = path.split('.').collect();
        let last = *parts.last().unwrap_or(&"");
        if matches!(last, "raw" | "count") {
            let prefix = parts[..parts.len() - 1].join(".");
            let nodes = self.nodes(m, &prefix)?;
            let n = nodes
                .first()
                .ok_or_else(|| Failure::new(self.base + m.start, "empty capture selection"))?;
            return Ok(if last == "count" {
                n.items.len().to_string()
            } else {
                self.text[n.start..n.end].iter().collect()
            });
        }
        match self.nodes(m, path) {
            Ok(nodes) => nodes
                .first()
                .ok_or_else(|| Failure::new(self.base + m.start, "empty capture selection"))?
                .output("code", self.base),
            Err(e) => {
                if parts.len() < 2 {
                    return Err(e);
                }
                let prefix = parts[..parts.len() - 1].join(".");
                self.nodes(m, &prefix)?
                    .first()
                    .ok_or_else(|| Failure::new(self.base + m.start, "empty capture selection"))?
                    .output(last, self.base)
            }
        }
    }

    fn rule(&mut self, name: &str, p: usize) -> std::result::Result<Match, Failure> {
        let key = (name.to_owned(), p);
        if self.active.contains(&key) {
            return self.error(p, format!("left recursion in syntax rule `{name}`"));
        }
        if self.depth >= MAX_RULE_DEPTH {
            return self.error(p, "syntax nesting budget exhausted");
        }
        self.active.insert(key.clone());
        self.depth += 1;
        let result = (|| {
            let r = self.grammar.rules.get(name).cloned().ok_or_else(|| {
                Failure::new(self.base + p, format!("unknown syntax rule `{name}`"))
            })?;
            let pattern = r.get("pattern").ok_or_else(|| {
                Failure::new(self.base + p, format!("missing `pattern` in rule `{name}`"))
            })?;
            let mut m = self.match_pattern(pattern, p)?;
            if let Some(a) = r.get("equal") {
                let pairs = a.as_array().ok_or_else(|| {
                    Failure::new(self.base + m.start, "expected array in `equal`")
                })?;
                for pair in pairs {
                    let pair = pair.as_array().ok_or_else(|| {
                        Failure::new(self.base + m.start, "expected pair in `equal`")
                    })?;
                    if pair.len() < 2 {
                        return Err(Failure::new(self.base + m.start, "invalid pair in `equal`"));
                    }
                    let l = pair[0].as_str().ok_or_else(|| {
                        Failure::new(self.base + m.start, "expected string in `equal`")
                    })?;
                    let r_path = pair[1].as_str().ok_or_else(|| {
                        Failure::new(self.base + m.start, "expected string in `equal`")
                    })?;
                    let a_val = self.lookup(&m, l)?;
                    let b_val = self.lookup(&m, r_path)?;
                    if a_val != b_val {
                        return self.error(
                            m.end,
                            format!("{l} `{a_val}` does not match {r_path} `{b_val}`"),
                        );
                    }
                }
            }
            if let Some(a) = r.get("distinct") {
                let paths = a.as_array().ok_or_else(|| {
                    Failure::new(self.base + m.start, "expected array in `distinct`")
                })?;
                for path_val in paths {
                    let path = path_val.as_str().ok_or_else(|| {
                        Failure::new(self.base + m.start, "expected string in `distinct`")
                    })?;
                    let nodes = self.nodes(&m, path)?;
                    let mut values = Vec::with_capacity(nodes.len());
                    for n in nodes {
                        values.push(n.output("code", self.base)?);
                    }
                    if values.iter().collect::<BTreeSet<_>>().len() != values.len() {
                        return self.error(m.end, format!("duplicate entry in `{path}`"));
                    }
                }
            }
            if let Some(a) = r.get("members") {
                let pairs = a.as_array().ok_or_else(|| {
                    Failure::new(self.base + m.start, "expected array in `members`")
                })?;
                for pair in pairs {
                    let pair = pair.as_array().ok_or_else(|| {
                        Failure::new(self.base + m.start, "expected pair in `members`")
                    })?;
                    if pair.len() < 2 {
                        return Err(Failure::new(
                            self.base + m.start,
                            "invalid pair in `members`",
                        ));
                    }
                    let selected = pair[0].as_str().ok_or_else(|| {
                        Failure::new(self.base + m.start, "expected string in `members`")
                    })?;
                    let allowed = pair[1].as_str().ok_or_else(|| {
                        Failure::new(self.base + m.start, "expected string in `members`")
                    })?;
                    let mut values = BTreeSet::new();
                    for n in self.nodes(&m, allowed)? {
                        values.insert(n.output("code", self.base)?);
                    }
                    for n in self.nodes(&m, selected)? {
                        let v = n.output("code", self.base)?;
                        if !values.contains(&v) {
                            return self.error(
                                n.start,
                                format!("`{v}` is not declared in `{allowed}`"),
                            );
                        }
                    }
                }
            }
            if let Some(e) = r.get("emit") {
                match e {
                    Value::Object(o)
                        if !o.contains_key("trim")
                            && !o.contains_key("each")
                            && !o.contains_key("let")
                            && !o.contains_key("if") =>
                    {
                        for (k, v) in o {
                            let f = self.template(v, &m)?;
                            m.outputs.insert(k.clone(), f);
                        }
                    }
                    _ => {
                        let f = self.template(e, &m)?;
                        m.outputs.insert("code".to_string(), f);
                    }
                }
            }
            Ok(m)
        })();
        self.depth -= 1;
        self.active.remove(&key);
        result
    }

    fn context(m: &Match, captures: BTreeMap<String, Match>) -> Match {
        let mut n = m.clone();
        n.outputs.clear();
        n.captures.extend(captures);
        n
    }

    fn condition(&self, e: &Value, m: &Match) -> std::result::Result<bool, Failure> {
        if let Some(p) = e.get("eq") {
            let p = p.as_array().ok_or_else(|| {
                Failure::new(self.base + m.start, "expected array in `eq` condition")
            })?;
            if p.len() < 2 {
                return Err(Failure::new(
                    self.base + m.start,
                    "invalid `eq` condition arity",
                ));
            }
            let a = p[0].as_str().ok_or_else(|| {
                Failure::new(self.base + m.start, "expected string in `eq` condition")
            })?;
            let b = p[1].as_str().ok_or_else(|| {
                Failure::new(self.base + m.start, "expected string in `eq` condition")
            })?;
            return Ok(self.lookup(m, a)? == self.lookup(m, b)?);
        }
        if let Some(n) = e.get("not") {
            return Ok(!self.condition(n, m)?);
        }
        for (k, identity) in [("or", false), ("and", true)] {
            if let Some(a) = e.get(k) {
                let arr = a.as_array().ok_or_else(|| {
                    Failure::new(self.base + m.start, format!("expected array in `{k}`"))
                })?;
                for c in arr {
                    let b = self.condition(c, m)?;
                    if b != identity {
                        return Ok(b);
                    }
                }
                return Ok(identity);
            }
        }
        Err(Failure::new(
            self.base + m.start,
            "unknown template condition",
        ))
    }

    fn template(&mut self, t: &Value, m: &Match) -> std::result::Result<String, Failure> {
        self.template_steps += 1;
        if self.template_steps > MAX_TEMPLATE_STEPS {
            return Err(Failure::new(
                self.base + m.start,
                "syntax template budget exhausted",
            ));
        }
        let mut out = String::new();
        match t {
            Value::Array(a) => {
                for item in a {
                    out.push_str(&self.template(item, m)?);
                }
            }
            Value::Object(obj) => {
                if let Some(trim) = obj.get("trim") {
                    out = self.template(trim, m)?;
                    let chars = obj
                        .get("characters")
                        .and_then(Value::as_str)
                        .unwrap_or(" ");
                    let trimmed = out.trim_end_matches(|c| chars.contains(c));
                    out.truncate(trimmed.len());
                } else if let Some(path) = obj.get("each").and_then(Value::as_str) {
                    let items = self
                        .nodes(m, path)?
                        .first()
                        .ok_or_else(|| Failure::new(self.base + m.start, "empty sequence"))?
                        .items
                        .clone();
                    let join = obj.get("join").and_then(Value::as_str).unwrap_or("");
                    let as_name = obj.get("as").and_then(Value::as_str).unwrap_or("item");
                    let emit = obj.get("emit").ok_or_else(|| {
                        Failure::new(self.base + m.start, "missing `emit` in `each` template")
                    })?;
                    let mut first = true;
                    for (index, item) in items.into_iter().enumerate() {
                        let mut c = BTreeMap::new();
                        for (k, n) in [("index", index), ("next", index + 1)] {
                            c.insert(
                                k.to_string(),
                                Match {
                                    start: item.start,
                                    end: item.end,
                                    value: n.to_string(),
                                    ..Match::default()
                                },
                            );
                        }
                        c.insert(as_name.to_string(), item);
                        let local = Self::context(m, c);
                        let keep = match obj.get("where") {
                            Some(cond) => self.condition(cond, &local)?,
                            None => true,
                        };
                        if !keep {
                            continue;
                        }
                        if !first {
                            out.push_str(join);
                        }
                        out.push_str(&self.template(emit, &local)?);
                        first = false;
                    }
                } else if let Some(bindings) = obj.get("let") {
                    let bindings_obj = bindings.as_object().ok_or_else(|| {
                        Failure::new(self.base + m.start, "invalid `let` bindings")
                    })?;
                    let mut local = m.clone();
                    for (name, e) in bindings_obj {
                        let select = e.get("select").and_then(Value::as_str).ok_or_else(|| {
                            Failure::new(self.base + m.start, "missing `select` in `let`")
                        })?;
                        let sequence = self
                            .nodes(&local, select)?
                            .first()
                            .ok_or_else(|| Failure::new(self.base + m.start, "empty selection"))?
                            .to_owned()
                            .clone();
                        let as_name = e.get("as").and_then(Value::as_str).unwrap_or("item");
                        let mut items = Vec::new();
                        for item in &sequence.items {
                            let context = Self::context(
                                &local,
                                BTreeMap::from([(as_name.to_string(), item.clone())]),
                            );
                            let keep = match e.get("where") {
                                Some(cond) => self.condition(cond, &context)?,
                                None => true,
                            };
                            if keep {
                                items.push(item.clone());
                            }
                        }
                        let selected = Match {
                            start: sequence.start,
                            end: sequence.end,
                            value: sequence.value.clone(),
                            items,
                            ..Match::default()
                        };
                        local = Self::context(&local, BTreeMap::from([(name.clone(), selected)]));
                    }
                    let emit = obj.get("emit").ok_or_else(|| {
                        Failure::new(self.base + m.start, "missing `emit` in `let` template")
                    })?;
                    out = self.template(emit, &local)?;
                } else if let Some(cond) = obj.get("if") {
                    let branch = if self.condition(cond, m)? {
                        "then"
                    } else {
                        "else"
                    };
                    let empty = Value::String(String::new());
                    out = self.template(obj.get(branch).unwrap_or(&empty), m)?;
                } else {
                    return Err(Failure::new(
                        self.base + m.start,
                        "unknown template operation",
                    ));
                }
            }
            Value::String(s) => {
                let mut rest = s.as_str();
                while let Some(a) = rest.find("${") {
                    let Some(b) = rest[a + 2..].find('}') else {
                        break;
                    };
                    out.push_str(&rest[..a]);
                    let key = &rest[a + 2..a + 2 + b];
                    if let Some(k) = key.strip_prefix('@') {
                        let helper = self.grammar.helpers.get(k).ok_or_else(|| {
                            Failure::new(
                                self.base + m.start,
                                format!("unknown syntax helper `{k}`"),
                            )
                        })?;
                        out.push_str(helper);
                    } else if let Some(k) = key.strip_prefix('!') {
                        if !self.fresh.contains_key(key) {
                            let n = self.expander.fresh(k);
                            self.fresh.insert(key.to_string(), n);
                        }
                        out.push_str(&self.fresh[key]);
                    } else {
                        out.push_str(&self.lookup(m, key)?);
                    }
                    rest = &rest[a + 3 + b..];
                }
                out.push_str(rest);
            }
            _ => return Err(Failure::new(self.base + m.start, "invalid template")),
        }
        if out.chars().count() > MAX_OUTPUT_CHARS {
            return Err(Failure::new(
                self.base + m.start,
                "syntax output budget exhausted",
            ));
        }
        Ok(out)
    }

    fn match_pattern(&mut self, v: &Value, mut p: usize) -> std::result::Result<Match, Failure> {
        self.steps += 1;
        if self.steps > MAX_SYNTAX_STEPS {
            return self.error(p, "syntax matching budget exhausted");
        }
        let start = p;
        match v {
            Value::String(s) => {
                p = self.ws(p);
                if !starts(self.text, p, s) {
                    return self.error(p, format!("expected `{s}`"));
                }
                Ok(Match {
                    start: p,
                    end: p + s.chars().count(),
                    value: s.clone(),
                    ..Match::default()
                })
            }
            Value::Array(a) => {
                let mut m = Match {
                    start,
                    ..Match::default()
                };
                for c in a {
                    let n = self.match_pattern(c, p)?;
                    p = n.end;
                    m.value.push_str(&n.output("code", self.base)?);
                    for (k, v) in &n.captures {
                        if m.captures.insert(k.clone(), v.clone()).is_some() {
                            return Err(Failure::new(
                                self.base + p,
                                format!("duplicate capture `{k}`"),
                            ));
                        }
                    }
                    m.items.push(n);
                }
                m.end = p;
                Ok(m)
            }
            Value::Object(obj) => {
                if let Some(name) = obj.get("capture").and_then(Value::as_str) {
                    let of = obj.get("of").ok_or_else(|| {
                        Failure::new(self.base + p, "missing `of` in `capture` pattern")
                    })?;
                    let item = self.match_pattern(of, p)?;
                    let code = item.output("code", self.base)?;
                    return Ok(Match {
                        start: item.start,
                        end: item.end,
                        value: code,
                        captures: BTreeMap::from([(name.to_string(), item)]),
                        ..Match::default()
                    });
                }
                if let Some(name) = obj.get("ref").and_then(Value::as_str) {
                    return self.rule(name, p);
                }
                if let Some(regex) = obj.get("regex").and_then(Value::as_str) {
                    if obj.get("skip").and_then(Value::as_bool).unwrap_or(true) {
                        p = self.ws(p);
                    }
                    let Some(end) = self.grammar.lexers[regex].matches(self.text, p) else {
                        let label = obj.get("label").and_then(Value::as_str).unwrap_or(regex);
                        return self.error(p, format!("expected {label}"));
                    };
                    return Ok(Match {
                        start: p,
                        end,
                        value: self.text[p..end].iter().collect(),
                        ..Match::default()
                    });
                }
                if let Some(a) = obj.get("choice") {
                    let arr = a.as_array().ok_or_else(|| {
                        Failure::new(self.base + p, "expected array in `choice`")
                    })?;
                    for c in arr {
                        let saved_counter = self.expander.counter;
                        let saved_fresh = self.fresh.clone();
                        match self.match_pattern(c, p) {
                            Ok(m) => return Ok(m),
                            Err(e) if e.recoverable => {
                                self.expander.counter = saved_counter;
                                self.fresh = saved_fresh;
                            }
                            Err(e) => return Err(e),
                        }
                    }
                    return Err(self.farthest.clone());
                }
                if let Some(c) = obj.get("many") {
                    let mut items = Vec::new();
                    loop {
                        let saved_counter = self.expander.counter;
                        let saved_fresh = self.fresh.clone();
                        let item = match self.match_pattern(c, p) {
                            Ok(item) => item,
                            Err(e) if e.recoverable => {
                                self.expander.counter = saved_counter;
                                self.fresh = saved_fresh;
                                break;
                            }
                            Err(e) => return Err(e),
                        };
                        if item.end == p {
                            return self.error(p, "repeated syntax must consume input");
                        }
                        p = item.end;
                        items.push(item);
                    }
                    let min = obj.get("min").and_then(Value::as_u64).unwrap_or(0) as usize;
                    if items.len() < min {
                        return Err(self.farthest.clone());
                    }
                    let join = obj.get("join").and_then(Value::as_str).unwrap_or(", ");
                    let mut value = String::new();
                    for (i, item) in items.iter().enumerate() {
                        if i > 0 {
                            value.push_str(join);
                        }
                        value.push_str(&item.output("code", self.base)?);
                    }
                    return Ok(Match {
                        start,
                        end: p,
                        value,
                        items,
                        ..Match::default()
                    });
                }
                if let Some(c) = obj.get("quote") {
                    let item = self.match_pattern(c, p)?;
                    let mut s = item.output("code", self.base)?;
                    if obj.get("strip").and_then(Value::as_bool).unwrap_or(false) {
                        let total = s.chars().count();
                        s = s.chars().skip(1).take(total.saturating_sub(2)).collect();
                    }
                    if obj.get("decode").and_then(Value::as_str) == Some("html") {
                        s = decode_html(&s);
                    }
                    return Ok(Match {
                        start: item.start,
                        end: item.end,
                        value: cinch_quote_str(&s),
                        ..Match::default()
                    });
                }
                if obj.get("host").and_then(Value::as_bool).unwrap_or(false) {
                    p = self.ws(p);
                    if self.text.get(p) != Some(&'{') {
                        return self.error(p, "expected `{` opening embedded Cinch");
                    }
                    let (end, value) = self.scan_and_expand_host(p)?;
                    return Ok(Match {
                        start: p,
                        end: end + 1,
                        value,
                        ..Match::default()
                    });
                }
                Err(Failure::new(self.base + p, "unknown grammar pattern"))
            }
            _ => Err(Failure::new(self.base + p, "invalid grammar pattern")),
        }
    }

    fn scan_and_expand_host(&mut self, open_brace: usize) -> std::result::Result<(usize, String), Failure> {
        let mut stack = vec!['}'];
        let mut q = open_brace + 1;
        let mut copied_start = open_brace + 1;
        let mut out = String::new();
        while q < self.text.len() {
            if let Some(end) = skip_host_token(self.text, q, self.base)? {
                q = end;
                continue;
            }
            if let Some((alias, body_start)) = invocation(self.text, q) {
                if let Some(grammar) = self.active_aliases.get(&alias).cloned() {
                    for &ch in &self.text[copied_start..q] {
                        out.push(ch);
                    }
                    let (inner_code, island_end) = match self.expander.expand_island(
                        grammar,
                        &alias,
                        self.active_aliases,
                        &self.text[body_start..],
                        self.base + body_start,
                        self.host_depth + 1,
                    ) {
                        Ok(res) => res,
                        Err(f) => {
                            if f.position >= self.farthest.position {
                                self.farthest = f.clone();
                            }
                            return Err(f);
                        }
                    };
                    let sanitized = sanitize_single_line(&inner_code);
                    if is_declaration_expansion(&sanitized) {
                        out.push_str(&sanitized);
                    } else {
                        out.push_str("( ");
                        out.push_str(&sanitized);
                        out.push_str(" )");
                    }
                    q = body_start + island_end;
                    copied_start = q;
                    continue;
                }
            }
            match self.text[q] {
                '(' => stack.push(')'),
                '[' => stack.push(']'),
                '{' => stack.push('}'),
                c @ (')' | ']' | '}') => {
                    if stack.pop() != Some(c) {
                        return Err(Failure::syntax(
                            self.base + q,
                            "unbalanced delimiter in embedded Cinch",
                        ));
                    }
                    if stack.is_empty() {
                        for &ch in &self.text[copied_start..q] {
                            out.push(ch);
                        }
                        return Ok((q, out));
                    }
                }
                _ => {}
            }
            q += 1;
        }
        Err(Failure::syntax(
            self.base + open_brace,
            "unfinished embedded Cinch expression: expected `}`",
        ))
    }
}

struct Expander {
    file: String,
    chars: Rc<Vec<char>>,
    line_starts: Vec<usize>,
    source_labels: Vec<(usize, usize, Option<String>)>,
    grammar_cache: HashMap<PathBuf, Rc<Grammar>>,
    identifiers: BTreeSet<String>,
    counter: usize,
    module_expansions: usize,
}

impl Expander {
    fn new(src: &str, file: &str) -> Self {
        let chars: Vec<char> = src.chars().collect();
        let line_starts = compute_line_starts(&chars);
        let identifiers = collect_identifiers(&chars);
        Self {
            file: file.to_string(),
            chars: Rc::new(chars),
            line_starts,
            source_labels: Vec::new(),
            grammar_cache: HashMap::new(),
            identifiers,
            counter: 0,
            module_expansions: 0,
        }
    }

    fn fresh(&mut self, label: &str) -> String {
        loop {
            self.counter += 1;
            let candidate = format!("__syntax_{}_{label}", self.counter);
            if !self.identifiers.contains(&candidate) {
                return candidate;
            }
        }
    }

    fn line_col(&self, pos: usize) -> (usize, usize) {
        let idx = self
            .line_starts
            .partition_point(|&start| start <= pos)
            .saturating_sub(1);
        let line = idx + 1;
        let col = pos.saturating_sub(self.line_starts[idx]) + 1;
        (line, col)
    }

    fn make_error(&self, pos: usize, msg: impl std::fmt::Display) -> Error {
        let clamped = pos.min(self.chars.len());
        let (line, col) = self.line_col(clamped);
        if let Some((_, start_line, Some(label))) = self
            .source_labels
            .iter()
            .rev()
            .find(|(start_pos, _, _)| *start_pos <= clamped)
        {
            if !label.is_empty() && line > *start_line {
                let local_line = line - *start_line;
                return Error::plain(format!(
                    "{}: {line}:{col}: {msg} (in {label}:{local_line}:{col})",
                    self.file
                ));
            }
        }
        Error::plain(format!("{}: {line}:{col}: {msg}", self.file))
    }

    fn current_label(&self) -> Option<&str> {
        self.source_labels
            .last()
            .and_then(|(_, _, lbl)| lbl.as_deref())
    }

    fn expand_island(
        &mut self,
        grammar: Rc<Grammar>,
        alias: &str,
        active_aliases: &BTreeMap<String, Rc<Grammar>>,
        text: &[char],
        base: usize,
        host_depth: usize,
    ) -> std::result::Result<(String, usize), Failure> {
        if host_depth > MAX_HOST_DEPTH {
            return Err(Failure::new(
                base,
                format!("{alias}: syntax nesting budget exhausted"),
            ));
        }
        self.module_expansions += 1;
        if self.module_expansions > MAX_EXPANSIONS_PER_MODULE {
            return Err(Failure::new(
                base,
                format!("{alias}: syntax expansion budget exhausted"),
            ));
        }
        let entry = grammar.entry.clone();
        let mut parser = IslandParser::new(self, active_aliases, grammar, text, base, host_depth);
        let m = parser
            .rule(&entry, 0)
            .map_err(|e| e.with_alias(alias))?;
        let code = m
            .output("code", base)
            .map_err(|e| e.with_alias(alias))?;
        Ok((code, m.end))
    }

    fn load_grammar(&mut self, rel: &str, pos: usize) -> Result<Rc<Grammar>> {
        let resolved = resolve_syntax_path(&self.file, self.current_label(), rel)
            .map_err(|msg| self.make_error(pos, msg))?;
        let canonical = fs::canonicalize(&resolved).unwrap_or(resolved);
        if let Some(cached) = self.grammar_cache.get(&canonical) {
            return Ok(Rc::clone(cached));
        }
        let grammar = Rc::new(
            Grammar::load(&canonical).map_err(|msg| self.make_error(pos, msg))?,
        );
        self.grammar_cache.insert(canonical, Rc::clone(&grammar));
        Ok(grammar)
    }

    fn expand(mut self) -> Result<String> {
        let len = self.chars.len();
        let mut active_aliases: BTreeMap<String, Rc<Grammar>> = BTreeMap::new();
        let mut module_no_macros = false;
        let mut pending_module_no_macros = false;
        let mut prev_word: Option<String> = None;

        let mut out = String::with_capacity(len);
        let mut copied_start = 0usize;
        let mut p = 0usize;

        while p < len {
            let at_col1 = p == 0 || self.chars[p - 1] == '\n';

            // 1. Column-1 `-- source: <escaped-label>` bundle markers and `--` line comments.
            if starts(&self.chars, p, "--") {
                if at_col1 && starts(&self.chars, p, "-- source: ") {
                    let label_start = p + "-- source: ".len();
                    let mut end = label_start;
                    while end < len && self.chars[end] != '\n' {
                        end += 1;
                    }
                    let trim_end = if end > label_start && self.chars[end - 1] == '\r' {
                        end - 1
                    } else {
                        end
                    };
                    let raw_label: String = self.chars[label_start..trim_end].iter().collect();
                    let unescaped = unescape_source_label(&raw_label);
                    let (line, _) = self.line_col(p);
                    let label = if unescaped.is_empty() {
                        None
                    } else {
                        Some(unescaped)
                    };
                    self.source_labels.push((p, line, label));
                    active_aliases.clear();
                    module_no_macros = false;
                    pending_module_no_macros = false;
                    self.module_expansions = 0;
                    prev_word = None;
                    p = end;
                    continue;
                }
                while p < len && self.chars[p] != '\n' {
                    p += 1;
                }
                continue;
            }

            // 2. `{- ... -}` nested block comments.
            if starts(&self.chars, p, "{-") {
                let start = p;
                let mut depth = 1usize;
                p += 2;
                while p < len && depth > 0 {
                    if starts(&self.chars, p, "{-") {
                        depth += 1;
                        p += 2;
                    } else if starts(&self.chars, p, "-}") {
                        depth -= 1;
                        p += 2;
                    } else {
                        p += 1;
                    }
                }
                if depth != 0 {
                    return Err(self.make_error(start, "unterminated block comment"));
                }
                continue;
            }

            // 3. String literals `"..."` (skip without altering contents; multiline strings
            // stay inert so `import syntax` inside a string cannot activate).
            if self.chars[p] == '"' {
                let start = p;
                p += 1;
                let mut closed = false;
                while p < len {
                    if self.chars[p] == '\\' {
                        if p + 1 >= len {
                            break;
                        }
                        p += 2;
                    } else if self.chars[p] == '"' {
                        p += 1;
                        closed = true;
                        break;
                    } else {
                        p += 1;
                    }
                }
                if !closed {
                    return Err(self.make_error(start, "unterminated string literal"));
                }
                prev_word = None;
                continue;
            }

            // 4. Character literals `'c'` vs tick symbols `'name` / `''T`.
            if self.chars[p] == '\'' {
                if let Some(end) = skip_char_literal_end(&self.chars, p) {
                    p = end;
                    prev_word = None;
                    continue;
                }
                p += 1;
                if self.chars.get(p) == Some(&'\'') {
                    p += 1;
                }
                if self.chars.get(p).is_some_and(|c| c.is_ascii_alphabetic() || *c == '_') {
                    let (_, end) = scan_cinch_word(&self.chars, p);
                    p = end;
                }
                prev_word = None;
                continue;
            }

            // 5. `#[...]` attributes (track `#[no-macros]` at module header or inside module).
            if starts(&self.chars, p, "#[") {
                if let Some((attr_name, attr_end)) = scan_attribute(&self.chars, p) {
                    if attr_name == "no-macros" {
                        if peek_next_is_module_decl(&self.chars, attr_end) {
                            pending_module_no_macros = true;
                        } else {
                            module_no_macros = true;
                        }
                    }
                    p = attr_end;
                    prev_word = None;
                    continue;
                }
            }

            // 6. Line-start `import syntax "<path>" as <alias>`.
            if at_col1 {
                let mut q = p;
                while q < len && matches!(self.chars[q], ' ' | '\t') {
                    q += 1;
                }
                if is_import_syntax_line(&self.chars, q) {
                    if module_no_macros {
                        return Err(self.make_error(
                            q,
                            "`import syntax` is refused inside a module with `#[no-macros]`",
                        ));
                    }
                    let (rel_path, alias, line_end) = self
                        .parse_import_syntax_line(q)
                        .map_err(|(err_pos, msg)| self.make_error(err_pos, msg))?;
                    if active_aliases.contains_key(&alias) {
                        return Err(self.make_error(
                            q,
                            format!("duplicate syntax alias `{alias}` in module"),
                        ));
                    }
                    let grammar = self.load_grammar(&rel_path, q)?;
                    active_aliases.insert(alias.clone(), grammar);
                    for &ch in &self.chars[copied_start..q] {
                        out.push(ch);
                    }
                    out.push_str("-- syntax import ");
                    out.push_str(&alias);
                    copied_start = line_end;
                    p = line_end;
                    prev_word = None;
                    continue;
                }
            }

            // 7. `<alias>!{...}` island invocation or `module <Name> where` header.
            if let Some((alias, body_start)) = invocation(&self.chars, p) {
                if let Some(grammar) = active_aliases.get(&alias).cloned() {
                    if module_no_macros {
                        return Err(self.make_error(
                            p,
                            format!(
                                "syntax island `{alias}!{{...}}` is refused inside a module with `#[no-macros]`"
                            ),
                        ));
                    }
                    let chars = Rc::clone(&self.chars);
                    let (code, end_rel) = self
                        .expand_island(
                            grammar,
                            &alias,
                            &active_aliases,
                            &chars[body_start..],
                            body_start,
                            0,
                        )
                        .map_err(|f| self.make_error(f.position, f.message))?;
                    let island_end = body_start + end_rel;
                    let n_newlines = self.chars[body_start - 1..island_end]
                        .iter()
                        .filter(|&&c| c == '\n')
                        .count();
                    let sanitized = sanitize_single_line(&code);
                    for &ch in &self.chars[copied_start..p] {
                        out.push(ch);
                    }
                    if is_declaration_expansion(&sanitized) {
                        out.push_str(&sanitized);
                        for _ in 0..n_newlines {
                            out.push('\n');
                        }
                    } else {
                        out.push_str("( ");
                        out.push_str(&sanitized);
                        for _ in 0..n_newlines {
                            out.push('\n');
                        }
                        out.push_str(" )");
                    }
                    copied_start = island_end;
                    p = island_end;
                    prev_word = None;
                    continue;
                }
            }

            let c = self.chars[p];
            if c.is_ascii_alphabetic() || c == '_' {
                let prev_char = p.checked_sub(1).and_then(|idx| self.chars.get(idx)).copied();
                let is_word_start = prev_char.map_or(true, |ch| !is_cinch_ident_char(ch) && ch != '.');
                let (word, word_end) = scan_cinch_word(&self.chars, p);
                if is_word_start
                    && word == "module"
                    && prev_word.as_deref() != Some("export")
                    && followed_by_conpath_and_where(&self.chars, word_end)
                {
                    active_aliases.clear();
                    module_no_macros = pending_module_no_macros;
                    pending_module_no_macros = false;
                    self.module_expansions = 0;
                }
                prev_word = Some(word);
                p = word_end;
                continue;
            }

            if !c.is_whitespace() {
                prev_word = None;
            }
            p += 1;
        }

        for &ch in &self.chars[copied_start..] {
            out.push(ch);
        }
        Ok(out)
    }

    fn parse_import_syntax_line(
        &self,
        start: usize,
    ) -> std::result::Result<(String, String, usize), (usize, String)> {
        let mut p = start + "import".len();
        while p < self.chars.len() && matches!(self.chars[p], ' ' | '\t') {
            p += 1;
        }
        if !starts(&self.chars, p, "syntax") {
            return Err((start, "expected `syntax` after `import`".to_string()));
        }
        p += "syntax".len();
        while p < self.chars.len() && matches!(self.chars[p], ' ' | '\t') {
            p += 1;
        }
        if self.chars.get(p) != Some(&'"') {
            return Err((
                p,
                "expected quoted `.syntax.json` path in `import syntax \"<path>\" as <alias>`"
                    .to_string(),
            ));
        }
        p += 1;
        let mut rel = String::new();
        let mut closed = false;
        while p < self.chars.len() {
            let c = self.chars[p];
            if c == '\n' || c == '\r' {
                break;
            }
            if c == '"' {
                p += 1;
                closed = true;
                break;
            }
            if c == '\\' {
                p += 1;
                let Some(esc) = self.chars.get(p).copied() else {
                    break;
                };
                p += 1;
                match esc {
                    '\\' => rel.push('\\'),
                    '"' => rel.push('"'),
                    'n' => rel.push('\n'),
                    'r' => rel.push('\r'),
                    't' => rel.push('\t'),
                    other => {
                        rel.push('\\');
                        rel.push(other);
                    }
                }
            } else {
                rel.push(c);
                p += 1;
            }
        }
        if !closed {
            return Err((start, "unterminated path string in `import syntax`".to_string()));
        }
        if rel.is_empty() {
            return Err((start, "empty path in `import syntax`".to_string()));
        }
        let ws_start = p;
        while p < self.chars.len() && matches!(self.chars[p], ' ' | '\t') {
            p += 1;
        }
        if p == ws_start || !starts(&self.chars, p, "as") {
            return Err((
                p,
                "expected `as <alias>` in `import syntax \"<path>\" as <alias>`".to_string(),
            ));
        }
        p += "as".len();
        let after_as = p;
        while p < self.chars.len() && matches!(self.chars[p], ' ' | '\t') {
            p += 1;
        }
        if p == after_as {
            return Err((
                p,
                "expected `<alias>` after `as` in `import syntax`".to_string(),
            ));
        }
        let Some((alias, alias_end)) = scan_syntax_alias(&self.chars, p) else {
            return Err((
                p,
                "invalid syntax alias: expected lowercase identifier".to_string(),
            ));
        };
        p = alias_end;
        while p < self.chars.len() && matches!(self.chars[p], ' ' | '\t') {
            p += 1;
        }
        if p < self.chars.len() && !matches!(self.chars[p], '\n' | '\r') {
            if starts(&self.chars, p, "--") {
                while p < self.chars.len() && !matches!(self.chars[p], '\n' | '\r') {
                    p += 1;
                }
            } else {
                return Err((
                    p,
                    "unexpected trailing tokens on `import syntax` line".to_string(),
                ));
            }
        }
        Ok((rel, alias, p))
    }
}

fn starts(t: &[char], p: usize, s: &str) -> bool {
    let Some(rest) = t.get(p..) else {
        return false;
    };
    let mut i = 0;
    for ch in s.chars() {
        if rest.get(i) != Some(&ch) {
            return false;
        }
        i += 1;
    }
    true
}

fn compute_line_starts(chars: &[char]) -> Vec<usize> {
    let mut starts = vec![0usize];
    for (i, &c) in chars.iter().enumerate() {
        if c == '\n' {
            starts.push(i + 1);
        }
    }
    starts
}

fn collect_identifiers(chars: &[char]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i].is_ascii_alphabetic() || chars[i] == '_' {
            let start = i;
            i += 1;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_' || chars[i] == '-') {
                i += 1;
            }
            out.insert(chars[start..i].iter().collect());
        } else {
            i += 1;
        }
    }
    out
}

fn is_cinch_ident_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '\'' | '!' | '?')
}

fn is_cinch_dash_glue(c: char) -> bool {
    c.is_ascii_alphabetic() || matches!(c, '_' | '\'' | '!' | '?')
}

fn is_cinch_symbol_char(c: char) -> bool {
    matches!(
        c,
        '!' | '#' | '%' | '&' | '*' | '+' | '/' | '<' | '=' | '>' | '?' | '@' | '^' | '|' | '~' | ':' | '-'
    )
}

fn scan_cinch_word(t: &[char], start: usize) -> (String, usize) {
    let mut w = String::new();
    let mut p = start;
    while p < t.len() {
        let c = t[p];
        if is_cinch_ident_char(c) {
            if !w.is_empty() && c == '!' && matches!(t.get(p + 1), Some('(') | Some('[') | Some('{')) {
                break;
            }
            w.push(c);
            p += 1;
        } else if c == '-' && t.get(p + 1).is_some_and(|n| is_cinch_dash_glue(*n)) {
            w.push('-');
            p += 1;
        } else {
            break;
        }
    }
    (w, p)
}

fn scan_syntax_alias(t: &[char], p: usize) -> Option<(String, usize)> {
    if !t.get(p).is_some_and(|c| c.is_ascii_lowercase()) {
        return None;
    }
    let mut q = p + 1;
    while t.get(q).is_some_and(|c| c.is_alphanumeric() || *c == '_' || *c == '-') {
        q += 1;
    }
    let s: String = t[p..q].iter().collect();
    if s.ends_with('-') {
        return None;
    }
    Some((s, q))
}

fn invocation(t: &[char], p: usize) -> Option<(String, usize)> {
    if p > 0 {
        let prev = t[p - 1];
        if prev.is_alphanumeric() || matches!(prev, '_' | '.' | '\'' | '-') {
            return None;
        }
    }
    if !t.get(p).is_some_and(|c| c.is_ascii_lowercase()) {
        return None;
    }
    let mut q = p + 1;
    while t.get(q).is_some_and(|c| c.is_alphanumeric() || *c == '_' || *c == '-') {
        q += 1;
    }
    if starts(t, q, "!{") {
        let alias: String = t[p..q].iter().collect();
        Some((alias, q + 2))
    } else {
        None
    }
}

fn is_import_syntax_line(t: &[char], p: usize) -> bool {
    if !starts(t, p, "import") {
        return false;
    }
    let mut q = p + "import".len();
    if !t.get(q).is_some_and(|c| matches!(c, ' ' | '\t')) {
        return false;
    }
    while t.get(q).is_some_and(|c| matches!(c, ' ' | '\t')) {
        q += 1;
    }
    if !starts(t, q, "syntax") {
        return false;
    }
    let after = q + "syntax".len();
    t.get(after).is_some_and(|c| matches!(c, ' ' | '\t' | '"'))
}

fn skip_char_literal_end(t: &[char], p: usize) -> Option<usize> {
    if t.get(p) != Some(&'\'') {
        return None;
    }
    let mut q = p + 1;
    if t.get(q) == Some(&'\\') {
        q += 1;
        if t.get(q) == Some(&'u') && t.get(q + 1) == Some(&'{') {
            q += 2;
            let a = q;
            while t.get(q).is_some_and(|c| c.is_ascii_hexdigit()) {
                q += 1;
            }
            if q == a || t.get(q) != Some(&'}') {
                return None;
            }
            q += 1;
        } else if q < t.len() && !matches!(t[q], '\n' | '\r') {
            q += 1;
        } else {
            return None;
        }
    } else if t.get(q).is_some_and(|c| !matches!(c, '\'' | '\\' | '\n' | '\r')) {
        q += 1;
    } else {
        return None;
    }
    (t.get(q) == Some(&'\'')).then_some(q + 1)
}

fn skip_host_token(
    t: &[char],
    p: usize,
    base: usize,
) -> std::result::Result<Option<usize>, Failure> {
    if starts(t, p, "--") {
        return Ok(Some(
            t[p..]
                .iter()
                .position(|c| *c == '\n')
                .map(|n| p + n)
                .unwrap_or(t.len()),
        ));
    }
    if starts(t, p, "{-") {
        let (mut n, mut q) = (1usize, p + 2);
        while q < t.len() && n > 0 {
            if starts(t, q, "{-") {
                n += 1;
                q += 2;
            } else if starts(t, q, "-}") {
                n -= 1;
                q += 2;
            } else {
                q += 1;
            }
        }
        return if n == 0 {
            Ok(Some(q))
        } else {
            Err(Failure::syntax(
                base + p,
                "unterminated Cinch block comment",
            ))
        };
    }
    if t.get(p) == Some(&'"') {
        let mut q = p + 1;
        while q < t.len() {
            if t[q] == '\\' {
                if q + 1 >= t.len() {
                    return Err(Failure::new(base + p, "unterminated Cinch string"));
                }
                q += 2;
            } else if t[q] == '"' {
                return Ok(Some(q + 1));
            } else {
                q += 1;
            }
        }
        return Err(Failure::new(base + p, "unterminated Cinch string"));
    }
    if let Some(end) = skip_char_literal_end(t, p) {
        return Ok(Some(end));
    }
    Ok(None)
}

fn scan_attribute(t: &[char], p: usize) -> Option<(String, usize)> {
    if !starts(t, p, "#[") {
        return None;
    }
    let mut q = p + 2;
    while t.get(q).is_some_and(|c| matches!(c, ' ' | '\t')) {
        q += 1;
    }
    let name_start = q;
    while t
        .get(q)
        .is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '\'' | '.' | '-'))
    {
        q += 1;
    }
    let name: String = t[name_start..q].iter().collect();
    if name.is_empty() {
        return None;
    }
    let mut bracket_depth = 1usize;
    while q < t.len() {
        match t[q] {
            '"' => {
                q += 1;
                while q < t.len() {
                    if t[q] == '\\' {
                        q = (q + 2).min(t.len());
                    } else if t[q] == '"' {
                        q += 1;
                        break;
                    } else {
                        q += 1;
                    }
                }
            }
            '[' => {
                bracket_depth += 1;
                q += 1;
            }
            ']' => {
                bracket_depth -= 1;
                if bracket_depth == 0 {
                    return Some((name, q + 1));
                }
                q += 1;
            }
            _ => q += 1,
        }
    }
    None
}

fn skip_ws_and_comments(t: &[char], mut p: usize) -> usize {
    while p < t.len() {
        if t[p].is_whitespace() {
            p += 1;
        } else if starts(t, p, "--") {
            while p < t.len() && t[p] != '\n' {
                p += 1;
            }
        } else if starts(t, p, "{-") {
            let mut depth = 1usize;
            p += 2;
            while p < t.len() && depth > 0 {
                if starts(t, p, "{-") {
                    depth += 1;
                    p += 2;
                } else if starts(t, p, "-}") {
                    depth -= 1;
                    p += 2;
                } else {
                    p += 1;
                }
            }
        } else {
            break;
        }
    }
    p
}

fn peek_next_is_module_decl(t: &[char], mut p: usize) -> bool {
    loop {
        p = skip_ws_and_comments(t, p);
        if let Some((_, end)) = scan_attribute(t, p) {
            p = end;
            continue;
        }
        break;
    }
    if !t.get(p).is_some_and(|c| c.is_ascii_alphabetic() || *c == '_') {
        return false;
    }
    let (word, end) = scan_cinch_word(t, p);
    word == "module" && followed_by_conpath_and_where(t, end)
}

fn followed_by_conpath_and_where(t: &[char], mut p: usize) -> bool {
    loop {
        p = skip_ws_and_comments(t, p);
        if !t.get(p).is_some_and(|c| c.is_ascii_uppercase()) {
            return false;
        }
        let (_, end) = scan_cinch_word(t, p);
        p = skip_ws_and_comments(t, end);
        if t.get(p) == Some(&'.') {
            p += 1;
            continue;
        }
        break;
    }
    if t.get(p) == Some(&'(') {
        let mut depth = 1usize;
        p += 1;
        while p < t.len() && depth > 0 {
            if let Ok(Some(end)) = skip_host_token(t, p, 0) {
                p = end;
                continue;
            }
            match t[p] {
                '(' => depth += 1,
                ')' => depth -= 1,
                _ => {}
            }
            p += 1;
        }
        if depth != 0 {
            return false;
        }
        p = skip_ws_and_comments(t, p);
    }
    if !t.get(p).is_some_and(|c| c.is_ascii_alphabetic() || *c == '_') {
        return false;
    }
    let (word, _) = scan_cinch_word(t, p);
    word == "where"
}

fn unescape_source_label(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.peek().copied() {
            Some('\\') => {
                chars.next();
                out.push('\\');
            }
            Some('n') => {
                chars.next();
                out.push('\n');
            }
            Some('r') => {
                chars.next();
                out.push('\r');
            }
            Some('t') => {
                chars.next();
                out.push('\t');
            }
            Some('\'') => {
                chars.next();
                out.push('\'');
            }
            Some('"') => {
                chars.next();
                out.push('"');
            }
            Some('x') => {
                chars.next();
                let mut hex = String::new();
                for _ in 0..2 {
                    if let Some(&h) = chars.peek() {
                        if h.is_ascii_hexdigit() {
                            hex.push(h);
                            chars.next();
                        } else {
                            break;
                        }
                    }
                }
                if hex.len() == 2 {
                    if let Ok(v) = u8::from_str_radix(&hex, 16) {
                        out.push(v as char);
                        continue;
                    }
                }
                out.push_str("\\x");
                out.push_str(&hex);
            }
            Some('u') => {
                chars.next();
                if chars.peek() == Some(&'{') {
                    chars.next();
                    let mut hex = String::new();
                    while let Some(&h) = chars.peek() {
                        if h == '}' {
                            break;
                        }
                        if h.is_ascii_hexdigit() && hex.len() < 6 {
                            hex.push(h);
                            chars.next();
                        } else {
                            break;
                        }
                    }
                    if chars.peek() == Some(&'}') && !hex.is_empty() {
                        if let Some(ch) = u32::from_str_radix(&hex, 16)
                            .ok()
                            .and_then(char::from_u32)
                        {
                            chars.next();
                            out.push(ch);
                            continue;
                        }
                    }
                    out.push_str("\\u{");
                    out.push_str(&hex);
                } else {
                    out.push_str("\\u");
                }
            }
            _ => out.push('\\'),
        }
    }
    out
}

fn resolve_syntax_path(
    file: &str,
    current_label: Option<&str>,
    rel: &str,
) -> std::result::Result<PathBuf, String> {
    let rel_path = Path::new(rel);
    if rel_path.is_absolute() {
        if rel_path.is_file() {
            return Ok(rel_path.to_path_buf());
        }
        return Err(format!("syntax file not found: `{rel}`"));
    }

    let label_parent = current_label
        .and_then(|l| Path::new(l).parent())
        .filter(|p| !p.as_os_str().is_empty());

    let mut candidates = Vec::new();
    let file_parent = Path::new(file).parent();

    let mut push_ancestors = |base: &Path| {
        for anc in base.ancestors() {
            if let Some(lp) = label_parent {
                candidates.push(anc.join(lp).join(rel_path));
            }
            candidates.push(anc.join(rel_path));
        }
    };

    if let Some(fp) = file_parent {
        push_ancestors(fp);
        if !fp.is_absolute() {
            if let Ok(cwd) = std::env::current_dir() {
                let abs_fp = if fp.as_os_str().is_empty() {
                    cwd
                } else {
                    cwd.join(fp)
                };
                push_ancestors(&abs_fp);
            }
        }
    }

    if let Some(lp) = label_parent {
        candidates.push(lp.join(rel_path));
    }
    candidates.push(rel_path.to_path_buf());

    for cand in candidates {
        if cand.is_file() {
            return Ok(cand);
        }
    }

    Err(format!("syntax file not found: `{rel}`"))
}

fn cinch_quote_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c == '\x7f' => {
                out.push_str(&format!("\\u{{{:x}}}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn sanitize_single_line(s: &str) -> String {
    if !s.contains('\n') && !s.contains('\r') && !s.contains("--") {
        return s.to_owned();
    }
    let cs: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0usize;
    let mut block_depth = 0usize;
    while i < cs.len() {
        if block_depth > 0 {
            if starts(&cs, i, "{-") {
                block_depth += 1;
                out.push_str("{-");
                i += 2;
            } else if starts(&cs, i, "-}") {
                block_depth -= 1;
                out.push_str("-}");
                i += 2;
            } else if matches!(cs[i], '\n' | '\r') {
                if cs[i] == '\r' && cs.get(i + 1) == Some(&'\n') {
                    i += 2;
                } else {
                    i += 1;
                }
                out.push(' ');
            } else {
                out.push(cs[i]);
                i += 1;
            }
            continue;
        }
        if starts(&cs, i, "{-") {
            block_depth += 1;
            out.push_str("{-");
            i += 2;
            continue;
        }
        if starts(&cs, i, "--") && !(i > 0 && is_cinch_symbol_char(cs[i - 1])) {
            while i < cs.len() && cs[i] != '\n' && cs[i] != '\r' {
                i += 1;
            }
            if i < cs.len() {
                if cs[i] == '\r' && cs.get(i + 1) == Some(&'\n') {
                    i += 2;
                } else {
                    i += 1;
                }
            }
            out.push(' ');
            continue;
        }
        if cs[i] == '"' {
            out.push('"');
            i += 1;
            while i < cs.len() {
                if cs[i] == '\\' {
                    out.push('\\');
                    i += 1;
                    if i < cs.len() {
                        out.push(cs[i]);
                        i += 1;
                    }
                } else if cs[i] == '"' {
                    out.push('"');
                    i += 1;
                    break;
                } else if matches!(cs[i], '\n' | '\r') {
                    if cs[i] == '\r' && cs.get(i + 1) == Some(&'\n') {
                        i += 2;
                    } else {
                        i += 1;
                    }
                    out.push_str("\\n");
                } else {
                    out.push(cs[i]);
                    i += 1;
                }
            }
            continue;
        }
        if cs[i] == '\'' && (i == 0 || !is_cinch_ident_char(cs[i - 1])) {
            if let Some(end) = skip_char_literal_end(&cs, i) {
                for &ch in &cs[i..end] {
                    out.push(ch);
                }
                i = end;
                continue;
            }
        }
        if matches!(cs[i], '\n' | '\r') {
            if cs[i] == '\r' && cs.get(i + 1) == Some(&'\n') {
                i += 2;
            } else {
                i += 1;
            }
            out.push(' ');
            continue;
        }
        out.push(cs[i]);
        i += 1;
    }
    out
}

fn is_declaration_expansion(s: &str) -> bool {
    let cs: Vec<char> = s.chars().collect();
    let start = skip_ws_and_comments(&cs, 0);
    if start >= cs.len() {
        return true;
    }
    if starts(&cs, start, "#[") {
        return true;
    }
    if cs[start].is_ascii_alphabetic() || cs[start] == '_' {
        let (first_word, after_first) = scan_cinch_word(&cs, start);
        if matches!(
            first_word.as_str(),
            "export"
                | "import"
                | "data"
                | "record"
                | "codata"
                | "signature"
                | "instance"
                | "implicit"
                | "effect"
                | "foreign"
                | "infix"
                | "infixl"
                | "infixr"
                | "generate"
                | "opaque"
                | "type"
                | "rewrite"
                | "target"
                | "prim"
                | "upgrade"
                | "contract"
        ) {
            return true;
        }
        if first_word == "unsafe" {
            let next = skip_ws_and_comments(&cs, after_first);
            if cs.get(next).is_some_and(|c| c.is_ascii_alphabetic() || *c == '_') {
                let (w2, _) = scan_cinch_word(&cs, next);
                if w2 == "prim" {
                    return true;
                }
            }
        }
        if matches!(first_word.as_str(), "machine" | "refines") {
            let next = skip_ws_and_comments(&cs, after_first);
            if cs.get(next).is_some_and(|c| c.is_ascii_uppercase()) {
                return true;
            }
        }
    }

    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    let mut brace_depth = 0usize;
    let mut let_depth = 0usize;
    let mut i = start;
    while i < cs.len() {
        if let Ok(Some(end)) = skip_host_token(&cs, i, 0) {
            i = end;
            continue;
        }
        match cs[i] {
            '(' => paren_depth += 1,
            ')' => paren_depth = paren_depth.saturating_sub(1),
            '[' => bracket_depth += 1,
            ']' => bracket_depth = bracket_depth.saturating_sub(1),
            '{' => brace_depth += 1,
            '}' => brace_depth = brace_depth.saturating_sub(1),
            ';' if paren_depth == 0 && bracket_depth == 0 && brace_depth == 0 && let_depth == 0 => {
                return true
            }
            '=' if paren_depth == 0 && bracket_depth == 0 && brace_depth == 0 && let_depth == 0 => {
                let prev_sym = i
                    .checked_sub(1)
                    .and_then(|idx| cs.get(idx))
                    .is_some_and(|c| is_cinch_symbol_char(*c));
                let next_sym = cs
                    .get(i + 1)
                    .is_some_and(|c| is_cinch_symbol_char(*c));
                if !prev_sym && !next_sym {
                    return true;
                }
            }
            '\'' => {
                i += 1;
                if cs.get(i) == Some(&'\'') {
                    i += 1;
                }
                if cs.get(i).is_some_and(|c| c.is_ascii_alphabetic() || *c == '_') {
                    let (_, end) = scan_cinch_word(&cs, i);
                    i = end;
                }
                continue;
            }
            c if (c.is_ascii_alphabetic() || c == '_')
                && i.checked_sub(1)
                    .and_then(|idx| cs.get(idx))
                    .map_or(true, |ch| !is_cinch_ident_char(*ch) && *ch != '.') =>
            {
                let (w, end) = scan_cinch_word(&cs, i);
                if paren_depth == 0 && bracket_depth == 0 && brace_depth == 0 {
                    if w == "let" || w == "letrec" {
                        let_depth += 1;
                    } else if w == "in" {
                        let_depth = let_depth.saturating_sub(1);
                    }
                }
                i = end;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    false
}

fn decode_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(a) = rest.find('&') {
        out.push_str(&rest[..a]);
        rest = &rest[a..];
        if rest.starts_with("&#") {
            let hex = rest
                .as_bytes()
                .get(2)
                .is_some_and(|c| matches!(c, b'x' | b'X'));
            let start = if hex { 3 } else { 2 };
            let end = start
                + rest[start..]
                    .bytes()
                    .take_while(|c| {
                        if hex {
                            c.is_ascii_hexdigit()
                        } else {
                            c.is_ascii_digit()
                        }
                    })
                    .count();
            if end > start {
                let n = u32::from_str_radix(&rest[start..end], if hex { 16 } else { 10 })
                    .unwrap_or(u32::MAX);
                // HTML5 legacy numeric character-reference Windows-1252 replacements.
                let replacements: [u32; 32] = [
                    0x20ac, 0x81, 0x201a, 0x192, 0x201e, 0x2026, 0x2020, 0x2021, 0x2c6, 0x2030,
                    0x160, 0x2039, 0x152, 0x8d, 0x17d, 0x8f, 0x90, 0x2018, 0x2019, 0x201c, 0x201d,
                    0x2022, 0x2013, 0x2014, 0x2dc, 0x2122, 0x161, 0x203a, 0x153, 0x9d, 0x17e,
                    0x178,
                ];
                let n = if (0x80..=0x9f).contains(&n) {
                    replacements[(n - 0x80) as usize]
                } else {
                    n
                };
                if n == 0 || n > 0x10ffff || (0xd800..=0xdfff).contains(&n) {
                    out.push('\u{fffd}');
                } else if !matches!(n, 1..=8 | 11 | 14..=31 | 127)
                    && !(0xfdd0..=0xfdef).contains(&n)
                    && n & 0xffff != 0xfffe
                    && n & 0xffff != 0xffff
                {
                    if let Some(ch) = char::from_u32(n) {
                        out.push(ch);
                    }
                }
                rest = &rest[end + usize::from(rest.as_bytes().get(end) == Some(&b';'))..];
                continue;
            }
        }
        let end = 1
            + rest[1..]
                .bytes()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == b';')
                .take(32)
                .count();
        let mut found = false;
        for n in (2..=end).rev() {
            if let Some(value) = HTML_ENTITIES.get(&rest[..n]) {
                out.push_str(value);
                rest = &rest[n..];
                found = true;
                break;
            }
        }
        if !found {
            out.push('&');
            rest = &rest[1..];
        }
    }
    out.push_str(rest);
    out
}
