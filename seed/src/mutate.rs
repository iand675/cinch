//! Compile-time negative testing (`#[compile_fail]`), automatic vacuity helpers,
//! and compiler-driven semantic mutation testing (`#[check_mutations]`,
//! `#[skip_mutations]`, `#[mutator]`, and `cinch mutate`).

use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::ast;
use crate::lexer::Span;
use crate::{Error, Result};

// ============================================================================
// 1. Compile-time negative testing: `#[compile_fail(...)]`
// ============================================================================

/// Closed set of user-facing compile-time error categories for `#[compile_fail]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CompileFailCategory {
    Type,
    Effect,
    Ownership,
    Refinement,
    Proof,
    Model,
    Law,
    NoAlloc,
    Jpl,
}

impl CompileFailCategory {
    pub const ALL_NAMES: &'static [&'static str] = &[
        "type",
        "effect",
        "ownership",
        "refinement",
        "proof",
        "model",
        "law",
        "no_alloc",
        "jpl",
    ];

    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "type" => Some(Self::Type),
            "effect" => Some(Self::Effect),
            "ownership" => Some(Self::Ownership),
            "refinement" => Some(Self::Refinement),
            "proof" => Some(Self::Proof),
            "model" => Some(Self::Model),
            "law" => Some(Self::Law),
            "no_alloc" => Some(Self::NoAlloc),
            "jpl" => Some(Self::Jpl),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Type => "type",
            Self::Effect => "effect",
            Self::Ownership => "ownership",
            Self::Refinement => "refinement",
            Self::Proof => "proof",
            Self::Model => "model",
            Self::Law => "law",
            Self::NoAlloc => "no_alloc",
            Self::Jpl => "jpl",
        }
    }
}

#[derive(Clone, Debug)]
pub struct CompileFailSpec {
    pub category: Option<CompileFailCategory>,
    pub contains: Option<String>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct CompileFailCase {
    pub module: String,
    pub target_name: String,
    pub spec: CompileFailSpec,
    pub decls: Vec<ast::Decl>,
}

fn unquote_string(raw: &str) -> Option<String> {
    let s = raw.trim();
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        let inner = &s[1..s.len() - 1];
        let mut out = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                match chars.next() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some('r') => out.push('\r'),
                    Some('"') => out.push('"'),
                    Some('\\') => out.push('\\'),
                    Some(other) => {
                        out.push('\\');
                        out.push(other);
                    }
                    None => out.push('\\'),
                }
            } else {
                out.push(c);
            }
        }
        Some(out)
    } else {
        None
    }
}

fn strip_outer_parens(raw: &str) -> &str {
    let s = raw.trim();
    if s.starts_with('(') && s.ends_with(')') {
        let mut depth = 0usize;
        let mut in_str = false;
        let mut esc = false;
        let mut wraps_all = true;
        for (idx, ch) in s.char_indices() {
            if in_str {
                if esc {
                    esc = false;
                } else if ch == '\\' {
                    esc = true;
                } else if ch == '"' {
                    in_str = false;
                }
                continue;
            }
            match ch {
                '"' => in_str = true,
                '(' | '[' => depth += 1,
                ')' | ']' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 && idx + ch.len_utf8() < s.len() {
                        wraps_all = false;
                        break;
                    }
                }
                _ => {}
            }
        }
        if wraps_all {
            return s[1..s.len() - 1].trim();
        }
    }
    s
}

fn split_top_level_commas(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut depth = 0usize;
    let mut in_str = false;
    let mut esc = false;
    for ch in raw.chars() {
        if in_str {
            cur.push(ch);
            if esc {
                esc = false;
            } else if ch == '\\' {
                esc = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        match ch {
            '"' => {
                in_str = true;
                cur.push(ch);
            }
            '(' | '[' | '{' => {
                depth += 1;
                cur.push(ch);
            }
            ')' | ']' | '}' => {
                depth = depth.saturating_sub(1);
                cur.push(ch);
            }
            ',' if depth == 0 => {
                let piece = cur.trim().to_string();
                if !piece.is_empty() {
                    out.push(piece);
                }
                cur.clear();
            }
            _ => cur.push(ch),
        }
    }
    let tail = cur.trim().to_string();
    if !tail.is_empty() {
        out.push(tail);
    }
    out
}

/// Parse `#[compile_fail]`, `#[compile_fail("msg")]`, `#[compile_fail(cat)]`,
/// or `#[compile_fail(cat, "msg")]`.
pub fn parse_compile_fail_attr(attr: &ast::Attribute) -> Result<CompileFailSpec> {
    let Some(raw_args) = attr.args.as_deref() else {
        return Ok(CompileFailSpec {
            category: None,
            contains: None,
            span: attr.span,
        });
    };
    let inner = strip_outer_parens(raw_args);
    if inner.is_empty() {
        return Ok(CompileFailSpec {
            category: None,
            contains: None,
            span: attr.span,
        });
    }
    let parts = split_top_level_commas(inner);
    match parts.as_slice() {
        [one] => {
            if let Some(msg) = unquote_string(one) {
                Ok(CompileFailSpec {
                    category: None,
                    contains: Some(msg),
                    span: attr.span,
                })
            } else if let Some(cat) = CompileFailCategory::parse(one) {
                Ok(CompileFailSpec {
                    category: Some(cat),
                    contains: None,
                    span: attr.span,
                })
            } else {
                Err(Error::at(
                    attr.span,
                    format!(
                        "unknown `#[compile_fail]` category `{one}`: expected one of {}",
                        CompileFailCategory::ALL_NAMES
                            .iter()
                            .map(|n| format!("`{n}`"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                ))
            }
        }
        [first, second] => {
            let Some(cat) = CompileFailCategory::parse(first) else {
                return Err(Error::at(
                    attr.span,
                    format!(
                        "unknown `#[compile_fail]` category `{first}`: expected one of {}",
                        CompileFailCategory::ALL_NAMES
                            .iter()
                            .map(|n| format!("`{n}`"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                ));
            };
            let msg = if let Some(m) = unquote_string(second) {
                m
            } else if let Some(rhs) = second.strip_prefix("contains") {
                let rhs = rhs.trim();
                let rhs = rhs.strip_prefix('=').map(str::trim).unwrap_or("");
                unquote_string(rhs).ok_or_else(|| {
                    Error::at(
                        attr.span,
                        "`#[compile_fail(category, \"message\")]` expects a quoted message substring",
                    )
                })?
            } else {
                return Err(Error::at(
                    attr.span,
                    "`#[compile_fail(category, \"message\")]` expects a quoted message substring as its second argument",
                ));
            };
            Ok(CompileFailSpec {
                category: Some(cat),
                contains: Some(msg),
                span: attr.span,
            })
        }
        _ => Err(Error::at(
            attr.span,
            "`#[compile_fail]` accepts at most a category identifier and a quoted message substring (e.g. `#[compile_fail(proof, \"disproved\")]`)",
        )),
    }
}

/// A checker limitation or ill-typed candidate is not evidence that a test
/// observed a behavioral regression.
pub(crate) fn mutation_failure_is_observation(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    !["unsupported", "unimplemented", "not implemented", "fuel exhausted",
      "incompatible carriers", "ill-sorted", "type mismatch", "unknown name"]
        .iter().any(|fragment| lower.contains(fragment))
        && !matches!(classify_error_category(message),
            CompileFailCategory::Type | CompileFailCategory::Effect)
}

/// Classify a compiler error message into the closed user-facing category set.
pub fn classify_error_category(message: &str) -> CompileFailCategory {
    let lower = message.to_ascii_lowercase();
    if lower.contains("temporal ")
        || lower.contains("machine `")
        || lower.contains("refinement violation (`refines")
        || lower.contains("refinement liveness violation")
        || lower.contains("vacuous temporal contract")
        || lower.contains("state exploration cap")
        || lower.contains("unsound symmetry reduction")
        || lower.contains("deadlock")
        || lower.contains("unexplored machine")
    {
        return CompileFailCategory::Model;
    }
    if lower.contains("bv_decide")
        || lower.contains("vacuous proof hypothesis")
        || lower.contains("tactic `")
        || lower.contains("disproved")
        || lower.contains("could not prove")
        || lower.contains("proof hole")
        || lower.contains("proof `")
        || lower.contains("by todo")
    {
        return CompileFailCategory::Proof;
    }
    if lower.contains("class law")
        || lower.contains("law `")
        || lower.contains("commutative.")
        || lower.contains("semigroup.")
        || lower.contains("monoid.")
        || lower.contains("idempotent.")
    {
        return CompileFailCategory::Law;
    }
    if lower.contains("#[no-alloc]")
        || lower.contains("no-alloc")
        || lower.contains("#[alloc")
        || lower.contains("allocation budget")
        || lower.contains("may allocate")
    {
        return CompileFailCategory::NoAlloc;
    }
    if lower.contains("jpl")
        || lower.contains("#[recursion")
        || lower.contains("#[max-lines")
        || lower.contains("#[max-complexity")
        || lower.contains("#[assert-min")
        || lower.contains("#[no-raw-ptr]")
        || lower.contains("#[no-macros]")
        || lower.contains("#[stack")
    {
        return CompileFailCategory::Jpl;
    }
    if lower.contains("linear")
        || lower.contains("affine")
        || lower.contains("multiplicity")
        || lower.contains("used more than once")
        || lower.contains("consumed")
        || lower.contains("region escape")
        || lower.contains("escapes its region")
        || lower.contains("borrow")
    {
        return CompileFailCategory::Ownership;
    }
    if lower.contains("unhandled effect")
        || lower.contains("effect row")
        || lower.contains("effect `")
        || lower.contains("capability")
        || lower.contains("pure function cannot perform")
        || lower.contains("missing effect")
    {
        return CompileFailCategory::Effect;
    }
    if lower.contains("refinement")
        || lower.contains("the obligation `")
        || lower.contains("dec`/`decide`")
        || lower.contains("cannot discharge")
        || lower.contains("out of range")
        || lower.contains("predicate")
    {
        return CompileFailCategory::Refinement;
    }
    CompileFailCategory::Type
}

fn decl_subject_name(decl: &ast::Decl) -> Option<String> {
    match decl {
        ast::Decl::Attributed { inner, .. } => decl_subject_name(inner),
        ast::Decl::ValueSig { name, .. } => Some(name.text.clone()),
        ast::Decl::Equation { eq, .. } => Some(eq.name.text.clone()),
        ast::Decl::Machine(m) => Some(m.name.text.clone()),
        ast::Decl::Contract(c) => Some(c.name.text.clone()),
        ast::Decl::Refines(r) => Some(format!("refines:{}:{}", r.concrete.text, r.abstract_target.text)),
        ast::Decl::Instance(i) => Some(i.name.text.clone()),
        _ => None,
    }
}

fn decl_allows_compile_fail(decl: &ast::Decl) -> bool {
    match decl {
        ast::Decl::Attributed { inner, .. } => decl_allows_compile_fail(inner),
        ast::Decl::ValueSig { .. }
        | ast::Decl::Equation { .. }
        | ast::Decl::Machine(_)
        | ast::Decl::Contract(_)
        | ast::Decl::Refines(_)
        | ast::Decl::Instance(_) => true,
        _ => false,
    }
}

fn strip_compile_fail_attrs(decl: &ast::Decl) -> Result<(Option<CompileFailSpec>, ast::Decl)> {
    match decl {
        ast::Decl::Attributed { attrs, inner } => {
            let mut found: Option<CompileFailSpec> = None;
            let mut kept = Vec::new();
            for attr in attrs {
                if attr.name() == "compile_fail" {
                    if found.is_some() {
                        return Err(Error::at(
                            attr.span,
                            "duplicate `#[compile_fail]` attribute on one declaration",
                        ));
                    }
                    found = Some(parse_compile_fail_attr(attr)?);
                } else {
                    kept.push(attr.clone());
                }
            }
            let (nested_spec, stripped_inner) = strip_compile_fail_attrs(inner)?;
            if found.is_some() && nested_spec.is_some() {
                return Err(Error::at(
                    found.unwrap().span,
                    "duplicate `#[compile_fail]` attribute on one declaration",
                ));
            }
            let spec = found.or(nested_spec);
            let rebuilt = if kept.is_empty() {
                stripped_inner
            } else {
                ast::Decl::Attributed {
                    attrs: kept,
                    inner: Box::new(stripped_inner),
                }
            };
            Ok((spec, rebuilt))
        }
        other => Ok((None, other.clone())),
    }
}

fn decl_has_compile_fail_attr(mut decl: &ast::Decl) -> bool {
    while let ast::Decl::Attributed { attrs, inner } = decl {
        if attrs.iter().any(|attr| attr.name() == "compile_fail") {
            return true;
        }
        decl = inner;
    }
    false
}

/// Fast zero-allocation check for whether any module contains a `#[compile_fail]` attribute.
pub fn any_compile_fail_attr(modules: &[ast::Module]) -> bool {
    modules
        .iter()
        .any(|m| m.decls.iter().any(decl_has_compile_fail_attr))
}

/// Extract every `#[compile_fail]` declaration (plus sibling equations of the
/// same function/proof name in the same module) out of `modules`.
pub fn extract_compile_fail_cases(
    modules: &[ast::Module],
) -> Result<(Vec<ast::Module>, Vec<CompileFailCase>)> {
    let mut cleaned_modules = Vec::with_capacity(modules.len());
    let mut cases = Vec::new();

    for m in modules {
        // Pass 1: discover all `#[compile_fail]` annotated declarations and their names.
        let mut cf_by_index: HashMap<usize, (CompileFailSpec, ast::Decl, String)> = HashMap::new();
        let mut cf_value_names: HashMap<String, usize> = HashMap::new();
        for (idx, d) in m.decls.iter().enumerate() {
            if !decl_has_compile_fail_attr(d) {
                continue;
            }
            let (spec_opt, stripped) = strip_compile_fail_attrs(d)?;
            if let Some(spec) = spec_opt {
                if !decl_allows_compile_fail(&stripped) {
                    return Err(Error::at(
                        spec.span,
                        "`#[compile_fail]` can annotate functions, `proof`, `instance`, `machine`, `contract`, or `refines` declarations",
                    ));
                }
                let tname = decl_subject_name(&stripped).unwrap_or_else(|| format!("decl#{idx}"));
                if matches!(
                    stripped,
                    ast::Decl::ValueSig { .. }
                        | ast::Decl::Equation { .. }
                        | ast::Decl::Attributed { .. }
                ) {
                    if let Some(name) = decl_subject_name(&stripped) {
                        cf_value_names.entry(name).or_insert(idx);
                    }
                }
                cf_by_index.insert(idx, (spec, stripped, tname));
            }
        }

        if cf_by_index.is_empty() {
            cleaned_modules.push(m.clone());
            continue;
        }

        // Pass 2: group sibling equations for the same function/proof name with the
        // `#[compile_fail]` signature, and strip all negative-test declarations from
        // the clean module.
        let mut grouped: HashMap<usize, Vec<ast::Decl>> = HashMap::new();
        let mut clean_decls = Vec::new();
        for (idx, d) in m.decls.iter().enumerate() {
            if let Some((_, stripped, _)) = cf_by_index.get(&idx) {
                grouped.entry(idx).or_default().push(stripped.clone());
                continue;
            }
            if let Some(name) = decl_subject_name(d) {
                if let Some(&owner_idx) = cf_value_names.get(&name) {
                    let is_fn_piece = matches!(
                        d,
                        ast::Decl::ValueSig { .. }
                            | ast::Decl::Equation { .. }
                            | ast::Decl::Attributed { .. }
                    );
                    if is_fn_piece {
                        grouped.entry(owner_idx).or_default().push(d.clone());
                        continue;
                    }
                }
            }
            clean_decls.push(d.clone());
        }

        let mut indices: Vec<usize> = cf_by_index.keys().copied().collect();
        indices.sort_unstable();
        for idx in indices {
            let (spec, _, target_name) = cf_by_index.remove(&idx).unwrap();
            let decls = grouped.remove(&idx).unwrap_or_default();
            cases.push(CompileFailCase {
                module: m.name.text.clone(),
                target_name,
                spec,
                decls,
            });
        }

        let mut cm = m.clone();
        cm.decls = clean_decls;
        cleaned_modules.push(cm);
    }

    Ok((cleaned_modules, cases))
}

/// Check an isolated compilation result against a `CompileFailCase`.
pub fn verify_compile_fail_result(
    case: &CompileFailCase,
    outcome: std::result::Result<(), Error>,
) -> Result<()> {
    match outcome {
        Ok(()) => Err(Error::at(
            case.spec.span,
            format!(
                "`#[compile_fail]` declaration `{}` in module `{}` unexpectedly compiled without error",
                case.target_name, case.module
            ),
        )),
        Err(err) => {
            let actual_cat = classify_error_category(&err.message);
            if let Some(want_cat) = case.spec.category {
                if actual_cat != want_cat {
                    return Err(Error::at(
                        case.spec.span,
                        format!(
                            "`#[compile_fail({})]` on `{}` failed in category `{}` instead of `{}`: {}",
                            want_cat.as_str(),
                            case.target_name,
                            actual_cat.as_str(),
                            want_cat.as_str(),
                            err.message
                        ),
                    ));
                }
            }
            if let Some(want_sub) = &case.spec.contains {
                if !err.message.contains(want_sub.as_str()) {
                    return Err(Error::at(
                        case.spec.span,
                        format!(
                            "`#[compile_fail]` on `{}` failed, but diagnostic did not contain {:?}: {}",
                            case.target_name, want_sub, err.message
                        ),
                    ));
                }
            }
            Ok(())
        }
    }
}

// ============================================================================
// 2. Mutation attributes: `#[check_mutations]`, `#[skip_mutations]`, `#[mutator]`
// ============================================================================

#[derive(Clone, Debug)]
pub struct CheckMutationsSpec {
    /// Language-level mutator identifiers (empty means default built-in suite).
    pub mutators: Vec<String>,
    pub span: Span,
}

fn is_valid_ident_path(s: &str) -> bool {
    if s.is_empty() || s.starts_with('"') || s.ends_with('"') {
        return false;
    }
    s.split('.').all(|seg| {
        !seg.is_empty()
            && seg
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    })
}

/// Parse `#[check_mutations]` or `#[check_mutations(mutators = [ident1, Mod.ident2])]`.
/// Strictly rejects string literals so mutators are always language-level identifiers.
pub fn parse_check_mutations_attr(attr: &ast::Attribute) -> Result<CheckMutationsSpec> {
    let Some(raw_args) = attr.args.as_deref() else {
        return Ok(CheckMutationsSpec {
            mutators: Vec::new(),
            span: attr.span,
        });
    };
    let inner = strip_outer_parens(raw_args);
    if inner.is_empty() {
        return Ok(CheckMutationsSpec {
            mutators: Vec::new(),
            span: attr.span,
        });
    }
    let Some(rhs) = inner.strip_prefix("mutators") else {
        return Err(Error::at(
            attr.span,
            "`#[check_mutations(...)]` expects `mutators = [ident1, ident2, ...]`",
        ));
    };
    let rhs = rhs.trim();
    let Some(rhs) = rhs.strip_prefix('=') else {
        return Err(Error::at(
            attr.span,
            "`#[check_mutations(mutators = [...])]` expects `=` before the mutator list",
        ));
    };
    let rhs = rhs.trim();
    if !(rhs.starts_with('[') && rhs.ends_with(']')) {
        return Err(Error::at(
            attr.span,
            "`mutators = [...]` expects a bracketed list of mutator identifiers",
        ));
    }
    let list_body = rhs[1..rhs.len() - 1].trim();
    if list_body.is_empty() {
        return Ok(CheckMutationsSpec {
            mutators: Vec::new(),
            span: attr.span,
        });
    }
    let mut mutators = Vec::new();
    for item in split_top_level_commas(list_body) {
        if item.starts_with('"') || item.ends_with('"') {
            return Err(Error::at(
                attr.span,
                format!(
                    "`mutators = [...]` takes language-level identifiers, not string literal `{item}`"
                ),
            ));
        }
        if !is_valid_ident_path(&item) {
            return Err(Error::at(
                attr.span,
                format!("invalid mutator identifier `{item}` in `#[check_mutations]`"),
            ));
        }
        mutators.push(item);
    }
    Ok(CheckMutationsSpec {
        mutators,
        span: attr.span,
    })
}

/// Validate `#[mutator]` (takes no arguments; the function's own identifier is its name).
pub fn validate_mutator_attr(attr: &ast::Attribute) -> Result<()> {
    if let Some(raw) = attr.args.as_deref() {
        if !strip_outer_parens(raw).is_empty() {
            return Err(Error::at(
                attr.span,
                "`#[mutator]` takes no arguments; the annotated function's own identifier is its mutator name",
            ));
        }
    }
    Ok(())
}

/// Validate `#[skip_mutations]` (takes no arguments).
pub fn validate_skip_mutations_attr(attr: &ast::Attribute) -> Result<()> {
    if let Some(raw) = attr.args.as_deref() {
        if !strip_outer_parens(raw).is_empty() {
            return Err(Error::at(
                attr.span,
                "`#[skip_mutations]` takes no arguments",
            ));
        }
    }
    Ok(())
}

// ============================================================================
// 3. Semantic AST/Core Mutation Engine & Algebraic Law Awareness
// ============================================================================

#[derive(Clone, Debug)]
pub struct MutationTarget {
    pub module: String,
    pub fn_name: String,
    pub spec: CheckMutationsSpec,
}

#[derive(Clone, Debug)]
pub struct AstMutant {
    pub id: usize,
    pub module: String,
    pub fn_name: String,
    pub description: String,
    pub span: Span,
    pub mutated_modules: Vec<ast::Module>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MutantOutcome {
    Killed,
    Equivalent,
    Survived,
    TimedOut,
}

impl MutantOutcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Killed => "killed",
            Self::Equivalent => "equivalent",
            Self::Survived => "survived",
            Self::TimedOut => "timed_out",
        }
    }
}

#[derive(Clone, Debug)]
pub struct MutantReport {
    pub id: usize,
    pub module: String,
    pub fn_name: String,
    pub description: String,
    pub outcome: MutantOutcome,
    pub detail: String,
}

#[derive(Clone, Debug)]
pub struct MutationSummary {
    pub reports: Vec<MutantReport>,
}

impl MutationSummary {
    pub fn killed(&self) -> usize {
        self.reports.iter().filter(|r| r.outcome == MutantOutcome::Killed).count()
    }
    pub fn equivalent(&self) -> usize {
        self.reports.iter().filter(|r| r.outcome == MutantOutcome::Equivalent).count()
    }
    pub fn survived(&self) -> usize {
        self.reports.iter().filter(|r| r.outcome == MutantOutcome::Survived).count()
    }
    pub fn timed_out(&self) -> usize {
        self.reports.iter().filter(|r| r.outcome == MutantOutcome::TimedOut).count()
    }
}

/// Collect in-scope declared `#[mutator]` function names and `#[check_mutations]` targets.
pub fn collect_mutation_metadata(
    modules: &[ast::Module],
) -> Result<(Vec<MutationTarget>, HashSet<String>, HashSet<String>)> {
    let mut targets = Vec::new();
    let mut skip_fns = HashSet::new();
    let mut mutator_fns = HashSet::new();

    for m in modules {
        for d in &m.decls {
            let mut cur = d;
            let mut attrs = Vec::new();
            while let ast::Decl::Attributed { attrs: a, inner } = cur {
                attrs.extend(a.iter().cloned());
                cur = inner;
            }
            let Some(name) = decl_subject_name(cur) else {
                continue;
            };
            let qname = format!("{}.{}", m.name.text, name);
            for a in &attrs {
                match a.name().as_str() {
                    "mutator" => {
                        validate_mutator_attr(a)?;
                        mutator_fns.insert(name.clone());
                        mutator_fns.insert(qname.clone());
                    }
                    "skip_mutations" => {
                        validate_skip_mutations_attr(a)?;
                        skip_fns.insert(qname.clone());
                    }
                    "check_mutations" => {
                        let spec = parse_check_mutations_attr(a)?;
                        targets.push(MutationTarget {
                            module: m.name.text.clone(),
                            fn_name: name.clone(),
                            spec,
                        });
                    }
                    _ => {}
                }
            }
        }
    }


    Ok((targets, skip_fns, mutator_fns))
}


fn unwrap_decl_equation(d: &ast::Decl) -> Option<&ast::Equation> {
    match d {
        ast::Decl::Attributed { inner, .. } => unwrap_decl_equation(inner),
        ast::Decl::Equation { modifier: None, eq } => Some(eq),
        _ => None,
    }
}


fn replace_decl_equation_body(d: &mut ast::Decl, new_body: ast::Term) {
    match d {
        ast::Decl::Attributed { inner, .. } => replace_decl_equation_body(inner, new_body),
        ast::Decl::Equation { eq, .. } => std::sync::Arc::make_mut(eq).body = new_body,
        _ => {}
    }
}

/// Build an equivalence-checking module cloning `fn_name` as `__orig_<fn>` and
/// `__mut_<fn>`, plus a `proof __equiv_check ... = by bv_decide` if the target
/// function has a simple bit-vector signature. Returns `None` if the function
/// is outside the bit-vector fragment.
pub fn build_bv_equiv_check_modules(
    orig_modules: &[ast::Module],
    mut_modules: &[ast::Module],
    target_module: &str,
    target_fn: &str,
) -> Option<Vec<ast::Module>> {
    let m_idx = orig_modules.iter().position(|m| m.name.text == target_module)?;
    let orig_m = &orig_modules[m_idx];
    let mut_m = &mut_modules[m_idx];

    // Find signature & single equation of `target_fn`
    let mut sig_ty: Option<ast::Type> = None;
    let mut orig_eq: Option<ast::Equation> = None;
    let mut mut_eq: Option<ast::Equation> = None;
    let mut sig_span = Span::new(1, 1);
    for d in &orig_m.decls {
        let mut cur = d;
        while let ast::Decl::Attributed { inner, .. } = cur {
            cur = inner;
        }
        match cur {
            ast::Decl::ValueSig { name, modifier: None, ty, span, .. } if name.text == target_fn => {
                sig_ty = Some(ty.clone());
                sig_span = *span;
            }
            ast::Decl::Equation { modifier: None, eq } if eq.name.text == target_fn => {
                if orig_eq.is_some() {
                    return None; // multi-clause
                }
                orig_eq = Some((**eq).clone());
            }
            _ => {}
        }
    }
    for d in &mut_m.decls {
        if let Some(eq) = unwrap_decl_equation(d) {
            if eq.name.text == target_fn {
                mut_eq = Some(eq.clone());
            }
        }
    }

    let (ty, mut oeq, mut meq) = (sig_ty?, orig_eq?, mut_eq?);
    let (param_tys, ret_ty) = split_simple_bv_fn_ty(&ty)?;
    if param_tys.is_empty() || param_tys.len() != oeq.pats.len() || meq.pats.len() != param_tys.len()
    {
        return None;
    }
    let _ = ret_ty;

    let orig_name = format!("__cinch_equiv_orig_{}", target_fn.replace('-', "_"));
    let mut_name = format!("__cinch_equiv_mut_{}", target_fn.replace('-', "_"));
    oeq.name.text = orig_name.clone();
    meq.name.text = mut_name.clone();

    let mut check_mods = orig_modules.to_vec();
    let cm = &mut check_mods[m_idx];
    cm.decls.push(ast::Decl::ValueSig {
        name: ast::Name::new(&orig_name, sig_span),
        modifier: None,
        owned_attrs: Vec::new(),
        ty: ty.clone(),
        span: sig_span,
    });
    cm.decls.push(ast::Decl::Equation {
        modifier: None,
        eq: std::sync::Arc::new(oeq),
    });
    cm.decls.push(ast::Decl::ValueSig {
        name: ast::Name::new(&mut_name, sig_span),
        modifier: None,
        owned_attrs: Vec::new(),
        ty: ty.clone(),
        span: sig_span,
    });
    cm.decls.push(ast::Decl::Equation {
        modifier: None,
        eq: std::sync::Arc::new(meq),
    });

    // Synthesize:
    //   proof __cinch_equiv_proof :: (p0 :: T0) -> ... -> Eq (__orig p0 ...) (__mut p0 ...)
    //   proof __cinch_equiv_proof p0 ... = by bv_decide
    let arg_names: Vec<String> = (0..param_tys.len()).map(|i| format!("__eq_p{i}")).collect();
    let make_ty_call = |fname: &str| {
        let mut t = ast::Type::Var(ast::Name::new(fname, sig_span), sig_span);
        for a in &arg_names {
            t = ast::Type::App(
                Box::new(t),
                Box::new(ast::Type::Var(ast::Name::new(a, sig_span), sig_span)),
                sig_span,
            );
        }
        t
    };
    let eq_con = ast::Type::Con(
        ast::ConPath {
            segments: vec![ast::Name::new("Eq", sig_span)],
        },
        sig_span,
    );
    let eq_goal = ast::Type::App(
        Box::new(ast::Type::App(
            Box::new(eq_con),
            Box::new(make_ty_call(&orig_name)),
            sig_span,
        )),
        Box::new(make_ty_call(&mut_name)),
        sig_span,
    );
    let mut proof_ty = eq_goal;
    for (aname, pty) in arg_names.iter().zip(param_tys.iter()).rev() {
        proof_ty = ast::Type::DepFun(
            ast::Name::new(aname, sig_span),
            Box::new(pty.clone()),
            None,
            None,
            Box::new(proof_ty),
            sig_span,
        );
    }
    let proof_name = format!("__cinch_equiv_proof_{}", target_fn.replace('-', "_"));
    cm.decls.push(ast::Decl::ValueSig {
        name: ast::Name::new(&proof_name, sig_span),
        modifier: Some(ast::Name::new("proof", sig_span)),
        owned_attrs: Vec::new(),
        ty: proof_ty,
        span: sig_span,
    });
    cm.decls.push(ast::Decl::Equation {
        modifier: Some(ast::Name::new("proof", sig_span)),
        eq: std::sync::Arc::new(ast::Equation {
            attrs: Vec::new(),
            name: ast::Name::new(&proof_name, sig_span),
            pats: arg_names
                .iter()
                .map(|a| ast::Pat::Var(ast::Name::new(a, sig_span), sig_span))
                .collect(),
            guard: None,
            body: ast::Term::App(
                Box::new(ast::Term::Var(ast::VarPath {
                    quals: Vec::new(),
                    name: ast::Name::new("by", sig_span),
                })),
                vec![ast::Term::Var(ast::VarPath {
                    quals: Vec::new(),
                    name: ast::Name::new("bv_decide", sig_span),
                })],
                sig_span,
            ),
            locals: Vec::new(),
            span: sig_span,
        }),
    });

    Some(check_mods)
}

fn is_bv_scalar_type(ty: &ast::Type) -> bool {
    match ty {
        ast::Type::Con(cp, _) => {
            cp.segments.len() == 1
                && matches!(
                    cp.segments[0].text.as_str(),
                    "Bool" | "U8" | "U16" | "U32" | "U64" | "I8" | "I16" | "I32" | "I64"
                )
        }
        _ => false,
    }
}

fn split_simple_bv_fn_ty(ty: &ast::Type) -> Option<(Vec<ast::Type>, ast::Type)> {
    let mut params = Vec::new();
    let mut cur = ty;
    loop {
        match cur {
            ast::Type::DepFun(_, dom, _, None, cod, _) => {
                if !is_bv_scalar_type(dom) {
                    return None;
                }
                params.push((**dom).clone());
                cur = cod;
            }
            ast::Type::Fun { arg, eff: None, res, .. } => {
                if !is_bv_scalar_type(arg) {
                    return None;
                }
                params.push((**arg).clone());
                cur = res;
            }
            other => {
                if is_bv_scalar_type(other) {
                    return Some((params, other.clone()));
                }
                return None;
            }
        }
    }
}

// ============================================================================
// 4. `cinch mutate` CLI entrypoint
// ============================================================================

/// Execute `cinch mutate [--verify | --tests] [--fn <name>] [--mutators <a,b>] [--json] <file.cinch>`.
pub fn cli(args: &[String]) -> i32 {
    let mut mode_verify = false;
    let mut mode_tests = false;
    let mut json_out = false;
    let mut filter_fn: Option<String> = None;
    let mut mutators: Vec<String> = Vec::new();
    let mut file: Option<String> = None;

    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--verify" => mode_verify = true,
            "--tests" => mode_tests = true,
            "--json" => json_out = true,
            "--fn" => {
                if let Some(v) = args.get(i + 1) {
                    filter_fn = Some(v.clone());
                    i += 1;
                } else {
                    eprintln!("cinch mutate: `--fn` requires a function name");
                    return 2;
                }
            }
            "--mutators" => {
                if let Some(v) = args.get(i + 1) {
                    for part in v.split(',') {
                        let p = part.trim();
                        if !p.is_empty() {
                            if p.starts_with('"') || p.ends_with('"') || !is_valid_ident_path(p) {
                                eprintln!(
                                    "cinch mutate: invalid mutator identifier `{p}` (use language-level identifiers, not strings)"
                                );
                                return 2;
                            }
                            mutators.push(p.to_string());
                        }
                    }
                    i += 1;
                } else {
                    eprintln!("cinch mutate: `--mutators` requires a comma-separated list of identifiers");
                    return 2;
                }
            }
            "--help" | "-h" => {
                println!(
                    "usage: cinch mutate [--verify | --tests] [--fn <name>] [--mutators <a,b>] [--json] <file.cinch>"
                );
                return 0;
            }
            other if other.starts_with('-') => {
                eprintln!("cinch mutate: unknown flag `{other}`");
                return 2;
            }
            path => file = Some(path.to_string()),
        }
        i += 1;
    }

    let Some(entry_path) = file else {
        eprintln!(
            "usage: cinch mutate [--verify | --tests] [--fn <name>] [--mutators <a,b>] [--json] <file.cinch>"
        );
        return 2;
    };
    if !mode_verify && !mode_tests {
        mode_verify = true;
        mode_tests = true;
    }

    match run_mutate_cli(
        Path::new(&entry_path),
        mode_verify,
        mode_tests,
        filter_fn.as_deref(),
        &mutators,
        json_out,
    ) {
        Ok(survived) => {
            if survived == 0 {
                0
            } else {
                1
            }
        }
        Err(msg) => {
            eprintln!("cinch mutate: {msg}");
            1
        }
    }
}

fn load_mutate_sources(
    entry: &Path,
) -> Result<(
    crate::driver::PreludeSources,
    Vec<ast::Module>,
    crate::check::StagingCx,
)> {
    let mut prelude = crate::driver::parse_prelude(&[])?;
    let root = entry.parent().unwrap_or_else(|| Path::new("."));
    let pkg_root = {
        let mut cur = Some(root);
        let mut found = None;
        while let Some(d) = cur {
            if d.join(".cinchpkg").is_file() {
                found = Some(d.to_path_buf());
                break;
            }
            cur = d.parent();
        }
        found
    };
    let mut visited: HashSet<std::path::PathBuf> = HashSet::new();
    let mut ordered_files: Vec<(std::path::PathBuf, String)> = Vec::new();
    let mut queue: Vec<std::path::PathBuf> = vec![entry.to_path_buf()];
    let mut module_files = HashMap::new();
    let mut dependencies = std::collections::BTreeMap::new();
    let mut entry_modules = Vec::new();

    while let Some(path) = queue.pop() {
        let canon = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        if !visited.insert(canon) {
            continue;
        }
        let text = std::fs::read_to_string(&path)
            .map_err(|e| Error::plain(format!("{}: {e}", path.display())))?;
        let scanned = crate::driver::scan_file(&text, &path.display().to_string())?;
        let index = ordered_files.len();
        for (module, imports) in scanned.modules {
            if index == 0 { entry_modules.push(module.clone()); }
            if module_files.insert(module.clone(), index).is_some() {
                return Err(Error::plain(format!("module {module} is declared by more than one source")));
            }
            for (import, _) in &imports {
                let rel_slash = import.replace('.', "/") + ".cinch";
                let rel_dot = format!("{import}.cinch");
                let mut candidates = vec![root.join(&rel_dot), root.join(&rel_slash)];
                if let Some(package_root) = &pkg_root { candidates.push(package_root.join(&rel_slash)); }
                if let Some(candidate) = candidates.into_iter().find(|candidate| candidate.is_file()) {
                    queue.push(candidate);
                }
            }
            dependencies.insert(module, imports.into_iter().map(|(module, _)| crate::interface::IfaceRef {
                module, iface_hash: String::new(),
            }).collect::<Vec<_>>());
        }
        ordered_files.push((path, text));
    }
    for (module, imports) in &mut dependencies {
        imports.retain(|import| import.module != *module && module_files.contains_key(&import.module));
    }
    let order = crate::interface::topo_order(&dependencies).map_err(|error| Error::plain(error.to_string()))?;

    let mut modules = Vec::new();
    let mut files = HashMap::new();
    let mut fixity_map = prelude.fixities.clone();
    let mut import_tables = prelude.exported_fixities.clone();
    let mut parsed_files = HashSet::new();
    let mut parsed_modules = HashMap::new();
    for name in order {
        let index = module_files[&name];
        let (path, text) = &ordered_files[index];
        let label = path.display().to_string();
        if parsed_files.insert(index) {
            let parsed = crate::driver::parse_source(text, &label, &prelude.base, &import_tables)?;
            fixity_map.extend(parsed.fixities);
            import_tables.extend(parsed.exported_fixities);
            for module in parsed.modules {
                files.insert(module.name.text.clone(), label.clone());
                parsed_modules.insert(module.name.text.clone(), module);
            }
        }
        modules.push(parsed_modules.remove(&name).ok_or_else(||
            Error::plain(format!("{label}: missing scanned module {name}")))?);
    }
    // As in the ordinary driver, explicit source shadows the embedded family.
    let source_names: HashSet<&str> = modules.iter().map(|module| module.name.text.as_str()).collect();
    prelude.modules.retain(|module| !source_names.contains(module.name.text.as_str()));
    let mut scx = crate::check::StagingCx::default();
    scx.mode = crate::check::StageMode::Refresh;
    scx.fixities = fixity_map;
    scx.files = files;
    scx.entry_modules = entry_modules;
    Ok((prelude, modules, scx))
}

// A CLI run owns the mutation gate; recursively invoking the source attribute
// while checking a mutant would measure mutations of mutations instead.
fn strip_mutation_gates(decl: &ast::Decl) -> ast::Decl {
    match decl {
        ast::Decl::Attributed { attrs, inner } => {
            let inner = strip_mutation_gates(inner);
            let attrs: Vec<_> = attrs.iter()
                .filter(|attr| attr.name() != "check_mutations")
                .cloned().collect();
            if attrs.is_empty() { inner }
            else { ast::Decl::Attributed { attrs, inner: Box::new(inner) } }
        }
        other => other.clone(),
    }
}

fn build_schemata_modules(
    base_modules: &[ast::Module],
    mutants: &[AstMutant],
) -> Vec<ast::Module> {
    let mut mods = base_modules.to_vec();
    let sp = Span::new(1, 1);
    let mut by_mod_fn: HashMap<(String, String), Vec<(usize, ast::Term)>> = HashMap::new();
    for m in mutants {
        if let Some(mod_ast) = m.mutated_modules.iter().find(|mm| mm.name.text == m.module) {
            for d in &mod_ast.decls {
                if let Some(eq) = unwrap_decl_equation(d) {
                    if eq.name.text == m.fn_name {
                        by_mod_fn
                            .entry((m.module.clone(), m.fn_name.clone()))
                            .or_default()
                            .push((m.id, eq.body.clone()));
                        break;
                    }
                }
            }
        }
    }

    let mut mutated_mods: HashSet<String> = HashSet::new();
    for (mname, fname) in by_mod_fn.keys() {
        mutated_mods.insert(mname.clone());
        let _ = fname;
    }

    for m in &mut mods {
        if !mutated_mods.contains(&m.name.text) {
            continue;
        }
        // Inject `foreign import ccall "cinch_active_mutant_id" __cinch_mutant_id :: Unit -> I64`
        let fn_ty = ast::Type::Fun {
            arg: Box::new(ast::Type::Unit(sp)),
            mult: None,
            eff: None,
            res: Box::new(ast::Type::Con(
                ast::ConPath {
                    segments: vec![ast::Name::new("I64", sp)],
                },
                sp,
            )),
            span: sp,
        };
        m.decls.push(ast::Decl::Foreign(ast::ForeignDecl {
            is_import: true,
            abi: "ccall".to_string(),
            symbol: "cinch_active_mutant_id".to_string(),
            name: ast::Name::new("__cinch_mutant_id", sp),
            ty: fn_ty,
            span: sp,
        }));

        for d in &mut m.decls {
            let fname_opt = unwrap_decl_equation(d).map(|e| e.name.text.clone());
            let Some(fname) = fname_opt else {
                continue;
            };
            let Some(variants) = by_mod_fn.get(&(m.name.text.clone(), fname)) else {
                continue;
            };
            let orig_body = unwrap_decl_equation(d).unwrap().body.clone();
            let mut dispatch = orig_body;
            for (mid, mbody) in variants.iter().rev() {
                let id_call = ast::Term::App(
                    Box::new(ast::Term::Var(ast::VarPath {
                        quals: Vec::new(),
                        name: ast::Name::new("__cinch_mutant_id", sp),
                    })),
                    vec![ast::Term::Unit(sp)],
                    sp,
                );
                let cond = ast::Term::App(
                    Box::new(ast::Term::Var(ast::VarPath {
                        quals: Vec::new(),
                        name: ast::Name::new("==", sp),
                    })),
                    vec![id_call, ast::Term::Int(mid.to_string(), sp)],
                    sp,
                );
                dispatch = ast::Term::If {
                    cond: Box::new(cond),
                    then: Box::new(mbody.clone()),
                    els: Box::new(dispatch),
                    cond_attrs: crate::core::CompactVec::new(),
                    then_attrs: crate::core::CompactVec::new(),
                    else_attrs: crate::core::CompactVec::new(),
                    span: sp,
                };
            }
            replace_decl_equation_body(d, dispatch);
        }
    }
    mods
}

fn run_mutate_cli(
    entry: &Path,
    mode_verify: bool,
    mode_tests: bool,
    filter_fn: Option<&str>,
    cli_mutators: &[String],
    json_out: bool,
) -> std::result::Result<usize, String> {
    let (prelude, raw_modules, scx) = load_mutate_sources(entry).map_err(|e| e.to_string())?;
    let (mut modules, _cf_cases) =
        extract_compile_fail_cases(&raw_modules).map_err(|e| e.to_string())?;
    let (explicit_targets, skip_fns, mutator_fns) =
        collect_mutation_metadata(&modules).map_err(|e| e.to_string())?;
    for module in &mut modules {
        module.decls = module.decls.iter().map(strip_mutation_gates).collect();
    }


    let profile = crate::core::TargetProfile::native();
    let empty_hashes: HashMap<String, String> = HashMap::new();
    // Baseline check: original program must pass before mutating.
    let (mut prepared, _, _, _, _) = crate::check::check_program_multi_full_prepared(
        &prelude.modules,
        &modules,
        &empty_hashes,
        &scx,
        &[],
        &profile,
        None,
        &mut Vec::new(),
    )
    .map_err(|e| format!("baseline program failed verification: {e}"))?;

    // Collect functions to mutate: either filtered by `--fn`, explicitly marked
    // `#[check_mutations]`, or all non-skipped non-proof/non-mutator functions in entry modules.
    let mut fn_list: Vec<(String, String, Vec<String>)> = Vec::new();
    let mut seen_fns: HashSet<(String, String)> = HashSet::new();
    for t in &explicit_targets {
        if let Some(f) = filter_fn {
            if t.fn_name != f && format!("{}.{}", t.module, t.fn_name) != f {
                continue;
            }
        }
        let mut ms = t.spec.mutators.clone();
        ms.extend(cli_mutators.iter().cloned());
        if seen_fns.insert((t.module.clone(), t.fn_name.clone())) {
            fn_list.push((t.module.clone(), t.fn_name.clone(), ms));
        }
    }
    if fn_list.is_empty() {
        for m in &modules {
            for d in &m.decls {
                if let Some(eq) = unwrap_decl_equation(d) {
                    let qname = format!("{}.{}", m.name.text, eq.name.text);
                    if skip_fns.contains(&qname)
                        || mutator_fns.contains(&qname)
                        || eq.name.text == "main"
                    {
                        continue;
                    }
                    if let Some(f) = filter_fn {
                        if eq.name.text != f && qname != f {
                            continue;
                        }
                    }
                    if seen_fns.insert((m.name.text.clone(), eq.name.text.clone())) {
                        fn_list.push((
                            m.name.text.clone(),
                            eq.name.text.clone(),
                            cli_mutators.to_vec(),
                        ));
                    }
                }
            }
        }
    }

    let mut summary = MutationSummary {
        reports: Vec::new(),
    };
    let mut next_id = 1usize;
    let mut all_mutants: Vec<AstMutant> = Vec::new();

    for (mname, fname, mnames) in &fn_list {
        all_mutants.extend(prepared.mutation_plugins(
            &modules, mname, fname, mnames, &mut next_id,
        ).map_err(|error| error.to_string())?);
    }

    // Phase 1: Static formal verification (`--verify`) + `bv_decide` equivalence filter
    let mut surviving_for_tests: Vec<usize> = Vec::new();
    for (idx, m) in all_mutants.iter().enumerate() {
        let mut outcome = MutantOutcome::Survived;
        let mut detail = String::new();
        if mode_verify {
            match crate::check::check_program_multi_full(
                &prelude.modules,
                &m.mutated_modules,
                &empty_hashes,
                &scx,
                &[],
                &profile,
            ) {
                Err(e) => {
                    if !mutation_failure_is_observation(&e.message) {
                        return Err(format!("invalid mutant #{} (not counted as killed): {}", m.id, e.message));
                    }
                    outcome = MutantOutcome::Killed;
                    detail = e.message;
                }
                Ok(_) => {
                    if let Some(eq_mods) = build_bv_equiv_check_modules(
                        &modules,
                        &m.mutated_modules,
                        &m.module,
                        &m.fn_name,
                    ) {
                        if crate::check::check_program_multi_full(
                            &prelude.modules,
                            &eq_mods,
                            &empty_hashes,
                            &scx,
                            &[],
                            &profile,
                        )
                        .is_ok()
                        {
                            outcome = MutantOutcome::Equivalent;
                            detail = "proved equivalent by bv_decide".to_string();
                        }
                    }
                }
            }
        }
        if outcome == MutantOutcome::Survived && mode_tests {
            surviving_for_tests.push(idx);
        }
        summary.reports.push(MutantReport {
            id: m.id,
            module: m.module.clone(),
            fn_name: m.fn_name.clone(),
            description: m.description.clone(),
            outcome,
            detail,
        });
    }

    // Phase 2: Single-binary mutant schemata execution (`--tests`)
    if mode_tests && !surviving_for_tests.is_empty() {
        let test_mutants: Vec<AstMutant> = surviving_for_tests
            .iter()
            .map(|&idx| all_mutants[idx].clone())
            .collect();
        let harness = crate::mutation_harness::prepare(&modules, |module, name|
            prepared.mutation_test_scheme(module, name)).map_err(|error| error.to_string())?;
        let mut test_scx = scx.clone();
        test_scx.entry_modules = vec![harness.entry_module.clone()];
        let schemata_mods = build_schemata_modules(&harness.modules, &test_mutants);
        let (program, _, _, _) = crate::check::check_program_multi_full(
            &prelude.modules,
            &schemata_mods,
            &empty_hashes,
            &test_scx,
            &[],
            &profile,
        )
        .map_err(|e| format!("failed to build mutant schemata: {e}"))?;
        let (mut program, _) = crate::specialize::optimize(&program, &profile)
            .map_err(|e| format!("failed to specialize mutant schemata: {e}"))?;
        crate::ad::lower_program(&mut program)
            .map_err(|e| format!("failed to lower mutant schemata: {e}"))?;
        let mut program = crate::rc::insert_closed(program, &profile)
            .map_err(|e| format!("failed to lower mutant schemata ownership: {e}"))?;
        crate::stack::allocate(&mut program, &profile, &crate::driver::DriverOptions::default().stack());
        let ir = crate::codegen::emit_for(&profile, &program).map_err(|e| e.to_string())?;
        let tmp_dir = std::env::temp_dir().join(format!(
            "cinch_mutate_schemata_{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&tmp_dir);
        let ll_path = tmp_dir.join("schemata.ll");
        let bin_path = tmp_dir.join("schemata_bin");
        std::fs::write(&ll_path, &ir).map_err(|e| e.to_string())?;
        let rt_archive = crate::driver::ensure_runtime().map_err(|e| e.to_string())?;
        let link_out = std::process::Command::new("clang")
            .args([
                "-O0",
                ll_path.to_str().unwrap(),
                rt_archive.to_str().unwrap(),
                "-o",
                bin_path.to_str().unwrap(),
                "-lpthread",
                "-lm",
            ])
            .output()
            .map_err(|e| format!("failed to invoke clang for mutant schemata: {e}"))?;
        if !link_out.status.success() {
            return Err(format!(
                "clang failed linking mutant schemata:\n{}",
                String::from_utf8_lossy(&link_out.stderr)
            ));
        }

        use crate::mutation_runtime::{run_mutation_tests, MutationTestCase, MutationTestRun};
        let execute = |ids: &[usize]| -> std::result::Result<Vec<(usize, String, MutationTestRun)>, String> {
            let mut parallel = Vec::new();
            let mut serial = Vec::new();
            for &mutant_id in ids {
                for test in harness.cases.iter().filter(|case| !case.ignored) {
                    let case = MutationTestCase {
                        mutant_id, test_index: test.index, should_fail: test.should_fail,
                        fail_expected: test.fail_expected.clone(),
                        timeout: std::time::Duration::from_millis(test.timeout_ms.unwrap_or(5000)),
                    };
                    let group = if test.serial { &mut serial } else { &mut parallel };
                    group.push((mutant_id, test.name.clone(), case));
                }
            }
            let mut completed = Vec::new();
            for (group, jobs) in [(parallel, 2), (serial, 1)] {
                let metadata: Vec<_> = group.iter().map(|(id, name, _)| (*id, name.clone())).collect();
                let cases: Vec<_> = group.into_iter().map(|(_, _, case)| case).collect();
                completed.extend(metadata.into_iter().zip(run_mutation_tests(&bin_path, &cases, jobs)?)
                    .map(|((id, name), outcome)| (id, name, outcome)));
            }
            Ok(completed)
        };
        for (_, name, outcome) in execute(&[0])? {
            if !matches!(outcome, MutationTestRun::Passed) {
                return Err(format!("mutant schemata baseline test `{name}` did not pass: {outcome:?}"));
            }
        }
        let ids: Vec<_> = surviving_for_tests.iter().map(|&idx| summary.reports[idx].id).collect();
        let report_indices: HashMap<_, _> = surviving_for_tests.iter().map(|&idx| (summary.reports[idx].id, idx)).collect();
        for (id, name, outcome) in execute(&ids)? {
            let report = &mut summary.reports[report_indices[&id]];
            match outcome {
                MutationTestRun::Passed => {}
                MutationTestRun::Failed(detail) if report.outcome != MutantOutcome::TimedOut => {
                    report.outcome = MutantOutcome::Killed;
                    report.detail = format!("killed by native test `{name}`: {detail}");
                }
                MutationTestRun::Failed(_) => {}
                MutationTestRun::TimedOut => {
                    report.outcome = MutantOutcome::TimedOut;
                    report.detail = format!("native test `{name}` exceeded its deadline");
                }
            }
        }
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    if json_out {
        println!(
            "{{\"total\":{},\"killed\":{},\"equivalent\":{},\"survived\":{},\"timed_out\":{}}}",
            summary.reports.len(),
            summary.killed(),
            summary.equivalent(),
            summary.survived(),
            summary.timed_out()
        );
    } else {
        for r in &summary.reports {
            println!(
                "  [{}] #{} {}.{}: {}",
                r.outcome.as_str(),
                r.id,
                r.module,
                r.fn_name,
                r.description
            );
        }
        println!(
            "mutation summary: {} total, {} killed, {} equivalent, {} survived",
            summary.reports.len(),
            summary.killed(),
            summary.equivalent(),
            summary.survived()
        );
    }
    Ok(summary.survived() + summary.timed_out())
}
