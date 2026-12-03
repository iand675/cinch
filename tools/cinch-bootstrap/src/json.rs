//! Pure-std RFC 8259 JSON parser and serializer with Python-compatible canonical/pretty modes.
use std::collections::BTreeMap;
use std::fmt;

#[derive(Clone, Debug)]
pub enum Json {
    Null,
    Bool(bool),
    Int(i128),
    Float(f64),
    Str(String),
    Array(Vec<Json>),
    Object(BTreeMap<String, Json>),
}

impl PartialEq for Json {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Json::Null, Json::Null) => true,
            (Json::Bool(a), Json::Bool(b)) => a == b,
            (Json::Int(a), Json::Int(b)) => a == b,
            (Json::Float(a), Json::Float(b)) => a == b,
            (Json::Str(a), Json::Str(b)) => a == b,
            (Json::Array(a), Json::Array(b)) => a == b,
            (Json::Object(a), Json::Object(b)) => a == b,
            _ => false,
        }
    }
}

impl Eq for Json {}

#[derive(Debug, Clone)]
pub struct JsonError(pub String);

impl fmt::Display for JsonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for JsonError {}

impl Json {
    pub fn as_object(&self) -> Option<&BTreeMap<String, Json>> {
        match self {
            Json::Object(map) => Some(map),
            _ => None,
        }
    }

    pub fn as_object_mut(&mut self) -> Option<&mut BTreeMap<String, Json>> {
        match self {
            Json::Object(map) => Some(map),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&Vec<Json>> {
        match self {
            Json::Array(arr) => Some(arr),
            _ => None,
        }
    }

    pub fn as_array_mut(&mut self) -> Option<&mut Vec<Json>> {
        match self {
            Json::Array(arr) => Some(arr),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Json::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Json::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn as_i128(&self) -> Option<i128> {
        match self {
            Json::Int(n) => Some(*n),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Json::Int(n) => i64::try_from(*n).ok(),
            _ => None,
        }
    }

    pub fn as_u64(&self) -> Option<u64> {
        match self {
            Json::Int(n) => u64::try_from(*n).ok(),
            _ => None,
        }
    }

    pub fn as_usize(&self) -> Option<usize> {
        match self {
            Json::Int(n) => usize::try_from(*n).ok(),
            _ => None,
        }
    }

    pub fn is_null(&self) -> bool {
        matches!(self, Json::Null)
    }

    pub fn get(&self, key: &str) -> Option<&Json> {
        self.as_object()?.get(key)
    }

    pub fn get_str(&self, key: &str) -> Option<&str> {
        self.get(key)?.as_str()
    }

    pub fn get_i64(&self, key: &str) -> Option<i64> {
        self.get(key)?.as_i64()
    }

    pub fn get_u64(&self, key: &str) -> Option<u64> {
        self.get(key)?.as_u64()
    }

    pub fn get_bool(&self, key: &str) -> Option<bool> {
        self.get(key)?.as_bool()
    }

    /// Compact UTF-8 JSON with sorted keys and no whitespace:
    /// matches `json.dumps(v, ensure_ascii=False, sort_keys=True, separators=(",", ":"))`.
    pub fn to_canonical(&self) -> String {
        let mut out = String::new();
        self.write_compact(&mut out, false, ",", ":");
        out
    }

    /// Matches Python's default `json.dumps(v, sort_keys=True)` (`separators=(", ", ": ")`, `ensure_ascii=True`).
    pub fn to_python_default(&self) -> String {
        let mut out = String::new();
        self.write_compact(&mut out, true, ", ", ": ");
        out
    }

    /// Matches Python's `json.dumps(v, indent=2, sort_keys=True)` (`ensure_ascii=True`).
    pub fn to_pretty(&self) -> String {
        let mut out = String::new();
        self.write_pretty(&mut out, 0, 2, true);
        out
    }

    /// Pretty JSON with customizable indent (e.g. `indent=1` in run_stage_targets.py).
    pub fn to_pretty_indent(&self, indent: usize) -> String {
        let mut out = String::new();
        self.write_pretty(&mut out, 0, indent, true);
        out
    }

    fn write_compact(&self, out: &mut String, ensure_ascii: bool, item_sep: &str, kv_sep: &str) {
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(true) => out.push_str("true"),
            Json::Bool(false) => out.push_str("false"),
            Json::Int(n) => out.push_str(&n.to_string()),
            Json::Float(f) => write_float(out, *f),
            Json::Str(s) => write_escaped_str(out, s, ensure_ascii),
            Json::Array(arr) => {
                out.push('[');
                for (i, item) in arr.iter().enumerate() {
                    if i > 0 {
                        out.push_str(item_sep);
                    }
                    item.write_compact(out, ensure_ascii, item_sep, kv_sep);
                }
                out.push(']');
            }
            Json::Object(map) => {
                out.push('{');
                for (i, (k, v)) in map.iter().enumerate() {
                    if i > 0 {
                        out.push_str(item_sep);
                    }
                    write_escaped_str(out, k, ensure_ascii);
                    out.push_str(kv_sep);
                    v.write_compact(out, ensure_ascii, item_sep, kv_sep);
                }
                out.push('}');
            }
        }
    }

    fn write_pretty(&self, out: &mut String, depth: usize, indent: usize, ensure_ascii: bool) {
        match self {
            Json::Array(arr) if !arr.is_empty() => {
                out.push_str("[\n");
                let child_pad = " ".repeat((depth + 1) * indent);
                for (i, item) in arr.iter().enumerate() {
                    if i > 0 {
                        out.push_str(",\n");
                    }
                    out.push_str(&child_pad);
                    item.write_pretty(out, depth + 1, indent, ensure_ascii);
                }
                out.push('\n');
                out.push_str(&" ".repeat(depth * indent));
                out.push(']');
            }
            Json::Object(map) if !map.is_empty() => {
                out.push_str("{\n");
                let child_pad = " ".repeat((depth + 1) * indent);
                for (i, (k, v)) in map.iter().enumerate() {
                    if i > 0 {
                        out.push_str(",\n");
                    }
                    out.push_str(&child_pad);
                    write_escaped_str(out, k, ensure_ascii);
                    out.push_str(": ");
                    v.write_pretty(out, depth + 1, indent, ensure_ascii);
                }
                out.push('\n');
                out.push_str(&" ".repeat(depth * indent));
                out.push('}');
            }
            _ => self.write_compact(out, ensure_ascii, ", ", ": "),
        }
    }
}

fn write_float(out: &mut String, f: f64) {
    if !f.is_finite() {
        out.push_str("null");
        return;
    }
    let s = format!("{f}");
    out.push_str(&s);
    if !s.contains('.') && !s.contains('e') && !s.contains('E') {
        out.push_str(".0");
    }
}

fn write_escaped_str(out: &mut String, s: &str, ensure_ascii: bool) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c if ensure_ascii && (c as u32) > 0x7f => {
                let code = c as u32;
                if code <= 0xffff {
                    out.push_str(&format!("\\u{code:04x}"));
                } else {
                    let v = code - 0x10000;
                    let hi = 0xd800 + (v >> 10);
                    let lo = 0xdc00 + (v & 0x3ff);
                    out.push_str(&format!("\\u{hi:04x}\\u{lo:04x}"));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

pub fn obj<I>(pairs: I) -> Json
where
    I: IntoIterator<Item = (&'static str, Json)>,
{
    let mut map = BTreeMap::new();
    for (k, v) in pairs {
        map.insert(k.to_string(), v);
    }
    Json::Object(map)
}

pub fn parse(input: &str) -> Result<Json, JsonError> {
    let mut p = Parser::new(input, false);
    let val = p.parse_value(0)?;
    p.skip_ws();
    if p.pos != p.bytes.len() {
        return Err(JsonError(format!("trailing JSON bytes at offset {}", p.pos)));
    }
    Ok(val)
}

pub fn parse_unique(input: &str) -> Result<Json, JsonError> {
    let mut p = Parser::new(input, true);
    let val = p.parse_value(0)?;
    p.skip_ws();
    if p.pos != p.bytes.len() {
        return Err(JsonError(format!("trailing JSON bytes at offset {}", p.pos)));
    }
    Ok(val)
}

struct Parser<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
    reject_duplicate_keys: bool,
}

impl<'a> Parser<'a> {
    fn new(src: &'a str, reject_duplicate_keys: bool) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            pos: 0,
            reject_duplicate_keys,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() {
            match self.bytes[self.pos] {
                b' ' | b'\t' | b'\n' | b'\r' => self.pos += 1,
                _ => break,
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_value(&mut self, depth: usize) -> Result<Json, JsonError> {
        if depth > 512 {
            return Err(JsonError("JSON nesting depth exceeded".into()));
        }
        self.skip_ws();
        match self.peek() {
            Some(b'n') => {
                if self.src[self.pos..].starts_with("null") {
                    self.pos += 4;
                    Ok(Json::Null)
                } else {
                    Err(JsonError(format!("invalid token at {}", self.pos)))
                }
            }
            Some(b't') => {
                if self.src[self.pos..].starts_with("true") {
                    self.pos += 4;
                    Ok(Json::Bool(true))
                } else {
                    Err(JsonError(format!("invalid token at {}", self.pos)))
                }
            }
            Some(b'f') => {
                if self.src[self.pos..].starts_with("false") {
                    self.pos += 5;
                    Ok(Json::Bool(false))
                } else {
                    Err(JsonError(format!("invalid token at {}", self.pos)))
                }
            }
            Some(b'"') => self.parse_string().map(Json::Str),
            Some(b'[') => self.parse_array(depth + 1),
            Some(b'{') => self.parse_object(depth + 1),
            Some(b'-' | b'0'..=b'9') => self.parse_number(),
            Some(c) => Err(JsonError(format!("unexpected byte 0x{c:02x} at {}", self.pos))),
            None => Err(JsonError("unexpected end of JSON input".into())),
        }
    }

    fn parse_string(&mut self) -> Result<String, JsonError> {
        if self.peek() != Some(b'"') {
            return Err(JsonError(format!("expected '\"' at {}", self.pos)));
        }
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b'"' {
                self.pos += 1;
                return Ok(out);
            }
            if b == b'\\' {
                self.pos += 1;
                if self.pos >= self.bytes.len() {
                    return Err(JsonError("unterminated escape".into()));
                }
                let esc = self.bytes[self.pos];
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{08}'),
                    b'f' => out.push('\u{0c}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let code = self.parse_hex4()?;
                        if (0xd800..=0xdbff).contains(&code) {
                            if !self.src[self.pos..].starts_with("\\u") {
                                return Err(JsonError("unpaired high surrogate".into()));
                            }
                            self.pos += 2;
                            let low = self.parse_hex4()?;
                            if !(0xdc00..=0xdfff).contains(&low) {
                                return Err(JsonError("invalid low surrogate".into()));
                            }
                            let scalar = 0x10000 + (((code as u32 - 0xd800) << 10) | (low as u32 - 0xdc00));
                            let ch = char::from_u32(scalar)
                                .ok_or_else(|| JsonError("invalid unicode scalar".into()))?;
                            out.push(ch);
                        } else if (0xdc00..=0xdfff).contains(&code) {
                            return Err(JsonError("unpaired low surrogate".into()));
                        } else {
                            let ch = char::from_u32(code as u32)
                                .ok_or_else(|| JsonError("invalid unicode scalar".into()))?;
                            out.push(ch);
                        }
                    }
                    _ => return Err(JsonError(format!("invalid escape at {}", self.pos))),
                }
            } else if b < 0x20 {
                return Err(JsonError(format!("unescaped control byte at {}", self.pos)));
            } else {
                let ch = self.src[self.pos..].chars().next().unwrap();
                out.push(ch);
                self.pos += ch.len_utf8();
            }
        }
        Err(JsonError("unterminated string".into()))
    }

    fn parse_hex4(&mut self) -> Result<u16, JsonError> {
        if self.pos + 4 > self.bytes.len() {
            return Err(JsonError("truncated \\u escape".into()));
        }
        let s = &self.src[self.pos..self.pos + 4];
        let val = u16::from_str_radix(s, 16)
            .map_err(|_| JsonError(format!("invalid hex escape: {s}")))?;
        self.pos += 4;
        Ok(val)
    }

    fn parse_number(&mut self) -> Result<Json, JsonError> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        match self.peek() {
            Some(b'0') => self.pos += 1,
            Some(b'1'..=b'9') => {
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            _ => return Err(JsonError(format!("invalid number at {start}"))),
        }
        let mut is_float = false;
        if self.peek() == Some(b'.') {
            is_float = true;
            self.pos += 1;
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(JsonError(format!("invalid fractional number at {start}")));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            is_float = true;
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(JsonError(format!("invalid exponent at {start}")));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        let slice = &self.src[start..self.pos];
        if is_float {
            let f: f64 = slice
                .parse()
                .map_err(|_| JsonError(format!("invalid float: {slice}")))?;
            if !f.is_finite() {
                return Err(JsonError(format!("non-finite float: {slice}")));
            }
            Ok(Json::Float(f))
        } else {
            let n: i128 = slice
                .parse()
                .map_err(|_| JsonError(format!("integer out of range: {slice}")))?;
            Ok(Json::Int(n))
        }
    }

    fn parse_array(&mut self, depth: usize) -> Result<Json, JsonError> {
        self.pos += 1; // '['
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(Json::Array(items));
        }
        loop {
            items.push(self.parse_value(depth)?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(Json::Array(items));
                }
                _ => return Err(JsonError(format!("expected ',' or ']' at {}", self.pos))),
            }
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<Json, JsonError> {
        self.pos += 1; // '{'
        let mut map = BTreeMap::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(Json::Object(map));
        }
        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err(JsonError(format!("expected ':' at {}", self.pos)));
            }
            self.pos += 1;
            let value = self.parse_value(depth)?;
            if self.reject_duplicate_keys && map.contains_key(&key) {
                return Err(JsonError(format!("duplicate JSON key: {key}")));
            }
            map.insert(key, value);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(Json::Object(map));
                }
                _ => return Err(JsonError(format!("expected ',' or '}}' at {}", self.pos))),
            }
        }
    }
}
