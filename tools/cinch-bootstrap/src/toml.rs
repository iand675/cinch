//! Pure-std TOML 1.0/1.1 parser returning `crate::json::Json`.
//!
//! Designed for package manifests (`package.toml`, `packages.toml`, `cinch-base.toml`)
//! with zero external crate dependencies.
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::path::Path;

use crate::json::Json;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TomlError(pub String);

impl fmt::Display for TomlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for TomlError {}

pub fn parse(input: &str) -> Result<Json, TomlError> {
    let input = input.strip_prefix('\u{feff}').unwrap_or(input);
    let mut parser = Parser::new(input);
    parser.parse_document()
}

pub fn read_file(path: &Path) -> Result<Json, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    parse(&text).map_err(|e| format!("parse {}: {e}", path.display()))
}

struct Parser<'a> {
    bytes: &'a [u8],
    src: &'a str,
    pos: usize,
    line: usize,
    root: BTreeMap<String, Json>,
    /// Tables explicitly opened via `[a.b]` headers (cannot be reopened).
    explicit_tables: BTreeSet<Vec<String>>,
    /// Tables defined inline or via dotted key-value assignments (cannot be extended by `[a.b]`).
    closed_tables: BTreeSet<Vec<String>>,
    /// Arrays defined via `[[a.b]]` headers (distinct from static `a = [...]` arrays).
    aot_paths: BTreeSet<Vec<String>>,
}

enum Target {
    Root,
    Path(Vec<String>),
}

impl<'a> Parser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            bytes: src.as_bytes(),
            src,
            pos: 0,
            line: 1,
            root: BTreeMap::new(),
            explicit_tables: BTreeSet::new(),
            closed_tables: BTreeSet::new(),
            aot_paths: BTreeSet::new(),
        }
    }

    fn err<T>(&self, msg: impl Into<String>) -> Result<T, TomlError> {
        Err(TomlError(format!("line {}: {}", self.line, msg.into())))
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<u8> {
        self.bytes.get(self.pos + offset).copied()
    }

    fn bump(&mut self) -> Option<u8> {
        let b = self.peek()?;
        self.pos += 1;
        if b == b'\n' {
            self.line += 1;
        }
        Some(b)
    }

    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t')) {
            self.pos += 1;
        }
    }

    fn skip_ws_and_comments_multiline(&mut self) -> Result<(), TomlError> {
        loop {
            while matches!(self.peek(), Some(b' ' | b'\t' | b'\r' | b'\n')) {
                self.bump();
            }
            if self.peek() == Some(b'#') {
                self.skip_comment()?;
            } else {
                return Ok(());
            }
        }
    }

    fn skip_comment(&mut self) -> Result<(), TomlError> {
        while let Some(b) = self.peek() {
            if b == b'\n' {
                break;
            }
            if b == b'\r' {
                if self.peek_at(1) == Some(b'\n') {
                    break;
                }
                return self.err("bare CR in comment");
            }
            if (b < 0x20 && b != b'\t') || b == 0x7f {
                return self.err("control character in comment");
            }
            self.pos += 1;
        }
        Ok(())
    }

    fn expect_line_end(&mut self) -> Result<(), TomlError> {
        self.skip_ws();
        if self.peek() == Some(b'#') {
            self.skip_comment()?;
        }
        match self.peek() {
            None => Ok(()),
            Some(b'\n') => {
                self.bump();
                Ok(())
            }
            Some(b'\r') if self.peek_at(1) == Some(b'\n') => {
                self.pos += 1;
                self.bump();
                Ok(())
            }
            Some(other) => self.err(format!(
                "expected newline or end of input, found '{}'",
                other as char
            )),
        }
    }

    fn parse_document(&mut self) -> Result<Json, TomlError> {
        let mut current = Target::Root;
        loop {
            self.skip_ws_and_comments_multiline()?;
            let Some(b) = self.peek() else {
                break;
            };
            if b == b'[' {
                if self.peek_at(1) == Some(b'[') {
                    self.pos += 2;
                    let path = self.parse_key_path()?;
                    self.skip_ws();
                    if self.peek() != Some(b']') || self.peek_at(1) != Some(b']') {
                        return self.err("expected ']]' to close array-of-tables header");
                    }
                    self.pos += 2;
                    self.expect_line_end()?;
                    self.open_array_of_tables(&path)?;
                    current = Target::Path(path);
                } else {
                    self.pos += 1;
                    let path = self.parse_key_path()?;
                    self.skip_ws();
                    if self.peek() != Some(b']') {
                        return self.err("expected ']' to close table header");
                    }
                    self.pos += 1;
                    self.expect_line_end()?;
                    self.open_table(&path)?;
                    current = Target::Path(path);
                }
            } else {
                let key = self.parse_key_path()?;
                self.skip_ws();
                if self.peek() != Some(b'=') {
                    return self.err("expected '=' after key");
                }
                self.pos += 1;
                self.skip_ws();
                let value = self.parse_value()?;
                self.expect_line_end()?;
                let base = match &current {
                    Target::Root => Vec::new(),
                    Target::Path(p) => p.clone(),
                };
                self.insert_kv(&base, &key, value)?;
            }
        }
        Ok(Json::Object(std::mem::take(&mut self.root)))
    }

    fn open_table(&mut self, path: &[String]) -> Result<(), TomlError> {
        let key_vec = path.to_vec();
        if self.explicit_tables.contains(&key_vec) {
            return self.err(format!("duplicate table header [{}]", path.join(".")));
        }
        if self.closed_tables.contains(&key_vec) {
            return self.err(format!(
                "cannot reopen table [{}] already defined inline or via dotted key",
                path.join(".")
            ));
        }
        // Navigate parent tables, creating intermediate implicit tables if absent.
        let mut cursor = &mut self.root;
        for (idx, seg) in path.iter().enumerate() {
            let is_last = idx + 1 == path.len();
            let entry = cursor
                .entry(seg.clone())
                .or_insert_with(|| Json::Object(BTreeMap::new()));
            match entry {
                Json::Object(map) => {
                    cursor = map;
                }
                Json::Array(arr) if !is_last => {
                    let prefix = path[..=idx].to_vec();
                    if !self.aot_paths.contains(&prefix) {
                        return self.err(format!(
                            "cannot add subtable under static array '{}'",
                            seg
                        ));
                    }
                    match arr.last_mut() {
                        Some(Json::Object(map)) => cursor = map,
                        _ => return self.err(format!("expected table element in array '{}'", seg)),
                    }
                }
                _ => {
                    return self.err(format!(
                        "cannot define table [{}]: '{}' is not a table",
                        path.join("."),
                        seg
                    ));
                }
            }
        }
        self.explicit_tables.insert(key_vec);
        Ok(())
    }

    fn open_array_of_tables(&mut self, path: &[String]) -> Result<(), TomlError> {
        let mut cursor = &mut self.root;
        for (idx, seg) in path.iter().enumerate() {
            let is_last = idx + 1 == path.len();
            if is_last {
                let prefix = path.to_vec();
                if self.explicit_tables.contains(&prefix) || self.closed_tables.contains(&prefix) {
                    return self.err(format!(
                        "cannot define array of tables [[{}]]: already defined as table",
                        path.join(".")
                    ));
                }
                let entry = cursor
                    .entry(seg.clone())
                    .or_insert_with(|| Json::Array(Vec::new()));
                match entry {
                    Json::Array(arr) => {
                        if !arr.is_empty() && !self.aot_paths.contains(&prefix) {
                            return self.err(format!(
                                "cannot append to static array '[[{}]]'",
                                path.join(".")
                            ));
                        }
                        self.aot_paths.insert(prefix);
                        arr.push(Json::Object(BTreeMap::new()));
                        // Clear sub-table explicit/closed markers under this array path because
                        // this is a fresh table element in the array.
                        let prefix_len = path.len();
                        self.explicit_tables
                            .retain(|p| !(p.len() > prefix_len && p[..prefix_len] == *path));
                        self.closed_tables
                            .retain(|p| !(p.len() > prefix_len && p[..prefix_len] == *path));
                        self.aot_paths
                            .retain(|p| !(p.len() > prefix_len && p[..prefix_len] == *path));
                    }
                    _ => {
                        return self.err(format!(
                            "cannot define array of tables [[{}]]: '{}' is not an array",
                            path.join("."),
                            seg
                        ));
                    }
                }
            } else {
                let entry = cursor
                    .entry(seg.clone())
                    .or_insert_with(|| Json::Object(BTreeMap::new()));
                match entry {
                    Json::Object(map) => cursor = map,
                    Json::Array(arr) => {
                        let prefix = path[..=idx].to_vec();
                        if !self.aot_paths.contains(&prefix) {
                            return self.err(format!(
                                "cannot traverse static array '{}' in [[{}]]",
                                seg,
                                path.join(".")
                            ));
                        }
                        match arr.last_mut() {
                            Some(Json::Object(map)) => cursor = map,
                            _ => {
                                return self
                                    .err(format!("expected table element in array '{}'", seg));
                            }
                        }
                    }
                    _ => {
                        return self.err(format!(
                            "cannot define [[{}]]: '{}' is not a table",
                            path.join("."),
                            seg
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    fn insert_kv(
        &mut self,
        table_path: &[String],
        rel_key: &[String],
        value: Json,
    ) -> Result<(), TomlError> {
        let mut cursor = &mut self.root;
        for seg in table_path {
            match cursor.get_mut(seg) {
                Some(Json::Object(map)) => cursor = map,
                Some(Json::Array(arr)) => match arr.last_mut() {
                    Some(Json::Object(map)) => cursor = map,
                    _ => return self.err(format!("expected table in array '{}'", seg)),
                },
                _ => return self.err(format!("internal error: missing table '{}'", seg)),
            }
        }

        let mut full_path = table_path.to_vec();
        for seg in &rel_key[..rel_key.len() - 1] {
            full_path.push(seg.clone());
            if self.explicit_tables.contains(&full_path) {
                return self.err(format!(
                    "cannot extend explicit table '{}' via dotted key",
                    full_path.join(".")
                ));
            }
            let entry = cursor
                .entry(seg.clone())
                .or_insert_with(|| Json::Object(BTreeMap::new()));
            match entry {
                Json::Object(map) => {
                    self.closed_tables.insert(full_path.clone());
                    cursor = map;
                }
                _ => {
                    return self.err(format!(
                        "dotted key '{}': '{}' is not a table",
                        full_path.join("."),
                        seg
                    ));
                }
            }
        }

        let leaf = rel_key.last().unwrap();
        if cursor.contains_key(leaf) {
            return self.err(format!("duplicate key '{}'", leaf));
        }
        if matches!(value, Json::Object(_)) {
            let mut leaf_path = full_path;
            leaf_path.push(leaf.clone());
            self.closed_tables.insert(leaf_path);
        }
        cursor.insert(leaf.clone(), value);
        Ok(())
    }

    fn parse_key_path(&mut self) -> Result<Vec<String>, TomlError> {
        let mut parts = Vec::new();
        loop {
            self.skip_ws();
            parts.push(self.parse_simple_key()?);
            self.skip_ws();
            if self.peek() == Some(b'.') {
                self.pos += 1;
            } else {
                break;
            }
        }
        Ok(parts)
    }

    fn parse_simple_key(&mut self) -> Result<String, TomlError> {
        match self.peek() {
            Some(b'"') => self.parse_basic_string_single_line(),
            Some(b'\'') => self.parse_literal_string_single_line(),
            Some(_) => {
                let start = self.pos;
                while let Some(b) = self.peek() {
                    if b.is_ascii_alphanumeric() || b == b'_' || b == b'-' {
                        self.pos += 1;
                    } else {
                        break;
                    }
                }
                if self.pos == start {
                    return self.err("expected key");
                }
                Ok(self.src[start..self.pos].to_string())
            }
            None => self.err("unexpected end of input while parsing key"),
        }
    }

    fn parse_value(&mut self) -> Result<Json, TomlError> {
        match self.peek() {
            Some(b'"') => {
                if self.peek_at(1) == Some(b'"') && self.peek_at(2) == Some(b'"') {
                    self.parse_multiline_basic_string().map(Json::Str)
                } else {
                    self.parse_basic_string_single_line().map(Json::Str)
                }
            }
            Some(b'\'') => {
                if self.peek_at(1) == Some(b'\'') && self.peek_at(2) == Some(b'\'') {
                    self.parse_multiline_literal_string().map(Json::Str)
                } else {
                    self.parse_literal_string_single_line().map(Json::Str)
                }
            }
            Some(b'[') => self.parse_array(),
            Some(b'{') => self.parse_inline_table(),
            Some(b't') if self.starts_with_keyword("true") => {
                self.pos += 4;
                Ok(Json::Bool(true))
            }
            Some(b'f') if self.starts_with_keyword("false") => {
                self.pos += 5;
                Ok(Json::Bool(false))
            }
            Some(b'i' | b'n' | b'+' | b'-' | b'0'..=b'9') => self.parse_number(),
            Some(other) => self.err(format!("unexpected character '{}' in value", other as char)),
            None => self.err("unexpected end of input while parsing value"),
        }
    }

    fn starts_with_keyword(&self, kw: &str) -> bool {
        if !self.src[self.pos..].starts_with(kw) {
            return false;
        }
        match self.bytes.get(self.pos + kw.len()) {
            None => true,
            Some(&b) => !(b.is_ascii_alphanumeric() || b == b'_' || b == b'-'),
        }
    }

    fn parse_basic_string_single_line(&mut self) -> Result<String, TomlError> {
        self.pos += 1; // opening '"'
        let mut out = String::new();
        while let Some(b) = self.peek() {
            match b {
                b'"' => {
                    self.pos += 1;
                    return Ok(out);
                }
                b'\\' => {
                    self.pos += 1;
                    out.push(self.parse_escape()?);
                }
                b'\n' | b'\r' => return self.err("unterminated basic string"),
                b if (b < 0x20 && b != b'\t') || b == 0x7f => {
                    return self.err("unescaped control character in basic string");
                }
                _ => {
                    let ch = self.next_char()?;
                    out.push(ch);
                }
            }
        }
        self.err("unterminated basic string")
    }

    fn parse_multiline_basic_string(&mut self) -> Result<String, TomlError> {
        self.pos += 3; // opening '"""'
        // Trim an immediate newline right after opening delimiter.
        if self.peek() == Some(b'\r') && self.peek_at(1) == Some(b'\n') {
            self.pos += 1;
            self.bump();
        } else if self.peek() == Some(b'\n') {
            self.bump();
        }

        let mut out = String::new();
        while let Some(b) = self.peek() {
            if b == b'"' && self.peek_at(1) == Some(b'"') && self.peek_at(2) == Some(b'"') {
                self.pos += 3;
                // Allow 1 or 2 additional quotes immediately before closing.
                let mut extra = 0;
                while self.peek() == Some(b'"') && extra < 2 {
                    self.pos += 1;
                    out.push('"');
                    extra += 1;
                }
                return Ok(out);
            }
            if b == b'\\' {
                self.pos += 1;
                // Line-ending backslash trims trailing whitespace and newlines.
                let saved_pos = self.pos;
                let saved_line = self.line;
                self.skip_ws();
                if matches!(self.peek(), Some(b'\n' | b'\r')) {
                    while matches!(self.peek(), Some(b' ' | b'\t' | b'\r' | b'\n')) {
                        self.bump();
                    }
                    continue;
                }
                self.pos = saved_pos;
                self.line = saved_line;
                out.push(self.parse_escape()?);
            } else if b == b'\r' && self.peek_at(1) == Some(b'\n') {
                self.pos += 1;
                self.bump();
                out.push('\n');
            } else if b == b'\n' {
                self.bump();
                out.push('\n');
            } else if (b < 0x20 && b != b'\t') || b == 0x7f {
                return self.err("unescaped control character in multiline basic string");
            } else {
                let ch = self.next_char()?;
                out.push(ch);
            }
        }
        self.err("unterminated multiline basic string")
    }

    fn parse_literal_string_single_line(&mut self) -> Result<String, TomlError> {
        self.pos += 1; // opening '\''
        let start = self.pos;
        while let Some(b) = self.peek() {
            if b == b'\'' {
                let s = self.src[start..self.pos].to_string();
                self.pos += 1;
                return Ok(s);
            }
            if matches!(b, b'\n' | b'\r') || (b < 0x20 && b != b'\t') || b == 0x7f {
                return self.err("invalid character or unterminated literal string");
            }
            self.pos += 1;
        }
        self.err("unterminated literal string")
    }

    fn parse_multiline_literal_string(&mut self) -> Result<String, TomlError> {
        self.pos += 3; // opening "'''"
        if self.peek() == Some(b'\r') && self.peek_at(1) == Some(b'\n') {
            self.pos += 1;
            self.bump();
        } else if self.peek() == Some(b'\n') {
            self.bump();
        }
        let mut out = String::new();
        while let Some(b) = self.peek() {
            if b == b'\'' && self.peek_at(1) == Some(b'\'') && self.peek_at(2) == Some(b'\'') {
                self.pos += 3;
                let mut extra = 0;
                while self.peek() == Some(b'\'') && extra < 2 {
                    self.pos += 1;
                    out.push('\'');
                    extra += 1;
                }
                return Ok(out);
            }
            if b == b'\r' && self.peek_at(1) == Some(b'\n') {
                self.pos += 1;
                self.bump();
                out.push('\n');
            } else if b == b'\n' {
                self.bump();
                out.push('\n');
            } else if (b < 0x20 && b != b'\t') || b == 0x7f {
                return self.err("control character in multiline literal string");
            } else {
                let ch = self.next_char()?;
                out.push(ch);
            }
        }
        self.err("unterminated multiline literal string")
    }

    fn parse_escape(&mut self) -> Result<char, TomlError> {
        let Some(b) = self.bump() else {
            return self.err("unterminated escape sequence");
        };
        match b {
            b'b' => Ok('\u{0008}'),
            b't' => Ok('\t'),
            b'n' => Ok('\n'),
            b'f' => Ok('\u{000c}'),
            b'r' => Ok('\r'),
            b'e' => Ok('\u{001b}'),
            b'"' => Ok('"'),
            b'\\' => Ok('\\'),
            b'x' => self.parse_hex_scalar(2),
            b'u' => self.parse_hex_scalar(4),
            b'U' => self.parse_hex_scalar(8),
            other => self.err(format!("unknown escape '\\{}'", other as char)),
        }
    }

    fn parse_hex_scalar(&mut self, digits: usize) -> Result<char, TomlError> {
        if self.pos + digits > self.bytes.len() {
            return self.err("truncated unicode escape");
        }
        let hex = &self.src[self.pos..self.pos + digits];
        if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return self.err(format!("invalid hex escape '{hex}'"));
        }
        self.pos += digits;
        let code = u32::from_str_radix(hex, 16)
            .map_err(|_| TomlError(format!("line {}: invalid hex scalar '{hex}'", self.line)))?;
        char::from_u32(code).ok_or_else(|| {
            TomlError(format!("line {}: invalid unicode scalar U+{code:04X}", self.line))
        })
    }

    fn next_char(&mut self) -> Result<char, TomlError> {
        let ch = self.src[self.pos..]
            .chars()
            .next()
            .ok_or_else(|| TomlError(format!("line {}: unexpected end of input", self.line)))?;
        self.pos += ch.len_utf8();
        Ok(ch)
    }

    fn parse_number(&mut self) -> Result<Json, TomlError> {
        let start = self.pos;
        while let Some(b) = self.peek() {
            if b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.' | b'_') {
                self.pos += 1;
            } else {
                break;
            }
        }
        let raw = &self.src[start..self.pos];
        if raw.is_empty() {
            return self.err("expected number");
        }
        match raw {
            "inf" | "+inf" => return Ok(Json::Float(f64::INFINITY)),
            "-inf" => return Ok(Json::Float(f64::NEG_INFINITY)),
            "nan" | "+nan" | "-nan" => return Ok(Json::Float(f64::NAN)),
            _ => {}
        }

        // Prefixed base integers (no sign allowed per TOML spec).
        if let Some(rest) = raw.strip_prefix("0x") {
            let clean = strip_underscores(rest, 16, self.line)?;
            let val = i128::from_str_radix(&clean, 16)
                .map_err(|_| TomlError(format!("line {}: invalid hex integer '{raw}'", self.line)))?;
            return Ok(Json::Int(val));
        }
        if let Some(rest) = raw.strip_prefix("0o") {
            let clean = strip_underscores(rest, 8, self.line)?;
            let val = i128::from_str_radix(&clean, 8)
                .map_err(|_| TomlError(format!("line {}: invalid octal integer '{raw}'", self.line)))?;
            return Ok(Json::Int(val));
        }
        if let Some(rest) = raw.strip_prefix("0b") {
            let clean = strip_underscores(rest, 2, self.line)?;
            let val = i128::from_str_radix(&clean, 2)
                .map_err(|_| TomlError(format!("line {}: invalid binary integer '{raw}'", self.line)))?;
            return Ok(Json::Int(val));
        }

        let is_float = raw.contains('.') || raw.contains('e') || raw.contains('E');
        if is_float {
            let cleaned = clean_float_underscores(raw, self.line)?;
            let val: f64 = cleaned
                .parse()
                .map_err(|_| TomlError(format!("line {}: invalid float '{raw}'", self.line)))?;
            return Ok(Json::Float(val));
        }

        let (neg, digits) = if let Some(rest) = raw.strip_prefix('-') {
            (true, rest)
        } else if let Some(rest) = raw.strip_prefix('+') {
            (false, rest)
        } else {
            (false, raw)
        };
        if digits.len() > 1 && digits.starts_with('0') {
            return self.err(format!("leading zeros are not allowed in integer '{raw}'"));
        }
        let clean = strip_underscores(digits, 10, self.line)?;
        let abs: i128 = clean
            .parse()
            .map_err(|_| TomlError(format!("line {}: invalid integer '{raw}'", self.line)))?;
        Ok(Json::Int(if neg { -abs } else { abs }))
    }

    fn parse_array(&mut self) -> Result<Json, TomlError> {
        self.pos += 1; // opening '['
        let mut items = Vec::new();
        loop {
            self.skip_ws_and_comments_multiline()?;
            if self.peek() == Some(b']') {
                self.pos += 1;
                return Ok(Json::Array(items));
            }
            items.push(self.parse_value()?);
            self.skip_ws_and_comments_multiline()?;
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b']') => {
                    self.pos += 1;
                    return Ok(Json::Array(items));
                }
                _ => return self.err("expected ',' or ']' in array"),
            }
        }
    }

    fn parse_inline_table(&mut self) -> Result<Json, TomlError> {
        self.pos += 1; // opening '{'
        let mut map = BTreeMap::new();
        loop {
            self.skip_ws_and_comments_multiline()?;
            if self.peek() == Some(b'}') {
                self.pos += 1;
                return Ok(Json::Object(map));
            }
            let key = self.parse_key_path()?;
            self.skip_ws();
            if self.peek() != Some(b'=') {
                return self.err("expected '=' in inline table");
            }
            self.pos += 1;
            self.skip_ws();
            let value = self.parse_value()?;
            insert_inline_kv(&mut map, &key, value, self.line)?;
            self.skip_ws_and_comments_multiline()?;
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(Json::Object(map));
                }
                _ => return self.err("expected ',' or '}' in inline table"),
            }
        }
    }
}

fn insert_inline_kv(
    root: &mut BTreeMap<String, Json>,
    path: &[String],
    value: Json,
    line: usize,
) -> Result<(), TomlError> {
    let mut cursor = root;
    for seg in &path[..path.len() - 1] {
        let entry = cursor
            .entry(seg.clone())
            .or_insert_with(|| Json::Object(BTreeMap::new()));
        match entry {
            Json::Object(map) => cursor = map,
            _ => {
                return Err(TomlError(format!(
                    "line {line}: dotted key segment '{seg}' is not a table"
                )));
            }
        }
    }
    let leaf = path.last().unwrap();
    if cursor.contains_key(leaf) {
        return Err(TomlError(format!(
            "line {line}: duplicate key '{leaf}' in inline table"
        )));
    }
    cursor.insert(leaf.clone(), value);
    Ok(())
}

fn strip_underscores(raw: &str, radix: u32, line: usize) -> Result<String, TomlError> {
    if raw.is_empty() || raw.starts_with('_') || raw.ends_with('_') || raw.contains("__") {
        return Err(TomlError(format!("line {line}: invalid underscore placement in '{raw}'")));
    }
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch == '_' {
            continue;
        }
        if ch.to_digit(radix).is_none() {
            return Err(TomlError(format!(
                "line {line}: invalid digit '{ch}' in base-{radix} integer '{raw}'"
            )));
        }
        out.push(ch);
    }
    Ok(out)
}

fn clean_float_underscores(raw: &str, line: usize) -> Result<String, TomlError> {
    let bytes = raw.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        if b == b'_' {
            let prev_digit = i > 0 && bytes[i - 1].is_ascii_digit();
            let next_digit = i + 1 < bytes.len() && bytes[i + 1].is_ascii_digit();
            if !prev_digit || !next_digit {
                return Err(TomlError(format!(
                    "line {line}: invalid underscore in float '{raw}'"
                )));
            }
        }
    }
    Ok(raw.replace('_', ""))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json;

    #[test]
    fn parses_manifest_features() {
        let doc = parse(
            r#"
# Package manifest
schema = 2
name = "cinch/vulkan"
version = "1.3.0"

modules = [
  { name = "Vulkan.Types", path = "src/Vulkan/Types.cinch" },
  { name = "Vulkan", path = "src/Vulkan.cinch", facade = true },
]

order = [
  "Vulkan.Types",
  "Vulkan",
]

[link]
libs = ["vulkan"]

[[select]]
when = { os = "linux" }
link = { libs = ["vulkan"] }

[[select]]
when = { os = "windows" }
link = { libs = ["vulkan-1"] }

[[dependencies]]
name = "cinch/base"
source = "path"
path = ".."
"#,
        )
        .unwrap();

        assert_eq!(doc.get_i64("schema"), Some(2));
        assert_eq!(doc.get_str("name"), Some("cinch/vulkan"));
        let mods = doc.get("modules").and_then(Json::as_array).unwrap();
        assert_eq!(mods.len(), 2);
        assert_eq!(mods[1].get_bool("facade"), Some(true));
        let selects = doc.get("select").and_then(Json::as_array).unwrap();
        assert_eq!(selects.len(), 2);
        assert_eq!(
            selects[1]
                .get("link")
                .and_then(|l| l.get("libs"))
                .and_then(Json::as_array)
                .unwrap()[0]
                .as_str(),
            Some("vulkan-1")
        );
        let deps = doc.get("dependencies").and_then(Json::as_array).unwrap();
        assert_eq!(deps.len(), 1);
        assert_eq!(deps[0].get_str("path"), Some(".."));
    }

    #[test]
    fn parses_strings_numbers_dotted_keys_and_tables() {
        let doc = parse(
            r#"
"quoted.key" = 'literal \n string'
a.b.c = 0x10_ff
oct = 0o755
bin = 0b1010_0101
neg = -42
flt = 3.14_15
ml_basic = """
hello \
  world"""
ml_lit = '''
raw 'line'
'''

[dependencies]
"ns/pkg" = { version = "^1.0" }
"#,
        )
        .unwrap();

        assert_eq!(doc.get_str("quoted.key"), Some("literal \\n string"));
        assert_eq!(
            doc.get("a")
                .and_then(|v| v.get("b"))
                .and_then(|v| v.get_i64("c")),
            Some(0x10ff)
        );
        assert_eq!(doc.get_i64("oct"), Some(0o755));
        assert_eq!(doc.get_i64("bin"), Some(0b1010_0101));
        assert_eq!(doc.get_i64("neg"), Some(-42));
        assert_eq!(doc.get_str("ml_basic"), Some("hello world"));
        assert_eq!(doc.get_str("ml_lit"), Some("raw 'line'\n"));
        assert_eq!(
            doc.get("dependencies")
                .and_then(|d| d.get("ns/pkg"))
                .and_then(|p| p.get_str("version")),
            Some("^1.0")
        );
        // Verify JSON compatibility.
        let canonical = doc.to_canonical();
        assert!(json::parse(&canonical).is_ok());
    }

    #[test]
    fn rejects_duplicate_keys_and_tables() {
        assert!(parse("a = 1\na = 2\n").is_err());
        assert!(parse("[t]\na = 1\n[t]\nb = 2\n").is_err());
        assert!(parse("t = { a = 1, a = 2 }\n").is_err());
        assert!(parse("a = 01\n").is_err());
    }
}
