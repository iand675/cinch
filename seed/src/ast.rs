//! Abstract syntax for the draft 0.2 surface, restricted to the bootstrap
//! subset (see `seed/README.md`). Unsupported forms parse and are
//! rejected by the checker or parser with an explicit message.

pub use crate::lexer::Span;
use crate::{Error, Result};
use std::sync::{Arc, OnceLock};

#[derive(Clone, Debug, Default)]
struct NameExtra {
    local: Option<LocalBinding>,
    scoped: Option<Arc<ScopedReference>>,
    declaration: Option<LocalBinding>,
}

#[derive(Clone, Debug)]
pub struct Name {
    pub text: String,
    pub span: Span,
    // Checker transformations clone syntax before resolving patterns. All
    // copies of this lexical node must retain the same checked binding.
    resolved: Arc<OnceLock<Box<ResolvedName>>>,
    extra: Option<Box<NameExtra>>,
}

/// Opaque identity of one lexical name occurrence, preserved by syntax clones.
pub(crate) struct SyntaxNode(Arc<OnceLock<Box<ResolvedName>>>);

impl SyntaxNode {
    pub(crate) fn matches(&self, name: &Name) -> bool {
        Arc::ptr_eq(&self.0, &name.resolved)
    }
}

/// An opaque lexical binder, independent of its current printed spelling.
/// Cloning syntax preserves this handle; a new binder gets a distinct handle.
#[derive(Clone)]
pub struct LocalBinding(Arc<()>);

impl LocalBinding {
    pub(crate) fn fresh() -> Self { Self(Arc::new(())) }
}

impl PartialEq for LocalBinding {
    fn eq(&self, other: &Self) -> bool { Arc::ptr_eq(&self.0, &other.0) }
}
impl Eq for LocalBinding {}
impl std::hash::Hash for LocalBinding {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&Arc::as_ptr(&self.0), state);
    }
}
impl std::fmt::Debug for LocalBinding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Process addresses are not a reproducible syntax representation.
        f.write_str("LocalBinding")
    }
}

impl Name {
    pub fn new(text: impl Into<String>, span: Span) -> Self {
        Name { text: text.into(), span, resolved: Arc::new(OnceLock::new()), extra: None }
    }

    /// Identity of a lexical syntax node, preserved through checker clones.
    pub(crate) fn same_syntax_node(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.resolved, &other.resolved)
    }

    pub(crate) fn syntax_node(&self) -> SyntaxNode {
        SyntaxNode(Arc::clone(&self.resolved))
    }

    /// A binding selected by the compiler's definition-site resolver.
    /// Source tokens and reified spellings cannot manufacture this metadata.
    pub fn resolved_binding(&self) -> Option<&ResolvedName> { self.resolved.get().map(|b| &**b) }

    pub fn local_binding(&self) -> Option<&LocalBinding> {
        self.extra.as_deref().and_then(|e| e.local.as_ref())
    }

    pub fn scoped_reference(&self) -> Option<&ScopedReference> {
        self.extra.as_deref().and_then(|e| e.scoped.as_deref())
    }

    /// A member of a native declaration group. Its printed name is descriptive;
    /// only the quotation machinery can create the opaque identity.
    pub(crate) fn declaration_binding(&self) -> Option<&LocalBinding> {
        self.extra.as_deref().and_then(|e| e.declaration.as_ref())
    }

    pub(crate) fn with_declaration_binding(&self, binding: LocalBinding) -> Self {
        let mut name = Self::new(self.text.clone(), self.span);
        name.extra.get_or_insert_with(Default::default).declaration = Some(binding);
        name
    }

    pub(crate) fn source_spelling(&self) -> &str {
        self.scoped_reference().map(ScopedReference::spelling).unwrap_or(&self.text)
    }

    fn in_global_scope(&self, scope: &GlobalScope, kind: RefKind, path: Vec<String>) -> Self {
        if self.local_binding().is_some()
            || self.resolved_binding().is_some()
            || self.scoped_reference().is_some()
            || self.declaration_binding().is_some()
        {
            return self.clone();
        }
        let mut name = self.clone();
        name.extra.get_or_insert_with(Default::default).scoped = Some(Arc::new(scope.reference(kind, path)));
        name
    }

    pub(crate) fn bound(text: impl Into<String>, span: Span, binding: LocalBinding) -> Self {
        let mut name = Self::new(text, span);
        name.extra.get_or_insert_with(Default::default).local = Some(binding);
        name
    }

    pub(crate) fn record_binding(&self, kind: RefKind, module: &str, name: &str) {
        let _ = self.resolved.set(Box::new(ResolvedName { kind, module: module.into(), name: name.into() }));
    }

    fn resolved(text: String, span: Span, kind: RefKind, module: String, name: String) -> Self {
        Self {
            text,
            span,
            resolved: Arc::new(OnceLock::from(Box::new(ResolvedName { kind, module, name }))),
            extra: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedName {
    kind: RefKind,
    module: String,
    name: String,
}

/// A source reference's frozen visibility, including an empty candidate set.
/// Constructors retain alternatives until their expected type is available.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScopedReference {
    origin: String,
    spelling: String,
    kind: RefKind,
    values: Vec<ResolvedName>,
    types: Vec<ResolvedName>,
    effects: Vec<ResolvedName>,
    constructors: Vec<ResolvedName>,
    special: bool,
    dictionaries: Option<Vec<LocalBinding>>,
}

impl ScopedReference {
    pub(crate) fn dictionary_bindings(&self) -> Option<&[LocalBinding]> { self.dictionaries.as_deref() }
    pub fn origin(&self) -> &str { &self.origin }
    pub fn spelling(&self) -> &str { &self.spelling }
    pub fn kind(&self) -> RefKind { self.kind }
    pub fn candidates(&self, kind: RefKind) -> &[ResolvedName] {
        match kind { RefKind::Value => &self.values, RefKind::Type => &self.types, RefKind::Effect => &self.effects }
    }
    pub fn is_special_form(&self) -> bool { self.special }
    pub fn constructor_candidates(&self) -> Vec<&ResolvedName> {
        let mut candidates: Vec<_> = self.values.iter().collect();
        for candidate in &self.constructors {
            if !candidates.contains(&candidate) { candidates.push(candidate); }
        }
        candidates
    }
}

/// Compiler-created source visibility. A descriptive module string cannot
/// create this capability through the public syntax-object API.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct GlobalScope {
    module: String,
    names: Arc<std::collections::BTreeMap<(u8, Vec<String>), Vec<ResolvedName>>>,
    constructors: Arc<std::collections::BTreeMap<Vec<String>, Vec<ResolvedName>>>,
    dictionaries: Option<Vec<LocalBinding>>,
}

impl GlobalScope {
    pub(crate) fn new(module: &str) -> Self { Self { module: module.into(), names: Default::default(), constructors: Default::default(), dictionaries: None } }
    pub(crate) fn with_dictionary_bindings(mut self, dictionaries: Vec<LocalBinding>) -> Self {
        self.dictionaries = Some(dictionaries); self
    }
    pub(crate) fn has_dictionary_bindings(&self) -> bool { self.dictionaries.is_some() }
    pub(crate) fn dictionary_bindings(&self) -> Option<&[LocalBinding]> { self.dictionaries.as_deref() }
    pub(crate) fn module(&self) -> &str { &self.module }
    pub(crate) fn insert_constructor(&mut self, module: &str, name: &str) {
        let candidate = ResolvedName { kind: RefKind::Value, module: module.into(), name: name.into() };
        let candidates = Arc::make_mut(&mut self.constructors).entry(vec![name.into()]).or_default();
        if !candidates.contains(&candidate) { candidates.push(candidate); }
    }
    pub(crate) fn insert(&mut self, kind: RefKind, path: Vec<String>, module: &str, name: &str) {
        let entry = ResolvedName { kind, module: module.into(), name: name.into() };
        let candidates = Arc::make_mut(&mut self.names).entry((kind as u8, path)).or_default();
        if !candidates.contains(&entry) { candidates.push(entry); }
    }
    fn reference(&self, kind: RefKind, path: Vec<String>) -> ScopedReference {
        // Ordinary source lookup selects one binding. Retain alternatives
        // only for the separate expected-family constructor rule.
        let values = self.names.get(&(RefKind::Value as u8, path.clone())).and_then(|names| names.first()).cloned().into_iter().collect::<Vec<_>>();
        let types = self.names.get(&(RefKind::Type as u8, path.clone())).and_then(|names| names.first()).cloned().into_iter().collect::<Vec<_>>();
        let effects = self.names.get(&(RefKind::Effect as u8, path.clone())).and_then(|names| names.first()).cloned().into_iter().collect::<Vec<_>>();
        let constructors = self.constructors.get(&path).cloned().unwrap_or_default();
        let spelling = path.last().cloned().unwrap_or_default();
        let special = kind == RefKind::Value && path.len() == 1 && values.is_empty()
            && (builtin_syntax_form(&spelling) || spelling == "pure");
        ScopedReference { origin: self.module.clone(), spelling, kind, values, types, effects, constructors, special, dictionaries: self.dictionaries.clone() }
    }
}

impl ResolvedName {
    pub fn kind(&self) -> RefKind { self.kind }
    pub fn module(&self) -> &str { &self.module }
    pub fn name(&self) -> &str { &self.name }
}

/// `con_id { "." con_id }`.
#[derive(Clone, Debug)]
pub struct ConPath {
    pub segments: Vec<Name>,
}

impl ConPath {
    pub fn span(&self) -> Span {
        self.segments[0].span
    }

    /// `Foo.Bar` -> ["Foo", "Bar"].
    pub fn parts(&self) -> Vec<&str> {
        self.segments.iter().map(|s| s.text.as_str()).collect()
    }
}

/// `{ con_id "." } var_id`.
#[derive(Clone, Debug)]
pub struct VarPath {
    pub quals: Vec<Name>,
    pub name: Name,
}

impl VarPath {
    pub fn span(&self) -> Span {
        if let Some(q) = self.quals.first() {
            q.span
        } else {
            self.name.span
        }
    }
}

#[derive(Clone, Debug)]
pub struct EffectRow {
    /// Effect labels: a constructor path with at most one region or type argument.
    pub labels: Vec<(ConPath, Vec<Name>)>,
    /// Optional structured type argument per label (parallel to `labels`, or empty).
    pub label_tys: Vec<Option<Type>>,
    pub tail: Option<Name>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct TypeBinder {
    pub name: Name,
    /// Optional kind or domain annotation, as in `(a :: Type)`.
    pub ann: Option<Type>,
    pub implicit: bool,
}

/// `using (x :: Cls t, ...)`.
#[derive(Clone, Debug)]
pub struct Constraint {
    pub name: Name,
    pub class: ConPath,
    pub args: Vec<Type>,
    pub span: Span,
}

/// One item of a `using (...)` clause (refinement types design,
/// "instance heads at refinements"): a class constraint (`x :: Cls t`),
/// a refinement obligation (a decidable predicate over the carrier
/// values: `Ordered xs`, `length xs > 1`, `Sorted xs`), or the generic
/// transfer's preservation obligation (`Preserves (<>) p`).
#[derive(Clone, Debug)]
pub enum Oblig {
    Class(Constraint),
    Pred(Type),
    Preserves { method: Name, pred: Type, span: Span },
}

impl Oblig {
    pub fn span(&self) -> Span {
        match self {
            Oblig::Class(c) => c.span,
            Oblig::Pred(t) => t.span(),
            Oblig::Preserves { span, .. } => *span,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Type {
    /// A native macro's instantiated `Code` result expectation. This is not
    /// source syntax or proof of the body's type: the ordinary annotation
    /// checker must check the expanded term against it. Checked nominal and
    /// lexical identities must not be resolved again by printed spelling.
    Elaborated(Box<crate::types::Scheme>, Span),
    /// An already checked term operand used by the shared index converter.
    /// This internal leaf preserves an explicit carrier without printing and
    /// reparsing the term. It is never accepted by the source parser.
    IndexOperand(Box<crate::types::ITerm>, Box<crate::types::Ty>, Span),
    /// A term annotation deferred until its surrounding index binders exist.
    /// Internal bridge syntax only; the source parser cannot create it.
    IndexAnnotated(Box<Type>, Box<Type>, Span),
    /// `Int`, `Bool`, `T`, `M.T`.
    Con(ConPath, Span),
    /// Type variable `a`.
    Var(Name, Span),
    /// Type application `F a`.
    App(Box<Type>, Box<Type>, Span),
    /// `Thunk {e}` / `Lazy {e}`: an effect row used as a type argument.
    AppRow(Box<Type>, Box<EffectRow>, Span),
    /// `a -> b` with optional multiplicity and effect row.
    Fun {
        arg: Box<Type>,
        mult: Option<Box<Name>>,
        eff: Option<Box<EffectRow>>,
        res: Box<Type>,
        span: Span,
    },
    /// `forall a b. t`.
    Forall(Vec<TypeBinder>, Box<Type>, Span),
    /// `using (...) => t`.
    Using(Vec<Oblig>, Box<Type>, Span),
    /// Dependent function `(x :: A) -> B` with optional multiplicity and
    /// effect row.
    DepFun(Name, Box<Type>, Option<Box<Name>>, Option<Box<EffectRow>>, Box<Type>, Span),
    /// Dependent pair `Sigma (n :: A). B`.
    Sigma(Name, Box<Type>, Box<Type>, Span),
    /// Existential proposition `exists (n :: A). P` in `Prop`.
    Exists(Name, Box<Type>, Box<Type>, Span),
    /// `\x -> t` in an index position: an index-level function value
    /// (`List.map (\x -> f (g x)) xs`), a lambda over index values.
    Lam(Name, Box<Type>, Span),
    /// Unit type `()`.
    Unit(Span),
    /// Tuple type `(T1, ..., Tn)`, n >= 2. This extends the draft EBNF type
    /// grammar, which has tuple expressions but no tuple types (decision D1
    /// in `compiler/CONFORMANCE.md`).
    Tuple(Vec<Type>, Span),
    /// Type-level list literal `[T1, ..., Tn]` or `[]`, desugared to promoted
    /// `Cons` / `Nil` data constructors (e.g. `NDArray [(10, I32), (20, I32)]`).
    List(Vec<Type>, Span),
    /// Infix chain awaiting fixity resolution (`n + 1` in an index
    /// position, `length bytes <= limit` in a proposition), resolved by the
    /// fixity pass into nested `App` spines over the operator names.
    Infix(Vec<Type>, Vec<Name>, Span),
    /// A numeral in index or promoted-literal position (`Vec 0 a`, `(10, I32)`).
    Num(String, Span),
    /// A type-level string literal (`"batch"`, `"height"`).
    StrLit(String, Span),
    /// Explicit representation selection (`List Bool via Dense`).
    Via(Box<Type>, ConPath, Span),
    /// Field/observation projection in index or proposition position (`xs.head`, `(from n).head`).
    Proj(Box<Type>, Name, Span),
}

impl Type {
    pub fn span(&self) -> Span {
        match self {
            Type::Elaborated(_, s)
            | Type::IndexOperand(_, _, s)
            | Type::IndexAnnotated(_, _, s)
            | Type::Con(_, s)
            | Type::Var(_, s)
            | Type::App(_, _, s)
            | Type::AppRow(_, _, s)
            | Type::Fun { span: s, .. }
            | Type::Forall(_, _, s)
            | Type::Using(_, _, s)
            | Type::DepFun(_, _, _, _, _, s)
            | Type::Sigma(_, _, _, s)
            | Type::Exists(_, _, _, s)
            | Type::Lam(_, _, s)
            | Type::Unit(s)
            | Type::Tuple(_, s)
            | Type::List(_, s)
            | Type::Infix(_, _, s)
            | Type::Num(_, s)
            | Type::StrLit(_, s)
            | Type::Via(_, _, s)
            | Type::Proj(_, _, s) => *s,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Pat {
    Var(Name, Span),
    Wild(Span),
    Unit(Span),
    /// Integer literal: the decimal digit string, with a leading `-` when
    /// prefix negation folded into it.
    Int(String, Span),
    /// String literal: UTF-8 string value, matched by byte equality.
    Str(String, Span),
    /// `'name` in pattern position: matches the interned `Sym` constant
    /// of the spelling by identity (primitive types specification
    /// section 9).
    Sym(String, Span),
    /// `C p1 ... pn`, with `args` empty for a bare constructor.
    Con(ConPath, Vec<Pat>, Span),
    /// `x@p`.
    As(Name, Box<Pat>, Span),
    /// `(p1, ..., pn)`, n >= 2.
    Tuple(Vec<Pat>, Span),
    /// `[p1, ..., pn]`; empty is the `Nil` pattern.
    List(Vec<Pat>, Span),
    /// `p1 : p2`, right-associative list cons pattern.
    Cons(Box<Pat>, Box<Pat>, Span),
    /// `R { x = p, ... }`, a constructor pattern with named fields.
    Record(ConPath, Vec<(Name, Pat)>, Span),
}

impl Pat {
    pub fn span(&self) -> Span {
        match self {
            Pat::Var(_, s)
            | Pat::Wild(s)
            | Pat::Unit(s)
            | Pat::Int(_, s) | Pat::Str(_, s) | Pat::Sym(_, s)
            | Pat::Con(_, _, s)
            | Pat::As(_, _, s)
            | Pat::Tuple(_, s)
            | Pat::List(_, s)
            | Pat::Cons(_, _, s)
            | Pat::Record(_, _, s) => *s,
        }
    }
}

/// Toggle the sign of an integer literal's digit string: prefix `-`
/// folding negates the literal it wraps (`-3` is `"-3"`, `- -3` is `"3"`,
/// `-0` is `"0"`).
pub fn negate_literal(digits: &str) -> String {
    if let Some(rest) = digits.strip_prefix('-') {
        rest.to_string()
    } else if digits.bytes().all(|b| b == b'0') {
        "0".to_string()
    } else {
        format!("-{digits}")
    }
}

/// Toggle the sign of a float literal's text, preserving IEEE `-0.0`.
pub fn negate_float_literal(raw: &str) -> String {
    if let Some(rest) = raw.strip_prefix('-') {
        rest.to_string()
    } else {
        format!("-{raw}")
    }
}

#[derive(Clone, Debug)]
pub struct Alt {
    /// `#[...]` attributes before the pattern (attribute annotations
    /// specification section 1.1: `case` alternatives).
    pub attrs: Vec<Attribute>,
    pub pat: Pat,
    pub guard: Option<crate::ast::Term>,
    /// `#[...]` attributes after `|`, before the guard expression
    /// (attribute annotations specification section 1.1: guards).
    pub guard_attrs: Vec<Attribute>,
    pub body: crate::ast::Term,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum LocalDecl {
    /// `name :: ty`.
    Sig { name: Name, ty: Type, span: Span },
    /// `name pats = body`.
    Eq { name: Name, pats: Vec<Pat>, body: Term, span: Span },
    /// `pat = body`.
    Bind { pat: Pat, body: Term, span: Span },
    /// `~ pat = body`, a memo binding (laziness and reclamation specification).
    Lazy { pat: Pat, body: Term, span: Span },
}

/// A balanced token tree: the argument form of macro invocations
/// (`macro_call = var_path, "!", token_tree` in the grammar). The tokens
/// run from the opening delimiter through its matching close; the tree is
/// macro input and only becomes terms or declarations at expansion.
#[derive(Clone, Debug)]
pub struct TokenTree {
    pub tokens: Vec<crate::lexer::Token>,
    pub span: Span,
    /// Captured lexical value bindings. `None` is an unscoped parser tree;
    /// `Some([])` is an authoritative empty lexical scope.
    pub lexical: Option<Vec<Name>>,
    pub(crate) globals: Option<Arc<GlobalScope>>,
    /// Quoted declarations visible at this capture site. These are owned
    /// capabilities, not globals looked up by their eventual public spelling.
    pub(crate) declarations: Option<Vec<(RefKind, Name)>>,
}

impl TokenTree {
    /// Raw syntax has no captured binding authority until the compiler
    /// snapshots its actual source scope.
    pub fn new(tokens: Vec<crate::lexer::Token>, span: Span) -> Self {
        Self { tokens, span, lexical: None, globals: None, declarations: None }
    }

    /// The tree's top-level groups, split on commas outside nested
    /// delimiters (the macro parameter binding form: `m!(a, b)` binds two
    /// groups). The delimiters of the outermost tree are not part of the
    /// content.
    pub fn arg_groups(&self) -> Vec<TokenTree> {
        let inner = match self.tokens.split_first() {
            Some((first, rest))
                if matches!(
                    first.tok,
                    crate::lexer::Tok::LParen
                        | crate::lexer::Tok::LBracket
                        | crate::lexer::Tok::LBrace
                ) =>
            {
                &rest[..rest.len().saturating_sub(1)]
            }
            _ => &self.tokens[..],
        };
        let mut groups = Vec::new();
        let mut cur: Vec<crate::lexer::Token> = Vec::new();
        let mut depth = 0i32;
        for t in inner {
            match t.tok {
                crate::lexer::Tok::LParen
                | crate::lexer::Tok::LBracket
                | crate::lexer::Tok::LBrace
                | crate::lexer::Tok::LQuote
                | crate::lexer::Tok::DollarParen => depth += 1,
                crate::lexer::Tok::RParen
                | crate::lexer::Tok::RBracket
                | crate::lexer::Tok::RBrace
                | crate::lexer::Tok::RQuote => depth -= 1,
                crate::lexer::Tok::Comma if depth == 0 => {
                    groups.push(TokenTree { tokens: std::mem::take(&mut cur), span: self.span, lexical: self.lexical.clone(), globals: self.globals.clone(), declarations: self.declarations.clone() });
                    continue;
                }
                _ => {}
            }
            cur.push(t.clone());
        }
        if !cur.is_empty() || groups.is_empty() {
            groups.push(TokenTree { tokens: cur, span: self.span, lexical: self.lexical.clone(), globals: self.globals.clone(), declarations: self.declarations.clone() });
        }
        groups
    }

    /// Checking and evaluation agree: empty delimiters mean zero arguments
    /// for a nullary macro, but one empty Syntax argument for a unary macro.
    pub(crate) fn macro_arg_groups(&self, arity: usize) -> Vec<TokenTree> {
        let mut groups = self.arg_groups();
        if arity == 0 && groups.len() == 1 && groups[0].tokens.is_empty() { groups.clear(); }
        groups
    }
}

/// One `#[name(args)]` attribute (attribute annotations specification,
/// section 1). `args` holds the raw argument text: the contents of the
/// parentheses, or the `= literal` tail of the named form.
#[derive(Clone, Debug)]
pub struct Attribute {
    /// The dotted attribute name (`repr`, `meta`, ...).
    pub path: Vec<Name>,
    pub args: Option<String>,
    pub span: Span,
}

impl Attribute {
    /// The dotted name as written.
    pub fn name(&self) -> String {
        self.path
            .iter()
            .map(|n| n.text.as_str())
            .collect::<Vec<_>>()
            .join(".")
    }
}

/// One statement of a `do` block: `pat <- term`, `let` bindings, or a
/// bare `term`.
#[derive(Clone, Debug)]
pub enum DoStmt {
    Bind { pat: Pat, term: Term, span: Span },
    /// `let` with a whole local block: one pure binding group ("`let`
    /// remains pure and strict in either interpretation"; the surface
    /// EBNF `do_statement = "let", local_block`).
    Let { decls: Vec<LocalDecl>, span: Span },
    Expr { term: Term, span: Span },
}

/// The sequencing-provider method a `do` block desugars through
/// (`design/effects-capabilities-sequencing.md` section 5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeqKind {
    Pure,
    Bind,
}

/// One `op pats ... [resume k] -> body` clause of a handler expression.
#[derive(Clone, Debug)]
pub struct OpClause {
    pub op: Name,
    pub pats: Vec<Pat>,
    /// The `resume k` binder, when the clause may continue the handled
    /// computation (one-shot).
    pub resume: Option<Name>,
    pub body: Term,
    pub span: Span,
}

/// `handler Effect [r] where { return p -> e; op ... -> e }`, a handler
/// value: a return clause plus one clause per operation of the effect
/// (design section 3).
#[derive(Clone, Debug)]
pub struct HandlerExpr {
    pub effect: ConPath,
    /// The region argument of a label like `Async r`.
    pub region: Option<Name>,
    /// The type argument of a type-parameterized label like `Throw ParseErr`.
    pub type_arg: Option<Type>,
    pub ret_pat: Pat,
    pub ret_body: Term,
    pub clauses: Vec<OpClause>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum Term {
    Var(VarPath),
    Con(ConPath),
    /// Integer literal: the decimal digit string, with a leading `-` for
    /// a signed literal (`-42`) or a folded pattern negation (same form
    /// as [`Pat::Int`]).
    Int(String, Span),
    /// Floating-point literal: decimal/scientific string, with an optional
    /// leading `-`; elaborated polymorphically to `F32` or `F64` (default `F64`).
    Float(String, Span),
    Str(String, Span),
    Char(String, Span),
    /// `'name` in expression position: the interned `Sym` constant of
    /// the spelling (primitive types specification section 9).
    Sym(String, Span),
    Unit(Span),
    Hole(Span),
    /// Left-associated curried application of a nonempty argument spine.
    App(Box<Term>, Vec<Term>, Span),
    /// `\p1 .. pn -> body`.
    Lam(Vec<Pat>, Box<Term>, Span),
    /// `let block in body`: a sequential binding group (later bindings
    /// see earlier ones).
    Let(Vec<LocalDecl>, Box<Term>, Span),
    /// `letrec block in body`: a recursive binding group; recursive
    /// occurrences need a guard (surface grammar local amendments
    /// section 9).
    Letrec(Vec<LocalDecl>, Box<Term>, Span),
    /// `if [cond attrs] c then [then attrs] t else [else attrs] e`. The
    /// condition-position attributes annotate the true branch and
    /// complete the decision point's weight pair for the false branch
    /// (attribute annotations specification sections 1.1 and 2.1); the
    /// branch-position attributes annotate their branch directly.
    If {
        cond: Box<Term>,
        then: Box<Term>,
        els: Box<Term>,
        cond_attrs: crate::core::CompactVec<Attribute>,
        then_attrs: crate::core::CompactVec<Attribute>,
        else_attrs: crate::core::CompactVec<Attribute>,
        span: Span,
    },
    /// `case scrut of { alts }`.
    Case(Box<Term>, Vec<Alt>, Span),
    /// `e :: ty`.
    Ann(Box<Term>, Box<Type>, Span),
    /// Infix chain awaiting fixity resolution: `terms` and `ops` interleave,
    /// `terms.len() == ops.len() + 1`.
    Infix(Vec<Term>, Vec<Name>, Span),
    /// Prefix negation.
    Neg(Box<Term>, Span),
    /// `(e1, ..., en)`, n >= 2.
    Tuple(Vec<Term>, Span),
    /// `[e1, ..., en]`; empty is `Nil`.
    List(Vec<Term>, Span),
    /// `{k1 => v1, ...}`, the map literal (surface grammar local
    /// amendments section 10); empty is the empty map.
    Map(Vec<(Term, Term)>, Span),
    /// `[e1..e3]` and `[e1, e2 .. e3]`, the range literal: an
    /// enumeration from `e1` (stepping to `e2`, default step one) to
    /// `e3` inclusive, through the `Enum` class (Data.Enum).
    Range(Box<Term>, Option<Box<Term>>, Box<Term>, Span),
    /// `e.x`, field projection.
    Proj(Box<Term>, Name, Span),
    /// `R { x = e, ... }`, record construction with named fields.
    Record(ConPath, Vec<(Name, Term)>, Span),
    /// `do { stmts }`, sequencing through the selected provider.
    Do(Vec<DoStmt>, Span),
    /// `handle e with h`.
    Handle(Box<Term>, Box<Term>, Span),
    /// `handler L where { ... }`, a handler value.
    Handler(Box<HandlerExpr>),
    /// `with (x = e) in body`, a lexical capability supply.
    With { name: Name, value: Box<Term>, body: Box<Term>, span: Span },
    /// `with (T via Inst) in body`, a lexical representation selection.
    WithRepr { ty: Box<Type>, inst: ConPath, body: Box<Term>, span: Span },
    /// `f @{x = e, ...}`, explicit capability supplies at a call.
    CapApply { head: Box<Term>, supplies: Vec<(Name, Term)>, span: Span },
    /// The selected sequencing provider's `pure`/`bind` method, built by
    /// `do` desugaring (never produced by the parser).
    SeqOp(SeqKind, Span),
    /// Elaborate the body in the enclosing continuation-passing context
    /// (built by handler elaboration; never produced by the parser).
    CpsWrap(Box<Term>, Span),
    /// `[| e |]`: a typed quotation, a `Code t` value built at compile
    /// time from the template `e` (modules specification section 7).
    Quote { body: Box<Term>, span: Span },
    /// `quoteDecls where { decls }`: a quotation of declarations, a
    /// `Declarations` value whose expansion is checked under ordinary
    /// rules (modules specification section 8).
    QuoteDecls { decls: Vec<Decl>, span: Span },
    /// `$( e )`: a typed hole in a quotation, filled at quote construction
    /// with the `Code`/`Syntax` value of `e`.
    Splice { body: Box<Term>, span: Span },
    /// `m!(tokens)`: a macro invocation with a balanced token tree
    /// argument (grammar: `macro_call`). In compile-time code it applies
    /// the macro to `Syntax` values; in runtime code it expands in place.
    MacroCall { path: Box<VarPath>, args: Box<TokenTree>, span: Span },
    /// A template hole standing for a spliced value (elaboration of
    /// quotations; never produced by the parser).
    SpliceHole { idx: usize, span: Span },
    /// `forget p from e` / `forget [p1, p2] from e` (refinement types
    /// design, "partial weakening"): the value at its refinement's
    /// predicate minus the named top-level conjuncts, at zero runtime
    /// cost (the dropped evidence is simply no longer required).
    Forget {
        /// The named conjuncts being given up (a predicate or a list).
        atoms: Vec<Type>,
        value: Box<Term>,
        span: Span,
    },
    /// `narrow e to T with w` (refinement types design, "narrowings"):
    /// the checked strengthening cast along the refinement lattice,
    /// carrying a `Dec` of the stronger predicate.
    Narrow {
        value: Box<Term>,
        target: Box<Type>,
        witness: Box<Term>,
        span: Span,
    },
}

impl Term {
    pub fn span(&self) -> Span {
        match self {
            Term::Var(p) => p.span(),
            Term::Con(p) => p.span(),
            Term::Int(_, s)
            | Term::Float(_, s)
            | Term::Str(_, s)
            | Term::Char(_, s) | Term::Sym(_, s)
            | Term::Unit(s)
            | Term::Hole(s)
            | Term::App(_, _, s)
            | Term::Lam(_, _, s)
            | Term::Let(_, _, s)
            | Term::Letrec(_, _, s)
            | Term::If { span: s, .. }
            | Term::Case(_, _, s)
            | Term::Ann(_, _, s)
            | Term::Infix(_, _, s)
            | Term::Neg(_, s)
            | Term::Forget { span: s, .. }
            | Term::Narrow { span: s, .. }
            | Term::Tuple(_, s)
            | Term::List(_, s)
            | Term::Map(_, s)
            | Term::Range(_, _, _, s)
            | Term::Proj(_, _, s)
            | Term::Record(_, _, s)
            | Term::Do(_, s)
            | Term::Handle(_, _, s)
            | Term::With { span: s, .. }
            | Term::WithRepr { span: s, .. }
            | Term::CapApply { span: s, .. }
            | Term::SeqOp(_, s)
            | Term::CpsWrap(_, s)
            | Term::Quote { span: s, .. }
            | Term::QuoteDecls { span: s, .. }
            | Term::Splice { span: s, .. }
            | Term::MacroCall { span: s, .. }
            | Term::SpliceHole { span: s, .. } => *s,
            Term::Handler(h) => h.span,
        }
    }
}

// Structural annotation traversal deliberately leaves names and lexical
// scopes alone. In particular, copying checked metadata must not run the
// quotation hygiene walk again and allocate new source binding handles.
impl Type {
    pub fn visit_mut(&mut self, visit: &mut impl FnMut(&mut Type)) {
        match self {
            Type::App(a, b, _) | Type::IndexAnnotated(a, b, _) | Type::DepFun(_, a, _, _, b, _) | Type::Sigma(_, a, b, _) | Type::Exists(_, a, b, _) => {
                a.visit_mut(visit);
                b.visit_mut(visit);
            }
            Type::Fun { arg, res, .. } => {
                arg.visit_mut(visit);
                res.visit_mut(visit);
            }
            Type::AppRow(body, _, _) | Type::Lam(_, body, _) | Type::Via(body, _, _) | Type::Proj(body, _, _) => body.visit_mut(visit),
            Type::Forall(binders, body, _) => {
                visit_binder_types(binders, visit);
                body.visit_mut(visit);
            }
            Type::Using(obligations, body, _) => {
                visit_obligation_types(obligations, visit);
                body.visit_mut(visit);
            }
            Type::Tuple(types, _) | Type::List(types, _) | Type::Infix(types, _, _) => {
                for ty in types { ty.visit_mut(visit); }
            }
            Type::Elaborated(..) | Type::IndexOperand(..) | Type::Con(..)
            | Type::Var(..) | Type::Unit(..) | Type::Num(..) | Type::StrLit(..) => {}
        }
        visit(self);
    }
}

fn visit_binder_types(binders: &mut [TypeBinder], visit: &mut impl FnMut(&mut Type)) {
    for binder in binders {
        if let Some(annotation) = &mut binder.ann { annotation.visit_mut(visit); }
    }
}

fn visit_obligation_types(obligations: &mut [Oblig], visit: &mut impl FnMut(&mut Type)) {
    for obligation in obligations {
        match obligation {
            Oblig::Class(constraint) => for ty in &mut constraint.args { ty.visit_mut(visit); },
            Oblig::Pred(ty) | Oblig::Preserves { pred: ty, .. } => ty.visit_mut(visit),
        }
    }
}

impl LocalDecl {
    fn visit_types_mut(&mut self, visit: &mut impl FnMut(&mut Type)) {
        match self {
            LocalDecl::Sig { ty, .. } => ty.visit_mut(visit),
            LocalDecl::Eq { body, .. } | LocalDecl::Bind { body, .. }
            | LocalDecl::Lazy { body, .. } => body.visit_types_mut(visit),
        }
    }
}

impl DoStmt {
    fn visit_types_mut(&mut self, visit: &mut impl FnMut(&mut Type)) {
        match self {
            DoStmt::Bind { term, .. } | DoStmt::Expr { term, .. } => term.visit_types_mut(visit),
            DoStmt::Let { decls, .. } => for declaration in decls { declaration.visit_types_mut(visit); },
        }
    }
}

impl Term {
    pub fn visit_types_mut(&mut self, visit: &mut impl FnMut(&mut Type)) {
        match self {
            Term::App(head, arguments, _) => {
                head.visit_types_mut(visit);
                for argument in arguments { argument.visit_types_mut(visit); }
            }
            Term::Lam(_, body, _) | Term::Neg(body, _) | Term::Proj(body, _, _)
            | Term::CpsWrap(body, _) | Term::Quote { body, .. }
            | Term::Splice { body, .. } => body.visit_types_mut(visit),
            Term::Let(declarations, body, _) | Term::Letrec(declarations, body, _) => {
                for declaration in declarations { declaration.visit_types_mut(visit); }
                body.visit_types_mut(visit);
            }
            Term::If { cond, then, els, .. } => {
                cond.visit_types_mut(visit);
                then.visit_types_mut(visit);
                els.visit_types_mut(visit);
            }
            Term::Case(scrutinee, alternatives, _) => {
                scrutinee.visit_types_mut(visit);
                for alternative in alternatives {
                    if let Some(guard) = &mut alternative.guard { guard.visit_types_mut(visit); }
                    alternative.body.visit_types_mut(visit);
                }
            }
            Term::Ann(body, annotation, _) => {
                body.visit_types_mut(visit);
                annotation.visit_mut(visit);
            }
            Term::Infix(terms, _, _) | Term::Tuple(terms, _) | Term::List(terms, _) => {
                for term in terms { term.visit_types_mut(visit); }
            }
            Term::Map(entries, _) => for (key, value) in entries {
                key.visit_types_mut(visit);
                value.visit_types_mut(visit);
            },
            Term::Range(first, second, last, _) => {
                first.visit_types_mut(visit);
                if let Some(second) = second { second.visit_types_mut(visit); }
                last.visit_types_mut(visit);
            }
            Term::Record(_, fields, _) => for (_, value) in fields { value.visit_types_mut(visit); },
            Term::Do(statements, _) => for statement in statements { statement.visit_types_mut(visit); },
            Term::Handle(body, handler, _) | Term::With { value: body, body: handler, .. } => {
                body.visit_types_mut(visit);
                handler.visit_types_mut(visit);
            }
            Term::WithRepr { ty, body, .. } => {
                ty.visit_mut(visit);
                body.visit_types_mut(visit);
            }
            Term::Handler(handler) => {
                if let Some(ty) = &mut handler.type_arg { ty.visit_mut(visit); }
                handler.ret_body.visit_types_mut(visit);
                for clause in &mut handler.clauses { clause.body.visit_types_mut(visit); }
            }
            Term::CapApply { head, supplies, .. } => {
                head.visit_types_mut(visit);
                for (_, value) in supplies { value.visit_types_mut(visit); }
            }
            Term::QuoteDecls { decls, .. } => for declaration in decls { declaration.visit_types_mut(visit); },
            Term::Forget { atoms, value, .. } => {
                for atom in atoms { atom.visit_mut(visit); }
                value.visit_types_mut(visit);
            }
            Term::Narrow { value, target, witness, .. } => {
                value.visit_types_mut(visit);
                target.visit_mut(visit);
                witness.visit_types_mut(visit);
            }
            Term::Var(..) | Term::Con(..) | Term::Int(..) | Term::Float(..) | Term::Str(..) | Term::Char(..)
            | Term::Sym(..) | Term::Unit(..) | Term::Hole(..) | Term::SeqOp(..)
            | Term::MacroCall { .. } | Term::SpliceHole { .. } => {}
        }
    }
}

impl Equation {
    pub(crate) fn terms(&self) -> impl Iterator<Item = &Term> {
        self.guard.iter().chain(std::iter::once(&self.body))
    }

    pub(crate) fn terms_mut(&mut self) -> impl Iterator<Item = &mut Term> {
        self.guard.iter_mut().chain(std::iter::once(&mut self.body))
    }

    fn visit_types_mut(&mut self, visit: &mut impl FnMut(&mut Type)) {
        for term in self.terms_mut() { term.visit_types_mut(visit); }
        for declaration in &mut self.locals { declaration.visit_types_mut(visit); }
    }
}

impl Decl {
    pub fn visit_types_mut(&mut self, visit: &mut impl FnMut(&mut Type)) {
        match self {
            Decl::Signature(signature) => {
                visit_binder_types(&mut signature.params, visit);
                for declaration in &mut signature.member_decls { declaration.visit_types_mut(visit); }
                for (_, ty) in signature.methods.iter_mut().chain(&mut signature.laws) { ty.visit_mut(visit); }
                for equation in &mut signature.defaults { equation.visit_types_mut(visit); }
            }
            Decl::Instance(instance) => {
                visit_obligation_types(&mut instance.ctx, visit);
                instance.target.visit_mut(visit);
                for equation in &mut instance.methods { equation.visit_types_mut(visit); }
                for (_, ty) in &mut instance.method_sigs { ty.visit_mut(visit); }
                for b in &mut instance.repr_builders { b.body.visit_types_mut(visit); }
                for j in &mut instance.repr_justifies { j.proof.visit_types_mut(visit); }
                for s in &mut instance.repr_specializes {
                    s.rhs.visit_types_mut(visit);
                    if let Some(j) = &mut s.justify { j.visit_types_mut(visit); }
                }
            }
            Decl::Data(data) => {
                visit_binder_types(&mut data.params, visit);
                for constructor in &mut data.ctors { constructor.ty.visit_mut(visit); }
            }
            Decl::Record(record) | Decl::Codata(record) => {
                visit_binder_types(&mut record.params, visit);
                for field in &mut record.fields { field.ty.visit_mut(visit); }
            }
            Decl::ValueSig { ty, .. } => ty.visit_mut(visit),
            Decl::Equation { eq, .. } => std::sync::Arc::make_mut(eq).visit_types_mut(visit),
            Decl::NameSpliced { name_tm, inner } => {
                name_tm.visit_types_mut(visit);
                inner.visit_types_mut(visit);
            }
            Decl::Foreign(foreign) => foreign.ty.visit_mut(visit),
            Decl::Static(st) => st.ty.visit_mut(visit),
            Decl::Prim(primitive) => {
                primitive.ty.visit_mut(visit);
                if let Some(spec) = &mut primitive.spec { spec.visit_types_mut(visit); }
                for body in &mut primitive.bodies {
                    for condition in &mut body.when { condition.visit_types_mut(visit); }
                    if let Some(evidence) = &mut body.justify { evidence.visit_types_mut(visit); }
                    for usage in &mut body.uses { usage.ty.visit_mut(visit); }
                }
            }
            Decl::Refine(refinement) => {
                visit_binder_types(&mut refinement.params, visit);
                refinement.base.visit_mut(visit);
                refinement.pred.visit_mut(visit);
            }
            Decl::Prop(prop) => {
                visit_binder_types(&mut prop.params, visit);
                prop.body.visit_mut(visit);
            }
            Decl::TypeFamily(tf) => {
                visit_binder_types(&mut tf.params, visit);
                if let Some(rk) = &mut tf.return_kind {
                    rk.visit_mut(visit);
                }
                for eq in &mut tf.eqs {
                    for arg in &mut eq.lhs_args {
                        arg.visit_mut(visit);
                    }
                    eq.rhs.visit_mut(visit);
                }
            }
            Decl::TypeInstance(ti) => {
                for arg in &mut ti.lhs_args {
                    arg.visit_mut(visit);
                }
                ti.rhs.visit_mut(visit);
            }
            Decl::DataFamily(df) => {
                visit_binder_types(&mut df.params, visit);
            }
            Decl::DataInstance(di) => {
                for arg in &mut di.lhs_args {
                    arg.visit_mut(visit);
                }
                for ctor in &mut di.ctors {
                    ctor.ty.visit_mut(visit);
                }
            }
            Decl::OpaqueType(opaque) => {
                visit_binder_types(&mut opaque.params, visit);
                opaque.kind.visit_mut(visit);
            }
            Decl::Effect(effect) => for (_, ty) in &mut effect.ops { ty.visit_mut(visit); },
            Decl::Attributed { inner, .. } => inner.visit_types_mut(visit),
            Decl::Conditional { when, inner } => {
                for clause in when { clause.visit_types_mut(visit); }
                inner.visit_types_mut(visit);
            }
            Decl::Generate { stmts, .. } => for statement in stmts { statement.visit_types_mut(visit); },
            Decl::Rewrite(rewrite) => {
                visit_binder_types(&mut rewrite.binders, visit);
                visit_obligation_types(&mut rewrite.ctx, visit);
                rewrite.match_tm.visit_types_mut(visit);
                rewrite.replace_tm.visit_types_mut(visit);
                if let Some(condition) = &mut rewrite.require { condition.visit_types_mut(visit); }
                rewrite.justify.visit_types_mut(visit);
            }
            Decl::Upgrade(upgrade) => {
                if let Some(migration) = &mut upgrade.migrate { migration.visit_types_mut(visit); }
                if let Some(relation) = &mut upgrade.related { relation.visit_types_mut(visit); }
            }
            Decl::Machine(machine) => {
                visit(&mut machine.state);
                machine.init.visit_types_mut(visit);
                if let Some(obs) = &mut machine.observe { obs.visit_types_mut(visit); }
            }
            Decl::Refines(refines) => {
                refines.view.visit_types_mut(visit);
                if let Some(m) = &mut refines.measure { m.visit_types_mut(visit); }
            }
            Decl::Contract(contract) => for clause in &mut contract.clauses {
                match clause {
                    ContractClause::Formula { body, .. } | ContractClause::AssumeProp { body } => body.visit_types_mut(visit),
                    ContractClause::LeadsTo { from, to, .. } => {
                        from.visit_types_mut(visit);
                        to.visit_types_mut(visit);
                    }
                    ContractClause::DeadlockFree { .. }
                    | ContractClause::AssumeNamed { .. }
                    | ContractClause::AssumeFair { .. } => {}
                }
            },
            Decl::Import(..) | Decl::ImportData(..) | Decl::Export(..) | Decl::Fixity(..) => {}
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Assoc {
    Left,
    Right,
    None,
}

#[derive(Clone, Debug)]
pub struct FixityDecl {
    pub assoc: Assoc,
    pub prec: u8,
    pub ops: Vec<Name>,
    pub span: Span,
}

/// One static module argument in `import M (args) as N` (module
/// parameters as module arguments, A5): a named dictionary or top-level
/// value, or a literal. Arguments are static, so an instantiation is a
/// distinct compilation unit with a computed identity rather than a
/// runtime functor application.
#[derive(Clone, Debug)]
pub enum ModuleArg {
    /// A bare or qualified name: an `instance` (a signature dictionary) or
    /// a top-level value. `quals` is empty for a bare name.
    Name { quals: Vec<Name>, name: Name },
    Int(String, Span),
    Char(String, Span),
    Unit(Span),
}

impl ModuleArg {
    pub fn span(&self) -> Span {
        match self {
            ModuleArg::Name { name, .. } => name.span,
            ModuleArg::Int(_, s) | ModuleArg::Char(_, s) | ModuleArg::Unit(s) => *s,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Import {
    pub path: ConPath,
    pub alias: Option<Name>,
    /// `import stage M`: the module's executable generators (`stage`
    /// definitions and macros) become visible to this module's compile-time
    /// code; ordinary names stay invisible (modules specification section 9).
    pub stage: bool,
    /// Instantiation arguments (`import M (args) as N`, module parameters
    /// as module arguments): non-empty means this import instantiates the
    /// parameterized module `path` at these static arguments, producing the
    /// unit named `alias`. Without arguments an import is the ordinary
    /// visibility form and `alias` is the module qualifier it is seen
    /// under (`import X as Y`, surface grammar local amendments section 11).
    pub args: Vec<ModuleArg>,
    /// `import X (a as b, c)`: the selected members under their imported
    /// names; empty selects the whole surface under its own names
    /// (surface grammar local amendments section 11).
    pub members: Vec<ImportMember>,
    /// `import X hiding (a, b)`: the whole surface except these names,
    /// which are then visible neither bare nor through the qualifier
    /// (surface grammar local amendments section 11). Never combined with
    /// a selection.
    pub hidden: Vec<Name>,
    /// `import X when <clause> ...`: the target conditions under which the
    /// import contributes (modules specification section 11). Empty for an
    /// unconditional import. Where a clause does not hold, the import
    /// contributes nothing at all: no names, no module dependency, nothing
    /// in the checked interface, and no effect on the check order.
    pub when: Vec<Term>,
    pub span: Span,
}

/// One selected member of `import X (a as b, c)` (surface grammar local
/// amendments section 11): the member's name in `X`, and the name it is
/// imported under (`None`: its own name).
#[derive(Clone, Debug)]
pub struct ImportMember {
    pub name: Name,
    pub as_name: Option<Name>,
}

/// `import data "config.json" as config` (surface grammar local
/// amendments section 11): the compile-time converted value of a
/// non-source file, bound under `name`; the extension selects the
/// converter.
#[derive(Clone, Debug)]
pub struct ImportData {
    pub file: String,
    pub name: Name,
    pub span: Span,
}

/// One `export` item (surface grammar local amendments section 11):
/// `name` (a name in this module's scope), `A.name` (the member `name`
/// imported from `A`), or `module A` (everything imported from `A`).
#[derive(Clone, Debug)]
pub enum ExportItem {
    Name(Name),
    /// `A.name`: exactly two segments.
    Member(ConPath),
    Module(Name),
}

/// An `export name, ...` declaration: when present, the module's export
/// surface is exactly the names its items resolve to; without one a
/// module exports its declared names as before and imports stay private
/// (surface grammar local amendments section 11).
#[derive(Clone, Debug)]
pub struct ExportDecl {
    pub items: Vec<ExportItem>,
    pub span: Span,
}

/// One typed module parameter (`module M (x :: T, ...) where`, modules
/// specification section 1): an ordinary binding in the module's scope,
/// provided at instantiation. A parameter whose type is a `signature`
/// application is a dictionary (the instantiator's explicit dictionary
/// selection); any other type is an ordinary value parameter.
#[derive(Clone, Debug)]
pub struct ParamDecl {
    pub name: Name,
    pub ty: Type,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct SigDecl {
    pub name: Name,
    /// Class parameters with optional kind binders, as in `signature
    /// Functor (f :: Type -> Type)` or `signature Functor F` (an
    /// un-annotated parameter's kind is inferred from the method types).
    pub params: Vec<TypeBinder>,
    /// Associated type members written inside the signature block:
    /// `opaque type T [params] :: Type` and `record`/`data` members
    /// (modules and compilation specification section 1; the foreign
    /// function interface specification's `opaque` resources). The
    /// declarations themselves are spliced ahead of the signature so the
    /// method types resolve them (decision D65).
    pub type_members: Vec<Name>,
    /// The member declarations to splice (emptied by the splice).
    pub member_decls: Vec<Decl>,
    pub methods: Vec<(Name, Type)>,
    /// Default equations for declared methods, in source order: an
    /// instance that does not define a method takes its default, checked
    /// at the instance's types as if the instance had written it.
    pub defaults: Vec<Equation>,
    /// `law name :: prop` members (primitive operations and inline
    /// target IR specification section 5): class laws stating the
    /// equations instances are checked against, citable as `justify`
    /// evidence by identity.
    pub laws: Vec<(Name, Type)>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct Equation {
    /// `#[...]` attributes on the function clause: between the function
    /// name and its first pattern (attribute annotations specification
    /// section 1.1).
    pub attrs: Vec<Attribute>,
    pub name: Name,
    pub pats: Vec<Pat>,
    pub guard: Option<Term>,
    pub body: Term,
    pub locals: Vec<LocalDecl>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct ReprBuilder {
    pub ctor: Name,
    pub pats: Vec<Pat>,
    pub body: Term,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum ReprJustifyTarget {
    Ctor(Name),
    View,
}

#[derive(Clone, Debug)]
pub struct ReprJustify {
    pub target: ReprJustifyTarget,
    pub pats: Vec<Pat>,
    pub proof: Term,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct ReprSpecialize {
    pub target: VarPath,
    pub pats: Vec<Pat>,
    pub rhs: Term,
    pub justify: Option<Term>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct InstDecl {
    pub implicit: bool,
    pub name: Name,
    /// Type parameters, as in `instance Add_T a :: ...`.
    pub params: Vec<Name>,
    pub ctx: Vec<Oblig>,
    pub target: Type,
    pub methods: Vec<Equation>,
    /// Method signatures restating a class method at this instance with
    /// refinement obligations over the method's own arguments
    /// (`(-) :: using (y <= x) => (x :: Nat) -> (y :: Nat) -> Nat`):
    /// a precondition only this instance has, discharged at every
    /// direct application of the method.
    pub method_sigs: Vec<(Name, Type)>,
    /// Constructor builders in a `Represent` instance (`Nil = ...`, `Cons b bs = ...`).
    pub repr_builders: Vec<ReprBuilder>,
    /// Mandatory isomorphism justification clauses in a `Represent` instance
    /// (`justify Nil = ...`, `justify Cons b bs = ...`, `justify view xs = ...`).
    pub repr_justifies: Vec<ReprJustify>,
    /// Fast-path function specializations in a `Represent` instance
    /// (`specialize length = bit-list-length justify ...`).
    pub repr_specializes: Vec<ReprSpecialize>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct CtorDecl {
    /// `#[...]` attributes on the constructor declaration (attribute
    /// annotations specification section 1.1).
    pub attrs: Vec<Attribute>,
    pub name: Name,
    pub ty: Type,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct DataDecl {
    pub name: Name,
    /// Parameters with optional kind annotations, as in
    /// `data Vec (n :: Nat) (a :: Type) where`; an annotated parameter's
    /// kind decides whether it is a type parameter or an index value.
    pub params: Vec<TypeBinder>,
    /// True when declared with `:: Prop` (an inductive proposition family).
    pub is_prop: bool,
    pub ctors: Vec<CtorDecl>,
    /// Optional `deriving (Generic, ToJSON, FromJSON, ...)` class list.
    pub deriving: Vec<ConPath>,
    pub span: Span,
}

/// `prop Name (x :: T) ... = P`: a named proposition / predicate definition
/// in `Prop`, unfoldable in proofs via `unfold` / `simp`.
#[derive(Clone, Debug)]
pub struct PropDecl {
    pub name: Name,
    pub params: Vec<TypeBinder>,
    pub body: Type,
    pub span: Span,
}

/// One `field :: T` entry of a `record` declaration.
#[derive(Clone, Debug)]
pub struct FieldDecl {
    /// `#[...]` attributes on the field: both the declaration position
    /// (before `field`) and the type position (before `T`, where a
    /// representation attribute applies; attribute annotations
    /// specification sections 1.1 and 4).
    pub attrs: Vec<Attribute>,
    pub name: Name,
    pub ty: Type,
    /// `erased` fields are evidence: present in the type, absent from the
    /// runtime representation (core specification section 3).
    pub erased: bool,
    pub span: Span,
}

/// `record R params where { field :: T, ... }`, a single-constructor product.
#[derive(Clone, Debug)]
pub struct RecordDecl {
    pub name: Name,
    pub params: Vec<TypeBinder>,
    pub fields: Vec<FieldDecl>,
    /// Optional `deriving (Generic, ToJSON, FromJSON, ...)` class list.
    pub deriving: Vec<ConPath>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct ForeignDecl {
    pub is_import: bool,
    /// `"ccall"` or `"component"`.
    pub abi: String,
    pub symbol: String,
    pub name: Name,
    pub ty: Type,
    pub span: Span,
}

/// One `uses` entry of a `prim` body (primitive operations and inline
/// target IR specification section 4): a full foreign binding contract
/// for a symbol the inline fragment may reference, recorded like a
/// foreign import.
#[derive(Clone, Debug)]
pub struct PrimUse {
    pub name: Name,
    pub ty: Type,
    pub span: Span,
}

/// One target-IR body of a `prim` declaration (primitive operations
/// and inline target IR specification section 2):
/// `family { fragment } [when atom]... [justify e] [uses ...] [immarg
/// ...]`. The fragment is the family's raw text payload, kept verbatim
/// for round-tripping and provenance; `immarg` lists the parameter
/// indices (from 0) the body requires as compile-time immediates
/// (`llvm-contract-attributes.md`: shift amounts, SIMD lane indices).
#[derive(Clone, Debug)]
pub struct PrimBody {
    /// The target-IR family: `llvm`, `wasm`, `asm`, `clr`, `jvm`, or a
    /// user family name (rejected when unregistered).
    pub family: Name,
    /// The family's inline fragment, verbatim.
    pub fragment: String,
    /// The fragment's own span (the open brace's).
    pub fragment_span: Span,
    /// `when atom` clauses: the conditions scoping the body, a
    /// conjunction of atoms over the compile target profile (primitive
    /// operations and inline target IR specification sections 2 and 13).
    /// The body applies where every atom holds; an empty list is the
    /// baseline body.
    pub when: Vec<Term>,
    /// `justify e`: evidence that the body implements the declared
    /// type's mathematical meaning (specification section 5).
    pub justify: Option<Term>,
    /// `uses ...`: the external symbols the fragment may reference.
    pub uses: Vec<PrimUse>,
    /// `immarg ...`: immediate parameter indices with their spans.
    pub immarg: Vec<(u64, Span)>,
    /// `unsafe`: containment cannot verify this body's effects (an asm
    /// template, a body calling through `uses` into opaque code), so its
    /// declared effect row is trusted, not verified, and the trust is
    /// recorded as an assumption (primitive operations and inline
    /// target IR specification section 4).
    pub unverified: bool,
    pub span: Span,
}

/// `prim name :: type where { target_body ... }` (primitive operations
/// and inline target IR specification section 2): a primitive
/// operation with inline target-IR bodies. A `prim` name is a
/// module-level value like any other.
#[derive(Clone, Debug)]
pub struct PrimDecl {
    pub name: Name,
    pub ty: Type,
    /// Optional mathematical specification (`spec <expr>` before `where`),
    /// stating the pure functional meaning every target-IR body must refine.
    pub spec: Option<Term>,
    pub bodies: Vec<PrimBody>,
    pub span: Span,
}

/// `opaque type T [params] :: Type`: an abstract foreign resource
/// (foreign function interface specification section 2). Values of the
/// type arise only from foreign calls; there are no constructors and no
/// layout projection.
#[derive(Clone, Debug)]
pub struct OpaqueTypeDecl {
    pub name: Name,
    pub params: Vec<TypeBinder>,
    pub kind: Type,
    pub span: Span,
}

/// `type R params = refine (x :: T) with p` (refinement types design):
/// the refinement `R` of the container `T` by the decidable predicate
/// `p` over the refined binder `x`. The runtime representation IS the
/// container: the witness is `Prop`-erased (D31), construction
/// discharges `p` explicitly in the `Dec`/`decide` world, and the
/// container's instances transfer exactly when their methods preserve
/// `p` (checked by the P18 law layer).
#[derive(Clone, Debug)]
pub struct RefineDecl {
    pub name: Name,
    /// The refinement's type parameters (`type NonEmpty a = ...`'s `a`).
    pub params: Vec<TypeBinder>,
    /// The refined binder (`refine (xs :: List a) with NotNull xs`'s
    /// `xs`): the value the predicate speaks about.
    pub binder: Name,
    /// The container type.
    pub base: Type,
    /// The decidable predicate over the binder.
    pub pred: Type,
    pub span: Span,
}

/// One equation of a closed type family: `Family pat1 ... patN = rhs`.
#[derive(Clone, Debug)]
pub struct TypeFamilyEq {
    pub head: Name,
    pub lhs_args: Vec<Type>,
    pub rhs: Type,
    pub span: Span,
}

/// `type family Name params [:: Kind] [where { ... } | = rhs]`.
/// When `closed` is true, equations are tried in declaration order with
/// apartness checks; when false, the family is open and extended by
/// `type instance` declarations.
#[derive(Clone, Debug)]
pub struct TypeFamilyDecl {
    pub name: Name,
    pub params: Vec<TypeBinder>,
    pub return_kind: Option<Type>,
    pub closed: bool,
    pub eqs: Vec<TypeFamilyEq>,
    pub span: Span,
}

/// `type instance Family pat1 ... patN = rhs`: one equation for an open
/// type family.
#[derive(Clone, Debug)]
pub struct TypeInstanceDecl {
    pub family: ConPath,
    pub lhs_args: Vec<Type>,
    pub rhs: Type,
    pub span: Span,
}

/// `data family Name params [:: Type]`: an open indexed data family whose
/// constructors are populated by `data instance` declarations.
#[derive(Clone, Debug)]
pub struct DataFamilyDecl {
    pub name: Name,
    pub params: Vec<TypeBinder>,
    pub span: Span,
}

/// `data instance Family pat1 ... patN where { Ctor :: ... }`: one
/// constructor block extending an open `data family`.
#[derive(Clone, Debug)]
pub struct DataInstanceDecl {
    pub family: ConPath,
    pub lhs_args: Vec<Type>,
    pub ctors: Vec<CtorDecl>,
    pub span: Span,
}

/// `effect L params where { op :: ty, ... }`: a user-declared effect whose
/// operations are ordinary functions performing the label (design section
/// 2). `params` holds the effect's region parameter, if any.
#[derive(Clone, Debug)]
pub struct EffectDecl {
    pub name: Name,
    pub params: Vec<Name>,
    /// Optional explicit kind annotation per parameter (`"Region"` or `"Type"`).
    pub param_kinds: Vec<Option<String>>,
    pub ops: Vec<(Name, Type)>,
    /// Parallel to `ops`: `true` iff the operation carries `#[multishot]`.
    pub op_multishot: Vec<bool>,
    pub span: Span,
}

/// `rewrite name forall binders. [using (ctx)] where { match e; replace e;
/// [require e]; justify e }`, and its `target rewrite` form (modules and
/// compilation specification section 5; platform proofs and SIMD
/// specification section 3). `match`/`replace` are the rule's pattern and
/// template terms, `require` its applicability condition (the target
/// rule's operational evidence), and `justify` its checked evidence under
/// the rule's semantic relation.
#[derive(Clone, Debug)]
pub struct RewriteDecl {
    /// `target rewrite`: parameterized by a target capability (modules
    /// specification section 13).
    pub target: bool,
    pub name: Name,
    pub binders: Vec<TypeBinder>,
    /// `using (...)` context: the evidence the rule's template may use.
    pub ctx: Vec<Oblig>,
    pub match_tm: Term,
    pub replace_tm: Term,
    pub require: Option<Term>,
    pub justify: Term,
    pub span: Span,
}

/// `upgrade Old to New where { migrate = e; [related = e] }`: the state
/// migration evidence for evolving record `Old` into record `New`
/// (runtime evolution specification section 3). `migrate` is the checked
/// migration function `Old %1 -> New` (the field mapping it induces is
/// verified against the two records' field tables). `related` optionally
/// records the state relation. A block without `migrate` declares a
/// record view instead: a compatible (additive) evolution admitted
/// without a migration, where added fields stay distinguishable from
/// missing fields under the view (runtime evolution section 2).
#[derive(Clone, Debug)]
pub struct UpgradeDecl {
    pub old: ConPath,
    pub new: ConPath,
    /// The migration function `Old %1 -> New`, when this is a migration.
    pub migrate: Option<Term>,
    /// Optional reverse migration function `New %1 -> Old` authorizing rollback.
    pub rollback: Option<Term>,
    /// The state relation evidence, when supplied.
    pub related: Option<Term>,
    /// Optional activation strategy (`"drain"`, `"coexist"`, or `"checkpoint"`).
    pub strategy: Option<String>,
    pub span: Span,
}

/// The temporal kind a contract claims (core specification section 10:
/// the language distinguishes safety, liveness, recurrence and
/// stability).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContractKind {
    /// `safety`: something bad never happens. `always (P)`: the
    /// invariant P holds at every step of the definition's transitions.
    Safety,
    /// `liveness`: something good eventually happens. `eventually (Q)`.
    Liveness,
    /// `recurrence`: a state recurs. `recur (P)`: P is re-established at
    /// every cycle of the definition's recursion.
    Recurrence,
    /// `stability`: a fact once true stays true. `stable (P)`: P
    /// survives the definition's transitions.
    Stability,
}

impl ContractKind {
    /// The kind's keyword, as written.
    pub fn keyword(self) -> &'static str {
        match self {
            ContractKind::Safety => "safety",
            ContractKind::Liveness => "liveness",
            ContractKind::Recurrence => "recurrence",
            ContractKind::Stability => "stability",
        }
    }

    /// The formula operator the kind states (the notation of core
    /// specification section 10: `always (P)`, `eventually (Q)`, and
    /// the recurrence and stability spellings).
    pub fn operator(self) -> &'static str {
        match self {
            ContractKind::Safety => "always",
            ContractKind::Liveness => "eventually",
            ContractKind::Recurrence => "recur",
            ContractKind::Stability => "stable",
        }
    }
}

/// One clause of a `contract` declaration's block (core specification
/// section 10): the temporal formula (its operator matching the
/// contract's kind), and the stated assumptions temporal contracts must
/// carry when they rely on the environment.
#[derive(Clone, Debug)]
pub enum ContractClause {
    /// The temporal formula: `<operator> = (P)`.
    Formula { op: Name, body: Term },
    /// `leads_to = (P) ~> (Q)`: TLA+ leads-to (`[](P => <>Q)`), stuttering-invariant.
    LeadsTo { op: Name, from: Term, to: Term },
    /// `deadlock_free = (True)`: every reachable state has at least one enabled transition.
    DeadlockFree { op: Name },
    /// `assume = (P)`: a stated assumed fact (a safety contract's
    /// establishment is one).
    AssumeProp { body: Term },
    /// `assume = "text"`: a stated environmental assumption (scheduler,
    /// dependency, crash, network, fairness).
    AssumeNamed { text: String, span: Span },
    /// `fair = [a, b]` / `strong_fair = [a]` / `fair_each = [a]` / `strong_fair_each = [a]`:
    /// action-level or per-instance weak/strong fairness assumptions.
    AssumeFair { strong: bool, per_instance: bool, actions: Vec<Name>, span: Span },
}

/// `machine Name where { state = StateTy; init = initExpr; actions = [a1, ...]; ... }`:
/// An explicit-state coalgebra (TLA+-like transition system) embedded in Cinch.
/// Its state is ordinary Cinch data (with refinements and `erased` ghost fields),
/// its transitions are ordinary Cinch functions, and it unfolds into a guarded `codata` process.
#[derive(Clone, Debug)]
pub struct MachineDecl {
    pub name: Name,
    pub state: Type,
    pub init: Term,
    pub actions: Vec<Name>,
    pub fair: Vec<Name>,
    pub strong_fair: Vec<Name>,
    pub fair_each: Vec<Name>,
    pub strong_fair_each: Vec<Name>,
    pub symmetry: Vec<ConPath>,
    pub max_states: Option<usize>,
    pub observe: Option<Term>,
    pub span: Span,
}

/// `refines Concrete Abstract where { view = f; [measure = rankFn] }`:
/// Checked stuttering-aware simulation refinement linking a concrete machine
/// to an abstract specification machine so implementation and model cannot drift.
#[derive(Clone, Debug)]
pub struct RefinesDecl {
    pub concrete: Name,
    pub abstract_target: Name,
    pub view: Term,
    pub measure: Option<Term>,
    pub span: Span,
}

/// `contract <kind> <name> for <def> where { ... }`: a temporal contract
/// over a definition (core specification section 10). The contract
/// claims one temporal formula about the named definition's state
/// transitions and states the assumptions it relies upon; it is
/// verified with the definition's elaboration where decidable and
/// refused by name where not.
#[derive(Clone, Debug)]
pub struct ContractDecl {
    pub kind: ContractKind,
    /// The contract's own name (the report and manifest name it).
    pub name: Name,
    /// The definition the contract names, in the contract's module.
    pub target: Name,
    pub clauses: Vec<ContractClause>,
    pub span: Span,
}

/// `#[static_mut]` / `#[thread_local]` `static name :: Type`:
/// a zero-initialized POD static or thread-local storage binding whose
/// checked accessor has type `Unit ->{Global|ThreadAffine} RawPtr Type`.
#[derive(Clone, Debug)]
pub struct StaticDecl {
    pub name: Name,
    pub ty: Type,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum Decl {
    Import(Import),
    /// `import data "f.ext" as x` (surface grammar local amendments
    /// section 11): a non-source file's converted value.
    ImportData(ImportData),
    /// `export name, ...` (surface grammar local amendments section 11).
    Export(ExportDecl),
    Signature(SigDecl),
    Instance(InstDecl),
    Data(DataDecl),
    Record(RecordDecl),
    /// `codata C params where { obs :: T, ... }`: a coinductive type of
    /// observations (codata and guardedness design, section 2). The shape
    /// is a record declaration, but construction is the observed record
    /// form and elimination is observation only.
    Codata(RecordDecl),
    /// `name :: ty` (with optional unsupported modifier in `modifier`).
    ValueSig {
        name: Name,
        modifier: Option<Name>,
        /// Attribute names a `macro` signature declares as its own
        /// (`macro name attributes (codec, ...) :: ty`; attribute
        /// annotations specification section 6).
        owned_attrs: Vec<Name>,
        ty: Type,
        span: Span,
    },
    Equation { modifier: Option<Name>, eq: std::sync::Arc<Equation> },
    /// A declaration whose name is computed: `$( e ) :: ty` and
    /// `$( e ) pats = body` inside a `quoteDecls` template (D46 name
    /// splices). The name-producing term is a template hole; at splice
    /// time its `Name`/`Sym`/name-quote value names `inner`, whose own
    /// name slot is a placeholder until then. Outside a template a name
    /// splice is refused.
    NameSpliced { name_tm: Box<Term>, inner: Box<Decl> },
    Foreign(ForeignDecl),
    /// `#[static_mut]` / `#[thread_local]` `static name :: Type`.
    Static(StaticDecl),
    /// `prim name :: type where { target_body ... }` (primitive
    /// operations and inline target IR specification section 2): a
    /// primitive operation with inline target-IR bodies.
    Prim(PrimDecl),
    /// `type R params = refine (x :: T) with p` (refinement types
    /// design): a refinement of a container by a decidable predicate.
    Refine(RefineDecl),
    /// `prop Name (x :: T) ... = P`: a named user-defined proposition.
    Prop(PropDecl),
    /// `type family F params [:: Kind] [where { ... } | = rhs]`.
    TypeFamily(TypeFamilyDecl),
    /// `type instance F pat1 ... = rhs`.
    TypeInstance(TypeInstanceDecl),
    /// `data family D params`.
    DataFamily(DataFamilyDecl),
    /// `data instance D pat1 ... where { Ctor :: ... }`.
    DataInstance(DataInstanceDecl),
    /// `opaque type T [params] :: Type` (foreign function interface
    /// specification section 2).
    OpaqueType(OpaqueTypeDecl),
    Fixity(FixityDecl),
    Effect(EffectDecl),
    /// `#[...]`-prefixed declaration: the attributes annotate `inner`
    /// (attribute annotations specification section 1.1).
    Attributed { attrs: Vec<Attribute>, inner: Box<Decl> },
    /// `when <clause> ... <declaration>`: the declaration exists only on
    /// the targets its condition selects (modules specification section
    /// 11). Where a clause does not hold the name is absent from the
    /// interface, from the module's exports and from code generation;
    /// where it holds the declaration is exactly the one it wraps. Two
    /// declarations of one name are accepted only when no target profile
    /// can satisfy both conditions.
    Conditional { when: Vec<Term>, inner: Box<Decl> },
    /// `generate do { stmts }`: a compile-time generator (modules
    /// specification section 10).
    Generate { stmts: Vec<DoStmt>, span: Span },
    /// A verified rewrite rule (modules and compilation specification
    /// section 5), or its `target rewrite` form (platform proofs and SIMD
    /// specification section 3).
    Rewrite(RewriteDecl),
    /// `upgrade Old to New where { migrate = e; [related = e] }`: the
    /// state migration for evolving record `Old` into record `New`
    /// (runtime evolution specification section 3). `migrate` is the
    /// migration function `Old %1 -> New`. A block that omits `migrate`
    /// is a record view: a compatible (additive) evolution admitted
    /// without a migration, whose added fields stay distinguishable from
    /// missing under the view (runtime evolution section 2; core rule).
    Upgrade(UpgradeDecl),
    /// `machine Name where { ... }`: explicit-state temporal coalgebra.
    Machine(MachineDecl),
    /// `refines Concrete Abstract where { view = ... }`: checked stuttering refinement.
    Refines(RefinesDecl),
    /// `contract <kind> <name> for <def> where { ... }`: a temporal
    /// contract over a definition (core specification section 10), one
    /// of safety, liveness, recurrence or stability.
    Contract(ContractDecl),
}

#[derive(Clone, Debug)]
pub struct Module {
    /// `#[...]` attributes before the `module` keyword (attribute
    /// annotations specification section 10: `#[profile "jpl"]` and
    /// `#[deny-warnings]` on a module header).
    pub attrs: Vec<Attribute>,
    pub name: Name,
    /// The parameter block of `module M (x :: T, ...) where` (module
    /// parameters as module arguments): ordinary bindings in the module
    /// scope, provided at instantiation. Empty for a plain module.
    pub params: Vec<ParamDecl>,
    pub imports: Vec<Import>,
    pub decls: Vec<Decl>,
    pub span: Span,
}

// ------------------------------------------------- staging: template hygiene

/// The namespace a top-level name resolves in: values (including
/// constructors and operators), or types.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RefKind {
    Value,
    Type,
    Effect,
}

/// A top-level name reference found by [`collect_term_refs`] or
/// [`collect_decl_refs`]: `quals` is the written module qualification (or
/// empty for a bare name).
#[derive(Clone, Debug)]
pub struct RefSite {
    pub kind: RefKind,
    pub quals: Vec<String>,
    pub name: String,
    pub span: Span,
}

/// Definition-site resolution of a bare name to its owning `(module,
/// name)`; `None` when the name does not resolve there.
pub type NameResolver<'a> = &'a dyn Fn(&RefSite) -> Option<(String, String)>;

fn ref_of_path(kind: RefKind, segments: &[Name], span: Span) -> RefSite {
    RefSite {
        kind,
        quals: segments[..segments.len().saturating_sub(1)]
            .iter()
            .map(|n| n.text.clone())
            .collect(),
        name: segments.last().map(|n| n.text.clone()).unwrap_or_default(),
        span,
    }
}

/// Every top-level name `t` references (module call graph and staging
/// dependency graph). Local binder occurrences are not references.
pub fn collect_term_refs(t: &Term, out: &mut Vec<RefSite>) {
    match t {
        Term::Var(p) => out.push(RefSite {
            kind: RefKind::Value,
            quals: p.quals.iter().map(|n| n.text.clone()).collect(),
            name: p.name.text.clone(),
            span: p.span(),
        }),
        Term::Con(p) => out.push(ref_of_path(RefKind::Value, &p.segments, p.span())),
        Term::Int(_, _)
        | Term::Float(_, _)
        | Term::Str(_, _)
        | Term::Char(_, _) | Term::Sym(_, _)
        | Term::Unit(_)
        | Term::Hole(_)
        | Term::SeqOp(_, _)
        | Term::SpliceHole { .. } => {}
        Term::App(f, args, _) => {
            collect_term_refs(f, out);
            for a in args {
                collect_term_refs(a, out);
            }
        }
        Term::Lam(_, body, _) => collect_term_refs(body, out),
        Term::Let(_, body, _) | Term::Letrec(_, body, _) => collect_term_refs(body, out),
        Term::If { cond, then, els, .. } => {
            collect_term_refs(cond, out);
            collect_term_refs(then, out);
            collect_term_refs(els, out);
        }
        Term::Case(s, alts, _) => {
            collect_term_refs(s, out);
            for alt in alts {
                if let Some(g) = &alt.guard {
                    collect_term_refs(g, out);
                }
                collect_term_refs(&alt.body, out);
            }
        }
        Term::Ann(e, _, _) => collect_term_refs(e, out),
        Term::Forget { value, .. } => collect_term_refs(value, out),
        Term::Narrow { value, witness, .. } => {
            collect_term_refs(value, out);
            collect_term_refs(witness, out);
        }
        Term::Infix(ts, _, _) => {
            for x in ts {
                collect_term_refs(x, out);
            }
        }
        Term::Neg(e, _) => collect_term_refs(e, out),
        Term::Tuple(ts, _) | Term::List(ts, _) => {
            for x in ts {
                collect_term_refs(x, out);
            }
        }
        Term::Map(kvs, _) => {
            for (k, v) in kvs {
                collect_term_refs(k, out);
                collect_term_refs(v, out);
            }
        }
        Term::Range(start, step, end, _) => {
            collect_term_refs(start, out);
            if let Some(s) = step {
                collect_term_refs(s, out);
            }
            collect_term_refs(end, out);
        }
        Term::Proj(e, _, _) => collect_term_refs(e, out),
        Term::Record(p, fields, _) => {
            out.push(ref_of_path(RefKind::Value, &p.segments, p.span()));
            for (_, e) in fields {
                collect_term_refs(e, out);
            }
        }
        Term::Do(stmts, _) => {
            for s in stmts {
                match s {
                    DoStmt::Bind { term, .. } | DoStmt::Expr { term, .. } => {
                        collect_term_refs(term, out)
                    }
                    DoStmt::Let { decls, .. } => {
                        for decl in decls {
                            collect_local_refs(decl, out)
                        }
                    }
                }
            }
        }
        Term::Handle(e, h, _) => {
            collect_term_refs(e, out);
            collect_term_refs(h, out);
        }
        Term::Handler(h) => {
            out.push(ref_of_path(RefKind::Effect, &h.effect.segments, h.effect.span()));
            if let Some(ty) = &h.type_arg { collect_type_refs(ty, out); }
            collect_term_refs(&h.ret_body, out);
            for c in &h.clauses {
                collect_term_refs(&c.body, out);
            }
        }
        Term::With { value, body, .. } => {
            collect_term_refs(value, out);
            collect_term_refs(body, out);
        }
        Term::WithRepr { ty, inst, body, .. } => {
            collect_type_refs(ty, out);
            out.push(ref_of_path(RefKind::Value, &inst.segments, inst.span()));
            collect_term_refs(body, out);
        }
        Term::CapApply { head, supplies, .. } => {
            collect_term_refs(head, out);
            for (_, e) in supplies {
                collect_term_refs(e, out);
            }
        }
        Term::CpsWrap(e, _) => collect_term_refs(e, out),
        Term::Quote { body, .. } => collect_term_refs(body, out),
        Term::QuoteDecls { decls, .. } => {
            for d in decls {
                collect_decl_refs(d, out);
            }
        }
        Term::Splice { body, .. } => collect_term_refs(body, out),
        Term::MacroCall { path, .. } => out.push(RefSite {
            kind: RefKind::Value,
            quals: path.quals.iter().map(|n| n.text.clone()).collect(),
            name: path.name.text.clone(),
            span: path.span(),
        }),
    }
}

fn collect_local_refs(d: &LocalDecl, out: &mut Vec<RefSite>) {
    match d {
        LocalDecl::Sig { ty, .. } => collect_type_refs(ty, out),
        LocalDecl::Eq { body, .. } | LocalDecl::Bind { body, .. } | LocalDecl::Lazy { body, .. } => {
            collect_term_refs(body, out)
        }
    }
}

/// Splice signature type members ahead of their signatures so the
/// method types resolve them (decision D65: associated type members are
/// declared in the enclosing scope; per-instance refinement belongs to
/// the module-packaging follow-up).
pub fn splice_sig_members(decls: Vec<Decl>) -> Vec<Decl> {
    let mut out = Vec::new();
    for d in decls {
        match d {
            Decl::Signature(mut s) => {
                let mut members = std::mem::take(&mut s.member_decls);
                out.append(&mut members);
                out.push(Decl::Signature(s));
            }
            Decl::Attributed { attrs, inner } => {
                let mut inner = *inner;
                if let Decl::Signature(s) = &mut inner {
                    let mut members = std::mem::take(&mut s.member_decls);
                    out.append(&mut members);
                }
                out.push(Decl::Attributed { attrs, inner: Box::new(inner) });
            }
            other => out.push(other),
        }
    }
    out
}

/// Every top-level name a declaration references. A temporal contract's
/// formula is specification notation over the named definition's
/// parameters (core specification section 10): erased, so it adds no
/// call-graph reference.
pub fn collect_decl_refs(d: &Decl, out: &mut Vec<RefSite>) {
    match d {
        Decl::Import(_)
        | Decl::ImportData(_)
        | Decl::Export(_)
        | Decl::Fixity(_)
        | Decl::OpaqueType(_)
        | Decl::Foreign(_)
        | Decl::Static(_) => {}
        Decl::Contract(c) => {
            out.push(RefSite {
                kind: RefKind::Value,
                quals: Vec::new(),
                name: c.target.text.clone(),
                span: c.target.span,
            });
            for clause in &c.clauses {
                match clause {
                    ContractClause::Formula { body, .. } | ContractClause::AssumeProp { body } => {
                        collect_term_refs(body, out);
                    }
                    ContractClause::LeadsTo { from, to, .. } => {
                        collect_term_refs(from, out);
                        collect_term_refs(to, out);
                    }
                    ContractClause::AssumeFair { actions, .. } => {
                        for a in actions {
                            out.push(RefSite {
                                kind: RefKind::Value,
                                quals: Vec::new(),
                                name: a.text.clone(),
                                span: a.span,
                            });
                        }
                    }
                    ContractClause::DeadlockFree { .. } | ContractClause::AssumeNamed { .. } => {}
                }
            }
        }
        Decl::Machine(m) => {
            collect_type_refs(&m.state, out);
            collect_term_refs(&m.init, out);
            for a in &m.actions {
                out.push(RefSite {
                    kind: RefKind::Value,
                    quals: Vec::new(),
                    name: a.text.clone(),
                    span: a.span,
                });
            }
            for a in &m.fair {
                out.push(RefSite {
                    kind: RefKind::Value,
                    quals: Vec::new(),
                    name: a.text.clone(),
                    span: a.span,
                });
            }
            for a in &m.strong_fair {
                out.push(RefSite {
                    kind: RefKind::Value,
                    quals: Vec::new(),
                    name: a.text.clone(),
                    span: a.span,
                });
            }
            for a in &m.fair_each {
                out.push(RefSite {
                    kind: RefKind::Value,
                    quals: Vec::new(),
                    name: a.text.clone(),
                    span: a.span,
                });
            }
            for a in &m.strong_fair_each {
                out.push(RefSite {
                    kind: RefKind::Value,
                    quals: Vec::new(),
                    name: a.text.clone(),
                    span: a.span,
                });
            }
            for sym in &m.symmetry {
                out.push(ref_of_path(RefKind::Type, &sym.segments, sym.span()));
            }
            if let Some(obs) = &m.observe {
                collect_term_refs(obs, out);
            }
        }
        Decl::Refines(r) => {
            out.push(RefSite {
                kind: RefKind::Value,
                quals: Vec::new(),
                name: r.concrete.text.clone(),
                span: r.concrete.span,
            });
            out.push(RefSite {
                kind: RefKind::Value,
                quals: Vec::new(),
                name: r.abstract_target.text.clone(),
                span: r.abstract_target.span,
            });
            collect_term_refs(&r.view, out);
            if let Some(m) = &r.measure {
                collect_term_refs(m, out);
            }
        }
        Decl::Attributed { inner, .. } => collect_decl_refs(inner, out),
        Decl::Conditional { when, inner } => {
            for clause in when { collect_term_refs(clause, out); }
            collect_decl_refs(inner, out);
        }
        Decl::NameSpliced { name_tm, inner } => {
            collect_term_refs(name_tm, out);
            collect_decl_refs(inner, out);
        }
        Decl::Generate { stmts, .. } => {
            for s in stmts {
                match s {
                    DoStmt::Bind { term, .. } | DoStmt::Expr { term, .. } => {
                        collect_term_refs(term, out)
                    }
                    DoStmt::Let { decls, .. } => {
                        for decl in decls {
                            collect_local_refs(decl, out)
                        }
                    }
                }
            }
        }
        Decl::Rewrite(r) => {
            for b in &r.binders {
                if let Some(ann) = &b.ann {
                    collect_type_refs(ann, out);
                }
            }
            for c in &r.ctx {
                match c {
                    Oblig::Class(c) => {
                        out.push(ref_of_path(RefKind::Type, &c.class.segments, c.span));
                        for a in &c.args {
                            collect_type_refs(a, out);
                        }
                    }
                    Oblig::Pred(t) => collect_type_refs(t, out),
                    Oblig::Preserves { pred, .. } => collect_type_refs(pred, out),
                }
            }
            collect_term_refs(&r.match_tm, out);
            collect_term_refs(&r.replace_tm, out);
            if let Some(req) = &r.require {
                collect_term_refs(req, out);
            }
            collect_term_refs(&r.justify, out);
        }
        Decl::Upgrade(u) => {
            out.push(ref_of_path(RefKind::Type, &u.old.segments, u.old.span()));
            out.push(ref_of_path(RefKind::Type, &u.new.segments, u.new.span()));
            if let Some(m) = &u.migrate {
                collect_term_refs(m, out);
            }
            if let Some(rb) = &u.rollback {
                collect_term_refs(rb, out);
            }
            if let Some(r) = &u.related {
                collect_term_refs(r, out);
            }
        }
        Decl::Signature(s) => {
            for (_, ty) in &s.methods {
                collect_type_refs(ty, out);
            }
            for eq in &s.defaults {
                for term in eq.terms() { collect_term_refs(term, out); }
                for l in &eq.locals {
                    collect_local_refs(l, out);
                }
            }
            for (_, ty) in &s.laws {
                collect_type_refs(ty, out);
            }
        }
        Decl::Prim(p) => {
            collect_type_refs(&p.ty, out);
            if let Some(s) = &p.spec {
                collect_term_refs(s, out);
            }
            for b in &p.bodies {
                for w in &b.when {
                    collect_term_refs(w, out);
                }
                if let Some(j) = &b.justify {
                    collect_term_refs(j, out);
                }
                for u in &b.uses {
                    collect_type_refs(&u.ty, out);
                }
            }
        }
        Decl::Instance(i) => {
            collect_type_refs(&i.target, out);
            for c in &i.ctx {
                match c {
                    Oblig::Class(c) => {
                        for a in &c.args {
                            collect_type_refs(a, out);
                        }
                    }
                    Oblig::Pred(t) => collect_type_refs(t, out),
                    Oblig::Preserves { pred, .. } => collect_type_refs(pred, out),
                }
            }
            for (_, t) in &i.method_sigs {
                collect_type_refs(t, out);
            }
            for m in &i.methods {
                for term in m.terms() { collect_term_refs(term, out); }
                for l in &m.locals {
                    collect_local_refs(l, out);
                }
            }
            for b in &i.repr_builders {
                collect_term_refs(&b.body, out);
            }
            for j in &i.repr_justifies {
                collect_term_refs(&j.proof, out);
            }
            for s in &i.repr_specializes {
                collect_term_refs(&s.rhs, out);
                if let Some(j) = &s.justify {
                    collect_term_refs(j, out);
                }
            }
        }
        Decl::Data(data) => {
            for c in &data.ctors {
                collect_type_refs(&c.ty, out);
            }
        }
        Decl::Refine(r) => {
            for b in &r.params {
                if let Some(ann) = &b.ann {
                    collect_type_refs(ann, out);
                }
            }
            collect_type_refs(&r.base, out);
            collect_type_refs(&r.pred, out);
        }
        Decl::Prop(p) => {
            for b in &p.params {
                if let Some(ann) = &b.ann {
                    collect_type_refs(ann, out);
                }
            }
            collect_type_refs(&p.body, out);
        }
        Decl::TypeFamily(tf) => {
            for b in &tf.params {
                if let Some(ann) = &b.ann {
                    collect_type_refs(ann, out);
                }
            }
            if let Some(rk) = &tf.return_kind {
                collect_type_refs(rk, out);
            }
            for eq in &tf.eqs {
                for arg in &eq.lhs_args {
                    collect_type_refs(arg, out);
                }
                collect_type_refs(&eq.rhs, out);
            }
        }
        Decl::TypeInstance(ti) => {
            out.push(ref_of_path(RefKind::Type, &ti.family.segments, ti.family.span()));
            for arg in &ti.lhs_args {
                collect_type_refs(arg, out);
            }
            collect_type_refs(&ti.rhs, out);
        }
        Decl::DataFamily(df) => {
            for b in &df.params {
                if let Some(ann) = &b.ann {
                    collect_type_refs(ann, out);
                }
            }
        }
        Decl::DataInstance(di) => {
            out.push(ref_of_path(RefKind::Type, &di.family.segments, di.family.span()));
            for arg in &di.lhs_args {
                collect_type_refs(arg, out);
            }
            for c in &di.ctors {
                collect_type_refs(&c.ty, out);
            }
        }
        Decl::Record(r) | Decl::Codata(r) => {
            for f in &r.fields {
                collect_type_refs(&f.ty, out);
            }
        }
        Decl::Effect(e) => {
            for (_, ty) in &e.ops {
                collect_type_refs(ty, out);
            }
        }
        Decl::ValueSig { ty, .. } => collect_type_refs(ty, out),
        Decl::Equation { eq, .. } => collect_equation_refs(eq, out),
    }
}

pub(crate) fn collect_equation_refs(eq: &Equation, out: &mut Vec<RefSite>) {
    for term in eq.terms() {
        collect_term_refs(term, out);
    }
    for local in &eq.locals {
        collect_local_refs(local, out);
    }
}

/// Every top-level name a type references.
pub fn collect_type_refs(t: &Type, out: &mut Vec<RefSite>) {
    let row = match t {
        Type::AppRow(_, row, _) => Some(row.as_ref()),
        Type::Fun { eff, .. } | Type::DepFun(_, _, _, eff, _, _) => eff.as_deref(),
        _ => None,
    };
    if let Some(row) = row {
        for (label, _) in &row.labels { out.push(ref_of_path(RefKind::Effect, &label.segments, label.span())); }
    }
    match t {
        Type::Con(p, span) => out.push(ref_of_path(RefKind::Type, &p.segments, *span)),
        Type::Elaborated(_, _) | Type::IndexOperand(..) | Type::Var(_, _) | Type::Unit(_) | Type::Num(_, _) | Type::StrLit(_, _) => {}
        Type::App(a, b, _) | Type::IndexAnnotated(a, b, _) => {
            collect_type_refs(a, out);
            collect_type_refs(b, out);
        }
        Type::AppRow(a, _, _) => collect_type_refs(a, out),
        Type::Via(a, inst, _) => {
            collect_type_refs(a, out);
            out.push(ref_of_path(RefKind::Value, &inst.segments, inst.span()));
        }
        Type::Proj(a, _, _) => collect_type_refs(a, out),
        Type::Fun { arg, res, .. } => {
            collect_type_refs(arg, out);
            collect_type_refs(res, out);
        }
        Type::Forall(_, b, _) => collect_type_refs(b, out),
        Type::Lam(_, b, _) => collect_type_refs(b, out),
        Type::Using(cs, b, _) => {
            for c in cs {
                match c {
                    Oblig::Class(c) => {
                        out.push(ref_of_path(RefKind::Type, &c.class.segments, c.span));
                        for a in &c.args {
                            collect_type_refs(a, out);
                        }
                    }
                    Oblig::Pred(t) => collect_type_refs(t, out),
                    Oblig::Preserves { pred, .. } => collect_type_refs(pred, out),
                }
            }
            collect_type_refs(b, out);
        }
        Type::DepFun(_, a, _, _, b, _) => {
            collect_type_refs(a, out);
            collect_type_refs(b, out);
        }
        Type::Sigma(_, a, b, _) | Type::Exists(_, a, b, _) => {
            collect_type_refs(a, out);
            collect_type_refs(b, out);
        }
        Type::Tuple(ts, _) | Type::List(ts, _) => {
            for x in ts {
                collect_type_refs(x, out);
            }
        }
        Type::Infix(ts, _, _) => {
            for x in ts {
                collect_type_refs(x, out);
            }
        }
    }
}

// ------------------------------------------- staging: capture-avoiding templates

/// Hygiene context for rewriting one quotation or macro template (modules
/// specification section 8): generated binders are fresh by default, and
/// free top-level names resolve where the template was defined.
pub struct HygCx<'a> {
    /// Definition-site resolution of bare top-level names.
    pub resolve: NameResolver<'a>,
    /// Fresh name generation (one counter per expansion).
    pub fresh: &'a mut dyn FnMut(&str) -> String,
    /// Top-level names the template itself declares (`quoteDecls` items):
    /// references to them stay bare and bind the generated declarations.
    pub own_values: Vec<String>,
    pub own_types: Vec<String>,
    pub owned_declarations: Vec<(RefKind, Name)>,
}

#[derive(Clone, Default)]
pub struct HygScope {
    /// `(original, rewritten)` binders; references with handles match by
    /// identity, while unresolved source names use lexical shadowing.
    values: Vec<(Name, Name)>,
    types: Vec<(String, String)>,
    index_lambdas: Vec<LocalBinding>,
    capture: bool,
    source: bool,
    globals: Option<Arc<GlobalScope>>,
}

impl HygScope {
    pub fn new() -> HygScope {
        HygScope::default()
    }

    fn lookup_value(&self, n: &Name) -> Option<&Name> {
        if n.resolved_binding().is_some() || n.scoped_reference().is_some() || n.declaration_binding().is_some() { return None; }
        self.values.iter().rev().find(|(old, _)| match n.local_binding() {
            Some(key) => old.local_binding() == Some(key),
            None => old.text == n.text,
        }).map(|(_, new)| new)
    }

    fn bind_value(&mut self, old: &Name, new: &Name) {
        self.values.push((old.clone(), new.clone()));
    }

    pub(crate) fn capture(values: &[Name]) -> Self {
        Self { values: values.iter().map(|n| (n.clone(), n.clone())).collect(),
            types: Vec::new(), index_lambdas: Vec::new(), capture: true, source: false, globals: None }
    }
    fn lookup_type(&self, n: &str) -> Option<&str> {
        self.types.iter().rev().find(|(a, _)| a == n).map(|(_, b)| b.as_str())
    }

    fn scoped<T>(&mut self, apply: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        let values = self.values.len();
        let types = self.types.len();
        let index_lambdas = self.index_lambdas.len();
        let result = apply(self);
        self.values.truncate(values);
        self.types.truncate(types);
        self.index_lambdas.truncate(index_lambdas);
        result
    }
}

fn fresh_name(cx: &mut HygCx, base: &str) -> String {
    (cx.fresh)(base)
}

fn fresh_value_name(cx: &mut HygCx, sc: &HygScope, old: &Name) -> Name {
    if sc.capture {
        if old.local_binding().is_some() { return old.clone(); }
        return Name::bound(old.text.clone(), old.span, LocalBinding::fresh());
    }
    Name::bound(fresh_name(cx, &old.text), old.span, LocalBinding::fresh())
}

fn owned_declaration_name(cx: &HygCx, kind: RefKind, source: &Name) -> Option<Name> {
    let (_, declaration) = cx.owned_declarations.iter().rev()
        .find(|(namespace, name)| *namespace == kind && name.text == source.text)?;
    let mut name = declaration.with_declaration_binding(declaration.declaration_binding().unwrap().clone());
    name.span = source.span;
    Some(name)
}

pub(crate) fn builtin_syntax_form(name: &str) -> bool {
    matches!(
        name,
        "delay" | "force" | "demand" | "copyOut" | "borrow" | "mutBorrow" | "refSet" | "decide" | "ignore" | "unrefine"
            | "laterPure" | "laterAp" | "laterFix" | "forceClock"
            | "withLocal" | "with-local"
            | "refAsPtr" | "ref-as-ptr" | "mutAsPtr" | "mut-as-ptr"
            | "fixedArrayRepeat" | "fixed-array-repeat"
            | "fixedArrayGet" | "fixed-array-get"
            | "fixedArraySet" | "fixed-array-set"
            | "fixedArrayRef" | "fixed-array-ref"
            | "fixedArrayMut" | "fixed-array-mut"
            | "fixedArrayLen" | "fixed-array-len"
    )
}

fn qualify_value(cx: &HygCx, path: &VarPath, span: Span) -> Result<VarPath> {
    if path.name.local_binding().is_some() || path.name.scoped_reference().is_some() || path.name.declaration_binding().is_some() { return Ok(path.clone()); }
    if let Some(binding) = path.name.resolved_binding() {
        let mut name = path.name.clone();
        name.text = binding.name.clone();
        return Ok(VarPath { quals: vec![Name::new(binding.module.clone(), span)], name });
    }
    if path.quals.is_empty() {
        if let Some(name) = owned_declaration_name(cx, RefKind::Value, &path.name) {
            return Ok(VarPath { quals: Vec::new(), name });
        }
    }
    if path.quals.is_empty() && cx.own_values.iter().any(|n| *n == path.name.text) {
        let mut owned = path.clone();
        if let Some(name) = owned_declaration_name(cx, RefKind::Value, &path.name) { owned.name = name; }
        return Ok(owned);
    }
    let site = RefSite { kind: RefKind::Value, quals: path.quals.iter().map(|n| n.text.clone()).collect(), name: path.name.text.clone(), span };
    match (cx.resolve)(&site) {
        Some((module, name)) => Ok(VarPath {
            quals: vec![Name::new(module.clone(), span)],
            name: Name::resolved(name.clone(), path.name.span, RefKind::Value, module, name),
        }),
        None if path.quals.is_empty() && builtin_syntax_form(&path.name.text) => {
            // An unshadowed form is selected where the quotation is made.
            // Carry that authority explicitly so insertion-site bindings
            // cannot capture it. An actual definition-site binding above
            // still shadows the form under the ordinary language rule.
            let globals = GlobalScope::new("<builtin>");
            Ok(VarPath { quals: Vec::new(), name: path.name.in_global_scope(
                &globals, RefKind::Value, vec![path.name.text.clone()],
            ) })
        }
        None => Err(Error::at(
            path.span(),
            format!(
                "`{}` does not resolve where this template was defined; a template may only reference its own binders, its own declarations, and names visible at its definition site",
                path.name.text
            ),
        )),
    }
}

fn qualify_con(cx: &HygCx, path: &ConPath, span: Span) -> Result<ConPath> {
    if path.segments.last().is_some_and(|n| n.scoped_reference().is_some() || n.declaration_binding().is_some()) { return Ok(path.clone()); }
    if let Some(binding) = path.segments.last().and_then(|n| n.resolved_binding()) {
        let mut name = path.segments.last().unwrap().clone();
        name.text = binding.name.clone();
        let mut segments = Vec::new();
        if binding.module != "<builtin>" { segments.push(Name::new(binding.module.clone(), span)); }
        segments.push(name);
        return Ok(ConPath { segments });
    }
    if path.segments.len() == 1 {
        if let Some(name) = owned_declaration_name(cx, RefKind::Value, &path.segments[0]) {
            return Ok(ConPath { segments: vec![name] });
        }
    }
    if path.segments.len() == 1 && cx.own_values.iter().any(|n| *n == path.segments[0].text) {
        let name = owned_declaration_name(cx, RefKind::Value, &path.segments[0]).unwrap_or_else(|| path.segments[0].clone());
        return Ok(ConPath { segments: vec![name] });
    }
    let site = ref_of_path(RefKind::Value, &path.segments, span);
    match (cx.resolve)(&site) {
        Some((module, name)) if module == "<builtin>" => Ok(ConPath {
            segments: vec![Name::resolved(name.clone(), path.segments.last().unwrap().span, RefKind::Value, module, name)],
        }),
        Some((module, name)) => Ok(ConPath {
            segments: vec![Name::new(module.clone(), span), Name::resolved(name.clone(), path.segments.last().unwrap().span, RefKind::Value, module, name)],
        }),
        None => Err(Error::at(
            span,
            format!(
                "`{}` does not resolve where this template was defined; a template may only reference its own binders, its own declarations, and names visible at its definition site",
                path.segments[0].text
            ),
        )),
    }
}

fn qualify_type_con(cx: &HygCx, path: &ConPath, span: Span) -> Result<ConPath> {
    if path.segments.last().is_some_and(|n| n.scoped_reference().is_some() || n.declaration_binding().is_some()) { return Ok(path.clone()); }
    if path.segments.last().is_some_and(|n| n.resolved_binding().is_some()) { return Ok(path.clone()); }
    if path.segments.len() == 1 {
        if let Some(name) = owned_declaration_name(cx, RefKind::Type, &path.segments[0]) {
            return Ok(ConPath { segments: vec![name] });
        }
    }
    if path.segments.len() == 1 && cx.own_types.iter().any(|n| *n == path.segments[0].text) {
        let name = owned_declaration_name(cx, RefKind::Type, &path.segments[0]).unwrap_or_else(|| path.segments[0].clone());
        return Ok(ConPath { segments: vec![name] });
    }
    let site = ref_of_path(RefKind::Type, &path.segments, span);
    match (cx.resolve)(&site) {
        Some((module, name)) => {
            let captured = path.clone();
            // Resolution is authority carried by the Name, not a printed
            // module prefix. Preserve lexical type-former recognition and
            // the original alias/spelling alongside that checked owner.
            captured.segments.last().unwrap().record_binding(RefKind::Type, &module, &name);
            Ok(captured)
        }
        None => Err(Error::at(
            span,
            format!(
                "type `{}` does not resolve where this template was defined; a template may only reference its own declarations and types visible at its definition site",
                path.segments[0].text
            ),
        )),
    }
}

fn hyg_pat(p: &Pat, cx: &mut HygCx, sc: &mut HygScope) -> Result<Pat> {
    hyg_pat_named(p, cx, sc, &[])
}

/// Preallocated names tie a local signature to its definition, and make
/// recursive and memo groups visible before their bodies are traversed.
fn hyg_pat_named(p: &Pat, cx: &mut HygCx, sc: &mut HygScope, names: &[(Name, Name)]) -> Result<Pat> {
    let allocate = |cx: &mut HygCx, sc: &HygScope, name: &Name| {
        names.iter().find(|(old, _)| match name.local_binding() {
            Some(key) => old.local_binding() == Some(key),
            None => old.text == name.text,
        }).map(|(_, new)| new.clone()).unwrap_or_else(|| fresh_value_name(cx, sc, name))
    };
    Ok(match p {
        Pat::Var(n, s) => {
            let f = allocate(cx, sc, n);
            sc.bind_value(n, &f);
            Pat::Var(f, *s)
        }
        Pat::Wild(s) => Pat::Wild(*s),
        Pat::Unit(s) => Pat::Unit(*s),
        Pat::Int(v, s) => Pat::Int(v.clone(), *s),
        Pat::Str(v, s) => Pat::Str(v.clone(), *s),
        Pat::Sym(v, s) => Pat::Sym(v.clone(), *s),
        Pat::Con(path, pats, s) => {
            let path = if sc.capture { capture_con(path, RefKind::Value, sc, cx) } else { qualify_con(cx, path, *s)? };
            let mut out = Vec::new();
            for x in pats {
                out.push(hyg_pat_named(x, cx, sc, names)?);
            }
            Pat::Con(path, out, *s)
        }
        Pat::As(n, inner, s) => {
            let inner = hyg_pat_named(inner, cx, sc, names)?;
            let f = allocate(cx, sc, n);
            sc.bind_value(n, &f);
            Pat::As(f, Box::new(inner), *s)
        }
        Pat::Tuple(pats, s) => {
            let mut out = Vec::new();
            for x in pats {
                out.push(hyg_pat_named(x, cx, sc, names)?);
            }
            Pat::Tuple(out, *s)
        }
        Pat::List(pats, s) => {
            let mut out = Vec::new();
            for x in pats {
                out.push(hyg_pat_named(x, cx, sc, names)?);
            }
            Pat::List(out, *s)
        }
        Pat::Cons(head, tail, s) => {
            let h = hyg_pat_named(head, cx, sc, names)?;
            let t = hyg_pat_named(tail, cx, sc, names)?;
            Pat::Cons(Box::new(h), Box::new(t), *s)
        }
        Pat::Record(path, fields, s) => {
            let path = if sc.capture { capture_con(path, RefKind::Value, sc, cx) } else { qualify_con(cx, path, *s)? };
            let mut out = Vec::new();
            for (f, x) in fields {
                out.push((f.clone(), hyg_pat_named(x, cx, sc, names)?));
            }
            Pat::Record(path, out, *s)
        }
    })
}

fn hyg_type(t: &Type, cx: &mut HygCx, sc: &mut HygScope) -> Result<Type> {
    if sc.source { return Ok(t.clone()); }
    sc.scoped(|sc| hyg_type_scoped(t, cx, sc))
}

/// A leading using context may name the argument telescope that follows
/// it. Reuse the body's actual alpha-renamed binders for those references;
/// binders inside an argument type do not enter the surrounding context.
fn using_telescope_scope(original: &Type, renamed: &Type, scope: &mut HygScope) {
    match (original, renamed) {
        (Type::DepFun(old, _, _, _, body, _), Type::DepFun(new, _, _, _, result, _)) => {
            scope.types.push((old.text.clone(), new.text.clone()));
            using_telescope_scope(body, result, scope);
        }
        (Type::Fun { res: body, .. }, Type::Fun { res: result, .. })
        | (Type::Using(_, body, _), Type::Using(_, result, _)) => {
            using_telescope_scope(body, result, scope);
        }
        (Type::Forall(old, body, _), Type::Forall(new, result, _)) => {
            scope.types.extend(old.iter().zip(new).map(|(old, new)|
                (old.name.text.clone(), new.name.text.clone())));
            using_telescope_scope(body, result, scope);
        }
        _ => {}
    }
}

fn hyg_effect_path(path: &ConPath, cx: &HygCx, sc: &HygScope) -> Result<ConPath> {
    let Some(name) = path.segments.last() else { return Ok(path.clone()) };
    if name.declaration_binding().is_some() || name.resolved_binding().is_some()
        || name.scoped_reference().is_some() || name.local_binding().is_some() { return Ok(path.clone()); }
    if path.segments.len() == 1 {
        if let Some(owned) = owned_declaration_name(cx, RefKind::Effect, name) {
            return Ok(ConPath { segments: vec![owned] });
        }
    }
    if sc.source { return Ok(path.clone()); }
    if sc.capture { return Ok(capture_con(path, RefKind::Effect, sc, cx)); }
    let reference = ref_of_path(RefKind::Effect, &path.segments, path.span());
    if let Some((module, member)) = (cx.resolve)(&reference) {
        let mut out = path.clone();
        *out.segments.last_mut().unwrap() = Name::resolved(name.text.clone(), name.span, RefKind::Effect, module, member);
        return Ok(out);
    }
    let symbolic = GlobalScope::new("<quoted-effect>");
    let mut out = path.clone();
    *out.segments.last_mut().unwrap() = name.in_global_scope(&symbolic, RefKind::Effect,
        path.segments.iter().map(|segment| segment.text.clone()).collect());
    Ok(out)
}

fn hyg_effect_row(row: &EffectRow, cx: &mut HygCx, sc: &mut HygScope) -> Result<EffectRow> {
    let mut label_tys = Vec::with_capacity(row.label_tys.len());
    for ty in &row.label_tys {
        label_tys.push(ty.as_ref().map(|t| hyg_type_scoped(t, cx, sc)).transpose()?);
    }
    let labels = row
        .labels
        .iter()
        .map(|(label, arguments)| {
            let hlabel = hyg_effect_path(label, cx, sc)?;
            let hargs = arguments
                .iter()
                .map(|name| {
                    if name.local_binding().is_none()
                        && name.scoped_reference().is_none()
                        && name.resolved_binding().is_none()
                    {
                        if let Some(fresh) = sc.lookup_type(&name.text) {
                            return Name::new(fresh, name.span);
                        }
                    }
                    name.clone()
                })
                .collect();
            Ok((hlabel, hargs))
        })
        .collect::<Result<_>>()?;
    let tail = row.tail.as_ref().map(|name| {
        if name.local_binding().is_none()
            && name.scoped_reference().is_none()
            && name.resolved_binding().is_none()
        {
            if let Some(fresh) = sc.lookup_type(&name.text) {
                return Name::new(fresh, name.span);
            }
        }
        name.clone()
    });
    Ok(EffectRow {
        labels,
        label_tys,
        tail,
        span: row.span,
    })
}

fn hyg_type_scoped(t: &Type, cx: &mut HygCx, sc: &mut HygScope) -> Result<Type> {
    Ok(match t {
        Type::Elaborated(_, _) | Type::IndexOperand(..) => t.clone(),
        Type::IndexAnnotated(value, annotation, span) => Type::IndexAnnotated(
            Box::new(hyg_type_scoped(value, cx, sc)?), Box::new(hyg_type_scoped(annotation, cx, sc)?), *span),
        Type::Con(path, s) => {
            if path.segments.len() == 1 && path.segments[0].local_binding().is_none()
                && path.segments[0].scoped_reference().is_none() && path.segments[0].resolved_binding().is_none() && path.segments[0].declaration_binding().is_none()
            {
                if let Some(fresh) = sc.lookup_type(&path.segments[0].text) {
                    return Ok(Type::Con(ConPath { segments: vec![Name::new(fresh, path.segments[0].span)] }, *s));
                }
            }
            let own = sc.capture && path.segments.len() == 1
                && cx.own_types.contains(&path.segments[0].text)
                && path.segments[0].local_binding().is_none()
                && path.segments[0].scoped_reference().is_none()
                && path.segments[0].resolved_binding().is_none();
            Type::Con(if own { path.clone() } else if sc.capture { capture_con(path, RefKind::Type, sc, cx) } else { qualify_type_con(cx, path, *s)? }, *s)
        },
        Type::Var(n, s) => {
            if n.local_binding().is_none() && n.scoped_reference().is_none() && n.resolved_binding().is_none() && n.declaration_binding().is_none() {
                if let Some(f) = sc.lookup_type(&n.text) {
                    return Ok(Type::Var(Name::new(f, n.span), *s));
                }
            }
            let mut name = sc.lookup_value(n).map(|new| {
                if !sc.capture && n.local_binding().is_none()
                    && !new.local_binding().is_some_and(|binding| sc.index_lambdas.contains(binding)) {
                    // Existing index elaboration consumes alpha-renamed names;
                    // explicit captured handles must keep their identity.
                    Name::new(new.text.clone(), n.span)
                } else { new.clone() }
            }).unwrap_or_else(|| n.clone());
            name.span = n.span;
            if sc.capture {
                name = capture_value(&VarPath { quals: Vec::new(), name }, sc, cx).name;
            } else if name.local_binding().is_none() && name.scoped_reference().is_none()
                && name.resolved_binding().is_none()
                && !cx.own_values.contains(&name.text)
                && !matches!(name.text.as_str(), "+" | "-" | "*" | "length" | "toNat")
            {
                // A free lowercase name in a type is an index value or
                // helper. Bind it at quotation construction, just as a free
                // ordinary value; do not defer lookup to the insertion site.
                name = qualify_value(cx, &VarPath { quals: Vec::new(), name }, *s)?.name;
            }
            Type::Var(name, *s)
        },
        Type::App(a, b, s) => {
            Type::App(Box::new(hyg_type(a, cx, sc)?), Box::new(hyg_type(b, cx, sc)?), *s)
        }
        Type::AppRow(a, r, s) => Type::AppRow(Box::new(hyg_type(a, cx, sc)?), Box::new(hyg_effect_row(r, cx, sc)?), *s),
        Type::Via(a, inst, s) => Type::Via(Box::new(hyg_type(a, cx, sc)?), inst.clone(), *s),
        Type::Proj(a, field, s) => Type::Proj(Box::new(hyg_type(a, cx, sc)?), field.clone(), *s),
        Type::Lam(n, b, s) => {
            let binder = fresh_value_name(cx, sc, n);
            sc.bind_value(n, &binder);
            sc.index_lambdas.push(binder.local_binding().expect("fresh index binding").clone());
            let body = hyg_type(b, cx, sc)?;
            Type::Lam(binder, Box::new(body), *s)
        }
        Type::Fun { arg, mult, eff, res, span } => Type::Fun {
            arg: Box::new(hyg_type(arg, cx, sc)?),
            mult: mult.clone(),
            eff: eff.as_ref().map(|row| hyg_effect_row(row, cx, sc).map(Box::new)).transpose()?,
            res: Box::new(hyg_type(res, cx, sc)?),
            span: *span,
        },
        Type::Forall(binders, body, s) => {
            let mut binders = binders.clone();
            for b in &mut binders {
                if let Some(ann) = &b.ann {
                    b.ann = Some(hyg_type(ann, cx, sc)?);
                }
                let f = fresh_name(cx, &b.name.text);
                sc.types.push((b.name.text.clone(), f.clone()));
                b.name = Name::new(f, b.name.span);
            }
            let body = hyg_type(body, cx, sc)?;
            for _ in &binders {
                sc.types.pop();
            }
            Type::Forall(binders, Box::new(body), *s)
        }
        Type::Using(cs, body, s) => {
            let renamed_body = hyg_type(body, cx, sc)?;
            let mut predicates = sc.clone();
            using_telescope_scope(body, &renamed_body, &mut predicates);
            let mut out = Vec::new();
            for c in cs {
                out.push(match c.clone() {
                    Oblig::Class(mut c) => {
                        c.class = if sc.capture {
                            capture_con(&c.class, RefKind::Type, sc, cx)
                        } else {
                            qualify_type_con(cx, &c.class, c.span)?
                        };
                        for a in &mut c.args {
                            *a = hyg_type(a, cx, &mut predicates)?;
                        }
                        Oblig::Class(c)
                    }
                    Oblig::Pred(t) => Oblig::Pred(hyg_type(&t, cx, &mut predicates)?),
                    Oblig::Preserves { method, pred, span } => Oblig::Preserves {
                        method,
                        pred: hyg_type(&pred, cx, &mut predicates)?,
                        span,
                    },
                });
            }
            Type::Using(out, Box::new(renamed_body), *s)
        }
        Type::DepFun(n, a, mult, eff, b, s) => {
            let a = hyg_type(a, cx, sc)?;
            let f = fresh_name(cx, &n.text);
            sc.types.push((n.text.clone(), f.clone()));
            let b = hyg_type(b, cx, sc)?;
            let eff = eff.as_ref().map(|row| hyg_effect_row(row, cx, sc).map(Box::new)).transpose()?;
            sc.types.pop();
            Type::DepFun(Name::new(f, n.span), Box::new(a), mult.clone(), eff, Box::new(b), *s)
        }
        Type::Sigma(n, a, b, s) => {
            let a = hyg_type(a, cx, sc)?;
            let f = fresh_name(cx, &n.text);
            sc.types.push((n.text.clone(), f.clone()));
            let b = hyg_type(b, cx, sc)?;
            sc.types.pop();
            Type::Sigma(Name::new(f, n.span), Box::new(a), Box::new(b), *s)
        }
        Type::Exists(n, a, b, s) => {
            let a = hyg_type(a, cx, sc)?;
            let f = fresh_name(cx, &n.text);
            sc.types.push((n.text.clone(), f.clone()));
            let b = hyg_type(b, cx, sc)?;
            sc.types.pop();
            Type::Exists(Name::new(f, n.span), Box::new(a), Box::new(b), *s)
        }
        Type::Unit(s) => Type::Unit(*s),
        Type::Tuple(ts, s) => {
            let mut out = Vec::new();
            for x in ts {
                out.push(hyg_type(x, cx, sc)?);
            }
            Type::Tuple(out, *s)
        }
        Type::List(ts, s) => {
            let mut out = Vec::new();
            for x in ts {
                out.push(hyg_type(x, cx, sc)?);
            }
            Type::List(out, *s)
        }
        Type::Infix(ts, ops, s) => {
            let mut out = Vec::new();
            for x in ts {
                out.push(hyg_type(x, cx, sc)?);
            }
            Type::Infix(out, ops.clone(), *s)
        }
        Type::Num(v, s) => Type::Num(v.clone(), *s),
        Type::StrLit(v, s) => Type::StrLit(v.clone(), *s),
    })
}

fn pat_names(p: &Pat, names: &mut Vec<Name>) {
    match p {
        Pat::Var(n, _) => names.push(n.clone()),
        Pat::As(n, inner, _) => { names.push(n.clone()); pat_names(inner, names); }
        Pat::Con(_, pats, _) | Pat::Tuple(pats, _) | Pat::List(pats, _) => {
            for p in pats { pat_names(p, names); }
        }
        Pat::Cons(head, tail, _) => {
            pat_names(head, names);
            pat_names(tail, names);
        }
        Pat::Record(_, fields, _) => { for (_, p) in fields { pat_names(p, names); } }
        _ => {}
    }
}

fn hyg_locals(decls: &[LocalDecl], recursive: bool, cx: &mut HygCx, sc: &mut HygScope) -> Result<Vec<LocalDecl>> {
    let mut signatures = Vec::new();
    for d in decls {
        if let LocalDecl::Sig { name, ty, span } = d {
            if signatures.iter().any(|(old, _, _): &(Name, Type, Span)| old.text == name.text) {
                return Err(Error::at(*span, format!("duplicate local signature for {}", name.text)));
            }
            signatures.push((name.clone(), hyg_type(ty, cx, sc)?, *span));
        }
    }
    let mut bindings = Vec::new();
    let mut defined = Vec::new();
    for d in decls {
        let mut names = Vec::new();
        match d {
            LocalDecl::Eq { name, .. } => names.push(name.clone()),
            LocalDecl::Bind { pat, .. } | LocalDecl::Lazy { pat, .. } => pat_names(pat, &mut names),
            _ => {}
        }
        let mut fresh = Vec::new();
        for name in names {
            if recursive && defined.contains(&name.text) {
                return Err(Error::at(name.span, format!("duplicate binding `{}` in the `letrec` group", name.text)));
            }
            defined.push(name.text.clone());
            let new = fresh_value_name(cx, sc, &name);
            fresh.push((name, new));
        }
        if recursive || matches!(d, LocalDecl::Lazy { .. }) {
            sc.values.extend(fresh.iter().cloned());
        }
        bindings.push(fresh);
    }
    let mut output = vec![Vec::new(); decls.len()];
    for (index, d) in decls.iter().enumerate() {
        let names = &bindings[index];
        // An annotation belongs to the binding, never to a separate fresh
        // identifier. Repeated strict shadowing still gets distinct binders.
        for (old, new) in names {
            if let Some((_, ty, span)) = signatures.iter().find(|(n, _, _)| n.text == old.text) {
                output[index].push(LocalDecl::Sig { name: { let mut n = new.clone(); n.span = *span; n }, ty: ty.clone(), span: *span });
            }
        }
        let renamed = match d {
            LocalDecl::Sig { .. } | LocalDecl::Lazy { .. } => continue,
            LocalDecl::Eq { name, pats, body, span } => {
                let mut inner = sc.clone();
                let pats = pats.iter().map(|p| hyg_pat(p, cx, &mut inner)).collect::<Result<Vec<_>>>()?;
                let body = hyg_term(body, cx, &mut inner)?;
                let new = names[0].1.clone();
                if !recursive { sc.bind_value(name, &new); }
                LocalDecl::Eq { name: new, pats, body, span: *span }
            }
            LocalDecl::Bind { pat, body, span } => {
                let body = hyg_term(body, cx, sc)?;
                let pat = hyg_pat_named(pat, cx, sc, names)?;
                LocalDecl::Bind { pat, body, span: *span }
            }
        };
        output[index].push(renamed);
    }
    // Memo bodies see the complete strict group and all memo cells, matching
    // elaboration. Their binders were allocated before any strict body.
    for (index, d) in decls.iter().enumerate() {
        if let LocalDecl::Lazy { pat, body, span } = d {
            let body = hyg_term(body, cx, sc)?;
            let mut inner = sc.clone();
            let pat = hyg_pat_named(pat, cx, &mut inner, &bindings[index])?;
            output[index].push(LocalDecl::Lazy { pat, body, span: *span });
        }
    }
    // Even an unused annotation is checked by the ordinary local checker.
    for (name, ty, span) in signatures {
        if !defined.contains(&name.text) {
            output.push(vec![LocalDecl::Sig { name: Name::new(fresh_name(cx, &name.text), name.span), ty, span }]);
        }
    }
    Ok(output.into_iter().flatten().collect())
}

fn hyg_alt(a: &Alt, cx: &mut HygCx, sc: &mut HygScope) -> Result<Alt> {
    sc.scoped(|sc| hyg_alt_scoped(a, cx, sc))
}

fn hyg_alt_scoped(a: &Alt, cx: &mut HygCx, sc: &mut HygScope) -> Result<Alt> {
    let pat = hyg_pat(&a.pat, cx, sc)?;
    let guard = match &a.guard {
        Some(g) => Some(hyg_term(g, cx, sc)?),
        None => None,
    };
    let body = hyg_term(&a.body, cx, sc)?;
    Ok(Alt {
        attrs: a.attrs.clone(),
        pat,
        guard,
        guard_attrs: a.guard_attrs.clone(),
        body,
        span: a.span,
    })
}

fn hyg_do_stmt(s: &DoStmt, cx: &mut HygCx, sc: &mut HygScope) -> Result<DoStmt> {
    Ok(match s {
        DoStmt::Bind { pat, term, span } => {
            let term = hyg_term(term, cx, sc)?;
            let pat = hyg_pat(pat, cx, sc)?;
            DoStmt::Bind { pat, term, span: *span }
        }
        DoStmt::Let { decls, span } => DoStmt::Let {
            decls: hyg_locals(decls, false, cx, sc)?,
            span: *span,
        },
        DoStmt::Expr { term, span } => DoStmt::Expr { term: hyg_term(term, cx, sc)?, span: *span },
    })
}

/// Alpha-rename one template term and qualify its free top-level names at
/// the definition site. `SpliceHole`s pass through: substituted syntax is
/// caller code and keeps its own binding relationships.
pub fn hyg_term(t: &Term, cx: &mut HygCx, sc: &mut HygScope) -> Result<Term> {
    // A term's lexical bindings never escape into its sibling expressions.
    // Restore stack lengths even on errors, without cloning an increasingly
    // large lexical environment at every node of a nested quotation.
    sc.scoped(|sc| hyg_term_scoped(t, cx, sc))
}

/// Resolve lexical references in captured source using the quotation walk's
/// binding rules. Freeze source globals without crossing a quotation's phase.
pub(crate) fn capture_term(t: &Term, values: &[Name], globals: Option<Arc<GlobalScope>>) -> Result<Term> {
    capture_term_in_declarations(t, values, globals, &[])
}

pub(crate) fn capture_term_in_declarations(
    t: &Term, values: &[Name], globals: Option<Arc<GlobalScope>>, declarations: &[(RefKind, Name)],
) -> Result<Term> {
    let resolve = |_: &RefSite| None;
    let mut spelling = |name: &str| name.to_string();
    let mut cx = HygCx { resolve: &resolve, fresh: &mut spelling, own_values: vec![], own_types: vec![], owned_declarations: declarations.to_vec() };
    let mut scope = HygScope::capture(values);
    scope.globals = globals;
    hyg_term(t, &mut cx, &mut scope)
}

/// The same lexical/phase walk for a standalone captured type. Its own
/// quantifiers bind internally; free type and index names retain source
/// authority when this tree is put inside a generated declaration.
pub(crate) fn capture_type(t: &Type, values: &[Name], globals: Option<Arc<GlobalScope>>) -> Result<Type> {
    capture_type_in_declaration(t, values, globals, &[], &[])
}

pub(crate) fn capture_type_in_declaration(
    t: &Type, values: &[Name], globals: Option<Arc<GlobalScope>>,
    own_types: &[String], preceding_fields: &[String],
) -> Result<Type> {
    capture_type_in_declaration_scope(t, values, globals, own_types, preceding_fields, &[])
}

pub(crate) fn capture_type_in_declaration_scope(
    t: &Type, values: &[Name], globals: Option<Arc<GlobalScope>>,
    own_types: &[String], preceding_fields: &[String], declarations: &[(RefKind, Name)],
) -> Result<Type> {
    let resolve = |_: &RefSite| None;
    let mut spelling = |name: &str| name.to_string();
    let mut cx = HygCx { resolve: &resolve, fresh: &mut spelling, own_values: vec![], own_types: own_types.to_vec(), owned_declarations: declarations.to_vec() };
    let mut scope = HygScope::capture(values);
    scope.globals = globals;
    // Field binders use the declaration telescope, like native quotations;
    // captured/resolved references are never selected by their spelling.
    scope.types.extend(preceding_fields.iter().map(|name| (name.clone(), name.clone())));
    hyg_type(t, &mut cx, &mut scope)
}

/// Record source macro scopes without rewriting unrelated source references
/// or stepping into a quotation's separate phase.
pub(crate) fn scope_equation(eq: &Equation, values: &[Name], globals: Arc<GlobalScope>) -> Result<Equation> {
    let resolve = |_: &RefSite| None;
    let mut spelling = |name: &str| name.to_string();
    let mut cx = HygCx { resolve: &resolve, fresh: &mut spelling, own_values: vec![], own_types: vec![], owned_declarations: Vec::new() };
    let mut scope = HygScope::capture(values);
    scope.source = true;
    scope.globals = Some(globals);
    hyg_equation(eq, &mut cx, &mut scope)
}

fn capture_value(path: &VarPath, sc: &HygScope, cx: &HygCx) -> VarPath {
    if sc.source { return path.clone(); }
    if path.quals.is_empty() && path.name.local_binding().is_none()
        && path.name.resolved_binding().is_none() && path.name.scoped_reference().is_none()
        && path.name.declaration_binding().is_none()
    {
        if let Some(name) = owned_declaration_name(cx, RefKind::Value, &path.name) {
            return VarPath { quals: Vec::new(), name };
        }
    }
    let Some(scope) = &sc.globals else { return path.clone() };
    let mut out = path.clone();
    let mut parts: Vec<_> = path.quals.iter().map(|n| n.text.clone()).collect();
    parts.push(path.name.text.clone());
    out.name = path.name.in_global_scope(scope, RefKind::Value, parts);
    out
}

fn capture_con(path: &ConPath, kind: RefKind, sc: &HygScope, cx: &HygCx) -> ConPath {
    if sc.source { return path.clone(); }
    if let [source] = path.segments.as_slice() {
        if source.local_binding().is_none() && source.resolved_binding().is_none()
            && source.scoped_reference().is_none() && source.declaration_binding().is_none()
        {
            if let Some(name) = owned_declaration_name(cx, kind, source) {
                return ConPath { segments: vec![name] };
            }
        }
    }
    let Some(scope) = &sc.globals else { return path.clone() };
    let mut out = path.clone();
    if let Some(name) = out.segments.last_mut() {
        *name = name.in_global_scope(scope, kind, path.segments.iter().map(|n| n.text.clone()).collect());
    }
    out
}

fn scoped_tokens(args: &TokenTree, sc: &HygScope, cx: &HygCx) -> TokenTree {
    let mut out = args.clone();
    if out.globals.is_none() { out.globals = sc.globals.clone(); }
    if out.declarations.is_none() { out.declarations = Some(cx.owned_declarations.clone()); }
    out.lexical = Some(match &args.lexical {
        Some(names) => names.iter().map(|name| {
            let mut mapped = sc.lookup_value(name).cloned().unwrap_or_else(|| name.clone());
            mapped.text = name.text.clone();
            mapped.span = name.span;
            mapped
        }).collect(),
        None => {
            let mut names = Vec::new();
            for (old, new) in sc.values.iter().rev() {
                if names.iter().any(|n: &Name| n.text == old.text) { continue; }
                let mut name = new.clone();
                name.text = old.text.clone();
                names.push(name);
            }
            names
        }
    });
    out
}

fn hyg_term_scoped(t: &Term, cx: &mut HygCx, sc: &mut HygScope) -> Result<Term> {
    Ok(match t {
        Term::Var(p) => {
            if sc.source { return Ok(t.clone()); }
            if p.quals.is_empty() {
                if let Some(f) = sc.lookup_value(&p.name) {
                    let mut name = f.clone();
                    name.span = p.name.span;
                    return Ok(Term::Var(VarPath { quals: Vec::new(), name }));
                }
            }
            Term::Var(if sc.capture { capture_value(p, sc, cx) } else { qualify_value(cx, p, p.span())? })
        }
        Term::Con(p) => Term::Con(if sc.capture { capture_con(p, RefKind::Value, sc, cx) } else { qualify_con(cx, p, p.span())? }),
        Term::Int(v, s) => Term::Int(v.clone(), *s),
        Term::Float(v, s) => Term::Float(v.clone(), *s),
        Term::Str(v, s) => Term::Str(v.clone(), *s),
        Term::Char(v, s) => Term::Char(v.clone(), *s),
        Term::Sym(v, s) => Term::Sym(v.clone(), *s),
        Term::Unit(s) => Term::Unit(*s),
        Term::Hole(s) => Term::Hole(*s),
        Term::SpliceHole { idx, span } => Term::SpliceHole { idx: *idx, span: *span },
        Term::SeqOp(k, s) => Term::SeqOp(*k, *s),
        Term::App(f, args, s) => {
            let f = hyg_term(f, cx, sc)?;
            let mut out = Vec::new();
            for a in args {
                out.push(hyg_term(a, cx, sc)?);
            }
            Term::App(Box::new(f), out, *s)
        }
        Term::Lam(pats, body, s) => {
            let mut new_pats = Vec::new();
            for p in pats {
                new_pats.push(hyg_pat(p, cx, sc)?);
            }
            let body = hyg_term(body, cx, sc)?;
            Term::Lam(new_pats, Box::new(body), *s)
        }
        Term::Let(decls, body, s) | Term::Letrec(decls, body, s) => {
            let rec = matches!(t, Term::Letrec(..));
            let new_decls = hyg_locals(decls, rec, cx, sc)?;
            let body = hyg_term(body, cx, sc)?;
            if rec {
                Term::Letrec(new_decls, Box::new(body), *s)
            } else {
                Term::Let(new_decls, Box::new(body), *s)
            }
        }
        Term::If { cond, then, els, cond_attrs, then_attrs, else_attrs, span } => Term::If {
            cond: Box::new(hyg_term(cond, cx, sc)?),
            then: Box::new(hyg_term(then, cx, sc)?),
            els: Box::new(hyg_term(els, cx, sc)?),
            cond_attrs: cond_attrs.clone(),
            then_attrs: then_attrs.clone(),
            else_attrs: else_attrs.clone(),
            span: *span,
        },
        Term::Case(scrut, alts, s) => {
            let scrut = hyg_term(scrut, cx, sc)?;
            let mut out = Vec::new();
            for a in alts {
                out.push(hyg_alt(a, cx, sc)?);
            }
            Term::Case(Box::new(scrut), out, *s)
        }
        Term::Ann(e, ty, s) => Term::Ann(Box::new(hyg_term(e, cx, sc)?), Box::new(hyg_type(ty, cx, sc)?), *s),
        Term::Forget { atoms, value, span } => Term::Forget {
            atoms: atoms
                .iter()
                .map(|t| hyg_type(t, cx, sc))
                .collect::<Result<Vec<_>>>()?,
            value: Box::new(hyg_term(value, cx, sc)?),
            span: *span,
        },
        Term::Narrow { value, target, witness, span } => Term::Narrow {
            value: Box::new(hyg_term(value, cx, sc)?),
            target: Box::new(hyg_type(target, cx, sc)?),
            witness: Box::new(hyg_term(witness, cx, sc)?),
            span: *span,
        },
        Term::Infix(ts, ops, s) => {
            let mut out = Vec::new();
            for x in ts {
                out.push(hyg_term(x, cx, sc)?);
            }
            Term::Infix(out, ops.clone(), *s)
        }
        Term::Neg(e, s) => Term::Neg(Box::new(hyg_term(e, cx, sc)?), *s),
        Term::Tuple(ts, s) => {
            let mut out = Vec::new();
            for x in ts {
                out.push(hyg_term(x, cx, sc)?);
            }
            Term::Tuple(out, *s)
        }
        Term::List(ts, s) => {
            let mut out = Vec::new();
            for x in ts {
                out.push(hyg_term(x, cx, sc)?);
            }
            Term::List(out, *s)
        }
        Term::Map(kvs, s) => {
            let mut out = Vec::new();
            for (k, v) in kvs {
                out.push((hyg_term(k, cx, sc)?, hyg_term(v, cx, sc)?));
            }
            Term::Map(out, *s)
        }
        Term::Range(start, step, end, s) => Term::Range(
            Box::new(hyg_term(start, cx, sc)?),
            match step {
                Some(x) => Some(Box::new(hyg_term(x, cx, sc)?)),
                None => None,
            },
            Box::new(hyg_term(end, cx, sc)?),
            *s,
        ),
        Term::Proj(e, n, s) => Term::Proj(Box::new(hyg_term(e, cx, sc)?), n.clone(), *s),
        Term::Record(p, fields, s) => {
            let p = if sc.capture { capture_con(p, RefKind::Value, sc, cx) } else { qualify_con(cx, p, *s)? };
            let mut out = Vec::new();
            for (n, e) in fields {
                out.push((n.clone(), hyg_term(e, cx, sc)?));
            }
            Term::Record(p, out, *s)
        }
        Term::Do(stmts, s) => {
            let mut out = Vec::new();
            for x in stmts {
                out.push(hyg_do_stmt(x, cx, sc)?);
            }
            Term::Do(out, *s)
        }
        Term::Handle(e, h, s) => Term::Handle(
            Box::new(hyg_term(e, cx, sc)?),
            Box::new(hyg_term(h, cx, sc)?),
            *s,
        ),
        Term::Handler(h) => {
            let mut h = (**h).clone();
            h.effect = hyg_effect_path(&h.effect, cx, sc)?;
            h.type_arg = h.type_arg.as_ref().map(|t| hyg_type(t, cx, sc)).transpose()?;
            let mut ret_scope = sc.clone();
            h.ret_pat = hyg_pat(&h.ret_pat, cx, &mut ret_scope)?;
            h.ret_body = hyg_term(&h.ret_body, cx, &mut ret_scope)?;
            let mut clauses = Vec::new();
            for c in &h.clauses {
                let mut clause_scope = sc.clone();
                let sc = &mut clause_scope;
                let mut c = c.clone();
                if c.op.local_binding().is_none() && c.op.declaration_binding().is_none()
                    && c.op.resolved_binding().is_none() && c.op.scoped_reference().is_none() {
                    if let Some(owned) = owned_declaration_name(cx, RefKind::Value, &c.op) { c.op = owned; }
                }
                let mut pats = Vec::new();
                for p in &c.pats {
                    pats.push(hyg_pat(p, cx, sc)?);
                }
                c.pats = pats;
                if let Some(r) = &c.resume {
                    let f = fresh_value_name(cx, sc, r);
                    sc.bind_value(r, &f);
                    c.resume = Some(f);
                }
                c.body = hyg_term(&c.body, cx, sc)?;
                if c.resume.is_some() {
                    sc.values.pop();
                }
                clauses.push(c);
            }
            h.clauses = clauses;
            Term::Handler(Box::new(h))
        }
        Term::With { name, value, body, span } => {
            let value = hyg_term(value, cx, sc)?;
            let f = fresh_value_name(cx, sc, name);
            sc.bind_value(name, &f);
            let globals = sc.globals.clone();
            if let (Some(scope), Some(binding)) = (&globals, f.local_binding()) {
                let mut dictionaries = scope.dictionary_bindings().unwrap_or_default().to_vec();
                dictionaries.push(binding.clone());
                sc.globals = Some(Arc::new((**scope).clone().with_dictionary_bindings(dictionaries)));
            }
            let body = hyg_term(body, cx, sc)?;
            sc.globals = globals;
            sc.values.pop();
            Term::With {
                name: f,
                value: Box::new(value),
                body: Box::new(body),
                span: *span,
            }
        }
        Term::WithRepr { ty, inst, body, span } => Term::WithRepr {
            ty: Box::new(hyg_type(ty, cx, sc)?),
            inst: inst.clone(),
            body: Box::new(hyg_term(body, cx, sc)?),
            span: *span,
        },
        Term::CapApply { head, supplies, span } => {
            let head = hyg_term(head, cx, sc)?;
            let mut out = Vec::new();
            for (n, e) in supplies {
                out.push((n.clone(), hyg_term(e, cx, sc)?));
            }
            Term::CapApply { head: Box::new(head), supplies: out, span: *span }
        }
        Term::CpsWrap(e, s) => Term::CpsWrap(Box::new(hyg_term(e, cx, sc)?), *s),
        Term::Quote { .. } | Term::QuoteDecls { .. } | Term::Splice { .. } if sc.capture => t.clone(),
        Term::Quote { body, span } => Term::Quote {
            body: Box::new(hyg_term(body, cx, sc)?),
            span: *span,
        },
        Term::QuoteDecls { decls, span } => {
            let mut decls = decls.clone();
            let owned = crate::syntax::declarations::bind_group(&mut decls);
            let saved = (cx.own_values.len(), cx.own_types.len(), cx.owned_declarations.len());
            for (kind, name) in &owned {
                match kind {
                    RefKind::Value => cx.own_values.push(name.text.clone()),
                    RefKind::Type => cx.own_types.push(name.text.clone()),
                    RefKind::Effect => {},
                }
            }
            cx.owned_declarations.extend(owned);
            let result = decls.iter().map(|decl| hyg_decl(decl, cx, sc)).collect::<Result<Vec<_>>>();
            cx.own_values.truncate(saved.0);
            cx.own_types.truncate(saved.1);
            cx.owned_declarations.truncate(saved.2);
            Term::QuoteDecls { decls: result?, span: *span }
        }
        Term::Splice { body, span } => Term::Splice {
            body: Box::new(hyg_term(body, cx, sc)?),
            span: *span,
        },
        Term::MacroCall { path, args, span } => {
            let path = if sc.capture { capture_value(path, sc, cx) } else { qualify_value(cx, path, *span)? };
            Term::MacroCall { path: Box::new(path), args: Box::new(scoped_tokens(args, sc, cx)), span: *span }
        }
    })
}

fn hyg_equation(eq: &Equation, cx: &mut HygCx, sc: &mut HygScope) -> Result<Equation> {
    sc.scoped(|sc| hyg_equation_scoped(eq, cx, sc))
}

fn hyg_equation_scoped(eq: &Equation, cx: &mut HygCx, sc: &mut HygScope) -> Result<Equation> {
    // The equation's own name is a generated declaration's chosen name:
    // it stays as written and binds at the insertion site.
    let mut pats = Vec::new();
    for p in &eq.pats {
        pats.push(hyg_pat(p, cx, sc)?);
    }
    let locals = hyg_locals(&eq.locals, false, cx, sc)?;
    let guard = eq.guard.as_ref().map(|term| hyg_term(term, cx, sc)).transpose()?;
    let body = hyg_term(&eq.body, cx, sc)?;
    Ok(Equation {
        attrs: eq.attrs.clone(),
        name: eq.name.clone(),
        pats,
        guard,
        body,
        locals,
        span: eq.span,
    })
}

/// Alpha-rename and definition-site qualify one template declaration.
pub fn hyg_decl(d: &Decl, cx: &mut HygCx, sc: &mut HygScope) -> Result<Decl> {
    sc.scoped(|sc| hyg_decl_scoped(d, cx, sc))
}

fn hyg_decl_scoped(d: &Decl, cx: &mut HygCx, sc: &mut HygScope) -> Result<Decl> {
    Ok(match d {
        Decl::Import(i) => Decl::Import(i.clone()),
        Decl::ImportData(d) => Decl::ImportData(d.clone()),
        Decl::Export(e) => {
            let mut export = e.clone();
            for item in &mut export.items {
                if let ExportItem::Name(name) = item {
                    if name.declaration_binding().is_none() && name.resolved_binding().is_none()
                        && name.scoped_reference().is_none() && name.local_binding().is_none()
                    {
                        if let Some(owned) = owned_declaration_name(cx, RefKind::Type, name)
                            .or_else(|| owned_declaration_name(cx, RefKind::Value, name))
                            .or_else(|| owned_declaration_name(cx, RefKind::Effect, name)) { *name = owned; }
                    }
                }
            }
            Decl::Export(export)
        }
        Decl::Fixity(f) => {
            let mut fixity = f.clone();
            for name in &mut fixity.ops {
                if name.declaration_binding().is_none() && name.resolved_binding().is_none()
                    && name.scoped_reference().is_none() && name.local_binding().is_none()
                {
                    if let Some(owned) = owned_declaration_name(cx, RefKind::Value, name) { *name = owned; }
                }
            }
            Decl::Fixity(fixity)
        },
        Decl::OpaqueType(o) => {
            let mut o = o.clone();
            for binder in &mut o.params {
                if let Some(annotation) = &binder.ann {
                    binder.ann = Some(hyg_type(annotation, cx, sc)?);
                }
                let fresh = fresh_name(cx, &binder.name.text);
                sc.types.push((binder.name.text.clone(), fresh.clone()));
                binder.name = Name::new(fresh, binder.name.span);
            }
            o.kind = hyg_type(&o.kind, cx, sc)?;
            Decl::OpaqueType(o)
        }
        Decl::Foreign(f) => {
            let mut f = f.clone();
            f.ty = hyg_type(&f.ty, cx, sc)?;
            Decl::Foreign(f)
        }
        Decl::Static(st) => {
            let mut st = st.clone();
            st.ty = hyg_type(&st.ty, cx, sc)?;
            Decl::Static(st)
        }
        Decl::Attributed { attrs, inner } => Decl::Attributed {
            attrs: attrs.clone(),
            inner: Box::new(hyg_decl(inner, cx, sc)?),
        },
        // A condition names target atoms, never a bound name, so the
        // clause list needs no renaming; the declaration it guards does.
        Decl::Conditional { when, inner } => Decl::Conditional {
            when: when.clone(),
            inner: Box::new(hyg_decl(inner, cx, sc)?),
        },
        Decl::Rewrite(r) => {
            let mut r = r.clone();
            for b in &mut r.binders {
                if let Some(ann) = &mut b.ann {
                    *ann = hyg_type(ann, cx, sc)?;
                }
            }
            for c in &mut r.ctx {
                match c {
                    Oblig::Class(c) => {
                        for a in &mut c.args {
                            *a = hyg_type(a, cx, sc)?;
                        }
                    }
                    Oblig::Pred(t) => *t = hyg_type(t, cx, sc)?,
                    Oblig::Preserves { pred, .. } => *pred = hyg_type(pred, cx, sc)?,
                }
            }
            r.match_tm = hyg_term(&r.match_tm, cx, sc)?;
            r.replace_tm = hyg_term(&r.replace_tm, cx, sc)?;
            if let Some(req) = &r.require {
                let t = hyg_term(req, cx, sc)?;
                r.require = Some(t);
            }
            r.justify = hyg_term(&r.justify, cx, sc)?;
            Decl::Rewrite(r)
        }
        Decl::Upgrade(u) => {
            let mut u = u.clone();
            if let Some(m) = &u.migrate {
                u.migrate = Some(hyg_term(m, cx, sc)?);
            }
            if let Some(rb) = &u.rollback {
                u.rollback = Some(hyg_term(rb, cx, sc)?);
            }
            if let Some(r) = &u.related {
                u.related = Some(hyg_term(r, cx, sc)?);
            }
            Decl::Upgrade(u)
        }
        Decl::Machine(m) => {
            let mut m = m.clone();
            m.init = hyg_term(&m.init, cx, sc)?;
            if let Some(obs) = &m.observe {
                m.observe = Some(hyg_term(obs, cx, sc)?);
            }
            Decl::Machine(m)
        }
        Decl::Refines(r) => {
            let mut r = r.clone();
            r.view = hyg_term(&r.view, cx, sc)?;
            if let Some(m) = &r.measure {
                r.measure = Some(hyg_term(m, cx, sc)?);
            }
            Decl::Refines(r)
        }
        Decl::Contract(c) => {
            let mut c = c.clone();
            for cl in &mut c.clauses {
                match cl {
                    ContractClause::Formula { body, .. }
                    | ContractClause::AssumeProp { body } => *body = hyg_term(body, cx, sc)?,
                    ContractClause::LeadsTo { from, to, .. } => {
                        *from = hyg_term(from, cx, sc)?;
                        *to = hyg_term(to, cx, sc)?;
                    }
                    ContractClause::DeadlockFree { .. }
                    | ContractClause::AssumeNamed { .. }
                    | ContractClause::AssumeFair { .. } => {}
                }
            }
            Decl::Contract(c)
        }
        Decl::Generate { span, .. } => {
            return Err(Error::at(
                *span,
                "a generator cannot emit further `generate` declarations",
            ))
        }
        Decl::Signature(s) => {
            let mut s = s.clone();
            let mut methods = Vec::new();
            for (n, ty) in &s.methods {
                let ty = hyg_type(ty, cx, sc)?;
                let f = Name::new(fresh_name(cx, &n.text), n.span);
                sc.bind_value(n, &f);
                methods.push((f, ty));
            }
            s.methods = methods;
            // A default follows its method's fresh name, so it still
            // pairs with the method it defaults.
            let mut defaults = Vec::new();
            for eq in &s.defaults {
                let mut eq = hyg_equation(eq, cx, sc)?;
                if let Some(f) = sc.lookup_value(&eq.name) {
                    let mut name = f.clone();
                    name.span = eq.name.span;
                    eq.name = name;
                }
                defaults.push(eq);
            }
            s.defaults = defaults;
            let mut laws = Vec::new();
            for (n, ty) in &s.laws {
                let ty = hyg_type(ty, cx, sc)?;
                let f = Name::new(fresh_name(cx, &n.text), n.span);
                sc.bind_value(n, &f);
                laws.push((f, ty));
            }
            s.laws = laws;
            Decl::Signature(s)
        }
        Decl::Prim(p) => {
            let mut p = p.clone();
            p.ty = hyg_type(&p.ty, cx, sc)?;
            if let Some(s) = &p.spec {
                p.spec = Some(hyg_term(s, cx, sc)?);
            }
            for b in &mut p.bodies {
                b.when = b
                    .when
                    .iter()
                    .map(|w| hyg_term(w, cx, sc))
                    .collect::<Result<Vec<_>>>()?;
                if let Some(j) = &b.justify {
                    b.justify = Some(hyg_term(j, cx, sc)?);
                }
                for u in &mut b.uses {
                    u.ty = hyg_type(&u.ty, cx, sc)?;
                }
            }
            Decl::Prim(p)
        }
        Decl::Instance(i) => {
            let mut i = i.clone();
            i.target = hyg_type(&i.target, cx, sc)?;
            let mut methods = Vec::new();
            for m in &i.methods {
                methods.push(hyg_equation(m, cx, sc)?);
            }
            i.methods = methods;
            for (_, t) in &mut i.method_sigs {
                *t = hyg_type(t, cx, sc)?;
            }
            Decl::Instance(i)
        }
        Decl::Data(data) => {
            let mut data = data.clone();
            let mut params = Vec::new();
            for b in &data.params {
                let mut b = b.clone();
                if let Some(ann) = &b.ann {
                    b.ann = Some(hyg_type(ann, cx, sc)?);
                }
                let f = fresh_name(cx, &b.name.text);
                sc.types.push((b.name.text.clone(), f.clone()));
                b.name = Name::new(f, b.name.span);
                params.push(b);
            }
            let mut ctors = Vec::new();
            for c in &data.ctors {
                let mut c = c.clone();
                c.ty = hyg_type(&c.ty, cx, sc)?;
                ctors.push(c);
            }
            data.ctors = ctors;
            for _ in &params {
                sc.types.pop();
            }
            data.params = params;
            Decl::Data(data)
        }
        Decl::Refine(r) => {
            let mut r = r.clone();
            let mut params = Vec::new();
            for b in &r.params {
                let mut b = b.clone();
                if let Some(ann) = &b.ann {
                    b.ann = Some(hyg_type(ann, cx, sc)?);
                }
                let f = fresh_name(cx, &b.name.text);
                sc.types.push((b.name.text.clone(), f.clone()));
                b.name = Name::new(f, b.name.span);
                params.push(b);
            }
            // The refined binder is an index-position name of the
            // predicate: renamed with the type scope.
            let bf = fresh_name(cx, &r.binder.text);
            sc.types.push((r.binder.text.clone(), bf.clone()));
            r.binder = Name::new(bf, r.binder.span);
            r.base = hyg_type(&r.base, cx, sc)?;
            r.pred = hyg_type(&r.pred, cx, sc)?;
            sc.types.pop();
            for _ in &params {
                sc.types.pop();
            }
            r.params = params;
            Decl::Refine(r)
        }
        Decl::Prop(p) => {
            let mut p = p.clone();
            let mut params = Vec::new();
            for b in &p.params {
                let mut b = b.clone();
                if let Some(ann) = &b.ann {
                    b.ann = Some(hyg_type(ann, cx, sc)?);
                }
                params.push(b);
            }
            p.params = params;
            p.body = hyg_type(&p.body, cx, sc)?;
            Decl::Prop(p)
        }
        Decl::TypeFamily(tf) => {
            let mut tf = tf.clone();
            let mut params = Vec::new();
            for b in &tf.params {
                let mut b = b.clone();
                if let Some(ann) = &b.ann {
                    b.ann = Some(hyg_type(ann, cx, sc)?);
                }
                let f = fresh_name(cx, &b.name.text);
                sc.types.push((b.name.text.clone(), f.clone()));
                b.name = Name::new(f, b.name.span);
                params.push(b);
            }
            if let Some(rk) = &tf.return_kind {
                tf.return_kind = Some(hyg_type(rk, cx, sc)?);
            }
            for _ in &params {
                sc.types.pop();
            }
            tf.params = params;
            Decl::TypeFamily(tf)
        }
        Decl::TypeInstance(ti) => Decl::TypeInstance(ti.clone()),
        Decl::DataFamily(df) => {
            let mut df = df.clone();
            let mut params = Vec::new();
            for b in &df.params {
                let mut b = b.clone();
                if let Some(ann) = &b.ann {
                    b.ann = Some(hyg_type(ann, cx, sc)?);
                }
                let f = fresh_name(cx, &b.name.text);
                sc.types.push((b.name.text.clone(), f.clone()));
                b.name = Name::new(f, b.name.span);
                params.push(b);
            }
            for _ in &params {
                sc.types.pop();
            }
            df.params = params;
            Decl::DataFamily(df)
        }
        Decl::DataInstance(di) => Decl::DataInstance(di.clone()),
        Decl::Record(r) | Decl::Codata(r) => {
            let is_codata = matches!(d, Decl::Codata(_));
            let mut r = r.clone();
            let type_start = sc.types.len();
            let mut params = Vec::new();
            for b in &r.params {
                let mut b = b.clone();
                if let Some(ann) = &b.ann {
                    b.ann = Some(hyg_type(ann, cx, sc)?);
                }
                let f = fresh_name(cx, &b.name.text);
                sc.types.push((b.name.text.clone(), f.clone()));
                b.name = Name::new(f, b.name.span);
                params.push(b);
            }
            let mut fields = Vec::new();
            for fd in &r.fields {
                let mut fd = fd.clone();
                fd.ty = hyg_type(&fd.ty, cx, sc)?;
                sc.types.push((fd.name.text.clone(), fd.name.text.clone()));
                fields.push(fd);
            }
            r.fields = fields;
            sc.types.truncate(type_start);
            r.params = params;
            if is_codata {
                Decl::Codata(r)
            } else {
                Decl::Record(r)
            }
        }
        Decl::Effect(e) => {
            let mut e = e.clone();
            let type_start = sc.types.len();
            for parameter in &mut e.params {
                let fresh = fresh_name(cx, &parameter.text);
                sc.types.push((parameter.text.clone(), fresh.clone()));
                *parameter = Name::new(fresh, parameter.span);
            }
            let mut ops = Vec::new();
            for (n, ty) in &e.ops {
                let ty = hyg_type(ty, cx, sc)?;
                let f = if n.declaration_binding().is_some() { n.clone() } else { fresh_value_name(cx, sc, n) };
                sc.bind_value(n, &f);
                ops.push((f, ty));
            }
            e.ops = ops;
            sc.types.truncate(type_start);
            Decl::Effect(e)
        }
        Decl::ValueSig { name, modifier, owned_attrs, ty, span } => {
            let ty = hyg_type(ty, cx, sc)?;
            Decl::ValueSig {
                name: name.clone(),
                modifier: modifier.clone(),
                owned_attrs: owned_attrs.clone(),
                ty,
                span: *span,
            }
        }
        Decl::Equation { modifier, eq } => Decl::Equation {
            modifier: modifier.clone(),
            eq: std::sync::Arc::new(hyg_equation(eq, cx, sc)?),
        },
        // The name slot is the generated declaration's chosen name: it
        // binds at the insertion site as written (the splice is caller
        // syntax and keeps its identity), and the inner declaration's
        // binders rename as usual.
        Decl::NameSpliced { name_tm, inner } => Decl::NameSpliced {
            name_tm: name_tm.clone(),
            inner: Box::new(hyg_decl(inner, cx, sc)?),
        },
    })
}

/// Substitute template holes with their spliced syntax (already
/// hygienically prepared): the substituted subtrees keep their own names.
pub fn subst_holes(t: &Term, vals: &[Term]) -> Term {
    match t {
        Term::SpliceHole { idx, .. } => vals[*idx].clone(),
        Term::Var(_) | Term::Con(_) | Term::Int(_, _) | Term::Float(_, _) | Term::Str(_, _) | Term::Char(_, _) | Term::Sym(_, _)
        | Term::Unit(_) | Term::Hole(_) | Term::SeqOp(_, _) => t.clone(),
        Term::App(f, args, s) => Term::App(
            Box::new(subst_holes(f, vals)),
            args.iter().map(|a| subst_holes(a, vals)).collect(),
            *s,
        ),
        Term::Lam(pats, body, s) => {
            Term::Lam(pats.clone(), Box::new(subst_holes(body, vals)), *s)
        }
        Term::Let(decls, body, s) | Term::Letrec(decls, body, s) => {
            let rec = matches!(t, Term::Letrec(..));
            let new_decls: Vec<LocalDecl> =
                decls.iter().map(|d| subst_holes_local(d, vals)).collect();
            let body = Box::new(subst_holes(body, vals));
            if rec {
                Term::Letrec(new_decls, body, *s)
            } else {
                Term::Let(new_decls, body, *s)
            }
        }
        Term::If { cond, then, els, cond_attrs, then_attrs, else_attrs, span } => Term::If {
            cond: Box::new(subst_holes(cond, vals)),
            then: Box::new(subst_holes(then, vals)),
            els: Box::new(subst_holes(els, vals)),
            cond_attrs: cond_attrs.clone(),
            then_attrs: then_attrs.clone(),
            else_attrs: else_attrs.clone(),
            span: *span,
        },
        Term::Case(scrut, alts, s) => Term::Case(
            Box::new(subst_holes(scrut, vals)),
            alts
                .iter()
                .map(|a| Alt {
                    attrs: a.attrs.clone(),
                    pat: a.pat.clone(),
                    guard: a.guard.as_ref().map(|g| subst_holes(g, vals)),
                    guard_attrs: a.guard_attrs.clone(),
                    body: subst_holes(&a.body, vals),
                    span: a.span,
                })
                .collect(),
            *s,
        ),
        Term::Ann(e, ty, s) => Term::Ann(Box::new(subst_holes(e, vals)), ty.clone(), *s),
        Term::Forget { atoms, value, span } => Term::Forget {
            atoms: atoms.clone(),
            value: Box::new(subst_holes(value, vals)),
            span: *span,
        },
        Term::Narrow { value, target, witness, span } => Term::Narrow {
            value: Box::new(subst_holes(value, vals)),
            target: target.clone(),
            witness: Box::new(subst_holes(witness, vals)),
            span: *span,
        },
        Term::Infix(ts, ops, s) => {
            Term::Infix(ts.iter().map(|x| subst_holes(x, vals)).collect(), ops.clone(), *s)
        }
        Term::Neg(e, s) => Term::Neg(Box::new(subst_holes(e, vals)), *s),
        Term::Tuple(ts, s) => Term::Tuple(ts.iter().map(|x| subst_holes(x, vals)).collect(), *s),
        Term::List(ts, s) => Term::List(ts.iter().map(|x| subst_holes(x, vals)).collect(), *s),
        Term::Map(kvs, s) => Term::Map(
            kvs.iter()
                .map(|(k, v)| (subst_holes(k, vals), subst_holes(v, vals)))
                .collect(),
            *s,
        ),
        Term::Range(start, step, end, s) => Term::Range(
            Box::new(subst_holes(start, vals)),
            step.as_ref().map(|x| Box::new(subst_holes(x, vals))),
            Box::new(subst_holes(end, vals)),
            *s,
        ),
        Term::Proj(e, n, s) => Term::Proj(Box::new(subst_holes(e, vals)), n.clone(), *s),
        Term::Record(p, fields, s) => Term::Record(
            p.clone(),
            fields.iter().map(|(n, e)| (n.clone(), subst_holes(e, vals))).collect(),
            *s,
        ),
        Term::Do(stmts, s) => Term::Do(
            stmts
                .iter()
                .map(|x| match x {
                    DoStmt::Bind { pat, term, span } => DoStmt::Bind {
                        pat: pat.clone(),
                        term: subst_holes(term, vals),
                        span: *span,
                    },
                    DoStmt::Let { decls, span } => DoStmt::Let {
                        decls: decls.iter().map(|d| subst_holes_local(d, vals)).collect(),
                        span: *span,
                    },
                    DoStmt::Expr { term, span } => DoStmt::Expr {
                        term: subst_holes(term, vals),
                        span: *span,
                    },
                })
                .collect(),
            *s,
        ),
        Term::Handle(e, h, s) => Term::Handle(
            Box::new(subst_holes(e, vals)),
            Box::new(subst_holes(h, vals)),
            *s,
        ),
        Term::Handler(h) => {
            let mut h = (**h).clone();
            h.ret_body = subst_holes(&h.ret_body, vals);
            h.clauses = h
                .clauses
                .iter()
                .map(|c| {
                    let mut c = c.clone();
                    c.body = subst_holes(&c.body, vals);
                    c
                })
                .collect();
            Term::Handler(Box::new(h))
        }
        Term::With { name, value, body, span } => Term::With {
            name: name.clone(),
            value: Box::new(subst_holes(value, vals)),
            body: Box::new(subst_holes(body, vals)),
            span: *span,
        },
        Term::WithRepr { ty, inst, body, span } => Term::WithRepr {
            ty: ty.clone(),
            inst: inst.clone(),
            body: Box::new(subst_holes(body, vals)),
            span: *span,
        },
        Term::CapApply { head, supplies, span } => Term::CapApply {
            head: Box::new(subst_holes(head, vals)),
            supplies: supplies
                .iter()
                .map(|(n, e)| (n.clone(), subst_holes(e, vals)))
                .collect(),
            span: *span,
        },
        Term::CpsWrap(e, s) => Term::CpsWrap(Box::new(subst_holes(e, vals)), *s),
        Term::Quote { body, span } => Term::Quote {
            body: Box::new(subst_holes(body, vals)),
            span: *span,
        },
        Term::QuoteDecls { decls, span } => Term::QuoteDecls {
            decls: decls.iter().map(|d| subst_holes_decl(d, vals)).collect(),
            span: *span,
        },
        Term::Splice { body, span } => Term::Splice {
            body: Box::new(subst_holes(body, vals)),
            span: *span,
        },
        Term::MacroCall { .. } => t.clone(),
    }
}

fn subst_holes_local(d: &LocalDecl, vals: &[Term]) -> LocalDecl {
    match d {
        LocalDecl::Sig { .. } => d.clone(),
        LocalDecl::Eq { name, pats, body, span } => LocalDecl::Eq {
            name: name.clone(),
            pats: pats.clone(),
            body: subst_holes(body, vals),
            span: *span,
        },
        LocalDecl::Bind { pat, body, span } => LocalDecl::Bind {
            pat: pat.clone(),
            body: subst_holes(body, vals),
            span: *span,
        },
        LocalDecl::Lazy { pat, body, span } => LocalDecl::Lazy {
            pat: pat.clone(),
            body: subst_holes(body, vals),
            span: *span,
        },
    }
}

/// Substitute template holes in a declaration template.
pub fn subst_holes_decl(d: &Decl, vals: &[Term]) -> Decl {
    match d {
        Decl::Signature(s) => {
            let mut s = s.clone();
            for eq in &mut s.defaults {
                for term in eq.terms_mut() { *term = subst_holes(term, vals); }
                eq.locals = eq.locals.iter().map(|l| subst_holes_local(l, vals)).collect();
            }
            Decl::Signature(s)
        }
        Decl::Import(_) | Decl::ImportData(_) | Decl::Export(_) | Decl::Fixity(_)
        | Decl::Foreign(_) | Decl::Static(_) | Decl::OpaqueType(_)
        | Decl::Data(_) | Decl::Refine(_) | Decl::Prop(_) | Decl::TypeFamily(_) | Decl::TypeInstance(_)
        | Decl::DataFamily(_) | Decl::DataInstance(_) | Decl::Record(_) | Decl::Codata(_) | Decl::Effect(_)
        | Decl::ValueSig { .. } | Decl::Generate { .. } => d.clone(),
        Decl::Attributed { attrs, inner } => Decl::Attributed {
            attrs: attrs.clone(),
            inner: Box::new(subst_holes_decl(inner, vals)),
        },
        Decl::Conditional { when, inner } => Decl::Conditional {
            when: when.iter().map(|clause| subst_holes(clause, vals)).collect(),
            inner: Box::new(subst_holes_decl(inner, vals)),
        },
        Decl::NameSpliced { name_tm, inner } => Decl::NameSpliced {
            name_tm: Box::new(subst_holes(name_tm, vals)),
            inner: Box::new(subst_holes_decl(inner, vals)),
        },
        Decl::Rewrite(r) => {
            let mut r = r.clone();
            r.match_tm = subst_holes(&r.match_tm, vals);
            r.replace_tm = subst_holes(&r.replace_tm, vals);
            r.require = r.require.as_ref().map(|t| subst_holes(t, vals));
            r.justify = subst_holes(&r.justify, vals);
            Decl::Rewrite(r)
        }
        Decl::Upgrade(u) => {
            let mut u = u.clone();
            u.migrate = u.migrate.as_ref().map(|t| subst_holes(t, vals));
            u.rollback = u.rollback.as_ref().map(|t| subst_holes(t, vals));
            u.related = u.related.as_ref().map(|t| subst_holes(t, vals));
            Decl::Upgrade(u)
        }
        Decl::Machine(m) => {
            let mut m = m.clone();
            m.init = subst_holes(&m.init, vals);
            m.observe = m.observe.as_ref().map(|t| subst_holes(t, vals));
            Decl::Machine(m)
        }
        Decl::Refines(r) => {
            let mut r = r.clone();
            r.view = subst_holes(&r.view, vals);
            r.measure = r.measure.as_ref().map(|t| subst_holes(t, vals));
            Decl::Refines(r)
        }
        Decl::Prim(p) => {
            let mut p = p.clone();
            p.spec = p.spec.as_ref().map(|t| subst_holes(t, vals));
            for b in &mut p.bodies {
                b.when = b.when.iter().map(|t| subst_holes(t, vals)).collect();
                b.justify = b.justify.as_ref().map(|t| subst_holes(t, vals));
            }
            Decl::Prim(p)
        }
        Decl::Contract(c) => {
            let mut c = c.clone();
            for cl in &mut c.clauses {
                match cl {
                    ContractClause::Formula { body, .. }
                    | ContractClause::AssumeProp { body } => *body = subst_holes(body, vals),
                    ContractClause::LeadsTo { from, to, .. } => {
                        *from = subst_holes(from, vals);
                        *to = subst_holes(to, vals);
                    }
                    ContractClause::DeadlockFree { .. }
                    | ContractClause::AssumeNamed { .. }
                    | ContractClause::AssumeFair { .. } => {}
                }
            }
            Decl::Contract(c)
        }
        Decl::Instance(i) => {
            let mut i = i.clone();
            i.methods = i
                .methods
                .iter()
                .map(|m| {
                    let mut m = m.clone();
                    for term in m.terms_mut() { *term = subst_holes(term, vals); }
                    m.locals = m.locals.iter().map(|l| subst_holes_local(l, vals)).collect();
                    m
                })
                .collect();
            for b in &mut i.repr_builders { b.body = subst_holes(&b.body, vals); }
            for j in &mut i.repr_justifies { j.proof = subst_holes(&j.proof, vals); }
            for s in &mut i.repr_specializes {
                s.rhs = subst_holes(&s.rhs, vals);
                s.justify = s.justify.as_ref().map(|t| subst_holes(t, vals));
            }
            Decl::Instance(i)
        }
        Decl::Equation { modifier, eq } => {
            let mut eq = (**eq).clone();
            for term in eq.terms_mut() { *term = subst_holes(term, vals); }
            eq.locals = eq.locals.iter().map(|l| subst_holes_local(l, vals)).collect();
            Decl::Equation { modifier: modifier.clone(), eq: std::sync::Arc::new(eq) }
        }
    }
}

/// A template hole's source: a `$( e )` splice body or a macro invocation
/// `m!( ... )`. Both produce code or syntax that fills the hole when the
/// quotation is constructed. The `Name` form is a name-position splice's
/// body (a declaration's name slot; D46), whose `Name`/`Sym`/name-quote
/// value names the generated declaration.
#[derive(Clone, Debug)]
pub enum HoleExpr {
    Term(Box<Term>),
    Name(Box<Term>),
    Macro { path: VarPath, args: TokenTree, span: Span },
}

/// Replace every splice and macro invocation of `t` with `SpliceHole`
/// markers, collecting their code-producing expressions in order. Splice
/// bodies are compile-time expressions and are not descended into; a splice
/// inside a nested quotation belongs to the enclosing template (modules
/// specification section 8).
pub fn collect_template_holes(t: &mut Term, holes: &mut Vec<HoleExpr>) {
    collect_template_holes_with_macros(t, holes, true)
}

fn collect_template_holes_with_macros(t: &mut Term, holes: &mut Vec<HoleExpr>, macros: bool) {
    match t {
        Term::Var(_)
        | Term::Con(_)
        | Term::Int(_, _)
        | Term::Float(_, _)
        | Term::Str(_, _)
        | Term::Char(_, _) | Term::Sym(_, _)
        | Term::Unit(_)
        | Term::Hole(_)
        | Term::SeqOp(_, _)
        | Term::SpliceHole { .. } => {}
        Term::Splice { body, span } => {
            let idx = holes.len();
            holes.push(HoleExpr::Term(body.clone()));
            *t = Term::SpliceHole { idx, span: *span };
        }
        Term::MacroCall { .. } if !macros => {},
        Term::MacroCall { path, args, span } => {
            let idx = holes.len();
            holes.push(HoleExpr::Macro {
                path: (**path).clone(),
                args: (**args).clone(),
                span: *span,
            });
            *t = Term::SpliceHole { idx, span: *span };
        }
        Term::App(f, args, _) => {
            collect_template_holes_with_macros(f, holes, macros);
            for a in args {
                collect_template_holes_with_macros(a, holes, macros);
            }
        }
        Term::Lam(_, body, _) => collect_template_holes_with_macros(body, holes, macros),
        Term::Let(decls, body, _) | Term::Letrec(decls, body, _) => {
            for d in decls {
                match d {
                    LocalDecl::Eq { body, .. }
                    | LocalDecl::Bind { body, .. }
                    | LocalDecl::Lazy { body, .. } => collect_template_holes_with_macros(body, holes, macros),
                    LocalDecl::Sig { .. } => {}
                }
            }
            collect_template_holes_with_macros(body, holes, macros);
        }
        Term::If { cond, then, els, .. } => {
            collect_template_holes_with_macros(cond, holes, macros);
            collect_template_holes_with_macros(then, holes, macros);
            collect_template_holes_with_macros(els, holes, macros);
        }
        Term::Case(scrut, alts, _) => {
            collect_template_holes_with_macros(scrut, holes, macros);
            for alt in alts {
                if let Some(g) = &mut alt.guard {
                    collect_template_holes_with_macros(g, holes, macros);
                }
                collect_template_holes_with_macros(&mut alt.body, holes, macros);
            }
        }
        Term::Ann(e, _, _) => collect_template_holes_with_macros(e, holes, macros),
        Term::Forget { value, .. } => collect_template_holes_with_macros(value, holes, macros),
        Term::Narrow { value, witness, .. } => {
            collect_template_holes_with_macros(value, holes, macros);
            collect_template_holes_with_macros(witness, holes, macros);
        }
        Term::Infix(ts, _, _) => {
            for x in ts {
                collect_template_holes_with_macros(x, holes, macros);
            }
        }
        Term::Neg(e, _) => collect_template_holes_with_macros(e, holes, macros),
        Term::Tuple(ts, _) | Term::List(ts, _) => {
            for x in ts {
                collect_template_holes_with_macros(x, holes, macros);
            }
        }
        Term::Map(kvs, _) => {
            for (k, v) in kvs {
                collect_template_holes_with_macros(k, holes, macros);
                collect_template_holes_with_macros(v, holes, macros);
            }
        }
        Term::Range(start, step, end, _) => {
            collect_template_holes_with_macros(start, holes, macros);
            if let Some(x) = step {
                collect_template_holes_with_macros(x, holes, macros);
            }
            collect_template_holes_with_macros(end, holes, macros);
        }
        Term::Proj(e, _, _) => collect_template_holes_with_macros(e, holes, macros),
        Term::Record(_, fields, _) => {
            for (_, e) in fields {
                collect_template_holes_with_macros(e, holes, macros);
            }
        }
        Term::Do(stmts, _) => {
            for s in stmts {
                match s {
                    DoStmt::Bind { term, .. } | DoStmt::Expr { term, .. } => {
                        collect_template_holes(term, holes)
                    }
                    DoStmt::Let { decls, .. } => {
                        for decl in decls {
                            match decl {
                                LocalDecl::Eq { body, .. }
                                | LocalDecl::Bind { body, .. }
                                | LocalDecl::Lazy { body, .. } => {
                                    collect_template_holes(body, holes)
                                }
                                LocalDecl::Sig { .. } => {}
                            }
                        }
                    }
                }
            }
        }
        Term::Handle(e, h, _) => {
            collect_template_holes_with_macros(e, holes, macros);
            collect_template_holes_with_macros(h, holes, macros);
        }
        Term::Handler(h) => {
            collect_template_holes_with_macros(&mut h.ret_body, holes, macros);
            for c in &mut h.clauses {
                collect_template_holes_with_macros(&mut c.body, holes, macros);
            }
        }
        Term::With { value, body, .. } => {
            collect_template_holes_with_macros(value, holes, macros);
            collect_template_holes_with_macros(body, holes, macros);
        }
        Term::WithRepr { body, .. } => {
            collect_template_holes_with_macros(body, holes, macros);
        }
        Term::CapApply { head, supplies, .. } => {
            collect_template_holes_with_macros(head, holes, macros);
            for (_, e) in supplies {
                collect_template_holes_with_macros(e, holes, macros);
            }
        }
        Term::CpsWrap(e, _) => collect_template_holes_with_macros(e, holes, macros),
        Term::Quote { body, .. } => collect_template_holes_with_macros(body, holes, macros),
        Term::QuoteDecls { decls, .. } => collect_decl_template_holes(decls, holes),
    }
}

/// The declaration-template form of [`collect_template_holes`]: holes are
/// collected from every term of the quoted declarations. Macro invocations
/// remain in the template: construction gives them the quoted declarations'
/// lexical bindings before expansion. Evaluating them as ambient splice
/// holes would capture a definition-site global with the same spelling.
pub fn collect_decl_template_holes(decls: &mut Vec<Decl>, holes: &mut Vec<HoleExpr>) {
    for d in decls.iter_mut() {
        collect_decl_holes(d, holes);
    }
}

fn collect_decl_holes(d: &mut Decl, holes: &mut Vec<HoleExpr>) {
    match d {
        Decl::Import(_)
        | Decl::ImportData(_)
        | Decl::Export(_)
        | Decl::Fixity(_)
        | Decl::Foreign(_)
        | Decl::Static(_)
        | Decl::OpaqueType(_)
        | Decl::Refine(_)
        | Decl::Prop(_)
        | Decl::TypeFamily(_)
        | Decl::TypeInstance(_)
        | Decl::DataFamily(_)
        | Decl::DataInstance(_)
        | Decl::ValueSig { .. } => {}
        Decl::Attributed { inner, .. } => collect_decl_holes(inner, holes),
        Decl::Conditional { when, inner } => {
            for clause in when {
                collect_template_holes_with_macros(clause, holes, false);
            }
            collect_decl_holes(inner, holes);
        }
        Decl::NameSpliced { name_tm, inner } => {
            // A name-position splice's body is a compile-time expression
            // like any splice body: it becomes one `Name` hole and the
            // slot becomes its `SpliceHole` marker (the inner
            // declaration's term holes collect after it).
            match &mut **name_tm {
                Term::Splice { body, span } => {
                    let idx = holes.len();
                    holes.push(HoleExpr::Name(body.clone()));
                    **name_tm = Term::SpliceHole { idx, span: *span };
                }
                _ => {}
            }
            collect_decl_holes(inner, holes);
        }
        Decl::Rewrite(r) => {
            collect_template_holes_with_macros(&mut r.match_tm, holes, false);
            collect_template_holes_with_macros(&mut r.replace_tm, holes, false);
            if let Some(req) = &mut r.require {
                collect_template_holes_with_macros(req, holes, false);
            }
            collect_template_holes_with_macros(&mut r.justify, holes, false);
        }
        Decl::Upgrade(u) => {
            if let Some(m) = &mut u.migrate {
                collect_template_holes_with_macros(m, holes, false);
            }
            if let Some(rb) = &mut u.rollback {
                collect_template_holes_with_macros(rb, holes, false);
            }
            if let Some(r) = &mut u.related {
                collect_template_holes_with_macros(r, holes, false);
            }
        }
        Decl::Machine(m) => {
            collect_template_holes_with_macros(&mut m.init, holes, false);
            if let Some(obs) = &mut m.observe {
                collect_template_holes_with_macros(obs, holes, false);
            }
        }
        Decl::Refines(r) => {
            collect_template_holes_with_macros(&mut r.view, holes, false);
            if let Some(m) = &mut r.measure {
                collect_template_holes_with_macros(m, holes, false);
            }
        }
        Decl::Contract(c) => {
            for cl in &mut c.clauses {
                match cl {
                    ContractClause::Formula { body, .. }
                    | ContractClause::AssumeProp { body } => collect_template_holes_with_macros(body, holes, false),
                    ContractClause::LeadsTo { from, to, .. } => {
                        collect_template_holes_with_macros(from, holes, false);
                        collect_template_holes_with_macros(to, holes, false);
                    }
                    ContractClause::DeadlockFree { .. }
                    | ContractClause::AssumeNamed { .. }
                    | ContractClause::AssumeFair { .. } => {}
                }
            }
        }
        Decl::Generate { .. } => {}
        Decl::Signature(s) => {
            for eq in &mut s.defaults {
                for term in eq.terms_mut() { collect_template_holes_with_macros(term, holes, false); }
                for l in &mut eq.locals {
                    if let LocalDecl::Eq { body, .. }
                    | LocalDecl::Bind { body, .. }
                    | LocalDecl::Lazy { body, .. } = l
                    {
                        collect_template_holes_with_macros(body, holes, false);
                    }
                }
            }
        }
        Decl::Instance(i) => {
            for m in &mut i.methods {
                for term in m.terms_mut() { collect_template_holes_with_macros(term, holes, false); }
                for l in &mut m.locals {
                    if let LocalDecl::Eq { body, .. }
                    | LocalDecl::Bind { body, .. }
                    | LocalDecl::Lazy { body, .. } = l
                    {
                        collect_template_holes_with_macros(body, holes, false);
                    }
                }
            }
            for b in &mut i.repr_builders { collect_template_holes_with_macros(&mut b.body, holes, false); }
            for j in &mut i.repr_justifies { collect_template_holes_with_macros(&mut j.proof, holes, false); }
            for s in &mut i.repr_specializes {
                collect_template_holes_with_macros(&mut s.rhs, holes, false);
                if let Some(j) = &mut s.justify { collect_template_holes_with_macros(j, holes, false); }
            }
        }
        Decl::Data(_) | Decl::Record(_) | Decl::Codata(_) | Decl::Effect(_) => {}
        Decl::Prim(p) => {
            if let Some(s) = &mut p.spec {
                collect_template_holes_with_macros(s, holes, false);
            }
            for b in &mut p.bodies {
                for w in &mut b.when {
                    collect_template_holes_with_macros(w, holes, false);
                }
                if let Some(j) = &mut b.justify {
                    collect_template_holes_with_macros(j, holes, false);
                }
            }
        }
        Decl::Equation { eq, .. } => {
            let eq = std::sync::Arc::make_mut(eq);
            for term in eq.terms_mut() { collect_template_holes_with_macros(term, holes, false); }
            for l in &mut eq.locals {
                if let LocalDecl::Eq { body, .. }
                | LocalDecl::Bind { body, .. }
                | LocalDecl::Lazy { body, .. } = l
                {
                    collect_template_holes_with_macros(body, holes, false);
                }
            }
        }
    }
}

// --------------------------------------------------- WIT: component interfaces

/// A parsed WIT package (WebAssembly and WASI specification section 3):
/// `package ns:name@version;` with the `interface` and `world` items it
/// declares. WIT describes shapes and resource interfaces only; the
/// functional laws of a binding stay in the language's own contracts.
#[derive(Clone, Debug)]
pub struct WitPackage {
    /// `ns:name`, e.g. `example:codec`.
    pub name: String,
    /// The `@version` suffix when written.
    pub version: Option<String>,
    pub interfaces: Vec<WitInterface>,
    pub worlds: Vec<WitWorld>,
    pub span: Span,
}

impl WitPackage {
    /// The package identity recorded in artifacts: `ns:name@version`
    /// with the version spelled `@0` when absent.
    pub fn identity(&self) -> String {
        match &self.version {
            Some(v) => format!("{}@{}", self.name, v),
            None => format!("{}@0", self.name),
        }
    }

    /// The interface named `name`, if the package declares it.
    pub fn interface(&self, name: &str) -> Option<&WitInterface> {
        self.interfaces.iter().find(|i| i.name == name)
    }
}

#[derive(Clone, Debug)]
pub struct WitInterface {
    pub name: String,
    pub items: Vec<WitItem>,
    pub span: Span,
}

impl WitInterface {
    /// The type definitions of the interface, in declaration order.
    pub fn typedefs(&self) -> impl Iterator<Item = &WitTypeDef> {
        self.items.iter().filter_map(|i| match i {
            WitItem::Type(t) => Some(t),
            _ => None,
        })
    }

    /// The functions of the interface, in declaration order.
    pub fn funcs(&self) -> impl Iterator<Item = &WitFunc> {
        self.items.iter().filter_map(|i| match i {
            WitItem::Func(f) => Some(f),
            _ => None,
        })
    }

    /// The resources of the interface, in declaration order.
    pub fn resources(&self) -> impl Iterator<Item = &WitResource> {
        self.items.iter().filter_map(|i| match i {
            WitItem::Resource(r) => Some(r),
            _ => None,
        })
    }
}

#[derive(Clone, Debug)]
pub enum WitItem {
    Type(WitTypeDef),
    Func(WitFunc),
    Resource(WitResource),
}

#[derive(Clone, Debug)]
pub struct WitTypeDef {
    pub name: String,
    pub kind: WitTypeDefKind,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum WitTypeDefKind {
    /// `enum e { a, b }`: payloads are forbidden.
    Enum(Vec<WitCase>),
    /// `record r { x: t, ... }`.
    Record(Vec<WitField>),
    /// `variant v { a(t), b }`: cases carry optional payloads.
    Variant(Vec<WitCase>),
    /// `flags f { a, b }`.
    Flags(Vec<String>),
    /// `union u { t1, t2 }`: a variant with positional cases.
    Union(Vec<WitType>),
    /// `type n = t`.
    Alias(WitType),
}

#[derive(Clone, Debug)]
pub struct WitCase {
    pub name: String,
    pub payload: Option<WitType>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct WitField {
    pub name: String,
    pub ty: WitType,
    pub span: Span,
}

/// A `resource r { ... }`: an opaque host-owned object whose values cross
/// the boundary as `own<r>`/`borrow<r>` handles, never as host pointers
/// (WebAssembly and WASI specification section 4).
#[derive(Clone, Debug)]
pub struct WitResource {
    pub name: String,
    pub items: Vec<WitResourceItem>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum WitResourceItem {
    /// `constructor(x: t, ...);`.
    Constructor { params: Vec<WitParam>, span: Span },
    /// `m: func(x: t, ...) -> u;`.
    Method {
        name: String,
        params: Vec<WitParam>,
        result: Option<WitType>,
        span: Span,
    },
}

#[derive(Clone, Debug)]
pub struct WitFunc {
    pub name: String,
    pub params: Vec<WitParam>,
    pub result: Option<WitType>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct WitParam {
    pub name: String,
    pub ty: WitType,
    pub span: Span,
}

/// A WIT value type (the interface type grammar).
#[derive(Clone, Debug)]
pub enum WitType {
    Bool(Span),
    U8(Span),
    U16(Span),
    U32(Span),
    U64(Span),
    S8(Span),
    S16(Span),
    S32(Span),
    S64(Span),
    F32(Span),
    F64(Span),
    Char(Span),
    Str(Span),
    List(Box<WitType>, Span),
    Option(Box<WitType>, Span),
    /// `result`, `result<t>`, `result<_, e>`, `result<t, e>`: the ok and
    /// err payloads, each optional.
    Result(Option<Box<WitType>>, Option<Box<WitType>>, Span),
    Tuple(Vec<WitType>, Span),
    /// A reference to a named type of the package.
    Named(String, Span),
    /// `own<r>`: an owned resource handle (ownership transfers).
    Own(String, Span),
    /// `borrow<r>`: a borrowed resource handle (scoped, never owned).
    Borrow(String, Span),
    /// `stream<t>` (WASI 0.3): an asynchronous source or sink, never a
    /// productive `Stream a` (WebAssembly and WASI specification
    /// section 6).
    Stream(Box<WitType>, Span),
    /// `future<t>` (WASI 0.3): a fallible asynchronous completion.
    Future(Box<WitType>, Span),
}

impl WitType {
    pub fn span(&self) -> Span {
        match self {
            WitType::Bool(s)
            | WitType::U8(s)
            | WitType::U16(s)
            | WitType::U32(s)
            | WitType::U64(s)
            | WitType::S8(s)
            | WitType::S16(s)
            | WitType::S32(s)
            | WitType::S64(s)
            | WitType::F32(s)
            | WitType::F64(s)
            | WitType::Char(s)
            | WitType::Str(s)
            | WitType::List(_, s)
            | WitType::Option(_, s)
            | WitType::Result(_, _, s)
            | WitType::Tuple(_, s)
            | WitType::Named(_, s)
            | WitType::Own(_, s)
            | WitType::Borrow(_, s)
            | WitType::Stream(_, s)
            | WitType::Future(_, s) => *s,
        }
    }
}

/// A `world`: the imports and exports of a component, naming package
/// interfaces (WebAssembly and WASI specification sections 2 and 5: a
/// world lists its imports; linking supplies the concrete capabilities).
#[derive(Clone, Debug)]
pub struct WitWorld {
    pub name: String,
    pub imports: Vec<WitWorldItem>,
    pub exports: Vec<WitWorldItem>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct WitWorldItem {
    /// The referenced interface name (`export decoder;`).
    pub iface: String,
    pub span: Span,
}
