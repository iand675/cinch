//! Data-only grammar interpreter. Offsets and origin arrays count Unicode scalars.
use cinch_bootstrap::{
    json::{self, obj, Json},
    sha256,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt, fs,
    path::{Path, PathBuf},
    rc::Rc,
};
#[derive(Clone, Debug)]
pub struct Failure {
    pub position: usize,
    pub message: String,
    pub recoverable: bool,
}
impl Failure {
    pub fn new(position: usize, message: impl Into<String>) -> Self {
        Self {
            position,
            message: message.into(),
            recoverable: false,
        }
    }
    pub fn syntax(position: usize, message: impl Into<String>) -> Self {
        Self {
            position,
            message: message.into(),
            recoverable: true,
        }
    }
    fn context(mut self, offset: usize, alias: &str) -> Self {
        self.position += offset;
        self.message = format!("{alias}: {}", self.message);
        self
    }
}
impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}
impl std::error::Error for Failure {}
impl From<std::io::Error> for Failure {
    fn from(e: std::io::Error) -> Self {
        Self::new(0, e.to_string())
    }
}
impl From<json::JsonError> for Failure {
    fn from(e: json::JsonError) -> Self {
        Self::new(0, e.to_string())
    }
}
pub fn string(s: impl Into<String>) -> Json {
    Json::Str(s.into())
}
pub fn integer(n: usize) -> Json {
    Json::Int(n as i128)
}
pub fn field<'a>(v: &'a Json, k: &str) -> Result<&'a Json, Failure> {
    v.get(k)
        .ok_or_else(|| Failure::new(0, format!("missing grammar field `{k}`")))
}
pub fn text<'a>(v: &'a Json) -> Result<&'a str, Failure> {
    v.as_str()
        .ok_or_else(|| Failure::new(0, "expected grammar string"))
}
pub fn array(v: &Json) -> Result<&[Json], Failure> {
    v.as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| Failure::new(0, "expected grammar array"))
}
fn slice(s: &str, a: usize, b: usize) -> String {
    s.chars().skip(a).take(b.saturating_sub(a)).collect()
}
#[derive(Clone, Debug, Default)]
pub struct Fragment {
    pub text: String,
    pub origins: Vec<usize>,
    pub copied: Vec<bool>,
}
impl Fragment {
    pub fn source(text: String, start: usize) -> Self {
        let n = text.chars().count();
        Self {
            text,
            origins: (start..start + n).collect(),
            copied: vec![true; n],
        }
    }
    pub fn generated(text: String, origin: usize) -> Self {
        let n = text.chars().count();
        Self {
            text,
            origins: vec![origin; n],
            copied: vec![false; n],
        }
    }
    pub fn append(&mut self, other: &Self) {
        self.text.push_str(&other.text);
        self.origins.extend_from_slice(&other.origins);
        self.copied.extend_from_slice(&other.copied);
    }
}
#[derive(Clone, Debug, Default)]
struct Match {
    start: usize,
    end: usize,
    value: Fragment,
    captures: BTreeMap<String, Match>,
    items: Vec<Match>,
    outputs: BTreeMap<String, Fragment>,
}
impl Match {
    fn output(&self, name: &str) -> Result<Fragment, Failure> {
        if let Some(v) = self.outputs.get(name) {
            Ok(v.clone())
        } else if name == "code" {
            Ok(self.value.clone())
        } else {
            Err(Failure::new(self.start, format!("unknown output `{name}`")))
        }
    }
}
fn starts(t: &[char], p: usize, s: &str) -> bool {
    t.get(p..).is_some_and(|r| {
        r.iter().copied().zip(s.chars()).all(|(a, b)| a == b) && r.len() >= s.chars().count()
    })
}
pub fn skip_host_token(t: &[char], p: usize) -> Result<Option<usize>, Failure> {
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
        let (mut n, mut q) = (1, p + 2);
        while q < t.len() && n > 0 {
            if starts(t, q, "{-") {
                n += 1;
                q += 2
            } else if starts(t, q, "-}") {
                n -= 1;
                q += 2
            } else {
                q += 1
            }
        }
        return if n == 0 {
            Ok(Some(q))
        } else {
            Err(Failure::syntax(p, "unterminated Cinch block comment"))
        };
    }
    if t.get(p) == Some(&'"') {
        let mut q = p + 1;
        while q < t.len() {
            if t[q] == '\\' {
                q += 2
            } else if t[q] == '"' {
                return Ok(Some(q + 1));
            } else {
                q += 1
            }
        }
        return Err(Failure::new(p, "unterminated Cinch string"));
    }
    if t.get(p) == Some(&'\'') {
        let mut q = p + 1;
        if t.get(q) == Some(&'\\') {
            q += 1;
            if t.get(q) == Some(&'u') && t.get(q + 1) == Some(&'{') {
                q += 2;
                let a = q;
                while t.get(q).is_some_and(|c| c.is_ascii_hexdigit()) {
                    q += 1
                }
                if q == a || t.get(q) != Some(&'}') {
                    return Ok(None);
                }
                q += 1
            } else {
                q += 1
            }
        } else if t.get(q).is_some_and(|c| !matches!(c, '\'' | '\\' | '\n')) {
            q += 1
        } else {
            return Ok(None);
        }
        if t.get(q) == Some(&'\'') {
            return Ok(Some(q + 1));
        }
    }
    Ok(None)
}
fn host_end(t: &[char], p: usize) -> Result<usize, Failure> {
    let mut stack = vec!['}'];
    let mut q = p + 1;
    while q < t.len() {
        if let Some(end) = skip_host_token(t, q)? {
            q = end;
            continue;
        }
        match t[q] {
            '(' => stack.push(')'),
            '[' => stack.push(']'),
            '{' => stack.push('}'),
            c @ (')' | ']' | '}') => {
                if stack.pop() != Some(c) {
                    return Err(Failure::syntax(q, "unbalanced delimiter in embedded Cinch"));
                }
                if stack.is_empty() {
                    return Ok(q);
                }
            }
            _ => (),
        }
        q += 1
    }
    Err(Failure::syntax(
        p,
        "unfinished embedded Cinch expression: expected `}`",
    ))
}
// The allowed lexical regex language has no groups, callbacks or backreferences.
#[derive(Clone, Debug)]
pub struct Grammar {
    pub path: PathBuf,
    pub data: Json,
    lexers: BTreeMap<String, crate::lexer::Lexical>,
}
impl Grammar {
    pub fn load(path: &Path) -> Result<Self, Failure> {
        let mut g = Self {
            path: path.canonicalize()?,
            data: json::parse(&fs::read_to_string(path)?)?,
            lexers: BTreeMap::new(),
        };
        if g.data.get_u64("version") != Some(1) {
            return Err(Failure::new(0, "unsupported syntax version"));
        }
        let rules = field(&g.data, "rules")?
            .as_object()
            .ok_or_else(|| Failure::new(0, "invalid rules"))?;
        if !rules.contains_key(text(field(&g.data, "entry")?)?) {
            return Err(Failure::new(0, "missing entry rule"));
        }
        fn visit(
            v: &Json,
            rules: &BTreeMap<String, Json>,
            lexers: &mut BTreeMap<String, crate::lexer::Lexical>,
        ) -> Result<(), Failure> {
            match v {
                Json::Str(s) => {
                    if s.is_empty() {
                        return Err(Failure::new(0, "empty literals are not allowed"));
                    }
                }
                Json::Array(a) => {
                    for c in a {
                        visit(c, rules, lexers)?
                    }
                }
                Json::Object(_) => {
                    if let Some(r) = v.get_str("ref") {
                        if !rules.contains_key(r) {
                            return Err(Failure::new(0, format!("unknown syntax rule {r}")));
                        }
                    }
                    if let Some(r) = v.get_str("regex") {
                        lexers.insert(r.into(), crate::lexer::Lexical::compile(r)?);
                    }
                    for k in ["of", "many", "quote"] {
                        if let Some(c) = v.get(k) {
                            visit(c, rules, lexers)?
                        }
                    }
                    if let Some(c) = v.get("choice") {
                        for c in array(c)? {
                            visit(c, rules, lexers)?
                        }
                    }
                }
                _ => return Err(Failure::new(0, "invalid syntax pattern")),
            }
            Ok(())
        }
        for r in rules.values() {
            visit(field(r, "pattern")?, rules, &mut g.lexers)?
        }
        if let Some(helpers) = g.data.get("helpers") {
            for h in helpers
                .as_object()
                .ok_or_else(|| Failure::new(0, "invalid helpers"))?
                .values()
            {
                let h = text(h)?;
                let parts: Vec<_> = h.split('.').collect();
                if parts.len() < 2
                    || !parts[0]
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_ascii_uppercase())
                    || parts.iter().any(|p| {
                        p.is_empty()
                            || !p
                                .chars()
                                .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
                    })
                {
                    return Err(Failure::new(
                        0,
                        "template helpers must have definition-site module qualification",
                    ));
                }
            }
        }
        Ok(g)
    }
}
struct Parser<'a, 't> {
    engine: &'a mut Engine,
    grammar: Rc<Grammar>,
    text: &'t [char],
    base: usize,
    invocation: usize,
    steps: usize,
    depth: usize,
    farthest: Failure,
    active: BTreeSet<(String, usize)>,
    fresh: BTreeMap<String, String>,
    template_steps: usize,
}
impl<'a, 't> Parser<'a, 't> {
    fn new(
        engine: &'a mut Engine,
        grammar: Rc<Grammar>,
        text: &'t [char],
        base: usize,
        invocation: usize,
    ) -> Self {
        Self {
            engine,
            grammar,
            text,
            base,
            invocation,
            steps: 0,
            depth: 0,
            farthest: Failure::syntax(0, "expected syntax"),
            active: BTreeSet::new(),
            fresh: BTreeMap::new(),
            template_steps: 0,
        }
    }
    fn error<T>(&mut self, p: usize, message: impl Into<String>) -> Result<T, Failure> {
        let e = Failure::syntax(p, message);
        if p >= self.farthest.position {
            self.farthest = e.clone()
        }
        Err(e)
    }
    fn ws(&self, mut p: usize) -> usize {
        while self.text.get(p).is_some_and(|c| c.is_whitespace()) {
            p += 1
        }
        p
    }
    fn nodes<'m>(&self, m: &'m Match, path: &str) -> Result<Vec<&'m Match>, Failure> {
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
                                m.start,
                                format!(
                                    "unknown capture `{path}` in {}",
                                    self.grammar.path.display()
                                ),
                            )
                        })
                    })
                    .collect::<Result<_, _>>()?
            };
        }
        Ok(nodes)
    }
    fn lookup(&self, m: &Match, path: &str) -> Result<Fragment, Failure> {
        let parts: Vec<_> = path.split('.').collect();
        let last = *parts.last().unwrap();
        if matches!(last, "raw" | "count") {
            let nodes = self.nodes(m, &parts[..parts.len() - 1].join("."))?;
            let n = nodes
                .first()
                .ok_or_else(|| Failure::new(m.start, "empty capture selection"))?;
            return Ok(if last == "count" {
                Fragment::generated(n.items.len().to_string(), self.invocation)
            } else {
                Fragment::source(
                    self.text[n.start..n.end].iter().collect(),
                    self.base + n.start,
                )
            });
        }
        match self.nodes(m, path) {
            Ok(nodes) => nodes
                .first()
                .ok_or_else(|| Failure::new(m.start, "empty capture selection"))?
                .output("code"),
            Err(e) => {
                if parts.len() < 2 {
                    return Err(e);
                }
                self.nodes(m, &parts[..parts.len() - 1].join("."))?
                    .first()
                    .ok_or_else(|| Failure::new(m.start, "empty capture selection"))?
                    .output(last)
            }
        }
    }
    fn rule(&mut self, name: &str, p: usize) -> Result<Match, Failure> {
        let key = (name.to_owned(), p);
        if self.active.contains(&key) {
            return self.error(p, format!("left recursion in syntax rule `{name}`"));
        }
        if self.depth >= 96 {
            return self.error(p, "syntax nesting budget exhausted");
        }
        self.active.insert(key.clone());
        self.depth += 1;
        let result = (|| {
            let r = field(field(&self.grammar.data, "rules")?, name)?.clone();
            let mut m = self.match_pattern(field(&r, "pattern")?, p)?;
            if let Some(a) = r.get("equal") {
                for pair in array(a)? {
                    let pair = array(pair)?;
                    let (l, r) = (text(&pair[0])?, text(&pair[1])?);
                    let (a, b) = (self.lookup(&m, l)?, self.lookup(&m, r)?);
                    if a.text != b.text {
                        return self.error(
                            m.end,
                            format!("{l} `{}` does not match {r} `{}`", a.text, b.text),
                        );
                    }
                }
            }
            if let Some(a) = r.get("distinct") {
                for path in array(a)? {
                    let path = text(path)?;
                    let nodes = self.nodes(&m, path)?;
                    let values: Vec<_> = nodes
                        .iter()
                        .map(|n| n.output("code").map(|f| f.text))
                        .collect::<Result<_, _>>()?;
                    if values.iter().collect::<BTreeSet<_>>().len() != values.len() {
                        return self.error(m.end, format!("duplicate entry in `{path}`"));
                    }
                }
            }
            if let Some(a) = r.get("members") {
                for pair in array(a)? {
                    let pair = array(pair)?;
                    let (selected, allowed) = (text(&pair[0])?, text(&pair[1])?);
                    let values: BTreeSet<_> = self
                        .nodes(&m, allowed)?
                        .iter()
                        .map(|n| n.output("code").map(|f| f.text))
                        .collect::<Result<_, _>>()?;
                    let bad = self.nodes(&m, selected)?.into_iter().find_map(|n| {
                        match n.output("code") {
                            Ok(f) if !values.contains(&f.text) => Some((n.start, f.text)),
                            _ => None,
                        }
                    });
                    if let Some((p, v)) = bad {
                        return self.error(p, format!("`{v}` is not declared in `{allowed}`"));
                    }
                }
            }
            if let Some(e) = r.get("emit") {
                match e {
                    Json::Object(o) => {
                        for (k, v) in o {
                            let f = self.template(v, &m)?;
                            m.outputs.insert(k.clone(), f);
                        }
                    }
                    _ => {
                        let f = self.template(e, &m)?;
                        m.outputs.insert("code".into(), f);
                    }
                }
            }
            self.engine.trace.push(obj([
                ("rule", string(name)),
                ("start", integer(self.base + m.start)),
                ("end", integer(self.base + m.end)),
                ("library", string(self.grammar.path.to_string_lossy())),
            ]));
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
    fn condition(&self, e: &Json, m: &Match) -> Result<bool, Failure> {
        if let Some(p) = e.get("eq") {
            let p = array(p)?;
            return Ok(self.lookup(m, text(&p[0])?)?.text == self.lookup(m, text(&p[1])?)?.text);
        }
        if let Some(n) = e.get("not") {
            return Ok(!self.condition(n, m)?);
        }
        for (k, identity) in [("or", false), ("and", true)] {
            if let Some(a) = e.get(k) {
                for c in array(a)? {
                    let b = self.condition(c, m)?;
                    if b != identity {
                        return Ok(b);
                    }
                }
                return Ok(identity);
            }
        }
        Err(Failure::new(m.start, "unknown template condition"))
    }
    fn template(&mut self, t: &Json, m: &Match) -> Result<Fragment, Failure> {
        self.template_steps += 1;
        if self.template_steps > 100_000 {
            return self.error(m.start, "syntax template budget exhausted");
        }
        let mut out = Fragment::default();
        match t {
            Json::Array(a) => {
                for t in a {
                    out.append(&self.template(t, m)?)
                }
            }
            Json::Object(_) => {
                if let Some(trim) = t.get("trim") {
                    out = self.template(trim, m)?;
                    let chars = t.get_str("characters").unwrap_or(" ");
                    let n = out
                        .text
                        .trim_end_matches(|c| chars.contains(c))
                        .chars()
                        .count();
                    out.text = slice(&out.text, 0, n);
                    out.origins.truncate(n);
                    out.copied.truncate(n);
                } else if let Some(path) = t.get_str("each") {
                    let items = self
                        .nodes(m, path)?
                        .first()
                        .ok_or_else(|| Failure::new(m.start, "empty sequence"))?
                        .items
                        .clone();
                    let mut first = true;
                    for (index, item) in items.into_iter().enumerate() {
                        let mut c = BTreeMap::new();
                        for (k, n) in [("index", index), ("next", index + 1)] {
                            c.insert(
                                k.into(),
                                Match {
                                    start: item.start,
                                    end: item.end,
                                    value: Fragment::generated(n.to_string(), self.invocation),
                                    ..Match::default()
                                },
                            );
                        }
                        c.insert(t.get_str("as").unwrap_or("item").into(), item);
                        let local = Self::context(m, c);
                        if !t
                            .get("where")
                            .map(|e| self.condition(e, &local))
                            .transpose()?
                            .unwrap_or(true)
                        {
                            continue;
                        }
                        if !first {
                            out.append(&Fragment::generated(
                                t.get_str("join").unwrap_or("").into(),
                                self.invocation,
                            ))
                        }
                        out.append(&self.template(field(t, "emit")?, &local)?);
                        first = false;
                    }
                } else if let Some(bindings) = t.get("let") {
                    let mut local = m.clone();
                    for (name, e) in bindings
                        .as_object()
                        .ok_or_else(|| Failure::new(m.start, "invalid let bindings"))?
                    {
                        let sequence = self
                            .nodes(&local, text(field(e, "select")?)?)?
                            .first()
                            .ok_or_else(|| Failure::new(m.start, "empty selection"))?
                            .to_owned()
                            .clone();
                        let mut items = vec![];
                        for item in &sequence.items {
                            let context = Self::context(
                                &local,
                                BTreeMap::from([(
                                    e.get_str("as").unwrap_or("item").into(),
                                    item.clone(),
                                )]),
                            );
                            if e.get("where")
                                .map(|e| self.condition(e, &context))
                                .transpose()?
                                .unwrap_or(true)
                            {
                                items.push(item.clone())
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
                    out = self.template(field(t, "emit")?, &local)?;
                } else if let Some(e) = t.get("if") {
                    let key = if self.condition(e, m)? {
                        "then"
                    } else {
                        "else"
                    };
                    out = self.template(t.get(key).unwrap_or(&Json::Str(String::new())), m)?;
                } else {
                    return Err(Failure::new(m.start, "unknown template operation"));
                }
            }
            Json::Str(t) => {
                let mut rest = t.as_str();
                while let Some(a) = rest.find("${") {
                    let Some(b) = rest[a + 2..].find('}') else {
                        break;
                    };
                    out.append(&Fragment::generated(rest[..a].into(), self.invocation));
                    let key = &rest[a + 2..a + 2 + b];
                    let part = if let Some(k) = key.strip_prefix('@') {
                        Fragment::generated(
                            text(field(field(&self.grammar.data, "helpers")?, k)?)?.into(),
                            self.invocation,
                        )
                    } else if let Some(k) = key.strip_prefix('!') {
                        if !self.fresh.contains_key(key) {
                            let n = self.engine.fresh(k);
                            self.fresh.insert(key.into(), n);
                        }
                        Fragment::generated(self.fresh[key].clone(), self.invocation)
                    } else {
                        self.lookup(m, key)?
                    };
                    out.append(&part);
                    rest = &rest[a + 3 + b..];
                }
                out.append(&Fragment::generated(rest.into(), self.invocation));
            }
            _ => return Err(Failure::new(m.start, "invalid template")),
        }
        if out.origins.len() > 1_000_000 {
            return self.error(m.start, "syntax output budget exhausted");
        }
        Ok(out)
    }
    fn match_pattern(&mut self, v: &Json, mut p: usize) -> Result<Match, Failure> {
        self.steps += 1;
        if self.steps > 100_000 {
            return self.error(p, "syntax matching budget exhausted");
        }
        let start = p;
        match v {
            Json::Str(s) => {
                p = self.ws(p);
                if !starts(&self.text, p, s) {
                    return self.error(p, format!("expected `{s}`"));
                }
                Ok(Match {
                    start: p,
                    end: p + s.chars().count(),
                    value: Fragment::source(s.clone(), self.base + p),
                    ..Match::default()
                })
            }
            Json::Array(a) => {
                let mut m = Match {
                    start,
                    ..Match::default()
                };
                for c in a {
                    let n = self.match_pattern(c, p)?;
                    p = n.end;
                    m.value.append(&n.output("code")?);
                    for (k, v) in &n.captures {
                        if m.captures.insert(k.clone(), v.clone()).is_some() {
                            return Err(Failure::new(p, format!("duplicate capture `{k}`")));
                        }
                    }
                    m.items.push(n);
                }
                m.end = p;
                Ok(m)
            }
            Json::Object(_) => {
                if let Some(name) = v.get_str("capture") {
                    let item = self.match_pattern(field(v, "of")?, p)?;
                    return Ok(Match {
                        start: item.start,
                        end: item.end,
                        value: item.output("code")?,
                        captures: BTreeMap::from([(name.into(), item)]),
                        ..Match::default()
                    });
                }
                if let Some(name) = v.get_str("ref") {
                    return self.rule(name, p);
                }
                if let Some(regex) = v.get_str("regex") {
                    if v.get_bool("skip").unwrap_or(true) {
                        p = self.ws(p)
                    }
                    let Some(end) = self.grammar.lexers[regex].matches(&self.text, p) else {
                        return self.error(
                            p,
                            format!("expected {}", v.get_str("label").unwrap_or(regex)),
                        );
                    };
                    return Ok(Match {
                        start: p,
                        end,
                        value: Fragment::source(self.text[p..end].iter().collect(), self.base + p),
                        ..Match::default()
                    });
                }
                if let Some(a) = v.get("choice") {
                    for c in array(a)? {
                        match self.match_pattern(c, p) {
                            Ok(m) => return Ok(m),
                            Err(e) if e.recoverable => (),
                            Err(e) => return Err(e),
                        }
                    }
                    return Err(self.farthest.clone());
                }
                if let Some(c) = v.get("many") {
                    let mut items = vec![];
                    loop {
                        let item = match self.match_pattern(c, p) {
                            Ok(item) => item,
                            Err(e) if e.recoverable => break,
                            Err(e) => return Err(e),
                        };
                        if item.end == p {
                            return self.error(p, "repeated syntax must consume input");
                        }
                        p = item.end;
                        items.push(item);
                    }
                    if items.len() < v.get_u64("min").unwrap_or(0) as usize {
                        return Err(self.farthest.clone());
                    }
                    let mut value = Fragment::default();
                    for (i, item) in items.iter().enumerate() {
                        if i > 0 {
                            value.append(&Fragment::generated(
                                v.get_str("join").unwrap_or(", ").into(),
                                self.invocation,
                            ))
                        }
                        value.append(&item.output("code")?)
                    }
                    return Ok(Match {
                        start,
                        end: p,
                        value,
                        items,
                        ..Match::default()
                    });
                }
                if let Some(c) = v.get("quote") {
                    let item = self.match_pattern(c, p)?;
                    let mut s = item.output("code")?.text;
                    if v.get_bool("strip").unwrap_or(false) {
                        s = slice(&s, 1, s.chars().count().saturating_sub(1))
                    }
                    if v.get_str("decode") == Some("html") {
                        s = decode_html(&s)
                    }
                    return Ok(Match {
                        start: item.start,
                        end: item.end,
                        value: Fragment::generated(
                            string(s).to_canonical(),
                            self.base + item.start,
                        ),
                        ..Match::default()
                    });
                }
                if v.get("host").is_some() {
                    p = self.ws(p);
                    if self.text.get(p) != Some(&'{') {
                        return self.error(p, "expected `{` opening embedded Cinch");
                    }
                    let end = host_end(&self.text, p)?;
                    let value = self.engine.expand_region(&self.text[p + 1..end], self.base + p + 1)?;
                    return Ok(Match {
                        start: p,
                        end: end + 1,
                        value,
                        ..Match::default()
                    });
                }
                Err(Failure::new(p, "unknown grammar pattern"))
            }
            _ => Err(Failure::new(p, "invalid grammar pattern")),
        }
    }
}
fn word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}
fn identifier(t: &[char], p: usize) -> Option<(String, usize)> {
    if !t.get(p).is_some_and(|c| c.is_ascii_lowercase()) {
        return None;
    }
    let mut q = p + 1;
    while t.get(q).is_some_and(|c| word(*c) || *c == '-') {
        q += 1
    }
    Some((t[p..q].iter().collect(), q))
}
fn invocation(t: &[char], p: usize) -> Option<(String, usize)> {
    if p > 0 && (word(t[p - 1]) || t[p - 1] == '.') {
        return None;
    }
    let (s, q) = identifier(t, p)?;
    starts(t, q, "!{").then_some((s, q + 2))
}
#[derive(Clone, Debug)]
pub struct Engine {
    pub source: String,
    pub path: PathBuf,
    pub grammars: BTreeMap<String, Rc<Grammar>>,
    pub imports: Vec<Json>,
    pub runtime_imports: Vec<String>,
    pub trace: Vec<Json>,
    masked: String,
    counter: usize,
    expansions: usize,
    identifiers: BTreeSet<String>,
}
impl Engine {
    pub fn new(source: String, path: &Path) -> Result<Self, Failure> {
        if source.chars().count() > 1_000_000 {
            return Err(Failure::new(0, "syntax input budget exhausted"));
        }
        let path = if path.exists() {
            path.canonicalize()?
        } else {
            let parent = path.parent().unwrap_or(Path::new(".")).canonicalize()?;
            parent.join(path.file_name().unwrap())
        };
        let t: Vec<_> = source.chars().collect();
        let mut identifiers = BTreeSet::new();
        let mut q = 0;
        while q < t.len() {
            if t[q].is_ascii_alphabetic() || t[q] == '_' {
                let start = q;
                q += 1;
                while t.get(q).is_some_and(|c| word(*c) || *c == '-') {
                    q += 1
                }
                identifiers.insert(t[start..q].iter().collect());
            } else {
                q += 1
            }
        }
        let mut e = Self {
            masked: source.clone(),
            source,
            path,
            grammars: BTreeMap::new(),
            imports: vec![],
            runtime_imports: vec![],
            trace: vec![],
            counter: 0,
            expansions: 0,
            identifiers,
        };
        let (mut p, mut modules) = (0, 0);
        let mut edits = vec![];
        while p < t.len() {
            if p == 0 || t[p - 1] == '\n' {
                let mut q = p;
                while t.get(q).is_some_and(|c| matches!(c, ' ' | '\t' | '\r')) {
                    q += 1
                }
                let end = t[q..]
                    .iter()
                    .position(|c| *c == '\n')
                    .map(|n| q + n)
                    .unwrap_or(t.len());
                let line: String = t[q..end].iter().collect();
                if let Some(rest) = line.strip_prefix("import syntax \"") {
                    if let Some((relative, tail)) = rest.split_once('"') {
                        if let Some(alias) = tail.trim().strip_prefix("as ") {
                            let alias = alias.trim();
                            let chars: Vec<_> = alias.chars().collect();
                            if identifier(&chars, 0).is_some_and(|(_, n)| n == chars.len()) {
                                if e.grammars.contains_key(alias) {
                                    return Err(Failure::new(
                                        p,
                                        format!("duplicate syntax import `{alias}`"),
                                    ));
                                }
                                let g = Rc::new(Grammar::load(
                                    &e.path.parent().unwrap().join(relative),
                                )?);
                                let bytes = fs::read(&g.path)?;
                                e.imports.push(obj([
                                    ("alias", string(alias)),
                                    ("path", string(g.path.to_string_lossy())),
                                    ("hash", string(sha256::digest(&bytes))),
                                ]));
                                e.grammars.insert(alias.into(), g);
                                edits.push((p, end));
                                p = end;
                                continue;
                            }
                        }
                    }
                }
                if let Some(rest) = line.strip_prefix("import ") {
                    let rest = rest.strip_prefix("stage ").unwrap_or(rest);
                    if rest.chars().next().is_some_and(|c| c.is_ascii_uppercase()) {
                        let name: String =
                            rest.chars().take_while(|c| word(*c) || *c == '.').collect();
                        e.runtime_imports.push(name);
                        p = q + line.chars().count() - rest.chars().count()
                            + rest.chars().take_while(|c| word(*c) || *c == '.').count();
                        continue;
                    }
                }
                if line.strip_prefix("module").is_some_and(|s| {
                    s.chars().next().is_some_and(char::is_whitespace)
                        && s.trim_start()
                            .chars()
                            .next()
                            .is_some_and(|c| c.is_ascii_uppercase())
                }) {
                    modules += 1
                }
            }
            if let Some((alias, start)) = invocation(&t, p) {
                if let Some(g) = e.grammars.get(&alias).cloned() {
                    let state = (
                        e.counter,
                        e.expansions,
                        e.identifiers.clone(),
                        e.trace.len(),
                    );
                    let entry = text(field(&g.data, "entry")?)?.to_owned();
                    let mut parser = Parser::new(&mut e, g, &t[start..], start, p);
                    let m = parser
                        .rule(&entry, 0)
                        .map_err(|er| er.context(start, &alias))?;
                    e.counter = state.0;
                    e.expansions = state.1;
                    e.identifiers = state.2;
                    e.trace.truncate(state.3);
                    p = start + m.end;
                    continue;
                }
            }
            p = skip_host_token(&t, p)?.unwrap_or(p + 1);
        }
        if modules > 1 && !e.imports.is_empty() {
            return Err(Failure::new(0,"syntax imports currently require one module per source file; module scope must not leak"));
        }
        let mut masked = t;
        for (a, b) in edits {
            for c in &mut masked[a..b] {
                if *c != '\n' {
                    *c = ' '
                }
            }
        }
        e.masked = masked.iter().collect();
        Ok(e)
    }
    fn fresh(&mut self, label: &str) -> String {
        loop {
            self.counter += 1;
            let n = format!("__syntax_{}_{label}", self.counter);
            if self.identifiers.insert(n.clone()) {
                return n;
            }
        }
    }
    fn expand_region(&mut self, t: &[char], base: usize) -> Result<Fragment, Failure> {
        let (mut p, mut copied_start) = (0, 0);
        let mut out = Fragment::default();
        while p < t.len() {
            if let Some(end) = skip_host_token(&t, p)? {
                p = end;
                continue;
            }
            if let Some((alias, start)) = invocation(&t, p) {
                if let Some(g) = self.grammars.get(&alias).cloned() {
                    if self.source.contains("#[no-macros]")
                        || self.source.contains("#[profile(\"jpl\")]")
                    {
                        return Err(Failure::new(
                            base + p,
                            "external syntax expansion is refused under no-macros policy",
                        ));
                    }
                    self.expansions += 1;
                    if self.expansions > 256 {
                        return Err(Failure::new(base + p, "syntax expansion budget exhausted"));
                    }
                    let entry = text_field(&g.data, "entry")?.to_owned();
                    let mut parser = Parser::new(self, g, &t[start..], base + start, base + p);
                    let m = parser
                        .rule(&entry, 0)
                        .map_err(|er| er.context(base + start, &alias))?;
                    out.append(&Fragment::source(
                        t[copied_start..p].iter().collect(),
                        base + copied_start,
                    ));
                    out.append(&m.output("code")?);
                    p = start + m.end;
                    copied_start = p;
                    continue;
                }
            }
            p += 1;
        }
        out.append(&Fragment::source(
            t[copied_start..].iter().collect(),
            base + copied_start,
        ));
        Ok(out)
    }
    pub fn expand(&mut self) -> Result<Expansion, Failure> {
        let masked: Vec<_> = self.masked.chars().collect();
        let fragment = self.expand_region(&masked, 0)?;
        if fragment.origins.len() > 1_000_000 {
            return Err(Failure::new(0, "syntax output budget exhausted"));
        }
        Ok(Expansion {
            source: self.source.clone(),
            fragment,
            imports: self.imports.clone(),
            trace: self.trace.clone(),
        })
    }
}
fn text_field<'a>(v: &'a Json, k: &str) -> Result<&'a str, Failure> {
    text(field(v, k)?)
}
#[derive(Clone, Debug)]
pub struct Expansion {
    pub source: String,
    pub fragment: Fragment,
    pub imports: Vec<Json>,
    pub trace: Vec<Json>,
}
impl Expansion {
    pub fn original_position(&self, line: usize, character: usize) -> (usize, usize) {
        let offset = utf16_offset(&self.fragment.text, line, character);
        let origin = self
            .fragment
            .origins
            .get(offset.min(self.fragment.origins.len().saturating_sub(1)))
            .copied()
            .unwrap_or(0);
        utf16_position(&self.source, origin)
    }
    pub fn generated_position(&self, line: usize, character: usize) -> Option<(usize, usize)> {
        let origin = utf16_offset(&self.source, line, character);
        self.fragment
            .origins
            .iter()
            .zip(&self.fragment.copied)
            .position(|(o, c)| *o == origin && *c)
            .map(|p| utf16_position(&self.fragment.text, p))
    }
    pub fn manifest(&self) -> Json {
        obj([
            ("version", integer(1)),
            ("imports", Json::Array(self.imports.clone())),
            ("trace", Json::Array(self.trace.clone())),
            (
                "origins",
                Json::Array(self.fragment.origins.iter().map(|n| integer(*n)).collect()),
            ),
            (
                "copied",
                Json::Array(
                    self.fragment
                        .copied
                        .iter()
                        .map(|n| Json::Bool(*n))
                        .collect(),
                ),
            ),
        ])
    }
}
pub fn utf16_position(text: &str, offset: usize) -> (usize, usize) {
    let (mut line, mut column) = (0, 0);
    for c in text.chars().take(offset) {
        if c == '\n' {
            line += 1;
            column = 0
        } else {
            column += c.len_utf16()
        }
    }
    (line, column)
}
pub fn utf16_offset(text: &str, line: usize, character: usize) -> usize {
    let mut lines = text.split_inclusive('\n');
    let prefix = lines
        .by_ref()
        .take(line)
        .map(|s| s.chars().count())
        .sum::<usize>();
    let (mut units, mut count) = (0, 0);
    for c in lines.next().unwrap_or("").chars() {
        if units >= character {
            break;
        }
        units += c.len_utf16();
        count += 1;
    }
    prefix + count
}
// WHATWG HTML5 character-reference names, vendored from
// https://html.spec.whatwg.org/entities.json (including legacy no-semicolon names).
fn decode_html(s: &str) -> String {
    use std::sync::LazyLock;
    static ENTITIES: LazyLock<Json> = LazyLock::new(|| {
        json::parse(include_str!("html-entities.json")).expect("vendored HTML entity data")
    });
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
                // HTML5's legacy numeric reference replacements are Windows-1252.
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
                    out.push(char::from_u32(n).unwrap());
                }
                rest = &rest[end + usize::from(rest.as_bytes().get(end) == Some(&b';'))..];
                continue;
            }
        }
        // Names are ASCII and at most 32 bytes. Prefer the longest declared name.
        let end = 1 + rest[1..]
            .bytes()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == b';')
            .take(32)
            .count();
        let mut found = false;
        for n in (2..=end).rev() {
            if let Some(value) = ENTITIES.get_str(&rest[..n]) {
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

#[cfg(test)]
mod compatibility_tests {
    use super::*;
    #[test]
    fn html5_named_numeric_and_legacy_entities() {
        assert_eq!(
            decode_html(
                "&CounterClockwiseContourIntegral; &NotEqualTilde; &copy without semicolon"
            ),
            "∳ ≂\u{338} © without semicolon"
        );
        assert_eq!(
            decode_html("&#x1f98a; &#128; &#0; &#xD800; &#x110000; &#1; &unknown;"),
            "🦊 € � � �  &unknown;"
        );
    }
    #[test]
    fn utf16_offsets_stop_at_the_requested_line() {
        assert_eq!(utf16_offset("🦊abc\nsecond", 0, 100), 5);
        assert_eq!(utf16_offset("🦊abc\nsecond", 1, 2), 7);
    }
    #[test]
    fn malformed_templates_cannot_hide_in_optional_grammar() {
        let scratch = crate::Scratch::new("syntax-fatal-template").unwrap();
        fs::write(scratch.path.join("bad.json"), r#"{"version":1,"entry":"root","rules":{"root":{"pattern":[{"many":{"ref":"piece"}},"}"],"emit":"fallback"},"piece":{"pattern":"x","emit":"${missing}"}}}"#).unwrap();
        let error = Engine::new(
            "import syntax \"bad.json\" as bad\nbad!{x}".into(),
            &scratch.path.join("T.cinch"),
        )
        .and_then(|mut e| e.expand())
        .unwrap_err();
        assert!(error.message.contains("unknown capture"), "{error}");
    }
    #[test]
    fn canonical_library_expansions() {
        let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../experiments/malleable-syntax");
        for (name, body, expected) in [
            (
                "once",
                "once!{{f x} as y in {y + y}}",
                "(let __syntax_1_once = (f x) in let y = __syntax_1_once in (y + y))",
            ),
            (
                "html",
                "html!{<p>A &amp; 🦊</p>}",
                "(Ui.fragment [(Ui.element \"p\" [] [(Ui.text \"A & 🦊\")])])",
            ),
        ] {
            let source =
                format!("import syntax \"../syntax/{name}.syntax.json\" as {name}\n{body}");
            let expanded = Engine::new(source, &here.join("examples/Canonical.cinch"))
                .and_then(|mut e| e.expand())
                .unwrap();
            assert_eq!(expanded.fragment.text.lines().last(), Some(expected));
        }
    }
}
