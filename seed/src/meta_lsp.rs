//! The relational-metaprogramming editor surface (design note section 11.4):
//! inlay badges, code lenses, rule-step hovers, call hierarchies and typed
//! attribute completion, all answered from one converged fixed point.
//!
//! The language server owns the protocol; this module owns the questions.
//! Every answer here is a plain value the server renders, and every answer
//! reads the tables the checker actually converged: a badge with no cells, a
//! lens with no rows, or a rule step with no instrumentation reports nothing
//! rather than inventing a number.

use crate::meta_cli::{render_value as render, MetaInspection};
use crate::meta_eval::{DerivationTrace, MetaEngine, MetaLimits};
use crate::meta_tables::{MetaValue, TableId};
use std::collections::BTreeMap;

/// One converged cell of a `#[lsp-badge]` lattice, ready to print inline.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BadgeCell {
    /// The key columns, rendered (`"alpha"`, `'fn`).
    pub key: String,
    /// The joined cell value, rendered; never `⊥`.
    pub value: String,
}

/// A `#[lsp-badge]` lattice's converged cells, in canonical key order.
pub fn badge_cells(inspection: &MetaInspection, lattice: &str) -> Vec<BadgeCell> {
    let Some(schema) = inspection.registry.lookup(lattice) else {
        return Vec::new();
    };
    let Some(rows) = inspection.tables.get(&schema.canonical_name) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for row in rows {
        let Some((value, keys)) = row.split_last() else {
            continue;
        };
        // A lattice cell that never joined away from `⊥` is not a fact about
        // the program, so it is not a badge.
        if matches!(value, MetaValue::Bottom) {
            continue;
        }
        out.push(BadgeCell {
            key: keys.iter().map(render).collect::<Vec<_>>().join(", "),
            value: render(value),
        });
    }
    out
}

/// The first derivation of the `#[lsp-badge]` lattice cell named by `key`,
/// as a proof tree (`cinch meta explain`'s rendering).
pub fn badge_trace(inspection: &MetaInspection, lattice: &str, key: &str) -> Option<String> {
    let schema = inspection.registry.lookup(lattice)?;
    let rows = inspection.tables.get(&schema.canonical_name)?;
    let wanted = key.trim();
    let index = rows.iter().position(|row| {
        let Some((_, keys)) = row.split_last() else {
            return false;
        };
        keys.iter().map(render).collect::<Vec<_>>().join(", ") == wanted
    })?;
    let trace = derivation_of(inspection, schema.id, index)?;
    Some(render_trace(inspection, &schema.canonical_name, rows[index].as_slice(), &trace))
}

/// The derivation recorded for row `index` of `table`, if the checker kept
/// one.
fn derivation_of(
    inspection: &MetaInspection,
    table: TableId,
    index: usize,
) -> Option<DerivationTrace> {
    let entry = inspection
        .provenance
        .by_table
        .get(&table)?
        .get(index)?
        .as_ref()
        .copied()
        .or_else(|| {
            inspection
                .provenance
                .lattice_entries
                .get(&(table, index as u32))
                .copied()
        })?;
    Some(inspection.provenance.resolve_entry(entry))
}

/// A proof tree in the shape `cinch meta explain` prints.
fn render_trace(
    inspection: &MetaInspection,
    table: &str,
    row: &[MetaValue],
    trace: &DerivationTrace,
) -> String {
    let mut lines = vec![format!(
        "{} {}",
        table,
        row.iter().take(1).map(render).collect::<Vec<_>>().join(", ")
    )];
    let mut budget = 200usize;
    render_trace_body(inspection, trace, &mut lines, 2, &mut budget);
    lines.join("\n")
}

#[crate::grows_stack]
fn render_trace_body(
    inspection: &MetaInspection,
    trace: &DerivationTrace,
    lines: &mut Vec<String>,
    indent: usize,
    budget: &mut usize,
) {
    if *budget == 0 {
        return;
    }
    *budget -= 1;
    let pad = " ".repeat(indent);
    lines.push(format!(
        "{pad}<- rule {} (stratum {}, iter {})",
        trace.rule, trace.stratum, trace.iteration
    ));
    if trace.inputs.is_empty() {
        lines.push(format!("{pad}  from a base fact"));
        return;
    }
    for fact in &trace.inputs {
        if *budget == 0 {
            lines.push(format!("{pad}  ... truncated"));
            return;
        }
        let name = inspection
            .registry
            .get_by_id(fact.table)
            .map(|s| s.canonical_name.as_str())
            .unwrap_or("?");
        *budget -= 1;
        let row = inspection
            .registry
            .get_by_id(fact.table)
            .and_then(|s| inspection.tables.get(&s.canonical_name))
            .and_then(|rows| rows.get(fact.row_id as usize));
        match row {
            Some(row) => lines.push(format!(
                "{pad}  via {name} {{{}}}",
                row.iter().map(render).collect::<Vec<_>>().join(", ")
            )),
            None => lines.push(format!("{pad}  via {name} row#{}", fact.row_id)),
        }
        if let Some(sub) = derivation_of(inspection, fact.table, fact.row_id as usize) {
            render_trace_body(inspection, &sub, lines, indent + 3, budget);
        }
    }
}

/// One code lens above a `meta table`, `meta rule`, `open data` or
/// `machine` declaration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lens {
    pub line: u32,
    pub title: String,
}

/// Code lenses for `file`, in source order.
///
/// Each declaration kind reports what the fixed point knows about it: a
/// table or rule its live row count and elapsed milliseconds, an
/// `open data` its variant count across modules, a `machine` its explored
/// state and invariant summary. A declaration the fixed point did not reach
/// reports nothing.
pub fn code_lenses(inspection: &MetaInspection, file: &str, source: &str) -> Vec<Lens> {
    let mut out = Vec::new();
    for (index, line) in source.lines().enumerate() {
        let line_no = index as u32 + 1;
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("meta table ") {
            let name = rest.split(['=', ' ', ':']).next().unwrap_or("");
            if let Some(title) = table_lens(inspection, name) {
                out.push(Lens { line: line_no, title });
            }
        } else if let Some(rest) = trimmed.strip_prefix("meta rule ") {
            let name = rest.split(['=', ' ']).next().unwrap_or("");
            if let Some(title) = rule_lens(inspection, name) {
                out.push(Lens { line: line_no, title });
            }
        } else if let Some(rest) = trimmed.strip_prefix("open data ") {
            let name = rest.split([' ', '(']).next().unwrap_or("");
            let title = open_data_lens(inspection, name);
            out.push(Lens { line: line_no, title });
        } else if let Some(rest) = trimmed.strip_prefix("machine ") {
            let name = rest.split([' ', '{']).next().unwrap_or("");
            if let Some(title) = machine_lens(inspection, name) {
                out.push(Lens { line: line_no, title });
            }
        }
    }
    let _ = file;
    out
}

/// `14 rows · 0.3ms` for a table.
fn table_lens(inspection: &MetaInspection, short: &str) -> Option<String> {
    let schema = lookup_user_table(inspection, short)?;
    let rows = inspection
        .tables
        .get(&schema.canonical_name)
        .map(Vec::len)
        .unwrap_or(0);
    let elapsed = rule_elapsed_for(inspection, &schema.canonical_name);
    Some(format!("{rows} rows{}", elapsed_suffix(elapsed)))
}

/// `14 rows · 0.3ms` for a rule, from `meta/rule-stats`.
fn rule_lens(inspection: &MetaInspection, short: &str) -> Option<String> {
    let rows = inspection.tables.get("meta/rule-stats")?;
    let mut total_rows = 0u128;
    let mut total_us = 0u128;
    let mut found = false;
    for row in rows {
        let Some(name) = row.first().and_then(as_str) else {
            continue;
        };
        if member_of(name) != short {
            continue;
        }
        found = true;
        total_rows += row.get(3).and_then(as_nat).unwrap_or(0);
        total_us += row.get(4).and_then(as_nat).unwrap_or(0);
    }
    if !found {
        return None;
    }
    Some(format!(
        "{total_rows} rows{}",
        elapsed_suffix(Some(total_us))
    ))
}

/// `N variants across M modules` for an `open data` type.
fn open_data_lens(inspection: &MetaInspection, short: &str) -> String {
    let Some(rows) = inspection.tables.get("meta/ctors") else {
        return "0 variants".to_string();
    };
    let mut variants = 0usize;
    let mut modules = std::collections::BTreeSet::new();
    for row in rows {
        let Some(owner) = row.first().and_then(as_str) else {
            continue;
        };
        if member_of(owner) != short && owner != short {
            continue;
        }
        variants += 1;
        if let Some(module) = row.get(1).and_then(as_str) {
            modules.insert(module.to_string());
        }
    }
    format!(
        "{variants} variant{} across {} module{}",
        if variants == 1 { "" } else { "s" },
        modules.len(),
        if modules.len() == 1 { "" } else { "s" }
    )
}

/// `1,428 states · 4 invariants · 2 liveness` for a machine.
fn machine_lens(inspection: &MetaInspection, short: &str) -> Option<String> {
    let rows = inspection.tables.get("meta/machines")?;
    let row = rows
        .iter()
        .find(|row| row.first().and_then(as_str).map(member_of) == Some(short))?;
    let states = row.get(3).and_then(as_nat).unwrap_or(0);
    let edges = row.get(4).and_then(as_nat).unwrap_or(0);
    let capped = matches!(row.get(5), Some(MetaValue::Bool(true)));
    let mut contracts = 0usize;
    let mut refinements = 0usize;
    if let Some(crows) = inspection.tables.get("meta/machine-contracts") {
        for c in crows {
            if c.first().and_then(as_str).map(member_of) == Some(short) {
                contracts += 1;
            }
        }
    }
    if let Some(rrows) = inspection.tables.get("meta/refinements") {
        for r in rrows {
            if r.first().and_then(as_str).map(member_of) == Some(short) {
                refinements += 1;
            }
        }
    }
    Some(format!(
        "{states} states{} · {edges} transitions · {contracts} contract{} · {refinements} refinement{}",
        if capped { " (capped)" } else { "" },
        if contracts == 1 { "" } else { "s" },
        if refinements == 1 { "" } else { "s" },
    ))
}

/// The elapsed microseconds `meta/rule-stats` recorded for the rules that
/// write `table`, if any.
fn rule_elapsed_for(inspection: &MetaInspection, table: &str) -> Option<u128> {
    let target = inspection.registry.lookup(table)?.id;
    let rows = inspection.tables.get("meta/rule-stats")?;
    let mut total = 0u128;
    let mut found = false;
    for rule in &inspection.rules {
        if !rule.writes.iter().any(|(t, _)| *t == target) {
            continue;
        }
        let symbol = crate::meta_tables::qualified_meta_symbol(&rule.module, &rule.name);
        for row in rows {
            if row.first().and_then(as_str) == Some(symbol.as_str()) {
                total += row.get(4).and_then(as_nat).unwrap_or(0);
                found = true;
            }
        }
    }
    found.then_some(total)
}

fn elapsed_suffix(us: Option<u128>) -> String {
    match us {
        Some(us) => format!(" · {:.1}ms", us as f64 / 1000.0),
        None => String::new(),
    }
}

/// One `meta attr` the editor completes inside `#[...]`, with its typed
/// fields.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AttrCompletion {
    pub name: String,
    /// `Function, Type` for the allowed targets.
    pub targets: String,
    /// `method: HttpMethod, path: String` for the typed fields, empty when
    /// the attribute takes none.
    pub fields: String,
}

/// Every `meta attr` declaration the fixed point registered.
pub fn attr_completions(inspection: &MetaInspection) -> Vec<AttrCompletion> {
    let mut out: Vec<AttrCompletion> = inspection
        .registry
        .attrs
        .values()
        .map(|def| AttrCompletion {
            name: def.name.clone(),
            targets: def
                .targets
                .iter()
                .map(|t| format!("{t:?}"))
                .collect::<Vec<_>>()
                .join(", "),
            fields: def
                .params
                .iter()
                .map(|(n, t)| format!("{n}: {}", t.display_name()))
                .collect::<Vec<_>>()
                .join(", "),
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// The name of the `meta attr` a `#[name(...)]` prefix names, when the
/// editor is inside an attribute list.
///
/// `prefix` is the text from `#[` to the cursor: `""` right after `#[`, or
/// `rute` / `rute(` for a name being typed. `None` means the cursor is not
/// inside an attribute.
pub fn attr_prefix(prefix: &str) -> Option<&str> {
    let body = prefix.strip_prefix("#[")?;
    if body.contains(']') {
        return None;
    }
    let name = body
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
        .next()
        .unwrap_or("");
    Some(name)
}

/// `unknown attribute 'rute'; did you mean '#[route]'?`, when `name` is an
/// edit-distance neighbour of a declared attribute.
pub fn attr_typo(inspection: &MetaInspection, name: &str) -> Option<String> {
    let declared: std::collections::BTreeSet<String> =
        inspection.registry.attrs.keys().cloned().collect();
    attr_typo_in(&declared, name)
}

/// [`attr_typo`] against an explicit declared-name set (the parse's, when the
/// fixed point is missing because the typo is what broke the check).
pub fn attr_typo_in(
    declared: &std::collections::BTreeSet<String>,
    name: &str,
) -> Option<String> {
    if name.is_empty() || declared.contains(name) {
        return None;
    }
    let mut best: Option<(usize, String)> = None;
    for candidate in declared {
        let d = levenshtein(name, candidate);
        if d <= 2 && best.as_ref().is_none_or(|(bd, _)| d < *bd) {
            best = Some((d, candidate.clone()));
        }
    }
    let (_, best) = best?;
    Some(format!(
        "unknown attribute `{name}`; did you mean `#[{best}]`?"
    ))
}

/// One intermediate row count inside a `meta rule` `do` block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleStep {
    pub line: u32,
    /// Rows flowing past this step.
    pub rows: usize,
    /// Up to three rows, rendered.
    pub samples: Vec<String>,
}

/// The row count at each bind and `guard` line of `rule_name`'s body, by
/// source line.
pub fn rule_steps(inspection: &MetaInspection, rule_name: &str) -> BTreeMap<u32, RuleStep> {
    inspection
        .rule_steps(rule_name)
        .into_iter()
        .map(|step| (step.line, step))
        .collect()
}

/// The rule whose body contains `line`, from the retained plans.
pub fn rule_at(inspection: &MetaInspection, line: u32) -> Option<String> {
    // Prefer the rule that actually has a step at this line; a rule's body
    // can be many lines below its declaration, so a plain `<=` search picks
    // whichever rule was declared most recently above the cursor.
    if let Some(rule) = inspection
        .rules
        .iter()
        .find(|r| r.steps.iter().any(|(span, _)| span.line() == line))
    {
        return Some(rule.name.clone());
    }
    inspection
        .rules
        .iter()
        .filter(|r| r.steps.iter().any(|(span, _)| span.line() <= line))
        .max_by_key(|r| r.steps.iter().map(|(s, _)| s.line()).max().unwrap_or(0))
        .map(|r| r.name.clone())
}

/// One call-hierarchy item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallItem {
    /// `Main.quad`
    pub name: String,
    /// The definition site, 1-based.
    pub line: u32,
    pub col: u32,
}

/// The `meta/calls` edges: `caller -> callees`.
pub fn call_graph(inspection: &MetaInspection) -> BTreeMap<String, Vec<String>> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let Some(rows) = inspection.tables.get("meta/calls") else {
        return out;
    };
    for row in rows {
        let (Some(caller), Some(callee)) = (row.first().and_then(as_str), row.get(1).and_then(as_str))
        else {
            continue;
        };
        out.entry(caller.to_string())
            .or_default()
            .push(callee.to_string());
    }
    for callees in out.values_mut() {
        callees.sort();
        callees.dedup();
    }
    out
}

/// The outgoing calls of `symbol` (`meta/calls` where it is the caller).
pub fn outgoing_calls(inspection: &MetaInspection, symbol: &str) -> Vec<String> {
    call_graph(inspection)
        .remove(symbol)
        .unwrap_or_default()
}

/// The incoming calls of `symbol` (`meta/calls` where it is the callee).
pub fn incoming_calls(inspection: &MetaInspection, symbol: &str) -> Vec<String> {
    call_graph(inspection)
        .into_iter()
        .filter(|(_, callees)| callees.iter().any(|c| c == symbol))
        .map(|(caller, _)| caller)
        .collect()
}

/// Build a throwaway engine holding `inspection`'s converged rows, the way
/// `cinch meta query` does, for the few questions that need evaluation
/// rather than a table read.
pub fn query_engine(inspection: &MetaInspection) -> MetaEngine<'_> {
    let mut engine = MetaEngine::new(&inspection.registry, MetaLimits::default());
    for schema in inspection.registry.all_schemas() {
        let Some(rows) = inspection.tables.get(&schema.canonical_name) else {
            continue;
        };
        if schema.lattice.is_some() {
            for row in rows {
                let Some((value, keys)) = row.split_last() else {
                    continue;
                };
                let _ = engine.join_lattice_fact(
                    schema.id,
                    keys,
                    value,
                    crate::lexer::Span::new(1, 1),
                );
            }
        } else {
            for row in rows {
                engine.insert_fact(schema.id, row);
            }
        }
    }
    engine
}

/// The table schema a short user name names (`Route` for `user/Main/Route`).
fn lookup_user_table<'a>(
    inspection: &'a MetaInspection,
    short: &str,
) -> Option<&'a crate::meta_tables::TableSchema> {
    if let Some(schema) = inspection.registry.lookup(short) {
        return Some(schema);
    }
    inspection
        .registry
        .all_schemas()
        .iter()
        .find(|s| s.canonical_name.rsplit('/').next() == Some(short))
}

fn as_str(v: &MetaValue) -> Option<&str> {
    match v {
        MetaValue::Symbol(s)
        | MetaValue::String(s)
        | MetaValue::ModulePath(s)
        | MetaValue::TypeId(s) => Some(s),
        _ => None,
    }
}

/// The member of a qualified meta symbol (`Main/compute` is `compute`),
/// or the symbol itself when it is unqualified.
fn member_of(sym: &str) -> &str {
    crate::meta_tables::split_meta_symbol(sym).map_or(sym, |(_, member)| member)
}

fn as_nat(v: &MetaValue) -> Option<u128> {
    match v {
        MetaValue::Nat(n) => Some(*n),
        MetaValue::Int(i) if *i >= 0 => Some(*i as u128),
        _ => None,
    }
}

/// Levenshtein distance, capped at `2` (a typo suggestion only needs to know
/// whether two names are within one or two edits).
fn levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    if a.len().abs_diff(b.len()) > 2 {
        return 3;
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0usize; b.len() + 1];
    for (i, ca) in a.iter().enumerate() {
        cur[0] = i + 1;
        let mut row_min = cur[0];
        for (j, cb) in b.iter().enumerate() {
            let cost = if ca == cb { 0 } else { 1 };
            cur[j + 1] = (prev[j + 1] + 1).min(cur[j] + 1).min(prev[j] + cost);
            row_min = row_min.min(cur[j + 1]);
        }
        if row_min > 2 {
            return 3;
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}
