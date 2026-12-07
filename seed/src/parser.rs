//! Recursive-descent parser for the draft 0.2 surface subset, with the
//! infix-chain fixity pass described in the grammar chapter.
//!
//! The input must be a layout-processed token stream (see [`crate::layout`]).
//! Parsing records infix chains as [`Term::Infix`]; a fixity pass over the
//! whole parsed module then resolves them, so fixity declaration order does
//! not matter within a module. `$` needs no declaration: it is reserved
//! right-associative application looser than every ordinary operator.

use crate::ast::*;
use crate::lexer::{Span, Tok, Token};
use crate::{Error, Result};
use std::collections::BTreeMap;

// ---------------------------------------------------------------- fixities

/// Fixity of an operator: associativity and precedence 0 through 9.
pub type Fixity = (Assoc, u8);

/// Operator fixities visible to one module: imported declarations plus the
/// module's own, which shadow the imported ones.
#[derive(Clone, Debug, Default)]
pub struct FixityTable {
    // An exported operator without a fixity still shadows an inherited
    // operator of the same spelling. It may be used in prefix form only.
    map: BTreeMap<String, Option<Fixity>>,
}

impl FixityTable {
    pub fn new() -> Self {
        FixityTable { map: BTreeMap::new() }
    }

    /// Fixity of `op` if it is declared.
    pub fn get(&self, op: &str) -> Option<Fixity> {
        self.map.get(op).copied().flatten()
    }

    /// Declare `op`'s fixity. Redeclaring the same fixity is accepted;
    /// a conflicting redeclaration is an error.
    pub fn insert(&mut self, op: &str, assoc: Assoc, prec: u8) -> Result<()> {
        if prec > 9 {
            return Err(Error::plain(format!(
                "fixity precedence {prec} is out of range; precedences run from 0 to 9"
            )));
        }
        match self.map.get(op) {
            Some(&Some((a, p))) if (a, p) == (assoc, prec) => Ok(()),
            Some(&Some((a, p))) => Err(Error::plain(format!(
                "conflicting fixity declarations for `{op}`: already {a:?} {p}, now {assoc:?} {prec}"
            ))),
            None | Some(None) => {
                self.map.insert(op.to_string(), Some((assoc, prec)));
                Ok(())
            }
        }
    }

    /// Merge two tables; entries of `other` shadow entries of `self`.
    pub fn merge(&self, other: &FixityTable) -> FixityTable {
        let mut map = self.map.clone();
        for (k, v) in &other.map {
            map.insert(k.clone(), *v);
        }
        FixityTable { map }
    }
}

/// One parsed signature block item: an associated type member, a
/// method signature, a method's default equation, or a class law
/// declaration.
enum SigItem {
    Member(Decl),
    Method((Name, Type)),
    Default(Equation),
    Law((Name, Type)),
}

/// The declared name of a signature's type member.
fn sig_member_name(d: &Decl) -> Name {
    match d {
        Decl::OpaqueType(o) => o.name.clone(),
        Decl::Data(t) => t.name.clone(),
        Decl::TypeFamily(tf) => tf.name.clone(),
        Decl::DataFamily(df) => df.name.clone(),
        Decl::Record(r) | Decl::Codata(r) => r.name.clone(),
        Decl::Signature(s) => s.name.clone(),
        Decl::Attributed { inner, .. } => sig_member_name(inner),
        other => {
            let _ = other;
            Name::new("_", Span::new(0, 0))
        }
    }
}

/// A parsed module together with the fixity table for parsing the next one.
#[derive(Debug)]
pub struct ParsedModule {
    pub module: Module,
    pub fixities: FixityTable,
}

/// A parsed source file: one or more modules (the staging slice allows any
/// number of `module` blocks per file), plus each module's merged fixity
/// table.
#[derive(Debug)]
pub struct ParsedModules {
    pub modules: Vec<Module>,
    /// Per-module fixity tables (imported declarations plus the module's
    /// own), keyed by module name.
    pub fixities: std::collections::HashMap<String, FixityTable>,
    /// Only exported operators, with their defining module's fixities.
    /// Importers must not receive this module's private parsing context.
    pub exported_fixities: std::collections::HashMap<String, FixityTable>,
}

/// Parse one module from a layout-processed token stream. `imported` holds the
/// fixities visible through imports; the module's own fixity declarations
/// belong to operators declared here. Importers cannot redeclare them.
pub fn parse_module(tokens: &[Token], imported: &FixityTable) -> Result<ParsedModule> {
    let mut p = Parser::new(tokens);
    let mut module = p.parse_module_decl()?;
    p.expect_eof()?;
    let own = owned_fixities(&module, &p.own_fixities)?;
    let fixities = imported.merge(&own);
    resolve_module(&mut module, &fixities)?;
    Ok(ParsedModule { module, fixities })
}

/// Parse a whole source file: `program = { module_decl }` (the staging
/// slice supersedes the one-module-per-file rule). Each module resolves its
/// infix chains with `base` plus the fixities of the modules it imports
/// (`tables`) plus its own; modules of the same file see each other's
/// fixities when they import each other.
pub fn parse_modules(
    tokens: &[Token],
    base: &FixityTable,
    tables: &std::collections::HashMap<String, FixityTable>,
) -> Result<ParsedModules> {
    resolve_fixity_headers(fixity_headers(tokens)?, base, tables)
}

pub(crate) fn resolve_fixity_headers(
    modules: Vec<(Module, FixityTable)>,
    base: &FixityTable,
    tables: &std::collections::HashMap<String, FixityTable>,
) -> Result<ParsedModules> {
    let exported_fixities = export_fixity_headers(&modules, tables)?;
    let implicit = exported_fixities.get("Prelude").unwrap_or(base);
    let mut out = Vec::new();
    let mut fixities = std::collections::HashMap::new();
    for (mut module, own) in modules {
        let mut table = implicit.clone();
        for imp in &module.imports {
            let name = imp.path.parts().join(".");
            if let Some(t) = exported_fixities.get(&name).or_else(|| tables.get(&name)) {
                table = table.merge(&import_fixities(imp, t, false));
            }
        }
        table = table.merge(&own);
        resolve_module(&mut module, &table)?;
        fixities.insert(module.name.text.clone(), table);
        out.push(module);
    }
    Ok(ParsedModules { modules: out, fixities, exported_fixities })
}

/// Parse declarations without resolving operator chains. The base loader
/// uses these headers to discover the facade's inherited fixities before
/// parsing any family member's body.
pub fn fixity_headers(tokens: &[Token]) -> Result<Vec<(Module, FixityTable)>> {
    let mut p = Parser::new(tokens);
    let mut modules = Vec::new();
    while !p.at(&Tok::Eof) {
        let module = p.parse_module_decl()?;
        let own = owned_fixities(&module, &std::mem::take(&mut p.own_fixities))?;
        modules.push((module, own));
    }
    Ok(modules)
}

fn is_operator_spelling(name: &str) -> bool {
    name.chars().next().is_some_and(|c| "!#$%&*+./<=>?@\\^|-~:".contains(c))
}

fn declared_operators(decl: &Decl, out: &mut FixityTable) {
    let mut add = |name: &Name| {
        if is_operator_spelling(&name.text) {
            out.map.entry(name.text.clone()).or_insert(None);
        }
    };
    match decl {
        Decl::ValueSig { name, .. } => add(name),
        Decl::Equation { eq, .. } => add(&eq.name),
        Decl::Signature(s) => for (name, _) in &s.methods { add(name); },
        Decl::Foreign(f) if f.is_import => add(&f.name),
        Decl::Prim(p) => add(&p.name),
        Decl::Effect(e) => for (name, _) in &e.ops { add(name); },
        Decl::Attributed { inner, .. } => declared_operators(inner, out),
        _ => {}
    }
}

fn owned_fixities(module: &Module, declared: &FixityTable) -> Result<FixityTable> {
    let mut own = FixityTable::new();
    for decl in &module.decls { declared_operators(decl, &mut own); }
    for op in declared.map.keys() {
        if !own.map.contains_key(op) {
            let span = module.decls.iter().find_map(|d| match d {
                Decl::Fixity(f) => f.ops.iter().find(|n| n.text == *op).map(|n| n.span),
                _ => None,
            }).unwrap_or(module.span);
            return Err(Error::at(span, format!(
                "only the module declaring operator `{op}` may declare its fixity; an importer must inherit it"
            )));
        }
    }
    Ok(own.merge(declared))
}

fn import_qualifier(imp: &Import) -> String {
    imp.alias.as_ref().map(|n| n.text.clone()).unwrap_or_else(|| {
        imp.path.parts().last().copied().unwrap_or("").to_string()
    })
}

fn import_fixities(imp: &Import, source: &FixityTable, qualified: bool) -> FixityTable {
    if !qualified && imp.alias.is_some() && imp.members.is_empty() {
        return FixityTable::new();
    }
    if imp.members.is_empty() {
        if imp.hidden.is_empty() { return source.clone(); }
        let mut rest = source.clone();
        for name in &imp.hidden { rest.map.remove(&name.text); }
        return rest;
    }
    let mut selected = FixityTable::new();
    for item in &imp.members {
        if let Some(fix) = source.map.get(&item.name.text) {
            let local = item.as_name.as_ref().unwrap_or(&item.name);
            if is_operator_spelling(&local.text) { selected.map.insert(local.text.clone(), *fix); }
        }
    }
    selected
}

pub fn export_fixity_headers<'a>(
    modules: impl IntoIterator<Item = &'a (Module, FixityTable)>,
    external: &std::collections::HashMap<String, FixityTable>,
) -> Result<std::collections::HashMap<String, FixityTable>> {
    fn publish(
        name: &str, modules: &std::collections::HashMap<&str, &(Module, FixityTable)>,
        external: &std::collections::HashMap<String, FixityTable>,
        done: &mut std::collections::HashMap<String, FixityTable>, active: &mut Vec<String>,
    ) -> Result<FixityTable> {
        if let Some(table) = done.get(name) { return Ok(table.clone()); }
        let Some((module, own)) = modules.get(name).copied() else {
            return Ok(external.get(name).cloned().unwrap_or_default());
        };
        if active.iter().any(|n| n == name) {
            // The module loader/checker diagnoses import cycles. No
            // inherited fact is invented to break one during parsing.
            return Ok(FixityTable::new());
        }
        active.push(name.to_string());
        let mut views = Vec::new();
        let mut visible = FixityTable::new();
        for imp in &module.imports {
            let source = publish(&imp.path.parts().join("."), modules, external, done, active)?;
            visible = visible.merge(&import_fixities(imp, &source, false));
            views.push((imp, source));
        }
        visible = visible.merge(own);
        let exports: Vec<&ExportItem> = module.decls.iter().filter_map(|d| match d {
            Decl::Export(e) => Some(e.items.iter()), _ => None,
        }).flatten().collect();
        // An explicit export may name an operator from the implicit Prelude.
        // Carry its owner's fact just as an explicit import would. Delay this
        // lookup until needed so the Prelude's own dependencies do not acquire
        // a spurious cycle back through its facade.
        if name != "Prelude" && exports.iter().any(|item| match item {
            ExportItem::Name(n) => is_operator_spelling(&n.text) && !visible.map.contains_key(&n.text),
            _ => false,
        }) {
            let implicit = publish("Prelude", modules, external, done, active)?;
            visible = implicit.merge(&visible);
        }
        let mut surface = if exports.is_empty() { own.clone() } else { FixityTable::new() };
        for item in exports {
            match item {
                ExportItem::Name(n) => if let Some(f) = visible.map.get(&n.text) {
                    surface.map.insert(n.text.clone(), *f);
                },
                ExportItem::Member(path) => {
                    let parts = path.parts();
                    let qualifier = parts[..parts.len() - 1].join(".");
                    let local = parts[parts.len() - 1];
                    for (imp, source) in &views {
                        if import_qualifier(imp) == qualifier {
                            if let Some(f) = import_fixities(imp, source, true).map.get(local) {
                                surface.map.insert(local.to_string(), *f);
                            }
                        }
                    }
                }
                ExportItem::Module(n) => for (imp, source) in &views {
                    if imp.path.parts().join(".") == n.text || import_qualifier(imp) == n.text {
                        surface = surface.merge(&import_fixities(imp, source, true));
                    }
                },
            }
        }
        active.pop();
        done.insert(name.to_string(), surface.clone());
        Ok(surface)
    }
    let mut by_name = std::collections::HashMap::new();
    let mut order = Vec::new();
    for pair in modules {
        let name = pair.0.name.text.as_str();
        if let std::collections::hash_map::Entry::Vacant(entry) = by_name.entry(name) {
            entry.insert(pair);
            order.push(name);
        }
    }
    let mut done = std::collections::HashMap::new();
    for name in order {
        publish(name, &by_name, external, &mut done, &mut Vec::new())?;
    }
    Ok(done)
}

// ----------------------------------------------------------------- helpers

fn describe(tok: &Tok) -> String {
    match tok {
        Tok::Eof => "end of input".into(),
        Tok::VarId(s) => format!("identifier `{s}`"),
        Tok::ConId(s) => format!("constructor `{s}`"),
        Tok::Op(s) => format!("operator `{s}`"),
        Tok::Int(v) => format!("integer `{v}`"),
        Tok::FloatLit(_) => "a float literal".into(),
        Tok::StrLit(_) => "a string literal".into(),
        Tok::CharLit(_) => "a character literal".into(),
        Tok::SymLit(s) => format!("symbol `'{s}`"),
        Tok::TypeNameLit(s) => format!("type name `''{s}`"),
        Tok::Fragment(_) => "an inline target-IR fragment".into(),
        Tok::Tilde => "`~`".into(),
        Tok::DotDot => "`..`".into(),
        other => format!("{other:?}"),
    }
}

fn mult_name(tok: &Tok) -> Option<&'static str> {
    match tok {
        Tok::MultZero => Some("%0"),
        Tok::MultOne => Some("%1"),
        Tok::MultAff => Some("%aff"),
        Tok::MultMany => Some("%many"),
        _ => None,
    }
}

fn modifier_name(tok: &Tok) -> Option<&'static str> {
    match tok {
        Tok::Proof => Some("proof"),
        Tok::Spec => Some("spec"),
        Tok::Stage => Some("stage"),
        Tok::Corec => Some("corec"),
        Tok::Macro => Some("macro"),
        _ => None,
    }
}

/// The head of a target-vocabulary atom as a term: a bare name, so
/// `os darwin` reads as the application `os darwin` and the checker's
/// shared reading recognises the atom (`Available`, `arch`, `os`, `libc`,
/// `endian`, `word-size`, `target`, `not`).
fn atom_head(head: &str, span: Span) -> Term {
    Term::Var(VarPath { quals: Vec::new(), name: Name::new(head.to_string(), span) })
}

/// The index of the token that ends the `when` clause starting at `from`:
/// a terminator (`;`, `}`, `justify`), a further clause keyword (`when`,
/// `uses`, `immarg`), or the end of the stream. A clause spelling inside
/// a predicate, such as `arch immarg`, is still an ordinary name, so the
/// scan is only a candidate boundary and [`clause_term`] decides.
fn clause_end(toks: &[Token], from: usize) -> usize {
    for (i, token) in toks.iter().enumerate().skip(from) {
        let boundary = match &token.tok {
            Tok::Semicolon | Tok::RBrace | Tok::Eof | Tok::Justify => true,
            Tok::VarId(word) => matches!(word.as_str(), "when" | "uses" | "immarg"),
            _ => false,
        };
        if boundary {
            return i;
        }
    }
    toks.len()
}

/// The clause running from `from` to `end` as one atom application
/// (`os linux`, `not (os darwin)`), over a copy of its tokens. `target` is
/// a declaration keyword (`target rewrite`) and also the
/// `when target <triple>` atom, so the keyword is read as the atom name
/// here.
fn clause_term(toks: &[Token], from: usize, end: usize, span: Span) -> Option<Term> {
    let mut clause = toks[from..end.min(toks.len())].to_vec();
    clause.push(Token { tok: Tok::Eof, span, virtual_: false });
    for token in &mut clause {
        if matches!(token.tok, Tok::Target) {
            token.tok = Tok::VarId("target".to_string());
        }
    }
    let mut parser = Parser::new(&clause);
    match parser.parse_term() {
        Ok(term)
            if parser.at(&Tok::Eof)
                && matches!(&term, Term::App(_, arguments, _) if arguments.len() == 1) =>
        {
            Some(term)
        }
        _ => None,
    }
}

/// One `when` clause read straight from a token stream, for the module
/// scanner: a file's imports are known before it parses, so the condition
/// on an import is read here (`at` is the index of the `when` keyword) and
/// the answer is the clause with the index of the token that ends it.
/// `None` when the tokens are not one atom application; the parser reports
/// that in full when it reaches the declaration.
pub fn parse_when_clause(toks: &[Token], at: usize) -> Option<(Term, usize)> {
    let span = toks.get(at)?.span;
    let end = clause_end(toks, at + 1);
    clause_term(toks, at + 1, end, span).map(|term| (term, end))
}

struct Parser<'a> {
    toks: &'a [Token],
    pos: usize,
    own_fixities: FixityTable,
    stop_at_by: bool,
}

impl<'a> Parser<'a> {
    fn new(toks: &'a [Token]) -> Self {
        Parser { toks, pos: 0, own_fixities: FixityTable::new(), stop_at_by: false }
    }

    fn peek(&self) -> &Token {
        self.toks.get(self.pos).unwrap_or_else(|| self.toks.last().expect("empty token stream"))
    }

    fn peek_tok(&self) -> &Tok {
        &self.peek().tok
    }

    fn peek_tok_at(&self, n: usize) -> Option<&Tok> {
        self.toks.get(self.pos + n).map(|t| &t.tok)
    }

    fn at(&self, t: &Tok) -> bool {
        self.peek_tok() == t
    }

    /// Is the cursor on a `when` clause that opens a conditional
    /// declaration (`when <atom> ... <declaration>`, modules specification
    /// section 11)? `when` is contextual, so a declaration may still be
    /// named `when`; the token after it decides: a clause always names an
    /// atom of the target vocabulary, and nothing else follows `when` in
    /// a declaration position.
    fn at_when_clause(&self) -> bool {
        let clause_atom = |t: Option<&Tok>| match t {
            Some(Tok::VarId(w)) => matches!(
                w.as_str(),
                "arch" | "os" | "libc" | "endian" | "word-size" | "target" | "not"
            ),
            Some(Tok::ConId(w)) => w == "Available",
            _ => false,
        };
        matches!(self.peek_tok(), Tok::VarId(w) if w == "when") && clause_atom(self.peek_tok_at(1))
    }

    fn bump(&mut self) -> Token {
        let t = self.peek().clone();
        if self.pos < self.toks.len() {
            self.pos += 1;
        }
        t
    }

    fn err(&self, message: impl Into<String>) -> Error {
        Error::at(self.peek().span, message)
    }

    fn expect(&mut self, t: &Tok, what: &str) -> Result<Token> {
        if self.at(t) {
            Ok(self.bump())
        } else {
            Err(self.err(format!("expected {what}, found {}", describe(self.peek_tok()))))
        }
    }

    fn expect_eof(&mut self) -> Result<()> {
        if self.at(&Tok::Eof) {
            Ok(())
        } else {
            Err(self.err(format!("expected end of input, found {}", describe(self.peek_tok()))))
        }
    }

    // ------------------------------------------------------------- modules

    fn parse_module_decl(&mut self) -> Result<Module> {
        // Module header attributes (attribute annotations specification
        // section 10) sit in prefix position before the `module`
        // keyword.
        let attrs = self.parse_attr_list()?;
        let start = self.expect(&Tok::Module, "`module`")?.span;
        let path = self.parse_con_path()?;
        // `module M (x :: T, sig :: S, ...) where`: the parameter block of
        // modules specification section 1 (module parameters and
        // signatures as module arguments). Each parameter is a named
        // binding of the stated type; a `signature`-typed parameter is a
        // dictionary supplied at instantiation.
        let mut params = Vec::new();
        if self.at(&Tok::LParen) {
            self.bump();
            loop {
                let pspan = self.peek().span;
                let pname = match self.peek_tok().clone() {
                    Tok::VarId(s) | Tok::ConId(s) if s != "_" => {
                        self.bump();
                        Name::new(s, pspan)
                    }
                    t => {
                        return Err(self.err(format!(
                            "expected a module parameter name, found {}",
                            describe(&t)
                        )))
                    }
                };
                self.expect(&Tok::ColonColon, "`::` in a module parameter")?;
                let ty = self.parse_type()?;
                if params.iter().any(|p: &ParamDecl| p.name.text == pname.text) {
                    return Err(Error::at(pspan, format!("duplicate module parameter {}", pname.text)));
                }
                params.push(ParamDecl { name: pname, ty, span: pspan });
                if self.at(&Tok::Comma) {
                    self.bump();
                } else {
                    break;
                }
            }
            self.expect(&Tok::RParen, "`)` closing the module parameter list")?;
        }
        if self.at(&Tok::ColonColon) {
            return Err(self.err("module signatures are not supported in the bootstrap slice"));
        }
        self.expect(&Tok::Where, "`where`")?;
        let decls = self.parse_block_items("the declaration block", |p| p.parse_declaration())?;
        // Signature type members are declared ahead of the signature so
        // its method types resolve them (decision D65).
        let decls = crate::ast::splice_sig_members(decls);
        let name = Name::new(path.parts().join("."), start);
        let decls = crate::derive::expand_deriving(&name.text, decls)?;
        let decls = Self::expand_axiom_decls(decls);
        let mut imports = Vec::new();
        for d in &decls {
            if let Decl::Import(i) = d {
                imports.push(i.clone());
            }
        }
        Ok(Module { attrs, name, params, imports, decls, span: start })
    }

    fn parse_block_items<T>(
        &mut self,
        what: &str,
        mut item: impl FnMut(&mut Self) -> Result<T>,
    ) -> Result<Vec<T>> {
        self.expect(&Tok::LBrace, "`{`")?;
        let mut items = Vec::new();
        if self.at(&Tok::RBrace) {
            self.bump();
            return Ok(items);
        }
        loop {
            items.push(item(self)?);
            if self.at(&Tok::Semicolon) {
                self.bump();
                if self.at(&Tok::RBrace) {
                    self.bump();
                    break;
                }
            } else if self.at(&Tok::RBrace) {
                self.bump();
                break;
            } else {
                return Err(self.err(format!(
                    "expected `;` or `}}` in {what}, found {}",
                    describe(self.peek_tok())
                )));
            }
        }
        Ok(items)
    }

    // ------------------------------------------------------- declarations

    /// The `#[...]` attributes prefixing an annotated construct
    /// (attribute annotations specification section 1.1). Layout inserts
    /// a virtual `;` at a new line's start, so an attribute prefixing its
    /// construct across lines is preceded by one; those separators are
    /// skipped here. The list is empty when no attribute is written.
    fn parse_attr_list(&mut self) -> Result<Vec<Attribute>> {
        let mut attrs = Vec::new();
        loop {
            // An attribute prefixes its construct across lines too, but
            // only when an attribute actually follows the separator.
            if self.at(&Tok::Semicolon)
                && self.peek().virtual_
                && matches!(self.peek_tok_at(1), Some(Tok::Attr { .. }))
            {
                self.bump();
            }
            let span = self.peek().span;
            match self.peek_tok().clone() {
                Tok::Attr { name, args } => {
                    self.bump();
                    attrs.push(Attribute {
                        path: name
                            .split('.')
                            .map(|s| Name::new(s, span))
                            .collect(),
                        args,
                        span,
                    });
                }
                _ => break,
            }
        }
        if !attrs.is_empty() {
            // The annotated construct follows: drop any layout
            // separators between it and its attributes.
            while self.at(&Tok::Semicolon) && self.peek().virtual_ {
                self.bump();
            }
        }
        Ok(attrs)
    }

    fn parse_declaration(&mut self) -> Result<Decl> {
        // `when <clause> ...` prefixes a declaration the target selects
        // (modules specification section 11), exactly as attributes prefix
        // the declaration they annotate. The clause is read as the atom it
        // is, not as "the rest of the line", so `when os darwin x :: T`
        // needs no separator between the clause and the declaration.
        if self.at_when_clause() {
            let mut when = Vec::new();
            while self.at_when_clause() {
                when.push(self.parse_declaration_atom()?);
            }
            let inner = self.parse_declaration()?;
            if matches!(inner, Decl::Import(_) | Decl::ImportData(_)) {
                return Err(Error::at(
                    when[0].span(),
                    "an import carries its `when` clause after the module path: `import X when <clause>` (modules specification section 11)",
                ));
            }
            return Ok(Decl::Conditional { when, inner: Box::new(inner) });
        }
        // `#[...]` attributes prefix the annotated declaration (attribute
        // annotations specification section 1.1).
        if matches!(self.peek_tok(), Tok::Attr { .. })
            || (self.at(&Tok::Semicolon)
                && self.peek().virtual_
                && matches!(self.peek_tok_at(1), Some(Tok::Attr { .. })))
        {
            let attrs = self.parse_attr_list()?;
            let inner = self.parse_declaration()?;
            return Ok(Decl::Attributed { attrs, inner: Box::new(inner) });
        }
        match self.peek_tok().clone() {
            Tok::Import => {
                if matches!(self.peek_tok_at(1), Some(Tok::Data)) {
                    Ok(Decl::ImportData(self.parse_import_data()?))
                } else {
                    Ok(Decl::Import(self.parse_import()?))
                }
            }
            Tok::Export => Ok(Decl::Export(self.parse_export()?)),
            Tok::Signature => Ok(Decl::Signature(self.parse_signature()?)),
            Tok::Instance | Tok::Implicit => Ok(Decl::Instance(self.parse_instance()?)),
            Tok::Data => {
                if matches!(self.peek_tok_at(1), Some(Tok::VarId(s)) if s == "family") {
                    Ok(Decl::DataFamily(self.parse_data_family()?))
                } else if matches!(self.peek_tok_at(1), Some(Tok::Instance)) {
                    Ok(Decl::DataInstance(self.parse_data_instance()?))
                } else {
                    Ok(Decl::Data(self.parse_data()?))
                }
            }
            Tok::Foreign => Ok(Decl::Foreign(self.parse_foreign()?)),
            Tok::Infix | Tok::Infixl | Tok::Infixr => Ok(Decl::Fixity(self.parse_fixity()?)),
            Tok::Record => Ok(Decl::Record(self.parse_record()?)),
            Tok::Codata => Ok(Decl::Codata(self.parse_codata()?)),
            Tok::Effect => Ok(Decl::Effect(self.parse_effect_decl()?)),
            Tok::Generate => self.parse_generate(),
            Tok::Opaque => Ok(Decl::OpaqueType(self.parse_opaque_type()?)),
            Tok::TypeKw => {
                if matches!(self.peek_tok_at(1), Some(Tok::VarId(s)) if s == "family") {
                    Ok(Decl::TypeFamily(self.parse_type_family()?))
                } else if matches!(self.peek_tok_at(1), Some(Tok::Instance)) {
                    Ok(Decl::TypeInstance(self.parse_type_instance()?))
                } else {
                    Ok(Decl::Refine(self.parse_refine()?))
                }
            }
            Tok::Rewrite => self.parse_rewrite(false),
            Tok::Prim => self.parse_prim(false),
            Tok::VarId(s) if s == "unsafe" && matches!(self.peek_tok_at(1), Some(Tok::Prim)) => {
                self.bump();
                self.parse_prim(true)
            }
            Tok::VarId(s)
                if s == "prop"
                    && matches!(self.peek_tok_at(1), Some(Tok::ConId(_) | Tok::VarId(_))) =>
            {
                Ok(Decl::Prop(self.parse_prop_decl()?))
            }
            Tok::VarId(s)
                if s == "axiom"
                    && matches!(self.peek_tok_at(1), Some(Tok::VarId(_)))
                    && matches!(self.peek_tok_at(2), Some(Tok::ColonColon)) =>
            {
                let ax_span = self.bump().span;
                let name = match self.peek_tok().clone() {
                    Tok::VarId(v) => {
                        let sp = self.bump().span;
                        Name::new(v, sp)
                    }
                    _ => unreachable!(),
                };
                self.expect(&Tok::ColonColon, "`::` in `axiom` declaration")?;
                let ty = self.parse_type()?;
                Ok(Decl::ValueSig {
                    name,
                    modifier: Some(Name::new("axiom", ax_span)),
                    owned_attrs: Vec::new(),
                    ty,
                    span: ax_span,
                })
            }
            Tok::Target => {
                self.bump();
                self.parse_rewrite(true)
            }
            Tok::Upgrade => self.parse_upgrade(),
            Tok::Contract => self.parse_contract(),
            Tok::VarId(s) if s == "machine" && matches!(self.peek_tok_at(1), Some(Tok::ConId(_))) => {
                self.parse_machine()
            }
            Tok::VarId(s) if s == "refines" && matches!(self.peek_tok_at(1), Some(Tok::ConId(_))) => {
                self.parse_refines()
            }
            Tok::VarId(s)
                if s == "static"
                    && matches!(self.peek_tok_at(1), Some(Tok::VarId(_)))
                    && matches!(self.peek_tok_at(2), Some(Tok::ColonColon)) =>
            {
                Ok(Decl::Static(self.parse_static()?))
            }
            Tok::QuoteDecls => Err(self.err(
                "`quoteDecls where ...` is an expression; use `generate do ... emit (quoteDecls where ...)` to emit declarations",
            )),
            Tok::Module => {
                Err(self.err("nested module declarations are not supported in the bootstrap slice"))
            }
            Tok::VarId(_) | Tok::LParen | Tok::DollarParen => self.parse_sig_or_equation(),
            Tok::Dollar if self.at_splice() => self.parse_sig_or_equation(),
            t if modifier_name(&t).is_some() => self.parse_sig_or_equation(),
            t => Err(self.err(format!("expected a declaration, found {}", describe(&t)))),
        }
    }

    /// `static name :: Type`: a zero-initialized POD static or thread-local declaration.
    fn parse_static(&mut self) -> Result<StaticDecl> {
        let span = self.bump().span;
        let name = self.parse_value_name()?;
        self.expect(&Tok::ColonColon, "`::`")?;
        let ty = self.parse_type()?;
        Ok(StaticDecl { name, ty, span })
    }

    /// `generate do { stmts }`: a compile-time generator (modules
    /// specification section 10).
    fn parse_generate(&mut self) -> Result<Decl> {
        let span = self.expect(&Tok::Generate, "`generate`")?.span;
        let stmts = self.parse_do_stmts()?;
        Ok(Decl::Generate { stmts, span })
    }

    /// `rewrite name forall binders. [using (ctx)] where { match e;
    /// replace e; [require e]; justify e }` and the `target rewrite` form
    /// (modules and compilation specification section 5; platform proofs
    /// and SIMD specification section 3). The clause keywords are the
    /// lexer's reserved words, so the clauses parse in any order but each
    /// appears at most once.
    fn parse_rewrite(&mut self, target: bool) -> Result<Decl> {
        let span = self.expect(&Tok::Rewrite, "`rewrite`")?.span;
        let name = self.parse_value_name()?;
        self.expect(&Tok::Forall, "`forall` binding the rule's pattern variables")?;
        let mut binders = vec![self.parse_type_binder()?];
        loop {
            match self.peek_tok() {
                Tok::VarId(s) if s != "_" => binders.push(self.parse_type_binder()?),
                Tok::LParen | Tok::LBrace => binders.push(self.parse_type_binder()?),
                _ => break,
            }
        }
        self.expect(&Tok::Dot, "`.` after the `forall` binders")?;
        let ctx = if self.at(&Tok::Using) {
            self.bump();
            self.expect(&Tok::LParen, "`(` after `using`")?;
            let cs = self.parse_constraint_items()?;
            self.expect(&Tok::RParen, "`)` after the constraint list")?;
            cs
        } else {
            Vec::new()
        };
        self.expect(&Tok::Where, "`where` opening the rewrite's clauses")?;
        let mut match_tm: Option<Term> = None;
        let mut replace_tm: Option<Term> = None;
        let mut require: Option<Term> = None;
        let mut justify: Option<Term> = None;
        let clauses = self.parse_block_items("the rewrite's clauses", |p| {
            let cspan = p.peek().span;
            let slot = match p.peek_tok() {
                Tok::MatchKw => 0,
                Tok::Replace => 1,
                Tok::Require => 2,
                Tok::Justify => 3,
                t => {
                    return Err(p.err(format!(
                        "expected a rewrite clause (`match`, `replace`, `require`, or `justify`), found {}",
                        describe(t)
                    )))
                }
            };
            p.bump();
            Ok((slot, cspan, p.parse_term()?))
        })?;
        for (slot, cspan, tm) in clauses {
            let (slot_name, cell) = match slot {
                0 => ("match", &mut match_tm),
                1 => ("replace", &mut replace_tm),
                2 => ("require", &mut require),
                _ => ("justify", &mut justify),
            };
            if cell.is_some() {
                return Err(Error::at(cspan, format!("duplicate `{slot_name}` clause in a rewrite declaration")));
            }
            *cell = Some(tm);
        }
        let missing = |what: &str| Error::at(span, format!("a rewrite declaration needs a `{what}` clause"));
        Ok(Decl::Rewrite(RewriteDecl {
            target,
            name,
            binders,
            ctx,
            match_tm: match_tm.ok_or_else(|| missing("match"))?,
            replace_tm: replace_tm.ok_or_else(|| missing("replace"))?,
            require,
            justify: justify.ok_or_else(|| missing("justify"))?,
            span,
        }))
    }

    /// `prim name :: type where { target_body ... }` and its bodies
    /// `family { fragment } [when cond] [justify e] [uses ...] [immarg
    /// ...]` (primitive operations and inline target IR specification
    /// section 2). The fragment is captured verbatim by the lexer (one
    /// `Fragment` token between real braces); the clause keywords are
    /// contextual except `justify`, a reserved word like the rewrite
    /// clause's.
    fn parse_prim(&mut self, all_unsafe: bool) -> Result<Decl> {
        let span = self.expect(&Tok::Prim, "`prim`")?.span;
        let name = self.parse_value_name()?;
        self.expect(&Tok::ColonColon, "`::` after the prim's name")?;
        let ty = self.parse_type()?;
        let spec = if self.at(&Tok::Spec) {
            self.bump();
            Some(self.parse_term()?)
        } else {
            None
        };
        self.expect(&Tok::Where, "`where` opening the prim's target-IR bodies")?;
        let mut bodies =
            self.parse_block_items("the prim's target-IR bodies", |p| p.parse_prim_body())?;
        // `unsafe prim ...` marks every body (the per-body `unsafe`
        // spelling marks one): containment cannot verify a body so
        // marked, and its declared row is trusted, not verified
        // (primitive operations and inline target IR specification
        // section 4).
        if all_unsafe {
            for b in &mut bodies {
                b.unverified = true;
            }
        }
        if bodies.is_empty() {
            return Err(Error::at(
                span,
                "a prim declaration needs at least one target-IR body",
            ));
        }
        Ok(Decl::Prim(PrimDecl { name, ty, spec, bodies, span }))
    }

    /// One target-IR body: `family { fragment }` followed by its
    /// clauses in any order, each at most once.
    fn parse_prim_body(&mut self) -> Result<PrimBody> {
        let span = self.peek().span;
        let unverified = match self.peek_tok() {
            Tok::VarId(s) if s == "unsafe" => {
                self.bump();
                true
            }
            _ => false,
        };
        let family = match self.peek_tok().clone() {
            Tok::VarId(s) => {
                self.bump();
                Name::new(s, span)
            }
            t => {
                return Err(self.err(format!(
                    "expected a target-IR family name (`llvm`, `wasm`, `asm`, `clr` or `jvm`), found {}",
                    describe(&t)
                )))
            }
        };
        self.expect(&Tok::LBrace, "`{` opening the body's inline fragment")?;
        let (fragment, fragment_span) = match self.peek_tok().clone() {
            Tok::Fragment(text) => {
                let sp = self.peek().span;
                self.bump();
                (text, sp)
            }
            t => {
                return Err(self.err(format!(
                    "expected the body's inline fragment, found {}",
                    describe(&t)
                )))
            }
        };
        self.expect(&Tok::RBrace, "`}` closing the body's inline fragment")?;
        let mut when: Vec<Term> = Vec::new();
        let mut justify: Option<Term> = None;
        let mut uses: Vec<PrimUse> = Vec::new();
        let mut immarg: Vec<(u64, Span)> = Vec::new();
        loop {
            let cspan = self.peek().span;
            let slot = match self.peek_tok() {
                Tok::VarId(s) if s == "when" => 0,
                Tok::Justify => 1,
                Tok::VarId(s) if s == "uses" => 2,
                Tok::VarId(s) if s == "immarg" => 3,
                _ => break,
            };
            self.bump();
            let dup = |name: &str| {
                Error::at(cspan, format!("duplicate `{name}` clause in a target-IR body"))
            };
            match slot {
                0 => when.push(self.parse_prim_condition()?),
                1 => {
                    if justify.is_some() {
                        return Err(dup("justify"));
                    }
                    justify = Some(self.parse_term()?);
                }
                2 => {
                    if !uses.is_empty() {
                        return Err(dup("uses"));
                    }
                    loop {
                        let uspan = self.peek().span;
                        self.expect(&Tok::LParen, "`(` opening a `uses` entry")?;
                        let uname = self.parse_value_name()?;
                        self.expect(&Tok::ColonColon, "`::` in a `uses` entry")?;
                        let uty = self.parse_type()?;
                        self.expect(&Tok::RParen, "`)` closing the `uses` entry")?;
                        uses.push(PrimUse { name: uname, ty: uty, span: uspan });
                        if self.at(&Tok::Comma) {
                            self.bump();
                        } else {
                            break;
                        }
                    }
                }
                _ => {
                    if !immarg.is_empty() {
                        return Err(dup("immarg"));
                    }
                    loop {
                        let ispan = self.peek().span;
                        match self.peek_tok().clone() {
                            Tok::Int(v) => {
                                self.bump();
                                let n = v.parse::<u64>().map_err(|_| {
                                    Error::at(ispan, "an `immarg` index is a non-negative integer")
                                })?;
                                immarg.push((n, ispan));
                            }
                            t => {
                                return Err(self.err(format!(
                                    "expected an immediate parameter index, found {}",
                                    describe(&t)
                                )))
                            }
                        }
                        if self.at(&Tok::Comma) {
                            self.bump();
                        } else {
                            break;
                        }
                    }
                }
            }
        }
        Ok(PrimBody {
            family,
            fragment,
            fragment_span,
            when,
            justify,
            uses,
            immarg,
            unverified,
            span,
        })
    }

    /// One `when` clause in the position that prefixes a declaration
    /// (`when <atom> <declaration>`, modules specification section 11).
    /// The atom is read as exactly the tokens it has, so the declaration
    /// that follows needs no separator: `when os darwin x :: T` is the
    /// clause `os darwin` and the declaration `x :: T`. The shapes are the
    /// same ones a `prim` body's clause takes, and the checker's shared
    /// reading validates them.
    fn parse_declaration_atom(&mut self) -> Result<Term> {
        // The clause keyword itself.
        self.bump();
        self.parse_atom_term()
    }

    /// One atom of the target vocabulary, as a term: `<head> <argument>`
    /// for the named atoms, `not (<atom>)` for a negation.
    fn parse_atom_term(&mut self) -> Result<Term> {
        let span = self.peek().span;
        if matches!(self.peek_tok(), Tok::VarId(w) if w == "not") {
            self.bump();
            self.expect(&Tok::LParen, "`(` opening the negated atom")?;
            let inner = self.parse_atom_term()?;
            self.expect(&Tok::RParen, "`)` closing the negated atom")?;
            return Ok(Term::App(Box::new(atom_head("not", span)), vec![inner], span));
        }
        let head = match self.peek_tok().clone() {
            Tok::VarId(w) | Tok::ConId(w) => {
                self.bump();
                w
            }
            Tok::Target => {
                // `target` is a declaration keyword as well as an atom
                // head, so the clause reads the keyword as its own name.
                self.bump();
                "target".to_string()
            }
            t => {
                return Err(self.err(format!(
                    "expected a `when` atom (`Available`, `arch`, `os`, `libc`, `endian`, `word-size` or `target`), found {}",
                    describe(&t)
                )))
            }
        };
        let argument = match self.peek_tok().clone() {
            Tok::Int(digits) if head == "word-size" => {
                self.bump();
                Term::Int(digits, span)
            }
            Tok::ConId(_) => {
                let path = self.parse_con_path()?;
                Term::Con(path)
            }
            Tok::VarId(w) if w != "when" => {
                self.bump();
                Term::Var(VarPath { quals: Vec::new(), name: Name::new(w, span) })
            }
            t => {
                return Err(self.err(format!(
                    "expected the atom's argument after `{head}`, found {}",
                    describe(&t)
                )))
            }
        };
        Ok(Term::App(Box::new(atom_head(&head, span)), vec![argument], span))
    }

    /// One `when` clause: one atom, or `not (<atom>)`. A clause can be
    /// followed by a further clause (`when os linux when arch x86_64`)
    /// or by a contextual body clause, so the scan stops at the next
    /// `when`, `uses` or `immarg` and at the body's own terminator. A
    /// clause spelling inside a predicate, such as `arch immarg`, is
    /// still an ordinary name.
    fn parse_prim_condition(&mut self) -> Result<Term> {
        for (end, token) in self.toks.iter().enumerate().skip(self.pos + 1) {
            let boundary = match &token.tok {
                Tok::Semicolon | Tok::RBrace | Tok::Eof | Tok::Justify => true,
                Tok::VarId(word) => matches!(word.as_str(), "when" | "uses" | "immarg"),
                _ => false,
            };
            if !boundary {
                continue;
            }
            if let Some(term) = clause_term(self.toks, self.pos, end, token.span) {
                self.pos = end;
                return Ok(term);
            }
            // A clause keyword can be a name inside the predicate, so a
            // rejected candidate may still sit mid-clause; a terminator
            // ends it either way.
            if !matches!(token.tok, Tok::VarId(_)) {
                break;
            }
        }
        self.parse_term()
    }

    /// `upgrade Old to New where { migrate = e; [rollback = e]; [related = e]; [strategy = "..."] }`
    /// and its migration-free record-view form (runtime evolution specification
    /// sections 2-5, 10).
    fn parse_upgrade(&mut self) -> Result<Decl> {
        let span = self.expect(&Tok::Upgrade, "`upgrade`")?.span;
        let old = self.parse_con_path()?;
        self.expect(&Tok::To, "`to` between the old and new artifacts")?;
        let new = self.parse_con_path()?;
        self.expect(&Tok::Where, "`where` opening the upgrade's components")?;
        let mut migrate: Option<Term> = None;
        let mut rollback: Option<Term> = None;
        let mut related: Option<Term> = None;
        let mut strategy: Option<String> = None;
        let items = self.parse_block_items("the upgrade's components", |p| {
            let name_span = p.peek().span;
            let name = match p.peek_tok().clone() {
                Tok::VarId(s) | Tok::ConId(s) => {
                    p.bump();
                    s
                }
                t => {
                    return Err(p.err(format!(
                        "expected an upgrade component (`migrate`, `rollback`, `related`, or `strategy`), found {}",
                        describe(&t)
                    )))
                }
            };
            p.expect(&Tok::Equals, "`=` after an upgrade component name")?;
            let tm = p.parse_term()?;
            Ok((name, name_span, tm))
        })?;
        for (name, name_span, tm) in items {
            match name.as_str() {
                "migrate" => {
                    if migrate.is_some() {
                        return Err(Error::at(name_span, "duplicate `migrate` component in an upgrade"));
                    }
                    migrate = Some(tm);
                }
                "rollback" => {
                    if rollback.is_some() {
                        return Err(Error::at(name_span, "duplicate `rollback` component in an upgrade"));
                    }
                    rollback = Some(tm);
                }
                "related" => {
                    if related.is_some() {
                        return Err(Error::at(name_span, "duplicate `related` component in an upgrade"));
                    }
                    related = Some(tm);
                }
                "strategy" => {
                    if strategy.is_some() {
                        return Err(Error::at(name_span, "duplicate `strategy` component in an upgrade"));
                    }
                    match tm {
                        Term::Str(s, _) => {
                            if !matches!(s.as_str(), "drain" | "coexist" | "checkpoint") {
                                return Err(Error::at(
                                    name_span,
                                    format!(
                                        "unknown upgrade strategy `{s}`; expected `drain`, `coexist`, or `checkpoint`"
                                    ),
                                ));
                            }
                            strategy = Some(s);
                        }
                        _ => {
                            return Err(Error::at(
                                name_span,
                                "upgrade `strategy` must be a string literal (`\"drain\"`, `\"coexist\"`, or `\"checkpoint\"`)",
                            ));
                        }
                    }
                }
                other => {
                    return Err(Error::at(
                        name_span,
                        format!(
                            "`{other}` is not an upgrade component; expected `migrate`, `rollback`, `related`, or `strategy`"
                        ),
                    ))
                }
            }
        }
        Ok(Decl::Upgrade(UpgradeDecl {
            old,
            new,
            migrate,
            rollback,
            related,
            strategy,
            span,
        }))
    }

    /// `contract <kind> <name> for <def> where { <op> = (P); assume = (P)
    /// | "text"; ... }`: a temporal contract over a definition (core
    /// specification section 10). The kinds are `safety`, `liveness`,
    /// `recurrence` and `stability`; each states exactly one formula,
    /// whose operator matches the kind (`always`, `eventually`, `recur`,
    /// `stable`), plus the assumptions it relies upon (`assume`). The
    /// clause vocabulary is contextual, not reserved.
    fn parse_contract(&mut self) -> Result<Decl> {
        let span = self.expect(&Tok::Contract, "`contract`")?.span;
        let kind_span = self.peek().span;
        let kind = match self.peek_tok().clone() {
            Tok::VarId(s) => match s.as_str() {
                "safety" => ContractKind::Safety,
                "liveness" => ContractKind::Liveness,
                "recurrence" => ContractKind::Recurrence,
                "stability" => ContractKind::Stability,
                other => {
                    return Err(Error::at(
                        kind_span,
                        format!(
                            "`{other}` is not a temporal contract kind; expected `safety`, `liveness`, `recurrence` or `stability` (core specification section 10)"
                        ),
                    ))
                }
            },
            t => {
                return Err(self.err(format!(
                    "expected a temporal contract kind (`safety`, `liveness`, `recurrence` or `stability`), found {}",
                    describe(&t)
                )))
            }
        };
        self.bump();
        let name = self.parse_value_name()?;
        // The `for` of `contract ... for <def>` (contextual).
        match self.peek_tok().clone() {
            Tok::VarId(s) if s == "for" => {
                self.bump();
            }
            t => {
                return Err(self.err(format!(
                    "expected `for` naming the contract's definition, found {}",
                    describe(&t)
                )))
            }
        }
        let target = match self.peek_tok().clone() {
            Tok::ConId(s) => {
                let sp = self.bump().span;
                Name::new(s, sp)
            }
            _ => self.parse_value_name()?,
        };
        self.expect(&Tok::Where, "`where` opening the contract's clauses")?;
        let mut formula: Option<ContractClause> = None;
        let mut assumes: Vec<ContractClause> = Vec::new();
        let items = self.parse_block_items("the contract's clauses", |p| {
            let name_span = p.peek().span;
            let name = match p.peek_tok().clone() {
                Tok::VarId(s) => {
                    p.bump();
                    s
                }
                t => {
                    return Err(p.err(format!(
                        "expected a contract clause (`always`, `eventually`, `leads_to`, `deadlock_free`, `recur`, `stable`, `fair`, `strong_fair`, `fair_each`, `strong_fair_each` or `assume`), found {}",
                        describe(&t)
                    )))
                }
            };
            p.expect(&Tok::Equals, "`=` after a contract clause name")?;
            match name.as_str() {
                "next" => Err(Error::at(
                    name_span,
                    "`next` is forbidden in public temporal contracts: public contracts must be stuttering-invariant (use `always`, `eventually`, `leads_to`, `recur` or `stable`; reserve `Later k` for internal guarded productivity)",
                )),
                "always" | "eventually" | "recur" | "stable" => {
                    let body = p.parse_paren_term("the contract's formula")?;
                    Ok(ContractClause::Formula {
                        op: Name::new(name, name_span),
                        body,
                    })
                }
                "leads_to" => {
                    let from = p.parse_paren_term("the antecedent of `leads_to`")?;
                    match p.peek_tok() {
                        Tok::Op(op) if op == "~>" => {
                            p.bump();
                        }
                        Tok::VarId(w) if w == "to" => {
                            p.bump();
                        }
                        t => {
                            return Err(p.err(format!(
                                "expected `~>` between the antecedent and consequent of `leads_to = (P) ~> (Q)`, found {}",
                                describe(t)
                            )))
                        }
                    }
                    let to = p.parse_paren_term("the consequent of `leads_to`")?;
                    Ok(ContractClause::LeadsTo {
                        op: Name::new(name, name_span),
                        from,
                        to,
                    })
                }
                "deadlock_free" => {
                    let _ = p.parse_paren_term("`deadlock_free` (write `deadlock_free = (True)`)")?;
                    Ok(ContractClause::DeadlockFree {
                        op: Name::new(name, name_span),
                    })
                }
                "fair" | "strong_fair" | "fair_each" | "strong_fair_each" => {
                    let strong = name == "strong_fair" || name == "strong_fair_each";
                    let per_instance = name == "fair_each" || name == "strong_fair_each";
                    let actions = p.parse_name_list("fair action names")?;
                    Ok(ContractClause::AssumeFair {
                        strong,
                        per_instance,
                        actions,
                        span: name_span,
                    })
                }
                "assume" => match p.peek_tok().clone() {
                    Tok::StrLit(text) => {
                        let s = p.peek().span;
                        p.bump();
                        Ok(ContractClause::AssumeNamed { text, span: s })
                    }
                    _ => Ok(ContractClause::AssumeProp {
                        body: p.parse_paren_term("an assumed fact")?,
                    }),
                },
                other => Err(Error::at(
                    name_span,
                    format!(
                        "`{other}` is not a contract clause; expected `always`, `eventually`, `leads_to`, `deadlock_free`, `recur`, `stable`, `fair`, `strong_fair`, `fair_each`, `strong_fair_each` or `assume` (core specification section 10)"
                    ),
                )),
            }
        })?;
        for item in items {
            match item {
                ContractClause::Formula { ref op, .. }
                | ContractClause::LeadsTo { ref op, .. }
                | ContractClause::DeadlockFree { ref op }
                    if formula.is_some() =>
                {
                    return Err(Error::at(
                        op.span,
                        format!(
                            "duplicate `{}` formula: a temporal contract states exactly one formula (core specification section 10)",
                            op.text
                        ),
                    ))
                }
                f @ (ContractClause::Formula { .. }
                | ContractClause::LeadsTo { .. }
                | ContractClause::DeadlockFree { .. }) => formula = Some(f),
                assume => assumes.push(assume),
            }
        }
        let op = match &formula {
            Some(ContractClause::Formula { op, .. })
            | Some(ContractClause::LeadsTo { op, .. })
            | Some(ContractClause::DeadlockFree { op }) => op,
            _ => {
                return Err(Error::at(
                    span,
                    format!(
                        "a `{}` temporal contract states its formula: `{} = (P)` (core specification section 10)",
                        kind.keyword(),
                        kind.operator()
                    ),
                ));
            }
        };
        let valid_op = match kind {
            ContractKind::Safety => op.text == "always" || op.text == "deadlock_free",
            ContractKind::Liveness => op.text == "eventually" || op.text == "leads_to",
            ContractKind::Recurrence => op.text == "recur",
            ContractKind::Stability => op.text == "stable",
        };
        if !valid_op {
            return Err(Error::at(
                op.span,
                format!(
                    "a `{}` temporal contract states `{} = (P)`, not `{} = (...)` (core specification section 10: the language distinguishes safety, liveness, recurrence and stability)",
                    kind.keyword(),
                    kind.operator(),
                    op.text
                ),
            ));
        }
        let mut clauses = Vec::new();
        clauses.extend(formula);
        clauses.append(&mut assumes);
        Ok(Decl::Contract(ContractDecl {
            kind,
            name,
            target,
            clauses,
            span,
        }))
    }

    /// Parse `[a, b, c]` of value names (used in `machine` and `contract` fairness clauses).
    fn parse_name_list(&mut self, what: &str) -> Result<Vec<Name>> {
        self.expect(&Tok::LBracket, &format!("`[` opening {what}"))?;
        let mut names = Vec::new();
        if !self.at(&Tok::RBracket) {
            loop {
                names.push(self.parse_value_name()?);
                if self.at(&Tok::Comma) {
                    self.bump();
                    if self.at(&Tok::RBracket) {
                        break;
                    }
                } else {
                    break;
                }
            }
        }
        self.expect(&Tok::RBracket, &format!("`]` closing {what}"))?;
        Ok(names)
    }

    /// Parse `[T1, T2]` of constructor/type paths (used in `symmetry = [...]`).
    fn parse_con_path_list(&mut self, what: &str) -> Result<Vec<ConPath>> {
        self.expect(&Tok::LBracket, &format!("`[` opening {what}"))?;
        let mut paths = Vec::new();
        if !self.at(&Tok::RBracket) {
            loop {
                paths.push(self.parse_con_path()?);
                if self.at(&Tok::Comma) {
                    self.bump();
                    if self.at(&Tok::RBracket) {
                        break;
                    }
                } else {
                    break;
                }
            }
        }
        self.expect(&Tok::RBracket, &format!("`]` closing {what}"))?;
        Ok(paths)
    }

    /// `machine Name where { state = StateTy; init = initExpr; actions = [a1, ...]; ... }`:
    /// an explicit-state temporal coalgebra (TLA+-like transition system).
    fn parse_machine(&mut self) -> Result<Decl> {
        let span = self.bump().span; // contextual `machine`
        let name = match self.peek_tok().clone() {
            Tok::ConId(s) => {
                let sp = self.bump().span;
                Name::new(s, sp)
            }
            t => {
                return Err(self.err(format!(
                    "expected a machine name (uppercase identifier), found {}",
                    describe(&t)
                )))
            }
        };
        self.expect(&Tok::Where, "`where` opening the machine's clauses")?;
        let mut state: Option<Type> = None;
        let mut init: Option<Term> = None;
        let mut actions: Option<Vec<Name>> = None;
        let mut fair: Vec<Name> = Vec::new();
        let mut strong_fair: Vec<Name> = Vec::new();
        let mut fair_each: Vec<Name> = Vec::new();
        let mut strong_fair_each: Vec<Name> = Vec::new();
        let mut symmetry: Vec<ConPath> = Vec::new();
        let mut max_states: Option<usize> = None;
        let mut observe: Option<Term> = None;

        enum MachineItem {
            State(Type, Span),
            Init(Term, Span),
            Actions(Vec<Name>, Span),
            Fair(Vec<Name>),
            StrongFair(Vec<Name>),
            FairEach(Vec<Name>),
            StrongFairEach(Vec<Name>),
            Symmetry(Vec<ConPath>),
            MaxStates(usize),
            Observe(Term, Span),
        }

        let items = self.parse_block_items("the machine's clauses", |p| {
            let name_span = p.peek().span;
            let key = match p.peek_tok().clone() {
                Tok::VarId(s) => {
                    p.bump();
                    s
                }
                t => {
                    return Err(p.err(format!(
                        "expected a machine clause (`state`, `init`, `actions`, `fair`, `strong_fair`, `fair_each`, `strong_fair_each`, `symmetry`, `max_states` or `observe`), found {}",
                        describe(&t)
                    )))
                }
            };
            p.expect(&Tok::Equals, "`=` after a machine clause name")?;
            match key.as_str() {
                "state" => Ok(MachineItem::State(p.parse_type()?, name_span)),
                "init" => Ok(MachineItem::Init(p.parse_term()?, name_span)),
                "actions" => Ok(MachineItem::Actions(p.parse_name_list("machine actions")?, name_span)),
                "fair" => Ok(MachineItem::Fair(p.parse_name_list("weakly fair actions")?)),
                "strong_fair" => Ok(MachineItem::StrongFair(p.parse_name_list("strongly fair actions")?)),
                "fair_each" => Ok(MachineItem::FairEach(p.parse_name_list("per-instance weakly fair actions")?)),
                "strong_fair_each" => Ok(MachineItem::StrongFairEach(p.parse_name_list("per-instance strongly fair actions")?)),
                "symmetry" => Ok(MachineItem::Symmetry(p.parse_con_path_list("symmetric types")?)),
                "max_states" => match p.peek_tok().clone() {
                    Tok::Int(s) => {
                        let sp = p.bump().span;
                        let n = s.parse::<usize>().map_err(|_| {
                            Error::at(sp, "`max_states` expects a non-negative integer bound")
                        })?;
                        Ok(MachineItem::MaxStates(n))
                    }
                    t => Err(p.err(format!(
                        "expected an integer for `max_states`, found {}",
                        describe(&t)
                    ))),
                },
                "observe" => Ok(MachineItem::Observe(p.parse_term()?, name_span)),
                other => Err(Error::at(
                    name_span,
                    format!(
                        "`{other}` is not a machine clause; expected `state`, `init`, `actions`, `fair`, `strong_fair`, `fair_each`, `strong_fair_each`, `symmetry`, `max_states` or `observe`"
                    ),
                )),
            }
        })?;
        for item in items {
            match item {
                MachineItem::State(t, sp) => {
                    if state.is_some() {
                        return Err(Error::at(sp, "duplicate `state` clause in machine declaration"));
                    }
                    state = Some(t);
                }
                MachineItem::Init(t, sp) => {
                    if init.is_some() {
                        return Err(Error::at(sp, "duplicate `init` clause in machine declaration"));
                    }
                    init = Some(t);
                }
                MachineItem::Actions(a, sp) => {
                    if actions.is_some() {
                        return Err(Error::at(sp, "duplicate `actions` clause in machine declaration"));
                    }
                    actions = Some(a);
                }
                MachineItem::Fair(mut f) => fair.append(&mut f),
                MachineItem::StrongFair(mut f) => strong_fair.append(&mut f),
                MachineItem::FairEach(mut f) => fair_each.append(&mut f),
                MachineItem::StrongFairEach(mut f) => strong_fair_each.append(&mut f),
                MachineItem::Symmetry(mut s) => symmetry.append(&mut s),
                MachineItem::MaxStates(n) => max_states = Some(n),
                MachineItem::Observe(t, sp) => {
                    if observe.is_some() {
                        return Err(Error::at(sp, "duplicate `observe` clause in machine declaration"));
                    }
                    observe = Some(t);
                }
            }
        }
        let state = state.ok_or_else(|| Error::at(span, "machine declaration requires a `state = StateType` clause"))?;
        let init = init.ok_or_else(|| Error::at(span, "machine declaration requires an `init = expr` clause"))?;
        let actions = actions.ok_or_else(|| Error::at(span, "machine declaration requires an `actions = [a1, ...]` clause"))?;
        Ok(Decl::Machine(MachineDecl {
            name,
            state,
            init,
            actions,
            fair,
            strong_fair,
            fair_each,
            strong_fair_each,
            symmetry,
            max_states,
            observe,
            span,
        }))
    }

    /// `refines Concrete Abstract where { view = f; [measure = rank] }`:
    /// checked stuttering-aware refinement between two machines.
    fn parse_refines(&mut self) -> Result<Decl> {
        let span = self.bump().span; // contextual `refines`
        let concrete = match self.peek_tok().clone() {
            Tok::ConId(s) => {
                let sp = self.bump().span;
                Name::new(s, sp)
            }
            t => {
                return Err(self.err(format!(
                    "expected the concrete machine name after `refines`, found {}",
                    describe(&t)
                )))
            }
        };
        let abstract_target = match self.peek_tok().clone() {
            Tok::ConId(s) => {
                let sp = self.bump().span;
                Name::new(s, sp)
            }
            t => {
                return Err(self.err(format!(
                    "expected the abstract machine name in `refines Concrete Abstract`, found {}",
                    describe(&t)
                )))
            }
        };
        self.expect(&Tok::Where, "`where` opening the refinement clauses")?;
        let mut view: Option<Term> = None;
        let mut measure: Option<Term> = None;
        let items = self.parse_block_items("the refinement clauses", |p| {
            let name_span = p.peek().span;
            let key = match p.peek_tok().clone() {
                Tok::VarId(s) => {
                    p.bump();
                    s
                }
                t => {
                    return Err(p.err(format!(
                        "expected a refinement clause (`view` or `measure`), found {}",
                        describe(&t)
                    )))
                }
            };
            p.expect(&Tok::Equals, "`=` after a refinement clause name")?;
            let tm = p.parse_term()?;
            Ok((key, name_span, tm))
        })?;
        for (key, sp, tm) in items {
            match key.as_str() {
                "view" => {
                    if view.is_some() {
                        return Err(Error::at(sp, "duplicate `view` clause in `refines` declaration"));
                    }
                    view = Some(tm);
                }
                "measure" => {
                    if measure.is_some() {
                        return Err(Error::at(sp, "duplicate `measure` clause in `refines` declaration"));
                    }
                    measure = Some(tm);
                }
                other => {
                    return Err(Error::at(
                        sp,
                        format!("`{other}` is not a refinement clause; expected `view` or `measure`"),
                    ))
                }
            }
        }
        let view = view.ok_or_else(|| Error::at(span, "`refines` declaration requires a `view = fn` clause"))?;
        Ok(Decl::Refines(RefinesDecl {
            concrete,
            abstract_target,
            view,
            measure,
            span,
        }))
    }

    /// A parenthesized term clause (`= (e)`).
    fn parse_paren_term(&mut self, what: &str) -> Result<Term> {
        self.expect(&Tok::LParen, &format!("`(` opening {what}"))?;
        let t = self.parse_term()?;
        self.expect(&Tok::RParen, &format!("`)` closing {what}"))?;
        Ok(t)
    }

    fn parse_sig_or_equation(&mut self) -> Result<Decl> {
        let modifier = self.parse_modifier()?;
        // A `quoteDecls` name position may splice the declaration's name
        // (`$( e ) :: ty`, `$( e ) pats = body`; D46 name splices).
        let name_tm = if self.at(&Tok::DollarParen) || (self.at(&Tok::Dollar) && self.at_splice()) {
            Some(self.parse_splice_term()?)
        } else {
            None
        };
        let name = match &name_tm {
            Some(t) => Name::new("", t.span()),
            None => self.parse_value_name()?,
        };
        // A macro signature may declare its owned attribute names: `macro
        // name attributes (codec, table) :: ty` (attribute annotations
        // specification section 6).
        let mut owned_attrs = Vec::new();
        if modifier.as_ref().map(|m| m.text.as_str()) == Some("macro") {
            if let Tok::VarId(s) = self.peek_tok() {
                if s == "attributes" && matches!(self.peek_tok_at(1), Some(Tok::LParen)) {
                    self.bump();
                    self.bump();
                    loop {
                        let span = self.peek().span;
                        match self.peek_tok().clone() {
                            Tok::VarId(n) | Tok::ConId(n) => {
                                self.bump();
                                owned_attrs.push(Name::new(n, span));
                            }
                            t => {
                                return Err(self.err(format!(
                                    "expected an attribute name in the macro's `attributes` list, found {}",
                                    describe(&t)
                                )))
                            }
                        }
                        if self.at(&Tok::Comma) {
                            self.bump();
                        } else {
                            break;
                        }
                    }
                    self.expect(&Tok::RParen, "`)` closing the `attributes` list")?;
                }
            }
        }
        if self.at(&Tok::ColonColon) {
            self.bump();
            let ty = self.parse_type()?;
            let span = name.span;
            let decl = Decl::ValueSig { name, modifier, owned_attrs, ty, span };
            Ok(match name_tm {
                Some(t) => Decl::NameSpliced { name_tm: Box::new(t), inner: Box::new(decl) },
                None => decl,
            })
        } else {
            if !owned_attrs.is_empty() {
                return Err(self.err(
                    "a macro's `attributes` list belongs on its signature (`macro name attributes (...) :: ty`)",
                ));
            }
            let eq = self.parse_equation_rest(name, true)?;
            let decl = Decl::Equation { modifier, eq: std::sync::Arc::new(eq) };
            Ok(match name_tm {
                Some(t) => Decl::NameSpliced { name_tm: Box::new(t), inner: Box::new(decl) },
                None => decl,
            })
        }
    }

    /// `$( e )` in a declaration's name position: the splice body that
    /// names the generated declaration at splice time.
    fn parse_splice_term(&mut self) -> Result<Term> {
        let span = self.peek().span;
        if self.at(&Tok::DollarParen) {
            self.bump();
            let body = self.parse_term()?;
            self.expect(&Tok::RParen, "`)` closing the splice")?;
            Ok(Term::Splice { body: Box::new(body), span })
        } else {
            self.bump();
            self.bump();
            let body = self.parse_term()?;
            self.expect(&Tok::RParen, "`)` closing the splice")?;
            Ok(Term::Splice { body: Box::new(body), span })
        }
    }

    fn parse_modifier(&mut self) -> Result<Option<Name>> {
        let span = self.peek().span;
        match modifier_name(self.peek_tok()) {
            Some("corec") if matches!(self.peek_tok_at(1), Some(Tok::Proof)) => {
                self.bump();
                self.bump();
                Ok(Some(Name::new("corec proof", span)))
            }
            Some(m) => {
                self.bump();
                Ok(Some(Name::new(m, span)))
            }
            None => Ok(None),
        }
    }

    /// `var_id` or `( operator )`.
    fn parse_value_name(&mut self) -> Result<Name> {
        let span = self.peek().span;
        match self.peek_tok().clone() {
            Tok::VarId(s) if s != "_" => {
                self.bump();
                Ok(Name::new(s, span))
            }
            Tok::LParen => {
                self.bump();
                let op = match self.peek_tok().clone() {
                    Tok::Op(s) => s,
                    // A bare `|` in operator-name position is the
                    // operator `|` (surface grammar local amendments
                    // section 6: the contextual Pipe rule).
                    Tok::Pipe => "|".to_string(),
                    Tok::Dollar => "$".to_string(),
                    t => {
                        return Err(self.err(format!(
                            "expected an operator name in parentheses, found {}",
                            describe(&t)
                        )))
                    }
                };
                self.bump();
                self.expect(&Tok::RParen, "`)`")?;
                Ok(Name::new(op, span))
            }
            t => Err(self.err(format!("expected a name, found {}", describe(&t)))),
        }
    }

    /// `name [clause attrs] pats [| guard] = body [where locals]`: the clause
    /// attributes sit between the function name and its first pattern
    /// (attribute annotations specification section 1.1).
    fn parse_equation_rest(&mut self, name: Name, allow_where: bool) -> Result<Equation> {
        let span = name.span;
        let attrs = self.parse_attr_list()?;
        let mut pats = Vec::new();
        while self.starts_atomic_pattern() {
            pats.push(self.parse_atomic_pattern()?);
        }
        let guard = if self.at(&Tok::Pipe) && allow_where {
            self.bump();
            Some(self.parse_term()?)
        } else {
            None
        };
        self.expect(&Tok::Equals, "`=`")?;
        let body = self.parse_term()?;
        let mut locals = Vec::new();
        if self.at(&Tok::Where) {
            if !allow_where {
                return Err(self.err(
                    "nested `where` blocks on local equations are not supported in the bootstrap slice",
                ));
            }
            self.bump();
            locals = self.parse_block_items("the local block", |p| p.parse_local_decl())?;
        }
        Ok(Equation { attrs, name, pats, guard, body, locals, span })
    }

    fn parse_import(&mut self) -> Result<Import> {
        let span = self.expect(&Tok::Import, "`import`")?.span;
        // Import modifiers exist in the grammar; `stage` marks an import of
        // executable generator code (modules specification section 9).
        // `replaceable`/`specialized` are accepted here and the checker
        // judges the import itself.
        let mut stage = false;
        if self.at(&Tok::Stage) {
            self.bump();
            stage = true;
        } else if let Tok::VarId(s) = self.peek_tok() {
            if s == "replaceable" || s == "specialized" {
                self.bump();
            }
        }
        let path = self.parse_con_path()?;
        // `(...)` is the module argument list when a unit alias follows
        // (`import M (arg, ...) as N`, module parameters as module
        // arguments), and the selected member list otherwise (`import X
        // (a as b, c)`, surface grammar local amendments section 11).
        let mut args = Vec::new();
        let mut members = Vec::new();
        // `hiding` is an ordinary name everywhere else: it is this clause
        // only between an import's module path and a parenthesis.
        let mut hidden: Vec<Name> = Vec::new();
        if matches!(self.peek_tok(), Tok::VarId(s) if s == "hiding")
            && matches!(self.peek_tok_at(1), Some(Tok::LParen))
        {
            self.bump();
            self.bump();
            loop {
                let nspan = self.peek().span;
                let name = match self.peek_tok().clone() {
                    Tok::VarId(s) | Tok::ConId(s) => {
                        self.bump();
                        Name::new(s, nspan)
                    }
                    Tok::LParen => self.parse_value_name()?,
                    t => {
                        return Err(self.err(format!(
                            "expected a name to hide, found {}",
                            describe(&t)
                        )))
                    }
                };
                if hidden.iter().any(|h| h.text == name.text) {
                    return Err(Error::at(nspan, format!("{} is hidden twice", name.text)));
                }
                hidden.push(name);
                if self.at(&Tok::Comma) {
                    self.bump();
                } else {
                    break;
                }
            }
            self.expect(&Tok::RParen, "`)` closing the hidden names")?;
            if self.at(&Tok::LParen) {
                return Err(Error::at(
                    span,
                    "an import either selects members or hides them: `import X (a, b)` names what comes in, `import X hiding (a, b)` what stays out",
                ));
            }
        }
        if self.at(&Tok::LParen) {
            let mut depth = 0usize;
            let mut k = 0usize;
            let mut inner_as = false;
            loop {
                match self.peek_tok_at(k) {
                    Some(Tok::LParen) => depth += 1,
                    Some(Tok::RParen) => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    Some(Tok::As) if depth == 1 => inner_as = true,
                    Some(Tok::Eof) | None => break,
                    _ => {}
                }
                k += 1;
            }
            let applied = matches!(self.peek_tok_at(k + 1), Some(Tok::As));
            if applied && inner_as {
                return Err(Error::at(
                    span,
                    "a member selection and a module alias cannot combine: `import X (a as b)` selects members, `import M (args) as N` instantiates",
                ));
            }
            if applied {
                self.bump();
                loop {
                    args.push(self.parse_module_arg()?);
                    if self.at(&Tok::Comma) {
                        self.bump();
                    } else {
                        break;
                    }
                }
                self.expect(&Tok::RParen, "`)` closing the module argument list")?;
            } else {
                self.bump();
                loop {
                    let nspan = self.peek().span;
                    let name = match self.peek_tok().clone() {
                        Tok::VarId(s) | Tok::ConId(s) => {
                            self.bump();
                            Name::new(s, nspan)
                        }
                        Tok::LParen => self.parse_value_name()?,
                        t => {
                            return Err(self.err(format!(
                                "expected a member name, found {}",
                                describe(&t)
                            )))
                        }
                    };
                    let as_name = if self.at(&Tok::As) {
                        self.bump();
                        let sspan = self.peek().span;
                        match self.peek_tok().clone() {
                            Tok::VarId(s) | Tok::ConId(s) => {
                                self.bump();
                                Some(Name::new(s, sspan))
                            }
                            Tok::LParen => Some(self.parse_value_name()?),
                            t => {
                                return Err(self.err(format!(
                                    "expected a member name after `as`, found {}",
                                    describe(&t)
                                )))
                            }
                        }
                    } else {
                        None
                    };
                    if members
                        .iter()
                        .any(|m: &ImportMember| m.name.text == name.text)
                    {
                        return Err(Error::at(
                            nspan,
                            format!("duplicate member selection for {}", name.text),
                        ));
                    }
                    members.push(ImportMember { name, as_name });
                    if self.at(&Tok::Comma) {
                        self.bump();
                    } else {
                        break;
                    }
                }
                self.expect(&Tok::RParen, "`)` closing the member list")?;
            }
        }
        let mut alias = None;
        if self.at(&Tok::As) {
            self.bump();
            let a_span = self.peek().span;
            match self.peek_tok().clone() {
                Tok::ConId(s) => {
                    self.bump();
                    alias = Some(Name::new(s, a_span));
                }
                t => {
                    return Err(self.err(format!(
                        "expected a constructor alias after `as`, found {}",
                        describe(&t)
                    )))
                }
            }
        }
        if !args.is_empty() {
            if stage {
                return Err(Error::at(
                    span,
                    "`import stage` takes no module arguments: compile-time code of a parameterized module is not supported in the bootstrap slice",
                ));
            }
            if alias.is_none() {
                return Err(Error::at(
                    span,
                    "an applied import names its instantiation unit: `import M (args) as N`",
                ));
            }
        }
        if !members.is_empty() && alias.is_some() {
            return Err(Error::at(
                span,
                "a member selection and a module alias cannot combine: `import X (a as b)` selects members under their imported names",
            ));
        }
        if !hidden.is_empty() && stage {
            return Err(Error::at(
                span,
                "`import stage` takes no `hiding` clause: it brings in a module's generators, not its names",
            ));
        }
        // `import X when <clause>` (modules specification section 11): the
        // same atoms and the same conjunction a `prim` body uses, read off
        // the compile target profile. The clauses come after everything
        // else the import names, so the line still opens with `import`.
        let mut when: Vec<Term> = Vec::new();
        while self.at_when_clause() {
            self.bump();
            when.push(self.parse_prim_condition()?);
        }
        if !when.is_empty() && !args.is_empty() {
            return Err(Error::at(
                span,
                "an applied import (`import M (args) as N`) takes no `when` clause in the bootstrap slice: the instantiation is selected by the module the condition names",
            ));
        }
        Ok(Import { path, alias, stage, args, members, hidden, when, span })
    }

    /// `import data "config.json" as config` (surface grammar local
    /// amendments section 11): the converted value of a non-source file,
    /// bound under its name; the file's extension selects the converter.
    fn parse_import_data(&mut self) -> Result<ImportData> {
        let span = self.expect(&Tok::Import, "`import`")?.span;
        self.expect(&Tok::Data, "`data` in a file import")?;
        let fspan = self.peek().span;
        let file = match self.peek_tok().clone() {
            Tok::StrLit(s) => {
                self.bump();
                s
            }
            t => {
                return Err(self.err(format!(
                    "expected the file path as a string literal, found {}",
                    describe(&t)
                )))
            }
        };
        self.expect(&Tok::As, "`as` naming the imported value")?;
        let nspan = self.peek().span;
        let name = match self.peek_tok().clone() {
            Tok::VarId(s) => {
                self.bump();
                Name::new(s, nspan)
            }
            t => {
                return Err(self.err(format!(
                    "expected the imported value's name, found {}",
                    describe(&t)
                )))
            }
        };
        Ok(ImportData { file, name, span: fspan })
    }

    /// `export name, ...` (surface grammar local amendments section 11):
    /// the module's export surface when present. An item is a name in
    /// scope (`foo`, `MyType`), an imported member (`A.foo`), or a whole
    /// import (`module A`).
    fn parse_export(&mut self) -> Result<ExportDecl> {
        let span = self.expect(&Tok::Export, "`export`")?.span;
        let mut items = Vec::new();
        loop {
            items.push(self.parse_export_item()?);
            if self.at(&Tok::Comma) {
                self.bump();
            } else {
                break;
            }
        }
        Ok(ExportDecl { items, span })
    }

    fn parse_export_item(&mut self) -> Result<ExportItem> {
        let span = self.peek().span;
        if self.at(&Tok::Module) {
            self.bump();
            let mut segments: Vec<String> = Vec::new();
            loop {
                match self.peek_tok().clone() {
                    Tok::ConId(s) => {
                        self.bump();
                        segments.push(s);
                    }
                    t => {
                        return Err(self.err(format!(
                            "expected a module name after `export module`, found {}",
                            describe(&t)
                        )))
                    }
                }
                if self.at(&Tok::Dot) {
                    self.bump();
                } else {
                    break;
                }
            }
            return Ok(ExportItem::Module(Name::new(segments.join("."), span)));
        }
        // An item name is a value or type name, or an operator in
        // parentheses (`(==)`: the method names of the operator classes
        // are surface names like any other, decision D2).
        let item_name = |p: &mut Self| -> Result<Name> {
            let nspan = p.peek().span;
            match p.peek_tok().clone() {
                Tok::VarId(s) | Tok::ConId(s) => {
                    p.bump();
                    Ok(Name::new(s, nspan))
                }
                Tok::LParen => {
                    p.bump();
                    let op = match p.peek_tok().clone() {
                        Tok::Op(s) => s,
                        // The contextual Pipe rule (surface grammar
                        // local amendments section 6): a bare `|` in
                        // operator-name position is the operator `|`.
                        Tok::Pipe => "|".to_string(),
                        Tok::Dollar => "$".to_string(),
                        t => {
                            return Err(p.err(format!(
                                "expected an operator name in parentheses, found {}",
                                describe(&t)
                            )))
                        }
                    };
                    p.bump();
                    p.expect(&Tok::RParen, "`)`")?;
                    Ok(Name::new(op, nspan))
                }
                t => Err(p.err(format!(
                    "expected an exported name, found {}",
                    describe(&t)
                ))),
            }
        };
        let mut segments = vec![item_name(self)?];
        while self.at(&Tok::Dot) {
            self.bump();
            segments.push(item_name(self)?);
        }
        if segments.len() == 1 {
            Ok(ExportItem::Name(segments.remove(0)))
        } else {
            Ok(ExportItem::Member(ConPath { segments }))
        }
    }

    /// One module argument: a static name (an `instance` dictionary or a
    /// top-level value) or a literal (module parameters as module
    /// arguments; the arguments are static so the instantiation is a
    /// compilation unit, not a runtime application).
    fn parse_module_arg(&mut self) -> Result<ModuleArg> {
        let span = self.peek().span;
        match self.peek_tok().clone() {
            Tok::Int(v) => {
                self.bump();
                Ok(ModuleArg::Int(v, span))
            }
            Tok::Op(s) if s == "-" && matches!(self.peek_tok_at(1), Some(Tok::Int(_))) => {
                self.bump();
                match self.peek_tok().clone() {
                    Tok::Int(v) => {
                        self.bump();
                        Ok(ModuleArg::Int(format!("-{v}"), span))
                    }
                    _ => unreachable!(),
                }
            }
            Tok::CharLit(c) => {
                self.bump();
                Ok(ModuleArg::Char(c, span))
            }
            Tok::ConId(_) => {
                let path = self.parse_con_path()?;
                let mut quals: Vec<Name> = Vec::new();
                for p in &path.segments[..path.segments.len().saturating_sub(1)] {
                    quals.push(p.clone());
                }
                let name = path
                    .segments
                    .last()
                    .cloned()
                    .expect("a con path has a name");
                Ok(ModuleArg::Name { quals, name })
            }
            Tok::VarId(s) if s != "_" => {
                self.bump();
                Ok(ModuleArg::Name {
                    quals: Vec::new(),
                    name: Name::new(s, span),
                })
            }
            Tok::LParen => {
                self.bump();
                self.expect(&Tok::RParen, "`)` for a unit argument")?;
                Ok(ModuleArg::Unit(span))
            }
            t => Err(self.err(format!(
                "a module argument is a static name or literal, found {}",
                describe(&t)
            ))),
        }
    }

    fn parse_signature(&mut self) -> Result<SigDecl> {
        let span = self.expect(&Tok::Signature, "`signature`")?.span;
        let name = self.parse_ctor_name("a signature name")?;
        let params = self.parse_params()?;
        self.expect(&Tok::Where, "`where`")?;
        let items = self.parse_block_items("the signature block", |p| p.parse_sig_item())?;
        let mut type_members = Vec::new();
        let mut member_decls = Vec::new();
        let mut methods = Vec::new();
        let mut defaults = Vec::new();
        let mut laws = Vec::new();
        for it in items {
            match it {
                SigItem::Member(d) => {
                    type_members.push(sig_member_name(&d));
                    member_decls.push(d);
                }
                SigItem::Method(m) => methods.push(m),
                SigItem::Default(eq) => defaults.push(eq),
                SigItem::Law(l) => laws.push(l),
            }
        }
        Ok(SigDecl { name, params, type_members, member_decls, methods, defaults, laws, span })
    }

    /// One signature block item: an associated type member (`opaque type`
    /// or `record`), a method signature (modules and compilation
    /// specification section 1; foreign function interface specification
    /// section 2), a method's default equation, or a class `law`
    /// declaration (primitive operations and inline target IR
    /// specification section 5). Members are spliced ahead of the
    /// signature so its method types resolve them (decision D65).
    fn parse_sig_item(&mut self) -> Result<SigItem> {
        if self.at(&Tok::Opaque) {
            return Ok(SigItem::Member(Decl::OpaqueType(self.parse_opaque_type()?)));
        }
        if self.at(&Tok::Record) {
            return Ok(SigItem::Member(Decl::Record(self.parse_record()?)));
        }
        if self.at(&Tok::Law) {
            self.expect(&Tok::Law, "`law`")?;
            let name = self.parse_value_name()?;
            self.expect(&Tok::ColonColon, "`::`")?;
            let ty = self.parse_type()?;
            return Ok(SigItem::Law((name, ty)));
        }
        if self.parse_modifier()?.is_some() {
            return Err(self.err(
                "modifiers on signature methods are not supported in the bootstrap slice",
            ));
        }
        // A method name followed by `::` declares the method; followed by
        // patterns and `=` it is the method's default, as at top level.
        let name = self.parse_value_name()?;
        if self.at(&Tok::ColonColon) {
            self.bump();
            let ty = self.parse_type()?;
            return Ok(SigItem::Method((name, ty)));
        }
        Ok(SigItem::Default(self.parse_equation_rest(name, true)?))
    }

    /// `opaque type T [params] :: Type` (foreign function interface
    /// specification section 2): an abstract foreign resource with no
    /// constructors and no layout projection.
    /// `type R params = refine (x :: T) with p` (refinement types
    /// design): the refinement `R` of the container `T` by the decidable
    /// predicate `p` over the refined binder `x`. The binder takes the
    /// dependent binder's `::` or the design note's `:`.
    fn parse_refine(&mut self) -> Result<RefineDecl> {
        let span = self.expect(&Tok::TypeKw, "`type`")?.span;
        let name = self.parse_ctor_name("a refinement name")?;
        let params = self.parse_params()?;
        if self.at(&Tok::ColonColon) {
            return Err(self.err(
                "kind signatures on refinement declarations are not supported in the bootstrap slice",
            ));
        }
        self.expect(&Tok::Equals, "`=`")?;
        match self.peek_tok().clone() {
            Tok::VarId(s) if s == "refine" => {
                self.bump();
            }
            t => {
                return Err(self.err(format!(
                    "expected `refine (x :: T) with p` (a `type` declaration is a refinement; `opaque type T :: Type` declares an abstract foreign resource), found {}",
                    describe(&t)
                )))
            }
        }
        self.expect(&Tok::LParen, "the refined binder `(x :: T)`")?;
        let binder = match self.peek_tok().clone() {
            Tok::VarId(s) if s != "_" => {
                let span = self.peek().span;
                self.bump();
                Name::new(s, span)
            }
            t => {
                return Err(self.err(format!(
                    "expected the refined binder's name, found {}",
                    describe(&t)
                )))
            }
        };
        let colon = self.at(&Tok::ColonColon)
            || matches!(self.peek_tok(), Tok::Op(s) if s == ":");
        if !colon {
            return Err(self.err(
                "expected `::` between the refined binder and its container type",
            ));
        }
        self.bump();
        let base = self.parse_type()?;
        self.expect(&Tok::RParen, "`)` after the refined binder")?;
        self.expect(&Tok::With, "`with` before the refinement's predicate")?;
        let pred = self.parse_type()?;
        Ok(RefineDecl { name, params, binder, base, pred, span })
    }

    /// `type family Name params [:: Kind] [where { Name pats = rhs; ... } | = rhs]`
    fn parse_type_family(&mut self) -> Result<TypeFamilyDecl> {
        let span = self.expect(&Tok::TypeKw, "`type`")?.span;
        match self.peek_tok().clone() {
            Tok::VarId(s) if s == "family" => {
                self.bump();
            }
            t => {
                return Err(self.err(format!(
                    "expected `family` after `type`, found {}",
                    describe(&t)
                )));
            }
        }
        let name = self.parse_ctor_name("a type family name")?;
        let params = self.parse_params()?;
        let return_kind = if self.at(&Tok::ColonColon) {
            self.bump();
            Some(self.parse_type()?)
        } else {
            None
        };
        if self.at(&Tok::Where) {
            self.bump();
            let eqs = self.parse_block_items("the type family equations", |p| {
                let eq_span = p.peek().span;
                let head = p.parse_ctor_name("the type family name")?;
                let mut lhs_args = Vec::new();
                while p.starts_type_atom() {
                    lhs_args.push(p.parse_type_atom()?);
                }
                p.expect(&Tok::Equals, "`=` in type family equation")?;
                let rhs = p.parse_type()?;
                Ok(TypeFamilyEq { head, lhs_args, rhs, span: eq_span })
            })?;
            Ok(TypeFamilyDecl {
                name,
                params,
                return_kind,
                closed: true,
                eqs,
                span,
            })
        } else if self.at(&Tok::Equals) {
            self.bump();
            let rhs = self.parse_type()?;
            let lhs_args = params
                .iter()
                .map(|b| Type::Var(b.name.clone(), b.name.span))
                .collect();
            let eq = TypeFamilyEq {
                head: name.clone(),
                lhs_args,
                rhs,
                span,
            };
            Ok(TypeFamilyDecl {
                name,
                params,
                return_kind,
                closed: true,
                eqs: vec![eq],
                span,
            })
        } else {
            Ok(TypeFamilyDecl {
                name,
                params,
                return_kind,
                closed: false,
                eqs: Vec::new(),
                span,
            })
        }
    }

    /// `type instance Family pat1 ... = rhs`
    fn parse_type_instance(&mut self) -> Result<TypeInstanceDecl> {
        let span = self.expect(&Tok::TypeKw, "`type`")?.span;
        self.expect(&Tok::Instance, "`instance` after `type`")?;
        let family = self.parse_con_path()?;
        let mut lhs_args = Vec::new();
        while self.starts_type_atom() {
            lhs_args.push(self.parse_type_atom()?);
        }
        self.expect(&Tok::Equals, "`=` in `type instance`")?;
        let rhs = self.parse_type()?;
        Ok(TypeInstanceDecl { family, lhs_args, rhs, span })
    }

    /// `data family Name params [:: Type]`
    fn parse_data_family(&mut self) -> Result<DataFamilyDecl> {
        let span = self.expect(&Tok::Data, "`data`")?.span;
        match self.peek_tok().clone() {
            Tok::VarId(s) if s == "family" => {
                self.bump();
            }
            t => {
                return Err(self.err(format!(
                    "expected `family` after `data`, found {}",
                    describe(&t)
                )));
            }
        }
        let name = self.parse_ctor_name("a data family name")?;
        let params = self.parse_params()?;
        if self.at(&Tok::ColonColon) {
            self.bump();
            let rk = self.parse_type()?;
            if !matches!(&rk, Type::Con(p, _) if p.parts().as_slice() == ["Type"]) {
                return Err(Error::at(
                    rk.span(),
                    "a `data family` result kind must be `Type`",
                ));
            }
        }
        Ok(DataFamilyDecl { name, params, span })
    }

    /// `data instance Family pat1 ... where { Ctor :: ... }`
    fn parse_data_instance(&mut self) -> Result<DataInstanceDecl> {
        let span = self.expect(&Tok::Data, "`data`")?.span;
        self.expect(&Tok::Instance, "`instance` after `data`")?;
        let family = self.parse_con_path()?;
        let mut lhs_args = Vec::new();
        while self.starts_type_atom() {
            lhs_args.push(self.parse_type_atom()?);
        }
        self.expect(&Tok::Where, "`where` in `data instance`")?;
        let ctors = self.parse_block_items("the constructor block", |p| {
            let attrs = p.parse_attr_list()?;
            let name = p.parse_ctor_name("a constructor name")?;
            p.expect(&Tok::ColonColon, "`::`")?;
            let ty = p.parse_type()?;
            let span = name.span;
            Ok(CtorDecl { attrs, name, ty, span })
        })?;
        Ok(DataInstanceDecl { family, lhs_args, ctors, span })
    }

    fn parse_opaque_type(&mut self) -> Result<OpaqueTypeDecl> {
        let span = self.expect(&Tok::Opaque, "`opaque`")?.span;
        self.expect(&Tok::TypeKw, "`type` after `opaque`")?;
        let name = self.parse_ctor_name("an opaque type name")?;
        let params = self.parse_params()?;
        self.expect(&Tok::ColonColon, "`::`")?;
        let kind = self.parse_type()?;
        Ok(OpaqueTypeDecl { name, params, kind, span })
    }

    fn parse_method_signature(&mut self) -> Result<(Name, Type)> {
        if self.parse_modifier()?.is_some() {
            return Err(self.err(
                "modifiers on signature methods are not supported in the bootstrap slice",
            ));
        }
        let name = self.parse_value_name()?;
        self.expect(&Tok::ColonColon, "`::`")?;
        let ty = self.parse_type()?;
        Ok((name, ty))
    }

    /// `effect L [params] where { op :: ty, ... }`: a user-declared effect
    /// whose operations are ordinary functions performing the label
    /// (design/effects-capabilities-sequencing.md section 2). Parameters
    /// are region identities: `r` or `(r :: Region)`.
    fn parse_effect_decl(&mut self) -> Result<EffectDecl> {
        let span = self.expect(&Tok::Effect, "`effect`")?.span;
        let name = self.parse_ctor_name("an effect name")?;
        let mut params = Vec::new();
        let mut param_kinds = Vec::new();
        while !self.at(&Tok::Where) {
            if self.at(&Tok::LParen) {
                self.bump();
                let p = self.parse_value_name()?;
                let mut kind_opt = None;
                if self.at(&Tok::ColonColon) {
                    self.bump();
                    let kind = self.parse_ctor_name("a kind name")?;
                    if kind.text != "Region" && kind.text != "Type" {
                        return Err(Error::at(
                            kind.span,
                            "effect parameters must have kind `Region` or `Type` (`(r :: Region)` or `(e :: Type)`)",
                        ));
                    }
                    kind_opt = Some(kind.text);
                }
                self.expect(&Tok::RParen, "`)`")?;
                params.push(p);
                param_kinds.push(kind_opt);
            } else if let Tok::VarId(s) = self.peek_tok().clone() {
                if s == "_" {
                    return Err(self.err("an effect parameter needs a name"));
                }
                let sp = self.peek().span;
                self.bump();
                params.push(Name::new(s, sp));
                param_kinds.push(None);
            } else {
                return Err(self.err(format!(
                    "expected an effect parameter or `where`, found {}",
                    describe(self.peek_tok())
                )));
            }
            if params.len() > 1 {
                return Err(Error::at(
                    span,
                    "an effect takes at most one parameter in the bootstrap slice",
                ));
            }
        }
        self.expect(&Tok::Where, "`where`")?;
        let raw_ops = self.parse_block_items("the effect block", |p| {
            let attrs = p.parse_attr_list()?;
            let mut multishot = false;
            for attr in attrs {
                if attr.name() == "multishot" && attr.args.is_none() {
                    multishot = true;
                } else {
                    return Err(Error::at(
                        attr.span,
                        format!(
                            "unsupported attribute `#[{}]` on effect operation (only `#[multishot]` is allowed)",
                            attr.name()
                        ),
                    ));
                }
            }
            let (op_name, op_ty) = p.parse_method_signature()?;
            Ok((op_name, op_ty, multishot))
        })?;
        if raw_ops.is_empty() {
            return Err(Error::at(span, "an effect needs at least one operation"));
        }
        let mut ops = Vec::with_capacity(raw_ops.len());
        let mut op_multishot = Vec::with_capacity(raw_ops.len());
        for (op_name, op_ty, ms) in raw_ops {
            ops.push((op_name, op_ty));
            op_multishot.push(ms);
        }
        Ok(EffectDecl { name, params, param_kinds, ops, op_multishot, span })
    }

    fn parse_instance(&mut self) -> Result<InstDecl> {
        let start = self.peek().span;
        let implicit = self.at(&Tok::Implicit);
        if implicit {
            self.bump();
        }
        self.expect(&Tok::Instance, "`instance`")?;
        let name = self.parse_ctor_name("an instance name")?;
        let params = self
            .parse_params()?
            .into_iter()
            .map(|b| b.name)
            .collect::<Vec<_>>();
        self.expect(&Tok::ColonColon, "`::`")?;
        let spec = self.parse_type()?;
        let (ctx, target) = match spec {
            Type::Using(ctx, target, _) => (ctx, *target),
            other => (Vec::new(), other),
        };
        self.expect(&Tok::Where, "`where`")?;
        let is_represent = matches!(
            &target,
            Type::App(f, _, _)
                if matches!(
                    f.as_ref(),
                    Type::App(g, _, _)
                        if matches!(g.as_ref(), Type::Con(p, _) if p.parts().last() == Some(&"Represent"))
                )
        );
        enum InstItem {
            Method(Equation),
            Sig((Name, Type)),
            Builder(ReprBuilder),
            Justify(ReprJustify),
            Specialize(ReprSpecialize),
        }
        // A block item is a method equation, a method signature restating the
        // class method at this instance with obligations over its arguments,
        // or (for `Represent`) a constructor builder, `justify`, or `specialize` clause.
        let items = self.parse_block_items("the instance block", |p| {
            if is_represent && p.at(&Tok::Justify) {
                let jspan = p.bump().span;
                let target = if matches!(p.peek_tok(), Tok::VarId(s) if s == "view") {
                    p.bump();
                    ReprJustifyTarget::View
                } else {
                    ReprJustifyTarget::Ctor(p.parse_ctor_name("a constructor name or `view`")?)
                };
                let mut pats = Vec::new();
                while p.starts_atomic_pattern() {
                    pats.push(p.parse_atomic_pattern()?);
                }
                p.expect(&Tok::Equals, "`=`")?;
                let proof = p.parse_term()?;
                return Ok(InstItem::Justify(ReprJustify { target, pats, proof, span: jspan }));
            }
            if is_represent && matches!(p.peek_tok(), Tok::VarId(s) if s == "specialize") {
                let sspan = p.bump().span;
                let target = if matches!(p.peek_tok(), Tok::ConId(_)) {
                    let mut quals = Vec::new();
                    loop {
                        if let Tok::ConId(c) = p.peek_tok().clone() {
                            let csp = p.bump().span;
                            quals.push(Name::new(c, csp));
                            p.expect(&Tok::Dot, "`.` in qualified function name")?;
                            if !matches!(p.peek_tok(), Tok::ConId(_)) {
                                break;
                            }
                        } else {
                            break;
                        }
                    }
                    let name = p.parse_value_name()?;
                    VarPath { quals, name }
                } else {
                    let name = p.parse_value_name()?;
                    VarPath { quals: Vec::new(), name }
                };
                let mut pats = Vec::new();
                while p.starts_atomic_pattern() {
                    pats.push(p.parse_atomic_pattern()?);
                }
                p.expect(&Tok::Equals, "`=`")?;
                let rhs = p.parse_term()?;
                let justify = if p.at(&Tok::Justify) {
                    p.bump();
                    Some(p.parse_term()?)
                } else {
                    None
                };
                return Ok(InstItem::Specialize(ReprSpecialize {
                    target,
                    pats,
                    rhs,
                    justify,
                    span: sspan,
                }));
            }
            if is_represent && matches!(p.peek_tok(), Tok::ConId(_)) {
                let ctor = p.parse_ctor_name("a constructor name")?;
                let bspan = ctor.span;
                let mut pats = Vec::new();
                while p.starts_atomic_pattern() {
                    pats.push(p.parse_atomic_pattern()?);
                }
                p.expect(&Tok::Equals, "`=`")?;
                let body = p.parse_term()?;
                return Ok(InstItem::Builder(ReprBuilder { ctor, pats, body, span: bspan }));
            }
            if p.parse_modifier()?.is_some() {
                return Err(p.err(
                    "modifiers on instance methods are not supported in the bootstrap slice",
                ));
            }
            let name = p.parse_value_name()?;
            if p.at(&Tok::ColonColon) {
                p.bump();
                let ty = p.parse_type()?;
                return Ok(InstItem::Sig((name, ty)));
            }
            p.parse_equation_rest(name, true).map(InstItem::Method)
        })?;
        let mut methods = Vec::new();
        let mut method_sigs = Vec::new();
        let mut repr_builders = Vec::new();
        let mut repr_justifies = Vec::new();
        let mut repr_specializes = Vec::new();
        for it in items {
            match it {
                InstItem::Method(eq) => methods.push(eq),
                InstItem::Sig(sig) => method_sigs.push(sig),
                InstItem::Builder(b) => repr_builders.push(b),
                InstItem::Justify(j) => repr_justifies.push(j),
                InstItem::Specialize(s) => repr_specializes.push(s),
            }
        }
        Ok(InstDecl {
            implicit,
            name,
            params,
            ctx,
            target,
            methods,
            method_sigs,
            repr_builders,
            repr_justifies,
            repr_specializes,
            span: start,
        })
    }

    fn at_deriving_clause_at(&self, offset: usize) -> bool {
        matches!(self.peek_tok_at(offset), Some(Tok::VarId(s)) if s == "deriving")
            && matches!(
                self.peek_tok_at(offset + 1),
                Some(Tok::LParen | Tok::ConId(_))
            )
    }

    fn at_deriving_clause(&self) -> bool {
        self.at_deriving_clause_at(0)
    }

    fn parse_deriving_clause(&mut self) -> Result<Vec<ConPath>> {
        match self.peek_tok() {
            Tok::VarId(s) if s == "deriving" => {
                self.bump();
            }
            _ => return Err(self.err("expected `deriving`")),
        }
        let mut classes = Vec::new();
        if self.at(&Tok::LParen) {
            self.bump();
            if !self.at(&Tok::RParen) {
                loop {
                    classes.push(self.parse_con_path()?);
                    if self.at(&Tok::Comma) {
                        self.bump();
                        if self.at(&Tok::RParen) {
                            break;
                        }
                    } else {
                        break;
                    }
                }
            }
            self.expect(&Tok::RParen, "`)` closing `deriving` list")?;
        } else {
            classes.push(self.parse_con_path()?);
        }
        Ok(classes)
    }

    fn parse_trailing_deriving(&mut self, deriving: &mut Vec<ConPath>) -> Result<()> {
        loop {
            if self.at_deriving_clause() {
                deriving.extend(self.parse_deriving_clause()?);
            } else if self.at(&Tok::Semicolon)
                && self.peek().virtual_
                && self.at_deriving_clause_at(1)
            {
                self.bump();
                deriving.extend(self.parse_deriving_clause()?);
            } else {
                break;
            }
        }
        Ok(())
    }

    fn expand_axiom_decls(decls: Vec<Decl>) -> Vec<Decl> {
        fn count_value_arrows(ty: &Type) -> usize {
            match ty {
                Type::Forall(_, body, _) | Type::Using(_, body, _) => count_value_arrows(body),
                Type::Fun { res, .. } | Type::DepFun(_, _, _, _, res, _) => 1 + count_value_arrows(res),
                _ => 0,
            }
        }
        let mut out = Vec::with_capacity(decls.len());
        for d in decls {
            match d {
                Decl::ValueSig {
                    name,
                    modifier: Some(m),
                    owned_attrs,
                    ty,
                    span,
                } if m.text == "axiom" => {
                    let arity = count_value_arrows(&ty);
                    let pats: Vec<Pat> = (0..arity)
                        .map(|i| Pat::Var(Name::new(format!("_ax{i}"), span), span))
                        .collect();
                    let todo_term = Term::App(
                        Box::new(Term::Var(VarPath {
                            quals: vec![Name::new("Proof", span)],
                            name: Name::new("todo", span),
                        })),
                        vec![Term::Str(format!("axiom {}", name.text), span)],
                        span,
                    );
                    out.push(Decl::ValueSig {
                        name: name.clone(),
                        modifier: Some(Name::new("proof", m.span)),
                        owned_attrs,
                        ty,
                        span,
                    });
                    out.push(Decl::Equation {
                        modifier: Some(Name::new("proof", m.span)),
                        eq: std::sync::Arc::new(Equation {
                            name,
                            pats,
                            guard: None,
                            body: todo_term,
                            locals: Vec::new(),
                            attrs: Vec::new(),
                            span,
                        }),
                    });
                }
                other => out.push(other),
            }
        }
        out
    }

    fn parse_prop_decl(&mut self) -> Result<PropDecl> {
        let span = self.bump().span;
        let name = match self.peek_tok().clone() {
            Tok::ConId(s) | Tok::VarId(s) => {
                let sp = self.bump().span;
                Name::new(s, sp)
            }
            t => {
                return Err(self.err(format!(
                    "expected a proposition name after `prop`, found {}",
                    describe(&t)
                )));
            }
        };
        let params = self.parse_params()?;
        self.expect(&Tok::Equals, "`=` in `prop` declaration")?;
        let body = self.parse_type()?;
        Ok(PropDecl { name, params, body, span })
    }
    fn parse_data(&mut self) -> Result<DataDecl> {
        let span = self.expect(&Tok::Data, "`data`")?.span;
        let name = self.parse_ctor_name("a data type name")?;
        let params = self.parse_params()?;
        let mut is_prop = false;
        if self.at(&Tok::ColonColon) {
            self.bump();
            let rk = self.parse_type()?;
            match &rk {
                Type::Con(p, _) if p.parts().as_slice() == ["Prop"] => {
                    is_prop = true;
                }
                Type::Con(p, _) if p.parts().as_slice() == ["Type"] => {
                    is_prop = false;
                }
                _ => {
                    return Err(Error::at(
                        rk.span(),
                        "a `data` declaration result kind must be `Type` or `Prop`",
                    ));
                }
            }
        }
        let mut deriving = Vec::new();
        while self.at_deriving_clause() {
            deriving.extend(self.parse_deriving_clause()?);
        }
        self.expect(&Tok::Where, "`where`")?;
        let mut ctors = Vec::new();
        let items = self.parse_block_items("the constructor block", |p| {
            if p.at_deriving_clause() {
                Ok(Err(p.parse_deriving_clause()?))
            } else {
                let attrs = p.parse_attr_list()?;
                let name = p.parse_ctor_name("a constructor name")?;
                p.expect(&Tok::ColonColon, "`::`")?;
                let ty = p.parse_type()?;
                let span = name.span;
                Ok(Ok(CtorDecl { attrs, name, ty, span }))
            }
        })?;
        for item in items {
            match item {
                Ok(c) => ctors.push(c),
                Err(ds) => deriving.extend(ds),
            }
        }
        self.parse_trailing_deriving(&mut deriving)?;
        Ok(DataDecl { name, params, is_prop, ctors, deriving, span })
    }

    /// `record R params where { [erased] field :: T, ... }`.
    fn parse_record(&mut self) -> Result<RecordDecl> {
        let span = self.expect(&Tok::Record, "`record`")?.span;
        let name = self.parse_ctor_name("a record name")?;
        let params = self.parse_params()?;
        if self.at(&Tok::ColonColon) {
            return Err(self.err(
                "kind signatures on `record` declarations are not supported in the bootstrap slice",
            ));
        }
        let mut deriving = Vec::new();
        while self.at_deriving_clause() {
            deriving.extend(self.parse_deriving_clause()?);
        }
        self.expect(&Tok::Where, "`where`")?;
        let (fields, block_deriving) = self.parse_record_field_block_with_deriving()?;
        deriving.extend(block_deriving);
        self.parse_trailing_deriving(&mut deriving)?;
        Ok(RecordDecl { name, params, fields, deriving, span })
    }

    fn parse_record_field_block(&mut self) -> Result<Vec<FieldDecl>> {
        self.parse_block_items("the field block", |p| {
            // Attributes may prefix the field declaration or its type
            // (attribute annotations specification sections 1.1 and 4);
            // both spell the field's layout modifiers.
            let mut attrs = p.parse_attr_list()?;
            let erased = p.at(&Tok::Erased);
            if erased {
                p.bump();
            }
            let name = p.parse_value_name()?;
            p.expect(&Tok::ColonColon, "`::`")?;
            attrs.extend(p.parse_attr_list()?);
            let ty = p.parse_type()?;
            let span = name.span;
            Ok(FieldDecl { attrs, name, ty, erased, span })
        })
    }

    fn parse_record_field_block_with_deriving(&mut self) -> Result<(Vec<FieldDecl>, Vec<ConPath>)> {
        let mut fields = Vec::new();
        let mut deriving = Vec::new();
        let items = self.parse_block_items("the field block", |p| {
            if p.at_deriving_clause() {
                Ok(Err(p.parse_deriving_clause()?))
            } else {
                let mut attrs = p.parse_attr_list()?;
                let erased = p.at(&Tok::Erased);
                if erased {
                    p.bump();
                }
                let name = p.parse_value_name()?;
                p.expect(&Tok::ColonColon, "`::`")?;
                attrs.extend(p.parse_attr_list()?);
                let ty = p.parse_type()?;
                let span = name.span;
                Ok(Ok(FieldDecl { attrs, name, ty, erased, span }))
            }
        })?;
        for item in items {
            match item {
                Ok(f) => fields.push(f),
                Err(ds) => deriving.extend(ds),
            }
        }
        Ok((fields, deriving))
    }

    /// `codata C params where { obs :: T, ... }`: a coinductive type of
    /// observations (codata and guardedness design, section 2). The block
    /// has the shape of a record's field block, but an observation is
    /// always runtime code, never `erased` evidence.
    fn parse_codata(&mut self) -> Result<RecordDecl> {
        let span = self.expect(&Tok::Codata, "`codata`")?.span;
        let name = self.parse_ctor_name("a codata type name")?;
        let params = self.parse_params()?;
        if self.at(&Tok::ColonColon) {
            return Err(self.err(
                "kind signatures on `codata` declarations are not supported in the bootstrap slice",
            ));
        }
        self.expect(&Tok::Where, "`where`")?;
        let fields = self.parse_block_items("the observation block", |p| {
            let mut attrs = p.parse_attr_list()?;
            if p.at(&Tok::Erased) {
                return Err(p.err(
                    "an observation is runtime code, not erased evidence; `erased` is only for record fields",
                ));
            }
            let name = p.parse_value_name()?;
            p.expect(&Tok::ColonColon, "`::`")?;
            attrs.extend(p.parse_attr_list()?);
            let ty = p.parse_type()?;
            let span = name.span;
            Ok(FieldDecl { attrs, name, ty, erased: false, span })
        })?;
        Ok(RecordDecl { name, params, fields, deriving: Vec::new(), span })
    }

    fn parse_foreign(&mut self) -> Result<ForeignDecl> {
        let span = self.expect(&Tok::Foreign, "`foreign`")?.span;
        let is_import = match self.peek_tok() {
            Tok::Import => {
                self.bump();
                true
            }
            Tok::Export => {
                self.bump();
                false
            }
            t => {
                return Err(self.err(format!(
                    "expected `import` or `export` after `foreign`, found {}",
                    describe(t)
                )))
            }
        };
        let abi = match self.peek_tok() {
            Tok::Ccall => {
                self.bump();
                "ccall".to_string()
            }
            Tok::Component => {
                self.bump();
                "component".to_string()
            }
            t => {
                return Err(self.err(format!(
                    "expected `ccall` or `component`, found {}",
                    describe(t)
                )))
            }
        };
        let symbol = match self.peek_tok().clone() {
            Tok::StrLit(s) => {
                self.bump();
                s
            }
            t => {
                return Err(self.err(format!(
                    "expected the foreign symbol string, found {}",
                    describe(&t)
                )))
            }
        };
        let name = self.parse_value_name()?;
        self.expect(&Tok::ColonColon, "`::`")?;
        let ty = self.parse_type()?;
        Ok(ForeignDecl { is_import, abi, symbol, name, ty, span })
    }

    fn parse_fixity(&mut self) -> Result<FixityDecl> {
        let span = self.peek().span;
        let assoc = match self.bump().tok {
            Tok::Infix => Assoc::None,
            Tok::Infixl => Assoc::Left,
            _ => Assoc::Right,
        };
        let prec = match self.peek_tok().clone() {
            Tok::Int(v) => {
                self.bump();
                match v.parse::<u8>() {
                    Ok(d) if d <= 9 => d,
                    _ => {
                        return Err(self.err(format!(
                            "fixity precedence {v} is out of range; precedences run from 0 to 9"
                        )))
                    }
                }
            }
            t => {
                return Err(self.err(format!(
                    "expected a fixity precedence between 0 and 9, found {}",
                    describe(&t)
                )))
            }
        };
        let mut ops = Vec::new();
        loop {
            let op_span = self.peek().span;
            match self.peek_tok().clone() {
                Tok::Op(s) => {
                    self.bump();
                    ops.push(Name::new(s, op_span));
                }
                // The contextual Pipe rule (surface grammar local
                // amendments section 6): `infixl 4 |` declares the `|`
                // operator's fixity.
                Tok::Pipe => {
                    self.bump();
                    ops.push(Name::new("|", op_span));
                }
                Tok::Dollar => {
                    self.bump();
                    ops.push(Name::new("$", op_span));
                }
                t => {
                    return Err(self.err(format!(
                        "expected an operator in the fixity declaration, found {}",
                        describe(&t)
                    )))
                }
            }
            if self.at(&Tok::Comma) {
                self.bump();
            } else {
                break;
            }
        }
        for op in &ops {
            self.own_fixities
                .insert(&op.text, assoc, prec)
                .map_err(|e| Error::at(op.span, e.message))?;
        }
        Ok(FixityDecl { assoc, prec, ops, span })
    }

    /// Parameters of `data`, `record`, `signature` and `instance`:
    /// `x`, `X`, `(x :: T)` or `{x}`. Annotations survive: on `data` and
    /// `record` parameters they classify type parameters versus index
    /// values (dependent core kernel design, section 5); on `signature`
    /// parameters they state the kind (`Functor (f :: Type -> Type)`). A
    /// capitalized bare parameter (`signature Functor F`) is a type
    /// variable in a constructor's spelling.
    fn parse_params(&mut self) -> Result<Vec<TypeBinder>> {
        let mut binders = Vec::new();
        loop {
            match self.peek_tok() {
                Tok::VarId(s) if s != "_" && !self.at_deriving_clause() => {
                    let span = self.peek().span;
                    let name = Name::new(s.clone(), span);
                    self.bump();
                    binders.push(TypeBinder { name, ann: None, implicit: false });
                }
                Tok::ConId(s) => {
                    // A capitalized bare parameter (`signature Functor
                    // F`): a type variable in a constructor's spelling.
                    let span = self.peek().span;
                    let name = Name::new(s.clone(), span);
                    self.bump();
                    binders.push(TypeBinder { name, ann: None, implicit: false });
                }
                Tok::LParen | Tok::LBrace => {
                    binders.push(self.parse_type_binder()?);
                }
                _ => break,
            }
        }
        Ok(binders)
    }

    fn parse_ctor_name(&mut self, what: &str) -> Result<Name> {
        let span = self.peek().span;
        match self.peek_tok().clone() {
            Tok::ConId(s) => {
                self.bump();
                Ok(Name::new(s, span))
            }
            t => Err(self.err(format!("expected {what}, found {}", describe(&t)))),
        }
    }

    // ------------------------------------------------------ local blocks

    fn parse_local_decl(&mut self) -> Result<LocalDecl> {
        if self.parse_modifier()?.is_some() {
            return Err(self.err(
                "modifiers on local declarations are not supported in the bootstrap slice",
            ));
        }
        let span = self.peek().span;
        match self.peek_tok().clone() {
            Tok::VarId(s) if s != "_" => match self.peek_tok_at(1) {
                Some(Tok::ColonColon) => {
                    let name = self.parse_value_name()?;
                    self.bump();
                    let ty = self.parse_type()?;
                    Ok(LocalDecl::Sig { name, ty, span })
                }
                Some(Tok::At) => {
                    let pat = self.parse_pattern()?;
                    self.expect(&Tok::Equals, "`=`")?;
                    let body = self.parse_term()?;
                    Ok(LocalDecl::Bind { pat, body, span })
                }
                Some(Tok::Equals) => {
                    let name = self.parse_value_name()?;
                    self.parse_equation_rest(name, false).map(|eq| LocalDecl::Eq {
                        name: eq.name,
                        pats: eq.pats,
                        body: eq.body,
                        span,
                    })
                }
                _ => {
                    let name = self.parse_value_name()?;
                    self.parse_equation_rest(name, false).map(|eq| LocalDecl::Eq {
                        name: eq.name,
                        pats: eq.pats,
                        body: eq.body,
                        span,
                    })
                }
            },
            Tok::LParen => {
                if matches!(self.peek_tok_at(1), Some(Tok::Op(_)))
                    && matches!(self.peek_tok_at(2), Some(Tok::RParen))
                {
                    let name = self.parse_value_name()?;
                    if self.at(&Tok::ColonColon) {
                        self.bump();
                        let ty = self.parse_type()?;
                        Ok(LocalDecl::Sig { name, ty, span })
                    } else {
                        self.parse_equation_rest(name, false).map(|eq| LocalDecl::Eq {
                            name: eq.name,
                            pats: eq.pats,
                            body: eq.body,
                            span,
                        })
                    }
                } else {
                    let pat = self.parse_pattern()?;
                    self.expect(&Tok::Equals, "`=`")?;
                    let body = self.parse_term()?;
                    Ok(LocalDecl::Bind { pat, body, span })
                }
            }
            Tok::VarId(_)
            | Tok::ConId(_)
            | Tok::Int(_)
            | Tok::StrLit(_)
            | Tok::CharLit(_)
            | Tok::SymLit(_)
            | Tok::Underscore => {
                // `VarId` reaches here only as the wildcard binder `_`
                // (`let _ = e`: the purposeful discard of the
                // `Result` must-use default; attribute annotations
                // specification section 10).
                let pat = self.parse_pattern()?;
                self.expect(&Tok::Equals, "`=`")?;
                let body = self.parse_term()?;
                Ok(LocalDecl::Bind { pat, body, span })
            }
            Tok::Tilde => {
                // `~ name = term`, a memo binding (laziness and reclamation
                // specification). Only irrefutable variable patterns.
                self.bump();
                let name_span = self.peek().span;
                let pat = match self.peek_tok().clone() {
                    Tok::VarId(s) if s != "_" => {
                        self.bump();
                        Pat::Var(Name::new(s, name_span), name_span)
                    }
                    Tok::Underscore => {
                        self.bump();
                        Pat::Wild(name_span)
                    }
                    t => {
                        return Err(self.err(format!(
                            "expected a memo binding name after `~`, found {}",
                            describe(&t)
                        )))
                    }
                };
                self.expect(&Tok::Equals, "`=` after the memo binding")?;
                let body = self.parse_term()?;
                Ok(LocalDecl::Lazy { pat, body, span })
            }
            t => Err(self.err(format!("expected a local declaration, found {}", describe(&t)))),
        }
    }

    // ---------------------------------------------------------- patterns

    fn starts_atomic_pattern(&self) -> bool {
        matches!(
            self.peek_tok(),
            Tok::VarId(_) | Tok::ConId(_) | Tok::Int(_) | Tok::StrLit(_) | Tok::CharLit(_)
                | Tok::SymLit(_) | Tok::TypeNameLit(_) | Tok::LParen | Tok::LBracket
                | Tok::Underscore | Tok::Tilde
        ) || matches!(self.peek_tok(), Tok::Op(s) if s == "-")
    }

    fn parse_pattern(&mut self) -> Result<Pat> {
        let pat = self.parse_pattern_cons()?;
        if self.at(&Tok::ColonColon) {
            return Err(self.err(
                "pattern type annotations are not supported in the bootstrap slice",
            ));
        }
        Ok(pat)
    }

    fn parse_pattern_cons(&mut self) -> Result<Pat> {
        let head = self.parse_pattern_app()?;
        if matches!(self.peek_tok(), Tok::Op(s) if s == ":") {
            self.bump();
            let tail = self.parse_pattern_cons()?;
            let span = head.span();
            Ok(Pat::Cons(Box::new(head), Box::new(tail), span))
        } else {
            Ok(head)
        }
    }

    fn parse_pattern_app(&mut self) -> Result<Pat> {
        if matches!(self.peek_tok(), Tok::ConId(_)) {
            let path = self.parse_con_path()?;
            let span = path.span();
            if self.at(&Tok::LBrace) {
                let fields = self.parse_pattern_fields()?;
                return Ok(Pat::Record(path, fields, span));
            }
            let mut args = Vec::new();
            while self.starts_atomic_pattern() {
                args.push(self.parse_atomic_pattern()?);
            }
            Ok(Pat::Con(path, args, span))
        } else {
            self.parse_atomic_pattern()
        }
    }

    /// `{ x = p, ... }` after a constructor path; at least one field.
    fn parse_pattern_fields(&mut self) -> Result<Vec<(Name, Pat)>> {
        self.expect(&Tok::LBrace, "`{`")?;
        let mut fields = Vec::new();
        loop {
            let n_span = self.peek().span;
            let name = match self.peek_tok().clone() {
                Tok::VarId(s) if s != "_" => {
                    self.bump();
                    Name::new(s, n_span)
                }
                t => {
                    return Err(self.err(format!(
                        "expected a record field name in the pattern, found {}",
                        describe(&t)
                    )))
                }
            };
            self.expect(&Tok::Equals, "`=` in the record pattern field")?;
            let pat = self.parse_pattern()?;
            fields.push((name, pat));
            if self.at(&Tok::Comma) {
                self.bump();
            } else {
                break;
            }
        }
        self.expect(&Tok::RBrace, "`}` closing the record pattern")?;
        Ok(fields)
    }

    fn parse_atomic_pattern(&mut self) -> Result<Pat> {
        let span = self.peek().span;
        match self.peek_tok().clone() {
            Tok::Op(s) if s == "-" => {
                // Negative integer literal patterns fold the prefix minus
                // the way expressions do.
                self.bump();
                match self.parse_atomic_pattern()? {
                    Pat::Int(v, _) => Ok(Pat::Int(negate_literal(&v), span)),
                    other => Err(Error::at(
                        other.span(),
                        "only integer literals may be negated in patterns",
                    )),
                }
            }
            Tok::Underscore => {
                self.bump();
                Ok(Pat::Wild(span))
            }
            Tok::VarId(s) if s == "_" => {
                self.bump();
                Ok(Pat::Wild(span))
            }
            Tok::VarId(s) => {
                self.bump();
                if self.at(&Tok::At) {
                    self.bump();
                    let inner = self.parse_atomic_pattern()?;
                    Ok(Pat::As(Name::new(s, span), Box::new(inner), span))
                } else {
                    Ok(Pat::Var(Name::new(s, span), span))
                }
            }
            Tok::Int(v) => {
                self.bump();
                Ok(Pat::Int(v, span))
            }
            Tok::SymLit(s) => {
                // `'name` in pattern position: the interned `Sym`
                // constant, identity-tested (surface grammar local
                // amendments section 12).
                self.bump();
                Ok(Pat::Sym(s, span))
            }
            Tok::ConId(_) => {
                let path = self.parse_con_path()?;
                if self.at(&Tok::LBrace) {
                    let fields = self.parse_pattern_fields()?;
                    return Ok(Pat::Record(path, fields, span));
                }
                Ok(Pat::Con(path, Vec::new(), span))
            }
            Tok::LParen => {
                self.bump();
                if self.at(&Tok::RParen) {
                    self.bump();
                    return Ok(Pat::Unit(span));
                }
                let first = self.parse_pattern()?;
                if self.at(&Tok::Comma) {
                    let mut items = vec![first];
                    while self.at(&Tok::Comma) {
                        self.bump();
                        items.push(self.parse_pattern()?);
                    }
                    self.expect(&Tok::RParen, "`)` closing the tuple pattern")?;
                    return Ok(Pat::Tuple(items, span));
                }
                self.expect(&Tok::RParen, "`)`")?;
                Ok(first)
            }
            Tok::LBracket => {
                self.bump();
                let mut items = Vec::new();
                if !self.at(&Tok::RBracket) {
                    loop {
                        items.push(self.parse_pattern()?);
                        if self.at(&Tok::Comma) {
                            self.bump();
                        } else {
                            break;
                        }
                    }
                }
                self.expect(&Tok::RBracket, "`]` closing the list pattern")?;
                Ok(Pat::List(items, span))
            }
            Tok::StrLit(s) => {
                self.bump();
                Ok(Pat::Str(s, span))
            }
            Tok::CharLit(_) | Tok::FloatLit(_) => Err(self.err(
                "character and float literal patterns are not supported in the bootstrap slice",
            )),
            Tok::TypeNameLit(s) => Err(self.err(format!(
                "the type name quote `''{s}` belongs to a staging or macro name position (surface grammar local amendments section 12)"
            ))),
            Tok::Tilde => Err(self.err(
                "irrefutable (`~`) patterns are not supported in the bootstrap slice",
            )),
            t => Err(self.err(format!("expected a pattern, found {}", describe(&t)))),
        }
    }

    // ------------------------------------------------------------ terms

    fn starts_postfix(&self) -> bool {
        self.at_splice()
            || matches!(
                self.peek_tok(),
                Tok::VarId(_)
                    | Tok::ConId(_)
                    | Tok::Int(_)
                    | Tok::FloatLit(_)
                    | Tok::StrLit(_)
                    | Tok::CharLit(_)
                    | Tok::SymLit(_)
                    | Tok::TypeNameLit(_)
                    | Tok::LParen
                    | Tok::LBracket
                    | Tok::LQuote
                    | Tok::Underscore
            )
    }

    /// Is the token pair here a splice opener `$(`? The lexer emits
    /// `Dollar` + `LParen` sharing one span for the reserved `$(` token;
    /// a spaced `$ (` is ordinary reserved application (surface grammar).
    fn at_splice(&self) -> bool {
        matches!(self.peek_tok(), Tok::Dollar)
            && matches!(self.peek_tok_at(1), Some(Tok::LParen))
            && self.toks.get(self.pos).map(|t| t.span) == self.toks.get(self.pos + 1).map(|t| t.span)
    }

    fn parse_term(&mut self) -> Result<Term> {
        match self.peek_tok() {
            Tok::Backslash => self.parse_lambda(),
            Tok::Let => self.parse_let(),
            Tok::Letrec => self.parse_letrec(),
            Tok::Tilde => Err(self.err(
                "memo bindings (`~ pattern = term`) are not supported in the bootstrap slice",
            )),
            Tok::If => self.parse_if(),
            Tok::Case | Tok::Do => self.parse_annotation(),
            // `forget p from e`, `narrow e to T with w`, and `by <tactic>`
            // are contextual forms at term start: `forget`/`from`/`narrow`/`by`
            // stay ordinary names everywhere else (patterns, argument spines,
            // infix expressions like `by * constant` or `by == 0`).
            Tok::VarId(s) if s == "forget" => self.parse_forget(),
            Tok::VarId(s) if s == "narrow" => self.parse_narrow(),
            Tok::VarId(s) if s == "by" && self.starts_by_tactic() => self.parse_by_tactic(),
            Tok::VarId(s) if s == "calc" && self.starts_calc() => {
                self.parse_calc()
            }
            Tok::VarId(s) if s == "assert" && self.starts_assert_by() => self.parse_assert_by(),
            Tok::VarId(s) if s == "have" && self.starts_have_by() => self.parse_have_by(),
            Tok::Handle => self.parse_handle(),
            Tok::With => self.parse_with(),
            Tok::Forall => Err(self.err(
                "forall terms are not supported in the bootstrap slice; write the quantifier in a type",
            )),
            Tok::Sigma => Err(self.err(
                "Sigma terms are not supported in the bootstrap slice; write the pair type in a type",
            )),
            Tok::Using => Err(self.err(
                "using constraints in terms are not supported in the bootstrap slice",
            )),
            _ => self.parse_annotation(),
        }
    }

    /// `forget p from e` / `forget [p1, p2] from e` (refinement types
    /// design, "partial weakening"): the value at its refinement's
    /// predicate minus the named top-level conjuncts.
    fn parse_forget(&mut self) -> Result<Term> {
        let span = self.peek().span;
        self.bump();
        let mut atoms: Vec<Type> = Vec::new();
        if self.at(&Tok::LBracket) {
            self.bump();
            loop {
                atoms.push(self.parse_type()?);
                if self.at(&Tok::Comma) {
                    self.bump();
                } else {
                    break;
                }
            }
            self.expect(&Tok::RBracket, "`]` after the forgotten predicates")?;
        } else {
            atoms.push(self.parse_type()?);
        }
        match self.peek_tok() {
            Tok::VarId(s) if s == "from" => {
                self.bump();
            }
            t => {
                return Err(self.err(format!(
                    "expected `from` between the forgotten predicates and the value, found {}",
                    describe(&t)
                )))
            }
        }
        let value = self.parse_term()?;
        Ok(Term::Forget { atoms, value: Box::new(value), span })
    }

    fn starts_assert_by(&self) -> bool {
        // Look ahead past `assert` for `by` before `;` / `}` / EOF (balanced parens).
        let mut i = 1usize;
        let mut depth = 0usize;
        while let Some(tok) = self.peek_tok_at(i) {
            match tok {
                Tok::LParen | Tok::LBracket | Tok::LBrace => depth += 1,
                Tok::RParen | Tok::RBracket | Tok::RBrace => {
                    if depth == 0 {
                        return false;
                    }
                    depth -= 1;
                }
                Tok::Semicolon | Tok::Eof if depth == 0 => return false,
                Tok::VarId(s) if depth == 0 && s == "by" => return true,
                _ => {}
            }
            i += 1;
            if i > 128 {
                return false;
            }
        }
        false
    }

    fn starts_have_by(&self) -> bool {
        matches!(self.peek_tok_at(1), Some(Tok::VarId(_)))
            && matches!(self.peek_tok_at(2), Some(Tok::ColonColon))
    }

    /// `assert <Prop> by <tactic> in <rest>` (Verus-style inline erased assertion).
    fn parse_assert_by(&mut self) -> Result<Term> {
        let span = self.bump().span;
        let prev = self.stop_at_by;
        self.stop_at_by = true;
        let prop = self.parse_type();
        self.stop_at_by = prev;
        let prop = prop?;
        if !matches!(self.peek_tok(), Tok::VarId(s) if s == "by") {
            return Err(self.err("expected `by <tactic>` after `assert <Prop>`"));
        }
        let proof = self.parse_by_tactic()?;
        let after_proof_line = self.toks.get(self.pos.saturating_sub(1)).map(|t| t.span.line()).unwrap_or(span.line());
        if self.at(&Tok::Semicolon) || self.at(&Tok::Then) || self.at(&Tok::In) {
            self.bump();
        } else if self.peek().span.line() > after_proof_line
            && !matches!(self.peek_tok(), Tok::Eof | Tok::RBrace | Tok::RParen | Tok::RBracket)
        {
            // Layout-separated body on the next line (no semicolon required).
        } else {
            return Err(self.err("expected a newline, `;`, `then`, or `in` after `assert <Prop> by <tactic>`"));
        }
        let body = self.parse_term()?;
        let name = Name::new("_assert", span);
        Ok(Term::Let(
            vec![
                LocalDecl::Sig { name: name.clone(), ty: prop, span },
                LocalDecl::Eq { name, pats: Vec::new(), body: proof, span },
            ],
            Box::new(body),
            span,
        ))
    }

    /// `have <name> :: <Prop> by <tactic> in <rest>` (Lean-style local lemma).
    fn parse_have_by(&mut self) -> Result<Term> {
        let span = self.bump().span;
        let name = match self.peek_tok().clone() {
            Tok::VarId(s) => {
                let sp = self.bump().span;
                Name::new(s, sp)
            }
            t => {
                return Err(self.err(format!(
                    "expected a hypothesis name after `have`, found {}",
                    describe(&t)
                )));
            }
        };
        self.expect(&Tok::ColonColon, "`::` in `have <name> :: <Prop>`")?;
        let prev = self.stop_at_by;
        self.stop_at_by = true;
        let prop = self.parse_type();
        self.stop_at_by = prev;
        let prop = prop?;
        if !matches!(self.peek_tok(), Tok::VarId(s) if s == "by") {
            return Err(self.err("expected `by <tactic>` after `have <name> :: <Prop>`"));
        }
        let proof = self.parse_by_tactic()?;
        let after_proof_line = self.toks.get(self.pos.saturating_sub(1)).map(|t| t.span.line()).unwrap_or(span.line());
        if self.at(&Tok::Semicolon) || self.at(&Tok::Then) || self.at(&Tok::In) {
            self.bump();
        } else if self.peek().span.line() > after_proof_line
            && !matches!(self.peek_tok(), Tok::Eof | Tok::RBrace | Tok::RParen | Tok::RBracket)
        {
            // Layout-separated body on the next line (no semicolon required).
        } else {
            return Err(self.err("expected a newline, `;`, `then`, or `in` after `have <name> :: <Prop> by <tactic>`"));
        }
        let body = self.parse_term()?;
        Ok(Term::Let(
            vec![
                LocalDecl::Sig { name: name.clone(), ty: prop, span },
                LocalDecl::Eq { name, pats: Vec::new(), body: proof, span },
            ],
            Box::new(body),
            span,
        ))
    }

    fn starts_calc(&self) -> bool {
        let cur = self.peek();
        let Some(next) = self.toks.get(self.pos + 1) else {
            return false;
        };
        (matches!(next.tok, Tok::LBrace) && !next.virtual_)
            || (!next.virtual_ && next.span.line() > cur.span.line() && !matches!(next.tok, Tok::Eof | Tok::RBrace))
    }

    /// `calc` (braced or indentation-laid-out calculational proof chain, no semicolons required).
    fn parse_calc(&mut self) -> Result<Term> {
        let span = self.bump().span;
        let in_braces = matches!(self.peek_tok(), Tok::LBrace) && !self.peek().virtual_;
        let layout_col = if in_braces {
            self.bump();
            None
        } else {
            Some(self.peek().span.col())
        };
        let mut decls: Vec<LocalDecl> = Vec::new();
        let mut prev_rhs: Option<Type> = None;
        let mut step_idx = 0usize;
        while !self.at(&Tok::RBrace) && !self.at(&Tok::Eof) {
            if in_braces {
                while self.at(&Tok::Semicolon) {
                    self.bump();
                }
                if self.at(&Tok::RBrace) {
                    break;
                }
            } else if let Some(col) = layout_col {
                if self.peek().virtual_ || self.peek().span.col() != col {
                    break;
                }
            }
            let step_span = self.peek().span;
            // Parse step proposition `<lhs> <rel> <rhs>` up to `by`.
            let lhs = if matches!(self.peek_tok(), Tok::VarId(s) if s == "_") {
                self.bump();
                prev_rhs.clone().ok_or_else(|| {
                    Error::at(step_span, "the first step of `calc` cannot start with `_`")
                })?
            } else {
                self.parse_calc_side()?
            };
            let rel_span = self.peek().span;
            let rel = match self.peek_tok().clone() {
                Tok::Op(op)
                    if matches!(
                        op.as_str(),
                        "==" | "=" | "<=" | "<" | ">=" | ">" | "==>" | "<->"
                    ) =>
                {
                    self.bump();
                    Name::new(op, rel_span)
                }
                t => {
                    return Err(self.err(format!(
                        "expected a relation (`==`, `<=`, `<`, `>=`, `>`, `==>`, `<->`) in `calc`, found {}",
                        describe(&t)
                    )));
                }
            };
            let rhs = self.parse_calc_side()?;
            if !matches!(self.peek_tok(), Tok::VarId(s) if s == "by") {
                return Err(self.err("expected `by <tactic>` at the end of a `calc` step"));
            }
            let proof = self.parse_by_tactic()?;
            let step_prop = Type::Infix(vec![lhs, rhs.clone()], vec![rel], step_span);
            let name = Name::new(format!("_calc_{step_idx}"), step_span);
            decls.push(LocalDecl::Sig { name: name.clone(), ty: step_prop, span: step_span });
            decls.push(LocalDecl::Eq { name, pats: Vec::new(), body: proof, span: step_span });
            prev_rhs = Some(rhs);
            step_idx += 1;
            if in_braces && self.at(&Tok::Semicolon) {
                self.bump();
            }
        }
        if in_braces {
            self.expect(&Tok::RBrace, "`}` closing `calc` block")?;
        }
        if decls.is_empty() {
            return Err(Error::at(span, "`calc` block requires at least one step"));
        }
        let close = Term::App(
            Box::new(Term::Var(VarPath {
                quals: vec![Name::new("Proof", span)],
                name: Name::new("search", span),
            })),
            vec![Term::Str("omega linarith grind simp ring positivity".to_string(), span)],
            span,
        );
        Ok(Term::Let(decls, Box::new(close), span))
    }

    /// Parse one side (LHS or RHS) of a `calc` step: stops before a relation
    /// operator (`==`, `<=`, `<`, `>=`, `>`, `==>`, `<->`) or `by` or `;` / `}`.
    fn parse_calc_side(&mut self) -> Result<Type> {
        let prev = self.stop_at_by;
        self.stop_at_by = true;
        let res = (|| -> Result<Type> {
            let mut terms = vec![self.parse_type_app()?];
            let mut ops: Vec<Name> = Vec::new();
            loop {
                let span = self.peek().span;
                match self.peek_tok() {
                    Tok::Op(s)
                        if !matches!(
                            s.as_str(),
                            "==" | "=" | "<=" | "<" | ">=" | ">" | "==>" | "<->"
                        ) =>
                    {
                        let s = s.clone();
                        self.bump();
                        ops.push(Name::new(s, span));
                        terms.push(self.parse_type_app()?);
                    }
                    _ => break,
                }
            }
            if ops.is_empty() {
                Ok(terms.pop().expect("one calc side"))
            } else {
                let span = terms[0].span();
                Ok(Type::Infix(terms, ops, span))
            }
        })();
        self.stop_at_by = prev;
        res
    }

    fn starts_by_tactic(&self) -> bool {
        let Some(next) = self.toks.get(self.pos + 1) else {
            return false;
        };
        match &next.tok {
            Tok::VarId(_) | Tok::ConId(_) | Tok::Rewrite => true,
            Tok::LBrace if !next.virtual_ => true,
            _ => false,
        }
    }

    fn is_builtin_tactic_name(name: &str) -> bool {
        matches!(
            name,
            "assumption"
                | "linear"
                | "refl"
                | "decide"
                | "omega"
                | "simp"
                | "simplify"
                | "simp_all"
                | "grind"
                | "bv_decide"
                | "split"
                | "ring"
                | "ring_nf"
                | "positivity"
                | "linarith"
                | "nlinarith"
                | "norm_num"
                | "intro"
                | "intros"
                | "constructor"
                | "left"
                | "right"
                | "contradiction"
                | "exfalso"
                | "by_contra"
                | "congr"
        )
    }

    fn is_param_builtin_tactic_name(name: &str) -> bool {
        matches!(
            name,
            "intro" | "intros" | "use" | "witness" | "unfold" | "cases" | "exact" | "apply"
        )
    }

    fn tactic_tokens_to_str(groups: &[Vec<Token>]) -> String {
        let mut parts = Vec::new();
        for g in groups {
            let mut s = String::new();
            for tok in g {
                let piece: String = match &tok.tok {
                    Tok::VarId(v) | Tok::ConId(v) | Tok::Op(v) | Tok::Int(v) => v.clone(),
                    Tok::LParen => "(".to_string(),
                    Tok::RParen => ")".to_string(),
                    Tok::LBracket => "[".to_string(),
                    Tok::RBracket => "]".to_string(),
                    Tok::Comma => ",".to_string(),
                    Tok::Dot => ".".to_string(),
                    Tok::ColonColon => "::".to_string(),
                    Tok::Arrow => "->".to_string(),
                    Tok::LArrow => "<-".to_string(),
                    Tok::Equals => "=".to_string(),
                    Tok::Pipe => "|".to_string(),
                    _ => continue,
                };
                if !s.is_empty()
                    && !matches!(piece.as_str(), ")" | "]" | "," | ".")
                    && !s.ends_with('(')
                    && !s.ends_with('[')
                    && !s.ends_with('.')
                {
                    s.push(' ');
                }
                s.push_str(&piece);
            }
            if !s.is_empty() {
                parts.push(s);
            }
        }
        parts.join(" ")
    }

    fn parse_tactic_lemma_list(tokens: &[Token], tactic: &str, span: Span) -> Result<Vec<String>> {
        if tokens.len() < 2
            || !matches!(tokens.first().map(|t| &t.tok), Some(Tok::LBracket))
            || !matches!(tokens.last().map(|t| &t.tok), Some(Tok::RBracket))
        {
            return Err(Error::at(
                span,
                format!("`by {tactic}` expects a bracketed lemma list `[h1, h2, ...]`"),
            ));
        }
        let inner = &tokens[1..tokens.len() - 1];
        let mut items: Vec<String> = Vec::new();
        let mut idx = 0usize;
        while idx < inner.len() {
            let mut rev = false;
            if matches!(inner[idx].tok, Tok::LArrow) {
                rev = true;
                idx += 1;
            }
            if idx >= inner.len() {
                return Err(Error::at(
                    span,
                    format!("expected a lemma or hypothesis name after `<-` in `by {tactic} [...]`"),
                ));
            }
            let mut name_parts: Vec<String> = Vec::new();
            match &inner[idx].tok {
                Tok::VarId(s) => {
                    name_parts.push(s.clone());
                    idx += 1;
                }
                Tok::ConId(s) => {
                    name_parts.push(s.clone());
                    idx += 1;
                    while idx + 1 < inner.len() && matches!(inner[idx].tok, Tok::Dot) {
                        match &inner[idx + 1].tok {
                            Tok::ConId(seg) => {
                                name_parts.push(seg.clone());
                                idx += 2;
                            }
                            Tok::VarId(v) => {
                                name_parts.push(v.clone());
                                idx += 2;
                                break;
                            }
                            _ => {
                                return Err(Error::at(
                                    inner[idx + 1].span,
                                    format!("expected a qualified lemma name inside `by {tactic} [...]`"),
                                ));
                            }
                        }
                    }
                    if name_parts.len() < 2 {
                        return Err(Error::at(
                            inner[idx - 1].span,
                            format!("expected a lemma or hypothesis name inside `by {tactic} [...]`"),
                        ));
                    }
                }
                _ => {
                    return Err(Error::at(
                        inner[idx].span,
                        format!("expected a lemma or hypothesis name (or `<- name`) inside `by {tactic} [...]`"),
                    ));
                }
            }
            let full = name_parts.join(".");
            items.push(if rev { format!("<-{full}") } else { full });
            if idx < inner.len() {
                if matches!(inner[idx].tok, Tok::Comma) {
                    idx += 1;
                    if idx >= inner.len() {
                        return Err(Error::at(
                            inner[idx - 1].span,
                            format!("unexpected trailing comma in `by {tactic} [...]`"),
                        ));
                    }
                } else {
                    return Err(Error::at(
                        inner[idx].span,
                        format!("expected `,` or `]` inside `by {tactic} [...]`"),
                    ));
                }
            }
        }
        if tactic == "rw" && items.is_empty() {
            return Err(Error::at(
                span,
                "`by rw` requires at least one lemma or hypothesis in `[...]`",
            ));
        }
        Ok(items)
    }

    fn starts_tactic_arg_atom(&self) -> bool {
        match self.peek_tok() {
            Tok::VarId(_)
            | Tok::ConId(_)
            | Tok::Int(_)
            | Tok::FloatLit(_)
            | Tok::StrLit(_)
            | Tok::CharLit(_)
            | Tok::SymLit(_)
            | Tok::LParen
            | Tok::LBracket => true,
            Tok::LBrace if !self.peek().virtual_ => true,
            _ => false,
        }
    }

    fn parse_tactic_arg_tokens(&mut self) -> Result<Vec<Token>> {
        if matches!(self.peek_tok(), Tok::LParen | Tok::LBracket)
            || (matches!(self.peek_tok(), Tok::LBrace) && !self.peek().virtual_)
        {
            let tree = self.parse_token_tree()?;
            return Ok(tree.tokens);
        }
        let mut out = vec![self.bump().clone()];
        // Keep qualified names like `Mod.item` in one argument group.
        while matches!(out.last().map(|t| &t.tok), Some(Tok::ConId(_)))
            && self.at(&Tok::Dot)
            && matches!(self.peek_tok_at(1), Some(Tok::ConId(_) | Tok::VarId(_)))
        {
            out.push(self.bump().clone());
            out.push(self.bump().clone());
        }
        Ok(out)
    }

    /// Parse `[item1, <- item2, ...]` for `by simp [...]` / `by rewrite [...]` / `by rw [...]`.
    fn parse_by_lemma_list(&mut self) -> Result<Vec<Term>> {
        self.expect(&Tok::LBracket, "`[` starting tactic lemma list")?;
        let mut items = Vec::new();
        if !self.at(&Tok::RBracket) {
            loop {
                let item_span = self.peek().span;
                let rev = if self.at(&Tok::LArrow) {
                    self.bump();
                    true
                } else {
                    false
                };
                let expr = self.parse_term()?;
                if rev {
                    items.push(Term::App(
                        Box::new(Term::Var(VarPath {
                            quals: vec![Name::new("Proof", item_span)],
                            name: Name::new("rev", item_span),
                        })),
                        vec![expr],
                        item_span,
                    ));
                } else {
                    items.push(expr);
                }
                if self.at(&Tok::Comma) {
                    self.bump();
                    if self.at(&Tok::RBracket) {
                        break;
                    }
                } else {
                    break;
                }
            }
        }
        self.expect(&Tok::RBracket, "`]` closing tactic lemma list")?;
        Ok(items)
    }

    /// `by <tactic>` / `by <t1> <|> <t2>` / `by { <t1>; <t2>; ... }` /
    /// `by simp [l1, <- l2]` / `by rewrite [l1, <- l2] in <tactic>`:
    /// First-class identifier-based tactic syntax (no strings). Built-in tactics
    /// (`assumption`, `linear`, `refl`, `decide`, `omega`, `simp`, `grind`,
    /// `bv_decide`) lower directly to `Proof.search`; rewrite/simplification
    /// plans lower to `Proof.simp` / `Proof.rewriteIn`; pluggable user/library
    /// tactics lower to macro calls `t!(args...)` composed via `Proof.orElse`,
    /// with every emitted proof term independently checked by the trusted kernel.
    fn parse_by_tactic(&mut self) -> Result<Term> {
        let by_span = self.peek().span;
        self.bump(); // consume `by`
        self.parse_by_tactic_body(by_span, true)
    }

    fn parse_by_tactic_body(&mut self, by_span: Span, allow_alt: bool) -> Result<Term> {
        #[derive(Clone, Copy, PartialEq, Eq)]
        enum StepSep {
            None,
            Seq,
            Alt,
        }
        enum TacticStep {
            BuiltIn(String, Span, StepSep),
            Todo(String, Span),
            Term(Term),
            Macro { path: VarPath, arg_groups: Vec<Vec<Token>>, span: Span },
        }

        let in_braces = matches!(self.peek_tok(), Tok::LBrace) && !self.peek().virtual_;
        if in_braces {
            self.bump();
        }
        let layout_col = if !in_braces
            && !self.peek().virtual_
            && self.peek().span.line() > by_span.line()
        {
            Some(self.peek().span.col())
        } else {
            None
        };

        let mut steps: Vec<TacticStep> = Vec::new();
        loop {
            if in_braces && matches!(self.peek_tok(), Tok::RBrace) && !self.peek().virtual_ {
                break;
            }
            let step_span = self.peek().span;
            let path = match self.peek_tok().clone() {
                Tok::VarId(s) => {
                    self.bump();
                    VarPath { quals: Vec::new(), name: Name::new(s, step_span) }
                }
                Tok::Rewrite => {
                    self.bump();
                    VarPath { quals: Vec::new(), name: Name::new("rewrite", step_span) }
                }
                Tok::ConId(_) => {
                    let cpath = self.parse_con_path()?;
                    if self.at(&Tok::Dot) && matches!(self.peek_tok_at(1), Some(Tok::VarId(_))) {
                        self.bump();
                        let v_span = self.peek().span;
                        if let Tok::VarId(v) = self.peek_tok().clone() {
                            self.bump();
                            VarPath { quals: cpath.segments, name: Name::new(v, v_span) }
                        } else {
                            unreachable!()
                        }
                    } else {
                        return Err(Error::at(
                            step_span,
                            "expected a tactic name after `by` (e.g. `by decide`, `by omega`, or `by my-tactic`)",
                        ));
                    }
                }
                t => {
                    return Err(self.err(format!(
                        "expected a tactic name after `by`, found {}",
                        describe(&t)
                    )));
                }
            };

            let args_start = self.pos;
            let mut arg_groups: Vec<Vec<Token>> = Vec::new();
            while self.peek().span.line() == step_span.line() && self.starts_tactic_arg_atom() {
                arg_groups.push(self.parse_tactic_arg_tokens()?);
            }
            let is_rewrite = path.quals.is_empty() && path.name.text == "rewrite";
            let is_simp_name = path.quals.is_empty()
                && matches!(path.name.text.as_str(), "simp" | "simplify");
            let is_simp_or_rw = is_simp_name
                || (path.quals.is_empty() && path.name.text == "rw");
            let named_items = if is_simp_or_rw && arg_groups.len() == 1
                && matches!(arg_groups[0].first().map(|t| &t.tok), Some(Tok::LBracket))
            {
                Some(Self::parse_tactic_lemma_list(&arg_groups[0], &path.name.text, step_span))
            } else {
                None
            };
            let has_pipe = matches!(self.peek_tok(), Tok::Op(op) if op == "|>")
                || self.at(&Tok::Then);
            if is_rewrite || (is_simp_or_rw && (has_pipe || matches!(&named_items, Some(Err(_))))) {
                self.pos = args_start;
                let mode = if is_simp_name { "simp" } else { "rewrite" };
                let lemmas = self.parse_by_lemma_list()?;
                let has_pipe = matches!(self.peek_tok(), Tok::Op(op) if op == "|>") || self.at(&Tok::Then);
                let mut args = Vec::with_capacity(lemmas.len() + if has_pipe { 2 } else { 1 });
                args.push(Term::Str(mode.to_string(), step_span));
                let operation = if has_pipe {
                    self.bump();
                    let cont_span = self.peek().span;
                    args.push(self.parse_by_tactic_body(cont_span, false)?);
                    "rewriteIn"
                } else {
                    "simp"
                };
                args.extend(lemmas);
                steps.push(TacticStep::Term(Term::App(
                    Box::new(Term::Var(VarPath {
                        quals: vec![Name::new("Proof", step_span)],
                        name: Name::new(operation, step_span),
                    })),
                    args,
                    step_span,
                )));
            } else if path.quals.is_empty()
                && matches!(path.name.text.as_str(), "todo" | "fuzz" | "bounded")
            {
                let kind = path.name.text.as_str();
                let prefix = match kind {
                    "fuzz" => "__fuzz__:",
                    "bounded" => "__bounded__:",
                    _ => "",
                };
                if arg_groups.is_empty() {
                    steps.push(TacticStep::Todo(prefix.to_string(), step_span));
                } else if arg_groups.len() == 1
                    && arg_groups[0].len() == 1
                    && matches!(arg_groups[0][0].tok, Tok::StrLit(_))
                {
                    let Tok::StrLit(reason) = arg_groups[0][0].tok.clone() else { unreachable!() };
                    steps.push(TacticStep::Todo(format!("{prefix}{reason}"), step_span));
                } else {
                    return Err(Error::at(
                        step_span,
                        format!("`by {kind}` takes an optional string reason"),
                    ));
                }
            } else if is_simp_or_rw {
                let canonical = if is_simp_name { "simp" } else { "rw" };
                // Support `by simplify only [...]`, `by simplify all`, `by simplify at *`, `by simplify at h`.
                let name = if is_simp_name
                    && arg_groups.len() == 1
                    && arg_groups[0].len() == 1
                    && matches!(&arg_groups[0][0].tok, Tok::VarId(s) if s == "all")
                {
                    "simp_all".to_string()
                } else if is_simp_name
                    && arg_groups.len() == 1
                    && arg_groups[0].len() == 1
                    && matches!(&arg_groups[0][0].tok, Tok::VarId(s) if s == "at")
                    && matches!(self.peek_tok(), Tok::Op(op) if op == "*")
                {
                    self.bump();
                    "simp_all".to_string()
                } else if is_simp_name
                    && arg_groups.len() == 2
                    && arg_groups[0].len() == 1
                    && matches!(&arg_groups[0][0].tok, Tok::VarId(s) if s == "only")
                    && matches!(arg_groups[1].first().map(|t| &t.tok), Some(Tok::LBracket))
                {
                    let items = Self::parse_tactic_lemma_list(&arg_groups[1], "simp", step_span)?;
                    format!("simp_only[{}]", items.join(","))
                } else if is_simp_name
                    && arg_groups.len() == 2
                    && arg_groups[0].len() == 1
                    && matches!(&arg_groups[0][0].tok, Tok::VarId(s) if s == "at")
                    && arg_groups[1].len() == 1
                {
                    match &arg_groups[1][0].tok {
                        Tok::Op(op) if op == "*" => "simp_all".to_string(),
                        Tok::VarId(h) => format!("simp_at({h})"),
                        _ => return Err(Error::at(step_span, "`simplify at` expects a hypothesis name or `*`")),
                    }
                } else if is_simp_name && arg_groups.is_empty() {
                    "simp".to_string()
                } else if let Some(items) = named_items {
                    let items = items?;
                    if is_simp_name && items.is_empty() {
                        "simp".to_string()
                    } else {
                        format!("{canonical}[{}]", items.join(","))
                    }
                } else {
                    return Err(Error::at(step_span, "`simp`/`simplify`/`rw` expects a bracketed lemma list, `only [...]`, `all`, or `at h`/`*`"));
                };
                steps.push(TacticStep::BuiltIn(name, step_span, StepSep::None));
            } else if path.quals.is_empty() && path.name.text == "split" {
                if !arg_groups.is_empty() {
                    return Err(Error::at(step_span, "`by split` takes no arguments"));
                }
                steps.push(TacticStep::BuiltIn("split".to_string(), step_span, StepSep::None));
            } else if path.quals.is_empty()
                && !arg_groups.is_empty()
                && Self::is_param_builtin_tactic_name(&path.name.text)
            {
                let arg_str = Self::tactic_tokens_to_str(&arg_groups);
                steps.push(TacticStep::BuiltIn(
                    format!("{}({})", path.name.text, arg_str),
                    step_span,
                    StepSep::None,
                ));
            } else if path.quals.is_empty() && arg_groups.is_empty()
                && Self::is_builtin_tactic_name(&path.name.text)
            {
                steps.push(TacticStep::BuiltIn(path.name.text, step_span, StepSep::None));
            } else {
                steps.push(TacticStep::Macro { path, arg_groups, span: step_span });
            }

            let is_alt_op = (allow_alt || in_braces) && matches!(self.peek_tok(), Tok::Op(op) if op == "<|>");
            let is_brace_semi = in_braces && matches!(self.peek_tok(), Tok::Semicolon) && !self.peek().virtual_;
            let is_brace_newline = in_braces
                && !is_alt_op
                && !is_brace_semi
                && !matches!(self.peek_tok(), Tok::RBrace | Tok::Eof)
                && self.peek().span.line() > step_span.line();
            let is_layout_next = !in_braces
                && !is_alt_op
                && layout_col.is_some_and(|col| {
                    let next = self.peek();
                    !next.virtual_
                        && next.span.line() > step_span.line()
                        && next.span.col() == col
                        && (matches!(
                            &next.tok,
                            Tok::VarId(s) if !matches!(s.as_str(), "have" | "assert" | "calc" | "by")
                        ) || matches!(&next.tok, Tok::ConId(_) | Tok::Rewrite))
                });
            if let Some(TacticStep::BuiltIn(_, _, sep)) = steps.last_mut() {
                *sep = if is_alt_op {
                    StepSep::Alt
                } else if is_brace_semi || is_brace_newline || is_layout_next {
                    StepSep::Seq
                } else {
                    StepSep::None
                };
            }
            if is_alt_op || is_brace_semi {
                self.bump();
                if in_braces && matches!(self.peek_tok(), Tok::RBrace) && !self.peek().virtual_ {
                    break;
                }
            } else if is_brace_newline || is_layout_next {
                continue;
            } else {
                break;
            }
        }

        if in_braces {
            self.expect(&Tok::RBrace, "`}` closing the `by { ... }` tactic block")?;
        }
        if steps.is_empty() {
            return Err(Error::at(by_span, "`by` requires at least one tactic step"));
        }

        let make_search = |names: &[String], sep: &str, sp: Span| -> Term {
            let sep = if names.iter().any(|name| {
                name == "simp"
                    || name.starts_with("simp[")
                    || name.starts_with("rw[")
                    || name == "split"
                    || name == "constructor"
                    || name == "intro"
                    || name == "intros"
                    || name == "left"
                    || name == "right"
                    || name == "exfalso"
                    || name == "by_contra"
                    || name == "congr"
                    || name == "ring_nf"
                    || name.contains('(')
            }) {
                sep
            } else {
                " "
            };
            Term::App(
                Box::new(Term::Var(VarPath {
                    quals: vec![Name::new("Proof", sp)],
                    name: Name::new("search", sp),
                })),
                vec![Term::Str(names.join(sep), sp)],
                sp,
            )
        };
        let make_todo = |reason: String, sp: Span| -> Term {
            Term::App(
                Box::new(Term::Var(VarPath {
                    quals: vec![Name::new("Proof", sp)],
                    name: Name::new("todo", sp),
                })),
                vec![Term::Str(reason, sp)],
                sp,
            )
        };
        let make_or_else = |a: Term, b: Term, sp: Span| -> Term {
            Term::App(
                Box::new(Term::Var(VarPath {
                    quals: vec![Name::new("Proof", sp)],
                    name: Name::new("orElse", sp),
                })),
                vec![a, b],
                sp,
            )
        };

        // Group consecutive `;`-separated built-in tactics into sequential
        // `Proof.search "s1; s2; ..."` plans; `<|>` always composes via
        // `Proof.orElse` (fallback); pluggable macros lower to `path!(args...)`.
        let mut terms: Vec<Term> = Vec::new();
        let mut pending_builtins: Vec<String> = Vec::new();
        let mut pending_span = by_span;
        for step in steps {
            match step {
                TacticStep::BuiltIn(name, sp, sep_after) => {
                    if pending_builtins.is_empty() {
                        pending_span = sp;
                    }
                    pending_builtins.push(name);
                    if sep_after == StepSep::Alt {
                        terms.push(make_search(&pending_builtins, "; ", pending_span));
                        pending_builtins.clear();
                    }
                }
                TacticStep::Todo(reason, sp) => {
                    if !pending_builtins.is_empty() {
                        terms.push(make_search(&pending_builtins, "; ", pending_span));
                        pending_builtins.clear();
                    }
                    terms.push(make_todo(reason, sp));
                }
                TacticStep::Term(t) => {
                    if !pending_builtins.is_empty() {
                        terms.push(make_search(&pending_builtins, "; ", pending_span));
                        pending_builtins.clear();
                    }
                    terms.push(t);
                }
                TacticStep::Macro { path, arg_groups, span } => {
                    if !pending_builtins.is_empty() {
                        terms.push(make_search(&pending_builtins, "; ", pending_span));
                        pending_builtins.clear();
                    }
                    let mut tokens = Vec::new();
                    tokens.push(Token { tok: Tok::LParen, span, virtual_: false });
                    for (idx, group) in arg_groups.into_iter().enumerate() {
                        if idx > 0 {
                            tokens.push(Token { tok: Tok::Comma, span, virtual_: false });
                        }
                        tokens.extend(group);
                    }
                    tokens.push(Token { tok: Tok::RParen, span, virtual_: false });
                    terms.push(Term::MacroCall {
                        path: Box::new(path),
                        args: Box::new(TokenTree {
                            tokens,
                            span,
                            lexical: None,
                            globals: None,
                            declarations: None,
                        }),
                        span,
                    });
                }
            }
        }
        if !pending_builtins.is_empty() {
            terms.push(make_search(&pending_builtins, "; ", pending_span));
        }

        let mut iter = terms.into_iter().rev();
        let mut acc = iter.next().expect("non-empty tactic terms");
        for prev in iter {
            acc = make_or_else(prev, acc, by_span);
        }
        Ok(acc)
    }

    /// `narrow e to T with w` (refinement types design, "narrowings"):
    /// the checked strengthening cast, carrying its `Dec` (a missing
    /// `with w` is refused by the checker naming the evidence it needs).
    fn parse_narrow(&mut self) -> Result<Term> {
        let span = self.peek().span;
        self.bump();
        let value = self.parse_term()?;
        self.expect(&Tok::To, "`to` between the value and the stronger refinement")?;
        let target = self.parse_type()?;
        let witness = if self.at(&Tok::With) {
            self.bump();
            self.parse_term()?
        } else {
            Term::Hole(span)
        };
        Ok(Term::Narrow {
            value: Box::new(value),
            target: Box::new(target),
            witness: Box::new(witness),
            span,
        })
    }

    /// `dollar_expr [ "::" type ]`.
    fn parse_annotation(&mut self) -> Result<Term> {
        let t = self.parse_infix_chain()?;
        if self.at(&Tok::ColonColon) {
            self.bump();
            let ty = self.parse_type()?;
            let span = t.span();
            return Ok(Term::Ann(Box::new(t), Box::new(ty), span));
        }
        Ok(t)
    }

    /// `operand { operator, operand }`, with `$` taking a full term
    /// on its right and ending the chain. Layout-delimited `case` and `do`
    /// blocks act as operands directly, and other term-starting forms
    /// (`\`, `let`, `letrec`, `if`, `handle`, `with`) are accepted as the
    /// final right operand of any infix operator without extra parentheses.
    fn parse_infix_chain(&mut self) -> Result<Term> {
        let first = match self.peek_tok() {
            Tok::Case => self.parse_case()?,
            Tok::Do => self.parse_do()?,
            _ => self.parse_application()?,
        };
        let mut terms = vec![first];
        let mut ops: Vec<Name> = Vec::new();
        loop {
            let span = self.peek().span;
            let is_dollar = match self.peek_tok() {
                Tok::Op(_) => false,
                // The contextual Pipe rule (surface grammar local
                // amendments section 6): infix application of `|`; the
                // guard and row separators are consumed by their own
                // positions before a term is parsed.
                Tok::Pipe => false,
                Tok::Dollar if !self.at_splice() => true,
                _ => break,
            };
            let name = if is_dollar {
                self.bump();
                Name::new("$", span)
            } else {
                match self.bump().tok {
                    Tok::Op(s) => Name::new(s, span),
                    Tok::Pipe => Name::new("|", span),
                    _ => unreachable!(),
                }
            };
            if is_dollar {
                let rhs = self.parse_term()?;
                let chain_span = terms[0].span();
                let lhs = if ops.is_empty() {
                    terms.pop().expect("one term")
                } else {
                    Term::Infix(std::mem::take(&mut terms), std::mem::take(&mut ops), chain_span)
                };
                return Ok(Term::Infix(vec![lhs, rhs], vec![name], chain_span));
            }
            ops.push(name);
            match self.peek_tok() {
                Tok::Case => terms.push(self.parse_case()?),
                Tok::Do => terms.push(self.parse_do()?),
                Tok::Backslash
                | Tok::Let
                | Tok::Letrec
                | Tok::If
                | Tok::Handle
                | Tok::With => {
                    terms.push(self.parse_term()?);
                    break;
                }
                _ => terms.push(self.parse_application()?),
            }
        }
        let span = terms[0].span();
        if ops.is_empty() {
            Ok(terms.pop().expect("one term"))
        } else {
            Ok(Term::Infix(terms, ops, span))
        }
    }

    /// `prefix { postfix }`, where the head may carry prefix negation and the
    /// arguments are single postfixed atoms.
    fn parse_application(&mut self) -> Result<Term> {
        let head = self.parse_prefix()?;
        let mut args = Vec::new();
        while self.starts_postfix() {
            args.push(self.parse_postfix()?);
        }
        if args.is_empty() {
            Ok(head)
        } else {
            let span = head.span();
            Ok(Term::App(Box::new(head), args, span))
        }
    }

    /// `{ "-" }, postfix`; `- f x` is `App(Neg(f), [x])`.
    fn parse_prefix(&mut self) -> Result<Term> {
        let mut negs = Vec::new();
        while let Tok::Op(s) = self.peek_tok() {
            if s != "-" {
                break;
            }
            negs.push(self.peek().span);
            self.bump();
        }
        let mut t = self.parse_postfix()?;
        for span in negs.into_iter().rev() {
            t = Term::Neg(Box::new(t), span);
        }
        Ok(t)
    }

    /// `atomic_term { projection | type_argument | supplied_capabilities }`.
    /// Type arguments and capability supplies are outside the bootstrap
    /// slice; projection is `e.x`.
    fn parse_postfix(&mut self) -> Result<Term> {
        let mut t = self.parse_atom()?;
        loop {
            match self.peek_tok() {
                Tok::Dot => {
                    self.bump();
                    let n_span = self.peek().span;
                    let name = match self.peek_tok().clone() {
                        Tok::VarId(s) if s != "_" => {
                            self.bump();
                            Name::new(s, n_span)
                        }
                        tok => {
                            return Err(self.err(format!(
                                "expected a field name after `.`, found {}",
                                describe(&tok)
                            )))
                        }
                    };
                    let span = t.span();
                    t = Term::Proj(Box::new(t), name, span);
                }
                Tok::At => {
                    self.bump();
                    self.expect(&Tok::LBrace, "`{` after `@`")?;
                    let mut supplies = Vec::new();
                    if !self.at(&Tok::RBrace) {
                        loop {
                            let name = self.parse_value_name()?;
                            self.expect(&Tok::Equals, "`=` in the capability supply")?;
                            let value = self.parse_term()?;
                            supplies.push((name, value));
                            if self.at(&Tok::Comma) {
                                self.bump();
                            } else {
                                break;
                            }
                        }
                    }
                    self.expect(&Tok::RBrace, "`}` closing the capability supplies")?;
                    let span = t.span();
                    t = Term::CapApply { head: Box::new(t), supplies, span };
                }
                Tok::Bang => {
                    let path = match &t {
                        Term::Var(p) => p.clone(),
                        other => {
                            return Err(Error::at(
                                other.span(),
                                "a macro invocation must name a macro (`name!(...)`)",
                            ))
                        }
                    };
                    self.bump();
                    let args = self.parse_token_tree()?;
                    let span = t.span();
                    t = Term::MacroCall { path: Box::new(path), args: Box::new(args), span };
                }
                Tok::LBrace => Err(self.err(
                    "record construction must place `R { x = e, ... }` directly on a constructor name",
                ))?,
                _ => break,
            }
        }
        Ok(t)
    }

    /// `{ x = e, ... }` after a constructor name; fields may be empty.
    fn parse_record_assignments(&mut self) -> Result<Vec<(Name, Term)>> {
        self.expect(&Tok::LBrace, "`{`")?;
        let mut fields = Vec::new();
        if !self.at(&Tok::RBrace) {
            loop {
                let n_span = self.peek().span;
                let name = match self.peek_tok().clone() {
                    Tok::VarId(s) if s != "_" => {
                        self.bump();
                        Name::new(s, n_span)
                    }
                    t => {
                        return Err(self.err(format!(
                            "expected a record field name, found {}",
                            describe(&t)
                        )))
                    }
                };
                self.expect(&Tok::Equals, "`=` in the record field assignment")?;
                let term = self.parse_term()?;
                fields.push((name, term));
                if self.at(&Tok::Comma) {
                    self.bump();
                } else {
                    break;
                }
            }
        }
        self.expect(&Tok::RBrace, "`}` closing the record construction")?;
        Ok(fields)
    }

    fn parse_atom(&mut self) -> Result<Term> {
        let span = self.peek().span;
        match self.peek_tok().clone() {
            Tok::Underscore => {
                self.bump();
                Ok(Term::Hole(span))
            }
            Tok::VarId(s) if s == "_" => {
                self.bump();
                Ok(Term::Hole(span))
            }
            Tok::VarId(s) if s == "handler" => self.parse_handler_expr(),
            Tok::VarId(s) => {
                self.bump();
                Ok(Term::Var(VarPath { quals: Vec::new(), name: Name::new(s, span) }))
            }
            Tok::ConId(_) => {
                let path = self.parse_con_path()?;
                if self.at(&Tok::Dot) && matches!(self.peek_tok_at(1), Some(Tok::VarId(_))) {
                    self.bump();
                    let v_span = self.peek().span;
                    if let Tok::VarId(v) = self.peek_tok().clone() {
                        self.bump();
                        return Ok(Term::Var(VarPath {
                            quals: path.segments,
                            name: Name::new(v, v_span),
                        }));
                    }
                    unreachable!()
                }
                if self.at(&Tok::LBrace) {
                    let span = path.span();
                    let fields = self.parse_record_assignments()?;
                    return Ok(Term::Record(path, fields, span));
                }
                Ok(Term::Con(path))
            }
            Tok::Int(v) => {
                self.bump();
                Ok(Term::Int(v, span))
            }
            Tok::StrLit(s) => {
                self.bump();
                Ok(Term::Str(s, span))
            }
            Tok::CharLit(s) => {
                self.bump();
                Ok(Term::Char(s, span))
            }
            Tok::SymLit(s) => {
                // `'name` in expression position: the interned `Sym`
                // constant (surface grammar local amendments section 12).
                self.bump();
                Ok(Term::Sym(s, span))
            }
            Tok::TypeNameLit(s) => Err(self.err(format!(
                "the type name quote `''{s}` belongs to a staging or macro name position (surface grammar local amendments section 12); type-level symbols are deferred (the spelling is reserved)"
            ))),
            Tok::FloatLit(v) => {
                self.bump();
                Ok(Term::Float(v, span))
            }
            Tok::LParen => {
                self.bump();
                if self.at(&Tok::RParen) {
                    self.bump();
                    return Ok(Term::Unit(span));
                }
                if (matches!(self.peek_tok(), Tok::Op(_))
                    || matches!(self.peek_tok(), Tok::Pipe)
                    || matches!(self.peek_tok(), Tok::Dollar))
                    && matches!(self.peek_tok_at(1), Some(Tok::RParen))
                {
                    let op = match self.bump().tok {
                        Tok::Op(s) => s,
                        // The contextual Pipe rule (surface grammar
                        // local amendments section 6).
                        Tok::Pipe => "|".to_string(),
                        Tok::Dollar => "$".to_string(),
                        _ => unreachable!(),
                    };
                    self.bump();
                    return Ok(Term::Var(VarPath { quals: Vec::new(), name: Name::new(op, span) }));
                }
                let first = self.parse_term()?;
                if self.at(&Tok::Comma) {
                    let mut items = vec![first];
                    while self.at(&Tok::Comma) {
                        self.bump();
                        items.push(self.parse_term()?);
                    }
                    self.expect(&Tok::RParen, "`)` closing the tuple")?;
                    return Ok(Term::Tuple(items, span));
                }
                self.expect(&Tok::RParen, "`)`")?;
                Ok(first)
            }
            Tok::LBrace if !self.peek().virtual_ => {
                // `{k => v, ...}`, the map literal (surface grammar local
                // amendments section 10); empty is the empty map.
                self.bump();
                let mut kvs = Vec::new();
                if !self.at(&Tok::RBrace) {
                    loop {
                        let k = self.parse_term()?;
                        self.expect(&Tok::Darrow, "`=>` in the map literal")?;
                        let v = self.parse_term()?;
                        kvs.push((k, v));
                        if self.at(&Tok::Comma) {
                            self.bump();
                        } else {
                            break;
                        }
                    }
                }
                self.expect(&Tok::RBrace, "`}` closing the map literal")?;
                Ok(Term::Map(kvs, span))
            }
            Tok::LBracket => {
                self.bump();
                let mut items = Vec::new();
                if !self.at(&Tok::RBracket) {
                    loop {
                        items.push(self.parse_term()?);
                        if self.at(&Tok::Comma) {
                            self.bump();
                        } else {
                            break;
                        }
                    }
                }
                if self.at(&Tok::DotDot) {
                    // `[e1..e3]` and `[e1, e2 .. e3]`: the range form
                    // of the surface range literal.
                    self.bump();
                    let end = self.parse_term()?;
                    self.expect(&Tok::RBracket, "`]` closing the range")?;
                    let mut it = items.into_iter();
                    let start = match it.next() {
                        Some(s) => s,
                        None => return Err(self.err("a range literal needs a start")),
                    };
                    let step = it.next();
                    if it.next().is_some() {
                        return Err(self.err(
                            "a range literal is `[e1..e3]` or `[e1, e2 .. e3]`",
                        ));
                    }
                    return Ok(Term::Range(
                        Box::new(start),
                        step.map(Box::new),
                        Box::new(end),
                        span,
                    ));
                }
                self.expect(&Tok::RBracket, "`]` closing the list")?;
                Ok(Term::List(items, span))
            }
            Tok::LQuote => {
                self.bump();
                let body = self.parse_term()?;
                let close = self.expect(&Tok::RQuote, "`|]` closing the quotation")?;
                let _ = close;
                Ok(Term::Quote { body: Box::new(body), span })
            }
            Tok::QuoteDecls => {
                self.bump();
                self.expect(&Tok::Where, "`where` after `quoteDecls`")?;
                let decls = self.parse_block_items("the quoted declaration block", |p| {
                    p.parse_declaration()
                })?;
                Ok(Term::QuoteDecls { decls, span })
            }
            Tok::DollarParen => {
                self.bump();
                let body = self.parse_term()?;
                self.expect(&Tok::RParen, "`)` closing the splice")?;
                Ok(Term::Splice { body: Box::new(body), span })
            }
            Tok::Dollar if self.at_splice() => {
                self.bump();
                self.bump();
                let body = self.parse_term()?;
                self.expect(&Tok::RParen, "`)` closing the splice")?;
                Ok(Term::Splice { body: Box::new(body), span })
            }
            t => Err(self.err(format!("expected an expression, found {}", describe(&t)))),
        }
    }

    fn parse_lambda(&mut self) -> Result<Term> {
        let span = self.expect(&Tok::Backslash, "`\\`")?.span;
        let mut pats = Vec::new();
        while self.starts_atomic_pattern() {
            pats.push(self.parse_atomic_pattern()?);
        }
        if pats.is_empty() {
            return Err(self.err("a lambda needs at least one pattern"));
        }
        self.expect(&Tok::Arrow, "`->`")?;
        let body = self.parse_term()?;
        Ok(Term::Lam(pats, Box::new(body), span))
    }

    fn parse_let(&mut self) -> Result<Term> {
        let span = self.expect(&Tok::Let, "`let`")?.span;
        let decls = self.parse_block_items("the local block", |p| p.parse_local_decl())?;
        self.expect(&Tok::In, "`in`")?;
        let body = self.parse_term()?;
        Ok(Term::Let(decls, Box::new(body), span))
    }

    /// `letrec b1; ...; bn in e` (the `letrec` keyword lexes as its
    /// marker plus `let`, so the group opens a plain `let` layout block).
    fn parse_letrec(&mut self) -> Result<Term> {
        let span = self.expect(&Tok::Letrec, "`letrec`")?.span;
        self.expect(&Tok::Let, "`let` after `letrec`")?;
        let decls = self.parse_block_items("the recursive local block", |p| {
            p.parse_local_decl()
        })?;
        self.expect(&Tok::In, "`in`")?;
        let body = self.parse_term()?;
        Ok(Term::Letrec(decls, Box::new(body), span))
    }

    /// `if [cond attrs] c then [then attrs] t else [else attrs] e`
    /// (attribute annotations specification sections 1.1 and 2.1): the
    /// condition-position attributes annotate the true branch and
    /// complete the decision point's weight pair; the branch-position
    /// attributes annotate their branch.
    fn parse_if(&mut self) -> Result<Term> {
        let span = self.expect(&Tok::If, "`if`")?.span;
        let cond_attrs = self.parse_attr_list()?;
        let c = self.parse_term()?;
        self.expect(&Tok::Then, "`then`")?;
        let then_attrs = self.parse_attr_list()?;
        let t = self.parse_term()?;
        self.expect(&Tok::Else, "`else`")?;
        let else_attrs = self.parse_attr_list()?;
        let e = self.parse_term()?;
        Ok(Term::If {
            cond: Box::new(c),
            then: Box::new(t),
            els: Box::new(e),
            cond_attrs: cond_attrs.into(),
            then_attrs: then_attrs.into(),
            else_attrs: else_attrs.into(),
            span,
        })
    }

    fn parse_case(&mut self) -> Result<Term> {
        let span = self.expect(&Tok::Case, "`case`")?.span;
        let scrut = self.parse_term()?;
        self.expect(&Tok::Of, "`of`")?;
        let alts = self.parse_block_items("the alternative block", |p| {
            // The alternative's attributes prefix its pattern; the
            // guard's attributes sit after `|` (attribute annotations
            // specification section 1.1).
            let attrs = p.parse_attr_list()?;
            let pat = p.parse_pattern()?;
            let mut guard_attrs = Vec::new();
            let guard = if p.at(&Tok::Pipe) {
                p.bump();
                guard_attrs = p.parse_attr_list()?;
                Some(p.parse_term()?)
            } else {
                None
            };
            p.expect(&Tok::Arrow, "`->`")?;
            let body = p.parse_term()?;
            let span = pat.span();
            Ok(Alt { attrs, pat, guard, guard_attrs, body, span })
        })?;
        Ok(Term::Case(Box::new(scrut), alts, span))
    }

    /// `do { stmts }`: statements are `pat <- term` or bare `term`; the
    /// last statement is the block's result.
    fn parse_do(&mut self) -> Result<Term> {
        let span = self.peek().span;
        let stmts = self.parse_do_stmts()?;
        Ok(Term::Do(stmts, span))
    }

    /// `do { stmts }` (the keyword through the closing brace); also the
    /// body of a `generate do` declaration.
    fn parse_do_stmts(&mut self) -> Result<Vec<DoStmt>> {
        self.expect(&Tok::Do, "`do`")?;
        let stmts = self.parse_block_items("the do block", |p| p.parse_do_stmt())?;
        if stmts.is_empty() {
            return Err(self.err("a do block needs at least one statement"));
        }
        Ok(stmts)
    }

    /// One balanced token tree: `(...)`, `[...]`, or `{...}` with nested
    /// delimiters matching. The tree is macro input and stays unparsed
    /// here (grammar: `token_tree`).
    fn parse_token_tree(&mut self) -> Result<TokenTree> {
        let start = self.peek().span;
        if !matches!(self.peek_tok(), Tok::LParen | Tok::LBracket | Tok::LBrace) {
            return Err(self.err(
                "a macro invocation needs a balanced token tree in `()`, `[]` or `{}`",
            ));
        }
        let mut stack: Vec<Tok> = Vec::new();
        let mut tokens: Vec<Token> = Vec::new();
        loop {
            let tok = self.peek_tok().clone();
            if tok == Tok::Eof {
                return Err(Error::at(start, "unterminated macro argument token tree"));
            }
            if stack.is_empty() && !tokens.is_empty() {
                return Err(Error::at(
                    start,
                    "a macro argument must be one balanced token tree",
                ));
            }
            match &tok {
                Tok::LParen => stack.push(Tok::RParen),
                Tok::LBracket => stack.push(Tok::RBracket),
                Tok::LBrace => stack.push(Tok::RBrace),
                Tok::LQuote => stack.push(Tok::RQuote),
                Tok::DollarParen => stack.push(Tok::RParen),
                Tok::RParen | Tok::RBracket | Tok::RBrace | Tok::RQuote => {
                    match stack.pop() {
                        Some(expected) if expected == tok => {}
                        _ => {
                            return Err(Error::at(
                                self.peek().span,
                                "unbalanced delimiters in the macro argument token tree",
                            ))
                        }
                    }
                }
                _ => {}
            }
            tokens.push(self.bump());
            if stack.is_empty() {
                break;
            }
        }
        Ok(TokenTree::new(tokens, start))
    }

    /// One `do` statement: a `let` binding group (`let` plus its whole
    /// local block, the surface EBNF `do_statement = "let", local_block`),
    /// `pat <- term`, or a bare `term`.
    fn parse_do_stmt(&mut self) -> Result<DoStmt> {
        let span = self.peek().span;
        // `let` plus a local block: one binding group of pure locals. The
        // layout pass opens an implicit block after `let` and closes it
        // with a virtual `}` at the statement boundary; an explicit `{`
        // block parses verbatim.
        if self.at(&Tok::Let) {
            self.bump();
            let decls = self.parse_block_items("the local block", |p| p.parse_local_decl())?;
            return Ok(DoStmt::Let { decls, span });
        }
        // `pat <- term` without consuming on failure: a statement that is
        // not a binding parses as a plain expression.
        let save = self.pos;
        if let Ok(pat) = self.parse_pattern() {
            if self.at(&Tok::LArrow) {
                self.bump();
                let term = self.parse_term()?;
                return Ok(DoStmt::Bind { pat, term, span });
            }
        }
        self.pos = save;
        let term = self.parse_term()?;
        Ok(DoStmt::Expr { term, span })
    }

    /// `handle e with h`.
    fn parse_handle(&mut self) -> Result<Term> {
        let span = self.expect(&Tok::Handle, "`handle`")?.span;
        let handled = self.parse_term()?;
        self.expect(&Tok::With, "`with` after the handled computation")?;
        let handler = self.parse_term()?;
        Ok(Term::Handle(Box::new(handled), Box::new(handler), span))
    }

    /// `with (x = e) in body` (lexical capability supply) or
    /// `with (T via Inst) in body` (lexical representation selection).
    fn parse_with(&mut self) -> Result<Term> {
        let span = self.expect(&Tok::With, "`with`")?.span;
        self.expect(&Tok::LParen, "`(` opening the capability supply or representation scope")?;
        let is_cap_supply = matches!(self.peek_tok(), Tok::VarId(_))
            && matches!(self.peek_tok_at(1), Some(Tok::Equals));
        if is_cap_supply {
            let name = self.parse_value_name()?;
            self.bump(); // `=`
            let value = self.parse_term()?;
            self.expect(&Tok::RParen, "`)` closing the capability supply")?;
            self.expect(&Tok::In, "`in` after the capability supply")?;
            let body = self.parse_term()?;
            return Ok(Term::With { name, value: Box::new(value), body: Box::new(body), span });
        }
        // Check for `with (T via Inst) in body` (starts with a type constructor
        // or type followed by `via`).
        let saved = self.pos;
        if let Ok(Type::Via(inner, inst, _)) = self.parse_type() {
            if self.at(&Tok::RParen) {
                self.bump();
                self.expect(&Tok::In, "`in` after the representation scope")?;
                let body = self.parse_term()?;
                return Ok(Term::WithRepr { ty: inner, inst, body: Box::new(body), span });
            }
        }
        self.pos = saved;
        let _ = self.parse_value_name()?;
        Err(self.err(
            "expected a capability supply binding (`name = expression`) or representation scope (`Type via Instance`); a parenthesized `with` operand is ambiguous at the layout layer, so bind it first",
        ))
    }

    /// `handler L [r | T] where { return p -> e; op pats [resume k] -> e }`.
    fn parse_handler_expr(&mut self) -> Result<Term> {
        let span = self.bump().span;
        let effect = self.parse_con_path()?;
        let (region, type_arg) = match self.peek_tok().clone() {
            Tok::VarId(s) if s != "_" => {
                let sp = self.peek().span;
                self.bump();
                let n = Name::new(s, sp);
                (Some(n.clone()), Some(Type::Var(n, sp)))
            }
            Tok::ConId(_) | Tok::LParen => {
                let ty = self.parse_type_atom()?;
                (None, Some(ty))
            }
            _ => (None, None),
        };
        self.expect(&Tok::Where, "`where` after the handled label")?;
        enum HClause {
            Ret(Pat, Term, Span),
            Op(OpClause),
        }
        let items = self.parse_block_items("the handler block", |p| {
            let start = p.peek().span;
            if p.at(&Tok::Return) {
                p.bump();
                let pat = p.parse_pattern()?;
                p.expect(&Tok::Arrow, "`->` after the return pattern")?;
                let body = p.parse_term()?;
                return Ok(HClause::Ret(pat, body, start));
            }
            let op = p.parse_value_name()?;
            let mut pats = Vec::new();
            let mut resume = None;
            while !p.at(&Tok::Arrow) {
                if p.at(&Tok::Resume) {
                    if resume.is_some() {
                        return Err(p.err("a clause takes at most one `resume` binder"));
                    }
                    p.bump();
                    let kspan = p.peek().span;
                    let k = p.parse_value_name()?;
                    resume = Some(Name::new(k.text, kspan));
                } else {
                    pats.push(p.parse_atomic_pattern()?);
                }
            }
            p.expect(&Tok::Arrow, "`->` after the clause patterns")?;
            let body = p.parse_term()?;
            Ok(HClause::Op(OpClause { op, pats, resume, body, span: start }))
        })?;
        let mut ret: Option<(Pat, Term)> = None;
        let mut clauses = Vec::new();
        for item in items {
            match item {
                HClause::Ret(pat, body, start) => {
                    if ret.is_some() {
                        return Err(Error::at(start, "a handler takes exactly one `return` clause"));
                    }
                    ret = Some((pat, body));
                }
                HClause::Op(c) => clauses.push(c),
            }
        }
        let (ret_pat, ret_body) = ret.ok_or_else(|| {
            Error::at(span, "a handler needs a `return p -> e` clause")
        })?;
        Ok(Term::Handler(Box::new(HandlerExpr {
            effect,
            region,
            type_arg,
            ret_pat,
            ret_body,
            clauses,
            span,
        })))
    }

    // ------------------------------------------------------------ types

    fn parse_type(&mut self) -> Result<Type> {
        match self.peek_tok() {
            Tok::Forall => self.parse_forall(),
            Tok::Sigma => self.parse_sigma(),
            Tok::VarId(s) if s == "exists" && self.peek_is_exists_binder() => self.parse_exists(),
            Tok::Using => self.parse_using(),
            _ => self.parse_arrow_type(),
        }
    }

    fn peek_is_exists_binder(&self) -> bool {
        matches!(self.peek_tok_at(1), Some(Tok::LParen))
            && matches!(self.peek_tok_at(2), Some(Tok::VarId(_)))
            && matches!(self.peek_tok_at(3), Some(Tok::ColonColon))
    }

    /// An infix chain of type applications (`n + 1`, `length bytes <=
    /// limit`); the fixity pass resolves it into nested `App` spines over
    /// the operator names. Arrows bind looser than operators, so operands
    /// are type applications.
    fn parse_infix_type(&mut self) -> Result<Type> {
        let mut terms = vec![self.parse_type_app()?];
        let mut ops: Vec<Name> = Vec::new();
        loop {
            let span = self.peek().span;
            let name = match self.peek_tok() {
                Tok::Op(s) => {
                    let s = s.clone();
                    self.bump();
                    Name::new(s, span)
                }
                // The contextual Pipe rule (surface grammar local
                // amendments section 6).
                Tok::Pipe => {
                    self.bump();
                    Name::new("|", span)
                }
                _ => break,
            };
            let is_prop_op = matches!(name.text.as_str(), "==>" | "<->" | "&&" | "||");
            ops.push(name);
            if is_prop_op
                && (matches!(self.peek_tok(), Tok::Forall)
                    || matches!(self.peek_tok(), Tok::VarId(s) if s == "exists" && self.peek_is_exists_binder()))
            {
                terms.push(self.parse_type()?);
                break;
            }
            terms.push(self.parse_type_app()?);
        }
        if ops.is_empty() {
            Ok(terms.pop().expect("one type"))
        } else {
            let span = terms[0].span();
            Ok(Type::Infix(terms, ops, span))
        }
    }

    fn parse_forall(&mut self) -> Result<Type> {
        let span = self.expect(&Tok::Forall, "`forall`")?.span;
        let mut binders = Vec::new();
        binders.push(self.parse_type_binder()?);
        loop {
            match self.peek_tok() {
                Tok::VarId(s) if s != "_" => binders.push(self.parse_type_binder()?),
                Tok::LParen | Tok::LBrace => binders.push(self.parse_type_binder()?),
                _ => break,
            }
        }
        self.expect(&Tok::Dot, "`.` after the `forall` binders")?;
        let body = self.parse_type()?;
        Ok(Type::Forall(binders, Box::new(body), span))
    }

    fn parse_sigma(&mut self) -> Result<Type> {
        let span = self.expect(&Tok::Sigma, "`Sigma`")?.span;
        if !self.is_typed_binder_head() {
            return Err(self.err(
                "a `Sigma` binder must be annotated, as in `Sigma (n :: Nat). t`",
            ));
        }
        let (name, ann) = self.parse_typed_binder()?;
        self.expect(&Tok::Dot, "`.` after the `Sigma` binder")?;
        let body = self.parse_type()?;
        Ok(Type::Sigma(name, Box::new(ann), Box::new(body), span))
    }

    fn parse_exists(&mut self) -> Result<Type> {
        let span = self.bump().span;
        let mut binders: Vec<(Name, Type)> = Vec::new();
        while self.is_typed_binder_head() {
            binders.push(self.parse_typed_binder()?);
        }
        if binders.is_empty() {
            return Err(self.err(
                "an `exists` binder must be annotated, as in `exists (n :: Nat). p`",
            ));
        }
        self.expect(&Tok::Dot, "`.` after the `exists` binder")?;
        let mut body = self.parse_type()?;
        for (name, ann) in binders.into_iter().rev() {
            body = Type::Exists(name, Box::new(ann), Box::new(body), span);
        }
        Ok(body)
    }

    fn parse_using(&mut self) -> Result<Type> {
        let span = self.expect(&Tok::Using, "`using`")?.span;
        self.expect(&Tok::LParen, "`(` after `using`")?;
        let cs = self.parse_constraint_items()?;
        self.expect(&Tok::RParen, "`)` after the constraint list")?;
        self.expect(&Tok::Darrow, "`=>`")?;
        let body = self.parse_type()?;
        Ok(Type::Using(cs, Box::new(body), span))
    }

    /// The comma-separated items of a `using (...)` clause (the `(` has
    /// been consumed): `name :: Class args` class constraints,
    /// refinement obligations (a decidable predicate over the carrier
    /// values: `Ordered xs`, `length xs > 1`, `Sorted xs`), and the
    /// generic transfer's `Preserves (<>) p` obligation (refinement
    /// types design, "instance heads at refinements").
    fn parse_constraint_items(&mut self) -> Result<Vec<Oblig>> {
        let mut cs = Vec::new();
        loop {
            let c_span = self.peek().span;
            // `Preserves (<>) p`: the preservation obligation names its
            // method in parentheses (the name is upper-case: a `ConId`).
            let is_preserves = match self.peek_tok().clone() {
                Tok::VarId(s) | Tok::ConId(s) => s == "Preserves",
                _ => false,
            };
            if is_preserves {
                self.bump();
                // The preserved method's spelling: `(<>)`, `(<>)` as
                // `(` op `)`, or a bare name.
                let method = match self.peek_tok().clone() {
                    Tok::Op(s) => {
                        self.bump();
                        let bare = s
                            .strip_prefix('(')
                            .and_then(|s| s.strip_suffix(')'))
                            .unwrap_or(&s)
                            .to_string();
                        Name::new(bare, c_span)
                    }
                    Tok::LParen => {
                        self.bump();
                        let s = match self.peek_tok().clone() {
                            Tok::Op(s) | Tok::VarId(s) => {
                                self.bump();
                                s
                            }
                            Tok::Pipe => {
                                self.bump();
                                "|".to_string()
                            }
                            t => {
                                return Err(self.err(format!(
                                    "expected the preserved method's name, found {}",
                                    describe(&t)
                                )))
                            }
                        };
                        self.expect(&Tok::RParen, "`)` after the preserved method")?;
                        Name::new(s, c_span)
                    }
                    Tok::VarId(s) => {
                        self.bump();
                        Name::new(s, c_span)
                    }
                    t => {
                        return Err(self.err(format!(
                            "expected the preserved method's name, found {}",
                            describe(&t)
                        )))
                    }
                };
                let pred = self.parse_infix_type()?;
                cs.push(Oblig::Preserves { method, pred, span: c_span });
            } else if matches!(self.peek_tok(), Tok::VarId(_))
                && matches!(self.peek_tok_at(1), Some(Tok::ColonColon))
            {
                let name = match self.peek_tok().clone() {
                    Tok::VarId(s) if s != "_" => {
                        self.bump();
                        Name::new(s, c_span)
                    }
                    t => {
                        return Err(self.err(format!(
                            "expected a constraint name, found {}",
                            describe(&t)
                        )))
                    }
                };
                self.expect(&Tok::ColonColon, "`::` in the constraint")?;
                let ty = self.parse_type_app()?;
                cs.push(Oblig::Class(decompose_constraint(name, ty, c_span)?));
            } else {
                // A refinement obligation: a decidable predicate over
                // the carrier values.
                let pred = self.parse_infix_type()?;
                cs.push(Oblig::Pred(pred));
            }
            if self.at(&Tok::Comma) {
                self.bump();
            } else {
                break;
            }
        }
        Ok(cs)
    }

    fn parse_arrow_type(&mut self) -> Result<Type> {
        let span = self.peek().span;
        if self.is_typed_binder_head() {
            let (name, ann) = self.parse_typed_binder()?;
            let mult = self.parse_mult_opt()?;
            self.expect(&Tok::Arrow, "`->` after the dependent binder")?;
            let eff = self.parse_effect_row_opt()?;
            let res = self.parse_type()?;
            return Ok(Type::DepFun(name, Box::new(ann), mult.map(Box::new), eff.map(Box::new), Box::new(res), span));
        }
        if self.at(&Tok::LBrace) {
            return Err(self.err(
                "implicit dependent function types (`{x :: A} -> B`) are not supported in the bootstrap slice",
            ));
        }
        let arg = self.parse_infix_type()?;
        if mult_name(self.peek_tok()).is_some() || self.at(&Tok::Arrow) {
            let mult = self.parse_mult_opt()?;
            self.expect(&Tok::Arrow, "`->`")?;
            let eff = self.parse_effect_row_opt()?;
            let res = self.parse_type()?;
            return Ok(Type::Fun {
                arg: Box::new(arg),
                mult: mult.map(Box::new),
                eff: eff.map(Box::new),
                res: Box::new(res),
                span,
            });
        }
        Ok(arg)
    }

    fn parse_type_app(&mut self) -> Result<Type> {
        let head = self.parse_type_atom()?;
        let mut ty = head;
        loop {
            if self.starts_type_atom() {
                let arg = self.parse_type_atom()?;
                let span = ty.span();
                ty = Type::App(Box::new(ty), Box::new(arg), span);
            } else if self.at(&Tok::LBrace) {
                // `Thunk {e}` / `Lazy {e}`: an effect row as a type argument.
                let row = self.parse_effect_row_opt()?.expect("`{` was present");
                let span = ty.span();
                ty = Type::AppRow(Box::new(ty), Box::new(row), span);
            } else {
                break;
            }
        }
        if matches!(self.peek_tok(), Tok::VarId(s) if s == "via") {
            let span = ty.span();
            self.bump();
            let inst = self.parse_con_path()?;
            ty = Type::Via(Box::new(ty), inst, span);
        }
        Ok(ty)
    }

    fn starts_type_atom(&self) -> bool {
        // `from` in `forget p from e` and `via` in `T via Inst` are contextual
        // separators, never juxtaposed type atoms.
        !matches!(self.peek_tok(), Tok::VarId(s) if s == "from" || s == "via")
            && !(self.stop_at_by && matches!(self.peek_tok(), Tok::VarId(s) if s == "by"))
            && matches!(
                self.peek_tok(),
                Tok::VarId(_)
                    | Tok::ConId(_)
                    | Tok::LParen
                    | Tok::LBracket
                    | Tok::Int(_)
                    | Tok::StrLit(_)
            )
    }

    fn parse_type_atom(&mut self) -> Result<Type> {
        let mut atom = self.parse_type_atom_base()?;
        while self.at(&Tok::Dot) {
            if let Some(Tok::VarId(field)) = self.peek_tok_at(1).cloned() {
                let fspan = self.toks[self.pos + 1].span;
                self.bump();
                self.bump();
                let span = atom.span();
                atom = Type::Proj(Box::new(atom), Name::new(field, fspan), span);
            } else {
                break;
            }
        }
        Ok(atom)
    }

    fn parse_type_atom_base(&mut self) -> Result<Type> {
        let span = self.peek().span;
        match self.peek_tok().clone() {
            Tok::Backslash => {
                // `\x -> t` in an index position: a lambda over index
                // values (`List.map (\x -> f (g x)) xs`); several binders
                // nest.
                self.bump();
                let mut binders: Vec<Name> = Vec::new();
                while let Tok::VarId(v) = self.peek_tok().clone() {
                    if v == "_" {
                        break;
                    }
                    let s = self.peek().span;
                    self.bump();
                    binders.push(Name::new(v, s));
                }
                if binders.is_empty() {
                    return Err(self.err(
                        "an index-level lambda needs at least one binder (`\\x -> ...`)",
                    ));
                }
                self.expect(&Tok::Arrow, "`->` in the index-level lambda")?;
                let mut body = self.parse_type()?;
                for n in binders.into_iter().rev() {
                    body = Type::Lam(n, Box::new(body), span);
                }
                Ok(body)
            }
            Tok::ConId(_) => {
                let mut path = self.parse_con_path()?;
                if self.at(&Tok::Dot) {
                    // A dotted value name in type position: `List.map` in
                    // `Eq (List.map f xs) ys` is the index-level function
                    // reference of a proposition's argument, not a field
                    // projection (dependent core kernel design section 2).
                    if let Some(Tok::VarId(v)) = self.peek_tok_at(1).cloned() {
                        let v_span = self.peek_tok_at(1).map(|_| self.toks[self.pos + 1].span).unwrap_or(span);
                        self.bump();
                        self.bump();
                        path.segments.push(Name::new(v, v_span));
                    } else {
                        return Err(self.err("field projection is not supported in types"));
                    }
                }
                Ok(Type::Con(path, span))
            }
            Tok::VarId(s) => {
                self.bump();
                Ok(Type::Var(Name::new(s, span), span))
            }
            Tok::Int(s) => {
                self.bump();
                Ok(Type::Num(s, span))
            }
            Tok::StrLit(s) => {
                self.bump();
                Ok(Type::StrLit(s, span))
            }
            Tok::LBracket => {
                self.bump();
                let mut items = Vec::new();
                if !self.at(&Tok::RBracket) {
                    loop {
                        items.push(self.parse_type()?);
                        if self.at(&Tok::Comma) {
                            self.bump();
                            if self.at(&Tok::RBracket) {
                                break;
                            }
                        } else {
                            break;
                        }
                    }
                }
                self.expect(&Tok::RBracket, "`]` closing the type-level list")?;
                Ok(Type::List(items, span))
            }
            Tok::SymLit(s) => Err(self.err(format!(
                "the symbol `'{s}` is not a type: type-level symbols are deferred (the `'` spelling is reserved at the type level)"
            ))),
            Tok::TypeNameLit(s) => Err(self.err(format!(
                "the type name quote `''{s}` belongs to a staging or macro name position (surface grammar local amendments section 12); type-level symbols are deferred (the spelling is reserved)"
            ))),
            Tok::LParen => {
                self.bump();
                if self.at(&Tok::RParen) {
                    self.bump();
                    return Ok(Type::Unit(span));
                }
                // Type former atoms: `(->)` (the pure total arrow family)
                // and the structural tuple formers `(,)`, `(,,)`, ...
                if self.at(&Tok::Arrow) && matches!(self.peek_tok_at(1), Some(Tok::RParen)) {
                    self.bump();
                    self.bump();
                    return Ok(Type::Con(
                        ConPath { segments: vec![Name::new("->", span)] },
                        span,
                    ));
                }
                if self.at(&Tok::Comma) {
                    let mut commas = 0;
                    while self.at(&Tok::Comma) {
                        self.bump();
                        commas += 1;
                    }
                    if self.at(&Tok::RParen) {
                        self.bump();
                        let name = format!("({})", ",".repeat(commas));
                        return Ok(Type::Con(
                            ConPath { segments: vec![Name::new(name, span)] },
                            span,
                        ));
                    }
                    return Err(self.err(
                        "a parenthesized comma list is the tuple type former `(,)`/`(,,)`/...; tuple types are `(T1, T2)`",
                    ));
                }
                if self.is_typed_binder_head_here() {
                    return Err(self.err(
                        "a dependent binder `(x :: A)` is only valid immediately before `->`",
                    ));
                }
                let t = self.parse_type()?;
                if self.at(&Tok::Comma) {
                    let mut items = vec![t];
                    while self.at(&Tok::Comma) {
                        self.bump();
                        items.push(self.parse_type()?);
                    }
                    self.expect(&Tok::RParen, "`)` closing the tuple type")?;
                    return Ok(Type::Tuple(items, span));
                }
                self.expect(&Tok::RParen, "`)`")?;
                Ok(t)
            }
            t => Err(self.err(format!("expected a type, found {}", describe(&t)))),
        }
    }

    fn parse_mult_opt(&mut self) -> Result<Option<Name>> {
        let span = self.peek().span;
        match mult_name(self.peek_tok()) {
            Some(m) => {
                self.bump();
                Ok(Some(Name::new(m, span)))
            }
            None => Ok(None),
        }
    }

    /// The `-> { ... }` effect row, when present.
    fn parse_effect_row_opt(&mut self) -> Result<Option<EffectRow>> {
        if !self.at(&Tok::LBrace) {
            return Ok(None);
        }
        let span = self.bump().span;
        let mut labels = Vec::new();
        let mut label_tys = Vec::new();
        let mut tail = None;
        if matches!(self.peek_tok(), Tok::VarId(_)) {
            // A lone identifier is the row tail: `{e}` (labels start with a
            // constructor name per the EBNF).
            let t_span = self.peek().span;
            if let Tok::VarId(s) = self.peek_tok().clone() {
                self.bump();
                tail = Some(Name::new(s, t_span));
            }
        } else {
            if !self.at(&Tok::RBrace) && !self.at(&Tok::Pipe) {
                loop {
                    let path = self.parse_con_path()?;
                    // Effect label arguments are region names (at most one),
                    // the boundary name of a `Foreign <boundary>` label, or a
                    // type argument for a type-parameterized effect (`Throw E`).
                    let mut args = Vec::new();
                    let mut ty_arg = None;
                    if self.at(&Tok::LParen) {
                        ty_arg = Some(self.parse_type_atom()?);
                    } else {
                        while let Tok::VarId(s) = self.peek_tok().clone() {
                            let span = self.peek().span;
                            self.bump();
                            args.push(Name::new(s, span));
                        }
                        if args.is_empty() && matches!(self.peek_tok(), Tok::ConId(_)) {
                            let cpath = self.parse_con_path()?;
                            let cspan = cpath.span();
                            if cpath.segments.len() == 1 {
                                args.push(cpath.segments[0].clone());
                            }
                            ty_arg = Some(Type::Con(cpath, cspan));
                        }
                    }
                    labels.push((path, args));
                    label_tys.push(ty_arg);
                    if self.at(&Tok::Comma) {
                        self.bump();
                    } else {
                        break;
                    }
                }
            }
            if self.at(&Tok::Pipe) {
                self.bump();
                let t_span = self.peek().span;
                match self.peek_tok().clone() {
                    Tok::VarId(s) => {
                        self.bump();
                        tail = Some(Name::new(s, t_span));
                    }
                    t => {
                        return Err(self.err(format!(
                            "expected a row variable after `|`, found {}",
                            describe(&t)
                        )))
                    }
                }
            }
        }
        self.expect(&Tok::RBrace, "`}` closing the effect row")?;
        Ok(Some(EffectRow { labels, label_tys, tail, span }))
    }

    fn is_typed_binder_head(&self) -> bool {
        if !self.at(&Tok::LParen) {
            return false;
        }
        self.typed_binder_after_lparen(1)
    }

    fn is_typed_binder_head_here(&self) -> bool {
        // The `(` has already been consumed.
        self.typed_binder_after_lparen(0)
    }

    fn typed_binder_after_lparen(&self, base: usize) -> bool {
        match self.peek_tok_at(base) {
            Some(Tok::Erased) | Some(Tok::Own) => true,
            Some(Tok::VarId(s)) if s != "_" => {
                matches!(self.peek_tok_at(base + 1), Some(Tok::ColonColon))
            }
            _ => false,
        }
    }

    /// `( [erased|own] x :: t )`.
    fn parse_typed_binder(&mut self) -> Result<(Name, Type)> {
        self.expect(&Tok::LParen, "`(`")?;
        if matches!(self.peek_tok(), Tok::Erased | Tok::Own) {
            return Err(self.err(
                "the `erased` and `own` binder qualifiers are not supported in the bootstrap slice",
            ));
        }
        let span = self.peek().span;
        let name = match self.peek_tok().clone() {
            Tok::VarId(s) if s != "_" => {
                self.bump();
                Name::new(s, span)
            }
            t => return Err(self.err(format!("expected a binder name, found {}", describe(&t)))),
        };
        self.expect(&Tok::ColonColon, "`::` in the binder")?;
        let ty = self.parse_type()?;
        self.expect(&Tok::RParen, "`)` closing the binder")?;
        Ok((name, ty))
    }

    /// A `forall` binder: `x`, `(x :: t)`, or `{x [:: t]}`.
    fn parse_type_binder(&mut self) -> Result<TypeBinder> {
        let span = self.peek().span;
        match self.peek_tok().clone() {
            Tok::VarId(s) if s != "_" => {
                self.bump();
                Ok(TypeBinder { name: Name::new(s, span), ann: None, implicit: false })
            }
            Tok::LParen => {
                let (name, ann) = self.parse_typed_binder()?;
                Ok(TypeBinder { name, ann: Some(ann), implicit: false })
            }
            Tok::LBrace => {
                self.bump();
                if matches!(self.peek_tok(), Tok::Erased | Tok::Own) {
                    return Err(self.err(
                        "the `erased` and `own` binder qualifiers are not supported in the bootstrap slice",
                    ));
                }
                let name = match self.peek_tok().clone() {
                    Tok::VarId(s) if s != "_" => {
                        self.bump();
                        Name::new(s, span)
                    }
                    t => {
                        return Err(self.err(format!(
                            "expected a binder name, found {}",
                            describe(&t)
                        )))
                    }
                };
                let ann = if self.at(&Tok::ColonColon) {
                    self.bump();
                    Some(self.parse_type()?)
                } else {
                    None
                };
                self.expect(&Tok::RBrace, "`}` closing the implicit binder")?;
                Ok(TypeBinder { name, ann, implicit: true })
            }
            t => Err(self.err(format!("expected a binder, found {}", describe(&t)))),
        }
    }

    // ------------------------------------------------------------ paths

    fn parse_con_path(&mut self) -> Result<ConPath> {
        let span = self.peek().span;
        let mut segments = Vec::new();
        match self.peek_tok().clone() {
            Tok::ConId(s) => {
                self.bump();
                segments.push(Name::new(s, span));
            }
            t => {
                return Err(self.err(format!("expected a constructor name, found {}", describe(&t))))
            }
        }
        while self.at(&Tok::Dot) && matches!(self.peek_tok_at(1), Some(Tok::ConId(_))) {
            self.bump();
            let d_span = self.peek().span;
            match self.bump().tok {
                Tok::ConId(s) => segments.push(Name::new(s, d_span)),
                _ => unreachable!(),
            }
        }
        Ok(ConPath { segments })
    }
}

fn decompose_constraint(name: Name, ty: Type, span: Span) -> Result<Constraint> {
    let mut args = Vec::new();
    let mut t = ty;
    let head = loop {
        match t {
            Type::App(f, a, _) => {
                args.push(*a);
                t = *f;
            }
            other => break other,
        }
    };
    args.reverse();
    match head {
        Type::Con(class, _) => Ok(Constraint { name, class, args, span }),
        _ => Err(Error::at(span, "the head of a constraint must be a class constructor")),
    }
}

// ------------------------------------------------------- fixity resolution

fn resolve_module(m: &mut Module, fix: &FixityTable) -> Result<()> {
    for d in &mut m.decls {
        resolve_module_decl(d, fix)?;
    }
    Ok(())
}

/// Fixity resolution of one declaration (shared by module and generated
/// declaration resolution).
fn resolve_module_decl(d: &mut Decl, fix: &FixityTable) -> Result<()> {
    match d {
        Decl::Conditional { inner, .. } => resolve_module_decl(inner, fix)?,
        Decl::NameSpliced { name_tm, inner } => {
            resolve_term(name_tm, fix)?;
            resolve_module_decl(inner, fix)?;
        }
        Decl::Equation { eq, .. } => resolve_equation(std::sync::Arc::make_mut(eq), fix)?,
        Decl::Instance(inst) => {
            resolve_type(&mut inst.target, fix)?;
            for (_, t) in &mut inst.method_sigs {
                resolve_type(t, fix)?;
            }
            for eq in &mut inst.methods {
                resolve_equation(eq, fix)?;
            }
            for b in &mut inst.repr_builders {
                resolve_term(&mut b.body, fix)?;
            }
            for j in &mut inst.repr_justifies {
                resolve_term(&mut j.proof, fix)?;
            }
            for s in &mut inst.repr_specializes {
                resolve_term(&mut s.rhs, fix)?;
                if let Some(j) = &mut s.justify {
                    resolve_term(j, fix)?;
                }
            }
        }
        Decl::ValueSig { ty, .. } => resolve_type(ty, fix)?,
        Decl::Prim(p) => {
            resolve_type(&mut p.ty, fix)?;
            if let Some(s) = &mut p.spec {
                resolve_term(s, fix)?;
            }
            for b in &mut p.bodies {
                for w in &mut b.when {
                    resolve_term(w, fix)?;
                }
                if let Some(j) = &mut b.justify {
                    resolve_term(j, fix)?;
                }
                for u in &mut b.uses {
                    resolve_type(&mut u.ty, fix)?;
                }
            }
        }
        Decl::OpaqueType(o) => resolve_type(&mut o.kind, fix)?,
        Decl::Static(st) => resolve_type(&mut st.ty, fix)?,
        Decl::Refine(r) => {
            for b in &mut r.params {
                if let Some(ann) = &mut b.ann {
                    resolve_type(ann, fix)?;
                }
            }
            resolve_type(&mut r.base, fix)?;
            resolve_type(&mut r.pred, fix)?;
        }
        Decl::Prop(p) => {
            for b in &mut p.params {
                if let Some(ann) = &mut b.ann {
                    resolve_type(ann, fix)?;
                }
            }
            resolve_type(&mut p.body, fix)?;
        }
        Decl::TypeFamily(tf) => {
            for b in &mut tf.params {
                if let Some(ann) = &mut b.ann {
                    resolve_type(ann, fix)?;
                }
            }
            if let Some(rk) = &mut tf.return_kind {
                resolve_type(rk, fix)?;
            }
            for eq in &mut tf.eqs {
                for arg in &mut eq.lhs_args {
                    resolve_type(arg, fix)?;
                }
                resolve_type(&mut eq.rhs, fix)?;
            }
        }
        Decl::TypeInstance(ti) => {
            for arg in &mut ti.lhs_args {
                resolve_type(arg, fix)?;
            }
            resolve_type(&mut ti.rhs, fix)?;
        }
        Decl::DataFamily(df) => {
            for b in &mut df.params {
                if let Some(ann) = &mut b.ann {
                    resolve_type(ann, fix)?;
                }
            }
        }
        Decl::DataInstance(di) => {
            for arg in &mut di.lhs_args {
                resolve_type(arg, fix)?;
            }
            for c in &mut di.ctors {
                resolve_type(&mut c.ty, fix)?;
            }
        }
        Decl::Rewrite(r) => {
            for b in &mut r.binders {
                if let Some(ann) = &mut b.ann {
                    resolve_type(ann, fix)?;
                }
            }
            for c in &mut r.ctx {
                match c {
                    Oblig::Class(c) => {
                        for a in &mut c.args {
                            resolve_type(a, fix)?;
                        }
                    }
                    Oblig::Pred(t) => resolve_type(t, fix)?,
                    Oblig::Preserves { pred, .. } => resolve_type(pred, fix)?,
                }
            }
            resolve_term(&mut r.match_tm, fix)?;
            resolve_term(&mut r.replace_tm, fix)?;
            if let Some(req) = &mut r.require {
                resolve_term(req, fix)?;
            }
            resolve_term(&mut r.justify, fix)?;
        }
        Decl::Upgrade(u) => {
            if let Some(m) = &mut u.migrate {
                resolve_term(m, fix)?;
            }
            if let Some(rb) = &mut u.rollback {
                resolve_term(rb, fix)?;
            }
            if let Some(r) = &mut u.related {
                resolve_term(r, fix)?;
            }
        }
        Decl::Machine(m) => {
            resolve_type(&mut m.state, fix)?;
            resolve_term(&mut m.init, fix)?;
            if let Some(obs) = &mut m.observe {
                resolve_term(obs, fix)?;
            }
        }
        Decl::Refines(r) => {
            resolve_term(&mut r.view, fix)?;
            if let Some(m) = &mut r.measure {
                resolve_term(m, fix)?;
            }
        }
        Decl::Contract(c) => {
            for cl in &mut c.clauses {
                match cl {
                    ContractClause::Formula { body, .. }
                    | ContractClause::AssumeProp { body } => resolve_term(body, fix)?,
                    ContractClause::LeadsTo { from, to, .. } => {
                        resolve_term(from, fix)?;
                        resolve_term(to, fix)?;
                    }
                    ContractClause::DeadlockFree { .. }
                    | ContractClause::AssumeNamed { .. }
                    | ContractClause::AssumeFair { .. } => {}
                }
            }
        }
        Decl::Data(data) => {
            for b in &mut data.params {
                if let Some(ann) = &mut b.ann {
                    resolve_type(ann, fix)?;
                }
            }
            for c in &mut data.ctors {
                resolve_type(&mut c.ty, fix)?;
            }
        }
        Decl::Record(rec) | Decl::Codata(rec) => {
            for b in &mut rec.params {
                if let Some(ann) = &mut b.ann {
                    resolve_type(ann, fix)?;
                }
            }
            for f in &mut rec.fields {
                resolve_type(&mut f.ty, fix)?;
            }
        }
        Decl::Foreign(f) => resolve_type(&mut f.ty, fix)?,
        Decl::Effect(e) => {
            for (_, ty) in &mut e.ops {
                resolve_type(ty, fix)?;
            }
        }
        Decl::Signature(sig) => {
            for (_, ty) in &mut sig.methods {
                resolve_type(ty, fix)?;
            }
            for eq in &mut sig.defaults {
                resolve_equation(eq, fix)?;
            }
            for (_, ty) in &mut sig.laws {
                resolve_type(ty, fix)?;
            }
        }
        Decl::Import(_) | Decl::ImportData(_) | Decl::Export(_) | Decl::Fixity(_) => {}
        Decl::Attributed { inner, .. } => resolve_module_decl(inner, fix)?,
        Decl::Generate { stmts, .. } => {
            for s in stmts {
                match s {
                    DoStmt::Bind { term, .. } | DoStmt::Expr { term, .. } => {
                        resolve_term(term, fix)?
                    }
                    DoStmt::Let { decls, .. } => {
                        for decl in decls {
                            match decl {
                                LocalDecl::Eq { body, .. }
                                | LocalDecl::Bind { body, .. }
                                | LocalDecl::Lazy { body, .. } => resolve_term(body, fix)?,
                                LocalDecl::Sig { ty, .. } => resolve_type(ty, fix)?,
                            }
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

/// Parse spliced `Syntax` tokens as one term, resolving its infix chains
/// with the caller's fixities (macro expansion, modules specification
/// section 8).
pub fn parse_term_tokens(tokens: &[Token], fix: &FixityTable) -> Result<Term> {
    let mut toks = tokens.to_vec();
    let span = toks.last().map(|t| t.span).unwrap_or(Span::new(0, 0));
    toks.push(Token { tok: Tok::Eof, span, virtual_: false });
    let mut p = Parser::new(&toks);
    let mut t = p.parse_term()?;
    p.expect_eof()?;
    resolve_term(&mut t, fix)?;
    Ok(t)
}

/// Parse a captured type with its source fixities, without printing or
/// reparsing any declaration surrounding it.
pub(crate) fn parse_type_tokens(tokens: &[Token], fix: &FixityTable) -> Result<Type> {
    let mut toks = tokens.to_vec();
    let span = toks.last().map(|t| t.span).unwrap_or(Span::new(0, 0));
    toks.push(Token { tok: Tok::Eof, span, virtual_: false });
    let mut parser = Parser::new(&toks);
    let mut ty = parser.parse_type()?;
    parser.expect_eof()?;
    resolve_type(&mut ty, fix)?;
    Ok(ty)
}

/// Parse a field pack for native structural record construction. This is
/// the ordinary record grammar, with each operand's source fixities retained.
pub(crate) fn parse_record_fields_tokens(
    tokens: &[Token],
    fix: &FixityTable,
) -> Result<Vec<(Name, Term)>> {
    let mut toks = tokens.to_vec();
    let span = toks
        .last()
        .map(|t| t.span)
        .unwrap_or(Span::new(0, 0));
    toks.push(Token {
        tok: Tok::Eof,
        span,
        virtual_: false,
    });
    let mut parser = Parser::new(&toks);
    let mut fields = parser.parse_record_assignments()?;
    parser.expect_eof()?;
    for (_, value) in &mut fields {
        resolve_term(value, fix)?;
    }
    Ok(fields)
}

/// Native declaration construction uses the ordinary record field grammar,
/// including source fixities in each type. No declaration text is reparsed.
pub(crate) fn parse_record_declaration_fields_tokens(
    tokens: &[Token],
    fix: &FixityTable,
) -> Result<Vec<FieldDecl>> {
    let mut toks = tokens.to_vec();
    let span = toks.last().map(|t| t.span).unwrap_or(Span::new(0, 0));
    toks.push(Token { tok: Tok::Eof, span, virtual_: false });
    let mut parser = Parser::new(&toks);
    let mut fields = parser.parse_record_field_block()?;
    parser.expect_eof()?;
    for field in &mut fields { resolve_type(&mut field.ty, fix)?; }
    Ok(fields)
}

fn resolve_equation(eq: &mut Equation, fix: &FixityTable) -> Result<()> {
    for term in eq.terms_mut() { resolve_term(term, fix)?; }
    for l in &mut eq.locals {
        match l {
            LocalDecl::Eq { body, .. }
            | LocalDecl::Bind { body, .. }
            | LocalDecl::Lazy { body, .. } => resolve_term(body, fix)?,
            LocalDecl::Sig { ty, .. } => resolve_type(ty, fix)?,
        }
    }
    Ok(())
}

fn resolve_term(t: &mut Term, fix: &FixityTable) -> Result<()> {
    match t {
        Term::App(f, args, _) => {
            resolve_term(f, fix)?;
            for a in args {
                resolve_term(a, fix)?;
            }
        }
        Term::Lam(_, body, _) => resolve_term(body, fix)?,
        Term::Let(decls, body, _) | Term::Letrec(decls, body, _) => {
            for l in decls {
                match l {
                    LocalDecl::Eq { body, .. }
                    | LocalDecl::Bind { body, .. }
                    | LocalDecl::Lazy { body, .. } => resolve_term(body, fix)?,
                    LocalDecl::Sig { ty, .. } => resolve_type(ty, fix)?,
                }
            }
            resolve_term(body, fix)?;
        }
        Term::If { cond, then, els, .. } => {
            resolve_term(cond, fix)?;
            resolve_term(then, fix)?;
            resolve_term(els, fix)?;
        }
        Term::Case(scrut, alts, _) => {
            resolve_term(scrut, fix)?;
            for alt in alts {
                if let Some(g) = &mut alt.guard {
                    resolve_term(g, fix)?;
                }
                resolve_term(&mut alt.body, fix)?;
            }
        }
        Term::Ann(e, ty, _) => {
            resolve_term(e, fix)?;
            resolve_type(ty, fix)?;
        }
        Term::Forget { atoms, value, .. } => {
            for a in atoms {
                resolve_type(a, fix)?;
            }
            resolve_term(value, fix)?;
        }
        Term::Narrow { value, target, witness, .. } => {
            resolve_term(value, fix)?;
            resolve_type(target, fix)?;
            resolve_term(witness, fix)?;
        }
        Term::Neg(e, _) => resolve_term(e, fix)?,
        Term::Tuple(items, _) | Term::List(items, _) => {
            for x in items {
                resolve_term(x, fix)?;
            }
        }
        Term::Range(start, step, end, _) => {
            resolve_term(start, fix)?;
            if let Some(x) = step {
                resolve_term(x, fix)?;
            }
            resolve_term(end, fix)?;
        }
        Term::Map(kvs, _) => {
            for (k, v) in kvs {
                resolve_term(k, fix)?;
                resolve_term(v, fix)?;
            }
        }
        Term::Proj(e, _, _) => resolve_term(e, fix)?,
        Term::Record(_, fields, _) => {
            for (_, x) in fields {
                resolve_term(x, fix)?;
            }
        }
        Term::Do(stmts, _) => {
            for s in stmts {
                match s {
                    DoStmt::Bind { term, .. } | DoStmt::Expr { term, .. } => {
                        resolve_term(term, fix)?
                    }
                    DoStmt::Let { decls, .. } => {
                        for decl in decls {
                            match decl {
                                LocalDecl::Eq { body, .. }
                                | LocalDecl::Bind { body, .. }
                                | LocalDecl::Lazy { body, .. } => resolve_term(body, fix)?,
                                LocalDecl::Sig { ty, .. } => resolve_type(ty, fix)?,
                            }
                        }
                    }
                }
            }
        }
        Term::Handle(e, h, _) => {
            resolve_term(e, fix)?;
            resolve_term(h, fix)?;
        }
        Term::Handler(hx) => {
            resolve_term(&mut hx.ret_body, fix)?;
            for c in &mut hx.clauses {
                resolve_term(&mut c.body, fix)?;
            }
        }
        Term::With { value, body, .. } => {
            resolve_term(value, fix)?;
            resolve_term(body, fix)?;
        }
        Term::WithRepr { ty, body, .. } => {
            resolve_type(ty, fix)?;
            resolve_term(body, fix)?;
        }
        Term::CapApply { head, supplies, .. } => {
            resolve_term(head, fix)?;
            for (_, x) in supplies {
                resolve_term(x, fix)?;
            }
        }
        Term::SeqOp(_, _) => {}
        Term::Quote { body, .. } => resolve_term(body, fix)?,
        Term::QuoteDecls { decls, .. } => {
            for d in decls {
                resolve_module_decl(d, fix)?;
            }
        }
        Term::Splice { body, .. } => resolve_term(body, fix)?,
        Term::MacroCall { .. } | Term::SpliceHole { .. } | Term::Str(_, _) | Term::Char(_, _)
        | Term::Unit(_) | Term::Hole(_) | Term::Var(_) | Term::Con(_) | Term::Int(_, _) | Term::Float(_, _) => {}
        Term::Infix(_, _, _) => {
            let (terms, ops, span) = match std::mem::replace(t, Term::Unit(Span::new(0, 0))) {
                Term::Infix(terms, ops, span) => (terms, ops, span),
                _ => unreachable!(),
            };
            let mut terms = terms;
            for x in &mut terms {
                resolve_term(x, fix)?;
            }
            *t = resolve_chain(terms, ops, span, fix)?;
        }
        _ => {}
    }
    Ok(())
}

fn op_fixity(op: &Name, fix: &FixityTable) -> Result<(i8, Assoc)> {
    if op.text == "$" {
        // Reserved right-associative application, looser than every ordinary
        // operator; no declaration is needed or consulted.
        return Ok((-1, Assoc::Right));
    }
    match fix.get(&op.text) {
        Some((assoc, prec)) => Ok((prec as i8, assoc)),
        None => Err(Error::at(
            op.span,
            format!(
                "there is no fixity declared for the operator `{}`, and there is no default for an undeclared operator",
                op.text
            ),
        )),
    }
}

fn reduce(vals: &mut Vec<Term>, op: Name, span: Span) -> Result<()> {
    let rhs = vals.pop().expect("right operand");
    if vals.is_empty() {
        return Err(Error::at(span, "malformed infix chain"));
    }
    let lhs = vals.pop().expect("left operand");
    let t = if op.text == "$" {
        Term::App(Box::new(lhs), vec![rhs], span)
    } else if op.text == "&&" || op.text == "||" {
        // Surface `&&`/`||` are special forms that short-circuit: they
        // elaborate to `if`, not to method application (primitive types
        // specification section 10). The strict `(&&)`/`(||)` class
        // methods are different operations and stay reachable as values.
        let bool_con = |text: &str| {
            Term::Con(ConPath {
                segments: vec![Name::new(text, span)],
            })
        };
        let if_term = |cond: Term, then: Term, els: Term| Term::If {
            cond: Box::new(cond),
            then: Box::new(then),
            els: Box::new(els),
            cond_attrs: crate::core::CompactVec::new(),
            then_attrs: crate::core::CompactVec::new(),
            else_attrs: crate::core::CompactVec::new(),
            span,
        };
        if op.text == "&&" {
            if_term(lhs, rhs, bool_con("False"))
        } else {
            if_term(lhs, bool_con("True"), rhs)
        }
    } else {
        let f = Term::Var(VarPath { quals: Vec::new(), name: op });
        Term::App(Box::new(f), vec![lhs, rhs], span)
    };
    vals.push(t);
    Ok(())
}

fn resolve_chain(
    terms: Vec<Term>,
    ops: Vec<Name>,
    span: Span,
    fix: &FixityTable,
) -> Result<Term> {
    let mut vals: Vec<Term> = Vec::with_capacity(terms.len());
    let mut ostack: Vec<(Name, i8, Assoc)> = Vec::new();
    let mut ts = terms.into_iter();
    vals.push(ts.next().expect("nonempty chain"));
    for (op, term) in ops.into_iter().zip(ts) {
        let (prec, assoc) = op_fixity(&op, fix)?;
        loop {
            let pop = match ostack.last() {
                None => false,
                Some((top, top_prec, top_assoc)) => {
                    if *top_prec > prec {
                        true
                    } else if *top_prec < prec {
                        false
                    } else {
                        match (*top_assoc, assoc) {
                            (Assoc::Left, Assoc::Left) => true,
                            (Assoc::Right, Assoc::Right) => false,
                            (Assoc::None, _) | (_, Assoc::None) => {
                                return Err(Error::at(
                                    op.span,
                                    format!(
                                        "the non-associative operator `{}` cannot be chained at precedence {prec}; add parentheses",
                                        if top_assoc == &Assoc::None { &top.text } else { &op.text }
                                    ),
                                ))
                            }
                            _ => {
                                return Err(Error::at(
                                    op.span,
                                    format!(
                                        "the operators `{}` and `{}` at equal precedence {prec} have incompatible associativity; add parentheses",
                                        top.text, op.text
                                    ),
                                ))
                            }
                        }
                    }
                }
            };
            if !pop {
                break;
            }
            let (top, _, _) = ostack.pop().expect("operator");
            reduce(&mut vals, top, span)?;
        }
        ostack.push((op, prec, assoc));
        vals.push(term);
    }
    while let Some((op, _, _)) = ostack.pop() {
        reduce(&mut vals, op, span)?;
    }
    if vals.len() != 1 {
        return Err(Error::at(span, "malformed infix chain"));
    }
    Ok(vals.pop().expect("one result"))
}

// ------------------------------------------------- type-level fixity

fn reduce_ty(vals: &mut Vec<Type>, op: Name, span: Span) -> Result<()> {
    let rhs = vals.pop().expect("right operand");
    if vals.is_empty() {
        return Err(Error::at(span, "malformed infix chain"));
    }
    let lhs = vals.pop().expect("left operand");
    let t = if op.text == "$" {
        Type::App(Box::new(lhs), Box::new(rhs), span)
    } else if op.text == "^" {
        if let Type::Num(ref exp_str, _) = rhs {
            let exp: usize = exp_str.parse().map_err(|_| {
                Error::at(op.span, "type-level exponent `^` must be an integer literal in 0..=16")
            })?;
            if exp == 0 {
                Type::Num("1".into(), span)
            } else if exp <= 16 {
                let mut acc = lhs.clone();
                for _ in 1..exp {
                    let f = Type::Var(Name::new("*", op.span), op.span);
                    acc = Type::App(
                        Box::new(Type::App(Box::new(f), Box::new(acc), span)),
                        Box::new(lhs.clone()),
                        span,
                    );
                }
                acc
            } else {
                return Err(Error::at(op.span, "type-level exponent `^` must be an integer literal in 0..=16"));
            }
        } else {
            return Err(Error::at(op.span, "type-level exponent `^` requires a non-negative integer literal exponent"));
        }
    } else if op.text == "%|" {
        let k_name = Name::new("_k", op.span);
        let int_ty = Type::Con(ConPath { segments: vec![Name::new("Int", op.span)] }, op.span);
        let mul = Type::App(
            Box::new(Type::App(
                Box::new(Type::Var(Name::new("*", op.span), op.span)),
                Box::new(lhs),
                span,
            )),
            Box::new(Type::Var(k_name.clone(), op.span)),
            span,
        );
        let eq = Type::App(
            Box::new(Type::App(
                Box::new(Type::Var(Name::new("==", op.span), op.span)),
                Box::new(rhs),
                span,
            )),
            Box::new(mul),
            span,
        );
        Type::Exists(k_name, Box::new(int_ty), Box::new(eq), span)
    } else {
        let f = Type::Var(op.clone(), op.span);
        Type::App(
            Box::new(Type::App(Box::new(f), Box::new(lhs), span)),
            Box::new(rhs),
            span,
        )
    };
    vals.push(t);
    Ok(())
}

/// Fixity of a type-level operator: the module's fixity table when the
/// operator is declared, and reserved defaults for the compiler's index
/// vocabulary (`+ - *` and the comparisons) otherwise (decision D34: a
/// refinement like `length bytes <= limit` needs no fixity declaration;
/// these spellings mean the mathematical operations in index position).
fn type_op_fixity(op: &Name, fix: &FixityTable) -> Result<(i8, Assoc)> {
    if op.text == "^" {
        return Ok((10, Assoc::Right));
    }
    if op.text == "%|" {
        return Ok((4, Assoc::None));
    }
    if let Some((assoc, prec)) = fix.get(&op.text) {
        return Ok((prec as i8, assoc));
    }
    Ok(match op.text.as_str() {
        "^" => (8, Assoc::Right),
        "*" => (7, Assoc::Left),
        "+" | "-" => (6, Assoc::Left),
        "<" | "<=" | ">" | ">=" | "==" | "=" | "/=" | "!=" | "%|" => (4, Assoc::None),
        "&&" => (3, Assoc::Right),
        "||" => (2, Assoc::Right),
        "==>" => (1, Assoc::Right),
        "<->" => (0, Assoc::Right),
        "$" => (-1, Assoc::Right),
        _ => {
            return Err(Error::at(
                op.span,
                format!(
                    "there is no fixity declared for the operator `{}`, and there is no default for an undeclared operator",
                    op.text
                ),
            ))
        }
    })
}

/// Resolve a type-level infix chain with the same fixity rules as terms.
fn resolve_type_chain(
    terms: Vec<Type>,
    ops: Vec<Name>,
    span: Span,
    fix: &FixityTable,
) -> Result<Type> {
    let mut vals: Vec<Type> = Vec::with_capacity(terms.len());
    let mut ostack: Vec<(Name, i8, Assoc)> = Vec::new();
    let mut ts = terms.into_iter();
    vals.push(ts.next().expect("nonempty chain"));
    for (op, term) in ops.into_iter().zip(ts) {
        let (prec, assoc) = type_op_fixity(&op, fix)?;
        loop {
            let pop = match ostack.last() {
                None => false,
                Some((top, top_prec, top_assoc)) => {
                    if *top_prec > prec {
                        true
                    } else if *top_prec < prec {
                        false
                    } else {
                        match (*top_assoc, assoc) {
                            (Assoc::Left, Assoc::Left) => true,
                            (Assoc::Right, Assoc::Right) => false,
                            _ => {
                                return Err(Error::at(
                                    op.span,
                                    format!(
                                        "the operators `{}` and `{}` at equal precedence {prec} have incompatible associativity; add parentheses",
                                        top.text, op.text
                                    ),
                                ))
                            }
                        }
                    }
                }
            };
            if !pop {
                break;
            }
            let (top, _, _) = ostack.pop().expect("operator");
            reduce_ty(&mut vals, top, span)?;
        }
        ostack.push((op, prec, assoc));
        vals.push(term);
    }
    while let Some((op, _, _)) = ostack.pop() {
        reduce_ty(&mut vals, op, span)?;
    }
    if vals.len() != 1 {
        return Err(Error::at(span, "malformed infix chain"));
    }
    Ok(vals.pop().expect("one result"))
}

/// Fixity resolution over the type grammar: type-level infix chains are
/// resolved into `App` spines over the operator names, and nested types
/// are walked.
fn resolve_type(t: &mut Type, fix: &FixityTable) -> Result<()> {
    match t {
        Type::Elaborated(_, _) | Type::IndexOperand(..) | Type::Con(_, _) | Type::Var(_, _) | Type::Unit(_) | Type::Num(_, _) | Type::StrLit(_, _) => {}
        Type::Lam(_, b, _) => resolve_type(b, fix)?,
        Type::App(f, a, _) | Type::IndexAnnotated(f, a, _) => {
            resolve_type(f, fix)?;
            resolve_type(a, fix)?;
        }
        Type::AppRow(f, _, _) | Type::Via(f, _, _) | Type::Proj(f, _, _) => resolve_type(f, fix)?,
        Type::Fun { arg, res, .. } => {
            resolve_type(arg, fix)?;
            resolve_type(res, fix)?;
        }
        Type::Forall(binders, body, _) => {
            for b in binders {
                if let Some(ann) = &mut b.ann {
                    resolve_type(ann, fix)?;
                }
            }
            resolve_type(body, fix)?;
        }
        Type::Using(cs, body, _) => {
            for c in cs {
                match c {
                    Oblig::Class(c) => {
                        for a in &mut c.args {
                            resolve_type(a, fix)?;
                        }
                    }
                    Oblig::Pred(t) => resolve_type(t, fix)?,
                    Oblig::Preserves { pred, .. } => resolve_type(pred, fix)?,
                }
            }
            resolve_type(body, fix)?;
        }
        Type::DepFun(_, ann, _, _, res, _) => {
            resolve_type(ann, fix)?;
            resolve_type(res, fix)?;
        }
        Type::Sigma(_, ann, body, _) | Type::Exists(_, ann, body, _) => {
            resolve_type(ann, fix)?;
            resolve_type(body, fix)?;
        }
        Type::Tuple(items, _) | Type::List(items, _) => {
            for i in items {
                resolve_type(i, fix)?;
            }
        }
        Type::Infix(_, _, _) => {
            let (terms, ops, span) = match std::mem::replace(t, Type::Unit(Span::new(0, 0)))
            {
                Type::Infix(terms, ops, span) => (terms, ops, span),
                _ => unreachable!(),
            };
            let mut terms = terms;
            for x in &mut terms {
                resolve_type(x, fix)?;
            }
            *t = resolve_type_chain(terms, ops, span, fix)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(src: &str) -> Result<ParsedModule> {
        let toks = crate::lexer::lex(src)?;
        let toks = crate::layout::layout(toks)?;
        parse_module(&toks, &FixityTable::new())
    }

    fn ok(src: &str) -> ParsedModule {
        parse(src).expect("parse should succeed")
    }

    fn err(src: &str) -> String {
        parse(src).expect_err("parse should fail").message
    }

    fn eq_body<'a>(m: &'a Module, name: &str) -> &'a Term {
        for d in &m.decls {
            if let Decl::Equation { eq, .. } = d {
                if eq.name.text == name {
                    return &eq.body;
                }
            }
        }
        panic!("no equation named {name}");
    }

    fn sig_ty<'a>(m: &'a Module, name: &str) -> &'a Type {
        for d in &m.decls {
            if let Decl::ValueSig { name: n, ty, .. } = d {
                if n.text == name {
                    return ty;
                }
            }
        }
        panic!("no signature named {name}");
    }

    fn app(t: &Term) -> (&Term, &[Term]) {
        match t {
            Term::App(f, args, _) => (f, args),
            other => panic!("not an application: {other:?}"),
        }
    }

    fn var(t: &Term) -> &str {
        match t {
            Term::Var(p) => &p.name.text,
            other => panic!("not a variable: {other:?}"),
        }
    }

    fn int(t: &Term) -> i64 {
        match t {
            Term::Int(v, _) => v.parse().unwrap(),
            other => panic!("not an integer: {other:?}"),
        }
    }

    #[test]
    fn parses_every_declaration_form() {
        let p = ok(
            "module T where\n\
             \x20 import Prelude\n\
             \x20 import Data.List as DL\n\
             \x20 infixl 6 +\n\
             \x20 infixr 5 &&\n\
             \x20 data Option a where\n\
             \x20   None :: Option a\n\
             \x20   Some :: a -> Option a\n\
             \x20 signature Eq a where\n\
             \x20   eq :: a -> a -> Bool\n\
             \x20   (/=) :: a -> a -> Bool\n\
             \x20 implicit instance EqInt a :: using (c :: Eq a) => Eq a where\n\
             \x20   eq x y = primEq x y\n\
             \x20 proof thm :: Int -> Int\n\
             \x20 thm x = x\n\
             \x20 plus :: Int -> Int -> Int\n\
             \x20 plus x y = x + y\n\
             \x20 foreign import ccall \"sin\" sinF :: Int -> Int\n\
             \x20 foreign export ccall \"put\" putF :: Int -> Int\n\
             \x20 (+) x y = x\n\
             \x20 (&&) x y = x\n",
        );
        let m = &p.module;
        assert_eq!(m.name.text, "T");
        assert_eq!(m.imports.len(), 2);
        assert_eq!(m.imports[0].path.parts(), vec!["Prelude"]);
        assert_eq!(m.imports[1].path.parts(), vec!["Data", "List"]);
        assert_eq!(m.imports[1].alias.as_ref().unwrap().text, "DL");
        assert_eq!(m.decls.len(), 15);

        let data = m
            .decls
            .iter()
            .find_map(|d| match d {
                Decl::Data(x) => Some(x),
                _ => None,
            })
            .expect("data decl");
        assert_eq!(data.name.text, "Option");
        assert_eq!(data.params.len(), 1);
        assert_eq!(data.params[0].name.text, "a");
        assert_eq!(data.ctors.len(), 2);
        assert_eq!(data.ctors[0].name.text, "None");
        assert!(matches!(data.ctors[1].ty, Type::Fun { .. }));

        let sig = m
            .decls
            .iter()
            .find_map(|d| match d {
                Decl::Signature(x) => Some(x),
                _ => None,
            })
            .expect("signature decl");
        assert_eq!(sig.name.text, "Eq");
        assert_eq!(sig.params[0].name.text, "a");
        assert_eq!(sig.methods.len(), 2);
        assert_eq!(sig.methods[1].0.text, "/=");

        let inst = m
            .decls
            .iter()
            .find_map(|d| match d {
                Decl::Instance(x) => Some(x),
                _ => None,
            })
            .expect("instance decl");
        assert!(inst.implicit);
        assert_eq!(inst.name.text, "EqInt");
        assert_eq!(inst.params.len(), 1);
        assert_eq!(inst.ctx.len(), 1);
        match &inst.ctx[0] {
            Oblig::Class(c) => {
                assert_eq!(c.name.text, "c");
                assert_eq!(c.class.parts(), vec!["Eq"]);
            }
            other => panic!("expected a class constraint, got {other:?}"),
        }
        assert!(matches!(inst.target, Type::App(_, _, _)));
        assert_eq!(inst.methods.len(), 1);

        match &m.decls[7] {
            Decl::ValueSig { name, modifier, .. } => {
                assert_eq!(name.text, "thm");
                assert_eq!(modifier.as_ref().unwrap().text, "proof");
            }
            other => panic!("expected a value signature, got {other:?}"),
        }

        let f = m
            .decls
            .iter()
            .find_map(|d| match d {
                Decl::Foreign(x) if x.is_import => Some(x),
                _ => None,
            })
            .expect("foreign import");
        assert_eq!(f.abi, "ccall");
        assert_eq!(f.symbol, "sin");
        assert_eq!(f.name.text, "sinF");

        assert_eq!(p.fixities.get("+"), Some((Assoc::Left, 6)));
        assert_eq!(p.fixities.get("&&"), Some((Assoc::Right, 5)));
    }

    #[test]
    fn precedence_and_order_independence() {
        // Fixity declarations come after the equation that needs them.
        let p = ok("module T where\n  f = 1 + 2 * 3\n  infixl 6 +\n  infixl 7 *\n  (+) x y = x\n  (*) x y = x\n");
        let (f, args) = app(eq_body(&p.module, "f"));
        assert_eq!(var(f), "+");
        assert_eq!(int(&args[0]), 1);
        let (g, gargs) = app(&args[1]);
        assert_eq!(var(g), "*");
        assert_eq!(int(&gargs[0]), 2);
        assert_eq!(int(&gargs[1]), 3);
    }

    #[test]
    fn left_associativity() {
        let p = ok("module T where\n  infixl 6 -\n  f = 1 - 2 - 3\n  (-) x y = x\n");
        let (f, args) = app(eq_body(&p.module, "f"));
        assert_eq!(var(f), "-");
        assert_eq!(int(&args[1]), 3);
        let (g, gargs) = app(&args[0]);
        assert_eq!(var(g), "-");
        assert_eq!(int(&gargs[0]), 1);
        assert_eq!(int(&gargs[1]), 2);
    }

    #[test]
    fn right_associativity() {
        let p = ok("module T where\n  infixr 6 ^\n  f = 1 ^ 2 ^ 3\n  (^) x y = x\n");
        let (f, args) = app(eq_body(&p.module, "f"));
        assert_eq!(var(f), "^");
        assert_eq!(int(&args[0]), 1);
        let (g, gargs) = app(&args[1]);
        assert_eq!(var(g), "^");
        assert_eq!(int(&gargs[0]), 2);
        assert_eq!(int(&gargs[1]), 3);
    }

    #[test]
    fn non_associative_chain_is_rejected() {
        let e = err("module T where\n  infix 4 ==\n  f = 1 == 2 == 3\n  (==) x y = x\n");
        assert!(e.contains("cannot be chained"), "{e}");
    }

    #[test]
    fn mixed_associativity_at_equal_precedence_is_rejected() {
        let e = err("module T where\n  infixl 6 +\n  infixr 6 ^\n  f = 1 + 2 ^ 3\n  (+) x y = x\n  (^) x y = x\n");
        assert!(e.contains("incompatible associativity"), "{e}");
    }

    #[test]
    fn undeclared_operator_is_rejected() {
        let e = err("module T where\n  f = 1 + 2\n");
        assert!(e.contains("no default for an undeclared operator"), "{e}");
    }

    #[test]
    fn dollar_is_right_associative_application() {
        let p = ok("module T where\n  f = g $ h $ x\n");
        let (f, args) = app(eq_body(&p.module, "f"));
        assert_eq!(var(f), "g");
        let (g, gargs) = app(&args[0]);
        assert_eq!(var(g), "h");
        assert_eq!(var(&gargs[0]), "x");
    }

    #[test]
    fn dollar_is_looser_than_infix_operators() {
        let p = ok("module T where\n  infixl 6 +\n  f = p + q $ x\n  (+) a b = a\n");
        let (f, args) = app(eq_body(&p.module, "f"));
        // `f $ x` is App(f, [x]), so the head is `p + q`.
        let (g, gargs) = app(f);
        assert_eq!(var(g), "+");
        assert_eq!(var(&gargs[0]), "p");
        assert_eq!(var(&gargs[1]), "q");
        assert_eq!(var(&args[0]), "x");
    }

    #[test]
    fn dollar_takes_a_full_term_on_the_right() {
        let p = ok("module T where\n  f = g $ \\x -> x\n");
        let (f, args) = app(eq_body(&p.module, "f"));
        assert_eq!(var(f), "g");
        assert!(matches!(&args[0], Term::Lam(pats, _, _) if pats.len() == 1));
    }

    #[test]
    fn lambda_let_if_case_and_ascription_terms() {
        let p = ok(
            "module T where\n\
             \x20 f = \\x y -> x\n\
             \x20 g = let x = 1 in x\n\
             \x20 h = if c then 1 else 2\n\
             \x20 k = case v of\n\
             \x20   A -> 1\n\
             \x20   B | guard v -> 2\n\
             \x20   _ -> 3\n\
             \x20 m = e :: Int\n",
        );
        let m = &p.module;
        match eq_body(m, "f") {
            Term::Lam(pats, body, _) => {
                assert_eq!(pats.len(), 2);
                assert!(matches!(body.as_ref(), Term::Var(_)));
            }
            other => panic!("expected a lambda, got {other:?}"),
        }
        match eq_body(m, "g") {
            Term::Let(decls, body, _) => {
                assert_eq!(decls.len(), 1);
                assert!(matches!(
                    &decls[0],
                    LocalDecl::Eq { name, pats, .. }
                        if name.text == "x" && pats.is_empty()
                ));
                assert!(matches!(body.as_ref(), Term::Var(_)));
            }
            other => panic!("expected a let, got {other:?}"),
        }
        assert!(matches!(eq_body(m, "h"), Term::If { .. }));
        match eq_body(m, "k") {
            Term::Case(scrut, alts, _) => {
                assert!(matches!(scrut.as_ref(), Term::Var(_)));
                assert_eq!(alts.len(), 3);
                assert!(alts[0].guard.is_none());
                assert!(alts[1].guard.is_some());
                assert!(matches!(alts[2].pat, Pat::Wild(_)));
            }
            other => panic!("expected a case, got {other:?}"),
        }
        match eq_body(m, "m") {
            Term::Ann(e, ty, _) => {
                assert!(matches!(e.as_ref(), Term::Var(_)));
                assert!(matches!(ty.as_ref(), Type::Con(_, _)));
            }
            other => panic!("expected an annotation, got {other:?}"),
        }
    }

    #[test]
    fn memo_bindings_parse_and_tilde_stays_reserved_elsewhere() {
        // `~ name = term` in a `where` block lands in the equation's locals.
        let p = ok("module T where\n  f x = y\n    where ~y = x\n");
        let locals = p
            .module
            .decls
            .iter()
            .find_map(|d| match d {
                Decl::Equation { eq, .. } if eq.name.text == "f" => Some(eq.locals.clone()),
                _ => None,
            })
            .expect("equation f");
        assert!(
            matches!(locals.as_slice(), [LocalDecl::Lazy { .. }]),
            "expected one memo binding, got {locals:?}"
        );
        // `~` in an argument pattern stays rejected.
        assert!(err("module T where\n  f ~x = x\n").contains("irrefutable"));
        // `~` in term position stays rejected.
        assert!(err("module T where\n  main :: Int\n  main = ~x\n").contains("memo"));
    }

    #[test]
    fn effect_rows_and_thunk_lazy_types_parse() {
        let p = ok(
            "module T where\n\
             \x20 f :: forall a e r. Lazy {e} r a ->{Eval r | e} a\n\
             \x20 f x = demand x\n",
        );
        match &p.module.decls[0] {
            Decl::ValueSig { ty, .. } => match ty {
                Type::Forall(_, body, _) => {
                    let fun: &Type = body;
                    match fun {
                        Type::Fun { eff, .. } => {
                            let eff = eff.as_ref().expect("effect row present");
                            assert_eq!(eff.labels.len(), 1);
                            assert_eq!(eff.labels[0].0.parts(), vec!["Eval"]);
                            assert_eq!(eff.labels[0].1.len(), 1);
                            assert!(eff.tail.is_some());
                        }
                        other => panic!("expected an arrow, got {other:?}"),
                    }
                }
                other => panic!("expected a forall, got {other:?}"),
            },
            other => panic!("expected a signature, got {other:?}"),
        }
    }

    #[test]
    fn local_blocks_hold_sigs_equations_and_pattern_bindings() {
        let p = ok(
            "module T where\n\
             \x20 f x = y\n\
             \x20   where\n\
             \x20     y = g x\n\
             \x20     Just z = x\n\
             \x20     w :: Int\n\
             \x20     w = 1\n",
        );
        let eqs: Vec<&Equation> = p
            .module
            .decls
            .iter()
            .filter_map(|d| match d {
                Decl::Equation { eq, .. } => Some(eq.as_ref()),
                _ => None,
            })
            .collect();
        assert_eq!(eqs.len(), 1);
        let eq = eqs[0];
        assert_eq!(eq.name.text, "f");
        assert_eq!(eq.pats.len(), 1);
        assert_eq!(eq.locals.len(), 4);
        assert!(matches!(&eq.locals[0], LocalDecl::Eq { name, .. } if name.text == "y"));
        assert!(matches!(
            &eq.locals[1],
            LocalDecl::Bind { pat: Pat::Con(p, args, _), .. }
                if p.parts() == vec!["Just"] && args.len() == 1
        ));
        assert!(matches!(&eq.locals[2], LocalDecl::Sig { name, .. } if name.text == "w"));
    }

    #[test]
    fn forall_arrow_using_and_dependent_types() {
        let p = ok(
            "module T where\n\
             \x20 sigA :: forall a (b :: Type) {c}. a -> b -> c\n\
             \x20 sigB :: (x :: Int) -> Int\n\
             \x20 sigC :: Int %1 ->{IO | e} Int\n\
             \x20 sigD :: using (d :: Show a) => a -> Int\n\
             \x20 sigE :: Sigma (n :: Nat). Vec n a\n",
        );
        let m = &p.module;
        match sig_ty(m, "sigA") {
            Type::Forall(binders, body, _) => {
                assert_eq!(binders.len(), 3);
                assert!(binders[0].ann.is_none() && !binders[0].implicit);
                assert!(binders[1].ann.is_some());
                assert!(binders[2].implicit);
                assert!(matches!(body.as_ref(), Type::Fun { .. }));
            }
            other => panic!("expected a forall, got {other:?}"),
        }
        match sig_ty(m, "sigB") {
            Type::DepFun(name, ann, _, _, res, _) => {
                assert_eq!(name.text, "x");
                assert!(matches!(ann.as_ref(), Type::Con(_, _)));
                assert!(matches!(res.as_ref(), Type::Con(_, _)));
            }
            other => panic!("expected a dependent function, got {other:?}"),
        }
        match sig_ty(m, "sigC") {
            Type::Fun { mult, eff, .. } => {
                assert_eq!(mult.as_ref().unwrap().text, "%1");
                let eff = eff.as_ref().expect("effect row");
                assert_eq!(eff.labels[0].0.parts(), vec!["IO"]);
                assert_eq!(eff.tail.as_ref().unwrap().text, "e");
            }
            other => panic!("expected a function type, got {other:?}"),
        }
        match sig_ty(m, "sigD") {
            Type::Using(cs, body, _) => {
                assert_eq!(cs.len(), 1);
                match &cs[0] {
                    Oblig::Class(c) => {
                        assert_eq!(c.name.text, "d");
                        assert_eq!(c.class.parts(), vec!["Show"]);
                        assert_eq!(c.args.len(), 1);
                    }
                    other => panic!("expected a class constraint, got {other:?}"),
                }
                assert!(matches!(body.as_ref(), Type::Fun { .. }));
            }
            other => panic!("expected a using type, got {other:?}"),
        }
        match sig_ty(m, "sigE") {
            Type::Sigma(name, ann, body, _) => {
                assert_eq!(name.text, "n");
                assert!(matches!(ann.as_ref(), Type::Con(_, _)));
                assert!(matches!(body.as_ref(), Type::App(_, _, _)));
            }
            other => panic!("expected a Sigma type, got {other:?}"),
        }
    }

    #[test]
    fn application_spine_and_operator_values() {
        let p = ok("module T where\n  f = g x y\n  h = (+)\n");
        let (f, args) = app(eq_body(&p.module, "f"));
        assert_eq!(var(f), "g");
        assert_eq!(args.len(), 2);
        assert_eq!(var(eq_body(&p.module, "h")), "+");
    }

    #[test]
    fn not_supported_declarations_are_named() {
        let e = err("module T where\n  effect E (r :: Row) where\n    op :: Int\n");
        assert!(e.contains("effect parameters must have kind `Region` or `Type`"), "{e}");
        let e = err("module T where\n  type T = Int\n");
        assert!(e.contains("a `type` declaration is a refinement"), "{e}");
        let e = err("module T where\n  upgrade A to B where\n    x = 1\n");
        assert!(e.contains("`x` is not an upgrade component"), "{e}");
        let e = err("module T where\n  quoteDecls where\n    x :: Int\n    x = 1\n");
        assert!(e.contains("`quoteDecls where ...` is an expression"), "{e}");
    }

    #[test]
    fn upgrade_declarations_parse_their_components() {
        let p = ok("module T where\n  upgrade A to B where\n    migrate = f\n");
        match &p.module.decls[0] {
            Decl::Upgrade(u) => {
                assert_eq!(u.old.segments[0].text, "A");
                assert_eq!(u.new.segments[0].text, "B");
                assert!(u.migrate.is_some(), "the migrate component parses");
                assert!(u.related.is_none());
            }
            other => panic!("expected an upgrade declaration, got {other:?}"),
        }
        // The migration-free record-view form parses too.
        let p = ok("module T where\n  upgrade A to B where\n    related = r\n");
        match &p.module.decls[0] {
            Decl::Upgrade(u) => {
                assert!(u.migrate.is_none());
                assert!(u.related.is_some());
            }
            other => panic!("expected an upgrade declaration, got {other:?}"),
        }
    }

    #[test]
    fn codata_declarations_parse_observations() {
        let p = ok(
            "module T where\n  codata Stream (a :: Type) where\n    head :: a\n    tail :: Later (Stream a)\n",
        );
        match &p.module.decls[0] {
            Decl::Codata(r) => {
                assert_eq!(r.name.text, "Stream");
                let names: Vec<&str> = r.fields.iter().map(|f| f.name.text.as_str()).collect();
                assert_eq!(names, vec!["head", "tail"]);
                assert!(r.fields.iter().all(|f| !f.erased));
            }
            other => panic!("expected a codata declaration, got {other:?}"),
        }
        let e = err("module T where\n  codata C where\n    erased x :: Int\n");
        assert!(e.contains("an observation is runtime code"), "{e}");
    }

    #[test]
    fn record_declarations_parse_and_erased_fields_parse() {
        let p = ok("module T where\n  record R where\n    x :: Int\n    y :: Bool\n");
        match &p.module.decls[0] {
            Decl::Record(r) => {
                assert_eq!(r.name.text, "R");
                let names: Vec<&str> = r.fields.iter().map(|f| f.name.text.as_str()).collect();
                assert_eq!(names, vec!["x", "y"]);
                assert!(r.fields.iter().all(|f| !f.erased));
            }
            other => panic!("expected a record, got {other:?}"),
        }
        let p = ok("module T where\n  record R where\n    x :: Int\n    erased bound :: x < 3\n");
        match &p.module.decls[0] {
            Decl::Record(r) => {
                let erased: Vec<bool> = r.fields.iter().map(|f| f.erased).collect();
                assert_eq!(erased, vec![false, true]);
            }
            other => panic!("expected a record, got {other:?}"),
        }
    }

    #[test]
    fn not_supported_terms_are_named() {
        // Float literals now parse as `Term::Float`.
        let p = ok("module T where\n  f = 1.5\n");
        match eq_body(&p.module, "f") {
            Term::Float(v, _) => assert_eq!(v, "1.5"),
            other => panic!("expected a float literal, got {other:?}"),
        }
        // A macro invocation needs a balanced token tree. A spaced `!` is
        // the bang operator, so nothing is absorbed into the name.
        let e = err("module T where\n  f = m ! x\n");
        assert!(e.contains("needs a balanced token tree"), "{e}");
        // Tight, the `!` continues the name (D422): this applies the value
        // `m!` to `x`, it is not a macro invocation.
        let p = ok("module T where\n  f = m! x\n");
        match eq_body(&p.module, "f") {
            Term::App(head, args, _) => {
                let Term::Var(path) = &**head else { panic!("expected a variable head") };
                assert_eq!(path.name.text, "m!");
                assert_eq!(args.len(), 1);
            }
            other => panic!("expected an application, got {other:?}"),
        }
    }

    #[test]
    fn staging_forms_parse() {
        // Quotations, splices, `quoteDecls`, macro calls, `generate do`,
        // `import stage`, `stage`/`macro` modifiers, and attributes all
        // parse (staging, P9).
        let p = ok(
            "module T where\n\
             \x20 import stage Lib\n\
             \x20 stage addOne :: Code Nat -> Code Nat\n\
             \x20 stage addOne c = [| let x = $(c) in x |]\n\
             \x20 macro decorate attributes (codec) :: Syntax -> Declarations\n\
             \x20 macro decorate x = quoteDecls where\n\
             \x20   #[codec]\n\
             \x20   generated :: Int\n\
             \x20   generated = $(x)\n\
             \x20 generate do\n\
             \x20   emit (decorate!(41))\n\
             \x20 main :: Int\n\
             \x20 main = decorate!(1 + 1)\n",
        );
        let m = &p.module;
        assert!(m.imports.iter().any(|i| i.stage), "expected a stage import");
        let add_one = eq_body(m, "addOne");
        match add_one {
            Term::Quote { body, .. } => match &**body {
                Term::Let(_, inner, _) => {
                    assert!(matches!(**inner, Term::Var(_)), "got {inner:?}");
                }
                other => panic!("expected a let in the quote, got {other:?}"),
            },
            other => panic!("expected a quotation, got {other:?}"),
        }
        let decorate = eq_body(m, "decorate");
        match decorate {
            Term::QuoteDecls { decls, .. } => {
                assert_eq!(decls.len(), 2);
                assert!(matches!(decls[0], Decl::Attributed { .. }));
            }
            other => panic!("expected quoteDecls, got {other:?}"),
        }
        assert!(
            m.decls.iter().any(|d| matches!(d, Decl::Generate { .. })),
            "expected a generate block"
        );
        match eq_body(m, "main") {
            Term::MacroCall { path, args, .. } => {
                assert_eq!(path.name.text, "decorate");
                assert_eq!(args.arg_groups().len(), 1);
            }
            other => panic!("expected a macro call, got {other:?}"),
        }
    }

    #[test]
    fn effects_handlers_do_and_capabilities_parse() {
        let p = ok(
            "module T where\n  effect Poke where\n    poke :: Unit ->{Poke} Int\n\n  run :: forall r. using (io :: Io r) => Unit ->{Poke, IO r} Int\n  run u = with (io = newIO ()) in handle poke () with (handler Poke where\n    return x -> x\n    poke t resume k -> k 1)\n\n  call :: forall r. using (io :: Io r) => Unit ->{IO r} Unit\n  call u = run @{io = io} u2\n    where u2 = ()\n\n  seq :: Int -> Int\n  seq n = do\n    x <- n\n    pure x\n",
        );
        let m = &p.module;
        assert!(
            m.decls.iter().any(|d| matches!(d, Decl::Effect(_))),
            "expected an effect declaration"
        );
        let run = eq_body(m, "run");
        assert!(matches!(run, Term::With { .. }), "expected a with supply, got {run:?}");
        let call = eq_body(m, "call");
        assert!(
            matches!(call, Term::App(f, _, _) if matches!(**f, Term::CapApply { .. })),
            "expected capability supplies, got {call:?}"
        );
        match eq_body(m, "seq") {
            Term::Do(stmts, _) => {
                assert_eq!(stmts.len(), 2);
                assert!(matches!(stmts[0], DoStmt::Bind { .. }));
                assert!(matches!(stmts[1], DoStmt::Expr { .. }));
            }
            other => panic!("expected a do block, got {other:?}"),
        }
    }

    #[test]
    fn tuples_lists_projection_and_record_construction_parse() {
        let p = ok("module T where\n  f = (1, 2, 3)\n  g = [1, 2]\n  h = []\n  i = x.y\n  j = R { a = 1, b = 2 }\n  k = R {}\n");
        match eq_body(&p.module, "f") {
            Term::Tuple(items, _) => assert_eq!(items.len(), 3),
            other => panic!("expected a tuple, got {other:?}"),
        }
        match eq_body(&p.module, "g") {
            Term::List(items, _) => assert_eq!(items.len(), 2),
            other => panic!("expected a list, got {other:?}"),
        }
        match eq_body(&p.module, "h") {
            Term::List(items, _) => assert!(items.is_empty()),
            other => panic!("expected a list, got {other:?}"),
        }
        match eq_body(&p.module, "i") {
            Term::Proj(t, f, _) => {
                assert_eq!(f.text, "y");
                assert!(matches!(**t, Term::Var(_)));
            }
            other => panic!("expected a projection, got {other:?}"),
        }
        match eq_body(&p.module, "j") {
            Term::Record(path, fields, _) => {
                assert_eq!(path.parts(), vec!["R"]);
                let names: Vec<&str> = fields.iter().map(|(n, _)| n.text.as_str()).collect();
                assert_eq!(names, vec!["a", "b"]);
            }
            other => panic!("expected record construction, got {other:?}"),
        }
        match eq_body(&p.module, "k") {
            Term::Record(_, fields, _) => assert!(fields.is_empty()),
            other => panic!("expected record construction, got {other:?}"),
        }
    }

    #[test]
    fn tuple_types_parse() {
        let p = ok("module T where\n  f :: (Int, Bool, Int)\n  f = (1, True, 3)\n");
        match sig_ty(&p.module, "f") {
            Type::Tuple(items, _) => {
                assert_eq!(items.len(), 3);
                assert!(matches!(items[1], Type::Con(_, _)));
            }
            other => panic!("expected a tuple type, got {other:?}"),
        }
    }

    #[test]
    fn not_supported_patterns_and_module_forms() {
        let e = err("module T :: Sig where\n  f = 1\n");
        assert!(e.contains("module signatures are not supported"), "{e}");
        let e = err("module T where\n  module U where\n    f = 1\n");
        assert!(e.contains("nested module declarations"), "{e}");
        let e = err("module T where\n  import M (d as e) as N\n  f = 1\n");
        assert!(
            e.contains("a member selection and a module alias cannot combine"),
            "{e}"
        );
        let e = err("module T where\n  import M (3)\n  f = 1\n");
        assert!(e.contains("expected a member name"), "{e}");
    }

    #[test]
    fn import_renaming_and_exports_parse() {
        // `import X (a as b, c)` selects and renames members (surface
        // grammar local amendments section 11).
        let p = ok("module T where\n  import M (d as e, f)\n  f = 1\n");
        let imp = match &p.module.decls[0] {
            Decl::Import(i) => i.clone(),
            other => panic!("expected an import, got {other:?}"),
        };
        assert_eq!(imp.members.len(), 2);
        assert_eq!(imp.members[0].name.text, "d");
        assert_eq!(
            imp.members[0].as_name.as_ref().map(|a| a.text.as_str()),
            Some("e")
        );
        assert_eq!(imp.members[1].name.text, "f");
        assert!(imp.members[1].as_name.is_none());
        // `import X as Y` renames the module alias.
        let p = ok("module T where\n  import M as N\n  f = 1\n");
        let imp = match &p.module.decls[0] {
            Decl::Import(i) => i.clone(),
            other => panic!("expected an import, got {other:?}"),
        };
        assert_eq!(imp.alias.as_ref().map(|a| a.text.as_str()), Some("N"));
        assert!(imp.members.is_empty());
        // `export name, ...`, `export A.b`, `export module A`.
        let p = ok("module T where\n  import M as N\n  export module N, helper, N.thing\n  f = 1\n");
        let items = match &p.module.decls[1] {
            Decl::Export(e) => e.items.clone(),
            other => panic!("expected an export, got {other:?}"),
        };
        assert_eq!(items.len(), 3);
        assert!(matches!(&items[0], ExportItem::Module(n) if n.text == "N"));
        assert!(matches!(&items[1], ExportItem::Name(n) if n.text == "helper"));
        assert!(matches!(&items[2], ExportItem::Member(p) if p.parts() == ["N", "thing"]));
        // `import data "config.json" as config`.
        let p = ok("module T where\n  import data \"config.json\" as config\n  f = 1\n");
        match &p.module.decls[0] {
            Decl::ImportData(d) => {
                assert_eq!(d.file, "config.json");
                assert_eq!(d.name.text, "config");
            }
            other => panic!("expected a data import, got {other:?}"),
        }
    }

    #[test]
    fn module_parameters_and_instantiations_parse() {
        // `module M (x :: T, sig :: S) where` (module parameters as module
        // arguments) and `import M (args) as N` (instantiation).
        let p = ok("module T (Seq :: ResultSequencing ConfigError, k :: Int) where\n  f = 1\n");
        let names: Vec<&str> = p.module.params.iter().map(|x| x.name.text.as_str()).collect();
        assert_eq!(names, vec!["Seq", "k"]);
        let p = ok("module T where\n  import M (StepUp, 3) as N\n  f = 1\n");
        let imp = match &p.module.decls[0] {
            Decl::Import(i) => i.clone(),
            other => panic!("expected an import, got {other:?}"),
        };
        assert_eq!(imp.path.parts(), vec!["M"]);
        assert_eq!(imp.alias.as_ref().map(|a| a.text.as_str()), Some("N"));
        assert_eq!(imp.args.len(), 2);
    }

    #[test]
    fn tuple_list_and_record_patterns_parse() {
        let p = ok(
            "module T where\n  f = case x of\n    (a, b) -> 1\n    [p, q] -> 2\n    [] -> 3\n    C { a = p, b = q } -> 4\n",
        );
        let alts = match eq_body(&p.module, "f") {
            Term::Case(_, alts, _) => alts.clone(),
            other => panic!("expected a case, got {other:?}"),
        };
        assert!(matches!(&alts[0].pat, Pat::Tuple(ps, _) if ps.len() == 2));
        assert!(matches!(&alts[1].pat, Pat::List(ps, _) if ps.len() == 2));
        assert!(matches!(&alts[2].pat, Pat::List(ps, _) if ps.is_empty()));
        match &alts[3].pat {
            Pat::Record(path, fields, _) => {
                assert_eq!(path.parts(), vec!["C"]);
                let names: Vec<&str> = fields.iter().map(|(n, _)| n.text.as_str()).collect();
                assert_eq!(names, vec!["a", "b"]);
            }
            other => panic!("expected a record pattern, got {other:?}"),
        }
    }

    #[test]
    fn parses_the_prelude() {
        let family = crate::driver::parse_prelude(&[]).expect("parse family");
        let m = family.modules.iter().find(|m| m.name.text == "Prelude").unwrap();
        let exports = m.decls.iter().filter(|d| matches!(d, Decl::Export(_))).count();
        assert!(exports >= 20, "expected the curated export surface, got {exports}");
        let base = family.base.clone();
        let mut datas: Vec<String> = Vec::new();
        let mut foreigns = 0;
        let mut insts: Vec<InstDecl> = Vec::new();
        for m in family.modules {
            for d in m.decls {
                match d {
                    Decl::Data(x) => datas.push(x.name.text),
                    Decl::Foreign(_) => foreigns += 1,
                    Decl::Instance(x) => insts.push(x),
                    _ => {}
                }
            }
        }
        // The prelude grows with the language; pin the essentials only.
        for required in ["Option", "List", "Ordering"] {
            assert!(
                datas.iter().any(|d| d == required),
                "missing data {required} in {datas:?}"
            );
        }
        assert!(foreigns >= 17, "expected the primitive surface, got {foreigns}");
        assert!(insts.len() >= 7, "expected the class instances, got {}", insts.len());
        assert!(insts.iter().any(|i| i.implicit));
        assert!(
            insts.iter().all(|i| {
                i.implicit
                    || i.name.text.starts_with("Wrapping")
                    || i.name.text.starts_with("Saturating")
            }),
            "unexpected non-implicit prelude instance(s)"
        );
        assert!(
            insts.iter().any(|i| !i.methods.is_empty() && i.methods[0].name.text == "=="),
            "expected an Eq instance"
        );
        // The operator table (surface grammar local amendments section
        // 6): Rust's relative precedences in the 0..=9 band.
        assert_eq!(base.get("+"), Some((Assoc::Left, 8)));
        assert_eq!(base.get("*"), Some((Assoc::Left, 9)));
        assert_eq!(base.get("=="), Some((Assoc::None, 3)));
        assert_eq!(base.get("&&"), Some((Assoc::Right, 2)));
    }

    #[test]
    fn fixity_table_conflicts_and_distinct_local_bindings() {
        let mut own = FixityTable::new();
        own.insert("+", Assoc::Left, 6).unwrap();
        own.insert("+", Assoc::Left, 6).unwrap();
        assert!(own.insert("+", Assoc::Right, 7).is_err());
        assert!(own.insert("%", Assoc::Left, 10).is_err());

        let mut imported = FixityTable::new();
        imported.insert("+", Assoc::Right, 9).unwrap();
        let merged = imported.merge(&own);
        assert_eq!(merged.get("+"), Some((Assoc::Left, 6)));
    }

    #[test]
    fn imported_fixities_cannot_be_redeclared() {
        let mut imported = FixityTable::new();
        imported.insert("+", Assoc::Right, 9).unwrap();
        for declaration in ["infixl 6 +", "infixr 9 +"] {
            let source = format!("module T where\n  {declaration}\n  f = 1 + 2 + 3\n");
            let toks = crate::layout::layout(crate::lexer::lex(&source).unwrap()).unwrap();
            let error = parse_module(&toks, &imported).unwrap_err();
            assert!(error.message.contains("only the module declaring operator"), "{error}");
        }
    }

    fn module_program(source: &str, base: &FixityTable) -> Result<ParsedModules> {
        let tokens = crate::layout::layout(crate::lexer::lex(source)?)?;
        let mut external = std::collections::HashMap::new();
        external.insert("Prelude".to_string(), base.clone());
        parse_modules(&tokens, base, &external)
    }

    #[test]
    fn operator_fixities_follow_selected_renamed_reexports() {
        let parsed = module_program(
            "module Owner where\n  infixr 6 <+>\n  (<+>) a b = b\n\
             module Facade where\n  import Owner ((<+>) as (<*>))\n  export (<*>)\n\
             module Main where\n  import Facade\n  f = 1 <*> 2 <*> 3\n",
            &FixityTable::new(),
        ).unwrap();
        let main = parsed.modules.iter().find(|m| m.name.text == "Main").unwrap();
        let (op, args) = app(eq_body(main, "f"));
        assert_eq!(var(op), "<*>");
        assert_eq!(int(&args[0]), 1);
        let (_, right) = app(&args[1]);
        assert_eq!(int(&right[0]), 2);
        assert_eq!(int(&right[1]), 3);
        assert_eq!(parsed.exported_fixities["Facade"].get("<*>"), Some((Assoc::Right, 6)));
        assert_eq!(parsed.exported_fixities["Facade"].get("<+>"), None);
    }

    #[test]
    fn private_fixity_context_is_not_implicitly_reexported() {
        let source = "module Owner where\n  infixr 6 <+>\n  (<+>) a b = b\n\
                      module Private where\n  import Owner\n  value = 1 <+> 2\n\
                      module Main where\n  import Private\n  f = 1 <+> 2\n";
        assert!(module_program(source, &FixityTable::new()).is_err());
    }

    #[test]
    fn new_operator_without_fixity_is_prefix_only_despite_inherited_spelling() {
        let mut base = FixityTable::new();
        base.insert("+", Assoc::Left, 8).unwrap();
        let prefix = "module Local where\n  (+) a b = a\n  f = (+) 1 2\n";
        module_program(prefix, &base).unwrap();
        let infix = "module Local where\n  (+) a b = a\n  f = 1 + 2\n";
        assert!(module_program(infix, &base).is_err());
        let imported_prefix = "module Owner where\n  (+) a b = a\nmodule Main where\n  import Owner\n  f = (+) 1 2\n";
        let parsed = module_program(imported_prefix, &base).unwrap();
        assert_eq!(parsed.fixities["Main"].get("+"), None);
        let imported_infix = "module Owner where\n  (+) a b = a\nmodule Main where\n  import Owner\n  f = 1 + 2\n";
        assert!(module_program(imported_infix, &base).is_err());
    }

    #[test]
    fn implicit_prelude_operator_reexport_carries_its_fixity() {
        let mut base = FixityTable::new();
        base.insert("+", Assoc::Left, 8).unwrap();
        let parsed = module_program(
            "module Facade where\n  export (+)\n\
             module Main where\n  import Facade\n  f = 1 + 2 + 3\n", &base,
        ).unwrap();
        assert_eq!(parsed.exported_fixities["Facade"].get("+"), Some((Assoc::Left, 8)));
    }
}


// -------------------------------------------- WIT: component interface grammar

/// Parse a WIT package (WebAssembly and WASI specification sections 3
/// and 4): the `package` header with its `interface` and `world` items.
/// The grammar is the WIT reference's interface subset: type definitions
/// (`type`, `enum`, `record`, `variant`, `flags`, `union`, `resource`),
/// `func` declarations and `world` import/export lists. `use` and
/// `include` are rejected with a diagnostic until a slice needs them.
pub fn parse_wit(src: &str) -> Result<WitPackage> {
    let toks = lex_wit(src)?;
    let mut p = WitParser { toks, pos: 0, src };
    p.package()
}

/// One WIT token with its source position.
#[derive(Clone, Debug, PartialEq, Eq)]
struct WitTok {
    kind: WitTokKind,
    line: u32,
    col: u32,
    /// Byte offsets into the source, for raw slices (version strings).
    start: usize,
    end: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum WitTokKind {
    /// `[A-Za-z0-9_-]+`, including WIT keywords and kebab-case names.
    Ident(String),
    /// A run of decimal digits.
    Num(String),
    At,
    Colon,
    Eq,
    Semi,
    Comma,
    Dot,
    LBrace,
    RBrace,
    LParen,
    RParen,
    Lt,
    Gt,
    Arrow,
}

/// The WIT scanner: ASCII identifiers (kebab-case allowed), the single
/// reserved punctuation of the grammar, and `//` line comments.
fn lex_wit(src: &str) -> Result<Vec<WitTok>> {
    let b = src.as_bytes();
    let mut out = Vec::new();
    let (mut i, mut line, mut col) = (0usize, 1u32, 1u32);
    while i < b.len() {
        let start = i;
        let (sl, sc) = (line, col);
        let c = b[i];
        let kind = match c {
            b' ' | b'\t' | b'\r' => {
                i += 1;
                col += 1;
                continue;
            }
            b'\n' => {
                i += 1;
                line += 1;
                col = 1;
                continue;
            }
            b'/' if i + 1 < b.len() && b[i + 1] == b'/' => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            b'@' => {
                i += 1;
                col += 1;
                WitTokKind::At
            }
            b'=' => {
                i += 1;
                col += 1;
                WitTokKind::Eq
            }
            b':' => {
                i += 1;
                col += 1;
                WitTokKind::Colon
            }
            b';' => {
                i += 1;
                col += 1;
                WitTokKind::Semi
            }
            b',' => {
                i += 1;
                col += 1;
                WitTokKind::Comma
            }
            b'.' => {
                i += 1;
                col += 1;
                WitTokKind::Dot
            }
            b'{' => {
                i += 1;
                col += 1;
                WitTokKind::LBrace
            }
            b'}' => {
                i += 1;
                col += 1;
                WitTokKind::RBrace
            }
            b'(' => {
                i += 1;
                col += 1;
                WitTokKind::LParen
            }
            b')' => {
                i += 1;
                col += 1;
                WitTokKind::RParen
            }
            b'<' => {
                i += 1;
                col += 1;
                WitTokKind::Lt
            }
            b'>' => {
                i += 1;
                col += 1;
                WitTokKind::Gt
            }
            b'-' if i + 1 < b.len() && b[i + 1] == b'>' => {
                i += 2;
                col += 2;
                WitTokKind::Arrow
            }
            b'0'..=b'9' => {
                while i < b.len() && b[i].is_ascii_digit() {
                    i += 1;
                    col += 1;
                }
                WitTokKind::Num(src[start..i].to_string())
            }
            b'a'..=b'z' | b'A'..=b'Z' | b'_' | b'0'..=b'9' => {
                while i < b.len()
                    && (b[i].is_ascii_alphanumeric() || b[i] == b'_' || b[i] == b'-')
                {
                    i += 1;
                    col += 1;
                }
                WitTokKind::Ident(src[start..i].to_string())
            }
            _ => {
                return Err(Error::at(
                    Span::new(sl, sc),
                    format!(
                        "WIT: unexpected character {:?}",
                        src[i..].chars().next().unwrap_or('?')
                    ),
                ))
            }
        };
        out.push(WitTok { kind, line: sl, col: sc, start, end: i });
    }
    Ok(out)
}

struct WitParser<'a> {
    toks: Vec<WitTok>,
    pos: usize,
    src: &'a str,
}

impl<'a> WitParser<'a> {
    fn peek(&self) -> Option<&WitTok> {
        self.toks.get(self.pos)
    }

    fn span(&self) -> Span {
        match self.peek() {
            Some(t) => Span::new(t.line, t.col),
            None => self
                .toks
                .last()
                .map(|t| Span::new(t.line, t.col + (t.end - t.start) as u32))
                .unwrap_or(Span::new(1, 1)),
        }
    }

    fn err<T>(&self, msg: impl Into<String>) -> Result<T> {
        Err(Error::at(self.span(), msg))
    }

    fn bump(&mut self) -> Option<WitTok> {
        let t = self.toks.get(self.pos).cloned();
        if t.is_some() {
            self.pos += 1;
        }
        t
    }

    fn at_ident(&self, kw: &str) -> bool {
        matches!(self.peek(), Some(t) if t.kind == WitTokKind::Ident(kw.to_string()))
    }

    fn eat_ident(&mut self, kw: &str) -> bool {
        if self.at_ident(kw) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn expect_ident(&mut self, kw: &str) -> Result<()> {
        if self.eat_ident(kw) {
            Ok(())
        } else {
            self.err(format!("WIT: expected `{kw}`, found {}", self.describe()))
        }
    }

    fn at_punct(&self, k: &WitTokKind) -> bool {
        matches!(self.peek(), Some(t) if &t.kind == k)
    }

    fn eat_punct(&mut self, k: &WitTokKind) -> bool {
        if self.at_punct(k) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn expect_punct(&mut self, k: &WitTokKind) -> Result<()> {
        if self.eat_punct(k) {
            Ok(())
        } else {
            self.err(format!("WIT: expected `{}`, found {}", punct_spelling(k), self.describe()))
        }
    }

    fn describe(&self) -> String {
        match self.peek() {
            None => "end of input".to_string(),
            Some(t) => match &t.kind {
                WitTokKind::Ident(s) => format!("`{s}`"),
                WitTokKind::Num(s) => format!("number `{s}`"),
                k => format!("`{}`", punct_spelling(k)),
            },
        }
    }

    /// A kebab-case or snake_case name: any identifier, including `_`.
    fn name(&mut self, what: &str) -> Result<(String, Span)> {
        let span = self.span();
        match self.bump() {
            Some(WitTok { kind: WitTokKind::Ident(n), .. }) => Ok((n, span)),
            _ => self.err(format!("WIT: expected a {what} name")),
        }
    }

    /// `ns:name` with the `@version` suffix when present.
    fn package(&mut self) -> Result<WitPackage> {
        let span = self.span();
        self.expect_ident("package")?;
        let (ns, _) = self.name("package namespace")?;
        self.expect_punct(&WitTokKind::Colon)?;
        let (name, _) = self.name("package")?;
        let version = if self.eat_punct(&WitTokKind::At) {
            let t = self.span();
            let start = match self.peek() {
                Some(t) => t.start,
                None => return Err(Error::at(t, "WIT: expected a version after `@`")),
            };
            // The version runs to the `;`: digits, dots and a possible
            // pre-release suffix.
            let mut end = start;
            loop {
                let t = match self.peek() {
                    Some(t) => t.clone(),
                    None => break,
                };
                match &t.kind {
                    WitTokKind::Semi => break,
                    WitTokKind::Num(_) | WitTokKind::Dot | WitTokKind::At => {
                        end = t.end;
                        self.pos += 1;
                    }
                    WitTokKind::Ident(_)
                        if t.start == end || self.src[end..t.start].ends_with('-') =>
                    {
                        end = t.end;
                        self.pos += 1;
                    }
                    _ => {
                        return Err(Error::at(
                            Span::new(t.line, t.col),
                            "WIT: malformed package version",
                        ))
                    }
                }
            }
            Some(self.src[start..end].trim_end().to_string())
        } else {
            None
        };
        self.expect_punct(&WitTokKind::Semi)?;
        let mut interfaces = Vec::new();
        let mut worlds = Vec::new();
        while self.peek().is_some() {
            if self.at_ident("interface") {
                interfaces.push(self.interface()?);
            } else if self.at_ident("world") {
                worlds.push(self.world()?);
            } else if self.at_ident("use") || self.at_ident("include") {
                return self.err(format!(
                    "WIT: `{}` is not supported in this package subset",
                    if self.at_ident("use") { "use" } else { "include" }
                ));
            } else {
                return self.err(format!(
                    "WIT: expected `interface` or `world`, found {}",
                    self.describe()
                ));
            }
        }
        Ok(WitPackage {
            name: format!("{ns}:{name}"),
            version,
            interfaces,
            worlds,
            span,
        })
    }

    fn interface(&mut self) -> Result<WitInterface> {
        let span = self.span();
        self.expect_ident("interface")?;
        let (name, _) = self.name("interface")?;
        self.expect_punct(&WitTokKind::LBrace)?;
        let mut items = Vec::new();
        while !self.at_punct(&WitTokKind::RBrace) {
            if self.peek().is_none() {
                return self.err("WIT: unterminated interface body");
            }
            items.push(self.item()?);
        }
        self.expect_punct(&WitTokKind::RBrace)?;
        Ok(WitInterface { name, items, span })
    }

    fn item(&mut self) -> Result<WitItem> {
        if self.at_ident("type") {
            self.pos += 1;
            let (name, span) = self.name("type")?;
            self.expect_punct(&WitTokKind::Eq)?;
            let ty = self.ty()?;
            self.expect_punct(&WitTokKind::Semi)?;
            return Ok(WitItem::Type(WitTypeDef { name, kind: WitTypeDefKind::Alias(ty), span }));
        }
        if self.at_ident("enum") {
            let td = self.typedef_cases(WitTokKind::Ident("enum".into()), false)?;
            return Ok(WitItem::Type(td));
        }
        if self.at_ident("variant") {
            let td = self.typedef_cases(WitTokKind::Ident("variant".into()), true)?;
            return Ok(WitItem::Type(td));
        }
        if self.at_ident("flags") {
            let span = self.span();
            self.expect_ident("flags")?;
            let (name, _) = self.name("flags type")?;
            self.expect_punct(&WitTokKind::LBrace)?;
            let mut cases = Vec::new();
            while !self.at_punct(&WitTokKind::RBrace) {
                let (c, _) = self.name("flag")?;
                cases.push(c);
                if !self.eat_punct(&WitTokKind::Comma) {
                    break;
                }
            }
            self.expect_punct(&WitTokKind::RBrace)?;
            return Ok(WitItem::Type(WitTypeDef {
                name,
                kind: WitTypeDefKind::Flags(cases),
                span,
            }));
        }
        if self.at_ident("union") {
            let span = self.span();
            self.expect_ident("union")?;
            let (name, _) = self.name("union type")?;
            self.expect_punct(&WitTokKind::LBrace)?;
            let mut cases = Vec::new();
            while !self.at_punct(&WitTokKind::RBrace) {
                cases.push(self.ty()?);
                if !self.eat_punct(&WitTokKind::Comma) {
                    break;
                }
            }
            self.expect_punct(&WitTokKind::RBrace)?;
            return Ok(WitItem::Type(WitTypeDef {
                name,
                kind: WitTypeDefKind::Union(cases),
                span,
            }));
        }
        if self.at_ident("record") {
            let span = self.span();
            self.expect_ident("record")?;
            let (name, _) = self.name("record type")?;
            self.expect_punct(&WitTokKind::LBrace)?;
            let mut fields = Vec::new();
            while !self.at_punct(&WitTokKind::RBrace) {
                let (fnm, fspan) = self.name("field")?;
                self.expect_punct(&WitTokKind::Colon)?;
                let ty = self.ty()?;
                fields.push(WitField { name: fnm, ty, span: fspan });
                if !self.eat_punct(&WitTokKind::Comma) {
                    break;
                }
            }
            self.expect_punct(&WitTokKind::RBrace)?;
            return Ok(WitItem::Type(WitTypeDef {
                name,
                kind: WitTypeDefKind::Record(fields),
                span,
            }));
        }
        if self.at_ident("resource") {
            return Ok(WitItem::Resource(self.resource()?));
        }
        // `name: func(x: t, ...) -> u;`
        let (name, span) = self.name("function")?;
        self.expect_punct(&WitTokKind::Colon)?;
        self.expect_ident("func")?;
        let (params, result) = self.func_sig()?;
        self.expect_punct(&WitTokKind::Semi)?;
        Ok(WitItem::Func(WitFunc { name, params, result, span }))
    }

    /// `enum e { a, b }` or `variant v { a(t), b }`.
    fn typedef_cases(&mut self, _kw: WitTokKind, payloads: bool) -> Result<WitTypeDef> {
        let span = self.span();
        let kw = if payloads { "variant" } else { "enum" };
        self.expect_ident(kw)?;
        let (name, _) = self.name("type")?;
        self.expect_punct(&WitTokKind::LBrace)?;
        let mut cases = Vec::new();
        while !self.at_punct(&WitTokKind::RBrace) {
            let (c, cspan) = self.name("case")?;
            let payload = if payloads && self.at_punct(&WitTokKind::LParen) {
                self.pos += 1;
                let mut tys = Vec::new();
                while !self.at_punct(&WitTokKind::RParen) {
                    tys.push(self.ty()?);
                    if !self.eat_punct(&WitTokKind::Comma) {
                        break;
                    }
                }
                self.expect_punct(&WitTokKind::RParen)?;
                match tys.len() {
                    0 => None,
                    1 => Some(tys.remove(0)),
                    _ => Some(WitType::Tuple(tys, cspan)),
                }
            } else {
                None
            };
            if !payloads && payload.is_some() {
                return Err(Error::at(cspan, "WIT: an enum case has no payload"));
            }
            cases.push(WitCase { name: c, payload, span: cspan });
            if !self.eat_punct(&WitTokKind::Comma) {
                break;
            }
        }
        self.expect_punct(&WitTokKind::RBrace)?;
        Ok(WitTypeDef {
            name,
            kind: if payloads {
                WitTypeDefKind::Variant(cases)
            } else {
                WitTypeDefKind::Enum(cases)
            },
            span,
        })
    }

    fn resource(&mut self) -> Result<WitResource> {
        let span = self.span();
        self.expect_ident("resource")?;
        let (name, _) = self.name("resource")?;
        let mut items = Vec::new();
        if self.eat_punct(&WitTokKind::LBrace) {
            while !self.at_punct(&WitTokKind::RBrace) {
                if self.at_ident("constructor") {
                    let cspan = self.span();
                    self.pos += 1;
                    let (params, result) = self.func_sig()?;
                    if result.is_some() {
                        return Err(Error::at(cspan, "WIT: a constructor has no result"));
                    }
                    self.expect_punct(&WitTokKind::Semi)?;
                    items.push(WitResourceItem::Constructor { params, span: cspan });
                    continue;
                }
                let is_static = self.eat_ident("static");
                let (mname, mspan) = self.name("method")?;
                self.expect_punct(&WitTokKind::Colon)?;
                self.expect_ident("func")?;
                let (params, result) = self.func_sig()?;
                self.expect_punct(&WitTokKind::Semi)?;
                let _ = is_static;
                items.push(WitResourceItem::Method { name: mname, params, result, span: mspan });
            }
            self.expect_punct(&WitTokKind::RBrace)?;
        } else {
            self.expect_punct(&WitTokKind::Semi)?;
        }
        Ok(WitResource { name, items, span })
    }

    /// `(x: t, y: u) -> v`, the parameter and result list of a `func`.
    fn func_sig(&mut self) -> Result<(Vec<WitParam>, Option<WitType>)> {
        self.expect_punct(&WitTokKind::LParen)?;
        let mut params = Vec::new();
        while !self.at_punct(&WitTokKind::RParen) {
            let (name, span) = self.name("parameter")?;
            self.expect_punct(&WitTokKind::Colon)?;
            let ty = self.ty()?;
            params.push(WitParam { name, ty, span });
            if !self.eat_punct(&WitTokKind::Comma) {
                break;
            }
        }
        self.expect_punct(&WitTokKind::RParen)?;
        let result = if self.eat_punct(&WitTokKind::Arrow) { Some(self.ty()?) } else { None };
        Ok((params, result))
    }

    fn ty(&mut self) -> Result<WitType> {
        let span = self.span();
        let t = match self.bump() {
            Some(WitTok { kind: WitTokKind::Ident(n), .. }) => n,
            _ => return self.err("WIT: expected a type"),
        };
        let simple = match t.as_str() {
            "bool" => Some(WitType::Bool(span)),
            "u8" => Some(WitType::U8(span)),
            "u16" => Some(WitType::U16(span)),
            "u32" => Some(WitType::U32(span)),
            "u64" => Some(WitType::U64(span)),
            "s8" => Some(WitType::S8(span)),
            "s16" => Some(WitType::S16(span)),
            "s32" => Some(WitType::S32(span)),
            "s64" => Some(WitType::S64(span)),
            "f32" => Some(WitType::F32(span)),
            "f64" => Some(WitType::F64(span)),
            "char" => Some(WitType::Char(span)),
            "string" => Some(WitType::Str(span)),
            _ => None,
        };
        if let Some(ty) = simple {
            return Ok(ty);
        }
        match t.as_str() {
            "list" | "option" | "stream" | "future" => {
                self.expect_punct(&WitTokKind::Lt)?;
                let inner = self.ty()?;
                self.expect_punct(&WitTokKind::Gt)?;
                return Ok(match t.as_str() {
                    "list" => WitType::List(Box::new(inner), span),
                    "option" => WitType::Option(Box::new(inner), span),
                    "stream" => WitType::Stream(Box::new(inner), span),
                    _ => WitType::Future(Box::new(inner), span),
                });
            }
            "own" | "borrow" => {
                self.expect_punct(&WitTokKind::Lt)?;
                let (n, _) = self.name("resource")?;
                self.expect_punct(&WitTokKind::Gt)?;
                return Ok(if t == "own" {
                    WitType::Own(n, span)
                } else {
                    WitType::Borrow(n, span)
                });
            }
            // `result` and `tuple` also stand alone (`result`, `tuple<>`).
            "tuple" | "result" => {
                if !self.eat_punct(&WitTokKind::Lt) {
                    return Ok(match t.as_str() {
                        "result" => WitType::Result(None, None, span),
                        _ => WitType::Tuple(Vec::new(), span),
                    });
                }
                if t == "tuple" {
                    let mut tys = Vec::new();
                    while !self.at_punct(&WitTokKind::Gt) {
                        tys.push(self.ty()?);
                        if !self.eat_punct(&WitTokKind::Comma) {
                            break;
                        }
                    }
                    self.expect_punct(&WitTokKind::Gt)?;
                    return Ok(WitType::Tuple(tys, span));
                }
                // `result<t, e>` with `_` for a missing payload.
                let ok = self.underscore_ty()?;
                let err = if self.eat_punct(&WitTokKind::Comma) {
                    self.underscore_ty()?
                } else {
                    None
                };
                self.expect_punct(&WitTokKind::Gt)?;
                return Ok(WitType::Result(ok, err, span));
            }
            _ => {}
        }
        Ok(WitType::Named(t, span))
    }

    /// A `result` payload slot: `_` or a type.
    fn underscore_ty(&mut self) -> Result<Option<Box<WitType>>> {
        if self.at_ident("_") {
            self.pos += 1;
            return Ok(None);
        }
        Ok(Some(Box::new(self.ty()?)))
    }

    fn world(&mut self) -> Result<WitWorld> {
        let span = self.span();
        self.expect_ident("world")?;
        let (name, _) = self.name("world")?;
        self.expect_punct(&WitTokKind::LBrace)?;
        let (mut imports, mut exports) = (Vec::new(), Vec::new());
        while !self.at_punct(&WitTokKind::RBrace) {
            let is_export = if self.eat_ident("export") {
                true
            } else if self.eat_ident("import") {
                false
            } else {
                return self.err(format!(
                    "WIT: expected `import` or `export`, found {}",
                    self.describe()
                ));
            };
            let (mut path, pspan) = self.name("interface")?;
            while self.eat_punct(&WitTokKind::Dot) {
                let (seg, _) = self.name("interface")?;
                path.push('.');
                path.push_str(&seg);
            }
            // The versioned form `ns:name@version` ends with `;`.
            if self.eat_punct(&WitTokKind::Colon) {
                let (seg, _) = self.name("interface")?;
                path.push(':');
                path.push_str(&seg);
                if self.eat_punct(&WitTokKind::At) {
                    let start = match self.peek() {
                        Some(t) => t.start,
                        None => return self.err("WIT: expected a version after `@`"),
                    };
                    let mut end = start;
                    loop {
                        let t = match self.peek() {
                            Some(t) => t.clone(),
                            None => break,
                        };
                        match &t.kind {
                            WitTokKind::Semi => break,
                            WitTokKind::Num(_) | WitTokKind::Dot | WitTokKind::At => {
                                end = t.end;
                                self.pos += 1;
                            }
                            WitTokKind::Ident(_) => {
                                end = t.end;
                                self.pos += 1;
                            }
                            _ => return self.err("WIT: malformed interface version"),
                        }
                    }
                    path.push('@');
                    path.push_str(self.src[start..end].trim_end());
                }
            }
            self.expect_punct(&WitTokKind::Semi)?;
            let item = WitWorldItem { iface: path, span: pspan };
            if is_export {
                exports.push(item);
            } else {
                imports.push(item);
            }
        }
        self.expect_punct(&WitTokKind::RBrace)?;
        Ok(WitWorld { name, imports, exports, span })
    }
}

fn punct_spelling(k: &WitTokKind) -> &'static str {
    match k {
        WitTokKind::At => "@",
        WitTokKind::Colon => ":",
        WitTokKind::Eq => "=",
        WitTokKind::Semi => ";",
        WitTokKind::Comma => ",",
        WitTokKind::Dot => ".",
        WitTokKind::LBrace => "{",
        WitTokKind::RBrace => "}",
        WitTokKind::LParen => "(",
        WitTokKind::RParen => ")",
        WitTokKind::Lt => "<",
        WitTokKind::Gt => ">",
        WitTokKind::Arrow => "->",
        WitTokKind::Ident(_) | WitTokKind::Num(_) => "identifier",
    }
}
